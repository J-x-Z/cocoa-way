//! Single-client seat. Input ordering and Wayland serials are separate.
mod keyboard;
mod protocol;
mod relative;
mod selection;
mod shape;

use std::{
    collections::BTreeSet,
    fs::File,
    io,
    time::{Duration, Instant},
};

use cocoa_way_core::input::{Event as Input, Sample, WindowAction, WindowRequest};
use keyboard::Keyboard;
use wayland_backend::server::ClientId;
use wayland_server::{
    DisplayHandle, Resource,
    protocol::{
        wl_pointer::{Axis, ButtonState, WlPointer},
        wl_seat::WlSeat,
        wl_surface::WlSurface,
    },
};

use crate::{Key, Provider, State};

/// The client's current selection, independent of the frame sink.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    /// No active client selection (including after leave or cursor destruction).
    #[default]
    Default,
    /// The client explicitly requested a null cursor.
    Hidden,
    /// Explicit wp_cursor_shape_device_v1 shape (1..=34), including named default (1).
    Named(u32),
    /// Use this surface's latest attached frame, or draw nothing while detached.
    /// The signed hotspot is in surface-local logical coordinates.
    Surface { key: Key, hotspot: (i32, i32) },
}

struct Focus {
    key: Key,
    entered: u64,
    surface: WlSurface,
    // The host and keyboard target the compound window. The pointer
    // addresses the frontmost accepting layer in surface-local coordinates.
    pointer: Option<(WlSurface, (i64, i64))>,
    enter_serial: u32,
    position: (i32, i32),
    pressed: BTreeSet<u16>,
    keys: keyboard::Keys,
    popup_press: Option<(u32, Instant)>,
}

impl Focus {
    fn local(&self) -> (f64, f64) {
        let (ox, oy) = self.pointer.as_ref().map_or((0, 0), |p| p.1);
        let coord =
            |v: i32, origin: i64| (i64::from(v) - origin).clamp(-8_388_608, 8_388_607) as f64;
        (coord(self.position.0, ox), coord(self.position.1, oy))
    }

    fn enter(&self, pointer: &WlPointer) {
        let Some((surface, _)) = &self.pointer else {
            return;
        };
        let (x, y) = self.local();
        pointer.enter(self.enter_serial, surface, x, y);
        frame(pointer);
    }

    fn redirect(
        &mut self,
        tree: &crate::subsurface::Tree,
        pointers: &[WlPointer],
        serial: &mut u32,
    ) -> bool {
        let old = self.pointer.as_ref().map(|p| &p.0);
        let target = if self.pressed.is_empty() {
            tree.pick(self.key, self.position, None)
        } else {
            // An implicit grab must never send the release to another surface.
            let Some(grab) = old else { return false };
            if grab.is_alive() {
                if let Some(current) = tree.pick(self.key, self.position, Some(grab)) {
                    self.pointer = Some(current);
                }
                return false;
            }
            None
        };
        if target.as_ref().map(|p| &p.0) == old {
            self.pointer = target;
            return false;
        }
        if let Some(surface) = old.filter(|s| s.is_alive()) {
            let leave = next(serial);
            for p in pointers {
                p.leave(leave, surface);
                frame(p);
            }
        }
        self.pointer = target;
        self.enter_serial = next(serial);
        for p in pointers {
            self.enter(p);
        }
        true
    }
}

pub(crate) struct Seat {
    client: ClientId,
    pointers: Vec<WlPointer>,
    shapes: Option<shape::Bindings>,
    relative: Option<relative::Pointers>,
    constraints: Option<relative::Constraints>,
    keyboard: Option<Keyboard>,
    clipboard: Option<selection::Selection>,
    dispatched: bool,
    window_focus: bool,
    toplevel_activation: bool,
    last: u64,
    focus: Option<Focus>,
    cursor: Cursor,
}

fn next(serial: &mut u32) -> u32 {
    *serial = serial.wrapping_add(1).max(1);
    *serial
}

