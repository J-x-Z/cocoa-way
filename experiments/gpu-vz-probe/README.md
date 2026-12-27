# Cocoa-Way GPU lab

Start with the [3.0 status and contribution map](../../ROADMAP.md).
[G2](G2/) contains the subsequent Venus, Metal and game experiments.
For the cross-VM PRIME probe and timings see the [DMA-BUF lab](../dmabuf/README.md).
The G0 instructions below describe the earlier software baseline only.
Images, local driver builds, host receipts and run logs are not included.

Run the offline G2 tests here with Python 3.11 or newer:

```sh
python3 -B -m unittest discover -s G2 -p '*Tests.py'
```

Tests requiring an initialized lab or local captures are separate from offline checks.
VM operations require a linked `experiment/gpu-*` worktree on external APFS;
the main checkout and this development branch are deliberately not runnable lab roots.

## Historical G0 Scope

Standalone macOS 27 public-API experiment only. No stable Cocoa-Way code,
existing user disks/VMs/containers, host network/security settings, or G1-G5 work.
Current acceptance is **GO for the bounded G0 lab and persistent Arch Linux ARM
software-Vulkan environment**, not a finished GPU backend.

Use an isolated `experiment/gpu-*` linked Git worktree on external APFS.
Keep retained source images outside that checkout; only work on lab clones.
For renderer resets pass the retained G0 probe directory as `--source-root`.
Homebrew tools use `HOMEBREW_PREFIX` or `brew --prefix`. For saved captures on
another machine set `G2_APPLE_GPU` to the original Apple GPU name.

## Reuse Arch

The retained independent image boots Arch Linux ARM 7.2.11 with pacman/systemd,
networking, locked root/alarm passwords and SSH masked/inactive. This is not
upstream Arch Linux x86-64 and not a GUI desktop. Run a bounded real guest shell
script without enabling SSH or changing the host:

```sh
bash scripts/run-arch-command.sh Arch/smoke-command.sh
printf 'set -e\nuname -r\npacman -Q vulkan-tools\n' | bash scripts/run-arch-command.sh
```

Inputs are 1..16384 bytes, guest runtime <=100 seconds, VM/watchdog <=180 seconds,
two vCPUs, 2 GiB RAM, no concurrent access to the same disk. The wrapper relays
serial command output and retains ignored local logs/requests. It is a reusable
noninteractive bash entry, not a serial login. Vulkan compute passes only on the
CPU renderer `llvmpipe (LLVM 23.1.3, 128 bits)`, Mesa 26.2.5. No hardware GPU or
Venus success is claimed.

## Reproduce G0

The original RAM-only stage below used a 2 GiB added budget. When retaining the
new Arch artifacts, explicitly select the authorized whole-experiment 10 GiB
profile, including for nested watchdog calls:

```sh
export G0_BUDGET_PROFILE=arch
```

Without that setting the original smaller budget correctly refuses the larger
retained tree. Do not reset/delete a baseline or evidence to bypass a limit.

Requires Apple Silicon, Xcode 27/macOS SDK 27, Python 3.11+, Zig 0.17.0, `jq`,
`curl`, Git for worktree checks, and the system `cpio`, `gzip`, and ad-hoc
`codesign` tools. The single public `com.apple.security.virtualization` entitlement is applied
only to the newly built binary.

```sh
cd experiments/gpu-vz-probe  # from the worktree root
KERNEL="${G0_KERNEL:?set the absolute path of the read-only kernel}"
python3 scripts/bounded.py --seconds 180 --log evidence/reproduce.log -- \
  python3 scripts/run-suite.py --collect \
  --kernel "$KERNEL"
```

`--collect` fetches small official documentation/source receipts, not VM images or
dependencies. The source-contract test pins containerization SHA
`836080dd4b8090372035882116a264053a22ff04`; if current main changes, it fails closed
until that change is reviewed. Omit `--collect` when using an already collected
receipt. The kernel is opened read-only; no existing initramfs was suitable, so
the suite builds tiny static RAM-only guest init programs instead.

