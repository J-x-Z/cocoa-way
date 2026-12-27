//! Observe the stock Linux vkcube through the same CWT1 receiver as real apps.
//! No host input, clipboard, or saved pixels. Test presses stay on the VM port.
use crate::{Update, controls::Outgoing, door::Sender};
use cocoa_way_core::{Key, Size, input::Event};
use cocoa_way_surface_metal::Presentation;
use std::time::Instant;
mod keys;

pub fn mode(arg: &std::ffi::OsStr) -> Option<(bool, bool)> {
    match arg.to_str()? {
        "--check-vkcube" => Some((false, false)),
        "--check-vkcube-keys" => Some((false, true)),
        "--check-vkcube-slot" if cfg!(feature = "app-slot") => Some((true, false)),
        "--check-vkcube-slot-keys" if cfg!(feature = "app-slot") => Some((true, true)),
        _ => None,
    }
}
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Error},
    sync::OnceLock,
};

// Both the host start and Metal's presentedTime use the host media clock.
pub static OPEN: OnceLock<f64> = OnceLock::new();
pub static SETUP: OnceLock<(bool, f64, f64, f64)> = OnceLock::new();

#[derive(Default)]
pub struct Check {
    root: Option<Key>,
    extent: Option<Size>,
    frames: BTreeMap<u64, u32>,
    shown: usize,
    wire: (u64, u64),
    keys: Option<keys::Probe>,
    pub retained: usize,
}

impl Check {
    pub fn new(keys: bool) -> Self {
        Self {
            keys: keys.then(keys::Probe::default),
            ..Self::default()
        }
    }

    pub fn limit(&self) -> usize {
        if self.keys.is_some() { 704 } else { 128 }
    }

    pub fn due(&mut self, now: Instant, input: &Sender) -> io::Result<Option<Instant>> {
        if let (Some(keys), Some(key)) = (&mut self.keys, self.root) {
            return keys.due(now, key, input);
        }
        Ok(None)
    }

    pub fn inspect(&mut self, image: &Update) -> io::Result<()> {
        let c = image.commit;
        if self.frames.len() >= self.limit()
            || self.root.get_or_insert(c.surface) != &c.surface
            || c.logical != c.pixels
            || self.extent.get_or_insert(c.pixels) != &c.pixels
            || !matches!((c.pixels.w, c.pixels.h), (640, 360) | (1920, 1080))
            || c.scale_120 != 120
            || self
                .frames
                .last_key_value()
                .is_some_and(|(&serial, _)| c.serial <= serial)
            || self.wire.0 > image.wire_rx.0
            || self.wire.1 > image.wire_rx.1
        {
            return Err(Error::other(
                "unexpected cube window, frame order or transfer",
            ));
        }
        let pixels = image
            .rx
            .image(c.surface)
            .ok_or_else(|| Error::other("no cube"))?
            .bytes();
        if let Some(keys) = &mut self.keys {
            keys.inspect(c.serial, pixels, c.pixels)?;
        }
        self.frames.insert(c.serial, sample(pixels, c.pixels)?);
        self.wire = image.wire_rx;
        Ok(())
    }

