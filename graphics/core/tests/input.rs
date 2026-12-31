use cocoa_way_core::{Error, Key, Size, input::*};

#[test]
fn paired_motion_keeps_both_vectors_on_one_serial() {
    let target = Key::new(8, 7).unwrap();
    let p = RelativePair {
        delta: [-512, 0],
        unaccelerated: [i32::MIN, 7],
    };
    let mut b = p.encode(target, 12);
    let (sample, raw) = RelativePair::decode(&b).unwrap();
    assert_eq!((sample.target, sample.serial), (target, 12));
    assert_eq!(sample.event, Event::Relative { dx: -512, dy: 0 });
    assert_eq!(raw, p.unaccelerated);
    assert!(p.checked_add(p).is_none());
    let q = RelativePair {
        delta: [0, 1],
        unaccelerated: [1, -7],
    };
    assert_eq!(
        p.checked_add(q).unwrap(),
        RelativePair {
            delta: [-512, 1],
            unaccelerated: [i32::MIN + 1, 0]
        }
    );
    b[20] = 0;
    assert_eq!(RelativePair::decode(&b), Err(Error::Invalid));
    assert_eq!(
        RelativePair::decode(&p.encode(target, 0)),
        Err(Error::Stale)
    );
}

#[test]
fn window_mode_and_resolution_travel_in_one_validated_request() {
    let size = Size { w: 1280, h: 720 };
    for (code, mode) in [
        (2, WindowMode::Windowed),
        (3, WindowMode::Maximized),
        (4, WindowMode::Fullscreen),
    ] {
        let req = WindowRequest {
            target: Key::new(2, 3).unwrap(),
            serial: 41,
            action: WindowAction::Configure(size, mode),
        };
        let mut bytes = req.encode().unwrap();
        assert_eq!(bytes[20], code);
        assert_eq!(WindowRequest::decode(&bytes), Ok(req));
        bytes[20] = 5;
        assert_eq!(WindowRequest::decode(&bytes), Err(Error::Invalid));
        bytes[20] = code;
        bytes[24..28].fill(0);
        assert_eq!(WindowRequest::decode(&bytes), Err(Error::Invalid));
    }
}

#[test]
fn window_requests_do_not_turn_bad_geometry_into_a_close() {
    for action in [
        WindowAction::Close,
        WindowAction::Resize(Size { w: 832, h: 577 }),
    ] {
        let req = WindowRequest {
            serial: 99,
            target: Key::new(9, 2).unwrap(),
            action,
        };
        let mut bytes = req.encode().unwrap();
        assert_eq!(WindowRequest::decode(&bytes), Ok(req));
        bytes[20] ^= 1;
        assert!(WindowRequest::decode(&bytes).is_err());
        bytes[23] = 1;
        assert!(WindowRequest::decode(&bytes).is_err());
        let mut bad = req.encode().unwrap();
        bad[..8].fill(0);
        assert!(WindowRequest::decode(&bad).is_err());
    }
}

fn sample(serial: u64, event: Event) -> Sample {
    Sample {
        target: Key::new(1, 2).unwrap(),
        serial,
        event,
    }
}

#[test]
fn coalesce_hz_motion_but_preserve_edges_and_retry_order() {
    let mut q = InputQueue::new(3).unwrap();
    for i in 1..=8000 {
        q.push(sample(i, Event::Absolute { x: i as i32, y: 0 }))
            .unwrap()
    }
    let down = sample(
        8001,
        Event::Button {
            code: 1,
            down: true,
        },
    );
    let up = sample(
        8004,
        Event::Button {
            code: 1,
            down: false,
        },
    );
    q.push(down).unwrap();
    q.push(sample(8002, Event::Relative { dx: 100, dy: -300 }))
        .unwrap();
    q.push(sample(8003, Event::Relative { dx: 7, dy: 10 }))
        .unwrap();
    assert_eq!(q.merged(), 8000);
    assert_eq!(q.push(up), Err(Error::Busy));
    assert_eq!(q.pop().unwrap().event, Event::Absolute { x: 8000, y: 0 });
    q.push(up).unwrap();
    assert_eq!(q.push(up), Err(Error::Stale));
    assert_eq!(q.pop(), Some(down));
    assert_eq!(
        q.pop(),
        Some(sample(8003, Event::Relative { dx: 107, dy: -290 }))
    );
    assert_eq!(q.pop(), Some(up));
    assert!(q.pop().is_none());
}

#[test]
fn edge_packets_survive_focus_switch_key_repeat_and_relative_overflow() {
    use Event::*;
    let mut q = InputQueue::new(32).unwrap();
    let seq = [
        Focus(true),
        Key {
            code: 17,
            down: true,
            repeat: false,
        },
        Key {
            code: 17,
            down: true,
            repeat: true,
        },
        Absolute { x: 11, y: -19 },
        Lock(true),
        Relative {
            dx: i32::MAX,
            dy: 0,
        },
        Relative { dx: 1, dy: 0 },
        Scroll { dx: 0, dy: -200 },
        Lock(false),
        Key {
            code: 17,
            down: false,
            repeat: false,
        },
        Focus(false),
    ];
    for (i, event) in seq.into_iter().enumerate() {
        let input = sample(i as u64 + 1, event);
        let reply = Sample::decode(&input.encode()).unwrap();
        assert_eq!(reply, input);
        q.push(reply).unwrap();
    }
    for event in seq {
        assert_eq!(q.pop().unwrap().event, event)
    }
    let e = sample(
        41,
        Key {
            code: 8,
            down: false,
            repeat: true,
        },
    );
    assert_eq!(q.push(e), Err(Error::Invalid));
    assert_eq!(Sample::decode(&e.encode()), Err(Error::Invalid));
}

#[test]
fn cursor_needs_no_frame_and_lock_preserves_the_requested_shape() {
    let target = Key::new(7, 1).unwrap();
    let shape = Cursor::Image {
        resource: Key::new(22, 8).unwrap(),
        size: Size { w: 64, h: 64 },
        hotspot: (7, 4),
        scale_120: 240,
    };
    let mut local = LocalCursor::default();
    local.focus(Some(target));
    local.change(target, shape).unwrap();
    local.motion(23, 42);
    local.lock(target, true).unwrap();
    local.motion(-1, -1);
    assert_eq!(local.current(), (Cursor::Hidden, (23, 42)));
    local.lock(target, false).unwrap();
    assert_eq!(local.current(), (shape, (23, 42)));
    local.change(target, Cursor::Hidden).unwrap();
    assert_eq!(local.current().0, Cursor::Hidden);
    local.focus(Some(Key::new(7, 2).unwrap()));
    assert_eq!(local.change(target, shape), Err(Error::Stale));
    assert_eq!(local.current().0, Cursor::Default);
}
