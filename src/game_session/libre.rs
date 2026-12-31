//! Native Linux/Vulkan preview. Only projected counters leave the private run.
use super::{BAD, DisplayTiming, NO_DISPLAY_TIMES, receipt_pair};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;

#[path = "focus_audio.rs"]
mod focus_audio;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LibreStats {
    pub input_packets: u64,
    pub key_downs: u64,
    pub button_downs: u64,
    pub relative_events: u64,
    #[serde(flatten)]
    pub display: DisplayTiming,
    pub unique_presented: u64,
    pub rx_to_presented_samples: u64,
    pub rx_to_presented_p50_ns: u64,
    pub rx_to_presented_p95_ns: u64,
    pub rx_to_presented_p99_ns: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cadence: Option<super::cadence::Cadence>,
}

#[derive(Serialize)]
pub(crate) struct LibreReceipt {
    pub summary: LibreStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio_qa: Option<focus_audio::Summary>,
    id: &'static str,
    run: String,
    profile: &'static str,
    diagnostic: bool,
    strict_accepted: bool,
    manual_acceptance: &'static str,
    virtual_only: bool,
    automatic_scenario: bool,
    hardware_m4: bool,
    map_entered: bool,
    guest_off: bool,
    clone_reclaimed: bool,
    gpu_fences: u64,
    peak_blob_bytes: u64,
    accepted_warp_pipelines: u64,
}

#[derive(Deserialize)]
struct Presentation {
    surface_frames: u64,
    mtl_submitted: u64,
    presented_nonzero: u64,
    presented_missing: u64,
    unique_presented: u64,
    receipt_pending: u64,
    receipt_overflow: u64,
    rx_to_presented_samples: u64,
    rx_to_presented_truncated: bool,
    rx_to_presented_p50_ns: u64,
    rx_to_presented_p95_ns: u64,
    rx_to_presented_p99_ns: u64,
}

impl Presentation {
    fn valid(&self) -> bool {
        let n = self.rx_to_presented_samples;
        let p50 = self.rx_to_presented_p50_ns;
        let p95 = self.rx_to_presented_p95_ns;
        let p99 = self.rx_to_presented_p99_ns;
        self.receipt_pending <= 128
            && self
                .receipt_pending
                .checked_add(self.receipt_overflow)
                .is_some_and(|n| n <= self.presented_missing)
            && (2..=self.presented_nonzero.min(self.surface_frames))
                .contains(&self.unique_presented)
            && (1..=65536.min(self.unique_presented)).contains(&n)
            && (!self.rx_to_presented_truncated || (n == 65536 && n < self.unique_presented))
            && p50 <= p95
            && p95 <= p99
            && (n > 1 || p50 == p99)
    }
}

fn envelope(qa: bool, bytes: &[u8]) -> io::Result<(Value, Value)> {
    bound(qa, bytes, crate::game_preview::libre_pin(qa).manifest.1)
}

fn bound(qa: bool, bytes: &[u8], digest: &str) -> io::Result<(Value, Value)> {
    let (begin, end) = receipt_pair(digest, qa, bytes)?;
    if begin["event"] != "begin"
        || end["event"] != "end"
        || [&begin, &end]
            .into_iter()
            .any(|v| v["id"] != "librequake" || v["variant"] != "echo2" || v["virtual_only"] != qa)
    {
        return Err(io::Error::other(BAD));
    }
    Ok((begin, end))
}

// Show only known categories, not the raw guest logs or host paths.
pub(super) fn failure(qa: bool, bytes: &[u8], code: i32) -> io::Error {
    let Ok((_, end)) = envelope(qa, bytes) else {
        return io::Error::other(BAD);
    };
    let reason = if end["status"] != code || end["clean_session"] != false {
        BAD
    } else if end["clone_reclaimed"] == false {
        "The temporary game disk was not reclaimed. Check the local run folder before retrying."
    } else if end["provider_valid"] == false || end["vulkan_clean"] == false {
        "LibreQuake could not verify the Vulkan renderer on this Mac."
    } else if end["guest_off"] == false || end["renderer_drained"] == false {
        "The game guest or renderer did not confirm a clean shutdown."
    } else if end["map_entered"] == false || end["native_game"] == false {
        "LibreQuake did not confirm entry into the level."
    } else if end["presentation_valid"] == false {
        let p = &end["presentation"];
        if p["presented_nonzero"] == 0
            && p["mtl_submitted"].as_u64().is_some_and(|n| n > 0)
            && p["mtl_submitted"] == p["presented_missing"]
        {
            NO_DISPLAY_TIMES
        } else {
            "The game window did not report enough displayed frames."
        }
    } else if end["input_transport_complete"] == false || (qa && end["seat_verified"] == false) {
        "The game did not confirm all required input events."
    } else if end["hardware_m4"] == false {
        "The game ran without a complete hardware rendering record."
    } else {
        BAD
    };
    io::Error::other(reason)
}

