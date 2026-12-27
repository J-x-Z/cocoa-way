# Cocoa-Way 3.0 development map

**2026-12-27 · [dev/3.0](https://github.com/J-x-Z/cocoa-way/tree/dev/3.0) · not a release.**
For everyday use, stay on [main](https://github.com/J-x-Z/cocoa-way/tree/main).
The default renderer is still Metal. Nothing here enables a new graphics
driver in existing containers or replaces the Waypipe SSH path.

## What exists

| Area | Highest verified step | Work still open |
| --- | --- | --- |
| [Machine manager](src/machines/) and [VM panel](src/container_mode/machine_page.rs) | Integrated in the development build. The [native helper](native/machines/) has Linux and macOS profiles. The panel's QEMU Windows profiles are separate from the ARM lab below. | Clean-host installer coverage, recovery and device checks. A profile is not a boot or acceleration test. |
| [CLI](src/bin/cocoa-wayctl.rs) and [MCP](src/bin/cocoa-way-mcp.rs) | Machine inventory, panel entry and offline setup, transport, application and acceleration plans. | Keep diagnostics and capability checks in sync with the runtime. A plan does not install software or start a VM. |
| [Linux bridge](graphics/wayland-lite/) and [Mac viewer](graphics/surface-metal/) | Opt-in source kit with native app windows, input and bounded frame delivery. [Guest Tools](guest-tools/) can publish an application catalog. | Broader app, popup, HiDPI, focus, clipboard, audio and reconnect coverage. Keep Smithay and Waypipe as baselines. |
| [Linux graphics](experiments/gpu-vz-probe/G2/) | ARM64, virtio-gpu/Venus, Metal and a real Linux Vulkan game. DXVK and Veneer drew Coast offscreen. FEX/Wine + DXVK also reached a visible x64 D3D11 window in the lab. | Repeat with real x64 games, Proton, D3D12, sound, controllers and capture. No Steam compatibility claim. |
| [Windows ARM lab](tests/hvf/windows/) | WinPE and a persistent Windows 11 ARM64 test system booted with [BridgeVM](https://github.com/Ketchio-dev/bridgevm/tree/e505c35acb14c782d678617199ea2156289d93dd) and [local HVF patches](native/hvf/patches/). WARP is a software control, not the only path tested. | Driver recovery, reliable default adapter selection, networking, audio and guest integration. Not the panel's QEMU path. |
| [Neptune / DXMT](experiments/windows-graphics/neptune/coast/) | Beyond local replay: the lab ran ARM64 and x64 D3D11 on VirtIO 1af4:1050 and tracked a visible x64 guest swapchain to Mac Metal presentation. | Diagnose time in Present and DWM. The custom driver setup and temporary primary-display switch are not shipped features. |
| [DMA-BUF and shared resources](experiments/dmabuf/README.md) | Real PRIME slot, host Vulkan buffer and Metal texture verified across a VM. Direct DMA-BUF image import blocked on the tested stock driver. | A compatible ICD, producer fences, multiple in-flight resources, reset tests and actual window pacing. |
| [AetherLang](native/aether-pins.json) | Optional SDK checks, workload comparisons and [D9 scheduling replay](scripts/aether-d9.py). No SDK needed for the normal application. | Compare against native code with the same queue limits. A replay with impossible completion times must stop, not manufacture timestamps. |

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

## What was measured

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
component and test you plan to own before a large change. Target `dev/3.0` for
experimental work. Include the revision, workload, driver, resolution, queue depth
and a small sanitized result. Do not upload guest disks, personal file paths,
full environment dumps or account data. See [CONTRIBUTING.md](CONTRIBUTING.md).
