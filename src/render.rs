use std::cell::RefCell;

use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm::Format;
use smithay::wayland::shm::{BufferData, with_buffer_contents};

use crate::metal_renderer::{
    BufferDamage, TextureAlpha,
    upload::{self, DamagePlan},
};

// Bound client-controlled copies and retain at most one smaller allocation per thread.
const MAX_SNAPSHOT_BYTES: usize = 256 * 1024 * 1024;
const MAX_CACHED_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;

thread_local! {
    static PIXEL_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    #[cfg(test)]
    static SNAPSHOT_COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct PixelScratch {
    pixels: Vec<u8>,
}

impl PixelScratch {
    fn take() -> Self {
        Self {
            pixels: PIXEL_SCRATCH.with(|slot| std::mem::take(&mut *slot.borrow_mut())),
        }
    }
}

impl Drop for PixelScratch {
    fn drop(&mut self) {
        if self.pixels.capacity() > MAX_CACHED_SNAPSHOT_BYTES {
            return;
        }
        self.pixels.clear();
        // No TLS borrow survives checkout, including across a reentrant/panicking callback.
        let _ = PIXEL_SCRATCH.try_with(|slot| {
            if let Ok(mut cached) = slot.try_borrow_mut() {
                if self.pixels.capacity() > cached.capacity() {
                    *cached = std::mem::take(&mut self.pixels);
                }
            }
        });
    }
}

/// The source is either a complete image (possibly pitched), or the exact
/// concatenation of the planned rectangles, each with tightly packed rows.
pub(crate) struct PixelSnapshot<'a> {
    pub data: BufferData,
    pub plan: DamagePlan,
    pub full_stride: Option<usize>,
    pub pixels: &'a [u8],
    pub alpha: TextureAlpha,
}

impl PixelSnapshot<'_> {
    pub(crate) fn regions(&self) -> impl Iterator<Item = (BufferDamage, &[u8], usize)> {
        let mut offset = 0;
        self.plan.regions().iter().map(move |&region| {
            let row = region.width as usize * 4;
            let pitch = self.full_stride.unwrap_or(row);
            let end = offset + (region.height as usize - 1) * pitch + row;
            let bytes = &self.pixels[offset..end];
            offset = end;
            (region, bytes, pitch)
        })
    }
}

