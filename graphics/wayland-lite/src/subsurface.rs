//! Private, opt-in SHM window trees. The host sees only one raster per
//! toplevel/popup. This fallback clips to the root, not each intermediate
//! surface; it is not intended for clients that draw outside the root window.
mod input;
mod paint;
mod projection;
mod protocol;

use std::{collections::BTreeMap, io, time::Instant};
use wayland_backend::server::ObjectId;
use wayland_server::{
    DisplayHandle, Resource,
    protocol::{wl_callback::WlCallback, wl_subcompositor::WlSubcompositor, wl_surface::WlSurface},
};

use crate::viewport::View;
use crate::{Event, Frame, Key, MAX_FRAME_BYTES, Provider, State, Transform};

const MAX_CHILDREN: usize = 16;
const MAX_RETAINED: usize = MAX_FRAME_BYTES * 2;

impl Provider {
    /// Enable wl_subcompositor v1 for controlled SHM clients before dispatch.
    /// Requires explicit role reporting. Tree roots must be unrotated.
    /// Retains up to 128 MiB of source pixels. Incremental providers can
    /// capture damage on stable, unprojected single-layer windows.
    pub fn enable_subsurfaces(&mut self) -> io::Result<()> {
        if self.dispatched || self.state.tree.is_some() || !self.state.report_toplevels {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.display
            .handle()
            .create_global::<State, WlSubcompositor, _>(1, ());
        self.state.tree = Some(Tree::default());
        self.state.capture.layers = Some(LayerSpare::default());
        Ok(())
    }
}

// A child and the composed window usually have different extents. Keep
// one obsolete source allocation separate from the writer's output spare.
#[derive(Default)]
pub(crate) struct LayerSpare(Option<Vec<u8>>);

impl LayerSpare {
    pub(super) fn replace(&mut self, retired: Option<Vec<u8>>, retained: usize) {
        if let Some(bytes) = retired {
            self.0 = Some(bytes);
        }
        let available = MAX_RETAINED.saturating_sub(retained);
        if self.0.as_ref().is_some_and(|b| b.capacity() > available) {
            self.0 = None;
        }
    }

    pub fn take(&mut self, len: usize) -> Option<Vec<u8>> {
        self.0.take_if(|b| b.len() == len)
    }
}

#[test]
fn spare_only_matches_once_and_counts_against_retention() {
    let mut slot = LayerSpare::default();
    let src = vec![0x5a; 128 << 10];
    let len = src.len();
    let ptr = src.as_ptr();
    slot.replace(Some(src), MAX_RETAINED - len);
    assert!(slot.take(len / 2).is_none());
    let reused = slot.take(len).unwrap();
    assert_eq!(reused.as_ptr(), ptr);
    assert!(slot.take(len).is_none());
    slot.replace(Some(reused), 0);
    slot.replace(None, MAX_RETAINED - len + 1);
    assert!(slot.take(len).is_none());
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
    key: Key,
    x: i64,
    y: i64,
}

struct Link {
    parent: Key,
    sync: bool,
}

// There are no async acquire fences in the SHM path. An effectively
// synchronized commit captures only its direct children's already queued
// updates. Later grandchild commits must wait for *another* parent commit.
type Batch = BTreeMap<Key, Update>;

struct Update {
    content: Option<Event>,
    view: Option<View>,
    layout: Vec<Place>,
    input: Option<input::Region>,
    callbacks: Vec<WlCallback>,
}

fn merge(batch: &mut Batch, key: Key, mut next: Update) {
    if let Some(prev) = batch.get_mut(&key) {
        match (&mut prev.content, next.content) {
            (_, None) => {}
            (
                Some(Event::Attached(frame)),
                Some(Event::Geometry {
                    scale, transform, ..
                }),
            ) => {
                set_geometry(frame, scale, transform);
            }
            (slot, latest) => *slot = latest,
        }
        prev.layout = next.layout;
        prev.view = next.view;
        prev.input = next.input;
        prev.callbacks.append(&mut next.callbacks);
    } else {
        batch.insert(key, next);
    }
}

fn set_geometry(frame: &mut Frame, scale: u32, transform: Transform) {
    frame.scale = scale;
    frame.transform = transform;
}

struct Node {
    surface: WlSurface,
    child: bool,
    link: Option<Link>,
    pending: Vec<Place>,
    layout: Vec<Place>,
    pending_input: Option<input::Region>,
    input: Option<input::Region>,
    cached: Batch,
    frame: Option<Frame>,
    view: Option<View>,
    callbacks: Vec<WlCallback>,
    // Only roots hold a flattened list. It is also the input hit-test order.
    layers: Vec<Place>,
    visible: bool,
    dirty: bool,
    #[cfg(feature = "layer-lease")]
    same_extent: bool,
}

#[derive(Default)]
pub(crate) struct Tree {
    nodes: BTreeMap<Key, Node>,
    regions: std::collections::HashMap<ObjectId, input::Region>,
    erases: std::collections::BTreeSet<Key>,
}

impl Tree {
    pub fn created(&mut self, key: Key, surface: WlSurface) {
        let layout = vec![Place { key, x: 0, y: 0 }];
        self.nodes.insert(
            key,
            Node {
                surface,
                child: false,
                link: None,
                pending: layout.clone(),
                layout,
                pending_input: None,
                input: None,
                cached: Batch::new(),
                frame: None,
                view: None,
                callbacks: Vec::new(),
                layers: Vec::new(),
                visible: false,
                dirty: false,
                #[cfg(feature = "layer-lease")]
                same_extent: false,
            },
        );
    }

