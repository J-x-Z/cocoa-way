use cocoa_way_core::{
    Damage, Format, Key, Rect, Size, Source,
    raster::{Image, Receiver},
    wire::{Commit, MAX_LEN},
};
use cocoa_way_surface_metal::{ErrorKind, MetalReceiver};

struct Fixture {
    rx: Receiver,
    commit: Commit,
    format: Format,
}

impl Fixture {
    fn new(w: u32, h: u32, format: Format) -> Self {
        let mut rx = Receiver::new(1, 10 << 20).unwrap();
        let surface = Key::new(1, 1).unwrap();
        rx.create(surface, Source::Wayland).unwrap();
        let size = Size { w, h };
        let commit = Commit {
            session: 1,
            serial: 0,
            surface,
            buffer: Some(Key::new(2, 1).unwrap()),
            logical: size,
            pixels: size,
            scale_120: 120,
            transform: 0,
            full: true,
        };
        Self { rx, commit, format }
    }

    fn update(&mut self, damage: &Damage, bytes: Vec<u8>) -> &Image {
        let mut packet = [0; MAX_LEN];
        let (base, rects) = match damage {
            Damage::Full => (0, &[][..]),
            Damage::Pixels(rs) => (self.commit.serial, rs.as_slice()),
        };
        self.commit.serial += 1;
        self.commit.full = base == 0;
        let n = self.commit.encode(rects, &mut packet).unwrap();
        self.rx
            .offer(&packet[..n], base, Some(self.format))
            .unwrap()
            .accept(bytes)
            .unwrap();
        self.rx.image(self.commit.surface).unwrap()
    }
}

fn check<P: std::ops::Deref<Target = [u8]>>(gpu: &mut MetalReceiver, image: &Image<P>, work: bool) {
    let out = gpu.readback_blocking().unwrap();
    let size = image.desc.pixels;
    assert_eq!(
        (out.serial, out.width, out.height),
        (image.serial, size.w, size.h)
    );
    assert_eq!(out.bgra.len(), image.bytes().len());
    let (actual, _) = out.bgra.as_chunks::<4>();
    let (expected, _) = image.bytes().as_chunks::<4>();
    for (i, (gpu, src)) in actual.iter().zip(expected).enumerate() {
        let a = if image.desc.format == Format::Xrgb8888 {
            255
        } else {
            src[3]
        };
        assert_eq!(*gpu, [src[0], src[1], src[2], a], "pixel {i}");
    }
    eprintln!(
        "{}x{} {:?} serial={} gpu_ns={:?}",
        size.w, size.h, image.desc.format, image.serial, out.gpu_ns
    );
    if work {
        assert!(out.gpu_ns.is_some_and(|t| t > 0));
    } else {
        assert_eq!(out.gpu_ns, None);
    }
}

