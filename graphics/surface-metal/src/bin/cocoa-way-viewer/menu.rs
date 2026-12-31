//! Popups live in the same content area and GPU command as their root.
//! A guest cannot place a menu over another application or a native title bar.
use cocoa_way_core::{
    Key, Size,
    raster::{MAX_POPUPS, Popup},
};
use cocoa_way_surface_metal::{MetalReceiver, Overlay};
use std::io::{self, Error};

struct Layer<T> {
    key: Key,
    position: Popup,
    origin: (i32, i32),
    size: Size,
    texture: T,
}

pub struct Menus<T = MetalReceiver> {
    layers: Vec<Layer<T>>,
}
impl<T> Default for Menus<T> {
    fn default() -> Self {
        Self { layers: Vec::new() }
    }
}

impl<T> Menus<T> {
    pub fn contains(&self, key: Key) -> bool {
        self.layers.iter().any(|l| l.key == key)
    }

    pub fn top_grab(&self) -> Option<Key> {
        self.grabs().next()
    }

    pub fn grabs(&self) -> impl Iterator<Item = Key> + '_ {
        self.layers
            .iter()
            .rev()
            .filter(|l| l.position.grab)
            .map(|l| l.key)
    }

    // Tooltips and other passive surfaces never steal input from their parent.
    pub fn hit(&self, x: i32, y: i32) -> Option<Key> {
        self.layers
            .iter()
            .rev()
            .find(|l| {
                let (left, top) = l.origin;
                l.position.grab
                    && x >= left
                    && y >= top
                    && x < left + l.size.w as i32
                    && y < top + l.size.h as i32
            })
            .map(|l| l.key)
    }

    pub fn geometry(&self, key: Key) -> Option<((i32, i32), Size)> {
        self.layers
            .iter()
            .find(|l| l.key == key)
            .map(|l| (l.origin, l.size))
    }

    pub fn remove(&mut self, root: Key, key: Key) {
        // Keep siblings. Prune descendants even if the guest retires a parent
        // before its children; never reparent on an ID reuse.
        let mut n = 0;
        while n < self.layers.len() {
            let layer = &self.layers[n];
            let p = layer.position.parent;
            if layer.key == key || (p != root && !self.layers[..n].iter().any(|l| l.key == p)) {
                self.layers.remove(n);
            } else {
                n += 1;
            }
        }
    }

    pub fn move_to(&mut self, root: Key, key: Key, position: Popup) -> io::Result<()> {
        let (_, size) = self
            .geometry(key)
            .ok_or_else(|| Error::other("unmapped menu"))?;
        self.place(root, key, position, size, || {
            Err(Error::other("missing menu texture"))
        })
    }

    pub fn place(
        &mut self,
        root: Key,
        key: Key,
        position: Popup,
        size: Size,
        create: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<()> {
        if !size.valid()
            || key == root
            || (position.parent != root && !self.contains(position.parent))
        {
            return Err(Error::other("unmapped menu parent"));
        }
        if let Some(layer) = self.layers.iter_mut().find(|l| l.key == key) {
            if layer.position.parent != position.parent || layer.position.grab != position.grab {
                return Err(Error::other("menu identity changed"));
            }
            layer.position = position;
            layer.size = size;
        } else {
            if self.layers.len() >= MAX_POPUPS {
                return Err(Error::other("menu depth exceeded"));
            }
            self.layers.push(Layer {
                key,
                position,
                size,
                origin: (0, 0),
                texture: create()?,
            });
        }
        // Positions are signed, bounded by the raster receiver. Recompute all
        // child origins when an ancestor changes its window geometry.
        for i in 0..self.layers.len() {
            let (before, tail) = self.layers.split_at_mut(i);
            let layer = &mut tail[0];
            let p = layer.position;
            let (x, y) = if p.parent == root {
                (0, 0)
            } else {
                before
                    .iter()
                    .find(|l| l.key == p.parent)
                    .ok_or_else(|| Error::other("invalid menu order"))?
                    .origin
            };
            layer.origin = (x + p.x, y + p.y);
        }
        Ok(())
    }
}

impl Menus {
    pub fn gpu(&mut self, key: Key) -> Option<&mut MetalReceiver> {
        self.layers
            .iter_mut()
            .find(|l| l.key == key)
            .map(|l| &mut l.texture)
    }
    pub fn overlays(&mut self) -> Vec<Overlay<'_>> {
        self.layers
            .iter_mut()
            .map(|l| Overlay {
                source: &mut l.texture,
                x: l.origin.0,
                y: l.origin.1,
                logical: l.size,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn k(id: u64) -> Key {
        Key { id, generation: 1 }
    }
    fn put(m: &mut Menus<()>, id: u64, parent: u64, x: i32, grab: bool) {
        m.place(
            k(1),
            k(id),
            Popup {
                parent: k(parent),
                x,
                y: 10,
                grab,
            },
            Size { w: 100, h: 60 },
            || Ok(()),
        )
        .unwrap()
    }
    #[test]
    fn nested_origin_and_hits_follow_parent_geometry_not_last_surface_created() {
        let mut m = Menus::default();
        put(&mut m, 2, 1, -10, true);
        put(&mut m, 3, 2, 50, true);
        put(&mut m, 4, 1, 25, false);
        assert_eq!(m.hit(39, 20), Some(k(2)));
        assert_eq!(m.hit(40, 20), Some(k(3)));
        assert_eq!(m.hit(140, 30), None);
        assert_eq!(m.hit(50, 80), None);
        let moved = Popup {
            parent: k(1),
            x: 20,
            y: 10,
            grab: true,
        };
        m.move_to(k(1), k(2), moved).unwrap();
        assert!(m.move_to(k(1), k(5), moved).is_err());
        assert_eq!(m.hit(40, 20), Some(k(2)));
        assert_eq!(m.hit(70, 20), Some(k(3)));
        assert_eq!(m.grabs().collect::<Vec<_>>(), [k(3), k(2)]);
        m.remove(k(1), k(2));
        assert!(m.top_grab().is_none() && !m.contains(k(3)) && m.contains(k(4)));
        assert!(
            m.place(
                k(1),
                k(3),
                Popup {
                    parent: k(2),
                    x: 0,
                    y: 0,
                    grab: true
                },
                Size { w: 1, h: 1 },
                || Ok(())
            )
            .is_err()
        );
    }
}
