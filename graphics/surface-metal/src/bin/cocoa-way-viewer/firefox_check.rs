//! Offline Firefox profile only. Wait for both page panels on a matching
//! presented drawable, not the browser chrome or its temporary empty window.
use crate::{Update, Viewer, controls::Outgoing};
use cocoa_way_core::{
    Key, Size,
    input::{Event, WindowAction},
};
use objc2_quartz_core::CACurrentMediaTime;
use std::{
    io::{self, Error},
    time::{Duration, Instant},
};
use winit::event::{DeviceId, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};

const STEPS: [(&str, [u8; 3]); 5] = [
    ("page", [217, 65, 96]),
    ("hover", [111, 48, 170]),
    ("click", [24, 86, 188]),
    ("key", [24, 132, 89]),
    ("scroll", [205, 108, 33]),
];
const RIGHT: [u8; 3] = [20, 42, 69];
const KEYS: usize = 68; // Four warmups, then 32 local and 32 large updates.

fn sample(page: &[u8], size: Size, x: usize, y: usize, [r, g, b]: [u8; 3]) -> bool {
    let w = size.w as usize;
    let p = (y * size.h as usize / 100 * w + x * w / 100) * 4;
    (0..3).all(|k| page[p + k].abs_diff([b, g, r][k]) <= 4)
}

fn token(i: usize) -> [u8; 3] {
    [
        16 + 30 * (i % 8) as u8,
        16 + 28 * (i / 8) as u8,
        238 - 3 * i as u8,
    ]
}

fn response(page: &[u8], size: Size, i: usize) -> bool {
    let (w, h) = (size.w as usize, size.h as usize);
    if !(360..=4096).contains(&w) || !(280..=4096).contains(&h) || page.len() != 4 * w * h {
        return false;
    }
    let right = if i % 2 == 1 {
        token(i)
    } else if i == 0 {
        RIGHT
    } else {
        token(i - 1)
    };
    [64, 68, 72].into_iter().all(|y| {
        [18, 25, 32]
            .into_iter()
            .all(|x| sample(page, size, x, y, token(i)) && sample(page, size, 100 - x, y, right))
    })
}

fn matches(page: &[u8], size: Size, left: [u8; 3]) -> bool {
    let (w, h) = (size.w as usize, size.h as usize);
    if !(360..=4096).contains(&w) || !(280..=4096).contains(&h) || page.len() != 4 * w * h {
        return false;
    }
    for y in [54, 62, 70, 78] {
        for x in [19, 29, 39, 61, 71, 81] {
            if !sample(page, size, x, y, if x < 50 { left } else { RIGHT }) {
                return false;
            }
        }
    }
    true
}

#[derive(Default)]
pub struct Check {
    root: Option<Key>,
    matched: bool,
    stage_draws: Vec<(usize, Size)>,
    next: usize,
    slots: Option<usize>,
    due: Option<Instant>,
    pending: Option<Sample>,
    cost: Option<Box<crate::firefox_cost::Replay>>,
    completed: usize,
}

#[derive(Default)]
struct Sample {
    key: f64,
    inspected: f64,
    draws: Vec<(usize, f64, f64)>,
    pixels: u64,
}

impl Check {
    pub fn new(mode: &std::ffi::OsStr) -> Option<Self> {
        let mode = mode.to_str()?;
        let slots = match mode {
            "--check-firefox" => None,
            "--check-firefox-2" | "--check-firefox-2-cost" => Some(2),
            "--check-firefox-3" | "--check-firefox-3-cost" => Some(3),
            _ => return None,
        };
        Some(Self {
            slots,
            cost: mode
                .ends_with("-cost")
                .then(|| Box::new(crate::firefox_cost::Replay::new())),
            ..Self::default()
        })
    }

    pub fn slots(&self) -> Option<usize> {
        self.slots
    }
    pub fn receipt_limit(&self) -> usize {
        if self.slots.is_some() { 384 } else { 128 }
    }
    pub fn expected_events(&self) -> u64 {
        if self.slots.is_some() {
            9 + KEYS as u64 * 2
        } else {
            9
        }
    }