    pub fn visible(&self, key: Key) -> bool {
        self.nodes.get(&key).is_some_and(|n| n.visible)
    }

    pub fn can_patch_root(&self, key: Key) -> bool {
        let n = &self.nodes[&key];
        // An unlinked child can still be in the last published image until
        // finish_erases. A newly linked one may only exist in pending.
        !n.child
            && n.visible
            && !n.dirty
            && n.frame.is_some()
            && n.view.is_none()
            && n.cached.is_empty()
            && n.pending.len() == 1
            && n.layout.len() == 1
            && n.layers.len() == 1
            && !self.erases.contains(&key)
    }

    #[cfg(feature = "game-session")]
    pub fn report_callback_limit(&self, key: Key) {
        let node = &self.nodes[&key];
        let visible = self
            .root(key)
            .is_some_and(|root| self.nodes[&root].layers.iter().any(|p| p.key == key));
        eprintln!(
            "CW_CALLBACK_TREE child={} synced={} visible={visible} applied={} has_image={}",
            node.child,
            self.synced(key),
            node.callbacks.len(),
            node.frame.is_some()
        );
    }

    pub fn callbacks(&self, key: Key) -> usize {
        self.nodes[&key].callbacks.len()
            + self
                .nodes
                .values()
                .filter_map(|node| node.cached.get(&key))
                .map(|u| u.callbacks.len())
                .sum::<usize>()
    }

    pub fn waiting(&self, key: Key) -> Option<Key> {
        self.nodes
            .get(&key)?
            .layers
            .iter()
            .any(|p| !self.nodes[&p.key].callbacks.is_empty())
            .then_some(key)
    }

    pub fn pulse(&mut self, root: Key, start: Instant) {
        let ms = start.elapsed().as_millis() as u32;
        for p in self.nodes[&root].layers.clone() {
            for callback in self.node(p.key).callbacks.drain(..) {
                callback.done(ms);
            }
        }
    }

    fn node(&mut self, key: Key) -> &mut Node {
        self.nodes.get_mut(&key).expect("live surface")
    }

    fn lineage(&self, key: Key) -> impl Iterator<Item = Key> + '_ {
        std::iter::successors(Some(key), |k| {
            Some(self.nodes.get(k)?.link.as_ref()?.parent)
        })
    }

    fn root(&self, key: Key) -> Option<Key> {
        let root = self.lineage(key).last()?;
        (!self.nodes.get(&root)?.child).then_some(root)
    }

    fn synced(&self, key: Key) -> bool {
        self.lineage(key).any(|k| {
            self.nodes
                .get(&k)
                .and_then(|n| n.link.as_ref())
                .is_some_and(|l| l.sync)
        })
    }

    fn retained(&self) -> usize {
        self.nodes
            .values()
            .map(|n| {
                n.frame.as_ref().map_or(0, |f| f.pixels.len())
                    + n.cached
                        .values()
                        .map(|c| match &c.content {
                            Some(Event::Attached(f)) => f.pixels.len(),
                            _ => 0,
                        })
                        .sum::<usize>()
            })
            .sum()
    }

