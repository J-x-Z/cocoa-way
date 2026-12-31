use super::*;
use cocoa_way_core::clipboard::PNG_LIMIT;
use std::io::{Read, Write};
use std::time::Duration;
use wayland_client::protocol::{
    wl_data_device::{self, WlDataDevice as Device},
    wl_data_device_manager::WlDataDeviceManager as Manager,
    wl_data_offer::{self, WlDataOffer as Offer},
    wl_data_source::{self, WlDataSource as Source},
};

const TEXT: &str = "text/plain";
const UTF8: &str = "text/plain;charset=utf-8";
const ATOM: &str = "UTF8_STRING";
const HOST_TYPES: &[&str] = &[UTF8, ATOM, TEXT];
const HTML: &str = "text/html";
const MIME: &str = "image/png";
// One opaque red RGBA pixel, including the compressed scanline and chunk CRCs.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\
    \0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\
    \0\0\0\rIDAT\x78\x9c\x63\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99\x3d\x1d\
    \0\0\0\0IEND\xae\x42\x60\x82";
const PAYLOAD: &[u8] = b"guest-local\0bytes";

#[derive(Debug, PartialEq)]
enum Notice {
    New(Device, Offer),
    Mime(Offer, String),
    Selected(Device, Option<Offer>),
    Cancelled(Source),
    Sent(Source, String),
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) manager: Option<Manager>,
    pub(super) global: Option<(WlRegistry, u32)>,
    notices: Vec<Notice>,
}

delegate_noop!(Client: Manager);

impl Dispatch<Device, ()> for Client {
    wayland_client::event_created_child!(Client, Device, [0 => (Offer, ())]);

    fn event(
        c: &mut Self,
        device: &Device,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        c.selection.notices.push(match event {
            wl_data_device::Event::DataOffer { id } => Notice::New(device.clone(), id),
            wl_data_device::Event::Selection { id } => Notice::Selected(device.clone(), id),
            _ => panic!("unexpected data device event: {event:?}"),
        });
    }
}

impl Dispatch<Offer, ()> for Client {
    fn event(
        c: &mut Self,
        offer: &Offer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wl_data_offer::Event::Offer { mime_type } = event else {
            panic!("unexpected offer event: {event:?}");
        };
        c.selection
            .notices
            .push(Notice::Mime(offer.clone(), mime_type));
    }
}

impl Dispatch<Source, ()> for Client {
    fn event(
        c: &mut Self,
        source: &Source,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        c.selection.notices.push(match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                File::from(fd).write_all(PAYLOAD).unwrap();
                Notice::Sent(source.clone(), mime_type)
            }
            wl_data_source::Event::Cancelled => Notice::Cancelled(source.clone()),
            _ => panic!("unexpected data source event: {event:?}"),
        });
    }
}

impl Pair {
    fn clipboard() -> (Self, Key, Device, u32) {
        let mut p = Self::setup(5, true, true, Extra::Selection);
        let _keyboard = p.keyboard();
        let target = p.map(&p.surface());
        let device = p.data_device();
        p.sync();
        assert!(p.notices().is_empty());
        p.enter(target, 100);
        let [Kb::Enter { serial, .. }, Kb::Modifiers { .. }] = p.keys()[..] else {
            panic!("expected keyboard focus");
        };
        assert_eq!(p.notices(), [Notice::Selected(device.clone(), None)]);
        (p, target, device, serial)
    }

    fn data_device(&self) -> Device {
        let manager = self.client.selection.manager.as_ref().unwrap();
        manager.get_data_device(self.client.seat.as_ref().unwrap(), &self.q, ())
    }

    fn source(&self, formats: &[&str]) -> Source {
        let manager = self.client.selection.manager.as_ref().unwrap();
        let source = manager.create_data_source(&self.q, ());
        for format in formats {
            source.offer((*format).into());
        }
        source
    }

