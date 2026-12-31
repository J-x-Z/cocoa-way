//! Standalone reference. Only Waypipe carries input and Wayland traffic;
//! the control port is used once, after the real PTY has exited.
use super::{Keyboard, Trial, invalid};
use crate::{
    stream,
    typing::{ROUNDS, Typing},
};
use cocoa_way_core::{
    Buffer, Format, Key, Size, Storage,
    frame_clock::FrameClock,
    input::{Event as Edge, Sample},
};
use cocoa_wayland_lite::{Event, Frame, OutputConfig, PixelFormat, Provider, Turn};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    cell::RefCell,
    fs::File,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

const OUTPUT: OutputConfig = OutputConfig {
    width: 2560,
    height: 1600,
    scale: 2,
    refresh_millihz: 75_000,
};

impl Keyboard for Provider {
    fn submit(&mut self, sample: Sample) -> io::Result<()> {
        self.input(sample)
    }
}

#[derive(Default)]
struct Screen {
    trial: Trial,
    terminal: Option<Frame>,
    credits: Vec<Key>,
    error: Option<io::Error>,
}

impl Screen {
    fn new() -> Self {
        Self {
            trial: Trial {
                typing: Some(Typing::new()),
                ..Trial::default()
            },
            ..Self::default()
        }
    }

    fn mapped(&self, key: Key) -> bool {
        self.terminal.as_ref().is_some_and(|f| f.key == key)
    }

    fn observe(&mut self, event: Event) -> io::Result<()> {
        self.trial.events += 1;
        let frame = match event {
            Event::Attached(frame) => frame,
            Event::Geometry { key, .. } => {
                self.credits.push(key);
                return Ok(());
            }
            Event::Detached(key) | Event::Destroyed(key) if self.mapped(key) => {
                self.terminal = None;
                self.trial.focus = None;
                self.trial.pending = None;
                return Ok(());
            }
            _ => return Ok(()),
        };
        self.credits.push(frame.key);
        self.trial.frames += 1;
        self.trial.full += u64::from(!frame.packed_damage);
        // One terminal toplevel plus small cursor surfaces, as in CWT1.
        if frame.width <= 256 || frame.height <= 128 {
            return Ok(());
        }
        if frame.packed_damage {
            let old = self
                .terminal
                .as_mut()
                .ok_or_else(|| invalid("missing damage base"))?;
            let d = frame.damage.ok_or_else(|| invalid("missing damage"))?;
            let row = d.width as usize * 4;
            if (old.key, old.width, old.height, old.format)
                != (frame.key, frame.width, frame.height, frame.format)
                || row == 0
                || d.x + d.width > old.width
                || d.y + d.height > old.height
                || frame.pixels.len() != row * d.height as usize
            {
                return Err(invalid("invalid terminal damage"));
            }
            for (i, src) in frame.pixels.chunks_exact(row).enumerate() {
                let start = ((d.y as usize + i) * old.width as usize + d.x as usize) * 4;
                old.pixels[start..start + row].copy_from_slice(src);
            }
        } else {
            if self.terminal.as_ref().is_some_and(|f| f.key != frame.key) {
                return Err(invalid("unexpected second terminal window"));
            }
            self.terminal = Some(frame);
        }
        // SHM has arrived and any damage is applied. Timestamp before
        // inspecting pixels, not at dispatch entry or on a frame callback.
        let seen = Instant::now();
        let f = self.terminal.as_ref().unwrap();
        let desc = Buffer {
            pixels: Size {
                w: f.width,
                h: f.height,
            },
            stride: f.width * 4,
            format: match f.format {
                PixelFormat::Xrgb8888 => Format::Xrgb8888,
                PixelFormat::Argb8888 => Format::Argb8888,
            },
            storage: Storage::Copy,
        };
        self.trial.raster(f.key, &f.pixels, desc, seen, None)
    }

    // Do not schedule another line from inside the sink. Drain all snapshots
    // in this dispatch turn before sending any keys for the next marker.
    fn advance(&mut self, input: &mut impl Keyboard, start: Instant) -> io::Result<()> {
        if let Some(f) = &self.terminal
            && self.trial.focus != Some(f.key)
            && !self.trial.exiting
        {
            if self.trial.response.is_some() {
                return Err(invalid("terminal remapped during typing"));
            }
            self.trial.send(input, f.key, Edge::Focus(true))?;
            self.trial.focus = Some(f.key);
        }
        self.trial.type_line(input, start, || {})
    }
}

