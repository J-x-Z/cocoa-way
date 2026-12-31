//! Private, inherited CWT1 streams. No paths, peer-supplied commands or network listener.
use crate::{Notice, controls::Outgoing, metrics, pointer};
use cocoa_way_core::{
    Damage, Key, Source,
    cursor::State,
    input::{Event, RelativePair, Sample, WindowAction, WindowRequest},
    raster::{Change, Channel},
    transport::{
        DEVICE_READY, Device, Hello, LIVE, Lane, Link, START_OFFER, START_UNSUPPORTED, Stream,
        TOPLEVELS, WINDOW_ACTIONS,
    },
    wire::Commit,
};
use std::{
    collections::{BTreeSet, VecDeque},
    fs::File,
    io::{self, BufReader, Read, Write},
    os::{fd::FromRawFd, unix::net::UnixStream},
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};
use winit::event_loop::EventLoopProxy;

#[derive(Clone)]
pub enum Proxy {
    AppKit(EventLoopProxy<Notice>),
    Receiver(SyncSender<Notice>),
}

impl Proxy {
    pub fn send_event(&self, event: Notice) -> Result<(), ()> {
        match self {
            Self::AppKit(proxy) => proxy.send_event(event).map_err(|_| ()),
            Self::Receiver(sender) => sender.send(event).map_err(|_| ()),
        }
    }
}
fn fail() -> io::Error {
    io::Error::other("unexpected private viewer traffic")
}

#[cfg(feature = "game-session")]
pub(super) fn check_gamepad() -> io::Result<()> {
    // Borrow only. The native adapter takes ownership on the first resume.
    let mut kind: libc::c_int = 0;
    let mut len = size_of_val(&kind) as libc::socklen_t;
    let mut peer = std::mem::MaybeUninit::<libc::sockaddr_storage>::zeroed();
    let mut size = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    unsafe {
        if libc::fcntl(7, libc::F_GETFD) < 0
            || libc::getpeername(7, peer.as_mut_ptr().cast(), &mut size) < 0
            || libc::getsockopt(
                7,
                libc::SOL_SOCKET,
                libc::SO_TYPE,
                (&raw mut kind).cast(),
                &mut len,
            ) < 0
        {
            return Err(io::Error::last_os_error());
        }
        if peer.assume_init().ss_family as libc::c_int != libc::AF_UNIX || kind != libc::SOCK_STREAM
        {
            return Err(io::Error::other("expected a private gamepad stream"));
        }
    }
    Ok(())
}

#[cfg(feature = "game-session")]
pub type FrameBytes = cocoa_way_surface_metal::ReceivePixels;
#[cfg(not(feature = "game-session"))]
pub type FrameBytes = Vec<u8>;
pub type Receiver = cocoa_way_core::raster::FrameReceiver<FrameBytes>;

/// The Receiver holds one authoritative raster. Ownership moves, never the pixels.
pub struct Update {
    pub commit: Commit,
    pub received: Option<f64>,
    pub marker: Option<u16>,
    pub wire_rx: (u64, u64),
    pub damage: Damage,
    pub rx: Box<Receiver>,
    credit: SyncSender<(Box<Receiver>, metrics::Applied)>,
}
impl Update {
    pub fn release(self, result: metrics::Applied) -> io::Result<()> {
        self.credit.try_send((self.rx, result)).map_err(|_| fail())
    }
}

pub struct Ports {
    #[cfg(feature = "app-slot")]
    slot: Option<cocoa_way_core::raster::slot::Slot>,
    control: UnixStream,
    input: UnixStream,
    pixels: UnixStream,
    cursor: Option<UnixStream>,
    clipboard: Option<UnixStream>,
    link: Link,
}

fn offer(session: u64, pointer: bool) -> Hello {
    let required = LIVE | TOPLEVELS | WINDOW_ACTIONS;
    Hello {
        session,
        lanes: required | if pointer { Lane::Cursor.bit() } else { 0 },
        required,
        max_chunk: 256 << 10,
    }
}

fn read_device(control: &mut UnixStream) -> io::Result<Device> {
    let mut ready = [0; DEVICE_READY.len()];
    control.read_exact(&mut ready)?;
    if &ready == START_OFFER {
        // VZ can keep the guest port connected after the viewer exits. Don't
        // leave a mismatched guest waiting five minutes for an impossible grant.
        control.write_all(&[START_UNSUPPORTED])?;
        return Err(io::Error::other(
            "Linux requested --manual-start but the VM worker did not",
        ));
    }
    let device = Device::parse(&ready).map_err(|_| fail())?;
    if device.managed_game() != cfg!(feature = "game-session") {
        return Err(fail());
    }
    Ok(device)
}

#[cfg(feature = "app-slot")]
fn match_slot(request: Option<Device>, mode: Device) -> io::Result<()> {
    let offered = matches!(
        mode,
        Device::PanelSlot | Device::GameSlot | Device::ManagedSlot
    )
    .then_some(mode);
    if request != offered {
        return Err(fail());
    }
    Ok(())
}

