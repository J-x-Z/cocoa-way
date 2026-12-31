use wayland_server::protocol::wl_output;

/// The transformation the client already applied to the pixels: first
/// mirror horizontally (if set), then rotate counterclockwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transform {
    pub flipped: bool,
    pub quarter_turns: u8,
}

impl From<wl_output::Transform> for Transform {
    fn from(value: wl_output::Transform) -> Self {
        let code = value as u8;
        Self {
            flipped: code >= 4,
            quarter_turns: code % 4,
        }
    }
}

/// Conservative bounding rectangle in raw buffer pixels, clipped to the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

// Half-open edges, widened before adding client-supplied signed coordinates.
#[derive(Clone, Copy)]
struct Rect {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Rect {
    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn clip(self, width: i64, height: i64) -> Option<Self> {
        let r = Self {
            left: self.left.max(0),
            top: self.top.max(0),
            right: self.right.min(width),
            bottom: self.bottom.min(height),
        };
        (r.left < r.right && r.top < r.bottom).then_some(r)
    }

    fn to_buffer(self, w: i64, h: i64, scale: i64, transform: Transform) -> Option<Self> {
        let (sw, sh) = if transform.quarter_turns.is_multiple_of(2) {
            (w, h)
        } else {
            (h, w)
        };
        let r = self.clip(sw / scale, sh / scale)?;
        let (mut l, mut rgt) = (r.left * scale, r.right * scale);
        let (t, b) = (r.top * scale, r.bottom * scale);
        if transform.flipped {
            (l, rgt) = (sw - rgt, sw - l);
        }
        let (left, top, right, bottom) = match transform.quarter_turns {
            0 => (l, t, rgt, b),
            1 => (t, h - rgt, b, h - l),
            2 => (w - rgt, h - b, w - l, h - t),
            _ => (w - b, l, w - t, rgt),
        };
        Some(Self {
            left,
            top,
            right,
            bottom,
        })
    }
}

/// Keep the two coordinate spaces separate until commit. Constant space
/// even if a peer sends arbitrarily many damage requests before committing.
#[derive(Default)]
pub(crate) struct PendingDamage {
    surface: Option<Rect>,
    buffer: Option<Rect>,
}

impl PendingDamage {
    pub fn add(&mut self, buffer: bool, x: i32, y: i32, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        let rect = Rect {
            left: x.into(),
            top: y.into(),
            right: i64::from(x) + i64::from(width),
            bottom: i64::from(y) + i64::from(height),
        };
        let slot = if buffer {
            &mut self.buffer
        } else {
            &mut self.surface
        };
        *slot = Some(slot.map_or(rect, |old| old.union(rect)));
    }

    pub fn resolve(
        &self,
        width: u32,
        height: u32,
        scale: u32,
        transform: Transform,
    ) -> Option<Damage> {
        let (w, h) = (i64::from(width), i64::from(height));
        let surface = self
            .surface
            .and_then(|r| r.to_buffer(w, h, scale.into(), transform));
        let buffer = self.buffer.and_then(|r| r.clip(w, h));
        let r = surface.into_iter().chain(buffer).reduce(Rect::union)?;
        Some(Damage {
            x: r.left as u32,
            y: r.top as u32,
            width: (r.right - r.left) as u32,
            height: (r.bottom - r.top) as u32,
        })
    }
}
