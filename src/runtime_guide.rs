//! Offline runtime candidates shared by the CLI and MCP. No access to host files.
use serde_json::{Value, json};

#[path = "game_preview/windows_qa.rs"]
pub(crate) mod windows_qa;

pub(crate) fn panel_decorations() -> Value {
    json!({
        "require":"Linux bridge panel_decorations and a client that negotiates zxdg_decoration_manager_v1 in app or offer mode. Not available with --window-state or --paired-motion.",
        "mode":"server_side", "crop_client_frame":false
    })
}

pub(crate) fn panel_choices() -> Value {
    json!({
        "require":"Use only when limits.viewer_choices and the Linux bridge's panel_choices are true. Otherwise use panel_guest for a single app.",
        "guest":"./cocoa-way-bridge offer /absolute/first /absolute/second",
        "menu":{
            "guest":"sh ./install.sh --menu /absolute/first /absolute/second",
            "system_program":{"example":"sh ./install.sh --menu foot","require":"Only with an installed /usr/bin/foot and a guest installer whose --help lists /usr/bin. Simple names never search PATH. Otherwise use absolute paths."},
            "require":"Optional on COCOA_WAY only if sh ./install.sh --help lists --menu. Use the default XDG data directory and installed Linux ELF programs, not scripts.",
            "use":"Open Cocoa-Way App Windows in the Linux menu, then choose one app on the Mac for this request. Only the paths are saved.",
            "uninstall":"Remove ~/.local/share/applications/org.cocoaway.AppWindows.desktop in Linux.",
            "automatic_launch":false,"saved_approval":false,"clipboard":false
        },
        "scope":"As a regular Linux user, offer 1 to 8 installed executables with distinct simple filenames and no arguments. Names are supplied by Linux. In Virtual Machines choose one app to allow once, or Skip Request. The selection expires when the request ends.",
        "mcp_launch":false
    })
}

pub(crate) const PANEL_SETUP: &str = "In Linux, use a regular user, never root. On the matched read-only COCOA_WAY disk, if install.sh exists, run sh ./install.sh there. After success, cd \"$HOME/.local/bin\". No existing version is replaced. Otherwise copy cocoa-way-bridge from that disk or matching kit to your own executable folder, open a terminal there and run chmod u+x ./cocoa-way-bridge if needed. Use the absolute path of an installed Wayland app. No host folders are shared.";
pub(crate) const PANEL_CHECK_SCOPE: &str = "Checks the local executable, keymap and read/write access to four VirtIO ports without opening them, contacting the Mac or launching an application. For permission errors ask the Linux administrator for access only to the named devices for this boot. Never run the bridge as root.";

pub(crate) fn panel_clipboard() -> Value {
    json!({
        "require":"Only with limits.viewer_clipboard and bridge panel_clipboard. For a trusted VM use More > App Windows Startup Options > Manual Clipboard (older kits: More > Start + Manual Clipboard).",
        "check":"./cocoa-way-bridge check --clipboard /absolute/program",
        "check_scope":"Use only if ./cocoa-way-bridge --capabilities reports panel_clipboard_check. Checks all five ports locally without reading clipboard data. Older kits only check the four regular ports.",
        "guest":"./cocoa-way-bridge app --clipboard /absolute/program",
        "choices":"./cocoa-way-bridge offer --clipboard /absolute/first /absolute/second",
        "transfer":"With the app window focused, Cmd+Shift+V sends text to Linux. Cmd+Shift+C replaces the Mac clipboard from Linux. Add Option for PNG. Paste separately in the destination. No automatic sync.",
        "default":false, "mcp_transfer":false
    })
}

pub(crate) fn panel_playback() -> Value {
    json!({
        "require":"limits.viewer_playback and a stopped ARM64 Linux VM. Choose More > App Windows Startup Options > Audio Output in Virtual Machines.",
        "scope":"Output for the entire VM until shutdown, even after a skipped or closed app. Use the ordinary app or offer command. No guest flag required.",
        "diagnose":"viewer_playback_requested reports a boot option, not guest readiness. Check /proc/asound/cards and /proc/asound/pcm in Linux. Requires VirtIO sound (CONFIG_SND_VIRTIO) and a working guest audio stack.",
        "default":false, "microphone":false, "mcp_enable":false
    })
}

