//! One guest client. Native exchange is explicit, never a clipboard watcher.
mod handoff;

use super::{Key, Provider, State, invalid, protocol::MAX_PER_DEVICE};
use std::{
    collections::{HashMap, VecDeque},
    io,
    os::fd::{AsFd, BorrowedFd},
    sync::Arc,
};
use wayland_backend::server::{ClientId, ObjectId};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    protocol::{
        wl_data_device::{Request as DeviceRequest, WlDataDevice as Device},
        wl_data_device_manager::{Request as Manage, WlDataDeviceManager as Manager},
        wl_data_offer::{Error as OfferError, Request as OfferRequest, WlDataOffer as Offer},
        wl_data_source::{
            Error as SourceError, Event as SourceEvent, Request as SourceRequest,
            WlDataSource as Source,
        },
    },
};

const TEXT_TYPES: &[&str] = &["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
const PNG_TYPES: &[&str] = &["image/png"];

enum Owner {
    Guest(Source),
    Host {
        bytes: Arc<[u8]>,
        types: &'static [&'static str],
    },
}

#[derive(Default)]
struct Formats {
    types: Vec<String>,
    used: bool,
    drag_only: bool,
}

#[derive(Default)]
pub(super) struct Selection {
    managers: usize,
    devices: Vec<(Device, Option<ObjectId>)>,
    sources: HashMap<ObjectId, Formats>,
    selection: Option<Owner>,
    handoff: handoff::Handoff,
    offers: usize,
    serials: VecDeque<u32>,
}

impl Provider {
    /// Advertise v3 guest-local clipboard before dispatch. Requires a keyboard.
    /// This single-client provider declines drag-and-drop. No automatic sharing.
    pub fn enable_data_device(&mut self) -> io::Result<()> {
        let (seat, _) = self.input_seat()?;
        if seat.dispatched || seat.keyboard.is_none() || seat.clipboard.is_some() {
            return Err(invalid(
                "enable data device once after keyboard, before dispatch",
            ));
        }
        seat.clipboard = Some(Selection::default());
        self.display
            .handle()
            .create_global::<State, Manager, _>(3, ());
        Ok(())
    }

    fn focused_selection(&mut self, target: Key) -> io::Result<&mut Selection> {
        let (seat, _) = self.input_seat()?;
        if seat.keyboard.is_none() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let board = seat.clipboard.as_mut().ok_or(io::ErrorKind::Unsupported)?;
        if seat.focus.as_ref().is_none_or(|focus| focus.key != target) {
            return Err(invalid("wrong selection focus"));
        }
        Ok(board)
    }

    /// Publish one nonempty, NUL-free UTF-8 string (at most 65536 bytes).
    /// A replacement or focus leave expires it. On WouldBlock retry only
    /// [Self::flush_peer], not the offer.
    pub fn offer_host_text(&mut self, target: Key, text: &str) -> io::Result<()> {
        let dh = self.display.handle();
        let board = self.focused_selection(target)?;
        if !cocoa_way_core::clipboard::valid(text) {
            return Err(invalid("invalid clipboard text"));
        }
        board.import(&dh, text.as_bytes(), TEXT_TYPES);
        self.flush_selection()
    }

    /// Publish a host-validated PNG until replacement or focus leave. Only
    /// encoded size and header bounds are checked here. On WouldBlock retry
    /// only [Self::flush_peer], not the offer.
    pub fn offer_host_png(&mut self, target: Key, png: &[u8]) -> io::Result<()> {
        let dh = self.display.handle();
        let board = self.focused_selection(target)?;
        if !cocoa_way_core::clipboard::valid_png(png) {
            return Err(invalid("invalid clipboard PNG"));
        }
        board.import(&dh, png, PNG_TYPES);
        self.flush_selection()
    }

    /// Queue a guest source send to a connected Unix stream. Returns false for
    /// absent, non-text or imported selections. The caller owns the read limit,
    /// deadline and UTF-8 validation. On WouldBlock retry only [Self::flush_peer].
    pub fn request_guest_text(&mut self, target: Key, output: BorrowedFd<'_>) -> io::Result<bool> {
        self.request_guest(target, output, TEXT_TYPES)
    }

