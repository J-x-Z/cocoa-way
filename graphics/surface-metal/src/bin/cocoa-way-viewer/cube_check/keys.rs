//! Synthetic key-to-present benchmark, confined to the offline app viewer.
//! The two clocks below have separate jobs: Instant arms winit deadlines; only
//! host media seconds are ever compared with Metal's presentedTime.
use super::*;
use objc2_quartz_core::CACurrentMediaTime as media;
use std::time::Duration;

const CYCLES: usize = 48;
const HD: Size = Size { w: 1920, h: 1080 };
const WIDTH: usize = HD.w as usize;
const ROWS: usize = 63;
const SAMPLES: usize = WIDTH * ROWS;

#[derive(Default, Debug)]
struct Change {
    rgb: usize,
    rows: usize,
    contour: usize,
}

impl Change {
    fn moving(&self) -> bool {
        self.rows >= 4 && self.rgb * 256 >= SAMPLES && self.contour >= 6
    }

    fn quiet(&self) -> bool {
        // Texture dithering can toggle hundreds of pixels at rest.
        self.contour <= 1
    }
}

// Compare fixed scan lines of the actual CWT1 update, not just serials or
// hashes: near-zero angular velocity can still produce subpixel rounding.
fn scan(last: &mut [u32], bytes: &[u8]) -> Change {
    let mut change = Change::default();
    let bg = u32::from_le_bytes(bytes[..4].try_into().unwrap()) & 0xffffff;
    for (row, line) in last.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
        let before = change.rgb;
        let p = ((row + 1) * HD.h as usize / (ROWS + 1)) * WIDTH * 4;
        let pixels = bytes[p..p + WIDTH * 4].as_chunks::<4>().0;
        for (previous, current) in line.iter_mut().zip(pixels) {
            let rgb = u32::from_le_bytes(*current) & 0xffffff;
            change.rgb += usize::from(*previous != rgb);
            change.contour += usize::from((*previous == bg) != (rgb == bg));
            *previous = rgb;
        }
        change.rows += usize::from(before != change.rgb);
    }
    change
}

fn tap(key: Key, input: &Sender, code: u16) -> io::Result<()> {
    for down in [true, false] {
        input.input(
            key,
            Outgoing {
                event: Event::Key {
                    code,
                    down,
                    repeat: false,
                },
                masks: Some([0; 4]),
            },
        )?;
    }
    Ok(())
}

struct Observation {
    baseline: u64,
    ready: f64,
    sent: f64,
    first: u64,
    arrived: f64,
    change: Change,
    visible: u64,
}

#[derive(Default, Debug)]
enum Phase {
    #[default]
    Cold,
    Stopping,
    Ready(Instant),
    Starting {
        baseline: u64,
        ready: f64,
        sent: f64,
    },
    Moving,
    Done,
}

#[derive(Default)]
pub(super) struct Probe {
    phase: Phase,
    last: Vec<u32>,
    serial: u64,
    still: usize,
    recent: std::collections::VecDeque<(u64, usize, usize, usize)>,
    observations: Vec<Observation>,
}