pub(super) fn validate(qa: bool, bytes: &[u8]) -> io::Result<LibreReceipt> {
    let (begin, end) = envelope(qa, bytes)?;
    check_game(qa, &begin, &end)
}

pub(super) fn validate_audio(bytes: &[u8]) -> io::Result<LibreReceipt> {
    let (begin, end) = bound(true, bytes, crate::game_preview::AUDIO_MANIFEST)?;
    let mut receipt = check_game(true, &begin, &end)?;
    receipt.audio_qa = Some(focus_audio::check(&end["audio"]).ok_or_else(|| {
        io::Error::other(
            "The muted audio stream did not confirm continuous playback timing and focus recovery.",
        )
    })?);
    Ok(receipt)
}

fn check_game(qa: bool, begin: &Value, end: &Value) -> io::Result<LibreReceipt> {
    let bad = || io::Error::other(BAD);
    let validated = [
        "clean_session",
        "evidence_valid",
        "provider_valid",
        "owned_child_reaped",
        "clone_reclaimed",
        "hardware_m4",
        "native_game",
        "guest_off",
        "renderer_drained",
        "viewer_released",
        "presentation_valid",
        "no_diagnostics",
        "input_transport_complete",
        "map_entered",
        "warp_valid",
        "vulkan_clean",
    ];
    let statuses = [
        "status",
        "provider_status",
        "host_status",
        "bridge_status",
        "guest_status",
        "viewer_exit",
    ];
    if end["forced_group_stop"] != false
        || end["manual_acceptance"] != "not_assessed"
        || end["automatic_scenario"] != qa
        || validated.iter().any(|&k| end[k] != true)
        || statuses.iter().any(|&k| end[k] != 0)
    {
        return Err(bad());
    }

    let game = &end["game"];
    let gpu_fences = end["gpu_fences"].as_u64().ok_or_else(bad)?;
    let peak_blob_bytes = end["peak_blob_bytes"].as_u64().ok_or_else(bad)?;
    let accepted_warp_pipelines = end["accepted_warp_pipelines"].as_u64().ok_or_else(bad)?;
    if [
        "engine", "sdl", "wayland", "m4", "config", "libre", "level", "entered",
    ]
    .iter()
    .any(|&k| game[k] != 1)
        || [
            "other",
            "software",
            "network",
            "replay",
            "fault",
            "pointer_error",
        ]
        .iter()
        .any(|&k| game[k] != 0)
        || gpu_fences < 360
        || end["matched_maps"].as_u64().is_none_or(|n| n == 0)
        || !(32 << 20..=192 << 20).contains(&peak_blob_bytes)
        || !(1..=16).contains(&accepted_warp_pipelines)
    {
        return Err(bad());
    }

    let input = &end["input"];
    let sent = input["sent"].as_u64().ok_or_else(bad)?;
    let mut remaining = sent;
    for k in ["keys", "buttons", "relative", "locks", "focus"] {
        let count = input[k].as_u64().ok_or_else(bad)?;
        remaining = remaining.checked_sub(count).ok_or_else(bad)?;
    }
    if input["answered"] != sent || input["rejected"] != 0 || !matches_profile(end, qa, sent) {
        return Err(bad());
    }
    let summary = summarize(input, sent, &end["presentation"])?;
    Ok(LibreReceipt {
        audio_qa: None,
        id: "librequake",
        run: begin["run"].as_str().ok_or_else(bad)?.to_owned(),
        profile: if qa { "qa" } else { "interactive" },
        diagnostic: true,
        strict_accepted: false,
        manual_acceptance: "not_assessed",
        virtual_only: qa,
        automatic_scenario: qa,
        hardware_m4: true,
        map_entered: true,
        guest_off: true,
        clone_reclaimed: true,
        gpu_fences,
        peak_blob_bytes,
        accepted_warp_pipelines,
        summary,
    })
}

