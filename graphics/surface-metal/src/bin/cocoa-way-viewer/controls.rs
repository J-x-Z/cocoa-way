//! Window-local CWT1 input. Focus and target lifetime belong to the viewer.

use crate::{clipboard::Format, keymap::map_key};
use cocoa_way_core::{Size, input::Event};
use std::collections::BTreeSet;
use winit::{
    dpi::PhysicalPosition,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::PhysicalKey,
};

#[derive(Debug, Copy, Clone)]
pub struct Outgoing {
    pub event: Event,
    pub masks: Option<[u32; 4]>,
}

#[derive(Default)]
pub struct Controls {
    focused: bool,
    keys: BTreeSet<u16>,
    buttons: BTreeSet<u16>,
    toggled: u32,
    // A button or wheel event has no position. Require a hit in the current geometry.
    inside: Option<(Size, Size, Size)>,
    position: (i32, i32),
}

// Expanded evdev/pc105 US fixture, indexed by evdev code (not XKB code + 8).
const CAPS: u32 = 1 << 1;
const NUM: u32 = 1 << 4;
const LOCKS: u32 = CAPS | NUM;

fn modifier(code: u16) -> u32 {
    match code {
        42 | 54 => 1,
        58 => CAPS,
        29 | 97 => 1 << 2,
        56 | 100 => 1 << 3,
        69 => NUM,
        125 | 126 => 1 << 6,
        _ => 0,
    }
}