impl Ports {
    pub fn inherit(
        named: bool,
        pointer: bool,
        text: bool,
        png: bool,
        #[cfg(feature = "app-slot")] slot: Option<crate::app_slot::Host>,
    ) -> io::Result<Self> {
        #[cfg(feature = "app-slot")]
        if slot.is_some() && (!named || !pointer || text || png) {
            return Err(fail());
        }
        #[cfg(feature = "app-slot")]
        let request = slot.as_ref().map(|s| match s {
            crate::app_slot::Host::Cube => Device::PanelSlot,
            crate::app_slot::Host::Game(_) => Device::GameSlot,
            #[cfg(feature = "game-slot")]
            crate::app_slot::Host::Managed(_) => Device::ManagedSlot,
        });
        #[cfg(feature = "app-slot")]
        let slot = slot.map(crate::app_slot::host).transpose()?;
        for fd in 3..=if text {
            7
        } else if pointer {
            6
        } else {
            5
        } {
            // SAFETY: all selected ports are transferred before any other I/O.
            if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
                return Err(fail());
            }
        }
        let take = |fd| -> io::Result<UnixStream> {
            // SAFETY: each checked descriptor is taken only once.
            let sock = unsafe { UnixStream::from_raw_fd(fd) };
            sock.peer_addr()?;
            sock.set_write_timeout(Some(Duration::from_secs(4)))?;
            Ok(sock)
        };
        let (mut control, input, pixels) = (take(3)?, take(4)?, take(5)?);
        let cursor = pointer.then(|| take(6)).transpose()?;
        let clipboard = text.then(|| take(7)).transpose()?;
        control.set_read_timeout(Some(Duration::from_secs(8)))?;
        let mut nonce = [0; 8];
        File::open("/dev/urandom")?.read_exact(&mut nonce)?;
        let mut hello = offer(u64::from_le_bytes(nonce).max(1), pointer);
        let mode = if named {
            read_device(&mut control)?
        } else {
            Device::Basic
        };
        if named {
            #[cfg(feature = "app-slot")]
            match_slot(request, mode)?;
            if (mode != Device::Basic && !pointer) || (mode.text() && !text) || (mode.png() && !png)
            {
                return Err(fail());
            }
            hello.lanes |= mode.required();
            hello.required |= mode.required();
        }
        control.write_all(&hello.encode().map_err(|_| fail())?)?;
        let mut bytes = [0; 24];
        control.read_exact(&mut bytes)?;
        control.set_read_timeout(None)?;
        let link = hello
            .agree_device(Hello::decode(&bytes).map_err(|_| fail())?, mode)
            .map_err(|_| fail())?;
        Ok(Self {
            #[cfg(feature = "app-slot")]
            slot,
            control,
            input,
            pixels,
            cursor,
            clipboard,
            link,
        })
    }

    // After AppKit initialization, before the input/graphics workers own the
    // ports. Only an explicitly matched panel bridge reads this preamble.
    pub fn send_panel_mode(&mut self, qa: bool) -> io::Result<bool> {
        use cocoa_way_core::{frame_clock::FrameClock, transport::OutputMode};
        use objc2_app_kit::NSScreen;
        use objc2_foundation::MainThreadMarker;

        if !self.link.output_mode() {
            return Ok(false);
        }
        let mtm = MainThreadMarker::new().ok_or_else(fail)?;
        let screen = NSScreen::mainScreen(mtm)
            .ok_or_else(|| io::Error::other("no screen for the Linux app"))?;
        let size = screen.frame().size;
        let scale = screen.backingScaleFactor().round() as u32;
        // SAFETY: The source kit targets macOS 14+, on the AppKit thread.
        let rate = unsafe {
            let interval = screen.minimumRefreshInterval();
            if interval.is_finite() && interval > 0.0 {
                (1000.0 / interval).round() as u32
            } else {
                (screen.maximumFramesPerSecond() as u32).saturating_mul(1000)
            }
        };
        let mode = OutputMode {
            width: (size.width.round() as u32).saturating_mul(scale),
            height: (size.height.round() as u32).saturating_mul(scale),
            scale,
            refresh_millihz: FrameClock::new(Some(rate)).refresh_millihertz(),
        };
        self.control
            .write_all(&mode.encode(self.link).map_err(|_| fail())?)?;
        if qa {
            println!(
                "CW_PANEL_MODE {} {} {} {}",
                mode.width, mode.height, mode.scale, mode.refresh_millihz
            );
        }
        Ok(true)
    }

    pub fn receiver_mode(&mut self) -> io::Result<()> {
        use cocoa_way_core::transport::OutputMode;
        let mode = OutputMode {
            width: 1280,
            height: 720,
            scale: 1,
            refresh_millihz: 75000,
        };
        self.control
            .write_all(&mode.encode(self.link).map_err(|_| fail())?)
    }

    pub fn clipboard(
        &mut self,
        proxy: &Proxy,
        fixture: bool,
    ) -> io::Result<Option<crate::clipboard::Exchange>> {
        if !self.link.supports(Lane::Clipboard) {
            return Ok(None);
        }
        let port = self.clipboard.take().ok_or_else(fail)?;
        crate::clipboard::Exchange::new(self.link, port, proxy.clone(), fixture).map(Some)
    }

    pub fn start(
        self,
        proxy: &Proxy,
        outlet: Option<metrics::Outlet>,
        counter: Option<crate::receipt::Counter>,
    ) -> io::Result<Sender> {
        let link = self.link;
        let shared = Arc::new(Pipe {
            outlet,
            paired: link.relative_pair(),
            window_state: link.window_state(),
            ..Pipe::default()
        });
        if shared.outlet.is_some() {
            shared.queue.lock().map_err(|_| fail())?.timing = Some(Box::default());
        }
        if link.supports(Lane::Cursor) {
            let cursor = self.cursor.ok_or_else(fail)?;
            let lane = link.bind(Lane::Cursor).map_err(|_| fail())?;
            let reader = shared.clone();
            shared.queue.lock().map_err(|_| fail())?.feedback = Some(pointer::Feedback::default());
            spawn(proxy, "cw-cursor", move |p| {
                reader.cursor(cursor, lane, link.cursor_images(), &p)
            })?;
        }
        let receiver = shared.clone();
        let reply = self.input.try_clone()?;
        let answer = link.bind(Lane::Input).map_err(|_| fail())?;
        spawn(proxy, "cw-ack", move |p| receiver.ack(reply, answer, &p))?;
        let writer = shared.clone();
        let send = link.bind(Lane::Input).map_err(|_| fail())?;
        spawn(proxy, "cw-input", move |_| writer.write(self.input, send))?;
        let surface = Channel::new(link, self.control, self.pixels).map_err(|_| fail())?;
        #[cfg(feature = "app-slot")]
        let surface = match self.slot {
            Some(slot) => surface.with_slot(slot),
            None => surface,
        };
        let progress = shared.clone();
        spawn(proxy, "cw-images", move |p| {
            frames(
                surface,
                &p,
                &progress,
                link.cursor_images(),
                counter,
                #[cfg(feature = "game-session")]
                link.managed_game(),
            )
        })?;
        Ok(Sender(shared))
    }
}

