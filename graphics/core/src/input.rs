//! Host-side independent pointer state and a bounded, ordered input lane.
use crate::{Error, Key, Result, Size};
use alloc::collections::VecDeque;

/// A host window observation, never a command to change the host desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowMode {
    #[default]
    Windowed,
    Maximized,
    Fullscreen,
}

/// Extension of the ordered input lane, only with WINDOW_ACTIONS. A close is a
/// request to the toolkit, never permission to signal a guest process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Close,
    Resize(Size),
    Configure(Size, WindowMode),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRequest {
    pub target: Key,
    pub serial: u64,
    pub action: WindowAction,
}

impl WindowRequest {
    pub const KIND: u8 = 5;
    /// Returns the input serial without acknowledging delivery or replaying it.
    pub const REJECTED: u8 = 6;

    pub fn encode(self) -> Result<[u8; 32]> {
        Key::new(self.target.id, self.target.generation)?;
        if self.serial == 0 {
            return Err(Error::Stale);
        }
        let mut out = [0; 32];
        out[..8].copy_from_slice(&self.serial.to_le_bytes());
        out[8..16].copy_from_slice(&self.target.id.to_le_bytes());
        out[16..20].copy_from_slice(&self.target.generation.to_le_bytes());
        let (kind, size) = match self.action {
            WindowAction::Close => return Ok(out),
            WindowAction::Resize(size) => (1, size),
            WindowAction::Configure(size, WindowMode::Windowed) => (2, size),
            WindowAction::Configure(size, WindowMode::Maximized) => (3, size),
            WindowAction::Configure(size, WindowMode::Fullscreen) => (4, size),
        };
        if !size.valid() {
            return Err(Error::Invalid);
        }
        out[20] = kind;
        out[24..28].copy_from_slice(&size.w.to_le_bytes());
        out[28..].copy_from_slice(&size.h.to_le_bytes());
        Ok(out)
    }

