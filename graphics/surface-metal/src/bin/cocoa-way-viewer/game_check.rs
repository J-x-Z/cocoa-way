//! Bounded single-window gameplay check. Only synthetic input on the private
//! guest channel. Keep host media timestamps and small signatures, not images.
use crate::{Key, Sender, Update, controls::Outgoing};
use cocoa_way_core::input::{Event, WindowAction};
use cocoa_way_surface_metal::Presentation;
use objc2_quartz_core::CACurrentMediaTime as now;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Error},
};

pub const LIMIT: usize = 2048;
// Drive the same playthrough even when the compositor coalesces identical
// images or declines a drawable. Count actual presentations independently.
const END: usize = 480;
const LAPS: usize = 3;

pub fn mode(name: &std::ffi::OsStr) -> Option<Check> {
    let (limit, _slot) = match name.to_str()? {
        "--check-game" => (None, false),
        "--check-game-one" => (Some(1), false),
        "--check-game-two" => (Some(2), false),
        #[cfg(feature = "app-slot")]
        "--check-game-slot-one" => (Some(1), true),
        #[cfg(feature = "app-slot")]
        "--check-game-slot-two" => (Some(2), true),
        _ => return None,
    };
    Some(Check {
        limit,
        #[cfg(feature = "app-slot")]
        snapshots: _slot.then(Default::default),
        ..Check::default()
    })
}

/// Offline alternative for machines without a dedicated display. Deliberately
/// does not create an AppKit event loop or report any presentation timings.
pub fn receive(mut ports: crate::Ports) -> io::Result<()> {
    use crate::{Notice, door::Proxy, metrics::Applied};
    use std::time::{Duration, Instant};
    ports.receiver_mode()?;
    let (tx, rx) = std::sync::mpsc::sync_channel(16);
    let input = ports.start(&Proxy::Receiver(tx), None, None)?;
    let deadline = Instant::now() + Duration::from_secs(56);
    let mut qa = Check::default();
    loop {
        let left = deadline
            .checked_duration_since(Instant::now())
            .ok_or(io::ErrorKind::TimedOut)?;
        match rx.recv_timeout(left).map_err(Error::other)? {
            Notice::Image(image) => {
                let c = image.commit;
                qa.inspect(&image, false)?;
                image.release(Applied::Abandon)?;
                if qa.frames.len() == 1 {
                    input.input(
                        c.surface,
                        Outgoing {
                            event: Event::Focus(true),
                            masks: Some([0; 4]),
                        },
                    )?;
                    input.input(
                        c.surface,
                        Outgoing {
                            event: Event::Absolute {
                                x: (c.logical.w / 2) as i32,
                                y: (c.logical.h / 2) as i32,
                            },
                            masks: None,
                        },
                    )?;
                }
                qa.advance(c.surface, &input)?;
            }
            Notice::Error(reason) => return Err(Error::other(reason)),
            Notice::Cursor => {
                input.cursor()?;
            }
            Notice::Hidden(_) => {}
            Notice::Finished { sent, acks } => {
                let mut unique = BTreeSet::new();
                for (serial, (arrival, hash, _)) in &qa.frames {
                    println!("CW_GAME_RX {serial} {arrival:.9} {hash}");
                    unique.insert(hash);
                }
                for &(t, code, down) in &qa.presses {
                    println!("CW_GAME_KEY {code} {} {t:.9}", u8::from(down));
                }
                println!(
                    "CW_GAME_RECEIVED {} {} {sent} {acks}",
                    qa.frames.len(),
                    unique.len()
                );
                if qa.frames.len() < END || unique.len() < 64 || sent != 9 || sent != acks {
                    return Err(Error::other("incomplete game receiver or inputs"));
                }
                return Ok(());
            }
            _ => return Err(Error::other("unexpected game receiver event")),
        }
    }
}

#[derive(Default)]
pub struct Check {
    limit: Option<usize>,
    #[cfg(feature = "app-slot")]
    pub snapshots: Option<std::sync::Arc<crate::app_slot::Snapshots>>,
    root: Option<Key>,
    frames: BTreeMap<u64, (f64, u32, bool)>,
    presses: Vec<(f64, u16, bool)>,
}

impl Check {
    pub fn depth(&self) -> usize {
        self.limit.unwrap_or(2)
    }

    fn laps(&self) -> usize {
        if self.limit.is_some() { LAPS } else { 1 }
    }

