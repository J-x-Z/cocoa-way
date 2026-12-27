//! A selected wl_surface uses the same admitted SHM copy as any other surface.
//! Never borrow a Receiver across the image credit boundary or treat a guest
//! object ID as a native handle. The cursor lane can arrive before the image.
use cocoa_way_core::{
    Format, Key, Size,
    raster::{Change, Receiver},
    wire::Commit,
};
use std::{collections::VecDeque, sync::Arc};
use winit::window::CustomCursor;

const LIMIT: usize = 8;
const MAX_SIDE: u32 = 128;

#[derive(Clone, Default)]
pub enum Picture {
    #[default]
    Missing,
    Detached(u64),
    Ready(Arc<Sprite>),
}

pub struct Sprite {
    pub serial: u64,
    pub size: Size,
    pub rgba: Vec<u8>,
}

impl Sprite {
    fn from_bgra(c: Commit, format: Format, bytes: &[u8]) -> Option<Self> {
        let Size { w, h } = c.logical;
        let scale = c.scale_120 / 120;
        if !c.logical.valid()
            || w.max(h) > MAX_SIDE
            || c.pixels.w.max(c.pixels.h) > 256
            || c.transform > 7
            || !(1..=16).contains(&scale)
            || scale * 120 != c.scale_120
            || !matches!(format, Format::Argb8888 | Format::Xrgb8888)
        {
            return None;
        }
        let (bw, bh) = if c.transform & 1 == 0 { (w, h) } else { (h, w) };
        if (c.pixels.w, c.pixels.h) != (bw * scale, bh * scale)
            || bytes.len() != (c.pixels.w * c.pixels.h * 4) as usize
        {
            return None;
        }
        // Winit's AppKit cursor uses logical points and premultiplied RGBA.
        // Average in premultiplied space, applying the same surface-to-buffer
        // transform as damage. Hotspots are already surface-local.
        let pixels = bytes.as_chunks::<4>().0;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        let area = scale * scale;
        for y in 0..h {
            for x in 0..w {
                let x = if c.transform & 4 != 0 { w - 1 - x } else { x };
                let (i, j) = match c.transform & 3 {
                    0 => (x, y),
                    1 => (y, bh - 1 - x),
                    2 => (bw - 1 - x, bh - 1 - y),
                    _ => (bw - 1 - y, x),
                };
                let mut sums = [0u32; 4];
                for row in j * scale..(j + 1) * scale {
                    let start = (row * c.pixels.w + i * scale) as usize;
                    for px in &pixels[start..start + scale as usize] {
                        let a = if format == Format::Xrgb8888 {
                            255
                        } else {
                            px[3]
                        };
                        sums[0] += px[2].min(a) as u32;
                        sums[1] += px[1].min(a) as u32;
                        sums[2] += px[0].min(a) as u32;
                        sums[3] += a as u32;
                    }
                }
                rgba.extend(sums.map(|n| ((n + area / 2) / area) as u8));
            }
        }
        Some(Self {
            serial: c.serial,
            size: c.logical,
            rgba,
        })
    }

    pub fn source(&self, (x, y): (i32, i32)) -> Option<winit::window::CustomCursorSource> {
        CustomCursor::from_rgba(
            self.rgba.clone(),
            self.size.w as u16,
            self.size.h as u16,
            x.try_into().ok()?,
            y.try_into().ok()?,
        )
        .ok()
    }
}

