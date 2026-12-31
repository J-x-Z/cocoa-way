# Cocoa-Way 3.0 development map

**2026-12-31 · [3.0 Developer Preview](native/preview/RELEASE.md) · development continues on `main`.**
For everyday use, stay on [2.1.6](https://github.com/J-x-Z/cocoa-way/releases/tag/v2.1.6).
This page includes research builds. See the preview notes for what ships.
The default renderer is still Metal. Nothing here enables a new graphics
driver in existing containers or replaces the Waypipe SSH path.

## What exists

| Area | Highest verified step | Work still open |
| --- | --- | --- |
| [Machine manager](src/machines/) and [VM panel](src/container_mode/machine_page.rs) | Installed and booted Arch Linux ARM on a disposable offline disk on M4. Paused, resumed and shut down from the native panel. Edit CPU and memory on a stopped, locally created Linux or Windows VM. Shared NAT is a separate choice. | Clean-machine coverage, installation and recovery on other guests. Windows profiles in the panel are separate from the ARM lab. |
| [CLI](src/bin/cocoa-wayctl.rs) and [MCP](src/bin/cocoa-way-mcp.rs) | Machine inventory, panel entry, runtime discovery and offline setup guides. | A plan does not install software, approve guest input or run a game. |
| [Linux bridge](graphics/wayland-lite/) and [Mac viewer](graphics/surface-metal/) | Both Weston Terminal and foot 1.21 ran as separate Mac windows on M4. Verified native decoration negotiation with foot, typing, resizing, scrollback and exit without stopping Linux. [Guest Tools](guest-tools/) also has a separate read-only catalog. | More clients, popup, HiDPI and reconnect coverage. Manual clipboard requires separate consent. Playback requires guest VirtIO sound support. Keep Smithay and Waypipe as baselines. |
| [Linux graphics](native/graphics/venus/) and [Proton](native/guest/proton/) | ARM64, FEX, virtio-gpu/Venus and Metal. D3D11 via DXVK including an interactive Heaven 4.0 Basic session; x64 D3D12 via VKD3D-Proton including the indexed scene below. | Broader game coverage, physical controllers, input-to-display timing and power. No Steam, anti-cheat or general compatibility claim. |
| [Windows ARM lab](tests/hvf/windows/) | WinPE and a persistent Windows 11 ARM64 test system booted with [BridgeVM](https://github.com/Ketchio-dev/bridgevm/tree/e505c35acb14c782d678617199ea2156289d93dd) and [local HVF patches](native/hvf/patches/). WARP is a software control, not the only path tested. | Driver recovery, reliable default adapter selection, networking, audio and guest integration. Not the panel's QEMU path. |
| [Neptune / DXMT](experiments/windows-graphics/neptune/coast/) | Beyond local replay: the lab ran ARM64 and x64 D3D11 on VirtIO 1af4:1050 and tracked a visible x64 guest swapchain to Mac Metal presentation. | Diagnose time in Present and DWM. The custom driver setup and temporary primary-display switch are not shipped features. |
| [DMA-BUF and shared resources](experiments/dmabuf/README.md) | Real PRIME slot, host Vulkan buffer and Metal texture verified across a VM. Direct DMA-BUF image import blocked on the tested stock driver. | A compatible ICD, producer fences, multiple in-flight resources, reset tests and actual window pacing. |
| [AetherLang](native/aether-pins.json) | [Venus batch decoder](native/graphics/venus/dispatch.aeth), [guest topology](native/graphics/core/topology.aeth) and [indexed draw planner](native/graphics/core/mdi_plan.aeth) exercised in the preview. The normal application does not require the SDK. | Compare backends at equal queue limits on representative applications. Keep native fallbacks when there is no measured win. |

## Build the public VM preview

The [download](https://github.com/J-x-Z/cocoa-way/releases/tag/v3.0.0-preview.1)
needs no compiler. It is the **machines** edition, not the game runtime below.
A normal `cargo build` still produces the 2.x baseline. To rebuild this edition,
use an external APFS checkout, Apple silicon, macOS 26+, Xcode, Python 3.11+,
Go 1.24+, rustup with stable Rust, and the [native dependencies](README.md#build-from-source).
The build scripts check for 302 GiB free to stage the kit and 320 GiB for
packaging. Those are developer workspace limits, not installation requirements.
The viewer and guest builds are offline; populate both Cargo caches first.

```sh
rustup toolchain install nightly --profile minimal --target aarch64-unknown-linux-musl
cargo fetch --locked --manifest-path graphics/surface-metal/Cargo.toml
cargo +nightly fetch --locked --manifest-path graphics/wayland-lite/Cargo.toml
mkdir -p "$PWD/target"
build=$(mktemp -d "$PWD/target/preview.XXXXXXXX")
python3 -IBS scripts/build-surface-kit.py --output "$build/kit"
pin=$(shasum -a 256 "$build/kit/kit.json" | cut -d ' ' -f1)
python3 -IBS scripts/build-vm-preview.py --surface-kit "$build/kit" \
  --surface-kit-sha256 "$pin" \
  --output "$build/Cocoa-Way-3.0-Developer-Preview-arm64.zip"
```

Compute the pin only for a kit you just built. If using someone else's kit,
verify its digest with the builder first. For redistribution, supply the
matching license bundle via `--notices PATH_TO_ZIP` and provide corresponding
source. Local builds use ad hoc signing and won't have the release's signatures.

## Local paired game builds

The [offline guide](native/preview/DeveloperPreview.html) covers first launch,
VM setup, Windows app import, independent Linux windows, sound, input and recovery.
The full paired preview needs Apple Silicon, macOS 27 or later and writable,
executable local APFS storage. Choose your own folder in your home directory
(for example `~/Applications`) or on an external drive. The paired installer and
game runtime keep 32 GiB free on either volume.
Leave additional space for game files and VM disks. This does
not change the stable app's requirements or the external build volume policy.

Append `--installer` to the `prepare.py --preview-app` command below to create
`Cocoa-Way-3.0-Developer-Preview-arm64.zip` beside the application and its library.
The local, ad hoc signed installer restores independent APFS disk clones in a new
folder. It cannot replace another installation. Extract the ZIP, open
**Install Cocoa-Way**, select the parent folder and use the menu bar after launch.
No source checkout, developer tools or container service is needed on the target.
The separate Windows VM path still needs Homebrew QEMU with EDK2. A local
build is not a redistribution license for its inputs. No game content or
Windows installation media are included.

## How to try the source

On macOS with the [development prerequisites](README.md#build-from-source),
run these from this branch. They need no system image, driver update or running VM.

```sh
cargo test --workspace --locked
cargo run --locked --bin cocoa-wayctl -- --json machine-plan
cargo run --locked --bin cocoa-wayctl -- --json transport-plan vm
cargo run --locked --bin cocoa-wayctl -- --json acceleration-plan game-pacing
python3 -B -m unittest discover -s experiments/gpu-vz-probe/G2 -p '*Tests.py'
```

MCP equivalents include `cocoa_way_machine_plan`, `cocoa_way_transport_plan`
and `cocoa_way_acceleration_plan`. Use `cocoa_way_machines` for the last
host inventory, not as a substitute for checking a guest.

For optional builds, see [the VM helper](scripts/build-vm-helper.sh),
[the app window kit](scripts/build-surface-kit.py) and
[the Linux GPU lab](experiments/gpu-vz-probe/README.md).
The lab requires separate local inputs, patched dependencies and build receipts.
The Windows deployment scripts partition a **disposable virtual disk**.
Do not run them on physical machines or existing disks. The source tree
does not ship VM images, firmware, SDKs, signing material, game data or user logs.

### Build or use a paired preview

The [preparation entry point](native/guest/proton/prepare.py) builds a local
pair, not a public installer. Run `python3 -IBS native/guest/proton/prepare.py --help`
for its input contract. Keep build outputs on external APFS with 300 GiB free
**after** staging. With `--preview-app`, keep **Cocoa-Way.app** and **Cocoa-Way
Runtime** side by side. The app pins its compatible runtime at build time;
selecting another directory is not permission to run an arbitrary helper.

* The offline game runtime uses a [provisioned Arch kit](native/guest/arch/provision.py),
  a [renderer and matching provider](native/guest/proton/renderer/build.py) and
  [verified component files](native/guest/proton/components.json). The
  [D3D12 rebuild](native/guest/proton/vkd3d/build.py) consumes the pinned
  [upstream archives](native/guest/proton/vkd3d/source-lock.json). Keep its
  notices beside the two DLLs when using `--topology`.
  The [32-bit Wayland import](native/guest/proton/wine32.py) also rebuilds
  from matching Valve Wine sources; matching bytes alone do not verify a game.
  For the ARM64 driver, [stage the pinned Wayland inputs](native/guest/proton/wayland/inputs.py)
  and pass the resulting `sysroot` and `aarch64-unix` directories to
  [the builder](native/guest/proton/wayland/build.py) as `--sysroot` and `--wine-unix`.
  The [Wayland data builder](native/guest/proton/wayland-data/build.py)
  accepts either `--sources DIR` with `wine/` and `umu/`, or separate
  `--wine-source DIR --umu-source DIR`. Supply the matching native and
  PE drivers with `--unix` and `--pe`; for a source-built driver pass
  `--driver-receipt-sha256` with the reviewed digest of its `receipt.json`.
* To reuse an offline set of the same outputs after moving checkouts, place
  each build under one absolute external directory `$KIT`, using the names
  `arch`, `renderer`, `umu`, `wayland`, `wayland-data`, `vkd3d`. Do not
  include source trees or a running VM. To build directly into this layout,
  create a new private `$KIT` under this checkout's `target/tmp` (e.g.
  `KIT="$(mktemp -d "$PWD/target/tmp/kit.XXXXXXXX")"` after creating `target/tmp`).
  Pre-create only the `umu` and `wayland-data` output directories with mode
  0700. Use `--keep --output "$KIT/renderer"` with the renderer builder and
  `--output "$KIT/vkd3d"` with the D3D12 builder. Both require new destinations.
  For example, with the approved Arch receipt, a matching renderer and the
  two copies of the Wayland driver already packaged in the guest outputs:

  ```sh
  python3 -IBS native/guest/proton/prepare.py --build-root "$KIT" \
    --arch-sha256 "$ARCH_JSON_SHA256" --preview-app --offline --destination "$OUT"
  ```

  `$OUT` must be new, on the same volume. Use `--include-wow64` for the
  `wow64`, `wine32`, `dxvk` subdirectories, `--include-composition` for
  [composition](native/guest/proton/composition/build.py), and
  `--surface-kit-sha256 "$KIT_JSON_SHA256"` for `surface`. The directory
  layout does not enable features or replace the original verification steps.
  Match the build flags below to your outputs.
* For a source-built library use `--guest-builds UMU WAYLAND DATA VKD3D`
  with `--arch-kit DIR --arch-sha256 HASH --renderer-kit DIR`. Add
  `--wow64-builds WOW64 WINE32 DXVK` for both 32-bit routes. The directories
  are the [UMU](native/guest/proton/umu/build.py), Wayland driver and data,
  VKD3D, WoW64 archive, Wine32 and DXVK build outputs, **not** an installed
  Windows or Steam directory. The UMU builder accepts `--inputs DIR` for
  the names in [sources.json](native/guest/proton/umu/sources.json) or repeated
  `--input LOGICAL=PATH` for the original files in separate directories.
  Mapped inputs use the same required sizes and digests. `--offline` requires
  the locked Cargo sources and Rust targets to be present before assembly.
  To bring the three locked Rust workspaces to a machine without a warm
  Cargo cache, use Python 3.11+ on the build Mac with a complete sparse
  registry cache. `$SOURCES` must be a new directory on the external volume:

  ```sh
  python3 -IBS scripts/cargo_sources.py --offline --output "$SOURCES"
  ```

  Move this directory intact. Pass `--cargo-sources "$SOURCES"` and
  `--cargo-sources-sha256 "$SOURCES_SHA256"` (the reported
  `cargo_sources_sha256`) to either preparation or the Linux window kit
  builder. They verify the source tree and lockfiles, then use a temporary
  offline Cargo home. This does not bundle Rust toolchains or copy
  credentials. Local Smithay and Wayland patches come from the checkout.
  By default use the pinned Aether topology DLLs. Without the SDK, use
  `--topology-c` for both the VKD3D build and preparation, omitting
  `--aether-sdk`. The C pair has independent pins; the two builds are not
  interchangeable. `--shared-frames` enables the dedicated 9 MiB transfer
  slot. To try timeline notifications, pass `--fence-wake` to **both**
  the renderer builder and the preparation command.
* Build the Linux window kit with [build-surface-kit.py](scripts/build-surface-kit.py)
  and `--guest-tools`. Add `--output "$KIT/surface"` to publish a new
  directory in the offline build root after signing and verification.
  The builder does not replace an existing kit. Without this option it
  prints a generated path under `target/`. Keep the directory only when
  the build succeeds. To use a toolchain other than Rustup's nightly,
  pass `--guest-rustc /absolute/path/to/rustc` with Cargo next to it and
  the `aarch64-unknown-linux-musl` target installed. This only selects
  the guest compiler; the Mac viewer uses the host toolchain.
  To include Linux app windows, pass `--surface-kit` and
  `--surface-kit-sha256` for the generated kit and its reviewed `kit.json`.
  On an installed ARM64 Linux VM, choose **Start + App Windows**. Use the
  bridge from the read-only **COCOA_WAY** disk, not a host directory share.
  In Linux, mount the disk if needed. If it has `install.sh`, open a
  terminal on that disk as a regular user and run `sh ./install.sh`. On
  success, run `cd "$HOME/.local/bin"`. This step never replaces a different
  version or starts an app. On older disks, copy `cocoa-way-bridge` to your
  own executable directory, change into it and run `chmod u+x ./cocoa-way-bridge`.
  First try `./cocoa-way-bridge check /absolute/program`; add `--clipboard`
  after `check` for the fifth port if `--capabilities` lists
  `panel_clipboard_check: true`. If denied, request access only to the named
  ports in Linux. Do not run the bridge as root.
  Run `./cocoa-way-bridge app /absolute/program` as a regular user in Linux.
  To choose one of several programs on the Mac, use
  `./cocoa-way-bridge offer /absolute/first /absolute/second` instead.
  To keep an app list in the Linux menu, check `sh ./install.sh --help` for
  `--menu`. Choose one to eight installed ELF programs (default XDG data
  directory only). For example, if the help mentions `/usr/bin` and foot
  is installed there, run `sh ./install.sh --menu foot`. This does not
  search `PATH`. Full paths such as `sh ./install.sh --menu /usr/bin/foot`
  also work with older shortcut installers. Open **Cocoa-Way App Windows**
  in Linux, then choose an app on the Mac for this request. No clipboard or
  saved approval. To forget the list, remove only
  `~/.local/share/applications/org.cocoaway.AppWindows.desktop` in Linux.
  Approve only the request you made. **More > App Windows Startup Options**
  can enable output for this boot of the entire VM (no microphone; requires
  VirtIO sound in Linux). To transfer text or PNG, select **Manual Clipboard**
  and add `--clipboard` after `app` or `offer`. In the focused app,
  Cmd+Shift+V sends text to Linux,
  Cmd+Shift+C replaces the Mac clipboard from Linux. Add Option for PNG.
  Paste separately; nothing syncs in the background.
* Open **Windows Apps** from the menu bar or sidebar, or use
  `cocoa-wayctl open-panel windows-apps`. No Windows installation or
  existing VM is required. Select a Windows .exe and review its files before
  launching. A DX11/DX12 hint from the executable's imports is not a compatibility
  test. Pick a mode manually if detection is inconclusive. To change modes
  between runs, opt to keep one selection in memory until quit and use
  **Review last selection**. Files are checked again and approval is never
  stored. Use **Forget** to clear the draft. For a file-only check,
  use `cocoa-wayctl --json app-inspect --directx FILE.exe`.
  For a standalone 32-bit x86 EXE, check `session.x86_dx11.pinned_entry`
  in `app-preview`. Use **DX11** in a long session or run
  `cocoa-wayctl app-run --session dx11 FILE.exe`. This optional WoW64
  route accepts up to 512 MiB including the EXE and ordinary data.
  No DLLs, installers, DX12 or 32-bit short previews. The separate Heaven
  catalog is not a general application runtime.
  For x64, select only the files that belong to the app. Above 512 MiB,
  up to 64 large data files are projected as read-only snapshots. The EXE,
  approved DLLs and remaining files must still fit in 512 MiB; the combined
  limit is 8 GiB. The guest never gets the host installation directory.
  Since the EXE runs as `game.exe`, x64 Godot games with a separate resource
  pack can need **Add Data** → **Use Godot pack**. Select the trusted sibling
  `.pck` explicitly. The option appears for one recognizable pack and adds
  `--main-pack` and its name, not a second copy. The equivalent CLI suffix
  is `--asset Game.pck -- --main-pack Game.pck`. No pack is auto-selected.
  If the Windows export supports [Godot 4.3+ Direct3D 12](https://godotengine.org/releases/4.3/),
  choose x64 DX12 and the pack option marked **+ DX12** to also request
  `--rendering-driver d3d12` before any game arguments. The pack header
  cannot tell us which drivers a custom export includes.
  The guest is offline and temporary by default. Where the matching session
  supports it, choose **Long session with local saves** or specify
  `--session --local-saves` before the graphics API to restore supported
  files and keep them on clean exit. This does not persist the guest disk.
  Reuse the same library, EXE path and file contents for the same slot. Use the
  bundled `cocoa-wayctl --json app-preview` to check the local runtime and
  storage. `cocoa_way_app_preview` provides read-only guidance, not execution.
* For an **installed** Windows ARM64 VM, build the [diagnostics CD](scripts/build-windows-tools.py)
  with `--windows-tools` alongside `--preview-app` and the Linux surface kit,
  or build the ISO separately. In the machine's **More** menu, choose
  **Start + Diagnostics & Tools ISO…**. In a paired preview,
  **Start with Included Disc** verifies the matching ISO next to the app
  before boot. Otherwise select a trusted data ISO. In Windows, manually
  run `Graphics.cmd` for a local adapter and D3D11/D3D12 report without
  a serial driver. To send results to the Mac use `Diagnostics.cmd` instead;
  see [Guest Tools](guest-tools/) for the signed driver requirement. Neither
  command installs a driver or establishes hardware acceleration.
* To build a cooperative x64 Windows application, link
  `CocoaWay::NeptuneClient` directly into the EXE with `CW_NPT_CLOSE_PORT`
  and `CW_NPT_START_GATE`. Follow the [single-owner lifetime contract](native/guest/d3d12/neptune_client.h).
  The [scene builder](native/guest/d3d12/multithreading/build.py) accepts
  `--neptune` for a separate two-buffer SquidRoom port. This is a cross-build,
  not a driver installation or a grant to run it with an existing host.
  The previously paired CWSCENE executable retains its own identity.
* [Neptune host assembly](scripts/build-winarm-neptune.py) is a separate
  Windows graphics lab. `--build-host` rebuilds the server and sponsor from
  the pinned dependency outputs. `--assemble-host` checks the result against
  a source-built VMM. Pass `--bridge-archive SOURCE.tar` with
  `--start-gate --rebuilt-tpm LIBTPMS --neptune-close LIBVIRGL` to use
  the pinned BridgeVM source archive instead of a checkout. Generate it
  in BridgeVM with `git archive --format=tar --prefix=src/ -o SOURCE.tar e505c35acb14c782d678617199ea2156289d93dd`.
  These build steps neither boot a VM nor install a graphics driver.

## What was measured

### D3D12 on Linux, not a Windows driver test

The [Microsoft multithreading scene](native/guest/d3d12/multithreading/)
ran at 1920 × 1080 on an M4 with an approximately 75 Hz host presentation
cadence. Three alternating pairs matched after the GPU fence. Both subsequent
runs submitted 480 guest surfaces. The table counts **distinct source frames with
positive Core Animation presentation timestamps**, not guest FPS or physical scanout.

| Draw calls per frame | Observed frames | Average FPS / 1% low | Host receive to presentation P50 / P95 / P99 (ms) |
| --- | ---: | ---: | ---: |
| 2,050 direct | 414 | 74.79 / 62.48 | 31.29 / 36.64 / 37.45 |
| 252 batched | 420 | 74.62 / 53.55 | 31.43 / 36.97 / 37.42 |

Fewer calls did not improve observed cadence. Each sample was about 5.5 s;
the slowest five intervals dominate each 1% low. This is not a sustained
throughput comparison. The separate 1080p High, 2× AA, tessellation-off
Heaven DX11 session verified display, **not** a completed benchmark score.

Windows x64 Godot 4.5.1 Forward+ also rendered a moving 10,000-instance
scene with directional shadows at 1920 × 1080 inside the Linux guest.
Two guest readbacks showed changing pixels; 180 distinct host frames
had positive presentation timestamps. This uses the optional DX12
composition pair, which binds one opaque window, not a general
DirectComposition tree. Cold starts varied substantially. Sampling
immutable shared frames directly in Metal (`--shared-frames --linear-frames`)
remains opt-in: it avoided a second upload, but did not establish a
repeatable frame-rate gain.

**Linux ARM64, Apple M4.** [vkQuake 1.38.0 with LibreQuake lite v0.09-beta](experiments/gpu-vz-probe/G2/Games/)
on the start map, three repeated turns in each direction. Venus / MoltenVK,
640 x 360 FIFO, 72 fps cap, 1920 x 1080 output at 74.973 Hz.
Only the host command limit changed. These short, separate runs are not a ranking.

| In flight | Steady presented frames | Avg fps | 1% low | 0.1% low | Frame interval P50 / P95 / P99 (ms) |
| --- | ---: | ---: | ---: | ---: | --- |
| 1 | 1,360 | 71.55 | 33.86 | 21.42 | 13.338 / 13.339 / 26.677 |
| 2 | 1,365 | 71.76 | 34.99 | 24.99 | 13.338 / 13.338 / 26.677 |

These are [Metal presentation timestamps](experiments/gpu-vz-probe/G2/GameCheck.py),
not submission time or input-to-photon latency. One and two drawables respectively
lacked a timestamp. **This game did not use the DMA-BUF experiment.**

**Common D3D11 scene.** [Coast](experiments/windows-graphics/d3d11-scene/)
uses 121 frames at 960 x 540, with readbacks at 0, 60 and 120.
[Windows checks](experiments/gpu-vz-probe/G2/WindowsCoast.py) rejected the
Microsoft Basic Render Driver as hardware. WARP produced matching ARM64 and
translated x64 checkpoints, with both offscreen and DXGI runs. The Linux x64
FEX + Wine 11 runs with DXVK and Veneer matched one another offscreen.
Their nonuniform pixel counts matched Windows, but the hashes differed.
These results do not establish a faster Windows gaming route.

### 32-bit DX11 on the Linux guest

Use the [scene builder](native/guest/d3d12/multithreading/build.py) with
`--dx11 x86` or `--dx11 x64` and a matching LLVM-MinGW sysroot. Select
`City11.exe`, `SquidRoom.bin` and both compiled shaders for the DX11 session.
Keep the licenses with the build.

The standalone x86 port of the indexed SquidRoom scene ran at 1280 x 720
in the WoW64 session on M4. The app completed 480 Presents and exited normally.
The viewer merged 331 of 480 offered updates. Of 151 Metal submissions, 144
had distinct positive presentation timestamps and 7 had none. These are
different stages, not a 480-frame display result or evidence for Windows ARM.

### Visible x64 D3D11 on both guests

The [paced variant](experiments/windows-graphics/coast-paced/) ran on the same
M4, one VM at a time. Same x64 binary, 960 x 540, 30 Hz producer target,
sync interval 0, 301 frames and six GPU readbacks. Windows used Metal FIFO
depth 1; Linux used its normal Wayland window presenter.
All runs returned 301 successful Presents. **That is not a display count.**
Each host matched a source marker to the first nonzero Metal `presentedTime`
of its drawable. The count covers the entire run; rates and intervals
exclude source IDs 0 through 59.

| Guest and viewer | IDs presented | Guest returns/s | Display FPS / 1% low | Display interval P50 / P95 / P99 (ms) |
| --- | ---: | ---: | ---: | --- |
| Windows 11 ARM64, input-only refresh boost | 186/301 | 12.04 | 7.58 / 2.83 | 106.71 / 200.07 / 306.78 |
| Windows 11 ARM64, motion-aware viewer | 300/301 | 11.55 | 11.50 / 6.82 | 80.03 / 106.71 / 120.04 |
| Arch ARM64, FEX + Wine 11 + DXVK 2.6 + Venus / MoltenVK | 301/301 | 30.00 | 29.99 / 24.99 | 26.68 / 40.02 / 40.02 |

**What changed on Windows:** the [console](native/hvf/console/WindowsConsole.swift)
could fall back to 100 ms reads when the guest was animating without input.
It now follows consecutive publications at display cadence without requesting
extra guest work. The guest did not get faster: median time inside Present
was still 65.02 ms. One source ID was unobserved; that alone cannot tell us
where it went. These are not input-to-photon measurements.

**Scope:** the Windows lab (4 vCPU, 4 GiB) used Neptune / DXMT with VirtIO
temporarily set as primary; both test runs restored the original layout.
The Linux lab (2 vCPU, 2 GiB) needed a private Wayland listener and a bounded
command-pool handover. Each backend produced six distinct pixel hashes; they
were not bit-identical across backends. The branch contains the workload,
[Linux viewer instrumentation](graphics/surface-metal/src/bin/cocoa-way-viewer/receipt.rs),
analysis tools and console fix, not the full lab provisioning or capture setup.
These short, differently provisioned runs do not rank games or operating systems.

## Where to contribute

1. **Shared memory:** compare the same producer on a different driver using the
   [capability probe](experiments/dmabuf/caps.c) before implementing another importer.
   Report the exact format, usage, modifier, ownership transitions and release fence.
2. **Visible workloads:** isolate Windows Present stalls with the paced scene,
   or reproduce the same workload on another adapter. Report guest calls and
   host presentations separately. A real x64 game on both paths is still open.
3. **Usability:** try the source kit with a different Linux app or compositor.
   Capture the smallest failing focus, resizing or reconnect sequence.
4. **Packaging:** make lab inputs reproducible from their upstream sources without
   embedding machine-specific paths or distributing third-party binaries.

[Search existing issues](https://github.com/J-x-Z/cocoa-way/issues) and name the
component and test you plan to own before a large change. Target `main` and
include the revision, workload, driver, resolution, queue depth
and a small sanitized result. Do not upload guest disks, personal file paths,
full environment dumps or account data. See [CONTRIBUTING.md](CONTRIBUTING.md).
