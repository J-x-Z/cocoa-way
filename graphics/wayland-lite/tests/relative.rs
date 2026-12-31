use std::{
    cell::Cell,
    fs::File,
    io::ErrorKind::{InvalidInput, NotConnected, Unsupported},
    os::{fd::AsFd, unix::net::UnixStream},
    rc::Rc,
    sync::{Arc, Mutex},
};

use cocoa_way_core::input::{Event as Input, Sample};
use cocoa_wayland_lite::{Cursor, Event, Key, Provider, Turn};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::WlCallback,
        wl_compositor::WlCompositor,
        wl_pointer::{Event as Pointer, WlPointer},
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    pointer_constraints::zv1::client::{
        zwp_confined_pointer_v1::ZwpConfinedPointerV1 as Confined,
        zwp_locked_pointer_v1::{Event as LockEvent, ZwpLockedPointerV1 as Lock},
        zwp_pointer_constraints_v1::{Error, Lifetime, ZwpPointerConstraintsV1 as Manager},
    },
    relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1 as RelativeManager,
        zwp_relative_pointer_v1::{Event as Motion, ZwpRelativePointerV1 as Relative},
    },
};

#[derive(Debug, PartialEq)]
enum Seen {
    Enter,
    Leave,
    Absolute,
    Button,
    Axis,
    Locked,
    Unlocked,
    Delta(f64, f64),
    Dual([f64; 2], [f64; 2]),
}
use Seen::*;

#[derive(Default)]
struct Client {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    seat: Option<WlSeat>,
    relative: Option<RelativeManager>,
    constraints: Option<Manager>,
    events: Vec<Seen>,
    micros: u64,
}

delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WlSurface);
delegate_noop!(Client: WlRegion);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: ignore WlBuffer);
delegate_noop!(Client: ignore WlCallback);
delegate_noop!(Client: ignore WlSeat);
delegate_noop!(Client: RelativeManager);
delegate_noop!(Client: Manager);
delegate_noop!(Client: Confined);

