use std::{
    cell::Cell,
    fs::File,
    io::ErrorKind,
    os::{fd::AsFd, unix::net::UnixStream},
    rc::Rc,
};

use cocoa_way_core::input::{Event as Input, Sample};
use cocoa_wayland_lite::{Cursor, Event, Key, Provider, Turn};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::WlCallback,
        wl_compositor::WlCompositor,
        wl_keyboard::{Event as Kb, KeyState, KeymapFormat, WlKeyboard},
        wl_pointer::{Axis, ButtonState, Event as Wire, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::{self, Capability, WlSeat},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1::{self, Shape, WpCursorShapeDeviceV1 as ShapeDevice},
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1 as ShapeManager,
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::XdgWmBase,
};

#[path = "seat/selection.rs"]
mod selection;

#[derive(Default)]
struct Client {
    suggestions: Vec<(i32, i32)>,
    closes: u32,
    version: u32,
    seat: Option<WlSeat>,
    named: bool,
    bind_pointer: bool,
    keyboard_enabled: bool,
    pointer: Option<WlPointer>,
    shape_global: Option<(WlRegistry, u32)>,
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    wm: Option<XdgWmBase>,
    events: Vec<Wire>,
    keys: Vec<Kb>,
    selection: selection::Selection,
}

delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WlSurface);
delegate_noop!(Client: ignore WlShm);
delegate_noop!(Client: WlShmPool);
delegate_noop!(Client: ignore WlBuffer);
delegate_noop!(Client: ignore WlCallback);
delegate_noop!(Client: XdgWmBase);
impl Dispatch<XdgToplevel, ()> for Client {
    fn event(
        c: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                c.suggestions.push((width, height))
            }
            xdg_toplevel::Event::Close => c.closes += 1,
            _ => {}
        }
    }
}
delegate_noop!(Client: ShapeManager);
delegate_noop!(Client: ShapeDevice);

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
                ("wl_seat", 5) if c.version > 0 => {
                    c.seat = Some(registry.bind(name, c.version, q, ()))
                }
                ("wp_cursor_shape_manager_v1", 1) => {
                    assert!(c.shape_global.replace((registry.clone(), name)).is_none());
                }
                ("wl_data_device_manager", 3) => {
                    c.selection.global = Some((registry.clone(), name));
                    let manager = registry.bind(name, version, q, ());
                    assert!(c.selection.manager.replace(manager).is_none());
                }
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
                let mut expected = Capability::Pointer;
                if c.keyboard_enabled {
                    expected |= Capability::Keyboard;
                }
                assert_eq!(capabilities, WEnum::Value(expected));
                if c.bind_pointer {
                    c.pointer = Some(seat.get_pointer(q, ()));
                }
            }
            wl_seat::Event::Name { name } => {
                assert!(!name.is_empty());
                c.named = true;
            }
            _ => panic!("unexpected seat event"),
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Client {
    fn event(
        c: &mut Self,
        _: &WlKeyboard,
        event: Kb,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        c.keys.push(event);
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
        c.events.push(event);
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

enum Extra {
    None,
    Shapes,
    Window,
    Selection,
}

struct Pair {
    provider: Provider,
    attached: Rc<Cell<Option<Key>>>,
    conn: Connection,
    queue: EventQueue<Client>,
    client: Client,
    q: QueueHandle<Client>,
}

impl Pair {
    fn new(version: u32) -> Self {
        Self::configured(version, version != 0, false)
    }

    fn configured(version: u32, bind_pointer: bool, keyboard_enabled: bool) -> Self {
        Self::setup(version, bind_pointer, keyboard_enabled, Extra::None)
    }

    fn with_shapes() -> Self {
        Self::setup(5, true, false, Extra::Shapes)
    }

    fn setup(version: u32, bind_pointer: bool, keyboard_enabled: bool, extra: Extra) -> Self {
        let (server, client) = UnixStream::pair().unwrap();
        let attached = Rc::new(Cell::new(None));
        let out = attached.clone();
        let sink = move |event| {
            if let Event::Attached(frame) = event {
                out.set(Some(frame.key));
            }
        };
        let mut provider = if version == 0 {
            Provider::events(server, sink)
        } else {
            Provider::interactive(server, sink)
        }
        .unwrap();
        if keyboard_enabled {
            provider.enable_keyboard(keymap_file(MAP), 25, 350).unwrap();
        }
        if matches!(extra, Extra::Window) {
            provider.enable_window_focus().unwrap();
        }
        if matches!(extra, Extra::Selection) {
            provider.enable_data_device().unwrap();
        }
        if matches!(extra, Extra::Shapes) {
            provider.enable_cursor_shape().unwrap();
            assert_eq!(
                provider.enable_cursor_shape().unwrap_err().kind(),
                ErrorKind::InvalidInput
            );
        }
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue();
        let q = queue.handle();
        conn.display().get_registry(&q, ());
        let mut p = Self {
            provider,
            attached,
            conn,
            queue,
            q,
            client: Client {
                version,
                bind_pointer,
                keyboard_enabled,
                ..Client::default()
            },
        };
        for _ in 0..3 {
            assert!(p.sync().is_empty());
        }
        assert_eq!(p.client.named, version >= 2);
        assert_eq!(p.client.pointer.is_some(), bind_pointer);
        assert_eq!(
            p.client.shape_global.is_some(),
            matches!(extra, Extra::Shapes)
        );
        assert_eq!(
            p.client.selection.manager.is_some(),
            matches!(extra, Extra::Selection)
        );
        p
    }

    fn shape_manager(&self) -> ShapeManager {
        let (registry, name) = self.client.shape_global.as_ref().unwrap();
        registry.bind(*name, 1, &self.q, ())
    }

    fn shape_device(&self) -> ShapeDevice {
        let manager = self.shape_manager();
        let device = manager.get_pointer(self.client.pointer.as_ref().unwrap(), &self.q, ());
        manager.destroy();
        device
    }

    fn keyboard(&mut self) -> WlKeyboard {
        use std::os::unix::fs::FileExt;
        let keyboard = self.client.seat.as_ref().unwrap().get_keyboard(&self.q, ());
        assert!(self.sync().is_empty());
        let Kb::Keymap { format, fd, size } = self.client.keys.remove(0) else {
            panic!("keymap must be first");
        };
        assert_eq!(format, WEnum::Value(KeymapFormat::XkbV1));
        assert_eq!(size as usize, MAP.len());
        let file = File::from(fd);
        assert_eq!(file.metadata().unwrap().len(), u64::from(size));
        let mut text = vec![0; size as usize];
        file.read_exact_at(&mut text, 0).unwrap();
        assert_eq!(text, MAP);
        if self.client.version >= 4 {
            assert!(matches!(
                self.client.keys.remove(0),
                Kb::RepeatInfo {
                    rate: 25,
                    delay: 350
                }
            ));
        }
        keyboard
    }

    fn keys(&mut self) -> Vec<Kb> {
        std::mem::take(&mut self.client.keys)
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

    fn read(&mut self) -> Vec<Wire> {
        self.conn.prepare_read().unwrap().read().unwrap();
        self.queue.dispatch_pending(&mut self.client).unwrap();
        std::mem::take(&mut self.client.events)
    }

    fn sync(&mut self) -> Vec<Wire> {
        self.conn.display().sync(&self.q, ());
        assert_eq!(self.dispatch(), Turn::Idle);
        self.read()
    }

    fn surface(&self) -> WlSurface {
        self.client
            .compositor
            .as_ref()
            .unwrap()
            .create_surface(&self.q, ())
    }

    fn attach(&self, surface: &WlSurface, x: i32, y: i32) {
        // An existing regular file supplies the 256 opaque test bytes. No
        // platform-specific memfd or writable filesystem is needed.
        let file = File::open(std::env::current_exe().unwrap()).unwrap();
        let pool = self
            .client
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), 256, &self.q, ());
        let buffer = pool.create_buffer(0, 8, 8, 32, Format::Xrgb8888, &self.q, ());
        pool.destroy();
        surface.attach(Some(&buffer), x, y);
        surface.commit();
        buffer.destroy();
    }

    fn map(&mut self, surface: &WlSurface) -> Key {
        self.attached.set(None);
        self.attach(surface, 0, 0);
        assert!(self.sync().is_empty());
        let key = self.attached.get().unwrap();
        assert_eq!(key.id, u64::from(surface.id().protocol_id()));
        key
    }

    fn send(&mut self, target: Key, serial: u64, event: Input) -> Vec<Wire> {
        self.provider
            .input(Sample {
                target,
                serial,
                event,
            })
            .unwrap();
        // No dispatch, sync request or frame commit may be needed to read input.
        self.read()
    }

    fn reject(&mut self, target: Key, serial: u64, event: Input, kind: ErrorKind) {
        assert_eq!(
            self.provider
                .input(Sample {
                    target,
                    serial,
                    event
                })
                .unwrap_err()
                .kind(),
            kind
        );
    }

    fn enter(&mut self, target: Key, serial: u64) -> u32 {
        let events = self.send(target, serial, Input::Focus(true));
        let [
            Wire::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            },
            Wire::Frame,
        ] = &events[..]
        else {
            panic!("missing enter: {events:?}")
        };
        assert_eq!(u64::from(surface.id().protocol_id()), target.id);
        assert_eq!((*surface_x, *surface_y), (0.0, 0.0));
        assert_ne!(*serial, 0);
        *serial
    }
}

