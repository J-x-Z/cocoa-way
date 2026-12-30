//! The x64 diagnostic measures delivery to a muted host sink, never playback latency.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize)]
pub(super) struct Summary {
    frames: u64,
    active_frames: u64,
    packets: u64,
    wire_bytes: u64,
    priming_ns: u64,
    packet_to_discard_p50_ns: u64,
    packet_to_discard_p95_ns: u64,
    packet_to_discard_p99_ns: u64,
    cadence: Cadence,
    playback: bool,
    capture: bool,
}

#[derive(Serialize)]
struct Cadence {
    advance_ns: u64,
    first_wait_ns: u64,
    last_wait_ns: u64,
    max_late_ns: u64,
    max_age_ns: u64,
    steps: u64,
    depth_counts: [u64; 4],
    depth_before_eos: u64,
    eos_source_gap_ns: u64,
    eos_rx_gap_ns: u64,
    tail_frames: u64,
    tail_age_ns: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grid {
    advance_ns: u64,
    rx1: u64,
    rx2: u64,
    src1: u64,
    src2: u64,
    full_rx: u64,
    full_src: u64,
    first_wait: u64,
    last_wait: u64,
    max_age: u64,
    max_late: u64,
    depth1: u64,
    depth2: u64,
    depth3: u64,
    depth4: u64,
    trigger: u64,
    victim: u64,
    until_due: u64,
    tail: u64,
    before: u64,
    tail_played: u64,
    tail_age: u64,
    eos_src_gap: u64,
    eos_rx_gap: u64,
    steps: u64,
    offgrid: u64,
}

const PERIOD: u64 = 480;
const BUFFER: u64 = 4 * PERIOD;
const PERIOD_NS: u64 = 10_000_000;
const PREFILL_NS: u64 = 25_000_000;
const LIMIT_NS: u64 = 40_000_000;

// Called only after checking the frame count, RX periods, depth and percentiles.
fn cadence(end: &Value, frames: u64, p99: u64) -> Option<Cadence> {
    let row = &end["audio_cadence"];
    row.as_object()?;
    let g = Grid::deserialize(row).ok()?;
    let depth = end["audio"]["rx"]["depth"].as_u64()?;
    let full = frames / PERIOD;
    let tail = frames % PERIOD;
    let steps = frames.div_ceil(PERIOD);
    let advance = PERIOD_NS
        .saturating_sub(g.rx1)
        .max((2 * PERIOD_NS).saturating_sub(g.rx2))
        .min(PERIOD_NS);
    let first = PREFILL_NS - advance;
    let last = first + (steps - 1) * PERIOD_NS;
    if [g.trigger, g.victim, g.until_due, g.offgrid] != [0; 4]
        || g.rx1 > g.rx2
        || g.rx2 > g.full_rx
        || g.src1 > g.src2
        || g.src2 > g.full_src
        || g.advance_ns != advance
        || g.steps != steps
        || g.max_late >= PERIOD_NS
        || !(first..=first + g.max_late).contains(&g.first_wait)
        || !(last..=last + g.max_late).contains(&g.last_wait)
        || !(p99.max(g.first_wait)..=LIMIT_NS).contains(&g.max_age)
        || g.tail != tail
        || g.tail_played != tail
    {
        return None;
    }

    // The guest stamps each completed block at its retirement callback. Its
    // clock has a different origin from the host's complete-packet clock.
    let pcm = &end["audio"]["endpoint"];
    let elapsed = pcm["now"].as_u64()?.checked_sub(pcm["start"].as_u64()?)?;
    let final_full = elapsed.checked_sub(g.eos_src_gap)?;
    let first_full = final_full.checked_sub(g.full_src)?;
    if elapsed.checked_mul(48_000)? / 1_000_000_000 != frames
        || final_full < full * PERIOD_NS
        || g.eos_src_gap >= PERIOD_NS
    {
        return None;
    }
    // A single hungry-free callback can retire at most one guest buffer.
    // Host arrivals must precede their own deadlines, not the guest stamps.
    let buffer_ns = (BUFFER / PERIOD) * PERIOD_NS;
    for (index, src, rx) in [(0, 0, 0), (1, g.src1, g.rx1), (2, g.src2, g.rx2)] {
        let boundary = (index + 1) * PERIOD_NS;
        if !(boundary..boundary + buffer_ns).contains(&first_full.checked_add(src)?)
            || (first + index * PERIOD_NS).checked_sub(rx)? > g.max_age
        {
            return None;
        }
    }

    let bins = [g.depth1, g.depth2, g.depth3, g.depth4];
    let mut total = 0_u64;
    for (i, &n) in bins.iter().enumerate() {
        // Occupancy grows one admission at a time, so no intermediate bin can be absent.
        if (n != 0) != (i < depth as usize) {
            return None;
        }
        total = total.checked_add(n)?;
    }
    // A due head is served before admission, even at an exact tie. An empty
    // EOS can arrive after the last service but never takes another slot.
    let eos = g.full_rx.checked_add(g.eos_rx_gap)?;
    let served = if eos < first {
        0
    } else {
        1 + (eos - first) / PERIOD_NS
    };
    let last_age = g
        .last_wait
        .checked_sub(if tail == 0 { g.full_rx } else { eos })?;
    if total != steps
        || (first + (full - 1) * PERIOD_NS).checked_sub(g.full_rx)? > g.max_age
        || eos > first + full * PERIOD_NS
        || g.before != full.saturating_sub(served)
        || g.before > depth - u64::from(tail != 0)
        || last_age > g.max_age
        || g.tail_age != if tail == 0 { 0 } else { last_age }
    {
        return None;
    }
    Some(Cadence {
        advance_ns: advance,
        first_wait_ns: g.first_wait,
        last_wait_ns: g.last_wait,
        max_late_ns: g.max_late,
        max_age_ns: g.max_age,
        steps,
        depth_counts: bins,
        depth_before_eos: g.before,
        eos_source_gap_ns: g.eos_src_gap,
        eos_rx_gap_ns: g.eos_rx_gap,
        tail_frames: tail,
        tail_age_ns: (tail != 0).then_some(last_age),
    })
}

fn priming(p: &Value, start: u64) -> Option<u64> {
    let first = p["first_frames"].as_u64()?;
    let queued = p["queued"].as_u64()?;
    let writes = p["writes"].as_u64()?;
    let first_ns = p["first_ns"].as_u64()?;
    let delay = start.checked_sub(first_ns)?;
    let threshold = 2 * PERIOD;
    (p["buf"] == BUFFER
        && p["threshold"] == threshold
        && p["requested"] == 1
        && (threshold..=BUFFER).contains(&queued)
        && (1..=queued).contains(&first)
        && (1..=1 + queued - first).contains(&writes)
        && (writes == 1) == (first == queued)
        && (writes == 1 || first < threshold)
        && p["calls"].as_u64()? > 0
        && first_ns > 0
        && p["start"] == start
        && p["wait_ns"] == delay
        && delay <= LIMIT_NS)
        .then_some(delay)
}

pub(super) fn check(end: &Value) -> Option<Summary> {
    let a = &end["audio"];
    let (pcm, tx, rx) = (&a["endpoint"], &a["tx"], &a["rx"]);
    let p = &end["audio_prime"];
    let pid = end["audio_map_pid"].as_u64()?;
    let flags = [
        "prime_valid",
        "cadence_valid",
        "audio_valid",
        "audio_transport_valid",
        "audio_stream_bounded",
        "audio_stream_continuous",
    ];
    if !flags.iter().all(|&key| end[key] == true)
        || a["backend"] != "WaveOut/winealsa/cwqa"
        || a["continuous"] != true
        || a["capture"] != false
        || a["host_playback"] != false
        || a["host_discard"] != true
        || a["guest_discard"] != false
        || !a.get("latency_ms")?.is_null()
        || pid == 0
        || [p, pcm, tx].iter().any(|v| v["pid"] != pid)
        || pcm["rate"] != 48000
        || pcm["channels"] != 2
        || pcm["bits"] != 16
        || pcm["buf"] != BUFFER
    {
        return None;
    }
    let priming_ns = priming(p, pcm["start"].as_u64()?)?;
    let frames = pcm["played"].as_u64()?;
    let active = pcm["active"].as_u64()?;
    let tail = pcm["tail"].as_u64()?;
    let maxq = pcm["maxq"].as_u64()?;
    let unplayed = pcm["nz"]
        .as_u64()?
        .checked_sub(pcm["rewind_nz"].as_u64()?)?
        .checked_sub(active)?;
    if !(48_000..9600 * PERIOD).contains(&frames)
        || !(1..=frames).contains(&active)
        || pcm["ticks"] != frames
        || pcm["frames"]
            != frames
                .checked_add(pcm["rewind"].as_u64()?)?
                .checked_add(tail)?
        || unplayed > tail
        || tail > maxq
        || maxq > BUFFER
        || pcm["hungry"] != 0
        || a["writes_after_press"].as_u64()? == 0
        || !(1..=active).contains(&a["active_after_first_post_press_row"].as_u64()?)
    {
        return None;
    }
    // A final short packet carries EOS, including an empty one for exact periods.
    let packets = frames / PERIOD + 1;
    let wire_bytes = packets * (PERIOD * 4 + 48);
    let (p50, p95, p99) = (
        rx["p50_ns"].as_u64()?,
        rx["p95_ns"].as_u64()?,
        rx["p99_ns"].as_u64()?,
    );
    if [pcm, tx, rx].iter().any(|v| v["error"] != 0)
        || ["stale", "missed", "underruns", "overflow"]
            .iter()
            .any(|&k| rx[k] != 0)
        || ![tx, rx].iter().all(|v| {
            v["frames"] == frames
                && v["active"] == active
                && v["packets"] == packets
                && v["depth"].as_u64().is_some_and(|n| (1..=4).contains(&n))
        })
        || !["fnv", "digest"].iter().all(|&k| {
            tx[k]
                .as_u64()
                .is_some_and(|n| n <= u32::MAX as u64 && rx[k] == n)
        })
        || tx["partial"].as_u64()?.checked_add(tx["waits"].as_u64()?)? > 4 * packets
        || rx["consumed"] != frames
        || rx["sounding"] != active
        || rx["eos"] != 1
        || rx["periods"] != frames.div_ceil(PERIOD)
        || p50 > p95
        || p95 > p99
        || p99 > LIMIT_NS
        || end["audio_stream_payload_bytes"] != 4 * frames
        || end["audio_stream_wire_bytes"] != wire_bytes
    {
        return None;
    }
    Some(Summary {
        frames,
        active_frames: active,
        packets,
        wire_bytes,
        priming_ns,
        packet_to_discard_p50_ns: p50,
        packet_to_discard_p95_ns: p95,
        packet_to_discard_p99_ns: p99,
        cadence: cadence(end, frames, p99)?,
        playback: false,
        capture: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn example() -> Value {
        let lane = json!({"frames":48000,"active":2301,"fnv":4,"digest":8,"depth":1,"error":0,"packets":101});
        let mut v = json!({
            "audio_map_pid":3,"prime_valid":true,"cadence_valid":true,"audio_valid":true,"audio_transport_valid":true,
            "audio_stream_bounded":true,"audio_stream_continuous":true,"audio_stream_payload_bytes":192000,
            "audio_stream_wire_bytes":198768,
            "audio_prime":{"pid":3,"buf":1920,"threshold":960,"requested":1,"first_frames":512,
                "queued":1024,"calls":2,"writes":2,"first_ns":11,"start":100,"wait_ns":89},
            "audio":{"backend":"WaveOut/winealsa/cwqa","continuous":true,"host_playback":false,
                "capture":false,"host_discard":true,"guest_discard":false,"latency_ms":null,
                "writes_after_press":2,"active_after_first_post_press_row":210,
                "endpoint":{"pid":3,"rate":48000,"channels":2,"bits":16,"buf":1920,
                    "played":48000,"active":2301,"ticks":48000,"start":100,"now":1000000100,"hungry":0,"error":0,
                    "frames":48004,"tail":1,"rewind":3,"maxq":1024,"nz":2303,"rewind_nz":1},
                "tx":{"pid":3,"partial":0,"waits":0},
                "rx":{"sounding":2301,"consumed":48000,"eos":1,"periods":100,
                      "overflow":0,"stale":0,"missed":0,"underruns":0,
                      "p50_ns":25000000,"p95_ns":25000000,"p99_ns":25000000}}
        });
        for key in ["rx", "tx"] {
            v["audio"][key]
                .as_object_mut()
                .unwrap()
                .extend(lane.as_object().unwrap().clone());
        }
        v["audio"]["rx"]["depth"] = json!(3);
        v["audio_cadence"] = json!({
            "advance_ns":0, "rx1":10000000, "rx2":20000000, "src1":10000000, "src2":20000000,
            "full_rx":990000000, "full_src":990000000, "first_wait":25000000,
            "last_wait":1015000000, "max_age":25000000, "max_late":0,
            "depth1":1, "depth2":1, "depth3":98, "depth4":0,
            "trigger":0, "victim":0, "until_due":0, "offgrid":0, "steps":100,
            "tail":0, "before":3, "tail_played":0, "tail_age":0, "eos_src_gap":0, "eos_rx_gap":0
        });
        v
    }

    fn short_tail() -> Value {
        let mut v = example();
        // 100 full packets plus five frames. The guest queue still has one
        // unplayed frame, which is not part of the five-frame transport tail.
        v["audio_stream_payload_bytes"] = json!(192020);
        let a = &mut v["audio"];
        a["endpoint"]["played"] = json!(48005);
        a["endpoint"]["ticks"] = json!(48005);
        a["endpoint"]["frames"] = json!(48009);
        a["endpoint"]["now"] = json!(1000119394);
        a["tx"]["frames"] = json!(48005);
        a["rx"]["frames"] = json!(48005);
        a["rx"]["consumed"] = json!(48005);
        a["rx"]["periods"] = json!(101);
        a["rx"]["depth"] = json!(4);
        let g = &mut v["audio_cadence"];
        g["advance_ns"] = json!(8000000);
        g["rx1"] = json!(2000000);
        g["rx2"] = json!(12000000);
        g["full_rx"] = json!(982000000);
        g["first_wait"] = json!(17000000);
        g["last_wait"] = json!(1017000000);
        g["max_age"] = json!(34880706);
        g["depth4"] = json!(1);
        g["steps"] = json!(101);
        g["tail"] = json!(5);
        g["tail_played"] = json!(5);
        g["tail_age"] = json!(34880706);
        g["eos_rx_gap"] = json!(119294);
        g["eos_src_gap"] = json!(119294);
        v
    }

    #[test]
    fn exact_period_keeps_the_empty_eos_packet() {
        let mut v = example();
        let r = check(&v).unwrap();
        assert_eq!((r.frames, r.packets, r.priming_ns), (48000, 101, 89));
        assert_eq!(r.cadence.steps, 100);
        assert_eq!(r.cadence.tail_frames, 0);
        assert_eq!(r.cadence.tail_age_ns, None);
        v["audio_cadence"]["eos_rx_gap"] = json!(30000000);
        v["audio_cadence"]["before"] = json!(0);
        assert!(check(&v).is_some()); // empty marker after final consumption
        v["audio_cadence"]["tail_age"] = json!(1);
        assert!(check(&v).is_none());
        v["audio_cadence"]["tail_age"] = json!(0);
        for k in ["rx", "tx"] {
            v["audio"][k]["packets"] = json!(100);
        }
        assert!(check(&v).is_none());
    }

    #[test]
    fn short_eos_counts_a_real_service_and_preserves_the_qa_projection() {
        let mut v = short_tail();
        let view = serde_json::to_value(check(&v).unwrap()).unwrap();
        assert_eq!(view["frames"], 48005);
        assert_eq!(view["packets"], 101);
        assert_eq!(view["wire_bytes"], 198768);
        assert_eq!(view["priming_ns"], 89);
        assert_eq!(view["packet_to_discard_p99_ns"], 25000000);
        assert_eq!(view["playback"], false);
        assert_eq!(view["capture"], false);
        let g = &view["cadence"];
        assert_eq!(g["steps"], 101);
        assert_eq!(g["advance_ns"], 8000000);
        assert_eq!(g["depth_counts"], json!([1, 1, 98, 1]));
        assert_eq!(g["depth_before_eos"], 3);
        assert_eq!(g["tail_frames"], 5);
        assert_eq!(g["tail_age_ns"], 34880706);
        v["audio_cadence"]["rx1"] = json!(10000000); // third packet alone sets phase
        assert!(check(&v).is_some());
        v["audio"]["rx"]["periods"] = json!(100);
        assert!(check(&v).is_none());
    }

    #[test]
    fn initial_catch_up_is_capped_and_the_clocks_are_independent() {
        let mut v = example();
        let g = &mut v["audio_cadence"];
        g["rx1"] = json!(0);
        g["rx2"] = json!(5000000);
        g["full_rx"] = json!(980000000);
        g["advance_ns"] = json!(10000000);
        g["first_wait"] = json!(15000000);
        g["last_wait"] = json!(1005000000);
        g["max_age"] = json!(30000000);
        assert!(check(&v).is_some());
        v["audio_cadence"]["advance_ns"] = json!(15000000);
        assert!(check(&v).is_none());
    }

    #[test]
    fn a_due_head_retires_before_the_short_eos_at_the_age_limit() {
        let mut v = short_tail();
        v["audio"]["rx"]["p99_ns"] = json!(30119294);
        let g = &mut v["audio_cadence"];
        g["full_rx"] = json!(976880706);
        g["depth3"] = json!(97);
        g["depth4"] = json!(2);
        g["tail_age"] = json!(40000000);
        g["max_age"] = json!(40000000);
        assert!(check(&v).is_some());
        v["audio_cadence"]["eos_rx_gap"] = json!(119293);
        v["audio_cadence"]["tail_age"] = json!(40000001);
        assert!(check(&v).is_none());
    }

    #[test]
    fn refuses_old_missing_and_forged_grid_evidence() {
        let valid = short_tail();
        let mut old = valid.clone();
        old.as_object_mut().unwrap().remove("audio_cadence");
        old.as_object_mut().unwrap().remove("cadence_valid");
        assert!(check(&old).is_none());
        for field in valid["audio_cadence"].as_object().unwrap().keys() {
            let mut v = valid.clone();
            v["audio_cadence"].as_object_mut().unwrap().remove(field);
            assert!(check(&v).is_none(), "{field}");
        }
        for (field, value) in [
            ("advance_ns", json!(0)),
            ("rx1", json!(13000000)),
            ("src1", json!(0)),
            ("src2", json!(1)),
            ("full_src", json!(950000000)),
            ("full_src", json!(u64::MAX)),
            ("full_rx", json!(u64::MAX)),
            ("first_wait", json!(16999999)),
            ("last_wait", json!(1017000001)),
            ("max_age", json!(24999999)),
            ("max_late", json!(10000000)),
            ("depth1", json!(u64::MAX)),
            ("depth2", json!(0)),
            ("depth4", json!(2)),
            ("trigger", json!(101)),
            ("victim", json!(97)),
            ("until_due", json!(1)),
            ("offgrid", json!(1)),
            ("steps", json!(100)),
            ("tail", json!(1)),
            ("tail_played", json!(0)),
            ("tail_age", json!(34880705)),
            ("before", json!(2)),
            ("eos_src_gap", json!(119295)),
            ("eos_rx_gap", json!(u64::MAX)),
            ("steps", json!("101")),
            ("tail", json!(5.0)),
            ("trigger", json!(false)),
            ("unknown", json!(0)),
        ] {
            let mut v = valid.clone();
            v["audio_cadence"][field] = value;
            assert!(check(&v).is_none(), "{field}");
        }
        let mut v = valid;
        v["cadence_valid"] = json!(false);
        assert!(check(&v).is_none());
    }

    #[test]
    fn counters_cannot_be_replaced_by_a_success_bit() {
        for (path, replacement) in [
            ("/audio/host_playback", json!(true)),
            ("/audio/capture", json!(true)),
            ("/audio/endpoint/rewind", json!(u64::MAX)),
            ("/audio/endpoint/hungry", json!(1)),
            ("/audio/tx/frames", json!(47000)),
            ("/audio/tx/waits", json!(u64::MAX)),
            ("/audio/rx/fnv", json!(99)),
            ("/audio/rx/digest", Value::Null),
            ("/audio/rx/underruns", json!(1)),
            ("/audio/rx/consumed", json!(4)),
            ("/audio/rx/p95_ns", json!(4)),
            ("/audio/rx/depth", json!(5)),
            ("/audio/rx/p99_ns", json!(40000001)),
            ("/audio_map_pid", json!(2)),
            ("/audio_prime/queued", json!(959)),
            ("/audio_prime/start", json!(50)),
            ("/audio_prime/writes", json!(1)),
            ("/audio_stream_wire_bytes", json!(192000)),
        ] {
            let mut v = example();
            *v.pointer_mut(path).unwrap() = replacement;
            assert!(check(&v).is_none(), "{path}");
        }
    }
}
