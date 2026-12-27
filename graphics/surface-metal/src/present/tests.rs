use super::*;
use cocoa_way_core::{
    Source,
    raster::Receiver,
    wire::{Commit, MAX_LEN},
};
use objc2_metal::MTLCommandBufferStatus as Status;

#[test]
fn presentation_requires_a_positive_finite_display_time() {
    for value in [0.0, -0.0, -1.0, f64::NAN, f64::INFINITY, 42.125] {
        for drawable_first in [true, false] {
            let receipt = Presentation::new(19);
            assert!(receipt.is_pending());
            assert_eq!(receipt.command_status(), None);
            assert!(!receipt.drawable_returned_zero());
            let display = receipt.clone();
            let draw = || display.callbacks.drawable.set(value).unwrap();
            let complete = || receipt.callbacks.command.set(Status::Completed).unwrap();
            let check_pending = || {
                assert!(receipt.is_pending());
                assert_eq!(receipt.presented_time(), None);
            };
            if drawable_first {
                draw();
                check_pending();
                complete();
            } else {
                complete();
                check_pending();
                draw();
            }
            assert!(!receipt.is_pending());
            assert_eq!(receipt.drawable_returned_zero(), value == 0.0);
            assert_eq!(receipt.presented_time(), (value == 42.125).then_some(value));
        }
    }
}

#[test]
fn command_error_is_terminal_regardless_of_drawable_order() {
    for value in [0.0, 42.125] {
        for drawable_first in [true, false] {
            let receipt = Presentation::new(20);
            if drawable_first {
                receipt.callbacks.drawable.set(value).unwrap();
            }
            receipt.callbacks.command.set(Status::Error).unwrap();
            assert!(!receipt.is_pending());
            assert_eq!(receipt.presented_time(), None);
            if !drawable_first {
                receipt.callbacks.drawable.set(value).unwrap();
            }
            assert_eq!(receipt.command_status(), Some(Status::Error));
            assert!(!receipt.is_pending());
            assert_eq!(receipt.presented_time(), None);
            assert_eq!(receipt.drawable_returned_zero(), value == 0.0);
        }
    }
}

#[test]
fn viewport_stays_in_bounds_for_odd_and_thin_targets() {
    let size = Size { w: 16, h: 9 };
    let v = viewport(size, 32, 25);
    assert_eq!(
        (v.originX, v.originY, v.width, v.height),
        (0., 3., 32., 18.)
    );
    let v = viewport(Size { w: 1, h: 4096 }, 5, 1);
    assert_eq!((v.originX, v.originY, v.width, v.height), (2., 0., 1., 1.));
}

fn upload(
    gpu: &mut MetalReceiver,
    serial: u64,
    size: Size,
    pixels: &[[u8; 4]],
) -> Result<Submission> {
    let mut rx = Receiver::new(1, 4 << 20).unwrap();
    let surface = Key::new(1, 1).unwrap();
    rx.create(surface, Source::Wayland).unwrap();
    let commit = Commit {
        session: 1,
        serial,
        surface,
        buffer: Some(Key::new(2, 1).unwrap()),
        logical: size,
        pixels: size,
        scale_120: 120,
        transform: 0,
        full: true,
    };
    let mut packet = [0; MAX_LEN];
    let n = commit.encode(&[], &mut packet).unwrap();
    rx.offer(&packet[..n], 0, Some(Format::Argb8888))
        .unwrap()
        .accept(pixels.concat())
        .unwrap();
    gpu.submit(rx.image(surface).unwrap(), &Damage::Full)
}

fn target(gpu: &MetalReceiver, w: usize, h: usize) -> Metal<dyn MTLTexture> {
    // SAFETY: Fixed small nonzero 2D dimensions, no mip levels beyond zero.
    let desc = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::BGRA8Unorm,
            w,
            h,
            false,
        )
    };
    desc.setStorageMode(MTLStorageMode::Shared);
    desc.setUsage(MTLTextureUsage::RenderTarget);
    gpu.device().newTextureWithDescriptor(&desc).unwrap()
}

fn read_pixels(target: &ProtocolObject<dyn MTLTexture>) -> Vec<[u8; 4]> {
    let (w, h) = (target.width(), target.height());
    let mut pixels = vec![[0; 4]; w * h];
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: grid(w as u32, h as u32),
    };
    // SAFETY: The shared target is idle and the buffer fits its full BGRA8 region.
    unsafe {
        target.getBytes_bytesPerRow_fromRegion_mipmapLevel(
            NonNull::from(pixels.as_mut_slice()).cast(),
            w * 4,
            region,
            0,
        );
    }
    pixels
}

