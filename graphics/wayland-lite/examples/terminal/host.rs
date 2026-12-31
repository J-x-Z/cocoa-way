use super::{
    ports::{Display, Input},
    typing::{ROUNDS, Typing},
};
use cocoa_way_core::{
    Buffer, Key, Source,
    input::{Event, Sample},
    raster::{Change, Image, MAX_IMAGE, Receiver},
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    fs::File,
    io::{self, Write},
    os::{fd::AsFd, unix::fs::MetadataExt},
    time::{Duration, Instant},
};

#[path = "waypipe.rs"]
pub(super) mod waypipe;

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

#[derive(Default)]
struct Evidence {
    pixels: usize,
    background: usize,
    ink: usize,
    mask: u64,
}

// Both formats are B,G,R,X/A on this path. A clear alone, a solid block
// cursor, or light window decorations above the terminal are not a prompt.
fn inspect(bytes: &[u8], width: usize, blue: bool) -> Evidence {
    let mut result = Evidence {
        pixels: bytes.len() / 4,
        ..Evidence::default()
    };
    for (y, row) in bytes.as_chunks::<4>().0.chunks_exact(width).enumerate() {
        let (mut background, mut ink, mut runs) = (0, 0, 0);
        let mut mask = 0_u64;
        let mut in_stroke = false;
        for (x, &[b, g, r, _]) in row.iter().enumerate() {
            let (dominant, other) = if blue { (b, g) } else { (g, b) };
            if dominant >= 72 && dominant.saturating_sub(other.max(r)) >= 32 {
                background += 1;
            }
            let light = b.min(g).min(r) >= 120 && b.max(g).max(r) - b.min(g).min(r) < 80;
            if light && background > 0 {
                runs += usize::from(!in_stroke);
                ink += 1;
                mask = mask.rotate_left(7) ^ (y * width + x) as u64;
            }
            in_stroke = light;
        }
        result.background += background;
        if background > width / 2 && runs >= 3 {
            result.ink += ink;
            result.mask = result.mask.rotate_left(11) ^ mask;
        }
    }
    result
}

struct Mark {
    evidence: Evidence,
    elapsed_ns: u128,
    sent: Instant,
}

const CAPTURE_FRAMES: usize = 2 + ROUNDS;

pub(super) struct Capture {
    file: File,
    primary: Option<Key>,
    layout: Option<Buffer>,
    frames: usize,
}

impl Capture {
    pub(super) fn private_file() -> io::Result<Self> {
        // The test script owns this anonymous file. Never open a user path or
        // send pixels over stdout, the console log, or a normal input stream.
        let file = File::from(io::stdin().as_fd().try_clone_to_owned()?);
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 0 || meta.mode() & 0o077 != 0 || meta.len() != 0 {
            return Err(invalid("missing private PTY capture file"));
        }
        Ok(Self::new(file))
    }

    pub(super) fn new(file: File) -> Self {
        Self {
            file,
            primary: None,
            layout: None,
            frames: 0,
        }
    }

    fn push(&mut self, image: &Image) -> io::Result<()> {
        if self.frames >= CAPTURE_FRAMES
            || image.bytes().len() > (1 << 30) / CAPTURE_FRAMES
            || *self.layout.get_or_insert(image.desc) != image.desc
        {
            return Err(invalid("PTY capture size or layout changed"));
        }
        self.file.write_all(image.bytes())?;
        self.frames += 1;
        Ok(())
    }
}

#[derive(Default)]
struct Trial {
    focus: Option<Key>,
    sent: u64,
    keys: u64,
    acked: u64,
    events: u64,
    frames: u64,
    full: u64,
    pending: Option<(Evidence, Instant)>,
    prompt: Option<Mark>,
    response: Option<Mark>,
    typing: Option<Typing>,
    capture: Option<Capture>,
    exiting: bool,
}

trait Keyboard {
    fn submit(&mut self, sample: Sample) -> io::Result<()>;
}

impl Keyboard for Input<'_> {
    fn submit(&mut self, sample: Sample) -> io::Result<()> {
        self.lane.send(self.pipe, 1, &sample.encode())?;
        Ok(())
    }
}

impl Trial {
    fn send(&mut self, input: &mut impl Keyboard, target: Key, event: Event) -> io::Result<()> {
        let serial = self.sent + 1;
        let sample = Sample {
            target,
            serial,
            event,
        };
        input.submit(sample)?;
        self.sent = serial;
        self.keys += u64::from(matches!(event, Event::Key { .. }));
        Ok(())
    }

