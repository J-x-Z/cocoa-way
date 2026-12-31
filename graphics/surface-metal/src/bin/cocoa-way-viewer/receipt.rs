//! Optional run-virtio observation. No additional drawable callbacks, GPU work
//! or event-loop wakeups. Keep only the small Metal receipts, never textures.
mod marker;
#[cfg(feature = "panel-lab")]
mod native;

use cocoa_way_surface_metal::Presentation;
use std::{
    cell::Cell,
    ffi::OsString,
    io::{self, Write},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_PENDING: usize = 128;
const MAX_SAMPLES: usize = 65_536;

fn enabled(args: &[OsString]) -> bool {
    args == [
        "run-virtio",
        "--pointer",
        "--on-demand",
        "--presentation-receipt",
    ]
}

pub fn parse(args: &[OsString]) -> (&[OsString], Option<Report>) {
    let coast = args.last().is_some_and(|s| s == "--coast-marker");
    let base = &args[..args.len() - usize::from(coast)];
    if !enabled(base) {
        return (args, None);
    }
    let mut report = Report::default();
    report.stats.marker = coast.then(Box::default);
    (&base[..base.len() - 1], Some(report))
}

#[derive(Clone, Default)]
pub struct Counter(Arc<AtomicU64>);

impl Counter {
    // On the image thread, before AppKit dispatch. Excludes cursors, geometry
    // and unmaps, but includes popups and updates later retained or coalesced.
    pub fn received(&self) -> f64 {
        let rx = objc2_quartz_core::CACurrentMediaTime();
        self.0.fetch_add(1, Ordering::Relaxed);
        rx
    }
}

// One per successfully uploaded root in its own View. All presentations of
// that root serial share this record, including late callbacks after unmap.
pub struct Frame {
    serial: u64,
    rx: f64,
    marker: Option<u16>,
    #[cfg(feature = "game-session")]
    pixels: cocoa_way_core::Size,
    shown: Cell<bool>,
    sample: Cell<Option<usize>>,
}

impl Frame {
    #[cfg(test)]
    fn new(serial: u64, rx: f64, marker: Option<u16>) -> Rc<Self> {
        Self::root(serial, rx, marker, cocoa_way_core::Size { w: 0, h: 0 })
    }

    pub fn root(
        serial: u64,
        rx: f64,
        marker: Option<u16>,
        _pixels: cocoa_way_core::Size,
    ) -> Rc<Self> {
        Rc::new(Self {
            serial,
            rx,
            marker,
            #[cfg(feature = "game-session")]
            pixels: _pixels,
            shown: Cell::new(false),
            sample: Cell::new(None),
        })
    }
}

// One image worker timestamps updates before AppKit. Keep only the two
// largest arrival gaps, including updates later replaced in the latch.
#[cfg(feature = "game-session")]
#[derive(Default)]
struct Arrivals {
    last: f64,
    count: u64,
    worst: [(f64, u64, f64); 2],
}

#[cfg(feature = "game-session")]
impl Arrivals {
    fn note(&mut self, now: f64) {
        if !now.is_finite() || now <= self.last {
            return;
        }
        let gap = now - self.last;
        if self.count > 0 && gap > self.worst[1].0 {
            self.worst[1] = (gap, self.count, self.last);
            if gap > self.worst[0].0 {
                self.worst.swap(0, 1);
            }
        }
        self.last = now;
        self.count += 1;
    }
}

#[derive(Default)]
pub struct Report {
    pub counter: Counter,
    #[cfg(feature = "game-session")]
    arrivals: Arrivals,
    pending: Vec<(Presentation, Option<Rc<Frame>>)>,
    stats: Stats,
}

impl Report {
    #[cfg(feature = "panel-lab")]
    pub fn track_native(&mut self) {
        self.stats.native = Some(Box::default());
    }

    // Inspect once, before retain/coalescing or any Metal upload retries.
    pub fn observe(&mut self, update: &crate::Update) -> Option<u16> {
        #[cfg(feature = "game-session")]
        if let Some(rx) = update.received {
            self.arrivals.note(rx);
        }
        #[cfg(feature = "panel-lab")]
        if let Some(track) = &mut self.stats.native {
            let image = update.rx.image(update.commit.surface)?;
            if image.serial != update.commit.serial {
                return None;
            }
            return track.receive(image.desc, image.bytes(), image.serial, update.received?);
        }
        let marker = self.stats.marker.as_mut()?;
        let image = update.rx.image(update.commit.surface)?;
        if image.serial != update.commit.serial {
            return None;
        }
        marker.receive(image.desc, image.bytes(), update.received?)
    }

    pub fn submitted(
        &mut self,
        receipt: Presentation,
        source: Option<&Rc<Frame>>,
        _root: cocoa_way_core::Key,
    ) {
        #[cfg(feature = "game-session")]
        if source.is_some() && self.stats.root.get_or_insert(_root) != &_root {
            self.stats.mixed_roots = true;
        }
        self.stats.submitted += 1;
        self.collect();
        if self.pending.len() == MAX_PENDING {
            // Never stall or throttle presentation to make room for diagnostics.
            self.stats.overflow += 1;
            return;
        }
        let frame = source.filter(|f| f.serial == receipt.serial).cloned();
        self.pending.push((receipt, frame));
    }

    fn collect(&mut self) {
        self.pending.retain(|(receipt, frame)| {
            if receipt.is_pending() {
                return true;
            }
            // Requires a completed Metal command AND finite positive presentedTime.
            self.stats
                .returned(frame.as_deref(), receipt.presented_time());
            false
        });
    }

    pub fn emit(mut self) {
        let end = Instant::now() + Duration::from_millis(32);
        loop {
            self.collect();
            let left = end.saturating_duration_since(Instant::now());
            if self.pending.is_empty() || left.is_zero() {
                break;
            }
            std::thread::sleep(left.min(Duration::from_millis(1)));
        }
        #[cfg(feature = "game-session")]
        if self.arrivals.count >= 2 {
            let [(first, at, from), (second, other, next)] = self.arrivals.worst;
            let _ = writeln!(
                io::stdout().lock(),
                "CW_RX_GAP observed={} after={} ns={} next_after={} next_ns={} from_ns={} next_from_ns={}",
                self.arrivals.count,
                at,
                (first * 1e9).round() as u64,
                other,
                (second * 1e9).round() as u64,
                (from * 1e9).round() as u64,
                (next * 1e9).round() as u64
            );
        }
        let _ = self.write_lines(io::stdout().lock());
    }

    fn write_lines(mut self, mut out: impl Write) -> io::Result<()> {
        #[cfg(feature = "panel-lab")]
        if let Some(track) = self.stats.native.take() {
            track.write(&mut out)?;
        }
        if let Some(marker) = self.stats.marker.take() {
            writeln!(out, "{}", marker.json())?;
        }
        let line = self
            .stats
            .json(self.counter.0.load(Ordering::Relaxed), self.pending.len());
        writeln!(out, "{line}")
    }
}

#[derive(Default)]
struct Stats {
    marker: Option<Box<marker::Track>>,
    #[cfg(feature = "panel-lab")]
    native: Option<Box<native::Track>>,
    submitted: u64,
    nonzero: u64,
    unique: u64,
    overflow: u64,
    samples: Vec<u64>,
    #[cfg(feature = "game-session")]
    root: Option<cocoa_way_core::Key>,
    #[cfg(feature = "game-session")]
    mixed_roots: bool,
    #[cfg(feature = "game-session")]
    presented: Vec<u64>,
    truncated: bool,
}

impl Stats {
    fn returned(&mut self, frame: Option<&Frame>, time: Option<f64>) {
        let Some(time) = time.filter(|t| t.is_finite() && *t > 0.) else {
            return;
        };
        self.nonzero += 1;
        let Some(frame) = frame else { return };
        if !frame.shown.replace(true) {
            self.unique += 1;
            // The callback can trail a resize. Use the matched root image,
            // not the current window, drawable or logical guest size.
            #[cfg(feature = "game-session")]
            if self.unique == 1 && frame.pixels.valid() {
                println!(
                    "CW_RENDER_SIZE width={} height={}",
                    frame.pixels.w, frame.pixels.h
                );
            }
        }
        if !frame.rx.is_finite() || frame.rx <= 0. || time < frame.rx {
            return;
        }
        #[cfg(feature = "panel-lab")]
        if let (Some(track), Some(n)) = (&mut self.native, frame.marker) {
            track.presented(n, frame.serial, frame.rx, time);
        }
        if let (Some(marker), Some(n)) = (&mut self.marker, frame.marker) {
            marker.presented(n, frame.rx, time);
        }
        let Ok(delta) = Duration::try_from_secs_f64(time - frame.rx) else {
            return;
        };
        let Ok(ns) = u64::try_from(delta.as_nanos()) else {
            return;
        };
        #[cfg(feature = "game-session")]
        let stamp = Duration::try_from_secs_f64(time)
            .ok()
            .and_then(|t| u64::try_from(t.as_nanos()).ok())
            .unwrap_or(0);
        if let Some(i) = frame.sample.get() {
            // Completion order need not be presentation order.
            self.samples[i] = self.samples[i].min(ns);
            #[cfg(feature = "game-session")]
            {
                self.presented[i] = self.presented[i].min(stamp);
            }
        } else if self.samples.len() < MAX_SAMPLES {
            frame.sample.set(Some(self.samples.len()));
            self.samples.push(ns);
            #[cfg(feature = "game-session")]
            self.presented.push(stamp);
        } else {
            self.truncated = true;
        }
    }

    #[cfg(feature = "game-session")]
    fn cadence(&mut self, pending: usize) -> Option<String> {
        // Do not mix windows or present a partial trace as a whole run.
        if pending != 0
            || self.overflow != 0
            || self.truncated
            || self.mixed_roots
            || self.presented.len() as u64 != self.unique
        {
            return None;
        }
        let t = cocoa_way_core::cadence::Intervals::finish(&mut self.presented)?;
        Some(format!(
            concat!(
                r#""cadence_span_ns":{},"cadence_p50_ns":{},"cadence_p95_ns":{},"cadence_p99_ns":{},"#,
                r#""cadence_longest_ns":{},"cadence_slow_1_ns":{},"cadence_slow_01_ns":{},"#,
            ),
            t.span, t.p50, t.p95, t.p99, t.longest, t.slow_1, t.slow_01
        ))
    }

    fn json(mut self, received: u64, pending: usize) -> String {
        #[cfg(feature = "game-session")]
        let cadence = self.cadence(pending).unwrap_or_default();
        #[cfg(not(feature = "game-session"))]
        let cadence = "";
        self.samples.sort_unstable();
        let n = self.samples.len();
        let rank = |p: usize| {
            if n == 0 {
                "null".to_owned()
            } else {
                self.samples[(p * n).div_ceil(100) - 1].to_string()
            }
        };
        format!(
            concat!(
                r#"{{"event":"g2_app_presented","surface_frames":{},"mtl_submitted":{},"#,
                r#""presented_nonzero":{},"presented_missing":{},"unique_presented":{},"#,
                r#""receipt_pending":{},"receipt_overflow":{},"rx_to_presented_samples":{},"#,
                r#"{}"rx_to_presented_truncated":{},"rx_to_presented_p50_ns":{},"#,
                r#""rx_to_presented_p95_ns":{},"rx_to_presented_p99_ns":{}}}"#
            ),
            received,
            self.submitted,
            self.nonzero,
            self.submitted - self.nonzero,
            self.unique,
            pending,
            self.overflow,
            n,
            cadence,
            self.truncated,
            rank(50),
            rank(95),
            rank(99)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_explicit_interactive_invocation_is_observed() {
        let accepts = |args: &str| {
            enabled(
                &args
                    .split_whitespace()
                    .map(OsString::from)
                    .collect::<Vec<_>>(),
            )
        };
        let run = "run-virtio --pointer --on-demand";
        assert!(!accepts(run));
        assert!(accepts(&format!("{run} --presentation-receipt")));
        for args in [
            "run-fds --pointer --on-demand --presentation-receipt",
            "--check-game-one --pointer --on-demand --presentation-receipt",
            "run-virtio --pointer --presentation-receipt --on-demand",
            "run-virtio --pointer --on-demand --presentation-receipt --presentation-receipt",
        ] {
            assert!(!accepts(args));
        }
    }

    #[test]
    fn marker_is_a_final_opt_in_and_prints_one_line_before_the_receipt() {
        let base = "run-virtio --pointer --on-demand";
        let flags = "--presentation-receipt --coast-marker";
        let args = |s: &str| s.split_whitespace().map(OsString::from).collect::<Vec<_>>();
        for bad in [
            format!("{base} --coast-marker"),
            format!("{base} --coast-marker --presentation-receipt"),
            format!("{base} {flags} --coast-marker"),
            format!("run-fds --pointer --on-demand {flags}"),
            format!("--check-game-one --pointer --on-demand {flags}"),
        ] {
            let invalid = args(&bad);
            let (rest, report) = parse(&invalid);
            assert_eq!(rest, invalid);
            assert!(report.is_none());
        }
        let output = |suffix: &str| {
            let argv = args(&format!("{base} {suffix}"));
            let (rest, report) = parse(&argv);
            assert_eq!(rest, args(base));
            let mut bytes = Vec::new();
            report.unwrap().write_lines(&mut bytes).unwrap();
            String::from_utf8(bytes).unwrap()
        };
        let plain = output("--presentation-receipt");
        assert_eq!(plain.lines().count(), 1);
        assert!(plain.starts_with(r#"{"event":"g2_app_presented","#));
        let empty = r#"{"event":"g2_app_marker","marker_v":1,"matched":0,"shown":""}"#;
        assert_eq!(output(flags), format!("{empty}\n{plain}"));
    }

    #[test]
    fn no_presented_time_means_no_samples_or_implicit_success() {
        let mut stats = Stats {
            submitted: 7,
            overflow: 1,
            ..Stats::default()
        };
        let frame = Frame::new(1, 10., None);
        for time in [
            None,
            Some(0.),
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(-1.),
        ] {
            stats.returned(Some(&frame), time);
        }
        assert_eq!(
            stats.json(11, 1),
            concat!(
                r#"{"event":"g2_app_presented","surface_frames":11,"mtl_submitted":7,"#,
                r#""presented_nonzero":0,"presented_missing":7,"unique_presented":0,"#,
                r#""receipt_pending":1,"receipt_overflow":1,"rx_to_presented_samples":0,"#,
                r#""rx_to_presented_truncated":false,"rx_to_presented_p50_ns":null,"#,
                r#""rx_to_presented_p95_ns":null,"rx_to_presented_p99_ns":null}"#,
            )
        );
    }

    #[test]
    fn redraws_share_the_earliest_display_but_not_other_windows() {
        let mut stats = Stats::default();
        let a = Frame::new(9, 1., None);
        let b = Frame::new(9, 2., None);
        stats.returned(Some(&a), Some(1.050));
        stats.returned(Some(&b), Some(2.020));
        stats.returned(Some(&a), Some(1.010));
        stats.returned(Some(&a), Some(1.100));
        stats.returned(Some(&Frame::new(10, 5., None)), Some(4.));
        stats.returned(None, Some(8.));
        assert_eq!((stats.nonzero, stats.unique), (6, 3));
        assert_eq!(stats.samples, [10_000_000, 20_000_000]);
    }

    #[cfg(feature = "game-session")]
    #[test]
    fn arrival_gaps_exclude_the_initial_clock_and_count_before_coalescing() {
        let mut arrivals = Arrivals::default();
        for rx in [6700.0, 6700.25, f64::NAN, 6702., 6701., 6705., 6705.5] {
            arrivals.note(rx);
        }
        assert_eq!(arrivals.count, 5);
        assert_eq!(arrivals.worst, [(3., 3, 6702.), (1.75, 2, 6700.25)]);
    }

    #[cfg(feature = "game-session")]
    #[test]
    fn cadence_is_single_root_ordered_and_uses_the_first_display_per_source() {
        let mut stats = Stats::default();
        let a = Frame::new(1, 1., None);
        stats.returned(Some(&a), Some(1.050));
        stats.returned(Some(&Frame::new(2, 1., None)), Some(1.020));
        stats.returned(Some(&a), Some(1.010));
        assert!(stats.cadence(1).is_none());
        stats.mixed_roots = true;
        assert!(stats.cadence(0).is_none());
        stats.mixed_roots = false;
        let fields = stats.cadence(0).unwrap();
        // The launcher's event journal rejects nested and duplicate fields.
        assert!(!fields.contains(['{', '}']));
        assert_eq!(fields.matches("\":").count(), 7);
        assert!(fields.contains(r#""cadence_span_ns":10000000,"cadence_p50_ns":10000000"#));
    }

    #[test]
    fn flat_line_uses_integer_nearest_ranks_and_bounded_storage() {
        let mut stats = Stats {
            submitted: u64::MAX,
            ..Stats::default()
        };
        for serial in (1..=100).rev() {
            stats.returned(
                Some(&Frame::new(serial, 1., None)),
                Some(1. + serial as f64 / 1000.),
            );
        }
        let line = stats.json(u64::MAX, 0);
        assert!(line.len() < 4096 && !line.contains('\n'));
        assert!(line.ends_with(concat!(
            r#""rx_to_presented_p50_ns":50000000,"rx_to_presented_p95_ns":95000000,"#,
            r#""rx_to_presented_p99_ns":99000000}"#,
        )));
        let mut full = Stats {
            samples: vec![1; MAX_SAMPLES],
            ..Stats::default()
        };
        full.returned(Some(&Frame::new(1, 1., None)), Some(2.));
        assert!(full.truncated && full.samples.len() == MAX_SAMPLES);
    }
}
