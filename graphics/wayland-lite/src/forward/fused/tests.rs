use super::*;
use crate::forward::{Sender, queue};
use crate::{PixelFormat, Transform};
use cocoa_way_core::{
    MAX_DAMAGE, Source,
    raster::{Channel, Receiver},
    transport::{Hello, LIVE},
};
use std::{os::unix::net::UnixStream, thread, time::Duration};

const KEY: Key = Key {
    id: 31,
    generation: 3,
};
const WIDTH: usize = 511;
const STRIDE: usize = WIDTH * 4;
const LEN: usize = STRIDE * 287;

fn image(pixels: Vec<u8>) -> Frame {
    Frame {
        key: KEY,
        surface_id: KEY.id as u32,
        width: WIDTH as u32,
        height: (LEN / STRIDE) as u32,
        scale: 1,
        viewport: None,
        transform: Transform::default(),
        offset: (0, 0),
        format: PixelFormat::Argb8888,
        damage: None,
        packed_damage: false,
        pixels: pixels.into(),
    }
}

fn prepare(loan: &Loan, serial: u64, mut old: Vec<u8>, new: &[u8]) -> Event {
    let step = SCRATCH / STRIDE * STRIDE;
    let mut sweep = Sweep::new(LEN / STRIDE);
    for (n, band) in new.chunks(step).enumerate() {
        update(&mut sweep, &mut old, n * step / STRIDE, STRIDE, band);
    }
    assert!(old == new);
    Plan {
        base: serial,
        origin: loan.clone(),
        bands: sweep.finish(0).0.rects().to_vec(),
    }
    .event(image(old))
}

#[test]
fn distant_changes_in_one_band_do_not_send_the_gap() {
    let old = vec![0; LEN];
    let mut pixels = old.clone();
    pixels[0] = 1;
    pixels[STRIDE * 124 - 1] = 2;
    let Event::Compared(c) = prepare(&Loan::default(), 3, old, &pixels) else {
        panic!();
    };
    assert_eq!(
        c.plan.bands,
        [
            Rect {
                x: 0,
                y: 0,
                w: 1,
                h: 1
            },
            Rect {
                x: WIDTH as i32 - 1,
                y: 123,
                w: 1,
                h: 1
            }
        ]
    );
}

#[test]
fn fragmented_first_band_still_leaves_room_for_an_unaligned_tail() {
    let mut old = vec![0; LEN];
    let mut pixels = old.clone();
    for y in (0..LEN / STRIDE).step_by(2) {
        pixels[y * STRIDE + (y * 37 % WIDTH) * 4] = 7;
        pixels[(y + 1) * STRIDE - 1] = 9;
    }
    let Event::Compared(c) = prepare(&Loan::default(), 3, old.clone(), &pixels) else {
        panic!();
    };
    assert!(c.plan.bands.len() <= MAX_DAMAGE);
    for r in c.plan.bands {
        for y in r.y..r.y + r.h as i32 {
            let off = y as usize * STRIDE + r.x as usize * 4;
            let range = off..off + r.w as usize * 4;
            old[range.clone()].copy_from_slice(&pixels[range]);
        }
    }
    assert!(old == pixels);
}

#[test]
fn planning_is_independent_of_read_boundaries() {
    let old = vec![7; LEN];
    let mut pixels = old.clone();
    for y in 0..LEN / STRIDE {
        if y % 11 != 3 {
            pixels[y * STRIDE + (y * 29 % WIDTH) * 4] ^= 255;
        }
    }
    let mut expected = None;
    for lines in [1, 3, 7, 32, 128, 287] {
        let mut base = old.clone();
        let mut sweep = Sweep::new(LEN / STRIDE);
        for (i, band) in pixels.chunks(STRIDE * lines).enumerate() {
            update(&mut sweep, &mut base, i * lines, STRIDE, band);
        }
        let (plan, _) = sweep.finish(0);
        assert!(base == pixels);
        assert_eq!(
            plan.rects(),
            expected
                .get_or_insert_with(|| plan.rects().to_vec())
                .as_slice()
        );
    }
}

#[test]
fn borrowed_pixels_are_never_a_partial_or_foreign_base() {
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
    }
    let mut tx = Sender::new(Channel::new(link, a, c).unwrap(), true);
    let mut ch = Channel::new(link, b, d).unwrap();
    let mut rx = Receiver::new(11, LEN).unwrap();
    let loan = Loan::default();
    tx.loan = Some(loan.clone());
    let mut send = |event, expected: &[u8], bytes: usize| {
        let before = ch.counts()[1].1;
        thread::scope(|s| {
            let worker = s.spawn(|| tx.forward(event));
            ch.receive(&mut rx, Source::Wayland, |_, rx| {
                assert!(loan.0.lock().unwrap().is_none(), "cannot lend before ACK");
                if !expected.is_empty() {
                    assert!(rx.image(KEY).unwrap().bytes() == expected);
                }
                Ok(())
            })
            .unwrap();
            worker.join().unwrap().unwrap();
        });
        let after = ch.counts()[1].1;
        assert_eq!(
            after.bytes - before.bytes - 32 * (after.messages - before.messages),
            bytes as u64
        );
        loan.0.lock().unwrap().take()
    };
    let mut pixels = vec![0; LEN];
    assert!(send(Event::Created(KEY), &[], 0).is_none());
    let (mut serial, mut prior) =
        send(Event::Attached(image(pixels.clone())), &pixels, LEN).unwrap();
    for (n, payload) in [8, 0, LEN, LEN, LEN, STRIDE, 4].into_iter().enumerate() {
        let mut id = serial;
        let mut source = loan.clone();
        match n {
            0 => {
                pixels[0] = 1;
                pixels[LEN - 1] = 2;
            }
            1 => (),
            2 => {
                source = Loan::default();
                pixels[0] = 3;
            }
            3 => {
                id -= 1;
                pixels[1] = 4;
            }
            4 => pixels.fill(7),
            5 => pixels[..STRIDE].fill(2),
            _ => pixels[STRIDE * 150 + 7] ^= 9,
        }
        let old = crate::pixels::reclaim(prior.pixels).expect("returned snapshot is exclusive");
        let event = prepare(&source, id, old, &pixels);
        (serial, prior) = send(event, &pixels, payload).unwrap();
    }
}

#[test]
fn replacement_supersedes_a_plan_without_publishing_its_base() {
    let loan = Loan::default();
    let (queue, mut inbox) = queue();
    let old = vec![9; LEN];
    let mut pixels = old.clone();
    pixels[0] = 0;
    queue.push(prepare(&loan, 2, old, &pixels)).unwrap();
    assert!(!queue.can_patch(KEY));
    pixels[LEN - 1] = 1;
    assert!(
        !queue
            .enqueue(Event::Attached(image(pixels.clone())))
            .unwrap()
    );
    assert_eq!(queue.replaced(), 1);
    assert!(
        matches!(inbox.next(), Some(Event::Attached(frame)) if frame.pixels == pixels && frame.damage.is_none())
    );
    assert!(loan.0.lock().unwrap().is_none());
}