    pub fn start_draw(&self, key: Key) -> Option<f64> {
        (self.root == Some(key)
            && self.matched
            && (self.next < STEPS.len() || self.pending.is_some()))
        .then(|| CACurrentMediaTime())
    }

    pub fn submitted(&mut self, id: usize, begin: f64, logical: Size) {
        if let Some(pending) = &mut self.pending {
            pending.draws.push((id, begin, CACurrentMediaTime()));
        } else if self.next < STEPS.len() {
            self.stage_draws.push((id, logical));
        }
    }

    fn take_stage(&mut self, ticket: Option<usize>, logical: Size) -> Option<usize> {
        if self.next >= STEPS.len() || !self.stage_draws.contains(&(ticket?, logical)) {
            return None;
        }
        let step = self.next;
        self.stage_draws.clear();
        self.next += 1;
        self.matched = false;
        Some(step)
    }

    pub fn inspect(&mut self, frame: &Update) -> io::Result<()> {
        if let Some(cost) = &mut self.cost {
            cost.image(frame);
        }
        let c = frame.commit;
        if self.root.is_some_and(|r| r != c.surface) {
            return Ok(());
        }
        let image = frame
            .rx
            .image(c.surface)
            .ok_or_else(|| Error::other("missing browser raster"))?;
        if let Some((_, expected)) = STEPS.get(self.next) {
            self.matched = matches(image.bytes(), c.pixels, *expected);
        } else if let Some(sample) = &mut self.pending {
            self.matched = response(image.bytes(), c.pixels, self.completed);
            if self.matched && sample.inspected == 0.0 {
                sample.inspected = CACurrentMediaTime();
                sample.pixels = match &frame.damage {
                    cocoa_way_core::Damage::Full => u64::from(c.pixels.w) * u64::from(c.pixels.h),
                    cocoa_way_core::Damage::Pixels(rects) => {
                        rects.iter().map(|r| u64::from(r.w) * u64::from(r.h)).sum()
                    }
                };
            }
        } else {
            self.matched = false;
        }
        if self.matched {
            self.root = Some(c.surface);
        }
        Ok(())
    }

    fn schedule(&mut self) {
        // Sweep input phase without blocking the viewer loop or queuing repeats.
        let gap = 2 + self.completed as u64 * 7 % 17;
        self.due = Some(Instant::now() + Duration::from_millis(gap));
    }

    pub fn closed(&self) -> bool {
        self.next == STEPS.len()
            && (self.slots.is_none() || self.completed == KEYS)
            && self.cost.as_ref().is_none_or(|cost| cost.done())
    }
}

impl Viewer {
    pub fn browser_key_due(&mut self, now: Instant) -> io::Result<Option<Instant>> {
        let Some(b) = self.check.as_mut().and_then(|q| q.firefox.as_mut()) else {
            return Ok(None);
        };
        if b.due.is_none_or(|deadline| deadline > now) {
            return Ok(b.due);
        }
        b.due = None;
        let root = b
            .root
            .ok_or_else(|| Error::other("missing Firefox window"))?;
        if b.completed == KEYS {
            let cost = b
                .cost
                .as_mut()
                .ok_or_else(|| Error::other("unexpected key deadline"))?;
            b.due = cost.deadline()?;
            if b.due.is_none() {
                self.input.action(root, WindowAction::Close)?;
            }
            return Ok(b.due);
        }
        if b.completed == 4
            && let Some(cost) = &mut b.cost
        {
            cost.begin()?;
        }
        let code = [36, 38][b.completed % 2];
        b.pending = Some(Sample {
            key: CACurrentMediaTime(),
            ..Sample::default()
        });
        self.browser_key(root, code)?;
        Ok(None)
    }

