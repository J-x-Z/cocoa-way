//! First positive presentation per distinct root frame, on one host clock.
//! No allocations or per-frame sorting. The storage can be reused after finish.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Intervals {
    pub span: u64,
    pub p50: u64,
    pub p95: u64,
    pub p99: u64,
    pub longest: u64,
    // Sums of the slowest ceil(n/100) and ceil(n/1000) intervals.
    // Zero denotes too few observations, not a zero-length interval.
    pub slow_1: u64,
    pub slow_01: u64,
}

impl Intervals {
    /// Consumes the timestamps in place. Completion order may differ from
    /// presentation order; a tie is not evidence of two distinct refreshes.
    pub fn finish(times: &mut [u64]) -> Option<Self> {
        if !(2..=65_536).contains(&times.len()) {
            return None;
        }
        times.sort_unstable();
        let n = times.len() - 1;
        let span = times[n] - times[0];
        if times[0] == 0 {
            return None;
        }
        for i in 0..n {
            times[i] = times[i + 1] - times[i];
        }
        let gaps = &mut times[..n];
        gaps.sort_unstable();
        if gaps[0] == 0 {
            return None;
        }
        let rank = |p: usize| gaps[(n * p).div_ceil(100) - 1];
        let tail = |min| {
            if n >= min {
                gaps[n - n.div_ceil(min)..].iter().sum()
            } else {
                0
            }
        };
        Some(Self {
            span,
            p50: rank(50),
            p95: rank(95),
            p99: rank(99),
            longest: gaps[n - 1],
            slow_1: tail(100),
            slow_01: tail(1000),
        })
    }
}
