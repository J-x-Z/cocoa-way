//! Platform-free surface and transport state. Handles are scoped to a negotiated session.
//! Disable default features for `core` + `alloc`; blocking channels require
//! `std`, but frame pacing also works with caller-supplied monotonic durations.
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod cadence;
pub mod clipboard;
pub mod cursor;
pub mod frame_clock;
pub mod input;
mod model;
pub mod pointer_input;
pub mod raster;
mod scene;
pub mod transport;
pub mod wire;
pub use model::*;
pub use scene::*;

/// No timestamps in this crate are converted between the guest and host clocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Stale,
    Busy,
    Capacity,
    Unsupported,
}
pub type Result<T> = core::result::Result<T, Error>;

pub const MAX_DAMAGE: usize = 64;
pub const MAX_LAYERS: usize = 1024;
pub const MAX_REGION: usize = 256;
pub const MAX_BUFFERS: usize = 4096;
pub const MAX_EDGE: u32 = 32_768;
pub const MAX_DEPTH: usize = 64;
pub const MAX_SLOTS: usize = 65_536;