impl Dispatch<WlRegistry, ()> for Client {
    fn event(
        c: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match (interface.as_str(), version) {
                ("wl_compositor", 4) => c.compositor = Some(registry.bind(name, version, q, ())),
                ("wl_shm", 1) => c.shm = Some(registry.bind(name, version, q, ())),
                ("wl_seat", 5) => c.seat = Some(registry.bind(name, version, q, ())),
                ("zwp_relative_pointer_manager_v1", 1) => {
                    c.relative = Some(registry.bind(name, version, q, ()))
                }
                ("zwp_pointer_constraints_v1", 1) => {
                    c.constraints = Some(registry.bind(name, version, q, ()))
                }
                ("xdg_wm_base", 1) => (),
                _ => panic!("unexpected global {interface} v{version}"),
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlPointer,
        event: Pointer,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        c.events.push(match event {
            Pointer::Enter { .. } => Enter,
            Pointer::Leave { .. } => Leave,
            Pointer::Motion { .. } => Absolute,
            Pointer::Button { .. } => Button,
            Pointer::Axis { .. } => Axis,
            Pointer::Frame => return,
            _ => panic!("unexpected pointer event {event:?}"),
        });
    }
}

impl Dispatch<Lock, ()> for Client {
    fn event(
        c: &mut Self,
        _: &Lock,
        event: LockEvent,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        c.events.push(match event {
            LockEvent::Locked => Locked,
            LockEvent::Unlocked => Unlocked,
            _ => panic!("unexpected lock event"),
        });
    }
}

impl Dispatch<Relative, ()> for Client {
    fn event(
        c: &mut Self,
        _: &Relative,
        event: Motion,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Motion::RelativeMotion {
            utime_hi,
            utime_lo,
            dx,
            dy,
            dx_unaccel,
            dy_unaccel,
        } = event
        else {
            panic!("expected relative motion")
        };
        let micros = (u64::from(utime_hi) << 32) | u64::from(utime_lo);
        assert!(micros >= c.micros);
        c.micros = micros;
        if (dx, dy) == (dx_unaccel, dy_unaccel) {
            c.events.push(Delta(dx, dy));
        } else {
            c.events.push(Dual([dx, dy], [dx_unaccel, dy_unaccel]));
        }
    }
}

struct Pair {
    provider: Provider,
    conn: Connection,
    queue: EventQueue<Client>,
    q: QueueHandle<Client>,
    client: Client,
}

impl Pair {
    fn new(relative: bool, constraints: bool) -> (Self, WlSurface, WlPointer, Key) {
        let (server, peer) = UnixStream::pair().unwrap();
        let attached = Rc::new(Cell::new(None));
        let out = attached.clone();
        let mut provider = Provider::interactive(server, move |event| {
            if let Event::Attached(frame) = event {
                out.set(Some(frame.key));
            }
        })
        .unwrap();
        if relative {
            provider.enable_relative_pointer().unwrap();
            assert_eq!(
                provider.enable_relative_pointer().unwrap_err().kind(),
                InvalidInput
            );
        }
        if constraints {
            provider.enable_pointer_constraints().unwrap();
            assert_eq!(
                provider.enable_pointer_constraints().unwrap_err().kind(),
                InvalidInput
            );
        }
        let conn = Connection::from_socket(peer).unwrap();
        let queue = conn.new_event_queue();
        let q = queue.handle();
        conn.display().get_registry(&q, ());
        let mut p = Self {
            provider,
            conn,
            queue,
            q,
            client: Client::default(),
        };
        assert!(p.sync().is_empty());
        assert_eq!(p.client.relative.is_some(), relative);
        assert_eq!(p.client.constraints.is_some(), constraints);
        let pointer = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
        let surface = p
            .client
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&p.q, ());
        let file = File::open(std::env::current_exe().unwrap()).unwrap();
        let pool = p
            .client
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), 256, &p.q, ());
        let buffer = pool.create_buffer(0, 8, 8, 32, Format::Xrgb8888, &p.q, ());
        pool.destroy();
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        buffer.destroy();
        assert!(p.sync().is_empty());
        (p, surface, pointer, attached.get().unwrap())
    }

    fn sync(&mut self) -> Vec<Seen> {
        self.conn.display().sync(&self.q, ());
        self.conn.flush().unwrap();
        for _ in 0..8 {
            match self.provider.dispatch().unwrap() {
                Turn::More => continue,
                Turn::Idle => return self.read(),
                turn => panic!("unexpected turn {turn:?}"),
            }
        }
        panic!("provider did not yield")
    }

    fn read(&mut self) -> Vec<Seen> {
        self.conn.prepare_read().unwrap().read().unwrap();
        self.queue.dispatch_pending(&mut self.client).unwrap();
        std::mem::take(&mut self.client.events)
    }

    fn input(&mut self, target: Key, serial: u64, event: Input) -> Result<(), std::io::ErrorKind> {
        self.provider
            .input(Sample {
                target,
                serial,
                event,
            })
            .map_err(|err| err.kind())
    }

    fn lock(&self, surface: &WlSurface, pointer: &WlPointer, lifetime: Lifetime) -> Lock {
        self.client.constraints.as_ref().unwrap().lock_pointer(
            surface,
            pointer,
            None,
            lifetime,
            &self.q,
            (),
        )
    }
}

const MOVE: Input = Input::Relative { dx: -320, dy: 1 };
const ABS: Input = Input::Absolute { x: 4, y: 6 };

#[test]
fn extensions_are_independent_and_require_early_opt_in() {
    let (server, _peer) = UnixStream::pair().unwrap();
    let mut plain = Provider::new(server, |_| {}).unwrap();
    assert_eq!(
        plain.enable_relative_pointer().unwrap_err().kind(),
        Unsupported
    );
    assert_eq!(
        plain.enable_pointer_constraints().unwrap_err().kind(),
        Unsupported
    );
    let (mut p, _, _, key) = Pair::new(false, false);
    assert_eq!(
        p.provider.enable_relative_pointer().unwrap_err().kind(),
        InvalidInput
    );
    assert_eq!(
        p.provider.enable_pointer_constraints().unwrap_err().kind(),
        InvalidInput
    );
    assert_eq!(p.input(key, 1, MOVE), Err(Unsupported));
    assert_eq!(p.input(key, 1, Input::Lock(true)), Err(Unsupported));

    let (mut p, _, pointer, key) = Pair::new(true, false);
    assert_eq!(p.input(key, 1, MOVE), Err(NotConnected));
    let manager = p.client.relative.as_ref().unwrap();
    let device = manager.get_relative_pointer(&pointer, &p.q, ());
    manager.destroy();
    assert!(p.sync().is_empty());
    assert_eq!(p.input(key, 1, MOVE), Err(InvalidInput));
    p.input(key, 1, Input::Focus(true)).unwrap();
    p.input(key, 2, MOVE).unwrap();
    p.input(key, 3, Input::Relative { dx: 0, dy: 0 }).unwrap();
    assert_eq!(p.input(key, 3, MOVE), Err(InvalidInput));
    assert_eq!(p.read(), [Enter, Delta(-1.25, 1.0 / 256.0)]);
    device.destroy();
    assert!(p.sync().is_empty());
    assert_eq!(p.input(key, 4, MOVE), Err(NotConnected));
    p.input(key, 4, ABS).unwrap();
    assert_eq!(p.read(), [Absolute]);
}

