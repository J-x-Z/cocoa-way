//! Bounded, single-child stacks. ObjectId includes the Wayland incarnation;
//! the client cannot reparent a popup by reusing a destroyed object number.
use super::{Role, Shell, position::Rect};
use crate::{Event, State};
use cocoa_way_core::{MAX_EDGE, Size, raster::MAX_POPUPS};
use wayland_backend::server::{ClientId, ObjectId};
use wayland_protocols::xdg::shell::server::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::{self, XdgPositioner},
    xdg_surface::{self, XdgSurface},
    xdg_wm_base::Error as WmError,
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, New, Resource};

pub(super) const MAX_POSITIONERS: usize = 32;

impl Dispatch<XdgPositioner, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &XdgPositioner,
        request: xdg_positioner::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use xdg_positioner::Request::*;
        let Some(p) = state
            .positioners
            .as_mut()
            .and_then(|map| map.get_mut(&resource.id()))
        else {
            return;
        };
        let valid = match request {
            SetSize { width, height } => p.size(width, height),
            SetAnchorRect {
                x,
                y,
                width,
                height,
            } => p.anchor_rect(Rect {
                x,
                y,
                w: width,
                h: height,
            }),
            SetAnchor { anchor } => p.anchor(anchor.into()),
            SetGravity { gravity } => p.gravity(gravity.into()),
            SetConstraintAdjustment {
                constraint_adjustment,
            } => p.adjustment(constraint_adjustment.into()),
            SetOffset { x, y } => return p.offset(x, y),
            Destroy => return,
            _ => false,
        };
        if !valid {
            resource.post_error(
                xdg_positioner::Error::InvalidInput,
                "invalid positioner rule",
            );
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, resource: &XdgPositioner, _: &()) {
        if let Some(map) = &mut state.positioners {
            map.remove(&resource.id());
        }
    }
}

pub(super) struct Popup {
    resource: XdgPopup,
    parent: ObjectId,
    rect: Rect,
    grab: bool,
    dismissed: bool,
    reported: Option<(i32, i32)>,
}

impl Popup {
    pub(super) fn configure(&self) {
        let Rect { x, y, w, h } = self.rect;
        self.resource.configure(x, y, w, h);
    }

    pub(super) fn dismiss(&mut self) {
        if !self.dismissed {
            self.dismissed = true;
            self.resource.popup_done();
        }
    }
}

impl Shell {
    pub(crate) fn is_popup(&self) -> bool {
        matches!(self.role, Some(Role::Popup(_)))
    }

    pub(super) fn dismissed(&self) -> bool {
        matches!(&self.role, Some(Role::Popup(p)) if p.dismissed)
    }

    pub(crate) fn needs_placement(&self) -> bool {
        self.pending_window.is_some()
            || matches!(&self.role, Some(Role::Popup(p)) if p.reported.is_none())
    }

    // With no subsurfaces, the bounding box is the logical surface. Clamp
    // only when a new geometry is applied, not on every subsequent resize.
    pub(crate) fn apply_window(&mut self, size: Size) -> bool {
        let Some(r) = self.pending_window.take() else {
            return true;
        };
        let Some(r) = r.clip(size) else {
            self.resource.post_error(
                xdg_surface::Error::InvalidSize,
                "empty effective window geometry",
            );
            return false;
        };
        self.window = Some(r);
        true
    }

    fn origin(&self) -> (i32, i32) {
        self.window.map_or((0, 0), |r| (r.x, r.y))
    }
}

impl State {
    fn shell(&self, id: &ObjectId) -> Option<&Shell> {
        self.surfaces.get(id)?.shell.as_ref()
    }

    pub(super) fn mapped_toplevel(&self, mut id: ObjectId) -> Option<ObjectId> {
        // A full stack has MAX_POPUPS links plus the root itself.
        for _ in 0..=MAX_POPUPS {
            let s = self.surfaces.get(&id).filter(|s| s.mapped())?;
            match s.shell.as_ref()?.role.as_ref()? {
                Role::Top(_) => return Some(id),
                Role::Popup(p) if !p.dismissed => id = p.parent.clone(),
                _ => return None,
            }
        }
        None
    }

