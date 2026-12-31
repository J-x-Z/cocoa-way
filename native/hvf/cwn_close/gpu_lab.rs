//! Single-use CWNC service. No agent, input commands or graphics credits.
use super::service_thread::HostService;
use bridgevm_hvf::virtio_console::GPU_INPUT_FAILED;
use std::io::{ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const NAME: &[u8] = b"org.cocoaway.gpu.lab.v1";
const SIZE: usize = 32;
const WIRE: usize = SIZE * 2 + 1; // worst-case ACK plus device close
const FIRST: Turn = if option_env!("CW_NPT_START_GATE").is_some() {
    Turn::Probe
} else {
    Turn::Listen
};

static INPUT: OnceLock<Mutex<Option<UnixStream>>> = OnceLock::new();

#[link(name = "cw_cwn_close", kind = "static")]
unsafe extern "C" {
    fn cwnc_adopt() -> i32;
    fn cwnc_wait(fd: i32) -> i32;
}

#[derive(Default)]
struct Signal {
    pending: AtomicBool,
    stop: AtomicBool,
    broken: AtomicBool,
}

struct Endpoint {
    io: Arc<UnixStream>,
    signal: Arc<Signal>,
    watcher: JoinHandle<()>,
}

impl Endpoint {
    // Construct on the serving thread, never on the boot/vCPU thread.
    fn watch(io: UnixStream) -> Result<Self, &'static str> {
        let io = Arc::new(io);
        let signal = Arc::<Signal>::default();
        let (s, fd, service) = (signal.clone(), io.clone(), thread::current());
        let watcher = thread::Builder::new()
            .name("cw-cwnc-ready".into())
            .spawn(move || {
                while !s.stop.load(Acquire) {
                    // SAFETY: the Arc owns the live descriptor across the blocking wait.
                    let ok = unsafe { cwnc_wait(fd.as_raw_fd()) } == 1;
                    if !ok {
                        s.broken.store(true, Release);
                    }
                    s.pending.store(true, Release);
                    service.unpark();
                    if !ok {
                        break;
                    }
                    while s.pending.load(Acquire) && !s.stop.load(Acquire) {
                        thread::park();
                    }
                }
            })
            .map_err(|_| "watch")?;
        Ok(Self {
            io,
            signal,
            watcher,
        })
    }

    fn finish(self) {
        self.signal.stop.store(true, Release);
        let _ = self.io.shutdown(Shutdown::Both);
        self.watcher.thread().unpark();
        let _ = self.watcher.join();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Turn {
    Probe,
    Ready,
    Listen,
    Stop,
    Ack,
    Close,
    End,
}

// The endpoints authenticate the payloads. Only direction, framing and
// completion of each reply are observable here.
struct Flow {
    turn: Turn,
    symbols: usize,
    escape: bool,
    used: usize,
}

impl Flow {
    fn new(turn: Turn) -> Self {
        Self {
            turn,
            symbols: 0,
            escape: false,
            used: 0,
        }
    }

    fn host_part(&mut self, n: usize) -> Result<(), &'static str> {
        if !matches!(self.turn, Turn::Ready | Turn::Stop) {
            return Err("turn");
        }
        if n > SIZE - self.used {
            return Err("extra");
        }
        self.used += n;
        Ok(())
    }

    // used == SIZE holds the turn until the service actually queues all 32 bytes.
    fn posted(&mut self) -> bool {
        if self.used != SIZE {
            return false;
        }
        self.turn = match self.turn {
            Turn::Ready => Turn::Listen,
            Turn::Stop => Turn::Ack,
            _ => return false,
        };
        self.used = 0;
        true
    }

    // True means forward the buffered wire bytes, including any final FF.
    fn guest_part(&mut self, bytes: &[u8]) -> Result<bool, &'static str> {
        let mut complete = false;
        for (i, &b) in bytes.iter().enumerate() {
            if b == 0xff {
                if self.turn != Turn::Close {
                    return Err("early-close");
                }
                if i + 1 != bytes.len() {
                    return Err("extra");
                }
                return Ok(true);
            }
            let next = match self.turn {
                Turn::Probe => Turn::Ready,
                Turn::Listen => Turn::Stop,
                Turn::Ack => Turn::Close,
                _ => return Err("turn"),
            };
            if self.escape {
                if b > 1 {
                    return Err("escape");
                }
                self.escape = false;
            } else if b == 0xfe {
                self.escape = true;
                continue;
            }
            self.symbols += 1;
            if self.symbols == SIZE {
                self.turn = next;
                self.symbols = 0;
                complete = true;
            }
        }
        Ok(complete)
    }
}