    fn observe(
        &mut self,
        change: Change,
        rx: &mut Receiver,
        input: &mut Input<'_>,
    ) -> io::Result<()> {
        let seen = Instant::now();
        self.events += 1;
        let mut scanned = None;
        if self.frames < 8 && self.typing.is_none() {
            match change {
                Change::Created(key) => eprintln!("CW_TERM_DEBUG change=created key={key:?}"),
                Change::Toplevel(key) => eprintln!("CW_TERM_DEBUG change=toplevel key={key:?}"),
                Change::Popup(..) => return Err(invalid("unexpected PTY popup")),
                Change::Destroyed(key) => eprintln!("CW_TERM_DEBUG change=destroyed key={key:?}"),
                Change::Updated(c) if c.buffer.is_none() => {
                    eprintln!("CW_TERM_DEBUG change=detach key={:?}", c.surface);
                }
                Change::Updated(c) => {
                    let image = rx
                        .image(c.surface)
                        .ok_or_else(|| invalid("missing SHM image"))?;
                    let green = inspect(image.bytes(), c.pixels.w as usize, false);
                    let blue = inspect(image.bytes(), c.pixels.w as usize, true);
                    eprintln!(
                        "CW_TERM_DEBUG change=updated frame={} key={:?} full={} size={}x{} logical={}x{} pixels={} green={} blue={} green_ink={} blue_ink={} outstanding_acks={}",
                        self.frames + 1,
                        c.surface,
                        c.full,
                        c.pixels.w,
                        c.pixels.h,
                        c.logical.w,
                        c.logical.h,
                        green.pixels,
                        green.background,
                        blue.background,
                        green.ink,
                        blue.ink,
                        self.sent - self.acked
                    );
                    scanned = Some((c.surface, if self.prompt.is_some() { blue } else { green }));
                }
            }
        }
        match change {
            Change::Created(_) => return Ok(()),
            Change::Popup(..) => return Err(invalid("unexpected PTY popup")),
            Change::Toplevel(key) => {
                if let Some(capture) = &mut self.capture
                    && capture.primary.replace(key).is_some()
                {
                    return Err(invalid("unexpected second PTY toplevel"));
                }
                return Ok(());
            }
            Change::Updated(c) if c.buffer.is_some() => {
                self.frames += 1;
                self.full += u64::from(c.full);
            }
            Change::Updated(_) | Change::Destroyed(_) => {
                if self.focus.is_some_and(|key| rx.image(key).is_none()) {
                    self.focus = None;
                    self.pending = None;
                }
            }
        }

        // The legacy wire has no xdg roles. A mapped image necessarily
        // started with FULL: Receiver rejects patches without their base.
        let largest = rx
            .copy_frame(|scene, _| {
                Ok(scene
                    .layers
                    .iter()
                    .filter(|l| l.state.pixels.w > 256 && l.state.pixels.h > 128)
                    .filter(|l| {
                        self.capture
                            .as_ref()
                            .is_none_or(|c| c.primary == Some(l.key))
                    })
                    .max_by_key(|l| l.state.pixels.w * l.state.pixels.h)
                    .map(|l| l.key))
            })
            .map_err(|_| invalid("could not consume raster frame"))?;
        let Some(largest) = largest else {
            return Ok(());
        };
        let Some(key) = largest else {
            self.pending = None;
            return Ok(());
        };
        if self.capture.is_some()
            && (self.pending.is_some()
                || !matches!(change, Change::Updated(c) if c.surface == key && c.buffer.is_some()))
        {
            return Ok(());
        }
        if self.response.is_none() {
            if self.focus != Some(key) {
                self.send(input, key, Event::Focus(true))?;
                self.focus = Some(key);
            } else if !matches!(change, Change::Updated(c) if c.surface == key) {
                return Ok(());
            }
        } else if !self.typing.as_ref().is_some_and(Typing::waiting) {
            return Ok(());
        }
        let image = rx
            .image(key)
            .ok_or_else(|| invalid("missing terminal raster"))?;
        self.raster(key, image.bytes(), image.desc, seen, scanned)?;
        // During typing, raster() is reached only with a pending key. Only
        // decoding its exact next marker clears waiting; cursor blinks do not.
        if let Some(capture) = &mut self.capture
            && (self.pending.is_some()
                || (self.response.is_some() && self.typing.as_ref().is_some_and(|t| !t.waiting())))
        {
            capture.push(image)?;
        }
        Ok(())
    }

