//! Offline route policy shared by the CLI and MCP. No discovery or launch.
use cocoa_way_core::{MAX_DAMAGE, clipboard, raster, transport, wire};
use serde_json::{Value, json};

pub const TARGETS: &[&str] = &[
    "remote-ssh",
    "local-socket",
    "local-process",
    "apple-container",
    "docker",
    "orbstack",
    "vm",
];
pub const PRESENTATIONS: &[&str] = &["desktop", "rootless"];
pub const PROVIDERS: &[&str] = &[
    "automatic",
    "waypipe",
    "waypipe-stdio",
    "direct-wayland",
    "vm-console",
    "native",
    "external",
];

pub fn plan(
    target: Option<&str>,
    presentation: Option<&str>,
    provider: Option<&str>,
) -> Result<Value, String> {
    let Some(target) = target else {
        if presentation.is_some() || provider.is_some() {
            return Err("Choose a transport target first.".into());
        }
        return Ok(json!({
            "targets":TARGETS, "presentations":PRESENTATIONS, "providers":PROVIDERS,
            "execution":"none", "runtime_probed":false, "preferences_changed":false,
            "usage":"cocoa-wayctl transport-plan TARGET [PRESENTATION [PROVIDER]]",
            "defaults":"desktop / automatic. Waypipe for forwarding, direct Wayland for a host client, console for a Linux VM.",
            "opt_in":"waypipe-stdio is Apple Container only. Use transport-plan vm desktop native for the comparison recipe, not an app launch.",
            "limits":"Native forwarding is a source experiment, not a desktop launcher or external plugin. Plans describe prerequisites, not installed software."
        }));
    };
    let presentation = presentation.unwrap_or("desktop");
    let provider = provider.unwrap_or("automatic");
    if !TARGETS.contains(&target)
        || !PRESENTATIONS.contains(&presentation)
        || !PROVIDERS.contains(&provider)
    {
        return Err(
            "Unknown target, presentation or provider. Use transport-plan to list options.".into(),
        );
    }

    // VM consoles do not export a Wayland socket. An independently configured
    // Linux guest endpoint is a remote-ssh or local-socket target instead.
    let default = match (target, presentation) {
        ("vm", "rootless") => None,
        ("vm", _) => Some("vm-console"),
        ("local-process", _) => Some("direct-wayland"),
        ("remote-ssh" | "local-socket" | "apple-container" | "docker" | "orbstack", _) => {
            Some("waypipe")
        }
        _ => unreachable!(),
    };
    let selection = match provider {
        "automatic" => default,
        "waypipe-stdio" if target == "apple-container" => Some(provider),
        _ => default.filter(|&candidate| candidate == provider),
    };
    let mut result = json!({
        "target":target, "presentation":presentation, "provider":provider,
        "default":default, "selection":selection,
        "scope":"Offline route only; verify prerequisites before use.",
        "execution":"none", "runtime_probed":false, "preferences_changed":false
    });
    if target == "vm" {
        result["comparison"] = vm_comparison();
    }
    if selection.is_none() {
        result["reason"] = json!(match provider {
            "native" =>
                "Cocoa Native needs the matching VM host and private VirtIO lanes. This plan cannot launch an app.",
            "external" => "No external transport plugin is wired to the launcher.",
            "waypipe-stdio" => "Only Apple Container supports the stdio relay.",
            _ if target == "vm" =>
                "The VM console cannot forward individual windows or provide a Waypipe endpoint.",
            _ => "This target does not support the requested provider.",
        });
        result["next"] = json!(if target == "vm" && provider == "native" {
            "For a matching Linux App Windows kit, see comparison.viewer_kit.panel_keyboard before requesting an app in Linux. Approval is still required on the Mac."
        } else if target == "vm" {
            "Use vm desktop for the Linux console. For forwarding, configure a guest endpoint and plan remote-ssh or local-socket."
        } else {
            "Request automatic for this target to see its supported route and prerequisites."
        });
        return Ok(result);
    }
    if target == "vm" {
        result["requires"] = json!(
            "Virtualization.framework, a host-native Linux VM and guest VirtIO graphics. No Waypipe required."
        );
        result["next"] = json!(
            "Use cocoa-wayctl machine-plan linux, then Virtual Machines > Open Console. This is a whole guest display, not app forwarding."
        );
        return Ok(result);
    }

    result["display"] = json!(match presentation {
        "rootless" =>
            "Experimental: individual native xdg-shell toplevels only. Use a dedicated rootless display; no nested compositor or Xwayland projection.",
        _ =>
            "One desktop per Cocoa-Way display slot. Use this mode for a nested Wayland compositor.",
    });
    result["protocol"] = json!(
        "Smithay Wayland display: wl_compositor, wl_shm and xdg_wm_base. Use SHM-capable clients; do not assume DMA-BUF import."
    );
    if target == "local-process" {
        result["next"] = json!(
            "Point a local Wayland client at the matching display's XDG_RUNTIME_DIR and WAYLAND_DISPLAY. No Waypipe, VM or Linux binary translation."
        );
        return Ok(result);
    }
    result["waypipe"] = json!({
        "requires":"Compatible macOS and Linux Waypipe builds, including the selected compression and CLI options. No Cocoa-Way agent required.",
        "check":"Check waypipe --version on both ends and verify protocol compatibility. A distro package is not guaranteed to match.",
    });
    match target {
        "remote-ssh" | "local-socket" => {
            result["display_selection"] = json!(
                "Select an existing slot with the requested presentation; Connections and run_waypipe.sh do not change it."
            );
            result["next"] = json!(if target == "remote-ssh" {
                "Use cocoa_way_connection_template (ssh) with a reachable Linux host, Waypipe in its PATH and an installed application. SSH defaults to zstd; choose a codec both ends support."
            } else {
                "Use cocoa_way_connection_template (local) with a shared Unix socket path. Client only: arrange the matching Waypipe server, application and compression separately."
            });
        }
        "apple-container" => {
            result["requires"] = json!(
                "Running Apple Container, a GUI image with Waypipe, sh, Perl and the app; host Waypipe must support --ssh-bin, --remote-bin and --remote-socket. Compression defaults to none."
            );
            result["relay"] = if provider == "waypipe-stdio" {
                json!({"mode":"stdio", "opt_in":"COCOA_WAY_APPLE_TRANSPORT=stdio", "audio":"No published audio socket."})
            } else {
                json!({
                    "mode":"auto", "preferred":"V2 --publish-socket (CWV2 handshake)",
                    "fallback":"stdio if unsupported or after successful cleanup of a startup failure; never retry an active relay failure.",
                    "audio":"Separate published socket and guest audio tools; unavailable over stdio."
                })
            };
            result["next"] = json!(
                "Review cocoa_way_application_template with the requested presentation, then run Check on the profile."
            );
        }
        "docker" | "orbstack" => {
            result["next"] = json!(
                "Use a running Docker-compatible runtime and a profile sharing the Waypipe Unix socket. The image needs Waypipe server, sh and the app. No Apple V2 relay."
            );
        }
        _ => unreachable!(),
    }
    Ok(result)
}

