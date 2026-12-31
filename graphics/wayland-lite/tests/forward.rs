use cocoa_way_core::{
    Key, Source,
    raster::{Change, Channel, Receiver},
    transport::{Hello, LIVE},
};
use cocoa_wayland_lite::{
    Damage, Event, Frame, PixelFormat,
    forward::{Sender, queue},
};
use std::{io::ErrorKind, os::unix::net::UnixStream, thread, time::Duration};

const KEY: Key = Key {
    id: 31,
    generation: 5,
};
fn image(bytes: Vec<u8>, packed_delivery: bool) -> Event {
    Event::Attached(Frame {
        key: KEY,
        surface_id: 31,
        width: 3,
        height: 2,
        scale: 1,
        viewport: None,
        transform: Default::default(),
        offset: (0, 0),
        format: PixelFormat::Argb8888,
        damage: Some(Damage {
            x: 1,
            y: 0,
            width: 1,
            height: 2,
        }),
        packed_damage: packed_delivery,
        pixels: bytes.into(),
    })
}

#[test]
#[cfg(feature = "layer-lease")]
fn leased_replacement_preserves_aliases_without_recopying() {
    let (out, mut rx) = queue();
    let Event::Attached(first) = image(vec![1; 8], true) else {
        unreachable!()
    };
    let Event::Attached(next) = image(vec![2; 8], true) else {
        unreachable!()
    };
    let one = first.pixels.clone();
    let two = next.pixels.clone();
    assert!(out.enqueue(Event::Attached(first)).unwrap());
    assert!(!out.enqueue(Event::Attached(next)).unwrap());
    out.push(Event::Detached(KEY)).unwrap();
    drop(out);
    let Event::Attached(sent) = rx.next().unwrap() else {
        unreachable!()
    };
    assert_eq!(sent.pixels.as_ptr(), two.as_ptr());
    assert_eq!(one.as_slice(), &[1; 8]);
    assert!(matches!(rx.next(), Some(Event::Detached(KEY))));
    assert!(rx.next().is_none());
    let (out, mut rx) = queue();
    let mut roomy = Vec::with_capacity(4096);
    roomy.resize(8, 1);
    let Event::Attached(first) = image(roomy, true) else {
        unreachable!()
    };
    let original = first.pixels.clone();
    out.push(Event::Attached(first)).unwrap();
    out.push(image(vec![2; 8], true)).unwrap();
    drop(out);
    assert_eq!(original.as_slice(), &[1; 8]);
    assert!(matches!(rx.next(), Some(Event::Attached(_))));
    assert!(rx.next().is_none());
}

#[test]
fn a_replacement_provides_an_independent_snapshot_without_crossing_a_barrier() {
    let (out, mut rx) = queue();
    assert!(out.can_patch(KEY));
    out.push(image(vec![2; 8], true)).unwrap();
    assert!(!out.can_patch(KEY));
    out.push(image(vec![3; 24], false)).unwrap();
    assert_eq!(out.replaced(), 1);
    out.push(Event::Detached(KEY)).unwrap();
    out.push(image(vec![4; 24], false)).unwrap();
    drop(out);
    let Event::Attached(frame) = rx.next().unwrap() else {
        panic!()
    };
    assert!(!frame.packed_damage);
    assert_eq!(frame.damage, None);
    assert_eq!(frame.pixels, vec![3; 24]);
    assert!(matches!(rx.next(), Some(Event::Detached(KEY))));
    assert!(matches!(rx.next(), Some(Event::Attached(_))));
    assert!(rx.next().is_none());
}

fn rows(y: u32, h: u32, value: u8) -> Frame {
    let Event::Attached(mut f) = image(vec![value; 12 * h as usize], true) else {
        unreachable!()
    };
    f.height = 4;
    f.damage = Some(Damage {
        x: 0,
        y,
        width: 3,
        height: h,
    });
    f
}

