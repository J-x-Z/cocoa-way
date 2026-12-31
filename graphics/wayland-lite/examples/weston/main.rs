//! Host side of a real, unmodified Debian Wayland client in a diskless guest.
//! A display credit gates the client's next frame callback. Keyboard input
//! must terminate it while the host still holds the last credit.
mod host;
#[cfg(all(target_os = "macos", feature = "metal-check"))]
mod metal;
#[path = "../support/ports.rs"]
mod ports;
#[cfg(all(target_os = "macos", feature = "preview"))]
#[path = "../support/preview.rs"]
mod preview;
use cocoa_way_core::input::Sample;

const FRAMES: u64 = 128;
const KEYS: u64 = 4; // focus, A down/up, Escape down

fn main() {
    let [mut meta, mut input, mut pixels] = ports::take_ports();
    let (ch, events) = ports::handshake(&mut meta, &mut input, &mut pixels);
    host::run(ch, events);
}