// An input ACK only proves transport. For automated play also require the
// guest-side movement, focus recovery and distinct presented-frame checks.
fn matches_profile(end: &Value, qa: bool, sent: u64) -> bool {
    if !qa {
        return ["seat_verified", "seat_packets", "positive_by_rx_interval"]
            .iter()
            .all(|&k| end.get(k).is_none());
    }
    let counts = &end["positive_by_rx_interval"];
    sent == 51
        && end["seat_verified"] == true
        && end["seat_packets"] == sent
        && end["sdl_edges"] == 40
        && end["attack_edges"] == 2
        && end["pose_samples"] == 10
        && end["input"]["keys"] == 20
        && end["input"]["buttons"] == 1
        && end["input"]["relative"] == 2
        && end["input"]["locks"] == 1
        && end["input"]["focus"] == 2
        && end["dry_recovery"] == true
        && end["shore_distance"].as_f64().is_some_and(|d| d > 200.0)
        && end["idle_xy"]
            .as_f64()
            .is_some_and(|d| (0.0..=2.0).contains(&d))
        && matches!(
            end["motion_channel"].as_str(),
            Some("normal" | "unaccelerated")
        )
        && [
            "W", "A", "S", "D", "right", "left", "fire", "shore", "refocus", "resume",
        ]
        .iter()
        .all(|&k| counts[k].as_u64().is_some_and(|n| n > 0))
}

