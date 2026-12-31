use std::{
    cell::{Cell, RefCell},
    fs::{File, OpenOptions, remove_file},
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    path::Path,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
};

use cocoa_wayland_lite::{Damage, Event as SurfaceEvent, Frame, PixelFormat, Provider, Turn};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_registry::{self, WlRegistry},
        wl_shm::{self, Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::XdgWmBase,
};

#[derive(Debug, PartialEq)]
enum Event {
    Release(u32),
    Done(&'static str),
    Top,
    Configure(u32),
}

#[derive(Default)]
struct Client {
    seat: bool,
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    wm: Option<XdgWmBase>,
    formats: Vec<Format>,
    events: Vec<Event>,
}

delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WlSurface);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: XdgWmBase);
delegate_noop!(Client: wayland_protocols::xdg::shell::client::xdg_positioner::XdgPositioner);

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
                ("xdg_wm_base", 1) => c.wm = Some(registry.bind(name, version, q, ())),
                ("wl_seat", 5) => c.seat = true,
                _ => panic!("unexpected global {interface} v{version}"),
            }
        }
    }
}

impl Dispatch<WlShm, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlShm,
        event: wl_shm::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_shm::Event::Format {
            format: WEnum::Value(f),
        } = event
        {
            c.formats.push(f);
        }
    }
}

impl Dispatch<WlBuffer, ()> for Client {
    fn event(
        c: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            c.events.push(Event::Release(buffer.id().protocol_id()));
        }
    }
}

impl Dispatch<WlCallback, &'static str> for Client {
    fn event(
        c: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        tag: &&'static str,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            c.events.push(Event::Done(tag));
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Client {
    fn event(
        c: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure {
            width,
            height,
            states,
        } = event
        {
            assert_eq!((width, height, states), (0, 0, vec![]));
            c.events.push(Event::Top);
        }
    }
}

impl Dispatch<XdgSurface, ()> for Client {
    fn event(
        c: &mut Self,
        _: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            c.events.push(Event::Configure(serial));
        }
    }
}

struct Pair {
    provider: Provider,
    frames: Rc<RefCell<Vec<Frame>>>,
    conn: Connection,
    queue: EventQueue<Client>,
    q: QueueHandle<Client>,
    client: Client,
}

impl Pair {
    fn new(shell: bool) -> Self {
        Self::observe(shell, |_| {})
    }

    fn observe(shell: bool, observe: impl FnMut(&SurfaceEvent) + 'static) -> Self {
        Self::open(shell, None, false, observe)
    }

    fn open(
        shell: bool,
        gate: Option<Rc<Cell<bool>>>,
        roles: bool,
        mut observe: impl FnMut(&SurfaceEvent) + 'static,
    ) -> Self {
        let (server, client) = UnixStream::pair().unwrap();
        let frames = Rc::new(RefCell::new(Vec::new()));
        let out = frames.clone();
        let sink = move |frame| out.borrow_mut().push(frame);
        let interactive = gate.is_some();
        let mut provider = if shell {
            let receive = move |event| {
                observe(&event);
                if let SurfaceEvent::Attached(frame) = event {
                    sink(frame);
                }
            };
            if let Some(allow) = gate {
                Provider::incremental(server, move |_, _| allow.get(), receive)
            } else {
                Provider::events(server, receive)
            }
        } else {
            Provider::new(server, sink)
        }
        .unwrap();
        if roles {
            provider.enable_toplevel_events().unwrap();
        }
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue();
        let q = queue.handle();
        conn.display().get_registry(&q, ());
        let mut pair = Self {
            provider,
            frames,
            conn,
            queue,
            q,
            client: Client::default(),
        };
        // Registry, then the binds queued by the registry handler.
        assert!(pair.sync().is_empty());
        assert!(pair.sync().is_empty());
        assert_eq!(pair.client.wm.is_some(), shell);
        assert_eq!(pair.client.seat, interactive);
        assert_eq!(pair.client.formats, [Format::Argb8888, Format::Xrgb8888]);
        pair
    }

