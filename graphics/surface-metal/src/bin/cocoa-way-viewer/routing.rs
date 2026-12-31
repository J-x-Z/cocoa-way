//! AppKit focus stays on a single native window. Route only that window's
//! events to its own Wayland surfaces, using the fitted image, not screen space.
use super::{Update, Viewer, controls::position_in_surface};
use cocoa_way_core::{
    Key,
    input::{Event, WindowAction},
    raster::Popup,
};
use std::io::{self, Error};
use winit::event::{ElementState, WindowEvent};

impl Viewer {
    pub fn focus_within(&self, root: Key) -> Option<Key> {
        self.seat.owner.filter(|&k| {
            k == root
                || self
                    .windows
                    .get(&root)
                    .is_some_and(|w| w.view.menus.contains(k))
        })
    }
    pub fn menu_root(&self, key: Key) -> Option<Key> {
        self.windows
            .iter()
            .find_map(|(&r, w)| w.view.menus.contains(key).then_some(r))
    }
    fn send_focus(&mut self, key: Key, active: bool) -> io::Result<()> {
        if let Some(packet) = self.seat.focus(key, active) {
            self.input.input(key, packet)?;
            self.refresh_pointer();
        }
        Ok(())
    }

    pub fn show_menu(&mut self, image: Update, place: Popup) -> io::Result<()> {
        let key = image.commit.surface;
        let root = self.menu_root(place.parent).unwrap_or(place.parent);
        let active = self.focus_within(root).is_some();
        let win = self
            .windows
            .get_mut(&root)
            .ok_or_else(|| Error::other("menu without a native owner"))?;
        let created = !win.view.menus.contains(key);
        win.view.receive(root, image, &self.proxy)?;
        if created && place.grab {
            if !active {
                // A late popup must not bring its native window to the front.
                return self.input.action(key, WindowAction::Close);
            }
            self.release_pointer(true)?;
            // Keep a button release paired with its original press.
            if !self.seat.controls.dragging() {
                self.send_focus(key, true)?;
            }
        }
        Ok(())
    }

    pub fn hide_menu(&mut self, root: Key, key: Key) -> io::Result<()> {
        let before = self.focus_within(root);
        let view = &mut self.windows.get_mut(&root).unwrap().view;
        view.remove_menu(root, key);
        if before.is_some_and(|k| k != root && !view.menus.contains(k)) {
            let next = view.menus.top_grab().unwrap_or(root);
            self.send_focus(next, true)?;
        }
        Ok(())
    }

    fn dismiss(&self, root: Key) -> io::Result<()> {
        for menu in self.windows[&root].view.menus.grabs() {
            self.input.action(menu, WindowAction::Close)?;
        }
        Ok(())
    }

    pub fn route_event(&mut self, root: Key, event: &WindowEvent) -> io::Result<()> {
        let owner = self.focus_within(root);
        if matches!(event, WindowEvent::Focused(true)) {
            if owner.is_none() {
                if let Some(old) = self.seat.owner.and_then(|k| self.menu_root(k)) {
                    self.dismiss(old)?;
                }
                self.send_focus(root, true)?;
            }
            return Ok(());
        }
        let Some(mut target) = owner else {
            return Ok(());
        };
        if matches!(event, WindowEvent::Focused(false) | WindowEvent::Destroyed) {
            self.dismiss(root)?;
            return self.send_focus(target, false);
        }
        let win = &self.windows[&root];
        let c = win.commit;
        let size = win.view.size;
        let scale = win.view.window.scale_factor();
        let menus = &win.view.menus;
        if let Some(top) = menus.top_grab() {
            match event {
                WindowEvent::Occluded(true) | WindowEvent::CloseRequested => {
                    return self.dismiss(root);
                }
                WindowEvent::CursorMoved { position, .. } if !self.seat.controls.dragging() => {
                    let hit = position_in_surface(*position, c.logical, c.pixels, size)
                        .and_then(|(x, y, inside)| inside.then(|| menus.hit(x, y)).flatten());
                    target = hit.unwrap_or(top);
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                } => {
                    // A click outside a grab dismisses the menu. Never replay
                    // it in the parent or synthesize a press after dismissal.
                    let at = self
                        .seat
                        .controls
                        .hit_position()
                        .and_then(|(x, y)| menus.hit(x, y));
                    if at != Some(target) {
                        return self.dismiss(root);
                    }
                }
                _ => {}
            }
        }
        let origin = menus.geometry(target).map(|g| g.0);
        self.send_focus(target, true)?;
        if let WindowEvent::ModifiersChanged(modifiers) = event {
            return self
                .seat
                .controls
                .reconcile_modifiers(*modifiers, |packet| self.input.input(target, packet));
        }
        let hit = self.seat.controls.has_hit();
        if let Some(mut packet) = self
            .seat
            .controls
            .translate(event, c.logical, c.pixels, size, scale)
        {
            if let (Some((left, top)), Event::Absolute { x, y }) = (origin, &mut packet.event) {
                *x -= left;
                *y -= top;
                if x.checked_mul(256).is_none() || y.checked_mul(256).is_none() {
                    return Ok(());
                }
            }
            self.input.input(target, packet)?;
        }
        if hit != self.seat.controls.has_hit() {
            self.refresh_pointer();
        }
        if matches!(
            event,
            WindowEvent::MouseInput {
                state: ElementState::Released,
                ..
            }
        ) && !self.seat.controls.dragging()
            && target == root
            && let Some(top) = self.windows[&root].view.menus.top_grab()
        {
            self.send_focus(top, true)?;
        }
        Ok(())
    }
}
