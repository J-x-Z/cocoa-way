//! The sole graphics credit stays outstanding throughout this conversation.
const ROUNDS: usize = 64;
const MOVES: usize = 16;

#[cfg(target_os = "linux")]
mod client;
#[cfg(not(target_os = "linux"))]
mod host;
#[cfg(not(target_os = "linux"))]
#[path = "../support/ports.rs"]
mod ports;

fn main() {
    #[cfg(target_os = "linux")]
    client::run();
    #[cfg(not(target_os = "linux"))]
    host::run();
}
