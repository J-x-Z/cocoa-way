use super::{MOVES, ROUNDS};
use std::{fs::File, os::fd::AsFd};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_pointer::{ButtonState, Event as Pointer, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{
        wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1 as ShapeDevice},
        wp_cursor_shape_manager_v1::WpCursorShapeManagerV1 as ShapeManager,
    },
    pointer_constraints::zv1::client::{
        zwp_locked_pointer_v1::{Event as LockEvent, ZwpLockedPointerV1 as Lock},
        zwp_pointer_constraints_v1::{Lifetime, ZwpPointerConstraintsV1 as Manager},
    },
    relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1 as RelativeManager,
        zwp_relative_pointer_v1::{Event as Motion, ZwpRelativePointerV1 as Relative},
    },
};

struct Client {
    shape: ShapeDevice,
    entered: bool,
    active: bool,
    moves: usize,
    buttons: usize,
    finished: usize,
}

impl Dispatch<WlRegistry, GlobalListContents> for Client {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WlSurface);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: ignore WlBuffer);
delegate_noop!(Client: ignore WlSeat);
delegate_noop!(Client: RelativeManager);
delegate_noop!(Client: Manager);
delegate_noop!(Client: ShapeManager);
delegate_noop!(Client: ShapeDevice);

impl Dispatch<WlPointer, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlPointer,
        event: Pointer,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            Pointer::Enter { serial, .. } => {
                assert!(!c.entered && !c.active);
                c.entered = true;
                c.moves = 0;
                c.buttons = 0;
                c.shape.set_shape(serial, Shape::Pointer);
            }
            Pointer::Button { button, state, .. } => {
                assert!(c.active && c.moves == MOVES);
                assert_eq!(button, 0x110);
                let expected = if c.buttons == 0 {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                };
                assert_eq!(state, WEnum::Value(expected));
                c.buttons += 1;
            }
            Pointer::Leave { .. } => {
                assert!(c.entered && !c.active && c.buttons == 2);
                c.entered = false;
                c.finished += 1;
            }
            Pointer::Frame => (),
            other => panic!("unexpected motion while locked: {other:?}"),
        }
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
        match event {
            LockEvent::Locked => assert!(c.entered && !c.active && c.moves == 0),
            LockEvent::Unlocked => assert!(c.active && c.moves == MOVES && c.buttons == 2),
            _ => panic!("unexpected lock message"),
        }
        c.active = !c.active;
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
            dx,
            dy,
            dx_unaccel,
            dy_unaccel,
            ..
        } = event
        else {
            panic!("missing delta")
        };
        assert!(c.active && c.moves < MOVES);
        if matches!(c.finished % 4, 1 | 2) {
            assert_eq!(
                (dx_unaccel, dy_unaccel),
                (-0.5, 2.0 + c.moves as f64 / 256.0)
            );
        } else {
            assert_eq!((dx, dy), (dx_unaccel, dy_unaccel));
        }
        assert_eq!((dx, dy), (1.0 + c.moves as f64 / 256.0, -2.0));
        c.moves += 1;
    }
}

pub fn run() {
    let conn = Connection::connect_to_env().unwrap();
    let (globals, mut events) = registry_queue_init::<Client>(&conn).unwrap();
    let q = events.handle();
    let seat: WlSeat = globals.bind(&q, 5..=5, ()).unwrap();
    let shm: WlShm = globals.bind(&q, 1..=1, ()).unwrap();
    let compositor: WlCompositor = globals.bind(&q, 4..=4, ()).unwrap();
    let shapes: ShapeManager = globals.bind(&q, 1..=1, ()).unwrap();
    let locks: Manager = globals.bind(&q, 1..=1, ()).unwrap();
    let rel: RelativeManager = globals.bind(&q, 1..=1, ()).unwrap();
    let pointer = seat.get_pointer(&q, ());
    let surface = compositor.create_surface(&q, ());
    let shape = shapes.get_pointer(&pointer, &q, ());
    let _relative = rel.get_relative_pointer(&pointer, &q, ());
    let _lock = locks.lock_pointer(&surface, &pointer, None, Lifetime::Persistent, &q, ());
    // Fixed read-only backing, no filesystem writes in the guest.
    let file = File::open("/pointer-client").unwrap();
    let pool = shm.create_pool(file.as_fd(), 256, &q, ());
    let buffer = pool.create_buffer(0, 8, 8, 32, Format::Xrgb8888, &q, ());
    pool.destroy();
    surface.attach(Some(&buffer), 0, 0);
    surface.commit();
    buffer.destroy();
    let mut state = Client {
        shape,
        entered: false,
        active: false,
        moves: 0,
        buttons: 0,
        finished: 0,
    };
    while state.finished < ROUNDS {
        events.blocking_dispatch(&mut state).unwrap();
    }
    assert!(!state.entered && !state.active);
    println!(
        "CW_POINTER_CLIENT {} {} {}",
        state.finished,
        state.finished * MOVES,
        state.finished * 2
    );
}
