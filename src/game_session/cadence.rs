//! Statistics over *observed* presentation times, never submit counts.
//! A partial or missing optional trace must not turn a successful run into a failure.
use cocoa_way_core::cadence::Intervals;
use serde::Serialize;
use serde_json::Value;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Rate {
    pub frames: u64,
    pub span_ns: u64,
    pub average_millifps: u64,
    pub low_1pct_millifps: Option<u64>,
    pub gap_p50_ns: u64,
    pub gap_p95_ns: u64,
    pub gap_p99_ns: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_01pct_millifps: Option<u64>,
    pub longest_gap_ns: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longest_gap_endpoints: Option<GapEndpoints>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Cadence {
    pub observed: Rate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scripted_play: Option<Rate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_fire_gap_ns: Option<u64>,
}

fn rank(sorted: &[u64], pct: usize) -> u64 {
    sorted[(sorted.len() * pct).div_ceil(100) - 1]
}

fn rate(mut times: Vec<u64>) -> Option<Rate> {
    let gaps = Intervals::finish(&mut times)?;
    Rate::from_intervals(times.len() as u64, gaps)
}

impl Rate {
    pub(super) fn from_intervals(frames: u64, gaps: Intervals) -> Option<Self> {
        fn millifps(n: u64, span: u64) -> u64 {
            (n * 1_000_000_000_000 + span / 2) / span
        }
        if !(2..=65_536).contains(&frames) {
            return None;
        }
        let n = frames - 1;
        // The viewer sends only aggregate durations, never a raw frame trace.
        let valid_tail = |div, total| {
            if n < div {
                total == 0
            } else {
                total >= gaps.longest
                    && total <= gaps.span
                    && total <= gaps.longest.saturating_mul(n.div_ceil(div))
                    && millifps(n.div_ceil(div), total) <= millifps(n, gaps.span)
            }
        };
        if gaps.span < n
            || gaps.p50 == 0
            || gaps.p50 > gaps.p95
            || gaps.p95 > gaps.p99
            || gaps.p99 > gaps.longest
            || gaps.longest > gaps.span
            || gaps.span > gaps.longest.saturating_mul(n)
            || !valid_tail(100, gaps.slow_1)
            || !valid_tail(1000, gaps.slow_01)
            || gaps.slow_01 > gaps.slow_1
        {
            return None;
        }
        Some(Self {
            frames,
            span_ns: gaps.span,
            average_millifps: millifps(n, gaps.span),
            low_1pct_millifps: (n >= 100).then(|| millifps(n.div_ceil(100), gaps.slow_1)),
            low_01pct_millifps: (n >= 1000).then(|| millifps(n.div_ceil(1000), gaps.slow_01)),
            gap_p50_ns: gaps.p50,
            gap_p95_ns: gaps.p95,
            gap_p99_ns: gaps.p99,
            longest_gap_ns: gaps.longest,
            longest_gap_endpoints: None,
        })
    }
}

/// A gap has two endpoints on the same host clock. Presentation spacing
/// equals RX spacing plus the change in RX-to-presentation residence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct GapEndpoints {
    pub previous_frame: u64,
    pub next_frame: u64,
    pub rx_interval_ns: u64,
    pub previous_rx_to_presented_ns: u64,
    pub next_rx_to_presented_ns: u64,
}

fn measured_rate(rows: &[(u64, u64, u64)]) -> Option<Rate> {
    let mut stats = rate(rows.iter().map(|v| v.2).collect())?;
    // Keep the cadence but omit attribution when display and source order
    // disagree. Do not treat coalesced frames as consecutive source frames.
    if rows.windows(2).all(|p| p[0].2 < p[1].2) {
        let pair = rows
            .windows(2)
            .find(|p| p[1].2 - p[0].2 == stats.longest_gap_ns)?;
        let (a, b) = (pair[0], pair[1]);
        if a.0.checked_add(1) == Some(b.0) {
            stats.longest_gap_endpoints = Some(GapEndpoints {
                previous_frame: a.0,
                next_frame: b.0,
                rx_interval_ns: b.1.checked_sub(a.1)?,
                previous_rx_to_presented_ns: a.2.checked_sub(a.1)?,
                next_rx_to_presented_ns: b.2.checked_sub(b.1)?,
            });
        }
    }
    Some(stats)
}

