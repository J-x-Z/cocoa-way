use crate::{Error, MAX_DAMAGE, MAX_EDGE, MAX_REGION, Result};
use alloc::vec::Vec;

#[derive(Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Clone, Copy)]
pub struct Key {
    pub id: u64,
    pub generation: u32,
}

impl Key {
    pub fn new(id: u64, generation: u32) -> Result<Self> {
        if id == 0 || generation == 0 {
            return Err(Error::Invalid);
        }
        Ok(Self { id, generation })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Wayland,
    XWayland,
    Windows,
    Mac,
    Remote,
    Offscreen,
    VirtualDisplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Window,
    Subsurface { synchronized: bool },
    Popup,
    Modal,
    Background,
    Cursor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Visible,
    Background,
    Hidden,
    Occluded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Srgb,
    DisplayP3,
    LinearSrgb,
    Rec2020Pq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Storage {
    HostTexture,
    SharedRegion,
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Xrgb8888,
    Argb8888,
    Rgba16Float,
}

impl Format {
    pub fn bytes(self) -> u32 {
        if self == Self::Rgba16Float { 8 } else { 4 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}
impl Size {
    pub fn valid(self) -> bool {
        (1..=MAX_EDGE).contains(&self.w) && (1..=MAX_EDGE).contains(&self.h)
    }

    pub fn scaled(self, scale_120: u32) -> Result<Self> {
        if !self.valid() || !(1..=1920).contains(&scale_120) {
            return Err(Error::Invalid);
        }
        let size = Self {
            w: (self.w * scale_120).div_ceil(120),
            h: (self.h * scale_120).div_ceil(120),
        };
        if !size.valid() {
            return Err(Error::Invalid);
        }
        Ok(size)
    }

    pub fn rect(self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            w: self.w,
            h: self.h,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn clip(self, extent: Size) -> Option<Self> {
        let x = self.x.max(0);
        let y = self.y.max(0);
        let r = (i64::from(self.x) + i64::from(self.w)).min(i64::from(extent.w));
        let b = (i64::from(self.y) + i64::from(self.h)).min(i64::from(extent.h));
        if r <= i64::from(x) || b <= i64::from(y) {
            return None;
        }
        Some(Self {
            x,
            y,
            w: (r - i64::from(x)) as u32,
            h: (b - i64::from(y)) as u32,
        })
    }

    pub fn contains(self, x: i64, y: i64) -> bool {
        (0..i64::from(self.w)).contains(&x.saturating_sub(i64::from(self.x)))
            && (0..i64::from(self.h)).contains(&y.saturating_sub(i64::from(self.y)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    pub pixels: Size,
    pub stride: u32,
    pub format: Format,
    pub storage: Storage,
}

impl Buffer {
    pub fn byte_len(self) -> Result<usize> {
        if !self.pixels.valid() || self.stride < self.pixels.w * self.format.bytes() {
            return Err(Error::Invalid);
        }
        let size = u64::from(self.stride) * u64::from(self.pixels.h);
        if size > 512 << 20 {
            return Err(Error::Capacity);
        }
        Ok(size as usize)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Damage {
    #[default]
    Full,
    /// Rectangle coordinates are always in physical buffer pixels.
    Pixels(Vec<Rect>),
}

impl Damage {
    pub fn clipped(rects: &[Rect], size: Size) -> Self {
        if rects.len() > MAX_DAMAGE {
            return Self::Full;
        }
        Self::Pixels(rects.iter().filter_map(|r| r.clip(size)).collect())
    }

    pub fn merge(&mut self, newer: &Self) {
        if let (Self::Pixels(a), Self::Pixels(b)) = (&mut *self, newer)
            && a.len() + b.len() <= MAX_DAMAGE
        {
            a.extend_from_slice(b);
            return;
        }
        *self = Self::Full;
    }
}

/// An adapter resolves its own buffer/viewport semantics before staging. Window
/// origin, input and opaque regions are logical, not e.g. coordinates of an HWND.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub display: u64,
    pub origin: (i32, i32),
    pub logical: Size,
    pub pixels: Size,
    pub scale_120: u32,
    pub transform: u8,
    pub color: Color,
    pub visibility: Visibility,
    pub fullscreen: bool,
    pub input: Option<Vec<Rect>>,
    pub opaque: Vec<Rect>,
    pub buffer: Option<Key>,
}

impl State {
    pub fn window(display: u64, logical: Size, scale_120: u32) -> Result<Self> {
        let pixels = logical.scaled(scale_120)?;
        Ok(Self {
            display,
            logical,
            origin: (0, 0),
            scale_120,
            pixels,
            transform: 0,
            color: Color::Srgb,
            visibility: Visibility::Visible,
            fullscreen: false,
            input: None,
            opaque: Vec::new(),
            buffer: None,
        })
    }

    pub fn validate(&self) -> Result<()> {
        // Display IDs here are session-local slots, never platform handles.
        if !(1..=64).contains(&self.display)
            || !self.logical.valid()
            || !self.pixels.valid()
            || !(1..=1920).contains(&self.scale_120)
            || self.transform > 7
        {
            return Err(Error::Invalid);
        }
        if self.input.as_ref().is_some_and(|v| v.len() > MAX_REGION)
            || self.opaque.len() > MAX_REGION
        {
            return Err(Error::Capacity);
        }
        Ok(())
    }

    pub fn accepts(&self, x: i32, y: i32) -> bool {
        let x = i64::from(x) - i64::from(self.origin.0);
        let y = i64::from(y) - i64::from(self.origin.1);
        self.logical.rect().contains(x, y)
            && self
                .input
                .as_ref()
                .is_none_or(|v| v.iter().any(|r| r.contains(x, y)))
    }

    pub fn visible(&self) -> bool {
        self.buffer.is_some()
            && matches!(
                self.visibility,
                Visibility::Visible | Visibility::Background
            )
    }
}
