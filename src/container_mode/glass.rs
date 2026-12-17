//! Native panel background adapted from AetherGlass (J-x-Z, Apache-2.0).
//! The field, sky and their notices live in glass/. No guest frame or compositor
//! wakeup is required: only this layer is invalidated while the panel is in use.
use super::*;
use objc2_app_kit::{
    NSAppearance, NSBezierPath, NSGradient, NSGradientDrawingOptions, NSImage, NSImageScaling,
    NSImageView, NSResponder, NSWindowOcclusionState, NSWorkspace,
};
use objc2_app_kit::{
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::NSTimer;
use std::cell::{Cell, RefCell};

const KEY: &str = "panel.quantumBackground";
const POINTS: usize = 97;
const WORDS: usize = 3 * POINTS * 2;

unsafe extern "C" {
    fn cw_glass_frame(seconds: f64, out: *mut f32, capacity: u32) -> i32;
    fn cw_play_opening(owner: *const NSWindow, reveal: bool);
    fn cw_stop_opening();
}

pub(super) fn play_opening(window: &NSWindow, reveal: bool) {
    unsafe { cw_play_opening(window, reveal) };
}

pub(super) fn stop_opening() {
    unsafe { cw_stop_opening() };
}

fn field(seconds: f64) -> Option<[f32; WORDS]> {
    let mut data = [0.0; WORDS];
    // The native adapter checks the float count before writing three strips.
    let status = unsafe { cw_glass_frame(seconds, data.as_mut_ptr(), WORDS as u32) };
    (status == 0).then_some(data)
}

fn preference() -> bool {
    unsafe {
        if let Some(defaults) = crate::macos_preferences::app_defaults() {
            let saved: Option<Retained<AnyObject>> =
                msg_send_id![&*defaults, objectForKey: &*NSString::from_str(KEY)];
            if saved.is_some() {
                return msg_send![&*defaults, boolForKey: &*NSString::from_str(KEY)];
            }
        }
        !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }
}

thread_local! {
    static ENABLED: Cell<bool> = Cell::new(preference());
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    static RIBBONS: RefCell<Option<Retained<Ribbons>>> = const { RefCell::new(None) };
    static EPOCH: Instant = Instant::now();
}

pub(super) fn enabled() -> bool {
    ENABLED.get()
}

fn background_frame() -> Option<[f32; WORDS]> {
    // The static backdrop is the reference pose, even after resizing/reopening.
    static STILL: std::sync::OnceLock<Option<[f32; WORDS]>> = std::sync::OnceLock::new();
    if enabled() {
        field(EPOCH.with(|epoch| epoch.elapsed().as_secs_f64() * 0.55))
    } else {
        *STILL.get_or_init(|| field(0.0))
    }
}

pub(super) fn set_enabled(dynamic: bool) {
    if ENABLED.replace(dynamic) == dynamic {
        return;
    }
    if let Some(defaults) = crate::macos_preferences::app_defaults() {
        unsafe {
            let _: () = msg_send![&*defaults, setBool: enabled() forKey: &*NSString::from_str(KEY)];
        }
    }
    // Invalidate only the artwork, not the scroll views or their responders.
    advance();
    sync_motion();
}

pub(super) fn pause() {
    if let Some(timer) = TIMER.take() {
        unsafe { timer.invalidate() };
    }
}

pub(super) fn sync_motion() {
    let visible = RIBBONS.with_borrow(|view| {
        view.as_ref()
            .and_then(|v| v.window())
            .is_some_and(|window| {
                window.isKeyWindow()
                    && window.isVisible()
                    && !window.isMiniaturized()
                    && window
                        .occlusionState()
                        .contains(NSWindowOcclusionState::Visible)
            })
    });
    if !enabled() || !visible {
        pause();
    } else if TIMER.with_borrow(Option::is_none) {
        unsafe {
            let timer = NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                1.0 / 18.0,
                &*ensure_handler(),
                sel!(advanceGlass:),
                None,
                true,
            );
            timer.setTolerance(0.008);
            TIMER.set(Some(timer));
        }
    }
}

