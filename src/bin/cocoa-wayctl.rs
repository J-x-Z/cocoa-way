use std::path::PathBuf;

#[path = "../acceleration.rs"]
mod acceleration;
#[path = "../app_runtime.rs"]
mod app_runtime;
#[path = "../config_file.rs"]
mod config_file;
#[cfg(feature = "desktop-seat-lab")]
#[path = "../desktop_seat.rs"]
mod desktop_seat;
#[cfg(feature = "desktop-seat-lab")]
#[path = "../desktop_seat_pin.rs"]
mod desktop_seat_pin;
#[path = "../game_preview.rs"]
mod game_preview;
#[path = "../game_session.rs"]
mod game_session;
#[path = "../guest_desktop.rs"]
mod guest_desktop;
#[path = "../game_session/owner_qa.rs"]
mod owner_qa;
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
            print_response(&response);
            if !response.ok {
                std::process::exit(1);
            }
        }
        Err(error) => fail(&error),
    }
}

fn print_response(response: &ControlResponse) {
    let json = if std::env::args()
        .take_while(|s| s != "--")
        .any(|argument| argument == "--json")
    {
        serde_json::to_string(response)
    } else {
        serde_json::to_string_pretty(response)
    };
    match json {
        Ok(json) => println!("{json}"),
        Err(error) => fail(&format!("failed to encode response: {error}")),
    }
}

struct AppLaunch<'a> {
    continuous: bool,
    local_saves: bool,
    dx12: bool,
    exe: PathBuf,
    assets: Vec<PathBuf>,
    folders: Vec<PathBuf>,
    argv: &'a [String],
}

fn application_args(args: &[String]) -> Result<AppLaunch<'_>, String> {
    let usage = "Expected app-run [--session [--local-saves]] dx11|dx12 EXE [--asset RELATIVE_FILE | --asset-dir SUBFOLDER]... [-- ARG...]";
    let continuous = args.first().is_some_and(|arg| arg == "--session");
    let args = &args[usize::from(continuous)..];
    let local_saves = continuous && args.first().is_some_and(|arg| arg == "--local-saves");
    let args = &args[usize::from(local_saves)..];
    let [api, exe, tail @ ..] = args else {
        return Err(usage.into());
    };
    let dx12 = match api.as_str() {
        "dx11" => false,
        "dx12" => true,
        _ => return Err(usage.into()),
    };
    if exe.is_empty() || exe.starts_with('-') {
        return Err(usage.into());
    }
    let mut rest = tail;
    let mut assets = Vec::new();
    let mut folders = Vec::new();
    while let Some(arg) = rest.first() {
        if arg == "--" {
            rest = &rest[1..];
            break;
        }
        if rest.len() < 2 || rest[1].is_empty() || rest[1].starts_with('-') {
            return Err(usage.into());
        }
        match arg.as_str() {
            "--asset" => assets.push(PathBuf::from(&rest[1])),
            "--asset-dir" => folders.push(PathBuf::from(&rest[1])),
            _ => return Err(usage.into()),
        }
        rest = &rest[2..];
    }
    Ok(AppLaunch {
        continuous,
        local_saves,
        dx12,
        exe: PathBuf::from(exe),
        assets,
        folders,
        argv: rest,
    })
}

