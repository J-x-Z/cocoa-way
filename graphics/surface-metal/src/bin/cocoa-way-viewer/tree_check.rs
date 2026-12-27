//! Input is injected into this QA viewer only. Match every received pixel,
//! and require a nonzero drawable presentation for each matching revision.
use crate::{Update, Viewer};
use cocoa_way_core::{Key, Size, input::WindowAction};
use std::io::{self, Error};
use winit::event::{MouseButton, WindowEvent};

#[derive(Default, Copy, Clone, PartialEq, Eq)]
enum Stage {
    #[default]
    Blue,
    Green,
    Bare,
    Closing,
}

#[derive(Default)]
pub struct Check {
    root: Option<Key>,
    latest: Option<Stage>,
    next: Stage,
}

impl Check {
    pub fn inspect(&mut self, frame: &Update) -> io::Result<()> {
        let c = frame.commit;
        if *self.root.get_or_insert(c.surface) != c.surface
            || c.pixels != (Size { w: 480, h: 300 })
            || c.logical != c.pixels
        {
            return Err(Error::other("unexpected subsurface window"));
        }
        let bytes = frame
            .rx
            .image(c.surface)
            .ok_or_else(|| Error::other("missing GTK control frame"))?
            .bytes();
        if bytes.len() != 480 * 300 * 4 {
            return Err(Error::other("invalid tree image length"));
        }
        let red = [0, 0, 255, 255];
        let blue = [255, 0, 0, 255];
        let green = [0, 255, 0, 255];
        let px = bytes.as_chunks::<4>().0;
        let stage = match (px[100 * 480 + 140], px[220 * 480 + 310]) {
            (a, b) if a == blue && b == red => Stage::Blue,
            (a, b) if a == red && b == green => Stage::Green,
            (a, b) if a == red && b == red => Stage::Bare,
            _ => return Err(Error::other("unexpected GTK child colors")),
        };
        for (i, pixel) in px.iter().enumerate() {
            let (x, y) = (i % 480, i / 480);
            let expected = match stage {
                Stage::Blue if (80..200).contains(&x) && (60..140).contains(&y) => blue,
                Stage::Green if (250..370).contains(&x) && (180..260).contains(&y) => green,
                _ => red,
            };
            if *pixel != expected {
                return Err(Error::other(format!("unexpected GTK tree pixel {x},{y}")));
            }
        }
        self.latest = Some(stage);
        Ok(())
    }

    pub fn closed(&self) -> bool {
        self.next == Stage::Closing
    }
}

impl Viewer {
    pub fn tree_presented(&mut self, root: Key, revision: u64) -> io::Result<()> {
        let Some(check) = self.check.as_mut().and_then(|qa| qa.tree.as_mut()) else {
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
            Stage::Blue => {
                check.next = Stage::Green;
                println!("CW_TREE_STAGE blue");
                self.route_event(root, &WindowEvent::Focused(true))?;
                self.fixture_click(root, MouseButton::Left, 140, 100)
            }
            Stage::Green => {
                check.next = Stage::Bare;
                println!("CW_TREE_STAGE green");
                self.fixture_click(root, MouseButton::Left, 140, 100)
            }
            Stage::Bare => {
                check.next = Stage::Closing;
                println!("CW_TREE_STAGE bare");
                self.input.action(root, WindowAction::Close)
            }
            Stage::Closing => Ok(()),
        }
    }
}