    pub fn drawable(&mut self, serial: u64, key: Key, input: &Sender) -> io::Result<()> {
        if Some(key) != self.root || !self.frames.contains_key(&serial) {
            return Err(Error::other("unbound cube presentation"));
        }
        self.shown += 1;
        let send = |event| {
            input.input(
                key,
                Outgoing {
                    event,
                    masks: Some([0; 4]),
                },
            )
        };
        if let Some(keys) = &mut self.keys {
            if self.shown == 1 {
                send(Event::Focus(true))?;
            }
            return keys.visible(serial, key, input);
        }
        match self.shown {
            1 => send(Event::Focus(true))?,
            6 | 18 => {
                let code = if self.shown == 6 { 105 } else { 106 };
                for down in [true, false] {
                    send(Event::Key {
                        code,
                        down,
                        repeat: false,
                    })?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn finish(
        &self,
        receipts: &[(Key, Presentation)],
        sent: u64,
        acks: u64,
    ) -> io::Result<bool> {
        let mut hashes = BTreeSet::new();
        let mut times = Vec::new();
        for (key, receipt) in receipts {
            if Some(*key) != self.root {
                return Err(Error::other("different cube surface"));
            }
            if let Some(time) = receipt.presented_time() {
                hashes.insert(
                    self.frames
                        .get(&receipt.serial)
                        .ok_or_else(|| Error::other("unknown cube frame"))?,
                );
                times.push(time);
            }
        }
        let expected = match &self.keys {
            Some(keys) => keys.finish(receipts)?,
            None => 5,
        };
        if sent != expected
            || acks != sent
            || hashes.len() < 32
            || times.len() < 40
            || times.windows(2).any(|w| w[1] <= w[0])
        {
            return Err(Error::other(format!(
                "cube inputs {sent}/{acks}, distinct {}, presented {} of {}",
                hashes.len(),
                times.len(),
                self.frames.len()
            )));
        }
        let mut dt: Vec<_> = times.windows(2).map(|w| (w[1] - w[0]) * 1e6).collect();
        let size = self
            .extent
            .ok_or_else(|| Error::other("missing cube extent"))?;
        println!("CW_CUBE_EXTENT {} {}", size.w, size.h);
        println!("CW_CUBE_RETAINED {}", self.retained);
        if let (Some(start), Some(&(early, gpu, image, window))) = (OPEN.get(), SETUP.get()) {
            let us = |t: f64| (t * 1e6).round() as u64;
            println!(
                "CW_CUBE_OPEN {} {} {} {} {}",
                u8::from(early),
                us(gpu),
                us(image - start),
                us(window),
                us(times[0] - start)
            );
        }
        dt.sort_by(f64::total_cmp);
        let p = |n: usize| dt[(dt.len() * n).div_ceil(100) - 1].round() as u64;
        println!(
            "CW_VKCUBE {sent} {acks} {} {} {} {} {} {} {} {} {}",
            self.frames.len(),
            receipts.len(),
            times.len(),
            hashes.len(),
            self.wire.0,
            self.wire.1,
            p(50),
            p(95),
            p(99)
        );
        Ok(true)
    }
}

fn sample(bytes: &[u8], size: Size) -> io::Result<u32> {
    let (w, h) = (size.w as usize, size.h as usize);
    if bytes.len() != w * h * 4 || w == 0 || h == 0 {
        return Err(Error::other("wrong cube extent"));
    }
    let mut hash = 2166136261u32;
    let mut non_background = 0;
    for line in 4..=12 {
        let offset = (line * h / 16) * w * 4;
        for pixel in bytes[offset..offset + w * 4].as_chunks::<4>().0 {
            let rgb = u32::from_le_bytes(*pixel) & 0xffffff;
            non_background += usize::from(pixel[..3] != bytes[..3]);
            hash = (hash ^ rgb).wrapping_mul(16777619);
        }
    }
    if non_background < 64 {
        return Err(Error::other("empty cube raster"));
    }
    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_empty_frames_and_ignore_unused_alpha() {
        let sample = |data: &[u8]| super::sample(data, Size { w: 640, h: 360 });
        let mut frame = vec![0; 640 * 360 * 4];
        assert!(sample(&frame).is_err());
        for x in 240..341 {
            frame[(640 * 180 + x) * 4] = 51;
        }
        let sample1 = sample(&frame).unwrap();
        frame[(640 * 180 + 255) * 4 + 3] = 255;
        assert_eq!(sample1, sample(&frame).unwrap());
        frame[(640 * 180 + 255) * 4 + 1] = 255;
        assert_ne!(sample1, sample(&frame).unwrap());
        assert!(sample(&frame[..frame.len() - 1]).is_err());
    }
}
