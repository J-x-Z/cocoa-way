---
name: cocoa-way-onboarding
description: Guide virtual machine, Apple Container, application and SSH/local Waypipe setup. Use for first-run setup and configuration questions.
---

# Cocoa-Way Onboarding

Keep setup local, reviewable, and reversible.

If `cocoa_way_app_preview.library.readiness` is `runtime_not_bundled`,
the public VM preview is working as packaged. Use **Virtual Machines** for
guest systems or the **Developer Preview Guide** for a separate paired
source build. Do not ask for an EXE, a Steam login or a Windows ISO to
repair a missing Proton runtime.

If `cocoa_way_app_preview.library.paired_directory` is set, keep that
directory beside Cocoa-Way.app in the same installation folder. The
Developer Preview checks that one location when no folder was selected.
Use local writable APFS storage: a private folder in the owner's home
directory or on an external drive. The runtime keeps 32 GiB free on either.
Installation, VM disks and temporary application files need additional space. A
matching entry is not a validation of the game or permission to launch it.

For a matching offline application runtime on local APFS storage, the
owner may select the runtime root in **Windows Apps** or run
`cocoa-wayctl app-library use DIRECTORY`. This is not a game directory.
To show this page, use `cocoa_way_open_panel` with `page: "windows-apps"`
or `cocoa-wayctl open-panel windows-apps`. This does not install Windows,
choose files or run a program. No previously registered VM is needed.
No files are copied; keep that folder available during use. To use the runtime
beside the app again choose Reset or `cocoa-wayctl app-library reset`.
Reload and check `cocoa_way_app_preview` again. MCP cannot change this.
A matching entry only identifies a candidate. When `library.storage` is
`not_checked`, have the owner run `cocoa-wayctl app-preview` locally. Follow
`library.readiness` and `next`; even `ready_for_validation` is not a verified boot.

For Heaven 4.0 Basic, use `cocoa_way_app_preview` without arguments. Only
when `catalog.heaven-4.0.pinned_entry` is true, offer the owner the local
**Windows Apps** catalog button or `cocoa-wayctl app-run --catalog heaven-4.0 INSTALL_DIRECTORY`.
This separate experimental WoW64 path accepts only the matching original
Windows folder containing `bin` and `data`. It does not check the game until
local launch, download anything, score it or support arbitrary 32-bit EXEs.
Never ask for game files, a local path or credentials through MCP.

