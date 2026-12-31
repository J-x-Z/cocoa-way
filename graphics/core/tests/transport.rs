use cocoa_way_core::{Error, transport::*};
#[cfg(feature = "std")]
use std::io::{self, Cursor, Read};

fn hello(session: u64) -> Hello {
    Hello {
        session,
        lanes: LIVE | Lane::Audio.bit(),
        required: LIVE,
        max_chunk: MAX_CHUNK,
    }
}

#[test]
fn window_state_requires_the_explicit_preamble_and_panel_features() {
    for paired in [true, false] {
        let mode = Device::PanelWindow { paired };
        assert_eq!(Device::parse(mode.greeting()), Ok(mode));
        let peer = Hello {
            lanes: LIVE | TOPLEVELS | mode.required(),
            ..hello(42)
        };
        let link = peer.agree_device(peer, mode).unwrap();
        assert!(link.window_state());
        assert_eq!(link.relative_pair(), paired);
        assert!(!peer.agree(peer).unwrap().window_state());
        assert_eq!(peer.agree_device(hello(42), mode), Err(Error::Unsupported));
    }
}

#[test]
fn paired_relative_motion_requires_a_matching_input_and_cursor_lane() {
    let device = Device::PanelMotion;
    assert_eq!(Device::parse(device.greeting()), Ok(device));
    assert_ne!(device.greeting(), Device::Panel.greeting());
    let bits = LIVE | TOPLEVELS | device.required();
    let req = Hello {
        lanes: bits,
        required: bits,
        ..hello(77)
    };
    let old = Hello {
        lanes: bits & !RELATIVE_PAIR,
        required: LIVE,
        ..req
    };
    assert!(req.agree(req).unwrap().relative_pair());
    assert!(!old.agree(old).unwrap().relative_pair());
    assert_eq!(req.agree(old), Err(Error::Unsupported));
    let mut trial = hello(77);
    trial.lanes |= RELATIVE_PAIR;
    assert_eq!(trial.encode(), Err(Error::Invalid));
    trial.lanes |= Lane::Cursor.bit();
    trial.lanes &= !Lane::Input.bit();
    trial.required = trial.lanes;
    assert_eq!(trial.encode(), Err(Error::Invalid));
}

#[test]
fn panel_mode_is_explicit_bounded_and_scoped_to_this_link() {
    let device = Device::Panel;
    assert_eq!(Device::parse(device.greeting()), Ok(device));
    assert!(!device.text() && !device.png());
    let panel = |session| {
        let bits = LIVE | TOPLEVELS | device.required();
        Hello {
            lanes: bits,
            required: bits,
            ..hello(session)
        }
    };
    let req = panel(77);
    let link = req.agree(req).unwrap();
    assert!(link.output_mode() && link.popups() && link.cursor_images());
    let mode = OutputMode {
        width: 3456,
        height: 2234,
        scale: 2,
        refresh_millihz: 119_880,
    };
    let wire = mode.encode(link).unwrap();
    assert_eq!(&wire[..4], b"OUT1");
    assert_eq!(OutputMode::decode(&wire, link), Ok(mode));
    assert_eq!(
        OutputMode::decode(&wire, panel(78).agree(panel(78)).unwrap()),
        Err(Error::Stale)
    );
    let old = Hello {
        lanes: req.lanes & !OUTPUT_MODE,
        required: LIVE,
        ..req
    };
    assert_eq!(req.agree(old), Err(Error::Unsupported));
    assert_eq!(
        mode.encode(old.agree(old).unwrap()),
        Err(Error::Unsupported)
    );
    for (offset, bad) in [
        (12, 0u32),
        (12, 3455),
        (16, 32770),
        (20, 0),
        (20, 5),
        (24, 0),
        (24, 1_000_001),
    ] {
        let mut changed = wire;
        changed[offset..offset + 4].copy_from_slice(&bad.to_le_bytes());
        assert_eq!(OutputMode::decode(&changed, link), Err(Error::Invalid));
    }
}

#[test]
fn interactive_requests_need_both_toplevels_and_input() {
    let mut h = hello(8);
    h.lanes |= WINDOW_ACTIONS;
    assert_eq!(h.encode(), Err(Error::Invalid));
    h.lanes |= TOPLEVELS;
    h.required |= WINDOW_ACTIONS;
    let readonly = Hello {
        lanes: LIVE | TOPLEVELS,
        ..hello(8)
    };
    assert_eq!(h.agree(readonly), Err(Error::Unsupported));
    assert!(h.agree(h).unwrap().window_actions());
    h.lanes &= !Lane::Input.bit();
    h.required = h.lanes;
    assert_eq!(h.encode(), Err(Error::Invalid));
}