impl Controls {
    pub fn clipboard_format(&self) -> Option<Format> {
        // Never intercept Ctrl+Shift in terminals. Option explicitly selects PNG.
        if !self.focused {
            return None;
        }
        const TEXT: u32 = 1 | (1 << 6);
        const PNG: u32 = TEXT | (1 << 3);
        match self.depressed() & !LOCKS {
            TEXT => Some(Format::Text),
            PNG => Some(Format::Png),
            _ => None,
        }
    }
    pub fn has_hit(&self) -> bool {
        self.inside.is_some()
    }
    pub fn hit_position(&self) -> Option<(i32, i32)> {
        self.inside.map(|_| self.position)
    }
    pub fn dragging(&self) -> bool {
        !self.buttons.is_empty()
    }
    pub fn invalidate_hit(&mut self) {
        self.inside = None;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn focus(&mut self, active: bool) -> Option<Outgoing> {
        if active == self.focused {
            return None;
        }
        if !active {
            // The guest seat releases all held edges on leave. Keep completed
            // lock toggles for this target, but never transfer held keys.
            self.toggled ^= self.depressed() & LOCKS;
            self.keys.clear();
            self.buttons.clear();
            self.inside = None;
        }
        self.focused = active;
        Some(Outgoing {
            event: Event::Focus(active),
            masks: active.then(|| self.masks()),
        })
    }

    fn depressed(&self) -> u32 {
        self.keys
            .iter()
            .fold(0, |bits, &code| bits | modifier(code))
    }

    fn masks(&self) -> [u32; 4] {
        let depressed = self.depressed();
        // XKB LockMods locks on the first press but unlocks on the second
        // release. A held lock key contributes to both masks on either press.
        [depressed, 0, self.toggled | (depressed & LOCKS), 0]
    }

    fn key(&mut self, key: PhysicalKey, state: ElementState, repeat: bool) -> Option<Outgoing> {
        let code = u16::try_from(map_key(key)?).ok()?;
        let down = state == ElementState::Pressed;
        if down {
            if repeat || !self.keys.insert(code) {
                return None;
            }
        } else {
            if !self.keys.remove(&code) {
                return None;
            }
            self.toggled ^= modifier(code) & LOCKS;
        }
        Some(Outgoing {
            event: Event::Key {
                code,
                down,
                repeat: false,
            },
            masks: Some(self.masks()),
        })
    }

    /// AppKit can report flags on an ordinary key or mouse event without
    /// sending flagsChanged (e.g. remote input). Winit delivers
    /// those flags first. Restore only missing edges, not held key repeats.
    pub fn reconcile_modifiers(
        &mut self,
        modifiers: winit::event::Modifiers,
        mut emit: impl FnMut(Outgoing) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        use winit::keyboard::{KeyCode::*, ModifiersKeyState};
        if !self.focused {
            return Ok(());
        }
        let flags = modifiers.state();
        let pairs = [
            (
                flags.shift_key(),
                ShiftLeft,
                ShiftRight,
                modifiers.rshift_state(),
            ),
            (
                flags.control_key(),
                ControlLeft,
                ControlRight,
                modifiers.rcontrol_state(),
            ),
            (flags.alt_key(), AltLeft, AltRight, modifiers.ralt_state()),
            (
                flags.super_key(),
                SuperLeft,
                SuperRight,
                modifiers.rsuper_state(),
            ),
        ];
        // A single snapshot can replace one chord with another. Never
        // transiently hold both, and preserve physical sides when known.
        for (active, left, right, _) in pairs {
            if !active {
                for key in [left, right] {
                    if let Some(edge) = self.key(key.into(), ElementState::Released, false) {
                        emit(edge)?;
                    }
                }
            }
        }
        for (active, left, right, side) in pairs {
            if active
                && ![left, right].into_iter().any(|k| {
                    map_key(k.into()).is_some_and(|code| self.keys.contains(&(code as u16)))
                })
            {
                let key = if side == ModifiersKeyState::Pressed {
                    right
                } else {
                    left
                };
                if let Some(edge) = self.key(key.into(), ElementState::Pressed, false) {
                    emit(edge)?;
                }
            }
        }
        Ok(())
    }

    pub fn translate(
        &mut self,
        event: &WindowEvent,
        logical: Size,
        pixels: Size,
        window: Size,
        backing_scale: f64,
    ) -> Option<Outgoing> {
        if !self.focused {
            return None;
        }
        let geometry = (logical, pixels, window);
        if self.inside != Some(geometry) {
            self.inside = None;
        }
        let event = match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                return self.key(
                    event.physical_key,
                    event.state,
                    event.repeat || *is_synthetic,
                );
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.inside = None;
                let (x, y, hit) = position_in_surface(*position, logical, pixels, window)?;
                if hit {
                    self.inside = Some(geometry);
                    self.position = (x, y);
                } else if self.buttons.is_empty() {
                    return None;
                }
                // During an implicit grab, send the real outside position so
                // releasing over a bar can cancel a click inside the guest.
                Event::Absolute { x, y }
            }
            WindowEvent::CursorLeft { .. }
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. } => {
                self.inside = None;
                return None;
            }
            WindowEvent::MouseInput { button, state, .. } => {
                // Same evdev mapping as src/input_policy.rs, not NSEvent numbers.
                let code = match button {
                    MouseButton::Left => 0x110,
                    MouseButton::Right => 0x111,
                    MouseButton::Middle => 0x112,
                    MouseButton::Back => 0x116,
                    MouseButton::Forward => 0x115,
                    MouseButton::Other(_) => return None,
                };
                let down = *state == ElementState::Pressed;
                let accepted = if down {
                    self.inside.is_some() && self.buttons.insert(code)
                } else {
                    self.buttons.remove(&code)
                };
                if !accepted {
                    return None;
                }
                Event::Button { code, down }
            }
            WindowEvent::MouseWheel { delta, .. } if self.inside.is_some() => {
                scroll(*delta, backing_scale)?
            }
            _ => return None,
        };
        Some(Outgoing { event, masks: None })
    }
}

pub fn position_in_surface(
    position: PhysicalPosition<f64>,
    logical: Size,
    pixels: Size,
    window: Size,
) -> Option<(i32, i32, bool)> {
    if !logical.valid()
        || !pixels.valid()
        || window.w == 0
        || window.h == 0
        || !position.x.is_finite()
        || !position.y.is_finite()
    {
        return None;
    }
    let fit =
        cocoa_way_surface_metal::fitted_viewport(logical, window.w as usize, window.h as usize);
    let (width, height) = (fit.width, fit.height);
    let x = position.x - fit.originX;
    let y = position.y - fit.originY;
    let hit = (0.0..width).contains(&x) && (0.0..height).contains(&y);
    let x = (x * f64::from(logical.w) / width).floor() as i32;
    let y = (y * f64::from(logical.h) / height).floor() as i32;
    // The Wayland seat converts absolute integers to signed 24.8.
    x.checked_mul(256)?;
    y.checked_mul(256)?;
    Some((x, y, hit))
}

