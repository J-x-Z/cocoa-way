use std::{
    fs::File,
    io::ErrorKind,
    os::{fd::AsFd, unix::net::UnixStream},
};

use cocoa_wayland_lite::{OutputConfig, Provider, Turn};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::WlCallback,
        wl_compositor::WlCompositor,
        wl_output::{self, Mode, Subpixel, Transform, WlOutput},
        wl_registry::{self, WlRegistry},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::{self, WlSurface},
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::XdgToplevel,
    xdg_wm_base::XdgWmBase,
};

const HIDPI: OutputConfig = OutputConfig {
    width: 3456,
    height: 2234,
    scale: 2,
    refresh_millihz: 119_880,
};

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Geometry,
    Mode(i32, i32, i32),
    Scale(i32),
    Name,
    Description,
    Done,
    Enter(u32, u32),
    Leave(u32, u32),
}

#[derive(Default)]
struct Client {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    wm: Option<XdgWmBase>,
    output: Option<u32>,
    seen: Vec<Seen>,
}

delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: ignore WlBuffer);
delegate_noop!(Client: ignore WlCallback);
delegate_noop!(Client: XdgWmBase);
delegate_noop!(Client: ignore XdgToplevel);

impl Dispatch<WlRegistry, ()> for Client {
    fn event(
        c: &mut Self,
        reg: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            panic!("unexpected global removal")
        };
        match (interface.as_str(), version) {
            ("wl_compositor", 4) => c.compositor = Some(reg.bind(name, version, q, ())),
            ("wl_shm", 1) => c.shm = Some(reg.bind(name, version, q, ())),
            ("xdg_wm_base", 1) => c.wm = Some(reg.bind(name, version, q, ())),
            ("wl_output", 4) => assert!(c.output.replace(name).is_none()),
            _ => panic!("unexpected {interface} v{version}"),
        }
    }
}

impl Dispatch<WlOutput, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_output::Event;
        c.seen.push(match event {
            Event::Geometry {
                x,
                y,
                physical_width,
                physical_height,
                subpixel,
                make,
                model,
                transform,
            } => {
                assert_eq!((x, y, physical_width, physical_height), (0, 0, 0, 0));
                assert_eq!(subpixel, WEnum::Value(Subpixel::Unknown));
                assert_eq!(transform, WEnum::Value(Transform::Normal));
                assert!(!make.is_empty() && !model.is_empty());
                Seen::Geometry
            }
            Event::Mode {
                flags,
                width,
                height,
                refresh,
            } => {
                assert_eq!(flags, WEnum::Value(Mode::Current | Mode::Preferred));
                Seen::Mode(width, height, refresh)
            }
            Event::Scale { factor } => Seen::Scale(factor),
            Event::Name { name } => {
                assert_eq!(name, "CW-1");
                Seen::Name
            }
            Event::Description { description } => {
                assert!(!description.is_empty());
                Seen::Description
            }
            Event::Done => Seen::Done,
            _ => panic!("unexpected output event"),
        });
    }
}

impl Dispatch<WlSurface, ()> for Client {
    fn event(
        c: &mut Self,
        surface: &WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = surface.id().protocol_id();
        c.seen.push(match event {
            wl_surface::Event::Enter { output } => Seen::Enter(id, output.id().protocol_id()),
            wl_surface::Event::Leave { output } => Seen::Leave(id, output.id().protocol_id()),
            _ => panic!("unexpected surface event"),
        });
    }
}

impl Dispatch<XdgSurface, ()> for Client {
    fn event(
        _: &mut Self,
        surface: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
        }
    }
}

struct Pair {
    provider: Provider,
    conn: Connection,
    queue: EventQueue<Client>,
    client: Client,
    registry: WlRegistry,
}

impl Pair {
    fn new(config: Option<OutputConfig>) -> Self {
        let (server, client) = UnixStream::pair().unwrap();
        let mut provider = Provider::events(server, |_| {}).unwrap();
        if let Some(config) = config {
            provider.enable_output(config).unwrap();
        }
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue();
        let registry = conn.display().get_registry(&queue.handle(), ());
        let mut p = Self {
            provider,
            conn,
            queue,
            registry,
            client: Client::default(),
        };
        assert!(p.sync().is_empty());
        assert_eq!(p.client.output.is_some(), config.is_some());
        p
    }

    fn dispatch(&mut self) -> Turn {
        self.conn.flush().unwrap();
        for _ in 0..32 {
            let turn = self.provider.dispatch().unwrap();
            if turn != Turn::More {
                return turn;
            }
        }
        panic!("provider did not yield")
    }

    fn sync(&mut self) -> Vec<Seen> {
        self.conn.display().sync(&self.queue.handle(), ());
        assert_eq!(self.dispatch(), Turn::Idle);
        self.conn.prepare_read().unwrap().read().unwrap();
        self.queue.dispatch_pending(&mut self.client).unwrap();
        std::mem::take(&mut self.client.seen)
    }

    fn bind(&self, version: u32) -> WlOutput {
        self.registry.bind(
            self.client.output.unwrap(),
            version,
            &self.queue.handle(),
            (),
        )
    }

    fn surface(&self) -> WlSurface {
        self.client
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&self.queue.handle(), ())
    }

    fn map(&self, surface: &WlSurface) {
        // Reuse a readable file for the 8x8 SHM buffer, without a temp file.
        let file = File::open(std::env::current_exe().unwrap()).unwrap();
        let q = self.queue.handle();
        let pool = self
            .client
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), 256, &q, ());
        let buffer = pool.create_buffer(0, 8, 8, 32, Format::Xrgb8888, &q, ());
        pool.destroy();
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        buffer.destroy();
    }
}