Every build/subprocess has a deadline. Each original RAM-only VM is limited to two vCPUs, 512 MiB,
one custom device, and 20 seconds. Each job, including the outer suite, is capped
at 180 seconds; longer jobs reserve five seconds for owned-process cleanup.
The persistent ignored baseline receipt must not be reset during a budgeted run.
The original G0 profile checks allocated bytes and stops at 1.75 GiB added, leaving 256 MiB
below the original 2 GiB added-footprint cap. The Arch profile instead reserves
512 MiB below 10 GiB for the entire experiment and uses the documented conservative
outside-tree allowance. Sampling is not a formal per-write quota.
Only owned process groups may be terminated. The hold test intentionally returns
2 after successful VZ stop; the suite checks this instead of treating it as guest
success. A VM process exit of 0 by itself does **not** establish a guest pass.

For individual runs after building:

```sh
bash scripts/build.sh
.build/gpu-vz-probe selftest
.build/gpu-vz-probe validate "$KERNEL"
python3 scripts/bounded.py --seconds 30 --log evidence/echo.log -- \
  .build/gpu-vz-probe boot "$KERNEL" .build/echo.cpio.gz
```

Set `KERNEL` to the same read-only image path used by the suite. Run builds through
`bounded.py` as the suite does when running unattended. A passive standard GPU
identity run uses `.build/inspect.cpio.gz 16`; the host supplies
`virtio_gpu.modeset=0` and deliberately does not attach the lab echo backend to
device ID 16. No GPU command or standard DRM-driver acceptance is implied.

### G0 Advancement

Run these as separate bounded jobs, never as an unbounded combined build. The
package uses the pinned commit's original lock plus the three explicit compatible
overrides in `Integration/package-overrides.json`. Downloads are source tarballs,
not guest images. Source implementations remain unmodified; localized manifests
and the owned G0 target live only under `.build/package-work/`.

```sh
python3 scripts/bounded.py --seconds 90 --log evidence/package-fetch.log -- bash scripts/fetch-package.sh
python3 scripts/bounded.py --seconds 180 --log evidence/package-prepare.log -- python3 scripts/prepare-package.py
python3 scripts/bounded.py --seconds 180 --log evidence/package-build.log -- bash scripts/build-real-package.sh
python3 scripts/bounded.py --seconds 60 --log evidence/agent-build.log -- bash scripts/build-agent-guest.sh
mkdir -p .build/reproduce-runtime
python3 scripts/bounded.py --seconds 30 --log evidence/package-runtime.log -- \
  .build/g0-real-package "$KERNEL" .build/agent.cpio.gz .build/reproduce-runtime agent
```

Set `G0_VMINIT_LAYER` to the absolute path of the read-only Apple vminit OCI
layer before building the agent. The builder checks the pinned layer digest and
extracts only `/sbin/vminitd`. There is no replacement agent or
GRPC test server. The owned C init shim mounts `/proc` before executing the real
static Swift agent and starts a separate lab echo child inside that VM.

Package builds are debug builds with upstream `WARNINGS_AS_ERRORS=false`, visible
warnings, `CheckImplementationOnly`, two jobs, and no upstream implementation
patches. Only the owned G0Probe target uses `-warnings-as-errors`. This does not
establish a warning-free upstream/release build or the original locked graph.
The package's normal initial filesystem/network configuration is deliberately
replaced with the disposable RAM-only guest through the public extension.

For CPU IRQ-handler coverage, build `irq` with `scripts/build-guest.sh irq`, then
run `.build/gpu-vz-probe boot "$KERNEL" .build/irq.cpio.gz 3` through the same
30-second watchdog. This is ID 3, using the existing Linux console handler and
`/proc/interrupts`; it is not a CPU handler for the lab ID 63 protocol.
`scripts/check-advancement.py` checks the retained exact runs 2/3/4 and package
build10/integrity receipts without launching any VM. Its generated summary is
local evidence, not a waiver of later gates. The subsequent Arch lab63 kernel
driver now closes the exact-identity IRQ gap; its receipt is separate from ID 3.

## Test Protocol

