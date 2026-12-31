//! One real Waypipe stream over a duplex virtio port. The port has no
//! half-close, so each direction ends with an explicit zero-length chunk.
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
    process::{Child, Command},
    thread,
};

const CHUNK: usize = 64 << 10;

#[derive(Default)]
pub struct Traffic {
    pub bytes: u64,
    pub framed: u64,
    // Includes only the bytes not accepted by the local Waypipe socket.
    pub tail: u64,
}

fn forward(mut socket: UnixStream, mut port: File) -> io::Result<Traffic> {
    let mut data = vec![0; CHUNK + 4];
    let mut traffic = Traffic::default();
    loop {
        let n = socket.read(&mut data[4..])?;
        data[..4].copy_from_slice(&(n as u32).to_le_bytes());
        port.write_all(&data[..4 + n])?;
        traffic.bytes += n as u64;
        traffic.framed += (4 + n) as u64;
        if n == 0 {
            return Ok(traffic);
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "../../src/virtio_read.rs"]
mod virtio_read;

// Both oneshot processes can close almost simultaneously. Count port bytes
// that could not be delivered after the local socket closed separately.
fn drain_chunk(socket: &mut impl Write, mut data: &[u8], tail: &mut u64) -> io::Result<()> {
    while !data.is_empty() && *tail == 0 {
        match socket.write(data) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => break,
            Err(e) => return Err(e),
        }
    }
    *tail += data.len() as u64;
    if *tail > 4096 {
        return Err(io::Error::other("unexpected Waypipe data after shutdown"));
    }
    Ok(())
}

fn reverse(port: File, mut socket: UnixStream) -> io::Result<Traffic> {
    #[cfg(target_os = "linux")]
    let mut port = virtio_read::VirtioRead(port);
    #[cfg(not(target_os = "linux"))]
    let mut port = port;
    let mut data = vec![0; CHUNK];
    let mut traffic = Traffic::default();
    loop {
        let mut size = [0; 4];
        port.read_exact(&mut size)?;
        let n = u32::from_le_bytes(size) as usize;
        traffic.framed += (4 + n) as u64;
        if n == 0 {
            let _ = socket.shutdown(Shutdown::Write);
            return Ok(traffic);
        }
        if n > CHUNK {
            return Err(io::Error::other("oversize Waypipe relay chunk"));
        }
        port.read_exact(&mut data[..n])?;
        drain_chunk(&mut socket, &data[..n], &mut traffic.tail)?;
        traffic.bytes += n as u64;
    }
}

#[cfg(test)]
#[test]
fn only_a_bounded_tail_after_broken_pipe_is_drained() {
    struct Sink(bool);
    impl Write for Sink {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            if std::mem::take(&mut self.0) {
                Ok(3)
            } else {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut tail = 0;
    drain_chunk(&mut Sink(true), b"abcde", &mut tail).unwrap();
    assert_eq!(tail, 2);
    let mut next = Vec::new();
    drain_chunk(&mut next, &[0; 4094], &mut tail).unwrap();
    assert!(next.is_empty());
    assert!(drain_chunk(&mut next, b"!", &mut tail).is_err());
    assert!(drain_chunk(&mut &mut [][..], b"!", &mut 0).is_err());
}

pub struct Relay([thread::JoinHandle<io::Result<Traffic>>; 2]);

pub fn relay(socket: UnixStream, port: File) -> io::Result<Relay> {
    let other = socket.try_clone()?;
    let upstream = port.try_clone()?;
    Ok(Relay([
        thread::spawn(move || {
            forward(socket, upstream).inspect_err(|e| eprintln!("Waypipe relay send: {e}"))
        }),
        thread::spawn(move || {
            reverse(port, other).inspect_err(|e| eprintln!("Waypipe relay receive: {e}"))
        }),
    ]))
}

impl Relay {
    pub fn finish(self) -> io::Result<[Traffic; 2]> {
        let [sent, received] = self.0.map(|worker| {
            worker
                .join()
                .map_err(|_| io::Error::other("Waypipe relay failed"))?
        });
        Ok([sent?, received?])
    }
}

pub fn command(path: &OsStr, channel: &str) -> Command {
    let mut cmd = Command::new(path);
    cmd.env_clear().env("LC_ALL", "C").args([
        "--oneshot",
        "--no-gpu",
        "--compress",
        "none",
        "--threads",
        "1",
        "--socket",
        channel,
    ]);
    cmd
}

// Reap the owned Waypipe process even on a bad raster or early disconnect.
pub struct Waypipe(pub Child);

impl Drop for Waypipe {
    fn drop(&mut self) {
        if self.0.try_wait().is_ok_and(|status| status.is_none()) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn client(
    binary: &OsStr,
    name: &str,
    endpoint: UnixStream,
    port: File,
) -> io::Result<(Waypipe, Relay)> {
    use std::{
        os::fd::OwnedFd,
        process::Stdio,
        time::{Duration, Instant},
    };

    let mut child = Waypipe(
        command(binary, name)
            .arg("client")
            .env("WAYLAND_SOCKET", "0")
            .env("TMPDIR", std::env::current_dir()?)
            .stdin(Stdio::from(OwnedFd::from(endpoint)))
            .stdout(Stdio::null())
            .spawn()?,
    );
    let start = Instant::now();
    loop {
        match UnixStream::connect(name) {
            Ok(channel) => return Ok((child, relay(channel, port)?)),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) && start.elapsed() < Duration::from_secs(10) =>
            {
                if let Some(status) = child.0.try_wait()? {
                    return Err(io::Error::other(format!("Waypipe client exited: {status}")));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    }
}
