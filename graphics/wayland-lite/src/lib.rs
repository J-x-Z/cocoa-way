//! Experimental, single-stream Wayland provider. No listener, GUI or worker thread.
//!
//! Supply one end of a socketpair or an already connected inherited Unix stream.
//! The sink owns the snapshot and runs synchronously during [Provider::dispatch]
//! or popup dismissal via [Provider::window_request]. A synchronous consumer
//! needs no queue. If crossing threads, bound the queue explicitly:
//!
//! ```
//! use cocoa_wayland_lite::{Provider, Turn};
//! use std::{os::unix::net::UnixStream, sync::mpsc::sync_channel};
//!
//! let (stream, client_end) = UnixStream::pair()?;
//! let (tx, frames) = sync_channel(1);
//! let mut provider = Provider::new(stream, move |frame| {
//!     // This example drops a new frame if the consumer is behind.
//!     let _ = tx.try_send(frame);
//! })?;
//! // Give client_end to the client. Watch provider.as_fd() for readability;
//! // schedule another turn immediately on More, not only on new socket input.
//! match provider.dispatch()? {
//!     Turn::Idle => { /* wait for readability */ }
//!     Turn::More => { /* schedule continuation */ }
//!     Turn::Disconnected | Turn::ProtocolError => drop(provider),
//! }
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! [Provider::new] exposes only wl_compositor v4 and wl_shm v1 (ARGB/XRGB8888).
//! [Provider::with_toplevel] opts into xdg_wm_base v1 for controlled clients:
//! initial empty commit, configure/ack, map and unmap. Popups require separate
//! opt-in via [Provider::enable_popups]. No host window policy or presentation
//! clock. By default, no seat or output. Input and
//! opaque regions do not affect offscreen copies. Callback completion means the
//! commit was processed, not that a renderer displayed the frame.
//! [Provider::interactive] adds a wl_seat v5 with a pointer and optionally
//! a keyboard via [Provider::enable_keyboard] before the first dispatch.
//! [Provider::enable_toplevel_activation] can mirror window focus to xdg-shell.
//! [Provider::enable_server_decorations] advertises native window controls.
//! The caller supplies focused input via [Provider::input] and can read the
//! client's cursor selection via [Provider::cursor]. No host input is generated.
//! A retained subsurface tree can also advertise wp_viewporter and fractional scale
//! v1 with [Provider::enable_viewports]. The preferred scale is fixed per session.
//! Any provider can opt into one virtual wl_output v4 with [Provider::enable_output]
//! before the first dispatch. This advertises geometry, not host presentation.
//!
//! Each new non-null attachment yields one tightly packed snapshot. Use
//! [Provider::events] for lifecycle and metadata without copying unchanged pixels.
//! Damage is a hint unless [Provider::incremental] explicitly opts into
//! packed updates. Dropped intermediates require a full snapshot. Reads use positioned
//! file I/O, not mmap. Producers must not modify pixels before release.
//! Limits: 128 surfaces, 32 live pools of up to 512 MiB each, 16,384 pixels per
//! dimension, 64 MiB per snapshot, 64 pending callbacks per surface and 32
//! outstanding configures per toplevel. Intended for cooperating local clients;
//! not a complete compositor or a sandbox for arbitrary peers.
#![forbid(unsafe_code)]

mod damage;
pub mod forward;
mod output;
mod pixels;
mod seat;
mod shell;
mod shm;
mod subsurface;
mod surface;
mod viewport;

use std::{
    collections::HashMap,
    io,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixStream,
    },
    sync::{Arc, OnceLock, Weak},
    time::{Duration, Instant},
};
use wayland_backend::server::{ClientData, ClientId, DisconnectReason, ObjectId};
use wayland_protocols::xdg::shell::server::xdg_wm_base::XdgWmBase;
use wayland_server::{
    Display,
    protocol::{wl_compositor::WlCompositor, wl_shm::WlShm},
};

pub use cocoa_way_core::Key;
pub use damage::{Damage, Transform};
pub use output::OutputConfig;
pub use pixels::FramePixels;
pub use seat::Cursor;
pub use shm::{MAX_FRAME_BYTES, PixelFormat};
pub use surface::Frame;
pub use viewport::Viewport;

/// Ordered within one connection. End of connection invalidates every key,
/// even if the client exited without explicitly destroying its surfaces.
#[derive(Debug)]
pub enum Event {
    Created(Key),
    /// Opt-in, once for each new xdg_toplevel, before its initial configure.
    Toplevel(Key),
    /// Opt-in, before the first popup image and on changed offsets only.
    /// Logical wl_surface origins, relative to the parent's top left. Each
    /// offset includes the parent's window origin minus the popup's own
    /// window origin and is in -32768..=32768. Parent and grab are fixed.
    Popup {
        key: Key,
        parent: Key,
        x: i32,
        y: i32,
        grab: bool,
    },
    Attached(Frame),
    /// Complete image with a private, serial-bound damage plan, only when
    /// using [forward::Sender::with_fused]. Route to the same sender.
    Compared(Box<forward::Compared>),
    /// Apply the new geometry to the retained snapshot.
    Geometry {
        key: Key,
        scale: u32,
        transform: Transform,
    },
    Detached(Key),
    Destroyed(Key),
}