    fn commit(
        &mut self,
        key: Key,
        content: Option<Event>,
        view: Option<View>,
        callbacks: Vec<WlCallback>,
    ) -> (Option<Key>, Option<Vec<u8>>) {
        let node = self.node(key);
        let mut batch = std::mem::take(&mut node.cached);
        let layout = node.pending.clone();
        let input = node.pending_input.clone();
        for child in &layout {
            if child.key != key {
                for (k, update) in std::mem::take(&mut self.node(child.key).cached) {
                    merge(&mut batch, k, update);
                }
            }
        }
        merge(
            &mut batch,
            key,
            Update {
                content,
                view,
                layout,
                input,
                callbacks,
            },
        );
        if self.synced(key) {
            self.node(key).cached = batch;
            (None, None)
        } else {
            let retired = self.apply(batch);
            (self.root(key), retired)
        }
    }

    fn apply(&mut self, batch: Batch) -> Option<Vec<u8>> {
        let mut retired = None;
        for (key, mut update) in batch {
            let node = self.node(key);
            node.callbacks.append(&mut update.callbacks);
            node.layout = update.layout;
            node.input = update.input;
            // The previous content may be discarded only if a new buffer
            // covers exactly the same footprint. Do not carry this across
            // a pending geometry change, first attach or a detach.
            #[cfg(feature = "layer-lease")]
            if update.content.is_some() || node.view != update.view {
                node.same_extent = !node.dirty
                    && node.view == update.view
                    && matches!((&node.frame, &update.content),
                        (Some(old), Some(Event::Attached(new)))
                        if (old.width, old.height, old.scale, old.transform)
                            == (new.width, new.height, new.scale, new.transform));
            }
            node.dirty |= update.content.is_some() || node.view != update.view;
            node.view = update.view;
            match update.content {
                Some(Event::Attached(frame)) => {
                    let len = frame.pixels.len();
                    if let Some(old) = node.frame.replace(frame)
                        && old.pixels.len() == len
                        && crate::forward::SPARE_BYTES.contains(&len)
                        && old.pixels.capacity() <= *crate::forward::SPARE_BYTES.end()
                    {
                        retired = crate::pixels::reclaim(old.pixels);
                    }
                }
                Some(Event::Detached(_)) => node.frame = None,
                Some(Event::Geometry {
                    scale, transform, ..
                }) => {
                    if let Some(frame) = &mut node.frame {
                        set_geometry(frame, scale, transform);
                    }
                }
                None => {}
                _ => unreachable!("tree capture requires a complete SHM image"),
            }
        }
        retired
    }

    fn flatten(&self, key: Key, x: i64, y: i64, out: &mut Vec<Place>) {
        let node = &self.nodes[&key];
        if node.frame.is_none() {
            return;
        }
        for p in &node.layout {
            if p.key == key {
                out.push(Place { key, x, y });
            } else {
                self.flatten(p.key, x + p.x, y + p.y, out);
            }
        }
    }

    fn image(
        &self,
        root: Key,
        order: &[Place],
        spare: impl FnOnce() -> Option<Vec<u8>>,
        target: Option<u32>,
        cursor: bool,
        patch: paint::Patch<'_>,
    ) -> io::Result<Frame> {
        let layers: Vec<_> = order
            .iter()
            .map(|p| paint::Layer {
                frame: self.nodes[&p.key].frame.as_ref().unwrap(),
                view: self.nodes[&p.key].view,
                x: p.x,
                y: p.y,
            })
            .collect();
        let frame = self.nodes[&root].frame.as_ref().unwrap();
        paint::compose_into(frame, &layers, spare, target, cursor, patch)
    }
}

impl State {
    pub(crate) fn commit_tree(
        &mut self,
        dh: &DisplayHandle,
        key: Key,
        content: Option<Event>,
        view: Option<View>,
        callbacks: Vec<WlCallback>,
    ) {
        let tree = self.tree.as_mut().unwrap();
        // Update the owned source before publishing. Commit input and callbacks
        // normally, without marking the entire window for recomposition.
        let (content, patch) = match content {
            Some(Event::Attached(mut frame)) if frame.packed_damage => {
                debug_assert!(tree.can_patch_root(key));
                paint::patch_root(tree.node(key).frame.as_mut().unwrap(), &mut frame);
                (None, Some(frame))
            }
            other => (other, None),
        };
        let (root, retired) = tree.commit(key, content, view, callbacks);
        let retained = tree.retained();
        if retained > MAX_RETAINED {
            return self.limit(dh, c"subsurface snapshot limit");
        }
        if self.capture.spare.is_some()
            && let Some(slot) = &mut self.capture.layers
        {
            slot.replace(retired, retained);
        }
        if let Some(frame) = patch {
            (self.sink)(Event::Attached(frame));
        }
        if let Some(root) = root {
            self.publish_tree(root, false);
        }
    }

