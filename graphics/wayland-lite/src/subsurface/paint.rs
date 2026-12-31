//! Offscreen SHM fallback. Layer positions already include attachment offsets.
use super::projection::{Span, Target};
use crate::{Frame, MAX_FRAME_BYTES, PixelFormat, Transform};
use std::io;

pub(super) struct Layer<'a> {
    pub frame: &'a Frame,
    pub view: Option<crate::viewport::View>,
    pub x: i64,
    pub y: i64,
}

const MAX_LAYERS: usize = 17;
// Charge clipped destination pixels, including upscaling, up to four full buffers.
const MAX_SAMPLES: usize = 4 * (MAX_FRAME_BYTES / 4);
const ALPHA: usize = if cfg!(target_endian = "little") { 3 } else { 0 };

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid subsurface composition")
}

fn validate(f: &Frame) -> io::Result<()> {
    let bytes = (f.width as usize)
        .checked_mul(f.height as usize)
        .and_then(|n| n.checked_mul(4));
    if f.packed_damage
        || !(1..=16_384).contains(&f.width)
        || !(1..=16_384).contains(&f.height)
        || f.pixels.len() > MAX_FRAME_BYTES
        || bytes != Some(f.pixels.len())
        || f.scale == 0
        || !f.width.is_multiple_of(f.scale)
        || !f.height.is_multiple_of(f.scale)
        || f.transform.quarter_turns > 3
    {
        return Err(invalid());
    }
    Ok(())
}

fn copy_root(dst: &mut [[u8; 4]], src: &[[u8; 4]], format: PixelFormat) {
    if format == PixelFormat::Xrgb8888 {
        for (d, s) in dst.iter_mut().zip(src) {
            *d = *s;
            d[ALPHA] = 255;
        }
    } else {
        for (d, s) in dst.iter_mut().zip(src) {
            *d = s.map(|b| b.min(s[ALPHA]));
        }
    }
}

pub(super) fn patch_root(root: &mut Frame, patch: &mut Frame) {
    let d = patch.damage.expect("packed SHM capture");
    let width = d.width as usize;
    let dst = root.pixels.as_chunks_mut::<4>().0;
    let src = patch.pixels.as_chunks_mut::<4>().0;
    for (i, row) in src.chunks_exact_mut(width).enumerate() {
        let start = (d.y as usize + i) * root.width as usize + d.x as usize;
        let raw = &mut dst[start..start + width];
        // Retain the original SHM values, normalize only the outgoing raster.
        raw.copy_from_slice(row);
        copy_root(row, raw, root.format);
    }
}

pub(super) type Patch<'a> = Option<(crate::Key, &'a dyn Fn(crate::Key, crate::Damage) -> bool)>;

// Touch only a fresh, private client snapshot, never an original SHM mapping.
// compose_into still proves coverage, geometry and damage before sharing it.
#[cfg(feature = "layer-lease")]
pub(super) fn prepare_client(f: &mut Frame) {
    if f.format == PixelFormat::Xrgb8888
        && !f.packed_damage
        && f.transform == Transform::default()
        && crate::forward::SPARE_BYTES.contains(&f.pixels.len())
    {
        f.pixels.normalize_xrgb();
    }
}

