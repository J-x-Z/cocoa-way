use std::{
    cell::RefCell,
    fs::{File, OpenOptions, remove_file},
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    path::Path,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
};

use cocoa_way_core::input::{Event as Input, Sample};
use cocoa_wayland_lite::{Event, Key, Provider, Turn};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::WlCallback,
        wl_compositor::WlCompositor,
        wl_keyboard::{self, WlKeyboard},
        wl_pointer::{self, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::decoration::zv1::client::{
    zxdg_decoration_manager_v1::ZxdgDecorationManagerV1 as Manager,
    zxdg_toplevel_decoration_v1::{self as decoration, Mode, ZxdgToplevelDecorationV1 as Frame},
};
use wayland_protocols::xdg::shell::client::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::XdgPositioner,
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::XdgWmBase,
};

#[derive(Debug, PartialEq)]
pub enum Wire {
    Top(u32, i32, i32, Vec<u8>),
    Decoration(Mode),
    Close(u32),
    Placement(i32, i32, i32, i32),
    Configure(u32),
    Done(u32),
    Enter(u32),
    Button(u32),
    Key(u32),
}

#[derive(Default)]
pub struct Client {
    wm: Option<XdgWmBase>,
    decorations: Option<Manager>,
    seat: Option<WlSeat>,
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    wire: Vec<Wire>,
}

delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WlSurface);
delegate_noop!(Client: ignore WlSeat);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: ignore WlBuffer);
delegate_noop!(Client: ignore WlCallback);
delegate_noop!(Client: XdgWmBase);
delegate_noop!(Client: XdgPositioner);
delegate_noop!(Client: Manager);

impl Dispatch<Frame, ()> for Client {
    fn event(
        c: &mut Self,
        _: &Frame,
        event: decoration::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let decoration::Event::Configure {
            mode: wayland_client::WEnum::Value(mode),
        } = event
        else {
            panic!("bad decoration configure");
        };
        c.wire.push(Wire::Decoration(mode));
    }
}

impl Dispatch<XdgToplevel, ()> for Client {
    fn event(
        c: &mut Self,
        top: &XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = top.id().protocol_id();
        c.wire.push(match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => Wire::Top(id, width, height, states),
            xdg_toplevel::Event::Close => Wire::Close(id),
            _ => panic!("unexpected v1 toplevel event"),
        });
    }
}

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
                "wl_compositor" => c.compositor = Some(r.bind(name, version, q, ())),
                "wl_subcompositor" => assert_eq!(version, 1),
                "wl_shm" => c.shm = Some(r.bind(name, version, q, ())),
                "wl_seat" => c.seat = Some(r.bind(name, version, q, ())),
                "zxdg_decoration_manager_v1" => {
                    assert_eq!(version, 1);
                    c.decorations = Some(r.bind(name, version, q, ()));
                }
                "xdg_wm_base" => {
                    assert_eq!(version, 1);
                    c.wm = Some(r.bind(name, version, q, ()));
                }
                _ => panic!("unexpected global {interface}"),
            }
        }
    }
}

impl Dispatch<XdgPopup, ()> for Client {
    fn event(
        c: &mut Self,
        p: &XdgPopup,
        event: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_popup::Event::Configure {
                x,
                y,
                width,
                height,
            } => c.wire.push(Wire::Placement(x, y, width, height)),
            xdg_popup::Event::PopupDone => c.wire.push(Wire::Done(p.id().protocol_id())),
            _ => panic!("unexpected v1 popup event"),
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
            c.wire.push(Wire::Configure(serial));
        }
    }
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
        match event {
            wl_pointer::Event::Enter { serial, .. } => c.wire.push(Wire::Enter(serial)),
            wl_pointer::Event::Button { serial, .. } => c.wire.push(Wire::Button(serial)),
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key { serial, .. } = event {
            c.wire.push(Wire::Key(serial));
        }
    }
}

fn file(bytes: &[u8]) -> File {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "popup-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    let reader = File::open(&path).unwrap();
    remove_file(path).unwrap();
    f.write_all(bytes).unwrap();
    reader
}

pub struct Window {
    pub wl: WlSurface,
    pub xdg: XdgSurface,
}

pub struct Pair {
    pub provider: Provider,
    pub q: QueueHandle<Client>,
    events: Rc<RefCell<Vec<Event>>>,
    conn: Connection,
    queue: EventQueue<Client>,
    client: Client,
}

impl Pair {
    pub fn new(enabled: bool) -> Self {
        let pair = Self::setup(enabled, |_| {});
        assert!(pair.decorations().is_none());
        pair
    }

