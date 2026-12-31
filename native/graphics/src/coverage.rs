//! The only FFI in the guest layer classifier. No OS services or allocator.

pub const AETHER: bool = cfg!(all(cw_layer_aether, target_endian = "little"));
const ALPHA: usize = if cfg!(target_endian = "little") { 3 } else { 0 };

/// True only for a nonempty complete buffer of opaque native ARGB words.
#[inline]
pub fn opaque(src: &[u8]) -> bool {
    if src.is_empty() || src.len() % 4 != 0 {
        return false;
    }
    #[cfg(all(cw_layer_aether, target_endian = "little"))]
    if src.as_ptr().cast::<u32>().is_aligned()
        && let Ok(len) = u32::try_from(src.len())
    {
        unsafe extern "C" {
            fn cw_bgra_opaque_v1(src: *const u8, len: u32) -> u32;
        }
        // SAFETY: the entire tightly packed private snapshot remains borrowed
        // until the synchronous, read-only reduction returns.
        return unsafe { cw_bgra_opaque_v1(src.as_ptr(), len) == 1 };
    }
    src.chunks_exact(4).all(|pixel| pixel[ALPHA] == 255)
}

/// Canonicalize the unused X channel of a private, native-endian XRGB image.
/// An already opaque image (common with DXGI) needs no dirty cache lines.
pub fn normalize_xrgb(src: &mut [u8]) -> bool {
    if src.is_empty() || !src.len().is_multiple_of(4) {
        return false;
    }
    if opaque(src) {
        return true;
    }
    #[cfg(all(cw_layer_aether, target_endian = "little"))]
    if src.as_ptr().cast::<u32>().is_aligned()
        && let Ok(len) = u32::try_from(src.len())
    {
        unsafe extern "C" {
            fn cw_bgrx_fill_v1(src: *mut u8, len: u32) -> u32;
        }
        // SAFETY: the caller owns the complete aligned slice exclusively.
        // No pointer escapes the synchronous, in-place kernel.
        return unsafe { cw_bgrx_fill_v1(src.as_mut_ptr(), len) == 1 };
    }
    for pixel in src.chunks_exact_mut(4) {
        pixel[ALPHA] = 255;
    }
    true
}
