//! Offline selection policy. No SDK or device is opened by MCP.
use serde_json::{Value, json};

pub const MODES: &[&str] = &[
    "automatic",
    "native",
    "aetherlang",
    "experimental",
    "diagnostic",
];
pub const WORKLOADS: &[&str] = &[
    "virtio-input",
    "xrgb-1080p",
    "xrgb-dirty",
    "padded-2x-gamma",
    "padded-2x-gamma-dirty",
    "resource-turnover",
    "guest-presentation",
    "surface-commit",
    "surface-delta",
    "wayland-motion",
    "game-pacing",
];
pub const D9_BUILD: &str = "83fd9e4";

pub fn pins() -> Value {
    serde_json::from_str(include_str!("../native/aether-pins.json")).expect("invalid built-in pins")
}

pub fn plan(workload: Option<&str>, mode: Option<&str>) -> Result<Value, String> {
    let Some(name) = workload else {
        if mode.is_some() {
            return Err("Choose a workload before specifying the mode.".into());
        }
        return Ok(
            json!({"workloads":WORKLOADS, "modes":MODES,"sdk_required":false,
            "execution":"none","default":"native","scope":"offline development guide"}),
        );
    };
    let mode = mode.unwrap_or("automatic");
    if !WORKLOADS.contains(&name) || !MODES.contains(&mode) {
        return Err("Unknown workload or mode. Use acceleration-plan to list options.".into());
    }
    let (component, scope, test) = match name {
        "wayland-motion" => (
            "surface",
            "Fixed-size wl_pointer.motion encoding against direct C; not device or dispatch latency",
            "python3 -B scripts/test-aether-native.py --sdk DIR --samples SAMPLES --opt-in",
        ),
        "surface-commit" | "surface-delta" => (
            "surface",
            "Local C admission, mapping and pixel copies; not VM transport or presentation",
            "python3 -B scripts/test-aether-native.py --sdk DIR --samples SAMPLES",
        ),
        "virtio-input" => (
            "systems",
            "HVF split queue, EL1 test driver; not desktop latency",
            "scripts/test-aether-input.py --sdk DIR",
        ),
        "resource-turnover" => (
            "graphics",
            "Observed allocation prefix with synthetic releases",
            "scripts/test-aether-pool.py --sdk DIR --traces TRACE",
        ),
        "guest-presentation" => (
            "graphics",
            "Linux Vulkan lab only; no demonstrated end-to-end win",
            "bash G2/Stress/Owner.sh --allow-boot p0NN --aether-present (isolated GPU checkout only)",
        ),
        "game-pacing" => (
            "graphics",
            "Development-only shadow replay on native macOS arm64. Windows ARM64 and Linux ARM64 share the host path; no guest SDK or verified game run.",
            "python3 -B scripts/aether-d9.py --sdk BUNDLE_DIR --timeline TRACE --strict --period-ns 1",
        ),
        _ => (
            "graphics",
            "Offscreen Metal parity and timings, not scanout",
            "scripts/aether-graphics.py --sdk DIR",
        ),
    };
    let pins = pins();
    let package = &pins[component];
    let selection = match mode {
        "automatic" | "native" => "native",
        "diagnostic" => "compare-only",
        _ => "opt-in-lab-only",
    };
    let bundle = &pins["host-bundles"][D9_BUILD];
    let (build, manifest, check) = if name == "game-pacing" {
        (
            D9_BUILD,
            &bundle[component],
            "graphics-d9 BUNDLE_DIR".to_owned(),
        )
    } else {
        let key = if name == "wayland-motion" {
            name
        } else {
            "default"
        };
        let build = package[key].as_str().ok_or("Missing pinned SDK build.")?;
        (
            build,
            &package["manifests"][build],
            format!("{component} DIR"),
        )
    };
    let mut result = json!({
        "workload":name, "mode":mode, "selection":selection, "fallback":"native",
        "product_backend_changed":false, "execution":"none", "sdk_checked":false,
        "experiment":{"component":component, "abi":package["abi"], "build":build,
            "manifest_sha256":manifest.as_str().ok_or("Missing pinned SDK manifest.")?,
            "host":"macOS arm64", "scope":scope, "source_test":test},
        "local_verification":format!("cocoa-wayctl acceleration-check {check}"),
    });
    if name == "game-pacing" {
        result["experiment"]["candidate"] = bundle["candidate"].clone();
        result["experiment"]["bundle_manifest_sha256"] = json!(
            bundle["manifest"]
                .as_str()
                .ok_or("Missing D9 bundle pin.")?
        );
        result["comparison"] = json!({
            "trace":"Real single-window CSV or JSONL (kind,serial,ns), one monotonic clock. Strictly increasing positive offer serials, one finish per submitted serial, input events (serial may be 0).",
            "order":"One slot, 1 ns for order only. Repeat at the recorded period. Match finish to a live SUBMIT by serial; stop at the first mismatch, no backfill.",
            "visibility":"Prefer per-frame visibility and Metal presentedTime by serial. A finish is not presentation; missing visibility is unmeasured.",
            "decision":"Keep native; no GPU texture readback. Do not attribute gains to identical 38887b5 and D9 host libraries.",
            "next":"For a separate live test, fix game, input, quality and FIFO/credits. Compare 1 vs 2 frames in flight on input-to-visible p95 and drops."
        });
    }
    Ok(result)
}