    pub fn setup(enabled: bool, configure: impl FnOnce(&mut Provider)) -> Self {
        let (server, client) = UnixStream::pair().unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let mut provider =
            Provider::interactive(server, move |e| sink.borrow_mut().push(e)).unwrap();
        provider.enable_toplevel_events().unwrap();
        provider.enable_window_focus().unwrap();
        if enabled {
            provider.enable_popups().unwrap();
        }
        configure(&mut provider);
        let map = b"xkb_keymap { xkb_keycodes {}; xkb_types {}; xkb_compatibility {}; xkb_symbols {}; };\0";
        provider.enable_keyboard(file(map), 0, 0).unwrap();
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue();
        let q = queue.handle();
        conn.display().get_registry(&q, ());
        let mut pair = Self {
            provider,
            q,
            events,
            conn,
            queue,
            client: Client::default(),
        };
        pair.sync();
        pair.seat().get_pointer(&pair.q, ());
        pair.seat().get_keyboard(&pair.q, ());
        pair.sync();
        pair
    }

    pub fn decorations(&self) -> Option<&Manager> {
        self.client.decorations.as_ref()
    }

    pub fn wm(&self) -> &XdgWmBase {
        self.client.wm.as_ref().unwrap()
    }
    pub fn seat(&self) -> &WlSeat {
        self.client.seat.as_ref().unwrap()
    }

    pub fn window(&self) -> Window {
        let wl = self
            .client
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&self.q, ());
        let xdg = self.wm().get_xdg_surface(&wl, &self.q, ());
        Window { wl, xdg }
    }

    pub fn attach(&self, window: &Window) {
        let fd = file(&[0; 64 * 48 * 4]);
        let pool =
            self.client
                .shm
                .as_ref()
                .unwrap()
                .create_pool(fd.as_fd(), 64 * 48 * 4, &self.q, ());
        let buffer = pool.create_buffer(0, 64, 48, 256, Format::Argb8888, &self.q, ());
        pool.destroy();
        window.wl.attach(Some(&buffer), 0, 0);
        window.wl.commit();
        buffer.destroy();
    }

    pub fn top(&mut self) -> (Window, XdgToplevel, Key) {
        let window = self.window();
        let top = window.xdg.get_toplevel(&self.q, ());
        window.wl.commit();
        let [Wire::Top(id, 0, 0, ref states), Wire::Configure(serial)] = self.sync()[..] else {
            panic!("missing configure")
        };
        assert_eq!(id, top.id().protocol_id());
        assert!(states.is_empty());
        assert_ne!(serial, 0);
        window.xdg.ack_configure(serial);
        self.attach(&window);
        assert!(self.sync().is_empty());
        let events = self.events();
        let [
            Event::Created(key),
            Event::Toplevel(top_key),
            Event::Attached(frame),
        ] = &events[..]
        else {
            panic!("unexpected top events: {events:?}")
        };
        assert_eq!((*key, *top_key), (frame.key, frame.key));
        (window, top, *key)
    }

    pub fn position(&self) -> XdgPositioner {
        let p = self.wm().create_positioner(&self.q, ());
        p.set_size(8, 6);
        p.set_anchor_rect(4, 6, 2, 2);
        p
    }

    pub fn popup(&self, parent: &Window) -> (Window, XdgPopup) {
        let window = self.window();
        let p = self.position();
        let role = window.xdg.get_popup(Some(&parent.xdg), &p, &self.q, ());
        p.destroy();
        (window, role)
    }

    pub fn map(&mut self, window: &Window, parent: Key, grabbed: bool) -> Key {
        window.wl.commit();
        let [Wire::Placement(1, 4, 8, 6), Wire::Configure(serial)] = self.sync()[..] else {
            panic!("missing popup configure")
        };
        assert_ne!(serial, 0);
        window.xdg.ack_configure(serial);
        self.attach(window);
        assert!(self.sync().is_empty());
        let events = self.events();
        let [
            Event::Created(key),
            Event::Popup {
                key: child,
                parent: p,
                x: 1,
                y: 4,
                grab,
            },
            Event::Attached(frame),
        ] = &events[..]
        else {
            panic!("unexpected popup events: {events:?}")
        };
        assert_eq!(
            (*key, *child, *p, *grab),
            (frame.key, frame.key, parent, grabbed)
        );
        *key
    }

    pub fn events(&self) -> Vec<Event> {
        self.events.take()
    }

    pub fn input(&mut self, target: Key, serial: u64, event: Input) -> Vec<Wire> {
        self.provider
            .input(Sample {
                target,
                serial,
                event,
            })
            .unwrap();
        self.sync()
    }

    fn dispatch(&mut self) -> Turn {
        self.conn.flush().unwrap();
        for _ in 0..128 {
            let turn = self.provider.dispatch().unwrap();
            if turn != Turn::More {
                return turn;
            }
        }
        panic!("provider did not yield")
    }

    pub fn sync(&mut self) -> Vec<Wire> {
        self.conn.display().sync(&self.q, ());
        assert_eq!(self.dispatch(), Turn::Idle);
        self.conn.prepare_read().unwrap().read().unwrap();
        self.queue.dispatch_pending(&mut self.client).unwrap();
        std::mem::take(&mut self.client.wire)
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
                .events()
                .iter()
                .any(|e| matches!(e, Event::Popup { .. } | Event::Attached(_)))
        );
    }
}
