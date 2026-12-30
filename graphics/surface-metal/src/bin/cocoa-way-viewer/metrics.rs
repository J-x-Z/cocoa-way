//! Opt-in, local VM worker counters. No event contents, guest IDs or pixels.
//! The last 256 successful seat messages measure writer dequeue to ACK only.
use std::{
    io,
    os::{fd::FromRawFd, unix::net::UnixDatagram},
    time::Instant,
};

pub const CREDIT: usize = 32;
const SAMPLES: usize = 256;

pub enum Applied {
    Upload(usize),
    #[cfg(feature = "late-latch")]
    Deferred,
    Retain,
    Abandon,
}

#[derive(Clone, Copy, Default)]
pub struct Traffic {
    pub seen: u64,
    pub wire_rx: (u64, u64),
    updates: u64,
    retained: u64,
    uploads: u64,
    staged: u64,
}

impl Traffic {
    pub fn apply(&mut self, result: Applied) {
        self.updates += 1;
        match result {
            Applied::Upload(bytes) => {
                self.uploads += 1;
                self.staged = self.staged.saturating_add(bytes as u64);
            }
            Applied::Retain => self.retained += 1,
            #[cfg(feature = "late-latch")]
            Applied::Deferred => {}
            Applied::Abandon => {}
        }
    }
}

pub struct Input {
    pending: [Option<Instant>; CREDIT],
    accepted: usize,
    head: usize,
    recent: [u64; SAMPLES],
}

impl Default for Input {
    fn default() -> Self {
        Self {
            pending: [None; CREDIT],
            accepted: 0,
            head: 0,
            recent: [0; SAMPLES],
        }
    }
}

impl Input {
    // The ordered lane permits at most CREDIT outstanding serials.
    pub fn begin(&mut self, serial: u64, seat: bool) {
        self.pending[serial as usize % CREDIT] = seat.then(Instant::now);
    }

    pub fn answer(&mut self, serial: u64, accepted: bool) {
        if let Some(start) = self.pending[serial as usize % CREDIT].take()
            && accepted
        {
            self.record(start.elapsed().as_micros().min(u64::MAX as u128) as u64);
        }
    }

    fn record(&mut self, us: u64) {
        self.recent[self.head] = us;
        self.head = (self.head + 1) % SAMPLES;
        self.accepted = SAMPLES.min(self.accepted + 1);
    }

    pub fn snapshot(&self) -> Samples {
        Samples(self.accepted, self.recent)
    }
}

pub struct Samples(usize, [u64; SAMPLES]);
impl Samples {
    fn summary(mut self) -> [u64; 4] {
        let Self(n, ref mut values) = self;
        if n == 0 {
            return [0; 4];
        }
        values[..n].sort_unstable();
        let rank = |p: usize| values[(n * p).div_ceil(100) - 1];
        [n as u64, rank(50), rank(95), rank(99)]
    }
}

pub struct Outlet(UnixDatagram);
impl Outlet {
    pub fn inherit() -> io::Result<Self> {
        // SAFETY: the matched worker passes sole ownership of fd 8 only
        // with --metrics. It is never one of the guest channels (3..7).
        let mut kind: libc::c_int = 0;
        let mut size = std::mem::size_of_val(&kind) as libc::socklen_t;
        if unsafe {
            libc::getsockopt(
                8,
                libc::SOL_SOCKET,
                libc::SO_TYPE,
                (&raw mut kind).cast(),
                &mut size,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        if kind != libc::SOCK_DGRAM {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: fd 8 is the owned socket described above.
        let sock = unsafe { UnixDatagram::from_raw_fd(8) };
        if !sock.local_addr()?.is_unnamed() || !sock.peer_addr()?.is_unnamed() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        sock.set_nonblocking(true)?;
        Ok(Self(sock))
    }

    pub fn send(&self, done: bool, t: Traffic, counts: [u64; 3], samples: Samples) {
        let [sent, acked, rejected] = counts;
        let [n, p50, p95, p99] = samples.summary();
        let words = [
            1,
            u64::from(done),
            t.updates,
            t.retained,
            t.uploads,
            t.staged,
            t.wire_rx.0,
            t.wire_rx.1,
            sent,
            acked,
            rejected,
            n,
            p50,
            p95,
            p99,
        ];
        // One atomic, best-effort datagram. The viewer never waits for the owner.
        let _ = self.0.send(words.map(u64::to_le_bytes).as_flattened());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_sample_window_counts_only_successful_seat_packets() {
        let mut i = Input::default();
        i.begin(1, true);
        i.answer(1, false);
        i.begin(2, false);
        i.answer(2, true);
        assert_eq!(i.snapshot().summary(), [0; 4]);
        for s in 3..3 + CREDIT as u64 {
            i.begin(s, true);
        }
        for s in 3..3 + CREDIT as u64 {
            i.answer(s, true);
        }
        assert_eq!(i.accepted, CREDIT);
        for us in 1..=300 {
            i.record(us);
        }
        assert_eq!(i.snapshot().summary(), [256, 172, 288, 298]);
    }

    #[test]
    fn status_is_one_fixed_datagram_even_without_input() {
        let (a, b) = UnixDatagram::pair().unwrap();
        let mut t = Traffic::default();
        t.apply(Applied::Retain);
        t.apply(Applied::Upload(1234));
        t.apply(Applied::Abandon);
        t.wire_rx = (900, 1200);
        Outlet(a).send(true, t, [4, 3, 1], Input::default().snapshot());
        let mut data = [0; 121];
        assert_eq!(b.recv(&mut data).unwrap(), 120);
        assert_eq!(
            data[..120]
                .as_chunks::<8>()
                .0
                .iter()
                .map(|u| u64::from_le_bytes(*u))
                .collect::<Vec<_>>(),
            [1, 1, 3, 1, 1, 1234, 900, 1200, 4, 3, 1, 0, 0, 0, 0]
        );
    }
}