    fn surface(&self) -> WlSurface {
        self.client
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&self.q, ())
    }

    fn pool(&self, file: &File, size: i32) -> WlShmPool {
        self.client
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), size, &self.q, ())
    }

    fn buffer(&self) -> WlBuffer {
        let pool = self.pool(&file(&[1; 16]), 16);
        let buffer = pool.create_buffer(0, 2, 2, 8, Format::Xrgb8888, &self.q, ());
        pool.destroy();
        buffer
    }

    fn toplevel(&self, surface: &WlSurface) -> (XdgSurface, XdgToplevel) {
        let xdg = self
            .client
            .wm
            .as_ref()
            .unwrap()
            .get_xdg_surface(surface, &self.q, ());
        let top = xdg.get_toplevel(&self.q, ());
        (xdg, top)
    }

    fn dispatch(&mut self) -> Turn {
        self.conn.flush().unwrap();
        for _ in 0..128 {
            let turn = self.provider.dispatch().unwrap();
            if turn != Turn::More {
                return turn;
            }
        }
        panic!("provider did not yield");
    }

    fn sync(&mut self) -> Vec<Event> {
        self.conn.display().sync(&self.q, "sync");
        assert_eq!(self.dispatch(), Turn::Idle);
        self.conn.prepare_read().unwrap().read().unwrap();
        self.queue.dispatch_pending(&mut self.client).unwrap();
        assert_eq!(self.client.events.pop(), Some(Event::Done("sync")));
        std::mem::take(&mut self.client.events)
    }

    fn rejected(mut self, interface: &str, code: u32) {
        assert!(self.provider.protocol_error().is_none());
        assert_eq!(self.dispatch(), Turn::ProtocolError);
        let diagnostic = self.provider.protocol_error().unwrap();
        assert!(diagnostic.starts_with(&format!("{interface}@")));
        assert!(diagnostic.contains(&format!(" code={code}: ")));
        assert!(!diagnostic.contains(['\n', '\r']));
        let _ = self.conn.prepare_read().unwrap().read();
        let err = self.conn.protocol_error().expect("wire protocol error");
        assert_eq!((err.object_interface.as_str(), err.code), (interface, code));
        assert!(self.frames.borrow().is_empty());
        assert_eq!(self.provider.dispatch().unwrap(), Turn::ProtocolError);
    }
}

// Only the open descriptor survives; even transient files live under Cargo's target.
fn file(bytes: &[u8]) -> File {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "lite-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    remove_file(path).unwrap();
    f.write_all(bytes).unwrap();
    f
}

#[test]
fn redraw_credit_is_separate_from_buffer_release_and_never_completes_uncommitted_work() {
    let mut p = Pair::new(false);
    p.provider.pace_frames().unwrap();
    let surface = p.surface();
    let buffer = p.buffer();
    surface.attach(Some(&buffer), 0, 0);
    surface.frame(&p.q, "committed");
    surface.commit();
    surface.frame(&p.q, "next");
    assert_eq!(p.sync(), [Event::Release(buffer.id().protocol_id())]);
    let key = p.frames.borrow()[0].key;
    assert!(p.provider.pace_frames().is_err());
    assert_eq!(p.provider.waiting_frames().collect::<Vec<_>>(), [key]);
    let wrong = cocoa_wayland_lite::Key {
        generation: key.generation + 1,
        ..key
    };
    assert!(!p.provider.frame_ready(wrong).unwrap());
    assert!(p.provider.frame_ready(key).unwrap());
    assert!(!p.provider.frame_ready(key).unwrap());
    assert_eq!(p.sync(), [Event::Done("committed")]);
    surface.commit();
    assert!(p.sync().is_empty());
    assert!(p.provider.frame_ready(key).unwrap());
    assert_eq!(p.sync(), [Event::Done("next")]);
    surface.frame(&p.q, "destroyed");
    surface.commit();
    surface.destroy();
    assert!(p.sync().is_empty());
    assert!(!p.provider.frame_ready(key).unwrap());
}

