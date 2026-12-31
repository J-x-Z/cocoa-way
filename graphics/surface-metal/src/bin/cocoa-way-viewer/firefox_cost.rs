//! Private replay only. Take boundary snapshots, never a polling sample.
//! Throughput ends at the latest image inspected by the UI; bytes include
//! CWT1 headers, not the separate input, cursor, or physical transport.
use crate::Update;
use std::{
    io,
    mem::MaybeUninit,
    time::{Duration, Instant},
};

const SETTLE: Duration = Duration::from_millis(500);
const QUIET: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Default)]
struct Traffic {
    images: u64,
    control: u64,
    pixels: u64,
}

struct Sample {
    start: Instant,
    cpu: libc::rusage,
    task: libc::rusage_info_v4,
    traffic: Traffic,
}

impl Sample {
    fn read(traffic: Traffic) -> io::Result<Self> {
        let start = Instant::now();
        let mut cpu = MaybeUninit::zeroed();
        let mut task = MaybeUninit::<libc::rusage_info_v4>::zeroed();
        // Darwin selects the destination layout by flavor. Pass the storage,
        // not a pointer to a pointer despite the opaque C typedef.
        unsafe {
            if libc::getrusage(libc::RUSAGE_SELF, cpu.as_mut_ptr()) != 0
                || libc::proc_pid_rusage(
                    libc::getpid(),
                    libc::RUSAGE_INFO_V4,
                    task.as_mut_ptr().cast(),
                ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                start,
                cpu: cpu.assume_init(),
                task: task.assume_init(),
                traffic,
            })
        }
    }

    fn finish(self, name: &str, traffic: Traffic) -> io::Result<()> {
        let end = Self::read(traffic)?;
        let micros = |v: libc::timeval| v.tv_sec * 1_000_000 + i64::from(v.tv_usec);
        let metrics = [
            (micros(end.cpu.ru_utime), micros(self.cpu.ru_utime)),
            (micros(end.cpu.ru_stime), micros(self.cpu.ru_stime)),
            (end.cpu.ru_nvcsw, self.cpu.ru_nvcsw),
            (end.cpu.ru_nivcsw, self.cpu.ru_nivcsw),
        ];
        let mut totals = Vec::with_capacity(12);
        totals.push((end.start - self.start).as_nanos().to_string());
        for (after, before) in metrics {
            if before < 0 || after < before {
                return Err(io::Error::other("invalid CPU accounting"));
            }
            totals.push((after - before).to_string());
        }
        for (after, before) in [
            (end.task.ri_pkg_idle_wkups, self.task.ri_pkg_idle_wkups),
            (end.task.ri_interrupt_wkups, self.task.ri_interrupt_wkups),
            (traffic.images, self.traffic.images),
            (traffic.control, self.traffic.control),
            (traffic.pixels, self.traffic.pixels),
        ] {
            totals.push(
                after
                    .checked_sub(before)
                    .ok_or_else(|| io::Error::other("counter regressed"))?
                    .to_string(),
            );
        }
        totals.push(end.task.ri_resident_size.to_string());
        totals.push(end.task.ri_phys_footprint.to_string());
        println!("CW_FIREFOX_COST {name} {}", totals.join(" "));
        Ok(())
    }
}

pub struct Replay {
    opened: f64,
    traffic: Traffic,
    active: Option<Sample>,
    idle: Option<Sample>,
    done: bool,
}

impl Replay {
    pub fn new() -> Self {
        Self {
            opened: objc2_quartz_core::CACurrentMediaTime(),
            traffic: Traffic::default(),
            active: None,
            idle: None,
            done: false,
        }
    }

    pub fn image(&mut self, frame: &Update) {
        self.traffic.images += 1;
        (self.traffic.control, self.traffic.pixels) = frame.wire_rx;
    }

    pub fn page(&self, shown: f64) {
        println!("CW_FIREFOX_PAGE_NS {:.0}", (shown - self.opened) * 1e9);
    }

    pub fn begin(&mut self) -> io::Result<()> {
        self.active = Some(Sample::read(self.traffic)?);
        Ok(())
    }

    pub fn after_keys(&mut self) -> io::Result<Instant> {
        self.active
            .take()
            .ok_or_else(|| io::Error::other("missing key costs"))?
            .finish("keys", self.traffic)?;
        Ok(Instant::now() + SETTLE)
    }

    pub fn deadline(&mut self) -> io::Result<Option<Instant>> {
        if let Some(sample) = self.idle.take() {
            sample.finish("quiet", self.traffic)?;
            self.done = true;
            Ok(None)
        } else {
            self.idle = Some(Sample::read(self.traffic)?);
            Ok(Some(Instant::now() + QUIET))
        }
    }

    pub fn done(&self) -> bool {
        self.done
    }
}
