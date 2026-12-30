//! Bounded CPU fallback for a trusted, ordered, private stream. No handle imports.
//! A key names a persistent copy, not the guest's wl_buffer. One receiver per
//! session. A consumer may borrow the copy until it has finished a synchronous
//! upload; a GPU user needs its own lease and must not retain the borrowed bytes.

use crate::{
    Buffer, Error, Format, Frame, Key, Outcome, Result, Role, Scene, Source, Storage,
    wire::{Commit, Decoded, Stream},
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};

#[cfg(feature = "std")]
mod channel;
#[cfg(feature = "app-slot")]
pub mod slot;
#[cfg(feature = "std")]
pub use channel::{Channel, ReceiveStorage};

pub const MAX_IMAGE: usize = 64 << 20;
pub const MAX_POPUPS: usize = 8;
const DISPLAY: u64 = 1;

/// Parent-relative wl_surface logical coordinates, never desktop coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Popup {
    pub parent: Key,
    pub x: i32,
    pub y: i32,
    pub grab: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Created(Key),
    Toplevel(Key),
    Popup(Key, Popup),
    Updated(Commit),
    Destroyed(Key),
}

#[cfg(feature = "std")]
impl Popup {
    fn valid(&self, key: Key) -> bool {
        key != self.parent && self.x.unsigned_abs() <= 32768 && self.y.unsigned_abs() <= 32768
    }
}

// Shared only by consumers that want to select a full snapshot *after*
// obtaining output credit. A lease pins this allocation, not the Receiver.
#[cfg(feature = "frame-lease")]
type Pixels<P> = alloc::sync::Arc<P>;
#[cfg(not(feature = "frame-lease"))]
type Pixels<P> = P;

#[derive(Debug)]
pub struct Image<P = Vec<u8>> {
    pub key: Key,
    pub desc: Buffer,
    pub serial: u64,
    bytes: Pixels<P>,
}

impl<P: core::ops::Deref<Target = [u8]>> Image<P> {
    /// Retain only for actual async readers. A subsequent patch then copies
    /// on write rather than modifying a still in-flight allocation.
    #[cfg(feature = "frame-lease")]
    pub fn backing(&self) -> &alloc::sync::Arc<P> {
        &self.bytes
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Keep an admission ticket, not a second owner of the pixel storage.
    /// The transport can replace this frame or patch its storage in place.
    #[cfg(feature = "frame-lease")]
    pub fn lease(&self) -> ImageLease<P> {
        ImageLease {
            key: self.key,
            desc: self.desc,
            serial: self.serial,
            bytes: alloc::sync::Arc::downgrade(&self.bytes),
        }
    }
}

#[cfg(feature = "frame-lease")]
pub struct ImageLease<P = Vec<u8>> {
    pub key: Key,
    pub desc: Buffer,
    pub serial: u64,
    bytes: alloc::sync::Weak<P>,
}

#[cfg(feature = "frame-lease")]
impl<P> ImageLease<P> {
    /// Call only for the duration of synchronous staging. None means a newer
    /// commit or removal is in transit; wait for that notice, not a timer.
    pub fn acquire(&self) -> Option<Image<P>> {
        Some(Image {
            key: self.key,
            desc: self.desc,
            serial: self.serial,
            bytes: self.bytes.upgrade()?,
        })
    }
}

pub type Receiver = FrameReceiver<Vec<u8>>;

/// One locally selected storage type per channel. The wire format never
/// contains native pointers, device identifiers or allocation requests.
pub struct FrameReceiver<P> {
    scene: Scene,
    stream: Stream,
    images: BTreeMap<Key, Image<P>>,
    toplevels: BTreeSet<Key>,
    popups: BTreeMap<Key, Popup>,
    used: usize,
    budget: usize,
}

/// A validated offer, kept separate from the payload. Dropping before upload
/// (including a short read) leaves the previous state and serial unchanged.
pub struct Offer<'a, P = Vec<u8>> {
    receiver: &'a mut FrameReceiver<P>,
    replaces: bool,
    wire: &'a [u8],
    decoded: Decoded<'a>,
    desc: Option<Buffer>,
    expected: usize,
    next_used: usize,
}