fn spawn(
    proxy: &Proxy,
    name: &'static str,
    f: impl FnOnce(Proxy) -> io::Result<()> + Send + 'static,
) -> io::Result<()> {
    let proxy = proxy.clone();
    thread::Builder::new().name(name.into()).spawn(move || {
        if let Err(err) = f(proxy.clone()) {
            let _ = proxy.send_event(Notice::Error(format!("{name}: {err}")));
        }
    })?;
    Ok(())
}

fn frames(
    mut lane: Channel<UnixStream, UnixStream>,
    proxy: &Proxy,
    progress: &Pipe,
    pointer: bool,
    counter: Option<crate::receipt::Counter>,
    #[cfg(feature = "game-session")] managed: bool,
) -> io::Result<()> {
    #[cfg(feature = "game-session")]
    let mut pool = cocoa_way_surface_metal::ReceivePool::new(managed);
    let mut rx = Box::new(Receiver::new(lane.session(), 32 << 20).map_err(|_| fail())?);
    let (credit, returns) = sync_channel(1);
    let mut mapped = BTreeSet::new();
    let mut traffic = metrics::Traffic::default();
    let mut last = None::<Instant>;
    loop {
        #[cfg(feature = "game-session")]
        let change = lane.receive_into(&mut rx, Source::Wayland, &mut pool, |c, _| Ok(c))?;
        #[cfg(not(feature = "game-session"))]
        let change = lane.receive(&mut rx, Source::Wayland, |c, _| Ok(c))?;
        traffic.seen = traffic.seen.checked_add(1).ok_or_else(fail)?;
        let [(_, meta), (_, pixels)] = lane.counts();
        traffic.wire_rx = (meta.bytes, pixels.bytes);
        if pointer && let Some((key, image)) = pointer::Picture::capture(&rx, change) {
            let wake = {
                let mut q = progress.queue.lock().map_err(|_| fail())?;
                q.feedback.as_mut().ok_or_else(fail)?.image(key, image)
            };
            if wake {
                proxy.send_event(Notice::Cursor).map_err(|_| fail())?;
            }
        }
        let mut update = None;
        let mut unmap = None;
        match change {
            Change::Updated(c)
                if c.buffer.is_some()
                    && (rx.is_toplevel(c.surface) || rx.popup(c.surface).is_some()) =>
            {
                if c.transform != 0 {
                    return Err(io::Error::other("viewer requires unrotated surfaces"));
                }
                if mapped.insert(c.surface)
                    && rx.is_toplevel(c.surface)
                    && mapped.iter().filter(|&&k| rx.is_toplevel(k)).count() > crate::MAX_WINDOWS
                {
                    return Err(io::Error::other(
                        "too many simultaneous application windows",
                    ));
                }
                update = Some((c, counter.as_ref().map(|r| r.received())));
            }
            Change::Destroyed(k) => unmap = mapped.take(&k),
            Change::Popup(key, position) if mapped.contains(&key) => {
                // Geometry can change without a new wl_buffer. Keep it ordered
                // with uploads and never queue unbounded motion on the UI.
                let (ack, moved) = sync_channel(1);
                proxy
                    .send_event(Notice::Placement(key, position, ack))
                    .map_err(|_| fail())?;
                moved.recv().map_err(|_| fail())?;
            }
            Change::Updated(c) if c.buffer.is_none() => unmap = mapped.take(&c.surface),
            _ => {}
        }
        let mut dirty = Damage::Full;
        rx.copy_frame(|frame, _| {
            if let Some((c, _)) = update
                && let Some(layer) = frame.layers.iter().find(|l| l.key == c.surface)
            {
                dirty = layer.damage.clone();
            }
            Ok(())
        })
        .map_err(|_| fail())?;
        if let Some((commit, received)) = update {
            let image = Update {
                commit,
                received,
                marker: None,
                wire_rx: traffic.wire_rx,
                damage: dirty,
                rx,
                credit: credit.clone(),
            };
            proxy.send_event(Notice::Image(image)).map_err(|_| fail())?;
            let (returned, result) = returns.recv().map_err(|_| fail())?;
            rx = returned;
            traffic.apply(result);
            if progress.outlet.is_some()
                && last.is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
            {
                last = Some(Instant::now());
                progress.report(false, traffic);
            }
        } else if let Some(key) = unmap {
            proxy.send_event(Notice::Hidden(key)).map_err(|_| fail())?;
        }
        *progress.consumed.lock().map_err(|_| fail())? = traffic;
        progress.drained.notify_one();
    }
}

