use super::{
    MOVES, ROUNDS,
    ports::{self, Input},
};
use cocoa_way_core::{
    Key, Source,
    cursor::{Gate, Lock, Selection, State, Update},
    input::{Event, RelativePair, Sample},
    raster::{Change, Receiver},
    transport::{LIVE, Lane, RELATIVE_PAIR},
};
use std::time::Instant;

struct Seat<'a> {
    input: Input<'a>,
    feedback: Input<'a>,
    key: Key,
    serial: u64,
    gate: Gate,
}

impl Seat<'_> {
    fn send(&mut self, event: Event) -> u64 {
        self.serial += 1;
        let msg = Sample {
            serial: self.serial,
            target: self.key,
            event,
        };
        self.input.send(1, &msg.encode());
        self.serial
    }
    fn ack(&mut self, serial: u64) {
        assert_eq!(u64::from_le_bytes(self.input.receive(2)), serial);
    }
    fn expect(&mut self, state: State) {
        let update = Update::decode(&self.feedback.receive(1)).unwrap();
        assert_eq!(update.applied, self.serial);
        self.gate.apply(update, self.serial).unwrap();
        assert_eq!(self.gate.state(), state);
    }
    fn run(&mut self) -> u64 {
        let requested = State {
            target: Some(self.key),
            lock: Lock::Requested,
            selection: Selection::Default,
        };
        let named = State {
            selection: Selection::Named(4),
            ..requested
        };
        let active = State {
            lock: Lock::Active,
            selection: Selection::Hidden,
            ..requested
        };
        let mut timings = Vec::with_capacity(ROUNDS);
        for round in 0..ROUNDS {
            let begin = Instant::now();
            let enter = self.send(Event::Focus(true));
            self.gate.focus(Some(self.key), enter).unwrap();
            self.ack(enter);
            let ack = begin.elapsed().as_nanos();
            self.expect(requested);
            self.expect(named); // includes guest dispatch, wl_pointer.enter, and application reply
            let shape = begin.elapsed().as_nanos();

            let begin = Instant::now();
            let lock = self.send(Event::Lock(true));
            self.gate.authorize(self.key, lock, true).unwrap();
            self.ack(lock);
            self.expect(active);
            let approval = begin.elapsed().as_nanos();

            let begin = Instant::now();
            for i in 0..MOVES {
                let dx = 256 + i as i32;
                if matches!(round % 4, 1 | 2) {
                    self.serial += 1;
                    let motion = RelativePair {
                        delta: [dx, -512],
                        unaccelerated: [-128, 512 + i as i32],
                    };
                    self.input
                        .send(RelativePair::KIND, &motion.encode(self.key, self.serial));
                } else {
                    self.send(Event::Relative { dx, dy: -512 });
                }
            }
            let down = self.send(Event::Button {
                code: 0x110,
                down: true,
            });
            let up = self.send(Event::Button {
                code: 0x110,
                down: false,
            });
            assert_eq!(up, down + 1);
            for serial in lock + 1..=up {
                self.ack(serial);
            }
            let burst = begin.elapsed().as_nanos();

            if round % 2 == 0 {
                let unlock = self.send(Event::Lock(false));
                self.gate.authorize(self.key, unlock, false).unwrap();
                self.ack(unlock);
                self.expect(named);
            }
            let leave = self.send(Event::Focus(false));
            self.gate.focus(None, leave).unwrap();
            self.ack(leave);
            self.expect(State::default());
            timings.push((ack, shape, approval, burst));
        }
        let events = u64::from_le_bytes(self.input.receive(3));
        for (ack, shape, approval, burst) in timings {
            println!("CW_CURSOR_NS {ack} {shape} {approval} {burst}");
        }
        events
    }
}

pub fn run() {
    let [mut control, mut input, mut pixels, mut cursor] = ports::take_ports();
    let (mut display, input, link) = ports::negotiate(
        &mut control,
        &mut input,
        &mut pixels,
        LIVE | Lane::Cursor.bit() | RELATIVE_PAIR,
    );
    assert!(link.relative_pair());
    let feedback = Input {
        pipe: &mut cursor,
        lane: link.bind(Lane::Cursor).unwrap(),
    };
    let mut rx = Receiver::new(display.session(), 256).unwrap();
    let key = display
        .receive(&mut rx, Source::Wayland, |change, _| {
            let Change::Created(key) = change else {
                panic!("missing surface")
            };
            Ok(key)
        })
        .unwrap();
    let mut seat = Seat {
        input,
        feedback,
        key,
        serial: 0,
        gate: Gate::default(),
    };
    let events = display
        .receive(&mut rx, Source::Wayland, |change, rx| {
            let Change::Updated(update) = change else {
                panic!("missing SHM commit")
            };
            assert_eq!(update.surface, key);
            assert_eq!(rx.image(key).unwrap().bytes().len(), 256);
            // Withhold the ACK while the application checks every event.
            Ok(seat.run())
        })
        .unwrap();
    assert!((2..=4).contains(&events));
    for _ in 2..events {
        display
            .receive(&mut rx, Source::Wayland, |change, _| {
                match change {
                    Change::Updated(c) if c.buffer.is_none() => assert_eq!(c.surface, key),
                    Change::Destroyed(k) => assert_eq!(k, key),
                    _ => panic!("unexpected graphics during input test"),
                }
                Ok(())
            })
            .unwrap();
    }
    println!("CW_CURSOR {ROUNDS} {MOVES} {} {events}", seat.serial);
    println!("CW_CURSOR_PAIRS {} ABBA", ROUNDS / 2 * MOVES);
}
