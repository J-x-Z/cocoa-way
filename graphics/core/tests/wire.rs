use cocoa_way_core::{wire::*, *};

fn fixture() -> Commit {
    Commit {
        session: 999,
        serial: 71,
        surface: Key::new(7, 3).unwrap(),
        buffer: Some(Key::new(2, 8).unwrap()),
        logical: Size { w: 740, h: 500 },
        pixels: Size { w: 925, h: 625 },
        scale_120: 150,
        transform: 2,
        full: false,
    }
}
#[test]
fn all_truncations_rejected_and_maximal_roundtrip() {
    let v = fixture();
    let mut buf = [0; MAX_LEN];
    let full = [Rect {
        x: 924,
        y: 624,
        w: 1,
        h: 1,
    }; 64];
    let n = v.encode(&full, &mut buf).unwrap();
    assert_eq!(n, 1096);
    assert_eq!(
        Commit::decode(&buf).unwrap().damage().collect::<Vec<_>>(),
        full
    );
    for i in 0..n {
        assert!(Commit::decode(&buf[..i]).is_err())
    }
    let mut malformed = buf;
    malformed[64..68].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Commit::decode(&malformed).is_err());
    assert!(
        v.encode(
            &[Rect {
                x: -1,
                y: 0,
                w: 1,
                h: 1
            }],
            &mut buf
        )
        .is_err()
    );
    assert!(
        v.encode(
            &[Rect {
                x: 924,
                y: 0,
                w: u32::MAX,
                h: 1
            }],
            &mut buf
        )
        .is_err()
    );
}
#[test]
fn sequence_and_buffers_are_checked_before_consuming_commits() {
    let v = fixture();
    let mut scene = Scene::new(v.session, 1).unwrap();
    let mut channel = Stream::new(&scene);
    scene
        .create(v.surface, Source::Remote, Role::Window, None)
        .unwrap();
    let mut buf = [0; HEADER];
    v.encode(&[], &mut buf).unwrap();
    assert_eq!(channel.apply(&mut scene, &buf, 1), Err(Error::Stale));
    assert_eq!(channel.last(), 0);
    scene
        .register(
            v.buffer.unwrap(),
            Buffer {
                pixels: v.pixels,
                format: Format::Xrgb8888,
                storage: Storage::Copy,
                stride: 4 * v.pixels.w,
            },
        )
        .unwrap();
    channel.apply(&mut scene, &buf, 1).unwrap();
    assert_eq!(channel.last(), 71);
    assert_eq!(channel.apply(&mut scene, &buf, 1), Err(Error::Stale));
    assert!(scene.current(v.surface).unwrap().visible());
    let off = Commit::detach(v.session, 99, v.surface);
    off.encode(&[], &mut buf).unwrap();
    channel.apply(&mut scene, &buf, 1).unwrap();
    assert!(!scene.current(v.surface).unwrap().visible());
    scene.reset(v.session + 1).unwrap();
    assert_eq!(channel.apply(&mut scene, &buf, 1), Err(Error::Stale));
}
#[test]
fn large_structural_vector_never_requests_storage() {
    let c = Commit {
        pixels: Size { w: u32::MAX, h: 9 },
        ..fixture()
    };
    let mut data = [0; MAX_LEN];
    let size = c
        .encode(
            &[Rect {
                x: i32::MAX,
                y: 0,
                w: 1 << 31,
                h: 1,
            }],
            &mut data,
        )
        .unwrap();
    let packet = &data[..size];
    assert_eq!(Commit::decode(packet).unwrap().commit, c);
    let mut scene = Scene::new(c.session, 1).unwrap();
    scene
        .create(c.surface, Source::Windows, Role::Window, None)
        .unwrap();
    assert_eq!(
        Stream::new(&scene).apply(&mut scene, packet, 1),
        Err(Error::Invalid)
    );
    assert_eq!(scene.resource_count(), 0);
}