    // The host composites into the root wl_surface, including its shadows.
    // Walk window-to-window offsets: intermediate shadow origins cancel.
    fn popup_area(&self, parent: &ObjectId) -> Option<Rect> {
        let mut surface = self.surfaces.get(parent)?;
        let (mut x, mut y) = (0i32, 0i32);
        for _ in 0..MAX_POPUPS {
            if !surface.mapped() {
                return None;
            }
            let shell = surface.shell.as_ref()?;
            match shell.role.as_ref()? {
                Role::Top(_) => {
                    let (left, top) = shell.origin();
                    let size = surface.logical_size();
                    return Some(Rect {
                        x: x.checked_sub(left)?,
                        y: y.checked_sub(top)?,
                        w: size.w as i32,
                        h: size.h as i32,
                    });
                }
                Role::Popup(p) if !p.dismissed => {
                    x = x.checked_sub(p.rect.x)?;
                    y = y.checked_sub(p.rect.y)?;
                    surface = self.surfaces.get(&p.parent)?;
                }
                _ => return None,
            }
        }
        None
    }

    pub(super) fn create_popup(
        &mut self,
        surface: &ObjectId,
        id: New<XdgPopup>,
        parent: Option<XdgSurface>,
        positioner: XdgPositioner,
        init: &mut DataInit<'_, Self>,
    ) {
        let wm = self.shell(surface).unwrap().owner.clone();
        // Receiver retains a role until wl_surface destruction, not just detach.
        if self.surfaces.values().filter(|s| s.popup_role).count() >= MAX_POPUPS {
            return wm.post_error(WmError::InvalidPopupParent, "popup surface limit");
        }
        let Some(parent_id) = parent.as_ref().and_then(|p| p.data::<ObjectId>()) else {
            return wm.post_error(WmError::InvalidPopupParent, "popup needs an xdg parent");
        };
        let Some(area) = self.popup_area(parent_id) else {
            return wm.post_error(WmError::InvalidPopupParent, "unmapped popup parent");
        };
        let parent_surface = self.surfaces.get_mut(parent_id).unwrap();
        let size = parent_surface.logical_size();
        let shell = parent_surface.shell.as_mut().unwrap();
        if shell.child.is_some() {
            return wm.post_error(WmError::NotTheTopmostPopup, "parent already has a popup");
        }
        let window = shell.window.unwrap_or_else(|| size.rect());
        let Some(rect) = self
            .positioners
            .as_ref()
            .and_then(|positions| positions.get(&positioner.id()))
            .and_then(|p| p.place(window.w as i32, window.h as i32, Some(area)))
            .filter(|r| r.w as u32 <= MAX_EDGE && r.h as u32 <= MAX_EDGE)
        else {
            return wm.post_error(
                WmError::InvalidPositioner,
                "incomplete or out-of-bounds placement",
            );
        };
        shell.child = Some(surface.clone());
        let s = self.surfaces.get_mut(surface).unwrap();
        s.had_role = true;
        s.popup_role = true;
        s.shell.as_mut().unwrap().role = Some(Role::Popup(Popup {
            resource: init.init(id, surface.clone()),
            parent: parent_id.clone(),
            rect,
            grab: false,
            dismissed: false,
            reported: None,
        }));
    }

    // A geometry-only commit can change either end of a popup's offset.
    // More distant descendants remain relative to their own immediate parent.
    pub(crate) fn report_placements(&mut self, id: &ObjectId) -> bool {
        let Some(shell) = self.shell(id) else {
            return true;
        };
        let child = shell.child.clone();
        (!shell.is_popup() || self.report_popup(id))
            && child.is_none_or(|child| self.report_popup(&child))
    }