fn number(s: &str) -> Option<u64> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn nanos(value: &str) -> Option<u64> {
    let (sec, ns) = value.split_once('.')?;
    if ns.len() != 9 || !ns.bytes().chain(sec.bytes()).all(|v| v.is_ascii_digit()) {
        return None;
    }
    sec.parse::<u64>()
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_add(ns.parse().ok()?)
}

const STEPS: [&str; 18] = [
    "enter", "hit", "lock", "before+", "before-", "w+", "w-", "after+", "after-", "right", "right",
    "turn+", "turn-", "fire+", "fire-", "unlock", "quit+", "quit-",
];

// First 15 operations match the short script. The twelve legs are bounded
// by the first movement key-down and the final movement key-up.
fn sustain_step(i: usize) -> Option<&'static str> {
    match i {
        0..=14 => Some(STEPS[i]),
        15..=86 => {
            let (down, up) = match b"wdsawdsawdas"[(i - 15) / 6] {
                b'w' => ("w+", "w-"),
                b'd' => ("d+", "d-"),
                b's' => ("s+", "s-"),
                _ => ("a+", "a-"),
            };
            Some([down, "right", "fire+", "right", "fire-", up][(i - 15) % 6])
        }
        87..=91 => Some(["finish+", "finish-", "unlock", "quit+", "quit-"][i - 87]),
        _ => None,
    }
}

fn sustained_wire(op: &str) -> Option<(&'static str, String)> {
    match op {
        "enter" => Some(("focus", "1 0".into())),
        "lock" => Some(("lock", "1 0".into())),
        "unlock" => Some(("lock", "0 0".into())),
        "right" => Some(("pair", "40960 0 76800 0".into())),
        "fire+" => Some(("button", "272 1".into())),
        "fire-" => Some(("button", "272 0".into())),
        _ => {
            let code = match op.strip_suffix('+').or_else(|| op.strip_suffix('-'))? {
                "w" => 17,
                "a" => 30,
                "s" => 31,
                "d" => 32,
                "before" => 64,
                "after" => 65,
                "turn" => 66,
                "finish" => 67,
                "quit" => 68,
                _ => return None,
            };
            Some(("key", format!("{code} {}", u8::from(op.ends_with('+')))))
        }
    }
}