#[test]
fn a_missing_lane_is_not_silently_downgraded() {
    let a = hello(44);
    assert_eq!(Hello::decode(&a.encode().unwrap()).unwrap(), a);
    assert_eq!(a.agree(hello(45)), Err(Error::Stale));
    let b = Hello {
        lanes: LIVE,
        max_chunk: 8192,
        ..a
    };
    let link = a.agree(b).unwrap();
    assert!(!link.supports(Lane::Audio));
    #[cfg(feature = "std")]
    assert!(link.bind(Lane::Clipboard).is_err());
    assert_eq!(
        Hello {
            required: LIVE | Lane::Audio.bit(),
            ..a
        }
        .agree(b),
        Err(Error::Unsupported)
    );
    #[cfg(feature = "std")]
    {
        let mut lane = link.bind(Lane::Resource).unwrap();
        let mut bytes = Vec::new();
        assert!(lane.send(&mut bytes, 1, &[1; 8193]).is_err());
        assert!(!lane.failed());
    }
    let mut envelope = a.encode().unwrap();
    envelope[4] = 9;
    assert_eq!(Hello::decode(&envelope), Err(Error::Unsupported));
}

#[cfg(feature = "std")]
#[test]
fn truncated_cross_stream_and_replayed_packets_retire_only_that_stream() {
    let h = hello(1);
    let link = h.agree(h).unwrap();
    let mut data = Vec::new();
    link.bind(Lane::Input)
        .unwrap()
        .send(&mut data, 1, &[42; 33])
        .unwrap();
    let mut dst = [0; 64];
    for n in 0..data.len() {
        let mut reader = link.bind(Lane::Input).unwrap();
        assert!(reader.receive(&mut &data[..n], &mut dst).is_err());
        assert!(reader.failed());
        assert!(reader.receive(&mut &data[..], &mut dst).is_err());
    }
    assert!(
        link.bind(Lane::Surface)
            .unwrap()
            .receive(&mut &data[..], &mut dst)
            .is_err()
    );
    let mut lane = link.bind(Lane::Input).unwrap();
    assert_eq!(lane.receive(&mut &data[..], &mut dst).unwrap().length, 33);
    assert_eq!(lane.counts().1.bytes, 65);
    assert!(lane.receive(&mut &data[..], &mut dst).is_err());
    let mut reader = link.bind(Lane::Input).unwrap();
    data[24..28].fill(0xff);
    let mut cursor = Cursor::new(data);
    assert!(reader.receive(&mut cursor, &mut dst).is_err());
    assert_eq!(cursor.position(), 32);
}

#[cfg(all(unix, feature = "std"))]
#[test]
fn a_blocked_graphics_write_does_not_hold_input() {
    use std::{os::unix::net::UnixStream, thread, time::Duration};
    let link = hello(7).agree(hello(7)).unwrap();
    let (mut tx, mut rx) = UnixStream::pair().unwrap();
    tx.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
    rx.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let (mut keyboard, mut guest) = UnixStream::pair().unwrap();
    guest
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let bulk = thread::spawn(move || {
        link.bind(Lane::Resource)
            .unwrap()
            .send(&mut tx, 1, &vec![42; MAX_CHUNK as usize])
    });
    let mut magic = [0u8; 4];
    rx.read_exact(&mut magic).unwrap();
    assert_eq!(magic, *b"CWT1");
    let mut input = link.bind(Lane::Input).unwrap();
    let mut sink = link.bind(Lane::Input).unwrap();
    for i in 1..=128u8 {
        input.send(&mut keyboard, 1, &[i]).unwrap();
        let mut one = [0];
        assert_eq!(
            sink.receive(&mut guest, &mut one).unwrap().serial,
            u64::from(i)
        );
        assert_eq!(one, [i]);
    }
    assert!(!bulk.is_finished());
    io::copy(&mut rx, &mut io::sink()).unwrap();
    assert_eq!(bulk.join().unwrap().unwrap(), 1);
    assert_eq!(input.counts().0, sink.counts().1);
}