#[cfg(feature = "late-latch")]
#[test]
fn deferred_full_images_preserve_the_latest_base_and_rebase_patches() {
    use cocoa_way_surface_metal::{FrameLatch, LatchPoll};
    let mut gpu = MetalReceiver::new().unwrap();
    gpu.prepare_present().unwrap();
    let mut latch = FrameLatch::default();
    let mut f = Fixture::new(30, 19, Format::Xrgb8888);
    const LEN: usize = 30 * 19 * 4;
    let full = || Damage::Full;
    let first = f.update(&full(), vec![11; LEN]);
    assert!(!latch.offer(&gpu, first, &mut full(), true).unwrap());
    gpu.submit(first, &full()).unwrap();
    check(&mut gpu, first, true);

    let second = f.update(&full(), vec![20; LEN]);
    assert!(latch.offer(&gpu, second, &mut full(), true).unwrap());
    let third = f.update(&full(), vec![30; LEN]);
    assert!(latch.offer(&gpu, third, &mut full(), true).unwrap());
    assert!(latch.offer(&gpu, third, &mut full(), true).is_err());
    assert_eq!(latch.poll(&mut gpu).unwrap(), LatchPoll::Ready);
    check(&mut gpu, third, true);
    assert_eq!(latch.poll(&mut gpu).unwrap(), LatchPoll::Ready);
    assert_eq!(
        (latch.uploaded, latch.coalesced, latch.staged_bytes),
        (1, 1, LEN as u64)
    );

    let next = f.update(&full(), vec![40; LEN]);
    assert!(latch.offer(&gpu, next, &mut full(), true).unwrap());
    let held = next.lease();
    let base = next.bytes().as_ptr();
    let mut patch = Damage::Pixels(vec![Rect {
        x: 3,
        y: 2,
        w: 5,
        h: 4,
    }]);
    let patched = f.update(&patch, vec![51; 80]);
    assert_eq!(base, patched.bytes().as_ptr());
    assert!(held.acquire().is_none());
    assert_eq!(latch.poll(&mut gpu).unwrap(), LatchPoll::AwaitUpdate);
    assert!(!latch.offer(&gpu, patched, &mut patch, false).unwrap());
    assert_eq!(patch, Damage::Full);
    assert_eq!(latch.rebased, 1);
    gpu.submit(patched, &patch).unwrap();
    check(&mut gpu, patched, true);
    let mut last = Damage::Pixels(vec![Rect {
        x: 2,
        y: 3,
        w: 1,
        h: 1,
    }]);
    let tail = f.update(&last, vec![88; 4]);
    assert!(latch.offer(&gpu, tail, &mut last, true).unwrap());
    let both = tail.lease().acquire().unwrap();
    let mut overlap = Damage::Pixels(vec![Rect {
        x: 2,
        y: 3,
        w: 1,
        h: 1,
    }]);
    let final_image = f.update(&overlap, vec![99; 4]);
    assert_eq!(both.bytes()[(3 * 30 + 2) * 4], 88);
    assert!(latch.offer(&gpu, final_image, &mut overlap, true).unwrap());
    assert_eq!(latch.poll(&mut gpu).unwrap(), LatchPoll::Ready);
    assert_eq!(
        latch.staged_bytes,
        LEN as u64
            + if cocoa_way_kernels::engine() == "rust" {
                8
            } else {
                4
            }
    );
    check(&mut gpu, final_image, true);
    // Both packets update the same sub-viewport. Their sum exceeds a
    // complete image, but the union does not.
    let before = latch.staged_bytes;
    let viewport = Rect {
        x: 1,
        y: 2,
        w: 28,
        h: 16,
    };
    for byte in [22, 33] {
        let mut patch = Damage::Pixels(vec![viewport]);
        let next = f.update(&patch, vec![byte; 28 * 16 * 4]);
        assert!(latch.offer(&gpu, next, &mut patch, true).unwrap());
    }
    assert_eq!(latch.poll(&mut gpu).unwrap(), LatchPoll::Ready);
    assert_eq!(
        latch.staged_bytes - before,
        if cocoa_way_kernels::engine() == "rust" {
            LEN as u64
        } else {
            28 * 16 * 4
        }
    );
    check(&mut gpu, f.rx.image(f.commit.surface).unwrap(), true);
    let mut end = Damage::Full;
    assert!(
        latch
            .offer(&gpu, f.update(&end, vec![9; LEN]), &mut end, true)
            .unwrap()
    );
    latch.clear();
    assert_eq!(latch.abandoned, 1);
    assert_eq!(
        latch.offered,
        latch.coalesced + latch.uploaded + latch.rebased + latch.abandoned
    );
}

#[cfg(feature = "present")]
#[test]
fn sibling_windows_keep_independent_rasters_without_display_ticks() {
    let mut a = MetalReceiver::new().unwrap();
    a.prepare_present().unwrap();
    let mut fixture_a = Fixture::new(30, 19, Format::Xrgb8888);
    let surface_a = fixture_a.update(&Damage::Full, vec![63; 30 * 19 * 4]);
    a.submit(surface_a, &Damage::Full).unwrap();
    let mut b = a.sibling().unwrap();
    assert!(!b.can_present());
    let mut fixture_b = Fixture::new(19, 30, Format::Xrgb8888);
    let surface_b = fixture_b.update(&Damage::Full, vec![42; 19 * 30 * 4]);
    b.submit(surface_b, &Damage::Full).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    b.after_uploads(move || {
        let _ = tx.send(());
    })
    .unwrap();
    rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
    assert!(b.can_present());
    check(&mut b, surface_b, true);
    drop(b);
    assert!(a.can_present());
    check(&mut a, surface_a, true);
}

