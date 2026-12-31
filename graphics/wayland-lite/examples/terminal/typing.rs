//! Decode the PTY child's numbered ANSI marker, not just any redraw.
//! Capture the timestamp before inspecting pixels, then wait for all key
//! acknowledgements before sending the next pair.
use std::{io, time::Instant};

pub const ROUNDS: usize = 128;

#[derive(Default)]
pub struct Typing {
    samples: Vec<u128>,
    started: Option<Instant>,
    row: Option<usize>,
    repaints: usize,
    due: Option<Instant>,
    // Keep exact stimulus times for the paced raster-only control and
    // presentation trials. An overloaded round may miss a target interval.
    schedule: Option<Vec<Instant>>,
    #[cfg(feature = "preview")]
    preview: Option<crate::preview::Preview>,
    #[cfg(feature = "preview")]
    key_time: f64,
}

// Sample outside the marker after recording the arrival time. Alternate
// red and cyan; a stale frame or a marker-only redraw cannot count as both.
fn repainted(image: &[u8], width: usize, n: usize) -> bool {
    let pixels = image.as_chunks::<4>().0;
    let height = pixels.len() / width;
    height >= 8
        && [2, 3, 5, 6].into_iter().all(|y| {
            [1, 2, 3].into_iter().all(|x| {
                let [b, g, r, _] = pixels[(height * y / 8) * width + width * x / 4];
                if n % 2 == 1 {
                    r >= 80 && b < 64 && g < 64
                } else {
                    r < 64 && b >= 80 && g >= 80
                }
            })
        })
}

fn marker(row: &[[u8; 4]]) -> Option<usize> {
    let mut value = 0;
    let mut bits = 0;
    let mut len = 0;
    for &[b, g, r, _] in row {
        let magenta = b >= 80 && g < 64;
        let yellow = g >= 64 && b < 64;
        if r >= 80 && (magenta || yellow) {
            len += 1;
            if len == 8 {
                value = 2 * value + usize::from(magenta);
                bits += 1;
                if bits == 8 {
                    return Some(value);
                }
            }
        } else {
            len = 0;
        }
    }
    None
}

impl Typing {
    pub fn new() -> Self {
        Self {
            schedule: std::env::args_os()
                .nth(1)
                .filter(|s| s == "--preview" || s == "--paced")
                .map(|_| Vec::with_capacity(ROUNDS)),
            #[cfg(feature = "preview")]
            preview: crate::preview::Preview::requested(true),
            ..Self::default()
        }
    }

    // This is a discrete-input experiment, not a display tick. Both providers
    // continue to service the other ports until the next synthetic line.
    pub fn due(&self) -> Option<Instant> {
        self.due.filter(|_| !self.waiting() && !self.complete())
    }

    #[cfg(feature = "preview")]
    pub fn present(
        &mut self,
        key: cocoa_way_core::Key,
        desc: cocoa_way_core::Buffer,
        bytes: &[u8],
    ) {
        if let Some(panel) = &mut self.preview {
            let serial = self.samples.len() as u64;
            let image = cocoa_way_surface_metal::Raster {
                key,
                serial,
                desc,
                bytes,
            };
            // Skip unrelated commits (cursor blinks). Both providers therefore
            // stage a full retained image, never a patch against a skipped base.
            panel.draw(
                serial,
                image,
                &cocoa_way_core::Damage::Full,
                Some(self.key_time),
            );
        }
    }

    pub fn observe(&mut self, image: &[u8], width: usize, seen: Instant) -> io::Result<()> {
        let Some(start) = self.started else {
            return Ok(());
        };
        let mut rows = image.as_chunks::<4>().0.chunks_exact(width);
        let found = if let Some(y) = self.row {
            rows.nth(y).and_then(marker).map(|v| (y, v))
        } else {
            rows.enumerate()
                .find_map(|(y, row)| marker(row).map(|v| (y, v)))
        };
        match found {
            Some((y, n)) if n == self.samples.len() + 1 => {
                self.row = Some(y);
                self.samples.push(seen.duration_since(start).as_nanos());
                self.repaints += usize::from(repainted(image, width, n));
                self.started = None;
            }
            Some((_, n)) if n != self.samples.len() => {
                return Err(io::Error::other("out-of-order terminal marker"));
            }
            _ => {} // Unrelated commit, e.g. a blinking cursor.
        }
        Ok(())
    }

