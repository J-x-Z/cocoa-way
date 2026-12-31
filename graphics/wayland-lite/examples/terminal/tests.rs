use super::{Mode, host, mode, ports::Input, stream};
use cocoa_way_core::{
    Key,
    input::{Event as Edge, Sample},
    raster::Channel,
    transport::{Hello, LIVE, Lane, TOPLEVELS},
};
use cocoa_wayland_lite::{Damage, Event, Frame, PixelFormat, forward::Sender};
use std::{
    fs::File,
    io::{Read, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::Path,
    thread,
    time::Duration,
};

#[test]
fn terminal_preview_requires_a_typed_run_with_a_supported_drawable_limit() {
    assert!(mode(&["--paced", "--typing"].map(Into::into)).is_ok());
    assert!(mode(&["--paced", "--typing", "--diff-replay"].map(Into::into)).is_err());
    let args = [
        "--preview",
        "2",
        "--typing",
        "--compare-waypipe",
        "/tmp/waypipe",
    ]
    .map(Into::into);
    assert!(mode(&args[..2]).is_err());
    assert_eq!(mode(&args[..3]).is_ok(), cfg!(feature = "preview"));
    assert_eq!(mode(&args).is_ok(), cfg!(feature = "preview"));
    assert!(mode(&["--preview", "4", "--typing"].map(Into::into)).is_err());
    assert!(mode(&["--preview", "2", "--typing", "--diff-replay"].map(Into::into)).is_err());
}

#[test]
fn waypipe_is_explicit_and_standalone() {
    assert_eq!(mode(&[]).unwrap(), Mode::Native(false));
    assert_eq!(mode(&["--typing".into()]).unwrap(), Mode::Native(true));
    assert_eq!(
        mode(&["--typing".into(), "--diff-replay".into()]).unwrap(),
        Mode::Replay
    );
    assert!(mode(&["--diff-replay".into()]).is_err());
    let args = ["--typing", "--compare-waypipe", "/tmp/waypipe", "--first"].map(Into::into);
    assert_eq!(
        mode(&args[..3]).unwrap(),
        Mode::Waypipe(Path::new("/tmp/waypipe"))
    );
    assert!(mode(&args).is_err());
    assert!(mode(&args[1..3]).is_err());
    assert!(mode(&args[..2]).is_err());
    assert!(
        mode(&[
            "--typing".into(),
            "--compare-waypipe".into(),
            "waypipe".into()
        ])
        .is_err()
    );
}

fn pair() -> (File, File) {
    let (a, b) = UnixStream::pair().unwrap();
    let port = |s: UnixStream| {
        let limit = Some(Duration::from_secs(3));
        s.set_read_timeout(limit).unwrap();
        s.set_write_timeout(limit).unwrap();
        File::from(OwnedFd::from(s))
    };
    (port(a), port(b))
}

pub(super) fn frame(key: Key, side: usize, bg: [u8; 4], strokes: usize) -> Event {
    let mut pixels = vec![bg; side * side];
    pixels[..side].fill([255; 4]); // title bar
    for row in pixels.chunks_exact_mut(side).skip(12).take(10) {
        for x in 1..=strokes {
            row[x * 5..x * 5 + 3].fill([210; 4]);
        }
    }
    Event::Attached(Frame {
        key,
        surface_id: key.id as u32,
        width: side as u32,
        height: side as u32,
        scale: 1,
        viewport: None,
        transform: Default::default(),
        offset: (0, 0),
        format: PixelFormat::Argb8888,
        damage: None,
        packed_damage: false,
        pixels: pixels.into_flattened().into(),
    })
}

pub(super) fn marker(key: Key, n: u8) -> Event {
    let mut pixels = Vec::new();
    for bit in (0..8).rev() {
        let cell = if n & (1 << bit) != 0 {
            [136, 0, 136, 255]
        } else {
            [0, 136, 136, 255]
        };
        pixels.extend(cell.repeat(12));
        pixels.extend([164, 101, 52, 255].repeat(4));
    }
    Event::Attached(Frame {
        key,
        surface_id: key.id as u32,
        width: 288,
        height: 288,
        scale: 1,
        viewport: None,
        transform: Default::default(),
        offset: (0, 0),
        format: PixelFormat::Argb8888,
        damage: Some(Damage {
            x: 32,
            y: 72,
            width: 128,
            height: 1,
        }),
        packed_damage: true,
        pixels: pixels.into(),
    })
}

pub(super) fn check_samples(lines: &mut std::str::Lines<'_>) {
    for n in 1..=128 {
        let line = lines.next().unwrap();
        let ns = line.strip_prefix(&format!("CW_TYPED {n} ")).unwrap();
        assert!(ns.parse::<u128>().unwrap() > 0);
    }
}

#[test]
fn relay_accounts_for_both_directions_and_half_close() {
    let (p, q) = pair();
    let (mut host, a) = UnixStream::pair().unwrap();
    let (mut guest, b) = UnixStream::pair().unwrap();
    let left = stream::relay(a, p).unwrap();
    let right = stream::relay(b, q).unwrap();
    let data = vec![42; 65537];
    let writer = thread::spawn(move || {
        host.write_all(&data).unwrap();
        host.shutdown(Shutdown::Write).unwrap();
        let mut reply = Vec::new();
        host.read_to_end(&mut reply).unwrap();
        assert_eq!(reply, b"reply");
    });
    let mut bytes = Vec::new();
    guest.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, vec![42; 65537]);
    guest.write_all(b"reply").unwrap();
    guest.shutdown(Shutdown::Write).unwrap();
    writer.join().unwrap();
    let [tx, rx] = left.finish().unwrap();
    let [other_tx, other_rx] = right.finish().unwrap();
    assert_eq!((tx.bytes, rx.bytes), (65537, 5));
    assert_eq!((tx.bytes, tx.framed), (other_rx.bytes, other_rx.framed));
    assert_eq!((rx.bytes, rx.framed), (other_tx.bytes, other_tx.framed));
    assert!(tx.framed >= tx.bytes + 12 && rx.framed >= rx.bytes + 8);
}

