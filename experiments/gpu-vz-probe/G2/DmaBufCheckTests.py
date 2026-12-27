"""Synthetic records only. No VM, local receipts or files required."""
import json
import unittest

from DmaBufCheck import check


def trace(slot=True, *, fallback=False, vulkan=None):
    rows = []

    def emit(name, **data):
        rows.append(dict(event="g2_" + name, **data))

    def reply(cmd):
        code = {264: 4354, 520: 4358}.get(cmd, 4352)
        extra = {268: dict(blob_size=1048576, blob_mem=2, blob_flags=1, blob_id=0),
                 519: dict(request_bytes=48, submit_bytes=16, ring=0)}
        emit("venus_reply", command=cmd, generation=0, code=code, **extra.get(cmd, {}))

    def mapping(stage, retained=1):
        emit("venus_" + stage, serial=1, success=True, offset=0, bytes=1048576,
             aperture=16777216, host_pointer=32768, monotonic_ns=len(rows), retained=retained)

    emit("vm_started", cpus=2, networks=0, ram_bytes=2147483648)
    emit("venus_driver_ok", device_id=16, capset_id=4, blob_alignment=16384, region_bytes=16777216)
    reply(264)
    rows.append("G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json")
    reply(512)
    reply(268)
    mapping("map_begin")
    mapping("map_callback")
    reply(520)
    reply(514)
    if slot:
        mode, path = (0, "DRMMAP") if fallback else (1, "PRIME_SYNC")
        if fallback:
            rows.append("G2_DMABUF_SLOT_FALLBACK stage=prime_mmap errno=22 mode=0 path=DRMMAP before_write=1")
        emit("app_slot_bound", resource=7, bytes=1048576, type=3)
        rows.append(f"G2_DMABUF_SLOT_SUMMARY completed=200 mode={mode} path={path} resource=7 warmup=20 samples=180 "
                    "fill_p50_ns=10 fill_p95_ns=20 fill_p99_ns=30 rtt_p50_ns=200 rtt_p95_ns=300 rtt_p99_ns=400")
    else:
        reply(519)
        scope = "scope=guest-local host_transfer=not_tested zero_copy=not_tested"
        rows.extend("G2_DMABUF_" + line for line in [
            f"BEGIN {scope} uid=1000 icd=/usr/share/vulkan/icd.d/virtio_icd.json",
            "DRM node=renderD128 driver=virtio_gpu", "PRIME import=1 export=1",
            "UNAVAILABLE path=drm stage=create_dumb_render errno=13",
            "DRM fallback=/dev/dri/card1", "UNAVAILABLE path=drm stage=open_matching_card errno=13",
            "PHASE name=drm exit=0", "DEVICES count=1",
            "GPU index=0 vendor=0x1 device=0x1 type=1 driver=22 api=0x401000 name=Virtio-GPU Venus (Test)",
            "EXT memory_fd=0 dma_buf=0 drm_modifier=0 semaphore_fd=1",
            "SEMAPHORE handle=SYNC_FD query_only=1 import=1 export=1 features=0x3 compatible=0x10",
            *(f"BUFFER handle={h} usage=transfer_src_dst import=0 export=0 dedicated_only=0 "
              "features=0 compatible=0 export_from_imported=0" for h in ("DMA_BUF", "OPAQUE_FD")),
            *(f"SKIP path={p} reason=no_exportable_buffer_or_extension" for p in ("vk_dma_buf", "vk_opaque_fd")),
            "PHASE name=venus exit=0", f"DONE {scope} exit=0"])
    reply(515)
    reply(513)
    mapping("unmap_begin")
    mapping("unmap_callback", 0)
    reply(521)
    closed = dict(native_opens=1, native_closes=1, maps=0, pins=0, resources=0, aliases=0, renderer_closed=True)
    emit("venus_renderer_quiescent", **closed, contexts=0, alias_pending=0, close_result=0, monotonic_ns=len(rows))
    reply(258)
    rows.append("G2_ICD_GUEST_RESULT exit=0")
    if slot:
        extra = {} if vulkan is None else dict(vulkan=vulkan, vulkan_ns_p50_p95_p99=[40, 50, 60] if vulkan else [0]*3)
        for route in ("alias", "copy"):
            alias = route == "alias"
            emit("slot_checked", route=route, frames=90, checked_pixels=20736000, samples_exclude_first=20,
                 explicit_bytes_per_frame=0 if alias else 921600, mode=mode,
                 copy_ns_p50_p95_p99=[0]*3 if alias else [5, 10, 15],
                 to_metal_completion_ns_p50_p95_p99=[100, 110, 120], **extra)
    emit("guest_stopped")
    emit("venus_summary", **closed, actual_live_resets=0, failures=0, gpu_context_fences=0,
         replies=9 if slot else 10, submissions=0 if slot else 1, peak_blob_bytes=1048576)
    return "\n".join(json.dumps(row) if isinstance(row, dict) else row for row in rows)


