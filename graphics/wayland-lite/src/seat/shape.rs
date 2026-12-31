//! Optional cursor-shape v1 for the seat's wl_pointer resources.
use wayland_protocols::wp::cursor_shape::v1::server::{
    wp_cursor_shape_device_v1::{Error, Request, Shape, WpCursorShapeDeviceV1 as Device},
    wp_cursor_shape_manager_v1::{Request as Manage, WpCursorShapeManagerV1 as Manager},
};
use wayland_server::{Client, DataInit, Dispatch, GlobalDispatch, New, WEnum};

use super::{
    ClientId, Cursor, DisplayHandle, Provider, Resource, State, WlPointer, invalid, io,
    protocol::MAX_PER_DEVICE,
};

impl Provider {
    /// Advertise wp_cursor_shape_manager_v1 version 1 once before dispatch.
    /// Only wl_pointer can select a [Cursor::Named]; no tablet tools are advertised.
    pub fn enable_cursor_shape(&mut self) -> io::Result<()> {
        let dispatched = self.dispatched;
        let (seat, _) = self.input_seat()?;
        if dispatched || seat.shapes.is_some() {
            return Err(invalid("enable cursor shape once before dispatch"));
        }
        seat.shapes = Some(Bindings::default());
        self.display
            .handle()
            .create_global::<State, Manager, _>(1, ());
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    managers: usize,
    devices: usize,
}

impl State {
    fn shapes(&mut self) -> &mut Bindings {
        self.seat.as_mut().unwrap().shapes.as_mut().unwrap()
    }
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        _: &Client,
        new: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
        let bindings = state.shapes();
        bindings.managers += 1;
        if bindings.managers > MAX_PER_DEVICE {
            state.limit(dh, c"cursor shape manager limit");
        }
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        request: Manage,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let (id, pointer) = match request {
            Manage::GetPointer {
                cursor_shape_device,
                pointer,
            } => (cursor_shape_device, Some(pointer)),
            Manage::GetTabletToolV2 {
                cursor_shape_device,
                ..
            } => (cursor_shape_device, None),
            _ => return,
        };
        // Count even inert devices until destruction. Releasing the wl_pointer
        // cannot grant its surviving devices access to a replacement pointer.
        init.init(id, pointer);
        let bindings = state.shapes();
        bindings.devices += 1;
        if bindings.devices > MAX_PER_DEVICE {
            state.limit(dh, c"cursor shape device limit");
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &Manager, _: &()) {
        state.shapes().managers -= 1;
    }
}

impl Dispatch<Device, Option<WlPointer>> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        device: &Device,
        request: Request,
        pointer: &Option<WlPointer>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let (Some(pointer), Request::SetShape { serial, shape }) = (pointer, request) else {
            return;
        };
        state.check_pointer_focus();
        let seat = state.seat.as_mut().unwrap();
        if seat.cursor_focus(pointer, serial).is_none() {
            return;
        }
        // The generated enum also includes shapes introduced in version 2.
        match shape {
            WEnum::Value(shape) if shape as u32 <= Shape::ZoomOut as u32 => {
                seat.cursor = Cursor::Named(shape as u32);
            }
            _ => device.post_error(Error::InvalidShape, "invalid cursor shape for v1"),
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &Device, _: &Option<WlPointer>) {
        state.shapes().devices -= 1;
    }
}