#[test]
fn stalled_rows_merge_in_order_and_only_promote_a_complete_buffer() {
    let (out, mut rx) = queue();
    out.push(Event::Attached(rows(0, 2, 1))).unwrap();
    let d = |y| rows(y, 1, 1).damage.unwrap();
    assert!(!out.can_merge(KEY, d(3)));
    assert!(!out.can_merge(
        KEY,
        Damage {
            x: 1,
            width: 2,
            ..d(2)
        }
    ));
    assert!(!out.can_merge(
        KEY,
        Damage {
            height: u32::MAX,
            ..d(2)
        }
    ));
    for (y, h, value) in [(1, 2, 2), (1, 1, 3), (3, 1, 4)] {
        let frame = rows(y, h, value);
        assert!(out.can_merge(KEY, frame.damage.unwrap()));
        out.push(Event::Attached(frame)).unwrap();
    }
    assert_eq!(out.replaced(), 3);
    assert!(!out.can_merge(KEY, d(0)));
    drop(out);
    let Event::Attached(f) = rx.next().unwrap() else {
        panic!()
    };
    assert_eq!(f.damage, None);
    assert!(!f.packed_damage);
    assert_eq!(f.pixels, [[1; 12], [3; 12], [2; 12], [4; 12]].concat());
    assert!(rx.next().is_none());
}