pub(super) fn compose_into(
    root: &Frame,
    layers: &[Layer<'_>],
    spare: impl FnOnce() -> Option<Vec<u8>>,
    preferred: Option<u32>,
    cursor: bool,
    _patch: Patch<'_>,
) -> io::Result<Frame> {
    if layers.len() > MAX_LAYERS || (preferred.is_none() && root.transform != Transform::default())
    {
        return Err(invalid());
    }
    validate(root)?;
    let view = layers
        .iter()
        .find(|l| std::ptr::eq(l.frame, root))
        .ok_or_else(invalid)?
        .view;
    let target = Target::new(
        root,
        view,
        preferred.unwrap_or(120),
        cursor,
        layers.len() > 1,
    );
    let pixels_out = target.pixels;
    if !pixels_out.valid()
        || u64::from(pixels_out.w) * u64::from(pixels_out.h) * 4 > MAX_FRAME_BYTES as u64
    {
        return Err(invalid());
    }
    let mut seen = false;
    let mut visible = Vec::with_capacity(layers.len());
    for layer in layers {
        let f = layer.frame;
        if std::ptr::eq(f, root) {
            if seen || (layer.x, layer.y) != (0, 0) {
                return Err(invalid());
            }
            seen = true;
            if root.format == PixelFormat::Xrgb8888 {
                visible.clear();
            }
        } else {
            validate(f)?;
        }
        let Some((x, y)) = target.spans(layer) else {
            continue;
        };
        visible.push((f, x, y));
    }
    // Each span pair covers at most the validated root; 17 such areas fit usize.
    let samples: usize = visible.iter().map(|(_, x, y)| x.len * y.len).sum();
    if !seen || samples > MAX_SAMPLES {
        return Err(invalid());
    }

    let output = |pixels| Frame {
        key: root.key,
        surface_id: root.surface_id,
        width: pixels_out.w,
        height: pixels_out.h,
        scale: target.scale,
        viewport: target.viewport,
        transform: Transform::default(),
        offset: root.offset,
        format: root.format,
        damage: None,
        packed_damage: false,
        pixels,
    };
    // Report geometry once per guest bridge, never log pixel or application data.
    #[cfg(all(feature = "layer-lease", target_os = "linux"))]
    if !cursor
        && let Some((f, x, y)) = visible.last()
        && f.key != root.key
        && f.pixels.len() >= 512 * 1024
    {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| {
            eprintln!(
                "CW_LAYER_SHAPE root={}x{} child={}x{} visible={}x{} dst={},{} src={},{} format={:?} direct={} opaque={} viewport={}",
                pixels_out.w, pixels_out.h, f.width, f.height, x.len, y.len, x.dst, y.dst, x.src, y.src,
                f.format, x.direct() && y.direct() && f.transform == Transform::default(),
                f.pixels.opaque(), target.viewport.is_some(),
            );
        });
    }
    // A Windows client area usually leaves a narrow decoration around it.
    // The tree proves only this child changed; emit its complete pixels as
    // one ordered patch, never content from SHM still owned by the client.
    #[cfg(feature = "layer-lease")]
    if !cursor
        && let Some((f, x, y)) = visible.last()
        && f.transform == Transform::default()
        && x.direct()
        && y.direct()
        && x.src == 0
        && y.src == 0
        && (x.len, y.len) == (f.width as usize, f.height as usize)
        && crate::forward::SPARE_BYTES.contains(&f.pixels.len())
        && f.pixels.opaque()
    {
        if (f.width, f.height) == (pixels_out.w, pixels_out.h) {
            return Ok(output(f.pixels.clone()));
        }
        if let Some((only, allow)) = _patch
            && f.key == only
            && target.viewport.is_none()
            && root.offset == (0, 0)
            && f.pixels.len() >= pixels_out.w as usize * pixels_out.h as usize * 2
        {
            let damage = crate::Damage {
                x: x.dst as u32,
                y: y.dst as u32,
                width: f.width,
                height: f.height,
            };
            if allow(root.key, damage) {
                let mut frame = output(f.pixels.clone());
                frame.packed_damage = true;
                frame.damage = Some(damage);
                return Ok(frame);
            }
        }
    }
    let base = root.pixels.as_chunks::<4>().0;
    let len = pixels_out.w as usize * pixels_out.h as usize * 4;
    let mut pixels = spare().filter(|v| v.len() == len).unwrap_or_default();
    if pixels.is_empty() {
        pixels.try_reserve_exact(len).map_err(io::Error::other)?;
        pixels.resize(len, 0);
    }
    let dst = pixels.as_chunks_mut::<4>().0;
    let mut visible = visible.into_iter().peekable();
    // A bottom root covers every destination pixel. Fill directly instead
    // of clearing and then blending it over transparent black.
    if visible.peek().is_some_and(|(f, x, y)| {
        std::ptr::eq(*f, root)
            && root.transform == Transform::default()
            && root.width == pixels_out.w
            && root.height == pixels_out.h
            && x.direct()
            && y.direct()
            && x.src == 0
            && y.src == 0
    }) {
        visible.next();
        // A directly overlaid XRGB layer (e.g. a decorated swapchain)
        // replaces every pixel inside its clipped spans, even when scaled.
        // Leave that part of a recycled canvas untouched until draw().
        if let Some((f, x, y)) = visible.peek()
            && f.format == PixelFormat::Xrgb8888
        {
            let stride = pixels_out.w as usize;
            let mut start = 0;
            for row in y.dst..y.dst + y.len {
                let end = row * stride + x.dst;
                copy_root(&mut dst[start..end], &base[start..end], root.format);
                start = end + x.len;
            }
            copy_root(&mut dst[start..], &base[start..], root.format);
        } else {
            copy_root(dst, base, root.format);
        }
    } else {
        dst.fill([0; 4]);
    }
    for (f, x, y) in visible {
        draw(pixels_out.w, dst, f, x, y);
    }
    Ok(output(pixels.into()))
}

