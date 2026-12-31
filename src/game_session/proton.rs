//! Offline x64 PE on Linux. A valid game stream need not cover the window's startup frames.
use super::{BAD, DisplayTiming, receipt_pair};
use crate::game_preview::ProtonKit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;

const EXE: &str = "7dee0bdc6ebc20cd036b018fe697cf03531f3a59e6d2e7afc06bc6c2867b3343";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Stats {
    pub experiment: ProtonKit,
    pub game_presented: u64,
    pub input_pairs: u64,
    pub readbacks: u64,
    pub diagnostic_free: bool,
    pub display: DisplayTiming,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Action {
    action: String,
    frame: u64,
    emit_to_presented_us: u64,
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    backend: &'static str,
    qa: bool,
    run: String,
    report_sha256: String,
    pub summary: Stats,
    actions: [Action; 3],
    gpu_fences: u64,
    peak_blob_bytes: u64,
    diagnostics: Counters,
}

#[derive(Deserialize, Serialize)]
struct Counters {
    primitive_restart: u64,
    vulkan_errors: u64,
    metal_warnings: u64,
    wine_errors: u64,
    dxgi_errors: u64,
}

fn bad() -> io::Error {
    io::Error::other(BAD)
}

fn pair(kit: ProtonKit, bytes: &[u8]) -> io::Result<Value> {
    let (start, end) = receipt_pair(kit.manifest(), true, bytes)?;
    if start["event"] != "start"
        || end["event"] != "end"
        || [&start, &end].iter().any(|v| {
            v["id"] != "sopwith-proton12"
                || match kit {
                    ProtonKit::R24 => v.get("experiment").is_some(),
                    ProtonKit::R26 => v["experiment"] != "R26",
                }
                || v["pe_sha256"] != EXE
                || v["renderer"] != "direct3d12"
                || v["strict_accepted"] != false
                || v["evidence_dir"]
                    != format!("{}/G2/evidence", v["run"].as_str().unwrap_or_default())
        })
    {
        return Err(bad());
    }
    Ok(end)
}

pub(super) fn failure(kit: ProtonKit, bytes: &[u8]) -> io::Error {
    let Ok(end) = pair(kit, bytes) else {
        return bad();
    };
    io::Error::other(match end["phase"].as_str() {
        Some("cleanup") => "The Proton test could not confirm temporary disk removal.",
        Some("receipt") => "The Proton test returned incomplete game, input or display results.",
        _ => "The Proton test stopped before the game finished.",
    })
}

const STATIC_CORE: &str = "27ffb9b2965c25633d9122294e981c1c0fec5ec03e606155f0ba497edf62772f";

// The static-list experiment is only valid for this PE and workload. R24's
// completed game stream on its own is not proof of the D3D12/Vulkan mapping.
fn static_checks(e: &Value, counters: &Counters) -> bool {
    let topo = &e["topology"];
    e["core_sha256"] == STATIC_CORE
        && e["r24_game_gates"] == true
        && topo["verified"] == true
        && topo["static_list_vulkan_counts"] == serde_json::json!({"0":165,"1":165,"3":165})
        && topo["first_static_d3d_vk"] == serde_json::json!([4, 3])
        && topo.get("first_fallback_d3d_vk") == Some(&Value::Null)
        && e["diagnostics"]["x11"] == false
        && counters.primitive_restart == 0
        && counters.vulkan_errors == 0
        && counters.dxgi_errors == 0
}

pub(super) fn validate(kit: ProtonKit, bytes: &[u8]) -> io::Result<Receipt> {
    let e = pair(kit, bytes)?;
    let n = |field: &str| e[field].as_u64().ok_or_else(bad);
    let digest = e["report_sha256"].as_str().ok_or_else(bad)?;
    let actions: [Action; 3] = serde_json::from_value(e["actions"].clone()).map_err(|_| bad())?;
    let diagnostics: Counters =
        serde_json::from_value(e["diagnostics"].clone()).map_err(|_| bad())?;
    let diagnostic_free = e["diagnostic_free"].as_bool().ok_or_else(bad)?;
    let display = DisplayTiming::checked(
        n("gpu_frames")?,
        n("presented_timestamps")?,
        n("unreported")?,
    )?;
    if (kit == ProtonKit::R26 && !static_checks(&e, &diagnostics))
        || digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || e["phase"] != "complete"
        || e.get("error") != Some(&Value::Null)
        || [
            "passed",
            "hardware_d3d12",
            "strict_wsi",
            "game_input",
            "guest_off",
            "renderer_drained",
            "viewer_released",
            "private_disk_removed",
        ]
        .iter()
        .any(|&k| e[k] != true)
        || ["status", "pe_exit", "guest_exit", "viewer_exit"]
            .iter()
            .any(|&k| e[k] != 0)
        || ["game_frames", "game_matched", "game_presented"]
            .iter()
            .any(|&k| e[k] != 301)
        || ["readbacks", "key_edges", "key_acks"]
            .iter()
            .any(|&k| e[k] != 6)
        || e["pe_events"] != 12
        || e["input_pairs"] != 3
        || display.presented_timestamps < 301
        || n("gpu_fences")? == 0
        || n("peak_blob_bytes")? == 0
        || actions
            .iter()
            .zip([("fire", 3), ("bomb", 35), ("home", 146)])
            .any(|(a, (name, frame))| {
                a.action != name || a.frame != frame || a.emit_to_presented_us == 0
            })
        || (diagnostic_free
            && [
                diagnostics.primitive_restart,
                diagnostics.vulkan_errors,
                diagnostics.metal_warnings,
                diagnostics.wine_errors,
                diagnostics.dxgi_errors,
            ]
            .iter()
            .any(|&v| v != 0))
    {
        return Err(bad());
    }
    Ok(Receipt {
        backend: "linux-arm64-fex-proton11-vkd3d-wayland",
        qa: true,
        run: e["run"].as_str().ok_or_else(bad)?.to_owned(),
        report_sha256: digest.to_owned(),
        summary: Stats {
            experiment: kit,
            game_presented: n("game_presented")?,
            input_pairs: n("input_pairs")?,
            readbacks: n("readbacks")?,
            diagnostic_free,
            display,
        },
        actions,
        gpu_fences: n("gpu_fences")?,
        peak_blob_bytes: n("peak_blob_bytes")?,
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn records() -> (Value, Value) {
        let run = "a2".repeat(16);
        let start = json!({"event":"start","schema":1, "run":run, "id":"sopwith-proton12",
            "profile":"qa","diagnostic":true, "strict_accepted":false, "kit_sha256":ProtonKit::R24.manifest(),
            "pe_sha256":EXE,"renderer":"direct3d12","evidence_dir":format!("{run}/G2/evidence")});
        let mut end = start.clone();
        let result = json!({
            "event":"end", "status":0, "passed":true, "phase":"complete", "error":null,
            "report_sha256":"c2".repeat(32), "game_frames":301,"game_matched":301, "game_presented":301,
            "gpu_frames":304, "presented_timestamps":303, "unreported":1,
            "hardware_d3d12":true, "strict_wsi":true, "game_input":true, "guest_off":true,
            "renderer_drained":true, "viewer_released":true, "private_disk_removed":true,
            "guest_exit":0,"viewer_exit":0,"pe_exit":0, "readbacks":6,"pe_events":12,
            "key_edges":6, "key_acks":6, "input_pairs":3,"gpu_fences":780,"peak_blob_bytes":10000,
            "diagnostic_free":false,
            "diagnostics":{"metal_warnings":2,"primitive_restart":1,"wine_errors":0,"dxgi_errors":0,"vulkan_errors":1},
            "actions":[{"action":"fire","frame":3,"emit_to_presented_us":13201},
                       {"action":"bomb","frame":35,"emit_to_presented_us":11892},
                       {"action":"home","frame":146,"emit_to_presented_us":10342}]
        });
        end.as_object_mut()
            .unwrap()
            .extend(result.as_object().unwrap().clone());
        (start, end)
    }

    #[test]
    fn static_route_is_bound_to_both_records_and_diagnostics() {
        let (mut start, mut end) = records();
        for record in [&mut start, &mut end] {
            record["kit_sha256"] = json!(ProtonKit::R26.manifest());
            record["experiment"] = json!("R26");
        }
        end["r24_game_gates"] = json!(true);
        end["core_sha256"] = json!(STATIC_CORE);
        end["topology"] = json!({
            "verified":true, "static_list_vulkan_counts":{"0":165, "1":165, "3":165},
            "first_static_d3d_vk":[4,3], "first_fallback_d3d_vk":null
        });
        end["diagnostics"] = json!({"metal_warnings":6,"primitive_restart":0,"wine_errors":21,
                                    "dxgi_errors":0,"vulkan_errors":0,"x11":false});
        let check =
            |a: &Value, b: &Value| validate(ProtonKit::R26, format!("{a}\n{b}\n").as_bytes());
        let result = check(&start, &end).unwrap();
        assert_eq!(result.summary.experiment, ProtonKit::R26);
        assert!(!result.summary.diagnostic_free);
        assert!(validate(ProtonKit::R24, format!("{start}\n{end}\n").as_bytes()).is_err());
        for field in ["experiment", "kit_sha256"] {
            let mut changed = start.clone();
            changed.as_object_mut().unwrap().remove(field);
            assert!(check(&changed, &end).is_err());
        }
        for (path, value) in [
            ("/experiment", json!("R24")),
            ("/core_sha256", json!(ProtonKit::R24.manifest())),
            ("/r24_game_gates", json!(false)),
            ("/topology/verified", json!(false)),
            ("/topology/static_list_vulkan_counts/1", json!(164)),
            ("/topology/first_static_d3d_vk", json!([3, 4])),
            ("/topology/first_fallback_d3d_vk", json!([5, 4])),
            ("/diagnostics/x11", json!(true)),
            ("/diagnostics/primitive_restart", json!(1)),
            ("/diagnostics/vulkan_errors", json!(1)),
            ("/diagnostics/dxgi_errors", json!(1)),
        ] {
            let mut changed = end.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(check(&start, &changed).is_err(), "{path}");
        }
        end["topology"]
            .as_object_mut()
            .unwrap()
            .remove("first_fallback_d3d_vk");
        assert!(check(&start, &end).is_err());
    }

    #[test]
    fn supports_window_startup_gap_but_not_game_loss() {
        let (start, end) = records();
        let result = validate(ProtonKit::R24, format!("{start}\n{end}\n").as_bytes()).unwrap();
        assert_eq!(result.summary.game_presented, 301);
        assert_eq!(result.summary.display.unreported, 1);
        assert!(!result.summary.diagnostic_free);
        for (k, v) in [
            ("run", json!("a1".repeat(16))),
            ("evidence_dir", json!("../G2/evidence")),
            ("renderer", json!("software")),
            ("diagnostic_free", json!(true)),
            ("pe_sha256", json!("")),
            ("key_acks", json!(5)),
            ("readbacks", json!(5)),
            ("game_presented", json!(300)),
            ("renderer_drained", json!(false)),
            ("private_disk_removed", json!(false)),
            ("gpu_frames", json!(305)),
            ("passed", json!(false)),
            ("hardware_d3d12", json!(false)),
            ("strict_wsi", json!(false)),
        ] {
            let mut bad = end.clone();
            bad[k] = v;
            assert!(
                validate(ProtonKit::R24, format!("{start}\n{bad}\n").as_bytes()).is_err(),
                "{k}"
            );
        }
        let mut swapped = end.clone();
        swapped["actions"].as_array_mut().unwrap().swap(0, 1);
        assert!(validate(ProtonKit::R24, format!("{start}\n{swapped}\n").as_bytes()).is_err());
        assert!(
            validate(
                ProtonKit::R24,
                format!("{start}\n{end}\n{end}\n").as_bytes()
            )
            .is_err()
        );
    }
}
