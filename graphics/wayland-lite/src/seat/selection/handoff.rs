//! Slow receivers must not hold up Wayland dispatch or keep an import alive.
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{FileType, OFlags, fcntl_getfl, fcntl_setfl, fstat},
    io::{Errno, write},
    net::{AddressFamily, SocketType, getpeername, getsockname, sockopt::socket_type},
};
use std::{
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::{
        Arc, Weak,
        mpsc::{SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) fn is_stream(fd: BorrowedFd<'_>) -> bool {
    // On macOS rustix returns Ok(None) for the unnamed peer of a socketpair.
    socket_type(fd) == Ok(SocketType::STREAM)
        && getsockname(fd).is_ok_and(|addr| addr.address_family() == AddressFamily::UNIX)
        && getpeername(fd).is_ok()
}

struct Transfer {
    fd: OwnedFd,
    bytes: Weak<[u8]>,
    deadline: Instant,
}

#[derive(Default)]
pub(super) struct Handoff(Option<SyncSender<Transfer>>);

impl Handoff {
    pub(super) fn send(&mut self, fd: OwnedFd, bytes: &Arc<[u8]>) {
        if self.0.is_none() {
            let (tx, rx) = sync_channel::<Transfer>(4);
            let worker = thread::Builder::new().name("wayland-selection".into());
            if worker
                .spawn(move || {
                    for transfer in rx {
                        let _ = transfer.write();
                    }
                })
                .is_err()
            {
                return;
            }
            self.0 = Some(tx);
        }
        // Excess requests close their descriptors without writing a prefix.
        let _ = self.0.as_ref().unwrap().try_send(Transfer {
            fd,
            bytes: Arc::downgrade(bytes),
            deadline: Instant::now() + Duration::from_secs(1),
        });
    }
}

impl Transfer {
    fn write(self) -> rustix::io::Result<()> {
        let fd = self.fd.as_fd();
        let flags = fcntl_getfl(fd)?;
        match FileType::from_raw_mode(fstat(fd)?.st_mode) {
            FileType::Fifo if flags & OFlags::ACCMODE == OFlags::WRONLY => {}
            FileType::Socket if is_stream(fd) => {}
            _ => return Ok(()),
        }
        // MSG_DONTWAIT alone can stall a large Unix stream send on macOS.
        if flags.contains(OFlags::NONBLOCK) {
            return self.write_nonblocking(fd);
        }
        fcntl_setfl(fd, flags | OFlags::NONBLOCK)?;
        let result = self.write_nonblocking(fd);
        let _ = fcntl_setfl(fd, flags);
        result
    }

    fn write_nonblocking(&self, fd: BorrowedFd<'_>) -> rustix::io::Result<()> {
        let mut offset = 0;
        while Instant::now() < self.deadline {
            let Some(bytes) = self.bytes.upgrade() else {
                break;
            };
            match write(fd, &bytes[offset..]) {
                Ok(n) if n == 0 || n == bytes.len() - offset => break,
                Ok(n) => offset += n,
                Err(Errno::INTR) => continue,
                Err(Errno::AGAIN) => {
                    // Release ownership across waits so leave/replacement revokes retries.
                    drop(bytes);
                    let mut fds = [PollFd::new(&fd, PollFlags::OUT)];
                    let wait = self
                        .deadline
                        .saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(25));
                    match poll(&mut fds, Some(&Timespec::try_from(wait).unwrap())) {
                        Err(Errno::INTR) | Ok(0) => continue,
                        Ok(_) if fds[0].revents().contains(PollFlags::OUT) => continue,
                        _ => break,
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}
