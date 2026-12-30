use cocoa_way_core::{
    Damage, Error,
    Format::Xrgb8888,
    Key, Rect, Size, Source,
    raster::Receiver,
    wire::{Commit, MAX_LEN},
};

const A: Key = Key {
    id: 7,
    generation: 1,
};
const B: Key = Key {
    id: 8,
    generation: 2,
};
const DIM: Size = Size { w: 4, h: 2 };
fn full(serial: u64) -> Commit {
    Commit {
        session: 17,
        serial,
        surface: A,
        buffer: Some(B),
        logical: DIM,
        pixels: DIM,
        scale_120: 120,
        transform: 0,
        full: true,
    }
}

fn encode(c: Commit, rects: &[Rect]) -> Vec<u8> {
    let mut out = vec![0; MAX_LEN];
    let len = c.encode(rects, &mut out).unwrap();
    out.truncate(len);
    out
}

fn init() -> Receiver {
    let mut rx = Receiver::new(17, 32).unwrap();
    rx.create(A, Source::Wayland).unwrap();
    rx.offer(&encode(full(1), &[]), 0, Some(Xrgb8888))
        .unwrap()
        .accept(vec![1; 32])
        .unwrap();
    rx
}

#[test]
fn whole_image_delta_swaps_storage_but_overlapping_patches_do_not() {
    let mut rx = init();
    let mut c = full(2);
    c.full = false;
    let wire = encode(c, &[DIM.rect()]);
    assert_eq!(rx.offer(&wire, 0, Some(Xrgb8888)).err(), Some(Error::Stale));
    #[cfg(feature = "frame-lease")]
    let old = rx.image(A).unwrap().lease().acquire().unwrap();
    let bytes = vec![2; 32];
    let p = bytes.as_ptr();
    rx.offer(&wire, 1, Some(Xrgb8888))
        .unwrap()
        .accept(bytes)
        .unwrap();
    assert_eq!(rx.image(A).unwrap().bytes().as_ptr(), p);
    #[cfg(feature = "frame-lease")]
    assert_eq!(old.bytes(), &[1; 32]);

    // Same wire byte count, but both packets touch the first row.
    c.serial += 1;
    let row = Rect {
        x: 0,
        y: 0,
        w: 4,
        h: 1,
    };
    let wire = encode(c, &[row, row]);
    let bytes = [vec![3; 16], vec![4; 16]].concat();
    rx.offer(&wire, 2, Some(Xrgb8888))
        .unwrap()
        .accept(bytes)
        .unwrap();
    assert_eq!(
        rx.image(A).unwrap().bytes(),
        [vec![4; 16], vec![2; 16]].concat()
    );
    assert_eq!(rx.resident_bytes(), 32);
}

#[test]
fn valid_updates_chain_across_geometry_but_not_across_failures() {
    let mut rx = init();
    let first = rx.image(A).unwrap().bytes().as_ptr();
    assert_eq!(rx.hit_test(3, 1), Some(A));
    let mut change = full(3);
    change.full = false;
    change.transform = 1;
    change.logical = Size { w: 1, h: 2 };
    change.scale_120 = 240;
    let meta = encode(change, &[]);
    let offer = rx.offer(&meta, 1, Some(Xrgb8888)).unwrap();
    assert_eq!(offer.payload_len(), 0);
    offer.accept(vec![]).unwrap();
    assert_eq!(rx.hit_test(3, 1), None);
    rx.copy_frame(|frame, _| {
        assert_eq!(frame.layers.len(), 1);
        assert_eq!(frame.layers[0].state.transform, 1);
        Ok(())
    })
    .unwrap()
    .unwrap();

    change.serial = 7;
    let patch = encode(
        change,
        &[Rect {
            x: 1,
            y: 0,
            w: 2,
            h: 2,
        }],
    );
    assert_eq!(
        rx.offer(&patch, 1, Some(Xrgb8888)).err(),
        Some(Error::Stale)
    );
    let offer = rx.offer(&patch, 3, Some(Xrgb8888)).unwrap();
    assert_eq!(offer.payload_len(), 16);
    assert_eq!(offer.accept(vec![7; 15]), Err(Error::Invalid));
    assert_eq!(rx.image(A).unwrap().bytes(), &[1; 32]);
    assert!(rx.copy_frame(|_, _| Ok(())).unwrap().is_none());
    rx.offer(&patch, 3, Some(Xrgb8888))
        .unwrap()
        .accept(vec![7; 16])
        .unwrap();
    let updated = rx.image(A).unwrap();
    assert_eq!(updated.bytes().as_ptr(), first);
    assert_eq!(
        updated.bytes(),
        [&[1; 4][..], &[7; 8][..], &[1; 4][..]].concat().repeat(2)
    );
    assert_eq!(
        rx.offer(&patch, 3, Some(Xrgb8888)).err(),
        Some(Error::Stale)
    );
    let mut retry = change;
    retry.serial += 1;
    let band = encode(
        retry,
        &[Rect {
            x: 0,
            y: 0,
            w: 4,
            h: 1,
        }],
    );
    rx.offer(&band, 7, Some(Xrgb8888))
        .unwrap()
        .accept(vec![11; 16])
        .unwrap();
    assert_eq!(&rx.image(A).unwrap().bytes()[..16], &[11; 16]);
    assert_eq!(
        rx.copy_frame::<()>(|_, _| Err(Error::Busy)),
        Err(Error::Busy)
    );
    rx.copy_frame(|frame, _| {
        assert_eq!(frame.layers[0].damage, Damage::Full);
        Ok(())
    })
    .unwrap()
    .unwrap();
}