fn parse(trace: &str, end: &Value, qa: bool) -> Option<Cadence> {
    let sustain = qa && end["input"]["sent"] == 92;
    let count = if sustain { 92 } else { STEPS.len() };
    let p = &end["presentation"];
    let n = p["rx_to_presented_samples"].as_u64()?;
    if !(2..=65536).contains(&n)
        || p["unique_presented"] != n
        || p["presented_nonzero"] != n
        || p["rx_to_presented_truncated"] != false
        || p["receipt_pending"] != 0
        || p["receipt_overflow"] != 0
        || (qa && end["qa_show_rows"] != n)
    {
        return None;
    }
    let mut rows = Vec::with_capacity(n as usize);
    let mut marks = Vec::new();
    let mut surface = None;
    let mut confirmed = false;
    let mut wires = 0;
    let mut ended = false;
    let frame_count = p["surface_frames"].as_u64()?;
    if frame_count < n
        || p["mtl_submitted"].as_u64()? != n.checked_add(p["presented_missing"].as_u64()?)?
    {
        return None;
    }
    for line in trace.lines() {
        if line.starts_with("CW_READY_SHOW") {
            let mut f = line.strip_prefix("CW_READY_SHOW ")?.split(' ');
            let id = number(f.next()?)?;
            let rx = nanos(f.next()?)?;
            let presented = nanos(f.next()?)?;
            if rows.len() >= n as usize
                || id == 0
                || rx == 0
                || presented <= rx
                || f.next().is_some()
            {
                return None;
            }
            rows.push((id, rx, presented));
        } else if qa && line.starts_with("CW_READY_STEP") {
            let mut f = line.strip_prefix("CW_READY_STEP ")?.split(' ');
            let step = f.next()?.parse::<usize>().ok()?;
            let op = f.next()?;
            let pair = (number(f.next()?)?, number(f.next()?)?);
            let mark = number(f.next()?)?;
            if ended
                || marks.len() != wires
                || pair.0 == 0
                || pair.1 == 0
                || step != marks.len() + 1
                || Some(op)
                    != if sustain {
                        sustain_step(marks.len())
                    } else {
                        STEPS.get(marks.len()).copied()
                    }
                || *surface.get_or_insert(pair) != pair
                || mark == 0
                || marks.last().is_some_and(|&prev| mark < prev)
                || f.count() != 4
            {
                return None;
            }
            marks.push(mark);
        } else if qa && line.starts_with("CW_READY_WIRE") {
            let mut f = line.strip_prefix("CW_READY_WIRE ")?.split(' ');
            let id = f.next()?.parse::<usize>().ok()?;
            let kind = f.next()?;
            if id != wires + 1
                || id != marks.len()
                || Some((number(f.next()?)?, number(f.next()?)?)) != surface
            {
                return None;
            }
            if sustain {
                // Hit coordinates depend on the window, all other payloads are fixed.
                let op = sustain_step(wires)?;
                if op == "hit" {
                    if kind != "hit"
                        || number(f.next()?)? == 0
                        || number(f.next()?)? == 0
                        || f.next().is_some()
                    {
                        return None;
                    }
                } else {
                    let (expected, payload) = sustained_wire(op)?;
                    if kind != expected || !f.eq(payload.split(' ')) {
                        return None;
                    }
                }
            } else if f.count() < 2 {
                return None;
            }
            wires = id;
        } else if qa && line.starts_with("CW_READY_END") {
            if ended
                || wires != count
                || line != format!("CW_READY_END {count} {frame_count} {count} {count}")
            {
                return None;
            }
            ended = true;
        } else if line.starts_with("{\"event\":\"g2_app_presented\"") {
            let mut summary = serde_json::from_str::<Value>(line).ok()?;
            summary.as_object_mut()?.remove("event")?;
            if confirmed || &summary != p {
                return None;
            }
            confirmed = true;
        }
    }
    if !confirmed || rows.len() != n as usize {
        return None;
    }
    rows.sort_unstable_by_key(|v| v.0);
    if rows.windows(2).any(|p| p[0].0 == p[1].0 || p[0].1 > p[1].1) {
        return None;
    }
    let mut delays: Vec<_> = rows.iter().map(|&(_, rx, ts)| ts - rx).collect();
    delays.sort_unstable();
    for q in [50, 95, 99] {
        // Both timestamps are independently printed to nine fractional digits.
        if rank(&delays, q).abs_diff(p[format!("rx_to_presented_p{q}_ns")].as_u64()?) > 1 {
            return None;
        }
    }
    let observed = measured_rate(&rows)?;
    let window = |start: usize, stop: usize| {
        // Marks refer to the last source frame before dispatch, not a presentation timestamp.
        let from = rows.partition_point(|r| r.0 <= marks[start]);
        let to = rows.partition_point(|r| r.0 <= marks[stop]);
        measured_rate(rows.get(from..to)?)
    };
    let scripted_play = if qa {
        let (start, stop) = if sustain { (15, 86) } else { (3, 15) };
        if !ended
            || marks.len() != count
            || marks[start] >= marks[stop]
            || end["post_turn_presentations"]
                != rows.iter().filter(|row| row.0 > marks[10]).count() as u64
        {
            return None;
        }
        window(start, stop)
    } else {
        None
    };
    Some(Cadence {
        observed,
        scripted_play,
        first_fire_gap_ns: if sustain {
            window(13, 14).map(|r| r.longest_gap_ns)
        } else {
            None
        },
    })
}