#[test]
fn incremental_read_requires_matching_retained_pixels_and_queue_credit() {
    let gate = Rc::new(Cell::new(true));
    let mut p = Pair::open(true, Some(gate.clone()), false, |_| {});
    let surface = p.surface();
    let bytes: Vec<_> = (0..84).collect();
    let backing = file(&bytes);
    let pool = p.pool(&backing, 84);
    let a = pool.create_buffer(4, 4, 4, 20, Format::Argb8888, &p.q, ());
    let b = pool.create_buffer(4, 4, 4, 20, Format::Xrgb8888, &p.q, ());
    let draw = |p: &mut Pair, buf: &WlBuffer, packed: bool| {
        surface.attach(Some(buf), 0, 0);
        surface.damage_buffer(1, 1, 2, 2);
        surface.commit();
        assert_eq!(p.sync(), [Event::Release(buf.id().protocol_id())]);
        let f = p.frames.borrow_mut().pop().unwrap();
        assert_eq!(f.packed_damage, packed);
        if packed {
            assert_eq!(f.pixels, [&bytes[28..36], &bytes[48..56]].concat());
        } else {
            assert_eq!(
                f.pixels,
                [
                    &bytes[4..20],
                    &bytes[24..40],
                    &bytes[44..60],
                    &bytes[64..80]
                ]
                .concat()
            );
        }
    };
    draw(&mut p, &a, false);
    draw(&mut p, &a, true);
    gate.set(false);
    draw(&mut p, &a, false);
    gate.set(true);
    draw(&mut p, &b, false);
    draw(&mut p, &b, true);
    surface.attach(None, 0, 0);
    surface.commit();
    assert!(p.sync().is_empty());
    draw(&mut p, &b, false);

    // The requested rectangle still fits, but the advertised pool no longer does.
    backing.set_len(60).unwrap();
    surface.attach(Some(&b), 0, 0);
    surface.damage_buffer(1, 1, 2, 2);
    surface.commit();
    p.rejected("wl_shm", wl_shm::Error::InvalidFd as u32);
}

#[test]
fn shm_fd_damage_commit_release_and_disconnect() {
    let mut p = Pair::new(false);
    let surface = p.surface();
    let bytes: Vec<_> = (0..84).collect();
    let mut backing = file(&bytes);
    let pool = p.pool(&backing, 4);
    pool.resize(84);
    let buffer = pool.create_buffer(4, 4, 4, 20, Format::Argb8888, &p.q, ());
    pool.destroy();
    let replaced = p.buffer();
    surface.attach(Some(&replaced), 0, 0);
    surface.attach(Some(&buffer), 0, 0);
    surface.damage(-1, 1, 2, i32::MAX);
    surface.damage_buffer(2, 1, 1, 1);
    surface.set_buffer_scale(2);
    surface.frame(&p.q, "one");
    surface.frame(&p.q, "two");
    assert!(p.sync().is_empty());
    assert!(p.frames.borrow().is_empty());

    surface.commit();
    let id = buffer.id().protocol_id();
    assert_eq!(
        p.sync(),
        [Event::Release(id), Event::Done("one"), Event::Done("two")]
    );
    assert_eq!(p.frames.borrow().len(), 1);
    let frame = p.frames.borrow_mut().pop().unwrap();
    assert_eq!(frame.surface_id, surface.id().protocol_id());
    assert_eq!((frame.width, frame.height, frame.scale), (4, 4, 2));
    assert_eq!(frame.format, PixelFormat::Argb8888);
    assert_eq!(
        frame.damage,
        Some(Damage {
            x: 0,
            y: 1,
            width: 3,
            height: 3
        })
    );
    // The server must not move the shared file cursor or retain borrowed pixels.
    assert_eq!(std::io::Seek::stream_position(&mut backing).unwrap(), 84);
    std::os::unix::fs::FileExt::write_all_at(&backing, &[255; 84], 0).unwrap();
    let expected: Vec<_> = bytes[4..]
        .as_chunks::<20>()
        .0
        .iter()
        .flat_map(|r| &r[..16])
        .copied()
        .collect();
    assert_eq!(frame.pixels, expected);

    surface.frame(&p.q, "empty");
    surface.commit();
    assert_eq!(p.sync(), [Event::Done("empty")]);
    assert!(p.frames.borrow().is_empty());
    surface.attach(Some(&buffer), 0, 0);
    surface.commit();
    assert_eq!(p.sync(), [Event::Release(id)]);
    let reused = p.frames.borrow_mut().pop().unwrap();
    assert_eq!(reused.pixels, vec![255; 64]);
    assert_eq!((reused.damage, reused.scale), (None, 2));

    // An unfinished attachment and callback must not turn into a final frame on EOF.
    surface.attach(Some(&buffer), 0, 0);
    surface.frame(&p.q, "unfinished");
    assert!(p.sync().is_empty());
    let Pair {
        mut provider,
        frames,
        ..
    } = p;
    drop(p.conn);
    drop(p.queue);
    drop(p.q);
    drop(p.client);
    assert_eq!(provider.dispatch().unwrap(), Turn::Disconnected);
    assert_eq!(provider.dispatch().unwrap(), Turn::Disconnected);
    assert!(frames.borrow().is_empty());
}

