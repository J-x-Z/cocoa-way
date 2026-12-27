//! Qt Quick software-renderer probe. Wait for the selected scale, not the
//! provisional low-resolution buffer allowed before the first output enter.
use crate::{Update, Viewer, controls::Outgoing};
use cocoa_way_core::{
    Key, Size,
    input::{Event, WindowAction},
};
use std::io::{self, Error};
use winit::event::{MouseButton, WindowEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Red,
    Blue,
    Green,
    Closing,
}

pub struct Check {
    pub scale_120: u32,
    root: Option<Key>,
    latest: Option<Stage>,
    next: Stage,
}

impl Check {
    pub fn new(scale_120: u32) -> Self {
        Self {
            scale_120,
            root: None,
            latest: None,
            next: Stage::Red,
        }
    }
    pub fn inspect(&mut self, frame: &Update) -> io::Result<()> {
        let c = frame.commit;
        let scale = c.scale_120;
        let provisional = scale != self.scale_120
            && (scale == 120 || (scale == 240 && self.scale_120 == 180))
            && self.next == Stage::Red
            && self.latest.is_none();
        if *self.root.get_or_insert(c.surface) != c.surface
            || (!provisional && scale != self.scale_120)
            || c.logical != (Size { w: 480, h: 300 })
            || c.pixels
                != (Size {
                    w: 480 * scale / 120,
                    h: 300 * scale / 120,
                })
        {
            return Err(Error::other(format!(
                "unexpected Qt window {:?} {:?} {}",
                c.logical, c.pixels, c.scale_120
            )));
        }
        let bytes = frame
            .rx
            .image(c.surface)
            .ok_or_else(|| Error::other("missing Qt frame"))?
            .bytes();
        if bytes.len() != (c.pixels.w * c.pixels.h * 4) as usize {
            return Err(Error::other("unexpected Qt buffer length"));
        }
        let pixels = bytes.as_chunks::<4>().0;
        let stage = match pixels[0][..3] {
            [0, 0, 255] => Stage::Red,
            [255, 0, 0] => Stage::Blue,
            [0, 255, 0] => Stage::Green,
            _ => return Err(Error::other(format!("unexpected Qt color {:?}", pixels[0]))),
        };
        if (provisional && stage != Stage::Red) || !pixels.iter().all(|p| p[..3] == pixels[0][..3])
        {
            return Err(Error::other("unexpected Qt raster"));
        }
        self.latest = (!provisional).then_some(stage);
        Ok(())
    }
    pub fn closed(&self) -> bool {
        self.next == Stage::Closing
    }
}

impl Viewer {
    pub fn qt_presented(&mut self, root: Key, revision: u64) -> io::Result<()> {
        let Some(check) = self.check.as_mut().and_then(|qa| qa.qt.as_mut()) else {
            return Ok(());
        };
        if self
            .windows
            .get(&root)
            .is_none_or(|w| w.view.revision != revision)
            || check.latest != Some(check.next)
            || check.root != Some(root)
        {
            return Ok(());
        }
        match check.next {
            Stage::Red => {
                check.next = Stage::Blue;
                println!("CW_QT_STAGE red");
                self.route_event(root, &WindowEvent::Focused(true))?;
                self.fixture_click(root, MouseButton::Left, 173, 89)
            }
            Stage::Blue => {
                check.next = Stage::Green;
                println!("CW_QT_STAGE blue");
                for down in [true, false] {
                    self.input.input(
                        root,
                        Outgoing {
                            event: Event::Key {
                                code: 37,
                                down,
                                repeat: false,
                            },
                            masks: Some([0; 4]),
                        },
                    )?;
                }
                Ok(())
            }
            Stage::Green => {
                check.next = Stage::Closing;
                println!("CW_QT_STAGE green");
                self.input.action(root, WindowAction::Close)
            }
            Stage::Closing => Ok(()),
        }
    }
}