fn terminal_tests(boot: &str) -> Value {
    let terminal = format!("{boot} --terminal");
    let pair = |name: &str, a: &str, b: &str| {
        let modules = if b == "vsock-fused" {
            " --vsock-modules MODULES"
        } else {
            ""
        };
        json!({"command":format!("{terminal} --abba --terminal-pair {name}{modules}"), "boots":[a,b,b,a]})
    };
    json!({
        "test":terminal,
        "paced":format!("{terminal} --abba --terminal-pair waypipe-fused --paced"),
        "preview":format!("{terminal} --abba --terminal-pair waypipe-fused --preview --preview-drawables 2"),
        "presentation":"Use --paced to match the 31..47 ms --preview stimulus intervals without displaying. Preview uses one passive AppKit window, full uploads on numbered markers and 2 or 3 drawables (default 3). No repaint pairs. key_to_present counts only matching Metal presentedTime receipts; null in key_to_present_ns means missing feedback, not zero latency.",
        "diff_replay":format!("{terminal} --diff-replay"),
        "replay_scope":"Reconstruct the same PTY frames with four encoders. Host scan and packing costs only. Not VM latency or scanout.",
        "requires":"xkbcli and pinned Debian arm64 weston-terminal, libraries, fonts and data from tests/surface/vm/terminal.py and weston.py in target/terminal-debs.",
        "modes":"--terminal checks fixed guest PTY lines. --terminal --abba defaults to rows. Use --terminal-pair for other pairs, never --compare-waypipe.",
        "pairs":{
            "rows":pair("rows", "baseline", "trim"),
            "reuse":pair("reuse", "trim", "reuse"),
            "waypipe":pair("waypipe", "waypipe", "reuse"),
            "rect":pair("rect", "reuse", "rect"),
            "waypipe-rect":pair("waypipe-rect", "waypipe", "rect"),
            "regions":pair("regions","rect","regions"),
            "waypipe-regions":pair("waypipe-regions","waypipe","regions"),
            "fused":pair("fused", "regions", "fused"),
            "waypipe-fused":pair("waypipe-fused", "waypipe", "fused"),
            "fused-profile":pair("fused-profile", "regions-profile", "fused-profile"),
            "vsock":pair("vsock", "console-fused", "vsock-fused"),
            "vsock-repaint":pair("vsock-repaint", "console-fused", "vsock-fused"),
            "waypipe-repaint":pair("waypipe-repaint", "waypipe", "fused")
        },
        "vsock":"For vsock and vsock-repaint only, MODULES is the directory of three pinned Arch arm64 7.1.6-1 kernel modules listed in tests/surface/vm/terminal_pairs.py. Both boots load identical modules. Compare three VirtIO console lanes to three VM-local socket lanes with the same fused encoder, never TCP.",
        "repaint":"The -repaint pairs alternate red and cyan terminal backgrounds; 12 distributed color samples and the numbered marker must match for each of 128 rounds per boot.",
        "profile":"Only fused-profile adds guest --capture-stats to --regions or --fused. Per-boot guest_stages covers eligible large frames only, not PTY markers or raw pixels. Each total_ns sums one stage (read, compare, queue, pack or transfer), not end-to-end latency.",
        "parity":"Same terminal, PTY child, keymap and 2x virtual output across boots. Real Waypipe carries input and graphics together, without per-key ACKs.",
        "timing":"128 synthetic character + Enter rounds per boot to the matching guest PTY marker in the host raster, not the screen. Pooled p50/p95/p99 per mode; guest_wait4 is guest process usage, not host or whole VM.",
        "bytes":"Compare ABBA wire_bytes both ways including framing and QA handshakes. Native pixel_bytes includes graphics headers (startup/typing/end); Waypipe total_bytes is unframed stream traffic."
    })
}