#[test]
fn native_traffic_ends_at_marker_128_even_before_its_last_ack() {
    let output = numbered_trial(None);
    let mut lines = output.lines();
    check_samples(&mut lines);
    let summary = lines.next().unwrap();
    let full = 288 * 288 * 4 + 6 * 32;
    let patch = 128 * 4 + 32;
    let total = 2 * full + 130 * patch;
    assert!(summary.starts_with("CW_TERM "));
    assert!(summary.contains(&format!(" pixel_bytes={total} ")));
    assert_eq!(
        lines.next().unwrap(),
        format!("CW_PTY_TRAFFIC {} {} {}", 2 * full, 128 * patch, 2 * patch)
    );
    let wire = lines.next().unwrap().strip_prefix("CW_PTY_WIRE ").unwrap();
    assert!(wire.parse::<usize>().unwrap() > total);
    assert_eq!(lines.next(), None);
}

#[test]
fn replay_only_captures_prompt_reply_and_one_full_image_per_marker() {
    let (sink, mut reader) = pair();
    let check = thread::spawn(move || {
        let key = Key::new(1, 1).unwrap();
        let mut bytes = vec![0; 288 * 288 * 4];
        let mut expected = cocoa_wayland_lite::FramePixels::default();
        for index in 0..130 {
            let event = match index {
                0 => frame(key, 288, [6, 154, 78, 255], 4),
                1 => frame(key, 288, [164, 101, 52, 255], 6),
                n => marker(key, n - 1),
            };
            let Event::Attached(f) = event else {
                unreachable!()
            };
            if index < 2 {
                expected = f.pixels;
            } else {
                let start = (72 * 288 + 32) * 4;
                expected[start..start + 128 * 4].copy_from_slice(&f.pixels);
            }
            reader.read_exact(&mut bytes).unwrap();
            assert!(bytes == expected.as_slice(), "wrong frame {index}");
        }
        assert_eq!(reader.read(&mut bytes).unwrap(), 0);
    });
    let output = numbered_trial(Some(host::Capture::new(sink)));
    assert_eq!(output, "CW_PTY_CAPTURE 288 288 130 128\n");
    check.join().unwrap();
}

