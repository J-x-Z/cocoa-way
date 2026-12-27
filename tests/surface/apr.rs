//! Linked only by scripts/test-aether-surface.py, never the product.
use ap_surface::{ap_surface_msg_commit as Packet, ap_surface_profile, APMeta};
use cocoa_way_core::{wire::*, Key, Rect, Size};
use std::{env, fs, hint::black_box, path::Path, time::Instant};

fn message(c: Commit, n: u32) -> Packet {
    let b = c.buffer.unwrap_or(Key {
        id: 0,
        generation: 0,
    });
    Packet {
        f_session: c.session,
        f_serial: c.serial,
        f_surface_id: c.surface.id,
        f_buffer_id: b.id,
        f_generation: c.surface.generation,
        f_buffer_generation: b.generation,
        f_logical_width: c.logical.w,
        f_logical_height: c.logical.h,
        f_pixel_width: c.pixels.w,
        f_pixel_height: c.pixels.h,
        f_scale_120: c.scale_120,
        f_transform: c.transform,
        f_damage_count: n,
        f_flags: if c.buffer.is_none() {
            DETACH
        } else {
            u32::from(c.full)
        },
    }
}

fn time(mut f: impl FnMut()) -> [u64; 3] {
    let mut points = Vec::new();
    for round in 0..211 {
        let start = Instant::now();
        for _ in 0..2048 {
            f()
        }
        let ns = start.elapsed().as_nanos() as u64;
        if round >= 10 {
            points.push((ns + 1024) / 2048)
        }
    }
    points.sort_unstable();
    [points[100], points[190], points[198]]
}

fn check(name: &str, raw: &[u8], apr: &[u8]) {
    let native = Commit::decode(raw).unwrap();
    let profile = ap_surface_profile();
    let (msg, meta, tail) = Packet::decode(&profile, apr).unwrap();
    assert_eq!(msg, message(native.commit, native.damage().len() as u32));
    assert_eq!(tail, &raw[HEADER..]);
    let mut binary = [0u8; MAX_LEN + 56];
    let written = msg.encode(&profile, &meta, tail, &mut binary).unwrap();
    assert_eq!(&binary[..written], apr);
    assert_eq!(&binary[56..written], raw);
    let mut new_raw = [0u8; MAX_LEN];
    let n = native
        .commit
        .encode(&native.damage().collect::<Vec<_>>(), &mut new_raw)
        .unwrap();
    assert_eq!(&new_raw[..n], raw);
    let a = time(|| {
        black_box(Commit::decode(black_box(raw)).unwrap());
    });
    let b = time(|| {
        black_box(Packet::decode(black_box(&profile), black_box(apr)).unwrap());
    });
    let c = time(|| {
        let wire = black_box(apr);
        black_box(Packet::decode(black_box(&profile), wire).unwrap());
        black_box(Commit::decode(&wire[56..]).unwrap());
    });
    println!("{name} {n} {written} {a:?} {b:?} {c:?}");
}

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let root = Path::new(&args[1]);
    let out = Path::new(&args[2]);
    for file in fs::read_dir(root).unwrap() {
        let entry = file.unwrap();
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "bin") {
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap();
        if let Some(valid) = name.strip_prefix("valid-") {
            check(
                valid,
                &bytes,
                &fs::read(root.join(format!("{valid}.apr"))).unwrap(),
            );
        } else {
            assert!(
                name.starts_with("invalid-") && Commit::decode(&bytes).is_err(),
                "{name}"
            );
        }
    }
    let base = Commit {
        session: 0x51a7ba1100000012,
        serial: 1,
        surface: Key::new(0x100000007, 55).unwrap(),
        buffer: Some(Key::new(0x2000000a1, 8).unwrap()),
        logical: Size { w: 641, h: 479 },
        pixels: Size { w: 802, h: 599 },
        scale_120: 150,
        transform: 0,
        full: true,
    };
    let profile = ap_surface_profile();
    for (i, (name, c, rects)) in [
        ("initial", base, vec![]),
        (
            "edge",
            Commit {
                serial: 9,
                full: false,
                ..base
            },
            vec![Rect {
                x: 801,
                y: 598,
                w: 1,
                h: 1,
            }],
        ),
        (
            "stripe",
            Commit {
                serial: 10,
                full: false,
                transform: 5,
                ..base
            },
            (0..64)
                .map(|i| Rect {
                    x: i * 12,
                    y: 0,
                    w: 7,
                    h: 599,
                })
                .collect(),
        ),
        (
            "unmap",
            Commit::detach(base.session, 11, base.surface),
            vec![],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut raw = [0u8; MAX_LEN];
        let n = c.encode(&rects, &mut raw).unwrap();
        let msg = message(c, rects.len() as u32);
        let meta = APMeta {
            sequence: (i + 1) as u64,
            ..Default::default()
        };
        let mut apr = [0; MAX_LEN + 56];
        let total = msg
            .encode(&profile, &meta, &raw[HEADER..n], &mut apr)
            .unwrap();
        check(name, &raw[..n], &apr[..total]);
        fs::write(out.join(format!("{name}.bin")), &raw[..n]).unwrap();
        fs::write(out.join(format!("{name}.apr")), &apr[..total]).unwrap();
    }
}