const LEFT: u16 = 0x110;
const DOWN: Input = Input::Button {
    code: LEFT,
    down: true,
};
const UP: Input = Input::Button {
    code: LEFT,
    down: false,
};

#[test]
fn pointer_is_opt_in_and_respects_low_version_binds() {
    let mut p = Pair::new(0);
    assert_eq!(p.provider.pointer_target(), None);
    assert_eq!(
        p.provider.enable_cursor_shape().unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    let key = p.map(&p.surface());
    p.reject(key, 1, Input::Focus(true), ErrorKind::Unsupported);
    assert_eq!(p.provider.cursor(), Cursor::Default);

    let mut p = Pair::new(1);
    assert_eq!(
        p.provider.enable_cursor_shape().unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    let key = p.map(&p.surface());
    assert!(matches!(
        p.send(key, 1, Input::Focus(true))[..],
        [Wire::Enter { .. }]
    ));
    assert!(matches!(
        p.send(key, 2, Input::Focus(false))[..],
        [Wire::Leave { .. }]
    ));
}

#[test]
fn late_binding_gets_drag_state_and_disconnect_retires_the_seat() {
    let (mut provider, key) = {
        let mut p = Pair::new(5);
        let key = p.map(&p.surface());
        let serial = p.enter(key, 1);
        p.send(key, 2, Input::Absolute { x: 4, y: 6 });
        p.send(key, 3, DOWN);
        let second = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
        assert!(matches!(
            p.sync()[..],
            [
                Wire::Enter {
                    surface_x: 4.0,
                    surface_y: 6.0,
                    ..
                },
                Wire::Frame,
                Wire::Button {
                    state: WEnum::Value(ButtonState::Pressed),
                    button: 0x110,
                    ..
                },
                Wire::Frame
            ]
        ));
        p.client.pointer.as_ref().unwrap().release();
        second.set_cursor(serial, None, 0, 0);
        assert!(p.sync().is_empty());
        assert_eq!(p.provider.pointer_target(), Some(key));
        assert_eq!(p.provider.cursor(), Cursor::Hidden);
        assert!(matches!(
            p.send(key, 4, UP)[..],
            [
                Wire::Button {
                    state: WEnum::Value(ButtonState::Released),
                    ..
                },
                Wire::Frame
            ]
        ));
        (p.provider, key)
    };
    assert_eq!(provider.dispatch().unwrap(), Turn::Disconnected);
    assert_eq!(provider.pointer_target(), None);
    assert_eq!(
        provider.enable_cursor_shape().unwrap_err().kind(),
        ErrorKind::NotConnected
    );
    assert_eq!(provider.cursor(), Cursor::Default);
    let sample = Sample {
        target: key,
        serial: 5,
        event: DOWN,
    };
    assert_eq!(
        provider.input(sample).unwrap_err().kind(),
        ErrorKind::NotConnected
    );
}

#[test]
fn immediate_motion_scroll_buttons_switch_and_leave() {
    let mut p = Pair::new(5);
    let window = p.surface();
    window.set_buffer_scale(2);
    let a = p.map(&window);
    let other = p.surface();
    let b = p.map(&other);
    let enter = p.enter(a, 1);
    assert!(matches!(
        p.send(a, 3, Input::Absolute { x: 3, y: -2 })[..],
        [
            Wire::Motion {
                surface_x: 3.0,
                surface_y: -2.0,
                ..
            },
            Wire::Frame
        ]
    ));
    assert!(matches!(
        p.send(a, 4, Input::Scroll { dx: 128, dy: -320 })[..],
        [Wire::Axis { axis: WEnum::Value(Axis::HorizontalScroll), value: 0.5, time: x },
         Wire::Axis { axis: WEnum::Value(Axis::VerticalScroll), value: -1.25, time: y },
         Wire::Frame] if x == y
    ));
    assert!(matches!(
        p.send(a, 5, DOWN)[..],
        [Wire::Button { button: 0x110, state: WEnum::Value(ButtonState::Pressed), serial, .. }, Wire::Frame]
            if serial > enter
    ));
    assert!(matches!(
        p.send(b, 6, Input::Focus(true))[..],
        [Wire::Button { state: WEnum::Value(ButtonState::Released), button: 0x110, serial: r, .. }, Wire::Frame,
         Wire::Leave { ref surface, serial: l }, Wire::Frame,
         Wire::Enter { surface: ref new, serial: e, .. }, Wire::Frame]
            if *surface == window && *new == other && r < l && l < e
    ));
    p.reject(b, 7, UP, ErrorKind::InvalidInput);
    p.send(b, 7, DOWN);
    assert!(matches!(
        p.send(b, 8, UP)[..],
        [
            Wire::Button {
                state: WEnum::Value(ButtonState::Released),
                ..
            },
            Wire::Frame
        ]
    ));
    assert!(matches!(p.send(b, 9, Input::Focus(false))[..],
        [Wire::Leave { ref surface, .. }, Wire::Frame] if *surface == other));
}

#[test]
fn invalid_samples_do_not_consume_serial_or_change_focus() {
    use ErrorKind::{InvalidInput, Unsupported};
    let mut p = Pair::new(5);
    let window = p.surface();
    let a = p.map(&window);
    let b = p.map(&p.surface());
    p.reject(a, 0, Input::Focus(true), InvalidInput);
    p.reject(a, 1, DOWN, InvalidInput);
    p.enter(a, 1);
    p.reject(a, 1, DOWN, InvalidInput);
    p.reject(a, 2, Input::Focus(true), InvalidInput);
    p.reject(b, 2, DOWN, InvalidInput);
    p.reject(b, 2, Input::Focus(false), InvalidInput);
    for target in [
        Key {
            generation: a.generation + 1,
            ..a
        },
        Key {
            id: a.id + (1 << 32),
            ..a
        },
    ] {
        p.reject(target, 2, Input::Focus(true), InvalidInput);
    }
    for event in [
        Input::Relative { dx: 1, dy: 0 },
        Input::Lock(true),
        Input::Key {
            code: 17,
            down: true,
            repeat: false,
        },
    ] {
        p.reject(a, 2, event, Unsupported);
    }
    p.reject(a, 2, Input::Absolute { x: i32::MAX, y: 0 }, InvalidInput);
    p.reject(a, 2, Input::Scroll { dx: 0, dy: 0 }, InvalidInput);
    p.reject(a, 2, UP, InvalidInput);
    assert!(p.sync().is_empty());
    p.send(a, 2, DOWN);
    p.reject(a, 3, DOWN, InvalidInput);
    p.reject(a, 1, UP, InvalidInput);
    p.send(a, 3, UP);
    p.reject(a, 4, UP, InvalidInput);
    p.send(a, 4, Input::Focus(false));
    p.reject(a, 5, Input::Focus(false), InvalidInput);
    assert!(p.sync().is_empty());
}

#[test]
fn cursor_uses_latest_enter_serial_and_committed_hotspot_offsets() {
    let mut p = Pair::new(5);
    let key = p.map(&p.surface());
    let pointer = p.client.pointer.clone().unwrap();
    let cursor = p.surface();
    let first = p.enter(key, 1);
    pointer.set_cursor(first, None, 0, 0);
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Hidden);
    p.send(key, 2, Input::Focus(false));
    assert_eq!(p.provider.cursor(), Cursor::Default);
    let second = p.enter(key, 3);
    pointer.set_cursor(first, None, 0, 0);
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    pointer.set_cursor(second, Some(&cursor), 3, 4);
    p.attach(&cursor, 2, -1);
    p.sync();
    let image = p.attached.get().unwrap();
    assert_ne!(image, key);
    assert_eq!(
        p.provider.cursor(),
        Cursor::Surface {
            key: image,
            hotspot: (1, 5)
        }
    );
    p.reject(image, 4, Input::Focus(true), ErrorKind::InvalidInput);
    pointer.set_cursor(second, Some(&cursor), -1, 6);
    p.sync();
    assert_eq!(
        p.provider.cursor(),
        Cursor::Surface {
            key: image,
            hotspot: (-1, 6)
        }
    );
    cursor.destroy();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    pointer.set_cursor(second, None, 0, 0);
    pointer.release();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    p.reject(key, 4, DOWN, ErrorKind::NotConnected);
    let _new = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
    assert!(p.sync().is_empty());
    p.reject(key, 4, DOWN, ErrorKind::InvalidInput);
    p.enter(key, 4);
}

#[test]
fn named_shapes_share_enter_serial_and_selection_with_cursor_surfaces() {
    let mut p = Pair::with_shapes();
    let pointer = p.client.pointer.clone().unwrap();
    let device = p.shape_device();
    let window = p.surface();
    let key = p.map(&window);
    let cursor = p.surface();
    device.set_shape(0, Shape::Pointer);
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    assert_eq!(p.provider.pointer_target(), None);

    let first = p.enter(key, 1);
    assert_eq!(p.provider.pointer_target(), Some(key));
    for value in 1..=34 {
        device.set_shape(first, Shape::try_from(value).unwrap());
        p.sync();
        assert_eq!(p.provider.cursor(), Cursor::Named(value));
    }
    pointer.set_cursor(first, Some(&cursor), 3, 5);
    let image = p.map(&cursor);
    assert_eq!(
        p.provider.cursor(),
        Cursor::Surface {
            key: image,
            hotspot: (3, 5)
        }
    );
    device.set_shape(first, Shape::Text);
    cursor.destroy();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Named(9));
    pointer.set_cursor(first, None, 0, 0);
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Hidden);
    device.set_shape(first, Shape::Pointer);
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Named(4));
    p.send(key, 2, Input::Focus(false));
    assert_eq!(p.provider.cursor(), Cursor::Default);
    assert_eq!(p.provider.pointer_target(), None);

    let second = p.enter(key, 3);
    device.set_shape(first, Shape::Text);
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    device.set_shape(second, Shape::Default);
    device.destroy();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Named(1));
    window.attach(None, 0, 0);
    window.commit();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    assert_eq!(p.provider.pointer_target(), None);
}

