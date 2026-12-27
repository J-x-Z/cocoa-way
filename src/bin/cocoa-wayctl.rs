use std::path::PathBuf;

#[path = "../acceleration.rs"]
mod acceleration;
#[path = "../app_runtime.rs"]
mod app_runtime;
#[path = "../guest_desktop.rs"]
mod guest_desktop;
#[path = "../runtime_guide.rs"]
mod runtime_guide;
#[path = "../acceleration/check.rs"]
mod sdk_check;
#[path = "../transport_plan.rs"]
mod transport_plan;

#[path = "../control_client.rs"]
mod control_client;
#[allow(dead_code)]
#[path = "../control_protocol.rs"]
mod control_protocol;

use control_client::send_request;
use control_protocol::{ControlRequest, ControlResponse};

fn main() {
    match run() {
        Ok(response) => {
            let json = if std::env::args().any(|argument| argument == "--json") {
                serde_json::to_string(&response)
            } else {
                serde_json::to_string_pretty(&response)
            };
            match json {
                Ok(json) => println!("{json}"),
                Err(error) => fail(&format!("failed to encode response: {error}")),
            }
            if !response.ok {
                std::process::exit(1);
            }
        }
        Err(error) => fail(&error),
    }
}

fn run() -> Result<ControlResponse, String> {
    let mut arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if arguments
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        print_help();
        std::process::exit(0);
    }
    arguments.retain(|argument| argument != "--json");

    let mut socket = control_client::default_socket_path();
    let mut limit = 100usize;
    let mut positional = Vec::new();
    let mut index = 0usize;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--socket" => {
                index += 1;
                socket = arguments
                    .get(index)
                    .map(PathBuf::from)
                    .ok_or_else(|| "--socket requires a path".to_string())?;
            }
            "--limit" => {
                index += 1;
                limit = arguments
                    .get(index)
                    .ok_or_else(|| "--limit requires a number".to_string())?
                    .parse::<usize>()
                    .map_err(|_| "--limit must be a positive integer".to_string())?;
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown option: {option}"));
            }
            value => positional.push(value.to_string()),
        }
        index += 1;
    }

    let command = positional
        .first()
        .cloned()
        .ok_or_else(|| "missing command; run cocoa-wayctl --help".to_string())?;
    if let Some(value) = local(&command, &positional[1..])? {
        return Ok(ControlResponse::success(command, value));
    }
    let session = positional.get(1).cloned();
    if positional.len() > 2 {
        return Err("too many positional arguments".into());
    }

    let request = ControlRequest {
        command,
        session,
        limit,
    };
    send_request(&socket, &request)
}

