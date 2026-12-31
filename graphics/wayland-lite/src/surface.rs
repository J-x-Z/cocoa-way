use std::time::Instant;

use cocoa_way_core::Size;
use wayland_backend::server::ClientId;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::WlCallback,
        wl_compositor::{self, WlCompositor},
        wl_surface::{Error, Request, WlSurface},
    },
};

use crate::{
    Damage, Event, Key, PixelFormat, State, Transform, damage::PendingDamage, shell::Shell,
    shm::Buffer,
};

const MAX_SURFACES: usize = 128;
const MAX_CALLBACKS: usize = 64;

/// Owned snapshot. Width, height and damage are in buffer pixels; rows are
/// tightly packed. An empty damage hint does not mean the frame is empty.
#[derive(Debug)]
pub struct Frame {
    /// Connection-scoped key, including the incarnation of this object number.
    pub key: Key,
    /// Connection-local object number; may be reused after destruction.
    pub surface_id: u32,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    /// Effective display geometry when independent of the integer buffer scale.
    pub viewport: Option<crate::Viewport>,
    pub transform: Transform,
    /// Attachment offset relative to the previous surface origin, in logical units.
    pub offset: (i32, i32),
    pub format: PixelFormat,
    pub damage: Option<Damage>,
    /// Only [crate::Provider::incremental] can set this. In that case pixels
    /// are the packed rows of the damage rectangle, not the whole buffer.
    pub packed_damage: bool,
    pub pixels: crate::FramePixels,
}

struct Attachment {
    buffer: Option<WlBuffer>,
    offset: (i32, i32),
}

pub(crate) struct Surface {
    pub key: Key,
    pub shell: Option<Shell>,
    pub output: Option<crate::output::Membership>,
    pub had_role: bool,
    pub cursor_role: bool,
    pub popup_role: bool,
    pub sub_role: bool,
    pub settings: crate::viewport::Settings,
    pub view: Option<crate::viewport::View>,
    current: Option<(u32, u32, PixelFormat)>,
    geometry: (u32, Transform),
    attachment: Option<Attachment>,
    damage: PendingDamage,
    scale: u32,
    transform: Transform,
    callbacks: Vec<WlCallback>,
    committed: Option<Vec<WlCallback>>,
}

impl Surface {
    fn new(key: Key, paced: bool) -> Self {
        Self {
            key,
            shell: None,
            output: None,
            had_role: false,
            cursor_role: false,
            popup_role: false,
            sub_role: false,
            settings: Default::default(),
            view: None,
            current: None,
            geometry: (1, Transform::default()),
            attachment: None,
            damage: PendingDamage::default(),
            scale: 1,
            transform: Transform::default(),
            callbacks: Vec::new(),
            committed: paced.then(Vec::new),
        }
    }

    pub fn has_buffer(&self) -> bool {
        self.current.is_some() || self.attachment.as_ref().is_some_and(|a| a.buffer.is_some())
    }

    pub fn mapped(&self) -> bool {
        self.current.is_some()
    }

    pub(crate) fn logical_size(&self) -> Size {
        if let Some(view) = self.view {
            return view.logical;
        }
        let (width, height, _) = self.current.expect("mapped surface");
        let (scale, transform) = self.geometry;
        let (w, h) = if transform.quarter_turns.is_multiple_of(2) {
            (width, height)
        } else {
            (height, width)
        };
        Size {
            w: w / scale,
            h: h / scale,
        }
    }

    pub fn unmap_role(&mut self, notify_output: bool) -> Option<Event> {
        let mapped = self.current.take().is_some();
        if mapped
            && notify_output
            && let Some(output) = &self.output
        {
            output.leave();
        }
        self.attachment = None;
        self.view = None;
        self.damage = PendingDamage::default();
        mapped.then_some(Event::Detached(self.key))
    }