    pub fn decode(data: &[u8; 32]) -> Result<Self> {
        let read = |pos| u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
        let serial = u64::from_le_bytes(data[..8].try_into().unwrap());
        if serial == 0 {
            return Err(Error::Stale);
        }
        let target = Key::new(
            u64::from_le_bytes(data[8..16].try_into().unwrap()),
            read(16),
        )?;
        let size = Size {
            w: read(24),
            h: read(28),
        };
        let action = match read(20) {
            0 if size.w == 0 && size.h == 0 => WindowAction::Close,
            1 if size.valid() => WindowAction::Resize(size),
            2 if size.valid() => WindowAction::Configure(size, WindowMode::Windowed),
            3 if size.valid() => WindowAction::Configure(size, WindowMode::Maximized),
            4 if size.valid() => WindowAction::Configure(size, WindowMode::Fullscreen),
            _ => return Err(Error::Invalid),
        };
        Ok(Self {
            target,
            serial,
            action,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Absolute { x: i32, y: i32 },
    Relative { dx: i32, dy: i32 },
    Button { code: u16, down: bool },
    Key { code: u16, down: bool, repeat: bool },
    Scroll { dx: i32, dy: i32 },
    Focus(bool),
    Lock(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub target: Key,
    pub serial: u64,
    pub event: Event,
}

/// Two signed 24.8 vectors for one locked relative-pointer event. The first
/// uses surface space, the second preserves the platform motion units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelativePair {
    pub delta: [i32; 2],
    pub unaccelerated: [i32; 2],
}

impl RelativePair {
    pub const KIND: u8 = 7;
    pub const LEN: usize = 40;

    pub fn checked_add(self, next: Self) -> Option<Self> {
        fn sum(a: [i32; 2], b: [i32; 2]) -> Option<[i32; 2]> {
            Some([a[0].checked_add(b[0])?, a[1].checked_add(b[1])?])
        }
        Some(Self {
            delta: sum(self.delta, next.delta)?,
            unaccelerated: sum(self.unaccelerated, next.unaccelerated)?,
        })
    }

    pub fn encode(self, target: Key, serial: u64) -> [u8; Self::LEN] {
        let [dx, dy] = self.delta;
        let sample = Sample {
            target,
            serial,
            event: Event::Relative { dx, dy },
        };
        let mut data = [0; Self::LEN];
        data[..32].copy_from_slice(&sample.encode());
        data[32..36].copy_from_slice(&self.unaccelerated[0].to_le_bytes());
        data[36..].copy_from_slice(&self.unaccelerated[1].to_le_bytes());
        data
    }

    pub fn decode(data: &[u8; Self::LEN]) -> Result<(Sample, [i32; 2])> {
        let sample = Sample::decode(data.first_chunk().unwrap())?;
        if !matches!(sample.event, Event::Relative { .. }) {
            return Err(Error::Invalid);
        }
        Ok((
            sample,
            [
                i32::from_le_bytes(data[32..36].try_into().unwrap()),
                i32::from_le_bytes(data[36..].try_into().unwrap()),
            ],
        ))
    }
}

impl Sample {
    /// Fixed LE sample. Relative motion and scrolling use signed 24.8 units.
    pub fn encode(self) -> [u8; 32] {
        use Event::*;
        let (kind, x, y) = match self.event {
            Absolute { x, y } => (0u32, x, y),
            Relative { dx, dy } => (1, dx, dy),
            Button { code, down } => (2, i32::from(code), i32::from(down)),
            Key { code, down, repeat } => (
                3,
                i32::from(code),
                i32::from(down) | (i32::from(repeat) << 1),
            ),
            Scroll { dx, dy } => (4, dx, dy),
            Focus(value) => (5, i32::from(value), 0),
            Lock(value) => (6, i32::from(value), 0),
        };
        let mut data = [0; 32];
        data[..8].copy_from_slice(&self.serial.to_le_bytes());
        data[8..16].copy_from_slice(&self.target.id.to_le_bytes());
        data[16..20].copy_from_slice(&self.target.generation.to_le_bytes());
        data[20..24].copy_from_slice(&kind.to_le_bytes());
        data[24..28].copy_from_slice(&x.to_le_bytes());
        data[28..].copy_from_slice(&y.to_le_bytes());
        data
    }

    pub fn decode(data: &[u8; 32]) -> Result<Self> {
        let serial = u64::from_le_bytes(data[..8].try_into().unwrap());
        if serial == 0 {
            return Err(Error::Stale);
        }
        let target = Key::new(
            u64::from_le_bytes(data[8..16].try_into().unwrap()),
            u32::from_le_bytes(data[16..20].try_into().unwrap()),
        )?;
        let kind = u32::from_le_bytes(data[20..24].try_into().unwrap());
        let x = i32::from_le_bytes(data[24..28].try_into().unwrap());
        let y = i32::from_le_bytes(data[28..].try_into().unwrap());
        let code = || u16::try_from(x).map_err(|_| Error::Invalid);
        let event = match kind {
            0 => Event::Absolute { x, y },
            1 => Event::Relative { dx: x, dy: y },
            2 if matches!(y, 0 | 1) => Event::Button {
                code: code()?,
                down: y != 0,
            },
            3 if matches!(y, 0 | 1 | 3) => Event::Key {
                code: code()?,
                down: y != 0,
                repeat: y == 3,
            },
            4 => Event::Scroll { dx: x, dy: y },
            5 if y == 0 && matches!(x, 0 | 1) => Event::Focus(x != 0),
            6 if y == 0 && matches!(x, 0 | 1) => Event::Lock(x != 0),
            _ => return Err(Error::Invalid),
        };
        Ok(Self {
            target,
            serial,
            event,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    Hidden,
    Default,
    Named(u32),
    Image {
        resource: Key,
        size: Size,
        hotspot: (u32, u32),
        scale_120: u32,
    },
}

#[derive(Debug, Default)]
pub struct LocalCursor {
    target: Option<Key>,
    requested: Option<Cursor>,
    position: (i32, i32),
    locked: bool,
}

impl LocalCursor {
    pub fn focus(&mut self, target: Option<Key>) {
        if self.target != target {
            self.target = target;
            self.locked = false;
            self.requested = None;
        }
    }
    pub fn change(&mut self, target: Key, cursor: Cursor) -> Result<()> {
        if self.target != Some(target) {
            return Err(Error::Stale);
        }
        if let Cursor::Image {
            resource,
            size,
            hotspot,
            scale_120,
        } = cursor
        {
            Key::new(resource.id, resource.generation)?;
            if size.w > 512
                || size.h > 512
                || hotspot.0 >= size.w
                || hotspot.1 >= size.h
                || !(1..=1920).contains(&scale_120)
            {
                return Err(Error::Invalid);
            }
        }
        self.requested = Some(cursor);
        Ok(())
    }
    /// Called directly from the host pointer path. No scene, IPC or GPU dependency.
    pub fn motion(&mut self, x: i32, y: i32) {
        if !self.locked {
            self.position = (x, y)
        }
    }
    pub fn lock(&mut self, target: Key, locked: bool) -> Result<()> {
        if self.target != Some(target) {
            return Err(Error::Stale);
        }
        self.locked = locked;
        Ok(())
    }
    pub fn current(&self) -> (Cursor, (i32, i32)) {
        let cursor = if self.locked {
            Cursor::Hidden
        } else {
            self.requested.unwrap_or(Cursor::Default)
        };
        (cursor, self.position)
    }
}

/// Backpressure is explicit: retry the unconsumed edge before reading more input.
/// No folding across focus, lock, button or key transitions.
pub struct InputQueue {
    items: VecDeque<Sample>,
    max: usize,
    last: u64,
    merged: u64,
}

impl InputQueue {
    pub fn new(max: usize) -> Result<Self> {
        if !(2..=4096).contains(&max) {
            return Err(Error::Capacity);
        }
        Ok(Self {
            items: VecDeque::with_capacity(max),
            max,
            last: 0,
            merged: 0,
        })
    }
    pub fn merged(&self) -> u64 {
        self.merged
    }
    pub fn pop(&mut self) -> Option<Sample> {
        self.items.pop_front()
    }
    pub fn push(&mut self, mut sample: Sample) -> Result<()> {
        use Event::*;
        if sample.serial <= self.last {
            return Err(Error::Stale);
        }
        crate::Key::new(sample.target.id, sample.target.generation)?;
        if matches!(
            sample.event,
            Key {
                down: false,
                repeat: true,
                ..
            }
        ) {
            return Err(Error::Invalid);
        }
        if let Some(prev) = self.items.back_mut()
            && prev.target == sample.target
        {
            let combined = match (prev.event, sample.event) {
                (Absolute { .. }, Absolute { .. }) => Some(sample.event),
                (Relative { dx, dy }, Relative { dx: x, dy: y }) => dx
                    .checked_add(x)
                    .zip(dy.checked_add(y))
                    .map(|(dx, dy)| Relative { dx, dy }),
                _ => None,
            };
            if let Some(event) = combined {
                sample.event = event;
                *prev = sample;
                self.last = sample.serial;
                self.merged += 1;
                return Ok(());
            }
        }
        if self.items.len() == self.max {
            return Err(Error::Busy);
        }
        self.last = sample.serial;
        self.items.push_back(sample);
        Ok(())
    }
}
