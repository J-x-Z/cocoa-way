//! Reflect the host's decision. Never enter another Space on a guest request.
use super::{Commit, Key, Notice, Sender, View, door::Proxy};
use block2::RcBlock;
use cocoa_way_core::input::{WindowAction, WindowMode};
use objc2::rc::Retained;
use objc2_app_kit::{
    NSView, NSWindow, NSWindowDidEnterFullScreenNotification,
    NSWindowDidExitFullScreenNotification, NSWindowStyleMask,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObject};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{io, ptr::NonNull};
use winit::window::Window;

pub struct Observer {
    center: Retained<NSNotificationCenter>,
    tokens: [Retained<NSObject>; 2],
    window: Retained<NSWindow>,
    sent: WindowMode,
}

impl Observer {
    pub fn new(window: &Window, proxy: &Proxy, key: Key) -> io::Result<Self> {
        let handle = window.window_handle().map_err(io::Error::other)?;
        let RawWindowHandle::AppKit(mac) = handle.as_raw() else {
            return Err(io::Error::other("missing AppKit window"));
        };
        let proxy = proxy.clone();
        let notify = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = proxy.send_event(Notice::ModeChanged(key));
        });
        // SAFETY: on the main thread under a live winit handle. AppKit may
        // finish a Space transition after the last resize. Observe this one
        // NSWindow only, and remove both tokens before dropping the window.
        unsafe {
            let window = mac
                .ns_view
                .cast::<NSView>()
                .as_ref()
                .window()
                .ok_or_else(|| io::Error::other("detached AppKit view"))?;
            let center = NSNotificationCenter::defaultCenter();
            let tokens = [
                NSWindowDidEnterFullScreenNotification,
                NSWindowDidExitFullScreenNotification,
            ]
            .map(|name| {
                center.addObserverForName_object_queue_usingBlock(
                    Some(name),
                    Some(&window),
                    None,
                    &notify,
                )
            });
            Ok(Self {
                center,
                tokens,
                window,
                sent: WindowMode::Windowed,
            })
        }
    }

    pub fn update(
        &mut self,
        input: &Sender,
        view: &View,
        c: Commit,
        changed: bool,
    ) -> io::Result<()> {
        if self.window.isMiniaturized() {
            return Ok(());
        }
        let mode = if self
            .window
            .styleMask()
            .contains(NSWindowStyleMask::FullScreen)
        {
            WindowMode::Fullscreen
        } else if self.window.isZoomed() {
            WindowMode::Maximized
        } else {
            WindowMode::Windowed
        };
        #[cfg(feature = "game-session")]
        let size = super::viewport::configure(view, c, changed, mode, self.sent);
        #[cfg(not(feature = "game-session"))]
        let size = if changed || mode != self.sent {
            super::suggestion(view.size, view.window.scale_factor(), c.scale_120)
        } else {
            None
        };
        if let Some(size) = size {
            input.action(c.surface, WindowAction::Configure(size, mode))?;
            self.sent = mode;
        }
        Ok(())
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        for token in &self.tokens {
            // SAFETY: tokens belong to this center and remain retained during removal.
            unsafe { self.center.removeObserver(token) }
        }
    }
}