#[cfg(feature = "game-session")]
#[test]
fn shared_receive_preserves_in_flight_pixels_and_rebases_the_next_frame() {
    use cocoa_way_core::{
        raster::{Channel, FrameReceiver},
        transport::{Hello, LIVE},
    };
    use cocoa_way_surface_metal::{ReceivePool, UploadRetry};
    use std::os::unix::net::UnixStream;
    let hello = Hello {
        session: 1,
        lanes: LIVE,
        required: LIVE,
        max_chunk: 4096,
    };
    let link = hello.agree(hello).unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let (c, d) = UnixStream::pair().unwrap();
    let mut tx = Channel::new(link, a, c).unwrap();
    let mut rx = Channel::new(link, b, d).unwrap();
    let mut commit = Fixture::new(320, 180, Format::Argb8888).commit;
    let key = commit.surface;
    let full = commit.pixels.rect();
    let patch = Rect {
        x: 7,
        y: 5,
        w: 1,
        h: 1,
    };
    let middle = Rect {
        x: 0,
        y: 19,
        w: 320,
        h: 120,
    };
    let narrow = Rect {
        x: 15,
        y: 145,
        w: 9,
        h: 7,
    };
    let len = 320 * 180 * 4;
    let worker = std::thread::spawn(move || {
        tx.create(key).unwrap();
        for (id, rects, n) in [
            (1, &[][..], len),
            (2, &[patch][..], 4),
            (3, &[full][..], len),
            (4, &[middle][..], 120 * 320 * 4),
            (5, &[patch, narrow][..], 4 + 9 * 7 * 4),
        ] {
            let mut wire = [0; MAX_LEN];
            commit.serial = id;
            commit.full = id == 1;
            let size = commit.encode(rects, &mut wire).unwrap();
            tx.transfer(
                &wire[..size],
                id - 1,
                Some(Format::Argb8888),
                &vec![id as u8; n],
            )
            .unwrap();
        }
    });

    let mut pool = ReceivePool::new(true);
    let mut scene = FrameReceiver::new(1, len).unwrap();
    let mut receive = |scene: &mut FrameReceiver<_>| {
        rx.receive_into(scene, Source::Wayland, &mut pool, |_, _| Ok(()))
            .unwrap();
        scene.copy_frame(|_, _| Ok(())).unwrap();
    };
    receive(&mut scene); // create
    receive(&mut scene);
    let mut gpu = MetalReceiver::new().unwrap();
    #[cfg(feature = "linear-game")]
    let linear = MetalReceiver::linear_game_frames;
    #[cfg(not(feature = "linear-game"))]
    let linear = |_: &MetalReceiver| 0_u64;
    let mut retry = UploadRetry::default();
    let first = scene.image(key).unwrap().lease().acquire().unwrap();
    let sub = gpu
        .poll_ordered(&first, &Damage::Full, &mut retry)
        .unwrap()
        .unwrap();
    assert_eq!((sub.uploaded_bytes, sub.shared_bytes), (0, len));
    let first_linear = linear(&gpu);
    receive(&mut scene); // one pixel while the previous reader holds a lease
    assert_eq!(first.bytes(), vec![1; len]);
    check(&mut gpu, &first, first_linear == 0);
    let second = scene.image(key).unwrap();
    let sub = gpu
        .poll_ordered(second, &Damage::Pixels(vec![patch]), &mut retry)
        .unwrap()
        .unwrap();
    // A sampled snapshot is immutable; the first patch must rebuild the base.
    let bytes = if first_linear != 0 { len } else { 4 };
    assert_eq!((sub.uploaded_bytes, sub.shared_bytes), (0, bytes));
    assert_eq!(linear(&gpu), first_linear);
    check(&mut gpu, second, true);
    receive(&mut scene); // a full rectangle, still a delta on the wire
    let third = scene.image(key).unwrap();
    let sub = gpu
        .poll_ordered(third, &Damage::Pixels(vec![full]), &mut retry)
        .unwrap()
        .unwrap();
    assert_eq!((sub.uploaded_bytes, sub.shared_bytes), (0, len));
    let third_linear = linear(&gpu) != first_linear;
    check(&mut gpu, third, !third_linear);
    let held = third.lease().acquire().unwrap();
    receive(&mut scene);
    let fourth = scene.image(key).unwrap();
    let mut expected = vec![3; len];
    expected[19 * 1280..139 * 1280].fill(4);
    assert_eq!(fourth.bytes(), expected);
    assert_eq!(held.bytes(), vec![3; len]);
    let sub = gpu
        .poll_ordered(fourth, &Damage::Pixels(vec![middle]), &mut retry)
        .unwrap()
        .unwrap();
    let bytes = if third_linear { len } else { 120 * 1280 };
    assert_eq!((sub.uploaded_bytes, sub.shared_bytes), (0, bytes));
    check(&mut gpu, fourth, true);
    receive(&mut scene);
    let fifth = scene.image(key).unwrap();
    for r in [patch, narrow] {
        for y in r.y as usize..r.y as usize + r.h as usize {
            let x = y * 1280 + r.x as usize * 4;
            expected[x..x + r.w as usize * 4].fill(5);
        }
    }
    assert_eq!(fifth.bytes(), expected);
    let sub = gpu
        .poll_ordered(fifth, &Damage::Pixels(vec![patch, narrow]), &mut retry)
        .unwrap()
        .unwrap();
    assert_eq!((sub.uploaded_bytes, sub.shared_bytes), (0, 4 + 9 * 7 * 4));
    check(&mut gpu, fifth, true);
    assert_eq!(first.bytes(), vec![1; len]);
    worker.join().unwrap();
}

