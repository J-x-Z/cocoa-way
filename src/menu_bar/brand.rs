//! Drive the mark from events already delivered to the menu. Never query a
//! helper or interpret a user-supplied status string to decide what to show.
use crate::machines::{AppStage, LocalPhase, State, View};
use objc2_app_kit::NSButton;
use objc2_foundation::MainThreadMarker;

unsafe extern "C" {
    fn cw_mark_attach(button: *const NSButton);
    fn cw_mark_update(state: u32);
    fn cw_mark_detach();
}

// Shared with CWMarkMode in mark.m. Stopping folds back to Idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Mark {
    Idle = 0,
    Boot = 1,
    Running = 2,
    Multiple = 3,
    Paused = 4,
}

fn activity(states: impl Iterator<Item = State>) -> Mark {
    let mut running = 0;
    let mut mark = Mark::Idle;
    for state in states {
        match state {
            State::Starting | State::Installing | State::Resuming => return Mark::Boot,
            State::Running | State::Pausing => running += 1,
            State::Paused => mark = Mark::Paused,
            State::Stopping | State::Stopped | State::Failed => {}
        }
    }
    match running {
        0 => mark,
        1 => Mark::Running,
        _ => Mark::Multiple,
    }
}

pub(super) fn refresh(view: &View, _: MainThreadMarker) {
    let local = match view.local_run.as_ref().map(|(_, phase)| phase) {
        Some(LocalPhase::Controller(_, Some(AppStage::Closing)) | LocalPhase::Stopping) => {
            State::Stopping
        }
        Some(LocalPhase::Controller(_, None | Some(AppStage::Active))) => State::Running,
        Some(LocalPhase::Controller(..) | LocalPhase::Preparing(..)) => State::Starting,
        Some(LocalPhase::Stopped) => State::Stopped,
        None if view.preview_busy() => State::Running,
        None => State::Stopped,
    };
    let mark = activity(view.rows.iter().map(|row| row.state).chain([local]));
    unsafe { cw_mark_update(mark as u32) };
}

pub(super) fn attach(button: &NSButton, _: MainThreadMarker) {
    // AppKit owns the button; the animation controller only takes a weak reference.
    unsafe { cw_mark_attach(button) };
}

pub(super) fn detach(_: MainThreadMarker) {
    unsafe { cw_mark_detach() };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_work_wins_over_paused_and_historical_machines() {
        use State::*;
        let select = |rows: &[State]| activity(rows.iter().copied());
        assert_eq!(select(&[Failed, Stopping, Stopped]), Mark::Idle);
        assert_eq!(select(&[Paused, Failed]), Mark::Paused);
        assert_eq!(select(&[Running, Paused]), Mark::Running);
        assert_eq!(select(&[Running, Pausing, Paused]), Mark::Multiple);
        assert_eq!(select(&[Running, Running, Starting]), Mark::Boot);
        assert_eq!(select(&[Installing, Paused]), Mark::Boot);
        assert_eq!(select(&[Resuming]), Mark::Boot);
    }
}

// FVPROV1 2836 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiOTQyZWZlN2VmZDFkYzdmYmRhYmNmYzQ0YzQyZGNmYjk5NWQ0ODlmZWJjYWVmZjE2NWU2ZjJmN2MzZjU2NGQ4YSIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL21lbnVfYmFyL2JyYW5kLnJzIn0sInNpZ25hdHVyZXMiOlt7ImtleV9pZCI6Ijk5ZWE2M2VmY2NmZDBmZGJkNjhlMTZlZDhmMDNkMzM3ZjE1ZWMyZTRhNmEzZDY0ZTExZDcxNGVhMWU1NDI1MzMiLCJwdWJsaWNfa2V5X2hleCI6ImFkYjNlMTdjZDEyZjk1NmQwMDcwZTE2NjNmNTMxNTM3ZmNlZGY3MzA4ZDAxNjU4ZmVhNDU2ZmVlYThmN2ZiYzUiLCJzaWduYXR1cmVfaGV4IjoiNmFjMGVmOWVhNzE4N2Y4MGE2Yzg3MTExMzAwNDc1YWQzN2Q4NDM3MTA1ZWMzY2M4MTZkYjczY2YwN2JhNGUxYmZmNzEyYWUwOTg0ZDBmODBjN2ZlMmZkMzMyM2NhMWQwOWQ0MTg3MGZhZDM1OTFhYzc4OWRhNWEzNWY1MTQ2MGUifV19XQ== FVPROV1-END