#[test]
fn rotated_damage_survives_a_dispatch_budget_boundary() {
    let mut p = Pair::new(false);
    let surface = p.surface();
    let pool = p.pool(&file(&[0; 96]), 96);
    let buffer = pool.create_buffer(0, 4, 6, 16, Format::Argb8888, &p.q, ());
    surface.attach(Some(&buffer), 0, 0);
    for _ in 0..96 {
        surface.damage(0, 0, 1, 1);
    }
    surface.set_buffer_scale(2);
    surface.set_buffer_transform(wayland_client::protocol::wl_output::Transform::_90);
    surface.commit();
    p.conn.flush().unwrap();
    assert_eq!(p.provider.dispatch().unwrap(), Turn::More);
    assert!(p.frames.borrow().is_empty());
    assert_eq!(p.sync(), [Event::Release(buffer.id().protocol_id())]);
    let frame = p.frames.borrow_mut().pop().unwrap();
    assert_eq!(frame.transform.quarter_turns, 1);
    assert!(!frame.transform.flipped);
    assert_eq!(
        frame.damage,
        Some(Damage {
            x: 0,
            y: 4,
            width: 2,
            height: 2
        })
    );
}

fn serial(events: &[Event]) -> u32 {
    let [Event::Top, Event::Configure(serial)] = events else {
        panic!("expected toplevel then xdg_surface.configure: {events:?}");
    };
    assert_ne!(*serial, 0);
    *serial
}

#[test]
fn toplevel_hint_is_emitted_once_for_only_the_assigned_surface() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let out = log.clone();
    let mut p = Pair::open(true, None, true, move |e| {
        let item = match e {
            SurfaceEvent::Created(k) => (*k, false),
            SurfaceEvent::Toplevel(k) => (*k, true),
            _ => return,
        };
        out.borrow_mut().push(item);
    });
    assert!(p.provider.enable_toplevel_events().is_err());
    let _other = p.surface();
    let window = p.surface();
    let _role = p.toplevel(&window);
    window.commit();
    p.sync();
    let [(a, false), (b, false), (declared, true)] = log.borrow()[..] else {
        panic!("wrong role order");
    };
    assert_ne!(a, b);
    assert_eq!(b, declared);
}

#[test]
fn toplevel_ack_map_unmap_and_reconfigure() {
    let mut p = Pair::new(true);
    let surface = p.surface();
    let (xdg, top) = p.toplevel(&surface);
    top.set_title("offscreen".into());
    assert!(p.sync().is_empty());
    surface.commit();
    let initial = serial(&p.sync());
    assert!(p.frames.borrow().is_empty());
    xdg.ack_configure(initial);
    let buffer = p.buffer();
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(1, 0, i32::MAX, 1);
    surface.frame(&p.q, "mapped");
    surface.commit();
    assert_eq!(
        p.sync(),
        [
            Event::Release(buffer.id().protocol_id()),
            Event::Done("mapped")
        ]
    );
    let frame = p.frames.borrow_mut().pop().unwrap();
    assert_eq!(frame.format, PixelFormat::Xrgb8888);
    assert_eq!(
        frame.damage,
        Some(Damage {
            x: 1,
            y: 0,
            width: 1,
            height: 1
        })
    );

    surface.attach(None, 0, 0);
    surface.commit();
    assert!(p.sync().is_empty());
    surface.commit();
    let second = serial(&p.sync());
    assert_ne!(initial, second);
    xdg.ack_configure(second);
    surface.attach(Some(&buffer), 0, 0);
    surface.commit();
    assert_eq!(p.sync(), [Event::Release(buffer.id().protocol_id())]);
    assert_eq!(p.frames.borrow().len(), 1);
    surface.attach(Some(&buffer), 0, 0);
    top.destroy();
    xdg.destroy();
    surface.commit();
    buffer.destroy();
    surface.destroy();
    p.client.wm.as_ref().unwrap().destroy();
    assert!(p.sync().is_empty());
    assert_eq!(p.frames.borrow().len(), 1);
}