fn local(command: &str, args: &[String]) -> Result<Option<serde_json::Value>, String> {
    let value = match (command, args) {
        ("acceleration-plan", _) if args.len() <= 2 => acceleration::plan(
            args.first().map(String::as_str),
            args.get(1).map(String::as_str),
        )?,
        ("transport-plan", _) if args.len() <= 3 => transport_plan::plan(
            args.first().map(String::as_str),
            args.get(1).map(String::as_str),
            args.get(2).map(String::as_str),
        )?,
        ("acceleration-check", [package, path]) => sdk_check::verify(package, path.as_ref())?,
        ("machine-plan", [] | [_]) => runtime_guide::machine(args.first().map(String::as_str))?,
        ("app-plan", []) => runtime_guide::catalog(),
        ("app-plan", [format, arch]) => runtime_guide::plan(format, arch)?,
        ("app-inspect", [path]) => app_runtime::inspect(path.as_ref())?,
        ("guest-desktops", []) => guest_desktop::catalog(),
        ("guest-desktops", [name, ..]) if args.len() <= 3 => guest_desktop::plan(
            name,
            args.get(1).map_or("window", String::as_str),
            args.get(2).map_or("auto", String::as_str),
        )?,
        (
            "machine-plan" | "app-plan" | "app-inspect" | "guest-desktops" | "acceleration-plan"
            | "acceleration-check" | "transport-plan",
            _,
        ) => {
            return Err("Invalid local command arguments; run cocoa-wayctl --help".into());
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}

fn print_help() {
    println!(
        "cocoa-wayctl [--json] [--socket PATH] [--limit N] COMMAND [ARGS...]\n\n\
         Offline commands (no VM startup or installation):\n  machine-plan [PROFILE]\n  guest-desktops [DESKTOP [MODE [LAYOUT]]]\n  app-plan [FORMAT ARCH]\n  app-inspect FILE (local header only, up to 64 KiB)\n  transport-plan [TARGET [PRESENTATION [PROVIDER]]] (omit arguments for options; vm lists Weston, PTY, Waypipe and HVF/Metal recipes only, never runs them)\n  acceleration-plan [WORKLOAD [MODE]] (game-pacing: offline host comparison, no game launch)\n  acceleration-check graphics|systems|surface|queue DIR (local content only)\n  acceleration-check graphics-d9 BUNDLE_DIR (D9 manifest and graphics SDK only)\n\n\
         Commands:\n  status\n  debug-snapshot\n  performance\n  clipboard\n  applications\n  sessions (compatibility alias)\n  running\n  displays\n  machines\n  images\n  volumes\n  runtimes\n  tasks\n  environment\n  features\n  diagnostics [APPLICATION]\n  logs APPLICATION\n  open-panel [applications|displays|machines|diagnostics]\n  check APPLICATION\n  launch APPLICATION\n  stop APPLICATION\n  display-create [NAME]\n  display-close NAME\n\n\
         debug-snapshot returns redacted cached status, applications, running, displays and features without subprocess probes or VM startup. performance reports sampled status/display performance and cursor paths, not end-to-end latency or proof of physical presentation. clipboard returns metadata only, never clipboard contents. These three read commands take no selector.\n\n\
         open-panel queues a GUI panel request; its optional page is passed as the selector. Check, launch, stop and display commands also queue actions: acceptance is not completion or success. Inspect status, tasks, running and displays afterward.\n\n\
         APPLICATION is a persistent profile ID, an exact profile name, or the zero-based index shown by `applications`. Prefer IDs in automation; indices are only a current view. Display names are normalized to stable lowercase slots. MCP is read-only unless explicitly started with --allow-control, and its profile actions accept only persistent 32-lowercase-hex IDs."
    );
}

fn fail(message: &str) -> ! {
    eprintln!("cocoa-wayctl: {message}");
    std::process::exit(2);
}

#[cfg(test)]
#[test]
fn transport_plan_validates_locally_and_never_promotes_the_vm_lab() {
    let query = |args: &[&str]| {
        let args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        local("transport-plan", &args).map(Option::unwrap)
    };
    assert_eq!(
        query(&[]).unwrap()["targets"],
        serde_json::json!(transport_plan::TARGETS)
    );
    assert_eq!(query(&["remote-ssh"]).unwrap()["selection"], "waypipe");
    assert_eq!(query(&["vm"]).unwrap()["selection"], "vm-console");
    let vm = query(&["vm", "desktop", "native"]).unwrap();
    assert!(vm["selection"].is_null());
    assert_eq!(vm["default"], "vm-console");
    assert_eq!(vm["execution"], "none");
    assert_eq!(vm["comparison"]["limits"]["max_commit_bytes"], 1096);
    let cursor = &vm["comparison"]["guest_bridge"]["cursor"];
    assert_eq!(cursor["position"], "host");
    assert_eq!(cursor["separate_raw_deltas"], false);
    assert_eq!(cursor["paired_motion"]["bytes"], 40);
    assert_eq!(cursor["paired_motion"]["default"], false);
    assert_eq!(
        vm["comparison"]["viewer_kit"]["panel_window"],
        "./cocoa-way-bridge app --window-state /absolute/program"
    );
    assert_eq!(cursor["update_bytes"], 48);
    assert_eq!(cursor["bound_update_bytes"], 56);
    assert!(
        cursor["images"]
            .as_str()
            .unwrap()
            .contains("--cursor-images")
    );
    assert_eq!(
        vm["comparison"]["source_test"],
        "python3 -B scripts/test-wayland-bridge.py --kernel KERNEL --compare-waypipe"
    );
    for args in [
        &["bad"][..],
        &["vm", "bad"],
        &["vm", "desktop", "bad"],
        &["vm", "--preview"],
        &["vm", "desktop", "native", "--live"],
        &["vm", "desktop", "native", "extra"],
    ] {
        assert!(query(args).is_err());
    }
}

#[cfg(test)]
#[test]
fn transport_plan_recipes_keep_boot_and_display_options_separate() {
    let vm = local("transport-plan", &["vm".into()]).unwrap().unwrap();
    let lab = &vm["comparison"];
    let bridge = "python3 -B scripts/test-wayland-bridge.py";
    assert_eq!(lab["build_only"], bridge);
    let boot = format!("{bridge} --kernel KERNEL");
    assert_eq!(lab["client_test"], format!("{boot} --weston"));
    assert_eq!(lab["cursor_test"], format!("{boot} --pointer"));
    assert_eq!(lab["gtk"]["test"], format!("{boot} --gtk"));
    assert_eq!(
        lab["qt"]["native"],
        format!("{boot} --qt 1 --viewer --viewer-pointer")
    );
    assert_eq!(
        lab["qt"]["hidpi"],
        format!("{boot} --qt 2 --viewer --viewer-pointer")
    );
    assert_eq!(
        lab["qt"]["fractional"],
        format!("{boot} --qt 1.5 --viewer --viewer-pointer")
    );
    assert_eq!(
        lab["firefox"]["native"],
        format!("{boot} --firefox --viewer --viewer-pointer")
    );
    assert_eq!(
        lab["firefox"]["panel"],
        format!("{boot} --firefox --viewer --viewer-pointer --viewer-manual --viewer-on-demand")
    );
    assert_eq!(
        lab["firefox"]["resources"],
        format!(
            "{boot} --firefox --viewer --viewer-pointer --abba --viewer-on-demand --preview-drawables 2 --viewer-resources"
        )
    );
    assert_eq!(
        lab["firefox"]["regions"],
        format!("{boot} --firefox --viewer --viewer-pointer --abba --firefox-regions")
    );
    assert_eq!(lab["gtk"]["viewer"], format!("{boot} --gtk --viewer"));
    assert_eq!(
        lab["gtk"]["two_windows"],
        format!("{boot} --gtk --viewer --two-windows")
    );
    assert_eq!(lab["viewer_kit"]["default"], false);
    assert_eq!(lab["viewer_kit"]["max_windows"], 4);
    assert_eq!(
        lab["gtk"]["subsurface"],
        format!("{boot} --gtk --viewer --viewer-pointer --viewer-tree")
    );
    assert_eq!(
        lab["gtk"]["menu"],
        format!("{boot} --gtk --viewer --viewer-pointer --viewer-menu")
    );
    assert_eq!(lab["viewer_kit"]["clipboard_default"], false);
    assert_eq!(lab["viewer_kit"]["catalog_default"], false);
    assert_eq!(lab["viewer_kit"]["manual_start_default"], false);
    assert_eq!(
        lab["viewer_kit"]["panel_build"],
        "python3 -B scripts/build-surface-kit.py --panel"
    );
    assert_eq!(
        lab["viewer_kit"]["panel_guest"],
        "./cocoa-way-bridge app /absolute/program"
    );
    assert!(
        lab["viewer_kit"]["panel_metrics"]["source"]
            .as_str()
            .unwrap()
            .contains("cocoa-wayctl --json machines")
    );
    let disk = &lab["viewer_kit"]["panel_media"];
    assert_eq!(disk["volume"], "COCOA_WAY");
    assert_eq!(disk["read_only"], true);
    assert_eq!(disk["host_share"], false);
    assert_eq!(disk["automatic_install"], false);
    assert!(
        lab["viewer_kit"]["panel_custom_keyboard"]
            .as_str()
            .unwrap()
            .contains("--manual-start")
    );
    assert_eq!(lab["viewer_kit"]["audio_default"], false);
    assert_eq!(
        lab["gtk"]["playback"],
        "python3 -B scripts/test-wayland-bridge.py --kernel target/sound-debs/Image --gtk --viewer --two-windows --viewer-pointer --viewer-audio"
    );
    assert_eq!(lab["viewer_kit"]["clipboard_utf8_bytes"], 65536);
    assert_eq!(lab["viewer_kit"]["clipboard_png_bytes"], 4 << 20);
    assert_eq!(lab["viewer_kit"]["clipboard_png_axis"], 4096);
    assert_eq!(lab["viewer_kit"]["clipboard_png_pixels"], 4_194_304);
    assert_eq!(
        lab["gtk"]["two_windows_png"],
        format!("{boot} --gtk --viewer --two-windows --viewer-pointer --viewer-png")
    );
    assert_eq!(
        lab["viewer_kit"]["optional_ports"][1],
        "org.cocoaway.surface.clipboard.v1"
    );
    assert_eq!(
        lab["gtk"]["two_windows_text"],
        format!("{boot} --gtk --viewer --two-windows --viewer-pointer --viewer-text")
    );
    assert_eq!(lab["viewer_kit"]["ports"].as_array().unwrap().len(), 3);
    assert_eq!(
        lab["viewer_kit"]["optional_ports"][0],
        "org.cocoaway.surface.cursor.v1"
    );
    assert_eq!(
        lab["gtk"]["two_windows_pointer"],
        format!("{boot} --gtk --viewer --two-windows --viewer-pointer")
    );
    assert_eq!(
        lab["terminal"]["diff_replay"],
        format!("{boot} --terminal --diff-replay")
    );
    for (key, flag) in [
        ("preview", "--preview"),
        ("preview_double", "--preview --preview-drawables 2"),
        ("metal", "--metal"),
        ("translated", "--rosetta-modules MODULES"),
    ] {
        assert_eq!(lab["weston"][key], format!("{boot} --weston {flag}"));
    }
    assert_eq!(lab["terminal"]["test"], format!("{boot} --terminal"));
    for (mode, a, b) in [
        ("rows", "baseline", "trim"),
        ("reuse", "trim", "reuse"),
        ("waypipe", "waypipe", "reuse"),
        ("rect", "reuse", "rect"),
        ("waypipe-rect", "waypipe", "rect"),
        ("regions", "rect", "regions"),
        ("waypipe-regions", "waypipe", "regions"),
        ("fused", "regions", "fused"),
        ("waypipe-fused", "waypipe", "fused"),
        ("fused-profile", "regions-profile", "fused-profile"),
        ("vsock", "console-fused", "vsock-fused"),
        ("vsock-repaint", "console-fused", "vsock-fused"),
        ("waypipe-repaint", "waypipe", "fused"),
    ] {
        let pair = &lab["terminal"]["pairs"][mode];
        let suffix = if mode.starts_with("vsock") {
            " --vsock-modules MODULES"
        } else {
            ""
        };
        assert_eq!(
            pair["command"],
            format!("{boot} --terminal --abba --terminal-pair {mode}{suffix}")
        );
        assert_eq!(pair["boots"], serde_json::json!([a, b, b, a]));
    }
    let hvf = "python3 -B scripts/test-hvf-surface.py";
    assert_eq!(lab["hvf_surface"]["build"], format!("{hvf} --pipeline"));
    assert_eq!(lab["hvf_surface"]["live"], format!("{hvf} --live"));
    assert_eq!(
        lab["hvf_surface"]["pipeline"],
        format!("{hvf} --pipeline --live")
    );
}

#[cfg(test)]
#[test]
fn transport_plan_routes_require_matching_endpoints_and_presentation() {
    for &target in transport_plan::TARGETS {
        for &presentation in transport_plan::PRESENTATIONS {
            for &provider in transport_plan::PROVIDERS {
                let entry =
                    transport_plan::plan(Some(target), Some(presentation), Some(provider)).unwrap();
                let expected = match target {
                    "vm" if presentation == "rootless" => None,
                    "vm" => Some("vm-console"),
                    "local-process" => Some("direct-wayland"),
                    "apple-container" if provider == "waypipe-stdio" => Some("waypipe-stdio"),
                    _ => Some("waypipe"),
                };
                let selected = expected.filter(|&p| provider == "automatic" || provider == p);
                assert_eq!(
                    entry["selection"],
                    serde_json::json!(selected),
                    "{target}/{presentation}/{provider}"
                );
                assert_eq!(entry["reason"].is_string(), selected.is_none());
                assert_eq!(entry["comparison"].is_object(), target == "vm");
                assert!(entry["next"].is_string());
            }
        }
    }
}

#[cfg(test)]
#[test]
fn acceleration_plan_pins_game_pacing_separately() {
    let plan = |name: &str| local("acceleration-plan", &[name.into()]).unwrap().unwrap();
    let game = plan("game-pacing");
    let experiment = &game["experiment"];
    assert_eq!(game["selection"], "native");
    assert_eq!(game["sdk_checked"], false);
    assert_eq!(experiment["build"], "83fd9e4");
    assert_eq!(
        experiment["manifest_sha256"],
        "e0ebf34dfa60d8e2aadcf4a3b78925df3edae50b4c7f8f78603f536ff4b76a13"
    );
    assert_eq!(
        experiment["bundle_manifest_sha256"],
        "58dfb22843c0ef387642dfc0239c9864b039dfc460c2b11b0f691bfc18f8b83e"
    );
    assert_eq!(
        game["local_verification"],
        "cocoa-wayctl acceleration-check graphics-d9 BUNDLE_DIR"
    );
    assert_eq!(plan("guest-presentation")["experiment"]["build"], "9b1ec0e");
}

#[cfg(test)]
#[test]
fn local_guides_validate_arity_before_any_socket_request() {
    assert!(local("machines", &[]).unwrap().is_none());
    assert!(local("app-inspect", &[]).is_err());
    assert!(local("machine-plan", &["bad".into()]).is_err());
    assert!(local("app-plan", &["pe".into()]).is_err());
    assert!(local("acceleration-check", &["systems".into()]).is_err());
    assert!(local("acceleration-check", &["unsupported".into(), ".".into()]).is_err());
    assert!(
        local(
            "acceleration-plan",
            &["virtio-input".into(), "auto!".into()]
        )
        .is_err()
    );
    let plan = local("acceleration-plan", &["virtio-input".into()])
        .unwrap()
        .unwrap();
    assert_eq!(plan["selection"], "native");
    assert_eq!(plan["experiment"]["component"], "systems");
    let value = local("guest-desktops", &["niri".into()]).unwrap().unwrap();
    assert_eq!(value["mode"], "window");
    assert_eq!(value["layout"], "auto");
}