fn numbered_trial(capture: Option<host::Capture>) -> String {
    let replay = capture.is_some();
    let lanes = if replay { LIVE | TOPLEVELS } else { LIVE };
    let hello = Hello {
        session: 5,
        lanes,
        required: lanes,
        max_chunk: 65536,
    };
    let link = hello.agree(hello).unwrap();
    let (mut meta, peer_meta) = pair();
    let (mut events, mut peer_events) = pair();
    let (mut pixels, peer_pixels) = pair();
    let worker = thread::spawn(move || {
        let mut tx = Sender::new(Channel::new(link, peer_meta, peer_pixels).unwrap(), true);
        let mut input = Input {
            pipe: &mut peer_events,
            lane: link.bind(Lane::Input).unwrap(),
        };
        let key = Key::new(1, 1).unwrap();
        tx.forward(Event::Created(key)).unwrap();
        if replay {
            tx.forward(Event::Toplevel(key)).unwrap();
            let other = Key::new(2, 1).unwrap();
            tx.forward(Event::Created(other)).unwrap();
            tx.forward(frame(other, 320, [6, 154, 78, 255], 5)).unwrap();
        }
        tx.forward(frame(key, 288, [6, 154, 78, 255], 4)).unwrap();
        for serial in 1..=525_u64 {
            let sample = Sample::decode(&input.receive(1)).unwrap();
            assert_eq!((sample.serial, sample.target), (serial, key));
            if serial == 521 {
                tx.forward(marker(key, 128)).unwrap();
                tx.forward(marker(key, 128)).unwrap();
            }
            // A valid exit can beat only the final Enter release.
            if !replay || serial != 525 {
                input.send(2, &serial.to_le_bytes());
            }
            if serial == 9 {
                tx.forward(frame(key, 288, [164, 101, 52, 255], 6)).unwrap();
            } else if (13..521).contains(&serial) && (serial - 9) % 4 == 0 {
                tx.forward(marker(key, ((serial - 9) / 4) as u8)).unwrap();
            }
        }
        let events = if replay { 137_u64 } else { 134 };
        input.send(3, &events.to_le_bytes());
        tx.forward(marker(key, 128)).unwrap();
        tx.forward(Event::Destroyed(key)).unwrap();
    });
    let ready = meta.try_clone().unwrap();
    let display = Channel::new(link, &mut meta, &mut pixels).unwrap();
    let input = Input {
        pipe: &mut events,
        lane: link.bind(Lane::Input).unwrap(),
    };
    let mut out = Vec::new();
    host::run(display, input, &ready, true, capture, &mut out).unwrap();
    worker.join().unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn cursor_remap_and_credits_on_both_sides_of_exit() {
    let hello = Hello {
        session: 9,
        lanes: LIVE,
        required: LIVE,
        max_chunk: 65536,
    };
    let link = hello.agree(hello).unwrap();
    let (mut meta, peer_meta) = pair();
    let (mut events, mut peer_events) = pair();
    let (mut pixels, peer_pixels) = pair();
    let worker = thread::spawn(move || {
        let mut tx = Sender::new(Channel::new(link, peer_meta, peer_pixels).unwrap(), true);
        let mut input = Input {
            pipe: &mut peer_events,
            lane: link.bind(Lane::Input).unwrap(),
        };
        let cursor = Key::new(1, 1).unwrap();
        let target = Key::new(2, 1).unwrap();
        let green = [6, 154, 78, 255];
        let blue = [164, 101, 52, 255];
        let mut serial = 0;
        let mut expect = |event, ack| {
            serial += 1;
            let sample = Sample::decode(&input.receive(1)).unwrap();
            assert_eq!(
                sample,
                Sample {
                    serial,
                    target,
                    event
                }
            );
            if ack {
                input.send(2, &serial.to_le_bytes());
            }
        };
        tx.forward(Event::Created(cursor)).unwrap();
        tx.forward(frame(cursor, 48, green, 4)).unwrap();
        tx.forward(Event::Created(target)).unwrap();
        tx.forward(frame(target, 288, green, 1)).unwrap();
        expect(Edge::Focus(true), true);
        tx.forward(Event::Detached(target)).unwrap();
        tx.forward(frame(target, 288, green, 4)).unwrap();
        expect(Edge::Focus(true), true);
        tx.forward(Event::Destroyed(cursor)).unwrap();
        for (code, last) in [
            (30, false),
            (48, false),
            (46, false),
            (28, false),
            (45, false),
            (28, true),
        ] {
            if code == 45 {
                tx.forward(frame(target, 288, blue, 6)).unwrap();
            }
            for down in [true, false] {
                expect(
                    Edge::Key {
                        code,
                        down,
                        repeat: false,
                    },
                    down || !last,
                );
            }
        }
        // Client exits on key-down. A trailing transfer blocks the peer
        // before it can send kind 3; two more changes follow that notice.
        tx.forward(frame(target, 288, blue, 7)).unwrap();
        input.send(3, &11_u64.to_le_bytes());
        tx.forward(Event::Detached(target)).unwrap();
        tx.forward(Event::Destroyed(target)).unwrap();
    });
    let ready = meta.try_clone().unwrap();
    let display = Channel::new(link, &mut meta, &mut pixels).unwrap();
    let input = Input {
        pipe: &mut events,
        lane: link.bind(Lane::Input).unwrap(),
    };
    let mut out = Vec::new();
    host::run(display, input, &ready, false, None, &mut out).unwrap();
    let output = String::from_utf8(out).unwrap();
    assert!(output.starts_with("CW_TERM "));
    assert_eq!(output.lines().count(), 1);
    worker.join().unwrap();
}