#[test]
fn decorated_1080p_has_bounded_game_only_headroom() {
    let mut gpu = MetalReceiver::new().unwrap();
    let mut f = Fixture::new(1936, 1119, Format::Xrgb8888);
    let image = f.update(&Damage::Full, vec![41; 1936 * 1119 * 4]);
    let frame = gpu.submit(image, &Damage::Full);
    if cfg!(feature = "game-session") {
        frame.unwrap();
        check(&mut gpu, image, true);
    } else {
        assert_eq!(frame.unwrap_err().kind(), ErrorKind::InvalidInput);
    }

    let mut f = Fixture::new(2048, 1153, Format::Xrgb8888);
    let oversized = f.update(&Damage::Full, vec![0; 2048 * 1153 * 4]);
    let err = gpu.submit(oversized, &Damage::Full).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert!(err.to_string().contains("2048x1153"));
}

#[test]
fn borrowed_frame_is_checked_and_not_retained_after_staging() {
    use cocoa_way_surface_metal::Raster;
    let mut gpu = MetalReceiver::new().unwrap();
    let mut f = Fixture::new(31, 12, Format::Xrgb8888);
    let image = f.update(&Damage::Full, vec![41; 31 * 12 * 4]);
    let mut bytes = image.bytes().to_vec();
    for len in [0, bytes.len() - 1] {
        let bad = Raster {
            bytes: &bytes[..len],
            ..image.into()
        };
        assert_eq!(
            gpu.submit_raster(bad, &Damage::Full).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
    }
    let frame = Raster {
        bytes: &bytes,
        ..image.into()
    };
    gpu.submit_raster(frame, &Damage::Full).unwrap();
    bytes.fill(235);
    check(&mut gpu, image, true);
}

#[test]
fn xrgb_partial_and_queued_updates() {
    let mut gpu = MetalReceiver::new().unwrap();
    let mut f = Fixture::new(250, 250, Format::Xrgb8888);
    let bytes = (0..250u8)
        .flat_map(|y| (0..250u8).flat_map(move |x| [x, y, x ^ y, 0]))
        .collect();
    let image = f.update(&Damage::Full, bytes);
    let first = gpu.submit(image, &Damage::Full).unwrap();
    assert_eq!((first.serial, first.uploaded_bytes), (1, 250_000));
    check(&mut gpu, image, true);

    let patches = Damage::Pixels(vec![
        Rect {
            x: 37,
            y: 81,
            w: 7,
            h: 3,
        },
        Rect {
            x: 249,
            y: 249,
            w: 1,
            h: 1,
        },
    ]);
    let bytes = (0..22u8).flat_map(|i| [200, i, 51, 9]).collect();
    let image = f.update(&patches, bytes);
    assert_eq!(gpu.submit(image, &patches).unwrap().uploaded_bytes, 88);
    // Mutate overlapping host pixels immediately, without waiting for the GPU.
    let row = Damage::Pixels(vec![Rect {
        x: 0,
        y: 82,
        w: 250,
        h: 1,
    }]);
    let image = f.update(&row, [5, 90, 63, 17].repeat(250));
    assert_eq!(gpu.submit(image, &row).unwrap().uploaded_bytes, 1000);
    let last = Damage::Pixels(vec![Rect {
        x: 4,
        y: 82,
        w: 1,
        h: 1,
    }]);
    let image = f.update(&last, vec![15, 207, 1, 128]);
    assert_eq!(gpu.submit(image, &last).unwrap().uploaded_bytes, 4);
    check(&mut gpu, image, true);
}

#[test]
fn overlapping_damage_stages_the_final_image_once() {
    let mut gpu = MetalReceiver::new().unwrap();
    let mut f = Fixture::new(40, 20, Format::Xrgb8888);
    let first = f.update(&Damage::Full, vec![0; 40 * 20 * 4]);
    gpu.submit(first, &Damage::Full).unwrap();
    check(&mut gpu, first, true);

    let a = Rect {
        x: 4,
        y: 3,
        w: 10,
        h: 5,
    };
    let b = Rect { x: 10, ..a };
    let patches = Damage::Pixels(vec![a, b]);
    let pixels = [[1, 2, 3, 0].repeat(50), [4, 5, 6, 0].repeat(50)].concat();
    let image = f.update(&patches, pixels);
    let submit = gpu.submit(image, &patches).unwrap();
    let width = if cocoa_way_kernels::engine() == "rust" {
        20
    } else {
        16
    };
    assert_eq!(submit.uploaded_bytes, width * 5 * 4);
    check(&mut gpu, image, true);
}

#[test]
fn resize_and_format_switch_rebuild_even_with_empty_damage() {
    let mut gpu = MetalReceiver::new().unwrap();
    let mut f = Fixture::new(250, 250, Format::Xrgb8888);
    let image = f.update(&Damage::Full, [1, 2, 3, 0].repeat(250 * 250));
    gpu.submit(image, &Damage::Full).unwrap();

    f.commit.logical = Size { w: 640, h: 360 };
    f.commit.pixels = f.commit.logical;
    let empty = Damage::Pixels(vec![]);
    for (id, format) in [(3, Format::Xrgb8888), (4, Format::Argb8888)] {
        f.commit.buffer = Some(Key::new(id, 1).unwrap());
        f.format = format;
        let image = f.update(&Damage::Full, [14, 7, 2, 21].repeat(640 * 360));
        assert_eq!(gpu.submit(image, &empty).unwrap().uploaded_bytes, 921_600);
        check(&mut gpu, image, true);
    }
}

#[test]
fn argb_recovery_rebuilds_the_entire_retained_image() {
    let mut gpu = MetalReceiver::new().unwrap();
    let mut f = Fixture::new(640, 360, Format::Argb8888);
    let image = f.update(&Damage::Full, [9, 35, 76, 111].repeat(640 * 360));
    assert_eq!(
        gpu.submit(image, &Damage::Full).unwrap().uploaded_bytes,
        921_600
    );
    check(&mut gpu, image, true);

    let r = Rect {
        x: 514,
        y: 17,
        w: 3,
        h: 2,
    };
    let image = f.update(&Damage::Pixels(vec![r]), vec![0; 24]);
    let bad = Damage::Pixels(vec![r, Rect { x: 639, ..r }]);
    assert_eq!(
        gpu.submit(image, &bad).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(
        gpu.readback_blocking().unwrap_err().kind(),
        ErrorKind::NotFound
    );
    let next = Damage::Pixels(vec![Rect { x: 1, y: 47, ..r }]);
    let image = f.update(&next, [5, 0, 11, 12].repeat(6));
    assert_eq!(gpu.submit(image, &next).unwrap().uploaded_bytes, 921_600);
    check(&mut gpu, image, true);

    let image = f.update(&next, [3, 2, 1, 5].repeat(6));
    assert_eq!(gpu.submit(image, &next).unwrap().uploaded_bytes, 24);
    check(&mut gpu, image, true);
    let none = Damage::Pixels(vec![]);
    let image = f.update(&none, vec![]);
    assert_eq!(gpu.submit(image, &none).unwrap().uploaded_bytes, 0);
    check(&mut gpu, image, false);
    assert!(gpu.submit(image, &Damage::Full).is_err());
    assert!(gpu.readback_blocking().is_err());
}
