//! A guest request is only a hint. Native acquisition needs a fresh local
//! keypress over focused content. No event tap and no process-global hotkey.
use crate::{Viewer, controls::Outgoing};
use cocoa_way_core::{
    Key, Size,
    cursor::{Lock, State},
    input::{Event, RelativePair},
    pointer_input::relative_delta,
};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window},
};

pub const TITLE: &str = "Cocoa-Way | Linux";
const REQUEST: &str = "Cocoa-Way | Linux | F8 to capture pointer";
const CAPTURED: &str = "Cocoa-Way | Linux | Esc to release pointer";

// Match the native session menus. Read the preference once, not on cursor updates.
pub(super) fn session_chinese() -> bool {
    use objc2::{rc::Retained, runtime::AnyObject};
    use objc2_foundation::NSString;

    // SAFETY: NSLocale.preferredLanguages is an array of NSStrings. The viewer
    // does not enable Foundation's NSLocale bindings.
    unsafe {
        let languages: Retained<AnyObject> =
            objc2::msg_send_id![objc2::class!(NSLocale), preferredLanguages];
        let first: Option<Retained<NSString>> = objc2::msg_send_id![&*languages, firstObject];
        first.is_some_and(|s| s.to_string().starts_with("zh"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Failed,
    TimedOut,
    Escape,
    FocusLost,
    Released,
}

pub(super) fn title(
    session_zh: Option<bool>,
    requested: bool,
    grab: Option<&Capture>,
    last: &mut Option<Outcome>,
) -> &'static str {
    let Some(zh) = session_zh else {
        return if grab.is_some() {
            CAPTURED
        } else if requested {
            REQUEST
        } else {
            TITLE
        };
    };
    session_title(zh, requested, grab.map(|g| g.status), last)
}

fn session_title(
    zh: bool,
    requested: bool,
    status: Option<Status>,
    last: &mut Option<Outcome>,
) -> &'static str {
    let text = |en, cn| if zh { cn } else { en };
    if last.is_some() && (status.is_some() || (requested && *last != Some(Outcome::Failed))) {
        *last = None;
    }
    match (status, *last) {
        (Some(Status::Waiting(_)), _) => text(
            "Cocoa-Way | Linux | Waiting for pointer lock · Esc to release",
            "Cocoa-Way | Linux | 等待锁定指针 · Esc 释放",
        ),
        (Some(Status::Active), _) => text(
            "Cocoa-Way | Linux | Pointer locked · Esc to release",
            "Cocoa-Way | Linux | 指针已锁定 · Esc 释放",
        ),
        (_, Some(Outcome::Failed)) if requested => text(
            "Cocoa-Way | Linux | Pointer capture failed · F8 to retry",
            "Cocoa-Way | Linux | 指针锁定失败 · F8 重试",
        ),
        (_, Some(Outcome::Failed)) => text(
            "Cocoa-Way | Linux | Pointer capture failed",
            "Cocoa-Way | Linux | 指针锁定失败",
        ),
        (_, Some(Outcome::TimedOut)) => text(
            "Cocoa-Way | Linux | Pointer lock timed out · Pointer released",
            "Cocoa-Way | Linux | 指针锁定超时 · 已释放",
        ),
        (_, Some(Outcome::Escape)) => text(
            "Cocoa-Way | Linux | Pointer released by Esc",
            "Cocoa-Way | Linux | 已按 Esc 释放指针",
        ),
        (_, Some(Outcome::FocusLost)) => text(
            "Cocoa-Way | Linux | Pointer released on focus loss",
            "Cocoa-Way | Linux | 窗口失焦 · 指针已释放",
        ),
        (_, Some(Outcome::Released)) => text(
            "Cocoa-Way | Linux | Pointer released",
            "Cocoa-Way | Linux | 指针已释放",
        ),
        (_, None) if requested => text(REQUEST, "Cocoa-Way | Linux | 按 F8 锁定指针"),
        (_, None) => TITLE,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Waiting(Instant),
    Active,
}

impl Status {
    fn feedback(self, state: State, key: Key, now: Instant) -> Option<Self> {
        if state.target != Some(key) || matches!(self, Self::Waiting(t) if now >= t) {
            return None;
        }
        match (self, state.lock) {
            (_, Lock::Active) => Some(Self::Active),
            (Self::Waiting(_), Lock::Requested) => Some(self),
            _ => None,
        }
    }
}

// CGAssociateMouseAndMouseCursorPosition affects the whole seat. Keep the
// owner alive even if the application window goes away during negotiation.
pub struct Capture {
    pub key: Key,
    window: Arc<Window>,
    status: Status,
    held: bool,
    native: Option<NativeMotion>,
}

impl Capture {
    pub fn deadline(&self) -> Option<Instant> {
        match self.status {
            Status::Waiting(end) => Some(end),
            Status::Active => None,
        }
    }

    fn restore(&mut self) -> io::Result<()> {
        if self.held {
            self.window
                .set_cursor_grab(CursorGrabMode::None)
                .map_err(io::Error::other)?;
            self.held = false;
        }
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Err(e) = self.restore() {
            eprintln!("could not release pointer: {e}");
        }
    }
}

impl Viewer {
    fn capture_outcome(&mut self, key: Key, outcome: Outcome) {
        if self.session_zh.is_some()
            && let Some(window) = self.windows.get_mut(&key)
        {
            window.capture_outcome = Some(outcome);
        }
        self.refresh_pointer();
    }

    pub fn release_pointer(&mut self, notify: bool) -> io::Result<()> {
        self.release_with(notify, Outcome::Released)
    }

    pub(super) fn release_with(&mut self, notify: bool, outcome: Outcome) -> io::Result<()> {
        let Some(mut grab) = self.grab.take() else {
            return Ok(());
        };
        grab.restore()?;
        if self.seat.owner == Some(grab.key) {
            self.seat.controls.invalidate_hit();
            if notify {
                self.seat.feedback = State::default();
                self.input.set_lock(grab.key, false)?;
            }
        }
        let key = grab.key;
        drop(grab);
        self.capture_outcome(key, outcome);
        Ok(())
    }

    pub fn lock_feedback(&mut self) -> io::Result<()> {
        let Some(grab) = &mut self.grab else {
            return Ok(());
        };
        let now = Instant::now();
        if let Some(s) = grab.status.feedback(self.seat.feedback, grab.key, now) {
            grab.status = s;
            return Ok(());
        }
        match grab.status {
            Status::Waiting(end) if now >= end => self.release_with(true, Outcome::TimedOut),
            Status::Waiting(_) => self.release_with(false, Outcome::Failed),
            Status::Active => self.release_pointer(false),
        }
    }

    /// True when the local command or a frozen absolute position was consumed.
    pub fn intercept(&mut self, key: Key, event: &WindowEvent) -> io::Result<bool> {
        let owner = self.grab.as_ref().map(|g| g.key);
        if matches!(event, WindowEvent::Focused(true)) {
            if let Some(window) = self.windows.get_mut(&key) {
                window.capture_outcome = None;
            }
            if owner.is_some_and(|k| k != key) {
                self.release_with(false, Outcome::FocusLost)?;
            }
        }
        if owner == Some(key) {
            match event {
                WindowEvent::Focused(false) => self.release_with(false, Outcome::FocusLost)?,
                WindowEvent::Destroyed => self.release_pointer(false)?,
                WindowEvent::CloseRequested
                | WindowEvent::Occluded(true)
                | WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::CursorLeft { .. } => self.release_pointer(true)?,
                WindowEvent::CursorMoved { .. } => return Ok(true),
                _ => {}
            }
        }
        let WindowEvent::KeyboardInput {
            event: press,
            is_synthetic: false,
            ..
        } = event
        else {
            return Ok(false);
        };
        if press.state != ElementState::Pressed || press.repeat || self.seat.owner != Some(key) {
            return Ok(false);
        }
        if owner == Some(key)
            && matches!(
                press.physical_key,
                PhysicalKey::Code(KeyCode::Escape | KeyCode::F8)
            )
        {
            let outcome = if press.physical_key == PhysicalKey::Code(KeyCode::Escape) {
                Outcome::Escape
            } else {
                Outcome::Released
            };
            self.release_with(true, outcome)?;
            return Ok(true);
        }
        if owner.is_some()
            || self.windows[&key].view.menus.top_grab().is_some()
            || press.physical_key != PhysicalKey::Code(KeyCode::F8)
            || !self.seat.requested(key)
        {
            return Ok(false);
        }
        let window = self.windows[&key].view.window.clone();
        if !window.has_focus() {
            return Ok(false);
        }
        if let Err(err) = window.set_cursor_grab(CursorGrabMode::Locked) {
            eprintln!("pointer capture unavailable: {err}");
            self.capture_outcome(key, Outcome::Failed);
            return Ok(true);
        }
        let grab = Capture {
            key,
            window,
            held: true,
            native: self
                .input
                .paired_motion()
                .then(NativeMotion::start)
                .flatten(),
            status: Status::Waiting(Instant::now() + Duration::from_secs(1)),
        };
        if self.input.set_lock(key, true)? {
            self.grab = Some(grab);
            self.refresh_pointer();
        } else {
            drop(grab);
            self.capture_outcome(key, Outcome::Failed);
        }
        Ok(true)
    }

    pub fn relative(&mut self, delta: (f64, f64)) -> io::Result<()> {
        let Some(grab) = &mut self.grab else {
            return Ok(());
        };
        if self.seat.owner != Some(grab.key) || !grab.window.has_focus() {
            return self.release_with(true, Outcome::FocusLost);
        }
        if grab.status != Status::Active {
            return Ok(());
        }
        let w = &self.windows[&grab.key];
        if let Some(event) = motion(
            delta,
            w.view.size,
            w.commit.logical,
            grab.window.scale_factor(),
        ) {
            if let Event::Relative { dx, dy } = event
                && let Some(unaccelerated) = grab.native.as_mut().and_then(|n| n.read(delta))
            {
                return self.input.input_pair(
                    grab.key,
                    RelativePair {
                        delta: [dx, dy],
                        unaccelerated,
                    },
                );
            }
            self.input
                .input(grab.key, Outgoing { event, masks: None })?;
        }
        Ok(())
    }
}

// NSEvent deltas are macOS points, not raw HID or backing pixels.
fn motion(delta: (f64, f64), window: Size, logical: Size, scale: f64) -> Option<Event> {
    if !logical.valid() || window.w == 0 || window.h == 0 || !scale.is_finite() || scale <= 0. {
        return None;
    }
    let fit = (window.w as f64 / logical.w as f64).min(window.h as f64 / logical.h as f64);
    let (x, y) = relative_delta(delta, fit / scale)?;
    let (dx, dy) = (fixed(x)?, fixed(y)?);
    (dx != 0 || dy != 0).then_some(Event::Relative { dx, dy })
}

fn fixed(v: f64) -> Option<i32> {
    let n = (v * 256.).round();
    (n >= i32::MIN as f64 && n <= i32::MAX as f64).then_some(n as i32)
}

#[repr(C)]
struct CGEvent {
    _opaque: [u8; 0],
}
// SAFETY: this is the opaque CGEventRef encoding in NSEvent.h. Only
// borrowed pointers are passed to CoreGraphics, never the pointee.
unsafe impl objc2::RefEncode for CGEvent {
    const ENCODING_REF: objc2::Encoding =
        objc2::Encoding::Pointer(&objc2::Encoding::Struct("__CGEvent", &[]));
}

// Read only the current local mouse event during an approved grab. Winit
// may defer a device callback, so never guess a pair across app events.
struct NativeMotion {
    window: isize,
    last: f64,
}

impl NativeMotion {
    fn start() -> Option<Self> {
        let app = objc2_app_kit::NSApplication::sharedApplication(
            objc2_foundation::MainThreadMarker::new()?,
        );
        // SAFETY: retained AppKit objects, read on the main thread.
        let (window, last) = unsafe {
            (
                app.keyWindow()?.windowNumber(),
                app.currentEvent()?.timestamp(),
            )
        };
        (window > 0 && last.is_finite()).then_some(Self { window, last })
    }

    fn matches(&mut self, window: isize, time: f64, points: (f64, f64), delta: (f64, f64)) -> bool {
        if !time.is_finite() || time <= self.last {
            return false;
        }
        self.last = time;
        self.window == window && points == delta
    }

    fn read(&mut self, delta: (f64, f64)) -> Option<[i32; 2]> {
        use objc2_app_kit::{NSApplication, NSEventType};
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGEventGetDoubleValueField(e: *const CGEvent, field: u32) -> f64;
        }
        // kCGEventUnacceleratedPointerMovement{X,Y} in CGEventTypes.h.
        const X: u32 = 170;
        const Y: u32 = 171;
        let app = NSApplication::sharedApplication(objc2_foundation::MainThreadMarker::new()?);
        let event = app.currentEvent()?;
        // SAFETY: delta getters are mouse-only. CGEvent is borrowed from
        // this retained NSEvent and never escapes this stack frame.
        unsafe {
            if !matches!(
                event.r#type(),
                NSEventType::MouseMoved
                    | NSEventType::LeftMouseDragged
                    | NSEventType::RightMouseDragged
                    | NSEventType::OtherMouseDragged
            ) || !self.matches(
                event.windowNumber(),
                event.timestamp(),
                (event.deltaX(), event.deltaY()),
                delta,
            ) {
                return None;
            }
            let cg: *const CGEvent = objc2::msg_send![&*event, CGEvent];
            if cg.is_null() {
                return None;
            }
            let pair = [
                fixed(CGEventGetDoubleValueField(cg, X))?,
                fixed(CGEventGetDoubleValueField(cg, Y))?,
            ];
            // Absent fields read as zero. A normal relative packet is better
            // than silently discarding motion on unsupported devices.
            (pair != [0, 0]).then_some(pair)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_graphics_motion_uses_the_native_event_signature() {
        objc2::class!(NSEvent)
            .verify_sel::<(), *const CGEvent>(objc2::sel!(CGEvent))
            .unwrap();
    }

    #[test]
    fn do_not_reuse_or_guess_appkit_motion() {
        let mut n = NativeMotion {
            window: 8,
            last: 10.0,
        };
        let d = (1.0, -1.0);
        assert!(!n.matches(7, 11., d, d));
        assert!(!n.matches(8, 12., d, (2., -1.)));
        assert!(!n.matches(8, 12., d, d));
        assert!(!n.matches(8, f64::NAN, d, d));
        assert!(n.matches(8, 13., d, d));
        assert!(!n.matches(8, 13., d, d));
        assert!(!n.matches(8, 11., d, d));
    }

    #[test]
    fn session_titles_distinguish_native_grab_from_confirmed_lock() {
        let mut last = Some(Outcome::Failed);
        assert_eq!(title(None, true, None, &mut last), REQUEST);
        assert_eq!(title(None, false, None, &mut last), TITLE);
        assert!(!session_title(false, false, None, &mut last).contains("F8"));
        assert!(session_title(false, true, None, &mut last).contains("F8 to retry"));
        let waiting = Status::Waiting(Instant::now() + Duration::from_secs(1));
        assert!(session_title(false, true, Some(waiting), &mut last).contains("Waiting"));
        assert_eq!(last, None);
        assert!(session_title(true, false, Some(Status::Active), &mut last).contains("已锁定"));
    }

    #[test]
    fn fresh_capture_request_replaces_release_notice() {
        for (outcome, reason) in [
            (Outcome::TimedOut, "超时"),
            (Outcome::Escape, "Esc"),
            (Outcome::FocusLost, "失焦"),
        ] {
            let mut last = Some(outcome);
            let title = session_title(true, false, None, &mut last);
            assert!(title.contains(reason) && title.contains("释放"));
            assert_eq!(session_title(false, true, None, &mut last), REQUEST);
            assert_eq!(session_title(false, false, None, &mut last), TITLE);
        }
    }

    #[test]
    fn only_the_submitted_target_can_activate_before_timeout() {
        let key = Key::new(20, 4).unwrap();
        let old = Key::new(20, 3).unwrap();
        let now = Instant::now();
        let limit = now + Duration::from_secs(1);
        let pending = Status::Waiting(limit);
        let feedback = |lock| State {
            target: Some(key),
            lock,
            ..State::default()
        };
        assert_eq!(
            pending.feedback(feedback(Lock::Requested), key, now),
            Some(pending)
        );
        assert_eq!(
            pending.feedback(feedback(Lock::Active), key, now),
            Some(Status::Active)
        );
        assert_eq!(pending.feedback(feedback(Lock::Active), old, now), None);
        assert_eq!(pending.feedback(feedback(Lock::Active), key, limit), None);
        assert_eq!(pending.feedback(State::default(), key, now), None);
        assert_eq!(
            Status::Active.feedback(feedback(Lock::Requested), key, now),
            None
        );
        assert_eq!(
            Status::Active.feedback(feedback(Lock::Free), key, now),
            None
        );
        assert_eq!(
            Status::Active.feedback(feedback(Lock::Active), old, now),
            None
        );
        assert_eq!(
            Status::Active.feedback(feedback(Lock::Active), key, limit),
            Some(Status::Active)
        );
    }

    #[test]
    fn motion_accounts_for_letterboxing_and_retina_once() {
        let surface = Size { w: 800, h: 600 };
        let scaled = Size { w: 2000, h: 1200 };
        let dx = |delta| {
            Some(Event::Relative {
                dx: delta,
                dy: -delta,
            })
        };
        assert_eq!(motion((1., -1.), surface, surface, 1.), dx(256));
        assert_eq!(motion((1., -1.), scaled, surface, 2.), dx(256));
        assert_eq!(motion((0.25, -0.25), scaled, surface, 1.), dx(32));
        assert_eq!(motion((1., -1.), surface, surface, 2.), dx(512));
        assert_eq!(motion((0., 0.), surface, surface, 1.), None);
        assert_eq!(motion((1., -1.), surface, surface, 0.), None);
        for n in [f64::NAN, f64::INFINITY, 1e18] {
            assert!(motion((n, -1.), surface, surface, 1.).is_none());
        }
    }
}