#[test]
fn paired_vectors_are_one_motion_and_require_the_current_grab() {
    let (mut p, surface, pointer, key) = Pair::new(true, true);
    let _device = p
        .client
        .relative
        .as_ref()
        .unwrap()
        .get_relative_pointer(&pointer, &p.q, ());
    let _lock = p.lock(&surface, &pointer, Lifetime::Persistent);
    assert!(p.sync().is_empty());
    let sample = |serial, event| Sample {
        serial,
        target: key,
        event,
    };
    p.input(key, 1, Input::Focus(true)).unwrap();
    assert!(
        p.provider
            .input_relative_pair(sample(2, MOVE), [0, 1])
            .is_err()
    );
    p.input(key, 2, Input::Lock(true)).unwrap();
    assert!(
        p.provider
            .input_relative_pair(sample(3, ABS), [0, 1])
            .is_err()
    );
    let stale = Sample {
        target: Key {
            generation: key.generation + 1,
            ..key
        },
        ..sample(3, MOVE)
    };
    assert!(p.provider.input_relative_pair(stale, [0, 1]).is_err());
    p.provider
        .input_relative_pair(sample(3, MOVE), [128, -256])
        .unwrap();
    assert!(
        p.provider
            .input_relative_pair(sample(3, MOVE), [128, -256])
            .is_err()
    );
    p.provider
        .input_relative_pair(sample(4, Input::Relative { dx: 0, dy: 0 }), [0, 512])
        .unwrap();
    assert_eq!(
        p.read(),
        [
            Enter,
            Locked,
            Dual([-1.25, 1. / 256.], [0.5, -1.]),
            Dual([0., 0.], [0., 2.])
        ]
    );
    p.input(key, 5, Input::Focus(false)).unwrap();
    assert!(
        p.provider
            .input_relative_pair(sample(6, MOVE), [1, 1])
            .is_err()
    );
    assert_eq!(p.read(), [Unlocked, Leave]);
}

#[test]
fn host_approves_after_enter_and_loss_of_focus_revokes_before_leave() {
    let (mut p, surface, pointer, key) = Pair::new(true, true);
    let _device = p
        .client
        .relative
        .as_ref()
        .unwrap()
        .get_relative_pointer(&pointer, &p.q, ());
    let lock = p.lock(&surface, &pointer, Lifetime::Persistent);
    p.client.constraints.as_ref().unwrap().destroy();
    assert!(p.sync().is_empty());
    assert_eq!(p.provider.pointer_lock_requested(), None);
    assert_eq!(p.input(key, 1, Input::Lock(true)), Err(InvalidInput));
    p.input(key, 1, Input::Focus(true)).unwrap();
    assert_eq!(p.read(), [Enter]);
    assert_eq!(p.provider.pointer_lock_requested(), Some(key));
    assert_eq!(p.provider.locked_pointer(), None);
    assert_eq!(p.input(key, 1, Input::Lock(true)), Err(InvalidInput));
    let stale = Key {
        generation: key.generation + 1,
        ..key
    };
    assert_eq!(p.input(stale, 2, Input::Lock(true)), Err(InvalidInput));
    p.input(key, 2, Input::Lock(true)).unwrap();
    assert_eq!(p.provider.pointer_lock_requested(), None);
    assert_eq!(p.provider.locked_pointer(), Some(key));
    assert_eq!(p.provider.cursor(), Cursor::Hidden);
    assert_eq!(p.input(key, 3, Input::Lock(true)), Err(InvalidInput));
    p.input(key, 3, ABS).unwrap();
    assert_eq!(p.input(key, 3, MOVE), Err(InvalidInput));
    p.input(key, 4, MOVE).unwrap();
    p.input(
        key,
        5,
        Input::Button {
            code: 0x110,
            down: true,
        },
    )
    .unwrap();
    p.input(key, 6, Input::Scroll { dx: 0, dy: 256 }).unwrap();
    p.input(key, 7, Input::Focus(false)).unwrap();
    assert_eq!(
        p.read(),
        [
            Locked,
            Delta(-1.25, 1.0 / 256.0),
            Button,
            Axis,
            Unlocked,
            Button,
            Leave
        ]
    );
    assert_eq!(p.provider.locked_pointer(), None);
    assert_eq!(p.input(key, 8, MOVE), Err(InvalidInput));
    p.input(key, 8, Input::Focus(true)).unwrap();
    assert_eq!(p.provider.pointer_lock_requested(), Some(key));
    p.input(key, 9, Input::Lock(true)).unwrap();
    assert_eq!(p.read(), [Enter, Locked]);
    lock.destroy();
    assert!(p.sync().is_empty());
    assert_eq!(p.provider.locked_pointer(), None);
    assert_eq!(p.provider.cursor(), Cursor::Default);
    assert_eq!(p.input(key, 10, Input::Lock(true)), Err(InvalidInput));
    p.input(key, 10, ABS).unwrap();
    assert_eq!(p.read(), [Absolute]);
}

