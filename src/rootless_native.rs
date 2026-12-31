use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow, NSWindowOrderingMode};
use objc2_foundation::{MainThreadMarker, NSPoint};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn ns_window(window: &winit::window::Window) -> Option<Retained<NSWindow>> {
    MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // The winit handle is a live main-thread content view.
    let view = unsafe { &*(handle.ns_view.as_ptr() as *const NSView) };
    view.window()
}

pub(crate) fn attach_child_window(parent: &winit::window::Window, child: &winit::window::Window) {
    if let (Some(parent), Some(child)) = (ns_window(parent), ns_window(child)) {
        attach_native_child(&parent, &child);
    }
}

pub(crate) fn detach_window(window: &winit::window::Window) {
    if let Some(window) = ns_window(window) {
        detach_native_window(&window);
    }
}

pub(crate) fn centered_child_origin(
    parent_origin: (f64, f64),
    parent_size: (f64, f64),
    child_size: (f64, f64),
) -> (f64, f64) {
    (
        parent_origin.0 + (parent_size.0 - child_size.0) / 2.0,
        parent_origin.1 + (parent_size.1 - child_size.1) / 2.0,
    )
}

pub(crate) fn attach_native_child(parent: &NSWindow, child: &NSWindow) {
    if std::ptr::eq(parent, child) {
        return;
    }
    let parent_frame = parent.frame();
    let mut frame = child.frame();
    // Both frames use global AppKit points, not differently scaled winit pixels.
    let (x, y) = centered_child_origin(
        (parent_frame.origin.x, parent_frame.origin.y),
        (parent_frame.size.width, parent_frame.size.height),
        (frame.size.width, frame.size.height),
    );
    frame.origin = NSPoint { x, y };
    if let Some(screen) = parent.screen() {
        frame = unsafe { child.constrainFrameRect_toScreen(frame, Some(&screen)) };
    }
    unsafe {
        child.setFrameOrigin(frame.origin);
        if let Some(previous) = child.parentWindow() {
            if std::ptr::eq(&*previous, parent) {
                return;
            }
            previous.removeChildWindow(child);
        }
        parent.addChildWindow_ordered(child, NSWindowOrderingMode::NSWindowAbove);
    }
}

pub(crate) fn detach_native_window(window: &NSWindow) {
    unsafe {
        if let Some(parent) = window.parentWindow() {
            parent.removeChildWindow(window);
        }
        if let Some(children) = window.childWindows() {
            for child in children.to_vec_retained() {
                window.removeChildWindow(&child);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn child_windows_center_over_their_parent_in_global_points() {
        assert_eq!(
            super::centered_child_origin((100.0, 50.0), (1000.0, 800.0), (400.0, 300.0)),
            (400.0, 300.0)
        );
        assert_eq!(
            super::centered_child_origin((-1600.0, 50.0), (1000.0, 800.0), (400.0, 300.0)),
            (-1300.0, 300.0)
        );
        assert_eq!(
            super::centered_child_origin((100.0, -1200.0), (1000.0, 800.0), (400.0, 300.0)),
            (400.0, -950.0)
        );
        assert_eq!(
            super::centered_child_origin((10.0, 0.0), (300.0, 200.0), (600.0, 500.0)),
            (-140.0, -150.0)
        );
    }
}

// FVPROV1 3351 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiZTEyN2E1YzIyMGMzYTNlNjlkODcyZjc5ZDg2NjI4OTA4MDEzMGUwMDcyOGQyNzU4ODQ1Nzk5Zjc1NTJjYjE1NCIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL3Jvb3RsZXNzX25hdGl2ZS5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjRhZmNhZDk4Yzc5Zjg2MjBlN2ZmOWFiNjBiNGE5MWIwODM5YmRjYzEwYWUxYTBkNGQwZjE5MzI2OWRlNjY4NDQ0NjcyNjE0NzVlMzgzMDUyZTdlNzJiNDljMTA2MThjNjZlNGE2YzU4MjRiNjNhYzZlNjFkMGVmNTkzMmZhMDAyIn1dfV0= FVPROV1-END
