use super::{Key, Node, State, Tree, View};
use cocoa_way_core::Rect;
use wayland_backend::server::{ClientId, ObjectId};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource,
    protocol::{
        wl_region::{self, WlRegion},
        wl_surface::WlSurface,
    },
};

#[derive(Clone)]
pub(super) struct Rule {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    add: bool,
}

pub(super) type Region = Vec<Rule>;

impl Rule {
    fn contains(&self, x: i64, y: i64) -> bool {
        let dx = x - i64::from(self.x);
        let dy = y - i64::from(self.y);
        (0..i64::from(self.width)).contains(&dx) && (0..i64::from(self.height)).contains(&dy)
    }
}

impl Dispatch<WlRegion, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        region: &WlRegion,
        request: wl_region::Request,
        _: &(),
        dh: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use wl_region::Request::*;
        let Some(tree) = &mut state.tree else { return };
        let Some(rules) = tree.regions.get_mut(&region.id()) else {
            return;
        };
        if let Add {
            x,
            y,
            width,
            height,
        }
        | Subtract {
            x,
            y,
            width,
            height,
        } = request
        {
            if width <= 0 || height <= 0 {
                return;
            }
            if rules.len() >= 128 {
                return state.limit(dh, c"region rectangle limit");
            }
            rules.push(Rule {
                x,
                y,
                width,
                height,
                add: matches!(request, Add { .. }),
            });
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, region: &WlRegion, _: &()) {
        if let Some(tree) = &mut state.tree {
            tree.regions.remove(&region.id());
        }
    }
}

impl Node {
    fn logical_bounds(&self) -> Option<Rect> {
        let frame = self.frame.as_ref()?;
        let view = self.view.unwrap_or_else(|| View::whole(frame));
        Some(view.logical.rect())
    }
}

impl Tree {
    pub fn new_region(&mut self, id: ObjectId) -> bool {
        if self.regions.len() >= 128 {
            return false;
        }
        self.regions.insert(id, Region::new());
        true
    }

    pub fn set_region(&mut self, key: Key, region: Option<ObjectId>) {
        // wl_surface takes a copy at set_input_region, not at commit.
        self.node(key).pending_input =
            region.map(|id| self.regions.get(&id).cloned().unwrap_or_default());
    }

    pub fn pick(
        &self,
        key: Key,
        (x, y): (i32, i32),
        grab: Option<&WlSurface>,
    ) -> Option<(WlSurface, (i64, i64))> {
        let (x, y) = (i64::from(x), i64::from(y));
        let root = self.nodes.get(&key)?;
        // Composition clips every layer to the root raster. A held button
        // still belongs to its original surface when dragged past that edge.
        if grab.is_none() && !root.logical_bounds()?.contains(x, y) {
            return None;
        }
        for p in root.layers.iter().rev() {
            let n = &self.nodes[&p.key];
            if let Some(grab) = grab {
                if *grab == n.surface {
                    return Some((n.surface.clone(), (p.x, p.y)));
                }
                continue;
            }
            let (lx, ly) = (x - p.x, y - p.y);
            if (p.key == key || n.logical_bounds()?.contains(lx, ly))
                && n.input.as_ref().is_none_or(|rules| {
                    rules
                        .iter()
                        .rev()
                        .find(|r| r.contains(lx, ly))
                        .is_some_and(|r| r.add)
                })
            {
                return Some((n.surface.clone(), (p.x, p.y)));
            }
        }
        None
    }
}

#[test]
fn clipped_popup_layers_only_keep_existing_grabs_outside_the_root() {
    use super::Place;
    use crate::{Frame, PixelFormat};
    use std::{os::unix::net::UnixStream, sync::Arc};

    let display = wayland_server::Display::<State>::new().unwrap();
    let mut handle = display.handle();
    let (server, _peer) = UnixStream::pair().unwrap();
    let client = handle.insert_client(server, Arc::new(())).unwrap();
    let mut tree = Tree::default();
    let mut layer = |id, scale| {
        let key = Key { id, generation: 1 };
        let surface = client
            .create_resource::<WlSurface, _, State>(&handle, 4, ())
            .unwrap();
        tree.created(key, surface.clone());
        tree.node(key).frame = Some(Frame {
            key,
            surface_id: surface.id().protocol_id(),
            width: 8,
            height: 4,
            scale,
            viewport: None,
            transform: Default::default(),
            offset: (0, 0),
            format: PixelFormat::Xrgb8888,
            damage: None,
            packed_damage: false,
            pixels: vec![0; 8 * 4 * 4].into(),
        });
        key
    };
    let root = layer(1, 2);
    let child = layer(2, 1);
    tree.node(root).input = Some(Vec::new());
    tree.node(root).layout.push(Place {
        key: child,
        x: -1,
        y: -1,
    });
    let mut layers = Vec::new();
    tree.flatten(root, 0, 0, &mut layers);
    tree.node(root).layers = layers;
    let surface = &tree.nodes[&child].surface;
    let hit = Some((surface.clone(), (-1, -1)));
    assert_eq!(tree.pick(root, (0, 0), None), hit);
    assert_eq!(tree.pick(root, (3, 1), None), hit);
    for pos in [(-1, 0), (0, -1), (4, 1), (3, 2)] {
        assert_eq!(tree.pick(root, pos, None), None, "{pos:?}");
        assert_eq!(tree.pick(root, pos, Some(surface)), hit);
    }
}