fn snapshots(mut sink: impl FnMut(Frame)) -> impl FnMut(Event) {
    move |event| match event {
        Event::Attached(frame) => sink(frame),
        Event::Compared(image) => sink(image.into_frame()),
        _ => {}
    }
}

/// What the caller should do after one cooperative dispatch turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Wait for the provider's file descriptor to become readable.
    Idle,
    /// Schedule another turn even if the file descriptor is not readable.
    More,
    /// The peer went away. Drop this provider.
    Disconnected,
    /// The peer was terminated for a protocol violation. Drop this provider.
    ProtocolError,
}

#[derive(Debug, Default)]
struct Peer(OnceLock<Turn>, OnceLock<String>);

impl ClientData for Peer {
    fn disconnected(&self, _: ClientId, reason: DisconnectReason) {
        let _ = self.0.set(match reason {
            DisconnectReason::ConnectionClosed => Turn::Disconnected,
            DisconnectReason::ProtocolError(err) => {
                let message: String = err
                    .message
                    .chars()
                    .take(160)
                    .filter(|c| c.is_ascii_graphic() || *c == ' ')
                    .collect();
                let _ = self.1.set(format!(
                    "{}@{} code={}: {}",
                    err.object_interface, err.object_id, err.code, message
                ));
                Turn::ProtocolError
            }
        });
    }
}

#[derive(Default)]
struct Capture {
    allow_patch: Option<Box<dyn Fn(Key, Damage) -> bool>>,
    spare: Option<std::sync::mpsc::Receiver<Vec<u8>>>,
    layers: Option<subsurface::LayerSpare>,
    fused: Option<forward::Reader>,
    stats: Option<forward::CaptureStats>,
}

struct State {
    display_id: ObjectId,
    sink: Box<dyn FnMut(Event)>,
    capture: Capture,
    paced: bool,
    report_toplevels: bool,
    tree: Option<subsurface::Tree>,
    positioners: Option<HashMap<ObjectId, shell::Positioner>>,
    last_generation: u32,
    started: Instant,
    surfaces: HashMap<ObjectId, surface::Surface>,
    pools: Vec<Weak<shm::Pool>>,
    serial: u32,
    seat: Option<seat::Seat>,
    active_toplevel: Option<ObjectId>,
    output: Option<output::Output>,
    preferred_120: Option<u32>,
}

impl State {
    fn limit(&self, handle: &wayland_server::DisplayHandle, reason: &std::ffi::CStr) {
        // wl_display.error.no_memory is private to the Rust backend.
        handle
            .backend_handle()
            .post_error(self.display_id.clone(), 2, reason.into());
    }
}

/// One provider owns one connected Unix stream. Drive on its creating thread.
pub struct Provider {
    display: Display<State>,
    client: ClientId,
    state: State,
    peer: Arc<Peer>,
    dispatched: bool,
    server_decorations: bool,
}

enum Mode {
    Snapshots,
    Toplevel,
    Interactive,
}

impl Provider {
    /// Advertise only wl_compositor v4 and wl_shm v1. The sink is called
    /// synchronously, once per successfully committed non-null attachment.
    pub fn new(stream: UnixStream, sink: impl FnMut(Frame) + 'static) -> io::Result<Self> {
        Self::open(stream, snapshots(sink), Mode::Snapshots)
    }

    /// Additionally expose the experimental xdg_wm_base v1 toplevel subset.
    /// Use only with clients that do not require popups or interactive WM policy.
    pub fn with_toplevel(
        stream: UnixStream,
        sink: impl FnMut(Frame) + 'static,
    ) -> io::Result<Self> {
        Self::events(stream, snapshots(sink))
    }

    /// Like [Self::with_toplevel], but also report lifecycle and geometry.
    /// Do not discard lifecycle events on backpressure.
    pub fn events(stream: UnixStream, sink: impl FnMut(Event) + 'static) -> io::Result<Self> {
        Self::open(stream, sink, Mode::Toplevel)
    }

    /// Like [Self::events], with a wl_seat v5 (pointer by default). The same sink
    /// receives cursor surface snapshots, identified by [Self::cursor].
    pub fn interactive(stream: UnixStream, sink: impl FnMut(Event) + 'static) -> io::Result<Self> {
        Self::open(stream, sink, Mode::Interactive)
    }

    /// Opt into tight damage-only bytes for an ordered receiver retaining the
    /// preceding image. Return false from `allow_patch` unless the receiver
    /// can apply the damage in order or merge it into an unpublished delta.
    /// See [forward::Outbox::can_merge].
    pub fn incremental(
        stream: UnixStream,
        allow_patch: impl Fn(Key, Damage) -> bool + 'static,
        sink: impl FnMut(Event) + 'static,
    ) -> io::Result<Self> {
        let mut provider = Self::interactive(stream, sink)?;
        provider.state.capture.allow_patch = Some(Box::new(allow_patch));
        Ok(provider)
    }

