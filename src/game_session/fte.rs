//! FTE 6202 Windows x64 via UMU / FEX. This optional kit has a different
//! launcher and allocation model from the native Linux LibreQuake preview.
use super::{BAD, NO_DISPLAY_TIMES, libre, receipt_pair};
use crate::game_preview::{self, FteKit};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[path = "fte_audio.rs"]
mod audio;

impl FteKit {
    pub(crate) fn discover(qa: bool) -> Option<(Self, PathBuf)> {
        Self::installed()?[usize::from(qa)].take()
    }

    pub(crate) fn runner(self, qa: bool) -> Option<PathBuf> {
        if matches!(self, Self::StreamCadence | Self::Sustain92) {
            return qa.then(|| self.qa_runner()).flatten();
        }
        Self::discover(qa)
            .filter(|(current, _)| *current == self)
            .map(|(_, exe)| exe)
    }
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    pub summary: libre::LibreStats,
    pub kit: FteKit,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio_qa: Option<audio::Summary>,
    id: &'static str,
    route: &'static str,
    profile: &'static str,
    run: String,
    diagnostic: bool,
    strict_accepted: bool,
    manual_acceptance: &'static str,
    qa_input_valid: Option<bool>,
    launch_confirmed: bool,
    release_valid: bool,
    guest_off: bool,
    clone_reclaimed: bool,
    wine_diagnostics: u64,
    gpu_fences: u64,
}

fn invalid() -> io::Error {
    io::Error::other(BAD)
}

// The fixed stdout producer emits two bounded ASCII JSON lines. Reject duplicate
// keys at any nesting level, including individual per-process trace objects.
fn field_count(v: &Value) -> usize {
    match v {
        Value::Object(m) => m.len() + m.values().map(field_count).sum::<usize>(),
        Value::Array(a) => a.iter().map(field_count).sum(),
        _ => 0,
    }
}

pub(super) fn rows(bytes: &[u8]) -> io::Result<[&[u8]; 2]> {
    let mut lines = bytes.split_inclusive(|&b| b == b'\n');
    let pair = [
        lines.next().ok_or_else(invalid)?,
        lines.next().ok_or_else(invalid)?,
    ];
    if lines.next().is_some()
        || pair.iter().any(|line| {
            line.len() > 16_384
                || !line.starts_with(b"{")
                || !line.ends_with(b"}\n")
                || !line[..line.len() - 1]
                    .iter()
                    .all(|b| (32..127).contains(b) && *b != b'\\')
        })
    {
        return Err(invalid());
    }
    Ok(pair)
}

fn envelope(kit: FteKit, qa: bool, bytes: &[u8], status: i32) -> io::Result<Value> {
    let pin = kit.pin(qa).ok_or_else(invalid)?;
    panel_envelope(
        bytes,
        status,
        pin.manifest.1,
        qa,
        kit.bounded_journal(),
        "fte",
        "FTE SVN 6202",
    )
}

pub(super) fn panel_envelope(
    bytes: &[u8],
    status: i32,
    manifest: &str,
    qa: bool,
    bounded: bool,
    id: &str,
    engine: &str,
) -> io::Result<Value> {
    let lines = rows(bytes)?;
    // CW_SEAL is the seat manifest, not the pair or source digest. The
    // supervisor reports the same nine begin fields as Capacity24, no variant.
    let (start, end) = receipt_pair(manifest, qa, bytes)?;
    if bounded && start.as_object().map(|v| v.len()) != Some(9) {
        return Err(invalid());
    }
    for ((v, event), line) in [(&start, "begin"), (&end, "end")].into_iter().zip(lines) {
        if v["event"] != event
            || v["id"] != id
            || v["route"] != "umu11"
            || v["engine"] != engine
            || field_count(v) != line.iter().filter(|&&b| b == b':').count()
        {
            return Err(invalid());
        }
    }
    if end["panel_schema"] != 1
        || end["manual_acceptance"] != "not_assessed"
        || end["status"] != status
        || end["clean_session"] != (status == 0)
        || end["panel_valid"] != (status == 0)
    {
        return Err(invalid());
    }
    Ok(end)
}

