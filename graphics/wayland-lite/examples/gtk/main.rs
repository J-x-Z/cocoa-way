//! A stock GTK program performs the rendering; no testing hooks in the app.
#[path = "../support/ports.rs"]
#[allow(dead_code)] // ACKs and completion share the fallible input lane.
mod ports;

use cocoa_way_core::{
    Key, Source,
    input::{Event, Sample},
    raster::{Change, MAX_IMAGE, Receiver},
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    io,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Trial {
    target: Option<(Key, u32, u32)>,
    colors: Vec<u32>,
    sent: u64,
    acked: u64,
    frames: usize,
    events: u64,
    closing: Option<u64>,
}

fn bright(bytes: &[u8]) -> u32 {
    // Sample throughout the image, ignoring transparent decorations.
    let (mut count, mut light) = (0, 0);
    for &[b, g, r, a] in bytes.as_chunks::<4>().0.iter().step_by(37) {
        if a > 192 {
            count += 1;
            light += u32::from(r.min(g).min(b) > 165);
        }
    }
    if count < 1024 {
        return 500;
    }
    light * 1000 / count
}

impl Trial {
    fn submit(
        &mut self,
        input: &mut ports::Input<'_>,
        target: Key,
        event: Event,
    ) -> io::Result<()> {
        self.sent += 1;
        let sample = Sample {
            target,
            serial: self.sent,
            event,
        };
        if let Event::Key { code: 29, down, .. } = event {
            // The pinned evdev/pc105 keymap uses bit 2 for Control.
            let mut packet = [0; 48];
            packet[..32].copy_from_slice(&sample.encode());
            packet[32..36].copy_from_slice(&(u32::from(down) << 2).to_le_bytes());
            input.lane.send(input.pipe, 4, &packet)?;
        } else {
            input.lane.send(input.pipe, 1, &sample.encode())?;
        }
        Ok(())
    }

    fn advance(&mut self, input: &mut ports::Input<'_>) -> io::Result<()> {
        if self.sent != self.acked || self.closing.is_some() {
            return Ok(());
        }
        let Some((target, _, _)) = self.target else {
            return Ok(());
        };
        if self.sent == 0 {
            return self.submit(input, target, Event::Focus(true));
        }
        if self.sent != 1 + 4 * (self.colors.len() as u64 - 1) {
            return Ok(());
        }
        // evdev Left Ctrl and D, then Left Ctrl and Q.
        let letter = if self.colors.len() < 3 { 32 } else { 16 };
        for (code, down) in [(29, true), (letter, true), (letter, false), (29, false)] {
            self.submit(
                input,
                target,
                Event::Key {
                    code,
                    down,
                    repeat: false,
                },
            )?;
        }
        Ok(())
    }

    fn receipt(&mut self, input: &mut ports::Input<'_>) -> io::Result<()> {
        let mut buf = [0; 8];
        let msg = input.lane.receive(input.pipe, &mut buf)?;
        let n = u64::from_le_bytes(buf);
        match (msg.kind, msg.length) {
            (2, 8) if n == self.acked + 1 && n <= self.sent => self.acked = n,
            // Exit can race the two final releases, never the Q press.
            (3, 8) if self.sent == 13 && self.acked >= 11 && n >= self.events => {
                self.closing = Some(n)
            }
            _ => {
                return Err(io::Error::other(
                    "unexpected input acknowledgement or early exit",
                ));
            }
        }
        Ok(())
    }

    fn observe(&mut self, change: Change, rx: &mut Receiver) -> io::Result<()> {
        self.events += 1;
        if let Change::Updated(c) = change
            && c.buffer.is_some()
        {
            self.frames += 1;
            if c.pixels.w >= 320 && c.pixels.h >= 200 && self.colors.len() < 3 {
                let window = (c.surface, c.pixels.w, c.pixels.h);
                let image = rx
                    .image(c.surface)
                    .ok_or_else(|| io::Error::other("missing frame"))?;
                let value = bright(image.bytes());
                if self.frames <= 6 {
                    eprintln!("GTK frame {:?} bright={value}", window);
                }
                let ready = match self.colors.len() {
                    0 => value > 600,
                    1 => self.sent >= 5 && value < 400,
                    _ => self.sent >= 9 && value > 600 && self.colors[0].abs_diff(value) <= 80,
                };
                if ready && *self.target.get_or_insert(window) == window {
                    self.colors.push(value);
                }
            }
        }
        rx.copy_frame(|_, _| Ok(()))
            .map_err(|_| io::Error::other("frame release"))?;
        Ok(())
    }
}

fn main() -> io::Result<()> {
    for fd in 3..=5 {
        // SAFETY: F_GETFD queries the ABI slot without taking ownership.
        if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
            return Err(io::Error::other("missing inherited GTK test port"));
        }
    }
    let [mut meta, mut keys, mut pixels] = ports::take_ports();
    let ready = meta.try_clone()?;
    let (mut display, mut input) = ports::handshake(&mut meta, &mut keys, &mut pixels);
    let mut rx =
        Receiver::new(display.session(), MAX_IMAGE).map_err(|_| io::Error::other("session"))?;
    let mut t = Trial::default();
    let deadline = Instant::now() + Duration::from_secs(12);
    while t.closing != Some(t.events) {
        let mut fds = [
            PollFd::new(&*input.pipe, PollFlags::IN),
            PollFd::new(&ready, PollFlags::IN),
        ];
        let active = if t.closing.is_some() {
            &mut fds[1..]
        } else {
            &mut fds[..]
        };
        let timeout =
            Timespec::try_from(deadline.saturating_duration_since(Instant::now())).unwrap();
        match poll(active, Some(&timeout)) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(0) => {
                return Err(io::Error::other(format!(
                    "GTK stalled: {} frames, keys {}/{}, colors {:?}",
                    t.frames, t.acked, t.sent, t.colors
                )));
            }
            Ok(_) if t.closing.is_none() && !active[0].revents().is_empty() => {
                t.receipt(&mut input)?
            }
            Ok(_) => {
                let change = display.receive(&mut rx, Source::Wayland, |change, _| Ok(change))?;
                t.observe(change, &mut rx)?;
            }
        }
        t.advance(&mut input)?;
    }
    let (_, w, h) = t.target.ok_or_else(|| io::Error::other("no GTK window"))?;
    let [light, dark, restored] = t.colors[..] else {
        return Err(io::Error::other("incomplete GTK input"));
    };
    println!(
        "CW_GTK {} {} {} {} {w} {h} {light} {dark} {restored}",
        t.frames, t.events, t.sent, t.acked
    );
    Ok(())
}