#[test]
fn lifecycle_survives_role_loss_and_object_number_reuse() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let out = events.clone();
    let mut p = Pair::observe(true, move |event| {
        use SurfaceEvent::*;
        out.borrow_mut().push(match event {
            Created(key) => (*key, "create"),
            Toplevel(_) | Popup { .. } => panic!("role reporting must be explicitly enabled"),
            Compared(_) => panic!("band capture must be explicitly enabled"),
            Attached(frame) => (frame.key, "attach"),
            Geometry {
                key,
                scale: 2,
                transform,
            } if transform.flipped => (*key, "change"),
            Geometry { .. } => panic!("unexpected geometry"),
            Detached(key) => (*key, "detach"),
            Destroyed(key) => (*key, "destroy"),
        });
    });
    let window = p.surface();
    let (xdg, top) = p.toplevel(&window);
    window.commit();
    xdg.ack_configure(serial(&p.sync()));
    let buffer = p.buffer();
    window.attach(Some(&buffer), 0, 0);
    window.commit();
    window.set_buffer_scale(2);
    window.set_buffer_transform(wayland_client::protocol::wl_output::Transform::Flipped90);
    window.commit();
    window.commit();
    top.destroy();
    xdg.destroy();
    window.destroy();
    p.sync();
    let key = p.frames.borrow_mut().pop().unwrap().key;
    assert_eq!(key.id, u64::from(window.id().protocol_id()));
    assert_eq!(
        *events.borrow(),
        ["create", "attach", "change", "detach", "destroy"].map(|name| (key, name))
    );
    let windows: Vec<_> = (0..8).map(|_| p.surface()).collect();
    let new = windows
        .iter()
        .find(|s| u64::from(s.id().protocol_id()) == key.id)
        .unwrap();
    new.attach(Some(&buffer), 0, 0);
    new.commit();
    new.attach(None, 0, 0);
    new.commit();
    new.attach(None, 0, 0);
    new.commit();
    p.sync();
    let other = p.frames.borrow_mut().pop().unwrap().key;
    assert_eq!(key.id, other.id);
    assert!(other.generation > key.generation);
    assert_eq!(
        &events.borrow()[13..],
        &[(other, "attach"), (other, "detach")]
    );
}

#[test]
fn rejects_short_pool_and_truncation_after_attach() {
    let p = Pair::new(false);
    p.pool(&file(&[0; 15]), 16);
    p.rejected("wl_shm", wl_shm::Error::InvalidFd as u32);

    let mut p = Pair::new(false);
    let surface = p.surface();
    let backing = file(&[0; 16]);
    let pool = p.pool(&backing, 16);
    let buffer = pool.create_buffer(0, 2, 2, 8, Format::Xrgb8888, &p.q, ());
    pool.destroy();
    surface.attach(Some(&buffer), 0, 0);
    surface.frame(&p.q, "invalid");
    assert!(p.sync().is_empty());
    backing.set_len(5).unwrap();
    surface.commit();
    p.rejected("wl_shm", wl_shm::Error::InvalidFd as u32);
}

#[test]
fn rejects_invalid_buffer_layouts_formats_and_resize() {
    for (offset, width, height, stride) in [
        (-1, 1, 1, 4),
        (0, 0, 1, 4),
        (0, 1, -1, 4),
        (0, 2, 2, 4),
        (1, 2, 2, 8),
        (0, 1, 1, -4),
        (i32::MAX, 1, 2, i32::MAX),
        (0, i32::MAX, i32::MAX, i32::MAX),
    ] {
        let p = Pair::new(false);
        let pool = p.pool(&file(&[0; 16]), 16);
        pool.create_buffer(offset, width, height, stride, Format::Argb8888, &p.q, ());
        p.rejected("wl_shm", wl_shm::Error::InvalidStride as u32);
    }
    let p = Pair::new(false);
    let pool = p.pool(&file(&[0; 16]), 16);
    pool.create_buffer(0, 1, 1, 4, Format::Rgb565, &p.q, ());
    p.rejected("wl_shm", wl_shm::Error::InvalidFormat as u32);

    let p = Pair::new(false);
    p.pool(&file(&[0; 16]), 16).resize(8);
    p.rejected("wl_shm", wl_shm::Error::InvalidStride as u32);

    let p = Pair::new(false);
    p.pool(&file(&[0; 16]), 16).resize(32);
    p.rejected("wl_shm", wl_shm::Error::InvalidFd as u32);
}

