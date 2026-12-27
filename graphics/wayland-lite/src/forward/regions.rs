//! Damage for equal-sized, tightly packed BGRA snapshots. The replay builds
//! this same module; scan budgets count both operands, not cache traffic.
use cocoa_way_core::{MAX_DAMAGE, Rect};
use std::ops::Range;

// The static Linux musl bcmp used by the guest compares one byte at a
// time. Reduce 128-byte blocks to a single mismatch; safe on unaligned
// rows. Only the short suffix needs the libc comparison.
#[cfg(any(test, target_env = "musl"))]
#[inline]
fn wide_equal(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let (left, a_tail) = a.as_chunks::<128>();
    let (right, b_tail) = b.as_chunks::<128>();
    for (x, y) in left.iter().zip(right) {
        let mut bits = 0u128;
        for (a, b) in x.as_chunks::<16>().0.iter().zip(y.as_chunks::<16>().0) {
            bits |= u128::from_ne_bytes(*a) ^ u128::from_ne_bytes(*b);
        }
        if bits != 0 {
            return false;
        }
    }
    let (left, a_tail) = a_tail.as_chunks::<16>();
    let (right, b_tail) = b_tail.as_chunks::<16>();
    left.iter()
        .zip(right)
        .all(|(a, b)| u128::from_ne_bytes(*a) == u128::from_ne_bytes(*b))
        && a_tail == b_tail
}

#[inline]
fn equal(a: &[u8], b: &[u8]) -> bool {
    #[cfg(target_env = "musl")]
    {
        wide_equal(a, b)
    }
    #[cfg(not(target_env = "musl"))]
    {
        a == b
    }
}

#[cfg(test)]
#[test]
fn wide_equal_matches_slices_including_unaligned_tails() {
    let left: Vec<u8> = (0..2064).map(|x| (x * 7) as u8).collect();
    for n in [
        0, 1, 3, 4, 7, 15, 16, 17, 63, 64, 65, 127, 128, 129, 132, 254, 256, 257, 2044,
    ] {
        for start in [0, 1, 3, 7, 13] {
            let a = &left[start..start + n];
            let mut right = vec![0; n + 2];
            right[2..].copy_from_slice(a);
            assert!(wide_equal(a, &right[2..]));
            assert!(!wide_equal(a, &right[1..]));
            for i in 0..n {
                right[i + 2] ^= 0x80;
                assert!(!wide_equal(a, &right[2..]), "length {n} offset {i}");
                right[i + 2] ^= 0x80;
            }
        }
    }
}

pub(super) fn changed_rows(old: &[u8], new: &[u8], stride: usize) -> Range<usize> {
    debug_assert_eq!(old.len(), new.len());
    let mut changed = old
        .chunks_exact(stride)
        .zip(new.chunks_exact(stride))
        .enumerate()
        .filter_map(|(y, (a, b))| (!equal(a, b)).then_some(y));
    let Some(first) = changed.next() else {
        return 0..0;
    };
    first..changed.next_back().unwrap_or(first) + 1
}

fn changed_pixels<'a>(a: &'a [u8], b: &'a [u8]) -> impl DoubleEndedIterator<Item = usize> + 'a {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
        .filter_map(|(i, (x, y))| (x != y).then_some(i))
}

// The interior of an already dirty span never needs to be compared again.
pub(super) fn changed_columns(old: &[u8], new: &[u8], stride: usize) -> (Range<usize>, usize) {
    let mut start = stride;
    let mut end = 0;
    let mut scanned = 0;
    for (a, b) in old.chunks_exact(stride).zip(new.chunks_exact(stride)) {
        scanned += 2 * (start + stride - end);
        if !equal(&a[..start], &b[..start]) {
            start = changed_pixels(a, b).next().unwrap() * 4;
            scanned += 2 * (start + 4);
        }
        if !equal(&a[end..], &b[end..]) {
            end = (changed_pixels(a, b).next_back().unwrap() + 1) * 4;
            scanned += 2 * (stride - end + 4);
        }
        if start == 0 && end == stride {
            break;
        }
    }
    (start..end, scanned)
}

pub(super) struct Plan {
    bands: [Rect; MAX_DAMAGE],
    len: usize,
}