#[test]
fn released_pointer_shape_device_cannot_control_another_binding() {
    let mut p = Pair::with_shapes();
    let key = p.map(&p.surface());
    let serial = p.enter(key, 1);
    let old = p.shape_device();
    let second = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
    old.set_shape(serial, Shape::Text);
    p.client.pointer.take().unwrap().release();
    old.set_shape(serial, Shape::Pointer);
    p.sync();
    assert_eq!(p.provider.pointer_target(), Some(key));
    assert_eq!(p.provider.cursor(), Cursor::Named(9));

    second.release();
    p.sync();
    assert_eq!(p.provider.pointer_target(), None);
    assert_eq!(p.provider.cursor(), Cursor::Default);
    p.client.pointer = Some(p.client.seat.as_ref().unwrap().get_pointer(&p.q, ()));
    p.sync();
    let serial = p.enter(key, 2);
    let new = p.shape_device();
    new.set_shape(serial, Shape::Crosshair);
    old.set_shape(serial, Shape::Pointer);
    old.destroy();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Named(8));
}

#[test]
fn unknown_and_version_two_shapes_raise_invalid_shape() {
    for value in [0, 35, 36, u32::MAX] {
        let mut p = Pair::with_shapes();
        let key = p.map(&p.surface());
        let serial = p.enter(key, 1);
        let device = p.shape_device();
        device
            .send_request(wp_cursor_shape_device_v1::Request::SetShape {
                serial,
                shape: WEnum::Unknown(value),
            })
            .unwrap();
        assert_eq!(p.dispatch(), Turn::ProtocolError);
        assert_eq!(p.provider.pointer_target(), None);
        let _ = p.conn.prepare_read().unwrap().read();
        let error = p.conn.protocol_error().unwrap();
        assert_eq!(error.object_interface, "wp_cursor_shape_device_v1");
        assert_eq!(
            error.code,
            wp_cursor_shape_device_v1::Error::InvalidShape as u32
        );
    }
}