#[test]
fn defunct_oneshot_cannot_cancel_its_replacement_or_revive_on_unmap() {
    let (mut p, surface, pointer, key) = Pair::new(false, true);
    p.input(key, 1, Input::Focus(true)).unwrap();
    let old = p.lock(&surface, &pointer, Lifetime::Oneshot);
    assert_eq!(p.sync(), [Enter]);
    p.input(key, 2, Input::Lock(true)).unwrap();
    p.input(key, 3, Input::Lock(false)).unwrap();
    assert_eq!(p.read(), [Locked, Unlocked]);
    assert_eq!(p.input(key, 4, Input::Lock(true)), Err(InvalidInput));
    let _new = p.lock(&surface, &pointer, Lifetime::Oneshot);
    assert!(p.sync().is_empty());
    p.input(key, 4, Input::Lock(true)).unwrap();
    old.destroy();
    assert_eq!(p.sync(), [Locked]);
    assert_eq!(p.provider.locked_pointer(), Some(key));
    surface.attach(None, 0, 0);
    surface.commit();
    assert_eq!(p.sync(), [Unlocked, Leave]);
    assert_eq!(p.provider.locked_pointer(), None);
}

#[test]
fn pointer_release_retires_only_its_children_and_surface_destruction_revokes() {
    let (mut p, surface, pointer, key) = Pair::new(true, true);
    let other = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
    let manager = p.client.relative.as_ref().unwrap();
    let _first = manager.get_relative_pointer(&pointer, &p.q, ());
    let _second = manager.get_relative_pointer(&other, &p.q, ());
    let _lock = p.lock(&surface, &pointer, Lifetime::Persistent);
    assert!(p.sync().is_empty());
    p.input(key, 1, Input::Focus(true)).unwrap();
    p.input(key, 2, Input::Lock(true)).unwrap();
    p.input(key, 3, MOVE).unwrap();
    assert_eq!(
        p.read(),
        [
            Enter,
            Enter,
            Locked,
            Delta(-1.25, 1.0 / 256.0),
            Delta(-1.25, 1.0 / 256.0)
        ]
    );
    pointer.release();
    assert_eq!(p.sync(), [Unlocked]);
    assert_eq!(p.input(key, 4, Input::Lock(true)), Err(InvalidInput));
    p.input(key, 4, MOVE).unwrap();
    let _replacement = p.lock(&surface, &other, Lifetime::Persistent);
    assert_eq!(p.sync(), [Delta(-1.25, 1.0 / 256.0)]);
    p.input(key, 5, Input::Lock(true)).unwrap();
    surface.destroy();
    assert!(p.sync().starts_with(&[Locked, Unlocked]));
    assert_eq!(p.provider.locked_pointer(), None);
    assert_eq!(p.input(key, 6, MOVE), Err(InvalidInput));
}

#[test]
fn regions_and_confinement_never_silently_become_locks() {
    let (mut p, surface, pointer, key) = Pair::new(false, true);
    let region = p
        .client
        .compositor
        .as_ref()
        .unwrap()
        .create_region(&p.q, ());
    let manager = p.client.constraints.as_ref().unwrap();
    let confined =
        manager.confine_pointer(&surface, &pointer, None, Lifetime::Persistent, &p.q, ());
    p.input(key, 1, Input::Focus(true)).unwrap();
    assert_eq!(p.sync(), [Enter]);
    assert_eq!(p.input(key, 2, Input::Lock(true)), Err(InvalidInput));
    p.input(key, 2, ABS).unwrap();
    confined.destroy();
    let restricted = p.client.constraints.as_ref().unwrap().lock_pointer(
        &surface,
        &pointer,
        Some(&region),
        Lifetime::Persistent,
        &p.q,
        (),
    );
    assert_eq!(p.sync(), [Absolute]);
    assert_eq!(p.provider.pointer_lock_requested(), None);
    assert_eq!(p.input(key, 3, Input::Lock(true)), Err(InvalidInput));
    restricted.destroy();
    let lock = p.lock(&surface, &pointer, Lifetime::Persistent);
    assert!(p.sync().is_empty());
    p.input(key, 3, Input::Lock(true)).unwrap();
    lock.set_region(Some(&region));
    region.destroy();
    surface.commit();
    assert_eq!(p.sync(), [Locked, Unlocked]);
    assert_eq!(p.input(key, 4, Input::Lock(true)), Err(InvalidInput));
}

