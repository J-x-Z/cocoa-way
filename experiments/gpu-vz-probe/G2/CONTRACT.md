# G2 Memory Contract And Address Map

The dated gates below describe the memory contract as it evolved.
For the newer, one-credit PRIME experiment see [the slot protocol and measured limits](../../dmabuf/README.md).

This is a prerequisite lab, not a complete Guest-exposed GPU blob implementation or G2 GO.
All GPU feature bits remain0; the lab uses a separate private device ID62.

## Host-Only Standard Resource Boundary, 2026-11-05

`BlobProvider.swift` now owns real native allocations and optional shared no-copy
Metal buffers in explicitly created provider-side resource contexts.
`BlobDevice.swift` resolves context-local, prepublished `blob_id` exports for
standard RESOURCE_CREATE_BLOB (0x10c), RESOURCE_MAP_BLOB (0x208),
RESOURCE_UNMAP_BLOB (0x209) and RESOURCE_UNREF (0x102). It does not allocate an
arbitrary host blob merely because a Guest supplied an ID or size. The supported
internal profile is HOST3D, mappable only, no Guest SG entries, exact host-page
granules, cached mapping and a single resource lease per provider export.
Legal but unimplemented sharing/default-blob/cache profiles still reject.

This is the **resource-side** boundary, not a rendering-context command-stream
provider. Contexts/exports are installed by trusted host code in these tests.
Wire CTX_CREATE, CTX_DESTROY/attach/detach, SUBMIT_3D, capsets and rendering still
reject. The full HOST3D protocol requires an allocation produced by a rendering
context's submitted stream; that producer is still absent. The default VZ Host
therefore creates `ID16Core()` without this boundary, advertises no new feature
or capset, and exposes no standard HOST_VISIBLE region. Positive standard-command
tests are internal dispatch/provider tests, not a usable Guest GPU capability.

The existing MappingLedger now has a real provider lease behind each boundary
resource. Map/unmap reservations retain it through their entire consumer
callback. Reset/retirement invalidates old replies, duplicate callbacks cannot
settle replacements, failed unmaps quarantine backing/offsets, and confirmed stop
still waits for pending callbacks/provider-use tickets. Context/resource ID reuse
does not reuse a pinned allocation. 2D/blob IDs share an active device namespace.
The G2 VZ adapter supports per-queue asynchronous backpressure without blocking
the cursor queue; its default 2D batch path remains synchronous. G1 changed only
by adding the existing standard OK_MAP_INFO response value.

Native tests cover actual mmap/release plus directed mapping callbacks. After
explicit coordination, one event-gated native Metal command also operated on the
same provider-owned export and verified its complete output and release. These
are not VZ map/reset callbacks, Guest rendering, or GPU-reset acceptance. Full
Guest-exposed support and the table below remain gated.

## Primary Contracts

The installed macOS27 SDK's `VZVirtioSharedMemoryRegion` maps host memory at a
region-relative offset. Pointer, offset and length must all be host-page aligned.
Map/unmap completion is delivered on the custom device queue. Configuration IDs
are device-specific. The public interface has no per-map read-only/cache-mode
argument. A successful lab alias is not evidence of Vulkan/Metal importability.
`VZGuestMemoryMapping` is instead guest DRAM, invalid across VM reboot/shutdown;
it is not a substitute for host-visible shared memory.

GPU protocol constraints, kept separate from the lab:

| Item | Contract / consequence here |
|---|---|
| RESOURCE_BLOB feature3 | Optional; guest-only allocations are distinct from host-only/default blobs |
| HOST3D / HOST3D_GUEST | Require VIRGL and a rendering-context object; not implemented |
| CONTEXT_INIT feature4 | Requires VIRGL; creating a context must actually support its selected command stream |
| GPU HOST_VISIBLE region1 | Requires standard MAP_BLOB and UNMAP_BLOB support; absent on our GPU |
| MAP_BLOB / UNMAP_BLOB | Host-only resource mapping, asynchronous completion/fence semantics; not implemented as GPU commands here |
| Map cache response | Cached/uncached/WC choices require their own validated semantics; this lab tests only cached CPU aliasing |

