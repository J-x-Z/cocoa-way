//! An opted-in session may translate one SIGTERM into a normal window close.
use std::{
    ffi::OsString,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    ptr, thread,
};

// Strip only the outer suffix. The ordinary viewer parser still validates
// the entire remaining invocation, including any session-specific suffixes.
pub(crate) fn take_flag(args: &mut Vec<OsString>) -> io::Result<bool> {
    const FLAG: &str = "--close-on-term";
    let Some(index) = args.iter().position(|s| s == FLAG) else {
        return Ok(false);
    };
    if index + 1 != args.len()
        || args[0] != "run-virtio"
        || args.iter().any(|s| {
            matches!(
                s.to_str(),
                Some("--coast-marker" | "--panel-lab" | "--panel-native-lab")
            )
        })
    {
        return Err(io::Error::other(
            "--close-on-term must end an interactive run-virtio invocation",
        ));
    }
    args.pop();
    Ok(true)
}

// The host's Stop button can take AppKit focus away from a single game.
// Never guess between roots or defer the request until a new one appears.
pub(crate) fn target<T>(mut roots: impl Iterator<Item = (T, bool)>) -> Option<T> {
    let first = roots.next()?;
    let Some(second) = roots.next() else {
        return Some(first.0);
    };
    let mut focused = [first, second]
        .into_iter()
        .chain(roots)
        .filter_map(|(id, active)| active.then_some(id));
    let id = focused.next()?;
    focused.next().is_none().then_some(id)
}

pub(crate) struct Watch {
    waiter: Option<(io::PipeWriter, thread::JoinHandle<()>)>,
    previous: libc::sigaction,
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some((cancel, waiter)) = self.waiter.take() {
            drop(cancel); // EOF wakes EVFILT_READ even if SIGTERM never arrived.
            let _ = waiter.join();
        }
        unsafe {
            libc::sigaction(libc::SIGTERM, &self.previous, ptr::null_mut());
        }
    }
}

pub(crate) fn watch(notify: impl FnOnce() + Send + 'static) -> io::Result<Watch> {
    let (wake, cancel) = io::pipe()?;
    let fd = unsafe { libc::kqueue() };
    if fd == -1 {
        return Err(io::Error::last_os_error());
    }
    let queue = unsafe { OwnedFd::from_raw_fd(fd) };
    let once = |ident, filter| libc::kevent {
        ident,
        filter,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags: 0,
        data: 0,
        udata: ptr::null_mut(),
    };
    let changes = [
        once(libc::SIGTERM as usize, libc::EVFILT_SIGNAL),
        once(wake.as_raw_fd() as usize, libc::EVFILT_READ),
    ];
    // Register synchronously. Darwin reports EVFILT_SIGNAL even for SIG_IGN;
    // no signal handler runs Rust code, and repeated TERM cannot force exit.
    let mut previous = unsafe { std::mem::zeroed() };
    unsafe {
        if libc::kevent(
            fd,
            changes.as_ptr(),
            changes.len() as _,
            ptr::null_mut(),
            0,
            ptr::null(),
        ) == -1
        {
            return Err(io::Error::last_os_error());
        }
        let mut ignore: libc::sigaction = std::mem::zeroed();
        ignore.sa_sigaction = libc::SIG_IGN;
        libc::sigemptyset(&mut ignore.sa_mask);
        if libc::sigaction(libc::SIGTERM, &ignore, &mut previous) == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    let mut guard = Watch {
        waiter: None,
        previous,
    };
    let waiter = thread::Builder::new()
        .name("cw-viewer-term".into())
        .spawn(move || {
            let _wake = wake;
            if received_term(queue) {
                notify();
            }
        })?;
    guard.waiter = Some((cancel, waiter));
    Ok(guard)
}

fn received_term(queue: OwnedFd) -> bool {
    let mut event = std::mem::MaybeUninit::<libc::kevent>::uninit();
    loop {
        let n = unsafe {
            libc::kevent(
                queue.as_raw_fd(),
                ptr::null(),
                0,
                event.as_mut_ptr(),
                1,
                ptr::null(),
            )
        };
        if n == -1 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if n != 1 {
            return false;
        }
        let event = unsafe { event.assume_init() };
        return event.filter == libc::EVFILT_SIGNAL
            && event.ident == libc::SIGTERM as usize
            && event.flags & libc::EV_ERROR == 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_suffix_preserves_inner_arguments() {
        let args = |s: &str| s.split_whitespace().map(OsString::from).collect::<Vec<_>>();
        let base = "run-virtio --pointer --on-demand --presentation-receipt";
        for mode in [base.to_owned(), format!("{base} --gamepad")] {
            let mut input = args(&format!("{mode} --close-on-term"));
            assert!(take_flag(&mut input).unwrap());
            assert!(!take_flag(&mut input).unwrap());
            assert_eq!(input, args(&mode));
        }
        for mode in [
            "run-fds",
            "--check-game-receive --pointer --on-demand",
            "run-virtio --close-on-term",
            "--close-on-term run-virtio",
        ] {
            assert!(take_flag(&mut args(&format!("{mode} --close-on-term"))).is_err());
        }
        for mode in ["--coast-marker", "--panel-lab", "--panel-native-lab"] {
            assert!(take_flag(&mut args(&format!("{base} {mode} --close-on-term"))).is_err());
        }
    }

    #[test]
    fn require_single_or_uniquely_focused_root() {
        let pick = |focus: &[bool]| target(focus.iter().copied().enumerate());
        assert_eq!(pick(&[]), None);
        assert_eq!(pick(&[false]), Some(0));
        assert_eq!(pick(&[false, true, false]), Some(1));
        assert_eq!(pick(&[false, false]), None);
        assert_eq!(pick(&[true, false, true]), None);
    }
}