fn scroll(delta: MouseScrollDelta, backing_scale: f64) -> Option<Event> {
    // Match PointerAxisTracker in src/state.rs. CWT1 carries distances only,
    // not Wayland axis source, v120 or finger-stop metadata.
    let (x, y) = match delta {
        MouseScrollDelta::LineDelta(x, y) => (-f64::from(x) * 10.0, -f64::from(y) * 10.0),
        MouseScrollDelta::PixelDelta(p) => {
            if !backing_scale.is_finite() || backing_scale <= 0.0 {
                return None;
            }
            let units = 10.0 / 40.0;
            (-p.x / backing_scale * units, -p.y / backing_scale * units)
        }
    };
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let dx = (x * 256.0).round() as i32;
    let dy = (y * 256.0).round() as i32;
    (dx != 0 || dy != 0).then_some(Event::Scroll { dx, dy })
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::{
        event::{
            DeviceId,
            ElementState::{Pressed, Released},
            TouchPhase,
        },
        keyboard::KeyCode,
    };

    const LOGICAL: Size = Size { w: 8, h: 5 };
    const PIXELS: Size = Size { w: 16, h: 9 };
    const WINDOW: Size = Size { w: 32, h: 25 };

    fn send(c: &mut Controls, event: WindowEvent) -> Option<Event> {
        let out = c.translate(&event, LOGICAL, PIXELS, WINDOW, 2.0)?;
        assert_eq!(out.masks, None);
        Some(out.event)
    }

    fn motion(x: f64, y: f64) -> WindowEvent {
        WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: (x, y).into(),
        }
    }

    fn button(button: MouseButton, state: ElementState) -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button,
        }
    }

    #[test]
    fn uses_presented_logical_fit_even_when_texture_aspect_differs() {
        let mut c = Controls::default();
        c.focus(true).unwrap();
        // The 16x9 texture is drawn as 8x5: 32x20 at y=2, not 32x18 at y=3.
        assert_eq!(send(&mut c, motion(1.0, 1.99)), None);
        assert_eq!(
            send(&mut c, motion(0.0, 2.0)),
            Some(Event::Absolute { x: 0, y: 0 })
        );
        assert_eq!(
            send(&mut c, motion(16.0, 12.0)),
            Some(Event::Absolute { x: 4, y: 2 })
        );
        assert_eq!(
            send(&mut c, motion(31.99, 21.99)),
            Some(Event::Absolute { x: 7, y: 4 })
        );
        assert_eq!(send(&mut c, motion(32.0, 12.0)), None);
        assert_eq!(send(&mut c, motion(1.0, 22.0)), None);
    }

    #[test]
    fn rounded_pillarbox_thin_textures_and_invalid_geometry() {
        let fit =
            |x, y, logical, window| position_in_surface((x, y).into(), logical, PIXELS, window);
        // 3x4 in 11x10 rounds 7.5 up to 8, leaving 1 and 2 pixels.
        let (p, w) = (Size { w: 3, h: 4 }, Size { w: 11, h: 10 });
        assert_eq!(fit(1.0, 0.0, p, w), Some((0, 0, true)));
        assert_eq!(fit(8.9, 9.9, p, w), Some((2, 3, true)));
        assert_eq!(fit(9.0, 0.0, p, w), Some((3, 0, false)));
        let thin = Size { w: 1, h: 4096 };
        assert_eq!(
            fit(2.5, 0.5, thin, Size { w: 5, h: 1 }),
            Some((0, 2048, true))
        );
        let zero = Size { w: 0, h: 1 };
        assert_eq!(fit(1.0, 0.0, zero, w), None);
        assert_eq!(fit(1.0, 0.0, p, zero), None);
        assert_eq!(position_in_surface((1.0, 0.0).into(), p, zero, w), None);
        assert_eq!(fit(f64::NAN, 0.0, p, w), None);
        assert_eq!(fit(1.0, f64::INFINITY, p, w), None);
    }

    #[test]
    fn focus_is_explicit_and_held_edges_do_not_transfer() {
        let mut c = Controls::default();
        assert!(c.focus(false).is_none());
        assert_eq!(send(&mut c, WindowEvent::Focused(true)), None);
        assert_eq!(send(&mut c, motion(4.0, 5.0)), None);
        let enter = c.focus(true).unwrap();
        assert_eq!(enter.event, Event::Focus(true));
        assert_eq!(enter.masks, Some([0; 4]));
        assert!(c.focus(true).is_none());
        let ctrl = PhysicalKey::Code(KeyCode::ControlRight);
        assert!(c.key(ctrl, Released, false).is_none());
        assert!(c.key(ctrl, Pressed, true).is_none());
        let press = c.key(ctrl, Pressed, false).unwrap();
        assert_eq!(
            press.event,
            Event::Key {
                code: 97,
                down: true,
                repeat: false
            }
        );
        assert_eq!(press.masks, Some([4, 0, 0, 0]));
        assert!(c.key(ctrl, Pressed, false).is_none());
        assert!(c.key(ctrl, Pressed, true).is_none());
        let leave = c.focus(false).unwrap();
        assert_eq!(leave.event, Event::Focus(false));
        assert_eq!(leave.masks, None);
        assert_eq!(c.focus(true).unwrap().masks, Some([0; 4]));
        assert!(c.key(ctrl, Released, false).is_none());
    }

    #[test]
    fn text_chord_does_not_capture_linux_terminal_copy_or_survive_blur() {
        let mut c = Controls::default();
        c.focus(true).unwrap();
        for (key, state, allowed) in [
            (KeyCode::ShiftLeft, Pressed, false),
            (KeyCode::ControlLeft, Pressed, false),
            (KeyCode::ControlLeft, Released, false),
            (KeyCode::SuperRight, Pressed, true),
            (KeyCode::AltRight, Pressed, false),
            (KeyCode::AltRight, Released, true),
        ] {
            c.key(PhysicalKey::Code(key), state, false).unwrap();
            assert_eq!(c.clipboard_format() == Some(Format::Text), allowed);
            assert_eq!(
                c.clipboard_format() == Some(Format::Png),
                key == KeyCode::AltRight && state == Pressed
            );
        }
        c.focus(false).unwrap();
        c.focus(true).unwrap();
        assert!(c.clipboard_format().is_none());
    }

    #[test]
    fn flags_only_chords_arrive_before_keys_and_release_on_replacement() {
        use winit::keyboard::ModifiersState as M;
        let mut c = Controls::default();
        let sync = |c: &mut Controls, flags: M| {
            let mut sent = Vec::new();
            c.reconcile_modifiers(flags.into(), |out| {
                let Event::Key {
                    code,
                    down,
                    repeat: false,
                } = out.event
                else {
                    panic!()
                };
                sent.push((code, down, out.masks.unwrap()[0]));
                Ok(())
            })
            .unwrap();
            sent
        };
        assert!(sync(&mut c, M::SHIFT).is_empty());
        c.focus(true).unwrap();
        assert_eq!(sync(&mut c, M::SHIFT), [(42, true, 1)]);
        assert_eq!(
            c.key(KeyCode::KeyA.into(), Pressed, false).unwrap().masks,
            Some([1, 0, 0, 0])
        );
        assert!(sync(&mut c, M::SHIFT).is_empty());
        assert_eq!(sync(&mut c, M::CONTROL), [(42, false, 0), (29, true, 4)]);
        assert_eq!(sync(&mut c, M::empty()), [(29, false, 0)]);
        assert!(
            c.key(KeyCode::ControlLeft.into(), Released, false)
                .is_none()
        );
        // A real right-side edge must not also synthesize a left Ctrl/Alt.
        c.key(KeyCode::AltRight.into(), Pressed, false).unwrap();
        assert!(sync(&mut c, M::ALT).is_empty());
        assert_eq!(
            sync(&mut c, M::SHIFT | M::SUPER),
            [(100, false, 0), (42, true, 1), (125, true, 65)]
        );
        assert!(matches!(c.clipboard_format(), Some(Format::Text)));
        c.focus(false);
        assert!(sync(&mut c, M::empty()).is_empty());
        assert_eq!(c.focus(true).unwrap().masks, Some([0; 4]));
    }

    #[test]
    fn post_key_masks_match_us_fixture_including_lock_release() {
        use KeyCode::*;
        let mut c = Controls::default();
        c.focus(true).unwrap();
        for (key, state, depressed, locked) in [
            (ShiftLeft, Pressed, 1, 0),
            (ShiftRight, Pressed, 1, 0),
            (ShiftLeft, Released, 1, 0),
            (AltRight, Pressed, 9, 0),
            (SuperLeft, Pressed, 73, 0),
            (KeyA, Pressed, 73, 0),
            (CapsLock, Pressed, 75, 2),
            (CapsLock, Released, 73, 2),
            (NumLock, Pressed, 89, 18),
            (NumLock, Released, 73, 18),
            (CapsLock, Pressed, 75, 18),
            (CapsLock, Released, 73, 16),
            (ScrollLock, Pressed, 73, 16),
        ] {
            let out = c.key(PhysicalKey::Code(key), state, false).unwrap();
            assert_eq!(
                out.masks,
                Some([depressed, 0, locked, 0]),
                "{key:?} {state:?}"
            );
        }
        c.focus(false).unwrap();
        assert_eq!(c.focus(true).unwrap().masks, Some([0, 0, 16, 0]));
        c.reset();
        assert_eq!(send(&mut c, motion(10.0, 10.0)), None);
        assert_eq!(c.focus(true).unwrap().masks, Some([0; 4]));
    }

    #[test]
    fn bars_reject_new_presses_but_not_drag_releases() {
        use MouseButton::*;
        let mut c = Controls::default();
        c.focus(true).unwrap();
        assert_eq!(send(&mut c, button(Left, Pressed)), None);
        assert_eq!(send(&mut c, motion(5.0, 1.0)), None);
        assert_eq!(send(&mut c, button(Left, Pressed)), None);
        send(&mut c, motion(4.0, 7.0)).unwrap();
        assert_eq!(send(&mut c, button(Left, Released)), None);
        assert_eq!(send(&mut c, button(Other(3), Pressed)), None);
        let left = |down| Some(Event::Button { code: 0x110, down });
        assert_eq!(send(&mut c, button(Left, Pressed)), left(true));
        assert_eq!(send(&mut c, button(Left, Pressed)), None);
        assert_eq!(
            send(&mut c, motion(4.0, 1.99)),
            Some(Event::Absolute { x: 1, y: -1 })
        );
        assert_eq!(send(&mut c, button(Right, Pressed)), None);
        assert_eq!(send(&mut c, button(Left, Released)), left(false));
        assert_eq!(send(&mut c, button(Left, Released)), None);

        send(&mut c, motion(4.0, 7.0)).unwrap();
        assert_eq!(send(&mut c, button(Left, Pressed)), left(true));
        let leave = WindowEvent::CursorLeft {
            device_id: DeviceId::dummy(),
        };
        assert_eq!(send(&mut c, leave), None);
        assert_eq!(send(&mut c, button(Left, Released)), left(false));
        assert_eq!(send(&mut c, button(Left, Pressed)), None);
    }

    #[test]
    fn scroll_is_signed_fixed_point_and_requires_a_current_hit() {
        use MouseScrollDelta::{LineDelta, PixelDelta};
        let mut c = Controls::default();
        c.focus(true).unwrap();
        let wheel = WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: PixelDelta((12.0, -8.0).into()),
            phase: TouchPhase::Moved,
        };
        assert_eq!(send(&mut c, wheel.clone()), None);
        send(&mut c, motion(4.0, 7.0)).unwrap();
        assert_eq!(
            send(&mut c, wheel.clone()),
            Some(Event::Scroll { dx: -384, dy: 256 })
        );
        assert_eq!(send(&mut c, motion(f64::NAN, 7.0)), None);
        assert_eq!(send(&mut c, wheel), None);
        assert_eq!(
            scroll(LineDelta(1.0, -2.0), 2.0),
            Some(Event::Scroll {
                dx: -2560,
                dy: 5120
            })
        );
        let tiny = PixelDelta((0.125, -0.25).into());
        assert_eq!(scroll(tiny, 2.0), Some(Event::Scroll { dx: -4, dy: 8 }));
        assert_eq!(scroll(tiny, 0.0), None);
        assert_eq!(scroll(tiny, f64::NAN), None);
        assert_eq!(scroll(LineDelta(f32::INFINITY, 1.0), 1.0), None);
        assert_eq!(scroll(PixelDelta((0.0, 0.0).into()), 1.0), None);
    }
}