#[derive(Clone, Copy, Debug)]
enum Packet {
    Input(Outgoing),
    Pair(RelativePair),
    Window(WindowAction),
    #[cfg(feature = "game-session")]
    StopSession,
}
impl Packet {
    fn merged(self, previous: Self) -> Option<Self> {
        use Packet::{Input, Window};
        if let (Self::Pair(old), Self::Pair(next)) = (previous, self) {
            return old.checked_add(next).map(Self::Pair);
        }
        if let (
            Input(Outgoing {
                event: Event::Relative { dx, dy },
                masks: None,
            }),
            Input(Outgoing {
                event: Event::Relative { dx: x, dy: y },
                masks: None,
            }),
        ) = (self, previous)
        {
            // Never clip accumulated deltas. If either sum overflows, retain
            // both samples. Focus, button and lock edges all seal this tail.
            return Some(Input(Outgoing {
                event: Event::Relative {
                    dx: x.checked_add(dx)?,
                    dy: y.checked_add(dy)?,
                },
                masks: None,
            }));
        }
        matches!(
            (self, previous),
            (
                Input(Outgoing {
                    event: Event::Absolute { .. },
                    ..
                }),
                Input(Outgoing {
                    event: Event::Absolute { .. },
                    ..
                })
            ) | (
                Window(WindowAction::Resize(_)),
                Window(WindowAction::Resize(_))
            ) | (
                Window(WindowAction::Configure(..)),
                Window(WindowAction::Configure(..))
            )
        )
        .then_some(self)
    }
}

#[derive(Default)]
struct Queue {
    #[cfg(feature = "game-session")]
    local: [u64; 5],
    timing: Option<Box<metrics::Input>>,
    packets: VecDeque<(Key, Packet)>,
    sent: u64,
    answered: u64,
    rejected: u64,
    feedback: Option<pointer::Feedback>,
    focus: Option<cocoa_way_core::clipboard::Focus>,
}
impl Queue {
    fn enqueue(&mut self, key: Key, event: Packet) -> io::Result<()> {
        if let Some((old, last)) = self.packets.back_mut()
            && *old == key
            && let Some(merged) = event.merged(*last)
        {
            *last = merged;
            return Ok(());
        }
        if matches!(
            event,
            Packet::Input(Outgoing {
                event: Event::Lock(_),
                ..
            })
        ) {
            return Err(fail()); // lock edges must also update the authorization floor
        }
        if self.packets.len() >= 256 {
            return Err(io::Error::other("guest stopped consuming input"));
        }
        if let Some(feed) = &mut self.feedback
            && let Packet::Input(Outgoing {
                event: Event::Focus(active),
                ..
            }) = event
        {
            // A focus edge seals the tail: earlier packets can no longer be
            // coalesced, so this is exactly the serial the writer will send.
            let serial = self
                .sent
                .checked_add(self.packets.len() as u64 + 1)
                .ok_or_else(fail)?;
            feed.focus(active.then_some(key), serial)?;
            self.focus = active.then_some(cocoa_way_core::clipboard::Focus {
                target: key,
                entered: serial,
            });
        }
        self.packets.push_back((key, event));
        Ok(())
    }

    fn set_lock(&mut self, key: Key, active: bool) -> io::Result<bool> {
        if self.packets.len() >= 256 {
            return Err(io::Error::other("guest stopped consuming input"));
        }
        let serial = self
            .sent
            .checked_add(self.packets.len() as u64 + 1)
            .ok_or_else(fail)?;
        if !self
            .feedback
            .as_mut()
            .is_some_and(|feed| feed.authorize(key, serial, active))
        {
            // A cursor cancellation may have raced native acquisition.
            return Ok(false);
        }
        self.packets.push_back((
            key,
            Packet::Input(Outgoing {
                event: Event::Lock(active),
                masks: None,
            }),
        ));
        Ok(true)
    }
}

#[derive(Default)]
struct Pipe {
    paired: bool,
    window_state: bool,
    outlet: Option<metrics::Outlet>,
    queue: Mutex<Queue>,
    ready: Condvar,
    // Received count on the graphics thread. Only the final input-lane
    // shutdown record needs to wait for this, never wake AppKit per packet.
    consumed: Mutex<metrics::Traffic>,
    drained: Condvar,
}