#[test]
fn resource_limits_and_reconnect_are_enforced_before_copy() {
    let mut rx = init();
    rx.create(B, Source::Windows).unwrap();
    let mut c = full(2);
    c.session = 16;
    assert_eq!(
        rx.offer(&encode(c, &[]), 0, Some(Xrgb8888)).err(),
        Some(Error::Stale)
    );
    c.session = 17;
    c.surface = B;
    c.buffer = Some(A);
    assert_eq!(
        rx.offer(&encode(c, &[]), 0, Some(Xrgb8888)).err(),
        Some(Error::Capacity)
    );
    c.surface = A;
    c.pixels = Size {
        w: u32::MAX,
        h: u32::MAX,
    };
    assert_eq!(
        rx.offer(&encode(c, &[]), 0, Some(Xrgb8888)).err(),
        Some(Error::Invalid)
    );
    let mut dup = full(2);
    dup.full = false;
    assert_eq!(
        rx.offer(&encode(dup, &[DIM.rect(), DIM.rect()]), 1, Some(Xrgb8888))
            .err(),
        Some(Error::Capacity)
    );
    assert_eq!(rx.resident_bytes(), 32);
    let detach = encode(Commit::detach(17, 2, A), &[]);
    rx.offer(&detach, 0, None).unwrap().accept(vec![]).unwrap();
    assert!(rx.image(A).is_none());
    assert_eq!(rx.resident_bytes(), 0);
    assert_eq!(rx.hit_test(0, 0), None);
    rx.destroy(A).unwrap();
    assert_eq!(rx.create(A, Source::Wayland), Err(Error::Stale));
    rx.create(Key::new(A.id, 2).unwrap(), Source::Wayland)
        .unwrap();
    assert_eq!(
        rx.offer(&encode(full(3), &[]), 0, Some(Xrgb8888)).err(),
        Some(Error::Stale)
    );
}

#[test]
fn an_existing_copy_is_never_an_authorization_for_another_window() {
    let mut rx = Receiver::new(17, 128).unwrap();
    rx.create(A, Source::Wayland).unwrap();
    rx.create(B, Source::Wayland).unwrap();
    rx.offer(&encode(full(1), &[]), 0, Some(Xrgb8888))
        .unwrap()
        .accept(vec![1; 32])
        .unwrap();
    let mut foreign = full(2);
    foreign.surface = B;
    assert_eq!(
        rx.offer(&encode(foreign, &[]), 0, Some(Xrgb8888))
            .unwrap()
            .accept(vec![2; 32]),
        Err(Error::Busy)
    );
    foreign.buffer = Some(A);
    rx.offer(&encode(foreign, &[]), 0, Some(Xrgb8888))
        .unwrap()
        .accept(vec![3; 32])
        .unwrap();
    assert_eq!(rx.image(A).unwrap().bytes(), &[1; 32]);
    assert_eq!(rx.image(B).unwrap().bytes(), &[3; 32]);
    assert_eq!(rx.resident_bytes(), 64);
    rx.destroy(B).unwrap();
    assert_eq!(rx.resident_bytes(), 32);
    rx.destroy(A).unwrap();
    assert_eq!(rx.resident_bytes(), 0);
}