#[test]
fn partial_runs_preserve_surface_boundaries_and_fail_closed_on_short_rows() {
    let (out, mut rx) = queue();
    let mut other = rows(0, 1, 4);
    other.key.generation += 1;
    out.push(Event::Attached(other)).unwrap();
    out.push(Event::Attached(rows(1, 1, 5))).unwrap();
    assert!(!out.can_merge(KEY, rows(0, 1, 0).damage.unwrap()));
    out.push(Event::Attached(rows(2, 1, 6))).unwrap();
    let mut short = rows(3, 1, 7);
    short.pixels.pop();
    assert_eq!(
        out.push(Event::Attached(short)).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
    assert_eq!(out.replaced(), 1);
    assert!(matches!(rx.next(), Some(Event::Attached(f)) if f.key != KEY));
    let Event::Attached(f) = rx.next().unwrap() else {
        panic!()
    };
    assert!(f.packed_damage);
    assert_eq!(f.damage, rows(1, 2, 0).damage);
    assert_eq!(f.pixels, [[5; 12], [6; 12]].concat());
    assert!(rx.next().is_none());
}

#[test]
fn queue_pressure_and_lost_consumers_are_terminal() {
    let (out, mut rx) = queue();
    for _ in 0..128 {
        out.push(Event::Created(KEY)).unwrap();
    }
    assert!(out.push(Event::Destroyed(KEY)).is_err());
    assert_eq!(rx.by_ref().count(), 128);
    assert!(!out.can_patch(KEY));
    let (out, rx) = queue();
    drop(rx);
    assert_eq!(
        out.push(Event::Created(KEY)).unwrap_err().kind(),
        ErrorKind::BrokenPipe
    );
}

type SocketSender = Sender<UnixStream, UnixStream>;

fn socket_pair() -> (SocketSender, Channel<UnixStream, UnixStream>) {
    let hello = Hello {
        session: 11,
        lanes: LIVE,
        required: LIVE,
        max_chunk: 65536,
    };
    let link = hello.agree(hello).unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let (c, d) = UnixStream::pair().unwrap();
    for fd in [&a, &b, &c, &d] {
        fd.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        fd.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
    }
    (
        Sender::new(Channel::new(link, a, c).unwrap(), true),
        Channel::new(link, b, d).unwrap(),
    )
}

#[test]
fn metadata_only_viewport_changes_keep_the_acknowledged_pixels() {
    use cocoa_way_core::Size;
    use cocoa_wayland_lite::Viewport;
    let (tx, mut ch) = socket_pair();
    let mut tx = tx.with_rect_diff();
    let dest = Size { w: 480, h: 300 };
    let raw = Size { w: 720, h: 450 };
    let bytes = (raw.w * raw.h * 4) as usize;
    let mut rx = Receiver::new(11, bytes * 2).unwrap();
    thread::scope(|s| {
        let worker = s.spawn(move || {
            tx.forward(Event::Created(KEY)).unwrap();
            for viewport in [
                None,
                Some(Viewport {
                    logical: dest,
                    scale_120: 180,
                }),
                None,
            ] {
                let Event::Attached(mut f) = image(vec![54; bytes], false) else {
                    unreachable!()
                };
                f.width = raw.w;
                f.height = raw.h;
                f.damage = None;
                f.viewport = viewport;
                tx.forward(Event::Attached(f)).unwrap();
            }
        });
        for expected in [
            None,
            Some((raw, 120, true)),
            Some((dest, 180, false)),
            Some((raw, 120, false)),
        ] {
            let before = ch.counts()[1].1.bytes;
            ch.receive(&mut rx, Source::Wayland, |change, rx| {
                if let Some(geometry) = expected {
                    let Change::Updated(c) = change else { panic!() };
                    assert_eq!((c.logical, c.scale_120, c.full), geometry);
                    assert_eq!(c.pixels, raw);
                    assert!(rx.image(KEY).unwrap().bytes().iter().all(|&b| b == 54));
                } else {
                    assert_eq!(change, Change::Created(KEY));
                }
                Ok(())
            })
            .unwrap();
            if expected.is_some_and(|(_, _, full)| !full) {
                assert_eq!(ch.counts()[1].1.bytes, before);
            }
        }
        worker.join().unwrap();
    });
}

#[test]
fn packed_rows_retain_untouched_pixels_and_require_a_matching_base() {
    let (mut tx, mut ch) = socket_pair();
    let worker = thread::spawn(move || {
        tx.forward(Event::Created(KEY)).unwrap();
        assert!(tx.forward(image(vec![1; 8], true)).is_err());
        tx.forward(image(vec![1; 24], false)).unwrap();
        assert!(tx.forward(image(vec![1; 7], true)).is_err());
        tx.forward(image(vec![2; 8], true)).unwrap();
        tx.forward(Event::Detached(KEY)).unwrap();
        assert!(tx.forward(image(vec![2; 8], true)).is_err());
        tx.forward(Event::Destroyed(KEY)).unwrap();
    });
    let mut rx = Receiver::new(11, 24).unwrap();
    for i in 0..5 {
        ch.receive(&mut rx, Source::Wayland, |change, rx| {
            match i {
                0 => assert_eq!(change, Change::Created(KEY)),
                1 => assert_eq!(rx.image(KEY).unwrap().bytes(), &[1; 24]),
                2 => assert_eq!(
                    rx.image(KEY).unwrap().bytes(),
                    [[1; 4], [2; 4], [1; 4]].concat().repeat(2)
                ),
                3 => assert_eq!(rx.resident_bytes(), 0),
                _ => assert_eq!(change, Change::Destroyed(KEY)),
            }
            Ok(())
        })
        .unwrap();
    }
    worker.join().unwrap();
}

#[test]
fn full_damage_trims_only_acknowledged_complete_snapshots() {
    const STRIDE: usize = 256 * 4;
    const LEN: usize = STRIDE * 128;
    let (mut tx, mut ch) = socket_pair();
    let mut rx = Receiver::new(11, 2 * LEN).unwrap();
    let mut serial = 0;
    let mut send = |tx: &mut SocketSender, event, expected: &[u8], payload: usize| {
        let before = ch.counts()[1].1;
        let repeat = thread::scope(|s| {
            let worker = s.spawn(|| tx.forward_for_credit(event));
            ch.receive(&mut rx, Source::Wayland, |change, rx| {
                if let Change::Updated(c) = change {
                    assert!(c.serial > serial);
                    serial = c.serial;
                    if let Some(buffer) = c.buffer {
                        let im = rx.image(c.surface).unwrap();
                        assert_eq!((im.key, im.serial), (buffer, c.serial));
                        assert_eq!(c.full, payload == expected.len());
                        assert!(im.bytes() == expected, "wrong pixels at serial {serial}");
                    } else {
                        assert!(expected.is_empty());
                        assert!(rx.image(c.surface).is_none());
                    }
                } else {
                    assert!(expected.is_empty());
                }
                Ok(())
            })
            .unwrap();
            worker.join().unwrap().unwrap()
        });
        let after = ch.counts()[1].1;
        // Exclude the 32-byte CWT1 header per resource chunk.
        assert_eq!(
            after.bytes - before.bytes - 32 * (after.messages - before.messages),
            payload as u64
        );
        repeat
    };
    let full = |pixels: &[u8]| Frame {
        key: KEY,
        surface_id: KEY.id as u32,
        width: 256,
        height: 128,
        scale: 1,
        viewport: None,
        transform: Default::default(),
        offset: (0, 0),
        format: PixelFormat::Argb8888,
        damage: Some(Damage {
            x: 0,
            y: 0,
            width: 256,
            height: 128,
        }),
        packed_damage: false,
        pixels: pixels.to_vec().into(),
    };
    let mut pixels = vec![0; LEN];
    send(&mut tx, Event::Created(KEY), &[], 0);
    for _ in 0..2 {
        send(&mut tx, Event::Attached(full(&pixels)), &pixels, LEN);
    }
    tx = tx.with_row_diff();
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, LEN);
    assert!(
        tx.forward(Event::Attached(full(&pixels[..LEN - 1])))
            .is_err()
    );
    let other = Key { id: 32, ..KEY };
    send(&mut tx, Event::Created(other), &[], 0);
    for _ in 0..2 {
        let small = Frame {
            key: other,
            surface_id: 32,
            width: 2,
            height: 2,
            damage: None,
            ..full(&[7; 16])
        };
        send(&mut tx, Event::Attached(small), &[7; 16], 16);
    }
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, 0);
    send(
        &mut tx,
        Event::Geometry {
            key: KEY,
            scale: 2,
            transform: Default::default(),
        },
        &pixels,
        0,
    );
    pixels[0] = 1;
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, STRIDE);
    pixels[LEN - 1] = 2;
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, STRIDE);
    pixels[37 * STRIDE] = 3;
    pixels[40 * STRIDE - 1] = 4;
    let mut sparse = full(&pixels);
    sparse.damage = None;
    send(&mut tx, Event::Attached(sparse), &pixels, 3 * STRIDE);
    pixels.fill(5);
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, LEN);

    tx = tx.with_rect_diff();
    // No pixel payload, but a scale change must not wait for an idle tick.
    let rescaled = || Frame {
        scale: 2,
        ..full(&pixels)
    };
    for expected in [false, false, true] {
        assert_eq!(
            send(&mut tx, Event::Attached(rescaled()), &pixels, 0),
            expected
        );
    }
    assert!(!send(&mut tx, Event::Attached(full(&pixels)), &pixels, 0));
    assert!(!send(&mut tx, Event::Attached(full(&pixels)), &pixels, 0));
    assert!(send(&mut tx, Event::Attached(full(&pixels)), &pixels, 0));
    // Disjoint rows, including a late expansion on both sides. Each transfer
    // verifies the reconstructed pixels as well as the exact wire payload.
    pixels[8 * STRIDE + 19] ^= 1;
    assert!(!send(&mut tx, Event::Attached(full(&pixels)), &pixels, 4));
    pixels[8 * STRIDE + 19] ^= 1;
    pixels[9 * STRIDE + 38] ^= 1;
    pixels[11 * STRIDE + 7] ^= 1;
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, 4 * 9 * 4);
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, 0);
    pixels[0] ^= 1;
    pixels[STRIDE - 1] ^= 1;
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, STRIDE);
    pixels[0] ^= 1;
    pixels[LEN - 1] ^= 1;
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, LEN);
    let patch = || Frame {
        packed_damage: true,
        damage: Some(Damage {
            x: 1,
            y: 0,
            width: 1,
            height: 1,
        }),
        ..full(&[6; 4])
    };
    let mut patched = pixels.clone();
    patched[4..8].fill(6);
    let unpacked = Frame {
        damage: patch().damage,
        ..full(&patched)
    };
    for update in [patch(), unpacked] {
        send(&mut tx, Event::Attached(update), &patched, 4);
        // Neither the old image nor an in-place packed image is a valid base.
        send(&mut tx, Event::Attached(full(&pixels)), &pixels, LEN);
    }
    let resized = || Frame {
        width: 128,
        height: 256,
        damage: None,
        ..full(&pixels)
    };
    send(&mut tx, Event::Attached(resized()), &pixels, LEN);
    let reformatted = Frame {
        format: PixelFormat::Xrgb8888,
        ..resized()
    };
    send(&mut tx, Event::Attached(reformatted), &pixels, LEN);
    assert!(tx.forward(Event::Attached(patch())).is_err());
    send(&mut tx, Event::Detached(KEY), &[], 0);
    assert!(tx.forward(Event::Attached(patch())).is_err());
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, LEN);
    for bytes in [LEN, 0] {
        let second = Frame {
            key: other,
            surface_id: 32,
            ..full(&pixels)
        };
        send(&mut tx, Event::Attached(second), &pixels, bytes);
    }
    send(&mut tx, Event::Attached(full(&pixels)), &pixels, LEN);
    #[cfg(feature = "layer-lease")]
    {
        const WIDE: usize = STRIDE + 8;
        send(&mut tx, Event::Detached(other), &[], 0);
        let mut canvas = vec![43; WIDE * 128];
        let wide = |p: &[u8]| Frame {
            width: 258,
            damage: None,
            ..full(p)
        };
        send(
            &mut tx,
            Event::Attached(wide(&canvas)),
            &canvas,
            canvas.len(),
        );
        let mut client = vec![17; LEN];
        for (x, changed, bytes) in [
            (1, false, LEN),
            (1, false, 0),
            (1, true, LEN),
            (1, false, 0),
            (0, false, LEN),
            (0, false, 0),
        ] {
            if changed {
                client[LEN - 1] ^= 1;
            }
            let left = x * 4;
            for (dst, row) in canvas
                .chunks_exact_mut(WIDE)
                .zip(client.chunks_exact(STRIDE))
            {
                dst[left..left + STRIDE].copy_from_slice(row);
            }
            let rect = Frame {
                damage: Some(Damage {
                    x: x as u32,
                    y: 0,
                    width: 256,
                    height: 128,
                }),
                packed_damage: true,
                ..wide(&client)
            };
            send(&mut tx, Event::Attached(rect), &canvas, bytes);
        }
        // A patch is not an authoritative comparison base for the next full frame.
        send(
            &mut tx,
            Event::Attached(wide(&canvas)),
            &canvas,
            canvas.len(),
        );
        send(&mut tx, Event::Attached(wide(&canvas)), &canvas, 0);
    }
}