    fn raster(
        &mut self,
        key: Key,
        bytes: &[u8],
        desc: Buffer,
        seen: Instant,
        scanned: Option<(Key, Evidence)>,
    ) -> io::Result<()> {
        let width = desc.pixels.w as usize;
        if self.response.is_some() {
            if let Some(typing) = self.typing.as_mut().filter(|t| t.waiting()) {
                if self.focus != Some(key) {
                    return Err(invalid("terminal lost focus during typing"));
                }
                typing.observe(bytes, width, seen)?;
                #[cfg(feature = "preview")]
                if !typing.waiting() {
                    typing.present(key, desc, bytes);
                }
            }
            return Ok(());
        }
        let evidence = match scanned {
            Some((surface, evidence)) if surface == key => evidence,
            _ => inspect(bytes, width, self.prompt.is_some()),
        };
        let ready = evidence.background > evidence.pixels / 2 && evidence.ink >= 16;
        self.pending = ready.then_some((evidence, seen));
        Ok(())
    }

    fn type_line(
        &mut self,
        input: &mut impl Keyboard,
        start: Instant,
        on_blue: impl FnOnce(),
    ) -> io::Result<()> {
        let Some(target) = self.focus else {
            return Ok(());
        };
        if self.exiting {
            return Ok(());
        }
        if self.response.is_none() {
            let Some((evidence, seen)) = self.pending.take() else {
                return Ok(());
            };
            let base = self.prompt.as_ref().map_or(start, |p| p.sent);
            let mark = Mark {
                evidence,
                elapsed_ns: seen.duration_since(base).as_nanos(),
                sent: Instant::now(),
            };
            if self.prompt.is_none() {
                self.prompt = Some(mark);
                return self.keys(input, target, &[30, 48, 46, 28]);
            }
            self.response = Some(mark);
            on_blue();
        }
        if let Some(typing) = &mut self.typing {
            if typing.waiting() || typing.due().is_some_and(|d| d > Instant::now()) {
                return Ok(());
            }
            if let Some(code) = typing.next_key() {
                return self.keys(input, target, &[code, 28]);
            }
        }
        self.exiting = true;
        if let Some(mark) = &mut self.response {
            mark.sent = Instant::now();
        }
        self.keys(input, target, &[45, 28])
    }

    fn keys(&mut self, input: &mut impl Keyboard, target: Key, codes: &[u16]) -> io::Result<()> {
        for &code in codes {
            for down in [true, false] {
                self.send(
                    input,
                    target,
                    Event::Key {
                        code,
                        down,
                        repeat: false,
                    },
                )?;
            }
        }
        Ok(())
    }

    fn feedback(&mut self, input: &mut Input<'_>) -> io::Result<Option<u64>> {
        let mut bytes = [0; 8];
        let msg = input.lane.receive(input.pipe, &mut bytes)?;
        let value = u64::from_le_bytes(bytes);
        match (msg.kind, msg.length) {
            (2, 8) if value == self.acked + 1 && value <= self.sent => {
                self.acked = value;
                Ok(None)
            }
            // Exit can win the race with the very last Enter release, never
            // with the press. Keep the actual ACK count in the report.
            (3, 8) if self.exiting && self.sent - self.acked <= 1 && value >= self.events => {
                Ok(Some(value))
            }
            _ => Err(invalid("unexpected input ACK or premature terminal exit")),
        }
    }
}

enum Ready {
    Ack,
    Display,
    Stimulus,
}

fn input_ready(meta: &File, input: &File, trial: &Trial, drain: Option<u64>) -> io::Result<Ready> {
    let mut fds = [
        PollFd::new(input, PollFlags::IN),
        PollFd::new(meta, PollFlags::IN),
    ];
    let active = if drain.is_some() {
        &mut fds[1..]
    } else {
        &mut fds[..]
    };
    let due = trial
        .typing
        .as_ref()
        .and_then(Typing::due)
        .filter(|_| drain.is_none() && trial.acked == trial.sent);
    let deadline = due.unwrap_or_else(|| Instant::now() + Duration::from_secs(6));
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let timeout = Timespec {
            tv_sec: left.as_secs() as _,
            tv_nsec: left.subsec_nanos() as _,
        };
        match poll(active, Some(&timeout)) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(0) if due.is_some() => return Ok(Ready::Stimulus),
            Ok(0) => {
                let stage = if drain.is_some() {
                    "drain"
                } else if trial.exiting {
                    "exit"
                } else if trial.response.is_some() {
                    "typing"
                } else if trial.prompt.is_some() {
                    "blue"
                } else {
                    "green"
                };
                eprintln!(
                    "CW_TERM_TIMEOUT stage={stage} frames={} events={} remaining={} focus={:?} sent={} acks={} outstanding_acks={} evidence_pending={} markers={:?}",
                    trial.frames,
                    trial.events,
                    drain.unwrap_or_default(),
                    trial.focus,
                    trial.sent,
                    trial.acked,
                    trial.sent - trial.acked,
                    trial.pending.is_some(),
                    trial.typing.as_ref().map(Typing::received)
                );
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "terminal ports idle for 6s",
                ));
            }
            Ok(_) if drain.is_none() && !active[0].revents().is_empty() => return Ok(Ready::Ack),
            Ok(_) => return Ok(Ready::Display),
        }
    }
}

