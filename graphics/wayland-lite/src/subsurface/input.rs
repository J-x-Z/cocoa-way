use super::{Key, State, Tree};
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
        for p in self.nodes.get(&key)?.layers.iter().rev() {
            let n = &self.nodes[&p.key];
            if let Some(grab) = grab {
                if *grab == n.surface {
                    return Some((n.surface.clone(), (p.x, p.y)));
                }
                continue;
            }
            let (lx, ly) = (x - p.x, y - p.y);
            let f = n.frame.as_ref()?;
            let (w, h) = if f.transform.quarter_turns.is_multiple_of(2) {
                (f.width, f.height)
            } else {
                (f.height, f.width)
            };
            let (w, h) = n
                .view
                .map_or((w / f.scale, h / f.scale), |v| (v.logical.w, v.logical.h));
            if (0..i64::from(w)).contains(&lx)
                && (0..i64::from(h)).contains(&ly)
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
