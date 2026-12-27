//! Coast marker v1: 8 x 4 binary cells, each 6 x 6 physical pixels.
//! Inspect only a bounded top-left patch of the already received CPU image.
use cocoa_way_core::{Buffer, Format};
use std::fmt::Write;

const COUNT: usize = 301;
const MAX_LEFT: u32 = 64;
const MAX_TOP: u32 = 96;

fn decode(desc: Buffer, bytes: &[u8]) -> Option<u16> {
    let dx = desc.pixels.w.checked_sub(960)?.min(MAX_LEFT) as usize;
    let dy = desc.pixels.h.checked_sub(540)?.min(MAX_TOP) as usize;
    if !matches!(desc.format, Format::Xrgb8888 | Format::Argb8888)
        || desc.byte_len().ok()? != bytes.len()
    {
        return None;
    }
    let stride = desc.stride as usize;
    let luma = |x: usize, y: usize| -> Option<i16> {
        let i = y * stride + x * 4;
        if desc.format == Format::Argb8888 && bytes[i + 3] != 255 {
            return None;
        }
        let b = u16::from(bytes[i]);
        let g = u16::from(bytes[i + 1]);
        let r = u16::from(bytes[i + 2]);
        Some(((29 * b + 150 * g + 77 * r) >> 8) as i16)
    };
    let bit = |x, y| -> Option<u16> {
        // Same contrast threshold as coast-paced/check.c, including 16/235.
        match luma(x, y)? - luma(x, y + 12)? {
            128.. => Some(1),
            ..=-128 => Some(0),
            _ => None,
        }
    };
    let candidate = |x: usize, y: usize| -> Option<u16> {
        // Row 1 has a fixed white/black edge at column 3 (bits 10/11).
        if luma(x + 17, y + 9)? < 128 || luma(x + 18, y + 9)? >= 128 {
            return None;
        }
        let mut code = 0u16;
        for i in 0..16 {
            code |= bit(x + 6 * (i % 8) + 3, y + 6 * (i / 8) + 3)? << i;
        }
        let n = code & 0x1ff;
        if code & 0xfc00 != 0xb400
            || usize::from(n) >= COUNT
            || (code & 0x3ff).count_ones() % 2 != 0
        {
            return None;
        }
        // Validate all cell interiors, boundaries and both complemented rows.
        // Center samples alone could accept a shifted or scaled version.
        for row in 0..12 {
            let pattern = code >> (8 * (row / 6));
            for col in 0..48 {
                if bit(x + col, y + row)? != (pattern >> (col / 6)) & 1 {
                    return None;
                }
            }
        }
        Some(n)
    };
    let mut found = None;
    for y in 8..=8 + dy {
        for x in 8..=8 + dx {
            if let Some(n) = candidate(x, y) {
                if found.is_some_and(|old| old != n) {
                    return None;
                }
                found = Some(n);
            }
        }
    }
    found
}

pub(super) struct Track {
    origin: Option<f64>,
    matched: u64,
    shown: [Option<(f64, f64)>; COUNT],
}

impl Default for Track {
    fn default() -> Self {
        Self {
            origin: None,
            matched: 0,
            shown: [None; COUNT],
        }
    }
}

impl Track {
    pub(super) fn receive(&mut self, desc: Buffer, bytes: &[u8], rx: f64) -> Option<u16> {
        let n = decode(desc, bytes)?;
        self.origin.get_or_insert(rx);
        self.matched += 1;
        Some(n)
    }

    pub(super) fn presented(&mut self, n: u16, rx: f64, time: f64) {
        // The receipt collector already checked the source serial and clock order.
        let slot = &mut self.shown[usize::from(n)];
        if slot.is_none_or(|prev| (time, rx) < prev) {
            *slot = Some((time, rx));
        }
    }