    fn notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.client.selection.notices)
    }

    fn published(&mut self, device: &Device, formats: &[&str]) -> Offer {
        let events = self.notices();
        let Some(Notice::New(_, offer)) = events.first() else {
            panic!("expected a data offer: {events:?}");
        };
        let mut expected = vec![Notice::New(device.clone(), offer.clone())];
        for format in formats {
            expected.push(Notice::Mime(offer.clone(), (*format).into()));
        }
        expected.push(Notice::Selected(device.clone(), Some(offer.clone())));
        assert_eq!(events, expected);
        offer.clone()
    }

    fn transfer(&mut self, offer: &Offer, mime: &str, expected: Option<&Source>) {
        let (mut reader, writer) = UnixStream::pair().unwrap();
        offer.receive(mime.into(), writer.as_fd());
        drop(writer);
        self.sync();
        // After dispatch every copy of the writer must be closed, even on rejection.
        reader.set_nonblocking(true).unwrap();
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        if let Some(source) = expected {
            assert_eq!(self.notices(), [Notice::Sent(source.clone(), mime.into())]);
            assert_eq!(bytes, PAYLOAD);
        } else {
            assert!(self.notices().is_empty());
            assert!(bytes.is_empty());
        }
    }

    fn guest_text(&mut self, target: Key, expected: Option<(&Source, &str)>) {
        self.guest_payload(target, expected, Provider::request_guest_text)
    }

    fn guest_png(&mut self, target: Key, expected: Option<&Source>) {
        self.guest_payload(
            target,
            expected.map(|s| (s, MIME)),
            Provider::request_guest_png,
        )
    }

    fn guest_payload(
        &mut self,
        target: Key,
        expected: Option<(&Source, &str)>,
        request: fn(&mut Provider, Key, std::os::fd::BorrowedFd<'_>) -> std::io::Result<bool>,
    ) {
        let (mut reader, writer) = UnixStream::pair().unwrap();
        let queued = request(&mut self.provider, target, writer.as_fd()).unwrap();
        drop(writer);
        assert_eq!(queued, expected.is_some());
        if let Some((source, mime)) = expected {
            // No extra provider turn to flush the send.
            self.read();
            assert_eq!(self.notices(), [Notice::Sent(source.clone(), mime.into())]);
        }
        reader.set_nonblocking(true).unwrap();
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        // The bridge, not the provider, validates what the guest writes.
        assert_eq!(bytes, if queued { PAYLOAD } else { &[] });
    }

    fn receive(&mut self, offer: &Offer, mime: &str) -> UnixStream {
        let (reader, writer) = UnixStream::pair().unwrap();
        reader
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        offer.receive(mime.into(), writer.as_fd());
        drop(writer);
        self.sync();
        reader
    }

    fn host_text(&mut self, offer: &Offer, mime: &str, expected: &str) {
        let mut reader = self.receive(offer, mime);
        let mut text = String::new();
        reader.read_to_string(&mut text).unwrap();
        assert_eq!(text.len(), expected.len());
        assert!(text == expected);
        assert!(self.notices().is_empty());
    }
}

#[test]
fn host_png_only_delivers_advertised_bytes_and_never_echoes() {
    let (mut p, target, device, _) = Pair::clipboard();
    p.provider.offer_host_png(target, PNG).unwrap();
    p.read();
    let offer = p.published(&device, &[MIME]);
    p.guest_png(target, None);
    p.guest_text(target, None);
    for mime in [TEXT, ATOM, "image/jpeg", "image/png;foo"] {
        p.transfer(&offer, mime, None);
    }
    let mut bytes = Vec::new();
    p.receive(&offer, MIME).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, PNG);
    p.provider.offer_host_text(target, "text").unwrap();
    p.read();
    let text = p.published(&device, HOST_TYPES);
    p.transfer(&offer, MIME, None);
    p.transfer(&text, MIME, None);
}

