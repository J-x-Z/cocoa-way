//! Synthetic events stay inside this viewer. Only advance on a nonzero
//! drawable callback for the current composition, never merely on submit.
use crate::{Update, Viewer};
use cocoa_way_core::{Key, Size, input::WindowAction};
use std::io::{self, Error};
use std::time::{Duration, Instant};
use winit::event::{DeviceId, ElementState, MouseButton, WindowEvent};

#[derive(Default, PartialEq, Eq)]
enum Step {
    #[default]
    Red,
    Edge,
    Blue,
    Menu,
    Choose(Instant, Key),
    Green,
    Closing,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Color {
    #[default]
    Red,
    Blue,
    Green,
}

#[derive(Default)]
pub struct Check {
    root: Option<Key>,
    color: Color,
    step: Step,
}

impl Check {
    pub fn inspect(&mut self, frame: &Update) -> io::Result<()> {
        let c = frame.commit;
        if *self.root.get_or_insert(c.surface) != c.surface
            || c.pixels != (Size { w: 480, h: 300 })
            || c.logical != c.pixels
        {
            return Err(Error::other("unexpected GTK parent"));
        }
        let data = frame
            .rx
            .image(c.surface)
            .ok_or_else(|| Error::other("missing parent"))?
            .bytes();
        let i = (150 * 480 + 240) * 4;
        self.color = match data.get(i..i + 3) {
            Some([0, 0, 255]) => Color::Red,
            Some([255, 0, 0]) => Color::Blue,
            Some([0, 255, 0]) => Color::Green,
            _ => return Err(Error::other("unexpected menu parent color")),
        };
        Ok(())
    }
    pub fn closed(&self) -> bool {
        self.step == Step::Closing
    }
}

impl Viewer {
    pub fn menu_deadline(&mut self, now: Instant) -> io::Result<Option<Instant>> {
        let Some(check) = self.check.as_mut().and_then(|c| c.menu.as_mut()) else {
            return Ok(None);
        };
        let Step::Choose(due, key) = check.step else {
            return Ok(None);
        };
        if due > now {
            return Ok(Some(due));
        }
        let root = check.root.ok_or_else(|| Error::other("missing GTK root"))?;
        let ((x, y), size) = self
            .windows
            .get(&root)
            .and_then(|w| w.view.menus.geometry(key))
            .ok_or_else(|| Error::other("GTK menu vanished before selection"))?;
        check.step = Step::Green;
        self.fixture_click(
            root,
            MouseButton::Left,
            x + size.w as i32 / 2,
            y + size.h as i32 / 2,
        )?;
        Ok(None)
    }
    pub fn fixture_click(
        &mut self,
        root: Key,
        button: MouseButton,
        x: i32,
        y: i32,
    ) -> io::Result<()> {
        self.fixture_motion(root, x, y)?;
        self.fixture_button(root, button)
    }

    pub fn fixture_motion(&mut self, root: Key, x: i32, y: i32) -> io::Result<()> {
        let window = &self.windows[&root];
        let size = window.commit.logical;
        if !(0..size.w as i32).contains(&x) || !(0..size.h as i32).contains(&y) {
            return Err(Error::other("outside the fixture window"));
        }
        let backing = window.view.size;
        let scale = (backing.w as f64 / size.w as f64).min(backing.h as f64 / size.h as f64);
        let coord = |v: i32, n: u32, total: f64| {
            let fit = (total * scale).round();
            ((n as f64 - fit) / 2.).floor() + (v as f64 + 0.5) * fit / total
        };
        let device_id = DeviceId::dummy();
        let position = (
            coord(x, backing.w, size.w as f64),
            coord(y, backing.h, size.h as f64),
        )
            .into();
        self.route_event(
            root,
            &WindowEvent::CursorMoved {
                device_id,
                position,
            },
        )
    }

    pub fn fixture_button(&mut self, root: Key, button: MouseButton) -> io::Result<()> {
        let device_id = DeviceId::dummy();
        for state in [ElementState::Pressed, ElementState::Released] {
            self.route_event(
                root,
                &WindowEvent::MouseInput {
                    device_id,
                    state,
                    button,
                },
            )?;
        }
        Ok(())
    }

    pub fn menu_presented(&mut self, root: Key, revision: u64) -> io::Result<()> {
        let Some(window) = self.windows.get(&root) else {
            return Ok(());
        };
        if window.view.revision != revision {
            return Ok(());
        }
        let menus = &window.view.menus;
        let Some(check) = self.check.as_mut().and_then(|c| c.menu.as_mut()) else {
            return Ok(());
        };
        match (&check.step, menus.top_grab(), check.color) {
            (Step::Red, None, Color::Red) => {
                check.step = Step::Edge;
                println!("CW_MENU_STAGE red");
                self.route_event(root, &WindowEvent::Focused(true))?;
                self.fixture_click(root, MouseButton::Right, 445, 260)
            }
            (Step::Blue, None, Color::Blue) => {
                if self.seat.owner != Some(root) {
                    return Err(Error::other("parent focus missing on dismissal"));
                }
                check.step = Step::Menu;
                println!("CW_MENU_STAGE blue");
                self.fixture_click(root, MouseButton::Right, 140, 85)
            }
            (Step::Edge, Some(k), Color::Red) | (Step::Menu, Some(k), Color::Blue) => {
                let ((x, y), size) = menus
                    .geometry(k)
                    .ok_or_else(|| Error::other("missing GTK menu"))?;
                if self.seat.owner != Some(k)
                    || !(0..480).contains(&(x + size.w as i32 / 2))
                    || !(0..300).contains(&(y + size.h as i32 / 2))
                {
                    return Err(Error::other("unfocused or unreachable menu"));
                }
                if check.step == Step::Edge {
                    if menus.hit(15, 15).is_some() {
                        return Err(Error::other("dismissal would hit the menu"));
                    }
                    check.step = Step::Blue;
                    println!("CW_MENU_STAGE edge {x} {y} {} {}", size.w, size.h);
                    return self.fixture_click(root, MouseButton::Left, 15, 15);
                }
                // Allow GTK to distinguish selection from the opening click.
                // This deadline drives only the synthetic fixture.
                check.step = Step::Choose(Instant::now() + Duration::from_millis(550), k);
                println!("CW_MENU_STAGE popup {x} {y} {} {}", size.w, size.h);
                Ok(())
            }
            (Step::Green, None, Color::Green) => {
                if self.seat.owner != Some(root) {
                    return Err(Error::other("parent focus was not restored"));
                }
                check.step = Step::Closing;
                println!("CW_MENU_STAGE green");
                self.input.action(root, WindowAction::Close)
            }
            _ => Ok(()),
        }
    }
}