impl Plan {
    pub(super) fn rects(&self) -> &[Rect] {
        &self.bands[..self.len]
    }
}
const LIMIT: usize = MAX_DAMAGE / 2;
const EMPTY: Rect = Rect {
    x: 0,
    y: 0,
    w: 0,
    h: 0,
};

struct Side {
    bands: [Rect; LIMIT],
    len: usize,
    bucket: usize,
}

impl Side {
    fn append(&mut self, r: Rect, height: usize) {
        if self.len == LIMIT && self.bucket == 1 {
            self.bucket = height.div_ceil(LIMIT);
            self.len = 0;
            for i in 0..LIMIT {
                self.push(self.bands[i]);
            }
        }
        self.push(r);
    }

    // Start with exact runs. Under pressure, group by starting row within
    // this half of the screen. Joining neighbors can cover unchanged gaps,
    // but never overlaps another band or drops a tail.
    fn push(&mut self, r: Rect) {
        if self.len != 0 {
            let p = &mut self.bands[self.len - 1];
            let group = |y: i32| y as usize / self.bucket;
            if (p.x == r.x && p.w == r.w && p.y + p.h as i32 == r.y)
                || (self.bucket > 1 && group(p.y) == group(r.y))
            {
                let right = (p.x + p.w as i32).max(r.x + r.w as i32);
                p.x = p.x.min(r.x);
                p.w = (right - p.x) as u32;
                p.h = (r.y - p.y) as u32 + r.h;
                return;
            }
        }
        self.bands[self.len] = r;
        self.len += 1;
    }
}

// Each side has its own budget across every read of the same image. A
// fragmented top band cannot consume the slots needed by the bottom one.
pub(super) struct Sweep {
    height: usize,
    sides: [Side; 2],
}

impl Sweep {
    pub(super) fn new(height: usize) -> Self {
        Self {
            height,
            sides: std::array::from_fn(|_| Side {
                bands: [EMPTY; LIMIT],
                len: 0,
                bucket: 1,
            }),
        }
    }

    pub(super) fn add(&mut self, old: &[u8], new: &[u8], stride: usize, y: usize) -> usize {
        let mid = stride / 8 * 4;
        let mut scanned = 0;
        for (side, lane) in self.sides.iter_mut().zip([0..mid, mid..stride]) {
            for (i, (a, b)) in old
                .chunks_exact(stride)
                .zip(new.chunks_exact(stride))
                .enumerate()
            {
                let (a, b) = (&a[lane.clone()], &b[lane.clone()]);
                let Some(x) = span(a, b, &mut scanned) else {
                    continue;
                };
                side.append(
                    Rect {
                        x: (lane.start / 4 + x.start) as i32,
                        y: (y + i) as i32,
                        w: x.len() as u32,
                        h: 1,
                    },
                    self.height,
                );
            }
        }
        scanned
    }

    pub(super) fn finish(self, offset: usize) -> (Plan, usize) {
        let mut plan = Plan {
            bands: [EMPTY; MAX_DAMAGE],
            len: 0,
        };
        for side in self.sides {
            plan.bands[plan.len..plan.len + side.len].copy_from_slice(&side.bands[..side.len]);
            plan.len += side.len;
        }
        plan.bands[..plan.len].sort_unstable_by_key(|r| (r.y, r.x));
        let mut bytes = 0;
        let count = plan.len;
        plan.len = 0;
        for i in 0..count {
            let mut r = plan.bands[i];
            r.y += offset as i32;
            bytes += r.w as usize * r.h as usize * 4;
            if plan.len > 0 {
                let p = &mut plan.bands[plan.len - 1];
                if p.y == r.y && p.h == r.h && p.x + p.w as i32 == r.x {
                    p.w += r.w;
                    continue;
                }
            }
            plan.bands[plan.len] = r;
            plan.len += 1;
        }
        (plan, bytes)
    }
}

// Borrow contiguous rows. Otherwise the sender writes into the obsolete
// base, without changing its length (the SHM reader can reuse it).
pub(super) fn pack(
    rects: &[Rect],
    new: &[u8],
    stride: usize,
    mut append: impl FnMut(&[u8]),
) -> Option<Range<usize>> {
    if let [r] = rects
        && r.w as usize * 4 == stride
    {
        let start = r.y as usize * stride;
        return Some(start..start + r.h as usize * stride);
    }
    for r in rects {
        let y = r.y as usize * stride;
        let x = r.x as usize * 4;
        let width = r.w as usize * 4;
        let band = &new[y..y + r.h as usize * stride];
        if width == stride {
            append(band);
        } else {
            for line in band.chunks_exact(stride) {
                append(&line[x..x + width]);
            }
        }
    }
    None
}

