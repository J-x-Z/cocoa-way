//! Initial xdg-shell v1 popup geometry only. The caller supplies any screen
//! bounds in parent-window coordinates; there is no reactive repositioning.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Positioner {
    size: (i32, i32),
    rect: Option<Rect>,
    anchor: (i8, i8),
    gravity: (i8, i8),
    adjustment: u32,
    offset: (i32, i32),
}

// Anchor and gravity share the same wire enum, not a set of edge bits.
fn direction(value: u32) -> Option<(i8, i8)> {
    Some(match value {
        0 => (0, 0),
        1 => (0, -1),
        2 => (0, 1),
        3 => (-1, 0),
        4 => (1, 0),
        5 => (-1, -1),
        6 => (-1, 1),
        7 => (1, -1),
        8 => (1, 1),
        _ => return None,
    })
}

// Each Y flag is the corresponding X flag shifted left by one.
const SLIDE: u32 = 1;
const FLIP: u32 = 4;
const RESIZE: u32 = 16;
const X_FLAGS: u32 = SLIDE | FLIP | RESIZE;

impl Positioner {
    pub fn size(&mut self, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        self.size = (w, h);
        true
    }

    pub fn anchor_rect(&mut self, r: Rect) -> bool {
        // A zero extent is legal to set but incomplete at placement time.
        if r.w < 0 || r.h < 0 {
            return false;
        }
        self.rect = Some(r);
        true
    }

    pub fn anchor(&mut self, value: u32) -> bool {
        let Some(direction) = direction(value) else {
            return false;
        };
        self.anchor = direction;
        true
    }

    pub fn gravity(&mut self, value: u32) -> bool {
        let Some(direction) = direction(value) else {
            return false;
        };
        self.gravity = direction;
        true
    }

    pub fn adjustment(&mut self, bits: u32) -> bool {
        if bits & !(X_FLAGS | (X_FLAGS << 1)) != 0 {
            return false;
        }
        self.adjustment = bits;
        true
    }

    pub fn offset(&mut self, x: i32, y: i32) {
        self.offset = (x, y);
    }

    pub fn place(
        &self,
        parent_width: i32,
        parent_height: i32,
        work_area: Option<Rect>,
    ) -> Option<Rect> {
        let r = self.rect?;
        let (x, w) = place_axis(
            parent_width,
            (r.x, r.w),
            self.size.0,
            (self.anchor.0, self.gravity.0),
            self.offset.0,
            work_area.map(|a| (a.x, a.w)),
            self.adjustment & X_FLAGS,
        )?;
        let (y, h) = place_axis(
            parent_height,
            (r.y, r.h),
            self.size.1,
            (self.anchor.1, self.gravity.1),
            self.offset.1,
            work_area.map(|a| (a.y, a.h)),
            (self.adjustment >> 1) & X_FLAGS,
        )?;
        Some(Rect { x, y, w, h })
    }
}