class DmaBufCheckTests(unittest.TestCase):
    def reject(self, raw, pairs):
        for old, new in pairs:
            with self.subTest(old=old, new=new):
                self.assertIn(old, raw)
                with self.assertRaises(ValueError):
                    check(raw.replace(old, new, 1))

    def test_caps_explicit_negatives(self):
        raw = trace(False)
        result = check(raw)
        self.assertEqual(result["schema"], "caps")
        self.assertTrue(result["drm"]["advertised"]["export"])
        self.assertFalse(result["guest_prime"] or result["buffers"]["vk_dma_buf"]["imported"])
        self.assertEqual(result["drm"]["unavailable"][-1], dict(stage="open_matching_card", errno=13))
        self.assertEqual(result["buffers"]["vk_dma_buf"]["reason"], "no_exportable_buffer_or_extension")
        self.assertEqual(result["host_transfer"], "not_tested")
        absent = raw.replace("G2_DMABUF_DRM fallback=/dev/dri/card1\n", "").replace(
            "open_matching_card errno=13", "open_matching_card errno=2")
        self.assertFalse(check(absent)["guest_prime"])
        self.reject(raw, [("name=drm exit=0", "name=drm exit=1"), ("name=venus", "name=drm"),
                          ("DONE scope", "DONE_BAD scope"), ("uid=1000", "uid=0"), ("driver=22", "driver=1"),
                          ("features=0x3", "features=0"), ("query_only=1", "query_only=0"),
                          ("stage=open_matching_card", "stage=unknown"), ("OPAQUE_FD", "DMA_BUF"),
                          ("SKIP path=vk_dma_buf", "IMPORT path=vk_dma_buf"),
                          ("vk_opaque_fd", "vk_dma_buf"), ("zero_copy=not_tested", "zero_copy=1")])

    def test_guest_prime_requires_a_real_export(self):
        raw = trace(False)
        start = raw.index("G2_DMABUF_UNAVAILABLE")
        end = raw.index("G2_DMABUF_PHASE")
        good = raw[:start] + "\n".join([
            "G2_DMABUF_DUMB pitch=128 bytes=4096",
            "G2_DMABUF_EXPORT path=drm handle=DMA_BUF result=ok",
            "G2_DMABUF_IMPORT path=drm handle=DMA_BUF result=ok",
            "G2_DMABUF_CPU path=drm access=write sync_pair=1",
            "G2_DMABUF_CHECK path=drm pixels=1024 pitch=128 errors=0 word_hash=9193adc5",
            "G2_DMABUF_CPU path=drm access=read sync_pair=1", ""]) + raw[end:]
        result = check(good)
        self.assertTrue(result["guest_prime"] and result["drm"]["pixels_checked"])
        self.assertFalse(result["host_vulkan_buffer"] or result["host_metal_checked"])
        self.reject(good, [("errors=0", "errors=1"), ("9193adc5", "00000000"), ("EXPORT", "SKIP"),
                           ("sync_pair=1", "sync_pair=0")])

    def test_actual_prime_and_fallback(self):
        raw = trace()
        result = check(raw.replace("G2_", "[  1.1] bash[1]: G2_").replace("\n{", "{"))
        self.assertEqual(result["scope"], "log_only")
        self.assertTrue(result["guest_prime"] and result["host_metal_checked"])
        self.assertFalse(result["host_vulkan_buffer"])
        self.assertEqual(result["routes"]["copy"]["frames"], 90)
        self.assertFalse(check(trace(fallback=True))["guest_prime"])
        self.reject(trace(fallback=True), [("before_write=1", "before_write=0"), ("path=DRMMAP", "path=PRIME_SYNC"),
                                           ("prime_mmap", "bad"), ("SLOT_FALLBACK", "SLOT_ERROR")])
        self.reject(raw, [("PRIME_SYNC", "DRMMAP"), ("resource=7", "resource=8"), ("completed=200", "completed=199"),
                          ("warmup=20", "warmup=21"), ("samples=180", "samples=179"), ("fill_p95_ns=20", "fill_p95_ns=9"),
                          ('"mode": 1', '"mode": true'), ('"alias"', '"copy"'), ('"frames": 90', '"frames": 89'),
                          ('"type": 3', '"type": 2'), ('"type": 3', '"type": 3, "mode": 0'),
                          ("20736000", "20735999"), ("921600", "1048576"),
                          ("[0, 0, 0]", "[1, 1, 1]"), ("[5, 10, 15]", "[5, 10, 121]"),
                          ('"mode": 1', '"resource": 8, "mode": 1')])

    def test_vulkan_is_independent_of_guest_prime(self):
        self.assertFalse(check(trace(vulkan=False))["host_vulkan_buffer"])
        raw = trace(vulkan=True, fallback=True)
        result = check(raw)
        self.assertTrue(result["host_vulkan_buffer"])
        self.assertFalse(result["guest_prime"])
        self.reject(raw, [('"vulkan": true', '"vulkan": 1'), ("vulkan_ns", "missing_ns"),
                          ("[40, 50, 60]", "[0, 0, 0]"), ("[40, 50, 60]", "[40, 61, 60]"),
                          ("[40, 50, 60]", "[101, 105, 110]"),
                          ('"vulkan": true, "vulkan_ns_p50_p95_p99": [40, 50, 60]', '"vulkan": false')])
        self.reject(trace(vulkan=False), [('"vulkan": false', '"vulkan": true'),
                    ('"vulkan_ns_p50_p95_p99": [0, 0, 0]', '"vulkan_ns_p50_p95_p99": [1, 2, 3]')])

    def test_close_counts_order_and_gaps(self):
        for slot in (True, False):
            raw = trace(slot)
            self.reject(raw, [("exit=0", "exit=01"), ("g2_guest_stopped", "g2_forced_stop"),
                              ('"failures": 0', '"failures": 0, "serial_gaps": 1'),
                              ("G2_ICD_GUEST_RESULT exit=0", "G2_ICD_GUEST_RESULT exit=1"),
                              ('"pins": 0', '"pins": 1'), ('"failures": 0', '"failures": false'),
                              ('"aliases": 0', '"aliases": 1'), ('"native_closes": 1', '"native_closes": 0'),
                              ('"serial": 1', '"serial": 2'), ('"success": true', '"success": 1'),
                              ('"offset": 0', '"offset": 16384'), ("g2_venus_unmap_begin", "g2_venus_map_begin"),
                              ('"code": 4352', '"code": 4608'), ('"replies": ', '"replies": 0, "replies": '),
                              ("G2_ICD_GUEST_RESULT", "G2_DMABUF_ERROR stage=build\nG2_ICD_GUEST_RESULT")])
            for line in raw.splitlines():
                for edit in ("", line + "\n" + line):
                    with self.subTest(marker=line[:36], duplicate=bool(edit)), self.assertRaises(ValueError):
                        check(raw.replace(line, edit, 1))
            with self.assertRaises(ValueError):
                check(raw.replace('"serial": 1', '"serial": 2'))


if __name__ == "__main__":
    unittest.main()
