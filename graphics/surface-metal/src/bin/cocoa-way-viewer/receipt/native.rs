//! Optional panel-only evidence. No retained image and no drawable readback.
use cocoa_way_core::{Buffer, Format};
use std::io::{self, Write};

const COUNT: usize = 48;

#[derive(Clone, Copy)]
struct Seen {
    first: (u64, f64),
    shown: Option<(u64, f64, f64)>,
}

pub(super) struct Track {
    events: [Option<Seen>; COUNT],
    last: u16,
    serial: u64,
    matched: u64,
    invalid: bool,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            events: [None; COUNT],
            last: 0,
            serial: 0,
            matched: 0,
            invalid: false,
        }
    }
}

impl Track {
    pub(super) fn receive(
        &mut self,
        desc: Buffer,
        bytes: &[u8],
        serial: u64,
        rx: f64,
    ) -> Option<u16> {
        let id = decode(desc, bytes)?;
        if serial <= self.serial || id < self.last || !rx.is_finite() || rx <= 0.0 {
            self.invalid = true;
            return None;
        }
        self.serial = serial;
        self.last = id;
        self.matched += 1;
        self.events[usize::from(id - 1)].get_or_insert(Seen {
            first: (serial, rx),
            shown: None,
        });
        Some(id)
    }

    pub(super) fn presented(&mut self, n: u16, serial: u64, rx: f64, ca: f64) {
        let idx = usize::from(n).wrapping_sub(1);
        let Some(Some(event)) = self.events.get_mut(idx) else {
            self.invalid = true;
            return;
        };
        if serial < event.first.0
            || serial > self.serial
            || rx < event.first.1
            || !rx.is_finite()
            || !ca.is_finite()
            || ca < rx
        {
            self.invalid = true;
            return;
        }
        // A later replacement can be the first copy that made it to the display.
        // Never attribute its CA timestamp to another frame's receipt.
        if event.shown.is_none_or(|(_, _, old)| ca < old) {
            event.shown = Some((serial, rx, ca));
        }
    }

    pub(super) fn write(&self, mut out: impl Write) -> io::Result<()> {
        write!(
            out,
            r#"{{"event":"cw_native_panel_v1","matched":{},"invalid":{},"frames":["#,
            self.matched, self.invalid
        )?;
        let mut sep = "";
        for (idx, seen) in self.events.iter().enumerate() {
            let Some(e) = seen else { continue };
            write!(out, "{sep}[{},{},{},", idx + 1, e.first.0, e.first.1)?;
            match e.shown {
                Some((s, rx, ca)) => write!(out, "[{s},{rx},{ca}]]")?,
                None => write!(out, "null]")?,
            }
            sep = ",";
        }
        writeln!(out, "]}}")
    }
}