    fn report_popup(&mut self, id: &ObjectId) -> bool {
        let Some(s) = self.surfaces.get(id).filter(|s| s.mapped()) else {
            return true;
        };
        let shell = s.shell.as_ref().unwrap();
        let Some(Role::Popup(p)) = &shell.role else {
            return true;
        };
        let Some(parent) = self.surfaces.get(&p.parent).filter(|s| s.mapped()) else {
            shell
                .owner
                .post_error(WmError::InvalidPopupParent, "popup parent no longer mapped");
            return false;
        };
        let (px, py) = parent.shell.as_ref().unwrap().origin();
        let (cx, cy) = shell.origin();
        // Both effective origins are clipped to a surface. Placement touches
        // the parent and is size-bounded, so these sums fit signed 32 bits.
        let (x, y) = (px + p.rect.x - cx, py + p.rect.y - cy);
        if x.unsigned_abs() > MAX_EDGE || y.unsigned_abs() > MAX_EDGE {
            shell.owner.post_error(
                WmError::InvalidPositioner,
                "popup offset exceeds bridge bounds",
            );
            return false;
        }
        if p.reported != Some((x, y)) {
            (self.sink)(Event::Popup {
                key: s.key,
                parent: parent.key,
                x,
                y,
                grab: p.grab,
            });
            let shell = self.surfaces.get_mut(id).unwrap().shell.as_mut().unwrap();
            if let Some(Role::Popup(p)) = &mut shell.role {
                p.reported = Some((x, y));
            }
        }
        true
    }

    pub(crate) fn dismiss_children(&mut self, id: &ObjectId) {
        if let Some(child) = self.shell(id).and_then(|s| s.child.clone()) {
            self.dismiss_popup(&child);
        }
    }

    pub(crate) fn dismiss_popup(&mut self, id: &ObjectId) {
        self.dismiss_children(id);
        let Some(s) = self.surfaces.get_mut(id) else {
            return;
        };
        if let Some(Role::Popup(p)) = s.shell.as_mut().and_then(|s| s.role.as_mut()) {
            p.dismiss();
            self.unmap_xdg(id);
        }
    }
}

impl Dispatch<XdgPopup, ObjectId> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        popup: &XdgPopup,
        request: xdg_popup::Request,
        id: &ObjectId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use xdg_popup::Request;
        let Some(shell) = state.shell(id) else { return };
        let Some(Role::Popup(p)) = &shell.role else {
            return;
        };
        match request {
            Request::Destroy => {
                if shell.child.is_some() {
                    return shell
                        .owner
                        .post_error(WmError::NotTheTopmostPopup, "destroy nested popups first");
                }
                let parent = p.parent.clone();
                if let Some(shell) = state
                    .surfaces
                    .get_mut(&parent)
                    .and_then(|s| s.shell.as_mut())
                {
                    shell.child = None;
                }
                let surface = state.surfaces.get_mut(id).unwrap();
                surface.shell.as_mut().unwrap().role = None;
                state.unmap_xdg(id);
                state.check_pointer_focus();
            }
            Request::Grab { seat, serial } if !p.dismissed => {
                if p.grab || state.surfaces[id].mapped() {
                    return popup.post_error(
                        xdg_popup::Error::InvalidGrab,
                        "late or duplicate popup grab",
                    );
                }
                let parent = &state.surfaces[&p.parent];
                if matches!(&parent.shell.as_ref().unwrap().role, Some(Role::Popup(parent)) if !parent.grab)
                {
                    return shell
                        .owner
                        .post_error(WmError::InvalidPopupParent, "parent popup has no grab");
                }
                let key = parent.key;
                if !state
                    .seat
                    .as_mut()
                    .is_some_and(|s| s.take_popup_press(&seat, key, serial))
                {
                    // Denying a user-action serial is not a protocol error.
                    return state.dismiss_popup(id);
                }
                let shell = state.surfaces.get_mut(id).unwrap().shell.as_mut().unwrap();
                if let Some(Role::Popup(p)) = &mut shell.role {
                    p.grab = true;
                }
            }
            _ => {}
        }
    }
}
