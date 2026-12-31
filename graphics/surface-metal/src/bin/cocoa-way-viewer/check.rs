//! Only explicit test fixtures use synthetic inputs. Never read
//! a global event, send an AppKit keystroke or persist any guest pixels.
use crate::{
    controls::Outgoing,
    door::{Sender, Update},
};
use cocoa_way_core::{
    Key, Size,
    input::{Event, WindowAction},
};
use cocoa_way_surface_metal::Presentation;
use objc2_metal::MTLCommandBufferStatus;
use std::{
    collections::BTreeMap,
    io::{self, Error},
};

const RESIZE: Size = Size { w: 1620, h: 875 };

fn resize_target(step: u32) -> winit::dpi::LogicalSize<u32> {
    let offset = step.min(8 - step);
    winit::dpi::LogicalSize::new(780 + 32 * offset, 460 + 24 * offset)
}

#[derive(Default)]
pub struct Check {
    resize: Option<(u32, usize)>,
    sweep: u32,
    sweep_tickets: Option<std::ops::Range<usize>>,
    pub menu: Option<crate::menu_check::Check>,
    pub tree: Option<crate::tree_check::Check>,
    pub qt: Option<crate::qt_check::Check>,
    pub firefox: Option<crate::firefox_check::Check>,
    pub cube: Option<crate::cube_check::Check>,
    pub game: Option<crate::game_check::Check>,
    pair: Option<crate::pair::Pair>,
    initial: Option<Size>,
    requested: bool,
    size: Option<Size>,
    colors: Vec<u32>,
    latest: Option<(u64, u32)>,
    // A guest can keep rendering while the display server retires earlier
    // commands. Match pixels and test phase at submit, not at callback time.
    queued: BTreeMap<(Key, u64), (Size, u32, usize)>,
    receipts: Vec<(Key, Presentation)>,
}

impl Check {
    pub fn timeout(&self) {
        let done = self
            .receipts
            .iter()
            .filter(|(_, r)| r.command_status() == Some(MTLCommandBufferStatus::Completed))
            .count();
        let shown = self
            .receipts
            .iter()
            .filter(|(_, r)| r.presented_time().is_some())
            .count();
        let zero = self
            .receipts
            .iter()
            .filter(|(_, r)| r.drawable_returned_zero())
            .count();
        eprintln!(
            "Viewer timeout: {} submitted, {done} completed, {shown} presented, {zero} zero timestamps",
            self.receipts.len()
        );
    }

    pub fn paired(&self) -> bool {
        self.pair.is_some()
    }

    pub fn transfer(
        &mut self,
        outcome: Option<(crate::clipboard::Direction, crate::clipboard::Format)>,
        input: &Sender,
        seat: &mut crate::Seat,
    ) -> io::Result<()> {
        self.pair
            .as_mut()
            .ok_or_else(|| Error::other("unexpected clipboard"))?
            .transfer(outcome, input, seat)
    }

    pub fn cursor(&self, key: Key, x: i32, y: i32, size: Size, rgba: &[u8]) -> io::Result<()> {
        let pair = self
            .pair
            .as_ref()
            .ok_or_else(|| Error::other("not paired"))?;
        let (tag, _) = pair
            .keys()?
            .into_iter()
            .find(|&(_, k)| key == k)
            .ok_or_else(|| Error::other("wrong cursor focus"))?;
        let (hotspot, color) = if tag == 'A' {
            ((1, 3), [255, 0, 255, 255])
        } else {
            ((5, 7), [0, 255, 255, 255])
        };
        if (x, y) != hotspot
            || size != (Size { w: 17, h: 13 })
            || rgba.len() != 17 * 13 * 4
            || !rgba.as_chunks::<4>().0.iter().all(|p| *p == color)
        {
            return Err(Error::other(format!(
                "wrong GTK {tag} cursor: {x},{y} {size:?} {:?}",
                rgba.get(..4)
            )));
        }
        println!("CW_VIEWER_ICON {tag} {x} {y}");
        Ok(())
    }

    fn phase(&self) -> usize {
        usize::from(self.requested) + self.colors.len()
    }