fn frame(pointer: &WlPointer) {
    if pointer.version() >= 5 {
        pointer.frame();
    }
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

impl Seat {
    pub(crate) fn repick(&mut self, tree: &crate::subsurface::Tree, serial: &mut u32, time: u32) {
        if self.constraints.as_ref().is_none_or(|c| c.active.is_none())
            && let Some(focus) = &mut self.focus
        {
            let before = focus.local();
            if focus.redirect(tree, &self.pointers, serial) {
                self.cursor = Cursor::Default;
            } else if focus.pointer.is_some() && before != focus.local() {
                // Buttons have no coordinates. A moving surface can move
                // underneath a stationary pointer, even during a grab.
                let (x, y) = focus.local();
                for p in &self.pointers {
                    p.motion(time, x, y);
                    frame(p);
                }
            }
        }
    }

    pub fn register(handle: &DisplayHandle, client: ClientId) -> Self {
        handle.create_global::<State, WlSeat, _>(5, ());
        Self {
            client,
            pointers: Vec::new(),
            shapes: None,
            relative: None,
            constraints: None,
            keyboard: None,
            clipboard: None,
            dispatched: false,
            window_focus: false,
            toplevel_activation: false,
            last: 0,
            focus: None,
            cursor: Cursor::Default,
        }
    }

    fn keyboard_bound(&self) -> bool {
        self.keyboard
            .as_ref()
            .is_some_and(|k| !k.devices.is_empty())
    }

    fn cursor_focus(&self, pointer: &WlPointer, serial: u32) -> Option<&Focus> {
        self.focus.as_ref().filter(|f| {
            f.pointer.is_some() && f.enter_serial == serial && self.pointers.contains(pointer)
        })
    }

    fn check_serial(&self, serial: u64) -> io::Result<()> {
        if serial <= self.last {
            return Err(invalid("stale input serial"));
        }
        Ok(())
    }

    pub(crate) fn take_popup_press(&mut self, seat: &WlSeat, parent: Key, serial: u32) -> bool {
        // There is exactly one seat global. Multiple live bindings name the same seat.
        if !seat
            .client()
            .is_some_and(|client| client.id() == self.client)
        {
            return false;
        }
        let Some(focus) = self.focus.as_mut().filter(|f| f.key == parent) else {
            return false;
        };
        focus
            .popup_press
            .take_if(|(seq, at)| *seq == serial && at.elapsed() <= Duration::from_secs(5))
            .is_some()
    }

    fn leave(&mut self, serial: &mut u32, started: Instant) {
        let Some(focus) = self.focus.take() else {
            return;
        };
        if let Some(constraints) = &mut self.constraints {
            constraints.unlock();
        }
        if let Some(board) = &mut self.clipboard {
            board.leave();
        }
        self.cursor = Cursor::Default;
        let time = started.elapsed().as_millis() as u32;
        if let Some(keyboard) = &self.keyboard {
            focus.keys.leave(keyboard, serial, time, &focus.surface);
        }
        let Some((target, _)) = focus.pointer else {
            return;
        };
        for code in focus.pressed {
            let seq = next(serial);
            for p in &self.pointers {
                p.button(seq, time, code.into(), ButtonState::Released);
                frame(p);
            }
        }
        let seq = next(serial);
        for p in &self.pointers {
            if target.is_alive() {
                p.leave(seq, &target);
            }
            frame(p);
        }
    }

    pub fn destroyed(&mut self, key: Key, serial: &mut u32, started: Instant) {
        if self.focus.as_ref().is_some_and(|f| f.key == key) {
            self.leave(serial, started);
        }
        if let Some(constraints) = &mut self.constraints {
            constraints.remove_surface(key);
        }
        if matches!(self.cursor, Cursor::Surface { key: k, .. } if k == key) {
            self.cursor = Cursor::Default;
        }
    }

    pub fn offset_cursor(&mut self, key: Key, (x, y): (i32, i32)) {
        if let Cursor::Surface { key: k, hotspot } = &mut self.cursor
            && *k == key
        {
            hotspot.0 = hotspot.0.saturating_sub(x);
            hotspot.1 = hotspot.1.saturating_sub(y);
        }
    }
}

impl State {
    pub fn check_pointer_focus(&mut self) {
        let Some(seat) = &mut self.seat else { return };
        // Provider::dispatch calls this even on an idle turn.
        seat.dispatched = true;
        if let Some(focus) = &seat.focus
            && !self
                .surfaces
                .get(&focus.surface.id())
                .is_some_and(|s| s.mapped())
        {
            seat.leave(&mut self.serial, self.started);
            self.set_active_toplevel(None);
        }
    }
}

impl Provider {
    /// Add wl_keyboard to an interactive seat, once, before the first dispatch.
    ///
    /// Supply a dedicated, immutable, mmap-readable file (e.g. a sealed Linux
    /// memfd) containing only a trusted, expanded XKB text v1 keymap including
    /// one trailing NUL (at most 1 MiB). The client receives this fd. The caller
    /// must compile the map and ensure immutability; this checks framing, not
    /// XKB semantics. No path is opened or resolved by the provider.
    ///
    /// Repeat is client-side. For v4+ rate is in keys/sec (0 disables repeat)
    /// and delay is in milliseconds. Older clients choose their own defaults.
    pub fn enable_keyboard(
        &mut self,
        keymap: File,
        repeat_rate: i32,
        repeat_delay: i32,
    ) -> io::Result<()> {
        let (seat, _) = self.input_seat()?;
        if seat.dispatched || seat.keyboard.is_some() {
            return Err(invalid("enable keyboard once before dispatch"));
        }
        seat.keyboard = Some(Keyboard::new(keymap, repeat_rate, repeat_delay)?);
        Ok(())
    }

    fn input_seat(&mut self) -> io::Result<(&mut Seat, &mut u32)> {
        if self.peer.0.get().is_some() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let seat = self.state.seat.as_mut().ok_or(io::ErrorKind::Unsupported)?;
        Ok((seat, &mut self.state.serial))
    }

    fn connected_seat(&self) -> Option<&Seat> {
        self.state
            .seat
            .as_ref()
            .filter(|_| self.peer.0.get().is_none())
    }

    /// Focused surface while a pointer is bound, including during a lock.
    /// Keyboard-only focus and disconnected peers have no pointer target.
    pub fn pointer_target(&self) -> Option<Key> {
        let seat = self.connected_seat()?;
        let focus = seat.focus.as_ref()?;
        (!seat.pointers.is_empty()).then_some(focus.key)
    }

    /// The ingress serial disambiguates a leave and re-entry on the same surface.
    /// This is not the 32-bit serial delivered to Wayland clients.
    pub fn keyboard_target(&self) -> Option<(Key, u64)> {
        let seat = self.connected_seat()?;
        let focus = seat.focus.as_ref()?;
        seat.keyboard_bound().then_some((focus.key, focus.entered))
    }

    /// Read the selection after dispatching client requests. An active lock
    /// hides the cursor without discarding the client's selection. Non-interactive
    /// providers and disconnected peers always return [Cursor::Default].
    pub fn cursor(&self) -> Cursor {
        self.connected_seat().map_or(Cursor::Default, |seat| {
            if seat.locked_pointer().is_some() {
                Cursor::Hidden
            } else {
                seat.cursor
            }
        })
    }

    /// A linked native window may get focus before the toolkit asks for
    /// seat devices. Keep the enter, but never queue stale input for late binds.
    pub fn enable_window_focus(&mut self) -> io::Result<()> {
        let (seat, _) = self.input_seat()?;
        if seat.dispatched || seat.window_focus {
            return Err(invalid("enable window focus once before dispatch"));
        }
        seat.window_focus = true;
        Ok(())
    }

    /// Mirror host focus to the mapped xdg_toplevel, including focus on its
    /// popups. Opt in once after [Self::enable_window_focus], before dispatch.
    /// Activation and resize share the same configure/ack backpressure.
    pub fn enable_toplevel_activation(&mut self) -> io::Result<()> {
        let (seat, _) = self.input_seat()?;
        if seat.dispatched || !seat.window_focus || seat.toplevel_activation {
            return Err(invalid(
                "enable toplevel activation once after window focus before dispatch",
            ));
        }
        seat.toplevel_activation = true;
        Ok(())
    }

    /// Enable the xdg-shell v1 popup subset once, after [Self::enable_toplevel_events]
    /// and [Self::enable_window_focus], before dispatch. Allows 32 live positioners
    /// and up to [cocoa_way_core::raster::MAX_POPUPS] popup surfaces per connection
    /// (one chain per mapped toplevel, counted until wl_surface destruction).
    /// Requested adjustments use the root wl_surface as the work area, not
    /// wl_output or the immediate parent menu. The host clips to that root.
    /// No reactive repositioning, popup resize or subsurface geometry. A null
    /// attachment ends a mapped popup; destroy popup roles innermost first.
    ///
    /// A grab needs the focused parent's latest button/key press (once, within
    /// five seconds). The host still supplies focus and outside-click dismissal
    /// via [Self::input] and [Self::window_request]; no native grab is installed.
    /// Pointer and keyboard share host-directed focus, including during grabs.
    pub fn enable_popups(&mut self) -> io::Result<()> {
        if self.dispatched || self.state.positioners.is_some() || !self.state.report_toplevels {
            return Err(invalid(
                "enable popups once after toplevel reporting before dispatch",
            ));
        }
        if !self.input_seat()?.0.window_focus {
            return Err(invalid("enable window focus before popups"));
        }
        self.state.positioners = Some(Default::default());
        Ok(())
    }

    /// Deliver an ordered host request. Reject requests after a concurrent unmap;
    /// never redirect a stale request to a surface with a reused object id.
    /// Closing a popup sends popup_done and synchronously reports detached
    /// images to the sink, descendants first. Popup resize is unsupported.
    pub fn window_request(&mut self, req: WindowRequest) -> io::Result<()> {
        let (seat, _) = self.input_seat()?;
        seat.check_serial(req.serial)?;
        if let WindowAction::Resize(size) | WindowAction::Configure(size, _) = req.action
            && !size.valid()
        {
            return Err(invalid("invalid window geometry"));
        }
        let (id, shell) = self
            .state
            .surfaces
            .iter_mut()
            .find(|(_, s)| s.key == req.target && s.mapped())
            .and_then(|(id, s)| Some((id.clone(), s.shell.as_mut()?)))
            .ok_or(io::ErrorKind::NotFound)?;
        if shell.is_popup() {
            if req.action != WindowAction::Close {
                return Err(io::ErrorKind::Unsupported.into());
            }
            self.state.dismiss_popup(&id);
            self.state.check_pointer_focus();
        } else {
            shell.request(req.action, &mut self.state.serial);
        }
        self.flush_input(req.serial)
    }

    /// Deliver a sample to bound seat devices and immediately flush.
    /// Start with Focus(true) on an attached, non-cursor surface (enter at 0,0).
    /// Switching focus releases pressed buttons and keys before the new enter.
    /// Absolute coordinates are logical integers, scroll and relative deltas signed 24.8,
    /// and button and key codes are Linux evdev codes (no XKB +8 offset).
    /// A repeat for a held key consumes its serial without another press.
    /// Use [Self::input_with_modifiers] or [Self::modifiers] for XKB state.
    ///
    /// Returns NotConnected without the corresponding bound device (either
    /// device for focus) or after disconnect, Unsupported for non-interactive
    /// providers or input without the corresponding [Self::enable_keyboard],
    /// [Self::enable_relative_pointer] or [Self::enable_pointer_constraints],
    /// and InvalidInput for stale, unfocused or invalid transitions.
    /// Serials are nonzero and strictly increasing across the connection. A
    /// validation error consumes nothing. A flush error occurs *after* acceptance:
    /// on WouldBlock, flush via dispatch rather than replaying the sample.
    pub fn input(&mut self, sample: Sample) -> io::Result<()> {
        self.send_input(sample, None, None)
    }

    /// Both vectors belong to the same event. Capture may have ended since
    /// the sender queued it. Refuse delivery to a different lock or surface.
    pub fn input_relative_pair(
        &mut self,
        sample: Sample,
        unaccelerated: [i32; 2],
    ) -> io::Result<()> {
        if !matches!(sample.event, Input::Relative { .. })
            || self.locked_pointer() != Some(sample.target)
        {
            return Err(invalid("paired motion requires the active pointer lock"));
        }
        self.send_input(sample, None, Some(unaccelerated))
    }

    /// Like [Self::input], with the caller's post-event XKB masks and effective
    /// layout. Only for Focus(true) and key samples. Sends changed modifiers
    /// after the key using its Wayland serial, or always after enter.
    pub fn input_with_modifiers(
        &mut self,
        sample: Sample,
        depressed: u32,
        latched: u32,
        locked: u32,
        group: u32,
    ) -> io::Result<()> {
        self.send_input(sample, Some([depressed, latched, locked, group]), None)
    }

    /// Independently update the focused keyboard's XKB state. Use the same
    /// increasing input serial stream as [Self::input], not a Wayland serial.
    pub fn modifiers(
        &mut self,
        target: Key,
        serial: u64,
        depressed: u32,
        latched: u32,
        locked: u32,
        group: u32,
    ) -> io::Result<()> {
        let (seat, wire) = self.input_seat()?;
        let keyboard = seat.keyboard.as_ref().ok_or(io::ErrorKind::Unsupported)?;
        seat.check_serial(serial)?;
        if keyboard.devices.is_empty() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let focus = seat
            .focus
            .as_mut()
            .filter(|f| f.key == target)
            .ok_or_else(|| invalid("wrong keyboard focus"))?;
        let masks = [depressed, latched, locked, group];
        focus.keys.update(keyboard, masks, next(wire));
        self.flush_input(serial)
    }

    fn send_input(
        &mut self,
        sample: Sample,
        masks: Option<[u32; 4]>,
        unaccelerated: Option<[i32; 2]>,
    ) -> io::Result<()> {
        use io::ErrorKind::{NotConnected, Unsupported};
        if self.peer.0.get().is_some() {
            return Err(NotConnected.into());
        }
        let state = &mut self.state;
        let seat = state.seat.as_mut().ok_or(Unsupported)?;
        if masks.is_some() && !matches!(sample.event, Input::Focus(true) | Input::Key { .. }) {
            return Err(invalid("modifiers require enter or key"));
        }
        let masks =
            if seat.window_focus && seat.keyboard.is_none() && sample.event == Input::Focus(true) {
                None
            } else {
                masks
            };
        if seat.keyboard.is_none() && (masks.is_some() || matches!(sample.event, Input::Key { .. }))
        {
            return Err(Unsupported.into());
        }
        let bound = match sample.event {
            Input::Relative { .. } => !seat.relative.as_ref().ok_or(Unsupported)?.is_empty(),
            Input::Lock(_) if seat.constraints.is_none() => return Err(Unsupported.into()),
            Input::Key { .. } => seat.keyboard_bound(),
            Input::Focus(_) => {
                seat.window_focus || !seat.pointers.is_empty() || seat.keyboard_bound()
            }
            _ => !seat.pointers.is_empty(),
        };
        seat.check_serial(sample.serial)?;
        if !bound {
            return Err(io::Error::new(
                NotConnected,
                "no matching bound seat device",
            ));
        }
        let serial = &mut state.serial;
        if sample.event == Input::Focus(true) {
            if seat.focus.as_ref().is_some_and(|f| f.key == sample.target) {
                return Err(invalid("duplicate focus"));
            }
            let (id, _) = state
                .surfaces
                .iter()
                .find(|(_, s)| {
                    s.key == sample.target && s.mapped() && !s.cursor_role && !s.sub_role
                })
                .ok_or_else(|| invalid("not a mapped input target"))?;
            let surface = WlSurface::from_id(&self.display.handle(), id.clone())
                .map_err(|_| invalid("dead surface"))?;
            seat.leave(serial, state.started);
            let focus = Focus {
                key: sample.target,
                entered: sample.serial,
                pointer: match &state.tree {
                    Some(tree) => tree.pick(sample.target, (0, 0), None),
                    None => Some((surface.clone(), (0, 0))),
                },
                surface,
                enter_serial: next(serial),
                position: (0, 0),
                pressed: BTreeSet::new(),
                keys: keyboard::Keys::new(masks.unwrap_or_default()),
                popup_press: None,
            };
            for p in &seat.pointers {
                focus.enter(p);
            }
            if let Some(board) = &mut seat.clipboard {
                board.enter(&self.display.handle(), focus.enter_serial);
            }
            if let Some(keyboard) = &seat.keyboard {
                for device in &keyboard.devices {
                    focus.enter_keyboard(device);
                }
            }
            seat.focus = Some(focus);
        } else {
            let focus = seat
                .focus
                .as_mut()
                .filter(|f| f.key == sample.target)
                .ok_or_else(|| invalid("wrong input focus"))?;
            let elapsed = state.started.elapsed();
            let time = elapsed.as_millis() as u32;
            match sample.event {
                Input::Focus(false) => seat.leave(serial, state.started),
                Input::Key { code, down, repeat } => {
                    let keyboard = seat.keyboard.as_ref().unwrap();
                    let edge = focus.keys.transition(code, down, repeat)?;
                    let seq = next(serial);
                    if let Some(edge) = edge {
                        keyboard.key(seq, time, code, edge);
                        if down && state.positioners.is_some() {
                            focus.popup_press = Some((seq, Instant::now()));
                        }
                        if let Some(board) = &mut seat.clipboard {
                            board.authorize(seq);
                        }
                    }
                    if let Some(masks) = masks {
                        focus.keys.update(keyboard, masks, seq);
                    }
                }
                Input::Absolute { x, y } => {
                    if x.checked_mul(256).is_none() || y.checked_mul(256).is_none() {
                        return Err(invalid("motion outside Wayland fixed range"));
                    }
                    if seat.constraints.as_ref().is_none_or(|c| c.active.is_none()) {
                        focus.position = (x, y);
                        if let Some(tree) = &state.tree
                            && focus.redirect(tree, &seat.pointers, serial)
                        {
                            seat.cursor = Cursor::Default;
                        }
                        if focus.pointer.is_some() {
                            let (x, y) = focus.local();
                            for p in &seat.pointers {
                                p.motion(time, x, y);
                                frame(p);
                            }
                        }
                    }
                }
                Input::Relative { dx, dy } => {
                    seat.relative.as_ref().unwrap().motion(
                        elapsed.as_micros() as u64,
                        [dx, dy],
                        unaccelerated.unwrap_or([dx, dy]),
                    );
                }
                Input::Lock(active) => {
                    seat.constraints
                        .as_mut()
                        .unwrap()
                        .set_lock(focus.key, active)?;
                }
                Input::Button { code, down } => {
                    let edge = match down {
                        true if code != 0 && focus.pressed.insert(code) => ButtonState::Pressed,
                        false if focus.pressed.remove(&code) => ButtonState::Released,
                        _ => return Err(invalid("invalid button transition")),
                    };
                    let seq = next(serial);
                    if down && focus.pointer.is_some() && state.positioners.is_some() {
                        focus.popup_press = Some((seq, Instant::now()));
                    }
                    if focus.pointer.is_some() {
                        if let Some(board) = &mut seat.clipboard {
                            board.authorize(seq);
                        }
                        for p in &seat.pointers {
                            p.button(seq, time, code.into(), edge);
                            frame(p);
                        }
                    }
                    if !down && let Some(tree) = &state.tree {
                        seat.repick(tree, serial, time);
                    }
                }
                Input::Scroll { dx, dy } => {
                    if dx == 0 && dy == 0 {
                        return Err(invalid("empty scroll"));
                    }
                    for p in seat.pointers.iter().filter(|_| focus.pointer.is_some()) {
                        if dx != 0 {
                            p.axis(time, Axis::HorizontalScroll, f64::from(dx) / 256.0);
                        }
                        if dy != 0 {
                            p.axis(time, Axis::VerticalScroll, f64::from(dy) / 256.0);
                        }
                        frame(p);
                    }
                }
                _ => return Err(Unsupported.into()),
            }
        }
        if seat.toplevel_activation && matches!(sample.event, Input::Focus(_)) {
            let target = seat.focus.as_ref().map(|f| f.surface.id());
            state.set_active_toplevel(target);
        }
        self.flush_input(sample.serial)
    }

    fn flush_input(&mut self, serial: u64) -> io::Result<()> {
        let seat = self.state.seat.as_mut().unwrap();
        seat.last = serial;
        self.display.backend().flush(Some(seat.client.clone()))?;
        if self.peer.0.get().is_some() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }
}