pub(super) fn persisted(root: &Path, run: &str, bytes: &[u8]) -> io::Result<()> {
    let dir = root.join("state/runs").join(run);
    if fs::canonicalize(&dir).ok().as_ref() != Some(&dir) {
        return Err(invalid());
    }
    for (name, line) in ["begin.json", "end.json"].into_iter().zip(rows(bytes)?) {
        let hash = format!("{:x}", Sha256::digest(line));
        if !game_preview::pinned(&dir.join(name), line.len() as u64, &hash, false) {
            return Err(invalid());
        }
    }
    Ok(())
}

pub(super) fn validate(kit: FteKit, qa: bool, bytes: &[u8]) -> io::Result<Receipt> {
    let end = envelope(kit, qa, bytes, 0)?;
    let runner = kit.runner(qa).ok_or_else(invalid)?;
    let root = runner.parent().and_then(Path::parent).ok_or_else(invalid)?;
    let run = end["run"].as_str().ok_or_else(invalid)?;
    persisted(root, run, bytes)?;
    let mut receipt = game(kit, qa, &end)?;
    if qa || end["qa_show_rows"].as_u64().is_some_and(|n| n > 0) {
        receipt.summary.cadence =
            super::cadence::from_run(&root.join("state/runs").join(run), &end, qa);
    }
    Ok(receipt)
}

pub(super) fn failure(kit: FteKit, qa: bool, bytes: &[u8], code: i32) -> io::Error {
    let Ok(end) = envelope(kit, qa, bytes, code) else {
        return invalid();
    };
    let msg = if end["provider_valid"] != true {
        "LibreQuake could not verify the Vulkan renderer on this Mac."
    } else if end["release_valid"] != true || end["forced_group_stop"] != false {
        "The game guest or renderer did not confirm a clean shutdown."
    } else if end["edid_registry_valid"] == false
        && end["dxvk"]["edid"]
            .as_u64()
            .is_some_and(|errors| errors > 0)
    {
        // The game can reach the level and return all inputs even when guest
        // display registration failed. Missing CA receipts alone cannot tell.
        "The Linux guest could not register its virtual monitor (EDID). Restart the game session before changing your Mac display settings."
    } else if end["presentation"]["presented_nonzero"] == 0
        && end["presentation"]["mtl_submitted"]
            .as_u64()
            .is_some_and(|n| n > 0)
    {
        let timing = &end["presentation"];
        let expected = if kit == FteKit::Sustain92 { 92 } else { 18 };
        if qa
            && end["qa_input_valid"] == false
            && end["post_turn_presentations"] == 0
            && end["input_transport_complete"] == true
            && end["action_sequence_valid"] == true
            && end["qa_lock_valid"] == true
            && end["qa_movement_valid"] == true
            && end["qa_snapshots_valid"] == true
            && end["all_input_classes_seen"] == true
            && input_packets(&end).ok() == Some(expected)
            && timing["presented_missing"] == timing["mtl_submitted"]
            && timing["receipt_pending"] == 0
            && timing["receipt_overflow"] == 0
        {
            "The game acknowledged all scripted inputs, but macOS returned no display timestamps. Frames after the turn could not be verified."
        } else {
            NO_DISPLAY_TIMES
        }
    } else if end["launch_confirmed"] != true {
        "LibreQuake did not confirm entry into the level."
    } else if end["input_transport_complete"] != true || (qa && end["qa_input_valid"] != true) {
        "The game did not confirm all required input events."
    } else if end["journal_order_valid"] == false || end["window_log_verified"] == false {
        "The game ran, but its session log could not be verified."
    } else if end["strict_wsi_valid"] != true || end["dxvk_valid"] != true {
        "The x64 game could not verify its Direct3D output."
    } else if kit == FteKit::StreamCadence && audio::check(&end).is_none() {
        "The x64 game could not confirm continuous delivery to the muted audio sink."
    } else {
        BAD
    };
    io::Error::other(msg)
}

