# Can a Linux frame reach a Metal texture without a staging copy?

**One shared linear slot works. Importing a Linux DMA-BUF file descriptor as
a Vulkan image on the tested Mac does not.** These are different experiments.
Neither is enabled by the application. [Project status](../../ROADMAP.md).

## Driver capabilities

[caps.c](caps.c) queries external memory support. It neither imports file
descriptors nor advertises DMA-BUF formats to desktop applications.

On one Apple M4 with the [pinned stock LunarG KosmicKrisp binaries](../gpu-vz-probe/G2/KosmicKrisp.py)
(Vulkan API 1.4.370, Mesa driver ID 28):

- The host did not expose `VK_EXT_image_drm_format_modifier`,
  `VK_EXT_external_memory_dma_buf`, `VK_KHR_external_memory_fd` or
  `VK_EXT_metal_objects`. These results describe this driver build only.
- `VK_EXT_external_memory_metal` was present. Direct MTLTexture handle
  queries for BGRA8/RGBA8, linear/optimal, sampled with and without transfer
  destination usage all returned `VK_ERROR_FORMAT_NOT_SUPPORTED` (8/8).
  The transfer buffer query gave no MTLBuffer import/export features.
- [heap.m](heap.m) exchanged a shared MTLHeap between two Vulkan allocations.
  Three alternating 960 x 540 frames matched (1,555,200 pixels). This does
  not prove a native Metal texture shares Vulkan's private image layout.
- The Linux Venus ICD also lacked memory FD, DMA-BUF and DRM modifier
  extensions. A semaphore FD query succeeded; that is not a memory import or
  a cross-VM fence. DRM PRIME export was separately exercised on an actual
  virtio-gpu resource, not inferred from a capability bit.

## What worked across the VM

1. The [ARM64 guest](../gpu-vz-probe/G2/Guest/dmabuf-slot.c) creates one
   mappable 1 MiB HOST3D blob, exports it to PRIME, and CPU-writes a distinct
   640 x 360 four-byte pattern inside each START/END write interval.
   The Linux FD remains in Linux. A plain DRM mmap fallback is labeled separately.
2. A 16-byte vsock message carries only magic, resource ID, serial and mode.
   [The host](../gpu-vz-probe/G2/Renderer/GuestBoundary.swift) checks the
   allocation and lifetime. A second mapping of the same host backing is
   retained independently. No guest pointer or FD is imported by macOS.