pub struct Sender(Arc<Pipe>);
impl Sender {
    pub fn window_state(&self) -> bool {
        self.0.window_state
    }
    pub fn paired_motion(&self) -> bool {
        self.0.paired
    }

    pub fn input_pair(&self, key: Key, pair: RelativePair) -> io::Result<()> {
        if !self.0.paired {
            return Err(fail());
        }
        self.post(key, Packet::Pair(pair))
    }

    pub fn test_progress(&self) {
        if let Ok(q) = self.0.queue.lock() {
            eprintln!(
                "Viewer input: {} queued, {} sent, {} answered, {} rejected",
                q.packets.len(),
                q.sent,
                q.answered,
                q.rejected
            );
        }
    }

    pub fn text_target(&self, key: Key) -> Option<cocoa_way_core::clipboard::Focus> {
        let q = self.0.queue.lock().ok()?;
        q.focus
            .filter(|f| f.target == key && f.entered <= q.answered)
    }
    pub fn set_lock(&self, key: Key, active: bool) -> io::Result<bool> {
        let issued = self
            .0
            .queue
            .lock()
            .map_err(|_| fail())?
            .set_lock(key, active)?;
        if issued {
            self.0.ready.notify_one();
        }
        Ok(issued)
    }
    pub fn cursor(&self) -> io::Result<(State, pointer::Picture)> {
        let mut q = self.0.queue.lock().map_err(|_| fail())?;
        let feed = q.feedback.as_mut().ok_or_else(fail)?;
        Ok((feed.take(), feed.picture()))
    }
    pub fn cursor_reports(&self) -> io::Result<Option<u64>> {
        let q = self.0.queue.lock().map_err(|_| fail())?;
        Ok(q.feedback.as_ref().map(pointer::Feedback::targeted))
    }
    pub fn input(&self, key: Key, event: Outgoing) -> io::Result<()> {
        self.post(key, Packet::Input(event))
    }
    pub fn action(&self, key: Key, action: WindowAction) -> io::Result<()> {
        if matches!(action, WindowAction::Configure(..)) && !self.window_state() {
            return Err(fail());
        }
        self.post(key, Packet::Window(action))
    }
    #[cfg(feature = "game-session")]
    pub fn stop_session(&self, root: Key) -> io::Result<()> {
        self.post(root, Packet::StopSession)
    }
    fn post(&self, key: Key, event: Packet) -> io::Result<()> {
        self.0
            .queue
            .lock()
            .map_err(|_| fail())?
            .enqueue(key, event)?;
        self.0.ready.notify_one();
        Ok(())
    }
}

impl Pipe {
    fn report(&self, done: bool, traffic: metrics::Traffic) {
        if let Some(socket) = &self.outlet
            && let Ok(q) = self.queue.lock()
            && let Some(timing) = &q.timing
        {
            let counts = [q.sent, q.answered - q.rejected, q.rejected];
            let sample = timing.snapshot();
            drop(q);
            socket.send(done, traffic, counts, sample);
        }
    }

    fn cursor(
        &self,
        socket: UnixStream,
        mut lane: Stream,
        images: bool,
        proxy: &Proxy,
    ) -> io::Result<()> {
        let mut reader = BufReader::new(socket);
        loop {
            let update = pointer::next(&mut lane, &mut reader, images)?;
            let wake = {
                let mut q = self.queue.lock().map_err(|_| fail())?;
                let sent = q.sent;
                let feed = q.feedback.as_mut().ok_or_else(fail)?;
                match update {
                    Some(u) => feed.apply(u, sent)?,
                    None => feed.disconnected(),
                }
            };
            if wake {
                proxy.send_event(Notice::Cursor).map_err(|_| fail())?;
            }
            if update.is_none() {
                return Ok(());
            }
        }
    }