    // Produce a frame only after a successful read. The caller publishes any
    // changed popup placement before making this event visible to the sink.
    fn commit(
        &mut self,
        surface: &WlSurface,
        serial: &mut u32,
        tree: Option<&crate::subsurface::Tree>,
        seat: Option<&mut crate::seat::Seat>,
        capture: &mut crate::Capture,
    ) -> Result<Option<Event>, ()> {
        let standalone = tree.is_none();
        let mut event = None;
        let damage = std::mem::take(&mut self.damage);
        let detaching = self.attachment.as_ref().is_some_and(|a| a.buffer.is_none());
        if let Some(shell) = self.shell.as_mut()
            && !shell.commit(serial, self.current.is_some() && detaching)
        {
            return Err(());
        }
        if detaching {
            event = self.unmap_role(standalone);
            if self.sub_role {
                event = Some(Event::Detached(self.key));
            }
        }
        if let Some(Attachment {
            buffer: Some(resource),
            offset,
        }) = &self.attachment
        {
            let offset = if self.sub_role { (0, 0) } else { *offset };
            let Some(buffer) = resource.data::<Buffer>() else {
                surface.post_error(Error::InvalidSize, "expected shm buffer");
                return Err(());
            };
            let (width, height) = (buffer.width, buffer.height);
            if !width.is_multiple_of(self.scale) || !height.is_multiple_of(self.scale) {
                surface.post_error(Error::InvalidSize, "non-integral surface size");
                return Err(());
            }
            self.view = self.settings.resolve(
                Some(Size {
                    w: width,
                    h: height,
                }),
                self.scale,
                self.transform,
            )?;
            let damage = damage.resolve(width, height, self.scale, self.transform);
            let layout = (width, height, buffer.format);
            let stable = !self.cursor_role && self.current == Some(layout) && offset == (0, 0);
            // Bound the number of short preads for narrow, tall updates.
            let crop = damage.filter(|d| {
                stable
                    && (d.width != width || d.height != height)
                    && (d.width == width || d.height <= 16)
                    && tree.is_none_or(|tree| {
                        self.shell.is_some()
                            && self.view.is_none()
                            && self.transform == Transform::default()
                            && self.geometry == (self.scale, self.transform)
                            && tree.can_patch_root(self.key)
                    })
                    && capture
                        .allow_patch
                        .as_ref()
                        .is_some_and(|allow| allow(self.key, *d))
            });
            // A retained source is not a loan of the acknowledged wire image.
            let full = standalone
                && stable
                && damage.is_none_or(|d| d.width == width && d.height == height);
            let Ok((pixels, plan)) = capture.snapshot(self.key, buffer, crop, full) else {
                buffer.read_error();
                return Err(());
            };
            if self.current.is_none()
                && standalone
                && let Some(output) = &self.output
            {
                output.enter();
            }
            self.current = Some(layout);
            self.geometry = (self.scale, self.transform);
            if let Some(seat) = seat {
                seat.offset_cursor(self.key, offset);
            }
            let frame = Frame {
                key: self.key,
                surface_id: surface.id().protocol_id(),
                width,
                height,
                scale: self.scale,
                viewport: None,
                transform: self.transform,
                offset,
                format: buffer.format,
                damage,
                packed_damage: crop.is_some(),
                pixels: pixels.into(),
            };
            event = Some(match plan {
                Some(plan) => plan.event(frame),
                None => Event::Attached(frame),
            });
        } else if let Some((width, height, _)) = self.current {
            if !width.is_multiple_of(self.scale) || !height.is_multiple_of(self.scale) {
                surface.post_error(Error::InvalidSize, "non-integral surface size");
                return Err(());
            }
            self.view = self.settings.resolve(
                Some(Size {
                    w: width,
                    h: height,
                }),
                self.scale,
                self.transform,
            )?;
            if self.geometry != (self.scale, self.transform) {
                self.geometry = (self.scale, self.transform);
                event = Some(Event::Geometry {
                    key: self.key,
                    scale: self.scale,
                    transform: self.transform,
                });
            }
        }
        if self.current.is_none() {
            self.settings.resolve(None, self.scale, self.transform)?;
        }
        Ok(event)
    }

    fn release_snapshot(&mut self) {
        if let Some(resource) = self.attachment.take().and_then(|a| a.buffer)
            && resource.is_alive()
        {
            resource.release();
        }
    }

    fn complete_commit(&mut self, started: Instant) {
        self.release_snapshot();
        if let Some(ready) = &mut self.committed {
            ready.append(&mut self.callbacks);
        } else {
            self.pulse(started);
        }
    }

    pub fn waiting(&self) -> Option<Key> {
        (self.mapped() && self.committed.as_ref().is_some_and(|c| !c.is_empty()))
            .then_some(self.key)
    }

    pub fn pulse(&mut self, started: Instant) {
        let ms = started.elapsed().as_millis() as u32;
        let pending = self.committed.as_mut().unwrap_or(&mut self.callbacks);
        for callback in pending.drain(..) {
            callback.done(ms);
        }
    }
}