    fn browser_key(&mut self, root: Key, code: u16) -> io::Result<()> {
        for down in [true, false] {
            self.input.input(
                root,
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

    pub fn browser_presented(
        &mut self,
        root: Key,
        time: f64,
        ticket: Option<usize>,
    ) -> io::Result<()> {
        let Some(check) = self.check.as_mut().and_then(|qa| qa.firefox.as_mut()) else {
            return Ok(());
        };
        let Some(window) = self.windows.get(&root) else {
            return Ok(());
        };
        if check.root != Some(root) {
            return Ok(());
        }
        if let Some(sample) = &check.pending {
            // Match at draw time: an unrelated animation may have changed the
            // current revision before this drawable reached the display.
            let Some(&(_, draw, returned)) = sample.draws.iter().find(|d| Some(d.0) == ticket)
            else {
                return Ok(());
            };
            // Only host media times. The CPU may be preempted even after commit.
            if !(sample.key <= sample.inspected
                && sample.inspected <= draw
                && draw <= time
                && draw <= returned)
            {
                return Err(Error::other("unordered Firefox timings"));
            }
            let ns = |t: f64| ((t - sample.key) * 1e9).round() as u64;
            println!(
                "CW_FIREFOX_KEY {} {} {} {} {} {} {}",
                check
                    .slots
                    .ok_or_else(|| Error::other("missing test layer limit"))?,
                check.completed,
                ns(sample.inspected),
                ns(draw),
                ns(returned),
                ns(time),
                sample.pixels
            );
            check.pending = None;
            check.completed += 1;
            check.matched = false;
            if check.completed == KEYS {
                if let Some(cost) = &mut check.cost {
                    check.due = Some(cost.after_keys()?);
                    return Ok(());
                }
                return self.input.action(root, WindowAction::Close);
            }
            check.schedule();
            return Ok(());
        }
        let size = window.commit.logical;
        let Some(step) = check.take_stage(ticket, size) else {
            return Ok(());
        };
        if step == 0
            && let Some(cost) = &check.cost
        {
            cost.page(time);
        }
        println!("CW_FIREFOX_STAGE {} {} {}", STEPS[step].0, size.w, size.h);
        match step {
            0 => self.fixture_motion(root, size.w as i32 / 4, size.h as i32 * 2 / 3),
            1 => self.fixture_button(root, MouseButton::Left),
            2 => self.browser_key(root, 37),
            3 => self.route_event(
                root,
                &WindowEvent::MouseWheel {
                    device_id: DeviceId::dummy(),
                    delta: MouseScrollDelta::LineDelta(0.0, -3.0),
                    phase: TouchPhase::Moved,
                },
            ),
            _ if check.slots.is_some() => {
                check.schedule();
                Ok(())
            }
            _ => self.input.action(root, WindowAction::Close),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animated_chrome_cannot_erase_or_reuse_a_presented_stage() {
        let size = Size { w: 952, h: 692 };
        let mut check = Check::default();
        check.submitted(7, 0., size);
        check.submitted(8, 0., size);
        assert_eq!(check.take_stage(None, size), None);
        assert_eq!(check.take_stage(Some(9), size), None);
        assert_eq!(check.take_stage(Some(7), Size { w: 953, ..size }), None);
        assert_eq!(check.take_stage(Some(7), size), Some(0));
        assert_eq!(check.take_stage(Some(8), size), None);
    }

    #[test]
    fn response_tokens_are_distinct_and_never_clamped() {
        let mut tokens = std::collections::BTreeSet::new();
        for i in 0..KEYS {
            let rgb = token(i);
            assert!(rgb.iter().all(|v| (1..=254).contains(v)));
            assert!(tokens.insert(rgb));
        }
        assert_eq!(token(64), [16, 240, 46]);
    }

    #[test]
    fn require_current_page_and_reference_panel() {
        let size = Size { w: 361, h: 281 };
        let [r, g, b] = STEPS[1].1;
        let mut page = [b, g, r, 255].repeat((size.w * size.h) as usize);
        assert!(!matches(&page, size, STEPS[1].1));
        for row in page.chunks_exact_mut(4 * size.w as usize) {
            for pixel in row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .skip(size.w as usize / 2)
            {
                pixel.copy_from_slice(&[RIGHT[2], RIGHT[1], RIGHT[0], 255]);
            }
        }
        assert!(matches(&page, size, STEPS[1].1));
        assert!(!matches(&page, size, STEPS[0].1));
        assert!(!matches(&page[1..], size, STEPS[1].1));
        assert!(!matches(
            &[],
            Size {
                w: u32::MAX,
                h: 500
            },
            STEPS[1].1
        ));
    }
}