fn drive(provider: &mut Provider, screen: &RefCell<Screen>, start: Instant) -> io::Result<Instant> {
    let mut clock = FrameClock::new(Some(OUTPUT.refresh_millihz));
    let mut more = false;
    let limit = Duration::from_secs(10);
    let mut deadline = start + limit;
    loop {
        let now = Instant::now();
        if now >= deadline {
            let state = screen.borrow();
            let t = &state.trial;
            eprintln!(
                "CW_TTY_STALLED events={} frames={} focus={:?} sent={} prompt={} blue={} exiting={} size={:?} callbacks={}",
                t.events,
                t.frames,
                t.focus,
                t.sent,
                t.prompt.is_some(),
                t.response.is_some(),
                t.exiting,
                state.terminal.as_ref().map(|f| (f.width, f.height)),
                provider.waiting_frames().count()
            );
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Waypipe terminal stalled",
            ));
        }
        let due = clock.next_due(now, provider.waiting_frames().next().is_some());
        if !more {
            let key = screen.borrow().trial.typing.as_ref().and_then(Typing::due);
            let until = due
                .unwrap_or(deadline)
                .min(deadline)
                .min(key.unwrap_or(deadline));
            let timeout = Timespec::try_from(until.saturating_duration_since(now)).unwrap();
            let mut fds = [PollFd::new(&*provider, PollFlags::IN)];
            match poll(&mut fds, Some(&timeout)) {
                Err(rustix::io::Errno::INTR) => continue,
                Err(e) => return Err(e.into()),
                Ok(_) => {}
            }
        }
        let turn = provider.dispatch()?;
        let mut state = screen.borrow_mut();
        if let Some(e) = state.error.take() {
            return Err(e);
        }
        more = match turn {
            Turn::More => true,
            Turn::Idle => false,
            Turn::Disconnected if state.trial.exiting => return Ok(Instant::now()),
            Turn::Disconnected => return Err(invalid("premature Waypipe disconnect")),
            Turn::ProtocolError => return Err(invalid("Waypipe protocol error")),
        };
        // As in run-fds, copied images release their callbacks immediately.
        // Only callback-only commits need an independent display tick.
        for key in state.credits.drain(..) {
            provider.frame_ready(key)?;
        }
        let now = Instant::now();
        if due.is_some_and(|t| t <= now) {
            for key in provider.waiting_frames().collect::<Vec<_>>() {
                provider.frame_ready(key)?;
            }
            clock.record_frame_started(now);
        }
        let sent = state.trial.sent;
        state.advance(provider, start)?;
        if state.trial.sent != sent {
            deadline = Instant::now() + limit;
        }
    }
}

pub fn run(binary: &Path, mut meta: File, pixels: File) -> io::Result<()> {
    let (server, client) = UnixStream::pair()?;
    let screen = Rc::new(RefCell::new(Screen::new()));
    let gate = screen.clone();
    let sink = screen.clone();
    let mut provider = Provider::incremental(
        server,
        move |key, _| gate.borrow().mapped(key),
        move |event| {
            let mut state = sink.borrow_mut();
            if state.error.is_none() {
                state.error = state.observe(event).err();
            }
        },
    )?;
    provider.pace_frames()?;
    provider.enable_output(OUTPUT)?;
    provider.enable_keyboard(File::open("example.xkb")?, 25, 400)?;
    let start = Instant::now();
    let (mut child, relay) = stream::client(binary.as_os_str(), "reference.sock", client, pixels)?;
    let closed = drive(&mut provider, &screen, start)?;
    drop(provider);
    let status = child.0.wait()?;
    if !status.success() {
        return Err(io::Error::other(format!("Waypipe client exited: {status}")));
    }
    let traffic = relay.finish()?;
    let mut out = io::stdout().lock();
    report(&screen.borrow().trial, closed, traffic, &mut meta, &mut out)
}

