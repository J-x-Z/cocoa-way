//! Controlled diskless lab, launched only by tests/surface/vm/run.py. FDs
//! 3..5 are private, duplex virtio ports. There is no host input capture.
#[cfg(target_os = "linux")]
mod client;
#[cfg(target_os = "linux")]
mod guest;
#[cfg(not(target_os = "linux"))]
mod host;
mod waypipe;

#[path = "../support/ports.rs"]
mod ports;
use ports::{Display, Input};
use std::{
    fs::File,
    io::{Read, Write},
};

const CASES: [&str; 5] = ["full", "dirty", "crop", "held", "merged"];
const EVENTS: u64 = 204;
const HOLD: u64 = 20;
const RESUME: u64 = 100;

fn main() {
    #[cfg(target_os = "linux")]
    if std::env::args().nth(1).as_deref() == Some("--client") {
        return client::run();
    }
    let [mut meta, mut input, mut pixels] = ports::take_ports();
    // Reverse both the reference placement and the native cases to avoid
    // attributing a cold-start or an order effect to snapshot selection.
    #[cfg(not(target_os = "linux"))]
    let first = {
        let reverse = std::env::args_os().nth(3).is_some_and(|a| a == "--first");
        meta.write_all(&[u8::from(reverse)]).unwrap();
        reverse
    };
    #[cfg(target_os = "linux")]
    let first = {
        let mut order = [0u8];
        meta.read_exact(&mut order).unwrap();
        assert!(order[0] <= 1);
        order[0] != 0
    };
    let mut cases = CASES;
    if first {
        waypipe::compare(
            meta.try_clone().unwrap(),
            input.try_clone().unwrap(),
            pixels.try_clone().unwrap(),
        );
        cases.reverse();
    }
    for case in cases {
        let (display, events) = ports::handshake(&mut meta, &mut input, &mut pixels);
        #[cfg(target_os = "linux")]
        guest::run(case, display, events);
        #[cfg(not(target_os = "linux"))]
        host::run(case, display, events);
    }
    if !first {
        waypipe::compare(meta, input, pixels);
    }
}