fn sustained(end: &Value) -> bool {
    let window = &end["callback_window"];
    end["callback_window_valid"] == true
        && window["peak"].as_u64().is_some_and(|n| n <= 64)
        && window["turns"].as_u64().is_some_and(|n| n > 0)
        && window["credits"]
            .as_u64()
            .zip(window["drained"].as_u64())
            .is_some_and(|(credits, drained)| drained > 0 && drained <= credits)
        && end["renderer_epochs"] == 1
        && end["ec_bound"] == true
        && end["ec_run"] == end["run"]
        && end["contexts_created"].as_u64().is_some_and(|n| n > 0)
        && end["contexts_created"] == end["contexts_destroyed"]
        && end["runtime_reclaimed"] == true
        && end["sustain_move_units"].as_f64().is_some_and(|v| v > 8.0)
        && end["sustain_yaw_degrees"]
            .as_f64()
            .is_some_and(|d| d > 1.0 && d <= 180.0)
}

pub(super) fn input_packets(end: &Value) -> io::Result<u64> {
    let input = &end["input"];
    let sent = input["sent"].as_u64().ok_or_else(invalid)?;
    let mut left = sent;
    let mut all = true;
    for k in ["keys", "buttons", "relative", "locks", "focus"] {
        let n = input[k].as_u64().ok_or_else(invalid)?;
        left = left.checked_sub(n).ok_or_else(invalid)?;
        all &= n != 0;
    }
    if input["answered"] != sent || input["rejected"] != 0 || end["all_input_classes_seen"] != all {
        return Err(invalid());
    }
    Ok(sent)
}

fn input_count(kit: FteKit, qa: bool, end: &Value) -> io::Result<u64> {
    let sent = input_packets(end)?;
    let input = &end["input"];
    if end["qa_virtual_seat_valid"] != qa || end["qa_movement_valid"] != qa {
        return Err(invalid());
    }
    if qa {
        let (steps, keys, buttons, relative) = if kit == FteKit::Sustain92 {
            if !sustained(end) {
                return Err(invalid());
            }
            (92u64, 18, 13, 26)
        } else {
            (18u64, 5, 1, 2)
        };
        if end["qa_input_valid"] != true
            || end["qa_lock_valid"] != true
            || end["qa_snapshots_valid"] != true
            || sent != steps
            || input["keys"] != keys
            || input["buttons"] != buttons
            || input["relative"] != relative
            || input["locks"] != 1
            || input["focus"] != 1
            || !end["move_units"]
                .as_f64()
                .is_some_and(|d| d > 8.0 && d < 512.0)
            || !end["yaw_delta_degrees"]
                .as_f64()
                .is_some_and(|d| d > 1.0 && d <= 180.0)
            || !end["post_turn_presentations"]
                .as_u64()
                .is_some_and(|n| n > 0)
        {
            return Err(invalid());
        }
    } else if end.get("qa_input_valid") != Some(&Value::Null)
        || ["move_units", "yaw_delta_degrees", "post_turn_presentations"]
            .iter()
            .any(|&k| end.get(k).is_some())
    {
        return Err(invalid());
    }
    Ok(sent)
}