    fn open(stream: UnixStream, sink: impl FnMut(Event) + 'static, mode: Mode) -> io::Result<Self> {
        let display = Display::new().map_err(io::Error::other)?;
        let mut handle = display.handle();
        handle.create_global::<State, WlCompositor, _>(4, ());
        handle.create_global::<State, WlShm, _>(1, ());
        if !matches!(mode, Mode::Snapshots) {
            handle.create_global::<State, XdgWmBase, _>(1, ());
        }
        let peer = Arc::new(Peer::default());
        let client = handle.insert_client(stream, peer.clone())?;
        let seat =
            matches!(mode, Mode::Interactive).then(|| seat::Seat::register(&handle, client.id()));
        let mut display_id = None;
        handle
            .backend_handle()
            .with_all_objects_for(client.id(), |id| {
                if id.protocol_id() == 1 {
                    display_id = Some(id);
                }
            })
            .map_err(io::Error::other)?;
        Ok(Self {
            display,
            client: client.id(),
            peer,
            dispatched: false,
            server_decorations: false,
            state: State {
                display_id: display_id.ok_or_else(|| io::Error::other("missing wl_display"))?,
                sink: Box::new(sink),
                capture: Capture::default(),
                paced: false,
                report_toplevels: false,
                tree: None,
                positioners: None,
                last_generation: 0,
                started: Instant::now(),
                surfaces: HashMap::new(),
                pools: Vec::new(),
                serial: 0,
                seat,
                active_toplevel: None,
                output: None,
                preferred_120: None,
            },
        })
    }

    /// Report role assignments instead of inferring windows from image sizes.
    pub fn enable_toplevel_events(&mut self) -> io::Result<()> {
        if self.dispatched {
            return Err(io::Error::other("toplevel reporting must precede dispatch"));
        }
        self.state.report_toplevels = true;
        Ok(())
    }

    /// Before creating any surfaces, defer frame callbacks until the host
    /// grants another redraw. This does not delay SHM release or input.
    pub fn pace_frames(&mut self) -> io::Result<()> {
        if self.state.last_generation != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.state.paced = true;
        Ok(())
    }

    /// Only mapped, committed callback requests are eligible for a pulse.
    pub fn waiting_frames(&self) -> impl Iterator<Item = Key> + '_ {
        self.state.surfaces.values().filter_map(|s| {
            s.waiting()
                .or_else(|| self.state.tree.as_ref()?.waiting(s.key))
        })
    }

    /// Allow a redraw at a display tick or when the receiver has credit.
    /// This is not presentation feedback. Stale generations cannot wake a
    /// new surface with the same protocol id. Retry a blocked flush via dispatch.
    pub fn frame_ready(&mut self, key: Key) -> io::Result<bool> {
        if self.peer.0.get().is_some() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        if let Some(tree) = &mut self.state.tree
            && tree.waiting(key).is_some()
        {
            tree.pulse(key, self.state.started);
            self.flush_peer()?;
            return Ok(true);
        }
        let Some(surface) = self
            .state
            .surfaces
            .values_mut()
            .find(|s| s.waiting() == Some(key))
        else {
            return Ok(false);
        };
        surface.pulse(self.state.started);
        self.flush_peer()?;
        Ok(true)
    }

    /// Bounded server diagnostic for the terminal [Turn::ProtocolError] turn.
    pub fn protocol_error(&self) -> Option<&str> {
        self.peer.1.get().map(String::as_str)
    }

    /// Retry only the pending bytes after WouldBlock. A global backend flush
    /// discards individual send errors, including backpressure on this peer.
    pub fn flush_peer(&mut self) -> io::Result<()> {
        self.display.backend().flush(Some(self.client.clone()))
    }

    /// Process at most 64 requests, checking the time budget between requests.
    /// Neither the positioned read nor the sink is preempted.
    pub fn dispatch(&mut self) -> io::Result<Turn> {
        if let Some(&end) = self.peer.0.get() {
            return Ok(end);
        }
        self.dispatched = true;
        let turn = self.display.backend().dispatch_all_clients_with_budget(
            &mut self.state,
            64,
            Duration::from_millis(4),
            64,
        )?;
        if self.peer.0.get().is_none() {
            self.state.finish_erases();
        }
        // Destroying an xdg role can unmap without a wl_surface.commit.
        self.state.check_pointer_focus();
        let flush = self.flush_peer();
        if let Some(&end) = self.peer.0.get() {
            return Ok(end);
        }
        flush?;
        Ok(if turn.more_pending {
            Turn::More
        } else {
            Turn::Idle
        })
    }
}

impl AsFd for Provider {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.display.as_fd()
    }
}
