use std::{
    fs::File,
    io::{self, Write},
    os::{fd::AsFd, unix::fs::FileExt},
};

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_pointer::{ButtonState, Event as Wire, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::{self, Capability, WlSeat},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::XdgWmBase,
};

const WIDTH: i32 = 640;
const HEIGHT: i32 = 360;
const STRIDE: i32 = WIDTH * 4;

#[derive(Default)]
struct Client {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    wm: Option<XdgWmBase>,
    seat: Option<WlSeat>,
    pointer: Option<WlPointer>,
    top_configured: bool,
    configured: bool,
    input: Option<Wire>,
    pointer_frame: bool,
    buffer_busy: bool,
    callback: Option<u64>,
}

delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WlSurface);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: XdgWmBase);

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
                ("wl_seat", 5) => c.seat = Some(registry.bind(name, version, q, ())),
                _ => panic!("unexpected global {interface} v{version}"),
            }
        }
    }
}

impl Dispatch<WlSeat, ()> for Client {
    fn event(
        c: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match event {
            wl_seat::Event::Capabilities { capabilities } => {
                assert_eq!(capabilities, WEnum::Value(Capability::Pointer));
                assert!(c.pointer.is_none());
                c.pointer = Some(seat.get_pointer(q, ()));
            }
            wl_seat::Event::Name { name } => assert!(!name.is_empty()),
            _ => panic!("unexpected seat event"),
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
        assert!(
            matches!(event, xdg_toplevel::Event::Configure { width: 0, height: 0, states } if states.is_empty())
        );
        assert!(!c.top_configured);
        c.top_configured = true;
    }
}

impl Dispatch<XdgSurface, ()> for Client {
    fn event(
        c: &mut Self,
        surface: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let xdg_surface::Event::Configure { serial } = event else {
            panic!("expected xdg_surface.configure");
        };
        assert!(c.top_configured && !c.configured && serial != 0);
        surface.ack_configure(serial);
        c.configured = true;
    }
}

impl Dispatch<WlPointer, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlPointer,
        event: Wire,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // A v5 pointer frame can arrive in a different read from its event.
        if matches!(event, Wire::Frame) {
            assert!(c.input.is_some() && !c.pointer_frame);
            c.pointer_frame = true;
        } else {
            assert!(c.input.replace(event).is_none());
        }
    }
}

impl Dispatch<WlBuffer, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        assert!(matches!(event, wl_buffer::Event::Release) && c.buffer_busy);
        c.buffer_busy = false;
    }
}

impl Dispatch<WlCallback, u64> for Client {
    fn event(
        c: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        receipt: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        assert!(matches!(event, wl_callback::Event::Done { .. }));
        assert_eq!(c.callback.take(), Some(*receipt));
    }
}

pub fn run() {
    assert_eq!(rustix::process::getuid().as_raw(), 65534);
    assert_eq!(rustix::process::geteuid().as_raw(), 65534);
    let socket = std::env::var("WAYLAND_SOCKET")
        .unwrap()
        .parse::<i32>()
        .unwrap();
    assert!(socket == 0 || socket > 2);
    let conn = Connection::connect_to_env().unwrap();
    let mut queue = conn.new_event_queue::<Client>();
    let q = queue.handle();
    let mut c = Client::default();
    conn.display().get_registry(&q, ());
    queue.roundtrip(&mut c).unwrap();

    let surface = c.compositor.take().unwrap().create_surface(&q, ());
    let wm = c.wm.take().unwrap();
    let xdg = wm.get_xdg_surface(&surface, &q, ());
    let top = xdg.get_toplevel(&q, ());
    surface.commit();
    queue.roundtrip(&mut c).unwrap();
    assert!(c.configured);
    let pointer = c.pointer.take().unwrap();

    // Extending a fresh memfd gives the initial all-zero frame.
    let file = File::from(memfd_create(c"bridge", MemfdFlags::CLOEXEC).unwrap());
    let size = STRIDE * HEIGHT;
    file.set_len(size as u64).unwrap();
    let shm = c.shm.take().unwrap();
    let pool = shm.create_pool(file.as_fd(), size, &q, ());
    let buffer = pool.create_buffer(0, WIDTH, HEIGHT, STRIDE, Format::Xrgb8888, &q, ());
    pool.destroy();
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, WIDTH, HEIGHT);
    c.buffer_busy = true;
    surface.commit();

    let mut out = io::stdout().lock();
    let mut last_serial = 0;
    for receipt in 1u64..=204 {
        while !c.pointer_frame {
            queue.blocking_dispatch(&mut c).unwrap();
        }
        c.pointer_frame = false;
        match c.input.take().unwrap() {
            Wire::Enter {
                serial,
                surface: target,
                surface_x,
                surface_y,
            } if receipt == 1 => {
                assert_eq!(target, surface);
                assert_eq!((surface_x, surface_y), (0.0, 0.0));
                assert_ne!(serial, 0);
                last_serial = serial;
                pointer.set_cursor(serial, None, 0, 0);
                conn.flush().unwrap();
            }
            Wire::Button {
                serial,
                button: 0x110,
                state,
                ..
            } => {
                let expected = match receipt {
                    2 => ButtonState::Pressed,
                    203 => ButtonState::Released,
                    _ => panic!("unexpected button at receipt {receipt}"),
                };
                assert_eq!(state, WEnum::Value(expected));
                assert!(serial > last_serial);
                last_serial = serial;
            }
            Wire::Motion {
                surface_x,
                surface_y,
                ..
            } if (3..=202).contains(&receipt) => {
                let n = (receipt - 2) as i32;
                assert_eq!((surface_x, surface_y), (f64::from(2 * n), f64::from(n)));
                // The first motion may precede dispatch of the initial release.
                while c.buffer_busy {
                    queue.blocking_dispatch(&mut c).unwrap();
                }
                file.write_all_at(&[n as u8; STRIDE as usize], (n * STRIDE) as u64)
                    .unwrap();
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(0, n, WIDTH, 1);
                surface.frame(&q, receipt);
                c.callback = Some(receipt);
                c.buffer_busy = true;
                surface.commit();
                while c.buffer_busy || c.callback.is_some() {
                    queue.blocking_dispatch(&mut c).unwrap();
                }
            }
            Wire::Leave {
                serial,
                surface: target,
            } if receipt == 204 => {
                assert_eq!(target, surface);
                assert!(serial > last_serial);
            }
            event => panic!("unexpected pointer event at receipt {receipt}: {event:?}"),
        }
        assert!(c.input.is_none());
        out.write_all(&receipt.to_le_bytes()).unwrap();
        out.flush().unwrap();
    }

    surface.attach(None, 0, 0);
    surface.commit();
    pointer.release();
    c.seat.take().unwrap().release();
    top.destroy();
    xdg.destroy();
    surface.destroy();
    buffer.destroy();
    wm.destroy();
    queue.roundtrip(&mut c).unwrap();
    assert!(c.input.is_none() && !c.buffer_busy && c.callback.is_none());
}