// Only the common UMU window and cleanup contract. Each backend must also
// verify its own rendering, allocation and application-exit evidence.
pub(super) fn window_counts(end: &Value) -> io::Result<(u64, u64)> {
    let required = [
        "launch_confirmed",
        "game_session_valid",
        "route_valid",
        "x64_game",
        "dxvk_trace_valid",
        "journal_order_valid",
        "edid_registry_valid",
        "temp_profile_valid",
        "window_log_verified",
        "window_witness_valid",
        "wayland_sdr_valid",
        "strict_wsi_valid",
        "wine_errors_classified",
        "hardware_m4",
        "presentation_valid",
        "provider_valid",
        "input_transport_complete",
        "play_components_complete",
        "evidence_valid",
        "guest_off",
        "renderer_drained",
        "owned_child_reaped",
        "viewer_released",
        "clone_reclaimed",
        "release_valid",
    ];
    let components = [
        "provider_status",
        "host_status",
        "guest_status",
        "viewer_exit",
        "bridge_status",
    ];
    let wine = &end["wine_log"];
    let wine_diagnostics = wine["err"].as_u64().ok_or_else(invalid)?;
    let gpu_fences = end["gpu_fences"].as_u64().ok_or_else(invalid)?;
    if required.iter().any(|&k| end[k] != true)
        || components.iter().any(|&k| end[k] != 0)
        || end["forced_group_stop"] != false
        || end["native_game"] != false
        || end["wsi_log"]["same_output"] != true
        || end["wsi_log"]["tags_match"] != true
        || end["output_trace"]["logical_outputs"] != 1
        || end["journal_producers"]["binding"] != "verified-window-log-v1"
        || wine["other"] != 0
        || wine["dxvk_err"] != 0
        || end["no_diagnostics"] != (wine_diagnostics == 0)
        || end["game_contexts"] != 1
    {
        return Err(invalid());
    }
    Ok((wine_diagnostics, gpu_fences))
}

pub(super) fn bounded_runtime(end: &Value) -> bool {
    end["runtime_reclaimed"] == true
        && end["whole_volume_growth_peak"]
            .as_u64()
            .is_some_and(|n| n < 120 * 1024 * 1024)
}

pub(super) fn presentation(end: &Value, sent: u64) -> io::Result<libre::LibreStats> {
    let p = &end["presentation"];
    let summary = libre::summarize(&end["input"], sent, p)?;
    if p["rx_to_presented_truncated"] != false
        || p["receipt_pending"] != 0
        || p["receipt_overflow"] != 0
        || summary.rx_to_presented_p50_ns == 0
        || summary.rx_to_presented_samples > summary.unique_presented
        || end["post_turn_presentations"]
            .as_u64()
            .is_some_and(|n| n > summary.display.presented_timestamps)
    {
        return Err(invalid());
    }
    Ok(summary)
}

