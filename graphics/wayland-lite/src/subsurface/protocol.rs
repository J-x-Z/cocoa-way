use super::{Batch, Key, Link, MAX_CHILDREN, Place, State, Tree, merge};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::{
        wl_subcompositor::{self, WlSubcompositor},
        wl_subsurface::{self, WlSubsurface},
    },
};

impl GlobalDispatch<WlSubcompositor, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlSubcompositor>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<WlSubcompositor, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &WlSubcompositor,
        request: wl_subcompositor::Request,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use wl_subcompositor::{Error, Request};
        let Request::GetSubsurface {
            id,
            surface,
            parent,
        } = request
        else {
            return;
        };
        let tree = state.tree.as_mut().unwrap();
        let Some(p) = state.surfaces.get(&parent.id()).filter(|s| !s.cursor_role) else {
            return resource.post_error(Error::BadParent, "invalid subsurface parent");
        };
        let parent = p.key;
        let Some(child) = state.surfaces.get_mut(&surface.id()) else {
            return resource.post_error(Error::BadSurface, "unknown surface");
        };
        let key = child.key;
        if tree.lineage(parent).any(|k| k == key) {
            return resource.post_error(Error::BadParent, "subsurface parent cycle");
        }
        if child.shell.is_some()
            || (child.had_role && !child.sub_role)
            || tree.nodes[&key].link.is_some()
            || tree.nodes[&key].visible
        {
            return resource.post_error(Error::BadSurface, "surface already in use");
        }
        if tree.nodes.values().filter(|n| n.link.is_some()).count() >= MAX_CHILDREN {
            return state.limit(dh, c"subsurface limit");
        }
        init.init(id, key);
        child.had_role = true;
        child.sub_role = true;
        let n = tree.node(key);
        n.child = true;
        n.link = Some(Link { parent, sync: true });
        tree.node(parent).pending.push(Place { key, x: 0, y: 0 });
    }
}

impl Dispatch<WlSubsurface, Key> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        sub: &WlSubsurface,
        request: wl_subsurface::Request,
        &key: &Key,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use wl_subsurface::Request::*;
        let tree = state.tree.as_mut().unwrap();
        let Some(link) = tree.nodes.get(&key).and_then(|n| n.link.as_ref()) else {
            return;
        };
        let parent = link.parent;
        if matches!(request, Destroy) {
            let id = tree.nodes[&key].surface.id();
            state.surfaces.get_mut(&id).unwrap().unmap_role(false);
            if let Some(root) = tree.unlink(key) {
                state.publish_tree(root, true);
            }
            return;
        }
        if !tree.nodes.contains_key(&parent) {
            return;
        }
        match request {
            SetPosition { x, y } => {
                if let Some(p) = tree.node(parent).pending.iter_mut().find(|p| p.key == key) {
                    (p.x, p.y) = (x.into(), y.into());
                }
            }
            PlaceAbove { ref sibling } | PlaceBelow { ref sibling } => {
                let above = matches!(request, PlaceAbove { .. });
                let sibling = state.surfaces.get(&sibling.id()).map(|s| s.key);
                let layout = &mut tree.node(parent).pending;
                let Some(pos) = layout
                    .iter()
                    .position(|p| Some(p.key) == sibling && p.key != key)
                else {
                    return sub.post_error(
                        wl_subsurface::Error::BadSurface,
                        "expected sibling or parent",
                    );
                };
                let old = layout.iter().position(|p| p.key == key).unwrap();
                let moved = layout.remove(old);
                layout.insert(pos - usize::from(old < pos) + usize::from(above), moved);
            }
            SetSync => tree.node(key).link.as_mut().unwrap().sync = true,
            SetDesync if link.sync => {
                tree.node(key).link.as_mut().unwrap().sync = false;
                if !tree.synced(key)
                    && let Some(root) = tree.release(key)
                {
                    state.publish_tree(root, false);
                }
            }
            _ => {}
        }
    }
}

impl Tree {
    fn subtree(&self, key: Key) -> Vec<Key> {
        let mut keys = vec![key];
        let mut i = 0;
        while i < keys.len() {
            let parent = keys[i];
            keys.extend(
                self.nodes[&parent]
                    .pending
                    .iter()
                    .filter(|p| p.key != parent)
                    .map(|p| p.key),
            );
            i += 1;
        }
        keys
    }

    // Older updates may already have been captured by an ancestor. Apply
    // those first, then any newer, now-desynchronized queues in tree order.
    fn release(&mut self, key: Key) -> Option<Key> {
        let descendants = self.subtree(key);
        let mut ancestors: Vec<_> = self.lineage(key).skip(1).collect();
        let mut batch = Batch::new();
        while let Some(ancestor) = ancestors.pop() {
            let Some(node) = self.nodes.get_mut(&ancestor) else {
                continue;
            };
            for k in &descendants {
                if let Some(update) = node.cached.remove(k) {
                    merge(&mut batch, *k, update);
                }
            }
        }
        for k in descendants {
            if !self.synced(k) {
                for (k, update) in std::mem::take(&mut self.node(k).cached) {
                    merge(&mut batch, k, update);
                }
            }
        }
        self.apply(batch);
        self.root(key)
    }

    fn unlink(&mut self, key: Key) -> Option<Key> {
        let parent = self.nodes[&key].link.as_ref()?.parent;
        // Materialize this branch's already-captured state before removing
        // the link. Later updates on descendants still belong to their own
        // queues, including NULL attaches that hide the previous image.
        let root = self.release(key);
        let captured = std::mem::take(&mut self.node(key).cached);
        self.apply(captured);
        self.node(key).link = None;
        if let Some(node) = self.nodes.get_mut(&parent) {
            node.pending.retain(|p| p.key != key);
            node.layout.retain(|p| p.key != key);
        }
        for node in self.nodes.values_mut() {
            if let Some(update) = node.cached.get_mut(&parent) {
                update.layout.retain(|p| p.key != key);
            }
        }
        self.node(key).frame = None;
        root
    }
}

impl State {
    pub(crate) fn remove_tree_surface(&mut self, key: Key) {
        let Some(tree) = &mut self.tree else { return };
        let root = tree.unlink(key);
        tree.erases.remove(&key);
        let old = tree.nodes.remove(&key).unwrap();
        for p in old.layers {
            if let Some(node) = tree.nodes.get_mut(&p.key) {
                node.visible = false;
                if let Some(output) = &self.surfaces[&node.surface.id()].output {
                    output.leave();
                }
            }
        }
        if let Some(root) = root {
            self.publish_tree(root, true);
        }
    }
}