fn report(
    trial: &Trial,
    closed: Instant,
    [sent, received]: [stream::Traffic; 2],
    meta: &mut (impl Read + Write),
    out: &mut impl Write,
) -> io::Result<()> {
    for expected in [received.bytes, sent.bytes] {
        let mut bytes = [0; 8];
        meta.read_exact(&mut bytes)?;
        if expected == 0 || u64::from_le_bytes(bytes) != expected {
            return Err(invalid("Waypipe byte count mismatch"));
        }
    }
    let mut tail = [0; 8];
    meta.read_exact(&mut tail)?;
    let guest_tail = u64::from_le_bytes(tail);
    if guest_tail > 4096 || guest_tail >= sent.bytes || received.tail >= received.bytes {
        return Err(invalid("Waypipe stream ended prematurely"));
    }
    let (Some(prompt), Some(response), Some(typing)) =
        (&trial.prompt, &trial.response, &trial.typing)
    else {
        return Err(invalid("missing Waypipe terminal evidence"));
    };
    if trial.keys != 12 + 4 * ROUNDS as u64
        || trial.sent <= trial.keys
        || !trial.exiting
        || !typing.complete()
        || prompt.evidence.mask == response.evidence.mask
    {
        return Err(invalid("incomplete Waypipe terminal sequence"));
    }
    meta.write_all(&[1])?;
    typing.report(out)?;
    writeln!(
        out,
        "CW_TTY_WAYPIPE frames={} full={} events={} keys={} focus={} prompt_ns={} response_ns={} exit_ns={} sent_bytes={} received_bytes={} total_bytes={} wire_bytes={} host_tail={} guest_tail={} green={} blue={} prompt_pixels={} response_pixels={} prompt_ink={} response_ink={} ink_changed={}",
        trial.frames,
        trial.full,
        trial.events,
        trial.keys,
        trial.sent - trial.keys,
        prompt.elapsed_ns,
        response.elapsed_ns,
        closed.duration_since(response.sent).as_nanos(),
        sent.bytes,
        received.bytes,
        sent.bytes + received.bytes,
        sent.framed + received.framed + 3 * 8 + 1,
        received.tail,
        guest_tail,
        prompt.evidence.background,
        response.evidence.background,
        prompt.evidence.pixels,
        response.evidence.pixels,
        prompt.evidence.ink,
        response.evidence.ink,
        u8::from(prompt.evidence.mask != response.evidence.mask),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{check_samples, frame, marker};
    use std::io::Cursor;

    #[derive(Default)]
    struct Input(Vec<Sample>);

    impl Keyboard for Input {
        fn submit(&mut self, sample: Sample) -> io::Result<()> {
            self.0.push(sample);
            Ok(())
        }
    }

    fn traffic() -> [stream::Traffic; 2] {
        [
            stream::Traffic {
                bytes: 123,
                framed: 135,
                tail: 0,
            },
            stream::Traffic {
                bytes: 456,
                framed: 472,
                tail: 0,
            },
        ]
    }

    #[test]
    fn only_the_next_marker_releases_a_line_and_reporting_requires_both_totals() {
        let start = Instant::now();
        let key = Key::new(4, 1).unwrap();
        let mut input = Input::default();
        let mut screen = Screen::new();
        let green = [6, 154, 78, 255];
        let blue = [164, 101, 52, 255];
        screen.observe(Event::Created(key)).unwrap();
        screen.observe(frame(key, 288, green, 1)).unwrap();
        screen.advance(&mut input, start).unwrap();
        assert_eq!(input.0.len(), 1);
        assert_eq!(input.0[0].event, Edge::Focus(true));
        screen.observe(frame(key, 288, green, 4)).unwrap();
        screen.advance(&mut input, start).unwrap();
        screen.observe(frame(key, 288, green, 4)).unwrap();
        screen.advance(&mut input, start).unwrap();
        assert_eq!(input.0.len(), 9);
        screen.observe(frame(key, 288, blue, 6)).unwrap();
        screen.advance(&mut input, start).unwrap();
        let mut codes = vec![30, 48, 46, 28];
        for n in 1..=128 {
            codes.extend([if n % 2 == 1 { 30 } else { 48 }, 28]);
            screen.observe(marker(key, n - 1)).unwrap();
            screen.advance(&mut input, start).unwrap();
            assert_eq!(input.0.len(), 1 + 2 * codes.len());
            assert!(!screen.trial.exiting);
            screen.observe(marker(key, n)).unwrap();
            screen.advance(&mut input, start).unwrap();
        }
        codes.extend([45, 28]);
        screen.observe(Event::Destroyed(key)).unwrap();
        screen.advance(&mut input, start).unwrap();
        assert_eq!(screen.trial.acked, 0);
        assert!(screen.trial.exiting);
        assert_eq!(input.0.len(), 525);
        for (i, sample) in input.0.iter().enumerate().skip(1) {
            assert_eq!((sample.target, sample.serial), (key, i as u64 + 1));
            assert_eq!(
                sample.event,
                Edge::Key {
                    code: codes[(i - 1) / 2],
                    down: i % 2 == 1,
                    repeat: false,
                }
            );
        }
        let mut out = Vec::new();
        let closed = Instant::now();
        let mut wrong = Cursor::new(vec![0; 16]);
        assert!(report(&screen.trial, closed, traffic(), &mut wrong, &mut out).is_err());
        assert!(out.is_empty());
        let mut meta = Cursor::new(
            [
                456_u64.to_le_bytes(),
                123_u64.to_le_bytes(),
                8_u64.to_le_bytes(),
            ]
            .concat(),
        );
        report(&screen.trial, closed, traffic(), &mut meta, &mut out).unwrap();
        assert_eq!(meta.into_inner()[24..], [1]);
        let output = String::from_utf8(out).unwrap();
        let mut lines = output.lines();
        check_samples(&mut lines);
        let summary = lines.next().unwrap();
        assert!(summary.starts_with("CW_TTY_WAYPIPE "));
        assert!(summary.contains(" keys=524 focus=1 "));
        assert!(
            summary.contains(" sent_bytes=123 received_bytes=456 total_bytes=579 wire_bytes=632 host_tail=0 guest_tail=8 ")
        );
        assert!(summary.ends_with(" ink_changed=1"));
        assert!(!summary.contains("acks=") && !summary.contains("pixel_bytes="));
        assert_eq!(lines.next(), None);
    }
}