For a trusted standalone Windows x64 executable, call `cocoa_way_app_preview`
with no arguments. Only offer installed DX11 or DX12 entries. The owner
selects the EXE in **Windows Apps**, reviews the available API and session
choices, then adds up to 2,047 data files and one literal ASCII argument
per line. The local-only `cocoa-wayctl --json app-inspect --directx FILE.exe`
reports `dx11`, `dx12`, `both` or `unknown` from direct and delay imports.
This is a hint, not a compatibility check. For both or unknown, use the API
the application actually needs. No file inspection through MCP.
The local result also includes positive `import_hints` for `dcomp`, `sdl2`
and `sdl3`. These do not cover libraries loaded dynamically. If a DX12 app
needs DirectComposition, check `session.dx12.direct_composition_single_opaque_root`.
Only the matching long session supports a single opaque root. A short
preview is not a substitute. Never switch session settings automatically.
For repeated x64 runs the owner may opt to keep one selection and its
arguments in memory until quit. **Review last selection** still needs
approval. If the files changed, select them anew. **Forget** clears the
draft. Never ask for its contents or try to reuse it through MCP.
For a live x64 session, check the machine inventory's matching
`local_dx11_session` or `local_dx12_session`. An active controller is not
necessarily rendering. `phase: checking_base` with `base_percent` means
the controller is validating a disk copy, not waiting for game input.
`phase: running` requires a window and a completed graphics fence, not
proof of physical presentation. Older kits may omit the phase.
The local CLI launch form is
`cocoa-wayctl app-run [--session] dx11|dx12 EXE` with `--asset RELATIVE_FILE`
or `--asset-dir SUBFOLDER` under the EXE's directory, then `--` before
arguments. Only explicitly selected subfolders include visible files
recursively. The same limits apply in the CLI. Never select a whole installation.
No files, paths or arguments go to MCP. No Mac folder is mounted.
The guest executable is named `game.exe`. For x64 Godot games with a separate
pack, select that trusted sibling file in Add Data and choose Use Godot pack
when offered. This adds two literal arguments before any user separator;
do not add them twice. CLI example after the EXE:
`--asset Game.pck -- --main-pack Game.pck`. A matching header is only a hint,
not a compatibility check. For a 4.3+ pack whose Windows export supports DX12,
choose x64 DX12 and Use Godot pack + DX12. This adds `--rendering-driver d3d12`
before the user separator. Do not duplicate it or override a required driver.
Embedded packs do not need a pack option.
Both modes run FEX and Proton in a temporary offline Linux VM, not Windows.
Up to 8 GiB total; up to 64 large data files may use read-only snapshots.
The rest, including the EXE and SDL, must fit in 512 MiB. Sessions are
temporary by default. Check the matching `session.local_saves` flag
(`x64_dx11`, `x64_dx12`, or `x86_dx11`). Only if supported, the owner
can choose **Long session with local saves** or put `--local-saves` after
`--session` for this run. Use the same runtime library, EXE path and selected
files. Quit normally from inside the game. Supported files are kept in
**Local Saves** (512 entries, 8 MiB including metadata), not a persistent
Windows install, game account, or Wine prefix. A remembered selection never
enables saving. MCP cannot read the files or grant approval. If required, the owner
can select the adjacent official x64 SDL2.dll or SDL3.dll individually
(e.g. `--asset SDL3.dll`). Match version, size and SHA-256 in
`official_x64_sdl`; no other DLLs or nested libraries. Never replace
the application's files or download dependencies automatically.
Preview is silent and limited to 78 seconds. Offer a long session only
if its own pinned entry is present: audio output only; quit the app, click
Stop, or use Ctrl-C. In **Windows Apps**, Stop can also cancel file preparation
for either mode. Wait for cleanup before retrying. In a long session, press F8
when prompted in the game window title, then check the title for confirmation,
failure or timeout. Esc or changing focus releases the pointer.
Check GPU and timed frame counts separately.
For a session with `controller.pinned_entry`, the user may select Gamepad >
Connect Gamepad in the focused game window. One extended controller, off by
default. Losing focus disconnects it. MCP never enables or checks hardware.
With `session.view.pinned_entry`, use View > Enter Full Screen in the game
window. To keep its resolution on the next window resize, choose View >
Keep Game Resolution When Resizing. The setting is per window. MCP cannot
change it, and the guest cannot move the Mac to another Space.
When present in app-run results, `rx_to_presented` describes the host viewer
only (nanoseconds). Check sample count and truncation. It cannot measure
end-to-end input latency, and missing timing is not zero.
Optional `observed_cadence` covers first presentations of distinct frames in
one window, including startup. Divide millifps by 1,000. The 1% low needs
at least 100 intervals. This is not a guest render rate or a benchmark score.

For games call `cocoa_way_game_preview` with no arguments. Show only the
available local commands. This is discovery, not a boot or a rendering test.
The optional `librequake.x64` entry runs a Windows x64 Direct3D 11 build
with Proton and FEX in a temporary Linux guest, not Windows. Its play and
QA commands require separate local kits. Check `librequake.x64.kit`:
Discovery checks `FTEPayload3`, `FTEPayload2`, `FTEVenus`, then `FTEJournal`.
These require a matching pair. With `kit_local_inputs`, keep both profiles
and their inputs together on the installation volume. Do not copy the
launchers alone. `virtio_decoder` describes a matched entry, not a verified
boot or a performance claim.
`ReadyJournal` supports a single profile. If a pair is incomplete or mixed, repair the kit
rather than switching profiles. In play, click inside the game,
move the mouse, then press F8 when the game requests capture. Esc releases
the mouse. WASD moves, left click fires, right click jumps. Press and
release F10 to quit. Hold Fn with F8 or F10 on a media keyboard.
QA verifies a virtual seat, movement and turning; it cannot confirm human
input. A successful run can still report Wine diagnostics or missing
display timestamps. If all timestamps are missing, acknowledged
inputs still cannot verify a displayed frame after a turn. Do not
substitute the native build for a missing kit.
For x64 CLI receipts, RX means the host received a frame. The P50/P95/P99
values end at Core Animation presentation, not physical display or input.
Report optional `summary.cadence.observed` for the entire joined series,
separately from `scripted_play` (movement to unlock). Convert millifps to
FPS by dividing by 1000. 1% low uses the mean time of the slowest 1% of
intervals, rounded up in count, with at least 100 intervals. If unavailable,
do not estimate FPS from uploads or submissions.
Offer `librequake.audio_qa.command` only when present. It needs its own
scripted kit and the original read-only base. The CLI starts a temporary
guest to measure muted audio transport across focus changes. It neither
plays nor records sound; the timing is not speaker or input latency.
The independent `librequake.x64.audio_qa.command` checks streamed game PCM
under Proton, not native focus changes. Offer it only when present, never
as a Play fallback. `audio_qa.packet_to_discard_p*_ns` starts after a full
host packet arrives; it excludes game, transport and speaker latency.
Neither diagnostic can be started by MCP.