#[test]
fn duplicate_shape_bindings_are_bounded_and_destroy_reclaims_slots() {
    let mut p = Pair::with_shapes();
    let devices: Vec<_> = (0..32).map(|_| p.shape_device()).collect();
    p.sync();
    devices[0].destroy();
    let _replacement = p.shape_device();
    p.sync();
    let _excess = p.shape_device();
    assert_eq!(p.dispatch(), Turn::ProtocolError);

    let mut p = Pair::with_shapes();
    let managers: Vec<_> = (0..32).map(|_| p.shape_manager()).collect();
    p.sync();
    managers[0].destroy();
    let _replacement = p.shape_manager();
    p.sync();
    let _excess = p.shape_manager();
    assert_eq!(p.dispatch(), Turn::ProtocolError);
}

#[test]
fn detach_remap_and_reused_object_id_cannot_revive_focus() {
    let mut p = Pair::new(5);
    let surface = p.surface();
    let key = p.map(&surface);
    p.enter(key, 1);
    p.send(key, 2, DOWN);
    surface.attach(None, 0, 0);
    surface.commit();
    p.attach(&surface, 0, 0);
    assert!(matches!(
        p.sync()[..],
        [
            Wire::Button {
                state: WEnum::Value(ButtonState::Released),
                ..
            },
            Wire::Frame,
            Wire::Leave { .. },
            Wire::Frame
        ]
    ));
    p.reject(key, 3, DOWN, ErrorKind::InvalidInput);
    p.enter(key, 3);
    surface.destroy();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    p.reject(key, 4, DOWN, ErrorKind::InvalidInput);
    let replacement = (0..8)
        .map(|_| p.surface())
        .find(|s| u64::from(s.id().protocol_id()) == key.id)
        .unwrap();
    let new = p.map(&replacement);
    assert!(new.generation > key.generation);
    p.reject(key, 4, Input::Focus(true), ErrorKind::InvalidInput);
    p.enter(new, 4);
    replacement.attach(None, 0, 0);
    replacement.commit();
    assert!(matches!(p.sync()[..], [Wire::Leave { .. }, Wire::Frame]));
    p.reject(new, 5, Input::Focus(true), ErrorKind::InvalidInput);
}