    pub fn inspect(&mut self, image: &Update, retained: bool) -> io::Result<()> {
        let time = now();
        let c = image.commit;
        if self.root.get_or_insert(c.surface) != &c.surface
            || self.frames.len() >= LIMIT
            || self
                .frames
                .last_key_value()
                .is_some_and(|(&last, _)| last >= c.serial)
        {
            return Err(Error::other("unexpected game frame or extra surface"));
        }
        let bytes = image
            .rx
            .image(c.surface)
            .ok_or_else(|| Error::other("missing game image"))?
            .bytes();
        // Probe a sparse grid across the whole frame. Blank startup images are
        // allowed but a replay of one image can never pass.
        let (w, h) = (c.pixels.w as usize, c.pixels.h as usize);
        if bytes.len() != w * h * 4 || w == 0 || h == 0 {
            return Err(Error::other("unexpected game raster"));
        }
        let mut hash = 2166136261u32;
        for y in 0..24 {
            for x in 0..32 {
                let start = ((y * h / 24) * w + x * w / 32) * 4;
                let pixel = u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap());
                hash = (hash ^ (pixel & 0xffffff)).wrapping_mul(16777619);
            }
        }
        if self.frames.is_empty() {
            println!("CW_GAME_START {w} {h} {}", c.scale_120);
        }
        self.frames.insert(c.serial, (time, hash, retained));
        Ok(())
    }

    pub fn advance(&mut self, key: Key, input: &Sender) -> io::Result<()> {
        let index = self.frames.len();
        if index == END * self.laps() {
            return input.action(key, WindowAction::Close);
        }
        let (code, down) = match index % END {
            40 if index == 40 => (67, true), // F9: once per session.
            42 if index == 42 => (67, false),
            70 => (106, true),
            178 => (106, false),
            198 => (105, true),
            306 => (105, false),
            _ => return Ok(()),
        };
        self.presses.push((now(), code, down));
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
        )
    }

    pub fn finish(
        &self,
        receipts: &[(Key, Presentation)],
        sent: u64,
        acks: u64,
    ) -> io::Result<bool> {
        let mut unique = BTreeSet::new();
        let mut shown = 0;
        let mut timeline = String::new();
        use std::fmt::Write;
        for (&serial, &(arrival, hash, retained)) in &self.frames {
            writeln!(
                timeline,
                "CW_GAME_IN {serial} {arrival:.9} {hash} {}",
                u8::from(retained)
            )
            .unwrap();
        }
        for &(time, code, down) in &self.presses {
            writeln!(timeline, "CW_GAME_KEY {code} {} {time:.9}", u8::from(down)).unwrap();
        }
        for (key, receipt) in receipts {
            if Some(*key) != self.root {
                return Err(Error::other("wrong game surface"));
            }
            if let Some([encode, commit, begin, end]) = receipt.command_times() {
                writeln!(
                    timeline,
                    "CW_DRAW {} {encode:.9} {commit:.9} {begin:.9} {end:.9}",
                    receipt.serial
                )
                .unwrap();
            }
            if let Some(time) = receipt.presented_time() {
                let serial = receipt.serial;
                let frame = self
                    .frames
                    .get(&serial)
                    .ok_or_else(|| Error::other("unknown presented frame"))?;
                unique.insert(frame.1);
                shown += 1;
                writeln!(timeline, "CW_GAME_SHOWN {serial} {time:.9}").unwrap();
            }
        }
        print!("{timeline}");
        #[cfg(feature = "app-slot")]
        if let Some(stats) = &self.snapshots {
            let (frames, bytes) = stats.totals();
            println!("CW_SLOT_SNAPSHOTS {frames} {bytes}");
            if frames == 0 {
                return Err(Error::other("no game slot snapshots"));
            }
        }
        println!(
            "CW_GAME_END {} {} {shown} {} {sent} {acks}",
            self.frames.len(),
            receipts.len(),
            unique.len()
        );
        if self.frames.len() < END * self.laps()
            || shown < 360 * self.laps()
            || unique.len() < 64
            || self.presses.len() != 2 + 4 * self.laps()
            || sent != acks
            || sent < self.presses.len() as u64 + 2
        {
            return Err(Error::other("game playback or input incomplete"));
        }
        Ok(true)
    }
}

#[test]
fn game_slot_requires_opt_in_and_keeps_the_same_playthrough() {
    for depth in ["one", "two"] {
        let normal = mode(format!("--check-game-{depth}").as_ref()).unwrap();
        let slot = mode(format!("--check-game-slot-{depth}").as_ref());
        assert_eq!(slot.is_some(), cfg!(feature = "app-slot"));
        if let Some(slot) = slot {
            assert_eq!((slot.depth(), slot.laps()), (normal.depth(), normal.laps()));
            #[cfg(feature = "app-slot")]
            assert!(slot.snapshots.is_some() && normal.snapshots.is_none());
        }
    }
    assert!(mode("--check-game-slot".as_ref()).is_none());
}