pub fn run(
    mut display: Display<'_>,
    mut input: Input<'_>,
    meta: &File,
    typed: bool,
    capture: Option<Capture>,
    out: &mut impl io::Write,
) -> io::Result<()> {
    let start = Instant::now();
    let mut rx =
        Receiver::new(display.session(), MAX_IMAGE).map_err(|_| invalid("invalid session"))?;
    let mut trial = Trial {
        typing: typed.then(Typing::new),
        capture,
        ..Trial::default()
    };
    let mut startup = None;
    let mut last_reply = None;
    let (events, closed) = loop {
        match input_ready(meta, input.pipe, &trial, None)? {
            Ready::Stimulus => {}
            Ready::Ack => {
                if let Some(events) = trial.feedback(&mut input)? {
                    break (events, Instant::now());
                }
            }
            Ready::Display => {
                let change = display.receive(&mut rx, Source::Wayland, |change, _| Ok(change))?;
                trial.observe(change, &mut rx, &mut input)?;
                // The final key ACK may trail marker 128. Do not count any
                // intervening repaint as part of the measured typing rounds.
                if last_reply.is_none() && trial.typing.as_ref().is_some_and(Typing::complete) {
                    last_reply = Some(display.counts()[1].1.bytes);
                }
            }
        }
        if trial.sent == trial.acked {
            trial.type_line(&mut input, start, || {
                if typed {
                    startup = Some(display.counts()[1].1.bytes);
                }
            })?;
        }
    };
    // Kind 3 is sent before the guest joins its graphics worker. Return
    // credits for exactly the remaining events, without waiting for EOF.
    while trial.events < events {
        input_ready(meta, input.pipe, &trial, Some(events - trial.events))?;
        let change = display.receive(&mut rx, Source::Wayland, |change, _| Ok(change))?;
        trial.observe(change, &mut rx, &mut input)?;
    }
    let (Some(prompt), Some(response)) = (trial.prompt, trial.response) else {
        return Err(invalid("missing terminal evidence"));
    };
    if let Some(capture) = trial.capture {
        let size = capture
            .layout
            .ok_or_else(|| invalid("missing PTY capture"))?
            .pixels;
        if capture.frames != CAPTURE_FRAMES
            || !trial.typing.is_some_and(|t| t.complete())
            || prompt.evidence.mask == response.evidence.mask
            || trial.keys != 12 + 4 * ROUNDS as u64
        {
            return Err(invalid("incomplete PTY capture"));
        }
        return writeln!(
            out,
            "CW_PTY_CAPTURE {} {} {} {}",
            size.w, size.h, capture.frames, ROUNDS
        );
    }
    // Pixel lane bytes include CWT1 headers. Times end at host observations,
    // not at an input ACK, presentation callback, or physical scanout.
    let [_, (_, pixels)] = display.counts();
    let traffic = if let Some(t) = trial.typing {
        let (Some(first), Some(last)) = (startup, last_reply) else {
            return Err(invalid("missing typing traffic boundaries"));
        };
        t.report(out)?;
        Some((first, last - first, pixels.bytes - last))
    } else {
        None
    };
    writeln!(
        out,
        "CW_TERM frames={} full={} events={events} keys={} focus={} acks={} prompt_ns={} response_ns={} exit_ns={} pixel_bytes={} green={} blue={} prompt_pixels={} response_pixels={} prompt_ink={} response_ink={} ink_changed={}",
        trial.frames,
        trial.full,
        trial.keys,
        trial.sent - trial.keys,
        trial.acked,
        prompt.elapsed_ns,
        response.elapsed_ns,
        closed.duration_since(response.sent).as_nanos(),
        pixels.bytes,
        prompt.evidence.background,
        response.evidence.background,
        prompt.evidence.pixels,
        response.evidence.pixels,
        prompt.evidence.ink,
        response.evidence.ink,
        u8::from(prompt.evidence.mask != response.evidence.mask),
    )?;
    if let Some((startup, rounds, ending)) = traffic {
        writeln!(out, "CW_PTY_TRAFFIC {startup} {rounds} {ending}")?;
        // Each side exchanges one 24-byte CWT1 Hello before binding lanes.
        let wire = 2 * 24
            + display
                .counts()
                .into_iter()
                .chain([input.lane.counts()])
                .map(|(sent, received)| sent.bytes + received.bytes)
                .sum::<u64>();
        writeln!(out, "CW_PTY_WIRE {wire}")?;
    }
    Ok(())
}