#[test]
fn guest_png_requires_an_advertised_png_and_connected_stream() {
    let (mut p, target, device, serial) = Pair::clipboard();
    let other = p.source(&[TEXT, "image/jpeg", "image/png;foo"]);
    device.set_selection(Some(&other), serial);
    p.sync();
    p.published(&device, &[TEXT, "image/jpeg", "image/png;foo"]);
    p.guest_png(target, None);
    let source = p.source(&[TEXT, MIME]);
    device.set_selection(Some(&source), serial);
    p.sync();
    assert_eq!(
        p.client.selection.notices.remove(0),
        Notice::Cancelled(other)
    );
    p.published(&device, &[TEXT, MIME]);
    let (_, pipe) = std::io::pipe().unwrap();
    assert_eq!(
        p.provider
            .request_guest_png(target, pipe.as_fd())
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
    p.guest_png(target, Some(&source));
    p.send(target, 101, Input::Focus(false));
    let (_reader, output) = UnixStream::pair().unwrap();
    assert_eq!(
        p.provider
            .request_guest_png(target, output.as_fd())
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
    p.enter(target, 102);
    p.published(&device, &[TEXT, MIME]);
    p.guest_png(target, Some(&source));
}

#[test]
fn png_bounds_preserve_the_previous_offer_and_leave_revokes_a_stalled_transfer() {
    let (mut p, target, device, _) = Pair::clipboard();
    // A private ancillary chunk before IEND keeps the 1x1 PNG valid at 4 MiB.
    assert_eq!(PNG_LIMIT, 4 * 1024 * 1024);
    let (image, end) = PNG.split_at(PNG.len() - 12);
    let mut large = Vec::with_capacity(PNG_LIMIT + 1);
    large.extend_from_slice(image);
    large.extend_from_slice(&((PNG_LIMIT - PNG.len() - 12) as u32).to_be_bytes());
    large.extend_from_slice(b"paDd");
    large.resize(PNG_LIMIT - 16, 0);
    large.extend_from_slice(&0xc6c760b3_u32.to_be_bytes());
    large.extend_from_slice(end);
    p.provider.offer_host_png(target, &large).unwrap();
    p.read();
    let offer = p.published(&device, &[MIME]);
    large.push(0);
    let mut bad_axis = PNG.to_vec();
    bad_axis[16..20].copy_from_slice(&4097_u32.to_be_bytes());
    let mut bad_area = PNG.to_vec();
    bad_area[16..20].copy_from_slice(&4096_u32.to_be_bytes());
    bad_area[20..24].copy_from_slice(&1025_u32.to_be_bytes());
    for bad in [&PNG[..32], &bad_axis, &bad_area, &large] {
        assert_eq!(
            p.provider.offer_host_png(target, bad).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    let mut received = Vec::with_capacity(PNG_LIMIT);
    p.receive(&offer, MIME).read_to_end(&mut received).unwrap();
    assert!(received == large[..PNG_LIMIT]);

    let mut stalled = p.receive(&offer, MIME);
    let mut header = [0; 33];
    stalled.read_exact(&mut header).unwrap();
    assert_eq!(header, PNG[..33]);
    let mut queued = p.receive(&offer, MIME);
    p.send(target, 101, Input::Focus(false));
    assert_eq!(
        p.provider.offer_host_png(target, PNG).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(queued.read(&mut [0]).unwrap(), 0);
    let mut prefix = Vec::new();
    stalled.read_to_end(&mut prefix).unwrap();
    assert!(prefix.len() + header.len() < PNG_LIMIT);
    p.enter(target, 102);
    assert_eq!(p.notices(), [Notice::Selected(device, None)]);
    assert_eq!(p.receive(&offer, MIME).read(&mut [0]).unwrap(), 0);
}

#[test]
fn exchange_requires_a_connected_enabled_seat_and_exact_focus() {
    let (_, writer) = UnixStream::pair().unwrap();
    let reject = |provider: &mut Provider, key, kind| {
        assert_eq!(
            provider.offer_host_text(key, "text").unwrap_err().kind(),
            kind
        );
        assert_eq!(
            provider
                .request_guest_text(key, writer.as_fd())
                .unwrap_err()
                .kind(),
            kind
        );
    };
    for keyboard in [false, true] {
        let mut p = Pair::configured(5, true, keyboard);
        let key = p.map(&p.surface());
        p.enter(key, 1);
        reject(&mut p.provider, key, ErrorKind::Unsupported);
    }
    let (mut provider, target) = {
        let (mut p, target, _, _) = Pair::clipboard();
        reject(
            &mut p.provider,
            Key {
                generation: target.generation + 1,
                ..target
            },
            ErrorKind::InvalidInput,
        );
        p.send(target, 101, Input::Focus(false));
        reject(&mut p.provider, target, ErrorKind::InvalidInput);
        p.enter(target, 102);
        (p.provider, target)
    };
    assert_eq!(provider.dispatch().unwrap(), Turn::Disconnected);
    reject(&mut provider, target, ErrorKind::NotConnected);
}

#[test]
fn import_cancels_the_guest_once_and_new_guest_selections_replace_or_clear_it() {
    let (mut p, target, device, serial) = Pair::clipboard();
    let first = p.source(&[TEXT]);
    device.set_selection(Some(&first), serial);
    p.sync();
    let old = p.published(&device, &[TEXT]);
    for bad in ["", "a\0b", &"\u{e9}".repeat(32_769)] {
        assert_eq!(
            p.provider.offer_host_text(target, bad).unwrap_err().kind(),
            ErrorKind::InvalidInput
        );
    }
    p.guest_text(target, Some((&first, TEXT)));
    let text = "clipboard \u{1f30d}\n";
    p.provider.offer_host_text(target, text).unwrap();
    p.read();
    assert_eq!(
        p.client.selection.notices.remove(0),
        Notice::Cancelled(first.clone())
    );
    let imported = p.published(&device, HOST_TYPES);
    p.guest_text(target, None);
    first.destroy();
    p.transfer(&old, TEXT, None);
    p.host_text(&imported, HTML, "");
    for mime in HOST_TYPES {
        p.host_text(&imported, mime, text);
    }

    let second = p.source(&[UTF8]);
    device.set_selection(Some(&second), serial);
    p.sync();
    p.published(&device, &[UTF8]);
    p.host_text(&imported, UTF8, "");
    p.guest_text(target, Some((&second, UTF8)));
    second.destroy();
    p.sync();
    assert_eq!(p.notices(), [Notice::Selected(device.clone(), None)]);
    p.provider.offer_host_text(target, "another").unwrap();
    p.read();
    let last = p.published(&device, HOST_TYPES);
    device.set_selection(None, serial);
    p.sync();
    assert_eq!(p.notices(), [Notice::Selected(device, None)]);
    p.host_text(&last, TEXT, "");
}

#[test]
fn import_reaches_late_devices_but_not_stale_offers_or_the_next_focus() {
    let (mut p, target, device, _) = Pair::clipboard();
    p.provider.offer_host_text(target, "old").unwrap();
    p.read();
    let old = p.published(&device, HOST_TYPES);
    p.provider.offer_host_text(target, "new").unwrap();
    p.read();
    let current = p.published(&device, HOST_TYPES);
    p.host_text(&old, UTF8, "");
    let late = p.data_device();
    p.sync();
    let other = p.published(&late, HOST_TYPES);
    p.host_text(&other, TEXT, "new");
    let next = p.map(&p.surface());
    p.send(next, 101, Input::Focus(true));
    assert_eq!(
        p.notices(),
        [Notice::Selected(device, None), Notice::Selected(late, None)]
    );
    p.host_text(&current, TEXT, "");
    p.host_text(&other, UTF8, "");
    p.guest_text(next, None);
}

#[test]
fn import_streams_the_byte_limit_to_a_pipe_but_not_to_a_writable_file() {
    let (mut p, target, device, _) = Pair::clipboard();
    let text = "\u{e9}".repeat(32_768);
    p.provider.offer_host_text(target, &text).unwrap();
    p.read();
    let offer = p.published(&device, HOST_TYPES);
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("selection-{}", std::process::id()));
    let file = File::create_new(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    offer.receive(UTF8.into(), file.as_fd());
    let (mut reader, writer) = std::io::pipe().unwrap();
    offer.receive(UTF8.into(), writer.as_fd());
    drop(writer);
    p.sync();
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes.len(), text.len());
    assert!(bytes == text.as_bytes());
    assert_eq!(file.metadata().unwrap().len(), 0);
    p.host_text(&offer, TEXT, &text);
}

#[test]
fn stalled_import_bounds_the_queue_and_leave_revokes_pending_writes() {
    let (mut p, target, device, _) = Pair::clipboard();
    p.provider
        .offer_host_text(target, &"x".repeat(65_536))
        .unwrap();
    p.read();
    let offer = p.published(&device, HOST_TYPES);
    let (mut stalled, writer) = UnixStream::pair().unwrap();
    rustix::net::sockopt::set_socket_send_buffer_size(&writer, 4096).unwrap();
    stalled
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    offer.receive(TEXT.into(), writer.as_fd());
    drop(writer);
    p.sync();
    stalled.read_exact(&mut [0]).unwrap();
    let mut queued = Vec::new();
    for _ in 0..5 {
        let (reader, writer) = UnixStream::pair().unwrap();
        reader
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        offer.receive(TEXT.into(), writer.as_fd());
        queued.push(reader);
    }
    p.sync();
    let mut excess = queued.pop().unwrap();
    excess.set_nonblocking(true).unwrap();
    assert_eq!(excess.read(&mut [0]).unwrap(), 0);
    p.send(target, 101, Input::Focus(false));
    for mut reader in queued {
        assert_eq!(reader.read(&mut [0]).unwrap(), 0);
    }
    let mut prefix = Vec::new();
    stalled.read_to_end(&mut prefix).unwrap();
    assert!(prefix.len() + 1 < 65_536);
}

#[test]
fn guest_request_uses_the_best_advertised_text_and_never_forwards_a_file() {
    let (mut p, target, device, serial) = Pair::clipboard();
    p.guest_text(target, None);
    for (formats, preferred) in [
        (&[HTML][..], None),
        (&[TEXT, HTML][..], Some(TEXT)),
        (&[TEXT, ATOM][..], Some(ATOM)),
        (
            &[TEXT, ATOM, "text/plain;charset=UTF-8"][..],
            Some("text/plain;charset=UTF-8"),
        ),
    ] {
        let source = p.source(formats);
        device.set_selection(Some(&source), serial);
        p.sync();
        p.published(&device, formats);
        if preferred.is_some() {
            let file = keymap_file(b"not a stream");
            assert_eq!(
                p.provider
                    .request_guest_text(target, file.as_fd())
                    .unwrap_err()
                    .kind(),
                ErrorKind::InvalidInput
            );
        }
        p.guest_text(target, preferred.map(|mime| (&source, mime)));
        source.destroy();
        p.sync();
        assert_eq!(p.notices(), [Notice::Selected(device.clone(), None)]);
        p.guest_text(target, None);
    }
}

#[test]
fn manager_requires_interactive_keyboard_before_dispatch() {
    let (server, _peer) = UnixStream::pair().unwrap();
    let mut provider = Provider::events(server, |_| {}).unwrap();
    assert_eq!(
        provider.enable_data_device().unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    let (server, _peer) = UnixStream::pair().unwrap();
    let mut provider = Provider::interactive(server, |_| {}).unwrap();
    assert_eq!(
        provider.enable_data_device().unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    provider.enable_keyboard(keymap_file(MAP), 25, 350).unwrap();
    provider.enable_data_device().unwrap();
    assert_eq!(
        provider.enable_data_device().unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    let mut p = Pair::configured(5, false, true);
    assert_eq!(
        p.provider.enable_data_device().unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
}

#[test]
fn v2_and_v3_devices_share_only_the_selection() {
    use wayland_client::protocol::wl_data_device_manager::DndAction;
    let (mut p, _, device, serial) = Pair::clipboard();
    assert_eq!(device.version(), 3);
    let (registry, name) = p.client.selection.global.as_ref().unwrap();
    let manager: Manager = registry.bind(*name, 2, &p.q, ());
    let legacy = manager.get_data_device(p.client.seat.as_ref().unwrap(), &p.q, ());
    let drag = p.source(&[TEXT]);
    drag.set_actions(DndAction::Copy);
    device.start_drag(Some(&drag), &p.surface(), None, serial);
    p.sync();
    assert_eq!(
        p.notices(),
        [
            Notice::Selected(legacy.clone(), None),
            Notice::Cancelled(drag)
        ]
    );
    let src = p.source(&[TEXT]);
    device.release();
    legacy.set_selection(Some(&src), serial);
    p.sync();
    let offer = p.published(&legacy, &[TEXT]);
    assert_eq!(offer.version(), 2);
    p.transfer(&offer, TEXT, Some(&src));
}

#[test]
fn drag_actions_never_promote_a_clipboard_offer_or_source() {
    use wayland_client::protocol::wl_data_device_manager::DndAction;
    for finish in [false, true] {
        let (mut p, _, device, serial) = Pair::clipboard();
        let src = p.source(&[TEXT]);
        device.set_selection(Some(&src), serial);
        p.sync();
        let offer = p.published(&device, &[TEXT]);
        let code = if finish {
            offer.finish();
            wl_data_offer::Error::InvalidFinish
        } else {
            offer.set_actions(DndAction::Copy, DndAction::Copy);
            wl_data_offer::Error::InvalidOffer
        };
        assert_eq!(p.dispatch(), Turn::ProtocolError);
        let _ = p.conn.prepare_read().unwrap().read();
        assert_eq!(p.conn.protocol_error().unwrap().code, code as u32);
    }
    let (mut p, _, device, serial) = Pair::clipboard();
    let src = p.source(&[TEXT]);
    src.set_actions(DndAction::empty());
    device.set_selection(Some(&src), serial);
    assert_eq!(p.dispatch(), Turn::ProtocolError);
    let _ = p.conn.prepare_read().unwrap().read();
    let error = p.conn.protocol_error().unwrap();
    assert_eq!(error.object_interface, "wl_data_source");
    assert_eq!(error.code, wl_data_source::Error::InvalidSource as u32);
}

#[test]
fn ordered_unique_formats_and_late_binding_route_only_requested_fds() {
    let (mut p, _, device, enter) = Pair::clipboard();
    let source = p.source(&[TEXT, HTML, TEXT]);
    device.set_selection(Some(&source), enter);
    source.offer("image/png".into());
    p.sync();
    let offer = p.published(&device, &[TEXT, HTML]);
    p.transfer(&offer, "image/png", None);
    p.transfer(&offer, HTML, Some(&source));

    let late = p.data_device();
    p.sync();
    let second = p.published(&late, &[TEXT, HTML]);
    assert_ne!(second, offer);
    p.transfer(&second, TEXT, Some(&source));
    source.destroy();
    p.sync();
    assert_eq!(
        p.notices(),
        [Notice::Selected(device, None), Notice::Selected(late, None)]
    );
    p.transfer(&offer, TEXT, None);
    p.transfer(&second, HTML, None);
}

#[test]
fn key_replaces_and_button_clears_cancelling_each_source_once() {
    let (mut p, target, device, enter) = Pair::clipboard();
    let first = p.source(&[TEXT]);
    device.set_selection(Some(&first), enter);
    p.sync();
    let old = p.published(&device, &[TEXT]);

    p.send(target, 101, key(30, true, false));
    let [Kb::Key { serial, .. }] = p.keys()[..] else {
        panic!("expected key press");
    };
    let second = p.source(&[TEXT]);
    device.set_selection(Some(&second), serial);
    p.sync();
    assert_eq!(
        p.client.selection.notices.remove(0),
        Notice::Cancelled(first)
    );
    let current = p.published(&device, &[TEXT]);
    assert_ne!(old, current);
    p.transfer(&old, TEXT, None);
    p.transfer(&current, TEXT, Some(&second));

    let [Wire::Button { serial, .. }, Wire::Frame] = p.send(target, 102, DOWN)[..] else {
        panic!("expected button press");
    };
    device.set_selection(None, serial);
    p.sync();
    assert_eq!(
        p.notices(),
        [Notice::Cancelled(second), Notice::Selected(device, None)]
    );
    p.transfer(&current, TEXT, None);
}

#[test]
fn leave_revokes_offers_and_enter_serial_but_preserves_the_source() {
    let (mut p, target, device, enter) = Pair::clipboard();
    let source = p.source(&[TEXT]);
    device.set_selection(Some(&source), enter);
    p.sync();
    let old = p.published(&device, &[TEXT]);
    p.send(target, 101, Input::Focus(false));
    device.set_selection(None, enter);
    p.transfer(&old, TEXT, None);

    let fresh = p.enter(target, 102);
    assert_ne!(fresh, enter);
    let current = p.published(&device, &[TEXT]);
    assert_ne!(old, current);
    let stale = p.source(&[TEXT]);
    device.set_selection(Some(&stale), enter);
    p.transfer(&old, TEXT, None);
    p.transfer(&current, TEXT, Some(&source));
}

#[test]
fn selection_objects_are_bounded_and_release_reclaims_slots() {
    let (mut p, _, device, _) = Pair::clipboard();
    let _devices: Vec<_> = (1..32).map(|_| p.data_device()).collect();
    p.sync();
    device.release();
    let _replacement = p.data_device();
    p.sync();
    let _excess = p.data_device();
    assert_eq!(p.dispatch(), Turn::ProtocolError);

    let (mut p, _, _, _) = Pair::clipboard();
    let sources: Vec<_> = (0..32).map(|_| p.source(&[TEXT])).collect();
    p.sync();
    sources[0].destroy();
    let _replacement = p.source(&[TEXT]);
    p.sync();
    let _excess = p.source(&[]);
    assert_eq!(p.dispatch(), Turn::ProtocolError);
}

#[test]
fn retired_offers_count_toward_the_limit_until_destroyed() {
    let (mut p, target, device, enter) = Pair::clipboard();
    let source = p.source(&[TEXT]);
    device.set_selection(Some(&source), enter);
    p.sync();
    let first = p.published(&device, &[TEXT]);
    for i in 1..128 {
        p.send(target, 99 + 2 * i, Input::Focus(false));
        p.enter(target, 100 + 2 * i);
        p.published(&device, &[TEXT]);
    }
    let late = p.data_device();
    p.sync();
    assert_eq!(p.notices(), [Notice::Selected(late.clone(), None)]);
    first.destroy();
    let next = p.data_device();
    p.sync();
    let restored = p.published(&next, &[TEXT]);
    p.transfer(&restored, TEXT, Some(&source));
}