pub(crate) fn app_preview(
    entries: crate::game_preview::library::Entries,
    selected: bool,
    storage: Option<Result<(), std::io::ErrorKind>>,
) -> Value {
    let paired = crate::game_preview::library::paired_dir();
    let [dx11, dx12] = entries.preview;
    let [session11, session12] = entries.session;
    let heaven = entries.heaven;
    let x64 = dx11 || dx12 || session11 || session12;
    let matched = entries.any();
    // A pinned entry is not a storage check, and neither verifies the payload.
    let storage = storage.filter(|_| matched);
    let suggest = matched && !matches!(storage, Some(Err(_)));
    let (readiness, space, advice) = match storage {
        Some(Ok(())) => (
            "ready_for_validation",
            "sufficient",
            "Storage check passed. Launch will recheck space and validate the runtime and selected files.",
        ),
        Some(Err(std::io::ErrorKind::StorageFull)) => (
            "low_space",
            "low",
            "Matching runtime found. Free space on its drive for the temporary session, then rerun cocoa-wayctl app-preview.",
        ),
        Some(Err(_)) => (
            "storage_unavailable",
            "unavailable",
            "Matching runtime found. Check that the local APFS folder is writable and rerun cocoa-wayctl app-preview.",
        ),
        None if matched => (
            "entry_matched",
            "not_checked",
            "Storage not checked. Run cocoa-wayctl app-preview locally before using a launch example.",
        ),
        None if cfg!(feature = "vm-preview") && !selected => (
            "runtime_not_bundled",
            "not_checked",
            "The public VM preview does not include a game runtime. Use Virtual Machines for guest systems. For standalone EXEs, see the Developer Preview Guide about building a paired app and runtime. No download or installation was started.",
        ),
        None if selected => (
            "selected_unavailable",
            "not_checked",
            "Selected app runtime unavailable or incompatible. Reconnect its drive or select a matching folder in Windows Apps. Reset to check beside the app. No fallback was started.",
        ),
        None if !cfg!(all(target_os = "macos", target_arch = "aarch64")) => (
            "unsupported_host",
            "not_checked",
            "Local Windows apps require the ARM64 version of Cocoa-Way on an Apple silicon Mac.",
        ),
        None if paired.is_some() => (
            "paired_unavailable",
            "not_checked",
            "Paired runtime missing or incompatible. Keep the matching runtime folder beside the app on local APFS storage, or select it in Windows Apps.",
        ),
        None => (
            "no_entry",
            "not_checked",
            "No matching offline Proton runtime. Select a prepared runtime folder on local APFS storage in Windows Apps or with cocoa-wayctl app-library use DIRECTORY. No automatic download.",
        ),
    };
    let mut next = advice.to_owned();
    if suggest && x64 {
        next.push_str(" Select the EXE locally in Windows Apps. Add data files or subfolders (up to 2,047 files, 8 GiB including the EXE), review the list and enter one literal ASCII argument per line. CLI: --asset RELATIVE_FILE or --asset-dir SUBFOLDER, then -- before app arguments. For SDL, add --asset SDL2.dll or --asset SDL3.dll only when the adjacent file matches official_x64_sdl. Only explicitly chosen subfolders under the EXE directory include visible files recursively. Up to 64 large ordinary data files use read-only snapshots. The rest, including the EXE and SDL, must fit in 512 MiB. No folder is shared. A missing presentation timestamp is not proof of a visible frame.");
    }
    if suggest && entries.x86 {
        next.push_str(" For a 32-bit EXE select a long DX11 session in Windows Apps. Keep the EXE and data within 512 MiB. No companion DLLs.");
    } else if suggest && !x64 {
        next.push_str(" Only the catalog runtime is available. Select the original Heaven 4.0 Basic folder in Windows Apps. The owner starts it locally.");
    }
    let sdl: Value = serde_json::from_str(include_str!("../native/guest/proton/sdl_pins.json"))
        .expect("bundled SDL inventory");
    let any_session = session11 || session12 || entries.x86;
    let session = json!({
        "dx11":{"pinned_entry":session11, "launch":(suggest && session11).then_some("cocoa-wayctl app-run --session dx11 FILE.exe")},
        "dx12":{"pinned_entry":session12,
                "direct_composition_single_opaque_root":session12 && entries.dx12_opaque_root,
                "launch":(suggest && session12).then_some("cocoa-wayctl app-run --session dx12 FILE.exe")},
        "x86_dx11":{"pinned_entry":entries.x86, "arch":"x86","api":"dx11","driver":"DXVK",
                    "guest":"WoW64", "experimental":true, "max_total_bytes":536870912,
                    "companion_dlls":false, "compatibility_verified":false,
                    "launch":(suggest && entries.x86).then_some("cocoa-wayctl app-run --session dx11 FILE.exe")},
        "max_seconds":null, "startup_limit_seconds":140, "persistent_disk":false,
        "local_saves":{
            "enabled_by_default":false, "mcp_can_enable":false, "mcp_can_read":false,
            "x64_dx11":session11 && entries.save_slots[0],
            "x64_dx12":session12 && entries.save_slots[1],
            "x86_dx11":entries.x86 && entries.save_slots[2],
            "exchange_bytes":8388608, "max_files":512,
            "locations":["Saved Games","Documents/My Games","AppData/LocalLow","AppData/Roaming/Godot/app_userdata"],
            "scope":"For matching standalone sessions only. The owner selects Long session with local saves or adds --local-saves after --session for this run. Only supported files are restored and saved on clean exit. Keep the same library, EXE path and selected content. Not a full Wine prefix, Steam login or game installation."
        },
        "audio":any_session, "microphone":false,
        "view":{
            "pinned_entry":any_session, "automatic_fullscreen":false,
            "mcp_can_change":false,
            "menu":"View > Enter Full Screen keeps the game resolution. For the next window resize, turn on Keep Game Resolution When Resizing. This is a local setting for each window."
        },
        "controller":{
            "pinned_entry":any_session, "device_checked":false,
            "enabled_by_default":false, "focus_only":true, "max_controllers":1,
            "mcp_can_enable":false,
            "connect":"In the game window choose Gamepad > Connect Gamepad. One extended controller, XInput preview. Losing focus releases it."
        },
        "playback":"Output only, 48 kHz stereo on the default Mac device. Device availability is checked at runtime. A callback counts returned samples, not measured sound.",
        "pointer":"When the focused app requests capture, press F8. Check the window title for confirmation, failure or timeout. Esc, F8 or loss of focus releases the pointer.",
        "stop":"Quit the app, use Stop in its panel or Ctrl-C in its launching terminal. The 78 s limit is for previews only. Disk, log and startup limits still apply."
    });
    let mut preview = json!({
        "format":"pe", "arch":"x86_64", "experimental":true,
        "vm_preview":cfg!(feature = "vm-preview"),
        "library":{"user_selected":selected, "matching_entries":matched,
                   "paired_directory":paired, "readiness":readiness, "storage":space,
                   "reserve_gib":{"internal_home":crate::game_preview::RUNTIME_RESERVE_GIB,
                                  "external":crate::game_preview::RUNTIME_RESERVE_GIB},
                   "mcp_can_change":false,"automatic_download":false},
        "route":"Offline Linux ARM64 guest with FEX, Proton 11 and Venus; not a Windows VM",
        "godot_pack":{
            "panel":"For x64 games with a separate Godot pack, add the trusted .pck next to the EXE. If exactly one header matches, optionally select Use Godot pack. The guest EXE is named game.exe.",
            "cli_suffix":"--asset Game.pck -- --main-pack Game.pck",
            "dx12_option":"For a 4.3+ pack and a compatible x64 Windows export, select DX12 and Use Godot pack + DX12. Do not override a game that requires another graphics driver.",
            "dx12_cli_suffix":"--asset Game.pck -- --main-pack Game.pck --rendering-driver d3d12",
            "automatic":false
        },
        "graphics_hint":{
            "local_cli":"cocoa-wayctl --json app-inspect --directx FILE.exe",
            "mcp_reads_files":false, "auto_run":false,
            "import_hints":{
                "dcomp":"If the app needs DirectComposition, check session.dx12.direct_composition_single_opaque_root. Only this DX12 session supports a single opaque root, not a short preview.",
                "sdl":"For x64 sdl2 or sdl3, select the matching official_x64_sdl file locally beside the EXE with Add Data. No automatic search or download.",
                "scope":"Positive import hints only. Libraries loaded at runtime may not appear."
            },
            "panel":"Choose a Windows .exe and review the available modes. 32-bit apps only have a long DX11 session. Direct and delay imports can suggest DX11 or DX12, not prove compatibility. For both or unknown, choose the API supported by the program."
        },
        "dx11":{"pinned_entry":dx11,"driver":"DXVK",
                "launch":(suggest && dx11).then_some("cocoa-wayctl app-run dx11 FILE.exe")},
        "dx12":{"pinned_entry":dx12,"driver":"VKD3D-Proton",
                "launch":(suggest && dx12).then_some("cocoa-wayctl app-run dx12 FILE.exe")},
        "catalog":{
            "heaven-4.0":{
                "pinned_entry":heaven,"arch":"i386","api":"dx11","driver":"DXVK","guest":"WoW64",
                "install_checked":false,"performance_verified":false,"experimental":true,
                "launch":(suggest && heaven).then_some("cocoa-wayctl app-run --catalog heaven-4.0 INSTALL_DIRECTORY"),
                "scope":"Select the original Windows Heaven 4.0 Basic folder with bin and data. Exact inventory only. No installer, unrestricted 32-bit EXEs, scripted scoring or persisted changes."
            }
        },
        "vm_started":false, "payload_verified":false, "mcp_can_launch":false,
        "panel":{"page":"windows-apps","command":"cocoa-wayctl open-panel windows-apps","requires_registered_vm":false,"local_approval_required":true},
        "network":false, "persistent_disk":false, "audio":false, "max_seconds":78,
        "rx_to_presented":"Optional app-run result: host receipt to reported presentation of distinct frames in ns (P50/P95/P99). Not input latency. Check samples and truncated; missing means unavailable.",
        "observed_cadence":"Optional session result for a single root: first positive presentation of each distinct source frame, including startup and pauses. Interpret the average alongside span_ns and longest_gap_ns; a gap alone does not identify its cause. Average and 1% low are in millifps (divide by 1000). Low uses the slowest 1% of intervals, with at least 100 intervals. Not guest FPS or a benchmark score.",
        "max_data_files":2047, "max_total_bytes":8589934592_u64,
        "panel_stop":"Stop also cancels file preparation in Windows Apps, for both previews and sessions. Wait for cleanup before restarting.",
        "official_x64_sdl":sdl,
        "limits":"Trusted standalone x64 EXE, up to 8 GiB including data; after projecting at most 64 data files, the rest must fit in 512 MiB. Only listed SDL builds may be selected individually beside the EXE. No other DLLs, installers, account sign-in or automatic downloads. Sessions are temporary by default; check session.local_saves.",
        "session":session,
        "next":next
    });
    preview["panel"]["review"] = json!(
        "Optionally keep the last EXE selection and arguments in memory until quit. Review last selection rechecks the files and still requires local approval. Forget clears the selection. MCP cannot read or reuse it."
    );
    preview["large_assets"] = json!({
        "max_inline_bytes":512 << 20, "max_read_only_assets":64,
        "host_directory_shared":false, "persistent":false
    });
    preview
}

