//! Wayland dispatch and input run together to preserve seat state. The only
//! thread that can block on a graphics ACK owns the graphics writer.
use super::{Options, Port, clipboard::Clipboard, invalid, pointer::Feedback, stage};
use cocoa_way_core::{
    Key,
    frame_clock::FrameClock,
    input::{RelativePair, Sample, WindowRequest},
    raster::Channel,
    transport::{Lane, Link, Stream},
};
use cocoa_wayland_lite::{Event, Provider, Turn, forward};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::{FdFlags, fcntl_setfd},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs::File,
    io::{self, ErrorKind, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    process::{Child, Command, ExitStatus},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

// Keep ownership until a child is reaped, including on a missing host or
// broken application protocol. Never signal an unrelated process or group.
struct Client(Child);

enum Launch {
    Inherited(UnixStream),
    #[cfg(all(feature = "app-slot", target_os = "linux"))]
    Registered(Client),
}

#[cfg(all(feature = "app-slot", target_os = "linux"))]
#[path = "wine_display.rs"]
mod wine_display;

impl Client {
    fn spawn(
        options: &Options,
        endpoint: UnixStream,
        path: Option<&std::path::Path>,
    ) -> io::Result<Self> {
        let mut cmd = Command::new(&options.program);
        cmd.args(&options.args)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("CW_PRIMARY_FD");
        if let Some(path) = path {
            cmd.env("WAYLAND_DISPLAY", path)
                .env("CW_PRIMARY_FD", endpoint.as_raw_fd().to_string());
        } else {
            cmd.env("WAYLAND_SOCKET", endpoint.as_raw_fd().to_string());
            // Some toolkits select the backend before reading WAYLAND_SOCKET.
            #[cfg(target_os = "linux")]
            cmd.env(
                "WAYLAND_DISPLAY",
                format!("/proc/self/fd/{}", endpoint.as_raw_fd()),
            );
        }
        // SAFETY: this hook only runs fcntl (async-signal-safe) before exec.
        // The socket remains CLOEXEC in the parent. It isn't used as stdin.
        unsafe {
            cmd.pre_exec(move || {
                fcntl_setfd(&endpoint, FdFlags::empty())?;
                Ok(())
            });
        }
        #[cfg(all(
            target_os = "linux",
            feature = "panel-keymap",
            not(feature = "game-session")
        ))]
        if let Some(offer) = &options.offer {
            offer.bind(&mut cmd)?;
        }
        cmd.spawn().map(Self)
    }

    fn request_stop(&mut self) -> io::Result<()> {
        // Only our unreaped supervisor, never a PID supplied by the peer.
        // Its EXIT trap owns the Wine runner and trace reader.
        use rustix::process::{Pid, Signal, kill_process};
        if self.0.try_wait()?.is_none()
            && let Err(e) = kill_process(Pid::from_child(&self.0), Signal::TERM)
            && e != rustix::io::Errno::SRCH
        {
            return Err(e.into());
        }
        Ok(())
    }

    fn reap(&mut self) -> io::Result<ExitStatus> {
        // Disconnection need not imply exit. Only bound this shutdown grace,
        // never wake an idle application to check whether it is still alive.
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(status) = self.0.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= end {
                return Err(io::Error::new(
                    ErrorKind::TimedOut,
                    "client did not exit after closing Wayland",
                ));
            }
            thread::sleep(Duration::from_millis(8));
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        if self.0.try_wait().is_ok_and(|s| s.is_none()) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

// The viewer uses the US mask for both Alt keys. The other embedded maps
// assign Left Alt to Mod1 and Right Alt (ISO_Level3_Shift) to Mod5.
#[derive(Clone, Copy, Default)]
struct AltGr {
    masks: [u32; 4],
}

impl AltGr {
    fn for_map(map: Option<&super::Keymap>) -> Option<Self> {
        match map {
            Some(super::Keymap::Panel(layout)) if *layout != super::Layout::Us => {
                Some(Self::default())
            }
            _ => None,
        }
    }

    fn translate(
        &mut self,
        event: cocoa_way_core::input::Event,
        supplied: Option<[u32; 4]>,
    ) -> Option<[u32; 4]> {
        use cocoa_way_core::input::Event::{Focus, Key};
        const ALT: u32 = 1 << 3;
        const LEVEL3: u32 = 1 << 7;
        let mut held = self.masks[0] & (ALT | LEVEL3);
        match event {
            Focus(active) => {
                self.masks = [0; 4];
                if !active || supplied.is_none() {
                    return supplied;
                }
                held = 0;
            }
            Key { code, down, repeat } => {
                let bit = match code {
                    56 => ALT,
                    100 => LEVEL3,
                    _ => 0,
                };
                if !repeat {
                    held = if down { held | bit } else { held & !bit };
                }
            }
            _ => return supplied,
        }
        let mut masks = supplied.unwrap_or(self.masks);
        masks[0] = (masks[0] & !(ALT | LEVEL3)) | held;
        self.masks = masks;
        Some(masks)
    }
}

fn input_event(
    pipe: &mut Port,
    lane: &mut Stream,
    provider: &mut Provider,
    socket: &UnixStream,
    link: Link,
    previous: u64,
    altgr: &mut Option<AltGr>,
) -> io::Result<(u64, bool)> {
    let mut data = [0u8; 48];
    let message = lane.receive(pipe, &mut data).map_err(stage("read input"))?;
    // The wire serial advances on explicit rejection, too. A late event
    // must not be retried if the application binds a new device afterwards.
    let serial = u64::from_le_bytes(data[..8].try_into().unwrap());
    if serial <= previous {
        return Err(invalid("stale bridge serial"));
    }
    let bytes = data[..32].try_into().unwrap();
    let sample = || Sample::decode(bytes).map_err(|_| invalid("invalid input sample"));
    let mut next = *altgr;
    let mut deliver = |sample: Sample, masks| {
        let masks = match &mut next {
            Some(state) => state.translate(sample.event, masks),
            None => masks,
        };
        match masks {
            Some([a, b, c, d]) => provider.input_with_modifiers(sample, a, b, c, d),
            None => provider.input(sample),
        }
    };
    let result = match (message.kind, message.length) {
        (1, 32) => deliver(sample()?, None),
        (RelativePair::KIND, RelativePair::LEN) if link.relative_pair() => {
            let (sample, pair) = RelativePair::decode(data.first_chunk().unwrap())
                .map_err(|_| invalid("invalid relative pair"))?;
            provider.input_relative_pair(sample, pair)
        }
        (kind, 32)
            if link.window_actions()
                && (kind == WindowRequest::KIND
                    || (cfg!(feature = "game-session")
                        && link.managed_game()
                        && kind == cocoa_way_core::transport::GAME_STOP)) =>
        {
            use cocoa_way_core::input::WindowAction;
            let req =
                WindowRequest::decode(bytes).map_err(|_| invalid("invalid window request"))?;
            if kind == cocoa_way_core::transport::GAME_STOP
                && (!link.window_state() || req.action != WindowAction::Close)
            {
                return Err(invalid("invalid game stop"));
            }
            if matches!(req.action, WindowAction::Configure(..)) && !link.window_state() {
                return Err(invalid("window state not negotiated"));
            }
            provider.window_request(req)
        }
        (4, 48) => {
            let masks = data[32..]
                .as_chunks::<4>()
                .0
                .first_chunk::<4>()
                .unwrap()
                .map(u32::from_le_bytes);
            deliver(sample()?, Some(masks))
        }
        _ => return Err(invalid("unsupported bridge input")),
    };
    let status = match result {
        Err(e)
            if link.window_actions()
                && matches!(
                    e.kind(),
                    ErrorKind::NotConnected
                        | ErrorKind::Unsupported
                        | ErrorKind::InvalidInput
                        | ErrorKind::NotFound
                ) =>
        {
            WindowRequest::REJECTED
        }
        Err(e) => {
            flush_blocked(socket, provider, e)?;
            2
        }
        Ok(()) => 2,
    };
    // A successful flush retry completed an already-applied edge. Rejected
    // input (including a stale focus) must not affect the next key.
    if status != WindowRequest::REJECTED {
        *altgr = next;
    }
    lane.send(pipe, status, &data[..8])
        .map_err(stage("acknowledge input"))?;
    Ok((
        serial,
        status == 2 && message.kind == cocoa_way_core::transport::GAME_STOP,
    ))
}

// Guest-only worker -> Wayland loop: key (u64, u32) + unchanged snapshot.
const CREDIT_BYTES: usize = 13;

fn credit_key(event: &Event) -> Option<Key> {
    match event {
        Event::Attached(image) => Some(image.key),
        Event::Compared(image) => Some(image.key()),
        Event::Geometry { key, .. } => Some(*key),
        _ => None,
    }
}

// Lab only. Match the isolated Vulkan layer's CLOCK_MONOTONIC, not a
// host timestamp. Record no keycodes, modifiers, window names or pixels.
#[cfg(feature = "app-slot")]
#[derive(Default)]
struct Timing {
    ready: RefCell<Vec<(u64, u64)>>,
    applied: RefCell<Vec<(u64, u64)>>,
}

#[cfg(feature = "app-slot")]
impl Timing {
    fn record(series: &RefCell<Vec<(u64, u64)>>, serial: u64) {
        let mut v = series.borrow_mut();
        if v.len() < 1024 {
            let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
            v.push((serial, (t.tv_sec as u64) * 1_000_000_000 + t.tv_nsec as u64));
        }
    }

    fn write(&self, mut output: impl Write) -> io::Result<()> {
        for (name, series) in [("IMAGE", &self.ready), ("INPUT", &self.applied)] {
            for chunk in series.borrow().chunks(8) {
                write!(output, "CW_GUEST_{name}")?;
                for (i, t) in chunk {
                    write!(output, " {i}:{t}")?;
                }
                writeln!(output)?;
            }
        }
        Ok(())
    }
}

struct Sink {
    sender: forward::Outbox,
    #[cfg(feature = "app-slot")]
    timing: Option<Rc<Timing>>,
    // Index only potential cursors. A version is the ordinal in the exact
    // stream consumed by forward::Sender, including lifecycle records.
    versions: Option<RefCell<BTreeMap<Key, u64>>>,
    events: Cell<u64>,
    #[cfg(feature = "layer-lease")]
    leased: Cell<(u64, u64)>,
    outstanding: RefCell<BTreeMap<Key, usize>>,
    failure: RefCell<Option<io::Error>>,
}

impl Sink {
    fn new(sender: forward::Outbox) -> Self {
        Self {
            sender,
            #[cfg(feature = "app-slot")]
            timing: None,
            versions: None,
            events: Cell::new(0),
            #[cfg(feature = "layer-lease")]
            leased: Cell::default(),
            outstanding: RefCell::default(),
            failure: RefCell::default(),
        }
    }

    fn version(&self, key: Key) -> u64 {
        self.versions
            .as_ref()
            .and_then(|map| map.borrow().get(&key).copied())
            .unwrap_or(0)
    }

    fn push(&self, event: Event) {
        let key = credit_key(&event);
        #[cfg(feature = "app-slot")]
        if let Some(timing) = &self.timing
            && key.is_some()
        {
            Timing::record(&timing.ready, self.events.get() + 1);
        }
        let mut distinct = false;
        if let Some(versions) = &self.versions {
            let mut map = versions.borrow_mut();
            match &event {
                Event::Created(k) => {
                    map.insert(*k, 0);
                }
                Event::Toplevel(k) | Event::Popup { key: k, .. } | Event::Destroyed(k) => {
                    map.remove(k);
                }
                _ => {
                    let change = if let Event::Detached(k) = &event {
                        Some(*k)
                    } else {
                        key
                    };
                    if let Some(k) = change
                        && let Some(v) = map.get_mut(&k)
                    {
                        *v = self.events.get() + 1;
                        distinct = true;
                    }
                }
            }
        }
        #[cfg(feature = "layer-lease")]
        if let Event::Attached(f) = &event
            && f.pixels.shared()
        {
            let (n, bytes) = self.leased.get();
            self.leased.set((n + 1, bytes + f.pixels.len() as u64));
        }
        let accepted = if distinct {
            self.sender.enqueue_distinct(event)
        } else {
            self.sender.enqueue(event)
        };
        match accepted {
            Ok(true) => {
                self.events.set(self.events.get() + 1);
                if let Some(key) = key {
                    *self.outstanding.borrow_mut().entry(key).or_default() += 1;
                }
            }
            Ok(false) => (),
            Err(e) => {
                // Later callbacks in this turn may only see the closed mailbox.
                self.failure.borrow_mut().get_or_insert(e);
            }
        }
    }

    fn check(&self) -> Result<(), DispatchError> {
        match self.failure.take() {
            Some(e) => Err(DispatchError::Mailbox(e)),
            None => Ok(()),
        }
    }

    fn available(&self, key: Key) -> bool {
        !self.outstanding.borrow().contains_key(&key)
    }

    // A stale credit must not release the callback of a newer queued buffer.
    fn acknowledge(&self, key: Key) -> io::Result<bool> {
        let mut pending = self.outstanding.borrow_mut();
        let count = pending
            .get_mut(&key)
            .ok_or_else(|| invalid("unexpected frame credit"))?;
        *count -= 1;
        if *count == 0 {
            pending.remove(&key);
            return Ok(true);
        }
        Ok(false)
    }
}

// State changes have already been applied. Retrying the input or a frame
// callback here would duplicate it. Only retry flushing that one Unix stream.
fn flush_blocked(socket: &UnixStream, provider: &mut Provider, e: io::Error) -> io::Result<()> {
    if e.kind() != ErrorKind::WouldBlock {
        return Err(e);
    }
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let Some(left) = end.checked_duration_since(Instant::now()) else {
            return Err(ErrorKind::TimedOut.into());
        };
        let mut fds = [PollFd::new(socket, PollFlags::OUT)];
        match poll(&mut fds, Some(&Timespec::try_from(left).unwrap())) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(0) => return Err(ErrorKind::TimedOut.into()),
            Ok(_) if !fds[0].revents().contains(PollFlags::OUT) => {
                return Err(ErrorKind::BrokenPipe.into());
            }
            Ok(_) => {}
        }
        match provider.flush_peer() {
            Err(error) if error.kind() == ErrorKind::WouldBlock => continue,
            result => return result,
        }
    }
}