pub struct GpuLab {
    initial: Option<UnixStream>,
    live: Option<Endpoint>,
    flow: Flow,
    incoming: Vec<u8>,
    guest: Vec<u8>,
    host: [u8; SIZE + 1],
}

impl GpuLab {
    pub fn adopt() -> bool {
        if std::env::var("BRIDGEVM_VIRTIO_CONSOLE").as_deref() != Ok("1")
            || std::env::vars_os().any(|(key, _)| {
                let key = key.as_encoded_bytes();
                matches!(
                    key,
                    b"BRIDGEVM_INPUT_CONTROL"
                        | b"BRIDGEVM_KD_SERIAL_SOCKET"
                        | b"BRIDGEVM_QEMU_GUEST_AGENT"
                        | b"BRIDGEVM_SUSPEND_STATE"
                        | b"BRIDGEVM_LINUX_SHARE"
                        | b"CW_GUEST_DIAG_FD"
                ) || key.starts_with(b"BRIDGEVM_VIRTIO_CONSOLE_")
                    || key.starts_with(b"BRIDGEVM_XHCI_SETUP_INPUT_")
                    || key.starts_with(b"CW_GPU_LAB_")
                    || key.starts_with(b"CW_R9_")
                    || key.starts_with(b"CW_PW")
                    || key.starts_with(b"CW_V5_")
                    || key.starts_with(b"CW_V6_")
                    || key.starts_with(b"CW_V7_")
            })
        {
            return false;
        }
        // SAFETY: called once from main before child creation or worker threads.
        let fd = unsafe { cwnc_adopt() };
        if fd != 189 {
            return false;
        }
        // SAFETY: cwnc_adopt transferred the unique, validated, CLOEXEC endpoint.
        let io = unsafe { UnixStream::from_raw_fd(fd) };
        INPUT.set(Mutex::new(Some(io))).is_ok()
    }

    pub fn new(port: u32, name: &[u8], control: usize, rx: usize, tx: usize) -> Option<Self> {
        if (port, name, control, rx, tx) != (3, NAME, 8 + NAME.len(), 8, 9) {
            return None;
        }
        Some(Self::with_stream(INPUT.get()?.lock().ok()?.take()?))
    }

    fn with_stream(io: UnixStream) -> Self {
        Self {
            initial: Some(io),
            live: None,
            flow: Flow::new(FIRST),
            incoming: Vec::with_capacity(WIRE),
            guest: Vec::with_capacity(WIRE),
            host: [0; SIZE + 1],
        }
    }

    fn finish(&mut self, reason: &str) {
        if self.flow.turn == Turn::End {
            return;
        }
        self.flow.turn = Turn::End;
        self.initial.take();
        if let Some(ep) = self.live.take() {
            ep.finish();
        }
        eprintln!("CWNC_TRANSPORT end={reason}");
    }

    fn step(&mut self, send: &mut dyn FnMut(&[u8])) -> Result<bool, &'static str> {
        if GPU_INPUT_FAILED.load(Acquire) {
            return Err("device");
        }
        if let Some(io) = self.initial.take() {
            self.live = Some(Endpoint::watch(io)?);
        }
        let ep = self.live.as_ref().ok_or("missing")?;
        let ready = ep.signal.pending.load(Acquire);
        if ep.signal.broken.load(Acquire) {
            return Err("peer");
        }