impl Probe {
    pub(super) fn inspect(&mut self, serial: u64, bytes: &[u8], size: Size) -> io::Result<()> {
        let arrival = media();
        if size != HD || bytes.len() != WIDTH * HD.h as usize * 4 || serial <= self.serial {
            return Err(Error::other("invalid input probe image"));
        }
        self.last.resize(SAMPLES, 0);
        let change = scan(&mut self.last, bytes);
        if self.recent.len() == 12 {
            self.recent.pop_front();
        }
        self.recent
            .push_back((serial, change.rgb, change.rows, change.contour));
        self.serial = serial;
        match self.phase {
            Phase::Cold | Phase::Moving => {}
            Phase::Stopping => {
                self.still = if change.quiet() { self.still + 1 } else { 0 };
                if self.still >= 3 {
                    self.phase = if self.observations.len() == CYCLES {
                        Phase::Done
                    } else {
                        // Sweep a 0..15 ms offset; never issue a second probe
                        // while the previous image is still in flight.
                        let offset = self.observations.len() * 7 % 16;
                        Phase::Ready(Instant::now() + Duration::from_millis(offset as u64))
                    };
                }
            }
            Phase::Starting {
                baseline,
                ready,
                sent,
            } if change.moving() => {
                self.observations.push(Observation {
                    baseline,
                    ready,
                    sent,
                    first: serial,
                    arrived: arrival,
                    change,
                    visible: 0,
                });
                self.phase = Phase::Moving;
            }
            Phase::Ready(_) | Phase::Done if change.moving() => {
                return Err(Error::other("unsolicited cube motion"));
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn due(
        &mut self,
        now: Instant,
        key: Key,
        input: &Sender,
    ) -> io::Result<Option<Instant>> {
        if let Phase::Ready(deadline) = self.phase {
            if now < deadline {
                return Ok(Some(deadline));
            }
            let sent = media();
            let ready = sent - Instant::now().duration_since(deadline).as_secs_f64();
            tap(key, input, 106)?;
            self.phase = Phase::Starting {
                baseline: self.serial,
                ready,
                sent,
            };
        }
        Ok(None)
    }

    pub(super) fn visible(&mut self, serial: u64, key: Key, input: &Sender) -> io::Result<()> {
        match self.phase {
            Phase::Cold => {
                // Stock vkcube spins at 4 degrees/frame, 0.2 per left press.
                for _ in 0..20 {
                    tap(key, input, 105)?;
                }
            }
            Phase::Moving => {
                let sample = self.observations.last_mut().unwrap();
                if serial < sample.first {
                    return Ok(());
                }
                sample.visible = serial;
                tap(key, input, 105)?;
            }
            _ => return Ok(()),
        }
        self.still = 0;
        self.phase = Phase::Stopping;
        Ok(())
    }

    pub(super) fn finish(&self, receipts: &[(Key, Presentation)]) -> io::Result<u64> {
        if !matches!(self.phase, Phase::Done) || self.observations.len() != CYCLES {
            eprintln!(
                "cube phase {:?}, recent (serial, rgb, lines, contour) {:?}",
                self.phase, self.recent
            );
            eprintln!(
                "cube visible {:?}",
                self.observations
                    .iter()
                    .map(|o| (o.baseline, o.first, o.visible))
                    .collect::<Vec<_>>()
            );
            return Err(Error::other(format!(
                "incomplete cube responses: {} of {CYCLES}",
                self.observations.len()
            )));
        }
        let start = OPEN
            .get()
            .ok_or_else(|| Error::other("missing probe clock"))?;
        let us = |time: f64| ((time - start) * 1e6).round() as u64;
        let mut last = *start;
        for (i, obs) in self.observations.iter().enumerate() {
            let (serial, shown) = receipts
                .iter()
                .find_map(|(_, r)| {
                    (r.serial >= obs.first)
                        .then(|| r.presented_time().map(|t| (r.serial, t)))
                        .flatten()
                })
                .ok_or_else(|| Error::other("response never displayed"))?;
            if !(obs.baseline < obs.first
                && serial == obs.visible
                && last < obs.ready
                && obs.ready <= obs.sent
                && obs.sent < obs.arrived
                && obs.arrived < shown)
            {
                return Err(Error::other("input and visible frames out of order"));
            }
            last = shown;
            println!(
                "CW_CUBE_KEY {} {} {} {} {} {} {} {} {} {} {}",
                i,
                obs.baseline,
                obs.first,
                serial,
                us(obs.ready),
                us(obs.sent),
                us(obs.arrived),
                us(shown),
                obs.change.rgb,
                obs.change.rows,
                obs.change.contour
            );
        }
        Ok(41 + 4 * CYCLES as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_or_lighting_without_motion_does_not_qualify() {
        let mut rows = vec![0; SAMPLES];
        let mut pixels = vec![0; WIDTH * HD.h as usize * 4];
        let draw = |bytes: &mut Vec<u8>, line, val| {
            let p = (line * HD.h as usize / (ROWS + 1)) * WIDTH * 4;
            bytes[p..p + 400].fill(val);
        };
        assert!(scan(&mut rows, &pixels).quiet());
        draw(&mut pixels, 4, 1);
        assert!(!scan(&mut rows, &pixels).moving());
        for line in 4..=11 {
            draw(&mut pixels, line, 2);
        }
        assert!(scan(&mut rows, &pixels).moving());
        for line in 4..=11 {
            draw(&mut pixels, line, 3);
        }
        let drift = scan(&mut rows, &pixels);
        assert!(drift.quiet() && !drift.moving());
    }
}
