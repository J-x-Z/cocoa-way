//! Offline BGRA replay. Each accepted input is the next base. No capture or transport.
//! Scan budget charges both slices in full for equality (even if memcmp short-circuits)
//! and both pixels per scalar probe. It is not measured memory traffic.
#![forbid(unsafe_code)]

#[path = "../../src/forward/regions.rs"]
mod regions;

use std::io::{self, Read};
use std::ops::{Range, RangeInclusive};
use std::time::Instant;

const LIMIT: usize = 64;
const RECT: usize = 16;
const HEADER: usize = 72;
const REUSABLE: RangeInclusive<usize> = (128 << 10)..=(8 << 20);
const BAND: usize = 512 << 10;

const METHODS: [&str; 4] = ["forward", "rows", "blocks", "regions"];
type Sample = [(&'static str, u64); 9];

// Horizontal coordinates are byte offsets, vertical coordinates are rows.
type Rect = (Range<usize>, Range<usize>);

struct Patch {
    rects: Vec<Rect>,
    scratch: Vec<u8>,
    direct: Option<Range<usize>>,
    scanned: usize,
}

fn edge(a: &[u8], b: &[u8], right: bool, scanned: &mut usize) -> usize {
    let mut pixels = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
    if right {
        let end = (pixels.rposition(|(x, y)| x != y).unwrap() + 1) * 4;
        *scanned += 2 * (a.len() - end + 4);
        end
    } else {
        let start = pixels.position(|(x, y)| x != y).unwrap() * 4;
        *scanned += 2 * (start + 4);
        start
    }
}

impl Patch {
    fn new(len: usize) -> Self {
        Self {
            rects: Vec::with_capacity(LIMIT),
            scratch: Vec::with_capacity(len),
            direct: None,
            scanned: 0,
        }
    }

    // Mirror forward.rs: full input, retained mapping, exact-size owned snapshot.
    fn forward(&mut self, old: &[u8], new: &[u8], row: usize) -> Option<()> {
        let mut y = 0..new.len() / row;
        let mut x = 0..row;
        if REUSABLE.contains(&new.len()) {
            let lines = old.chunks_exact(row).zip(new.chunks_exact(row));
            let mut changed = lines.enumerate().filter_map(|(i, (a, b))| {
                self.scanned += 2 * row;
                (a != b).then_some(i)
            });
            let Some(first) = changed.next() else {
                return Some(());
            };
            y = first..changed.next_back().unwrap_or(first) + 1;
            if y.len() < new.len() / row && y.len() * row <= BAND {
                x = row..0;
                for i in y.clone() {
                    let line = i * row..(i + 1) * row;
                    let (a, b) = (&old[line.clone()], &new[line]);
                    self.scanned += 2 * (x.start + row - x.end);
                    if a[..x.start] != b[..x.start] {
                        x.start = edge(a, b, false, &mut self.scanned);
                    }
                    if a[x.end..] != b[x.end..] {
                        x.end = edge(a, b, true, &mut self.scanned);
                    }
                    if x.len() == row {
                        break;
                    }
                }
            }
        }
        self.rects.push((x, y));
        Some(())
    }

    // None signals fragmentation: abandon the partial packet and borrow the full frame.
    fn add(&mut self, y: usize, x: Range<usize>, src: Option<&[u8]>) -> Option<()> {
        if let Some((prev, rows)) = self.rects.last_mut()
            && rows.end == y
            && *prev == x
        {
            rows.end += 1;
        } else if self.rects.len() == LIMIT {
            return None;
        } else {
            self.rects.push((x.clone(), y..y + 1));
        }
        if let Some(line) = src {
            self.scratch.extend_from_slice(&line[x]);
        }
        Some(())
    }

    fn rows(&mut self, old: &[u8], new: &[u8], row: usize) -> Option<()> {
        for (y, (a, b)) in old.chunks_exact(row).zip(new.chunks_exact(row)).enumerate() {
            self.scanned += 2 * row;
            if a != b {
                let left = edge(a, b, false, &mut self.scanned);
                let right = edge(a, b, true, &mut self.scanned);
                self.add(y, left..right, None)?;
            }
        }
        Some(())
    }

    fn blocks(&mut self, old: &[u8], new: &[u8], row: usize) -> Option<()> {
        for (y, (a, b)) in old.chunks_exact(row).zip(new.chunks_exact(row)).enumerate() {
            let (aa, at) = a.as_chunks::<16>();
            let (bb, bt) = b.as_chunks::<16>();
            let words = aa.iter().zip(bb);
            let masks = words.map(|(u, v)| (16, u128::from_le_bytes(*u) ^ u128::from_le_bytes(*v)));
            let pixels = at.as_chunks::<4>().0.iter().zip(bt.as_chunks::<4>().0);
            let tail = pixels.map(|(u, v)| (4, u128::from(u != v)));
            let mut span = 0..0;
            let mut off = 0;
            for (step, mask) in masks.chain(tail) {
                self.scanned += 2 * step;
                if mask != 0 {
                    let left = off + mask.trailing_zeros() as usize / 32 * 4;
                    let right = off + 16 - mask.leading_zeros() as usize / 32 * 4;
                    // Even the widest gap inside one word costs less than a rect.
                    if span.is_empty() || left - span.end > RECT {
                        if !span.is_empty() {
                            self.add(y, span, Some(b))?;
                        }
                        span = left..right;
                    } else {
                        span.end = right;
                    }
                }
                off += step;
            }
            if !span.is_empty() {
                self.add(y, span, Some(b))?;
            }
        }
        Some(())
    }

    fn pack(&mut self, new: &[u8], row: usize) {
        if let [(x, rows)] = &self.rects[..]
            && x.len() == row
        {
            self.direct = Some(rows.start * row..rows.end * row);
            return;
        }
        for (x, rows) in &self.rects {
            for y in rows.clone() {
                self.scratch.extend_from_slice(&new[y * row..][x.clone()]);
            }
        }
    }

    fn measure(&mut self, method: usize, old: &[u8], new: &[u8], row: usize) -> Sample {
        self.rects.clear();
        self.scratch.clear();
        self.direct = None;
        self.scanned = 0;
        let mut regions = None;
        let start = Instant::now();
        let fallback = match method {
            0 => self.forward(old, new, row),
            1 => self.rows(old, new, row),
            2 => self.blocks(old, new, row),
            _ => {
                let (plan, scanned) = regions::scan(old, new, row);
                self.scanned = scanned;
                regions = Some(plan);
                std::hint::black_box(&regions);
                Some(())
            }
        }
        .is_none();
        if fallback {
            self.rects.clear();
            self.rects.push((0..row, 0..new.len() / row));
            self.direct = Some(0..new.len()); // Discarded packing still counts.
        }
        std::hint::black_box(&*self);
        let split = start.elapsed().as_nanos() as u64;
        let total = if method != 2 && !fallback {
            if let Some(plan) = &regions {
                self.direct = regions::pack(plan.rects(), new, row, |line| {
                    self.scratch.extend_from_slice(line);
                });
            } else {
                self.pack(new, row);
            }
            std::hint::black_box(&*self);
            start.elapsed().as_nanos() as u64
        } else {
            split
        };
        if let Some(plan) = &regions {
            // Conversion to the replay verifier's byte ranges is not sender work.
            for r in plan.rects() {
                let (x, y) = (r.x as usize * 4, r.y as usize);
                self.rects
                    .push((x..x + r.w as usize * 4, y..y + r.h as usize));
            }
        }
        let copied = self.scratch.len();
        let payload = self.direct.as_ref().map_or(copied, Range::len);
        let full = payload == new.len();
        let n = if full { 0 } else { self.rects.len() };
        let meta = HEADER + RECT * n;
        [
            ("scan_budget_B", self.scanned as u64),
            ("scratch_copy_B", copied as u64),
            ("payload_B", payload as u64),
            ("metadata_B", meta as u64),
            ("commit_B", (meta + payload) as u64),
            ("cap_fallback", fallback as u64),
            ("total_ns", total),
            ("scan_ns", split),
            ("pack_ns", total - split),
        ]
    }

    fn verify(&self, old: &[u8], new: &[u8], row: usize, applied: &mut [u8]) -> bool {
        applied.copy_from_slice(old);
        let mut data = self.direct.clone().map_or(&self.scratch[..], |r| &new[r]);
        for (x, rows) in &self.rects {
            assert!(!x.is_empty() && !rows.is_empty() && x.end <= row);
            assert!(x.start.is_multiple_of(4) && x.end.is_multiple_of(4));
            for y in rows.clone() {
                let (line, rest) = data.split_at(x.len());
                applied[y * row..][x.clone()].copy_from_slice(line);
                data = rest;
            }
        }
        data.is_empty() && applied == new
    }
}

fn report(method: usize, samples: &[Sample]) {
    print!("REPLAY method={} pairs={}", METHODS[method], samples.len());
    for (i, &(key, _)) in samples[0].iter().enumerate() {
        if method == 2 && key == "scan_ns" {
            print!(" scan_pack=fused");
            break;
        }
        let mut v: Vec<_> = samples.iter().map(|s| s[i].1).collect();
        v.sort_unstable();
        let p = |n: usize| v[(v.len() * n).div_ceil(100) - 1];
        let sum: u64 = v.iter().sum();
        print!(" {key}={sum}/{}/{}/{}", p(50), p(95), p(99));
    }
    println!();
}

// Like shm::snapshot, hand forward a tightly packed frame. Exclude this from timing.
fn read_frame(input: &mut impl Read, buf: &mut [u8], row: usize, stride: usize) -> io::Result<()> {
    input.read_exact(buf)?;
    if row != stride {
        for y in 1..buf.len() / stride {
            buf.copy_within(y * stride..y * stride + row, y * row);
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [w, h, s, path] = args.as_slice() else {
        return Err("usage: diff-replay <width> <height> <stride_bytes> <path>".into());
    };
    let number = |s: &std::ffi::OsString| s.to_str().unwrap_or("").parse::<usize>();
    let (w, h, stride) = (number(w)?, number(h)?, number(s)?);
    let edges = 1..=16384;
    if !edges.contains(&w) || !edges.contains(&h) || stride < w * 4 || stride > (64 << 20) / h {
        return Err("expected 1..16384 edges, stride >= 4*width, <=64 MiB per stored frame".into());
    }
    let (row, len, size) = (w * 4, w * 4 * h, stride * h);
    let mut input = std::fs::File::open(path)?;
    let meta = input.metadata()?;
    let frames = meta.len() / size as u64;
    if !meta.is_file() || !meta.len().is_multiple_of(size as u64) || !(2..=256).contains(&frames) {
        return Err("expected a regular file of 2..256 complete BGRA frames".into());
    }
    let (mut old, mut new) = (vec![0; size], vec![0; size]);
    let mut applied = vec![0; len];
    let mut patch = Patch::new(len);
    let mut samples = [const { Vec::new() }; METHODS.len()];
    read_frame(&mut input, &mut old, row, stride)?;
    for i in 1..frames as usize {
        read_frame(&mut input, &mut new, row, stride)?;
        for j in 0..METHODS.len() {
            let m = (i - 1 + j) % METHODS.len();
            let (a, b) = (&old[..len], &new[..len]);
            samples[m].push(patch.measure(m, a, b, row));
            if !patch.verify(a, b, row, &mut applied) {
                return Err(format!("frame {i}: {} mismatch", METHODS[m]).into());
            }
        }
        std::mem::swap(&mut old, &mut new);
    }
    println!(
        "REPLAY {w}x{h} stride={stride} frames={frames} verified=true stats=sum/p50/p95/p99 scan=both_operands_budget metadata=72+16N"
    );
    for (m, group) in samples.iter().enumerate() {
        report(m, group);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(a: &[u8], b: &[u8], row: usize) -> [[u64; 9]; METHODS.len()] {
        let mut patch = Patch::new(b.len());
        let mut applied = vec![0; b.len()];
        std::array::from_fn(|m| {
            let stats = patch.measure(m, a, b, row);
            assert!(patch.verify(a, b, row, &mut applied));
            assert!(patch.rects.len() <= LIMIT && patch.scratch.len() <= b.len());
            stats.map(|(_, v)| v)
        })
    }

    #[test]
    fn unchanged_thin_and_full() {
        let a = vec![7; 128 << 10];
        let unchanged = check(&a, &a, 512);
        for s in &unchanged[..3] {
            assert_eq!(&s[..4], &[2 * a.len() as u64, 0, 0, 72]);
        }
        assert_eq!(&unchanged[3][..4], &[2 * a.len() as u64 + 16, 0, 0, 72]);
        let mut b = a.clone();
        for y in 7..10 {
            b[y * 512 + 31] ^= 1;
        }
        for s in check(&a, &b, 512) {
            assert_eq!(&s[1..4], &[12, 12, 88]);
        }
        b.fill(0);
        for s in check(&a, &b, 512) {
            assert_eq!(&s[2..4], &[a.len() as u64, 72]);
        }
    }

    #[test]
    fn padded_unaligned_tail_and_gap_budget() {
        let mut raw = [0; 141];
        raw[44] = 1;
        let mut b = [0; 141];
        read_frame(&mut raw.as_slice(), &mut b, 44, 47).unwrap();
        assert!(b[..132].iter().all(|&v| v == 0));
        raw[47] = 2;
        raw[47 + 20] = 3;
        raw[47 + 43] = 4;
        read_frame(&mut raw.as_slice(), &mut b, 44, 47).unwrap();
        assert!((b[44], b[64], b[87]) == (2, 3, 4));
        let [f, r, c, g] = check(&[0; 132], &b[..132], 44);
        assert_eq!(&f[..4], &[0, 0, 132, 72]); // Below REUSABLE.
        assert_eq!(&g[..4], &f[..4]);
        assert_eq!(&r[1..4], &[0, 44, 88]);
        assert_eq!(&c[..4], &[264, 44, 44, 88]);
        b[44 + 20] = 0;
        assert_eq!(&check(&[0; 132], &b[..132], 44)[2][1..4], &[8, 8, 104]);
    }

    #[test]
    fn fragmented_falls_back_without_truncation() {
        let mut b = [0; 129 * 16];
        for p in b.iter_mut().step_by(32) {
            *p = 1;
        }
        let [_, r, c, _] = check(&[0; 129 * 16], &b, 16);
        for s in [r, c] {
            assert_eq!((s[2], s[3], s[5]), (b.len() as u64, 72, 1));
        }
        assert_eq!(c[1], 64 * 4);
    }

    #[test]
    fn forward_limits() {
        let source = include_str!("../../src/forward.rs");
        assert!(source.contains("(128 << 10)..=(8 << 20)"));
        assert!(source.contains("band.len() <= 512 << 10"));
        let a = vec![0; 130 * 4096];
        let mut b = a.clone();
        b[0] = 1;
        b[127 * 4096] = 1;
        assert_eq!(check(&a, &b, 4096)[0][2], 128 * 4);
        b[128 * 4096] = 1;
        assert_eq!(check(&a, &b, 4096)[0][2], 129 * 4096);
    }

    #[test]
    fn regions_borrow_dense_frames_and_trim_separated_tails() {
        let row = 257 * 4;
        let a = vec![0; 513 * row];
        let mut b = vec![1; a.len()];
        let dense = check(&a, &b, row)[3];
        assert_eq!(dense[0], 128);
        assert_eq!(
            &dense[1..6],
            &[0, a.len() as u64, 72, a.len() as u64 + 72, 0]
        );

        b.fill(0);
        for y in [0, 1, 255, 512] {
            b[y * row + 3] = 1;
            b[(y + 1) * row - 1] = 2;
        }
        let sparse = check(&a, &b, row)[3];
        assert_eq!(&sparse[1..4], &[32, 32, 72 + 6 * 16]);
        b.fill(0);
        b[row * 4..row * 510].fill(1);
        let band = check(&a, &b, row)[3];
        assert_eq!(&band[1..4], &[0, (506 * row) as u64, 88]);
    }

    #[test]
    fn regions_coarsen_impossible_counts_without_overlap_or_truncation() {
        let row = 259 * 4;
        let a = vec![0; 1025 * row];
        let mut b = a.clone();
        let mut patch = Patch::new(b.len());
        let mut applied = a.clone();
        for gap in [1, 2, 3, 7, 15, 16, 17] {
            b.fill(0);
            for y in (0..1025).step_by(gap) {
                let x = (y / gap % 7) * 4;
                b[y * row + x] = 1;
                b[(y + 1) * row - 1 - x] = 2;
            }
            let s = patch.measure(3, &a, &b, row).map(|(_, v)| v);
            assert!(patch.verify(&a, &b, row, &mut applied));
            assert!(patch.rects.len() <= LIMIT && s[2] < (a.len() / 8) as u64);
            assert_eq!((s[1], s[5]), (s[2], 0));
            for (i, (x, y)) in patch.rects.iter().enumerate() {
                for (u, v) in &patch.rects[..i] {
                    assert!((v.start, u.start) < (y.start, x.start));
                    assert!(v.end <= y.start || u.end <= x.start || x.end <= u.start);
                }
            }
        }
    }
}