        // Check for out-of-turn bytes before forwarding any guest record.
        if ready || !self.incoming.is_empty() {
            loop {
                match (&*ep.io).read(&mut self.host[self.flow.used..]) {
                    Ok(0) => return Err("eof"),
                    Ok(n) => {
                        if !self.incoming.is_empty() {
                            return Err("turn");
                        }
                        self.flow.host_part(n)?;
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => return Err("read"),
                }
            }
            if ready {
                ep.signal.pending.store(false, Release);
                ep.watcher.thread().unpark();
            }
        }
        if self.flow.used == SIZE {
            send(&self.host[..SIZE]);
            return Ok(false);
        }

        // The device forbids raw FF on TX. Only PORT_OPEN(0) appends it.
        let complete = self.flow.guest_part(&self.incoming)?;
        let close = self.incoming.last() == Some(&0xff);
        self.guest.extend_from_slice(&self.incoming);
        self.incoming.clear();
        if complete {
            if GPU_INPUT_FAILED.load(Acquire) {
                return Err("device");
            }
            let n = (&*ep.io).write(&self.guest).map_err(|_| "write")?;
            if n != self.guest.len() {
                return Err("short");
            }
            self.guest.clear();
        }
        Ok(close)
    }
}

impl HostService for GpuLab {
    fn take_inbound(&mut self, rx: &mut Vec<u8>) -> usize {
        let n = rx.len();
        if n > WIRE || !self.incoming.is_empty() {
            GPU_INPUT_FAILED.store(true, Release);
        } else if self.flow.turn != Turn::End {
            self.incoming.extend_from_slice(rx);
        }
        rx.clear();
        n
    }

    fn advance(&mut self, _: Instant, send: &mut dyn FnMut(&[u8])) {
        if self.flow.turn == Turn::End {
            return;
        }
        match self.step(send) {
            Ok(false) => (),
            Ok(true) => self.finish("control-close"),
            Err(reason) => {
                GPU_INPUT_FAILED.store(true, Release);
                self.finish(reason);
            }
        }
    }

    fn tx_posted(&mut self) {
        if !self.flow.posted() {
            GPU_INPUT_FAILED.store(true, Release);
        }
    }

    fn next_park(&self, _: Duration) -> Duration {
        if self.initial.is_some() {
            Duration::ZERO
        } else {
            Duration::MAX
        }
    }

    fn note_vm_pause(&mut self, _: Duration) {
        if self.flow.turn != Turn::End
            && (self.flow.turn != FIRST || !self.incoming.is_empty() || !self.guest.is_empty())
        {
            GPU_INPUT_FAILED.store(true, Release);
        }
    }

    fn guest_powered_off(&mut self) {
        self.finish("poweroff");
    }
}

impl Drop for GpuLab {
    fn drop(&mut self) {
        self.finish("teardown");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gated_and_legacy_turns() {
        for first in [Turn::Probe, Turn::Listen] {
            let mut flow = Flow::new(first);
            if flow.turn == Turn::Probe {
                let probe = [0xfe, 1].repeat(SIZE);
                assert_eq!(flow.guest_part(&probe[..63]), Ok(false));
                assert_eq!(flow.guest_part(&probe[63..]), Ok(true));
                assert_eq!(flow.turn, Turn::Ready);
                flow.host_part(1).unwrap();
                assert!(!flow.posted());
                flow.host_part(SIZE - 1).unwrap();
                assert_eq!(flow.guest_part(&[1]), Err("turn"));
                assert!(flow.posted());
            }
            assert_eq!(flow.turn, Turn::Listen);
            assert_eq!(flow.guest_part(&[0; SIZE]), Ok(true));
            assert_eq!(flow.turn, Turn::Stop);
            flow.host_part(SIZE).unwrap();
            assert!(flow.posted());
            assert!(!flow.posted());
            assert_eq!(flow.turn, Turn::Ack);
            assert_eq!(flow.guest_part(&[0; SIZE]), Ok(true));
            assert_eq!(flow.guest_part(&[0xff]), Ok(true));
        }
    }

    #[test]
    fn reject_wrong_direction_and_bad_boundaries() {
        let mut flow = Flow::new(Turn::Probe);
        assert_eq!(flow.host_part(SIZE), Err("turn"));
        assert_eq!(flow.guest_part(&[0xfe, 2]), Err("escape"));
        let mut flow = Flow::new(Turn::Ready);
        assert_eq!(flow.guest_part(&[0xff]), Err("early-close"));
        assert_eq!(flow.host_part(SIZE + 1), Err("extra"));
        let mut ack = [0xfe, 0].repeat(SIZE);
        ack.push(0xff);
        assert_eq!(Flow::new(Turn::Ack).guest_part(&ack), Ok(true));
        ack.push(0xff);
        assert_eq!(Flow::new(Turn::Ack).guest_part(&ack), Err("extra"));
    }
}