#[test]
fn native_focus_survives_late_pointer_bind_but_does_not_queue_clicks() {
    let mut p = Pair::setup(5, false, false, Extra::Window);
    let window = p.surface();
    let key = p.map(&window);
    p.provider
        .input_with_modifiers(
            Sample {
                target: key,
                serial: 1,
                event: Input::Focus(true),
            },
            0,
            0,
            0,
            0,
        )
        .unwrap();
    for serial in [2, 4] {
        p.reject(key, serial, DOWN, ErrorKind::NotConnected);
        let ptr = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
        assert!(
            matches!(p.sync()[..],[Wire::Enter{ref surface,..},Wire::Frame] if *surface==window)
        );
        assert!(matches!(
            p.send(key, serial + 1, DOWN)[..],
            [Wire::Button { .. }, Wire::Frame]
        ));
        ptr.release();
        p.sync();
    }
    p.provider
        .input(Sample {
            serial: 6,
            target: key,
            event: Input::Focus(false),
        })
        .unwrap();
    assert!(p.sync().is_empty());
}

#[test]
fn window_controls_obey_serial_and_coalesce_until_configure_ack() {
    use cocoa_way_core::{
        Size,
        input::{WindowAction, WindowRequest},
    };
    let mut p = Pair::new(5);
    let window = p.surface();
    let xdg = p
        .client
        .wm
        .as_ref()
        .unwrap()
        .get_xdg_surface(&window, &p.q, ());
    let top = xdg.get_toplevel(&p.q, ());
    window.commit();
    p.sync();
    let key = p.map(&window);
    assert_eq!(p.client.suggestions, [(0, 0)]);
    let request = |serial, action| WindowRequest {
        target: key,
        serial,
        action,
    };
    for n in 1..=100 {
        p.provider
            .window_request(request(
                n,
                WindowAction::Resize(Size {
                    w: 700 + n as u32,
                    h: 600,
                }),
            ))
            .unwrap();
    }
    p.sync();
    assert_eq!(p.client.suggestions, [(0, 0), (701, 600)]);
    p.sync();
    assert_eq!(p.client.suggestions, [(0, 0), (701, 600), (800, 600)]);
    assert!(
        p.provider
            .window_request(request(100, WindowAction::Close))
            .is_err()
    );
    p.provider
        .window_request(request(101, WindowAction::Close))
        .unwrap();
    p.sync();
    assert_eq!(p.client.closes, 1);
    top.destroy();
    p.sync();
    assert_eq!(
        p.provider
            .window_request(request(102, WindowAction::Close))
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
    p.sync();
    assert_eq!(p.client.closes, 1);
}

#[test]
fn destroying_toplevel_unmaps_without_a_surface_commit() {
    let mut p = Pair::new(5);
    let window = p.surface();
    let xdg = p
        .client
        .wm
        .as_ref()
        .unwrap()
        .get_xdg_surface(&window, &p.q, ());
    let top = xdg.get_toplevel(&p.q, ());
    window.commit();
    p.sync();
    let key = p.map(&window);
    let serial = p.enter(key, 1);
    p.client
        .pointer
        .as_ref()
        .unwrap()
        .set_cursor(serial, None, 0, 0);
    top.destroy();
    assert!(matches!(p.sync()[..], [Wire::Leave { .. }, Wire::Frame]));
    assert_eq!(p.provider.cursor(), Cursor::Default);
    p.reject(key, 2, Input::Focus(true), ErrorKind::InvalidInput);
}

#[test]
fn conflicting_cursor_role_and_missing_capability_are_protocol_errors() {
    let mut p = Pair::new(5);
    let key = p.map(&p.surface());
    let serial = p.enter(key, 1);
    let cursor = p.surface();
    p.client
        .pointer
        .as_ref()
        .unwrap()
        .set_cursor(serial, Some(&cursor), 0, 0);
    p.client
        .wm
        .as_ref()
        .unwrap()
        .get_xdg_surface(&cursor, &p.q, ());
    assert_eq!(p.dispatch(), Turn::ProtocolError);
    p.reject(key, 2, DOWN, ErrorKind::NotConnected);

    let mut p = Pair::new(5);
    p.client.seat.as_ref().unwrap().get_keyboard(&p.q, ());
    assert_eq!(p.dispatch(), Turn::ProtocolError);
    let _ = p.conn.prepare_read().unwrap().read();
    let error = p.conn.protocol_error().unwrap();
    assert_eq!(error.object_interface, "wl_seat");
    assert_eq!(error.code, wl_seat::Error::MissingCapability as u32);
}

const MAP: &[u8] = b"xkb_keymap {
    xkb_keycodes \"evdev\" { minimum = 8; maximum = 255; <AC01> = 38; <LFSH> = 50; };
    xkb_types \"test\" { type \"TWO_LEVEL\" { modifiers = Shift; map[Shift] = Level2; }; };
    xkb_compatibility \"test\" { interpret Shift_L { action = SetMods(modifiers=Shift); }; };
    xkb_symbols \"test\" {
        key <AC01> { [ a, A ] };
        key <LFSH> { [ Shift_L ] };
        modifier_map Shift { <LFSH> };
    };
};\n\0";

