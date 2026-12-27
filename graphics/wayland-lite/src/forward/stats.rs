//! Optional, guest-local stage times. No per-frame logging or key/pixel data.
use std::{
    io,
    sync::{Arc, Mutex},
    time::Instant,
};

const STAGES: [&str; 5] = ["read", "compare", "queue", "pack", "transfer"];
const LIMIT: usize = 4096;

pub(super) enum Stage {
    Read,
    Compare,
    Queue,
    Pack,
    Transfer,
}

#[derive(Clone, Default)]
pub struct CaptureStats {
    times: Arc<[Mutex<Vec<u64>>; STAGES.len()]>,
    #[cfg(feature = "app-slot")]
    bytes: Arc<std::sync::atomic::AtomicU64>,
}

impl CaptureStats {
    pub(super) fn record(&self, stage: Stage, nanos: u64) {
        let mut samples = self.times[stage as usize].lock().unwrap();
        if samples.len() < LIMIT {
            samples.push(nanos);
        }
    }

    #[cfg(feature = "app-slot")]
    pub(super) fn transferred(&self, len: usize) {
        self.bytes
            .fetch_add(len as u64, std::sync::atomic::Ordering::Relaxed);
    }

    /// Up to the first 4096 samples of each stage. Call after joining the worker.
    pub fn write(&self, mut output: impl io::Write) -> io::Result<()> {
        #[cfg(feature = "app-slot")]
        writeln!(
            output,
            "CW_SHM_PAYLOAD {}",
            self.bytes.load(std::sync::atomic::Ordering::Relaxed)
        )?;
        for (name, data) in STAGES.iter().zip(self.times.iter()) {
            let mut times = data.lock().unwrap().clone();
            let count = times.len();
            if count == 0 {
                continue;
            }
            #[cfg(feature = "app-slot")]
            if *name == "transfer" {
                // Bounded lab trace, emitted after shutdown. Preserve order for
                // cold vs steady-state analysis and pooling across trials.
                for (block, chunk) in times.chunks(16).enumerate() {
                    let line = chunk
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(" ");
                    writeln!(output, "CW_SHM_TRANSFER_NS {block} {line}")?;
                }
            }
            times.sort_unstable();
            let pct = |p: usize| times[(p * count).div_ceil(100) - 1];
            writeln!(
                output,
                "CW_SHM_STAGE {name} {count} {} {} {} {} {}",
                times.iter().copied().map(u128::from).sum::<u128>(),
                pct(50),
                pct(95),
                pct(99),
                pct(100)
            )?;
        }
        Ok(())
    }
}

pub(super) fn elapsed(t: Instant) -> u64 {
    t.elapsed().as_nanos().min(u64::MAX as u128) as u64
}