impl Picture {
    /// Called on the graphics worker, outside the input queue lock.
    pub fn capture(rx: &Receiver, change: Change) -> Option<(Key, Self)> {
        match change {
            Change::Destroyed(key) | Change::Toplevel(key) | Change::Popup(key, _) => {
                Some((key, Self::Missing))
            }
            Change::Updated(c) if !rx.is_toplevel(c.surface) && rx.popup(c.surface).is_none() => {
                let picture = if c.buffer.is_none() {
                    Self::Detached(c.serial)
                } else {
                    rx.image(c.surface)
                        .filter(|im| Some(im.key) == c.buffer && im.serial == c.serial)
                        .and_then(|im| Sprite::from_bgra(c, im.desc.format, im.bytes()))
                        .map_or(Self::Missing, |p| Self::Ready(Arc::new(p)))
                };
                Some((c.surface, picture))
            }
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Cache(VecDeque<(Key, Picture)>);

impl Cache {
    pub fn lookup(&self, key: Key, serial: u64) -> Picture {
        self.0
            .iter()
            .find(|(k, image)| {
                *k == key
                    && match image {
                        Picture::Ready(p) => p.serial == serial,
                        Picture::Detached(s) => *s == serial,
                        Picture::Missing => false,
                    }
            })
            .map(|entry| entry.1.clone())
            .unwrap_or_default()
    }

    /// A report can select only the exact surface generation. Keep the
    /// current cursor while accepting up to seven other small images.
    pub fn update(&mut self, key: Key, picture: Picture, selected: Option<Key>) -> bool {
        let old = self.0.len();
        self.0.retain(|(k, _)| *k != key);
        let removed = self.0.len() != old;
        if matches!(picture, Picture::Missing) {
            return removed && selected == Some(key);
        }
        if self.0.len() == LIMIT {
            let victim = usize::from(Some(self.0[0].0) == selected);
            self.0.remove(victim);
        }
        self.0.push_back((key, picture));
        selected == Some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pointer::Feedback;
    use cocoa_way_core::cursor::{Selection, State, Update};

    fn sample() -> Commit {
        Commit {
            session: 17,
            serial: 8,
            surface: Key::new(5, 2).unwrap(),
            buffer: Some(Key::new(7, 1).unwrap()),
            logical: Size { w: 1, h: 1 },
            pixels: Size { w: 2, h: 2 },
            scale_120: 240,
            transform: 0,
            full: true,
        }
    }

    #[test]
    fn hidpi_averages_premultiplied_channels_and_validates_logical_hotspot() {
        let mut c = sample();
        let rgba = [8, 4, 0, 8, 7, 8, 9, 0, 0, 0, 64, 128, 0, 0, 0, 0];
        let im = Sprite::from_bgra(c, Format::Argb8888, &rgba).unwrap();
        assert_eq!(im.rgba, [16, 1, 2, 34]);
        assert!(im.source((0, 0)).is_some());
        assert!(im.source((1, 0)).is_none());
        assert!(im.source((0, -1)).is_none());
        assert!(Sprite::from_bgra(c, Format::Argb8888, &rgba[..15]).is_none());
        assert!(Sprite::from_bgra(c, Format::Rgba16Float, &rgba).is_none());
        c.scale_120 = 121;
        assert!(Sprite::from_bgra(c, Format::Argb8888, &rgba).is_none());
        c.scale_120 = 120;
        c.pixels = Size {
            w: MAX_SIDE + 1,
            h: 1,
        };
        c.logical = c.pixels;
        assert!(Sprite::from_bgra(c, Format::Argb8888, &[0; 516]).is_none());
    }

    #[test]
    fn transforms_use_the_same_orientation_as_wayland_damage() {
        let mut c = sample();
        c.scale_120 = 120;
        c.pixels = Size { w: 3, h: 2 };
        let bgra: Vec<_> = (1..=6).flat_map(|n| [0, 0, n, 0]).collect();
        for (t, first) in [1, 4, 6, 3, 3, 1, 4, 6].into_iter().enumerate() {
            c.transform = t as u32;
            c.logical = if t % 2 == 0 {
                c.pixels
            } else {
                Size { w: 2, h: 3 }
            };
            let im = Sprite::from_bgra(c, Format::Xrgb8888, &bgra).unwrap();
            assert_eq!(im.rgba[..4], [first, 0, 0, 255]);
            let mut red: Vec<_> = im.rgba.iter().step_by(4).copied().collect();
            red.sort_unstable();
            assert_eq!(red, [1, 2, 3, 4, 5, 6]);
        }
    }

    #[test]
    fn either_lane_can_arrive_first_and_retired_generations_cannot_be_selected() {
        let target = Key::new(1, 1).unwrap();
        let surface = sample().surface;
        let older = Key::new(surface.id, 1).unwrap();
        let pick = Update {
            applied: 1,
            state: State {
                target: Some(target),
                selection: Selection::Surface {
                    surface,
                    hotspot: (0, 0),
                },
                ..State::default()
            },
        };
        for image_first in [true, false] {
            let mut feed = Feedback::default();
            let pixels = || {
                Picture::Ready(Arc::new(
                    Sprite::from_bgra(sample(), Format::Argb8888, &[0; 16]).unwrap(),
                ))
            };
            feed.focus(Some(target), 1).unwrap();
            assert!(!feed.image(older, pixels()));
            if image_first {
                assert!(!feed.image(surface, pixels()));
            }
            let binding = |image| cocoa_way_core::cursor::Binding {
                update: pick,
                image,
            };
            assert!(feed.apply(binding(8), 1).unwrap());
            feed.take();
            if !image_first {
                assert!(matches!(feed.picture(), Picture::Missing));
                assert!(feed.image(surface, pixels()));
                feed.take();
            }
            for i in 10..30 {
                assert!(!feed.image(Key::new(i, 1).unwrap(), pixels()));
            }
            assert_eq!(feed.cache.0.len(), LIMIT);
            assert!(matches!(feed.picture(), Picture::Ready(_)));
            assert!(feed.apply(binding(9), 1).unwrap());
            feed.take();
            assert!(matches!(feed.picture(), Picture::Missing));
            assert!(feed.image(surface, Picture::Detached(9)));
            assert!(matches!(feed.picture(), Picture::Detached(9)));
            assert!(!feed.image(surface, Picture::Missing));
            assert!(matches!(feed.picture(), Picture::Missing));
            feed.focus(None, 2).unwrap();
            assert!(!feed.image(surface, pixels()));
            assert!(!feed.apply(pick, 2).unwrap());
            assert!(matches!(feed.picture(), Picture::Missing));
        }
    }
}
