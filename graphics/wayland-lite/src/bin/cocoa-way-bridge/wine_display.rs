//! One short-lived Linux socket per Wine process. Only the explicitly
//! registered app may own the Host seat; Wine helpers have no Host lanes.
use super::{Client, Options, invalid};
use cocoa_wayland_lite::{OutputConfig, Provider, Turn};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::sockopt::socket_peercred,
    process::{Pid, PidfdFlags, pidfd_open},
};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    os::fd::{AsFd, OwnedFd},
    os::unix::{
        fs::MetadataExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    sync::mpsc::{self, SyncSender},
    thread,
    time::Duration,
};

const MAX_HELPERS: usize = 8;

struct Bound {
    listener: UnixListener,
    path: PathBuf,
    uid: u32,
}

impl Bound {
    fn open() -> io::Result<Self> {
        let dir = PathBuf::from(
            std::env::var_os("XDG_RUNTIME_DIR")
                .ok_or_else(|| invalid("missing private guest runtime directory"))?,
        );
        let info = dir.symlink_metadata()?;
        let uid = info.uid();
        if !info.is_dir()
            || uid != 65534
            || info.mode() & 0o777 != 0o700
            || dir.canonicalize()? != dir
            || !dir.starts_with("/run")
        {
            return Err(invalid("expected the private unprivileged Coast runtime"));
        }
        let path = dir.join("wayland-coast");
        let listener = UnixListener::bind(&path)?;
        let bound = Self {
            listener,
            path,
            uid,
        };
        bound.listener.set_nonblocking(true)?;
        Ok(bound)
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) struct Display {
    stop: UnixStream,
    worker: Option<thread::JoinHandle<io::Result<()>>>,
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.stop.shutdown(std::net::Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            match worker.join() {
                Ok(Ok(())) => (),
                Ok(Err(e)) => eprintln!("CW_WSI_ROUTER_ERROR {e}"),
                Err(_) => eprintln!("CW_WSI_ROUTER_ERROR worker panicked"),
            }
        }
    }
}

