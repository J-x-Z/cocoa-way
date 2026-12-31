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
