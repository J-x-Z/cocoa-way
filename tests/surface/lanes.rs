//! Same native protocol on a signed VZ harness (Darwin) and a static musl guest.
//! No host input capture, network, shell or persistent storage.
#[cfg(target_os = "linux")]
use cocoa_way_core::Rect;
use cocoa_way_core::{
    Key, Size,
    input::{Event, Sample},
    transport::{Hello, LIVE, Lane, MAX_CHUNK, Stream},
    wire::{Commit, MAX_LEN},
};
use std::{
    fs::File,
    io::{Read, Write},
    os::fd::FromRawFd,
    thread,
    time::{Duration, Instant},
};

const SIZE: Size = Size { w: 1280, h: 720 };
const AREA: usize = SIZE.w as usize * SIZE.h as usize * 4;
const FRAMES: u64 = 60;
const EVENTS: u64 = 200;
#[cfg(not(target_os = "linux"))]
const HZ: u64 = 200;
const CASES: [&str; 4] = ["idle", "stalled", "full", "dirty"];

struct Pipe {
    file: File,
    link: Stream,
}
impl Pipe {
    fn send(&mut self, kind: u8, data: &[u8]) {
        self.link.send(&mut self.file, kind, data).unwrap();
    }
    fn recv<'b>(&mut self, kind: u8, buf: &'b mut [u8]) -> &'b [u8] {
        let msg = self.link.receive(&mut self.file, buf).unwrap();
        assert_eq!(msg.kind, kind);
        &buf[..msg.length]
    }
}

fn main() {
    // All three handles are explicitly passed by tests/surface/vm. Never use
    // this fixture as a general client or with inherited user descriptors.
    let [mut control, input, pixels] = [3, 4, 5].map(|fd| unsafe { File::from_raw_fd(fd) });
    let mut bytes = [0u8; 24];
    let hello = Hello {
        session: 0x4357_0001,
        lanes: LIVE,
        required: LIVE,
        max_chunk: MAX_CHUNK,
    };
    #[cfg(target_os = "linux")]
    control.read_exact(&mut bytes).unwrap();
    control.write_all(&hello.encode().unwrap()).unwrap();
    #[cfg(not(target_os = "linux"))]
    control.read_exact(&mut bytes).unwrap();
    let link = hello.agree(Hello::decode(&bytes).unwrap()).unwrap();
    let bind = |file, lane| Pipe {
        file,
        link: link.bind(lane).unwrap(),
    };
    run(
        bind(control, Lane::Control),
        bind(input, Lane::Input),
        bind(pixels, Lane::Resource),
        link.session(),
    )
}

fn key(n: u64) -> Key {
    Key::new(n, 1).unwrap()
}
fn payload(index: u64, case: &str) -> (usize, usize) {
    if index == 1 || case != "dirty" {
        (0, AREA)
    } else {
        (
            ((index as usize * 11) % 700) * SIZE.w as usize * 4,
            16 * SIZE.w as usize * 4,
        )
    }
}

fn input_event(i: u64) -> Sample {
    let event = match i % 8 {
        0 => Event::Lock(true),
        1 => Event::Key {
            code: 17,
            down: true,
            repeat: false,
        },
        2 => Event::Relative {
            dx: i as i32 + 1,
            dy: -100,
        },
        3 => Event::Button {
            code: 1,
            down: true,
        },
        4 => Event::Relative { dx: -1, dy: 200 },
        5 => Event::Button {
            code: 1,
            down: false,
        },
        6 => Event::Key {
            code: 17,
            down: false,
            repeat: false,
        },
        _ => Event::Lock(false),
    };
    Sample {
        target: key(1),
        serial: i + 1,
        event,
    }
}
fn at(start: Instant, ns: u64) {
    if let Some(left) = Duration::from_nanos(ns).checked_sub(start.elapsed()) {
        thread::sleep(left)
    }
}

#[cfg(target_os = "linux")]
fn run(mut control: Pipe, mut input: Pipe, mut pixels: Pipe, session: u64) {
    use std::sync::mpsc;
    let mut raw = vec![0u8; AREA];
    let mut buf = [0; 32];
    for (round, case) in CASES.into_iter().enumerate() {
        assert_eq!(control.recv(1, &mut buf), &[round as u8]);
        let (ready, wait) = mpsc::channel();
        thread::scope(|scope| {
            let control = &mut control;
            let pixels = &mut pixels;
            let raw = &mut raw;
            scope.spawn(move || {
                control.send(2, &[round as u8]);
                let start = Instant::now();
                let mut longest = 0u64;
                let mut credit_ns = 0u64;
                for index in 1..=match case {
                    "idle" => 0,
                    "stalled" => 1,
                    _ => FRAMES,
                } {
                    if index > 1 {
                        at(start, (index - 1) * 1_000_000_000 / FRAMES)
                    }
                    let (offset, length) = payload(index, case);
                    raw[offset..offset + length].fill(index as u8);
                    let rect = Rect {
                        x: 0,
                        y: (offset / (4 * SIZE.w as usize)) as i32,
                        w: SIZE.w,
                        h: 16,
                    };
                    let token = Commit {
                        session,
                        serial: index + round as u64 * 1000,
                        surface: key(1),
                        buffer: Some(key(2)),
                        logical: SIZE,
                        pixels: SIZE,
                        scale_120: 120,
                        transform: 0,
                        full: length == AREA,
                    };
                    let mut metadata = [0; MAX_LEN];
                    let n = token
                        .encode(
                            if token.full {
                                &[]
                            } else {
                                std::slice::from_ref(&rect)
                            },
                            &mut metadata,
                        )
                        .unwrap();
                    control.send(3, &metadata[..n]);
                    let before = Instant::now();
                    pixels.send(4, &raw[offset..offset + length]);
                    longest = longest.max(before.elapsed().as_nanos() as u64);
                    // A completed write may only mean that VZ queued the bytes.
                    // Reuse this one resource only after its consumer confirms it.
                    let wait_start = Instant::now();
                    let mut credit = [0u8; 8];
                    assert_eq!(pixels.recv(9, &mut credit), token.serial.to_le_bytes());
                    credit_ns = credit_ns.max(wait_start.elapsed().as_nanos() as u64);
                }
                ready.send((longest, credit_ns)).unwrap();
            });
            for i in 0..EVENTS {
                let bytes = input.recv(5, &mut buf);
                let event = Sample::decode(bytes.try_into().unwrap()).unwrap();
                assert_eq!(event, input_event(i));
                input.send(6, &event.encode());
            }
        });
        let (span, credit_ns) = wait.recv().unwrap();
        control.send(7, &[span.to_le_bytes(), credit_ns.to_le_bytes()].concat());
    }
    assert_eq!(control.recv(8, &mut buf), b"done");
}