#[test]
fn scaled_premultiplied_bgra_and_letterbox() {
    let mut gpu = MetalReceiver::new().unwrap();
    gpu.prepare_present().unwrap();
    assert!(!gpu.can_present());
    let size = Size { w: 2, h: 2 };
    let pixels = [
        [0, 0, 240, 255],
        [0, 120, 0, 128],
        [0, 0, 0, 0],
        [200, 0, 0, 255],
    ];
    upload(&mut gpu, 1, size, &pixels).unwrap();
    assert!(gpu.can_present());
    let presenter = gpu.presenter.as_ref().unwrap();
    presenter.in_flight.store(MAX_PRESENTS, Ordering::Relaxed);
    assert!(!gpu.can_present());
    presenter.in_flight.store(0, Ordering::Relaxed);

    for (w, h, x, y) in [(6, 4, 1, 0), (4, 6, 0, 1)] {
        let target = target(&gpu, w, h);
        let cmd = presenter
            .encode(
                &gpu.queue,
                gpu.frame.as_ref().unwrap(),
                &target,
                size,
                &mut [],
            )
            .unwrap();
        let receipt = Presentation::new(1);
        receipt.track_command(&cmd, &presenter.in_flight);
        assert_eq!(presenter.in_flight.load(Ordering::Acquire), 1);
        cmd.commit();
        // SAFETY: Only the offscreen test synchronizes its own committed render for inspection.
        unsafe { cmd.waitUntilCompleted() };
        assert_eq!(cmd.status(), Status::Completed);
        assert_eq!(presenter.in_flight.load(Ordering::Acquire), 0);
        assert_eq!(receipt.command_status(), Some(Status::Completed));
        assert!(receipt.is_pending());
        assert_eq!(receipt.presented_time(), None);
        let pixels = read_pixels(&target);
        let pixel = |i: usize, j: usize| pixels[j * w + i];
        assert_eq!(pixel(0, 0), [16, 16, 16, 255]);
        assert_eq!(pixel(w - 1, h - 1), [16, 16, 16, 255]);
        assert_eq!(pixel(x, y), [0, 0, 240, 255]);
        assert_eq!(pixel(x + 3, y), [8, 128, 8, 255]);
        assert_eq!(pixel(x, y + 3), [16, 16, 16, 255]);
        assert_eq!(pixel(x + 3, y + 3), [200, 0, 0, 255]);
        // Quarter of the way from opaque red to half-transparent green.
        assert_eq!(pixel(x + 1, y), [2, 32, 182, 255]);
    }
}

#[test]
fn popup_stack_clips_uv_and_blends_in_root_logical_space() {
    let mut root = MetalReceiver::new().unwrap();
    root.prepare_present().unwrap();
    let logical = Size { w: 4, h: 3 };
    let base = [40, 80, 120, 255];
    upload(&mut root, 7, Size { w: 1, h: 1 }, &[base]).unwrap();
    let presenter = root.presenter.as_ref().unwrap();

    // Both targets fit an 8x6 content area. The first visible texel of the
    // back popup must be (2,2), not its top-left or a stretched sample.
    for (w, h, left, top) in [(12, 6, 2, 0), (8, 10, 0, 2)] {
        let target = target(&root, w, h);
        let mut back = root.overlay().unwrap();
        let mut front = back.overlay().unwrap();
        let mut pixels = [[0, 100, 0, 128]; 48];
        pixels[2 * 8 + 2] = [20, 200, 15, 255];
        upload(&mut back, 1, Size { w: 8, h: 6 }, &[[0; 4]; 48]).unwrap();
        upload(&mut back, 2, Size { w: 8, h: 6 }, &pixels).unwrap();
        upload(&mut front, 25, Size { w: 1, h: 1 }, &[[0, 0, 64, 128]]).unwrap();
        let cmd = presenter
            .encode(
                &root.queue,
                root.frame.as_ref().unwrap(),
                &target,
                logical,
                &mut [
                    Overlay {
                        source: &mut back,
                        x: -1,
                        y: -1,
                        logical,
                    },
                    Overlay {
                        source: &mut front,
                        x: 2,
                        y: 1,
                        logical: Size { w: 3, h: 3 },
                    },
                ],
            )
            .unwrap();
        // Command resources must outlive popup dismissal, even before commit.
        drop((back, front));
        cmd.commit();
        // SAFETY: Only this test waits for its committed offscreen render.
        unsafe { cmd.waitUntilCompleted() };
        assert_eq!(cmd.status(), Status::Completed);
        let output = read_pixels(&target);
        for j in 0..h {
            for i in 0..w {
                let expected = match (i.checked_sub(left), j.checked_sub(top)) {
                    (Some(0), Some(0)) => [20, 200, 15, 255],
                    (Some(4..=5), Some(2..=3)) => [10, 70, 94, 255], // front over back
                    (Some(0..=5), Some(0..=3)) => [20, 140, 60, 255],
                    (Some(4..=7), Some(2..=5)) => [20, 40, 124, 255],
                    (Some(0..=7), Some(0..=5)) => base,
                    _ => [16, 16, 16, 255],
                };
                assert_eq!(output[j * w + i], expected, "{w}x{h} at {i},{j}");
            }
        }
    }
}