pub(crate) fn game_preview(
    kits: &[crate::game_preview::Kit],
    libre: crate::game_preview::LibreKits,
    win: windows_qa::WindowsKits,
    proton_qa: Option<crate::game_preview::ProtonKit>,
    scene12: bool,
) -> Value {
    use crate::game_preview::{FteKit, Kit};
    let windows = win.window;
    let available = kits.contains(&Kit::Portable);
    let delta = kits.contains(&Kit::Delta);
    let pad = kits.contains(&Kit::Gamepad);
    let transports: Vec<_> = [Kit::Portable, Kit::Delta]
        .into_iter()
        .filter(|k| kits.iter().any(|s| s.transport() == k.id()))
        .map(Kit::id)
        .collect();
    let fte = FteKit::select(libre.fte_play, libre.fte_qa);
    let play = fte.is_some() && libre.fte_play.is_some();
    let qa = fte.is_some() && libre.fte_qa.is_some();
    let x64 = json!({
        "id":"fte", "experimental":true, "api":"Direct3D 11",
        "backend":"FTE 6202 for Windows x64 via UMU Proton 11, FEX and DXVK on Linux ARM64",
        "pinned_entry":play, "qa_entry":qa,
        "kit":fte, "requires_pair":fte.is_some_and(FteKit::requires_pair),
        "bounded_host_journal":fte.is_some_and(FteKit::bounded_journal),
        "virtio_decoder":fte.is_some_and(FteKit::aether_decoder).then_some("AetherLang ABI 1"),
        "projected_guest_payload":fte.is_some_and(FteKit::projected),
        "kit_local_inputs":fte == Some(FteKit::FTEPayload3),
        "virtual_monitor":fte.is_some_and(FteKit::projected).then_some("1920x1080 SDR @ 74.973 Hz (Wine only, not the host refresh rate)"),
        "guest_display_help":"For a guest EDID registration error, restart the temporary session. A missing host display timestamp alone does not establish an EDID failure.",
        "scripted_input_help":"An acknowledged input does not prove a frame was displayed. If all presentation timestamps are missing, post-turn verification stays incomplete.",
        "timing":{
            "scope":"Host frame receipt to positive Core Animation presentedTime, not input-to-photon.",
            "cadence":"Optional summary.cadence.observed across joined timestamps. scripted_play excludes load and quit.",
            "longest_gap_endpoints":"Optional for consecutive frames in display order. The longest gap equals rx_interval_ns plus next_rx_to_presented_ns minus previous_rx_to_presented_ns. The arrival interval includes upstream work, not just transport.",
            "units":"Times are ns. Divide all millifps fields by 1000 for FPS.",
            "low_1pct_min_intervals":100, "low_01pct_min_intervals":1000,
            "physical_scanout_measured":false
        },
        "payload_verified":false, "vm_started":false, "mcp_can_launch":false,
        "network":false, "audio":false, "persistent_disk":false,
        "vcpus":4, "memory_mib":4096, "interactive_seconds":78,
        "launch":play.then_some("cocoa-wayctl game-run librequake play x64"),
        "qa":qa.then_some("cocoa-wayctl game-run librequake qa x64"),
        "sustain_qa":{
            "pinned_entry":libre.x64_sustain_qa,
            "command":libre.x64_sustain_qa.then_some("cocoa-wayctl game-run librequake qa x64-sustain"),
            "interactive":false, "mcp_can_launch":false, "steps":92,
            "scope":"Separate offline kit. scripted_play covers steps 16 to 87. first_fire_gap_ns is the longest presentation interval between steps 14 and 15, if observed. Neither measures input latency or engine FPS."
        },
        "audio_qa":{
            "pinned_entry":libre.x64_audio_qa,
            "command":libre.x64_audio_qa.then_some("cocoa-wayctl game-run librequake qa x64-audio"),
            "interactive":false, "mcp_can_launch":false, "playback":false, "capture":false,
            "scope":"Separate scripted x64 kit. 48 kHz stereo game PCM over a dedicated lane. Packet to muted host sink only, not speaker latency."
        },
        "controls":"Click inside the game and move the mouse. Press F8 to capture it when requested, Esc to release. Move with WASD, left click to fire, right click to jump. Press and release F10 to quit. Hold Fn for media keys.",
        "scope":"Separate optional kits. QA checks virtual input and in-game movement. No human or system-wide graphics acceptance."
    });
    json!({
        "id":"sopwith", "title":"Sopwith", "experimental":true, "platform":"macos-arm64",
        "pinned_entry":available, "payload_verified":false, "vm_started":false,
        "available_kits":kits.iter().map(|k| k.id()).collect::<Vec<_>>(),
        "available_transports":transports,
        "troubleshooting":{
            "input":"Use play for manual input and focus the game window. A scripted QA run is not a manual input test. The Windows console and game are separate windows.",
            "timing_coverage":{
                "none":"No display timestamps. Keep the game visible on one display and retry. Do not infer a display rate from GPU completions.",
                "partial":"Only some frames have a positive display timestamp. Unreported frames are not confirmed visible.",
                "complete":"All recorded frames have positive display timestamps. This is not physical input latency."
            }
        },
        "scene12":{
            "id":"scene12", "title":"Scene12", "experimental":true, "api":"Direct3D 12",
            "backend":"Windows x64 via FEX, Proton 11, VKD3D-Proton and Venus on Linux ARM64",
            "pinned_entry":scene12, "payload_verified":false, "vm_started":false,
            "interactive":true, "mcp_can_launch":false, "network":false, "persistent_disk":false,
            "launch":scene12.then_some("cocoa-wayctl game-run scene12 play linux-x64-umu"),
            "scope":"Four-view graphics workload. Separate local kit; not a Windows system driver or a manual input test."
        },
        "sopwith_proton":{
            "pinned_entry":proton_qa.is_some(), "interactive":false, "mcp_can_launch":false,
            "experiment":proton_qa, "checks_static_topology":proton_qa == Some(crate::game_preview::ProtonKit::R26),
            "payload_verified":false, "vm_started":false, "network":false, "persistent_disk":false,
            "backend":"Windows x64 D3D12 via FEX, Proton 11 and VKD3D-Proton on Linux ARM64",
            "qa":proton_qa.map(|_| "cocoa-wayctl game-run sopwith qa proton"),
            "expected_game_frames":301, "vcpus":2, "memory_mib":2048,
            "scope":"Scripted input, six readbacks. Check diagnostics separately. Window startup frames are not game frames."
        },
        "windows_sopwith": {
            "id":"sopwith", "experimental":true, "developer_only":true,
            "backend":"Windows ARM64 guest, temporary disk clone, Q2 game window",
            "pinned_entry":windows, "payload_verified":false, "vm_started":false, "mcp_can_launch":false,
            "launch":windows.then_some("cocoa-wayctl game-run sopwith play windows"),
            "qa":windows.then_some("cocoa-wayctl game-run sopwith qa windows"),
            "owner_qa":(windows && win.owner_qa).then_some("cocoa-wayctl game-run sopwith qa windows --owner-console"),
            "owner_qa_limits":"Foreground terminal only. Check each fresh guest frame before selecting one fixed action. The console window is read-only in this mode.",
            "prewarmed":{
                "pinned_entry":win.ready_window, "payload_verified":false, "vm_started":false,
                "launch":win.ready_window.then_some("cocoa-wayctl game-run sopwith play windows-ready"),
                "mcp_can_launch":false, "manual_console":true, "interactive_only":true,
                "controls":"Start D:\\QA.CMD in the temporary Windows console. Wait for the game window, play there and shut down the guest from the console afterwards.",
                "timing":"The game clock starts after the presenter is ready. The initial clear is not a game frame. This is not a physical input test."
            },
            "direct":{
                "pinned_entry":win.direct, "payload_verified":false, "vm_started":false,
                "backend":"App-specific D3D12 to Metal, Windows ARM64 with Prism",
                "launch":win.direct.then_some("cocoa-wayctl game-run sopwith play windows-direct"),
                "qa":win.direct.then_some("cocoa-wayctl game-run sopwith qa windows-direct"),
                "mcp_can_launch":false, "manual_console":true, "local_approval_required":true,
                "controls":"Run D:\\QA.CMD in the temporary guest. Approve this game in the console. In play, click the picture to start or refocus; the green window button toggles full screen. QA runs automatically after approval. Return to the console to shut down Windows.",
                "limits":"Not a system D3D12 driver. A frame timestamp does not prove a physical click or photon latency."
            },
            "manual_console":true,
            "controls":"Use Win+R, Type D:\\QA.CMD, Enter in the guest console. Play in the game window. After it closes dismiss the guest pause prompt, then use Win+R, Type shutdown, Enter.",
            "limits":"Requires a prepared private guest. QA scripts only the game. Not GPU passthrough, a disk importer, or a system D3D12 test."
        },
        "librequake":{
            "id":"librequake", "title":"LibreQuake", "experimental":true,
            "platform":"macos-arm64", "backend":"Native Linux ARM64 vkQuake, Vulkan, M4 development kit",
            "pinned_entry":libre.play, "qa_entry":libre.qa,
            "payload_verified":false, "vm_started":false, "mcp_can_launch":false,
            "network":false, "audio":false, "persistent_disk":false,
            "vcpus":2, "memory_mib":2048, "interactive_seconds":90,
            "launch":if libre.play { Some("cocoa-wayctl game-run librequake play") } else { None },
            "qa":if libre.qa { Some("cocoa-wayctl game-run librequake qa") } else { None },
            "x64":x64,
            "audio_qa":{
                "pinned_entry":libre.audio_qa,
                "command":libre.audio_qa.then_some("cocoa-wayctl game-run librequake qa audio"),
                "scope":"48 kHz muted transport and focus recovery. Separate scripted kit, no speaker or microphone.",
                "playback":false, "capture":false, "mcp_can_launch":false
            },
            "controls":"Focus the window. Move with WASD, aim with the mouse, click to fire and press Space to jump. Quit from the game menu.",
            "limits":"Separate local kits for interactive and scripted play. QA verifies a virtual seat, not human input. RX to presentation excludes guest and physical display delay.",
            "next":if libre.play {
                "Choose Play LibreQuake in Virtual Machines. Files are verified before an offline guest starts."
            } else if play {
                "Choose LibreQuake x64 in Virtual Machines for interactive play. Scripted QA is separate."
            } else if libre.x64_sustain_qa {
                "Use Virtual Machines > Run pacing test for a scripted x64 check. Play and QA are separate."
            } else {
                "Interactive kit absent or mismatched. No download, fallback or changes to existing disks."
            }
        },
        "controller":{
            "pinned_entry":pad, "device_checked":false,
            "launch":if pad { Some("cocoa-wayctl game-run sopwith play gamepad") } else { None },
            "select":"With the game focused press P to cycle paired extended controllers, Return to use one, 0 for keyboard only. No pairing or global input capture.",
            "controls":"D-pad or left stick to steer. A fires, B drops a bomb, X controls power, Y flips, left shoulder returns home.",
            "qa":"Synthetic input verifies the guest path, not physical hardware."
        },
        "delta_transfer":{
            "pinned_entry":delta,
            "launch":if delta { Some("cocoa-wayctl game-run sopwith play q2") } else { None },
            "description":"Optional packed changes across the VM boundary. Reduces traffic on sparse frames, not a latency guarantee. No automatic switch."
        },
        "network":false, "persistent_disk":false, "vcpus":2, "memory_mib":512,
        "backend":"diskless Linux guest, packed indexed pixels, host DXMT and Metal",
        "interactive_seconds":20, "host_input":"focused window only",
        "controls":"Arrows, X, Space, B, H and F. Escape or close to finish.",
        "mcp_can_launch":false,
        "next":if available {
            "Use Virtual Machines > Play Sopwith or run cocoa-wayctl game-run sopwith play locally. For synthetic input use cocoa-wayctl game-run sopwith qa. The runner checks all assets before boot."
        } else if delta {
            "Choose Play with Delta Transfer or run cocoa-wayctl game-run sopwith play q2. The default kit is unavailable."
        } else if pad {
            "Choose Play with Controller or run cocoa-wayctl game-run sopwith play gamepad. Keyboard input is also supported."
        } else {
            "No matching Sopwith preview kit. See the individual game entries for optional diagnostics. No automatic download or fallback."
        },
        "limits":"A fixed game, not GPU passthrough or a general game launcher. A zero presentation time is unreported, not a visible frame."
    })
}