// app-run is a single foreground command. Forward Ctrl-C only while its
// supervisor is unreaped, and wait for the controller's cleanup receipt.
fn collect_app(
    session: &game_session::GameSession,
    out: std::process::ChildStdout,
) -> std::io::Result<Vec<u8>> {
    use std::sync::atomic::{AtomicI32, Ordering};
    static FOREGROUND: AtomicI32 = AtomicI32::new(0);
    extern "C" fn interrupt(_: libc::c_int) {
        let pid = FOREGROUND.load(Ordering::Relaxed);
        if pid > 0 {
            unsafe {
                libc::kill(pid, libc::SIGINT);
            }
        }
    }
    let pid = session
        .local_pid()
        .ok_or_else(|| std::io::Error::other("Missing local supervisor."))?;
    FOREGROUND.store(pid, Ordering::Relaxed);
    // SIGINT remains unblocked. In this single-threaded CLI, wait() cannot
    // race the handler; the child has its own handler for cleanup.
    let old = unsafe { libc::signal(libc::SIGINT, interrupt as *const () as libc::sighandler_t) };
    if old == libc::SIG_ERR {
        FOREGROUND.store(0, Ordering::Relaxed);
        return Err(std::io::Error::last_os_error());
    }
    let bytes = game_session::GameSession::collect(out);
    FOREGROUND.store(0, Ordering::Relaxed);
    unsafe {
        libc::signal(libc::SIGINT, old);
    }
    bytes
}

