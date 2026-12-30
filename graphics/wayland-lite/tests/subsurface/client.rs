use std::{
    cell::RefCell,
    fs::{File, OpenOptions, remove_file},
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    path::Path,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
};

use cocoa_wayland_lite::{Damage, Event, Key, Provider, Turn};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_pointer::{self, ButtonState, WlPointer},
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::XdgToplevel,
    xdg_wm_base::XdgWmBase,
};

pub const BG: u32 = 0xff102030;

#[derive(Default)]
pub struct Client {
    viewporter: Option<WpViewporter>,
    fractional: Option<WpFractionalScaleManagerV1>,
    preferred: Vec<u32>,
    compositor: Option<WlCompositor>,
    sub: Option<WlSubcompositor>,
    shm: Option<WlShm>,
    wm: Option<XdgWmBase>,
    configure: Option<u32>,
    done: Vec<&'static str>,
    pointer: Vec<Pointer>,
    released: Vec<u32>,
}

delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WpViewporter);
delegate_noop!(Client: WpViewport);
delegate_noop!(Client: WpFractionalScaleManagerV1);

impl Dispatch<WpFractionalScaleV1, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            c.preferred.push(scale);
        }
    }
}
delegate_noop!(Client: WlRegion);
delegate_noop!(Client: ignore WlSeat);
delegate_noop!(Client: WlSurface);
delegate_noop!(Client: WlSubcompositor);
delegate_noop!(Client: WlSubsurface);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: XdgWmBase);
delegate_noop!(Client: ignore XdgToplevel);

impl Dispatch<WlRegistry, ()> for Client {
    fn event(
        c: &mut Self,
        r: &WlRegistry,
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
            match interface.as_str() {
                "wp_viewporter" => c.viewporter = Some(r.bind(name, version, q, ())),
                "wp_fractional_scale_manager_v1" => {
                    c.fractional = Some(r.bind(name, version, q, ()))
                }
                "wl_compositor" => c.compositor = Some(r.bind(name, version, q, ())),
                "wl_shm" => c.shm = Some(r.bind(name, version, q, ())),
                "wl_seat" => {
                    r.bind::<WlSeat, _, _>(name, version, q, ())
                        .get_pointer(q, ());
                }
                "xdg_wm_base" => c.wm = Some(r.bind(name, version, q, ())),
                "wl_subcompositor" => {
                    assert_eq!(version, 1);
                    assert!(c.sub.replace(r.bind(name, version, q, ())).is_none());
                }
                _ => panic!("unexpected global {interface}"),
            }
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
            assert!(c.configure.replace(serial).is_none());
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
            c.done.push(tag);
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
            c.released.push(buffer.id().protocol_id());
        }
    }
}

pub struct Surface {
    pub wl: WlSurface,
    pub key: Key,
}

pub struct Pair {
    pub provider: Provider,
    pub q: QueueHandle<Client>,
    sink: Rc<RefCell<Vec<Event>>>,
    conn: Connection,
    queue: EventQueue<Client>,
    client: Client,
}

impl Pair {
    pub fn open(enabled: bool, paced: bool) -> Self {
        Self::start(enabled, paced, false, None, None)
    }

    pub fn interactive() -> Self {
        Self::start(true, false, true, None, None)
    }

    pub fn scaled() -> Self {
        Self::start(true, false, true, Some(180), None)
    }

    pub fn incremental(allow: fn(Key, Damage) -> bool) -> Self {
        Self::start(true, true, true, Some(180), Some(allow))
    }

    pub fn viewport(&self, wl: &WlSurface) -> WpViewport {
        self.client
            .viewporter
            .as_ref()
            .unwrap()
            .get_viewport(wl, &self.q, ())
    }

    pub fn fractional(&self, wl: &WlSurface) -> WpFractionalScaleV1 {
        self.client
            .fractional
            .as_ref()
            .unwrap()
            .get_fractional_scale(wl, &self.q, ())
    }

    pub fn preferred(&mut self) -> Vec<u32> {
        self.quiet();
        std::mem::take(&mut self.client.preferred)
    }

    pub fn region(&self) -> WlRegion {
        self.client
            .compositor
            .as_ref()
            .unwrap()
            .create_region(&self.q, ())
    }

    pub fn pointer(&mut self) -> Vec<Pointer> {
        self.quiet();
        std::mem::take(&mut self.client.pointer)
    }

    fn start(
        enabled: bool,
        paced: bool,
        interactive: bool,
        scale: Option<u32>,
        allow: Option<fn(Key, Damage) -> bool>,
    ) -> Self {
        let (server, peer) = UnixStream::pair().unwrap();
        let sink = Rc::new(RefCell::new(Vec::new()));
        let out = sink.clone();
        let sink_fn = move |e| out.borrow_mut().push(e);
        let mut provider = if let Some(allow) = allow {
            Provider::incremental(server, allow, sink_fn)
        } else if interactive {
            Provider::interactive(server, sink_fn)
        } else {
            Provider::events(server, sink_fn)
        }
        .unwrap();
        provider.enable_toplevel_events().unwrap();
        assert!(provider.enable_viewports(180).is_err());
        if enabled {
            provider.enable_subsurfaces().unwrap();
        }
        if let Some(s) = scale {
            assert!(provider.enable_viewports(119).is_err());
            assert!(provider.enable_viewports(1921).is_err());
            provider.enable_viewports(s).unwrap();
            assert!(provider.enable_viewports(s).is_err());
        }
        if paced {
            provider.pace_frames().unwrap();
        }
        let conn = Connection::from_socket(peer).unwrap();
        let queue = conn.new_event_queue();
        let q = queue.handle();
        conn.display().get_registry(&q, ());
        let mut p = Self {
            provider,
            q,
            sink,
            conn,
            queue,
            client: Client::default(),
        };
        p.quiet();
        assert_eq!(p.client.sub.is_some(), enabled);
        assert_eq!(p.client.viewporter.is_some(), scale.is_some());
        assert_eq!(p.client.fractional.is_some(), scale.is_some());
        p.quiet(); // Drain the binds queued by the registry handler.
        p
    }