struct SeatPort {
    input: Port,
    lane: Stream,
    altgr: Option<AltGr>,
    feedback: Option<Feedback>,
    clipboard: Option<Clipboard>,
    link: Link,
}

enum DispatchError {
    Other(io::Error),
    Mailbox(io::Error),
    Credit(io::Error),
}

impl From<io::Error> for DispatchError {
    fn from(e: io::Error) -> Self {
        Self::Other(e)
    }
}

impl DispatchError {
    // Only these two local endpoints belong to the graphics worker. Matching
    // the kind alone would misattribute input, client or exit-lane errors.
    fn worker_closed(&self) -> bool {
        matches!(self, Self::Mailbox(e) if e.kind() == ErrorKind::BrokenPipe)
            || matches!(self, Self::Credit(e) if e.kind() == ErrorKind::UnexpectedEof)
    }

    fn diagnostic(self) -> io::Error {
        match self {
            Self::Other(e) => stage("Wayland dispatch")(e),
            Self::Mailbox(e) => stage("graphics mailbox")(e),
            Self::Credit(e) => stage("frame credit")(e),
        }
    }
}

enum End {
    Disconnected,
    OwnerStop,
}

fn dispatch(
    provider: &mut Provider,
    seat: &mut SeatPort,
    credit: &mut UnixStream,
    sink: &Sink,
    socket: &UnixStream,
    refresh: Option<u32>,
    panel_clock: bool,
) -> Result<End, DispatchError> {
    let SeatPort {
        input,
        lane,
        altgr,
        feedback,
        clipboard,
        link,
    } = seat;
    let mut applied = 0;
    let mut more = false;
    let mut first = Some(Instant::now() + Duration::from_secs(15));
    let mut stop: Option<Instant> = None;
    let mut clock = FrameClock::new(refresh);
    let mut due: Option<Instant> = None;
    loop {
        if stop.is_some_and(|deadline| deadline <= Instant::now()) {
            return Ok(End::OwnerStop);
        }
        // Wine can keep committing callback-only subsurfaces while closing.
        // A mapped callback always has a credit or a clock tick pending. Wait
        // for either before draining another burst, even if the tick is still
        // in the future. Keep input live and preserve Turn::More for later.
        let hold = link.managed_game() && provider.waiting_frames().next().is_some();
        let mut fds = [
            if hold {
                PollFd::new(&*credit, PollFlags::IN)
            } else {
                PollFd::new(&*provider, PollFlags::IN)
            },
            PollFd::new(&*input, PollFlags::IN),
            PollFd::new(&*credit, PollFlags::IN),
            clipboard
                .as_ref()
                .map_or_else(|| PollFd::new(&*credit, PollFlags::IN), |c| c.watch(socket)),
        ];
        let timeout =
            if more && !hold {
                Some(Timespec::default())
            } else {
                first.or(due).into_iter().chain(stop).min().map(|t| {
                    Timespec::try_from(t.saturating_duration_since(Instant::now())).unwrap()
                })
            };
        let count = 3 + usize::from(clipboard.is_some());
        match poll(&mut fds[..count], timeout.as_ref()) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(io::Error::from(error).into()),
            Ok(_) => {}
        }
        let [app, events, ack, text] = fds.map(|fd| !fd.revents().is_empty());
        if !app && first.is_some_and(|t| t <= Instant::now()) {
            return Err(
                io::Error::new(ErrorKind::TimedOut, "client never used WAYLAND_SOCKET").into(),
            );
        }
        if events {
            let (serial, cancel) =
                input_event(input, lane, provider, socket, *link, applied, altgr)
                    .map_err(stage("apply input"))?;
            applied = serial;
            if cancel && stop.is_none() {
                // Only a managed host STOP on a current target can arm this.
                // An ordinary xdg close may be ignored or vetoed by the app.
                stop = Some(Instant::now() + Duration::from_secs(1));
            }
            #[cfg(feature = "app-slot")]
            if let Some(timing) = &sink.timing {
                Timing::record(&timing.applied, applied);
            }
            if let Some(feedback) = feedback {
                feedback.observe(provider, applied, |key| sink.version(key))?;
            }
        }
        let dispatched = !hold && (app || more);
        if dispatched {
            first = None;
            let turn = match provider.dispatch() {
                Ok(turn) => turn,
                Err(e) => {
                    flush_blocked(socket, provider, e)?;
                    Turn::More
                }
            };
            sink.check()?;
            more = match turn {
                Turn::Idle => false,
                Turn::More => true,
                Turn::Disconnected => {
                    return Ok(if stop.is_some() {
                        End::OwnerStop
                    } else {
                        End::Disconnected
                    });
                }
                Turn::ProtocolError => {
                    let detail = provider.protocol_error().unwrap_or("unknown reason");
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("client Wayland protocol error: {detail}"),
                    )
                    .into());
                }
            };
            if let Some(feedback) = feedback {
                feedback.observe(provider, applied, |key| sink.version(key))?;
            }
        }
        if text
            && let Some(c) = clipboard
            && c.dispatch(provider).is_err()
        {
            // Independent optional lane. A broken clipboard must not tear down
            // a running application or leave a hung-up FD in the poll set.
            *clipboard = None;
        }
        if ack {
            let mut data = [0u8; CREDIT_BYTES];
            credit
                .read_exact(&mut data)
                .map_err(DispatchError::Credit)?;
            let key = Key {
                id: u64::from_le_bytes(data[..8].try_into().unwrap()),
                generation: u32::from_le_bytes(data[8..12].try_into().unwrap()),
            };
            // A credit releases the transfer slot, not a presented frame.
            // With --paced, only the demand-driven display tick below pulses
            // callbacks. Buffer release and the input lane stay independent.
            if sink.acknowledge(key)?
                && !panel_clock
                && !(data[12] == 1 && provider.can_pace_repeat(key))
                && let Err(e) = provider.frame_ready(key)
            {
                flush_blocked(socket, provider, e)?;
            }
        }
        // wl_surface.frame + commit need not change any pixels. In this case
        // no host ACK will arrive. Only arm a tick for unblocked callbacks.
        let now = Instant::now();
        let tick = due.is_some_and(|t| t <= now);
        if tick {
            let keys: Vec<_> = provider
                .waiting_frames()
                .filter(|k| sink.available(*k))
                .collect();
            for key in keys {
                if let Err(e) = provider.frame_ready(key) {
                    flush_blocked(socket, provider, e)?;
                }
            }
            clock.record_frame_started(now);
        }
        if dispatched || tick || ack {
            let waiting = provider.waiting_frames().any(|k| sink.available(k));
            due = clock.next_due(now, waiting);
        }
    }
}