    pub(super) fn json(&self) -> String {
        let mut shown = String::new();
        if let Some(origin) = self.origin {
            let us = |t: f64| ((t - origin) * 1_000_000.).round() as u64;
            let mut rows = self
                .shown
                .iter()
                .enumerate()
                .filter_map(|(n, entry)| entry.map(|(time, rx)| (us(time), n, us(rx))))
                .collect::<Vec<_>>();
            rows.sort_unstable();
            for (time, n, rx) in rows {
                if !shown.is_empty() {
                    shown.push(',');
                }
                write!(shown, "{n}:{rx}:{time}").unwrap();
            }
        }
        format!(
            r#"{{"event":"g2_app_marker","marker_v":1,"matched":{},"shown":"{}"}}"#,
            self.matched, shown
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Frame, Stats};
    use super::*;
    use cocoa_way_core::{Size, Storage};

    fn surface(w: u32, h: u32) -> (Buffer, Vec<u8>) {
        let desc = Buffer {
            pixels: Size { w, h },
            stride: w * 4 + 28,
            format: Format::Xrgb8888,
            storage: Storage::Copy,
        };
        (desc, vec![91; desc.byte_len().unwrap()])
    }

    fn word(n: u16) -> u16 {
        let mut p = n ^ (n >> 8);
        for shift in [4, 2, 1] {
            p ^= p >> shift;
        }
        0xb400 | ((p & 1) << 9) | n
    }

    fn paint(desc: Buffer, bytes: &mut [u8], left: usize, top: usize, code: u16) {
        for y in 0..24 {
            for x in 0..48 {
                let shift = x / 6 + 8 * ((y / 6) & 1);
                let value = ((code >> shift) ^ ((y / 12) as u16)) & 1;
                let i = (top + y + 8) * desc.stride as usize + (left + 8 + x) * 4;
                bytes[i..i + 3].fill(if value == 1 { 235 } else { 16 });
                bytes[i + 3] = if desc.format == Format::Argb8888 {
                    255
                } else {
                    0
                };
            }
        }
    }

    #[test]
    fn every_frame_survives_padded_rows_and_full_output() {
        let (desc, mut bytes) = surface(960, 540);
        let mut track = Track::default();
        for n in 0..=300 {
            let rx = 10. + f64::from(n) / 30.;
            paint(desc, &mut bytes, 0, 0, word(n));
            assert_eq!(track.receive(desc, &bytes, rx), Some(n));
            track.presented(n, rx, rx + 0.020);
        }
        let line = track.json();
        assert!(line.contains(r#""matched":301,"shown":"0:0:20000,1:33333:53333,"#));
        assert!(line.ends_with(r#",300:10000000:10020000"}"#));
        assert_eq!(line.matches(':').count(), 4 + 2 * COUNT);
        assert!(line.len() < 16 * 1024 && !line.contains('\n'));
    }

    #[test]
    fn bounded_wine_offsets_reject_ambiguity_and_partial_cells() {
        let (mut desc, mut bytes) = surface(1024, 636);
        desc.format = Format::Argb8888;
        paint(desc, &mut bytes, 7, 32, word(300));
        assert_eq!(decode(desc, &bytes), Some(300));
        bytes[40 * desc.stride as usize + 15 * 4 + 3] = 0;
        assert_eq!(decode(desc, &bytes), None);
        paint(desc, &mut bytes, 64, 96, word(25));
        assert_eq!(decode(desc, &bytes), Some(25));
        paint(desc, &mut bytes, 7, 32, word(300));
        assert_eq!(decode(desc, &bytes), None);
        assert_eq!(decode(desc, &bytes[1..]), None);
        let (small, mut bytes) = surface(959, 540);
        paint(small, &mut bytes, 0, 0, word(5));
        assert_eq!(decode(small, &bytes), None);
    }

    #[test]
    fn invalid_range_magic_parity_and_complement_are_not_receipts() {
        let (desc, mut bytes) = surface(960, 540);
        for code in [word(301), word(9) ^ 0x8000, word(12) ^ 0x200] {
            paint(desc, &mut bytes, 0, 0, code);
            assert_eq!(decode(desc, &bytes), None);
        }
        paint(desc, &mut bytes, 0, 0, word(1));
        bytes[20 * desc.stride as usize + 8 * 4..][..3].fill(235);
        assert_eq!(decode(desc, &bytes), None);
    }

    #[test]
    fn earliest_confirmed_drawable_keeps_its_own_rx_and_the_first_unshown_origin() {
        let (desc, mut bytes) = surface(960, 540);
        let mut stats = Stats {
            marker: Some(Box::default()),
            ..Stats::default()
        };
        let mut receive = |serial, n, rx| {
            paint(desc, &mut bytes, 0, 0, word(n));
            let index = stats.marker.as_mut().unwrap().receive(desc, &bytes, rx);
            Frame::new(serial, rx, index)
        };
        let hidden = receive(1, 0, 10.);
        let a = receive(2, 9, 10.001);
        let b = receive(3, 9, 10.002);
        let c = receive(4, 2, 10.003);
        let lost = receive(5, 100, 10.004);
        stats.returned(Some(&hidden), None);
        stats.returned(Some(&lost), Some(0.));
        stats.returned(Some(&lost), Some(9.));
        stats.returned(Some(&c), Some(10.012));
        stats.returned(Some(&b), Some(10.010));
        stats.returned(Some(&a), Some(10.008));
        stats.returned(Some(&a), Some(10.014));
        assert_eq!(
            stats.marker.unwrap().json(),
            r#"{"event":"g2_app_marker","marker_v":1,"matched":5,"shown":"9:1000:8000,2:3000:12000"}"#
        );
    }
}