    pub fn new(mode: &std::ffi::OsStr, demand: bool) -> Self {
        Self {
            resize: (mode == "--check-gtk" && demand).then_some((0, 0)),
            menu: (mode == "--check-gtk-menu").then(crate::menu_check::Check::default),
            tree: (mode == "--check-gtk-tree").then(crate::tree_check::Check::default),
            firefox: crate::firefox_check::Check::new(mode),
            game: crate::game_check::mode(mode),
            cube: crate::cube_check::mode(mode)
                .map(|(_, keys)| crate::cube_check::Check::new(keys)),
            pair: (mode == "--check-gtk-windows").then(crate::pair::Pair::default),
            qt: match mode.to_str() {
                Some("--check-qt-1") => Some(crate::qt_check::Check::new(120)),
                Some("--check-qt-1.5") => Some(crate::qt_check::Check::new(180)),
                Some("--check-qt-2") => Some(crate::qt_check::Check::new(240)),
                _ => None,
            },
            ..Self::default()
        }
    }

    // Change size on eight successive acquisitions, not eight successful
    // presentations. A policy which discards every stale frame must fail.
    pub fn live_resize(&mut self, view: &mut crate::view::View) -> io::Result<()> {
        if self.sweep == 0 || !view.can_test_resize() {
            return Ok(());
        }
        let mut target = resize_target(4);
        self.sweep -= 1;
        target.width -= 4 * self.sweep;
        target.height -= 3 * self.sweep;
        if self.sweep == 0
            && let Some((4, floor)) = self.resize
        {
            let end = self.next_ticket();
            if end <= floor {
                return Err(Error::other("continuous resize starved display"));
            }
            self.sweep_tickets = Some(floor..end);
        }
        view.test_resize(target)?;
        Ok(())
    }

    pub fn resizing(
        &mut self,
        view: &mut crate::view::View,
        ticket: Option<usize>,
        extent: cocoa_way_core::Size,
    ) -> io::Result<bool> {
        let Some((step, floor)) = self.resize else {
            return Ok(false);
        };
        // A new guest animation frame does not invalidate a demonstrated host
        // extent. Only submissions made after the resize count.
        if self.sweep != 0
            || ticket.is_none_or(|t| t < floor)
            || extent != view.size
            || !view.can_test_resize()
        {
            return Ok(true);
        }
        if step > 0 {
            let target = resize_target(step);
            let actual = view
                .window
                .inner_size()
                .to_logical::<u32>(view.window.scale_factor());
            if target != actual || view.size.w == 0 || view.size.h == 0 {
                return Err(Error::other("host resize did not settle"));
            }
            println!(
                "CW_HOST_RESIZE {step} {} {} {} {}",
                actual.width, actual.height, view.size.w, view.size.h
            );
        }
        if step == 8 {
            self.resize = None;
            return Ok(false);
        }
        self.resize = Some((step + 1, self.next_ticket()));
        if step == 3 {
            self.sweep = 8;
            self.live_resize(view)?;
        } else {
            view.test_resize(resize_target(step + 1))?;
        }
        Ok(true)
    }

    pub fn fixed_size(&self) -> bool {
        self.paired()
            || self.menu.is_some()
            || self.tree.is_some()
            || self.qt.is_some()
            || self.cube.is_some()
            || self.game.is_some()
            || self.firefox.is_some()
    }

    pub fn hidden(&mut self, key: Key, input: &Sender) -> io::Result<()> {
        if let Some(pair) = &mut self.pair {
            pair.hidden(key, input)?;
        }
        Ok(())
    }

    pub fn inspect(&mut self, image: &Update, retained: bool) -> io::Result<()> {
        if let Some(game) = &mut self.game {
            return game.inspect(image, retained);
        }
        if let Some(cube) = &mut self.cube {
            return cube.inspect(image);
        }
        if let Some(browser) = &mut self.firefox {
            return browser.inspect(image);
        }
        if let Some(qt) = &mut self.qt {
            return qt.inspect(image);
        }
        if let Some(tree) = &mut self.tree {
            return tree.inspect(image);
        }
        if let Some(menu) = &mut self.menu {
            return menu.inspect(image);
        }
        if let Some(pair) = &mut self.pair {
            return pair.inspect(image);
        }
        // A resize may present the current texture again. A no-op commit
        // does not replace its serial, even when the next draw is pending.
        if retained {
            return Ok(());
        }
        let c = image.commit;
        let raster = image
            .rx
            .image(c.surface)
            .ok_or_else(|| Error::other("no GTK image"))?;
        self.initial.get_or_insert(c.pixels);
        self.size = Some(c.pixels);
        let (mut count, mut light) = (0u32, 0u32);
        for &[b, g, r, a] in raster.bytes().as_chunks::<4>().0.iter().step_by(37) {
            if a > 192 {
                count += 1;
                light += u32::from(r.min(g).min(b) > 165);
            }
        }
        self.latest = Some((
            c.serial,
            if count < 1024 {
                500
            } else {
                light * 1000 / count
            },
        ));
        Ok(())
    }