pub(super) fn advance() {
    RIBBONS.with_borrow(|view| {
        if let Some(view) = view {
            unsafe { view.setNeedsDisplay(true) };
        }
    });
}

fn color(rgb: u32, alpha: f64) -> Retained<NSColor> {
    let component = |shift: u32| ((rgb >> shift) & 255) as f64 / 255.0;
    unsafe {
        NSColor::colorWithSRGBRed_green_blue_alpha(component(16), component(8), component(0), alpha)
    }
}

fn dark() -> bool {
    unsafe {
        NSAppearance::currentDrawingAppearance()
            .name()
            .to_string()
            .contains("Dark")
    }
}

fn draw_sky(bounds: NSRect) -> objc2::runtime::Bool {
    let night = dark();
    let NSSize { width, height } = bounds.size;
    unsafe {
        let solid = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
        color(
            if night { 0x050d1d } else { 0xeaf2fa },
            if solid {
                1.0
            } else if night {
                0.24
            } else {
                0.28
            },
        )
        .setFill();
        NSBezierPath::fillRect(bounds);
        for (x, y, radius, rgb, strength) in [
            (0.02, 0.92, 0.62, 0x42c8ff, 0.18),
            (0.25, 0.00, 0.59, 0x8273ee, 0.14),
            (0.96, 0.16, 0.66, 0x09cbb6, 0.16),
            (0.86, 1.0, 0.64, 0x6c93fc, 0.11),
        ] {
            let center = NSPoint {
                x: x * width,
                y: y * height,
            };
            let alpha = if night { strength } else { strength * 0.86 };
            if let Some(gradient) = NSGradient::initWithStartingColor_endingColor(
                NSGradient::alloc(),
                &color(rgb, alpha),
                &color(rgb, 0.0),
            ) {
                gradient.drawFromCenter_radius_toCenter_radius_options(
                    center,
                    0.0,
                    center,
                    radius * width,
                    NSGradientDrawingOptions::empty(),
                );
            }
        }
    }
    objc2::runtime::Bool::YES
}

declare_class!(
    struct Ribbons;

    unsafe impl ClassType for Ribbons {
        #[inherits(NSResponder, NSObject)]
        type Super = NSView;
        type Mutability = MainThreadOnly;
        const NAME: &'static str = "CWQuantumRibbons";
    }

    impl DeclaredClass for Ribbons { type Ivars = (); }

    unsafe impl Ribbons {
        #[method(drawRect:)]
        fn draw(&self, _dirty: NSRect) {
            let Some(points) = background_frame() else {return};
            let size = self.bounds().size;
            let night = dark();
            for (strip, rgb) in points.chunks_exact(POINTS * 2).zip([0x44dfff, 0x829bff, 0x47dec3]) {
                for (offset, weight, alpha) in [
                    (0.0, 17.0, 0.03), (0.0, 6.0, 0.06), (0.0, 1.0, 0.43),
                    (0.05, 0.65, 0.20), (0.14, 0.55, 0.14), (0.30, 0.5, 0.09),
                ] {
                    unsafe {
                        let path = NSBezierPath::bezierPath();
                        let mut line: [NSPoint; POINTS] = std::array::from_fn(|i| {
                            NSPoint {
                                x: i as f64 * size.width / (POINTS - 1) as f64,
                                y: size.height * (1.0 - strip[2*i] as f64 - offset * strip[2*i+1] as f64),
                            }
                        });
                        path.appendBezierPathWithPoints_count(line.as_mut_ptr(), POINTS as isize);
                        color(if night {rgb} else {0x307dca}, if night {alpha} else {alpha*0.68}).setStroke();
                        path.setLineWidth(weight);
                        path.stroke();
                    }
                }
            }
        }
    }
);