Sources: [OASIS GPU5.7](https://docs.oasis-open.org/virtio/virtio/v1.3/virtio-v1.3.html),
[Apple region](https://developer.apple.com/documentation/virtualization/vzvirtiosharedmemoryregion),
[Apple map](https://developer.apple.com/documentation/virtualization/vzvirtiosharedmemoryregion/mapmemory(_:atoffset:size:completionhandler:)),
[Apple guest DRAM](https://developer.apple.com/documentation/virtualization/vzguestmemorymapping).
Apple web pages expose a JavaScript shell to the browser tool; the actual
installed SDK headers, compiler and runtime supplied the API evidence. No API
names were inferred from unavailable web content. OASIS1.3's linked page identifies
itself as Committee Specification Draft01, not an unqualified final standard.

The actual v7.2 Linux code rejects host blobs without VIRGL, and rejects context
initialization without both features. It also distinguishes a successful ordinary
DRM guest-RAM mmap from host-visible VRAM mappings. Matching packaged guest headers
contain BLOB_ALIGNMENT feature5 and the `blob_alignment` field. Upstream v7.2's
ioctl checks size against that negotiated alignment. This offers a candidate
16 KiB allocation/alignment contract, **not a tested negotiation in this slice**.
Older combinations without it must not be silently rounded or packed into shared
host pages. No feature5 is advertised here either.

Sources: [Linux GPU ioctl](https://github.com/torvalds/linux/blob/v7.2/drivers/gpu/drm/virtio/virtgpu_ioctl.c),
[VRAM mapping](https://github.com/torvalds/linux/blob/v7.2/drivers/gpu/drm/virtio/virtgpu_vram.c),
[feature initialization](https://github.com/torvalds/linux/blob/v7.2/drivers/gpu/drm/virtio/virtgpu_kms.c),
[GPU UAPI](https://github.com/torvalds/linux/blob/v7.2/include/uapi/linux/virtio_gpu.h),
[DRM UAPI](https://github.com/torvalds/linux/blob/v7.2/include/uapi/drm/virtgpu_drm.h).
Definitions/contracts were inspected; no third-party implementation was copied.

`BlobContract` is a deliberately restrictive classifier for this implemented
profile, not a complete wire parser. Its `invalid` result also rejects legal but
unimplemented shareable/cross-device profiles; it does not declare those flags
universally invalid in Virtio. It cannot authorize feature advertisement.

## Address And Lifetime Table

| Space / object | Owner, use and lifetime |
|---|---|
| Lab resource ID | Guest numeric ID; internal monotonic handle plus generation prevents stale-ID reuse |
| Guest queue SG GPA | Kernel-owned32-byte request/reply; public VZ queue API only, no manual ring/ISR polling |
| Guest shared-window physical base | Obtained by `virtio_get_shm_region(device, ..., 1)` on private ID62; not guest DRAM |
| Window offset |0/16384/32768/49152 within64 KiB; independent of host virtual addresses |
| Guest virtual mapping | Kernel `ioremap_cache` alias; only accesses an acknowledged mapped16 KiB slot |
| Host virtual address | Owned `LabPage` anonymous RW `mmap`, aligned16 KiB, passed directly to VZ; original allocation receives guest writes |
| Logical object |4/8/12/16 KiB; owns an entire zero-padded16 KiB host slot, never shares padding with another resource |
| GPU baseline resources | Unmodified G1 pure2D core reused read-only, separate from lab; no HOST_VISIBLE region |
| Optional Metal memory | `--metal-lab` wraps the exact `LabPage` allocation using shared `MTLBuffer(bytesNoCopy:)`; bounded real GPU/VZ alias tests pass, not Vulkan memory |
| Vulkan memory / standard renderer | Not connected to this lab; no Venus, context or standard GPU blob/fence claim |

The raw lab can physically read/write the full16 KiB page. Logical bounds checks
do not create 4 KiB hardware protection inside it. Dedicated zero padding avoids
cross-object exposure; successful tests check every padding byte. A production
GPU allocator must enforce compatible negotiated granules and permissions rather
than pretend the ledger can change VZ's page size.

## State Machine

`idle -> mapping(token) -> mapped -> unmapping(token) -> idle`. Pending mappings
reserve their entire interval. Overlap, misaligned offsets, overflow, quotas and
pending-operation limits reject before VZ. Unmap failure becomes `quarantine`;
backing/reservation remain pinned until successful retry or confirmed stop.

Reset retires the epoch without freeing an in-flight allocation. A late successful
map queues an unmap, never a stale reply. VM stop alone does not release backing
for outstanding API calls: their callbacks must also settle. Reused guest IDs
cannot erase new handles. The adapter runs on the public serial device queue,
retains each backing allocation, and replies only after the corresponding actual
VZ completion. The lab's acknowledgements are **not standard GPU fence/timeline
responses**. Pure callback-interleaving tests are not a real concurrent GPU soak.

Guest memory barriers bracket shared-memory writes and queue handshakes. Host and
guest alternate ownership of the tested slot; neither copies queue payload bytes
into a pretend host-visible buffer. Control packets carry metadata only. The lab
does not read an unmapped aperture to provoke a kernel abort; invalid-map and
failure cleanup are exercised safely in validation/state-machine tests.

## Optional Metal Prerequisite, 2026-10-23

The default remains CPU-only. Explicit `--metal-lab` on the isolated Host selects
`MetalLabProvider` for **private ID62 only**. Standard GPU ID16 still has zero
GPU feature bits and no host-visible region. No fallback pretends to be a Venus
provider if Metal creation, no-copy wrapping, execution or validation fails.

`LabPage` owns one dedicated 16 KiB anonymous allocation. Its pointer is both the
actual VZ `mapMemory` argument and the required-equal `MTLBuffer.contents()`.
Metal uses public `makeBuffer(bytesNoCopy:length:options:deallocator:)` with shared,
tracked storage. The final buffer owner calls `munmap`; in-flight command handlers
retain the page/buffer even after the ledger or caller drops its reference. CPU
pages release their own allocation. Failed creation releases the new allocation.

The private verify operation validates the full page and the ledger's mapped
window offset, submits a real GPU read/modify/write compute kernel, then validates
the full output page. Seed arithmetic wraps as u32. No CPU writes the advanced
pattern in Metal mode. A queue reply is authorized only after the real command's
completion handler reports `.completed` without error, not after encoding,
scheduling or a host timeline signal. One pending GPU submission is allowed.
Reset/stop suppresses stale replies; allocations remain command-owned until real
completion. Confirmed stop waits for both VZ callbacks and GPU completion before
reporting cleanup. The existing 140-second Host deadline, four-second callback
closeout and outer 180-second process supervisor bound failure handling. A timeout
does not claim cancellation or authorize freeing GPU-owned memory.

GPU use now has a ledger ticket carrying serial, internal handle and generation.
It shares the pending-operation quota and blocks access, unmap and release until
settled on the serial device queue, including after confirmed stop. Pre-submit
errors settle without a success reply. Late/duplicate tickets cannot settle a
replacement ID. The provider retains the page and its one pending slot until the
consumer callback returns; the adapter schedules subsequent draining after that
return. This prevents callback delivery from reopening the slot prematurely.

Host-only tests additionally bind at buffer offsets 0/4096/8192/12288 with all
fitting 4/8/12/16 KiB payloads, distinct from VZ window offsets
0/16384/32768/49152. Prefix and suffix are zero-owned padding. An event-gated real
GPU submission proves retention after the caller drops its page and rejection of
a second submission. The one offline VM tests the unmodified lab guest's cached
4 KiB mapping against the same 16 KiB Metal-backed allocation, with full-page
Guest readback after GPU completion. This does not grant subpage protection.

Primary API evidence is the installed SDK's `MTLDevice.h`, `MTLCommandBuffer.h`,
`MTLBuffer.h`, `MTLEvent.h` and VZ headers, plus actual compiler/runtime results;
header hashes are retained in `evidence/metal-closeout.json`. Apple's
[no-copy buffer API](https://developer.apple.com/documentation/metal/mtldevice/makebuffer(bytesnocopy:length:options:deallocator:))
and [completion API](https://developer.apple.com/documentation/metal/mtlcommandbuffer/addcompletedhandler(_:))
are public. `MTLEvent.h` explicitly permits a nil device for cross-device shared
events; a preliminary test guard incorrectly rejected that legitimate result.

This closes only a bounded **native Metal-backed ID62 alias/completion
prerequisite**. Native command completion is not a standard virtio GPU fence,
Vulkan synchronization object, Venus rendering context or completed G2 gate.
The follow-up host-only slice exercises real event-gated Metal work with six
ledger reset/stop/retire schedules, queued/active delivery backpressure, ID reuse,
duplicate rejection and exact owned releases. Map/unmap results in that slice
are directed ledger inputs, not real VZ operations; the changed Host only compiles.
No physical GPU reset/crash injection, concurrent GPU/VZ stress, cache-mode matrix,
driver-internal leak audit, display import or Guest Vulkan execution is claimed.

## Required Next Gate

Before any GPU host-visible feature is exposed, review a real context/renderer
provider that can satisfy the VIRGL/CONTEXT_INIT contract, then implement standard
blob/map/unmap and negotiate a proven16 KiB allocation/cache policy with the
actual guest. Follow with real asynchronous GPU fences, pending-operation reset
and crash injection, cache-mode validation and sustained concurrent stress/leak
measurements. Neither the retained CPU-only probe nor this bounded optional Metal
prerequisite replaces those standard protocol/provider requirements.