    pub fn next_ticket(&self) -> usize {
        self.receipts.len()
    }

    pub fn submitted(&mut self, receipt: Presentation, key: Key) -> io::Result<()> {
        let limit = if self.game.is_some() {
            crate::game_check::LIMIT
        } else {
            self.cube.as_ref().map_or_else(
                || self.firefox.as_ref().map_or(128, |b| b.receipt_limit()),
                |c| c.limit(),
            )
        };
        if self.receipts.len() >= limit {
            return Err(Error::other("too many viewer test frames"));
        }
        if let Some((serial, brightness)) = self.latest.take() {
            if serial != receipt.serial {
                return Err(Error::other("wrong GTK presentation serial"));
            }
            let size = self.size.ok_or_else(|| Error::other("missing size"))?;
            self.queued
                .insert((key, serial), (size, brightness, self.phase()));
        }
        self.receipts.push((key, receipt));
        Ok(())
    }

    // Closing a window on command submission can discard its final drawable.
    // Only the test sequence waits for this event; live input never does.
    pub fn drawable(
        &mut self,
        serial: u64,
        key: Key,
        input: &Sender,
        seat: &mut crate::Seat,
        clipboard: Option<&mut crate::clipboard::Exchange>,
    ) -> io::Result<()> {
        if self.game.is_some() {
            return Ok(());
        }
        if let Some(cube) = &mut self.cube {
            return cube.drawable(serial, key, input);
        }
        if let Some(pair) = &mut self.pair {
            return pair.drawable(serial, key, input, seat, clipboard);
        }
        let Some((observed, bright, phase)) = self.queued.remove(&(key, serial)) else {
            return Ok(());
        };
        if phase != self.phase() {
            return Ok(());
        }
        match self.colors.len() {
            0 if bright > 600 && !self.requested => {
                input.input(
                    key,
                    Outgoing {
                        event: Event::Focus(true),
                        masks: Some([0; 4]),
                    },
                )?;
                self.requested = true;
                let action = if input.window_state() {
                    WindowAction::Configure(RESIZE, cocoa_way_core::input::WindowMode::Windowed)
                } else {
                    WindowAction::Resize(RESIZE)
                };
                return input.action(key, action);
            }
            0 if bright > 600
                && Some(observed) != self.initial
                && observed.w >= RESIZE.w
                && observed.h >= RESIZE.h => {}
            1 if bright < 400 => {}
            2 if bright > 600 && bright.abs_diff(self.colors[0]) <= 80 => {
                self.colors.push(bright);
                return input.action(key, WindowAction::Close);
            }
            _ => return Ok(()),
        };
        self.colors.push(bright);
        for (code, down) in [(29, true), (32, true), (32, false), (29, false)] {
            input.input(
                key,
                Outgoing {
                    event: Event::Key {
                        code,
                        down,
                        repeat: false,
                    },
                    masks: Some([if code == 29 && !down { 0 } else { 4 }, 0, 0, 0]),
                },
            )?;
        }
        Ok(())
    }