    pub fn waiting(&self) -> bool {
        self.started.is_some()
    }

    pub fn next_key(&mut self) -> Option<u16> {
        if self.samples.len() == ROUNDS {
            return None;
        }
        let now = Instant::now();
        if let Some(schedule) = &mut self.schedule {
            schedule.push(now);
            // Sweep 31..47 ms to avoid synchronizing keys with one refresh phase.
            let gap = 31 + self.samples.len() as u64 * 7 % 17;
            self.due = Some(now + std::time::Duration::from_millis(gap));
        }
        #[cfg(feature = "preview")]
        if self.preview.is_some() {
            self.key_time = objc2_quartz_core::CACurrentMediaTime();
        }
        self.started = Some(now);
        Some([30, 48][self.samples.len() % 2])
    }

    pub fn complete(&self) -> bool {
        self.samples.len() == ROUNDS && !self.waiting()
    }

    pub fn received(&self) -> usize {
        self.samples.len()
    }

    pub fn report(&self, out: &mut impl io::Write) -> io::Result<()> {
        if !self.complete() {
            return Err(io::Error::other("missing typed terminal replies"));
        }
        #[cfg(feature = "preview")]
        if let Some(panel) = &self.preview {
            panel.report();
        }
        if self.repaints != 0 {
            writeln!(out, "CW_PTY_REPAINT {}", self.repaints)?;
        }
        if let Some(times) = &self.schedule {
            let gaps = times
                .windows(2)
                .map(|t| (t[1] - t[0]).as_nanos())
                .collect::<Vec<_>>();
            writeln!(out, "CW_PTY_GAPS {gaps:?}")?;
        }
        for (i, ns) in self.samples.iter().enumerate() {
            writeln!(out, "CW_TYPED {} {ns}", i + 1)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(n: u8) -> Vec<u8> {
        let mut image = vec![0; 128 * 4];
        for i in (0..8).rev() {
            let pixel = if n & (1 << i) == 0 {
                [0, 136, 136, 255]
            } else {
                [136, 0, 136, 255]
            };
            image.extend(pixel.repeat(12));
            image.extend([150, 0, 0, 255].repeat(4));
        }
        image
    }

    #[test]
    fn repaint_must_reach_all_sampled_cells_and_match_the_round() {
        let mut red = [0, 0, 140, 255].repeat(64);
        assert!(repainted(&red, 8, 1));
        assert!(!repainted(&red, 8, 2));
        red[(6 * 8 + 6) * 4] = 200;
        assert!(!repainted(&red, 8, 1));
        assert!(repainted(&[150, 150, 0, 255].repeat(64), 8, 2));
    }

    #[test]
    fn requires_the_corresponding_visual_response() {
        let mut t = Typing::default();
        assert_eq!(t.next_key(), Some(30));
        t.observe(&vec![255; 1024], 128, Instant::now()).unwrap();
        assert!(t.waiting());
        t.observe(&frame(1), 128, Instant::now()).unwrap();
        assert!(!t.waiting());
        assert_eq!(t.next_key(), Some(48));
        t.observe(&frame(1), 128, Instant::now()).unwrap();
        assert!(t.waiting());
        assert!(t.observe(&frame(3), 128, Instant::now()).is_err());
        for n in 2..=128 {
            t.observe(&frame(n), 128, Instant::now()).unwrap();
            assert!(!t.waiting());
            assert_eq!(t.next_key().is_none(), n == 128);
        }
        assert_eq!(t.samples.len(), ROUNDS);
    }
}