fn draw(width: u32, dst: &mut [[u8; 4]], f: &Frame, x: Span, y: Span) {
    let src = f.pixels.as_chunks::<4>().0;
    let (w, h) = (f.width as usize, f.height as usize);
    let opaque = f.format == PixelFormat::Xrgb8888;
    let direct = x.direct() && y.direct() && f.transform == Transform::default();
    for j in 0..y.len {
        let start = (y.dst + j) * width as usize + x.dst;
        let row = &mut dst[start..start + x.len];
        if direct {
            let start = (y.src + j) * w + x.src;
            let input = &src[start..start + x.len];
            if opaque {
                for (d, mut s) in row.iter_mut().zip(input.iter().copied()) {
                    s[ALPHA] = 255;
                    *d = s;
                }
            } else {
                for (d, s) in row.iter_mut().zip(input) {
                    over(d, *s);
                }
            }
            continue;
        }
        let v = y.sample(j);
        for (i, d) in row.iter_mut().enumerate() {
            // Same surface-to-buffer mapping as damage::Rect::to_buffer.
            let turns = f.transform.quarter_turns;
            let mut u = x.sample(i);
            if f.transform.flipped {
                let width = if turns.is_multiple_of(2) { w } else { h };
                u = width - 1 - u;
            }
            let (sx, sy) = match turns {
                0 => (u, v),
                1 => (v, h - 1 - u),
                2 => (w - 1 - u, h - 1 - v),
                _ => (w - 1 - v, u),
            };
            let mut s = src[sy * w + sx];
            if opaque {
                s[ALPHA] = 255;
            }
            over(d, s);
        }
    }
}

