use wayland_server::{
    Client, DataInit, Dispatch, GlobalDispatch, New,
    protocol::{wl_keyboard::WlKeyboard, wl_pointer, wl_seat},
};

use super::*;

pub(super) const MAX_PER_DEVICE: usize = 32;

impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlSeat>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let seat = init.init(new, ());
        let mut caps = wl_seat::Capability::Pointer;
        if state.seat.as_ref().unwrap().keyboard.is_some() {
            caps |= wl_seat::Capability::Keyboard;
        }
        seat.capabilities(caps);
        if seat.version() >= 2 {
            seat.name("seat0".into());
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &WlSeat,
        request: wl_seat::Request,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use wl_seat::Request;
        match request {
            Request::GetPointer { id } => {
                state.check_pointer_focus();
                let seat = state.seat.as_mut().unwrap();
                if seat.pointers.len() >= MAX_PER_DEVICE {
                    return state.limit(dh, c"pointer limit");
                }
                let pointer = init.init(id, ());
                if let Some(focus) = &seat.focus {
                    focus.enter(&pointer);
                    let time = state.started.elapsed().as_millis() as u32;
                    for &code in &focus.pressed {
                        pointer.button(
                            next(&mut state.serial),
                            time,
                            code.into(),
                            ButtonState::Pressed,
                        );
                        frame(&pointer);
                    }
                }
                seat.pointers.push(pointer);
            }
            Request::GetKeyboard { id } => {
                state.check_pointer_focus();
                let seat = state.seat.as_mut().unwrap();
                let Some(keyboard) = &mut seat.keyboard else {
                    return resource.post_error(wl_seat::Error::MissingCapability, "no keyboard");
                };
                if keyboard.devices.len() >= MAX_PER_DEVICE {
                    return state.limit(dh, c"keyboard limit");
                }
                keyboard.bind(init.init(id, ()), seat.focus.as_ref());
            }
            Request::GetTouch { .. } => {
                resource.post_error(wl_seat::Error::MissingCapability, "no touch");
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlKeyboard,
        _: <WlKeyboard as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // release is handled by destroyed.
    }

    fn destroyed(state: &mut Self, _: ClientId, device: &WlKeyboard, _: &()) {
        let seat = state.seat.as_mut().unwrap();
        let keyboard = seat.keyboard.as_mut().unwrap();
        keyboard.devices.retain(|k| k != device);
        if keyboard.devices.is_empty() {
            if !seat.window_focus && seat.pointers.is_empty() {
                seat.focus = None;
            } else if let Some(focus) = &mut seat.focus {
                focus.keys = Default::default();
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        pointer: &WlPointer,
        request: wl_pointer::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let wl_pointer::Request::SetCursor {
            serial,
            surface,
            hotspot_x,
            hotspot_y,
        } = request
        else {
            return;
        };
        state.check_pointer_focus();
        let seat = state.seat.as_mut().unwrap();
        let Some(focus) = seat.cursor_focus(pointer, serial) else {
            return;
        };
        seat.cursor = if let Some(surface) = surface {
            let Some(s) = state.surfaces.get_mut(&surface.id()) else {
                return;
            };
            if s.key == focus.key || s.shell.is_some() || (s.had_role && !s.cursor_role) {
                return pointer.post_error(wl_pointer::Error::Role, "surface already in use");
            }
            // The role is permanent, even when a different cursor is selected.
            s.had_role = true;
            s.cursor_role = true;
            Cursor::Surface {
                key: s.key,
                hotspot: (hotspot_x, hotspot_y),
            }
        } else {
            Cursor::Hidden
        };
    }

    fn destroyed(state: &mut Self, _: ClientId, pointer: &WlPointer, _: &()) {
        let seat = state.seat.as_mut().unwrap();
        seat.remove_pointer_extensions(pointer);
        seat.pointers.retain(|p| p != pointer);
        if seat.pointers.is_empty() {
            if !seat.window_focus && !seat.keyboard_bound() {
                seat.focus = None;
            } else if let Some(focus) = &mut seat.focus {
                focus.pressed.clear();
                focus.enter_serial = next(&mut state.serial);
            }
            seat.cursor = Cursor::Default;
        }
    }
}
