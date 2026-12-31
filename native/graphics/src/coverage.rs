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
