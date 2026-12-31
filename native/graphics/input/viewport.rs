//! Only for the private long-session viewer. The AppKit policy owns each
//! window's preference and transition state; never cache the active window.
use super::{Commit, Size, View, suggestion};
use cocoa_way_core::input::WindowMode;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::{c_int, c_void};

unsafe extern "C" {
    fn cw_pad_open(fd: c_int) -> *mut c_void;
    fn cw_pad_close(token: *mut c_void);
    fn cw_viewport_open() -> *mut c_void;
    fn cw_viewport_close(token: *mut c_void);
    fn cw_viewport_fixed(ns_view: *mut c_void) -> c_int;
}

pub(super) struct Session {
    pad: *mut c_void,
    viewport: *mut c_void,
}

impl Session {
    pub(super) fn open() -> Self {
        // SAFETY: first resumed on the AppKit thread. The validated session
        // transfers fd 7 exactly once, including when the pad returns null.
        unsafe {
            Self {
                pad: cw_pad_open(7),
                viewport: cw_viewport_open(),
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: unique tokens, released on the same thread after run_app.
        unsafe {
            if !self.viewport.is_null() {
                cw_viewport_close(self.viewport);
            }
            cw_pad_close(self.pad);
        }
    }
}

pub(super) fn fixed(view: &View) -> bool {
    let Ok(handle) = view.window.window_handle() else {
        return true;
    };
    let RawWindowHandle::AppKit(mac) = handle.as_raw() else {
        return true;
    };
    // SAFETY: borrow this window's NSView on the main thread for this call only.
    unsafe { cw_viewport_fixed(mac.ns_view.as_ptr()) != 0 }
}

pub(super) fn configure(
    view: &View,
    commit: Commit,
    changed: bool,
    mode: WindowMode,
    sent: WindowMode,
) -> Option<Size> {
    if !view.size.valid() || (!changed && mode == sent) {
        return None;
    }
    // DidExit can arrive after AppKit has already cleared the transition
    // flag. The final mode edge must not suggest the restored Mac dimensions.
    if fixed(view) || mode == WindowMode::Fullscreen || sent == WindowMode::Fullscreen {
        // CWT1 has no mode-only opcode. Reuse the admitted guest logical size,
        // never an outer frame, backing extent or host decoration allowance.
        return (mode != sent && commit.logical.valid()).then_some(commit.logical);
    }
    suggestion(view.size, view.window.scale_factor(), commit.scale_120)
}