fn guest_bridge() -> Value {
    json!({
        "binary":"cocoa-way-bridge", "capabilities":"cocoa-way-bridge --capabilities",
        "launch":"Unprivileged Linux, one WAYLAND_SOCKET client. Launcher supplies read-write VirtIO ports or stream sockets on FDs 3/4/5 (control, input, graphics).",
        "options":"run-fds: --keymap FILE for keyboard, --output W H SCALE MILLIHZ for virtual output.",
        "selection":"Guest-local wl_data_device_manager v2 with keyboard focus. Manual UTF-8 and additional PNG exchange need the matched five-port kit and explicit opt-in on both sides. No drag and drop.",
        "damage":"Baseline keeps full damage. Choose one: --row-diff skips unchanged outer rows, --row-reuse also recycles a snapshot, --rect-diff crops horizontally, --regions packs bounded groups of changed rows, --fused compares SHM in bands while reading from a full, acknowledged base.",
        "cursor":{
            "opt_in":"run-fds --pointer requires FD 6 and a mutually negotiated CWT1 cursor lane.",
            "position":"host", "shape":"wp_cursor_shape_manager_v1 v1",
            "relative_motion":true, "separate_raw_deltas":false,
            "paired_motion":{"default":false,"source":"AppKit event with matching window, time and deltas. CoreGraphics unaccelerated movement, not raw HID.","input_kind":7,"bytes":40,"requires":"Negotiated RELATIVE_PAIR and active pointer lock. Fall back to regular motion when native data is unavailable."},
            "lock":"host approval per focus; no confinement",
            "update_bytes":48, "bound_update_bytes":56,
            "images":"run-virtio --cursor-images: bind a logical hotspot to a surface generation and exact commit, never a host handle. Up to 128x128 logical points and 256x256 pixels, integral scale; no new port."
        }
    })
}