impl<P: core::ops::Deref<Target = [u8]>> FrameReceiver<P> {
    pub fn new(session: u64, budget: usize) -> Result<Self> {
        let scene = Scene::new(session, 1)?;
        Ok(Self {
            stream: Stream::new(&scene),
            scene,
            images: BTreeMap::new(),
            toplevels: BTreeSet::new(),
            popups: BTreeMap::new(),
            used: 0,
            budget,
        })
    }

    pub fn create(&mut self, key: Key, source: Source) -> Result<()> {
        self.scene.create(key, source, Role::Window, None)
    }

    fn retire(&mut self, surface: Key) -> Result<()> {
        if let Some(old) = self.images.remove(&surface) {
            self.scene.retire(old.key)?;
            self.used -= old.bytes.len();
            self.scene.collect_releases();
        }
        Ok(())
    }

    pub fn destroy(&mut self, key: Key) -> Result<()> {
        self.scene.destroy(key)?;
        self.toplevels.remove(&key);
        self.popups.remove(&key);
        self.retire(key)
    }

    pub fn is_toplevel(&self, key: Key) -> bool {
        self.toplevels.contains(&key)
    }

    pub fn popup(&self, key: Key) -> Option<Popup> {
        self.popups.get(&key).copied()
    }

    fn popup_parent_live(&self, mut parent: Key) -> bool {
        for _ in 0..MAX_POPUPS {
            if !self.images.contains_key(&parent) {
                return false;
            }
            if self.is_toplevel(parent) {
                return true;
            }
            let Some(next) = self.popup(parent) else {
                return false;
            };
            parent = next.parent;
        }
        false
    }

    #[cfg(feature = "std")]
    fn place(&mut self, key: Key, popup: Popup) -> Result<()> {
        if !popup.valid(key)
            || !self.scene.contains(key)
            || self.is_toplevel(key)
            || !self.popup_parent_live(popup.parent)
        {
            return Err(Error::Invalid);
        }
        if let Some(previous) = self.popup(key) {
            if previous.parent != popup.parent || previous.grab != popup.grab {
                return Err(Error::Invalid);
            }
        } else if self.images.contains_key(&key) || self.popups.len() >= MAX_POPUPS {
            return Err(Error::Capacity);
        }
        self.popups.insert(key, popup);
        Ok(())
    }

    pub fn resident_bytes(&self) -> usize {
        self.used
    }

    pub fn image(&self, key: Key) -> Option<&Image<P>> {
        self.images.get(&key)
    }

    pub fn hit_test(&self, x: i32, y: i32) -> Option<Key> {
        self.scene.hit_test(DISPLAY, x, y)
    }

    /// Full frames replace a copy; patches are relative to the last accepted
    /// update of that surface, including intervening geometry-only commits.
    pub fn offer<'a>(
        &'a mut self,
        wire: &'a [u8],
        base: u64,
        format: Option<Format>,
    ) -> Result<Offer<'a, P>> {
        let decoded = Commit::decode(wire)?;
        let c = decoded.commit;
        if c.session != self.scene.session()
            || c.serial <= self.stream.last()
            || !self.scene.contains(c.surface)
            || (c.buffer.is_some()
                && self
                    .popup(c.surface)
                    .is_some_and(|p| !self.popup_parent_live(p.parent)))
        {
            return Err(Error::Stale);
        }
        let old = self.images.get(&c.surface);
        let keep = self.used - old.map_or(0, |image| image.bytes.len());
        let (desc, expected, next_used) = match (c.buffer, format) {
            (None, None) if base == 0 => (None, 0, keep),
            (Some(key), Some(format @ (Format::Xrgb8888 | Format::Argb8888))) => {
                if !c.logical.valid() || !c.pixels.valid() || c.scale_120 > 1920 {
                    return Err(Error::Invalid);
                }
                let desc = Buffer {
                    pixels: c.pixels,
                    stride: c.pixels.w * 4,
                    format,
                    storage: Storage::Copy,
                };
                let size = desc.byte_len()?;
                let total = keep.checked_add(size).ok_or(Error::Capacity)?;
                if size > MAX_IMAGE || total > self.budget {
                    return Err(Error::Capacity);
                }
                if old.is_some_and(|im| im.key == key && im.desc != desc) {
                    return Err(Error::Invalid);
                }
                let expected = if c.full {
                    if base != 0 {
                        return Err(Error::Invalid);
                    }
                    size
                } else {
                    if !old.is_some_and(|im| im.key == key && im.serial == base) {
                        return Err(Error::Stale);
                    }
                    decoded.damage().try_fold(0usize, |n, r| {
                        n.checked_add(r.w as usize * r.h as usize * 4)
                            .filter(|&n| n <= size)
                            .ok_or(Error::Capacity)
                    })?
                };
                (Some(desc), expected, total)
            }
            _ => return Err(Error::Invalid),
        };
        // Full-coverage deltas may take ownership as well. Equal byte count
        // alone is not sufficient: patches may overlap or be out of order.
        let replaces = c.full || (desc.is_some() && decoded.damage().eq([c.pixels.rect()]));
        Ok(Offer {
            receiver: self,
            replaces,
            wire,
            decoded,
            desc,
            expected,
            next_used,
        })
    }

    /// Finish means the host copied/consumed the bytes, not scanout.
    pub fn copy_frame<T>(
        &mut self,
        copy: impl FnOnce(&Frame, &Self) -> Result<T>,
    ) -> Result<Option<T>> {
        let Some(frame) = self.scene.begin(DISPLAY)? else {
            return Ok(None);
        };
        let result = copy(&frame, self);
        let outcome = if result.is_ok() {
            Outcome::Copied
        } else {
            Outcome::Discarded
        };
        self.scene.finish(frame.ticket, outcome)?;
        result.map(Some)
    }
}