// The two marker bands and the moving tile must describe the same update.
// The compositor owns the surrounding desktop, so never sample outside the app.
fn decode(desc: Buffer, bytes: &[u8]) -> Option<u16> {
    if desc.pixels.w != 1280
        || desc.pixels.h != 720
        || !matches!(desc.format, Format::Xrgb8888 | Format::Argb8888)
        || desc.stride < 1280 * 4
        || desc.byte_len().ok()? != bytes.len()
    {
        return None;
    }
    let color = |x: usize, y: usize| -> Option<u32> {
        let pos = (y + 72) * desc.stride as usize + (x + 160) * 4;
        let p = u32::from_le_bytes(bytes.get(pos..pos + 4)?.try_into().ok()?);
        (desc.format != Format::Argb8888 || p >> 24 == 255).then_some(p & 0xffffff)
    };
    let mut code = 0u16;
    for i in 0..16 {
        let x = 96 + i * 32;
        let bit = color(x + 16, 104)?;
        match bit {
            0xffffff => code |= 1 << i,
            0 => (),
            _ => return None,
        }
        for y in [88, 472] {
            for (dx, dy) in [(0, 0), (31, 31), (16, 16), (31, 0), (0, 31)] {
                if color(x + dx, y + dy)? != bit {
                    return None;
                }
            }
        }
    }
    let id = code & 63;
    if code >> 12 != 0xa || code >> 6 & 63 != !id & 63 || !(1..=COUNT as u16).contains(&id) {
        return None;
    }
    let left = 96 + 14 * usize::from(id - 1);
    for y in [360, 392, 423] {
        for x in [left, left + 32, left + 63] {
            if color(x, y)? != 0x18c8b0 {
                return None;
            }
        }
        for x in [left - 1, left + 64] {
            if color(x, y)? != 0x142238 {
                return None;
            }
        }
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cocoa_way_core::{Size, Storage};
    fn desc() -> Buffer {
        Buffer {
            pixels: Size { w: 1280, h: 720 },
            stride: 1280 * 4 + 16,
            format: Format::Argb8888,
            storage: Storage::Copy,
        }
    }
    fn dot(b: &mut [u8], x: usize, y: usize, argb: u32) {
        let offset = (72 + y) * desc().stride as usize + (160 + x) * 4;
        b[offset..offset + 4].copy_from_slice(&argb.to_le_bytes());
    }
    fn paint(b: &mut [u8], n: usize) {
        let code = 0xa000 | (63 - n) << 6 | n;
        for bit in 0..16 {
            for y in 88..120 {
                for x in 96 + 32 * bit..128 + 32 * bit {
                    let c = if (code >> bit) & 1 == 1 {
                        u32::MAX
                    } else {
                        0xff000000
                    };
                    dot(b, x, y, c);
                    dot(b, x, y + 384, c);
                }
            }
        }
        for x in 88..840 {
            for y in 360..424 {
                let start = 82 + n * 14;
                dot(
                    b,
                    x,
                    y,
                    if (start..start + 64).contains(&x) {
                        0xff18c8b0
                    } else {
                        0xff142238
                    },
                );
            }
        }
    }

    #[test]
    fn both_bands_tile_and_stride() {
        let d = desc();
        let mut b = vec![0; d.byte_len().unwrap()];
        for n in [1, 2, 13, 31, 32, 47, 48] {
            paint(&mut b, n);
            assert_eq!(decode(d, &b), Some(n as u16));
        }
        assert_eq!(decode(d, &b[1..]), None);
        assert_eq!(
            decode(
                Buffer {
                    stride: 1279 * 4,
                    ..d
                },
                &b
            ),
            None
        );
        dot(&mut b, 96, 472, u32::MAX);
        assert_eq!(decode(d, &b), None);
        paint(&mut b, 1);
        dot(&mut b, 96, 360, 0xff142238);
        assert_eq!(decode(d, &b), None);
        paint(&mut b, 2);
        dot(&mut b, 96, 88, 0);
        assert_eq!(decode(d, &b), None);
        assert_eq!(
            decode(
                Buffer {
                    format: Format::Xrgb8888,
                    ..d
                },
                &b
            ),
            Some(2)
        );
        for n in [0, 49, 63] {
            paint(&mut b, n);
            assert_eq!(decode(d, &b), None);
        }
    }

    #[test]
    fn replacements_never_move_the_start_and_missing_is_not_shown() {
        let d = desc();
        let mut b = vec![0; d.byte_len().unwrap()];
        let mut track = Track::default();
        paint(&mut b, 1);
        assert_eq!(track.receive(d, &b, 9, 1.), Some(1));
        assert_eq!(track.receive(d, &b, 12, 2.), Some(1));
        paint(&mut b, 2);
        assert_eq!(track.receive(d, &b, 15, 4.), Some(2));
        track.presented(1, 12, 2., 3.);
        track.presented(1, 12, 2., 3.2);
        let mut raw = Vec::new();
        track.write(&mut raw).unwrap();
        assert_eq!(
            String::from_utf8(raw).unwrap().trim(),
            r#"{"event":"cw_native_panel_v1","matched":3,"invalid":false,"frames":[[1,9,1,[12,2,3]],[2,15,4,null]]}"#
        );
        paint(&mut b, 1);
        assert_eq!(track.receive(d, &b, 16, 5.), None);
        assert!(track.invalid);
    }
}