#[test]
fn opt_in_is_validated_and_must_precede_dispatch() {
    let mut p = Pair::new(None);
    let surface = p.surface();
    p.map(&surface);
    assert!(p.sync().is_empty());
    assert_eq!(
        p.provider.enable_output(HIDPI).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );

    let (server, client) = UnixStream::pair().unwrap();
    let mut provider = Provider::new(server, |_| {}).unwrap();
    for bad in [
        OutputConfig { width: 0, ..HIDPI },
        OutputConfig { height: 0, ..HIDPI },
        OutputConfig {
            refresh_millihz: 0,
            ..HIDPI
        },
        OutputConfig { scale: 0, ..HIDPI },
        OutputConfig {
            scale: 1 + HIDPI.height,
            ..HIDPI
        },
        OutputConfig {
            width: u32::MAX,
            ..HIDPI
        },
        OutputConfig {
            refresh_millihz: u32::MAX,
            ..HIDPI
        },
    ] {
        assert_eq!(
            provider.enable_output(bad).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    provider.enable_output(HIDPI).unwrap();
    assert_eq!(
        provider.enable_output(HIDPI).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    drop(client);
    assert_eq!(provider.dispatch().unwrap(), Turn::Disconnected);
    assert_eq!(
        provider.enable_output(HIDPI).unwrap_err().kind(),
        ErrorKind::NotConnected
    );
}

#[test]
fn versioned_metadata_uses_the_supplied_pixel_mode_and_millihertz() {
    use Seen::*;
    for config in [
        HIDPI,
        OutputConfig {
            width: 1920,
            height: 1080,
            scale: 1,
            refresh_millihz: 59_940,
        },
    ] {
        let mut p = Pair::new(Some(config));
        for version in 1..=4 {
            let output = p.bind(version);
            let mut expected = vec![
                Geometry,
                Mode(
                    config.width as i32,
                    config.height as i32,
                    config.refresh_millihz as i32,
                ),
            ];
            if version >= 2 {
                expected.push(Scale(config.scale as i32));
                if version == 4 {
                    expected.extend([Name, Description]);
                }
                expected.push(Done);
            }
            assert_eq!(p.sync(), expected, "wl_output v{version}");
            if version >= 3 {
                output.release();
            }
        }
    }
}

#[test]
fn only_map_transitions_notify_live_bindings() {
    use Seen::*;
    let mut p = Pair::new(Some(HIDPI));
    let a = p.bind(4);
    let aid = a.id().protocol_id();
    let surface = p.surface();
    let sid = surface.id().protocol_id();
    surface.commit();
    assert_eq!(
        p.sync(),
        [
            Geometry,
            Mode(3456, 2234, 119_880),
            Scale(2),
            Name,
            Description,
            Done
        ]
    );
    p.map(&surface);
    surface.set_buffer_scale(2);
    surface.commit();
    p.map(&surface);
    assert_eq!(p.sync(), [Enter(sid, aid)]);
    let b = p.bind(3);
    let bid = b.id().protocol_id();
    assert_eq!(
        p.sync(),
        [
            Geometry,
            Mode(3456, 2234, 119_880),
            Scale(2),
            Done,
            Enter(sid, bid)
        ]
    );

    surface.attach(None, 0, 0);
    surface.commit();
    surface.commit();
    p.map(&surface);
    assert_eq!(
        p.sync(),
        [
            Leave(sid, aid),
            Leave(sid, bid),
            Enter(sid, aid),
            Enter(sid, bid)
        ]
    );
    a.release();
    surface.attach(None, 0, 0);
    surface.commit();
    assert_eq!(p.sync(), [Leave(sid, bid)]);
    b.release();
    p.map(&surface);
    assert!(p.sync().is_empty());
    let rebound = p.bind(1);
    assert_eq!(
        p.sync(),
        [
            Geometry,
            Mode(3456, 2234, 119_880),
            Enter(sid, rebound.id().protocol_id())
        ]
    );
    surface.destroy();
    p.bind(1);
    assert_eq!(p.sync(), [Geometry, Mode(3456, 2234, 119_880)]);
}

#[test]
fn destroying_a_mapped_toplevel_leaves_without_another_commit() {
    let mut p = Pair::new(Some(HIDPI));
    let surface = p.surface();
    let q = p.queue.handle();
    let xdg = p
        .client
        .wm
        .as_ref()
        .unwrap()
        .get_xdg_surface(&surface, &q, ());
    let top = xdg.get_toplevel(&q, ());
    surface.commit();
    assert!(p.sync().is_empty());
    p.map(&surface);
    assert!(p.sync().is_empty());
    let output = p.bind(4);
    let sid = surface.id().protocol_id();
    let oid = output.id().protocol_id();
    assert_eq!(p.sync().last(), Some(&Seen::Enter(sid, oid)));
    top.destroy();
    assert_eq!(p.sync(), [Seen::Leave(sid, oid)]);
}

#[test]
fn released_bindings_are_reclaimed_and_legacy_bindings_are_bounded() {
    let mut p = Pair::new(Some(HIDPI));
    for _ in 0..40 {
        let output = p.bind(3);
        assert_eq!(p.sync().last(), Some(&Seen::Done));
        output.release();
    }
    for _ in 0..32 {
        p.bind(1);
        assert_eq!(p.sync().len(), 2);
    }
    p.bind(1);
    assert_eq!(p.dispatch(), Turn::ProtocolError);
}
