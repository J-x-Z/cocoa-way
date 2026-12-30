#![cfg(all(unix, feature = "std"))]
use cocoa_way_core::{
    Key,
    clipboard::{Channel, Focus, LIMIT, PNG_LIMIT, Reply, Request, valid, valid_png},
    transport::{CLIPBOARD_PNG, Device, Hello, LIVE, Lane, Link, TOPLEVELS, WINDOW_ACTIONS},
};
use std::{os::unix::net::UnixStream, time::Duration};

fn hello() -> Hello {
    let lanes = LIVE | TOPLEVELS | WINDOW_ACTIONS | Lane::Clipboard.bit();
    Hello {
        lanes,
        required: lanes,
        session: 99,
        max_chunk: 256 << 10,
    }
}

fn focus() -> Focus {
    Focus {
        target: Key::new(14, 1).unwrap(),
        entered: 17,
    }
}

fn pair() -> (Channel<UnixStream>, UnixStream, Link) {
    endpoints(hello())
}

fn endpoints(h: Hello) -> (Channel<UnixStream>, UnixStream, Link) {
    let (a, b) = UnixStream::pair().unwrap();
    for port in [&a, &b] {
        port.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        port.set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
    }
    let link = h.agree(h).unwrap();
    (Channel::new(link, a).unwrap(), b, link)
}

fn with_png() -> Hello {
    let lanes = hello().lanes | CLIPBOARD_PNG;
    Hello {
        lanes,
        required: lanes,
        ..hello()
    }
}

