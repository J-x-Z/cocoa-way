//! Interactive Scene12 via UMU11/FEX. The guest checks the application's
//! stdout; only the window log and the host presentation counters cross over.
use super::{BAD, NO_DISPLAY_TIMES, fte, libre};
use crate::game_preview::{scene12_pin, scene12_runner};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{io, path::Path};

const BACKEND: &str = "d3d12-vkd3d32-venus";
const NO_SURFACE_FRAMES: &str =
    "The Scene12 viewer received no surface frames. No display timestamps were reported.";
const LIFECYCLE: &str = "The guest stopped and its temporary files were reclaimed, but Scene12 could not verify the renderer lifecycle (hardware, mappings or epochs).";
const CLEANUP: &str = "Scene12 did not confirm a clean shutdown and cleanup.";

#[derive(Serialize)]
pub(crate) struct Receipt {
    pub summary: libre::LibreStats,
    id: &'static str,
    route: &'static str,
    profile: &'static str,
    backend: &'static str,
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

fn envelope(bytes: &[u8], status: i32) -> io::Result<Value> {
    fte::panel_envelope(
        bytes,
        status,
        scene12_pin().manifest.1,
        false,
        true,
        "scene12",
        "Scene12",
    )
}

pub(super) fn validate(bytes: &[u8]) -> io::Result<Receipt> {
    let end = envelope(bytes, 0)?;
    let runner = scene12_runner().ok_or_else(invalid)?;
    let root = runner.parent().and_then(Path::parent).ok_or_else(invalid)?;
    let run = end["run"].as_str().ok_or_else(invalid)?;
    fte::persisted(root, run, bytes)?;
    game(&end)
}

fn window_log(end: &Value, errors: u64) -> bool {
    let wine = &end["wine_log"];
    let total = ["device_init", "optional_wayland", "accessibility"]
        .into_iter()
        .try_fold(0u64, |n, key| n.checked_add(wine[key].as_u64()?));
    wine["classified_counts"] == true
        && total == Some(errors)
        && errors <= 64
        && end["wsi_log"]["scale_mask"] == 1
        && end["wsi_log"]["endpoints"] == true
        && end["wsi_log"]["per_process_order"] == true
        && matches!(end["play358_prefix_mask"].as_u64(), Some(0..=3))
        && matches!(end["window_log_chunks"].as_u64(), Some(1..=15_000))
        && matches!(end["window_log_bytes"].as_u64(), Some(1..=4_194_304))
        && end["window_log_sha256"].as_str().is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Phase {
    games: u32,
    probes: u32,
    peak: u32,
    maps: u32,
    peak_bytes: u32,
    submissions: u32,
    fences: u32,
}

// One rendering generation, plus discovery probes which may close the
// renderer before or after it. Sum work; never sum concurrency or byte peaks.
fn renderer(end: &Value) -> bool {
    let Ok(phases) = Vec::<Phase>::deserialize(&end["renderer_phases"]) else {
        return false;
    };
    if !(1..=5).contains(&phases.len()) || end["renderer_epochs"] != phases.len() as u64 {
        return false;
    }
    let (mut games, mut probes, mut maps) = (0u32, 0u32, 0u32);
    let (mut peak, mut peak_bytes) = (0u32, 0u32);
    let (mut submissions, mut fences) = (0u64, 0u64);
    for p in phases {
        if p.games > 1
            || p.probes > 4
            || !(1..=4.min(p.games + p.probes)).contains(&p.peak)
            || p.maps != 15 * p.games + 2 * p.probes
            || p.submissions < p.probes
            || p.peak_bytes > 192 * 1024 * 1024
        {
            return false;
        }
        if p.games == 0 {
            if p.fences != 0
                || p.submissions > 3 * p.probes
                || !(1_196_032..=1_196_032 * p.probes).contains(&p.peak_bytes)
            {
                return false;
            }
        } else if p.fences < 384
            || p.peak_bytes < 8_339_456
            || u64::from(p.submissions) < u64::from(p.fences) + u64::from(p.probes) + 4
        {
            return false;
        }
        games += p.games;
        probes += p.probes;
        maps += p.maps;
        peak = peak.max(p.peak);
        peak_bytes = peak_bytes.max(p.peak_bytes);
        submissions += u64::from(p.submissions);
        fences += u64::from(p.fences);
    }
    games == 1
        && (3..=4).contains(&probes)
        && end["d3d12_mapping_valid"] == true
        && end["hardware_m4"] == true
        && end["renderer_drained"] == true
        && end["game_contexts"] == games
        && end["probe_contexts"] == probes
        && end["contexts_created"] == games + probes
        && end["contexts_destroyed"] == games + probes
        && end["peak_contexts"] == peak
        && end["matched_maps"] == maps
        && end["matched_image_size_maps"] == 8
        && end["mapped_device_peak_bytes"] == 8_339_456
        && end["peak_blob_bytes"] == peak_bytes
        && end["renderer_submissions"] == submissions
        && end["gpu_fences"] == fences
}

fn game(end: &Value) -> io::Result<Receipt> {
    let (wine_diagnostics, gpu_fences) = fte::window_counts(end)?;
    if end["backend"] != BACKEND
        || end["guest_window_result_valid"] != true
        || end["proton_timeout_exit"] != 0
        || end["pe_exit_raw"] != 0
        || end["pe_exit_source"] != "guest-validated-stdout"
        || end["vkd3d_trace_valid"] != true
        || end["vkd3d_valid"] != true
        || end["pointer_protocols_advertised"] != true
        || !window_log(end, wine_diagnostics)
        || !fte::bounded_runtime(end)
        || !renderer(end)
    {
        return Err(invalid());
    }
    if end.get("qa_input_valid") != Some(&Value::Null)
        || end.get("action_sequence_valid") != Some(&Value::Null)
        || [
            "qa_virtual_seat_valid",
            "qa_movement_valid",
            "qa_lock_valid",
            "qa_snapshots_valid",
            "move_units",
            "yaw_delta_degrees",
            "post_turn_presentations",
        ]
        .iter()
        .any(|&k| end.get(k).is_some())
    {
        return Err(invalid());
    }
    let summary = fte::presentation(end, fte::input_packets(end)?)?;
    Ok(Receipt {
        summary,
        id: "scene12",
        route: "umu11",
        profile: "interactive",
        backend: BACKEND,
        run: end["run"].as_str().ok_or_else(invalid)?.to_owned(),
        diagnostic: true,
        strict_accepted: false,
        manual_acceptance: "not_assessed",
        qa_input_valid: None,
        launch_confirmed: true,
        release_valid: true,
        guest_off: true,
        clone_reclaimed: true,
        wine_diagnostics,
        gpu_fences,
    })
}

pub(super) fn failure(bytes: &[u8], status: i32) -> io::Error {
    if !matches!(status, 5 | 6) {
        return invalid();
    }
    let Ok(end) = envelope(bytes, status) else {
        return invalid();
    };
    let p = &end["presentation"];
    let msg = if end["provider_valid"] != true {
        "Scene12 could not verify the Vulkan renderer on this Mac."
    } else if end["forced_group_stop"] != false
        || [
            "guest_off",
            "owned_child_reaped",
            "clone_reclaimed",
            "runtime_reclaimed",
        ]
        .iter()
        .any(|&key| end[key] != true)
    {
        CLEANUP
    } else if end["host_status"] == 0
        && end["viewer_exit"] == 0
        && end["guest_window_result_valid"] == true
        && end["presentation_valid"] == true
        && end["input_transport_complete"] == true
        && !renderer(&end)
    {
        LIFECYCLE
    } else if end["release_valid"] != true
        || end["renderer_drained"] != true
        || end["viewer_released"] != true
    {
        CLEANUP
    } else if end["window_log_verified"] == false || end["journal_order_valid"] == false {
        "Scene12 could not verify its window log."
    } else if end["vkd3d_valid"] == false || end["strict_wsi_valid"] == false {
        "Scene12 could not verify its Direct3D 12 output."
    } else if end["guest_window_result_valid"] == false {
        "Scene12 did not confirm the application's window result and clean exit."
    } else if end["presentation_valid"] == false {
        if p["surface_frames"] == 0
            && p["mtl_submitted"] == 0
            && p["presented_nonzero"] == 0
            && p["presented_missing"] == 0
            && p["unique_presented"] == 0
            && p["rx_to_presented_samples"] == 0
        {
            NO_SURFACE_FRAMES
        } else if p["presented_nonzero"] == 0
            && p["mtl_submitted"].as_u64().is_some_and(|n| n > 0)
            && p["mtl_submitted"] == p["presented_missing"]
        {
            NO_DISPLAY_TIMES
        } else {
            "The game window did not report enough displayed frames."
        }
    } else if end["input_transport_complete"] == false {
        "Scene12 did not confirm all local input events."
    } else if !renderer(&end) {
        LIFECYCLE
    } else {
        BAD
    };
    io::Error::other(msg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> (Value, Value) {
        let begin = json!({
            "event":"begin", "id":"scene12", "schema":1, "profile":"interactive",
            "route":"umu11", "engine":"Scene12", "run":"1234567890abcdef1234567890abcdef",
            "diagnostic":true, "kit_sha256":scene12_pin().manifest.1
        });
        let mut end = begin.clone();
        for key in [
            "panel_valid",
            "clean_session",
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
            "runtime_reclaimed",
            "release_valid",
            "guest_window_result_valid",
            "vkd3d_trace_valid",
            "vkd3d_valid",
            "pointer_protocols_advertised",
            "d3d12_mapping_valid",
        ] {
            end[key] = json!(true);
        }
        for key in [
            "status",
            "provider_status",
            "host_status",
            "guest_status",
            "viewer_exit",
            "bridge_status",
            "proton_timeout_exit",
            "pe_exit_raw",
        ] {
            end[key] = json!(0);
        }
        let fields = json!({
            "event":"end", "backend":"d3d12-vkd3d32-venus", "panel_schema":1,
            "strict_accepted":false, "manual_acceptance":"not_assessed", "qa_input_valid":null,
            "action_sequence_valid":null, "forced_group_stop":false, "native_game":false,
            "pe_exit_source":"guest-validated-stdout", "play358_prefix_mask":2,
            "window_log_sha256":"a".repeat(64), "window_log_bytes":6000, "window_log_chunks":3,
            "wsi_log":{"same_output":true,"tags_match":true,"scale_mask":1,
                       "endpoints":true,"per_process_order":true},
            "output_trace":{"logical_outputs":1}, "journal_producers":{"binding":"verified-window-log-v1"},
            "wine_log":{"err":21,"device_init":6,"optional_wayland":13,"accessibility":2,
                        "classified_counts":true,"other":0,"dxvk_err":0},
            "no_diagnostics":false, "whole_volume_growth_peak":1024, "gpu_fences":1925,
            "game_contexts":1, "renderer_epochs":1, "contexts_created":4, "contexts_destroyed":4,
            "peak_contexts":4, "probe_contexts":3, "matched_maps":21, "matched_image_size_maps":8,
            "mapped_device_peak_bytes":8339456, "peak_blob_bytes":30949376
        });
        end.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        end["renderer_submissions"] = json!(4312);
        end["renderer_phases"] = json!([{
            "games":1, "probes":3, "peak":4, "maps":21, "peak_bytes":30949376,
            "submissions":4312, "fences":1925
        }]);
        end["all_input_classes_seen"] = json!(false);
        end["input"] = json!({"keys":0,"buttons":0,"relative":0,"locks":0,"focus":1,
                             "sent":1,"answered":1,"rejected":0});
        end["presentation"] = json!({
            "surface_frames":385,"mtl_submitted":385,"presented_nonzero":384,"presented_missing":1,
            "unique_presented":384,"receipt_pending":0,"receipt_overflow":0,
            "rx_to_presented_samples":384,"rx_to_presented_truncated":false,
            "rx_to_presented_p50_ns":20,"rx_to_presented_p95_ns":26,"rx_to_presented_p99_ns":36
        });
        (begin, end)
    }

    #[test]
    fn interactive_pair_is_bound_and_partial_is_not_manual_acceptance() {
        let (begin, end) = sample();
        let wire = format!("{begin}\n{end}\n");
        let value = envelope(wire.as_bytes(), 0).unwrap();
        let result = serde_json::to_value(game(&value).unwrap()).unwrap();
        assert_eq!(result["summary"]["timing_coverage"], "partial");
        assert_eq!(result["summary"]["unreported"], 1);
        assert_eq!(result["manual_acceptance"], "not_assessed");
        assert_eq!(result["strict_accepted"], false);
        assert!(result.get("window_log_sha256").is_none());
        for bad in [
            wire.replace("scene12", "fte"),
            wire.replace("interactive", "qa"),
            wire.replace(scene12_pin().manifest.1, &"0".repeat(64)),
            wire.replace("\"err\":21", "\"err\":0,\"err\":21"),
        ] {
            assert!(envelope(bad.as_bytes(), 0).is_err());
        }
    }

    #[test]
    fn rejects_inconsistent_driver_input_and_resource_evidence() {
        let (_, end) = sample();
        for (path, wrong) in [
            ("/backend", json!("d3d11-dxvk26")),
            ("/pe_exit_raw", json!(1)),
            ("/proton_timeout_exit", json!(124)),
            ("/vkd3d_trace_valid", json!(false)),
            ("/wsi_log/scale_mask", json!(2)),
            ("/wine_log/err", json!(22)),
            ("/window_log_sha256", json!("bad")),
            ("/qa_input_valid", json!(true)),
            ("/action_sequence_valid", json!(true)),
            ("/input/answered", json!(0)),
            ("/presentation/receipt_pending", json!(1)),
            ("/matched_image_size_maps", json!(5)),
            ("/contexts_destroyed", json!(3)),
            ("/gpu_fences", json!(383)),
            ("/whole_volume_growth_peak", json!(125829120)),
            ("/runtime_reclaimed", json!(false)),
            ("/clone_reclaimed", json!(false)),
        ] {
            let mut bad = end.clone();
            *bad.pointer_mut(path).unwrap() = wrong;
            assert!(game(&bad).is_err(), "{path}");
        }
    }

    #[test]
    fn probe_maps_are_bound_to_complete_generations() {
        let (_, mut end) = sample();
        for (created, destroyed, peak, probes, maps, valid) in [
            (4, 4, 4, 3, 21, true),
            (5, 5, 4, 4, 23, true),
            (4, 4, 4, 3, 23, false),
            (5, 5, 4, 4, 21, false),
            (5, 4, 4, 4, 23, false),
            (5, 5, 5, 4, 23, false),
            (5, 5, 4, 3, 23, false),
            (6, 6, 4, 5, 25, false),
        ] {
            end["contexts_created"] = json!(created);
            end["contexts_destroyed"] = json!(destroyed);
            end["peak_contexts"] = json!(peak);
            end["probe_contexts"] = json!(probes);
            end["matched_maps"] = json!(maps);
            end["renderer_phases"][0]["probes"] = json!(probes);
            end["renderer_phases"][0]["maps"] = json!(maps);
            end["renderer_phases"][0]["peak"] = json!(peak);
            assert_eq!(
                game(&end).is_ok(),
                valid,
                "{created}/{destroyed}/{peak}/{probes}/{maps}"
            );
        }
    }

    #[test]
    fn probe_epochs_on_either_side_are_counted_once() {
        let (begin, mut end) = sample();
        let probe = json!({"games":0,"probes":1,"peak":1,"maps":2,"peak_bytes":1196032,
                           "submissions":2,"fences":0});
        let render = json!({"games":1,"probes":2,"peak":3,"maps":19,"peak_bytes":29753344,
                            "submissions":4294,"fences":1927});
        end["renderer_epochs"] = json!(2);
        end["peak_contexts"] = json!(3);
        end["peak_blob_bytes"] = json!(29753344);
        end["renderer_submissions"] = json!(4296);
        end["gpu_fences"] = json!(1927);
        for phases in [json!([probe, render]), json!([render, probe])] {
            end["renderer_phases"] = phases;
            assert!(game(&end).is_ok());
        }
        for (path, bad) in [
            ("/renderer_phases/1/fences", json!(1)),
            ("/renderer_phases/0/maps", json!(21)),
            ("/renderer_phases/1/games", json!(1)),
            ("/renderer_epochs", json!(1)),
            ("/renderer_submissions", json!(4294)),
            ("/peak_contexts", json!(4)),
            ("/peak_blob_bytes", json!(30949376)),
        ] {
            let mut changed = end.clone();
            *changed.pointer_mut(path).unwrap() = bad;
            assert!(game(&changed).is_err(), "{path}");
        }
        end["status"] = json!(6);
        for key in [
            "release_valid",
            "renderer_drained",
            "viewer_released",
            "hardware_m4",
            "d3d12_mapping_valid",
            "panel_valid",
            "clean_session",
            "evidence_valid",
        ] {
            end[key] = json!(false);
        }
        let reason = |e: &Value| failure(format!("{begin}\n{e}\n").as_bytes(), 6).to_string();
        assert_eq!(reason(&end), LIFECYCLE);
        for k in [
            "guest_off",
            "clone_reclaimed",
            "runtime_reclaimed",
            "owned_child_reaped",
        ] {
            let mut changed = end.clone();
            changed[k] = json!(false);
            assert_eq!(reason(&changed), CLEANUP);
        }
    }

    #[test]
    fn absent_timestamps_are_not_frames_or_an_unbound_failure() {
        let (begin, mut end) = sample();
        end["presentation"] = json!({
            "surface_frames":385,"mtl_submitted":385,"presented_nonzero":0,"presented_missing":385,
            "unique_presented":0,"receipt_pending":0,"receipt_overflow":0,
            "rx_to_presented_samples":0,"rx_to_presented_truncated":false,
            "rx_to_presented_p50_ns":null,"rx_to_presented_p95_ns":null,"rx_to_presented_p99_ns":null
        });
        assert!(game(&end).is_err());
        end["status"] = json!(6);
        for key in [
            "presentation_valid",
            "panel_valid",
            "clean_session",
            "evidence_valid",
            "launch_confirmed",
            "play_components_complete",
        ] {
            end[key] = json!(false);
        }
        let wire = format!("{begin}\n{end}\n");
        assert_eq!(failure(wire.as_bytes(), 6).to_string(), NO_DISPLAY_TIMES);
        assert_eq!(failure(wire.as_bytes(), 5).to_string(), BAD);
        assert!(envelope(wire.as_bytes(), 0).is_err());

        // A drained renderer does not imply even one surface reached the viewer.
        for key in ["surface_frames", "mtl_submitted", "presented_missing"] {
            end["presentation"][key] = json!(0);
        }
        end["contexts_created"] = json!(5);
        end["contexts_destroyed"] = json!(5);
        end["probe_contexts"] = json!(4);
        end["matched_maps"] = json!(23);
        end["renderer_phases"][0]["probes"] = json!(4);
        end["renderer_phases"][0]["maps"] = json!(23);
        let wire = format!("{begin}\n{end}\n");
        assert_eq!(failure(wire.as_bytes(), 6).to_string(), NO_SURFACE_FRAMES);
        assert!(game(&end).is_err());
        end["release_valid"] = json!(false);
        let wire = format!("{begin}\n{end}\n");
        assert_ne!(failure(wire.as_bytes(), 6).to_string(), NO_SURFACE_FRAMES);
    }
}
