import copy
import unittest

from VenusGraphicsReceipt import renderer_name
from VenusSessionCheck import MIB, lifecycle, verify_job
from ZinkCheck import FRAMES, measured, residency


def sample():
    return "\n".join([
        "G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
        "G2_ZINK_CAPS vendor=4203 type=1 driver=22 ext=1 khr=1 null=1 image=1",
        "G2_ZINK_RA before=8192 active=128",
        "G2_ZINK_PAGES before 0 41821",
        *[f"G2_ZINK_STAGE {name} 100 1 2 3 4 5 6" for name in
          ("display", "initialize", "context", "current", "programs", "buffers")],
        "G2_ZINK_EGL 1.5 vendor=Mesa Project",
        "G2_ZINK_RENDERER zink Vulkan 1.4(Virtio-GPU Venus (Apple M99 Pro) (MESA_KOSMICKRISP))",
        "G2_ZINK_GL OpenGL ES 2.0 Mesa",
        "G2_ZINK_SETUP ns=600",
        "G2_ZINK_PAGES after 6000 41821",
        *[f"G2_ZINK_FRAME {i} 1000 2000" for i in range(FRAMES)],
        "G2_ZINK_PASS frames=120 width=320 height=180 checked=6912000",
        "G2_ZINK_RESTORED 8192",
        "G2_ICD_GUEST_RESULT exit=0\n"])


def trace():
    events = []

    def add(name, **fields):
        events.append(dict(event="g2_" + name, **fields))

    add("vm_started", cpus=2, ram_bytes=2048*MIB, networks=0)
    add("venus_driver_ok", capset_id=4, device_id=16, blob_alignment=16384, region_bytes=32*MIB)

    def mapping(serial, unmap=False):
        add("venus_" + ("unmap" if unmap else "map") + "_callback", success=True,
            host_pointer=serial*8*MIB, serial=serial, monotonic_ns=len(events),
            offset=(serial-1)*8*MIB, bytes=8*MIB, aperture=32*MIB)

    for i in (1, 2):
        add("venus_reply", command=268, code=0x1100, blob_id=0, blob_size=8*MIB,
            blob_flags=1, blob_mem=2)
        mapping(i)
    for i in range(FRAMES+1):
        add("venus_reply", command=519, code=0x1100, fenced=True, ring=1,
            request_bytes=36 if i else 32, submit_bytes=4 if i else 0)
    mapping(1, True)
    mapping(2, True)
    zero = dict(maps=0, pins=0, resources=0, aliases=0, renderer_closed=True, native_closes=1, native_opens=1)
    add("venus_renderer_quiescent", **zero, contexts=0, alias_pending=0, close_result=0)
    add("guest_stopped")
    add("venus_summary", **zero, failures=0, peak_blob_bytes=22*MIB, replies=FRAMES+3,
        submissions=FRAMES+1, gpu_context_fences=FRAMES+1)
    return events


class ZinkCheckTests(unittest.TestCase):
    def test_pixels_times_and_renderer(self):
        raw = sample()
        result = measured(raw)
        self.assertEqual(result["draw_to_readback_ms"]["p99"], 0.003)
        for old, new in [("frame", "lost"), ("FRAME 32 ", "FRAME 31 "), ("6912000", "6911999"),
                         ("ns=600", "ns=601"), ("0 2000", "0 0"), ("MESA_KOSMICKRISP", "llvmpipe"),
                         ("exit=0", "exit=1"), ("G2_ZINK_PASS", "VK_ERROR_OUT_OF_HOST_MEMORY\nG2_ZINK_PASS")]:
            with self.subTest(old=old), self.assertRaises(ValueError):
                measured(raw.replace(old, new, 1))

    def test_restore_and_residency(self):
        raw = sample()
        self.assertEqual(residency(raw, 128)["llvm_after"], 6000)
        for bad in (raw.replace("RESTORED 8192", "RESTORED 128"), raw.replace("after 6000", "after 42000"),
                    raw.replace("active=128", "active=512"), raw.replace("PAGES before", "PAGES after")):
            with self.assertRaises(ValueError):
                residency(bad, 128)

    def test_fence_map_and_pool_ownership(self):
        good = trace()
        self.assertEqual(lifecycle(good)["fence_only"], 1)
        for index, field, value in [(0, "networks", 1), (4, "blob_size", 4*MIB), (6, "code", 0x1205),
                                    (6, "ring", 0), (6, "fenced", False), (-4, "offset", 2*MIB),
                                    (-3, "maps", 1), (-1, "native_opens", 2), (-1, "gpu_context_fences", 120),
                                    (-1, "peak_blob_bytes", 22*MIB + 1), (-1, "replies", 900)]:
            broken = copy.deepcopy(good)
            broken[index][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                lifecycle(broken)
        with self.assertRaises(ValueError):
            lifecycle(good[:-4] + good[-3:])

    def test_same_provider_retry_only(self):
        path = "/test/libkosmickrisp_icd.json"
        env = {"VK_DRIVER_FILES": path}
        one = "G2_VKR_PROVIDER driver_id=28 import=host_allocation\n"
        self.assertEqual(renderer_name(env, one * 2, {path}, egl_retry=True), "KosmicKrisp")
        for raw, allow in ((one * 2, False), (one * 3, True), (one+"G2_VKR_PROVIDER unknown", True)):
            with self.assertRaises(ValueError):
                renderer_name(env, raw, {path}, egl_retry=allow)

    def test_bounded_exit(self):
        job = dict(returncode=0, owned_child_reaped=True, supervisor_failure=None,
                   cleanup_errors=[], renderer="KosmicKrisp", seconds=19,
                   whole_volume_growth_maximum=10*MIB, growth_limit=256*MIB)
        verify_job(job)
        for k, v in (("owned_child_reaped", False), ("returncode", 1), ("renderer", "MoltenVK"),
                     ("whole_volume_growth_maximum", 256*MIB+1), ("cleanup_errors", ["failed"])):
            with self.assertRaises(ValueError):
                verify_job({**job, k: v})