    pub fn finished(&self, sent: u64, acks: u64, expired: bool) -> io::Result<bool> {
        let (mut done, mut shown, mut zero) = (0, 0, 0);
        for (_, r) in &self.receipts {
            match r.command_status() {
                Some(MTLCommandBufferStatus::Completed) => done += 1,
                Some(MTLCommandBufferStatus::Error) => {
                    return Err(Error::other("GPU command failed"));
                }
                _ => {}
            }
            if r.presented_time().is_some() {
                shown += 1;
            }
            if r.drawable_returned_zero() {
                zero += 1;
            }
        }
        let total = self.receipts.len();
        let missing = total - shown - zero;
        if !expired && (done != total || missing != 0) {
            return Ok(false);
        }
        if let Some(game) = &self.game {
            if done != total || missing != 0 {
                return Err(Error::other("missing game GPU or display receipts"));
            }
            return game.finish(&self.receipts, sent, acks);
        }
        if let Some(cube) = &self.cube {
            if done != total || missing != 0 {
                return Err(Error::other("incomplete cube GPU or presentation results"));
            }
            return cube.finish(&self.receipts, sent, acks);
        }
        if let Some(browser) = &self.firefox {
            if !browser.closed()
                || sent != browser.expected_events()
                || acks != sent
                || shown < 5
                || done != total
                || missing != 0
            {
                return Err(Error::other(format!(
                    "incomplete browser input: {sent}/{acks}, {total}/{done}/{shown}"
                )));
            }
            println!("CW_FIREFOX 1 {sent} {acks} {total} {done} {shown} {zero}");
            return Ok(true);
        }
        if let Some(qt) = &self.qt {
            if !qt.closed()
                || sent != 7
                || acks != sent
                || shown < 3
                || done != total
                || missing != 0
            {
                return Err(Error::other(format!(
                    "incomplete Qt input: {sent}/{acks}, {total}/{done}/{shown}"
                )));
            }
            println!(
                "CW_QT 1 {} {sent} {acks} {total} {done} {shown} {zero}",
                f64::from(qt.scale_120) / 120.
            );
            return Ok(true);
        }
        if let Some(tree) = &self.tree {
            if !tree.closed()
                || sent != 8
                || acks != sent
                || shown < 3
                || done != total
                || missing != 0
            {
                return Err(Error::other(format!(
                    "incomplete GTK tree: {sent}/{acks}, {total}/{done}/{shown}"
                )));
            }
            println!("CW_GTK_TREE 1 {sent} {acks} {total} {done} {shown} {zero}");
            return Ok(true);
        }
        if let Some(menu) = &self.menu {
            if !menu.closed()
                || sent != 17
                || acks != sent
                || shown < 5
                || done != total
                || missing != 0
            {
                return Err(Error::other(format!(
                    "incomplete GTK menu: {sent}/{acks}, {total}/{done}/{shown}"
                )));
            }
            println!("CW_GTK_MENU 1 {sent} {acks} {total} {done} {shown} {zero}");
            return Ok(true);
        }
        if let Some(pair) = &self.pair {
            if !pair.closing() || done != total || sent != 8 || sent != acks || total < 4 {
                return Err(Error::other("incomplete two-window sequence"));
            }
            println!("CW_GTK_WINDOWS 2 {sent} {acks} {total} {done} {shown} {zero} {missing}");
            for (tag, key) in pair.keys()? {
                let mut count = 0;
                let mut valid = 0;
                for (k, r) in &self.receipts {
                    if *k == key {
                        count += 1;
                        valid += usize::from(r.presented_time().is_some());
                    }
                }
                println!("CW_GTK_WINDOW {tag} {count} {valid}");
            }
            return Ok(true);
        }
        let [light, dark, restored] = self.colors[..] else {
            return Err(Error::other("GTK colors missing"));
        };
        let size = self.size.ok_or_else(|| Error::other("no GTK surface"))?;
        let first = self
            .initial
            .ok_or_else(|| Error::other("missing original geometry"))?;
        if done != total || sent != 11 || acks != sent || first == size {
            return Err(Error::other("incomplete GTK input or GPU commands"));
        }
        if let Some(tickets) = &self.sweep_tickets {
            let presented = self.receipts[tickets.clone()]
                .iter()
                .filter(|(_, r)| r.presented_time().is_some())
                .count();
            println!("CW_HOST_SWEEP 8 {} {presented}", tickets.len());
        }
        println!(
            "CW_VIEWER_GTK 2 {sent} {acks} {light} {dark} {restored} {total} {done} {shown} {zero} {missing} {} {} {} {}",
            first.w, first.h, size.w, size.h
        );
        Ok(true)
    }
}