    pub(crate) fn finish_erases(&mut self) {
        while let Some(root) = self.tree.as_mut().and_then(|t| t.erases.pop_first()) {
            self.paint_root(root, None);
        }
    }

    fn paint_root(&mut self, root: Key, update: Option<Key>) {
        let tree = self.tree.as_mut().unwrap();
        let cursor = self.surfaces[&tree.nodes[&root].surface.id()].cursor_role;
        #[cfg(feature = "layer-lease")]
        if !cursor
            && let Some(&top) = tree.nodes[&root].layers.last()
            && top.key != root
            && (Some(top.key) == update || (top.x == 0 && top.y == 0))
            && let Some(f) = tree.node(top.key).frame.as_mut()
        {
            paint::prepare_client(f);
        }
        let node = &tree.nodes[&root];
        let spare = || {
            self.capture
                .spare
                .as_ref()
                .filter(|_| {
                    crate::forward::SPARE_BYTES.contains(&node.frame.as_ref().unwrap().pixels.len())
                })
                .and_then(|rx| rx.try_recv().ok())
        };
        let patch = update.zip(self.capture.allow_patch.as_deref());
        let Ok(mut frame) =
            tree.image(root, &node.layers, spare, self.preferred_120, cursor, patch)
        else {
            return node.surface.post_error(
                wayland_server::protocol::wl_surface::Error::InvalidSize,
                "unsupported or oversized subsurface composition",
            );
        };
        tree.node(root).frame.as_mut().unwrap().offset = (0, 0);
        if cursor {
            // The seat already applied the attachment offset to the hotspot.
            frame.offset = (0, 0);
        }
        (self.sink)(Event::Attached(frame));
    }

    fn publish_tree(&mut self, root: Key, erasing: bool) {
        let tree = self.tree.as_mut().unwrap();
        let previous = std::mem::take(&mut tree.node(root).layers);
        let mut order = Vec::with_capacity(previous.len());
        tree.flatten(root, 0, 0, &mut order);
        let changed = order != previous || order.iter().any(|p| tree.nodes[&p.key].dirty);
        #[cfg(feature = "layer-lease")]
        let update = order.split_last().and_then(|(top, below)| {
            let node = &tree.nodes[&top.key];
            (!erasing
                && !tree.erases.contains(&root)
                && order == previous
                && top.key != root
                && node.visible
                && node.dirty
                && node.same_extent
                && below.iter().all(|p| !tree.nodes[&p.key].dirty))
            .then_some(top.key)
        });
        #[cfg(not(feature = "layer-lease"))]
        let update = None;
        for p in &previous {
            if !order.iter().any(|q| q.key == p.key)
                && let Some(n) = tree.nodes.get_mut(&p.key)
            {
                n.visible = false;
                if let Some(output) = self
                    .surfaces
                    .get(&n.surface.id())
                    .and_then(|s| s.output.as_ref())
                {
                    output.leave();
                }
            }
        }
        for p in &order {
            let n = tree.node(p.key);
            if !n.visible
                && let Some(output) = &self.surfaces[&n.surface.id()].output
            {
                output.enter();
            }
            n.visible = true;
            n.dirty = false;
        }
        tree.node(root).layers = order;
        if changed {
            tree.erases.remove(&root);
            if tree.nodes[&root].layers.is_empty() {
                (self.sink)(Event::Detached(root));
            } else if erasing {
                // Unlink and repick now; repaint at most once when several
                // sibling roles are destroyed in this dispatch turn.
                tree.erases.insert(root);
            } else {
                self.paint_root(root, update);
            }
        }
        if !self.paced {
            self.tree.as_mut().unwrap().pulse(root, self.started);
        }
        self.check_pointer_focus();
        if let Some(seat) = &mut self.seat {
            seat.repick(
                self.tree.as_ref().unwrap(),
                &mut self.serial,
                self.started.elapsed().as_millis() as u32,
            );
        }
    }

    pub(crate) fn unmap_xdg(&mut self, id: &ObjectId) {
        let s = self.surfaces.get_mut(id).unwrap();
        let event = s.unmap_role(self.tree.is_none());
        if let Some(tree) = &mut self.tree {
            let key = s.key;
            tree.node(key).frame = None;
            self.publish_tree(key, false);
        } else if let Some(event) = event {
            (self.sink)(event);
        }
    }
}