pub(super) fn summarize(input: &Value, sent: u64, presentation: &Value) -> io::Result<LibreStats> {
    let bad = || io::Error::other(BAD);
    let p = Presentation::deserialize(presentation).map_err(|_| bad())?;
    if !p.valid() {
        return Err(bad());
    }
    Ok(LibreStats {
        input_packets: sent,
        key_downs: input["keys"].as_u64().ok_or_else(bad)?,
        button_downs: input["buttons"].as_u64().ok_or_else(bad)?,
        relative_events: input["relative"].as_u64().ok_or_else(bad)?,
        display: DisplayTiming::checked(p.mtl_submitted, p.presented_nonzero, p.presented_missing)?,
        unique_presented: p.unique_presented,
        rx_to_presented_samples: p.rx_to_presented_samples,
        rx_to_presented_p50_ns: p.rx_to_presented_p50_ns,
        rx_to_presented_p95_ns: p.rx_to_presented_p95_ns,
        rx_to_presented_p99_ns: p.rx_to_presented_p99_ns,
        cadence: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn sample(qa: bool) -> (Value, Value) {
        let begin = json!({
            "schema":1, "id":"librequake", "event":"begin", "variant":"echo2",
            "profile":if qa { "qa" } else { "interactive" }, "virtual_only":qa,
            "run":"0102030405060708090a0b0c0d0e0f10", "diagnostic":true,
            "kit_sha256":crate::game_preview::libre_pin(qa).manifest.1
        });
        let mut end = begin.clone();
        let fields = json!({
            "event":"end", "strict_accepted":false, "manual_acceptance":"not_assessed",
            "forced_group_stop":false, "automatic_scenario":qa,
            "clean_session":true, "evidence_valid":true, "provider_valid":true,
            "owned_child_reaped":true, "clone_reclaimed":true, "hardware_m4":true,
            "native_game":true, "guest_off":true, "renderer_drained":true,
            "viewer_released":true, "presentation_valid":true, "no_diagnostics":true,
            "input_transport_complete":true, "map_entered":true, "warp_valid":true, "vulkan_clean":true,
            "status":0, "provider_status":0, "host_status":0, "bridge_status":0,
            "guest_status":0, "viewer_exit":0, "gpu_fences":360, "peak_blob_bytes":33554432,
            "matched_maps":1, "accepted_warp_pipelines":2
        });
        end.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        end["game"] = json!({"engine":1,"sdl":1,"wayland":1,"m4":1,"config":1,"libre":1,
            "level":1,"entered":1,"other":0,"software":0,"network":0,"replay":0,"fault":0,"pointer_error":0});
        end["presentation"] = json!({"surface_frames":25,"mtl_submitted":24,"presented_nonzero":23,
            "presented_missing":1,"unique_presented":21,"receipt_pending":1,"receipt_overflow":0,
            "rx_to_presented_samples":20,"rx_to_presented_truncated":false,"rx_to_presented_p50_ns":7,
            "rx_to_presented_p95_ns":16,"rx_to_presented_p99_ns":18});
        end["input"] = json!({"keys":0,"buttons":0,"relative":0,"locks":0,"focus":1,
            "sent":1,"answered":1,"rejected":0});
        if qa {
            end["seat_verified"] = json!(true);
            end["seat_packets"] = json!(51);
            end["sdl_edges"] = json!(40);
            end["attack_edges"] = json!(2);
            end["pose_samples"] = json!(10);
            end["input"] = json!({"keys":20,"buttons":1,"relative":2,"locks":1,
                "focus":2,"sent":51,"answered":51,"rejected":0});
            end["dry_recovery"] = json!(true);
            end["idle_xy"] = json!(0);
            end["shore_distance"] = json!(280.0);
            end["motion_channel"] = json!("normal");
            end["positive_by_rx_interval"] = json!({"W":1,"A":2,"S":2,"D":1,"right":2,
                "left":1,"fire":2,"shore":2,"refocus":2,"resume":1});
        }
        (begin, end)
    }
    fn run(qa: bool, begin: &Value, end: &Value) -> io::Result<LibreReceipt> {
        validate(qa, format!("{begin}\n{end}\n").as_bytes())
    }

    #[test]
    fn audio_qa_requires_its_own_kit_and_accounted_silence() {
        let (mut first, mut last) = sample(true);
        let checks = |a: &Value, b: &Value| validate_audio(format!("{a}\n{b}\n").as_bytes());
        assert!(checks(&first, &last).is_err());
        first["kit_sha256"] = crate::game_preview::AUDIO_MANIFEST.into();
        last["kit_sha256"] = first["kit_sha256"].clone();
        assert!(checks(&first, &last).is_err());
        last["audio"] = json!({
            "capture":false, "playback":false, "complete":true, "muted":true, "signal":true,
            "fixed_48k":true, "fixed_grid":true, "focus_verified":true, "format_ok":true,
            "frames_verified":true, "lossless":true, "source_rate":true, "rx_rate":true,
            "transport_includes_explicit_silence":true, "clock":{"missed":0,"steps":1100},
            "pull":{"failures":0,"skipped":0},
            "source":{"digest":9,"error":0,"frames":528000,"lost":0,"sent":528000},
            "sink":{"digest":9,"error":0,"frames":528000,"rx":528000,"consumed":528000,
                    "lost":0,"underruns":0,"clipped":0,"stale":0,"overflow":0,
                    "p50_ns":25000000,"p95_ns":25500000,"p99_ns":26000000,"max_ns":27000000},
            "guest_focus":{"requests":3,"pauses":1,"resumes":2,"game_frames":506400,"pause_frames":21600},
            "host_zero":{"requests":3,"game_frames":506400,"pause_frames":21600,"nonzero":0,"checked_samples":43200},
            "attribution":{"explicit_silence_frames":21600,"game_frames":506400,"transport_frames":528000,
                "pause_exercised":true,"pause_at_stop":false,"all_marked_samples_zero":true,
                "requests":[{"slot":0,"pause":0},{"slot":853,"pause":1},{"slot":898,"pause":0}],
                "segments":[{"first_slot":853,"resume_slot":898,"silent_frames":21600}]}
        });
        assert!(checks(&first, &last).is_ok());
        assert!(run(true, &first, &last).is_err());
        for (field, value) in [
            ("/audio/sink/underruns", json!(1)),
            ("/audio/source/digest", json!(7)),
            ("/audio/host_zero/nonzero", json!(1)),
            ("/audio/playback", json!(true)),
            ("/audio/capture", json!(true)),
            ("/audio/attribution/segments/0/resume_slot", json!(897)),
            ("/audio/attribution/game_frames", json!(u64::MAX)),
            ("/seat_verified", json!(false)),
        ] {
            let mut broken = last.clone();
            *broken.pointer_mut(field).unwrap() = value;
            assert!(checks(&first, &broken).is_err(), "{field}");
        }
    }

    #[test]
    fn a_window_with_no_times_is_not_a_shutdown_failure_or_success() {
        let (first, mut last) = sample(false);
        last["clean_session"] = json!(false);
        last["status"] = json!(6);
        last["presentation_valid"] = json!(false);
        last["presentation"] =
            json!({"mtl_submitted":8, "presented_nonzero":0,"presented_missing":8});
        let reason =
            |row: &Value| failure(false, format!("{first}\n{row}\n").as_bytes(), 6).to_string();
        assert_eq!(reason(&last), NO_DISPLAY_TIMES);
        assert!(run(false, &first, &last).is_err());
        last["presentation"]["presented_missing"] = json!(7);
        assert_ne!(reason(&last), NO_DISPLAY_TIMES);
        last["presentation"]["presented_missing"] = json!(8);
        last["guest_off"] = json!(false);
        assert!(reason(&last).contains("shutdown"));
    }

    #[test]
    fn failure_is_scoped_to_one_profile_and_does_not_expose_output() {
        let (first, mut last) = sample(false);
        last["clean_session"] = json!(false);
        last["status"] = json!(6);
        last["local_log"] = json!("/private/log");
        for (field, expected) in [
            ("map_entered", "level"),
            ("presentation_valid", "frames"),
            ("vulkan_clean", "Vulkan"),
            ("clone_reclaimed", "disk"),
        ] {
            last[field] = json!(false);
            let bytes = format!("{first}\n{last}\n");
            let message = failure(false, bytes.as_bytes(), 6).to_string();
            assert!(message.contains(expected));
            assert!(!message.contains("/private/"));
            assert_eq!(failure(true, bytes.as_bytes(), 6).to_string(), BAD);
            assert_eq!(failure(false, bytes.as_bytes(), 5).to_string(), BAD);
            last[field] = json!(true);
        }
    }

    #[test]
    fn profile_pins_and_manual_acceptance_are_independent() {
        for qa in [false, true] {
            let (first, mut last) = sample(qa);
            last["local_log"] = json!("/private/path");
            let result = run(qa, &first, &last).unwrap();
            assert_eq!(result.summary.unique_presented, 21);
            assert_eq!(result.summary.display.unreported, 1);
            assert_eq!(result.automatic_scenario, qa);
            assert_eq!(result.manual_acceptance, "not_assessed");
            assert!(
                !serde_json::to_string(&result)
                    .unwrap()
                    .contains("/private/")
            );
            assert!(run(!qa, &first, &last).is_err());
            assert!(validate(qa, format!("{first}\n{last}\n{last}\n").as_bytes()).is_err());
            assert!(validate(qa, format!("{first}\n").as_bytes()).is_err());
            let mut swapped = first.clone();
            swapped["kit_sha256"] = json!(crate::game_preview::libre_pin(!qa).manifest.1);
            assert!(run(qa, &swapped, &last).is_err());
            last["run"] = json!("0102030405060708090a0b0c0d0e0f11");
            assert!(run(qa, &first, &last).is_err());
        }
    }

    #[test]
    fn exit_zero_needs_ordered_times_full_input_and_guest_cleanup() {
        let (first, last) = sample(true);
        for (path, value) in [
            ("/guest_off", json!(false)),
            ("/manual_acceptance", json!("passed")),
            ("/clone_reclaimed", json!(false)),
            ("/viewer_exit", json!(1)),
            ("/vulkan_clean", json!(false)),
            ("/gpu_fences", json!(359)),
            ("/game/software", json!(1)),
            ("/presentation/rx_to_presented_p95_ns", json!(19)),
            ("/presentation/rx_to_presented_samples", json!(22)),
            ("/presentation/presented_nonzero", json!(u64::MAX)),
            ("/presentation/receipt_overflow", json!(u64::MAX)),
            ("/input/keys", json!(u64::MAX)),
            ("/input/answered", json!(50)),
            ("/idle_xy", json!(2.5)),
            ("/attack_edges", json!(1)),
            ("/positive_by_rx_interval/resume", json!(0)),
        ] {
            let mut altered = last.clone();
            *altered.pointer_mut(path).unwrap() = value;
            assert!(run(true, &first, &altered).is_err(), "{path}");
        }
    }
}