#[test]
fn popup_validation_rejects_foreign_missing_and_invalidated_frames() {
    let mut root = MetalReceiver::new().unwrap();
    root.prepare_present().unwrap();
    let size = Size { w: 1, h: 1 };
    let pixel = [[0, 1, 2, 255]];
    upload(&mut root, 1, size, &pixel).unwrap();
    let target = target(&root, 1, 1);
    let encode = |logical, overlays: &mut [Overlay<'_>]| {
        root.presenter.as_ref().unwrap().encode(
            &root.queue,
            root.frame.as_ref().unwrap(),
            &target,
            logical,
            overlays,
        )
    };
    let bad = Size { w: 0, h: 1 };
    assert_eq!(
        encode(bad, &mut []).err().unwrap().kind(),
        ErrorKind::InvalidInput
    );
    let check = |source: &mut MetalReceiver, logical| {
        encode(
            size,
            &mut [Overlay {
                source,
                x: i32::MIN,
                y: 0,
                logical,
            }],
        )
        .err()
        .unwrap()
        .kind()
    };
    let mut foreign = root.sibling().unwrap();
    upload(&mut foreign, 1, size, &pixel).unwrap();
    assert_eq!(check(&mut foreign, size), ErrorKind::InvalidInput);
    let mut child = root.overlay().unwrap();
    assert_eq!(check(&mut child, size), ErrorKind::NotFound);
    upload(&mut child, 1, size, &pixel).unwrap();
    assert_eq!(check(&mut child, bad), ErrorKind::InvalidInput);
    assert_eq!(
        check(&mut child, Size { w: 1, h: u32::MAX }),
        ErrorKind::InvalidInput
    );
    assert_eq!(
        upload(&mut child, 1, size, &pixel).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(check(&mut child, size), ErrorKind::NotFound);
    assert!(root.can_present());
}

#[test]
fn eight_popups_are_allowed_and_fully_offscreen_sources_do_not_draw() {
    let mut root = MetalReceiver::new().unwrap();
    root.prepare_present().unwrap();
    let size = Size { w: 1, h: 1 };
    upload(&mut root, 1, size, &[[0, 0, 0, 255]]).unwrap();
    let target = target(&root, 1, 1);
    let mut children: Vec<_> = (0..9)
        .map(|i| {
            let mut child = root.overlay().unwrap();
            upload(&mut child, 1, size, &[[i, 0, 0, 255]]).unwrap();
            child
        })
        .collect();
    let mut layers: Vec<_> = children
        .iter_mut()
        .enumerate()
        .map(|(i, source)| Overlay {
            source,
            x: if i == 6 {
                i32::MIN
            } else if i == 7 {
                i32::MAX
            } else {
                0
            },
            y: 0,
            logical: size,
        })
        .collect();
    let encode = |layers: &mut [Overlay<'_>]| {
        root.presenter.as_ref().unwrap().encode(
            &root.queue,
            root.frame.as_ref().unwrap(),
            &target,
            size,
            layers,
        )
    };
    assert_eq!(
        encode(&mut layers).err().unwrap().kind(),
        ErrorKind::InvalidInput
    );
    let cmd = encode(&mut layers[..8]).unwrap();
    cmd.commit();
    // SAFETY: Only this test waits for its committed offscreen render.
    unsafe { cmd.waitUntilCompleted() };
    assert_eq!(cmd.status(), Status::Completed);
    assert_eq!(read_pixels(&target), [[5, 0, 0, 255]]);
}