impl Offer<'_> {
    /// Packed rows in damage order. Never retain an oversized allocation.
    pub fn accept(self, bytes: Vec<u8>) -> Result<()> {
        if bytes.len() != self.expected {
            return Err(Error::Invalid);
        }
        let bytes = if self.replaces {
            bytes.into_boxed_slice().into_vec()
        } else {
            bytes
        };
        self.accept_pixels(bytes, None)
    }
}

impl<P: core::ops::DerefMut<Target = [u8]> + Clone> Offer<'_, P> {
    pub fn payload_len(&self) -> usize {
        self.expected
    }

    fn accept_pixels(self, bytes: P, spare: Option<P>) -> Result<()> {
        if bytes.len() != self.expected {
            return Err(Error::Invalid);
        }
        let c = self.decoded.commit;
        let rx = self.receiver;
        let previous = rx.image(c.surface).map(|im| im.key);
        if let Some(key) = c.buffer
            && previous != Some(key)
        {
            rx.scene.register(key, self.desc.ok_or(Error::Invalid)?)?;
        }
        // Every wire/scene precondition was checked above. No mutation of
        // pixels happens until the commit is admitted.
        rx.stream.apply(&mut rx.scene, self.wire, DISPLAY)?;
        if previous != c.buffer {
            rx.retire(c.surface)?;
        }
        if let (Some(key), Some(desc)) = (c.buffer, self.desc) {
            if self.replaces {
                rx.images.insert(
                    c.surface,
                    Image {
                        key,
                        desc,
                        serial: c.serial,
                        bytes: bytes.into(),
                    },
                );
            } else {
                let image = rx.images.get_mut(&c.surface).ok_or(Error::Stale)?;
                let mut payload = &bytes[..];
                if let Some(base) = spare {
                    image.bytes = base.into();
                }
                // Dissociate waiting weak tickets without copying the Vec's
                // backing store. Only an active staging read requires COW.
                #[cfg(feature = "frame-lease")]
                let pixels = if payload.is_empty() {
                    &mut [][..]
                } else {
                    &mut alloc::sync::Arc::make_mut(&mut image.bytes)[..]
                };
                #[cfg(not(feature = "frame-lease"))]
                let pixels = &mut image.bytes[..];
                for r in self.decoded.damage() {
                    let stride = desc.stride as usize;
                    let mut start = r.y as usize * stride + r.x as usize * 4;
                    let row = r.w as usize * 4;
                    let (copies, count) = if row == stride {
                        (1, row * r.h as usize)
                    } else {
                        (r.h, row)
                    };
                    for _ in 0..copies {
                        pixels[start..start + count].copy_from_slice(&payload[..count]);
                        payload = &payload[count..];
                        start += stride;
                    }
                }
                image.serial = c.serial;
            }
        }
        rx.used = self.next_used;
        Ok(())
    }
}