fn place_axis(
    parent: i32,
    (start, span): (i32, i32),
    size: i32,
    (anchor, gravity): (i8, i8),
    offset: i32,
    bounds: Option<(i32, i32)>,
    flags: u32,
) -> Option<(i32, i32)> {
    if size <= 0 || span <= 0 || start < 0 || start.checked_add(span)? > parent {
        return None;
    }

    // Round the two centers independently. Keep edge sums wide even for
    // off-screen candidates that a later adjustment can bring back.
    let edge = |length: i64, side: i8| match side {
        -1 => 0,
        0 => length / 2,
        _ => length,
    };
    let natural = |a, g: i8| {
        i64::from(start) + edge(i64::from(span), a) + i64::from(offset) - edge(i64::from(size), -g)
    };
    let mut pos = natural(anchor, gravity);
    let mut len = i64::from(size);
    if let Some((origin, extent)) = bounds {
        if extent <= 0 {
            return None;
        }
        let lo = i64::from(origin);
        let hi = lo + i64::from(extent);
        let fits = |p| lo <= p && p + len <= hi;
        if flags & FLIP != 0 && !fits(pos) {
            let flipped = natural(-anchor, -gravity);
            if fits(flipped) {
                pos = flipped;
            }
        }
        if flags & SLIDE != 0 && !fits(pos) {
            // For oversized popups stop as soon as both bounds are covered.
            let far = hi - len;
            pos = pos.clamp(lo.min(far), lo.max(far));
        }
        if flags & RESIZE != 0 && !fits(pos) {
            let end = (pos + len).min(hi);
            pos = pos.max(lo);
            len = end - pos;
            if len <= 0 {
                return None;
            }
        }
    }

    // The popup may extend beyond the parent, but must touch or overlap it.
    if pos > i64::from(parent) || pos + len < 0 {
        return None;
    }
    Some((pos.try_into().ok()?, len.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    fn popup() -> Positioner {
        let mut p = Positioner::default();
        assert!(p.size(7, 5));
        assert!(p.anchor_rect(rect(20, 30, 11, 9)));
        p
    }

    #[test]
    fn incomplete_or_outside_parent() {
        let mut p = Positioner::default();
        assert!(p.anchor_rect(rect(0, 0, 1, 1)));
        assert_eq!(p.place(10, 10, None), None);
        assert!(p.size(1, 1));
        assert_eq!(Positioner { rect: None, ..p }.place(10, 10, None), None);
        for r in [
            rect(0, 0, 0, 1),
            rect(0, 0, 1, 0),
            rect(-1, 0, 2, 1),
            rect(0, -1, 1, 2),
            rect(9, 0, 2, 1),
            rect(0, 9, 1, 2),
            rect(i32::MAX, 0, 1, 1),
        ] {
            assert!(p.anchor_rect(r));
            assert_eq!(p.place(10, 10, None), None);
        }
        assert!(p.anchor_rect(rect(9, 9, 1, 1)));
        assert_eq!(p.place(10, 10, None), Some(rect(9, 9, 1, 1)));
        assert_eq!(p.place(0, 10, None), None);
        assert_eq!(p.place(10, -1, None), None);
    }

    #[test]
    fn rejected_setters_preserve_previous_values() {
        let mut p = popup();
        assert!(p.anchor(5) && p.gravity(5) && p.adjustment(63));
        assert!(!p.size(0, 1) && !p.size(1, -1));
        assert!(!p.anchor_rect(rect(0, 0, -1, 1)));
        assert!(!p.anchor_rect(rect(0, 0, 1, -1)));
        for v in [9, u32::MAX] {
            assert!(!p.anchor(v) && !p.gravity(v));
        }
        assert!(!p.adjustment(64) && !p.adjustment(u32::MAX));
        assert_eq!(
            p.place(50, 50, Some(rect(20, 30, 30, 20))),
            Some(rect(31, 39, 7, 5))
        );
    }

    #[test]
    fn all_directions_and_odd_centers() {
        let mut p = popup();
        assert_eq!(p.place(50, 50, None), Some(rect(22, 32, 7, 5)));
        // Expected anchor point and expected origin for gravity at (25, 34).
        for (value, ax, ay, gx, gy) in [
            (0, 25, 34, 22, 32),
            (1, 25, 30, 22, 29),
            (2, 25, 39, 22, 34),
            (3, 20, 34, 18, 32),
            (4, 31, 34, 25, 32),
            (5, 20, 30, 18, 29),
            (6, 20, 39, 18, 34),
            (7, 31, 30, 25, 29),
            (8, 31, 39, 25, 34),
        ] {
            assert!(p.anchor(value) && p.gravity(8));
            assert_eq!(p.place(50, 50, None), Some(rect(ax, ay, 7, 5)));
            assert!(p.anchor(0) && p.gravity(value));
            assert_eq!(p.place(50, 50, None), Some(rect(gx, gy, 7, 5)));
        }
    }

    #[test]
    fn parent_is_not_a_clip_but_requires_contact() {
        let mut p = popup();
        p.offset(-29, 0);
        assert!(p.adjustment(63));
        let touching = Some(rect(-7, 32, 7, 5));
        assert_eq!(p.place(31, 39, None), touching);
        assert_eq!(p.place(31, 39, Some(rect(-7, -5, 80, 80))), touching);
        p.offset(-30, 0);
        assert_eq!(p.place(31, 39, None), None);
        assert_eq!(
            p.place(31, 39, Some(rect(-5, -5, 80, 80))),
            Some(rect(-5, 32, 7, 5))
        );
    }

    #[test]
    fn flip_before_slide_keeps_offset_and_unconstrained_axis() {
        let mut p = popup();
        assert!(p.anchor(8) && p.gravity(8));
        p.offset(-2, -1);
        let area = Some(rect(-10, 0, 45, 50));
        assert_eq!(p.place(50, 50, area), Some(rect(29, 38, 7, 5)));
        assert!(p.adjustment(63));
        assert_eq!(p.place(50, 50, area), Some(rect(11, 38, 7, 5)));
        assert_eq!(
            p.place(50, 50, Some(rect(0, 0, 36, 42))),
            Some(rect(29, 24, 7, 5))
        );
    }

    #[test]
    fn failed_flip_reverts_then_slides_before_resizing() {
        let mut p = popup();
        assert!(p.anchor(8) && p.gravity(8));
        let area = Some(rect(18, 28, 16, 14));
        assert!(p.adjustment(4 | 8));
        assert_eq!(p.place(50, 50, area), Some(rect(31, 39, 7, 5)));
        assert!(p.adjustment(63));
        assert_eq!(p.place(50, 50, area), Some(rect(27, 37, 7, 5)));
        assert!(p.adjustment(1 | 32));
        assert_eq!(p.place(50, 50, area), Some(rect(27, 39, 7, 3)));
        assert!(p.adjustment(16 | 2));
        assert_eq!(p.place(50, 50, area), Some(rect(31, 37, 3, 5)));
    }

    #[test]
    fn resize_only_trims_overflow_and_never_creates_empty_geometry() {
        let mut p = popup();
        assert!(p.adjustment(16 | 32));
        assert_eq!(
            p.place(50, 50, Some(rect(24, 31, 20, 20))),
            Some(rect(24, 32, 5, 5))
        );
        assert_eq!(p.place(50, 50, Some(rect(29, 20, 10, 20))), None);
        assert_eq!(p.place(50, 50, Some(rect(0, 0, 0, 50))), None);
        assert_eq!(p.place(50, 50, Some(rect(0, 0, 50, -1))), None);
        let tiny = Some(rect(10, 10, 3, 2));
        assert!(p.adjustment(1 | 2));
        assert_eq!(p.place(50, 50, tiny), Some(rect(10, 10, 7, 5)));
        assert!(p.adjustment(63));
        assert_eq!(p.place(50, 50, tiny), tiny);
    }

    #[test]
    fn extreme_coordinates_do_not_wrap() {
        let mut p = popup();
        let max = i32::MAX;
        assert!(p.anchor_rect(rect(max - 1, 0, 1, 1)));
        assert!(p.anchor(7) && p.gravity(7));
        p.offset(max, i32::MIN);
        assert_eq!(p.place(max, max, None), None);
        assert!(p.adjustment(63));
        assert_eq!(
            p.place(max, max, Some(rect(0, 0, max, max))),
            Some(rect(max - 7, 0, 7, 5))
        );
        assert!(p.size(max, max));
        assert_eq!(
            p.place(max, max, Some(rect(-10, -20, 11, 22))),
            Some(rect(-10, -20, 11, 22))
        );
    }
}