fn send(
    mut writer: forward::Sender<Port, Port>,
    events: forward::Inbox,
    mut credits: UnixStream,
    panel_mode: bool,
) -> io::Result<()> {
    for event in events {
        let key = credit_key(&event);
        let repeated = writer
            .forward_for_credit(event)
            .map_err(stage("forward graphics"))?;
        if let Some(key) = key {
            let mut data = [0u8; CREDIT_BYTES];
            data[..8].copy_from_slice(&key.id.to_le_bytes());
            data[8..12].copy_from_slice(&key.generation.to_le_bytes());
            data[12] = u8::from(panel_mode && repeated);
            credits
                .write_all(&data)
                .map_err(stage("send frame credit"))?;
        }
    }
    Ok(())
}

fn combine(first: io::Result<()>, second: io::Result<()>) -> io::Result<()> {
    match (first, second) {
        (Err(primary), Err(secondary)) => Err(io::Error::new(
            primary.kind(),
            format!("{primary}; also: {secondary}"),
        )),
        (first, second) => first.and(second),
    }
}

fn finish(
    outcome: Result<(), DispatchError>,
    shutdown: io::Result<()>,
    sent: io::Result<()>,
) -> io::Result<()> {
    let worker_closed = outcome.as_ref().is_err_and(DispatchError::worker_closed);
    let local = combine(outcome.map_err(DispatchError::diagnostic), shutdown);
    if worker_closed {
        combine(sent, local)
    } else {
        combine(local, sent)
    }
}