pub(crate) const HEADER_LIMIT: usize = 64 * 1024;
pub(crate) const FORMATS: &[&str] = &[
    "pe", "msi", "elf", "appimage", "desktop", "flatpak", "unknown",
];
pub(crate) const ARCHES: &[&str] = &["arm64", "x86_64", "x86", "unknown"];
pub const MACHINES: &[&str] = &[
    "linux",
    "linux-rosetta",
    "macos",
    "windows-hvf",
    "windows-tcg",
];

pub fn machine(name: Option<&str>) -> Result<Value, String> {
    let mut items = Vec::new();
    for &profile in MACHINES {
        if name.is_some_and(|n| n != profile) {
            continue;
        }
        let mut item = match profile {
            "linux" | "linux-rosetta" => json!({
                "provider":"linux","arch":if profile=="linux" { "host-native" } else { "arm64" },
                "backend":"Virtualization.framework", "media":"EFI Linux ISO",
                "translation":if profile=="linux" { "native" } else { "rosetta" },
                "network_policy":{
                    "default":"nat", "choices":["nat","offline"], "mcp_can_change":false,
                    "panel":"Check limits.linux_offline. Choose offline at creation or switch while stopped. Verify machines[].network_mode before starting.",
                    "scope":"Local registration only. Offline means no virtual NIC. Shared NAT follows macOS networking and is not a VPN bypass. Recheck after removing and registering a VM again."
                },
                "viewer":{
                    "default":false, "source_only":true, "with_catalog":false,
                    "panel":"Check limits.surface_viewer in Virtual Machines. In a paired Developer Preview or the standalone --panel kit, choose Start + App Windows on an installed ARM64 Linux VM.",
                    "preview_build":"For a local build use native/guest/proton/prepare.py --preview-app --surface-kit-sha256 KIT_JSON_SHA256 with --surface-kit DIR or the surface directory under --build-root, plus the other required inputs.",
                    "panel_guest":"./cocoa-way-bridge app /absolute/program",
                    "panel_decorations":panel_decorations(),
                    "panel_choices":panel_choices(),
                    "panel_clipboard":panel_clipboard(),
                    "panel_playback":panel_playback(),
                    "panel_animation":"Optional in Linux: ./cocoa-way-bridge app --paced /absolute/program for continuous animation. Omit --paced for typing and browsing.",
                    "panel_motion":"Optional: ./cocoa-way-bridge app --paired-motion /absolute/program on a matching kit. If the focused app asks for lock, F8 captures and Esc releases. Unmatched events use regular motion.",
                    "panel_window":"Optional: ./cocoa-way-bridge app --window-state /absolute/program on a matching kit. Use the Mac window controls to zoom, enter fullscreen or restore. This does not let Linux change Spaces.",
                    "panel_check":"./cocoa-way-bridge check /absolute/program",
                    "panel_media":"Optional read-only COCOA_WAY disk. Installation is manual; see panel_setup. No host folders are shared.",
                    "panel_setup":PANEL_SETUP,
                    "panel_check_scope":PANEL_CHECK_SCOPE,
                    "panel_keyboard":"US by default. In Linux check ./cocoa-way-bridge --capabilities. Use --layout only for a listed panel_layouts entry; see comparison.viewer_kit.panel_keyboard in transport-plan vm rootless native.",
                    "panel_scaling":"The paired app preset supports wp_viewporter and fractional scale v1. It advertises the main display's integer backing scale at connection time, not per-monitor updates.",
                    "requires_local_confirmation":true, "mcp_can_approve":false,
                    "guide":"cocoa-wayctl transport-plan vm rootless native",
                    "scope":"One guest-selected app at a time. Use Receive Next App in the kit panel or viewer-rearm on the worker pipe after disconnect. Installed VM defaults are unchanged."
                },
                "guest_catalog":{
                    "default":false, "read_only":true, "once_per_boot":true,
                    "host":"On an installed, stopped VM choose Start + Guest Tools. Normal starts and installers do not expose this port.",
                    "requires":"The Linux guest binary and access to the org.cocoaway.guest.v1 VirtIO port for the chosen non-root user. Not installed automatically.",
                    "guest_command":"cocoa-way-guest --publish-apps",
                    "visibility":"Names stay in the local panel. The inventory reports phase, count and truncation, not names or commands."
                },
                "notes":if profile=="linux" {
                    "Install, shut down, then start from disk. Closing the console does not power off Linux."
                } else {
                    "Apple silicon only. Select an ARM64 Linux installer. The rosetta VirtIO FS share needs guest setup. Check the x86_64 loader and libraries separately; this does not enable 32-bit binaries."
                }
            }),
            "macos" => json!({
                "provider":"macos","arch":"arm64","backend":"Virtualization.framework",
                "media":"Compatible macOS restore IPSW", "translation":"native",
                "notes":"Apple silicon only. Keep the same machine identity and auxiliary storage. Wait for installation to finish before starting from disk."
            }),
            "windows-hvf" | "windows-tcg" => json!({
                "provider":profile, "arch":if profile=="windows-hvf" { "arm64" } else { "x86_64" },
                "backend":if profile=="windows-hvf" { "QEMU + Hypervisor.framework" } else { "QEMU TCG" },
                "media":"Matching Windows EFI ISO or a read-only FAT32 setup disk (.raw, one bootable MBR partition at LBA 2048). Not an installed system disk.",
                "translation":"native", "experimental":true,
                "tpm":false,"secure_boot":false,"network":false,"hardware_3d_verified":false,
                "notes":"Requires local Homebrew QEMU with EDK2. Offline, separate QEMU window. Closing it may stop the guest. Does not satisfy Windows 11 installation requirements."
            }),
            _ => unreachable!(),
        };
        if profile != "macos" {
            item["installer_once"] = json!({
                "default":false, "persistent":false, "media_read_only":true, "mcp_can_attach":false,
                "requires_local_confirmation":true, "max_bytes":34359738368_u64,
                "panel":"On a powered-off registered VM choose Boot from Another Installer… and confirm locally. Use matching EFI installation media, not a data ISO. The saved installer and disk binding stay unchanged.",
                "risk":"Installation can erase guest data on the existing writable disk. Back up first.",
                "preflight":"Reload Virtual Machines. Check limits.installer_once and machines[].installer_once_available. saved_installer_present only reports the file at the saved location, not bootability, and is not required."
            });
            item["data_iso"] = json!({
                "default":false, "read_only":true, "disk_boot_only":true,
                "persistent":false, "mcp_can_attach":false,
                "panel":"On a stopped, installed VM choose Start + Data ISO… to attach one local, non-bootable ISO 9660 image for this session. Use a normal disk start next time to omit it.",
                "preflight":"Reload Virtual Machines. Check limits.data_iso and provider availability. The VM and helper must both support this mode.",
                "status":"machines[].data_iso_attached reports a worker attachment, not proof of a guest mount.",
                "min_bytes":65536, "max_bytes":8589934592_u64
            });
        }
        if profile == "windows-hvf" {
            item["guest_diagnostics"] = json!({
                "default": false, "disk_boot_only": true, "mcp_can_start": false,
                "panel": "Virtual Machines > Start + Diagnostics. Use an installed ARM64 Windows VM with a signed VirtIO serial driver and the matching guest executable.",
                "tools_iso": {
                    "panel":"More > Start + Diagnostics & Tools ISO… boots the installed system with a read-only data CD. Run the matching guest executable yourself; this neither installs drivers nor boots the CD.",
                    "paired_build":crate::game_preview::library::windows_tools().is_some(),
                    "included":"In a paired preview choose Start with Included Disc. The app verifies the adjacent ISO on the Mac before boot. In Windows, open Diagnostics.cmd for a report back over the signed VirtIO serial driver. Pairing does not prove the ISO is present, mounted, or that graphics are accelerated.",
                    "guest_only":{"launcher":"Graphics.cmd","requires_serial":false,"reports_to_host":false,
                        "usage":"If present, run manually in Windows to check DXGI adapters and D3D11/D3D12 device creation. Exit 0 means a report was printed, not that the host GPU was used."},
                    "preflight":"Reload Virtual Machines and check machines[].windows_diagnostics_iso_available. The helper must advertise limits.windows_diagnostics_iso. data_iso_attached confirms attachment only.",
                    "mcp_can_attach":false, "read_only":true, "persistent":false
                },
                "guest": "cocoa-way-guest-windows-arm64.exe --virtio-diagnostics",
                "guest_with_d3d12": "cocoa-way-guest-windows-arm64.exe --virtio-diagnostics-d3d12",
                "result": "Choose one command per boot. Read machines[].windows_graphics.d3d11. Only the extended command also reports d3d12: missing_runtime, no_candidate, untested, failed or created. Waiting means no reply yet. Missing d3d12 means no result, not failure. Creation is not proof of feature level 12, rendering, host acceleration or presentation."
            });
        }
        item["profile"] = json!(profile);
        items.push(item);
    }
    if items.is_empty() {
        return Err("Unknown VM profile. Use machine-plan for accepted names.".into());
    }
    Ok(json!({
        "profiles":items, "read_only":true, "host_probed":false, "execution":"none",
        "creation":{"free_margin_gib":1, "space":"Choose a volume with space for the full disk plus 1 GiB. Actual disk use grows as needed.",
            "recovery":"If machines[].saved_installer_failed is true, retry on the registered VM. If installer_replacement_offered is true, the original media is unavailable, not necessarily a boot failure. Start from Disk for an installed system, or back up guest data and choose Boot from Another Installer… locally for one boot."},
        "preflight":"Use machines for cached host availability. Reload Virtual Machines for the latest results. Availability does not verify media, OS boot or graphics acceleration."
    }))
}