fn registration(stream: UnixStream) -> io::Result<i32> {
    stream.set_read_timeout(Some(Duration::from_secs(4)))?;
    let mut line = String::new();
    BufReader::new(stream.take(12)).read_line(&mut line)?;
    line.strip_suffix('\n')
        .filter(|s| !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
        .filter(|&n| n > 1)
        .ok_or_else(|| invalid("missing Wine primary pid"))
}

fn supervisor_fd(child: &Client) -> io::Result<Option<OwnedFd>> {
    // Only Client owns and reaps this child. Never watch the registered Wine PID.
    let pid = Pid::from_child(&child.0);
    match pidfd_open(pid, PidfdFlags::empty()) {
        Ok(fd) => Ok(Some(fd)),
        // Old kernels and restricted guests retain the original bounded wait.
        Err(rustix::io::Errno::NOSYS | rustix::io::Errno::PERM | rustix::io::Errno::ACCESS) => {
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}

pub(super) fn start(
    options: &Options,
    server: UnixStream,
    client: UnixStream,
    keymap: Option<&File>,
) -> io::Result<(UnixStream, Client, Display)> {
    let bound = Bound::open()?;
    let keymap = keymap
        .ok_or_else(|| invalid("missing Wine keymap"))?
        .try_clone()?;
    let output = options
        .output
        .ok_or_else(|| invalid("missing Wine panel mode"))?;
    let mut child = Client::spawn(options, client, Some(&bound.path))?;
    let pid = registration(server)?;
    let supervisor = supervisor_fd(&child)?;
    let (tx, rx) = mpsc::sync_channel(1);
    let (stop, quit) = UnixStream::pair()?;
    let worker = thread::Builder::new()
        .name("cw-wine-display".into())
        .spawn(move || route(bound, pid, output, keymap, quit, tx, supervisor))?;
    let display = Display {
        stop,
        worker: Some(worker),
    };
    let primary = match rx.recv_timeout(Duration::from_secs(15)) {
        Ok(socket) => socket,
        Err(_) => {
            if let Some(status) = child.0.try_wait()? {
                return Err(io::Error::other(format!(
                    "Wine supervisor exited before primary Wayland connection: {status}"
                )));
            }
            return Err(invalid("Wine did not connect its primary Wayland peer"));
        }
    };
    Ok((primary, child, display))
}

#[derive(Debug, Eq, PartialEq)]
enum Wake {
    Stop,
    Incoming,
    Helpers,
}

fn wait_ready(
    quit: &UnixStream,
    listener: &impl AsFd,
    helpers: &[Provider],
    supervisor: Option<&OwnedFd>,
    more: bool,
) -> io::Result<Wake> {
    let mut fds = Vec::with_capacity(helpers.len() + 2 + usize::from(supervisor.is_some()));
    fds.push(PollFd::new(quit, PollFlags::IN));
    fds.push(PollFd::new(listener, PollFlags::IN));
    if let Some(fd) = supervisor {
        fds.push(PollFd::new(fd, PollFlags::IN));
    }
    fds.extend(helpers.iter().map(|p| PollFd::new(p, PollFlags::IN)));
    let timeout = more.then(Timespec::default);
    loop {
        match poll(&mut fds, timeout.as_ref()) {
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(_) => break,
        }
    }
    // Dropping the pending sender wakes start() even if a peer also queued.
    if !fds[0].revents().is_empty() || (supervisor.is_some() && !fds[2].revents().is_empty()) {
        Ok(Wake::Stop)
    } else if !fds[1].revents().is_empty() {
        Ok(Wake::Incoming)
    } else {
        Ok(Wake::Helpers)
    }
}

fn route(
    bound: Bound,
    primary: i32,
    output: OutputConfig,
    keymap: File,
    quit: UnixStream,
    tx: SyncSender<UnixStream>,
    mut supervisor: Option<OwnedFd>,
) -> io::Result<()> {
    let mut helpers: Vec<Provider> = Vec::new();
    let mut tx = Some(tx);
    let mut accepted = 0;
    let mut more = false;
    loop {
        let wake = wait_ready(&quit, &bound.listener, &helpers, supervisor.as_ref(), more)?;
        if wake == Wake::Stop {
            return Ok(());
        }
        more = false;
        for i in (0..helpers.len()).rev() {
            match helpers[i].dispatch()? {
                Turn::Idle => (),
                Turn::More => more = true,
                Turn::Disconnected => {
                    helpers.swap_remove(i);
                }
                Turn::ProtocolError => {
                    return Err(io::Error::other(
                        helpers[i]
                            .protocol_error()
                            .unwrap_or("helper protocol")
                            .to_owned(),
                    ));
                }
            }
        }
        if wake != Wake::Incoming {
            continue;
        }
        let (socket, _) = match bound.listener.accept() {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
            other => other?,
        };
        let cred = socket_peercred(&socket)?;
        if cred.uid.as_raw() != bound.uid {
            return Err(invalid("foreign Wine peer"));
        }
        if cred.pid.as_raw_pid() == primary
            && let Some(sender) = tx.take()
        {
            eprintln!("CW_WSI_CLIENT role=primary");
            sender
                .send(socket)
                .map_err(|_| invalid("Wine launcher stopped"))?;
            supervisor = None;
            continue;
        }
        accepted += 1;
        if accepted > MAX_HELPERS {
            return Err(invalid("too many Wine helper clients"));
        }
        // The helper's configuration and frame callbacks must run even if
        // the foreground app is waiting for an explorer.exe round trip.
        let mut helper = Provider::interactive(socket, |_| {})?;
        helper.enable_toplevel_events()?;
        helper.enable_subsurfaces()?;
        helper.enable_output(output)?;
        helper.enable_viewports(output.scale * 120)?;
        helper.enable_keyboard(keymap.try_clone()?, 25, 400)?;
        helper.enable_data_device()?;
        helpers.push(helper);
        eprintln!("CW_WSI_CLIENT role=helper");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supervisor_exit_preempts_a_queued_peer_only_before_handoff() -> io::Result<()> {
        let (_stop, quit) = UnixStream::pair()?;
        let (peer, listener) = UnixStream::pair()?;
        let (exit, watch) = UnixStream::pair()?;
        let watch = OwnedFd::from(watch);
        let ready = |fd| wait_ready(&quit, &listener, &[], fd, true);
        assert_eq!(ready(Some(&watch))?, Wake::Helpers);
        drop(exit);
        assert_eq!(ready(Some(&watch))?, Wake::Stop);
        drop(peer);
        assert_eq!(ready(Some(&watch))?, Wake::Stop);
        assert_eq!(ready(None)?, Wake::Incoming);
        Ok(())
    }
}
