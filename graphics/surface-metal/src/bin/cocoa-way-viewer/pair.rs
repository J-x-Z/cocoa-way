//! Deterministic two-toplevel GTK fixture. All events are private to the test VM.
use crate::{
    Seat,
    clipboard::{Direction, Exchange, Format},
    controls::Outgoing,
    door::{Sender, Update},
};
use cocoa_way_core::{
    Key, Size,
    input::{Event, WindowAction},
};
use std::io::{self, Error};

const A: Size = Size { w: 480, h: 300 };
const B: Size = Size { w: 360, h: 240 };

#[derive(Default)]
struct Sample {
    key: Option<Key>,
    latest: Option<(u64, bool)>,
    initial: bool,
}

#[derive(Default, PartialEq, Eq)]
enum Step {
    #[default]
    Mapped,
    WaitBlue,
    Fetch,
    WaitYellow,
    Offer,
    ClosingB,
    ClosingA,
}

#[derive(Default)]
pub struct Pair {
    a: Sample,
    b: Sample,
    step: Step,
}

fn invalid() -> Error {
    Error::other("unexpected two-window GTK state")
}

fn type_key(input: &Sender, seat: &mut Seat, key: Key, code: u16) -> io::Result<()> {
    let focus = seat.focus(key, true).ok_or_else(invalid)?;
    input.input(key, focus)?;
    for down in [true, false] {
        input.input(
            key,
            Outgoing {
                event: Event::Key {
                    code,
                    down,
                    repeat: false,
                },
                masks: Some([0; 4]),
            },
        )?;
    }
    Ok(())
}

impl Pair {
    pub fn inspect(&mut self, image: &Update) -> io::Result<()> {
        let c = image.commit;
        let (sample, before, after) = match c.pixels {
            A => (&mut self.a, [0, 0, 255], [255, 0, 0]),
            B => (&mut self.b, [0, 255, 0], [0, 255, 255]),
            _ => return Err(Error::other("unexpected two-window GTK size")),
        };
        if *sample.key.get_or_insert(c.surface) != c.surface {
            return Err(invalid());
        }
        let data = image.rx.image(c.surface).ok_or_else(invalid)?.bytes();
        let center = ((c.pixels.h / 2 * c.pixels.w + c.pixels.w / 2) * 4) as usize;
        let color = data.get(center..center + 3).ok_or_else(invalid)?;
        if color != before && color != after {
            return Err(Error::other("unexpected GTK fixture color"));
        }
        sample.latest = Some((c.serial, color == after));
        Ok(())
    }

    pub fn keys(&self) -> io::Result<[(char, Key); 2]> {
        Ok([
            ('A', self.a.key.ok_or_else(invalid)?),
            ('B', self.b.key.ok_or_else(invalid)?),
        ])
    }

    pub fn drawable(
        &mut self,
        serial: u64,
        key: Key,
        input: &Sender,
        seat: &mut Seat,
        clipboard: Option<&mut Exchange>,
    ) -> io::Result<()> {
        let first = Some(key) == self.a.key;
        let sample = if first { &mut self.a } else { &mut self.b };
        if sample.latest.is_some_and(|(id, _)| id > serial) {
            return Ok(());
        }
        let Some((expected, painted)) = sample.latest.take() else {
            return Ok(());
        };
        if sample.key != Some(key) || expected != serial {
            return Err(invalid());
        }
        if !painted {
            sample.initial = true;
            if self.a.initial && self.b.initial && self.step == Step::Mapped {
                self.step = Step::WaitBlue;
                type_key(input, seat, self.a.key.ok_or_else(invalid)?, 30)?;
            }
        } else if first && self.step == Step::WaitBlue {
            if let Some(exchange) = clipboard {
                self.step = Step::Fetch;
                return exchange
                    .begin_fixture(input, key, Direction::ToMac)
                    .then_some(())
                    .ok_or_else(invalid);
            }
            self.step = Step::WaitYellow;
            type_key(input, seat, self.b.key.ok_or_else(invalid)?, 48)?;
        } else if !first && self.step == Step::WaitYellow {
            if let Some(exchange) = clipboard {
                self.step = Step::Offer;
                return exchange
                    .begin_fixture(input, key, Direction::ToLinux)
                    .then_some(())
                    .ok_or_else(invalid);
            }
            self.step = Step::ClosingB;
            input.action(key, WindowAction::Close)?;
        } else if first && self.step == Step::Mapped || !first && self.step == Step::WaitBlue {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn transfer(
        &mut self,
        outcome: Option<(Direction, Format)>,
        input: &Sender,
        seat: &mut Seat,
    ) -> io::Result<()> {
        let b = self.b.key.ok_or_else(invalid)?;
        let tag = match outcome {
            Some((_, Format::Png)) => "CW_VIEWER_PNG",
            _ => "CW_VIEWER_TEXT",
        };
        match (&self.step, outcome) {
            (Step::Fetch, Some((Direction::ToMac, _))) => {
                println!("{tag} A received");
                self.step = Step::WaitYellow;
                type_key(input, seat, b, 48)
            }
            (Step::Offer, Some((Direction::ToLinux, _))) => {
                println!("{tag} B offered");
                self.step = Step::ClosingB;
                input.action(b, WindowAction::Close)
            }
            (Step::Fetch, _) => Err(Error::other("guest to private pasteboard failed")),
            _ => Err(Error::other("private pasteboard to guest failed")),
        }
    }

    pub fn hidden(&mut self, key: Key, input: &Sender) -> io::Result<()> {
        if Some(key) == self.b.key && self.step == Step::ClosingB {
            self.step = Step::ClosingA;
            input.action(self.a.key.ok_or_else(invalid)?, WindowAction::Close)
        } else if Some(key) == self.a.key && self.step == Step::ClosingA {
            Ok(())
        } else {
            Err(invalid())
        }
    }

    pub fn closing(&self) -> bool {
        self.step == Step::ClosingA
    }
}