fn viewer_kit() -> Value {
    let mut kit = json!({
        "build":"python3 -B scripts/build-surface-kit.py",
        "default":false, "installed":false, "automatic_launch":false,
        "requirements":"Source build on Apple silicon, macOS 14+, Metal. Use the matched worker and viewer in the printed kit directory, not the installed helper.",
        "host":"cocoa-way-vm --run ABS_BUNDLE ID [--linux-rosetta] --surface-viewer",
        "on_demand":"Optional: append --on-demand after clipboard options and before --audio-output. One drawable worker per window, two drawables, VSync on. Omit to use the display link.",
        "lifetime":"Only a prepared, stopped Linux machine. Keep worker stdin open. One viewer per grant on guest request. Use show for the console. Not combined with installers.",
        "catalog_default":false,
        "manual_start_default":false,
        "manual_start":"For a guest-selected app, put --manual-start last on the kit host and use run-virtio --manual-start in Linux. While running, status returns viewer_offer. Send viewer-start TICKET or viewer-skip TICKET once on worker stdin within four minutes. The guest waits at most five minutes. Skip exits the bridge with code 2. No host-supplied path, arguments or catalog permission. Wait for port release before viewer-rearm.",
        "catalog":"Optional read-only names: build with python3 -B scripts/build-surface-kit.py --guest-tools (requires Go). Use --guest-tools --surface-viewer in that order on the host. Separately run cocoa-way-guest --publish-apps as a guest user with access to org.cocoaway.guest.v1. One publication per boot, independent of viewer-rearm. No app launch permission.",
        "restart":"Wait for Viewer ports released. Send viewer-rearm on worker stdin and wait for Viewer ready before starting the next bridge in this VM. Each grant gets fresh channels. No automatic rearm.",
        "ports":["org.cocoaway.surface.control.v1","org.cocoaway.surface.input.v1","org.cocoaway.surface.graphics.v1"],
        "optional_ports":["org.cocoaway.surface.cursor.v1", "org.cocoaway.surface.clipboard.v1"],
        "guest":"As an unprivileged user granted access to those three ports, run the kit's ARM64 cocoa-way-bridge run-virtio --keymap /absolute/expanded.xkb -- /absolute/program in Linux.",
        "cursor":"If the guest user has the cursor port, use run-virtio --pointer for shapes or run-virtio --cursor-images with the matched viewer for bitmap cursors. Position stays local. Unsupported or missing images use an arrow.",
        "capture":"F8 over focused content accepts a pending guest pointer lock. Esc or F8 releases it. A focus or geometry change also releases. No automatic grab. Deltas use scaled macOS points, not raw HID.",
        "clipboard":"Off by default. Only for a trusted guest with all five ports. Host: append --clipboard-text after --surface-viewer. Guest: run-virtio --cursor-images --clipboard-text --keymap /absolute/expanded.xkb -- /absolute/program. With the viewer focused, Cmd+Shift+V offers Mac text to Linux; Cmd+Shift+C takes Linux selection text to Mac. Paste separately in the target app. No background sync or MCP clipboard access.",
        "clipboard_utf8_bytes":clipboard::LIMIT, "clipboard_default":false,
        "audio_default":false,
        "audio":"For Linux playback, put --audio-output after display options and before optional --manual-start on the host only. Requires the guest VirtIO sound driver and working audio stack. No microphone, separate from the container audio relay.",
        "clipboard_png":"For a trusted Linux session only, add --clipboard-png after --clipboard-text on both ends. Cmd+Shift+Option+V offers Mac PNG to Linux, Cmd+Shift+Option+C requests Linux image/png for Mac. Static PNG only, RGBA8 conversion, metadata discarded. No automatic transfer or fallback to text.",
        "clipboard_png_bytes":clipboard::PNG_LIMIT, "clipboard_png_axis":clipboard::PNG_AXIS,
        "clipboard_png_pixels":clipboard::PNG_PIXELS,
        "max_windows":4,
        "subsurfaces":"Off by default. Guest: run-virtio --cursor-images --subsurfaces enables wl_subcompositor v1 for up to 16 SHM children per client. Root-clipped software composition, 128 MiB retained pixel budget, no --fused. No extra port. --viewer-tree checks a moving child and input at its former location.",
        "viewports":"wp_viewporter v1 and wp_fractional_scale_manager_v1 v1 are enabled with the panel app preset on a matching OUT1 link. Scale is fixed at startup. For a 1.5x guest fixture use run-virtio --cursor-images --subsurfaces --output 1920 1080 2 60000 --viewport-scale 180. The argument is in 120ths; round up for the integer output scale. The guest flattens cropped and rotated SHM into an upright raster.",
        "popups":"Off by default. With a matched developer viewer, run-virtio --cursor-images --popups enables xdg-shell v1 menus inside each application window. Up to eight layers. Only grabbed menus take input. No extra port.",
        "limits":"One SHM application, up to four unrotated top-level windows, no GPU import. Expanded UTF-8 XKB keymap must end in one NUL byte."
    });
    let panel = json!({
        "panel_build":"python3 -B scripts/build-surface-kit.py --panel",
        "panel_preview":"If limits.surface_viewer and limits.bridge_media are true in the installed Developer Preview, use its Virtual Machines panel directly. A separate kit is not needed.",
        "panel":"Run cocoa-way from the printed kit directory. Virtual Machines > Start + App Windows (ARM64 Linux disk boot). Open Console, request one app in Linux, then Allow Once or Skip Request on that VM. Receive Next App appears after release. No clipboard, sound or app catalog on this boot path.",
        "panel_guest":"./cocoa-way-bridge app /absolute/program",
        "panel_decorations":{
            "require":"Linux bridge panel_decorations and a client that negotiates zxdg_decoration_manager_v1 in app or offer mode. Not available with --window-state or --paired-motion.",
            "mode":"server_side", "crop_client_frame":false
        },
        "panel_choices":{
            "require":"Use only when limits.viewer_choices and the Linux bridge's panel_choices are true. Otherwise use panel_guest for a single app.",
            "guest":"./cocoa-way-bridge offer /absolute/first /absolute/second",
            "scope":"As a regular Linux user, offer 1 to 8 installed executables with distinct simple filenames and no arguments. Names are supplied by Linux. In Virtual Machines choose one app to allow once, or Skip Request. The selection expires when the request ends.",
            "mcp_launch":false
        },
        "panel_clipboard":{
            "require":"Only with limits.viewer_clipboard and bridge panel_clipboard. For this boot use Virtual Machines > More > Start + Manual Clipboard… and confirm for a trusted Linux VM.",
            "guest":"./cocoa-way-bridge app --clipboard /absolute/program",
            "choices":"./cocoa-way-bridge offer --clipboard /absolute/first /absolute/second",
            "transfer":"With the app window focused, Cmd+Shift+V sends text to Linux. Cmd+Shift+C replaces the Mac clipboard from Linux. Add Option for PNG. Paste separately in the destination. No automatic sync.",
            "default":false, "mcp_transfer":false
        },
        "panel_animation":"./cocoa-way-bridge app --paced /absolute/program",
        "panel_motion":"./cocoa-way-bridge app --paired-motion /absolute/program",
        "panel_window":"./cocoa-way-bridge app --window-state /absolute/program",
        "panel_repeat_policy":"OUT1 only. After two consecutive verified repeats of an unchanged top-level image, defer its next frame callback to a display tick. A changed image or geometry restores immediate credit. No timer without a pending callback.",
        "panel_pacing":"Optional in the matched OUT1 kit. Throttle Wayland frame callbacks to the main display rate negotiated at launch. Does not delay input or SHM release, force vsync on the client, or import GPU buffers. Leave off for browsers and terminals.",
        "panel_check":"./cocoa-way-bridge check /absolute/program",
        "panel_check_scope":"Local executable, embedded keymap and four VirtIO port permissions. Does not open ports, start the app or test the host. If a lane is denied, ask the Linux administrator for read/write access to only the named devices, not the entire /dev tree. Do not run the bridge as root.",
        "panel_setup":"Copy cocoa-way-bridge from the COCOA_WAY disk (or the matching kit) to a user directory in Linux. Use chmod +x if needed. Run as a regular user with access to the control, input, graphics and cursor ports and the absolute path of an installed Wayland app. US by default, cursor images, clipped menus and SHM subsurfaces. No host clipboard.",
        "panel_keyboard":{
            "default":"us",
            "capabilities":"./cocoa-way-bridge --capabilities",
            "require":"Run in Linux on the exact bridge you will use. Require panel_app and panel_check true. If panel_layouts is present it must include us. Do not infer layouts from help text or the host keyboard.",
            "select":"Replace LAYOUT with one advertised lowercase code (us, gb, de or fr). Run check first; only on success request the same layout with app. Right Alt is AltGr for non-US layouts. No host IME forwarding.",
            "check":"./cocoa-way-bridge check --layout LAYOUT /absolute/program",
            "app":"./cocoa-way-bridge app --layout LAYOUT /absolute/program",
            "fallback":"For US, omit --layout and use panel_check then panel_guest. This is the only preset for legacy panels without panel_layouts or kits listing only us. US needs no extra build tools.",
            "missing":"If the requested layout is absent, stop. Do not silently substitute US. Use a matching kit built with xkbcli and xkeyboard-config on the Mac and check again."
        },
        "panel_media":{"probe":"bridge_media","volume":"COCOA_WAY","read_only":true,"host_share":false,"automatic_install":false,"worker":"Optional --bridge-media immediately before --manual-start. Only a matched Linux viewer kit can attach the single-file tools disk."},
        "panel_custom_keyboard":"./cocoa-way-bridge run-virtio --manual-start --cursor-images --popups --subsurfaces --rect-diff --keymap /absolute/expanded.xkb -- /absolute/program",
        "panel_permissions":"Only approve a request you initiated. The app controls its windows and receives focused input. No guest paths, viewer tickets, acceptance or launch commands via MCP.",
        "panel_metrics":{
            "source":"Reload Virtual Machines, then read cocoa-wayctl --json machines or cocoa_way_machines. Optional viewer_metrics for this accepted or released round only. A missing object or null distribution means no sample.",
            "sampling":"Best effort on image updates, at most once every two seconds plus one final snapshot after a clean exit. No idle polling. The panel reads a cache.",
            "bytes":"surface_rx_bytes and graphics_rx_bytes count CWT1 receive lanes including framing. metal_staging_bytes counts pixel copies to Metal staging only. Retained updates are not dropped frames.",
            "timing":"seat_ack_rtt_us: nearest-rank p50/p95/p99 of the last 256 successful seat messages, measured on the host from dequeue to ACK. input_lane also counts window actions. Neither measures physical input or presentation."
        },
    });
    if let (Value::Object(kit), Value::Object(fields)) = (&mut kit, panel) {
        kit.extend(fields);
    }
    kit
}

