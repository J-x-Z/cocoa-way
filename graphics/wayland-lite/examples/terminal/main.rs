//! Debian weston-terminal QA probe. The launcher owns the outer watchdog
//! and supplies control, input and graphics on fds 3..=5.
#[cfg(target_os = "macos")]
use std::path::Path;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::{ffi::OsString, io};

#[cfg(target_os = "linux")]
mod guest;
#[cfg(target_os = "macos")]
mod host;
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[path = "../support/ports.rs"]
#[allow(dead_code)] // The multiplexed exchange uses the fallible lane API.
mod ports;
#[cfg(all(target_os = "macos", feature = "preview"))]
#[path = "../support/preview.rs"]
mod preview;
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[path = "../support/waypipe.rs"]
mod stream;
#[cfg(all(test, target_os = "macos"))]
mod tests;
#[cfg(target_os = "macos")]
mod typing;

#[cfg(target_os = "macos")]
#[derive(Debug, PartialEq)]
enum Mode<'a> {
    Native(bool),
    Replay,
    Waypipe(&'a Path),
}

#[cfg(target_os = "macos")]
fn mode(args: &[OsString]) -> io::Result<Mode<'_>> {
    let (args, paced) = match args {
        [first, rest @ ..] if first == "--paced" => (rest, true),
        #[cfg(feature = "preview")]
        [first, slots, rest @ ..] if first == "--preview" && (slots == "2" || slots == "3") => {
            (rest, true)
        }
        _ => (args, false),
    };
    match args {
        [] if !paced => Ok(Mode::Native(false)),
        [flag] if flag == "--typing" => Ok(Mode::Native(true)),
        [typing, replay] if !paced && typing == "--typing" && replay == "--diff-replay" => {
            Ok(Mode::Replay)
        }
        [typing, compare, path]
            if typing == "--typing"
                && compare == "--compare-waypipe"
                && Path::new(path).is_absolute() =>
        {
            Ok(Mode::Waypipe(Path::new(path)))
        }
        _ => Err(io::Error::other(
            "usage: terminal [--paced | --preview 2|3] --typing [--compare-waypipe /absolute/waypipe]; or terminal [--typing --diff-replay]",
        )),
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn inherited() -> io::Result<[std::fs::File; 3]> {
    for fd in 3..=5 {
        // SAFETY: F_GETFD takes a descriptor number, without taking ownership.
        if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
            return Err(std::io::Error::other(
                "expected terminal ports on fds 3..=5",
            ));
        }
    }
    Ok(ports::take_ports())
}

#[cfg(target_os = "macos")]
fn main() -> io::Result<()> {
    use cocoa_way_core::transport::{LIVE, TOPLEVELS};

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mode = mode(&args)?;
    let [mut meta, mut input, mut pixels] = inherited()?;
    let (typed, capture) = match mode {
        Mode::Native(typed) => (typed, None),
        Mode::Replay => (true, Some(host::Capture::private_file()?)),
        Mode::Waypipe(path) => return host::waypipe::run(path, meta, pixels),
    };
    let ready = meta.try_clone()?;
    eprintln!("CW_TERM_DEBUG stage=handshake");
    let lanes = if capture.is_some() {
        LIVE | TOPLEVELS
    } else {
        LIVE
    };
    let (display, events, _) = ports::negotiate(&mut meta, &mut input, &mut pixels, lanes);
    eprintln!("CW_TERM_DEBUG stage=waiting_for_surface");
    host::run(display, events, &ready, typed, capture, &mut io::stdout())
}

#[cfg(target_os = "linux")]
fn main() -> io::Result<()> {
    if !std::env::args_os()
        .skip(1)
        .eq([OsString::from("--waypipe")])
    {
        return Err(io::Error::other("usage: /agent --waypipe"));
    }
    let [meta, _input, pixels] = inherited()?;
    guest::run(meta, pixels)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn main() -> std::io::Result<()> {
    Err(std::io::Error::other("terminal requires the macOS host"))
}