For an installed Windows ARM64 VM with the matching tools disc, check
`guest_diagnostics.tools_iso`. In Windows, open `Graphics.cmd` if present
for a guest-only D3D report (no serial driver or return to the Mac).
Use `Diagnostics.cmd` for the Mac panel with the signed VirtIO serial driver.
Neither device creation nor a successful script exit proves acceleration.
The separate `windows_sopwith` developer entry uses a prepared temporary
Windows clone. The window route needs manual start and shutdown even in QA.
The optional `owner_qa` route is for a developer at a foreground terminal:
inspect a fresh guest-only frame before every fixed QA step. No arbitrary
command, installer selection, host input or MCP launch is supported.
Do not infer general DirectX or Steam support from this preview.

Check the nested `direct.pinned_entry` separately. Direct presentation uses
an app-specific Windows graphics path. Both modes require local approval
in the guest console. In play, click the picture to start or regain focus;
the green button toggles full screen. Black bars do not start the game.
QA scripts input after approval. Shut down the temporary guest in its console.
MCP cannot start or approve a run. Do not count scripted input as manual play.

The optional `sopwith_proton.qa` command tests the Windows x64 executable
on Linux with FEX, Proton 11 and VKD3D-Proton. This is not interactive play.
Report its 301 game frames separately from window timing coverage and check
diagnostics even when the game passes. No Steam account is required.
Read `sopwith_proton.experiment` first. R26 checks the static D3D12-to-Vulkan
topology used by this workload, not general DX12 support. R24 remains a
baseline only when the R26 kit is absent. If an installed kit fails validation,
repair it rather than switching runners. MCP only reports availability.

1. Call `cocoa_way_onboarding` with the user's goal. For a VM use `virtual-machine`, then `cocoa_way_machine_plan` for media and provider limits instead of the container flow below. Check `cocoa_way_machines` for cached availability; null means unprobed. With control enabled, `cocoa_way_open_panel` accepts `{"page":"machines"}`; only the user controls power and disks.
   Allow the full disk size plus 1 GiB free at creation. After a failed start, check `machines[].saved_installer_failed`. Retry on the registered VM. `installer_replacement_offered` means the original media is unavailable, not that the OS is broken. For installed systems choose **Start from Disk**. For setup or repair, back up guest data, check `installer_once_available` and choose **Boot from Another Installer…** locally for one boot.
   For registered Linux VMs check `limits.linux_offline` and `machines[].network_mode`. The owner can select offline (no NIC) at creation or while stopped. The choice belongs to the local list, not the image; check again after registering a VM anew. Shared NAT does not guarantee a route outside a VPN. MCP cannot change the setting. Temporary game sessions stay offline.