#[test]
fn scroll_pool_is_an_address_range_not_a_frame_allocation() {
    use std::os::unix::fs::FileExt;
    const SIZE: i32 = 512 << 20;
    let backing = file(&[]);
    backing.set_len(SIZE as u64).unwrap();
    let mut p = Pair::new(false);
    let surface = p.surface();
    let pool = p.pool(&backing, SIZE);
    for (offset, pixel) in [(SIZE / 4, 0x15), (SIZE - 16, 0xf3)] {
        backing.write_all_at(&[pixel; 16], offset as u64).unwrap();
        let buffer = pool.create_buffer(offset, 2, 2, 8, Format::Xrgb8888, &p.q, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, 2, 2);
        surface.commit();
        assert_eq!(p.sync(), [Event::Release(buffer.id().protocol_id())]);
        assert_eq!(p.frames.borrow_mut().pop().unwrap().pixels, [pixel; 16]);
        buffer.destroy();
    }
    backing.set_len(SIZE as u64 + 1).unwrap();
    pool.resize(SIZE + 1);
    p.rejected("wl_shm", wl_shm::Error::InvalidStride as u32);
}

#[test]
fn rejects_oversized_frame_even_when_pool_is_large_enough() {
    let p = Pair::new(false);
    let backing = file(&[]);
    let size = 4096 * 4097 * 4;
    assert!(size as usize > cocoa_wayland_lite::MAX_FRAME_BYTES);
    backing.set_len(size as u64).unwrap();
    let pool = p.pool(&backing, size);
    pool.create_buffer(0, 4096, 4097, 4096 * 4, Format::Argb8888, &p.q, ());
    p.rejected("wl_shm", wl_shm::Error::InvalidStride as u32);
}

#[test]
fn rejects_invalid_scales_and_bounds_callback_backlog() {
    let p = Pair::new(false);
    p.surface().set_buffer_scale(0);
    p.rejected("wl_surface", 0);

    let p = Pair::new(false);
    let surface = p.surface();
    surface.set_buffer_scale(3);
    surface.attach(Some(&p.buffer()), 0, 0);
    surface.commit();
    p.rejected("wl_surface", 2);

    let p = Pair::new(false);
    let surface = p.surface();
    for _ in 0..65 {
        surface.frame(&p.q, "pending");
    }
    p.rejected("wl_display", 2);
}

#[test]
fn rejects_duplicate_shell_objects_and_unsupported_positioner() {
    let p = Pair::new(true);
    let surface = p.surface();
    let wm = p.client.wm.as_ref().unwrap();
    wm.get_xdg_surface(&surface, &p.q, ());
    wm.get_xdg_surface(&surface, &p.q, ());
    p.rejected("xdg_wm_base", 0);

    let p = Pair::new(true);
    let (xdg, _) = p.toplevel(&p.surface());
    xdg.get_toplevel(&p.q, ());
    p.rejected("xdg_surface", xdg_surface::Error::AlreadyConstructed as u32);

    let p = Pair::new(true);
    p.client.wm.as_ref().unwrap().create_positioner(&p.q, ());
    p.rejected("xdg_wm_base", 5);
}

#[test]
fn rejects_unacknowledged_buffers_and_bad_serials() {
    let mut p = Pair::new(true);
    let surface = p.surface();
    p.toplevel(&surface);
    surface.commit();
    serial(&p.sync());
    surface.attach(Some(&p.buffer()), 0, 0);
    surface.commit();
    p.rejected("xdg_surface", xdg_surface::Error::UnconfiguredBuffer as u32);

    for duplicate in [false, true] {
        let mut p = Pair::new(true);
        let surface = p.surface();
        let (xdg, _) = p.toplevel(&surface);
        surface.commit();
        let s = serial(&p.sync());
        if duplicate {
            xdg.ack_configure(s);
            xdg.ack_configure(s);
        } else {
            xdg.ack_configure(s + 1);
        }
        p.rejected("xdg_surface", xdg_surface::Error::InvalidSerial as u32);
    }
}