fn over(dst: &mut [u8; 4], src: [u8; 4]) {
    let a = src[ALPHA];
    if a == 255 {
        *dst = src;
    } else if a != 0 {
        for (d, s) in dst.iter_mut().zip(src) {
            let behind = (u16::from(*d) * u16::from(255 - a) + 127) / 255;
            *d = s.min(a) + behind as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Damage, Key, PixelFormat::*};

    fn compose(root: &Frame, layers: &[Layer<'_>]) -> io::Result<Frame> {
        compose_into(root, layers, || None, None, false, None)
    }

    #[test]
    #[cfg(feature = "layer-lease")]
    fn covering_layer_keeps_root_identity_and_an_immutable_snapshot() {
        let root = frame(1, 256, &vec![0xff0000bb; 256 * 128]);
        let mut front = frame(2, 256, &vec![0xff00ee33; 256 * 128]);
        front.format = Argb8888;
        let output = compose_into(
            &root,
            &[at(&root, 0, 0), at(&front, 0, 0)],
            || panic!("must not take another canvas"),
            None,
            false,
            None,
        )
        .unwrap();
        assert_eq!(output.key, root.key);
        assert_eq!(output.surface_id, root.surface_id);
        assert_eq!(output.format, root.format);
        assert_eq!(output.pixels.as_ptr(), front.pixels.as_ptr());
        assert!(crate::pixels::reclaim(output.pixels.clone()).is_none());
        let mut patch = frame(3, 1, &[0x44002211]);
        patch.damage = Some(Damage {
            x: 255,
            y: 127,
            width: 1,
            height: 1,
        });
        patch.packed_damage = true;
        patch_root(&mut front, &mut patch);
        assert_eq!(words(&output).last(), Some(&0xff00ee33));
        assert_eq!(words(&front).last(), Some(&0x44002211));
        assert!(crate::pixels::reclaim(output.pixels).is_some());
    }

    #[test]
    #[cfg(feature = "layer-lease")]
    fn unused_client_x_is_normalized_only_on_an_exclusive_snapshot() {
        let mut root = frame(1, 256, &vec![0x80707070; 256 * 128]);
        root.format = Argb8888;
        let mut client = frame(2, 256, &vec![0x00010203; 256 * 128]);
        let last = client.pixels.len() - 4 + ALPHA;
        client.pixels[last] = 63;
        let prior = client.pixels.clone();
        let ptr = prior.as_ptr();
        prepare_client(&mut client);
        assert_eq!(client.pixels.as_ptr(), ptr);
        assert_eq!(client.pixels[last], 63);
        drop(prior);
        prepare_client(&mut client);
        let output = compose(&root, &[at(&root, 0, 0), at(&client, 0, 0)]).unwrap();
        assert_eq!(output.pixels.as_ptr(), ptr);
        assert_eq!(output.format, Argb8888);
        assert!(words(&output).iter().all(|p| *p == 0xff010203));
        // Mutable access invalidates the proof and preserves the old lease.
        client.format = Argb8888;
        client.pixels[last] = 0;
        prepare_client(&mut client);
        assert_eq!(output.pixels[last], 255);
        assert!(!client.pixels.opaque());
        let blended = compose(&root, &[at(&root, 0, 0), at(&client, 0, 0)]).unwrap();
        assert!(!blended.pixels.shared());
        assert_eq!(blended.pixels[last], 128);
    }

    #[test]
    #[cfg(feature = "layer-lease")]
    fn boundary_alpha_and_clipped_layers_still_paint() {
        let root = frame(1, 256, &vec![0xff0000bb; 256 * 128]);
        let mut front = frame(2, 256, &vec![0xff00ee33; 256 * 128]);
        front.format = Argb8888;
        for i in [0, 4095, 4096, 256 * 128 - 1] {
            front.pixels[4 * i + ALPHA] = 254;
            let output = compose(&root, &[at(&root, 0, 0), at(&front, 0, 0)]).unwrap();
            assert!(!output.pixels.shared());
            assert_eq!(output.pixels[4 * i + ALPHA], 255);
            front.pixels[4 * i + ALPHA] = 255;
        }
        let clipped = compose(&root, &[at(&root, 0, 0), at(&front, 1, 0)]).unwrap();
        assert!(!clipped.pixels.shared());
        assert_eq!(words(&clipped)[0], 0xff0000bb);
        front.format = Xrgb8888;
        front.pixels[ALPHA] = 0;
        let fixed = compose(&front, &[at(&front, 0, 0)]).unwrap();
        assert_eq!(fixed.pixels[ALPHA], 255);
        assert_eq!(front.pixels[ALPHA], 0);
    }

    #[test]
    fn recycled_pixels_never_show_through_transparent_layers() {
        let mut root = frame(1, 2, &[0, 0x80004000]);
        root.format = Argb8888;
        let back = frame(2, 1, &[0x00112233]);
        for layers in [
            vec![at(&root, 0, 0)],
            vec![at(&back, 1, 0), at(&root, 0, 0)],
        ] {
            let clean = compose(&root, &layers).unwrap();
            let dirty = vec![0xff; root.pixels.len()];
            let ptr = dirty.as_ptr();
            let reused = compose_into(&root, &layers, || Some(dirty), None, false, None).unwrap();
            assert_eq!(reused.pixels.as_ptr(), ptr);
            assert_eq!(reused.pixels, clean.pixels);
            assert_eq!(words(&reused)[0], 0);
        }
    }

    fn frame(id: u32, width: u32, words: &[u32]) -> Frame {
        Frame {
            key: Key {
                id: id.into(),
                generation: 7,
            },
            surface_id: id,
            width,
            height: words.len() as u32 / width,
            scale: 1,
            viewport: None,
            transform: Transform::default(),
            offset: (0, 0),
            format: Xrgb8888,
            damage: None,
            packed_damage: false,
            pixels: words.iter().flat_map(|p| p.to_ne_bytes()).collect(),
        }
    }

    fn at(frame: &Frame, x: i64, y: i64) -> Layer<'_> {
        Layer {
            frame,
            view: None,
            x,
            y,
        }
    }

    fn words(f: &Frame) -> Vec<u32> {
        f.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_ne_bytes)
            .collect()
    }

    #[test]
    fn opaque_child_leaves_only_the_exposed_border_for_the_root() {
        let mut root = frame(1, 5, &[0x8037fe33; 20]);
        root.format = Argb8888;
        let child = frame(2, 3, &[0xff314281; 6]);
        let mut reference = frame(2, 3, &[0xff314281; 6]);
        reference.format = Argb8888;
        let mut glass = frame(3, 2, &[0x80112277, 0x00000000]);
        glass.format = Argb8888;
        for (x, y) in [(1, 1), (0, 2), (-1, -1), (4, 3), (5, 0)] {
            let expected = compose(
                &root,
                &[at(&root, 0, 0), at(&reference, x, y), at(&glass, 2, 1)],
            )
            .unwrap();
            let actual = compose_into(
                &root,
                &[at(&root, 0, 0), at(&child, x, y), at(&glass, 2, 1)],
                || Some(vec![0xde; root.pixels.len()]),
                None,
                false,
                None,
            )
            .unwrap();
            assert_eq!(actual.pixels, expected.pixels, "origin {x},{y}");
        }
    }

    #[test]
    fn xrgb_patch_keeps_raw_source_and_matches_full_composition() {
        let mut root = frame(1, 2, &[1, 2, 3, 4]);
        let mut patch = frame(1, 2, &[0x12000005, 6]);
        patch.height = 2;
        patch.packed_damage = true;
        patch.damage = Some(Damage {
            x: 0,
            y: 1,
            width: 2,
            height: 1,
        });
        patch_root(&mut root, &mut patch);
        assert_eq!(words(&root), [1, 2, 0x12000005, 6]);
        let full = compose(&root, &[at(&root, 0, 0)]).unwrap();
        assert_eq!(words(&patch), [0xff000005, 0xff000006]);
        assert_eq!(patch.pixels, full.pixels[8..]);
    }

    #[test]
    fn premultiplied_above_and_below_root() {
        let back = frame(2, 1, &[0x000000ff]);
        let mut root = frame(1, 2, &[0x80800000, 0x80000080]);
        root.format = Argb8888;
        root.offset = (-2, 5);
        root.damage = Some(Damage {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        });
        let mut front = frame(3, 1, &[0x80008000]);
        front.format = Argb8888;
        let out = compose(&root, &[at(&back, 0, 0), at(&root, 0, 0), at(&front, 1, 0)]).unwrap();
        assert_eq!(words(&out), [0xff80007f, 0xc0008040]);
        assert_eq!(
            (out.key, out.surface_id, out.offset),
            (root.key, 1, (-2, 5))
        );
        assert_eq!(out.format, Argb8888);
        assert!(!out.packed_damage && out.damage.is_none());
    }

    #[test]
    fn all_buffer_transforms_on_non_square_pixels() {
        let mut child = frame(2, 3, &[1, 2, 3, 4, 5, 6]);
        let expected = [
            [1, 2, 3, 4, 5, 6],
            [4, 1, 5, 2, 6, 3],
            [6, 5, 4, 3, 2, 1],
            [3, 6, 2, 5, 1, 4],
            [3, 2, 1, 6, 5, 4],
            [1, 4, 2, 5, 3, 6],
            [4, 5, 6, 1, 2, 3],
            [6, 3, 5, 2, 4, 1],
        ];
        for (t, expected) in expected.into_iter().enumerate() {
            let root = frame(1, if t % 2 == 0 { 3 } else { 2 }, &[0; 6]);
            child.transform = Transform {
                flipped: t >= 4,
                quarter_turns: t as u8 % 4,
            };
            let out = compose(&root, &[at(&root, 0, 0), at(&child, 0, 0)]).unwrap();
            assert_eq!(
                words(&out),
                expected.map(|v| 0xff000000 | v),
                "transform {t}"
            );
        }
    }

    #[test]
    fn scales_clip_in_logical_space_and_ignore_x_alpha() {
        let mut root = frame(1, 4, &[0; 8]);
        root.scale = 2;
        let child = frame(2, 2, &[1, 2, 3, 4]);
        let out = compose(
            &root,
            &[
                at(&root, 0, 0),
                at(&child, -1, -1),
                at(&child, i64::MIN, 0),
                at(&child, 0, i64::MAX),
            ],
        )
        .unwrap();
        assert_eq!(
            (out.width, out.height, out.scale, out.format),
            (4, 2, 2, Xrgb8888)
        );
        assert_eq!(
            words(&out),
            [4, 4, 0, 0, 4, 4, 0, 0].map(|n| 0xff000000 | n)
        );
        let mut hi = frame(3, 4, &[1, 2, 3, 4, 5, 6, 7, 8]);
        hi.scale = 2;
        let down = compose(&child, &[at(&child, 0, 0), at(&hi, 1, 1)]).unwrap();
        assert_eq!(words(&down), [1, 2, 3, 6].map(|n| 0xff000000 | n));
    }

    #[test]
    fn rejects_bad_frames_even_when_clipped() {
        let root = frame(1, 1, &[0]);
        let bad = |f: &Frame| {
            assert!(compose(&root, &[at(&root, 0, 0), at(f, i64::MAX, 0)]).is_err());
        };
        let mut f = frame(2, 2, &[0, 0]);
        f.packed_damage = true;
        bad(&f);
        f.packed_damage = false;
        f.scale = 0;
        bad(&f);
        f.scale = 2;
        bad(&f);
        f.scale = 1;
        f.transform.quarter_turns = 4;
        bad(&f);
        f.transform.quarter_turns = 0;
        f.pixels.pop();
        bad(&f);
        f.width = u32::MAX;
        f.height = u32::MAX;
        bad(&f);
        f.width = 0;
        f.pixels.clear();
        bad(&f);
    }

    #[test]
    fn requires_one_untransformed_root_at_origin() {
        let mut root = frame(1, 1, &[0]);
        assert!(compose(&root, &[]).is_err());
        assert!(compose(&root, &[at(&root, 1, 0)]).is_err());
        assert!(compose(&root, &[at(&root, 0, 0), at(&root, 0, 0)]).is_err());
        root.transform.flipped = true;
        assert!(compose(&root, &[at(&root, 0, 0)]).is_err());
    }

    #[test]
    fn limits_layer_count_and_upscaled_work() {
        let mut root = frame(1, 1, &[0]);
        let child = frame(2, 1, &[0]);
        let mut layers = vec![at(&root, 0, 0)];
        layers.extend((0..16).map(|_| at(&child, 0, 0)));
        assert!(compose(&root, &layers).is_ok());
        layers.push(at(&child, 0, 0));
        assert!(compose(&root, &layers).is_err());

        root.width = 2048;
        root.height = 2048;
        root.scale = 16;
        root.pixels.resize(2048 * 2048 * 4, 0);
        let child = frame(2, 128, &[0; 128 * 128]);
        let mut layers = vec![at(&root, 0, 0)];
        layers.extend((0..16).map(|_| at(&child, 0, 0)));
        assert!(compose(&root, &layers).is_err());
        layers.reverse();
        assert!(compose(&root, &layers).is_ok());
    }
}