2. For Apple Container, confirm that Apple's separate `container` runtime is installed. If it is missing, direct the user to `https://github.com/apple/container/releases/latest`; if it is stopped, direct the user to Container > Apple Container > Start System.
3. Call `cocoa_way_image_sources`, then `cocoa_way_application_template` with the chosen image and command.
4. Explain that a base OCI image is not automatically GUI-ready. It needs Waypipe and the requested GUI command; clipboard and audio need the Cocoa-Way image helpers.
5. Ask the user to review the generated fields in Applications > New Application, run Check, and launch explicitly.
6. Use `desktop` for nested compositors such as niri or Hyprland. Use `rootless` for ordinary xdg-shell apps such as Foot or Firefox.
7. For SSH or an existing local Waypipe socket, call `cocoa_way_connection_template`. Save the reviewed fields through Connections > Connect to Machine or run the generated `run_waypipe.sh` command.
8. Create or select a managed Display before connecting when the default display is occupied.
9. If setup fails, switch to the `cocoa-way-diagnose` workflow and collect evidence before changing configuration.

Use `cocoa_way_app_plan` and `cocoa_way_guest_desktops` to identify candidates, not to promise execution. If asked about experimental performance, `cocoa_way_acceleration_plan` describes comparisons, not measured support on this Mac. Do not ask a beginner to install an SDK.

For source-only Linux viewer tests, request `cocoa_way_transport_plan` for the VM. GTK, Qt and Firefox are test recipes, not an installed product route. Firefox uses a temporary offline page to check hover, click, key and scroll, not browsing or network access. Text and optional PNG require separate opt-ins on both ends; do not enable them automatically or read the user's clipboard. Use the private fixtures when checking interoperability.

Only if the user wants a guest app list alongside the viewer, build the developer kit with `--guest-tools` and pass `--guest-tools --surface-viewer` on the host. The guest user separately runs `cocoa-way-guest --publish-apps`. This lists names once per boot; it does not grant launch access or need repeating after `viewer-rearm`.

For Linux windows, check `limits.surface_viewer` and `limits.bridge_media` first. If present, use the bundled viewer directly. Building a standalone kit requires a checkout on external storage with 302 GiB free, cached Cargo sources and nightly Rust with `aarch64-unknown-linux-musl`. For that build use `python3 -B scripts/build-surface-kit.py --panel` and launch `cocoa-way` from the printed kit directory. Choose **Virtual Machines > Start + App Windows** on a stopped, installed ARM64 Linux VM. Building needs xkbcli and xkeyboard-config on the Mac. If `limits.bridge_media` is true, open the read-only `COCOA_WAY` disk in Linux and copy `cocoa-way-bridge` to your own directory. Otherwise transfer the matching kit executable yourself. No host folder or automatic installation. As a regular Linux user with access to the control, input, graphics and cursor ports, run `chmod +x ./cocoa-way-bridge` then `./cocoa-way-bridge app /usr/bin/foot`, replacing the path with a Wayland app installed there. For a local permissions or executable check, `./cocoa-way-bridge check /usr/bin/foot` never opens ports, requests a window, or verifies host readiness. The preset embeds a US layout. It uses the Mac's main display scale at connection time. Reconnect after changing the main display; for a 1.5x test use the transport plan's `qt.fractional` probe. For other layouts use the advanced command in `viewer_kit.panel_custom_keyboard`. Only approve your own request with **Allow Once**; **Skip Request** leaves Linux running. Use **Receive Next App** after release. This boot does not enable audio, clipboard or catalog access. MCP can describe the phase but cannot approve or start an app.

When both `limits.viewer_choices` and the bridge's `panel_choices` are true, the Linux user can instead run `./cocoa-way-bridge offer /absolute/first /absolute/second` (1–8 installed programs, no arguments). Names must be distinct ignoring case, 1–48 ASCII bytes, alphanumeric first and otherwise letters, numbers or `._+-`. In **Virtual Machines**, pick one program under **Choose and Allow Once…** or skip the request. Linux supplies the labels; only approve a list you offered. This is not the read-only Guest Tools catalog. MCP cannot choose a program or approve input.

To save only the guest-selected list, if `sh ./install.sh --help` on the COCOA_WAY disk lists `--menu`, the Linux user can run `sh ./install.sh --menu /absolute/first /absolute/second` instead of the plain install. Use installed ELF apps and the default XDG data home. Only if the installer help also lists `/usr/bin`, a name in that directory can replace the corresponding absolute path. For example, for an installed `/usr/bin/foot`, use `sh ./install.sh --menu foot`. No `PATH` lookup. From the Linux applications menu open **Cocoa-Way App Windows**, then allow one selection on the Mac for this request. No clipboard or automatic launch. The menu entry never grants access. Remove only `~/.local/share/applications/org.cocoaway.AppWindows.desktop` in Linux to forget the list.

