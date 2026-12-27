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
        let mut rx = Receiver::new(1, 4 << 20).unwrap();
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

fn check(gpu: &mut MetalReceiver, image: &Image, work: bool) {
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