fn game(kit: FteKit, qa: bool, end: &Value) -> io::Result<Receipt> {
    let (wine_diagnostics, gpu_fences) = window_counts(end)?;
    let dx = &end["dxvk"];
    if kit.bounded_journal() {
        const MIB: u64 = 1024 * 1024;
        if !bounded_runtime(end)
            || !end["peak_blob_bytes"]
                .as_u64()
                .is_some_and(|n| (32 * MIB..=192 * MIB).contains(&n))
        {
            return Err(invalid());
        }
    }
    if end["dxvk_valid"] != true
        || end["fte_mapping_valid"] != true
        || end["action_sequence_valid"] != true
        || (kit != FteKit::ReadyJournal
            && (end["play357_trace_valid"] != true
                || end["play357_render_maps"] != true
                || !matches!(end["play358_prefix_mask"].as_u64(), Some(0..=3))))
        || end["pe_exit_raw"] != 1
        || end["game"]["faults"] != 0
        || end["wine_log"]["matches_guest"] != true
        || dx["wine_errors"] != wine_diagnostics
        || dx["edid"] != 0
        || dx["faults"] != 0
        || gpu_fences < 360
        || end["matched_image_size_maps"] != 5
    {
        return Err(invalid());
    }
    let summary = presentation(end, input_count(kit, qa, end)?)?;
    let audio_qa = if kit == FteKit::StreamCadence {
        if !qa {
            return Err(invalid());
        }
        Some(audio::check(end).ok_or_else(invalid)?)
    } else {
        None
    };
    Ok(Receipt {
        kit,
        audio_qa,
        summary,
        id: "fte",
        route: "umu11",
        profile: if qa { "qa" } else { "interactive" },
        run: end["run"].as_str().ok_or_else(invalid)?.to_owned(),
        diagnostic: true,
        strict_accepted: false,
        manual_acceptance: "not_assessed",
        qa_input_valid: qa.then_some(true),
        launch_confirmed: true,
        release_valid: true,
        guest_off: true,
        clone_reclaimed: true,
        wine_diagnostics,
        gpu_fences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::symlink;

    const RUN: &str = "1234567890abcdef1234567890abcdef";

    fn sample(qa: bool) -> (Value, Value) {
        let begin = json!({
            "schema":1,"id":"fte","route":"umu11","engine":"FTE SVN 6202",
            "event":"begin","profile":if qa {"qa"} else {"interactive"},
            "run":RUN,"kit_sha256":game_preview::fte_pin(qa).manifest.1,"diagnostic":true,
        });
        let mut end = begin.clone();
        end["event"] = json!("end");
        end["manual_acceptance"] = json!("not_assessed");
        end["panel_schema"] = json!(1);
        for key in [
            "panel_valid",
            "clean_session",
            "launch_confirmed",
            "game_session_valid",
            "route_valid",
            "x64_game",
            "dxvk_valid",
            "dxvk_trace_valid",
            "journal_order_valid",
            "edid_registry_valid",
            "temp_profile_valid",
            "window_log_verified",
            "window_witness_valid",
            "wayland_sdr_valid",
            "strict_wsi_valid",
            "wine_errors_classified",
            "hardware_m4",
            "fte_mapping_valid",
            "presentation_valid",
            "provider_valid",
            "input_transport_complete",
            "action_sequence_valid",
            "play_components_complete",
            "evidence_valid",
            "guest_off",
            "renderer_drained",
            "owned_child_reaped",
            "viewer_released",
            "clone_reclaimed",
            "release_valid",
        ] {
            end[key] = json!(true);
        }
        for key in [
            "forced_group_stop",
            "native_game",
            "strict_accepted",
            "no_diagnostics",
        ] {
            end[key] = json!(false);
        }
        for key in [
            "status",
            "provider_status",
            "host_status",
            "guest_status",
            "viewer_exit",
            "bridge_status",
        ] {
            end[key] = json!(0);
        }
        end["pe_exit_raw"] = json!(1);
        end["game_contexts"] = json!(1);
        end["matched_image_size_maps"] = json!(5);
        end["gpu_fences"] = json!(400);
        end["game"] = json!({"faults":0});
        end["wine_log"] = json!({"err":3, "dxvk_err":0, "other":0, "matches_guest":true});
        end["dxvk"] = json!({"wine_errors":3,"edid":0,"faults":0});
        end["wsi_log"] = json!({"same_output":true, "tags_match":true});
        end["output_trace"] = json!({"logical_outputs":1, "lines_by_pid":{"abcd":[3,7]}});
        end["journal_producers"] = json!({"binding":"verified-window-log-v1","same_pid":false});
        end["input"] = json!({"sent":18,"answered":18,"keys":5,"buttons":1,"relative":2,
                             "locks":1,"focus":1,"rejected":0});
        end["all_input_classes_seen"] = json!(true);
        end["presentation"] = json!({
            "surface_frames":600,"mtl_submitted":400,"presented_nonzero":398,"presented_missing":2,
            "unique_presented":398,"receipt_pending":0,"receipt_overflow":0,"rx_to_presented_samples":398,
            "rx_to_presented_truncated":false,"rx_to_presented_p50_ns":10,"rx_to_presented_p95_ns":20,
            "rx_to_presented_p99_ns":30
        });
        end["qa_movement_valid"] = json!(qa);
        end["qa_virtual_seat_valid"] = json!(qa);
        end["qa_input_valid"] = json!(qa.then_some(true));
        if qa {
            end["qa_lock_valid"] = json!(true);
            end["qa_snapshots_valid"] = json!(true);
            end["move_units"] = json!(130);
            end["yaw_delta_degrees"] = json!(21);
            end["post_turn_presentations"] = json!(104);
        }
        (begin, end)
    }

    #[test]
    fn sustained_mode_needs_its_own_kit_and_completed_guest_proof() {
        let kit = FteKit::Sustain92;
        assert!(kit.runner(false).is_none());
        let (mut start, mut end) = sample(true);
        for v in [&mut start, &mut end] {
            v["kit_sha256"] = json!(kit.pin(true).unwrap().manifest.1);
        }
        let bytes = format!("{start}\n{end}\n").into_bytes();
        assert!(envelope(kit, false, &bytes, 0).is_err());
        assert!(envelope(FteKit::ReadyJournal, true, &bytes, 0).is_err());
        assert!(input_count(kit, true, &end).is_err());
        end["input"] = json!({"sent":92,"answered":92,"keys":18,"buttons":13,"relative":26,
                             "locks":1,"focus":1,"rejected":0});
        for (name, v) in json!({
            "callback_window_valid":true, "callback_window":{"peak":8,"credits":123,
            "drained":122,"turns":130}, "renderer_epochs":1,"ec_bound":true,"ec_run":RUN,
            "contexts_created":2,"contexts_destroyed":2,"runtime_reclaimed":true,
            "sustain_move_units":47.2,"sustain_yaw_degrees":30
        })
        .as_object()
        .unwrap()
        {
            end[name] = v.clone();
        }
        assert_eq!(input_count(kit, true, &end).unwrap(), 92);
        assert!(input_count(FteKit::GameCapacity24, true, &end).is_err());
        for k in [
            "contexts_destroyed",
            "callback_window",
            "ec_run",
            "runtime_reclaimed",
            "sustain_yaw_degrees",
        ] {
            let mut incomplete = end.clone();
            incomplete[k] = Value::Null;
            assert!(input_count(kit, true, &incomplete).is_err(), "{k}");
        }
        end["callback_window"]["peak"] = json!(65);
        assert!(input_count(kit, true, &end).is_err());
    }

    #[test]
    fn audio_diagnostic_never_inherits_play_or_plain_render_receipts() {
        let kit = FteKit::StreamCadence;
        assert!(kit.runner(false).is_none());
        let (mut begin, mut end) = sample(true);
        for v in [&mut begin, &mut end] {
            v["kit_sha256"] = json!(kit.pin(true).unwrap().manifest.1);
        }
        end["play357_trace_valid"] = json!(true);
        end["play357_render_maps"] = json!(true);
        end["play358_prefix_mask"] = json!(0);
        let bytes = format!("{begin}\n{end}\n").into_bytes();
        assert!(envelope(kit, false, &bytes, 0).is_err());
        let candidate = envelope(kit, true, &bytes, 0).unwrap();
        assert!(game(kit, true, &candidate).is_err());
        assert!(envelope(FteKit::GameCapacity24, true, &bytes, 0).is_err());
    }

    #[test]
    fn spool24_binds_both_rows_to_the_selected_seat_and_requires_reclamation() {
        use FteKit::{
            AetherVenus1, AetherVenus2, FTEPayload2, FTEPayload3, GameCapacity24, GameSpool24,
        };
        for (kit, old) in [
            (GameSpool24, GameCapacity24),
            (AetherVenus1, GameSpool24),
            (AetherVenus2, AetherVenus1),
            (FTEPayload2, AetherVenus2),
            (FTEPayload3, FTEPayload2),
        ] {
            check_journal_receipts(kit, old);
        }
    }

    fn check_journal_receipts(kit: FteKit, old: FteKit) {
        for qa in [false, true] {
            let (mut start, mut end) = sample(qa);
            let manifest = kit.pin(qa).unwrap().manifest.1;
            start["kit_sha256"] = json!(manifest);
            end["kit_sha256"] = json!(manifest);
            end["play357_trace_valid"] = json!(true);
            end["play357_render_maps"] = json!(true);
            end["play358_prefix_mask"] = json!(0);
            end["runtime_reclaimed"] = json!(true);
            end["whole_volume_growth_peak"] = json!(120 * 1024 * 1024 - 1);
            end["peak_blob_bytes"] = json!(192 * 1024 * 1024);
            let bytes = format!("{start}\n{end}\n");
            let checked = envelope(kit, qa, bytes.as_bytes(), 0).unwrap();
            let receipt = json!(game(kit, qa, &checked).unwrap());
            assert_eq!(receipt["kit"], json!(kit));
            assert_eq!(receipt["strict_accepted"], false);
            assert_eq!(receipt["manual_acceptance"], "not_assessed");
            assert!(envelope(old, qa, bytes.as_bytes(), 0).is_err());
            assert!(envelope(kit, !qa, bytes.as_bytes(), 0).is_err());
            for wrong in [old.pin(qa).unwrap(), kit.pin(!qa).unwrap()] {
                let (mut first, mut last) = (start.clone(), end.clone());
                first["kit_sha256"] = json!(wrong.manifest.1);
                last["kit_sha256"] = json!(wrong.manifest.1);
                for mixed in [format!("{first}\n{end}\n"), format!("{start}\n{last}\n")] {
                    assert!(envelope(kit, qa, mixed.as_bytes(), 0).is_err());
                }
            }
            for (field, value) in [
                ("runtime_reclaimed", json!(false)),
                ("whole_volume_growth_peak", json!(120 * 1024 * 1024)),
                ("peak_blob_bytes", json!(192 * 1024 * 1024 + 1)),
                ("peak_blob_bytes", Value::Null),
                ("play357_render_maps", json!(false)),
                ("guest_off", json!(false)),
            ] {
                let mut bad = end.clone();
                bad[field] = value;
                assert!(game(kit, qa, &bad).is_err(), "{field}");
            }
        }
    }

    #[test]
    fn cross_generation_and_cross_seat_receipts_are_rejected() {
        use FteKit::{GameCapacity24, Play358};
        for (kit, other) in [(Play358, GameCapacity24), (GameCapacity24, Play358)] {
            for qa in [true, false] {
                let (mut begin, mut end) = sample(qa);
                for v in [&mut begin, &mut end] {
                    v["kit_sha256"] = json!(kit.pin(qa).unwrap().manifest.1);
                }
                let partial = format!("{begin}\n{end}\n").into_bytes();
                assert!(game(kit, qa, &end).is_err());
                end["play357_trace_valid"] = json!(true);
                assert!(game(kit, qa, &end).is_err());
                end["play357_render_maps"] = json!(true);
                end["play358_prefix_mask"] = json!(4);
                assert!(game(kit, qa, &end).is_err());
                end["play358_prefix_mask"] = json!(3);
                assert!(envelope(FteKit::ReadyJournal, qa, &partial, 0).is_err());
                let bytes = format!("{begin}\n{end}\n").into_bytes();
                let accepted = envelope(kit, qa, &bytes, 0).unwrap();
                assert_eq!(game(kit, qa, &accepted).unwrap().kit, kit);
                assert!(envelope(other, qa, &bytes, 0).is_err());
                assert!(envelope(FteKit::ReadyJournal, qa, &bytes, 0).is_err());
                assert!(envelope(kit, !qa, &bytes, 0).is_err());
            }
        }
    }

    #[test]
    fn guest_monitor_failure_precedes_missing_host_timestamps() {
        let (begin, mut end) = sample(true);
        end["status"] = json!(6);
        end["panel_valid"] = json!(false);
        end["clean_session"] = json!(false);
        end["presentation"] = json!({"mtl_submitted": 362, "presented_nonzero": 0});
        let explain = |row: &Value| {
            let bytes = format!("{begin}\n{row}\n");
            failure(FteKit::ReadyJournal, true, bytes.as_bytes(), 6).to_string()
        };
        assert_eq!(explain(&end), NO_DISPLAY_TIMES);
        end["presentation"] = json!({"mtl_submitted":393, "presented_nonzero":0,
            "presented_missing":393, "receipt_pending":0, "receipt_overflow":0});
        end["qa_input_valid"] = json!(false);
        end["post_turn_presentations"] = json!(0);
        assert!(explain(&end).contains("acknowledged all scripted inputs"));
        end["input"]["answered"] = json!(17);
        assert_eq!(explain(&end), NO_DISPLAY_TIMES);
        end["edid_registry_valid"] = json!(false);
        assert_eq!(explain(&end), NO_DISPLAY_TIMES);
        end["dxvk"]["edid"] = json!(1);
        assert!(explain(&end).contains("virtual monitor (EDID)"));
        end["release_valid"] = json!(false);
        assert!(explain(&end).contains("clean shutdown"));
    }

    #[test]
    fn separate_input_scope_and_partial_timing() {
        for qa in [true, false] {
            let (begin, end) = sample(qa);
            let s = format!("{begin}\n{end}\n");
            let receipt = game(
                FteKit::ReadyJournal,
                qa,
                &envelope(FteKit::ReadyJournal, qa, s.as_bytes(), 0).unwrap(),
            )
            .unwrap();
            let view = json!(receipt);
            assert_eq!(view["summary"]["timing_coverage"], "partial");
            assert_eq!(view["summary"]["unreported"], 2);
            assert_eq!(view["wine_diagnostics"], 3);
            assert_eq!(view["qa_input_valid"], json!(qa.then_some(true)));
            assert_eq!(view["manual_acceptance"], "not_assessed");
            assert_eq!(view["strict_accepted"], false);
            assert!(game(FteKit::ReadyJournal, !qa, &end).is_err());
            assert!(envelope(FteKit::ReadyJournal, !qa, s.as_bytes(), 0).is_err());
            assert!(envelope(FteKit::ReadyJournal, qa, s.as_bytes(), 6).is_err());
        }
    }

    #[test]
    fn reject_unbound_log_incomplete_input_and_inconsistent_output() {
        let (_, end) = sample(true);
        for (path, wrong) in [
            ("/journal_producers/binding", json!("unknown")),
            ("/journal_order_valid", json!(false)),
            ("/dxvk/wine_errors", json!(0)),
            ("/wine_log/other", json!(1)),
            ("/output_trace/logical_outputs", json!(2)),
            ("/wsi_log/same_output", json!(false)),
            ("/input/answered", json!(17)),
            ("/input/keys", json!(u64::MAX)),
            ("/move_units", json!(0)),
            ("/qa_lock_valid", json!(false)),
            ("/presentation/presented_missing", json!(0)),
            ("/presentation/receipt_pending", json!(1)),
            ("/presentation/rx_to_presented_p95_ns", json!(35)),
            ("/post_turn_presentations", json!(399)),
            ("/renderer_drained", json!(false)),
            ("/clone_reclaimed", json!(false)),
        ] {
            let mut changed = end.clone();
            *changed.pointer_mut(path).unwrap() = wrong;
            assert!(
                game(FteKit::ReadyJournal, true, &changed).is_err(),
                "{path}"
            );
        }
        let (_, mut interactive) = sample(false);
        interactive["move_units"] = json!(200);
        assert!(game(FteKit::ReadyJournal, false, &interactive).is_err());
    }

    #[test]
    fn exact_pair_and_private_copy_required() {
        let (begin, end) = sample(true);
        let s = format!("{begin}\n{end}\n");
        for bad in [
            s.replace("\"err\":3", "\"err\":2,\"err\":3"),
            s.replace("\"event\":\"begin\"", "\"event\":\"end\""),
            s.replace("not_assessed", "accepted"),
            format!("{s}\n"),
            s.trim_end().to_owned(),
            format!("{s}{}\n", end),
        ] {
            assert!(envelope(FteKit::ReadyJournal, true, bad.as_bytes(), 0).is_err());
        }
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("state/runs").join(RUN);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("begin.json"), format!("{begin}\n")).unwrap();
        let end_path = dir.join("end.json");
        fs::write(&end_path, format!("{end}\n")).unwrap();
        persisted(&root, RUN, s.as_bytes()).unwrap();
        assert!(persisted(&root, RUN, s.replace("\"keys\":5", "\"keys\":4").as_bytes()).is_err());
        fs::rename(&end_path, dir.join("other")).unwrap();
        symlink("other", &end_path).unwrap();
        assert!(persisted(&root, RUN, s.as_bytes()).is_err());
    }
}
