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
    let (rx, surface) = raster(serial, size, pixels);
    gpu.submit(rx.image(surface).unwrap(), &Damage::Full)
}

fn raster(serial: u64, size: Size, pixels: &[[u8; 4]]) -> (Receiver, Key) {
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
    (rx, surface)
}

// Occupy every slot without racing GPU completion. Never commit or wait on
// these placeholders; restore the original slots before encoding/readback.
fn saturated(gpu: &mut MetalReceiver, poll: impl FnOnce(&mut MetalReceiver)) {
    let saved = std::mem::take(&mut gpu.slots);
    for slot in &mut gpu.slots {
        slot.command = Some(gpu.queue.commandBuffer().unwrap());
    }
    poll(gpu);
    gpu.slots = saved;
}

const ROW: Size = Size { w: 3, h: 1 };
const INITIAL: [[u8; 4]; 3] = [[10, 20, 30, 255]; 3];
const PATCHED: [[u8; 4]; 3] = [INITIAL[0], [90, 55, 4, 255], INITIAL[2]];

fn patch(x: i32) -> Damage {
    Damage::Pixels(vec![Rect {
        x,
        y: 0,
        w: 1,
        h: 1,
    }])
}

#[test]
fn ordered_retry_preserves_dirty_base() {
    let mut gpu = MetalReceiver::new().unwrap();
    upload(&mut gpu, 1, ROW, &INITIAL).unwrap();
    let original = gpu.frame.as_ref().unwrap().pixels.texture().clone();
    let (rx, key) = raster(5, ROW, &PATCHED);
    let image = rx.image(key).unwrap();
    let mut token = UploadRetry::default();
    saturated(&mut gpu, |gpu| {
        for _ in 0..2 {
            assert!(
                gpu.poll_ordered(image, &patch(1), &mut token)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(gpu.serial, 1);
        }
    });
    let done = gpu
        .poll_ordered(image, &patch(1), &mut token)
        .unwrap()
        .unwrap();
    assert_eq!((done.serial, done.uploaded_bytes), (5, 4));
    assert!(std::ptr::eq(
        &*original,
        &**gpu.frame.as_ref().unwrap().pixels.texture()
    ));
    assert_eq!(gpu.readback_blocking().unwrap().bgra, PATCHED.concat());
}

#[test]
fn ordered_retry_replacement_forces_full() {
    let gpu = MetalReceiver::new().unwrap();
    let (rx, key) = raster(5, ROW, &PATCHED);
    let first = rx.image(key).unwrap();
    let changed = [[1, 2, 3, 255], PATCHED[1], PATCHED[2]];
    let (other, _) = raster(5, ROW, &changed);
    // In-place patch application can advance the serial without moving the Vec.
    let skipped = Raster {
        serial: 6,
        ..first.into()
    };
    for (image, damage, abandon) in [
        (skipped, patch(1), false),
        (other.image(key).unwrap().into(), patch(1), false),
        (first.into(), patch(0), false),
        (first.into(), patch(1), true),
    ] {
        let mut target = gpu.sibling().unwrap();
        upload(&mut target, 1, ROW, &INITIAL).unwrap();
        let mut token = UploadRetry::default();
        saturated(&mut target, |target| {
            assert!(
                target
                    .poll_ordered(first, &patch(1), &mut token)
                    .unwrap()
                    .is_none()
            );
        });
        if abandon {
            token = UploadRetry::default();
        }
        let done = target
            .try_upload(
                image,
                &damage,
                Some(&mut token),
                #[cfg(feature = "game-session")]
                None,
            )
            .unwrap()
            .unwrap();
        assert_eq!(done.uploaded_bytes, image.bytes.len());
        assert_eq!(target.readback_blocking().unwrap().bgra, image.bytes);
    }
}

#[test]
fn ordered_retry_cannot_change_public_submit_contract() {
    let mut gpu = MetalReceiver::new().unwrap();
    let (rx, key) = raster(5, ROW, &PATCHED);
    let image = rx.image(key).unwrap();
    upload(&mut gpu, 1, ROW, &INITIAL).unwrap();
    saturated(&mut gpu, |gpu| {
        assert_eq!(
            gpu.submit(image, &patch(1)).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
    });
    assert_eq!(
        gpu.readback_blocking().unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(gpu.submit(image, &patch(1)).unwrap().uploaded_bytes, 12);

    let (next, _) = raster(6, ROW, &INITIAL);
    let image = next.image(key).unwrap();
    let mut token = UploadRetry::default();
    saturated(&mut gpu, |gpu| {
        assert!(
            gpu.poll_ordered(image, &patch(1), &mut token)
                .unwrap()
                .is_none()
        );
    });
    assert_eq!(gpu.submit(image, &patch(1)).unwrap().uploaded_bytes, 12);
    assert_eq!(gpu.readback_blocking().unwrap().bgra, INITIAL.concat());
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

#[cfg(feature = "linear-game")]
#[test]
fn linear_game_redraws_pin_every_reader_and_rebase_patches() {
    let mut root = MetalReceiver::new().unwrap();
    root.prepare_present().unwrap();
    let mut popup = root.overlay().unwrap();
    let mut pool = ReceivePool::new(true);
    let size = Size { w: 256, h: 128 };
    let len = (size.w * size.h * 4) as usize;
    let mut snapshot = |color: [u8; 4]| {
        let mut pixels = pool.allocate(len, true);
        for p in pixels.chunks_exact_mut(4) {
            p.copy_from_slice(&color);
        }
        Arc::new(pixels)
    };
    let base = snapshot([20, 40, 60, 0]);
    let top = snapshot([100, 10, 5, 128]);
    let image = Raster {
        key: Key::new(1, 1).unwrap(),
        serial: 1,
        desc: Buffer {
            pixels: size,
            stride: size.w * 4,
            format: Format::Xrgb8888,
            storage: Storage::Copy,
        },
        bytes: &base,
    };
    let upper = Raster {
        desc: Buffer {
            format: Format::Argb8888,
            ..image.desc
        },
        bytes: &top,
        ..image
    };
    assert!(ReceivePixels::sample(&top, root.device(), &image).is_none());
    for (gpu, raster, owner, damage) in [
        (&mut root, image, &base, Damage::Full),
        (&mut popup, upper, &top, Damage::Pixels(vec![size.rect()])),
    ] {
        let sub = gpu
            .try_upload(raster, &damage, None, Some(owner))
            .unwrap()
            .unwrap();
        assert_eq!((sub.uploaded_bytes, sub.shared_bytes), (0, len));
        if !gpu.device().supportsFamily(MTLGPUFamily::Apple7) {
            assert_eq!(gpu.linear_game_frames(), 0);
            return;
        }
        assert_eq!(gpu.linear_game_frames(), 1);
        assert!(gpu.slots.iter().all(|s| s.command.is_none()));
        let tex = gpu.frame.as_ref().unwrap().pixels.texture();
        assert_eq!(tex.usage(), MTLTextureUsage::ShaderRead);
        assert_eq!((tex.bufferOffset(), tex.bufferBytesPerRow()), (0, 1024));
        assert!(std::ptr::eq(
            &*tex.buffer().unwrap(),
            ReceivePixels::input(owner, gpu.device(), &raster).unwrap()
        ));
    }
    let empty = root
        .try_upload(
            Raster { serial: 2, ..image },
            &Damage::Pixels(vec![]),
            None,
            Some(&base),
        )
        .unwrap()
        .unwrap();
    assert_eq!((empty.uploaded_bytes, empty.shared_bytes), (0, 0));
    let read = root.readback_blocking().unwrap();
    assert_eq!(read.gpu_ns, None);
    assert_eq!(&read.bgra[..4], &[20, 40, 60, 255]);

    // Deliberately defer both commits until the receiver no longer owns
    // either texture. Metal resource retention alone cannot protect the pool.
    let logical = Size { w: 4, h: 2 };
    let draws = [8, 16].map(|w| {
        let dst = target(&root, w, w / 2);
        let cmd = root
            .presenter
            .as_ref()
            .unwrap()
            .encode(
                &root.queue,
                root.frame.as_ref().unwrap(),
                &dst,
                logical,
                &mut [Overlay {
                    source: &mut popup,
                    x: 2,
                    y: 0,
                    logical: Size { w: 2, h: 2 },
                }],
            )
            .unwrap();
        (cmd, dst)
    });
    drop(popup);
    let mut changed = base.to_vec();
    changed[4..8].copy_from_slice(&[77, 55, 33, 0]);
    let update = Raster {
        serial: 3,
        bytes: &changed,
        ..image
    };
    let sub = root.submit_raster(update, &patch(1)).unwrap();
    assert_eq!((sub.uploaded_bytes, sub.shared_bytes), (len, 0));
    assert_eq!(root.linear_game_frames(), 1);
    assert!(root.frame.as_ref().unwrap().pixels.lease().is_none());
    for (i, (cmd, dst)) in draws.into_iter().enumerate() {
        for owner in [&base, &top] {
            assert_eq!(Arc::strong_count(owner), 3 - i);
        }
        cmd.commit();
        // SAFETY: only this test waits on its own committed offscreen reads.
        unsafe { cmd.waitUntilCompleted() };
        assert_eq!(cmd.status(), Status::Completed);
        for row in read_pixels(&dst).chunks_exact(dst.width()) {
            let (left, right) = row.split_at(dst.width() / 2);
            assert!(left.iter().all(|p| *p == [20, 40, 60, 255]));
            assert!(right.iter().all(|p| *p == [110, 30, 35, 255]));
        }
    }
    assert_eq!((Arc::strong_count(&base), Arc::strong_count(&top)), (1, 1));
    assert_eq!(&base[4..8], &[20, 40, 60, 0]);
    for pixel in changed.chunks_exact_mut(4) {
        pixel[3] = 255;
    }
    assert_eq!(root.readback_blocking().unwrap().bgra, changed);
}

#[cfg(feature = "linear-game")]
#[test]
fn packed_frames_match_uploaded_filter_and_clipped_alpha() {
    let mut gpu = MetalReceiver::new().unwrap();
    gpu.prepare_present().unwrap();
    let mut popup = gpu.overlay().unwrap();
    let alignment = gpu
        .device()
        .minimumLinearTextureAlignmentForPixelFormat(MTLPixelFormat::BGRA8Unorm);
    if !gpu.device().supportsFamily(MTLGPUFamily::Apple7) || alignment <= 4 {
        return;
    }
    let size = Size { w: 257, h: 129 };
    let len = (size.w * size.h * 4) as usize;
    let mut pool = ReceivePool::new(true);
    let mut snapshot = |alpha: u8| {
        let mut pixels = pool.allocate(len, true);
        for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % 257, i / 257);
            pixel.copy_from_slice(&[
                (x % 127) as u8,
                (y % 123) as u8,
                ((x + y) % 125) as u8,
                alpha,
            ]);
        }
        Arc::new(pixels)
    };
    let base = snapshot(0);
    let top = snapshot(128);
    let mut results = Vec::new();
    for serial in 1..=2 {
        for (receiver, owner, format) in [
            (&mut gpu, &base, Format::Xrgb8888),
            (&mut popup, &top, Format::Argb8888),
        ] {
            let image = Raster {
                key: Key::new(1, 1).unwrap(),
                serial,
                desc: Buffer {
                    pixels: size,
                    stride: size.w * 4,
                    format,
                    storage: Storage::Copy,
                },
                bytes: owner,
            };
            receiver
                .try_upload(image, &Damage::Full, None, (serial == 2).then_some(owner))
                .unwrap()
                .unwrap();
            assert_eq!(receiver.packed_game_frames(), serial - 1);
            assert_eq!(receiver.linear_game_frames(), 0);
        }
        let mut shots = Vec::new();
        for (width, height) in [(257, 129), (403, 218)] {
            let dst = target(&gpu, width, height);
            let cmd = gpu
                .presenter
                .as_ref()
                .unwrap()
                .encode(
                    &gpu.queue,
                    gpu.frame.as_ref().unwrap(),
                    &dst,
                    size,
                    &mut [Overlay {
                        source: &mut popup,
                        x: 105,
                        y: -32,
                        logical: size,
                    }],
                )
                .unwrap();
            cmd.commit();
            // SAFETY: wait only on our committed offscreen pass.
            unsafe { cmd.waitUntilCompleted() };
            assert_eq!(cmd.status(), Status::Completed);
            shots.push(read_pixels(&dst));
        }
        results.push(shots);
    }
    assert_ne!(results[0][0][0], results[0][0][256]);
    for (index, (reference, actual)) in results[0].iter().zip(&results[1]).enumerate() {
        for (p, (a, b)) in reference.iter().zip(actual).enumerate() {
            // Hardware bilinear weights can be quantized; 1:1 must be exact.
            for i in 0..4 {
                assert!(
                    a[i].abs_diff(b[i]) <= if index == 0 { 0 } else { 2 },
                    "shot {index} pixel {p}: {a:?} vs {b:?}"
                );
            }
        }
    }
    let read = gpu.readback_blocking().unwrap();
    assert_eq!(&read.bgra[..4], &[0, 0, 0, 255]);
    assert_eq!(&read.bgra[257 * 4..257 * 4 + 4], &[0, 1, 1, 255]);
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
