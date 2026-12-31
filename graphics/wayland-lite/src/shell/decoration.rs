//! The native application viewer owns the title bar, resize edges and controls.
//! Clients which do not bind this protocol keep their original decorations.
use super::{Role, Shell};
use crate::{Provider, State};
use std::io;
use wayland_backend::server::ObjectId;
use wayland_protocols::xdg::decoration::zv1::server::{
    zxdg_decoration_manager_v1::{self as manager, ZxdgDecorationManagerV1 as Manager},
    zxdg_toplevel_decoration_v1::{
        self as toplevel, Error, Mode, ZxdgToplevelDecorationV1 as Frame,
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

impl Provider {
    /// Opt in before dispatch, only when every mapped toplevel has host chrome.
    pub fn enable_server_decorations(&mut self) -> io::Result<()> {
        if self.dispatched || self.state.seat.is_none() || self.server_decorations {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.display
            .handle()
            .create_global::<State, Manager, _>(1, ());
        self.server_decorations = true;
        Ok(())
    }
}

pub(super) struct Decoration {
    resource: Frame,
    first: Initial,
    requested: bool,
}

// A client may bind after the first bare xdg configure. An ack of that
// earlier serial cannot authorize a buffer for the new decoration.
enum Initial {
    Unsent,
    Sent(u32),
    Acked,
}

impl Decoration {
    pub(super) fn configure(&mut self, serial: u32) {
        if matches!(self.first, Initial::Unsent) {
            self.first = Initial::Sent(serial);
        } else if !self.requested {
            return;
        }
        self.requested = false;
        self.resource.configure(Mode::ServerSide);
    }

    pub(super) fn ack(&mut self, consumed: &[u32]) {
        if let Initial::Sent(serial) = self.first
            && consumed.contains(&serial)
        {
            self.first = Initial::Acked;
        }
    }

    pub(super) fn unmap(&mut self) {
        self.first = Initial::Unsent;
        self.requested = false;
    }

    pub(super) fn can_attach(&self) -> bool {
        if matches!(self.first, Initial::Acked) {
            return true;
        }
        self.resource.post_error(
            Error::UnconfiguredBuffer,
            "ack the decoration configure first",
        );
        false
    }

    pub(super) fn orphaned(&self) {
        self.resource.post_error(
            Error::Orphaned,
            "destroy the decoration before its toplevel",
        );
    }
}

impl Shell {
    fn configure_decoration(&mut self, serial: &mut u32) {
        // Before the first empty commit, coalesce preferences into its configure.
        // Afterwards respond even when the last configure is still outstanding:
        // clients may defer their ack until they receive our mode decision.
        if self.configured || !self.pending.is_empty() {
            self.configure(serial);
        }
    }
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let manager::Request::GetToplevelDecoration { id, toplevel } = request else {
            return;
        };
        let key = toplevel.data::<ObjectId>().expect("our xdg_toplevel");
        let frame = init.init(id, key.clone());
        let Some(surface) = state.surfaces.get_mut(key) else {
            return frame.post_error(Error::Orphaned, "missing surface");
        };
        let attached = surface.has_buffer();
        let Some(shell) = surface
            .shell
            .as_mut()
            .filter(|s| matches!(&s.role, Some(Role::Top(top)) if top == &toplevel))
        else {
            return frame.post_error(Error::Orphaned, "missing toplevel");
        };
        if shell.decoration.is_some() {
            return frame.post_error(Error::AlreadyConstructed, "toplevel already decorated");
        }
        if attached {
            return frame.post_error(
                Error::UnconfiguredBuffer,
                "buffer attached before decoration",
            );
        }
        shell.decoration = Some(Decoration {
            resource: frame,
            first: Initial::Unsent,
            requested: false,
        });
        shell.configure_decoration(&mut state.serial);
    }
}

impl Dispatch<Frame, ObjectId> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        frame: &Frame,
        request: toplevel::Request,
        surface: &ObjectId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use toplevel::Request;
        let Some(shell) = state
            .surfaces
            .get_mut(surface)
            .and_then(|s| s.shell.as_mut())
        else {
            return frame.post_error(Error::Orphaned, "missing toplevel");
        };
        match request {
            Request::Destroy => shell.decoration = None,
            Request::SetMode {
                mode: WEnum::Value(Mode::ClientSide | Mode::ServerSide),
            }
            | Request::UnsetMode => {
                // The native window stays decorated even if the client prefers CSD.
                if let Some(decoration) = &mut shell.decoration {
                    decoration.requested = true;
                    shell.configure_decoration(&mut state.serial);
                }
            }
            _ => frame.post_error(Error::InvalidMode, "unknown decoration mode"),
        }
    }
}