3. In the Vulkan run, [SlotVk.c](../gpu-vz-probe/G2/Renderer/SlotVk.c)
   imports the host pages into a coherent VkBuffer using
   [VK_EXT_external_memory_host](https://docs.vulkan.org/refpages/latest/refpages/source/VkImportMemoryHostPointerInfoEXT.html).
   An in-place compute pass swaps red and blue between host/compute
   barriers. The worker waits for a Vulkan fence before Metal reads.
4. [SharedSlot.swift](../gpu-vz-probe/G2/Renderer/SharedSlot.swift) uses
   `bytesNoCopy` and a linear MTLTexture view, or explicitly copies the same
   payload to a second Metal buffer. Metal checks every pixel. Only a completed
   command with the expected result and current allocation returns the credit.
   The producer waits for that exact echo before writing again.

This is cooperative, one-credit synchronization. Linux
[DMA_BUF_IOCTL_SYNC](https://docs.kernel.org/driver-api/dma-buf.html)
covers CPU access, not a substitute for a GPU completion fence. This test
does not establish implicit synchronization for arbitrary client buffers,
multi-plane or tiled images, or isolation from a misbehaving writer.

## Measurements

Host elapsed microseconds, **P50 / P95 / P99**, to completed Metal verification.
Each VM boot: 200 frames, discard the first 20, ABBA order, 90 per path.
Each measured path checked 20,736,000 pixels with zero mismatches.
The VM timer starts after the host receives and validates the request; it
includes worker scheduling and the Vulkan fence when enabled.

| VM test | Shared | Explicit copy | Guest round trip, both paths |
| --- | --- | --- | --- |
| PRIME to Metal | 171 / 427 / 961 | 181 / 381 / 964 | 217 / 473 / 1,018 |
| PRIME to Vulkan to Metal | 361 / 821 / 1,192 | 398 / 624 / 1,662 | 424 / 840 / 1,740 |
| Vulkan repeat, separate boot | 351 / 682 / 1,117 | 393 / 628 / 1,187 | 424 / 701 / 1,202 |

The shared path eliminates **921,600 bytes of explicit CPU copying per frame**.
On the repeat the copy itself took 20 / 26 / 31 us. The median improved, but
P95 was worse in all three comparisons. The guest times are independent
send-to-echo measurements on the guest clock, not differences across clocks.
All three VMs shut down with zero outstanding maps, resources, aliases, pins
or reported renderer failures.

The separate host-only [Vulkan fill test](host.m) used 960 x 540 and 180
measured frames per path: 394 / 919 / 1,276 us shared versus 450 / 679 /
1,194 us copied, avoiding 2,073,600 explicit bytes per frame. The workload
and boundary differ. None of these tests counts hidden driver copies, measures
a displayed frame, or reports game FPS. Keep the copy path.

## Reproduce on macOS

From the repository root, use recent Vulkan headers and an existing private
arm64 SDK. Set `SDK` to its absolute macOS directory and `HEADERS` to the
include directory containing `vulkan/vulkan.h`. Scope the variables to this
test shell, not the system or your login profile.

```sh
(
  set -eu
  out="$PWD/target/kk-lab"
  mkdir -p "$out/cache"
  export VK_DRIVER_FILES="$SDK/share/vulkan/icd.d/libkosmickrisp_icd.json"
  export COCOA_WAY_VULKAN_LOADER="$SDK/lib/libvulkan.1.dylib"
  export VK_LOADER_LAYERS_DISABLE='~implicit~' MESA_SHADER_CACHE_DIR="$out/cache"
  for test in caps.c heap.m host.m; do
    set --
    case "$test" in
      *.m) set -- -fobjc-arc -framework Foundation -framework Metal -framework IOSurface ;;
    esac
    xcrun clang -O2 -arch arm64 -I"$HEADERS" "experiments/dmabuf/$test" "$@" \
      -L"$SDK/lib" "-Wl,-rpath,$SDK/lib" -lvulkan.1 -o "$out/${test%.*}"
    DYLD_LIBRARY_PATH="$SDK/lib" "$out/${test%.*}"
  done
)
```

### VM-only stages

Use an [isolated GPU worktree](../gpu-vz-probe/README.md) on external APFS.
These stages require your own stopped Arch ARM image, closeout record,
kernel, initrd, renderer sources and pinned build receipts. They are not
a clean-checkout installer. Clear any environment overrides from the host
test. From `experiments/gpu-vz-probe`, initialize the dedicated lab using
`python3 -B G2/Paths.py "$PWD/G2"`. Use a fresh three-digit ID per boot.

| Stage | Guest ICD probe | Direct slot | Vulkan slot |
| --- | --- | --- | --- |
| [Renderer build](../gpu-vz-probe/G2/Renderer/Run.py) with `--guest-wire --kosmickrisp-build RECEIPT` | no extra flag | no extra flag | `--vk-slot` |
| [Stage](../gpu-vz-probe/G2/VenusGraphicsStage.py) | `--dmabuf` | `--dmabuf-slot` | `--dmabuf-slot` |
| [Prepare clone](../gpu-vz-probe/scripts/g2-prepare.py) with `--metal-lab` | `metal-vz-graphics-dmabuf-NNN` | `metal-vz-graphics-dmabuf-slot-NNN` | same pattern, fresh ID |
| [Run](../gpu-vz-probe/scripts/g2-run.py) with `--allow-boot --venus-graphics-lab --allow-dmabuf-test` | no extra flag | no extra flag | `--allow-vk-slot` |

Bind the stage to the compile receipt; use the same readiness JSON for clone
preparation and launch. Copy the staged signed `g2-host` to the fresh clone's
build directory. Replay a local log with `python3 -B G2/DmaBufCheck.py LOG`.
The checker checks the reported lifecycle, route, timing and sample counts,
not the provenance of the log. Offline fixtures: `python3 -B G2/DmaBufCheckTests.py`.
Do not commit raw logs, receipts or local binaries.