// Detect unchanged lanes and find both edges in the same pass. Use the
// guest's wide equality check even for the final partial, unaligned block.
fn span(a: &[u8], b: &[u8], scanned: &mut usize) -> Option<Range<usize>> {
    const BLOCK: usize = 128;
    let mut blocks = a
        .chunks(BLOCK)
        .zip(b.chunks(BLOCK))
        .enumerate()
        .filter(|(_, (u, v))| {
            *scanned += 2 * u.len();
            !equal(u, v)
        });
    let (i, (l, r)) = blocks.next()?;
    let (j, (u, v)) = blocks.next_back().unwrap_or((i, (l, r)));
    let x = changed_pixels(l, r).next().unwrap();
    let last = changed_pixels(u, v).next_back().unwrap();
    *scanned += 2 * ((x + 1) * 4 + u.len() - last * 4);
    Some(i * (BLOCK / 4) + x..j * (BLOCK / 4) + last + 1)
}

#[cfg(test)]
#[test]
fn lane_edges_match_pixels_across_short_and_unaligned_blocks() {
    for width in [0, 1, 2, 15, 16, 17, 31, 32, 33, 47, 63, 64, 65, 257, 477] {
        let old = vec![0x55; width * 4 + 1];
        let mut new = vec![0x55; width * 4 + 3];
        let (a, b) = (&old[1..], &mut new[3..]);
        let mut cost = 0;
        assert_eq!(span(a, b, &mut cost), None);
        assert_eq!(cost, 2 * a.len());
        for x in 0..width {
            for last in [x, (x + 1).min(width - 1), width - 1] {
                b[4 * x] ^= 1;
                b[4 * last + 3] ^= 1;
                assert_eq!(span(a, b, &mut 0), Some(x..last + 1));
                b[4 * x] ^= 1;
                b[4 * last + 3] ^= 1;
            }
        }
    }
}

pub(super) fn scan(old: &[u8], new: &[u8], stride: usize) -> (Plan, usize) {
    let full = Rect {
        x: 0,
        y: 0,
        w: (stride / 4) as u32,
        h: (new.len() / stride) as u32,
    };
    let mut plan = Plan {
        bands: [full; MAX_DAMAGE],
        len: 1,
    };
    if !super::REUSABLE.contains(&new.len()) {
        return (plan, 0);
    }
    // A dense video frame needs no row scan. Stagger columns independently
    // of height so two noisy edges cannot satisfy every probe.
    let mut scanned = 0;
    if (0..8).all(|i| {
        let y = (full.h as usize - 1) * i / 7;
        let x = (full.w as usize - 1) * (i * 3 % 8) / 7 * 4;
        let p = y * stride + x;
        let q = (y + 1) * stride - x - 4;
        scanned += 2 * 8;
        (old[p..p + 4] != new[p..p + 4]) & (old[q..q + 4] != new[q..q + 4])
    }) {
        return (plan, scanned);
    }
    let rows = changed_rows(old, new, stride);
    scanned += 2 * (new.len() - rows.len().saturating_sub(2) * stride);
    if rows.is_empty() {
        plan.len = 0;
        return (plan, scanned);
    }
    if rows.len() < full.h as usize && rows.len() <= 32 && rows.len() * stride <= 512 << 10 {
        let range = rows.start * stride..rows.end * stride;
        let (x, cost) = changed_columns(&old[range.clone()], &new[range], stride);
        plan.bands[0] = Rect {
            x: (x.start / 4) as i32,
            y: rows.start as i32,
            w: (x.len() / 4) as u32,
            h: rows.len() as u32,
        };
        return (plan, scanned + cost);
    }

    let mut sweep = Sweep::new(rows.len());
    let range = rows.start * stride..rows.end * stride;
    scanned += sweep.add(&old[range.clone()], &new[range], stride, 0);
    let (mut plan, bytes) = sweep.finish(rows.start);
    if bytes + 16 * plan.len >= new.len() {
        plan.bands[0] = full;
        plan.len = 1;
    }
    (plan, scanned)
}