fn run() -> Result<ControlResponse, String> {
    let mut arguments = std::env::args().skip(1).collect::<Vec<_>>();
    // Never route file selection to the service or consume flags after the guest separator.
    let local_args = &arguments[usize::from(arguments.first().is_some_and(|a| a == "--json"))..];
    if local_args.first().is_some_and(|arg| arg == "app-library") {
        let folder = match local_args {
            [_, verb, path] if verb == "use" => Some(std::path::Path::new(path)),
            [_, verb] if verb == "reset" => None,
            _ => return Err("Expected app-library use DIRECTORY or app-library reset".into()),
        };
        game_session::library::select(folder).map_err(|e| e.to_string())?;
        return Ok(ControlResponse::success(
            "app-library",
            serde_json::json!({
                "external_selection":folder.is_some(),"vm_started":false,"files_copied":false
            }),
        ));
    }
    if local_args.first().is_some_and(|arg| arg == "app-run") {
        let (session, out) = if local_args.get(1).is_some_and(|a| a == "--catalog") {
            let [_, _, key, folder] = local_args else {
                return Err("Expected app-run --catalog heaven-4.0 INSTALL_DIRECTORY".into());
            };
            game_session::GameSession::prepare_catalog(key, folder.as_ref(), || true, |_| {})
                .and_then(|app| app.start(false))
        } else {
            let app = application_args(&local_args[1..])?;
            let data = game_session::windows_payload::assets::select(
                &app.exe,
                app.assets,
                &app.folders,
                usize::MAX,
                || true,
            )
            .map_err(|e| e.to_string())?;
            let start = if app.local_saves {
                game_session::GameSession::start_local_mode_with_saves
            } else {
                game_session::GameSession::start_local_mode
            };
            start(
                app.dx12,
                app.continuous,
                &app.exe,
                &data.files,
                app.argv,
                |name: &std::path::Path, meta: &std::fs::Metadata| data.matches(name, meta),
            )
        }
        .map_err(|e| e.to_string())?;
        let bytes = collect_app(&session, out);
        let result = session.finish(bytes).map_err(|e| {
            // Only the verified cleanup receipt is a stop. A broken pipe,
            // interrupted read or missing receipt remains a launch error.
            if let Some(stop) = e
                .get_ref()
                .and_then(|v| v.downcast_ref::<game_session::local_app::Stopped>())
            {
                let mut response = ControlResponse::failure("app-run", stop.to_string());
                response.data = serde_json::json!({"stopped": true, "exit_code": stop.0});
                print_response(&response);
                std::process::exit(stop.0);
            }
            e.to_string()
        })?;
        return Ok(ControlResponse::success(
            "app-run",
            serde_json::to_value(result).map_err(|e| e.to_string())?,
        ));
    }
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
            "--owner-console" if positional == ["game-run", "sopwith", "qa", "windows"] => {
                positional.push(arguments[index].clone());
            }
            "--directx" if positional == ["app-inspect"] => {
                positional.push(arguments[index].clone());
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
    #[cfg(feature = "desktop-seat-lab")]
    if command == "desktop-seat" && arguments != positional {
        return Err("desktop-seat does not accept --socket or --limit".into());
    }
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
        ("app-preview", []) => {
            use game_preview::library;
            let library::Selection { root, selected } = library::selection();
            let entries = library::Entries::scan(root.as_deref());
            let storage = root
                .as_deref()
                .filter(|_| entries.any())
                .map(|dir| game_session::local_app::launch_storage(dir).map_err(|e| e.kind()));
            runtime_guide::app_preview(entries, selected, storage)
        }
        ("game-preview", []) => runtime_guide::game_preview(
            &game_preview::available(),
            game_preview::LibreKits::available(),
            runtime_guide::windows_qa::WindowsKits::available(),
            game_preview::ProtonKit::available(),
            game_preview::scene12_runner().is_some(),
        ),
        ("game-run", [name, mode, kit, flag])
            if name == "sopwith"
                && mode == "qa"
                && kit == "windows"
                && flag == "--owner-console" =>
        {
            owner_qa::run().map_err(|e| e.to_string())?
        }
        ("game-run", [name, mode, rest @ ..]) if matches!(mode.as_str(), "play" | "qa") => {
            use game_preview::Kit;
            use game_session::{Game, GameSession};
            let game = match (name.as_str(), rest) {
                ("sopwith", []) => Game::Sopwith(Kit::Portable),
                ("sopwith", [id]) if id == "portable" => Game::Sopwith(Kit::Portable),
                ("sopwith", [id]) if id == "q2" => Game::Sopwith(Kit::Delta),
                ("sopwith", [id]) if id == "gamepad" => Game::Sopwith(Kit::Gamepad),
                ("sopwith", [id]) if id == "windows" => Game::WindowsSopwith,
                ("sopwith", [id]) if id == "windows-ready" && mode == "play" => Game::WindowsReady,
                ("sopwith", [id]) if id == "windows-ready" => return Err("The prewarmed window requires interactive play.".into()),
                ("sopwith", [id]) if id == "windows-direct" => Game::WindowsScanout,
                ("sopwith", [id]) if id == "proton" && mode == "qa" => Game::ProtonQa(
                    game_preview::ProtonKit::available().ok_or("Missing or invalid local Proton QA kit.")?,
                ),
                ("sopwith", [id]) if id == "proton" => return Err("Proton testing requires scripted mode.".into()),
                ("sopwith", _) => return Err("Expected portable, q2, gamepad, windows, windows-ready (play only), windows-direct or proton (qa only).".into()),
                ("scene12", [id]) if mode == "play" && id == "linux-x64-umu" => Game::Scene12,
                ("scene12", _) => return Err("Expected game-run scene12 play linux-x64-umu.".into()),
                ("librequake", []) => Game::LibreQuake,
                ("librequake", [id]) if id == "x64" => Game::Fte(
                    game_preview::FteKit::discover(mode == "qa")
                        .ok_or("LibreQuake x64 needs a complete play and QA pair. Check the first installed kit: FTEPayload3, FTEPayload2, FTEVenus, then FTEJournal. Do not mix versions.")?
                        .0,
                ),
                ("librequake", [id]) if mode == "qa" && id == "audio" => Game::LibreAudioQa,
                ("librequake", [id]) if mode == "qa" && id == "x64-audio" => {
                    Game::Fte(game_preview::FteKit::StreamCadence)
                }
                ("librequake", [id]) if mode == "qa" && id == "x64-sustain" => {
                    Game::Fte(game_preview::FteKit::Sustain92)
                }
                _ => return Err("Expected sopwith play|qa [kit], librequake play|qa [x64], librequake qa audio|x64-audio|x64-sustain, or scene12 play linux-x64-umu.".into()),
            };
            let (session, out) =
                GameSession::start(game, mode == "qa").map_err(|e| e.to_string())?;
            if game == Game::WindowsReady {
                eprintln!(
                    "Use the Windows console to start D:\\QA.CMD. Wait for the game window before playing. Shut down the temporary guest after the game."
                );
            } else if game == Game::WindowsSopwith {
                eprintln!(
                    "In the guest console: Win+R, Type D:\\QA.CMD, Enter. After the game closes dismiss the pause, then Win+R, Type shutdown, Enter."
                );
            } else if game == Game::WindowsScanout {
                eprintln!(
                    "Wait for the desktop. In the guest console run D:\\QA.CMD and approve this worker once. Shut down Windows from the console afterwards."
                );
                if mode == "play" {
                    eprintln!("Click inside the game window to play.");
                } else {
                    eprintln!(
                        "QA uses scripted input. Leave the game window visible without interacting."
                    );
                }
            }
            let checked = session
                .finish(GameSession::collect(out))
                .map_err(|e| e.to_string())?;
            serde_json::to_value(checked).map_err(|e| e.to_string())?
        }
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
        ("app-inspect", [path]) if path != "--directx" => app_runtime::inspect(path.as_ref())?,
        ("app-inspect", [flag, path]) if flag == "--directx" => {
            app_runtime::directx(path.as_ref())?
        }
        #[cfg(feature = "desktop-seat-lab")]
        ("desktop-seat", [intent]) if intent == "info" => desktop_seat::guide(),
        #[cfg(feature = "desktop-seat-lab")]
        ("desktop-seat", [intent, dir]) if intent == "inspect" => {
            desktop_seat_pin::inspect(dir.as_ref())?
        }
        #[cfg(feature = "desktop-seat-lab")]
        ("desktop-seat", [intent, dir, expected]) if intent == "verify-pin" => {
            desktop_seat_pin::verify(dir.as_ref(), expected)?
        }
        #[cfg(feature = "desktop-seat-lab")]
        ("desktop-seat", _) => {
            return Err("Expected desktop-seat info, inspect DIR or verify-pin DIR SHA256.".into());
        }
        ("guest-desktops", []) => guest_desktop::catalog(),
        ("guest-desktops", [name, ..]) if args.len() <= 3 => guest_desktop::plan(
            name,
            args.get(1).map_or("window", String::as_str),
            args.get(2).map_or("auto", String::as_str),
        )?,
        (
            "machine-plan" | "app-plan" | "app-inspect" | "guest-desktops" | "acceleration-plan"
            | "acceleration-check" | "transport-plan" | "game-preview" | "game-run" | "app-preview"
            | "app-run",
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
         Local Windows app preview (optional, Apple silicon):\n  app-library use DIRECTORY | app-library reset (select a matching local APFS runtime without copying files)\n  app-preview (check matching runtimes and temporary storage; no launch or download)\n  app-run [--session [--local-saves]] dx11|dx12 EXE [--asset RELATIVE_FILE | --asset-dir SUBFOLDER]... [-- ARG...]\n  app-run --catalog heaven-4.0 INSTALL_DIRECTORY (original Windows Basic files, separate WoW64 runtime)\n  Standalone x86 (32-bit) EXEs require --session dx11 and session.x86_dx11. Data only, 512 MiB total including EXE, no DLLs.\n  Trusted standalone x64 .exe and selected data (8 GiB total, 2047 additional files; 512 MiB after up to 64 read-only data snapshots). Optional official x64 SDL beside the EXE: --asset SDL2.dll (2.32.10) or --asset SDL3.dll (3.4.22). No other DLLs. --asset-dir includes visible files recursively from a data subfolder beside the .exe. No host folder is mounted. Offline Linux VM with Proton. Temporary unless --session --local-saves is selected. This restores and keeps supported game saves inside the local runtime library after a clean exit, not a Windows installation or a full Wine prefix. Preview: silent, up to 78 seconds. --session: audio output, View > Enter Full Screen, optional Gamepad > Connect Gamepad in the focused window; run until exit or Ctrl-C; disk and startup limits still apply.\n\n\
         Optional local game preview (macOS arm64):\n  game-preview (offline entry check)\n  game-run sopwith play|qa [portable|q2|gamepad] (boots a diskless guest; portable by default; Escape ends play; qa uses synthetic input)\n  In gamepad play, focus the window: P cycles controllers, Return selects, 0 returns to keyboard only.\n  game-run sopwith play|qa windows (private Windows ARM copy; manual console start and shutdown even in qa)\n  game-run sopwith play windows-ready (prewarm the game window; interactive Windows console only)\n  game-run sopwith play|qa windows-direct (local console approval required even in scripted qa)\n  game-run sopwith qa windows --owner-console (developer TTY; inspect frame before each fixed QA action)\n  game-run sopwith qa proton (x64 D3D12 via Proton 11 in a temporary Linux guest; automatic 301-frame check)\n  game-run scene12 play linux-x64-umu (local x64 D3D12 workload via Proton 11 in a temporary offline Linux guest)\n  game-run librequake play|qa (temporary Linux guest; WASD, mouse, Space; quit via the game menu; qa uses a separate scripted viewer)\n  game-run librequake play|qa x64 (FTE for Windows via Proton 11, FEX and DXVK in a temporary offline Linux guest; click and move inside the game, F8 captures the mouse, Esc releases it, F10 quits)\n  game-run librequake qa audio (muted 48 kHz focus/transport check; separate local kit, no playback or capture)\n  game-run librequake qa x64-sustain (dedicated offline 92-step movement and frame pacing check)\n  game-run librequake qa x64-audio (x64 game and muted PCM lane; QA only, no playback or capture)\n\n\
         Offline commands (no VM startup or installation):\n  machine-plan [PROFILE] (install media, GUI-only read-only data ISO and device limits)\n  guest-desktops [DESKTOP [MODE [LAYOUT]]]\n  app-plan [FORMAT ARCH]\n  app-inspect FILE (local header only, up to 64 KiB)\n  app-inspect --directx FILE (local x64 or x86 PE import hint, no launch)\n  transport-plan [TARGET [PRESENTATION [PROVIDER]]] (omit arguments for options; vm lists Weston, PTY, Waypipe and HVF/Metal recipes only, never runs them)\n  acceleration-plan [WORKLOAD [MODE]] (game-pacing: offline host comparison, no game launch)\n  acceleration-check graphics|systems|surface|queue DIR (local content only)\n  acceleration-check graphics-d9 BUNDLE_DIR (D9 manifest and graphics SDK only)\n\n\
         Commands:\n  status\n  debug-snapshot\n  performance\n  clipboard\n  applications\n  sessions (compatibility alias)\n  running\n  displays\n  machines\n  images\n  volumes\n  runtimes\n  tasks\n  environment\n  features\n  diagnostics [APPLICATION]\n  logs APPLICATION\n  open-panel [applications|displays|machines|windows-apps|diagnostics]\n  check APPLICATION\n  launch APPLICATION\n  stop APPLICATION\n  display-create [NAME]\n  display-close NAME\n\n\
         debug-snapshot returns redacted cached status, applications, running, displays and features without subprocess probes or VM startup. performance reports sampled status/display performance and cursor paths, not end-to-end latency or proof of physical presentation. clipboard returns metadata only, never clipboard contents. These three read commands take no selector.\n\n\
         open-panel queues a GUI panel request; its optional page is passed as the selector. Check, launch, stop and display commands also queue actions: acceptance is not completion or success. Inspect status, tasks, running and displays afterward.\n\n\
         APPLICATION is a persistent profile ID, an exact profile name, or the zero-based index shown by `applications`. Prefer IDs in automation; indices are only a current view. Display names are normalized to stable lowercase slots. MCP is read-only unless explicitly started with --allow-control, and its profile actions accept only persistent 32-lowercase-hex IDs."
    );
    #[cfg(feature = "desktop-seat-lab")]
    println!(
        "\nPlyra developer window (no launch):\n  desktop-seat info\n  desktop-seat inspect DIR (kit parent; read-only, does not authorize a launch)\n  desktop-seat verify-pin DIR SHA256 (kit parent; compare bytes only, not trust or external drive identity)"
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
    assert_eq!(
        lab["viewer_kit"]["panel_decorations"]["mode"],
        "server_side"
    );
    let choices = &lab["viewer_kit"]["panel_choices"];
    assert_eq!(choices["mcp_launch"], false);
    assert!(
        choices["require"]
            .as_str()
            .unwrap()
            .contains("limits.viewer_choices")
    );
    let clip = &lab["viewer_kit"]["panel_clipboard"];
    assert_eq!(clip["default"], false);
    assert_eq!(
        clip["check"],
        "./cocoa-way-bridge check --clipboard /absolute/program"
    );
    assert!(
        clip["check_scope"]
            .as_str()
            .unwrap()
            .contains("panel_clipboard_check")
    );
    assert_eq!(
        clip["guest"],
        "./cocoa-way-bridge app --clipboard /absolute/program"
    );
    let sound = &lab["viewer_kit"]["panel_playback"];
    assert_eq!(sound["default"], false);
    assert_eq!(sound["microphone"], false);
    assert!(
        sound["diagnose"]
            .as_str()
            .unwrap()
            .contains("CONFIG_SND_VIRTIO")
    );
    assert_eq!(
        lab["viewer_kit"]["panel_check"],
        "./cocoa-way-bridge check /absolute/program"
    );
    let keyboard = &lab["viewer_kit"]["panel_keyboard"];
    assert_eq!(keyboard["default"], "us");
    assert_eq!(
        keyboard["capabilities"],
        "./cocoa-way-bridge --capabilities"
    );
    assert_eq!(
        keyboard["check"],
        "./cocoa-way-bridge check --layout LAYOUT /absolute/program"
    );
    assert_eq!(
        keyboard["app"],
        "./cocoa-way-bridge app --layout LAYOUT /absolute/program"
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

#[cfg(all(test, not(feature = "desktop-seat-lab")))]
#[test]
fn desktop_seat_has_no_default_local_handler() {
    for args in [
        vec!["info"],
        vec!["inspect", "dir"],
        vec!["verify-pin", "dir", "bad"],
    ] {
        let args: Vec<_> = args.into_iter().map(String::from).collect();
        assert!(local("desktop-seat", &args).unwrap().is_none());
    }
}

#[cfg(all(test, feature = "desktop-seat-lab"))]
#[test]
fn desktop_seat_requires_explicit_local_info() {
    let info = local("desktop-seat", &["info".into()]).unwrap().unwrap();
    assert_eq!(info, desktop_seat::guide());
    assert_eq!(info["status"], "guide_only");
    assert_eq!(
        info["preflight"],
        serde_json::json!({"available":null,"checked":false})
    );
    assert!(info["launch"].is_null());
    assert_eq!(info["manual"]["ticket_scope"], "window_only");
    for args in [
        vec![],
        vec!["boot"],
        vec!["run"],
        vec!["check"],
        vec!["qa"],
        vec!["info", "extra"],
        vec!["--run", "pin"],
        vec!["login"],
        vec!["preview"],
        vec!["info", "--owner-fd", "3"],
        vec!["inspect"],
        vec!["inspect", ""],
        vec!["inspect", "dir", "extra"],
        vec!["verify-pin"],
        vec!["verify-pin", "dir"],
        vec!["verify-pin", "dir", "bad"],
    ] {
        let args: Vec<_> = args.into_iter().map(String::from).collect();
        assert!(local("desktop-seat", &args).is_err());
    }
}

#[cfg(test)]
#[test]
fn local_app_options_are_separate_from_guest_argv() {
    let args = [
        "dx12",
        "file name.exe",
        "--asset",
        "media/a.dat",
        "--asset-dir",
        "my maps",
        "--",
        "--help",
        "--json",
        "one two",
        "--asset-dir",
    ]
    .map(String::from);
    let app = application_args(&args).unwrap();
    assert!(app.dx12 && !app.continuous);
    assert_eq!(app.exe, PathBuf::from("file name.exe"));
    assert_eq!(app.assets, [PathBuf::from("media/a.dat")]);
    assert_eq!(app.folders, [PathBuf::from("my maps")]);
    assert_eq!(app.argv, ["--help", "--json", "one two", "--asset-dir"]);
    let session = ["--session", "dx11", "test.exe", "--", "--session"].map(String::from);
    let app = application_args(&session).unwrap();
    assert!(app.continuous && !app.local_saves && !app.dx12);
    assert_eq!(app.argv, ["--session"]);
    let save = [
        "--session",
        "--local-saves",
        "dx12",
        "a.exe",
        "--",
        "--local-saves",
    ]
    .map(String::from);
    let app = application_args(&save).unwrap();
    assert!(app.continuous && app.local_saves && app.dx12);
    assert_eq!(app.argv, ["--local-saves"]);
    assert!(application_args(&save[1..]).is_err());
    assert!(!application_args(&save[2..]).unwrap().local_saves);
    assert!(
        application_args(
            &[
                "--session",
                "--local-saves",
                "--local-saves",
                "dx11",
                "a.exe"
            ]
            .map(String::from)
        )
        .is_err()
    );
    assert!(application_args(&session[..1]).is_err());
    assert!(application_args(&["dx12", "test.exe", "--session"].map(String::from)).is_err());
    for args in [
        &["dx11"][..],
        &["dx12", "a.exe", "--asset-dir"],
        &["dx12", "a.exe", "--asset"],
        &["dx11", "a.exe", "--socket", "test"],
        &["dx12", "--json"],
        &["dx9", "a.exe"],
    ] {
        assert!(application_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).is_err());
    }
    assert!(local("app-run", &["dx11".into(), "a.exe".into()]).is_err());
    assert!(local("app-preview", &["a.exe".into()]).is_err());
}

#[cfg(test)]
#[test]
fn app_preview_keeps_entry_matches_separate_from_storage() {
    use std::io::ErrorKind;

    for (error, state) in [
        (ErrorKind::StorageFull, "low_space"),
        (ErrorKind::PermissionDenied, "storage_unavailable"),
    ] {
        let app = runtime_guide::app_preview(
            game_preview::library::Entries {
                preview: [true, false],
                session: [false, true],
                dx12_opaque_root: true,
                x86: true,
                heaven: true,
                save_slots: [false, true, true],
            },
            true,
            Some(Err(error)),
        );
        assert_eq!(app["library"]["readiness"], state);
        assert_eq!(app["library"]["matching_entries"], true);
        assert_eq!(
            app["session"]["dx12"]["direct_composition_single_opaque_root"],
            true
        );
        assert!(
            app["dx12"]
                .get("direct_composition_single_opaque_root")
                .is_none()
        );
        for route in [
            &app["dx11"],
            &app["session"]["dx12"],
            &app["session"]["x86_dx11"],
            &app["catalog"]["heaven-4.0"],
        ] {
            assert_eq!(route["pinned_entry"], true);
            assert!(route["launch"].is_null());
        }
        assert!(
            app["next"]
                .as_str()
                .unwrap()
                .contains("cocoa-wayctl app-preview")
        );
    }
    let book = runtime_guide::app_preview(
        game_preview::library::Entries {
            heaven: true,
            ..Default::default()
        },
        false,
        Some(Ok(())),
    );
    assert_eq!(book["library"]["readiness"], "ready_for_validation");
    assert_eq!(book["library"]["storage"], "sufficient");
    assert_eq!(book["payload_verified"], false);
    assert_eq!(book["vm_started"], false);
    assert!(book["catalog"]["heaven-4.0"]["launch"].is_string());
    assert_eq!(book["session"]["x86_dx11"]["pinned_entry"], false);
    assert!(book["session"]["x86_dx11"]["launch"].is_null());
    assert!(book["dx11"]["launch"].is_null());

    let absent = runtime_guide::app_preview(Default::default(), false, None);
    let expected = if cfg!(feature = "vm-preview") {
        assert!(
            absent["next"]
                .as_str()
                .unwrap()
                .contains("Virtual Machines")
        );
        assert!(absent["library"]["paired_directory"].is_null());
        "runtime_not_bundled"
    } else if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "unsupported_host"
    } else if game_preview::library::paired_dir().is_some() {
        "paired_unavailable"
    } else {
        "no_entry"
    };
    assert_eq!(absent["library"]["readiness"], expected);
    assert_eq!(absent["library"]["storage"], "not_checked");
    assert_eq!(
        absent["session"]["dx12"]["direct_composition_single_opaque_root"],
        false
    );
}

#[cfg(test)]
#[test]
fn local_guides_validate_arity_before_any_socket_request() {
    assert!(local("machines", &[]).unwrap().is_none());
    let linux = local("machine-plan", &["linux".into()]).unwrap().unwrap();
    assert_eq!(
        linux["profiles"][0]["network_policy"]["choices"],
        serde_json::json!(["nat", "offline"])
    );
    assert!(local("app-inspect", &[]).is_err());
    assert!(local("app-inspect", &["--directx".into()]).is_err());
    let tcg = local("machine-plan", &["windows-tcg".into()])
        .unwrap()
        .unwrap();
    assert_eq!(tcg["profiles"][0]["data_iso"]["mcp_can_attach"], false);
    assert_eq!(
        tcg["profiles"][0]["installer_once"]["requires_local_confirmation"],
        true
    );
    assert!(
        local(
            "machine-plan",
            &["windows-tcg".into(), "installer.iso".into()]
        )
        .is_err()
    );
    assert!(local("machine-plan", &["bad".into()]).is_err());
    assert_eq!(
        local("game-preview", &[]).unwrap().unwrap()["vm_started"],
        false
    );
    for args in [
        vec![],
        vec!["sopwith".into()],
        vec!["other".into(), "qa".into()],
        vec!["scene12".into(), "play".into()],
        vec!["scene12".into(), "qa".into(), "linux-x64-umu".into()],
        vec!["scene12".into(), "play".into(), "/tmp/kit".into()],
        vec![
            "scene12".into(),
            "play".into(),
            "linux-x64-umu".into(),
            "extra".into(),
        ],
        vec!["librequake".into(), "qa".into(), "portable".into()],
        vec!["librequake".into(), "play".into(), "audio".into()],
        vec![
            "librequake".into(),
            "qa".into(),
            "audio".into(),
            "audio".into(),
        ],
        vec![
            "librequake".into(),
            "qa".into(),
            "x64".into(),
            "--interactive".into(),
        ],
        vec![
            "librequake".into(),
            "play".into(),
            "x64".into(),
            "qa".into(),
        ],
        vec!["librequake".into(), "play".into(), "/tmp/kit".into()],
        vec!["librequake".into(), "start".into()],
        vec!["librequake".into(), "play".into(), "x64-audio".into()],
        vec!["librequake".into(), "play".into(), "x64-sustain".into()],
        vec![
            "librequake".into(),
            "qa".into(),
            "x64-audio".into(),
            "/tmp".into(),
        ],
        vec![
            "librequake".into(),
            "qa".into(),
            "x64-sustain".into(),
            "/tmp".into(),
        ],
        vec!["sopwith".into(), "unknown".into()],
        vec![
            "sopwith".into(),
            "play".into(),
            "windows".into(),
            "--owner-console".into(),
        ],
        vec![
            "sopwith".into(),
            "qa".into(),
            "q2".into(),
            "--owner-console".into(),
        ],
        vec!["sopwith".into(), "qa".into(), "/tmp/kit".into()],
        vec![
            "sopwith".into(),
            "play".into(),
            "gamepad".into(),
            "q2".into(),
        ],
        vec![
            "sopwith".into(),
            "qa".into(),
            "q2".into(),
            "portable".into(),
        ],
    ] {
        assert!(local("game-run", &args).is_err());
    }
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