Lab Virtio ID 63 is explicitly non-production and is not a GPU identity. It exposes
one queue, PCI class `ff:00`, and shared region 0 of 64 KiB. Only one 16 KiB host
page is backed. The original 4 KiB guest uses a small userspace PCI driver, pins its RAM,
reads its own pagemap, and maps only its own virtual PCI BARs. Guest-root access
is confined to that fresh diskless VM; no host-root access is used. The later
Arch guest uses a proper lab63 kernel Virtio driver for real IRQ-handler testing.

The little-endian 32-byte wire header has magic `0x5a563047`, version 1, opcode,
sequence, payload length, GPA, memory length, and a zero reserved field. Operations
are echo, 16-byte Guest RAM marker, shared unmap/remap, host reset request, and a
bounded delayed echo. Maximum request size is 4096 bytes. Lab feature bit 2 is
mandatory; optional bit 0 is accepted and bit 1 declined. Transport version 1 is
accepted; the original userspace driver does not request indirect/event-index/
packed features. The real kernel driver negotiates those standard transport
features through VZ's public queue API, with the same strict lab bits.

Guest descriptors are consumed through VZ's copying single-read API, responses
through its bounded write API, and each live element is returned exactly once.
Reset generations invalidate deferred completions. At most eight delayed
requests and one shared backing allocation are retained. The host drains in
64-element scheduling slices until `nextElement()` returns nil.

`VZGuestMemoryMapping` is scoped to one operation, never retained across reset or
VM shutdown. Shared backing is retained through successful unmap and through VM
stop, then released. No raw guest RAM access occurs for rejected GPA ranges.
This bounded smoke test is not a hostile-guest security audit or G2 stress test.

## Evidence Privacy

`.build/` and **all of `evidence/` are ignored**. Raw logs can include local paths,
volume identifiers, process lists, timestamps, and guest physical addresses.
They remain local. Do not add them to a commit or release; only the source and
sanitized Markdown reports are intended for review. No commits or pushes were
performed by the implementation worker; parent local review commits are separate.

## Official Sources

- [Apple Custom Virtio device](https://developer.apple.com/documentation/virtualization/vzcustomvirtiodevice)
- [Apple configuration and identity](https://developer.apple.com/documentation/virtualization/vzcustomvirtiodeviceconfiguration)
- [Apple shared regions](https://developer.apple.com/documentation/virtualization/vzvirtiosharedmemoryregion)
- [Apple Guest RAM mapping](https://developer.apple.com/documentation/virtualization/vzguestmemorymapping)
- [Apple queue-element single-access warning](https://developer.apple.com/documentation/virtualization/vzvirtioqueueelement)
- [Apple WWDC26 Custom Virtio chapter](https://developer.apple.com/videos/play/wwdc2026/224/?time=957)
- [Actual pinned containerization lifecycle source](https://github.com/apple/containerization/blob/836080dd4b8090372035882116a264053a22ff04/Sources/Containerization/VZVirtualMachineInstance.swift)
- [OASIS Virtio 1.3](https://docs.oasis-open.org/virtio/virtio/v1.3/virtio-v1.3.html)
- [Linux 6.18 modeset guard](https://github.com/torvalds/linux/blob/v6.18/drivers/gpu/drm/virtio/virtgpu_drv.c)
- [Linux console queue callbacks](https://github.com/torvalds/linux/blob/v6.18/drivers/char/virtio_console.c)
- [Linux UIO interrupt interface](https://www.kernel.org/doc/html/latest/driver-api/uio-howto.html)
- [Linux VFIO isolation requirements](https://docs.kernel.org/driver-api/vfio.html)

Actual installed SDK headers and Apple DocC JSON are retained locally under
`evidence/environment-20261020/`, together with SHA-256 receipts. The Swift
importer's compiled names, rather than inferred Objective-C spellings, are used:
`guestMemoryMapping(atPhysicalAddress:length:)`, `queue(at:)`, `requestReset()`,
`readBytes(withExactLength:)`, `write(_:)`, and shared-region asynchronous
`mapMemory`/`unmapMemory`.