#[test]
fn regions_follow_acks_across_replacement_and_generation_change() {
    const LEN: usize = 128 << 10;
    let next = Key {
        generation: KEY.generation + 1,
        ..KEY
    };
    let (tx, mut ch) = socket_pair();
    let (out, inbox) = queue();
    let worker = thread::spawn(move || {
        let mut tx = tx.with_regions();
        for event in inbox {
            tx.forward(event).unwrap();
        }
    });
    let full = |key, pixels: &[u8]| {
        Event::Attached(Frame {
            key,
            surface_id: key.id as u32,
            width: 256,
            height: 128,
            scale: 1,
            viewport: None,
            transform: Default::default(),
            offset: (0, 0),
            format: PixelFormat::Argb8888,
            damage: None,
            packed_damage: false,
            pixels: pixels.to_vec().into(),
        })
    };
    let mut rx = Receiver::new(11, LEN).unwrap();
    let mut pixels = vec![0; LEN];
    out.push(Event::Created(KEY)).unwrap();
    out.push(full(KEY, &pixels)).unwrap();
    for (i, payload) in [0, LEN, 8, 4, 0, 0, LEN, 0].into_iter().enumerate() {
        let before = ch.counts()[1].1;
        ch.receive(&mut rx, Source::Wayland, |change, rx| {
            if let Change::Updated(c) = change {
                assert_eq!(c.surface, if i < 4 { KEY } else { next });
                assert_eq!(c.full, payload == LEN);
                assert!(rx.image(c.surface).unwrap().bytes() == pixels);
            }
            match i {
                1 => {
                    pixels[0] = 1;
                    pixels[LEN - 1] = 2;
                    out.push(full(KEY, &pixels)).unwrap();
                }
                2 => {
                    // The worker cannot consume these until receive returns
                    // its credit. Neither the skipped image nor a recycled
                    // protocol id may become a delta base.
                    out.push(full(KEY, &vec![3; LEN])).unwrap();
                    pixels[LEN / 2] = 4;
                    out.push(full(KEY, &pixels)).unwrap();
                    assert_eq!(out.replaced(), 1);
                    out.push(Event::Destroyed(KEY)).unwrap();
                    out.push(Event::Created(next)).unwrap();
                    out.push(full(next, &pixels)).unwrap();
                }
                6 => out.push(full(next, &pixels)).unwrap(),
                _ => {}
            }
            Ok(())
        })
        .unwrap();
        let after = ch.counts()[1].1;
        assert_eq!(
            after.bytes - before.bytes - 32 * (after.messages - before.messages),
            payload as u64
        );
    }
    drop(out);
    worker.join().unwrap();
}
