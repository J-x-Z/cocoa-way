//! One user-initiated exchange at a time on a dedicated, private CWT1 port.
//! Not a paste command. Images require explicit support from both ends.
use crate::Key;
use alloc::{string::String, vec::Vec};

#[cfg(feature = "std")]
mod channel;
#[cfg(feature = "std")]
pub use channel::Channel;

pub const LIMIT: usize = 64 * 1024;
pub const PNG_LIMIT: usize = 4 << 20;
pub const PNG_AXIS: u32 = 4096;
pub const PNG_PIXELS: u32 = 4_194_304;

/// Cheap wire and selection bounds only. Never publish untrusted encoded
/// bytes on the host: its image worker must decode and re-encode the raster.
pub fn valid_png(bytes: &[u8]) -> bool {
    if !(33..=PNG_LIMIT).contains(&bytes.len())
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
    {
        return false;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (1..=PNG_AXIS).contains(&w) && (1..=PNG_AXIS).contains(&h) && w * h <= PNG_PIXELS
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub target: Key,
    /// Serial of the last successful enter, not the latest motion.
    pub entered: u64,
}

// Do not derive Debug: event or error diagnostics must never contain clipboard data.
pub enum Request {
    Offer(String),
    Fetch,
    OfferPng(Vec<u8>),
    FetchPng,
}

pub enum Reply {
    Accepted,
    Text(String),
    Png(Vec<u8>),
    Unavailable,
}

pub fn valid(text: &str) -> bool {
    (1..=LIMIT).contains(&text.len()) && !text.contains('\0')
}