pub fn run(
    options: Options,
    keymap: Option<File>,
    link: Link,
    control: Port,
    input: Port,
    graphics: Port,
    [cursor, clipboard]: [Option<Port>; 2],
) -> io::Result<std::process::ExitCode> {
    if clipboard.is_some() != options.device.text()
        || options.device.text() != link.supports(Lane::Clipboard)
        || options.device.png() != link.clipboard_png()
    {
        return Err(invalid("clipboard port does not match session options"));
    }
    if cursor.is_some() != options.pointer {
        return Err(invalid("cursor port does not match session options"));
    }
    let display = Channel::new(link, control.for_frame_acks(), graphics)
        .map_err(|_| invalid("missing display lane"))?;
    #[cfg(feature = "app-slot")]
    let display = match options.slot.take() {
        Some(slot) => display.with_slot(slot),
        None => display,
    };
    let lane = link
        .bind(Lane::Input)
        .map_err(|_| invalid("missing input lane"))?;
    let (server, client) = UnixStream::pair()?;
    #[cfg(all(feature = "app-slot", target_os = "linux"))]
    let (server, client, _display) = if options.private_display {
        let (primary, child, display) =
            wine_display::start(&options, server, client, keymap.as_ref())?;
        (primary, Launch::Registered(child), Some(display))
    } else {
        (server, Launch::Inherited(client), None)
    };
    #[cfg(not(all(feature = "app-slot", target_os = "linux")))]
    let client = Launch::Inherited(client);
    let stats = options.stats.then(forward::CaptureStats::default);
    let (sender, events) = stats
        .clone()
        .map_or_else(forward::queue, forward::profiled_queue);
    let mut sink = Sink::new(sender);
    #[cfg(feature = "app-slot")]
    if options.stats
        && options.program == std::path::Path::new("/usr/bin/vkcube")
        && std::env::var_os("CW_APP_TRACE").is_some_and(|s| s == "1")
    {
        sink.timing = Some(Rc::default());
    }
    sink.versions = link.cursor_images().then(RefCell::default);
    let sink = Rc::new(sink);
    let monitor = server.try_clone()?;
    let gate = Rc::clone(&sink);
    let submit = Rc::clone(&sink);
    let mut provider = Provider::incremental(
        server,
        move |key, d| gate.sender.can_merge(key, d),
        move |event| submit.push(event),
    )?;
    provider.pace_frames()?;
    if link.window_actions() {
        provider.enable_window_focus()?;
        if cfg!(target_os = "linux") && options.source == super::Source::Virtio {
            provider.enable_toplevel_activation()?;
        }
    }
    if link.toplevels() {
        provider.enable_toplevel_events()?;
        if super::APPLICATION_KIT
            && matches!(
                options.device,
                super::Device::Panel | super::Device::PanelClipboard
            )
            && link.window_actions()
        {
            provider.enable_server_decorations()?;
        }
    }
    if link.popups() {
        provider.enable_popups()?;
    }
    if options.subsurfaces {
        provider.enable_subsurfaces()?;
    }
    if let Some(output) = options.output {
        provider.enable_output(output)?;
    }
    if let Some(scale) = options.viewport_scale {
        provider.enable_viewports(scale)?;
    }
    if let Some(map) = keymap {
        provider.enable_keyboard(map, 25, 400)?;
        provider.enable_data_device()?;
    }

    let mut seat = SeatPort {
        input,
        lane,
        altgr: AltGr::for_map(options.keymap.as_ref()),
        link,
        clipboard: clipboard
            .map(|port| Clipboard::start(link, port))
            .transpose()?,
        feedback: cursor
            .map(|port| Feedback::start(link, port, &mut provider))
            .transpose()?,
    };
    let (mut ready, pulse) = UnixStream::pair()?;
    pulse.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut app = match client {
        Launch::Inherited(endpoint) => Client::spawn(&options, endpoint, None)?,
        #[cfg(all(feature = "app-slot", target_os = "linux"))]
        Launch::Registered(child) => child,
    };
    let writer = forward::Sender::new(display, true);
    let writer = match options.rows {
        super::Rows::All => writer,
        super::Rows::Diff => writer.with_row_diff(),
        super::Rows::Reuse => writer.with_row_reuse(&mut provider),
        super::Rows::Rect => writer.with_row_reuse(&mut provider).with_rect_diff(),
        super::Rows::Regions => writer.with_row_reuse(&mut provider).with_regions(),
        super::Rows::Fused => {
            let feedback = Rc::clone(&sink);
            writer.with_fused(&mut provider, move |key| feedback.available(key))
        }
    };
    let writer = match &stats {
        None => writer,
        Some(s) => writer.with_stats(&mut provider, s.clone()),
    };
    let worker = thread::Builder::new()
        .name("cw-surface".into())
        .spawn(move || send(writer, events, pulse, link.output_mode()))?;
    let outcome = dispatch(
        &mut provider,
        &mut seat,
        &mut ready,
        &sink,
        &monitor,
        options.output.map(|m| m.refresh_millihz),
        options.panel_clock,
    );
    let cancelled = matches!(outcome, Ok(End::OwnerStop));
    let outcome = outcome.and_then(|_| {
        if cancelled {
            app.request_stop()?;
        }
        Ok(())
    });
    drop(monitor);
    drop(provider);
    let emitted = sink.events.get();
    #[cfg(feature = "layer-lease")]
    {
        let (frames, bytes) = sink.leased.get();
        eprintln!(
            "CW_LAYER_LEASE frames={frames} bytes={bytes} aether={}",
            cocoa_way_kernels::coverage::AETHER
        );
    }
    #[cfg(feature = "app-slot")]
    let timing = sink.timing.clone();
    drop(sink);
    // Exit notification travels on the input lane *before* draining pending
    // pixels. A host holding the last credit may need this to release it.
    let closed = if outcome.is_ok() {
        app.reap().and_then(|status| {
            if !cancelled && !status.success() {
                return Err(io::Error::other(format!("client exited with {status}")));
            }
            let notice = if cancelled {
                cocoa_way_core::transport::GAME_STOPPED
            } else {
                3
            };
            seat.lane
                .send(&mut seat.input, notice, &emitted.to_le_bytes())
                .map_err(stage("send exit"))
                .map(|_| ())
        })
    } else {
        Ok(())
    };
    drop(app);
    let sent = worker
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("graphics worker failed")));
    let cursor = seat
        .feedback
        .map_or(Ok(()), Feedback::finish)
        .map_err(stage("cursor"));
    finish(outcome, combine(closed, cursor), sent)?;
    #[cfg(feature = "app-slot")]
    if let Some(timing) = timing {
        timing.write(io::stderr().lock())?;
    }
    if let Some(stats) = stats {
        stats.write(io::stderr().lock())?;
    }
    Ok(if cancelled {
        std::process::ExitCode::from(130)
    } else {
        std::process::ExitCode::SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cocoa_wayland_lite::{Frame, PixelFormat};

    fn attach(key: Key) -> Event {
        Event::Attached(Frame {
            key,
            surface_id: key.id as u32,
            width: 1,
            height: 1,
            scale: 1,
            viewport: None,
            transform: Default::default(),
            offset: (0, 0),
            format: PixelFormat::Xrgb8888,
            damage: None,
            packed_damage: false,
            pixels: vec![0; 4].into(),
        })
    }

    #[test]
    fn graphics_failure_keeps_its_origin_after_mailbox_closure() {
        use cocoa_way_core::transport::{Hello, LIVE};

        let hello = Hello {
            session: 3,
            lanes: LIVE,
            required: LIVE,
            max_chunk: 16384,
        };
        let link = hello.agree(hello).unwrap();
        let port = || {
            let (local, peer) = UnixStream::pair().unwrap();
            let file = File::from(std::os::fd::OwnedFd::from(local));
            (Port::new(file).unwrap(), peer)
        };
        let (control, _control_peer) = port();
        let (graphics, _graphics_peer) = port();
        let writer = forward::Sender::new(Channel::new(link, control, graphics).unwrap(), true);
        let (sender, events) = forward::queue();
        let sink = Sink::new(sender);
        let (mut ready, pulse) = UnixStream::pair().unwrap();
        let key = Key::new(3, 1).unwrap();

        // No mapping exists. Run the worker synchronously so its inbox is
        // already gone when the next Wayland callback tries to enqueue.
        sink.push(Event::Geometry {
            key,
            scale: 1,
            transform: Default::default(),
        });
        let sent = send(writer, events, pulse, false);
        sink.push(Event::Destroyed(key));
        let error = finish(sink.check(), Ok(()), sent).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert!(error.to_string().starts_with("forward graphics:"));
        assert!(error.to_string().contains("graphics mailbox: broken pipe"));

        let failed = || Err(io::Error::new(ErrorKind::InvalidData, "forward graphics"));
        let eof = ready.read_exact(&mut [0; CREDIT_BYTES]).unwrap_err();
        let error = finish(Err(DispatchError::Credit(eof)), Ok(()), failed()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert!(error.to_string().contains("frame credit:"));
        for kind in [ErrorKind::BrokenPipe, ErrorKind::UnexpectedEof] {
            let input = io::Error::new(kind, "read input");
            let error = finish(Err(input.into()), Ok(()), failed()).unwrap_err();
            assert_eq!(error.kind(), kind);
            assert_eq!(
                error.to_string(),
                "Wayland dispatch: read input; also: forward graphics"
            );
        }
        let exit = io::Error::from_raw_os_error(libc::EPIPE);
        let error = finish(Ok(()), Err(exit), failed()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BrokenPipe);

        let (sender, _events) = forward::queue();
        let sink = Sink::new(sender);
        for _ in 0..130 {
            sink.push(Event::Created(key));
        }
        let error = finish(sink.check(), Ok(()), Ok(())).unwrap_err();
        assert!(error.to_string().contains("surface mailbox capacity"));
    }

    #[test]
    fn panel_altgr_tracks_both_keys_repeats_and_focus_lifetime() {
        use super::super::{Keymap, Layout};
        use cocoa_way_core::input::Event::{Focus, Key};
        assert!(AltGr::for_map(None).is_none());
        assert!(AltGr::for_map(Some(&Keymap::File("/map".into()))).is_none());
        assert!(AltGr::for_map(Some(&Keymap::Panel(Layout::Us))).is_none());
        for layout in [Layout::Gb, Layout::De, Layout::Fr] {
            let mut state = AltGr::for_map(Some(&Keymap::Panel(layout))).unwrap();
            let edge = |code, down| Key {
                code,
                down,
                repeat: false,
            };
            for (event, host, guest) in [
                (Focus(true), 0, 0),
                (edge(100, true), 8, 128),
                (edge(16, true), 9, 129),
                (
                    Key {
                        code: 16,
                        down: true,
                        repeat: true,
                    },
                    9,
                    129,
                ),
                (edge(16, false), 8, 128),
                (edge(56, true), 8, 136),
                (edge(100, false), 8, 8),
                (edge(100, true), 8, 136),
                (edge(56, false), 8, 128),
                (edge(100, false), 0, 0),
            ] {
                assert_eq!(
                    state.translate(event, Some([host, 0, 18, 0])),
                    Some([guest, 0, 18, 0])
                );
            }
            assert_eq!(
                state.translate(edge(100, true), None),
                Some([128, 0, 18, 0])
            );
            assert_eq!(state.translate(Focus(false), None), None);
            assert_eq!(state.masks, [0; 4]);
            let _ = state.translate(edge(100, true), None);
            // A direct enter can replace a destroyed surface without a leave.
            assert_eq!(state.translate(Focus(true), Some([0; 4])), Some([0; 4]));
        }
    }

    #[test]
    fn optional_window_rejection_never_replays_an_unbound_input() {
        use cocoa_way_core::transport::{Hello, LIVE, TOPLEVELS, WINDOW_ACTIONS};
        let mask = LIVE | TOPLEVELS | WINDOW_ACTIONS;
        let hello = Hello {
            session: 3,
            lanes: mask,
            required: mask,
            max_chunk: 16384,
        };
        let link = hello.agree(hello).unwrap();
        let mut lane = link.bind(Lane::Input).unwrap();
        let mut host = link.bind(Lane::Input).unwrap();
        let (server, _client) = UnixStream::pair().unwrap();
        let socket = server.try_clone().unwrap();
        let mut provider = Provider::interactive(server, |_| {}).unwrap();
        let (left, mut right) = UnixStream::pair().unwrap();
        let mut port = Port::new(File::from(std::os::fd::OwnedFd::from(left))).unwrap();
        let mut altgr = Some(AltGr::default());
        let mut receive = |last, state: &mut Option<AltGr>| {
            input_event(
                &mut port,
                &mut lane,
                &mut provider,
                &socket,
                link,
                last,
                state,
            )
            .map(|(serial, owner)| {
                assert!(!owner);
                serial
            })
        };
        let sample = Sample {
            serial: 7,
            target: Key::new(4, 1).unwrap(),
            event: cocoa_way_core::input::Event::Button {
                code: 272,
                down: true,
            },
        };
        host.send(&mut right, 1, &sample.encode()).unwrap();
        let last = receive(0, &mut altgr).unwrap();
        let mut answer = [0; 8];
        assert_eq!(
            host.receive(&mut right, &mut answer).unwrap().kind,
            WindowRequest::REJECTED
        );
        assert_eq!(u64::from_le_bytes(answer), 7);
        let rejected = Sample {
            serial: 8,
            target: sample.target,
            event: cocoa_way_core::input::Event::Key {
                code: 100,
                down: true,
                repeat: false,
            },
        };
        let mut body = [0; 48];
        body[..32].copy_from_slice(&rejected.encode());
        body[32..36].copy_from_slice(&8u32.to_le_bytes());
        host.send(&mut right, 4, &body).unwrap();
        let last = receive(last, &mut altgr).unwrap();
        assert_eq!(last, 8);
        assert_eq!(
            host.receive(&mut right, &mut answer).unwrap().kind,
            WindowRequest::REJECTED
        );
        assert_eq!(u64::from_le_bytes(answer), 8);
        assert_eq!(altgr.unwrap().masks, [0; 4]);
        let layout = WindowRequest {
            serial: 9,
            target: sample.target,
            action: cocoa_way_core::input::WindowAction::Configure(
                cocoa_way_core::Size { w: 600, h: 400 },
                cocoa_way_core::input::WindowMode::Fullscreen,
            ),
        };
        host.send(&mut right, WindowRequest::KIND, &layout.encode().unwrap())
            .unwrap();
        let err = receive(last, &mut altgr).unwrap_err();
        assert_eq!(err.to_string(), "window state not negotiated");
        // A window client cannot turn a resize or a regular connection
        // into a cancellation by choosing the managed packet number.
        for action in [layout.action, cocoa_way_core::input::WindowAction::Close] {
            let req = WindowRequest { action, ..layout };
            host.send(
                &mut right,
                cocoa_way_core::transport::GAME_STOP,
                &req.encode().unwrap(),
            )
            .unwrap();
            assert!(receive(last, &mut altgr).is_err());
        }
        host.send(&mut right, 1, &sample.encode()).unwrap();
        assert!(receive(last, &mut altgr).is_err());
    }

    #[test]
    fn cursor_serial_counts_lifecycle_but_not_coalesced_application_frames() {
        let top = Key::new(1, 1).unwrap();
        let icon = Key::new(2, 2).unwrap();
        let (sender, incoming) = forward::queue();
        let mut sink = Sink::new(sender);
        sink.versions = Some(RefCell::default());
        sink.push(Event::Created(top));
        sink.push(Event::Toplevel(top));
        sink.push(Event::Created(icon));
        assert_eq!(sink.version(icon), 0);
        sink.push(attach(top));
        sink.push(attach(top));
        assert_eq!(sink.events.get(), 4);
        assert_eq!(sink.version(top), 0);
        sink.push(attach(icon));
        assert_eq!(sink.version(icon), 5);
        sink.push(attach(icon));
        assert_eq!(sink.version(icon), 6);
        sink.push(Event::Detached(icon));
        assert_eq!(sink.version(icon), 7);
        sink.push(Event::Destroyed(icon));
        assert_eq!(sink.version(icon), 0);
        assert!(sink.check().is_ok());
        drop(sink);
        assert_eq!(incoming.count(), 8);
    }

    #[test]
    fn redraw_waits_for_the_last_distinct_transfer_without_stalling_idle_callbacks() {
        let a = Key {
            id: 3,
            generation: 1,
        };
        let b = Key { generation: 2, ..a };
        let (sender, mut incoming) = forward::queue();
        let sink = Sink::new(sender);
        sink.push(attach(a));
        let first = incoming.next().unwrap();
        sink.push(attach(a));
        sink.push(attach(a));
        assert_eq!(sink.events.get(), 2);
        assert!(sink.available(b));
        assert!(sink.acknowledge(b).is_err());
        assert!(!sink.acknowledge(credit_key(&first).unwrap()).unwrap());
        assert!(!sink.available(a));
        assert!(
            sink.acknowledge(credit_key(&incoming.next().unwrap()).unwrap())
                .unwrap()
        );
        assert!(sink.available(a));
        assert!(sink.acknowledge(a).is_err());
    }
}
