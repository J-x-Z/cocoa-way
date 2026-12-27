use super::*;
use cocoa_way_core::{
    Key, Source,
    input::{Event, Sample},
    raster::{Change, Receiver},
};
use std::time::Instant;

const STRIDE: usize = 640 * 4;
const FRAME: usize = STRIDE * 360;

#[derive(Default)]
struct Samples {
    dispatch: Vec<u64>,
    client: Vec<u64>,
    image: Vec<u64>,
}

fn ns(start: Instant) -> u64 {
    start.elapsed().as_nanos() as u64
}

pub(super) fn input_sample(target: Key, serial: u64) -> Sample {
    let event = match serial {
        1 => Event::Focus(true),
        2 | 203 => Event::Button {
            code: 0x110,
            down: serial == 2,
        },
        204 => Event::Focus(false),
        3..=202 => {
            let n = (serial - 2) as i32;
            Event::Absolute { x: 2 * n, y: n }
        }
        _ => unreachable!(),
    };
    Sample {
        target,
        serial,
        event,
    }
}

fn exercise(input: &mut Input<'_>, stats: &mut Samples, target: Key, serial: u64) -> Instant {
    let sample = input_sample(target, serial).encode();
    let start = Instant::now();
    input.send(1, &sample);
    assert_eq!(u64::from_le_bytes(input.receive(2)), serial);
    let flushed = ns(start);
    assert_eq!(u64::from_le_bytes(input.receive(3)), serial);
    let receipt = ns(start);
    if (3..=202).contains(&serial) {
        stats.dispatch.push(flushed);
        stats.client.push(receipt);
    }
    start
}

fn inspect(rx: &mut Receiver, key: Key, row: u64) {
    rx.copy_frame(|frame, images| {
        assert_eq!(frame.layers.len(), 1);
        assert_eq!(frame.layers[0].key, key);
        let data = images.image(key).unwrap();
        assert_eq!(frame.layers[0].state.buffer, Some(data.key));
        assert_eq!(data.bytes().len(), FRAME);
        let n = row as usize;
        assert!(
            data.bytes()[n * STRIDE..(n + 1) * STRIDE]
                .iter()
                .all(|&p| p == n as u8)
        );
        if row == 0 || row == RESUME || row == 200 {
            for (y, line) in data.bytes().as_chunks::<STRIDE>().0.iter().enumerate() {
                let expected = if y <= n { y as u8 } else { 0 };
                assert!(
                    line.iter().all(|&b| b == expected),
                    "unexpected pixels in row {y}"
                );
            }
        }
        Ok(())
    })
    .unwrap()
    .unwrap();
}

pub fn run(case: &str, mut display: Display<'_>, mut input: Input<'_>) {
    let mut rx = Receiver::new(display.session(), FRAME).unwrap();
    let source = Source::Wayland;
    let key = display
        .receive(&mut rx, source, |change, _| {
            let Change::Created(key) = change else {
                panic!("first message must create surface")
            };
            Ok(key)
        })
        .unwrap();
    display
        .receive(&mut rx, source, |change, rx| {
            assert!(matches!(change,Change::Updated(c) if c.full && c.surface==key));
            inspect(rx, key, 0);
            Ok(())
        })
        .unwrap();
    let mut normal = Samples::default();
    let mut held = Samples::default();
    let mut withheld_ns = 0;
    let mut serial = 1;
    while serial <= EVENTS {
        let start = exercise(&mut input, &mut normal, key, serial);
        if (3..=202).contains(&serial) {
            let row = serial - 2;
            let stall = matches!(case, "held" | "merged") && row == HOLD;
            let mut latest = None;
            display
                .receive(&mut rx, source, |change, rx| {
                    let elapsed = ns(start);
                    let Change::Updated(c) = change else {
                        panic!("missing motion frame")
                    };
                    assert_eq!(c.full, case == "full");
                    assert_eq!(c.surface, key);
                    normal.image.push(elapsed);
                    inspect(rx, key, row);
                    if stall {
                        // Hold the only graphics credit until the client has
                        // processed 80 further motions. Input must remain live.
                        let pause = Instant::now();
                        for next in (HOLD + 1)..=RESUME {
                            serial = next + 2;
                            latest = Some(exercise(&mut input, &mut held, key, serial));
                        }
                        withheld_ns = ns(pause);
                    }
                    Ok(())
                })
                .unwrap();
            if let Some(start) = latest {
                display
                    .receive(&mut rx, source, |change, rx| {
                        held.image.push(ns(start));
                        assert!(matches!(change,Change::Updated(c) if c.full == (case == "held") && c.surface==key));
                        inspect(rx, key, RESUME);
                        Ok(())
                    })
                    .unwrap();
            }
        }
        serial += 1;
    }
    display
        .receive(&mut rx, source, |change, rx| {
            assert!(matches!(change,Change::Updated(c) if c.buffer.is_none()));
            assert_eq!(rx.resident_bytes(), 0);
            rx.copy_frame(|frame, _| {
                assert!(frame.layers.is_empty());
                Ok(())
            })
            .unwrap()
            .unwrap();
            Ok(())
        })
        .unwrap();
    display
        .receive(&mut rx, source, |change, rx| {
            assert_eq!(change, Change::Destroyed(key));
            assert_eq!(rx.resident_bytes(), 0);
            Ok(())
        })
        .unwrap();
    let skipped = u64::from_le_bytes(input.receive(4));
    let readings = input.receive::<16>(5);
    let read_bytes = u64::from_le_bytes(readings[..8].try_into().unwrap());
    let partial = u64::from_le_bytes(readings[8..].try_into().unwrap());
    assert_eq!(
        partial,
        match case {
            "crop" | "merged" => 200,
            "held" => 121,
            _ => 0,
        }
    );
    assert_eq!(
        read_bytes,
        (201 - partial) * FRAME as u64 + partial * STRIDE as u64
    );
    println!("CW_READ {case} {read_bytes} {partial}");
    let [(acks, meta), (_, pixels)] = display.counts();
    let (sent, replies) = input.lane.counts();
    assert_eq!(sent.messages, EVENTS);
    assert_eq!(replies.messages, 2 * EVENTS + 2);
    assert_eq!(
        skipped,
        if matches!(case, "held" | "merged") {
            79
        } else {
            0
        }
    );
    let payload = match case {
        "full" => FRAME * 201,
        "dirty" | "crop" | "merged" => FRAME + 200 * STRIDE,
        "held" => FRAME * 2 + 120 * STRIDE,
        _ => unreachable!(),
    };
    assert_eq!(pixels.bytes, payload as u64 + 32 * pixels.messages);
    println!(
        "CW_WL {case} {EVENTS} {skipped} {withheld_ns} {} {} {} {} {payload}",
        meta.bytes,
        acks.bytes,
        pixels.bytes,
        sent.bytes + replies.bytes
    );
    for (phase, samples) in [("moving", normal), ("withheld", held)] {
        if !samples.client.is_empty() {
            println!("CW_NS {case} {phase} dispatch {:?}", samples.dispatch);
            println!("CW_NS {case} {phase} client {:?}", samples.client);
            println!("CW_NS {case} {phase} image {:?}", samples.image);
        }
    }
}