    fn write(&self, mut socket: UnixStream, mut lane: Stream) -> io::Result<()> {
        loop {
            let mut q = self
                .ready
                .wait_while(self.queue.lock().map_err(|_| fail())?, |q| {
                    q.packets.is_empty() || q.sent - q.answered >= metrics::CREDIT as u64
                })
                .map_err(|_| fail())?;
            let (target, packet) = q.packets.pop_front().ok_or_else(fail)?;
            q.sent = q.sent.checked_add(1).ok_or_else(fail)?;
            #[cfg(feature = "game-session")]
            match packet {
                Packet::Pair(_) => q.local[2] += 1,
                Packet::Input(p) => match p.event {
                    Event::Key {
                        down: true,
                        repeat: false,
                        ..
                    } => q.local[0] += 1,
                    Event::Button { down: true, .. } => q.local[1] += 1,
                    Event::Relative { .. } => q.local[2] += 1,
                    Event::Lock(true) => q.local[3] += 1,
                    Event::Focus(true) => q.local[4] += 1,
                    _ => (),
                },
                Packet::Window(_) | Packet::StopSession => (),
            }
            let serial = q.sent;
            if let Some(timing) = &mut q.timing {
                timing.begin(serial, matches!(packet, Packet::Input(_) | Packet::Pair(_)));
            }
            drop(q);
            let packet = match packet {
                Packet::Pair(pair) => {
                    lane.send(
                        &mut socket,
                        RelativePair::KIND,
                        &pair.encode(target, serial),
                    )?;
                    continue;
                }
                #[cfg(feature = "game-session")]
                Packet::StopSession => {
                    let bytes = WindowRequest {
                        target,
                        serial,
                        action: WindowAction::Close,
                    }
                    .encode()
                    .map_err(|_| fail())?;
                    lane.send(&mut socket, cocoa_way_core::transport::GAME_STOP, &bytes)?;
                    continue;
                }
                Packet::Window(action) => {
                    let bytes = WindowRequest {
                        target,
                        serial,
                        action,
                    }
                    .encode()
                    .map_err(|_| fail())?;
                    lane.send(&mut socket, WindowRequest::KIND, &bytes)?;
                    continue;
                }
                Packet::Input(p) => p,
            };
            let sample = Sample {
                target,
                serial,
                event: packet.event,
            };
            let bytes = sample.encode();
            if let Some(masks) = packet.masks {
                let mut body = [0; 48];
                body[..32].copy_from_slice(&bytes);
                for (dst, value) in body[32..].as_chunks_mut::<4>().0.iter_mut().zip(masks) {
                    dst.copy_from_slice(&value.to_le_bytes());
                }
                lane.send(&mut socket, 4, &body)?;
            } else {
                lane.send(&mut socket, 1, &bytes)?;
            }
        }
    }