fn vm_comparison() -> Value {
    let bridge = "python3 -B scripts/test-wayland-bridge.py";
    let boot = format!("{bridge} --kernel KERNEL");
    let weston = format!("{boot} --weston");
    let hvf = "python3 -B scripts/test-hvf-surface.py";
    json!({
        "scope":"Source recipes only. --kernel boots diskless ARM64 Linux; --preview and --viewer open test windows. HVF is a separate EL1 fixture.",
        "agent":"cocoa-way-bridge: one local Wayland client, no network listener or remote commands. Check --capabilities in the guest.",
        "protocol":"CWT1 v1, matching nonzero session and required control/input/surface/resource lanes. Three private VirtIO console ports: metadata/ACK, input, pixels. Optional fourth port: cursor feedback. Optional fifth: explicit text exchange.",
        "limits":{
            "negotiated_chunk_range_bytes":[4096,transport::MAX_CHUNK], "fixture_chunk_bytes":256 << 10,
            "surface_commit_v1_header_bytes":wire::HEADER, "max_damage_rects":MAX_DAMAGE,
            "max_commit_bytes":wire::MAX_LEN, "max_image_bytes":raster::MAX_IMAGE
        },
        "surface":"SurfaceCommitV1 (APR1 body), one outstanding update. Full or retained-base CPU copies; ACK returns credit, not presentation. Callback-only commits can use a frame tick.",
        "client":"Wayland Lite: wl_compositor v4, wl_shm v1 ARGB/XRGB8888, xdg_wm_base v1 toplevel, wl_seat v5 pointer. Optional clipped popups and SHM subsurfaces, keyboard and fixed wl_output v4; no GPU import.",
        "requires":"Apple silicon Mac, external checkout with local target, cached crates and nightly Rust aarch64-unknown-linux-musl. Boots need Virtualization.framework, Swift, codesign, Go and the pinned Arch 7.1.6-1-aarch64-ARCH Image (KERNEL).",
        "build_only":bridge,
        "reference":"Real Waypipe v0.11.3-darwin.1 --oneshot --no-gpu --compress none --threads 1 over VirtIO, not SSH or Apple V2. Wayland Lite runs on host for Waypipe, guest for native.",
        "prepare_pair":"python3 -B scripts/build-waypipe-ab.py",
        "pair_requires":"Only Waypipe comparisons need trusted macOS arm64 and Linux aarch64-musl binaries in target/wp-ab-pair. Offline build: Python 3.12+, pinned sibling waypipe-darwin checkout and cached crates.",
        "source_test":format!("{boot} --compare-waypipe"),
        "motion":{
            "order":"Same 640x360 SHM client, 200 one-row updates. Append --reference-first to source_test to reverse order or --abba for four boots in both orders, never both.",
            "timing":"Compare host motion to image (receipt plus admitted pixels). Native also reports dispatch (flush ACK) and client (receipt after release and frame callback). Held/merged test backpressure, not display drops.",
            "bytes":"Waypipe sent/received exclude relay framing and test receipts. Native pixel_bytes excludes CWT1 headers; snapshot_read_bytes counts provider SHM reads, not internal copies."
        },
        "client_test":weston,
        "client_test_requires":"Pinned Debian weston-simple-shm and libraries from tests/surface/vm/weston.py in target/debian-wayland, plus xkbcli. No downloads or package install.",
        "weston":{
            "translated":format!("{weston} --rosetta-modules MODULES"),
            "translation":"Requires VZ Linux translation, amd64 packages and pinned ARM64 fuse.ko and virtiofs.ko in MODULES. Append --x86-bridge only to this recipe to translate the bridge too (x86_64-unknown-linux-musl); kernel stays ARM64.",
            "metal":format!("{weston} --metal"),
            "preview":format!("{weston} --preview"),
            "preview_double":format!("{weston} --preview --preview-drawables 2"),
            "eligibility":"Use either --metal or --preview for Weston (native or translated) on macOS with unified-memory Metal. Preview also needs an AppKit desktop.",
            "readback":"--metal compares full and damage uploads of the same retained pixels offscreen. Staging bytes, submit, available GPU times and blocking validation readback exclude frame one.",
            "presentation":"--preview resizes a passive window. Compare --preview-drawables 3 (default) with 2 on the same display. host_to_present spans texture update submission, nextDrawable and acquisition to Metal presentedTime. Only confirmed times contribute. This is not the viewer's display link."
        },
        "gtk":{
            "test":format!("{boot} --gtk"),
            "viewer":format!("{boot} --gtk --viewer"),
            "viewer_pointer":format!("{boot} --gtk --viewer --viewer-pointer"),
            "two_windows":format!("{boot} --gtk --viewer --two-windows"),
            "two_windows_pointer":format!("{boot} --gtk --viewer --two-windows --viewer-pointer"),
            "two_windows_text":format!("{boot} --gtk --viewer --two-windows --viewer-pointer --viewer-text"),
            "two_windows_png":format!("{boot} --gtk --viewer --two-windows --viewer-pointer --viewer-png"),
            "recover":format!("{boot} --gtk --viewer --two-windows --viewer-pointer --viewer-recover"),
            "manual_start":format!("{boot} --gtk --viewer --two-windows --viewer-pointer --viewer-manual"),
            "playback_prepare":"python3 -B tests/surface/vm/sound.py",
            "playback":format!("{bridge} --kernel target/sound-debs/Image --gtk --viewer --two-windows --viewer-pointer --viewer-audio"),
            "playback_check":"Also needs the pinned Debian kernel and ALSA packages in target/sound-debs (see sound.py). Two silent stereo writes and drains, no capture. Does not verify audible playback or latency.",
            "image_check":"Two independent 257x113 RGBA images, GTK to a private named pasteboard and back. Compare every channel including alpha. No general pasteboard or physical shortcuts.",
            "menu":format!("{boot} --gtk --viewer --viewer-pointer --viewer-menu"),
            "subsurface":format!("{boot} --gtk --viewer --viewer-pointer --viewer-tree"),
            "menu_check":"Right-click a GTK3 window, select a context menu item and wait for the parent to repaint. Uses the viewer event path, not system mouse input.",
            "text_check":"The two-window fixture verifies both UTF-8 directions with a private named pasteboard. It does not use the system clipboard or physical shortcuts.",
            "pointer_check":"--viewer-pointer requires negotiated guest feedback on the fourth port. With --two-windows the viewer also checks two 17x13 custom cursors, their logical hotspots and focused targets. Omit --viewer-pointer to test a three-port guest. Not physical input.",
            "window_check":"Also requires clang and ld.lld. A single GTK3 process checks two focused key pairs, independent color changes and closing the second window before the first.",
            "viewer_check":"macOS 14+ with AppKit and Metal. Checks GTK theme switching, a resize and xdg_toplevel.close. Completed commands and zero or absent presentation times are not display receipts.",
            "requires":"Pinned Debian arm64 GTK3 packages in target/gtk-debs and target/terminal-debs, xkbcli and glib-compile-schemas. See tests/surface/vm/gtk.py.",
            "scope":"Real gtk3-widget-factory, synthetic Ctrl+D twice then Ctrl+Q. Check acknowledgements and light / dark / restored pixels in the host raster, not on screen."
        },
        "qt":{
            "native":format!("{boot} --qt 1 --viewer --viewer-pointer"),
            "fractional":format!("{boot} --qt 1.5 --viewer --viewer-pointer"),
            "hidpi":format!("{boot} --qt 2 --viewer --viewer-pointer"),
            "requires":"macOS with AppKit and Metal, xkbcli and pinned Debian arm64 packages in target/qt-debs, target/terminal-debs and target/gtk-debs. See tests/surface/vm/qt.py.",
            "scope":"Diskless Qt Quick software on Wayland. Check all pixels at 480x300, 720x450 or 960x600, a logical click, key press and release, and nonzero Metal presentations. No physical input or accelerated Qt rendering."
        },
        "firefox":{
            "native":format!("{boot} --firefox --viewer --viewer-pointer"),
            "panel":format!("{boot} --firefox --viewer --viewer-pointer --viewer-manual --viewer-on-demand"),
            "panel_scope":"Test-only VM declines the first launch and accepts the next. This test uses the default embedded US keyboard and a one-time main display mode (backing pixels, integer scale, nominal refresh). Moving between monitors does not renegotiate the guest output.",
            "drawables":format!("{boot} --firefox --viewer --viewer-pointer --abba"),
            "scheduler":format!("{boot} --firefox --viewer --viewer-pointer --abba --viewer-on-demand --preview-drawables 2"),
            "resources":format!("{boot} --firefox --viewer --viewer-pointer --abba --viewer-on-demand --preview-drawables 2 --viewer-resources"),
            "regions":format!("{boot} --firefox --viewer --viewer-pointer --abba --firefox-regions"),
            "regions_scope":"Hold the worker and two drawables fixed; guest confirms rect-diff / regions / regions / rect-diff. Compare wire bytes, both CPU domains and tail latency separately.",
            "resource_scope":"Per-boot viewer CPU, memory, kernel wakeup categories and two CWT1 receive lanes for 64 keys, then 2 s without input after settling. Guest wait4 is a separate lifetime measurement. No system power estimate.",
            "scheduler_scope":"Compare display link / worker / worker / display link with VSync and a fixed layer limit. Change --preview-drawables to 3 for the other limit.",
            "timing":"Four boots with 3/2/2/3 drawables. After four warmups per boot, sample 32 local and 32 large repaints from synthetic key to host raster inspection and Metal presentedTime, not physical input or scanout.",
            "requires":"macOS with AppKit and Metal, xkbcli, glib-compile-schemas and cached Debian arm64 packages in target/{firefox,gtk,qt,terminal}-debs. See tests/surface/vm/firefox.py.",
            "scope":"Diskless Firefox ESR with software WebRender. After two animation frames the offline page tests hover, click, key and scroll with nonzero Metal presentations. Hover requires trusted pointer entry or movement. No network, user profile, system clipboard, physical input or fixed startup delay."
        },
        "viewer_kit":viewer_kit(),
        "terminal":terminal_tests(&boot),
        "hvf_surface":{
            "build":format!("{hvf} --pipeline"),
            "live":format!("{hvf} --live"),
            "pipeline":format!("{hvf} --pipeline --live"),
            "requires":"Apple silicon, xcrun clang, ld.lld and codesign. Without --live only build, sign and unit-test. Live needs Hypervisor.framework and unified-memory Metal, not a Linux kernel.",
            "copy":"Trusted EL1, full 256x256 and local 64x16. Compare shared buffer vs CPU staging; both blit to private textures. copy_calls counts explicit pixel copies only.",
            "overlap":"--pipeline --live also tests depths 1/2/2/1. Begin to Metal callback includes test readback, not presentation. Throughput includes drain; credit waits are not OS wakeups."
        },
        "guest_bridge":guest_bridge(),
        "cursor_test":format!("{boot} --pointer"),
        "cursor_trial":"64 bursts, alternating single/paired relative motion in ABBA order while graphics credit is held. Host-to-ACK times, not physical HID latency.",
        "artifacts":"Local target/bridge-qa-*/result.json and stdout.log, target/surface-vm-qa/run-* VM logs; target/hvf-surface/*/result.json and live JSONL. No results read by this plan.",
        "measurement_limits":"No physical input, one-way latency, scanout, display drops, total copies, whole-system wakeups or power. Only --preview and --viewer collect Metal presentation receipts."
    })
}
