//! SurfaceCommitV1. Same bytes as the payload of APR1 surface.commit;
//! the pure Rust codec needs neither a compiler SDK nor an aligned struct cast.
use crate::{Damage, Error, Key, MAX_DAMAGE, Rect, Result, Scene, Size, State};

pub const HEADER: usize = 72;
pub const MAX_LEN: usize = HEADER + 16 * MAX_DAMAGE;
pub const FULL: u32 = 1;
pub const DETACH: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Commit {
    pub session: u64,
    pub serial: u64,
    pub surface: Key,
    pub buffer: Option<Key>,
    pub logical: Size,
    pub pixels: Size,
    pub scale_120: u32,
    pub transform: u32,
    pub full: bool,
}

fn word(src: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(src[i..i + 4].try_into().unwrap())
}
fn wide(src: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(src[i..i + 8].try_into().unwrap())
}

fn check_rect(size: Size, r: Rect) -> Result<()> {
    if r.w == 0
        || r.h == 0
        || r.x < 0
        || r.y < 0
        || r.w > size.w
        || r.h > size.h
        || r.x as u32 > size.w - r.w
        || r.y as u32 > size.h - r.h
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub struct Decoded<'a> {
    pub commit: Commit,
    tail: &'a [u8],
}

impl Decoded<'_> {
    pub fn damage(&self) -> impl ExactSizeIterator<Item = Rect> + '_ {
        self.tail.as_chunks::<16>().0.iter().map(|p| Rect {
            x: word(p, 0) as i32,
            y: word(p, 4) as i32,
            w: word(p, 8),
            h: word(p, 12),
        })
    }
}

impl Commit {
    /// This only compares metadata. Callers must have established that no
    /// pixels changed against the admitted predecessor, not a queued frame.
    pub fn reuses_image(self, old: Self) -> bool {
        self.buffer.is_some()
            && !self.full
            && self.serial > old.serial
            && self
                == Self {
                    serial: self.serial,
                    full: false,
                    ..old
                }
    }

    pub fn detach(session: u64, serial: u64, surface: Key) -> Self {
        Self {
            session,
            serial,
            surface,
            buffer: None,
            logical: Size { w: 0, h: 0 },
            pixels: Size { w: 0, h: 0 },
            scale_120: 0,
            transform: 0,
            full: false,
        }
    }

    fn validate(&self, count: usize) -> Result<()> {
        if self.session == 0 || self.serial == 0 || count > MAX_DAMAGE {
            return Err(Error::Invalid);
        }
        Key::new(self.surface.id, self.surface.generation)?;
        if let Some(b) = self.buffer {
            Key::new(b.id, b.generation)?;
            if self.logical.w == 0
                || self.logical.h == 0
                || self.pixels.w == 0
                || self.pixels.h == 0
                || self.scale_120 == 0
                || self.transform > 7
                || (self.full && count > 0)
            {
                return Err(Error::Invalid);
            }
        } else if count != 0 || *self != Self::detach(self.session, self.serial, self.surface) {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    pub fn encode(&self, rects: &[Rect], dst: &mut [u8]) -> Result<usize> {
        self.validate(rects.len())?;
        let n = HEADER + rects.len() * 16;
        if dst.len() < n {
            return Err(Error::Capacity);
        }
        for &r in rects {
            check_rect(self.pixels, r)?
        }
        let b = self.buffer.unwrap_or(Key {
            id: 0,
            generation: 0,
        });
        for (dst, value) in dst[..32].as_chunks_mut::<8>().0.iter_mut().zip([
            self.session,
            self.serial,
            self.surface.id,
            b.id,
        ]) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        let flags = if self.buffer.is_none() {
            DETACH
        } else {
            u32::from(self.full)
        };
        for (dst, value) in dst[32..HEADER].as_chunks_mut::<4>().0.iter_mut().zip([
            self.surface.generation,
            b.generation,
            self.logical.w,
            self.logical.h,
            self.pixels.w,
            self.pixels.h,
            self.scale_120,
            self.transform,
            rects.len() as u32,
            flags,
        ]) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        for (dst, r) in dst[HEADER..n].as_chunks_mut::<16>().0.iter_mut().zip(rects) {
            for (word, value) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip([r.x as u32, r.y as u32, r.w, r.h])
            {
                word.copy_from_slice(&value.to_le_bytes());
            }
        }
        Ok(n)
    }

    /// Validate the entire packet before exposing the borrowed rectangle slice.
    /// Do not confuse wire validity with the receiving device's allocation limits.
    pub fn decode(bytes: &[u8]) -> Result<Decoded<'_>> {
        if !(HEADER..=MAX_LEN).contains(&bytes.len()) {
            return Err(Error::Invalid);
        }
        let count = word(bytes, 64) as usize;
        if count > MAX_DAMAGE || bytes.len() != HEADER + count * 16 {
            return Err(Error::Invalid);
        }
        let flags = word(bytes, 68);
        let id = wide(bytes, 24);
        let generation = word(bytes, 36);
        let buffer = match flags {
            DETACH if id == 0 && generation == 0 => None,
            FULL | 0 => Some(Key::new(id, generation)?),
            _ => return Err(Error::Invalid),
        };
        let commit = Self {
            session: wide(bytes, 0),
            serial: wide(bytes, 8),
            surface: Key::new(wide(bytes, 16), word(bytes, 32))?,
            buffer,
            logical: Size {
                w: word(bytes, 40),
                h: word(bytes, 44),
            },
            pixels: Size {
                w: word(bytes, 48),
                h: word(bytes, 52),
            },
            scale_120: word(bytes, 56),
            transform: word(bytes, 60),
            full: flags == FULL,
        };
        commit.validate(count)?;
        let decoded = Decoded {
            commit,
            tail: &bytes[HEADER..],
        };
        for rect in decoded.damage() {
            check_rect(commit.pixels, rect)?
        }
        Ok(decoded)
    }
}

pub struct Stream {
    session: u64,
    last: u64,
}

impl Stream {
    pub fn new(scene: &Scene) -> Self {
        Self {
            session: scene.session(),
            last: 0,
        }
    }
    pub fn last(&self) -> u64 {
        self.last
    }

    /// Only successful commits advance the stream. Missing resources can be
    /// supplied out of band before retrying; never map a pointer from a packet.
    pub fn apply(&mut self, scene: &mut Scene, bytes: &[u8], display: u64) -> Result<()> {
        let decoded = Commit::decode(bytes)?;
        let c = decoded.commit;
        if c.session != self.session || scene.session() != self.session || c.serial <= self.last {
            return Err(Error::Stale);
        }
        let mut state = match scene.current(c.surface) {
            Some(s) => s.clone(),
            None if c.buffer.is_none() => State::window(display, Size { w: 1, h: 1 }, 120)?,
            None => State::window(display, c.logical, 120)?,
        };
        state.display = display;
        if c.buffer.is_some() {
            state.logical = c.logical;
            state.pixels = c.pixels;
            state.scale_120 = c.scale_120;
            state.transform = c.transform as u8;
        }
        state.buffer = c.buffer;
        let damage = if c.full || c.buffer.is_none() {
            Damage::Full
        } else {
            Damage::Pixels(decoded.damage().collect())
        };
        scene.stage(c.surface, state, damage, None)?;
        scene.commit(&[c.surface])?;
        self.last = c.serial;
        Ok(())
    }
}