#[cfg(not(target_os = "linux"))]
fn run(mut control: Pipe, mut input: Pipe, mut pixels: Pipe, session: u64) {
    use cocoa_way_core::{Buffer, Format, Outcome, Role, Scene, Source, Storage, wire};
    let mut scene = Scene::new(session, 1).unwrap();
    scene
        .create(key(1), Source::Wayland, Role::Window, None)
        .unwrap();
    scene
        .register(
            key(2),
            Buffer {
                pixels: SIZE,
                stride: SIZE.w * 4,
                format: Format::Xrgb8888,
                storage: Storage::Copy,
            },
        )
        .unwrap();
    let mut stream = wire::Stream::new(&scene);
    let mut raw = vec![0u8; AREA];
    let mut meta = [0; MAX_LEN];
    for (round, case) in CASES.into_iter().enumerate() {
        let initial = pixels.link.counts().1.bytes;
        control.send(1, &[round as u8]);
        assert_eq!(control.recv(2, &mut meta), &[round as u8]);
        let count = match case {
            "idle" => 0,
            "stalled" => 1,
            _ => FRAMES,
        };
        let start = Instant::now();
        let mut delays = Vec::new();
        let mut late = 0;
        let mut commits = 0;
        let outstanding = std::sync::atomic::AtomicBool::new(false);
        let mut overlap = 0;
        thread::scope(|scope| {
            scope.spawn(|| {
                let mut data = [0; 32];
                for i in 0..EVENTS {
                    let target = i * 1_000_000_000 / HZ;
                    at(start, target);
                    if start.elapsed().as_nanos() as u64 > target + 1_000_000_000 / HZ {
                        late += 1
                    }
                    let event = input_event(i);
                    let before = Instant::now();
                    input.send(5, &event.encode());
                    let ack = input.recv(6, &mut data);
                    delays.push(before.elapsed().as_nanos() as u64);
                    assert_eq!(ack, event.encode());
                    if outstanding.load(std::sync::atomic::Ordering::Acquire) {
                        overlap += 1;
                    }
                }
            });
            for index in 1..=count {
                let packet = control.recv(3, &mut meta);
                let decoded = Commit::decode(packet).unwrap();
                outstanding.store(true, std::sync::atomic::Ordering::Release);
                let (offset, length) = payload(index, case);
                assert_eq!(decoded.commit.full, length == AREA);
                if !decoded.commit.full {
                    let r = decoded.damage().next().unwrap();
                    assert_eq!(r.y as usize * SIZE.w as usize * 4, offset);
                    assert_eq!(r.w as usize * r.h as usize * 4, length);
                }
                if case == "stalled" {
                    thread::sleep(Duration::from_millis(500))
                }
                let chunk = pixels.recv(4, &mut raw[offset..offset + length]);
                assert_eq!(chunk.len(), length);
                assert!(chunk.iter().all(|&x| x == index as u8));
                stream.apply(&mut scene, packet, 1).unwrap();
                let frame = scene.begin(1).unwrap().unwrap();
                assert_eq!(frame.layers.len(), 1);
                scene.finish(frame.ticket, Outcome::Copied).unwrap();
                outstanding.store(false, std::sync::atomic::Ordering::Release);
                pixels.send(9, &decoded.commit.serial.to_le_bytes());
                commits += packet.len();
            }
        });
        let summary = control.recv(7, &mut meta);
        assert_eq!(summary.len(), 16);
        let guest_write_max_ns = u64::from_le_bytes(summary[..8].try_into().unwrap());
        let guest_credit_max_ns = u64::from_le_bytes(summary[8..].try_into().unwrap());
        let under500 = delays[..100].to_vec();
        let elapsed_ms = start.elapsed().as_millis();
        delays.sort_unstable();
        let delivered = pixels.link.counts().1.bytes - initial;
        println!(
            "CW_LANE case={case} events={EVENTS} late={late} frames={count} guest_write_max_ns={guest_write_max_ns} guest_credit_max_ns={guest_credit_max_ns} during_resource={overlap} metadata={commits} resource_wire={delivered} elapsed_ms={elapsed_ms} rtt_p50_ns={} rtt_p95_ns={} rtt_p99_ns={} first100_max_ns={}",
            delays[99],
            delays[189],
            delays[197],
            under500.iter().max().unwrap()
        );
    }
    control.send(8, b"done");
}