/// Only raw copies run under Smithay's mapping/SIGBUS guard. No client memory
/// escapes, and a failed second rectangle cannot partially update a texture.
pub(crate) fn with_buffer_pixels<T>(
    buffer: &WlBuffer,
    plan: DamagePlan,
    read: impl FnOnce(PixelSnapshot<'_>) -> T,
) -> Option<T> {
    let mut scratch = PixelScratch::take();
    let (data, layout) = match with_buffer_contents(buffer, |ptr, len, data| {
        // SAFETY: Smithay keeps the mapping available and guards SIGBUS for this copy.
        let layout = unsafe { snapshot_regions(ptr, len, data, &plan, &mut scratch.pixels) }?;
        Some((data, layout))
    }) {
        Ok(result) => result?,
        Err(error) => {
            log::debug!("RENDER: could not read buffer as wl_shm: {}", error);
            return None;
        }
    };
    let (stride, alpha) = prepare_snapshot_pixels(&mut scratch.pixels, layout, data.format)?;
    Some(read(PixelSnapshot {
        data,
        plan,
        full_stride: plan.is_full(data.width, data.height).then_some(stride),
        pixels: &scratch.pixels,
        alpha,
    }))
}

/// Capture BGRA into disjoint, idle host storage. Keep it unpublished until
/// success: a mapping fault can leave a partially written destination.
pub(crate) fn capture_linear(
    buffer: &WlBuffer,
    expected: (i32, i32, Format),
    dst: &mut [u8],
    pitch: usize,
) -> Option<TextureAlpha> {
    let layout = with_buffer_contents(buffer, |ptr, len, data| {
        // SAFETY: Smithay guards the mapping; only raw copies touch client memory.
        unsafe { snapshot_linear(ptr, len, data, expected, dst, pitch) }
    })
    .ok()??;
    prepare_linear_pixels(dst, layout, expected.2)
}

fn prepare_linear_pixels(
    dst: &mut [u8],
    layout: PixelLayout,
    format: Format,
) -> Option<TextureAlpha> {
    if !matches!(format, Format::Argb8888 | Format::Xrgb8888) {
        let pixels = &mut dst[..layout.byte_len];
        if layout.stride == layout.row_bytes {
            swizzle_pixels(format, pixels)?;
        } else {
            for row in pixels.chunks_mut(layout.stride) {
                swizzle_pixels(format, &mut row[..layout.row_bytes])?;
            }
        }
    }
    shm_format_alpha(format)
}

/// # Safety
/// The mapped pool must be disjoint from `dst` and guarded as in snapshot_pool_pixels.
unsafe fn snapshot_linear(
    ptr: *const u8,
    pool_len: usize,
    data: BufferData,
    expected: (i32, i32, Format),
    dst: &mut [u8],
    pitch: usize,
) -> Option<PixelLayout> {
    if (data.width, data.height, data.format) != expected {
        return None;
    }
    let src = validate_pool_metadata(ptr, pool_len, data)?;
    let out = PixelLayout::new(dst.len(), 0, data.width as usize, src.height, pitch)?;
    // SAFETY: Both layouts cover the last active pixel, excluding trailing padding.
    unsafe {
        let from = ptr.add(src.offset);
        let to = dst.as_mut_ptr();
        if src.stride == src.row_bytes && pitch == src.row_bytes {
            std::ptr::copy_nonoverlapping(from, to, src.byte_len);
        } else {
            for y in 0..src.height {
                std::ptr::copy_nonoverlapping(
                    from.add(y * src.stride),
                    to.add(y * pitch),
                    src.row_bytes,
                );
            }
        }
    }
    Some(out)
}

/// Validate the entire advertised buffer range without reading client memory.
/// The returned protocol metadata is owned; no SHM pointer escapes the guard.
pub(crate) fn buffer_metadata(buffer: &WlBuffer) -> Option<BufferData> {
    with_buffer_contents(buffer, |ptr, len, data| {
        validate_pool_metadata(ptr, len, data)?;
        Some(data)
    })
    .ok()?
}

/// Read only the audit marker's first-row prefix, without a full-image snapshot.
pub fn read_buffer_probe_marker(buffer: &WlBuffer) -> Option<[u8; 120]> {
    let (data, pixels) = with_buffer_contents(buffer, |ptr, len, data| {
        // SAFETY: Only the fixed raw copy touches SHM, inside its mapping/SIGBUS guard.
        let pixels = unsafe { snapshot_probe_pixels(ptr, len, data) }?;
        Some((data, pixels))
    })
    .ok()??;
    decode_probe_pixels(data, pixels)
}

// Convert only owned marker bytes after the SHM guard has returned successfully.
fn decode_probe_pixels(
    data: BufferData,
    mut pixels: [u8; crate::probe_marker::PIXEL_BYTES],
) -> Option<[u8; 120]> {
    for pixel in pixels.chunks_exact_mut(4) {
        let bgra = pixel_to_bgra(data.format, pixel)?;
        pixel.copy_from_slice(&bgra);
    }
    crate::probe_marker::decode(data.width, &pixels)
}

/// # Safety
/// `ptr` must address `pool_len` mapped bytes, with SHM calls inside Smithay's guard.
unsafe fn snapshot_probe_pixels(
    ptr: *const u8,
    pool_len: usize,
    data: BufferData,
) -> Option<[u8; crate::probe_marker::PIXEL_BYTES]> {
    shm_format_alpha(data.format)?;
    if ptr.is_null() || data.width < crate::probe_marker::PIXEL_COUNT as i32 {
        return None;
    }
    let layout = PixelLayout::for_buffer(pool_len, data)?;
    let mut pixels = [0; crate::probe_marker::PIXEL_BYTES];
    unsafe {
        std::ptr::copy_nonoverlapping(ptr.add(layout.offset), pixels.as_mut_ptr(), pixels.len());
    }
    Some(pixels)
}

#[derive(Clone, Copy, Debug)]
struct PixelLayout {
    offset: usize,
    row_bytes: usize,
    height: usize,
    stride: usize,
    byte_len: usize,
}

impl PixelLayout {
    fn for_buffer(pool_len: usize, data: BufferData) -> Option<Self> {
        Self::new(
            pool_len,
            usize::try_from(data.offset).ok()?,
            usize::try_from(data.width).ok()?,
            usize::try_from(data.height).ok()?,
            usize::try_from(data.stride).ok()?,
        )
    }

    fn new(
        pool_len: usize,
        offset: usize,
        width: usize,
        height: usize,
        stride: usize,
    ) -> Option<Self> {
        let row_bytes = width.checked_mul(4)?;
        if row_bytes == 0 || stride < row_bytes {
            return None;
        }
        let byte_len = height
            .checked_sub(1)?
            .checked_mul(stride)?
            .checked_add(row_bytes)?;
        let end = offset.checked_add(byte_len)?;
        if end > pool_len || end > isize::MAX as usize || byte_len > MAX_SNAPSHOT_BYTES {
            return None;
        }
        Some(Self {
            offset,
            row_bytes,
            height,
            stride,
            byte_len,
        })
    }
}

/// Copy without ever constructing a reference into the source mapping.
///
/// # Safety
/// For valid supported metadata, `ptr` must address `pool_len` mapped bytes for
/// this call, disjoint from `pixels`. SHM calls must stay inside Smithay's guard.
unsafe fn snapshot_pool_pixels(
    ptr: *const u8,
    pool_len: usize,
    data: BufferData,
    pixels: &mut Vec<u8>,
) -> Option<PixelLayout> {
    let layout = validate_pool_metadata(ptr, pool_len, data)?;
    pixels.clear();
    pixels.try_reserve_exact(layout.byte_len).ok()?;
    // Only expose initialized host bytes, and only after the raw copy completes.
    unsafe {
        std::ptr::copy_nonoverlapping(ptr.add(layout.offset), pixels.as_mut_ptr(), layout.byte_len);
        pixels.set_len(layout.byte_len);
    }
    #[cfg(test)]
    SNAPSHOT_COPIES.with(|copies| copies.set(copies.get() + 1));
    Some(layout)
}

/// # Safety
/// As for snapshot_pool_pixels. Validate the *whole* advertised source even if
/// only a small part of its first row is damaged. Padding never enters a patch.
unsafe fn snapshot_regions(
    ptr: *const u8,
    pool_len: usize,
    data: BufferData,
    plan: &DamagePlan,
    pixels: &mut Vec<u8>,
) -> Option<PixelLayout> {
    if plan.is_full(data.width, data.height) {
        return unsafe { snapshot_pool_pixels(ptr, pool_len, data, pixels) };
    }
    let src = validate_pool_metadata(ptr, pool_len, data)?;
    let bytes = plan.packed_len(data.width, data.height)?;
    if bytes == 0 || bytes > MAX_SNAPSHOT_BYTES {
        return None;
    }
    pixels.clear();
    pixels.try_reserve_exact(bytes).ok()?;
    let mut written = 0;
    // SAFETY: packed_len checked every extent and the summed length. src was
    // checked through the last live pixel (not just to the last row's start).
    unsafe {
        for r in plan.regions() {
            let start = src.offset + (r.y as usize) * src.stride + (r.x as usize) * 4;
            let row = r.width as usize * 4;
            let height = r.height as usize;
            let from = ptr.add(start);
            let to = pixels.as_mut_ptr().add(written);
            if src.stride == row {
                std::ptr::copy_nonoverlapping(from, to, height * row);
            } else {
                for y in 0..height {
                    std::ptr::copy_nonoverlapping(from.add(y * src.stride), to.add(y * row), row);
                }
            }
            written += height * row;
        }
        pixels.set_len(written);
    }
    #[cfg(test)]
    SNAPSHOT_COPIES.with(|copies| copies.set(copies.get() + 1));
    // The converter only needs one span for packed rows, regardless of their shape.
    Some(PixelLayout {
        offset: 0,
        row_bytes: bytes,
        height: 1,
        stride: bytes,
        byte_len: bytes,
    })
}

fn validate_pool_metadata(
    ptr: *const u8,
    pool_len: usize,
    data: BufferData,
) -> Option<PixelLayout> {
    shm_format_alpha(data.format)?;
    let layout = PixelLayout::for_buffer(pool_len, data)?;
    if ptr.is_null() {
        return None;
    }
    Some(layout)
}

fn prepare_snapshot_pixels(
    pixels: &mut Vec<u8>,
    layout: PixelLayout,
    format: Format,
) -> Option<(usize, TextureAlpha)> {
    let alpha = shm_format_alpha(format)?;
    if pixels.len() != layout.byte_len {
        return None;
    }
    // Preserve native BGRA row pitch and the existing opaque-XRGB alpha contract.
    if matches!(format, Format::Argb8888 | Format::Xrgb8888) {
        return Some((layout.stride, alpha));
    }

    let packed_len = layout.row_bytes.checked_mul(layout.height)?;
    if layout.stride != layout.row_bytes {
        // Compact towards the front. No destination row overlaps a later source row.
        for y in 1..layout.height {
            let src = y * layout.stride;
            pixels.copy_within(src..src + layout.row_bytes, y * layout.row_bytes);
        }
    }
    pixels.truncate(packed_len);
    swizzle_pixels(format, pixels)?;
    Some((layout.row_bytes, alpha))
}

fn swizzle_pixels(format: Format, pixels: &mut [u8]) -> Option<()> {
    if !upload::swizzle(format, pixels) {
        for pixel in pixels.chunks_exact_mut(4) {
            let bgra = pixel_to_bgra(format, pixel)?;
            pixel.copy_from_slice(&bgra);
        }
    }
    Some(())
}

fn shm_format_alpha(format: Format) -> Option<TextureAlpha> {
    match format {
        Format::Argb8888 | Format::Abgr8888 | Format::Rgba8888 | Format::Bgra8888 => {
            Some(TextureAlpha::Premultiplied)
        }
        Format::Xrgb8888 | Format::Xbgr8888 | Format::Rgbx8888 | Format::Bgrx8888 => {
            Some(TextureAlpha::Opaque)
        }
        _ => None,
    }
}

fn pixel_to_bgra(format: Format, bytes: &[u8]) -> Option<[u8; 4]> {
    let b0 = bytes[0];
    let b1 = bytes[1];
    let b2 = bytes[2];
    match format {
        Format::Argb8888 => Some([b0, b1, b2, bytes[3]]),
        Format::Xrgb8888 => Some([b0, b1, b2, 0xFF]),
        Format::Abgr8888 => Some([b2, b1, b0, bytes[3]]),
        Format::Xbgr8888 => Some([b2, b1, b0, 0xFF]),
        Format::Rgba8888 => Some([b1, b2, bytes[3], b0]),
        Format::Rgbx8888 => Some([b1, b2, bytes[3], 0xFF]),
        Format::Bgra8888 => Some([bytes[3], b2, b1, b0]),
        Format::Bgrx8888 => Some([bytes[3], b2, b1, 0xFF]),
        _ => {
            log::debug!("RENDER: unsupported wl_shm format {:?}", format);
            None
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn snapshot_copies() -> usize {
        SNAPSHOT_COPIES.with(|copies| copies.get())
    }

    // Exercise real scratch checkout, raw copy and conversion with stable host input.
    pub(crate) fn snapshot_fixture(data: BufferData, source: &[u8]) -> Option<Vec<u8>> {
        let mut scratch = PixelScratch::take();
        let layout = snapshot_into(source, data, &mut scratch.pixels)?;
        prepare_snapshot_pixels(&mut scratch.pixels, layout, data.format)?;
        Some(scratch.pixels.clone())
    }

    fn buffer_data(format: Format) -> BufferData {
        BufferData {
            offset: 0,
            width: 1,
            height: 1,
            stride: 4,
            format,
        }
    }

    fn snapshot_into(pool: &[u8], data: BufferData, pixels: &mut Vec<u8>) -> Option<PixelLayout> {
        // SAFETY: Tests use initialized host memory, disjoint from the destination.
        unsafe { snapshot_pool_pixels(pool.as_ptr(), pool.len(), data, pixels) }
    }

    fn probe_fixture(format: Format) -> (BufferData, Vec<u8>, [u8; 120]) {
        let data = BufferData {
            offset: 7,
            width: 44,
            height: 2,
            stride: 192,
            format,
        };
        let mut marker = std::array::from_fn(|i| i as u8);
        marker[..4].copy_from_slice(b"CWIP");
        marker[4..6].copy_from_slice(&1_u16.to_le_bytes());
        marker[6..8].copy_from_slice(&120_u16.to_le_bytes());
        let mut pool = vec![0xEE; data.offset as usize + data.stride as usize + 44 * 4];
        let alpha = if shm_format_alpha(format) == Some(TextureAlpha::Opaque) {
            17 // Opaque formats must ignore the unused X channel.
        } else {
            255
        };
        for (index, rgb) in marker.chunks_exact(3).enumerate() {
            let [r, g, b] = [rgb[0], rgb[1], rgb[2]];
            let pixel = match format {
                Format::Argb8888 | Format::Xrgb8888 => [b, g, r, alpha],
                Format::Abgr8888 | Format::Xbgr8888 => [r, g, b, alpha],
                Format::Rgba8888 | Format::Rgbx8888 => [alpha, b, g, r],
                Format::Bgra8888 | Format::Bgrx8888 => [alpha, r, g, b],
                _ => panic!("unsupported test format"),
            };
            let start = data.offset as usize + index * 4;
            pool[start..start + 4].copy_from_slice(&pixel);
        }
        (data, pool, marker)
    }

    #[test]
    fn probe_prefix_is_bounded_owned_and_correct_for_all_supported_formats() {
        for format in [
            Format::Argb8888,
            Format::Xrgb8888,
            Format::Abgr8888,
            Format::Xbgr8888,
            Format::Rgba8888,
            Format::Rgbx8888,
            Format::Bgra8888,
            Format::Bgrx8888,
        ] {
            let (data, mut pool, marker) = probe_fixture(format);
            // SAFETY: The source is initialized host storage, not client SHM.
            let pixels = unsafe { snapshot_probe_pixels(pool.as_ptr(), pool.len(), data) }.unwrap();
            assert_eq!(pixels.len(), 160);
            assert_eq!(&pixels, &pool[7..167]);
            pool.fill(0);
            assert_eq!(
                decode_probe_pixels(data, pixels),
                Some(marker),
                "{format:?}"
            );
        }
    }

    #[test]
    fn probe_prefix_rejects_nonopaque_alpha_pixels() {
        for format in [
            Format::Argb8888,
            Format::Abgr8888,
            Format::Rgba8888,
            Format::Bgra8888,
        ] {
            let (data, pool, _) = probe_fixture(format);
            // SAFETY: The source is initialized host storage, not client SHM.
            let mut pixels =
                unsafe { snapshot_probe_pixels(pool.as_ptr(), pool.len(), data) }.unwrap();
            let alpha = match format {
                Format::Argb8888 | Format::Abgr8888 => 159,
                _ => 156,
            };
            pixels[alpha] = 254;
            assert!(decode_probe_pixels(data, pixels).is_none(), "{format:?}");
        }
    }

    #[test]
    fn probe_prefix_rejects_invalid_or_truncated_buffer_layouts() {
        let (data, pool, _) = probe_fixture(Format::Argb8888);
        for invalid in [
            BufferData { offset: -1, ..data },
            BufferData { width: -1, ..data },
            BufferData { width: 39, ..data },
            BufferData { height: 0, ..data },
            BufferData { height: -1, ..data },
            BufferData { stride: -1, ..data },
            BufferData {
                stride: 175,
                ..data
            },
            BufferData {
                offset: i32::MAX,
                ..data
            },
            BufferData {
                height: i32::MAX,
                ..data
            },
            BufferData {
                width: i32::MAX,
                stride: i32::MAX,
                ..data
            },
            BufferData {
                format: Format::Rgb565,
                ..data
            },
        ] {
            // SAFETY: Invalid metadata is rejected before any source read.
            assert!(unsafe { snapshot_probe_pixels(pool.as_ptr(), pool.len(), invalid) }.is_none());
        }
        // A readable prefix does not excuse an invalid complete buffer extent.
        assert!(unsafe { snapshot_probe_pixels(pool.as_ptr(), 167, data) }.is_none());
        assert!(unsafe { snapshot_probe_pixels(std::ptr::null(), pool.len(), data) }.is_none());
        let one_row = BufferData {
            offset: 0,
            width: 40,
            height: 1,
            stride: 160,
            ..data
        };
        assert!(unsafe { snapshot_probe_pixels(pool.as_ptr(), 159, one_row) }.is_none());
        assert!(unsafe { snapshot_probe_pixels(pool.as_ptr(), 160, one_row) }.is_some());
    }

    #[test]
    fn linear_capture_skips_padding_and_preserves_alpha() {
        let raw = [1, 2, 3, 4, 5, 6, 7, 8];
        for format in [Format::Xrgb8888, Format::Abgr8888] {
            let tight = BufferData {
                height: 2,
                ..buffer_data(format)
            };
            let bgra = snapshot_fixture(tight, &raw).unwrap();
            for (stride, pitch) in [(4, 4), (7, 4), (4, 8), (7, 8)] {
                let data = BufferData {
                    offset: 1,
                    stride: stride as i32,
                    ..tight
                };
                let mut pool = vec![0xEE; 1 + stride + 4];
                pool[1..5].copy_from_slice(&raw[..4]);
                pool[1 + stride..].copy_from_slice(&raw[4..]);
                let shape = (1, 2, format);
                let mut dst = [0xCC; 16];
                let mut expected = dst;
                expected[..4].copy_from_slice(&bgra[..4]);
                expected[pitch..pitch + 4].copy_from_slice(&bgra[4..]);
                // SAFETY: The pool and destination are disjoint host storage.
                let layout = unsafe {
                    snapshot_linear(pool.as_ptr(), pool.len(), data, shape, &mut dst, pitch)
                }
                .unwrap();
                let alpha = prepare_linear_pixels(&mut dst, layout, format).unwrap();
                assert_eq!(Some(alpha), shm_format_alpha(format));
                assert_eq!(dst, expected);
            }
        }
    }

    #[test]
    fn linear_capture_checks_both_extents_and_expected_layout_before_copy() {
        let data = BufferData {
            height: 2,
            ..buffer_data(Format::Argb8888)
        };
        let pool = [1; 8];
        let expected = (1, 2, data.format);
        for (len, size, pitch, layout) in [
            (7, 12, 8, expected),
            (8, 11, 8, expected),
            (8, 12, 3, expected),
            (8, 12, usize::MAX, expected),
            (8, 12, 8, (2, 2, data.format)),
            (8, 12, 8, (1, 1, data.format)),
            (8, 12, 8, (1, 2, Format::Xrgb8888)),
        ] {
            let mut dst = [0xCC; 12];
            // SAFETY: Each advertised source range is within the test pool.
            let result = unsafe {
                snapshot_linear(pool.as_ptr(), len, data, layout, &mut dst[..size], pitch)
            };
            assert!(result.is_none());
            assert_eq!(dst, [0xCC; 12]);
        }
    }

    #[test]
    fn owned_snapshot_preserves_offset_padded_rows_and_survives_source_changes() {
        let source = [
            1, 2, 3, 4, 5, 6, 7, 8, 99, 99, 99, 99, 9, 10, 11, 12, 13, 14, 15, 16,
        ];
        for (format, alpha) in [
            (Format::Argb8888, TextureAlpha::Premultiplied),
            (Format::Xrgb8888, TextureAlpha::Opaque),
        ] {
            let data = BufferData {
                offset: 128,
                width: 2,
                height: 2,
                stride: 12,
                ..buffer_data(format)
            };
            let mut pool = vec![0xEE; data.offset as usize];
            // The last row need not include trailing stride padding.
            pool.extend_from_slice(&source);
            let mut pixels = Vec::new();
            let layout = snapshot_into(&pool, data, &mut pixels).unwrap();
            assert_ne!(pixels.as_ptr(), pool.as_ptr().wrapping_add(128));

            pool.fill(0xDD);
            drop(pool);
            let (stride, detected_alpha) =
                prepare_snapshot_pixels(&mut pixels, layout, format).unwrap();
            assert_eq!(stride, 12);
            assert_eq!(pixels, source);
            assert_eq!(detected_alpha, alpha);
        }
    }

    #[test]
    fn swizzled_snapshot_compacts_padded_rows_from_nonzero_offset() {
        let data = BufferData {
            offset: 5,
            width: 2,
            height: 3,
            stride: 12,
            ..buffer_data(Format::Abgr8888)
        };
        let mut pool = vec![0xEE; 5];
        pool.extend_from_slice(&[
            3, 2, 1, 4, 7, 6, 5, 8, 99, 99, 99, 99, 11, 10, 9, 12, 15, 14, 13, 16, 99, 99, 99, 99,
            19, 18, 17, 20, 23, 22, 21, 24,
        ]);
        let mut pixels = Vec::new();
        let layout = snapshot_into(&pool, data, &mut pixels).unwrap();
        let allocation = pixels.as_ptr();
        let (stride, alpha) = prepare_snapshot_pixels(&mut pixels, layout, data.format).unwrap();

        assert_eq!(stride, 8);
        assert_eq!(alpha, TextureAlpha::Premultiplied);
        assert_eq!(pixels, (1..=24).collect::<Vec<u8>>());
        assert_eq!(pixels.as_ptr(), allocation);
    }

    #[test]
    fn converts_supported_32_bit_formats_to_bgra_without_losing_alpha() {
        let cases = [
            (Format::Argb8888, [1, 2, 3, 4], TextureAlpha::Premultiplied),
            (Format::Xrgb8888, [1, 2, 3, 0xFF], TextureAlpha::Opaque),
            (Format::Abgr8888, [3, 2, 1, 4], TextureAlpha::Premultiplied),
            (Format::Xbgr8888, [3, 2, 1, 0], TextureAlpha::Opaque),
            (Format::Rgba8888, [4, 1, 2, 3], TextureAlpha::Premultiplied),
            (Format::Rgbx8888, [0, 1, 2, 3], TextureAlpha::Opaque),
            (Format::Bgra8888, [4, 3, 2, 1], TextureAlpha::Premultiplied),
            (Format::Bgrx8888, [0, 3, 2, 1], TextureAlpha::Opaque),
        ];

        for (format, source, alpha) in cases {
            let mut pixels = Vec::new();
            let layout = snapshot_into(&source, buffer_data(format), &mut pixels).unwrap();
            let (stride, detected_alpha) =
                prepare_snapshot_pixels(&mut pixels, layout, format).unwrap();
            assert_eq!(stride, 4);
            assert_eq!(
                pixels,
                [
                    1,
                    2,
                    3,
                    if alpha == TextureAlpha::Opaque {
                        0xFF
                    } else {
                        4
                    }
                ]
            );
            assert_eq!(detected_alpha, alpha);
        }
    }

    #[test]
    fn native_xrgb_keeps_unused_alpha_bytes_and_reports_opaque() {
        let data = buffer_data(Format::Xrgb8888);
        let mut pixels = Vec::new();
        let layout = snapshot_into(&[1, 2, 3, 0], data, &mut pixels).unwrap();
        assert_eq!(
            prepare_snapshot_pixels(&mut pixels, layout, data.format),
            Some((4, TextureAlpha::Opaque))
        );
        assert_eq!(pixels, [1, 2, 3, 0]);
    }

    #[test]
    fn sparse_snapshot_preserves_pixels_across_stride_offset_and_channel_order() {
        let width = 320;
        let height = 200;
        let rects = [
            BufferDamage {
                x: -1,
                y: 1,
                width: 4,
                height: 2,
            },
            BufferDamage {
                x: 318,
                y: 199,
                width: 7,
                height: 12,
            },
        ];
        let plan = DamagePlan::build(&rects, width, height);
        if cocoa_way_kernels::engine() != "rust" {
            assert_eq!(plan.packed_len(width, height), Some(32));
        }
        let mut data = BufferData {
            offset: 5,
            width,
            height,
            stride: width * 4 + 7,
            ..buffer_data(Format::Argb8888)
        };
        let len = (data.offset + (data.height - 1) * data.stride + data.width * 4) as usize;
        let pool: Vec<u8> = (0..len).map(|n| n.wrapping_mul(157) as u8).collect();
        let mut out = Vec::new();
        for format in [
            Format::Argb8888,
            Format::Xrgb8888,
            Format::Abgr8888,
            Format::Xbgr8888,
            Format::Rgba8888,
            Format::Rgbx8888,
            Format::Bgra8888,
            Format::Bgrx8888,
        ] {
            data.format = format;
            let layout =
                unsafe { snapshot_regions(pool.as_ptr(), pool.len(), data, &plan, &mut out) }
                    .unwrap();
            let (_, alpha) = prepare_snapshot_pixels(&mut out, layout, format).unwrap();
            let snapshot = PixelSnapshot {
                data,
                plan,
                full_stride: None,
                pixels: &out,
                alpha,
            };
            for (r, bytes, pitch) in snapshot.regions() {
                assert_eq!(pitch, r.width as usize * 4);
                for row in 0..r.height {
                    let at = (data.offset + (r.y + row) * data.stride + r.x * 4) as usize;
                    let mut expected = pool[at..at + pitch].to_vec();
                    if !matches!(format, Format::Argb8888 | Format::Xrgb8888) {
                        for p in expected.chunks_exact_mut(4) {
                            let value = pixel_to_bgra(format, p).unwrap();
                            p.copy_from_slice(&value);
                        }
                    }
                    assert_eq!(&bytes[row as usize * pitch..][..pitch], expected);
                }
            }
        }
        let first = DamagePlan::build(&rects[..1], width, height);
        // Even the first small patch cannot be read from a truncated buffer.
        assert!(
            unsafe { snapshot_regions(pool.as_ptr(), len - 1, data, &first, &mut out) }.is_none()
        );
    }

    #[test]
    fn packed_color_vector_body_and_tail_match_scalar() {
        let mut data = buffer_data(Format::Abgr8888);
        data.width = 259;
        data.stride = data.width * 4;
        let source: Vec<u8> = (0..data.stride).map(|i| (i * 97 + i / 4) as u8).collect();
        for format in [
            Format::Abgr8888,
            Format::Xbgr8888,
            Format::Rgba8888,
            Format::Rgbx8888,
            Format::Bgra8888,
            Format::Bgrx8888,
        ] {
            data.format = format;
            let result = snapshot_fixture(data, &source).unwrap();
            let expected: Vec<_> = source
                .chunks_exact(4)
                .flat_map(|pixel| pixel_to_bgra(format, pixel).unwrap())
                .collect();
            assert_eq!(result, expected, "{format:?}");
        }
    }

    #[test]
    fn malformed_metadata_is_rejected_before_copying() {
        let data = buffer_data(Format::Argb8888);
        let invalid = [
            BufferData { offset: -1, ..data },
            BufferData { width: -1, ..data },
            BufferData { width: 0, ..data },
            BufferData { height: -1, ..data },
            BufferData { height: 0, ..data },
            BufferData { stride: -1, ..data },
            BufferData { stride: 0, ..data },
            BufferData { stride: 3, ..data },
            BufferData { width: 2, ..data },
            BufferData { offset: 1, ..data },
            BufferData { height: 2, ..data },
            BufferData {
                height: i32::MAX,
                ..data
            },
            BufferData {
                width: i32::MAX,
                stride: i32::MAX,
                ..data
            },
            BufferData {
                format: Format::Rgb565,
                ..data
            },
        ];
        let mut pixels = vec![42];
        for data in invalid {
            assert!(validate_pool_metadata([1, 2, 3, 4].as_ptr(), 4, data).is_none());
            assert!(snapshot_into(&[1, 2, 3, 4], data, &mut pixels).is_none());
            assert_eq!(pixels, [42]);
        }
        assert!(snapshot_into(&[1, 2, 3], data, &mut pixels).is_none());
        // SAFETY: A null source is rejected without dereferencing it.
        assert!(unsafe { snapshot_pool_pixels(std::ptr::null(), 4, data, &mut pixels) }.is_none());
        assert_eq!(pixels, [42]);
    }

    #[test]
    fn metadata_validation_never_reads_pixels_and_checks_the_full_range() {
        // Deliberately inaccessible: validation must use only the pointer's nullness.
        let ptr = std::ptr::dangling::<u8>();
        let data = BufferData {
            offset: 7,
            width: 2,
            height: 3,
            stride: 12,
            format: Format::Argb8888,
        };
        for format in [
            Format::Argb8888,
            Format::Xrgb8888,
            Format::Abgr8888,
            Format::Xbgr8888,
            Format::Rgba8888,
            Format::Rgbx8888,
            Format::Bgra8888,
            Format::Bgrx8888,
        ] {
            let data = BufferData { format, ..data };
            assert!(validate_pool_metadata(ptr, 39, data).is_some());
            assert!(validate_pool_metadata(ptr, 38, data).is_none());
        }
        assert!(validate_pool_metadata(std::ptr::null(), 39, data).is_none());
        assert!(
            validate_pool_metadata(
                ptr,
                usize::MAX,
                BufferData {
                    width: 1,
                    height: 2,
                    stride: MAX_SNAPSHOT_BYTES as i32,
                    ..data
                }
            )
            .is_none()
        );
    }

    #[test]
    fn layout_rejects_overflow_pointer_limits_and_over_budget_ranges() {
        let max = usize::MAX;
        assert!(PixelLayout::new(max, 0, max / 4 + 1, 1, max).is_none());
        assert!(PixelLayout::new(max, 0, 1, max, 8).is_none());
        assert!(PixelLayout::new(max, 0, 1, 2, max - 1).is_none());
        assert!(PixelLayout::new(max, max - 3, 1, 1, 4).is_none());
        assert!(PixelLayout::new(max, isize::MAX as usize, 1, 1, 4).is_none());
        assert!(PixelLayout::new(MAX_SNAPSHOT_BYTES, 0, 1, MAX_SNAPSHOT_BYTES / 4, 4).is_some());
        assert!(PixelLayout::new(max, 0, 1, MAX_SNAPSHOT_BYTES / 4 + 1, 4).is_none());
    }

    #[test]
    fn snapshot_preparation_rejects_incomplete_host_storage() {
        let layout = PixelLayout::new(4, 0, 1, 1, 4).unwrap();
        assert!(prepare_snapshot_pixels(&mut vec![0; 3], layout, Format::Argb8888).is_none());
        assert!(prepare_snapshot_pixels(&mut vec![0; 4], layout, Format::Rgb565).is_none());
    }

    #[test]
    fn scratch_reuse_does_not_alias_nested_callbacks() {
        PIXEL_SCRATCH.with(|slot| *slot.borrow_mut() = Vec::new());
        let mut outer = PixelScratch::take();
        let data = BufferData {
            width: 2,
            stride: 8,
            ..buffer_data(Format::Argb8888)
        };
        let source = [1, 2, 3, 4, 5, 6, 7, 8];
        snapshot_into(&source, data, &mut outer.pixels).unwrap();
        let allocation = outer.pixels.as_ptr();

        let read = |pixels: &[u8]| {
            let mut inner = PixelScratch::take();
            snapshot_into(&[9; 4], buffer_data(Format::Argb8888), &mut inner.pixels).unwrap();
            assert_ne!(pixels.as_ptr(), inner.pixels.as_ptr());
            assert_eq!(pixels, source);
        };
        read(&outer.pixels);
        drop(outer);

        let mut reused = PixelScratch::take();
        assert!(reused.pixels.is_empty());
        snapshot_into(&[8; 4], buffer_data(Format::Argb8888), &mut reused.pixels).unwrap();
        assert_eq!(reused.pixels.as_ptr(), allocation);
        assert_eq!(reused.pixels, [8; 4]);
    }

    #[test]
    fn scratch_is_released_on_callback_unwind() {
        PIXEL_SCRATCH.with(|slot| *slot.borrow_mut() = Vec::new());
        let result = std::panic::catch_unwind(|| {
            let mut scratch = PixelScratch::take();
            snapshot_into(&[1; 4], buffer_data(Format::Argb8888), &mut scratch.pixels).unwrap();
            panic!("callback failed");
        });
        assert!(result.is_err());
        let scratch = PixelScratch::take();
        assert!(scratch.pixels.is_empty());
        assert!(scratch.pixels.capacity() >= 4);
    }
}

// FVPROV1 35891 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiZmM5MWU0Y2NiZmU2MDg1NzYwNTg4YWYyMWFiYTY3YzllZmE1MGEzZTNhODE2NTI3Y2JhNWFiNDBkNGU3NzgyOSIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL3JlbmRlci5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjY0NTllMWExNjQwYWU2ZmFkZmI4ZDVhMTc3M2NlMWJkYjU1OGRlNmVkMWNmMWJkNDk4ZmIzYjQyMmFkN2M2NTBlYjI4Yjc3MDAwNzVkYTU5MTQzZGY2ZDMzMzQyMzA0YWE2Y2E5NjJjNzJkYmRmZDM1MTA5NjUxMTU3NzFjMjAxIn1dfV0= FVPROV1-END