If `./cocoa-way-bridge --capabilities` reports `panel_decorations`, ordinary `app` and `offer` windows support a native title bar through xdg-decoration v1. A client that does not negotiate it can still draw its own controls. Cocoa-Way does not crop them. This does not apply to `--window-state`, `--paired-motion` or games.

For optional manual clipboard transfers, check `limits.viewer_clipboard` on the Mac and `panel_clipboard` in the Linux bridge capabilities. On a trusted, stopped Linux VM use **More > App Windows Startup Options… > Manual Clipboard** (older kits: **More > Start + Manual Clipboard…**) and confirm for this boot only. Add `--clipboard` after `app` or `offer` in the Linux command. With the app window focused, Cmd+Shift+V sends Mac text to Linux, Cmd+Shift+C replaces the Mac clipboard from Linux. Hold Option as well for PNG. Paste separately in the destination app. No background sync; MCP cannot transfer or read clipboard data.

For direct worker use, put `--manual-start` last on the kit host and use `run-virtio --manual-start` in Linux. Read `viewer_offer` from the running worker's status, then send `viewer-start TICKET` or `viewer-skip TICKET` to that worker. Never supply an app name or command from the Mac. A skip returns exit 2 in Linux. Wait for port release before `viewer-rearm`; never reuse a ticket.

If `limits.viewer_playback` is true, choose **More > App Windows Startup Options… > Audio Output** before booting a stopped ARM64 Linux VM. Output is off by default. It covers the entire VM until shutdown, independent of window approval and clipboard settings. No microphone. The host worker takes `--audio-output` after `--on-demand` and before `--bridge-media` and `--manual-start`. No guest flag. Check `/proc/asound/cards` and `/proc/asound/pcm` inside Linux. An exposed device does not guarantee driver support (`CONFIG_SND_VIRTIO`) or working audio. MCP cannot enable this option.

To compare viewer scheduling on an unlocked Mac, use `comparison.firefox.scheduler` with a pinned kernel. The four isolated boots alternate display link and worker in ABBA order with VSync enabled. Report per-workload P50/P95/P99 and zero timestamps; this is not hardware input latency. To try the worker in a private Linux kit, insert `--on-demand` after any clipboard options and before audio. Omit it to restore the display link.

For process cost, use `comparison.firefox.resources`; to vary only the damage strategy with a fixed worker and two drawables, use `comparison.firefox.regions`. Compare CPU time per 64 keys, not just CPU percentage. The quiet interval has no scripted input; check its image count before calling it idle. Keep Linux lifetime accounting separate from Mac interval counters. Neither measures watts.

To launch another application in the same developer VM, wait for "Viewer ports released", send `viewer-rearm` once to worker stdin, then wait for "Viewer ready" before starting the next Linux bridge. A guest exit alone does not grant access.
Before rearming a panel VM, use Reload and `cocoa_way_machines` for optional per-round `viewer_metrics`. Only the aggregate byte and input timing counters are shared. See the VM transport plan for definitions.
For browsers and terminals use plain `app`: repeated identical window images already slow down after the first repeat. Reserve `app --paced` for animation that should follow the panel rate even when pixels change.
For a Linux app that requests pointer lock, try `app --paired-motion /absolute/program` only with a matching kit. F8 in the focused window grants capture, Esc releases it. macOS unaccelerated movement is best effort, not raw HID. Omit the flag on older viewers.
Use `app --window-state /absolute/program` on a matching kit for Linux apps that need to know when the Mac window is zoomed, fullscreen or restored. Use the Mac controls, not a guest hotkey, to change Spaces. Both flags can precede the program.

## Safety

- Never choose an untrusted registry or tag on the user's behalf.
- Never store passwords, registry credentials, or private keys in Cocoa-Way configuration.
- MCP setup tools are read-only. Do not bypass explicit Check, Launch, Stop, or deletion controls.
- Do not force software rendering to hide a guest-image or transport problem.