impl GlobalDispatch<WlCompositor, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlCompositor>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<WlCompositor, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                if state.surfaces.len() >= MAX_SURFACES {
                    return state.limit(dh, c"surface limit");
                }
                let Some(generation) = state.last_generation.checked_add(1) else {
                    return state.limit(dh, c"surface generation exhausted");
                };
                state.last_generation = generation;
                let surface = init.init(id, ());
                let key = Key {
                    id: surface.id().protocol_id().into(),
                    generation,
                };
                let id = surface.id();
                let mut s = Surface::new(key, state.paced);
                if let Some(tree) = &mut state.tree {
                    tree.created(key, surface.clone());
                }
                s.output = state.output.as_ref().map(|o| o.track(surface));
                state.surfaces.insert(id, s);
                (state.sink)(Event::Created(key));
            }
            wl_compositor::Request::CreateRegion { id } => {
                let region = init.init(id, ());
                if let Some(tree) = &mut state.tree
                    && !tree.new_region(region.id())
                {
                    state.limit(dh, c"region limit");
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        surface: &WlSurface,
        request: Request,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let Some(s) = state.surfaces.get_mut(&surface.id()) else {
            return surface.post_error(Error::DefunctRoleObject, "unknown surface");
        };
        match request {
            Request::Attach { buffer, x, y } => {
                if buffer.is_some()
                    && s.had_role
                    && !s.cursor_role
                    && !s.sub_role
                    && s.shell.is_none()
                {
                    return surface.post_error(Error::DefunctRoleObject, "xdg role was destroyed");
                }
                if buffer.is_some() && s.shell.as_ref().is_some_and(|shell| !shell.can_attach()) {
                    return;
                }
                s.attachment = Some(Attachment {
                    buffer,
                    offset: (x, y),
                });
            }
            Request::Damage {
                x,
                y,
                width,
                height,
            } => s.damage.add(false, x, y, width, height),
            Request::DamageBuffer {
                x,
                y,
                width,
                height,
            } => s.damage.add(true, x, y, width, height),
            Request::SetInputRegion { region } => {
                if let Some(tree) = &mut state.tree {
                    tree.set_region(s.key, region.map(|r| r.id()));
                }
            }
            Request::SetBufferScale { scale } if scale > 0 => s.scale = scale as u32,
            Request::SetBufferScale { .. } => {
                surface.post_error(Error::InvalidScale, "scale must be positive")
            }
            Request::SetBufferTransform {
                transform: WEnum::Value(t),
            } => s.transform = t.into(),
            Request::SetBufferTransform { .. } => {
                surface.post_error(Error::InvalidTransform, "unknown transform")
            }
            Request::Frame { callback } => {
                let cached = state.tree.as_ref().map_or(0, |tree| tree.callbacks(s.key));
                if cached + s.callbacks.len() + s.committed.as_ref().map_or(0, Vec::len)
                    >= MAX_CALLBACKS
                {
                    #[cfg(feature = "game-session")]
                    {
                        let committed = s.committed.as_ref().map_or(0, Vec::len);
                        eprintln!(
                            "CW_CALLBACK_LIMIT pending={} committed={committed} tree={cached} mapped={} cursor={}",
                            s.callbacks.len(),
                            s.mapped(),
                            s.cursor_role
                        );
                        if let Some(tree) = &state.tree {
                            tree.report_callback_limit(s.key);
                        }
                    }
                    return state.limit(dh, c"frame callback limit");
                }
                s.callbacks.push(init.init(callback, ()));
            }
            Request::Commit => {
                let id = surface.id();
                let s = if state.positioners.is_some()
                    && s.mapped()
                    && s.attachment.as_ref().is_some_and(|a| a.buffer.is_none())
                {
                    // Dismissing a focused popup can clear focus synchronously
                    // during tree publication. Its root is already unmapping.
                    if state.active_toplevel.as_ref() == Some(&id) {
                        state.active_toplevel = None;
                    }
                    state.dismiss_children(&id);
                    state.surfaces.get_mut(&id).unwrap()
                } else {
                    s
                };
                let tree = state
                    .tree
                    .as_ref()
                    .filter(|_| !s.cursor_role || state.preferred_120.is_some());
                let managed = tree.is_some();
                let Ok(event) = s.commit(
                    surface,
                    &mut state.serial,
                    tree,
                    state.seat.as_mut(),
                    &mut state.capture,
                ) else {
                    return;
                };
                let s = if s.mapped() && s.shell.as_ref().is_some_and(Shell::needs_placement) {
                    let size = s.logical_size();
                    if !s.shell.as_mut().unwrap().apply_window(size)
                        || !state.report_placements(&id)
                    {
                        return;
                    }
                    state.surfaces.get_mut(&id).unwrap()
                } else {
                    s
                };
                if managed {
                    s.release_snapshot();
                    let key = s.key;
                    let callbacks = std::mem::take(&mut s.callbacks);
                    let view = s.view;
                    state.commit_tree(dh, key, event, view, callbacks);
                    return;
                }
                if let Some(event) = event {
                    (state.sink)(event);
                }
                s.complete_commit(state.started);
                // A later commit in this same turn could remap the surface.
                if !s.mapped() {
                    state.check_pointer_focus();
                }
            }
            Request::Destroy if s.shell.is_some() => {
                surface.post_error(Error::DefunctRoleObject, "destroy xdg_surface first")
            }
            // Opaque region is an optional optimization hint.
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, surface: &WlSurface, _: &()) {
        state.dismiss_children(&surface.id());
        if let Some(s) = state.surfaces.remove(&surface.id()) {
            state.remove_tree_surface(s.key);
            if let Some(seat) = &mut state.seat {
                seat.destroyed(s.key, &mut state.serial, state.started);
            }
            (state.sink)(Event::Destroyed(s.key));
        }
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCallback,
        _: <WlCallback as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
