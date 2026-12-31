//! Optional compatibility comparison. One connection, no SSH, GPU or
//! compression. The relay uses one full-duplex virtio port for the Waypipe
//! stream. The second port carries only fixture receipts, never input.
use super::*;
#[path = "../support/waypipe.rs"]
mod stream;

#[cfg(target_os = "linux")]
pub fn compare(mut meta: File, mut input: File, pixels: File) {
    use std::{os::unix::net::UnixListener, process::Stdio};
    if !std::path::Path::new("/waypipe").exists() {
        return;
    }
    let name = "/tmp/reference.sock";
    let listener = UnixListener::bind(name).unwrap();
    let mut child = stream::Waypipe(
        stream::command("/waypipe".as_ref(), name)
            .args(["server", "/agent", "--client"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let (socket, _) = listener.accept().unwrap();
    drop(listener);
    let relay = stream::relay(socket, pixels).unwrap();
    let mut out = child.0.stdout.take().unwrap();
    for expected in 1..=EVENTS {
        let mut receipt = [0u8; 8];
        out.read_exact(&mut receipt).unwrap();
        assert_eq!(u64::from_le_bytes(receipt), expected);
        input.write_all(&receipt).unwrap();
    }
    assert!(child.0.wait().unwrap().success());
    for traffic in relay.finish().unwrap() {
        assert_eq!(traffic.tail, 0);
        meta.write_all(&traffic.bytes.to_le_bytes()).unwrap();
    }
    let mut done = [0u8; 1];
    meta.read_exact(&mut done).unwrap();
    assert_eq!(done, [1]);
}

#[cfg(not(target_os = "linux"))]
mod desktop;

#[cfg(not(target_os = "linux"))]
pub use desktop::compare;