    /// Request only image/png from a guest source, never an imported selection.
    /// The caller owns the read limit, deadline and image validation. On
    /// WouldBlock retry only [Self::flush_peer].
    pub fn request_guest_png(&mut self, target: Key, output: BorrowedFd<'_>) -> io::Result<bool> {
        self.request_guest(target, output, PNG_TYPES)
    }

    fn request_guest(
        &mut self,
        target: Key,
        output: BorrowedFd<'_>,
        types: &[&str],
    ) -> io::Result<bool> {
        let board = self.focused_selection(target)?;
        let Some(Owner::Guest(source)) = &board.selection else {
            return Ok(false);
        };
        let Some(formats) = board.sources.get(&source.id()) else {
            return Ok(false);
        };
        let Some(mime) = types.iter().find_map(|preferred| {
            formats
                .types
                .iter()
                .find(|ty| ty.eq_ignore_ascii_case(preferred))
        }) else {
            return Ok(false);
        };
        if !handoff::is_stream(output) {
            return Err(invalid("expected a connected Unix stream"));
        }
        source
            .send_event(SourceEvent::Send {
                mime_type: mime.clone(),
                fd: output,
            })
            .map_err(|_| io::ErrorKind::NotConnected)?;
        self.flush_selection()?;
        Ok(true)
    }

    fn flush_selection(&mut self) -> io::Result<()> {
        self.flush_peer()?;
        if self.peer.0.get().is_some() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }
}

impl State {
    fn clipboard(&mut self) -> &mut Selection {
        self.seat.as_mut().unwrap().clipboard.as_mut().unwrap()
    }
}

impl Selection {
    pub(super) fn authorize(&mut self, serial: u32) {
        if self.serials.len() == 32 {
            self.serials.pop_front();
        }
        self.serials.push_back(serial);
    }

    pub(super) fn leave(&mut self) {
        self.serials.clear();
        if matches!(self.selection, Some(Owner::Host { .. })) {
            self.selection = None;
        }
        for (_, current) in &mut self.devices {
            *current = None;
        }
    }

    // Retiring an offer revokes its capability but the client still owns
    // the protocol object. Bound outstanding objects, including retired ones.
    fn publish(&mut self, dh: &DisplayHandle, first: usize) {
        for (device, active) in &mut self.devices[first..] {
            *active = None;
            if let Some(owner) = &self.selection
                && self.offers < 4 * MAX_PER_DEVICE
                && let Some(client) = device.client()
                && let Ok(offer) =
                    client.create_resource::<Offer, _, State>(dh, device.version(), ())
            {
                self.offers += 1;
                *active = Some(offer.id());
                device.data_offer(&offer);
                match owner {
                    Owner::Guest(source) => {
                        for name in &self.sources[&source.id()].types {
                            offer.offer(name.clone());
                        }
                    }
                    Owner::Host { types, .. } => {
                        for &name in *types {
                            offer.offer(name.into());
                        }
                    }
                }
                device.selection(Some(&offer));
            } else {
                device.selection(None);
            }
        }
    }

    pub(super) fn enter(&mut self, dh: &DisplayHandle, serial: u32) {
        self.authorize(serial);
        self.publish(dh, 0);
    }

    fn set(&mut self, dh: &DisplayHandle, source: Option<Source>, serial: u32) {
        let Some(i) = self.serials.iter().position(|&s| s == serial) else {
            return;
        };
        if let Some(new) = &source {
            let Some(f) = self.sources.get_mut(&new.id()) else {
                return;
            };
            if f.drag_only {
                return new.post_error(SourceError::InvalidSource, "drag source used as selection");
            }
            if f.used {
                return;
            }
            f.used = true;
        }
        self.serials.drain(..i);
        self.replace(dh, source.map(Owner::Guest));
    }