#[test]
fn duplicate_constraint_is_a_seat_wide_protocol_error() {
    let (mut p, surface, pointer, _) = Pair::new(false, true);
    let other = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
    let _first = p.lock(&surface, &pointer, Lifetime::Oneshot);
    let _second = p.client.constraints.as_ref().unwrap().confine_pointer(
        &surface,
        &other,
        None,
        Lifetime::Persistent,
        &p.q,
        (),
    );
    p.conn.flush().unwrap();
    assert_eq!(p.provider.dispatch().unwrap(), Turn::ProtocolError);
    let _ = p.conn.prepare_read().unwrap().read();
    let error = p.conn.protocol_error().unwrap();
    assert_eq!(error.object_interface, "zwp_pointer_constraints_v1");
    assert_eq!(error.code, Error::AlreadyConstrained as u32);
}

#[derive(Clone, Default)]
struct Boundaries(Arc<Mutex<Vec<(WlPointer, usize)>>>);

impl Dispatch<WlPointer, Boundaries> for Client {
    fn event(
        c: &mut Self,
        pointer: &WlPointer,
        event: Pointer,
        frames: &Boundaries,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            Pointer::Frame => frames
                .0
                .lock()
                .unwrap()
                .push((pointer.clone(), c.events.len())),
            Pointer::Enter { .. } | Pointer::Leave { .. } => (),
            _ => panic!("unexpected pointer event {event:?}"),
        }
    }
}

#[test]
fn subscribed_parents_close_once_and_relock_needs_fresh_approval() {
    let (mut p, surface, _, key) = Pair::new(true, true);
    let seat = p.client.seat.as_ref().unwrap();
    let frames = Boundaries::default();
    let first = seat.get_pointer(&p.q, frames.clone());
    let second = seat.get_pointer(&p.q, frames.clone());
    let _idle = seat.get_pointer(&p.q, frames.clone());
    let manager = p.client.relative.as_ref().unwrap();
    for parent in [&first, &second, &first] {
        manager.get_relative_pointer(parent, &p.q, ());
    }
    let _lock = p.lock(&surface, &first, Lifetime::Persistent);
    assert!(p.sync().is_empty());
    p.input(key, 1, Input::Focus(true)).unwrap();
    assert_eq!(p.read(), [Enter]);
    let take = || std::mem::take(&mut *frames.0.lock().unwrap());
    assert_eq!(take().len(), 3);
    let pair = |p: &mut Pair, serial| {
        p.provider.input_relative_pair(
            Sample {
                target: key,
                serial,
                event: MOVE,
            },
            [128, -256],
        )
    };
    for (base, release) in [(2, Input::Lock(false)), (10, Input::Focus(false))] {
        assert_eq!(p.provider.pointer_lock_requested(), Some(key));
        assert!(pair(&mut p, base).is_err());
        p.input(key, base + 1, Input::Lock(true)).unwrap();
        assert_eq!(p.read(), [Locked]);
        pair(&mut p, base + 2).unwrap();
        let dual = || Dual([-1.25, 1. / 256.], [0.5, -1.]);
        assert_eq!(p.read(), [dual(), dual(), dual()]);
        assert_eq!(take(), [(first.clone(), 3), (second.clone(), 3)]);
        p.input(key, base + 3, Input::Relative { dx: 0, dy: 0 })
            .unwrap();
        assert!(p.sync().is_empty());
        assert!(take().is_empty());
        p.input(key, base + 4, release).unwrap();
        assert_eq!(p.provider.locked_pointer(), None);
        assert!(pair(&mut p, base + 5).is_err());
        if base == 2 {
            assert_eq!(p.read(), [Unlocked]);
        } else {
            assert_eq!(p.read(), [Unlocked, Leave]);
            assert_eq!(p.provider.pointer_lock_requested(), None);
            p.input(key, base + 6, Input::Focus(true)).unwrap();
            assert_eq!(p.read(), [Enter]);
            assert_eq!(p.provider.pointer_lock_requested(), Some(key));
            assert!(pair(&mut p, base + 7).is_err());
        }
    }
}
