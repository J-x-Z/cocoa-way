//! Short-lived, opt-in AppKit display probe. Never activate this helper or
//! intercept the user's keyboard/mouse. Not the production host event loop.
use cocoa_way_core::Damage;
use cocoa_way_surface_metal::{MetalReceiver, Presentation, Raster};
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEventMask, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString,
};
use objc2_metal::{MTLCommandBufferStatus, MTLPixelFormat};
use objc2_quartz_core::{CACurrentMediaTime, CAMetalLayer};
use std::io::ErrorKind;

struct Sample {
    key_time: Option<f64>,
    begin: f64,
    requested: f64,
    acquired: f64,
    receipt: Presentation,
}

pub struct Preview {
    app: Retained<NSApplication>,
    window: Retained<NSWindow>,
    layer: Retained<CAMetalLayer>,
    gpu: MetalReceiver,
    receipts: Vec<Sample>,
    skipped: usize,
    staged: usize,
    visible: usize,
}

impl Preview {
    pub fn requested(terminal: bool) -> Option<Self> {
        if std::env::args().nth(1).as_deref() != Some("--preview") {
            return None;
        }
        let slots = match std::env::args().nth(2).as_deref() {
            Some("2") => 2,
            Some("3") | None => 3,
            _ => panic!("expected 2 or 3 drawables"),
        };
        autoreleasepool(|_| {
            let mut gpu = MetalReceiver::new().unwrap();
            gpu.prepare_present().unwrap();
            let main = MainThreadMarker::new().expect("preview requires the main thread");
            let app = NSApplication::sharedApplication(main);
            assert!(app.setActivationPolicy(NSApplicationActivationPolicy::Accessory));
            let size = if terminal {
                NSSize::new(416.0, 256.0)
            } else {
                NSSize::new(250.0, 250.0)
            };
            let frame = NSRect::new(NSPoint::new(60.0, 60.0), size);
            // SAFETY: only the process main thread hosts these AppKit objects.
            // The retained window has no close button or external delegate.
            let (window, layer) = unsafe {
                app.finishLaunching();
                let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                    main.alloc::<NSWindow>(),
                    frame,
                    NSWindowStyleMask::Titled,
                    NSBackingStoreType::NSBackingStoreBuffered,
                    false,
                );
                window.setReleasedWhenClosed(false);
                window.setTitle(&NSString::from_str("Cocoa-Way / Surface Preview"));
                window.setIgnoresMouseEvents(true);
                window.setExcludedFromWindowsMenu(true);
                let layer = CAMetalLayer::new();
                layer.setDevice(Some(gpu.device()));
                layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
                layer.setPresentsWithTransaction(false);
                layer.setFramebufferOnly(true);
                layer.setDisplaySyncEnabled(true);
                layer.setAllowsNextDrawableTimeout(true);
                layer.setMaximumDrawableCount(slots);
                assert_eq!(layer.maximumDrawableCount(), slots);
                println!("CW_PREVIEW_SLOTS {slots}");
                let view = window.contentView().unwrap();
                view.setLayer(Some(&layer));
                view.setWantsLayer(true);
                // Show the short-lived test panel without making it key.
                window.orderFrontRegardless();
                (window, layer)
            };
            let preview = Self {
                app,
                window,
                layer,
                gpu,
                receipts: Vec::new(),
                skipped: 0,
                staged: 0,
                visible: 0,
            };
            preview.pump(0.0);
            Some(preview)
        })
    }

    fn pump(&self, seconds: f64) {
        // SAFETY: default-mode main-thread AppKit event dispatch. Only the
        // bounded drain after the final frame uses a future deadline.
        unsafe {
            let until = NSDate::dateWithTimeIntervalSinceNow(seconds);
            for _ in 0..32 {
                let Some(e) = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(
                    NSEventMask::Any,
                    Some(&until),
                    NSDefaultRunLoopMode,
                    true,
                ) else {
                    break;
                };
                self.app.sendEvent(&e);
            }
            self.app.updateWindows();
        }
    }

    pub fn draw(&mut self, frame: u64, image: Raster<'_>, damage: &Damage, key_time: Option<f64>) {
        autoreleasepool(|_| {
            let resizing = frame == 65 && key_time.is_none();
            if resizing {
                self.window.setContentSize(NSSize::new(400.0, 240.0));
            }
            self.pump(0.0);
            self.visible += usize::from(
                self.window
                    .occlusionState()
                    .contains(objc2_app_kit::NSWindowOcclusionState::Visible),
            );
            let view = self.window.contentView().unwrap();
            // SAFETY: the view is hosted by this window on the main thread.
            let size = unsafe { view.convertRectToBacking(view.bounds()).size };
            if frame == 1 || resizing {
                let scale = self.window.backingScaleFactor();
                self.layer.setContentsScale(scale);
                // SAFETY: the two requested sizes are bounded and nonzero.
                unsafe {
                    self.layer.setDrawableSize(size);
                }
                println!(
                    "CW_PREVIEW_SIZE {frame} {} {} {scale}",
                    size.width, size.height
                );
            }
            let begin = CACurrentMediaTime();
            match self.gpu.submit_raster(image, damage) {
                Ok(upload) => self.staged += upload.uploaded_bytes,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    self.skipped += 1;
                    return;
                }
                Err(e) => panic!("Metal update: {e}"),
            }
            if !self.gpu.can_present() {
                self.skipped += 1;
                return;
            }
            let requested = CACurrentMediaTime();
            // SAFETY: the drawable is freshly acquired on the correct device
            // and released here. Receipts do not extend drawable lifetimes.
            let Some(drawable) = (unsafe { self.layer.nextDrawable() }) else {
                self.skipped += 1;
                return;
            };
            let acquired = CACurrentMediaTime();
            let receipt = self.gpu.present_latest(&drawable).unwrap();
            assert_eq!(receipt.serial, image.serial);
            self.receipts.push(Sample {
                key_time,
                begin,
                requested,
                acquired,
                receipt,
            });
        });
    }

    pub fn report(&self) {
        autoreleasepool(|_| {
            if self.receipts.iter().any(|s| s.receipt.is_pending()) {
                self.pump(0.25);
            }
            let mut command_pending = 0;
            let mut drawable_pending = 0;
            let mut command_failed = 0;
            let mut zero_time = 0;
            let mut invalid_time = 0;
            let mut inconsistent = 0;
            for sample in &self.receipts {
                let r = &sample.receipt;
                if let Some(start) = sample.key_time {
                    // Both endpoints of this offset and presentedTime use
                    // the host media clock. Never mix in a guest timestamp.
                    let ns = ((sample.begin - start) * 1.0e9).round();
                    assert!(ns.is_finite() && ns > 0.0 && ns < u64::MAX as f64);
                    println!("CW_PREVIEW_KEY {} {}", r.serial, ns as u64);
                }
                // Classify once per receipt. Only a completed command can be
                // waiting on the drawable or contribute a timing sample.
                let status = r.command_status();
                if status == Some(MTLCommandBufferStatus::Error) {
                    command_failed += 1;
                } else if status != Some(MTLCommandBufferStatus::Completed) {
                    command_pending += 1;
                } else if r.is_pending() {
                    drawable_pending += 1;
                } else if let Some(seconds) = r.presented_time() {
                    let ns = ((seconds - sample.begin) * 1.0e9).round();
                    if ns.is_finite()
                        && ns > 0.0
                        && ns < u64::MAX as f64
                        && sample.begin <= sample.requested
                        && sample.requested <= sample.acquired
                        && sample.acquired <= seconds
                    {
                        println!("CW_PRESENT_NS {} {}", r.serial, ns as u64);
                        // Same host clock as presentedTime. The tail includes
                        // encoding and compositor scheduling, not just GPU time.
                        println!(
                            "CW_PREVIEW_STAGES {} {} {} {}",
                            r.serial,
                            ((sample.requested - sample.begin) * 1.0e9).round() as u64,
                            ((sample.acquired - sample.requested) * 1.0e9).round() as u64,
                            ((seconds - sample.acquired) * 1.0e9).round() as u64,
                        );
                    } else {
                        inconsistent += 1;
                    }
                } else if r.drawable_returned_zero() {
                    zero_time += 1;
                } else {
                    invalid_time += 1;
                }
            }
            let pending = command_pending + drawable_pending;
            let missing = command_failed + zero_time + invalid_time;
            println!(
                "CW_PREVIEW_RECEIPTS {command_pending} {drawable_pending} {command_failed} {zero_time} {invalid_time}"
            );
            println!(
                "CW_PREVIEW {} {pending} {missing} {} {} {} {inconsistent}",
                self.receipts.len(),
                self.skipped,
                self.staged,
                self.visible
            );
            self.window.orderOut(None);
        });
    }
}
