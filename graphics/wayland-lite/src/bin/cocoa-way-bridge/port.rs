//! These descriptor numbers are the local launcher's ABI, not URLs.
//! Poll forever for idle input; only an in-progress exchange has a stall limit.
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    io::{FdFlags, fcntl_setfd},
};
use std::{
    fs::File,
    io::{self, ErrorKind, Read, Write},
    os::fd::{AsFd, BorrowedFd, FromRawFd},
    os::unix::fs::FileTypeExt,
    time::{Duration, Instant},
};

#[path = "../../virtio_read.rs"]
mod virtio_read;

pub struct Port {
    file: File,
    virtio: bool,
    frame_acks: bool,
}

impl Port {
    pub fn new(f: File) -> io::Result<Self> {
        let kind = f.metadata()?.file_type();
        let flags = fcntl_getfl(&f)?;
        if (!kind.is_char_device() && !kind.is_socket()) || flags & OFlags::ACCMODE != OFlags::RDWR
        {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected a read-write virtio port or stream socket",
            ));
        }
        fcntl_setfd(&f, FdFlags::CLOEXEC)?;
        fcntl_setfl(&f, flags | OFlags::NONBLOCK)?;
        Ok(Self {
            file: f,
            virtio: cfg!(target_os = "linux") && kind.is_char_device(),
            frame_acks: false,
        })
    }

    pub fn for_frame_acks(mut self) -> Self {
        self.frame_acks = self.virtio;
        self
    }

    /// devtmpfs can expose a named port before the host OPEN arrives. Wait
    /// only before sending the greeting, not on a live stream or reconnect.
    pub fn wait_connected(&self, until: Instant) -> io::Result<()> {
        if !self.virtio {
            return Ok(());
        }
        await_open(until, |timeout| {
            let mut fd = [PollFd::new(&self.file, PollFlags::OUT)];
            poll(&mut fd, Some(&timeout))?;
            Ok(fd[0].revents())
        })
    }

    /// The start decision has its own deadline. Do not enter the normal
    /// ten-second read path or consume any part of the subsequent Hello.
    pub fn read_byte_until(&mut self, until: Instant) -> io::Result<u8> {
        loop {
            let left = until
                .checked_duration_since(Instant::now())
                .ok_or(ErrorKind::TimedOut)?;
            let mut fd = [PollFd::new(&self.file, PollFlags::IN)];
            match poll(&mut fd, Some(&Timespec::try_from(left).unwrap())) {
                Err(rustix::io::Errno::INTR) => continue,
                Err(err) => return Err(err.into()),
                Ok(0) => return Err(ErrorKind::TimedOut.into()),
                Ok(_) if Instant::now() >= until => return Err(ErrorKind::TimedOut.into()),
                Ok(_) => (),
            }
            let events = fd[0].revents();
            if !events.contains(PollFlags::IN)
                || events.intersects(PollFlags::ERR | PollFlags::NVAL)
            {
                return Err(ErrorKind::BrokenPipe.into());
            }
            let mut byte = [0];
            match self.file.read(&mut byte) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(_) => return Ok(byte[0]),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == ErrorKind::WouldBlock && !events.contains(PollFlags::HUP) => {
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
    }

    pub fn inherited(pointer: bool) -> io::Result<([Self; 3], Option<Self>)> {
        // Before opening anything else, check *all* descriptors together.
        // Do not accidentally adopt an unrelated fd allocated by this process.
        for fd in 3..=if pointer { 6 } else { 5 } {
            // SAFETY: F_GETFD accepts the raw descriptor number and no pointer.
            if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    "missing inherited bridge port",
                ));
            }
        }
        let take = |n| {
            // SAFETY: the launcher transfers each checked, distinct fd once.
            // There are no threads or owning File objects at this point.
            Self::new(unsafe { File::from_raw_fd(n) })
        };
        Ok((
            [take(3)?, take(4)?, take(5)?],
            if pointer { Some(take(6)?) } else { None },
        ))
    }

    fn step(
        &mut self,
        event: PollFlags,
        mut op: impl FnMut(&mut File) -> io::Result<usize>,
    ) -> io::Result<usize> {
        match op(&mut self.file) {
            Err(e) if e.kind() == ErrorKind::WouldBlock => (),
            other => return other,
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        // A VZ console can report readable at poll expiry without waking
        // this waiter. Only recheck a pending frame ACK. Idle input, writes,
        // and sockets keep their original waits. No request is replayed.
        let mut wait = if self.frame_acks && event == PollFlags::IN {
            Duration::from_micros(250)
        } else {
            Duration::MAX
        };
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(ErrorKind::TimedOut.into());
            }
            let timeout = Timespec::try_from(wait.min(deadline - now)).unwrap();
            let mut fds = [PollFd::new(&self.file, event)];
            match poll(&mut fds, Some(&timeout)) {
                Err(rustix::io::Errno::INTR) => continue,
                Err(err) => return Err(err.into()),
                Ok(0) if Instant::now() >= deadline => return Err(ErrorKind::TimedOut.into()),
                Ok(0) => wait = wait.saturating_mul(4),
                Ok(_) if !fds[0].revents().contains(event) => {
                    return Err(ErrorKind::BrokenPipe.into());
                }
                _ => {}
            }
            match op(&mut self.file) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => continue,
                other => return other,
            }
        }
    }
}