pub(super) fn backdrop(frame: NSRect, mtm: MainThreadMarker) -> Retained<NSView> {
    unsafe {
        let stretch = NSAutoresizingMaskOptions::NSViewWidthSizable
            | NSAutoresizingMaskOptions::NSViewHeightSizable;
        let root = native_layout::view(mtm);
        root.setFrame(frame);
        root.setAutoresizingMask(stretch);
        // Mix the desktop through the system blur, not through the controls.
        // A low material weight lets sharp details behind the window compete
        // with labels. Keep the tint subtle instead.
        let material = NSVisualEffectView::initWithFrame(mtm.alloc::<NSVisualEffectView>(), frame);
        material.setAutoresizingMask(stretch);
        material.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        material.setMaterial(NSVisualEffectMaterial::Sidebar);
        material.setState(NSVisualEffectState::Active);
        if !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency() {
            material.setAlphaValue(0.86);
        }
        root.addSubview(&material);
        let image = NSImage::imageWithSize_flipped_drawingHandler(
            NSSize {
                width: 1180.0,
                height: 760.0,
            },
            false,
            &block2::RcBlock::new(draw_sky),
        );
        let sky = NSImageView::imageViewWithImage(&image, mtm);
        sky.setImageScaling(NSImageScaling::NSImageScaleAxesIndependently);
        sky.setFrame(frame);
        sky.setAutoresizingMask(stretch);
        root.addSubview(&sky);
        let this = mtm.alloc::<Ribbons>().set_ivars(());
        let layer: Retained<Ribbons> = msg_send_id![super(this), initWithFrame: frame];
        layer.setWantsLayer(true);
        layer.setAutoresizingMask(stretch);
        root.addSubview(&layer);
        RIBBONS.set(Some(layer));
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" {
        fn cw_opening_frame(
            seconds: f64,
            pixels: *mut u8,
            edge: u32,
            capacity: u32,
            fades: *mut f64,
        ) -> i32;
    }

    #[test]
    fn opening_checks_capacity_draws_then_finishes() {
        let mut pixels = vec![0u8; 256 * 256 * 4];
        let mut fades = [0.0; 3];
        let capacity = pixels.len() as u32;
        let render = |time, bytes, pixels: &mut [u8], fades: &mut [f64; 3]| unsafe {
            cw_opening_frame(time, pixels.as_mut_ptr(), 256, bytes, fades.as_mut_ptr())
        };
        assert_eq!(render(0.8, capacity - 1, &mut pixels, &mut fades), -1);
        assert!(pixels.iter().all(|&v| v == 0));
        assert_eq!(render(0.8, capacity, &mut pixels, &mut fades), 1);
        assert!(pixels.iter().any(|&v| v != 0));
        assert_eq!(fades, [1.0, 1.0, 0.0]);
        assert_eq!(render(1.9, capacity, &mut pixels, &mut fades), 1);
        assert!(fades[2] > 0.0);
        assert_eq!(render(2.1, capacity, &mut pixels, &mut fades), 0);
    }

    #[test]
    fn matches_aetherglass_six_wire_web_reference() {
        // AetherGlass scalar.wasm, mode 0, six wires, no pointer or drive.
        let indices = [0, 1, 96, 194, 289, 497, 581];
        for (time, expected) in [
            (
                0.0,
                [
                    0.41570187,
                    -0.004972035,
                    0.53503263,
                    0.46439153,
                    -0.12695836,
                    -0.09808208,
                    0.12711693,
                ],
            ),
            (
                2.4,
                [
                    0.44960517,
                    0.05241468,
                    0.52415603,
                    0.46623361,
                    -0.14870594,
                    -0.06847124,
                    0.10592177,
                ],
            ),
        ] {
            let data = field(time).unwrap();
            assert!(data.iter().all(|value| value.is_finite()));
            for (i, value) in indices.into_iter().zip(expected) {
                assert!((data[i] - value).abs() < 1e-5);
            }
        }
        let mut short = [42.0; 4];
        assert_ne!(unsafe { cw_glass_frame(0.0, short.as_mut_ptr(), 4) }, 0);
        assert_eq!(short, [42.0; 4]);
    }
}