fn keymap_file(bytes: &[u8]) -> File {
    use std::{
        fs::{OpenOptions, remove_file},
        io::Write,
        os::unix::fs::OpenOptionsExt,
        path::Path,
        sync::atomic::{AtomicU32, Ordering},
    };
    // Test-only, unlinked under Cargo's target. Production accepts an owned fd.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "keymap-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut writer = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    let file = File::open(&path).unwrap();
    remove_file(path).unwrap();
    writer.write_all(bytes).unwrap();
    file
}

fn key(code: u16, down: bool, repeat: bool) -> Input {
    Input::Key { code, down, repeat }
}

#[test]
fn keyboard_requires_explicit_pre_dispatch_configuration() {
    use ErrorKind::{InvalidInput, Unsupported};
    let mut p = Pair::new(0);
    assert_eq!(
        p.provider
            .enable_keyboard(keymap_file(MAP), 25, 350)
            .unwrap_err()
            .kind(),
        Unsupported
    );
    let mut p = Pair::new(5);
    assert_eq!(
        p.provider
            .enable_keyboard(keymap_file(MAP), 25, 350)
            .unwrap_err()
            .kind(),
        InvalidInput
    );
    let (server, _peer) = UnixStream::pair().unwrap();
    let mut provider = Provider::interactive(server, |_| {}).unwrap();
    assert_eq!(provider.dispatch().unwrap(), Turn::Idle);
    assert_eq!(
        provider.enable_cursor_shape().unwrap_err().kind(),
        InvalidInput
    );
    assert_eq!(
        provider
            .enable_keyboard(keymap_file(MAP), 25, 350)
            .unwrap_err()
            .kind(),
        InvalidInput
    );

    let (server, _peer) = UnixStream::pair().unwrap();
    let mut provider = Provider::interactive(server, |_| {}).unwrap();
    for bytes in [
        &[][..], b"not a keymap\0", &MAP[..MAP.len() - 1],
        &[MAP, b"\0"].concat(), &[MAP, b"trailing\0"].concat(),
        b"xkb_keymap { xkb_keycodes { include \"evdev\" }; xkb_types {}; xkb_compatibility {}; xkb_symbols {}; };\0",
    ] {
        assert_eq!(provider.enable_keyboard(keymap_file(bytes), 25, 350).unwrap_err().kind(), InvalidInput);
    }
    for (rate, delay) in [(-1, 350), (25, -1)] {
        assert_eq!(
            provider
                .enable_keyboard(keymap_file(MAP), rate, delay)
                .unwrap_err()
                .kind(),
            InvalidInput
        );
    }
    provider.enable_keyboard(keymap_file(MAP), 0, 0).unwrap();
    assert_eq!(
        provider
            .enable_keyboard(keymap_file(MAP), 25, 350)
            .unwrap_err()
            .kind(),
        InvalidInput
    );
}

