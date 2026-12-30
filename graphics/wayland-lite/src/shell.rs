//! Opt-in xdg-shell v1 subset for offscreen clients.
mod decoration;
mod popup;
mod position;

use popup::Popup;
pub(crate) use position::Positioner;
use wayland_backend::server::ObjectId;
use wayland_protocols::xdg::shell::server::{
    xdg_surface::{self, Error, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use crate::State;
use cocoa_way_core::{
    Rect, Size,
    input::{WindowAction, WindowMode},
};

enum Role {
    Top(XdgToplevel),
    Popup(Popup),
}

impl crate::Provider {
    /// Only a mapped root on an advertised output can defer a redundant
    /// attachment. Do not hold back popup, cursor or legacy peer callbacks.
    pub fn can_pace_repeat(&self, key: cocoa_way_core::Key) -> bool {
        self.state.output.is_some()
            && self.state.surfaces.values().any(|s| {
                s.key == key
                    && s.mapped()
                    && matches!(
                        s.shell.as_ref().and_then(|sh| sh.role.as_ref()),
                        Some(Role::Top(_))
                    )
            })
    }
}

pub(crate) struct Shell {
    owner: XdgWmBase,
    resource: XdgSurface,
    role: Option<Role>,
    decoration: Option<decoration::Decoration>,
    child: Option<ObjectId>,
    window: Option<Rect>,
    pending_window: Option<Rect>,
    pending: Vec<u32>,
    configured: bool,
    deferred_size: Option<(Size, WindowMode)>,
    // The client's requests never change the Mac window or its Space.
    // Until ack, keep reporting the last sent layout, not a pending update.
    constrained: Option<(Size, WindowMode)>,
    activated: bool,
    sent_activated: bool,
}

impl Shell {
    fn configure(&mut self, serial: &mut u32) {
        let size = self.constrained.map_or(Size { w: 0, h: 0 }, |(s, _)| s);
        self.configure_size(serial, size);
    }

    pub(crate) fn request(&mut self, op: WindowAction, serial: &mut u32) {
        let Some(Role::Top(top)) = &self.role else {
            return;
        };
        self.deferred_size = Some(match op {
            WindowAction::Close => return top.close(),
            WindowAction::Resize(size) => (size, WindowMode::Windowed),
            WindowAction::Configure(size, mode) => (size, mode),
        });
        self.flush_updates(serial);
    }

    // Host updates share one slot behind the outstanding configure(s). A
    // focus round trip before ack cancels itself, but never a queued resize.
    fn flush_updates(&mut self, serial: &mut u32) {
        if !self.pending.is_empty() {
            return;
        }
        if let Some((size, mode)) = self.deferred_size.take() {
            self.constrained = (mode != WindowMode::Windowed).then_some((size, mode));
            self.configure_size(serial, size);
        } else if self.activated != self.sent_activated {
            self.configure(serial);
        }
    }

    fn configure_size(&mut self, serial: &mut u32, size: Size) {
        let Some(role) = &self.role else { return };
        if self.pending.len() >= 32 {
            return self
                .resource
                .post_error(Error::InvalidSerial, "too many outstanding configures");
        }
        *serial = serial.wrapping_add(1).max(1);
        self.pending.push(*serial);
        match role {
            Role::Top(top) => {
                self.sent_activated = self.activated;
                let mut states = Vec::new();
                if let Some((_, mode)) = self.constrained {
                    let state = match mode {
                        WindowMode::Maximized => xdg_toplevel::State::Maximized,
                        WindowMode::Fullscreen => xdg_toplevel::State::Fullscreen,
                        WindowMode::Windowed => unreachable!(),
                    };
                    states.extend_from_slice(&(state as u32).to_ne_bytes());
                }
                if self.activated {
                    states
                        .extend_from_slice(&(xdg_toplevel::State::Activated as u32).to_ne_bytes());
                }
                top.configure(size.w as i32, size.h as i32, states);
                if let Some(frame) = &mut self.decoration {
                    frame.configure(*serial);
                }
            }
            Role::Popup(popup) => popup.configure(),
        }
        self.resource.configure(*serial);
    }

    pub fn can_attach(&self) -> bool {
        if self
            .decoration
            .as_ref()
            .is_some_and(|frame| !frame.can_attach())
        {
            return false;
        }
        if self.role.is_none() || !self.configured || self.dismissed() {
            self.resource.post_error(
                Error::UnconfiguredBuffer,
                "ack the initial configure before attaching",
            );
            return false;
        }
        true
    }

    pub fn commit(&mut self, serial: &mut u32, unmap: bool) -> bool {
        if self.role.is_none() {
            self.resource.post_error(
                Error::NotConstructed,
                "create the xdg role before committing",
            );
            return false;
        }
        if self.dismissed() {
            return false;
        }
        if unmap {
            // Unlike a toplevel, a v1 popup has only one initial configuration.
            if let Some(Role::Popup(p)) = &mut self.role {
                p.dismiss();
            }
            if let Some(frame) = &mut self.decoration {
                frame.unmap();
            }
            self.pending.clear();
            self.deferred_size = None;
            self.constrained = None;
            self.activated = false;
            self.sent_activated = false;
            self.configured = false;
            self.window = None;
            self.pending_window = None;
        } else if !self.configured && self.pending.is_empty() {
            self.configure(serial);
        }
        true
    }
}

impl State {
    pub(crate) fn set_active_toplevel(&mut self, focus: Option<ObjectId>) {
        let next = focus.and_then(|id| self.mapped_toplevel(id));
        if self.active_toplevel == next {
            return;
        }
        let previous = std::mem::replace(&mut self.active_toplevel, next.clone());
        for (id, activated) in [(previous, false), (next, true)] {
            if let Some(s) = id.and_then(|id| self.surfaces.get_mut(&id))
                && s.mapped()
                && let Some(shell) = &mut s.shell
                && matches!(shell.role, Some(Role::Top(_)))
            {
                shell.activated = activated;
                shell.flush_updates(&mut self.serial);
            }
        }
    }
}

impl GlobalDispatch<XdgWmBase, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<XdgWmBase>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        wm: &XdgWmBase,
        request: xdg_wm_base::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use xdg_wm_base::{Error as WmError, Request};
        match request {
            Request::GetXdgSurface { id, surface } => {
                let Some(s) = state.surfaces.get_mut(&surface.id()) else {
                    return wm.post_error(WmError::InvalidSurfaceState, "unknown surface");
                };
                if s.shell.is_some() || s.had_role {
                    return wm
                        .post_error(WmError::Role, "surface already has an xdg object or role");
                }
                if s.has_buffer() {
                    return wm
                        .post_error(WmError::InvalidSurfaceState, "surface already has a buffer");
                }
                s.shell = Some(Shell {
                    owner: wm.clone(),
                    resource: init.init(id, surface.id()),
                    role: None,
                    decoration: None,
                    child: None,
                    window: None,
                    pending_window: None,
                    pending: Vec::new(),
                    configured: false,
                    deferred_size: None,
                    constrained: None,
                    activated: false,
                    sent_activated: false,
                });
            }
            Request::CreatePositioner { id } => {
                let Some(positions) = &mut state.positioners else {
                    return wm.post_error(WmError::InvalidPositioner, "popups disabled");
                };
                if positions.len() >= popup::MAX_POSITIONERS {
                    return wm.post_error(WmError::InvalidPositioner, "positioner limit");
                }
                positions.insert(init.init(id, ()).id(), Positioner::default());
            }
            Request::Destroy
                if state
                    .surfaces
                    .values()
                    .any(|s| s.shell.as_ref().is_some_and(|x| x.owner == *wm)) =>
            {
                wm.post_error(WmError::DefunctSurfaces, "destroy child xdg surfaces first");
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgSurface, ObjectId> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &XdgSurface,
        request: xdg_surface::Request,
        surface: &ObjectId,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use xdg_surface::Request;
        let Some(s) = state.surfaces.get_mut(surface) else {
            return resource.post_error(Error::NotConstructed, "missing wl_surface");
        };
        let Some(shell) = s.shell.as_mut() else {
            return resource.post_error(Error::NotConstructed, "missing xdg_surface");
        };
        match request {
            Request::GetToplevel { .. } | Request::GetPopup { .. } if s.had_role => {
                resource.post_error(Error::AlreadyConstructed, "role already assigned");
            }
            Request::GetToplevel { id } => {
                shell.role = Some(Role::Top(init.init(id, surface.clone())));
                s.had_role = true;
                if state.report_toplevels {
                    (state.sink)(crate::Event::Toplevel(s.key));
                }
            }
            Request::Destroy if shell.role.is_some() => {
                resource.post_error(Error::DefunctRoleObject, "destroy the xdg role first");
            }
            Request::Destroy => s.shell = None,
            Request::GetPopup {
                id,
                parent,
                positioner,
            } => {
                state.create_popup(surface, id, parent, positioner, init);
            }
            _ if shell.role.is_none() => {
                resource.post_error(Error::NotConstructed, "missing xdg role")
            }
            Request::AckConfigure { serial } => {
                let Some(i) = shell.pending.iter().position(|&s| s == serial) else {
                    return resource
                        .post_error(Error::InvalidSerial, "unknown or consumed configure serial");
                };
                if let Some(frame) = &mut shell.decoration {
                    frame.ack(&shell.pending[..=i]);
                }
                shell.pending.drain(..=i);
                shell.configured = true;
                shell.flush_updates(&mut state.serial);
            }
            Request::SetWindowGeometry {
                x,
                y,
                width,
                height,
            } => {
                if width <= 0 || height <= 0 {
                    return resource.post_error(Error::InvalidSize, "invalid window geometry");
                }
                if state.positioners.is_some() {
                    shell.pending_window = Some(Rect {
                        x,
                        y,
                        w: width as u32,
                        h: height as u32,
                    });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgToplevel, ObjectId> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        top: &XdgToplevel,
        request: xdg_toplevel::Request,
        surface: &ObjectId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use xdg_toplevel::{Error as TopError, Request};
        let Some(s) = state.surfaces.get_mut(surface) else {
            return;
        };
        let Some(shell) = s.shell.as_mut() else {
            return;
        };
        match request {
            Request::Destroy => {
                if let Some(frame) = &shell.decoration {
                    return frame.orphaned();
                }
                shell.role = None;
                state.dismiss_children(surface);
                state.unmap_xdg(surface);
                state.check_pointer_focus();
            }
            Request::SetMaximized
            | Request::UnsetMaximized
            | Request::SetFullscreen { .. }
            | Request::UnsetFullscreen
                if shell.configured || !shell.pending.is_empty() =>
            {
                shell.configure(&mut state.serial);
            }
            Request::SetMinSize { width, height } | Request::SetMaxSize { width, height }
                if width < 0 || height < 0 =>
            {
                top.post_error(TopError::InvalidSize, "negative size hint")
            }
            Request::SetParent {
                parent: Some(parent),
            } if parent == *top => {
                top.post_error(TopError::InvalidParent, "toplevel cannot parent itself");
            }
            // Window metadata and interactive requests have no host side effects.
            _ => {}
        }
    }
}