    pub fn surface(&self) -> WlSurface {
        self.client
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&self.q, ())
    }

    pub fn xdg(&self, wl: &WlSurface) -> XdgSurface {
        self.client
            .wm
            .as_ref()
            .unwrap()
            .get_xdg_surface(wl, &self.q, ())
    }

    pub fn top(&mut self) -> Surface {
        let wl = self.surface();
        let xdg = self.xdg(&wl);
        xdg.get_toplevel(&self.q, ());
        wl.commit();
        let events = self.sync();
        let [Event::Created(key), Event::Toplevel(top)] = events[..] else {
            panic!("expected toplevel: {events:?}");
        };
        assert_eq!(key, top);
        let serial = self.client.configure.take().expect("initial configure");
        assert_ne!(serial, 0);
        xdg.ack_configure(serial);
        let root = Surface { wl, key };
        self.paint(&root.wl, 3, &[BG; 6]);
        self.image(&root, [BG; 6]);
        root
    }

    pub fn role(&self, wl: &WlSurface, parent: &WlSurface) -> WlSubsurface {
        self.client
            .sub
            .as_ref()
            .unwrap()
            .get_subsurface(wl, parent, &self.q, ())
    }

    pub fn child(&mut self, parent: &Surface) -> (Surface, WlSubsurface) {
        let wl = self.surface();
        let role = self.role(&wl, &parent.wl);
        let events = self.sync();
        let [Event::Created(key)] = events[..] else {
            panic!("unexpected child events: {events:?}");
        };
        assert_eq!(key.id, u64::from(wl.id().protocol_id()));
        (Surface { wl, key }, role)
    }

    pub fn paint(&self, wl: &WlSurface, width: i32, pixels: &[u32]) -> (u32, File) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "subsurface-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        remove_file(path).unwrap();
        let bytes = argb(pixels);
        file.write_all(&bytes).unwrap();
        let size = bytes.len() as i32;
        let pool = self
            .client
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), size, &self.q, ());
        let buffer = pool.create_buffer(
            0,
            width,
            size / (4 * width),
            4 * width,
            Format::Argb8888,
            &self.q,
            (),
        );
        pool.destroy();
        wl.attach(Some(&buffer), 0, 0);
        wl.commit();
        (buffer.id().protocol_id(), file)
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

    pub fn sync(&mut self) -> Vec<Event> {
        self.conn.display().sync(&self.q, "sync");
        assert_eq!(self.dispatch(), Turn::Idle);
        self.conn.prepare_read().unwrap().read().unwrap();
        self.queue.dispatch_pending(&mut self.client).unwrap();
        assert_eq!(self.client.done.pop(), Some("sync"));
        self.sink.take()
    }

    pub fn done(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.client.done)
    }

    pub fn releases(&self, id: u32) -> usize {
        self.client.released.iter().filter(|&&b| b == id).count()
    }

    pub fn quiet(&mut self) {
        let events = self.sync();
        assert!(events.is_empty(), "unexpected publication: {events:?}");
        assert!(self.done().is_empty(), "premature frame callback");
    }

    pub fn image(&mut self, root: &Surface, pixels: [u32; 6]) {
        let events = self.sync();
        let [Event::Attached(f)] = &events[..] else {
            panic!("expected one root image: {events:?}");
        };
        assert_eq!(f.key, root.key);
        assert_eq!(f.surface_id, root.wl.id().protocol_id());
        assert_eq!((f.width, f.height, f.scale), (3, 2, 1));
        assert!(!f.packed_damage);
        assert_eq!(f.pixels, argb(&pixels));
    }

    pub fn rejected(mut self, interface: &str, code: impl Into<u32>) {
        assert_eq!(self.dispatch(), Turn::ProtocolError);
        let _ = self.conn.prepare_read().unwrap().read();
        let err = self.conn.protocol_error().expect("wire protocol error");
        assert_eq!(
            (err.object_interface.as_str(), err.code),
            (interface, code.into())
        );
        assert!(
            !self
                .sink
                .borrow()
                .iter()
                .any(|e| matches!(e, Event::Attached(_)))
        );
    }
}

#[derive(Debug, PartialEq)]
pub enum Pointer {
    Enter(u32, i32, i32),
    Leave(u32),
    Motion(i32, i32),
    Button(bool),
}

impl Dispatch<WlPointer, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_pointer::Event::*;
        c.pointer.push(match event {
            Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => Pointer::Enter(
                surface.id().protocol_id(),
                surface_x as i32,
                surface_y as i32,
            ),
            Leave { surface, .. } => Pointer::Leave(surface.id().protocol_id()),
            Motion {
                surface_x,
                surface_y,
                ..
            } => Pointer::Motion(surface_x as i32, surface_y as i32),
            Button { state, .. } => {
                Pointer::Button(state == wayland_client::WEnum::Value(ButtonState::Pressed))
            }
            _ => return,
        });
    }
}

pub fn argb(pixels: &[u32]) -> Vec<u8> {
    pixels.iter().flat_map(|p| p.to_ne_bytes()).collect()
}