    fn ack(&self, mut socket: UnixStream, mut lane: Stream, proxy: &Proxy) -> io::Result<()> {
        loop {
            let mut buf = [0; 8];
            let message = lane.receive(&mut socket, &mut buf)?;
            let value = u64::from_le_bytes(buf);
            let mut q = self.queue.lock().map_err(|_| fail())?;
            match (message.kind, message.length) {
                (2 | WindowRequest::REJECTED, 8)
                    if q.answered.checked_add(1) == Some(value) && value <= q.sent =>
                {
                    q.answered = value;
                    if let Some(timing) = &mut q.timing {
                        timing.answer(value, message.kind != WindowRequest::REJECTED);
                    }
                    if message.kind == WindowRequest::REJECTED {
                        if q.focus.is_some_and(|f| f.entered == value) {
                            q.focus = None;
                        }
                        q.rejected += 1;
                        if q.rejected == 1 {
                            eprintln!(
                                "guest declined input: check the active surface and bound seat devices"
                            );
                        }
                    }
                    self.ready.notify_one();
                }
                (kind, 8)
                    if kind == 3
                        || (cfg!(feature = "game-session")
                            && kind == cocoa_way_core::transport::GAME_STOPPED) =>
                {
                    if kind == cocoa_way_core::transport::GAME_STOPPED {
                        println!("CW_SESSION_STOPPED events={value}");
                    }
                    #[cfg(feature = "game-session")]
                    let ([keys, buttons, relative, locks, focus], sent, answered, rejected) =
                        (q.local, q.sent, q.answered, q.rejected);
                    let done = Notice::Finished {
                        sent: q.sent,
                        acks: q.answered - q.rejected,
                    };
                    drop(q);
                    #[cfg(feature = "game-session")]
                    println!(
                        "\nCW_LOCAL_INPUT keys={keys} buttons={buttons} relative={relative} locks={locks} focus={focus} sent={sent} answered={answered} rejected={rejected}"
                    );
                    let (seen, _) = self
                        .drained
                        .wait_timeout_while(
                            self.consumed.lock().map_err(|_| fail())?,
                            Duration::from_secs(4),
                            |seen| seen.seen < value,
                        )
                        .map_err(|_| fail())?;
                    if seen.seen != value {
                        return Err(fail());
                    }
                    let traffic = *seen;
                    drop(seen);
                    self.report(true, traffic);
                    return proxy.send_event(done).map_err(|_| fail());
                }
                _ => return Err(fail()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_stop_is_not_a_regular_window_capability() {
        let panel = Device::PanelWindow { paired: true };
        for (greeting, managed) in [
            (panel.greeting(), false),
            (cocoa_way_core::transport::MANAGED_GAME, true),
        ] {
            let (mut guest, mut viewer) = UnixStream::pair().unwrap();
            guest.write_all(greeting).unwrap();
            assert_eq!(
                read_device(&mut viewer).ok(),
                (managed == cfg!(feature = "game-session")).then_some(if managed {
                    Device::ManagedGame
                } else {
                    panel
                })
            );
        }
    }

    #[cfg(feature = "app-slot")]
    #[test]
    fn managed_staging_needs_a_matching_viewer_and_local_export() {
        let slot = Device::ManagedSlot;
        let (mut guest, mut viewer) = UnixStream::pair().unwrap();
        guest.write_all(slot.greeting()).unwrap();
        assert_eq!(
            read_device(&mut viewer).ok(),
            cfg!(feature = "game-session").then_some(slot)
        );
        for other in [Device::ManagedGame, Device::GameSlot, Device::PanelSlot] {
            assert!(match_slot(Some(slot), other).is_err());
            assert!(match_slot(Some(other), slot).is_err());
        }
        assert!(match_slot(None, slot).is_err());
        assert!(match_slot(Some(slot), slot).is_ok());
        let mut hello = offer(42, true);
        hello.lanes |= slot.required();
        let link = hello.agree_device(hello, slot).unwrap();
        assert!(link.window_state() && link.managed_game() && link.output_mode());
        assert!(link.relative_pair());
    }

    #[cfg(all(feature = "app-slot", not(feature = "game-session")))]
    #[test]
    fn slot_preambles_must_match_both_endpoints() {
        for request in [None, Some(Device::PanelSlot), Some(Device::GameSlot)] {
            for offered in [
                Device::PanelWindow { paired: true },
                Device::PanelSlot,
                Device::GameSlot,
            ] {
                let (mut guest, mut viewer) = UnixStream::pair().unwrap();
                guest.write_all(offered.greeting()).unwrap();
                let mode = read_device(&mut viewer).unwrap();
                assert_eq!(
                    match_slot(request, mode).is_ok(),
                    request.unwrap_or(Device::PanelWindow { paired: true }) == offered
                );
            }
        }
    }

    #[test]
    fn an_unclaimed_launch_offer_is_never_a_device_greeting() {
        let (mut guest, mut viewer) = UnixStream::pair().unwrap();
        guest.write_all(START_OFFER).unwrap();
        assert!(
            read_device(&mut viewer)
                .unwrap_err()
                .to_string()
                .contains("--manual-start")
        );
        drop(viewer);
        let mut response = Vec::new();
        guest.read_to_end(&mut response).unwrap();
        assert_eq!(response, [START_UNSUPPORTED]);
    }

    #[test]
    fn fourth_port_is_optional_but_never_implicit() {
        let old = offer(7, false);
        let new = offer(7, true);
        assert!(!new.agree(old).unwrap().supports(Lane::Cursor));
        assert!(new.agree(new).unwrap().supports(Lane::Cursor));
        assert!(!new.agree(new).unwrap().supports(Lane::Clipboard));
        let requires_cursor = Hello {
            required: new.lanes,
            ..new
        };
        assert!(old.agree(requires_cursor).is_err());
    }

    #[test]
    fn text_exchange_requires_an_acknowledged_current_enter() {
        let sender = Sender(Arc::new(Pipe::default()));
        sender.0.queue.lock().unwrap().feedback = Some(pointer::Feedback::default());
        let key = Key::new(2, 1).unwrap();
        let focus = |on| {
            sender
                .input(
                    key,
                    Outgoing {
                        event: Event::Focus(on),
                        masks: None,
                    },
                )
                .unwrap()
        };
        let delivered = |n| {
            let mut q = sender.0.queue.lock().unwrap();
            q.packets.clear();
            q.sent = n;
            q.answered = n;
        };
        focus(true);
        assert!(sender.text_target(key).is_none());
        delivered(1);
        let old = sender.text_target(key).unwrap();
        assert!(sender.text_target(Key::new(2, 2).unwrap()).is_none());
        focus(false);
        assert!(sender.text_target(key).is_none());
        focus(true);
        assert!(sender.text_target(key).is_none());
        delivered(3);
        assert!(sender.text_target(key).unwrap() != old);
    }

    #[test]
    fn focus_floor_tracks_coalesced_packets_before_the_writer_wakes() {
        use cocoa_way_core::cursor::{Selection, Update};
        let mut q = Queue {
            feedback: Some(pointer::Feedback::default()),
            ..Queue::default()
        };
        let k = Key::new(2, 1).unwrap();
        let ev = |event| Packet::Input(Outgoing { event, masks: None });
        for e in [
            Event::Focus(true),
            Event::Absolute { x: 1, y: 2 },
            Event::Absolute { x: 2, y: 3 },
            Event::Focus(false),
            Event::Focus(true),
        ] {
            q.enqueue(k, ev(e)).unwrap();
        }
        let msg = |applied| Update {
            applied,
            state: State {
                target: Some(k),
                selection: Selection::Hidden,
                ..State::default()
            },
        };
        assert_eq!(q.packets.len(), 4);
        let f = q.feedback.as_mut().unwrap();
        assert!(!f.apply(msg(2), 2).unwrap());
        assert!(f.apply(msg(4), 2).is_err());
        assert!(f.apply(msg(4), 4).unwrap());
        assert_eq!(f.take().selection, Selection::Hidden);
    }
    #[test]
    fn a_queued_unlock_revokes_delayed_grants_and_requires_fresh_approval() {
        use cocoa_way_core::cursor::{Lock, Update};
        let mut q = Queue {
            feedback: Some(pointer::Feedback::default()),
            ..Queue::default()
        };
        let k = Key::new(41, 1).unwrap();
        let report = |lock, applied| Update {
            applied,
            state: State {
                target: Some(k),
                lock,
                ..State::default()
            },
        };
        let packet = |event| Packet::Input(Outgoing { event, masks: None });
        assert!(q.enqueue(k, packet(Event::Lock(true))).is_err());
        assert!(!q.set_lock(k, true).unwrap());
        q.enqueue(k, packet(Event::Focus(true))).unwrap();
        q.packets.pop_front();
        q.sent = 1;
        let f = q.feedback.as_mut().unwrap();
        assert!(f.apply(report(Lock::Requested, 1), 1).unwrap());
        f.take();
        q.enqueue(k, packet(Event::Absolute { x: 8, y: 7 }))
            .unwrap();
        q.enqueue(k, packet(Event::Absolute { x: 9, y: 6 }))
            .unwrap();
        assert!(!q.set_lock(Key::new(41, 2).unwrap(), true).unwrap());
        assert!(q.set_lock(k, true).unwrap());
        assert!(!q.set_lock(k, true).unwrap());
        assert_eq!(q.packets.len(), 2);
        assert!(q.set_lock(k, false).unwrap());
        let f = q.feedback.as_mut().unwrap();
        assert!(!f.apply(report(Lock::Active, 3), 3).unwrap());
        assert!(f.apply(report(Lock::Active, 4), 4).is_err());
        assert!(f.apply(report(Lock::Requested, 4), 4).unwrap());
        f.take();
        assert!(q.set_lock(k, true).unwrap());
        let f = q.feedback.as_mut().unwrap();
        assert!(f.apply(report(Lock::Active, 5), 5).unwrap());
        assert_eq!(f.take().lock, Lock::Active);
        q.enqueue(k, packet(Event::Focus(false))).unwrap();
        assert!(!q.set_lock(k, true).unwrap());
    }

    #[test]
    fn both_motion_vectors_coalesce_or_neither_does() {
        let pair = |a, b| {
            Packet::Pair(RelativePair {
                delta: [a, 1],
                unaccelerated: [2, b],
            })
        };
        let mut q = Queue::default();
        let key = Key::new(1, 1).unwrap();
        let other = Key::new(1, 2).unwrap();
        q.enqueue(key, pair(10, 5)).unwrap();
        q.enqueue(key, pair(-10, 9)).unwrap();
        let Packet::Pair(combined) = q.packets[0].1 else {
            panic!()
        };
        assert_eq!(
            combined,
            RelativePair {
                delta: [0, 2],
                unaccelerated: [4, 14]
            }
        );
        q.enqueue(key, pair(7, i32::MAX)).unwrap();
        q.enqueue(other, pair(3, 1)).unwrap();
        q.enqueue(
            other,
            Packet::Input(Outgoing {
                event: Event::Relative { dx: 1, dy: 2 },
                masks: None,
            }),
        )
        .unwrap();
        q.enqueue(other, pair(4, 3)).unwrap();
        q.enqueue(
            other,
            Packet::Input(Outgoing {
                event: Event::Button {
                    code: 272,
                    down: true,
                },
                masks: None,
            }),
        )
        .unwrap();
        q.enqueue(other, pair(5, 3)).unwrap();
        assert_eq!(q.packets.len(), 7);
    }

    #[test]
    fn relative_motion_adds_without_crossing_edges_or_losing_overflow() {
        let mut q = Queue::default();
        let k = Key::new(17, 3).unwrap();
        let d = |dx| Event::Relative { dx, dy: 1 };
        let button = Event::Button {
            code: 272,
            down: true,
        };
        for event in [d(12), d(-4), button, d(i32::MAX), d(1)] {
            q.enqueue(k, Packet::Input(Outgoing { event, masks: None }))
                .unwrap();
        }
        let events: Vec<_> = q
            .packets
            .iter()
            .map(|p| match p.1 {
                Packet::Input(e) => e.event,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            events,
            [Event::Relative { dx: 8, dy: 2 }, button, d(i32::MAX), d(1)]
        );
    }

    #[test]
    fn only_adjacent_moves_on_the_same_surface_merge() {
        let mut q = Queue::default();
        let a = Key::new(1, 1).unwrap();
        let b = Key::new(1, 2).unwrap();
        let mv = |x| Outgoing {
            event: Event::Absolute { x, y: 0 },
            masks: None,
        };
        let edge = |down| Outgoing {
            event: Event::Button { code: 272, down },
            masks: None,
        };
        for (key, e) in [
            (a, mv(1)),
            (a, mv(2)),
            (a, edge(true)),
            (a, mv(3)),
            (a, edge(false)),
            (a, mv(4)),
            (b, mv(5)),
        ] {
            q.enqueue(key, Packet::Input(e)).unwrap();
        }
        assert_eq!(q.packets.len(), 6);
        assert!(matches!(q.packets.front().unwrap().1,Packet::Input(p) if p.event==mv(2).event));
        for i in 0..250 {
            q.enqueue(b, Packet::Input(edge(i % 2 == 0))).unwrap();
        }
        assert!(q.enqueue(b, Packet::Input(edge(true))).is_err());
    }

    #[test]
    fn drag_merges_only_until_an_input_or_close() {
        let mut q = Queue::default();
        let k = Key::new(9, 1).unwrap();
        let resize = |w| Packet::Window(WindowAction::Resize(cocoa_way_core::Size { w, h: 700 }));
        for event in [
            resize(1),
            resize(2),
            Packet::Input(Outgoing {
                event: Event::Focus(false),
                masks: None,
            }),
            resize(3),
            Packet::Window(WindowAction::Close),
            resize(4),
        ] {
            q.enqueue(k, event).unwrap();
        }
        assert_eq!(q.packets.len(), 5);
        assert!(
            matches!(q.packets.front().unwrap().1,Packet::Window(WindowAction::Resize(s)) if s.w==2)
        );
    }
}