#[test]
fn keyboard_only_client_gets_ordered_keys_and_modifiers_without_double_repeat() {
    use ErrorKind::{InvalidInput, NotConnected};
    let mut p = Pair::configured(4, false, true);
    let window = p.surface();
    let a = p.map(&window);
    let b = p.map(&p.surface());
    p.reject(a, 1, Input::Focus(true), NotConnected);
    let keyboard = p.keyboard();
    assert!(p.keys().is_empty());
    p.reject(a, 1, key(30, true, false), InvalidInput);
    assert!(p.send(a, 1, Input::Focus(true)).is_empty());
    assert_eq!(p.provider.pointer_target(), None);
    assert!(matches!(&p.keys()[..],
        [Kb::Enter { serial, surface, keys },
         Kb::Modifiers { serial: m, mods_depressed: 0, mods_latched: 0, mods_locked: 0, group: 0 }]
        if *serial != 0 && serial == m && *surface == window && keys.is_empty()
    ));
    p.reject(a, 2, DOWN, NotConnected);
    p.reject(b, 2, key(30, true, false), InvalidInput);
    for event in [
        key(0, true, false),
        key(0x300, true, false),
        key(30, false, false),
        key(30, true, true),
        key(30, false, true),
    ] {
        p.reject(a, 2, event, InvalidInput);
    }
    p.provider
        .input_with_modifiers(
            Sample {
                target: a,
                serial: 2,
                event: key(42, true, false),
            },
            1,
            2,
            4,
            3,
        )
        .unwrap();
    assert!(p.read().is_empty());
    assert!(matches!(p.keys()[..],
        [Kb::Key { serial, key: 42, state: WEnum::Value(KeyState::Pressed), .. },
         Kb::Modifiers { serial: m, mods_depressed: 1, mods_latched: 2, mods_locked: 4, group: 3 }]
        if serial == m && serial != 0
    ));
    p.reject(a, 3, key(42, true, false), InvalidInput);
    p.send(a, 3, key(30, true, false));
    p.provider
        .input(Sample {
            target: a,
            serial: 5,
            event: key(30, true, true),
        })
        .unwrap();
    p.reject(a, 5, key(30, false, false), InvalidInput);
    assert_eq!(
        p.provider.modifiers(a, 5, 0, 0, 0, 0).unwrap_err().kind(),
        InvalidInput
    );
    assert_eq!(
        p.provider.modifiers(b, 6, 0, 0, 0, 0).unwrap_err().kind(),
        InvalidInput
    );
    p.provider.modifiers(a, 6, 8, 0, 2, 1).unwrap();
    p.reject(a, 6, key(30, false, false), InvalidInput);
    p.read();
    p.send(a, 7, key(30, false, false));
    assert!(matches!(p.keys()[..],
        [Kb::Key { serial: d, key: 30, state: WEnum::Value(KeyState::Pressed), .. },
         Kb::Modifiers { serial: m, mods_depressed: 8, mods_latched: 0, mods_locked: 2, group: 1 },
         Kb::Key { serial: u, key: 30, state: WEnum::Value(KeyState::Released), .. }]
        if d < m && m < u
    ));
    p.send(a, 8, Input::Focus(false));
    assert!(matches!(&p.keys()[..],
        [Kb::Key { serial: r, key: 42, state: WEnum::Value(KeyState::Released), .. },
         Kb::Modifiers { serial: m, mods_depressed: 0, mods_latched: 0, mods_locked: 0, group: 0 },
         Kb::Leave { surface, serial: l }]
        if r < m && m < l && *surface == window
    ));
    p.reject(a, 9, key(42, false, false), InvalidInput);
    keyboard.release();
    p.sync();
    p.reject(a, 9, Input::Focus(true), NotConnected);
}