// Channel tests model the envelope only. Actual pixels and CRCs are tested
// in the viewer, the only endpoint that publishes to a host pasteboard.
fn blob(n: usize) -> Vec<u8> {
    let mut bytes = vec![123; n];
    bytes[..16].copy_from_slice(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
    bytes[16..20].copy_from_slice(&4096u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&1024u32.to_be_bytes());
    bytes
}

#[test]
fn png_needs_two_opt_ins_and_bounded_dimensions() {
    for mode in [Device::TextPng, Device::MenusTextPng] {
        assert_eq!(Device::parse(mode.greeting()).unwrap(), mode);
        assert!(mode.png() && mode.text());
        assert_ne!(mode.required() & CLIPBOARD_PNG, 0);
    }
    assert!(with_png().agree(hello()).is_err());
    let mut h = with_png();
    h.lanes &= !Lane::Clipboard.bit();
    h.required = LIVE;
    assert!(h.encode().is_err());
    let (mut legacy, _peer, _) = pair();
    assert!(legacy.request(focus(), Request::FetchPng).is_err());
    assert!(
        legacy
            .request(focus(), Request::OfferPng(blob(33)))
            .is_err()
    );
    assert!(!valid_png(&blob(PNG_LIMIT + 1)));
    for (w, h) in [
        (0u32, 1u32),
        (1, 0),
        (4097, 1),
        (1, 4097),
        (4096, 1025),
        (u32::MAX, u32::MAX),
    ] {
        let mut b = blob(80);
        b[16..20].copy_from_slice(&w.to_be_bytes());
        b[20..24].copy_from_slice(&h.to_be_bytes());
        assert!(!valid_png(&b));
    }
}

#[test]
fn asymmetric_chunks_then_text_keep_reply_identity() {
    let (mut host, peer, link) = endpoints(with_png());
    let guest = std::thread::spawn(move || {
        let mut guest = Channel::new(link, peer).unwrap();
        guest
            .respond(|_, r| {
                assert!(matches!(r,Request::OfferPng(p) if p==blob(PNG_LIMIT)));
                Reply::Accepted
            })
            .unwrap();
        guest
            .respond(|_, r| {
                assert!(matches!(r, Request::FetchPng));
                Reply::Png(blob(LIMIT + 1))
            })
            .unwrap();
        guest
            .respond(|_, r| {
                assert!(matches!(r, Request::Fetch));
                Reply::Text("t".repeat(LIMIT))
            })
            .unwrap();
        guest
            .respond(|_, _| Reply::Text("not a png".into()))
            .unwrap();
    });
    assert!(matches!(
        host.request(focus(), Request::OfferPng(blob(PNG_LIMIT))),
        Ok(Reply::Accepted)
    ));
    assert!(
        matches!(host.request(focus(),Request::FetchPng),Ok(Reply::Png(p)) if p==blob(LIMIT+1))
    );
    assert!(matches!(host.request(focus(),Request::Fetch),Ok(Reply::Text(t)) if t.len()==LIMIT));
    assert!(matches!(
        host.request(focus(), Request::FetchPng),
        Ok(Reply::Unavailable)
    ));
    guest.join().unwrap();
}

#[test]
fn reject_wrong_reply_serial_or_image_fragment_before_delivery() {
    for (id, n, piece) in [
        (2u64, 33usize, 9),
        (1, PNG_LIMIT + 1, 9),
        (1, 34, 9),
        (1, 33, 3),
    ] {
        let (mut host, mut peer, link) = endpoints(with_png());
        let mut head = vec![0; 20];
        head[0] = 14;
        head[8] = 1;
        head[12] = 17;
        head.extend(id.to_le_bytes());
        head.extend((n as u32).to_le_bytes());
        let mut stream = link.bind(Lane::Clipboard).unwrap();
        stream.send(&mut peer, 8, &head).unwrap();
        stream.send(&mut peer, piece, &blob(33)).unwrap();
        assert_eq!(
            host.request(focus(), Request::FetchPng)
                .err()
                .unwrap()
                .kind(),
            std::io::ErrorKind::InvalidData
        );
    }
}

#[test]
fn capabilities_and_text_are_bounded() {
    for lanes in [
        LIVE,
        LIVE | Lane::Clipboard.bit(),
        LIVE | TOPLEVELS | WINDOW_ACTIONS,
        hello().lanes,
    ] {
        let h = Hello {
            lanes,
            required: lanes,
            max_chunk: if lanes == hello().lanes {
                LIMIT as u32
            } else {
                1 << 20
            },
            ..hello()
        };
        assert!(Channel::new(h.agree(h).unwrap(), std::io::Cursor::new(Vec::new())).is_err());
    }
    assert!(!valid(""));
    assert!(!valid("a\0b"));
    assert!(!valid(&"x".repeat(LIMIT + 1)));
}

#[test]
fn one_bounded_transaction_at_a_time() {
    let (mut host, peer, link) = pair();
    let guest = std::thread::spawn(move || {
        let mut guest = Channel::new(link, peer).unwrap();
        guest
            .respond(|f, r| {
                assert!(f == focus());
                assert!(matches!(r, Request::Offer(t) if t == "a\n\u{4e2d}"));
                Reply::Accepted
            })
            .unwrap();
        guest
            .respond(|_, r| {
                assert!(matches!(r, Request::Fetch));
                Reply::Text("x".repeat(LIMIT))
            })
            .unwrap();
        guest
            .respond(|_, _| Reply::Text("x".repeat(LIMIT + 1)))
            .unwrap();
    });
    assert!(matches!(
        host.request(focus(), Request::Offer("a\n\u{4e2d}".into())),
        Ok(Reply::Accepted)
    ));
    assert!(
        matches!(host.request(focus(), Request::Fetch), Ok(Reply::Text(s)) if s.len() == LIMIT)
    );
    assert!(matches!(
        host.request(focus(), Request::Fetch),
        Ok(Reply::Unavailable)
    ));
    guest.join().unwrap();
}

#[test]
fn reject_stale_malformed_and_unsolicited_values() {
    for (kind, payload, index) in [
        (4, &b"abc"[..], 0),
        (4, b"abc", 8),
        (4, b"abc", 12),
        (4, b"abc\0", 21),
        (4, b"\xff", 20),
        (4, b"", 20),
        (3, b"", 20),
        (5, b"a", 20),
        (1, b"a", 20),
    ] {
        let (mut host, mut peer, link) = pair();
        let mut b = [0; 20];
        b[0] = 14;
        b[8] = 1;
        b[12] = 17;
        if index < 20 {
            b[index] += 1;
        }
        link.bind(Lane::Clipboard)
            .unwrap()
            .send(&mut peer, kind, &[&b[..], payload].concat())
            .unwrap();
        assert!(host.request(focus(), Request::Fetch).is_err());
    }
}
