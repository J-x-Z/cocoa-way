//! Diskless QA only. No command or environment is supplied over the ports.
use crate::stream;
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::net::UnixListener,
    path::Path,
    process::Stdio,
};

pub fn run(mut meta: File, pixels: File) -> io::Result<()> {
    let proof = Path::new("/tmp/pty-ok");
    if proof.try_exists()? {
        return Err(io::Error::other("stale PTY completion record"));
    }
    let name = "/tmp/reference.sock";
    let listener = UnixListener::bind(name)?;
    let mut child = stream::Waypipe(
        stream::command("/waypipe".as_ref(), name)
            // Restore PID 1's terminal fixture environment, including LC_ALL,
            // library paths, fonts, Compose and the Weston data directory.
            .envs(std::env::vars_os())
            .env_remove("WAYLAND_SOCKET")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .args([
                "server",
                "/weston-terminal",
                "--font=DejaVu Sans Mono",
                "--font-size=14",
                "--shell=/init",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()?,
    );
    let (socket, _) = listener.accept()?;
    drop(listener);
    let relay = stream::relay(socket, pixels)?;
    let status = child.0.wait()?;
    if !status.success() || !proof.is_file() {
        return Err(io::Error::other(format!(
            "Waypipe exit {status}, PTY completion required"
        )));
    }
    // Only aggregate totals, after the PTY has completed. No key receipts.
    let [sent, received] = relay.finish()?;
    for count in [sent.bytes, received.bytes, received.tail] {
        meta.write_all(&count.to_le_bytes())?;
    }
    let mut done = [0];
    meta.read_exact(&mut done)?;
    if done != [1] {
        return Err(io::Error::other("unexpected Waypipe completion"));
    }
    Ok(())
}
