//! SHM composition maps output pixel centers through surface-local space
//! into post-transform source pixels. Keep this independent from alpha blending.
use super::paint::Layer;
use crate::{Frame, Viewport, viewport::View};
use cocoa_way_core::Size;

impl View {
    pub fn whole(frame: &Frame) -> Self {
        let (w, h) = if frame.transform.quarter_turns.is_multiple_of(2) {
            (frame.width, frame.height)
        } else {
            (frame.height, frame.width)
        };
        Self {
            source: [0, 0, w * 256, h * 256],
            logical: Size {
                w: w / frame.scale,
                h: h / frame.scale,
            },
        }
    }
}

pub(super) struct Target {
    pub pixels: Size,
    pub logical: Size,
    pub viewport: Option<Viewport>,
    pub scale: u32,
}

impl Target {
    pub fn new(
        root: &Frame,
        view: Option<View>,
        preferred: u32,
        cursor: bool,
        children: bool,
    ) -> Self {
        let Some(view) = view else {
            let raw = View::whole(root);
            return Self {
                pixels: Size {
                    w: raw.source[2] / 256,
                    h: raw.source[3] / 256,
                },
                logical: raw.logical,
                viewport: None,
                scale: root.scale,
            };
        };
        let logical = view.logical;
        let mut pixels = Size {
            w: view.source[2].div_ceil(256),
            h: view.source[3].div_ceil(256),
        };
        // A solid-color 1x1 background must not reduce the entire child tree to one pixel.
        let preferred_size = |v: u32| (v * preferred + 60) / 120;
        if children && (pixels.w < logical.w || pixels.h < logical.h) {
            pixels = Size {
                w: preferred_size(logical.w),
                h: preferred_size(logical.h),
            };
        }
        let ratio = pixels.w / logical.w;
        let exact = (1..=16).contains(&ratio)
            && pixels.w == ratio * logical.w
            && pixels.h == ratio * logical.h;
        if cursor {
            // AppKit cursor hotspots are logical points. Preserve an integral
            // supersample where possible, otherwise resolve to one pixel per point.
            let scale = if exact { ratio } else { 1 };
            return Self {
                pixels: Size {
                    w: logical.w * scale,
                    h: logical.h * scale,
                },
                logical,
                scale,
                viewport: None,
            };
        }
        // A standalone toplevel keeps its source resolution. Metal already
        // fits the raster to the logical rectangle, including anisotropic views.
        let scale_120 = if exact { ratio * 120 } else { preferred };
        Self {
            pixels,
            logical,
            scale: if exact { ratio } else { 1 },
            viewport: Some(Viewport { logical, scale_120 }),
        }
    }

    pub fn spans(&self, layer: &Layer<'_>) -> Option<(Span, Span)> {
        let v = layer.view.unwrap_or_else(|| View::whole(layer.frame));
        let [x, y, w, h] = v.source;
        Some((
            Span::clip(layer.x, v.logical.w, x, w, self.logical.w, self.pixels.w)?,
            Span::clip(layer.y, v.logical.h, y, h, self.logical.h, self.pixels.h)?,
        ))
    }
}

pub(super) struct Span {
    pub dst: usize,
    pub src: usize,
    pub len: usize,
    // Only allocate for actual resampling. Index maps are shared by every row.
    map: Vec<u16>,
}

impl Span {
    pub fn direct(&self) -> bool {
        self.map.is_empty()
    }
    pub fn sample(&self, index: usize) -> usize {
        if self.direct() {
            self.src + index
        } else {
            self.map[index] as usize
        }
    }

    fn clip(
        pos: i64,
        extent: u32,
        src: u32,
        length: u32,
        logical: u32,
        pixels: u32,
    ) -> Option<Self> {
        let (n, l, p) = (i64::from(extent), i64::from(logical), i64::from(pixels));
        // Reject extreme subsurface positions before multiplying. The remaining
        // dimensions are <= 16384, lengths are in 1/256 px, products fit i64.
        if pos >= l || pos <= -n {
            return None;
        }
        // First pixel whose center lies on or after the logical edge.
        let edge = |v: i64| (2 * p * v.clamp(0, l) + l - 1) / (2 * l);
        let (a, b) = (edge(pos), edge(pos + n));
        if b <= a {
            return None;
        }
        let span = 2 * p * n;
        let index = |i: i64| {
            let rem = (2 * i + 1) * l - 2 * p * pos;
            ((i64::from(src) + rem * i64::from(length) / span) / 256) as usize
        };
        let map = if i64::from(length) * l == p * n * 256 || b - a == 1 {
            Vec::new()
        } else {
            (a..b).map(|i| index(i) as u16).collect()
        };
        Some(Self {
            dst: a as usize,
            src: index(a),
            len: (b - a) as usize,
            map,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Span;

    #[test]
    fn clipped_spans_agree_with_individual_half_open_pixel_centers() {
        for (logical, pixels) in [(1, 1), (9, 4), (3, 5), (5, 8), (7, 14), (17, 17)] {
            for pos in -19..=19 {
                for extent in 1..=18 {
                    for (src, len) in [(0, extent * 256), (128, 1), (64, 857), (5, 16383 * 256)] {
                        let span = Span::clip(pos, extent, src, len, logical, pixels);
                        let mut hits = 0;
                        for i in 0..pixels {
                            let center =
                                (f64::from(i) + 0.5) * f64::from(logical) / f64::from(pixels);
                            let local = center - pos as f64;
                            if !(0.0..f64::from(extent)).contains(&local) {
                                continue;
                            }
                            let s = span.as_ref().unwrap();
                            assert_eq!(s.dst + hits, i as usize);
                            let sample = (f64::from(src)
                                + local * f64::from(len) / f64::from(extent))
                                / 256.;
                            assert_eq!(s.sample(hits), (sample + 1e-9).floor() as usize);
                            hits += 1;
                        }
                        assert_eq!(span.map_or(0, |s| s.len), hits);
                    }
                }
            }
        }
    }

    #[test]
    fn extreme_offscreen_origins_and_full_range_source() {
        for pos in [i64::MIN, -16384, 16384, i64::MAX] {
            assert!(Span::clip(pos, 16384, 0, 16384 * 256, 16384, 16384).is_none());
        }
        let s = Span::clip(-1, 16384, 0, 16384 * 256, 16384, 16384).unwrap();
        assert!(s.direct());
        assert_eq!(s.sample(16382), 16383);
    }
}