pub(super) fn from_run(dir: &Path, end: &Value, qa: bool) -> Option<Cadence> {
    const LIMIT: u64 = 24 << 20;
    let path = dir.join("events.log");
    if path.canonicalize().ok()? != path {
        return None;
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.len() > LIMIT
        || meta.mode() & 0o7022 != 0
        || meta.uid() != unsafe { libc::geteuid() }
    {
        return None;
    }
    let mut text = String::with_capacity(meta.len() as usize);
    (&file)
        .take(meta.len() + 1)
        .read_to_string(&mut text)
        .ok()?;
    let after = file.metadata().ok()?;
    if text.len() as u64 != meta.len()
        || meta.modified().ok()? != after.modified().ok()?
        || after.len() != meta.len()
        || after.nlink() != 1
    {
        return None;
    }
    parse(&text, end, qa)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn uses_intervals_and_mean_of_slowest_tail_not_a_frame_count() {
        assert!(rate(vec![1, 1, 9]).is_none());
        assert!(rate(vec![0, 1]).is_none());
        let short = rate(vec![41_000_000, 1_000_000, 21_000_000]).unwrap();
        assert_eq!(short.average_millifps, 50_000);
        assert_eq!(short.low_1pct_millifps, None);
        let mut times: Vec<_> = (1..=100).map(|i| i * 10_000_000).collect();
        times.extend([1_030_000_000, 1_100_000_000]);
        let long = rate(times).unwrap();
        assert_eq!(long.frames, 102);
        assert_eq!(long.gap_p99_ns, 30_000_000);
        assert_eq!(long.average_millifps, 92_661);
        assert_eq!(long.low_1pct_millifps, Some(20_000));
        assert_eq!(long.longest_gap_ns, 70_000_000);
    }

    #[test]
    fn explains_long_frames_only_with_adjacent_ordered_endpoints() {
        let pair = [
            (1422, 86_033_750, 100_402_042),
            (1423, 150_264_250, 167_093_167),
        ];
        let stats = measured_rate(&pair).unwrap();
        let g = stats.longest_gap_endpoints.unwrap();
        assert_eq!(g.rx_interval_ns, 64_230_500);
        assert_eq!(stats.longest_gap_ns, 66_691_125);
        assert_eq!(
            g.rx_interval_ns + g.next_rx_to_presented_ns,
            stats.longest_gap_ns + g.previous_rx_to_presented_ns
        );
        for trace in [[(1, 10, 24), (3, 20, 28)], [(1, 10, 31), (2, 20, 28)]] {
            let r = measured_rate(&trace).unwrap();
            assert!(r.longest_gap_endpoints.is_none());
            assert!(
                serde_json::to_value(r)
                    .unwrap()
                    .get("longest_gap_endpoints")
                    .is_none()
            );
        }
        let improved = measured_rate(&[(4, 10, 24), (5, 25, 26)]).unwrap();
        assert_eq!(improved.longest_gap_ns, 2);
        assert_eq!(improved.longest_gap_endpoints.unwrap().rx_interval_ns, 15);
    }

    fn sample() -> (String, Value) {
        let summary = json!({
            "rx_to_presented_samples":4,"unique_presented":4,"presented_nonzero":4,
            "rx_to_presented_truncated":false,"receipt_pending":0,"receipt_overflow":0,
            "rx_to_presented_p50_ns":1_000_000,"rx_to_presented_p95_ns":1_000_000,
            "rx_to_presented_p99_ns":1_000_000,"mtl_submitted":5,
            "surface_frames":5,"presented_missing":1
        });
        let end = json!({"presentation":summary,"qa_show_rows":4,"post_turn_presentations":2});
        let summary = format!(
            "{{\"event\":\"g2_app_presented\",{}",
            &summary.to_string()[1..]
        );
        let mut s = String::new();
        for (i, op) in STEPS.iter().enumerate() {
            let m = match i {
                0..=3 => 1,
                4..=10 => 2,
                11..=15 => 3,
                _ => 4,
            };
            s += &format!(
                "CW_READY_STEP {} {op} 17 1 {m} 0 0 0 0\nCW_READY_WIRE {} focus 17 1 1 0\n",
                i + 1,
                i + 1
            );
        }
        for i in [1, 3, 2, 4] {
            s += &format!("CW_READY_SHOW {i} 11.0{i}0000000 11.0{i}1000000\n");
        }
        s += &format!("CW_READY_END 18 5 18 18\n{summary}\n");
        (s, end)
    }

    fn sustained_trace(marks: [usize; 4]) -> (String, Value) {
        let (_, mut end) = sample();
        end["input"] = json!({"sent":92});
        end["post_turn_presentations"] = json!(4);
        let mut trace = String::new();
        for i in 0..92 {
            let op = sustain_step(i).unwrap();
            let id = i + 1;
            let mark = match i {
                0..=13 => 1,
                14 => marks[0],
                15..=85 => marks[1],
                86 => marks[2],
                _ => marks[3],
            };
            trace += &format!("CW_READY_STEP {id} {op} 17 1 {mark} 0 0 0 0\n");
            let (kind, payload) = if op == "hit" {
                ("hit", "700 380".into())
            } else {
                sustained_wire(op).unwrap()
            };
            trace += &format!("CW_READY_WIRE {id} {kind} 17 1 {payload}\n");
        }
        // Frame 1 has no positive CA time. The first two observed frames
        // are 90 ms apart; subsequent gaps are 10 ms.
        for (id, ms) in [(2, 10), (3, 100), (4, 110), (5, 120)] {
            trace += &format!(
                "CW_READY_SHOW {id} 11.{ms:03}000000 11.{:03}000000\n",
                ms + 1
            );
        }
        trace += &format!(
            "CW_READY_END 92 5 92 92\n{{\"event\":\"g2_app_presented\",{}\n",
            &end["presentation"].to_string()[1..]
        );
        (trace, end)
    }

    #[test]
    fn first_fire_is_not_part_of_sustained_play() {
        let (trace, end) = sustained_trace([3, 3, 5, 5]);
        let c = parse(&trace, &end, true).unwrap();
        assert_eq!(c.first_fire_gap_ns, Some(90_000_000));
        let play = c.scripted_play.unwrap();
        assert_eq!(play.frames, 2);
        assert_eq!(play.longest_gap_ns, 10_000_000);
        assert_eq!(play.average_millifps, 100_000);
    }

    #[test]
    fn sustained_play_has_distinct_bounds_and_minimum_tail_population() {
        let (short, _) = sample();
        let (trace, end) = sustained_trace([2, 3, 5, 5]);
        assert!(parse(&short, &end, true).is_none());
        let play = parse(&trace, &end, true).unwrap().scripted_play.unwrap();
        assert_eq!(play.frames, 2);
        assert!(
            parse(&trace, &end, true)
                .unwrap()
                .first_fire_gap_ns
                .is_none()
        );
        assert!(
            parse(
                &trace.replace("WIRE 14 button 17 1 272 1", "WIRE 14 button 17 1 272 0"),
                &end,
                true
            )
            .is_none()
        );
        assert!(
            parse(
                &trace.replace("40960 0 76800 0", "40960 0 76800"),
                &end,
                true
            )
            .is_none()
        );
        assert!(parse(&trace.replace("STEP 22 d+", "STEP 22 w+"), &end, true).is_none());
        assert!(
            parse(
                &trace.replace("STEP 88 finish+", "STEP 88 unlock"),
                &end,
                true
            )
            .is_none()
        );
        let mut times = (1..=1000).map(|i| i * 1_000_000).collect::<Vec<_>>();
        assert_eq!(rate(times.clone()).unwrap().low_01pct_millifps, None);
        times.push(1_040_000_000);
        assert_eq!(rate(times).unwrap().low_01pct_millifps, Some(25_000));
    }

    #[test]
    fn cross_checks_receipt_and_scopes_play_to_steps() {
        let (s, end) = sample();
        let c = parse(&s, &end, true).unwrap();
        assert_eq!(c.observed.frames, 4);
        assert_eq!(c.scripted_play.unwrap().frames, 2);
        assert_eq!(c.observed.average_millifps, 100_000);
        for (find, replacement) in [
            ("SHOW 1", "SHOW 2"),
            ("SHOW 2", "MISSING 2"),
            ("11.010000000", "11.010000"),
            ("11.011000000", "11.010000000"),
            ("11.041000000", "11.042000000"),
            ("STEP 5", "STEP 7"),
            ("CW_READY_END 18 5", "CW_READY_END 18 6"),
            ("WIRE 3 focus 17", "WIRE 3 focus 18"),
            ("WIRE 3", "WIRE 4"),
            ("STEP 1 enter", "STEP 1 stop"),
            ("g2_app_presented", "g2_app_received"),
        ] {
            assert!(s.contains(find));
            assert!(
                parse(&s.replacen(find, replacement, 1), &end, true).is_none(),
                "{find}"
            );
        }
        assert!(parse(&format!("{s}{s}"), &end, true).is_none());
        for key in [
            "receipt_pending",
            "receipt_overflow",
            "presented_nonzero",
            "unique_presented",
        ] {
            let mut bad = end.clone();
            bad["presentation"][key] = json!(1);
            assert!(parse(&s, &bad, true).is_none());
        }
        assert!(nanos("18446744074.000000000").is_none());
        assert!(nanos("00.9999999999").is_none());
        assert!(nanos(".012345678").is_none());
    }
}