#[test]
fn late_keyboard_receives_native_evdev_array_and_shared_focus_survives_device_release() {
    use ErrorKind::{InvalidInput, NotConnected};
    let mut p = Pair::configured(5, true, true);
    let window = p.surface();
    let a = p.map(&window);
    let pointer = p.client.pointer.clone().unwrap();
    let enter = p.enter(a, 1);
    p.reject(a, 2, key(30, true, false), NotConnected);
    let first = p.keyboard();
    assert!(
        matches!(&p.keys()[..], [Kb::Enter { keys, surface, .. }, Kb::Modifiers { .. }]
        if keys.is_empty() && *surface == window)
    );
    p.send(a, 2, key(42, true, false));
    p.send(a, 3, key(30, true, false));
    p.provider.modifiers(a, 4, 1, 8, 4, 2).unwrap();
    p.read();
    assert_eq!(p.keys().len(), 3);
    let second = p.keyboard();
    assert!(matches!(&p.keys()[..],
        [Kb::Enter { keys, surface, serial },
         Kb::Modifiers { serial: m, mods_depressed: 1, mods_latched: 8, mods_locked: 4, group: 2 }]
        if *surface == window && serial == m && *keys == [30u32.to_ne_bytes(), 42u32.to_ne_bytes()].concat()
    ));
    pointer.set_cursor(enter, None, 0, 0);
    first.release();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Hidden);
    p.send(a, 5, DOWN);
    pointer.release();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    assert_eq!(p.provider.pointer_target(), None);
    p.reject(a, 6, UP, NotConnected);
    p.send(a, 6, key(30, false, false));
    assert!(matches!(
        p.keys()[..],
        [Kb::Key {
            key: 30,
            state: WEnum::Value(KeyState::Released),
            ..
        }]
    ));
    let pointer = p.client.seat.as_ref().unwrap().get_pointer(&p.q, ());
    assert!(matches!(p.sync()[..], [Wire::Enter { serial, .. }, Wire::Frame] if serial != enter));
    assert_eq!(p.provider.pointer_target(), Some(a));
    pointer.set_cursor(enter, None, 0, 0);
    second.release();
    p.sync();
    assert_eq!(p.provider.cursor(), Cursor::Default);
    p.reject(a, 7, UP, InvalidInput);
    p.reject(a, 7, key(42, false, false), NotConnected);
    p.send(a, 7, DOWN);
    let _rebound = p.keyboard();
    assert!(matches!(&p.keys()[..],
        [Kb::Enter { keys, .. }, Kb::Modifiers { mods_depressed: 0, mods_latched: 0, mods_locked: 0, group: 0, .. }]
        if keys.is_empty()
    ));
    p.reject(a, 8, key(42, false, false), InvalidInput);
    p.send(a, 8, UP);
}

#[test]
fn old_keyboard_skips_repeat_info_and_releases_on_switch_and_unmap() {
    let mut p = Pair::configured(3, false, true);
    let first = p.surface();
    let second = p.surface();
    let a = p.map(&first);
    let b = p.map(&second);
    let _keyboard = p.keyboard();
    assert!(p.keys().is_empty());
    p.send(a, 1, Input::Focus(true));
    p.send(a, 2, key(30, true, false));
    p.keys();
    p.provider
        .input_with_modifiers(
            Sample {
                target: b,
                serial: 3,
                event: Input::Focus(true),
            },
            0,
            0,
            2,
            0,
        )
        .unwrap();
    p.read();
    assert!(matches!(&p.keys()[..],
        [Kb::Key { serial: r, key: 30, state: WEnum::Value(KeyState::Released), .. },
         Kb::Leave { serial: l, surface: old },
         Kb::Enter { serial: e, surface: new, keys },
         Kb::Modifiers { serial: m, mods_locked: 2, .. }]
        if *old == first && *new == second && r < l && l < e && e == m && keys.is_empty()
    ));
    p.reject(b, 4, key(30, false, false), ErrorKind::InvalidInput);
    p.send(b, 4, key(42, true, false));
    second.attach(None, 0, 0);
    second.commit();
    p.attach(&second, 0, 0);
    p.sync();
    assert!(matches!(&p.keys()[..],
        [Kb::Key { key: 42, state: WEnum::Value(KeyState::Pressed), .. },
         Kb::Key { key: 42, state: WEnum::Value(KeyState::Released), .. },
         Kb::Modifiers { mods_locked: 0, .. }, Kb::Leave { surface, .. }] if *surface == second
    ));
    p.reject(b, 5, key(30, true, false), ErrorKind::InvalidInput);
    p.send(b, 5, Input::Focus(true));
    second.destroy();
    p.sync();
    p.reject(b, 6, key(30, true, false), ErrorKind::InvalidInput);
}