fn policy() -> Value {
    json!({
        "selection": "manual",
        "ranked": false,
        "compatibility": "unverified",
        "performance": "unmeasured",
        "auto_install": false,
        "auto_run": false,
        "changes_default": false
    })
}

pub fn catalog() -> Value {
    json!({
        "formats": FORMATS,
        "architectures": ARCHES,
        "providers": {
            "linux": "Linux environment matching the application and its userspace",
            "linux-arm64": "ARM64 Linux environment with compatible userspace",
            "linux-x86-translation": "Linux with a translator and libraries for this x86 ABI",
            "windows-arm": "Windows on ARM with compatible native or guest translation support",
            "windows-x86-emulation": "Emulated x64 Windows with the required application ABI",
            "wine": "Compatible Wine build, CPU environment and prefix",
            "proton": "Compatible Windows game and Linux Steam environment",
            "remote-machine": "Separately configured matching remote environment"
        },
        "inspection": {"local_only": true, "max_header_bytes": HEADER_LIMIT},
        "policy": policy()
    })
}

fn canonical(input: &str, names: &'static [&str]) -> Option<&'static str> {
    names
        .iter()
        .copied()
        .find(|name| name.eq_ignore_ascii_case(input))
}

/// Candidates are conditional, not a fallback order. No path or host state is
/// consulted, including for a format/architecture supplied directly by a caller.
pub fn plan(format: &str, arch: &str) -> Result<Value, String> {
    let format = match format {
        s if s.eq_ignore_ascii_case("exe") => "pe",
        s => canonical(s, FORMATS).ok_or("Invalid application format.")?,
    };
    let arch = match arch {
        s if s.eq_ignore_ascii_case("aarch64") => "arm64",
        s if s.eq_ignore_ascii_case("amd64") => "x86_64",
        s if s.eq_ignore_ascii_case("i386") => "x86",
        s => canonical(s, ARCHES).ok_or("Invalid application architecture.")?,
    };
    let mut candidates = Vec::new();
    match (format, arch) {
        ("unknown", "unknown") | ("pe" | "elf" | "appimage", "unknown") => {}
        ("unknown", _) => return Err("Unknown format requires unknown architecture.".into()),
        ("pe" | "msi", _) => {
            candidates.push("windows-arm");
            if arch != "arm64" {
                candidates.push("windows-x86-emulation");
            }
            if matches!(arch, "x86" | "x86_64") {
                candidates.push("wine");
                if format == "pe" {
                    candidates.push("proton");
                }
            }
        }
        _ => {
            candidates.push(match arch {
                "arm64" => "linux-arm64",
                "x86" | "x86_64" => "linux-x86-translation",
                _ => "linux",
            });
            if matches!(arch, "x86" | "x86_64") {
                candidates.push("linux");
            }
        }
    }
    if !candidates.is_empty() {
        candidates.push("remote-machine");
    }
    let prerequisite = match format {
        "msi" => "Verify installer architecture and Windows Installer compatibility.",
        "flatpak" => "Verify Flatpak application, architecture and runtime in the target.",
        "desktop" => "Verify the desktop entry target and dependencies in the target.",
        "appimage" => "Verify the payload ABI and AppImage mount or extraction requirements.",
        "elf" => "Verify Linux ABI, loader and libraries.",
        "pe" => "Verify Windows ABI, dependencies and application compatibility.",
        _ => "Identify the application before choosing a runtime.",
    };
    Ok(json!({
        "format": format, "arch": arch, "candidates": candidates,
        "prerequisite": prerequisite, "policy": policy()
    }))
}