fn await_open(
    until: Instant,
    mut ready: impl FnMut(Timespec) -> io::Result<PollFlags>,
) -> io::Result<()> {
    let mut delay = Duration::from_millis(1);
    loop {
        let left = until
            .checked_duration_since(Instant::now())
            .ok_or(ErrorKind::TimedOut)?;
        let events = match ready(Timespec::try_from(left).unwrap()) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            result => result?,
        };
        if events.is_empty() {
            return Err(ErrorKind::TimedOut.into());
        }
        if events.intersects(PollFlags::ERR | PollFlags::NVAL) {
            return Err(ErrorKind::BrokenPipe.into());
        }
        if !events.contains(PollFlags::HUP) {
            return if events.contains(PollFlags::OUT) {
                Ok(())
            } else {
                Err(ErrorKind::BrokenPipe.into())
            };
        }
        // HUP is level-triggered: polling it again immediately would spin.
        std::thread::sleep(delay.min(until.saturating_duration_since(Instant::now())));
        delay = (delay * 2).min(Duration::from_millis(16));
    }
}

impl AsFd for Port {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }
}
impl Read for Port {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.virtio {
            return self.step(PollFlags::IN, |f| virtio_read::VirtioRead(f).read(buf));
        }
        self.step(PollFlags::IN, |f| f.read(buf))
    }
}
impl Write for Port {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.step(PollFlags::OUT, |f| f.write(buf))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::{fd::OwnedFd, unix::net::UnixStream};

    #[test]
    fn startup_hangup_is_bounded_and_never_replays_a_write() {
        let deadline = Instant::now() + Duration::from_secs(1);
        let mut events = [
            Err(io::Error::from(ErrorKind::Interrupted)),
            Ok(PollFlags::HUP | PollFlags::OUT),
            Ok(PollFlags::OUT),
        ]
        .into_iter();
        await_open(deadline, |_| events.next().unwrap()).unwrap();
        assert_eq!(events.len(), 0);
        for invalid in [PollFlags::ERR, PollFlags::NVAL, PollFlags::IN] {
            assert_eq!(
                await_open(deadline, |_| Ok(invalid)).unwrap_err().kind(),
                ErrorKind::BrokenPipe
            );
        }
        assert_eq!(
            await_open(deadline, |_| Ok(PollFlags::empty()))
                .unwrap_err()
                .kind(),
            ErrorKind::TimedOut
        );
        assert_eq!(
            await_open(Instant::now() + Duration::from_millis(4), |_| Ok(
                PollFlags::HUP
            ))
            .unwrap_err()
            .kind(),
            ErrorKind::TimedOut
        );
    }

    #[test]
    fn recheck_only_a_pending_console_credit_after_a_missed_wakeup() {
        let (local, _peer) = UnixStream::pair().unwrap();
        let mut port = Port::new(File::from(OwnedFd::from(local))).unwrap();
        assert!(!port.frame_acks);
        port = port.for_frame_acks();
        assert!(!port.frame_acks, "sockets must keep their original waits");
        port.virtio = true;
        assert!(!port.frame_acks, "idle console reads do not need a timer");
        port = port.for_frame_acks();
        assert!(port.frame_acks);

        // No descriptor notification. Model a device that has data by the
        // next read even though it never signalled readability.
        let mut reads = 0;
        let n = port
            .step(PollFlags::IN, |_| {
                reads += 1;
                match reads {
                    1 | 2 => Err(ErrorKind::WouldBlock.into()),
                    3 => Ok(32),
                    _ => panic!("replayed a successful read"),
                }
            })
            .unwrap();
        assert_eq!((n, reads), (32, 3));
    }
}