    fn import(&mut self, dh: &DisplayHandle, bytes: &[u8], types: &'static [&'static str]) {
        let owner = Owner::Host {
            bytes: Arc::from(bytes),
            types,
        };
        self.replace(dh, Some(owner));
    }

    fn replace(&mut self, dh: &DisplayHandle, owner: Option<Owner>) {
        if let Some(Owner::Guest(old)) = std::mem::replace(&mut self.selection, owner) {
            old.cancelled();
        }
        self.publish(dh, 0);
    }
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        _: &Client,
        new: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
        let board = state.clipboard();
        board.managers += 1;
        if board.managers > MAX_PER_DEVICE {
            state.limit(dh, c"too many data device managers");
        }
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        req: Manage,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let board = state.clipboard();
        match req {
            Manage::CreateDataSource { id } => {
                let source = init.init(id, ());
                if board.sources.len() >= MAX_PER_DEVICE {
                    return state.limit(dh, c"too many data sources");
                }
                board.sources.insert(source.id(), Formats::default());
            }
            Manage::GetDataDevice { id, .. } => {
                let device = init.init(id, ());
                if board.devices.len() >= MAX_PER_DEVICE {
                    return state.limit(dh, c"too many data devices");
                }
                board.devices.push((device, None));
                if !board.serials.is_empty() {
                    board.publish(dh, board.devices.len() - 1);
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &Manager, _: &()) {
        state.clipboard().managers -= 1;
    }
}

impl Dispatch<Device, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Device,
        req: DeviceRequest,
        _: &(),
        dh: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let board = state.clipboard();
        match req {
            DeviceRequest::SetSelection { source, serial } => board.set(dh, source, serial),
            DeviceRequest::StartDrag {
                source: Some(source),
                ..
            } => {
                if let Some(f) = board.sources.get_mut(&source.id())
                    && !f.used
                {
                    f.used = true;
                    source.cancelled();
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, device: &Device, _: &()) {
        state.clipboard().devices.retain(|(d, _)| d != device);
    }
}

impl Dispatch<Source, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        source: &Source,
        req: SourceRequest,
        _: &(),
        dh: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let Some(f) = state.clipboard().sources.get_mut(&source.id()) else {
            return;
        };
        match req {
            SourceRequest::Offer { mime_type }
                if !f.used && !mime_type.is_empty() && !f.types.contains(&mime_type) =>
            {
                if f.types.len() >= 64 || mime_type.len() > 255 {
                    return state.limit(dh, c"too many or oversized clipboard formats");
                }
                f.types.push(mime_type);
            }
            SourceRequest::SetActions { dnd_actions } => {
                if f.used || f.drag_only {
                    source.post_error(SourceError::InvalidSource, "source already configured");
                } else if matches!(dnd_actions, WEnum::Unknown(_)) {
                    source.post_error(SourceError::InvalidActionMask, "unknown drag actions");
                } else {
                    // Even an empty mask makes this a drag-only source. StartDrag
                    // will cancel it, never publish it as a clipboard selection.
                    f.drag_only = true;
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, source: &Source, _: &()) {
        let board = state.clipboard();
        board.sources.remove(&source.id());
        if matches!(&board.selection, Some(Owner::Guest(current)) if current == source) {
            board.selection = None;
            for (device, active) in &mut board.devices {
                if active.take().is_some() {
                    device.selection(None);
                }
            }
        }
    }
}

impl Dispatch<Offer, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        offer: &Offer,
        req: OfferRequest,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // Only selection offers are created. v3 reserves these requests for DnD.
        match req {
            OfferRequest::Finish => {
                return offer.post_error(OfferError::InvalidFinish, "not a drag offer");
            }
            OfferRequest::SetActions { .. } => {
                return offer.post_error(OfferError::InvalidOffer, "not a drag offer");
            }
            _ => {}
        }
        if let OfferRequest::Receive { mime_type, fd } = req {
            let board = state.clipboard();
            if board
                .devices
                .iter()
                .any(|(_, id)| id.as_ref() == Some(&offer.id()))
            {
                match &board.selection {
                    Some(Owner::Guest(source))
                        if board.sources[&source.id()].types.contains(&mime_type) =>
                    {
                        source.send(mime_type, fd.as_fd());
                    }
                    Some(Owner::Host { bytes, types }) if types.contains(&mime_type.as_str()) => {
                        board.handoff.send(fd, bytes);
                    }
                    _ => {}
                }
            }
        }
    }
    fn destroyed(state: &mut Self, _: ClientId, offer: &Offer, _: &()) {
        let board = state.clipboard();
        board.offers -= 1;
        for (_, active) in &mut board.devices {
            if active.as_ref() == Some(&offer.id()) {
                *active = None;
            }
        }
    }
}
