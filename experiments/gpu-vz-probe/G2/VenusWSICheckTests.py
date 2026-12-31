import json
import unittest

from Paths import brew_prefix
from VenusGraphicsReceipt import renderer_name
from VenusWSICheck import (APERTURE, BRIDGE_FRAMES, FRAMES, assess, channel_metrics,
                           display_feedback, key_metrics, pacing_metrics)


def event(name, **fields):
    return json.dumps({"event": name, **fields})


class WSICheckTests(unittest.TestCase):
    def setUp(self):
        self.job = {"returncode": 0, "owned_child_reaped": True, "supervisor_failure": None,
                    "cleanup_errors": [], "seconds": 15, "whole_volume_growth_maximum": 4096,
                    "growth_limit": 256 * 1024**2}
        drained = dict(resources=0, maps=0, pins=0, aliases=0, renderer_closed=True)
        self.log = "\n".join([
            event("g2_vm_started", cpus=2, ram_bytes=2 * 1024**3, networks=0),
            event("g2_venus_driver_ok", device_id=16, capset_id=4, blob_alignment=16384, region_bytes=APERTURE),
            "G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
            "G2_WSI_SURFACE headless",
            "G2_WSI_DEVICE vendor=4203 type=1 driver_id=22",
            "G2_WSI_SWAPCHAIN images=4 width=64 height=64",
            *(f"G2_WSI_FRAME frame={frame} image={frame % 4}" for frame in range(1, FRAMES + 1)),
            "G2_WSI_PASS frames=8" + event("g2_venus_reply", code=4352),
            "G2_ICD_GUEST_RESULT exit=0",
            event("g2_venus_renderer_quiescent", **drained, contexts=0, alias_pending=0, close_result=0),
            event("g2_guest_stopped"),
            event("g2_venus_summary", **drained, replies=1, native_opens=1, native_closes=1,
                  failures=0, gpu_context_fences=18, peak_blob_bytes=9 * 1024**2),
        ])

    def test_accepts_only_headless_scope(self):
        result = assess(self.log, self.job)
        self.assertTrue(result["accepted"], result["errors"])
        self.assertFalse(result["wayland_wsi"])
        self.assertFalse(result["physical_display"])

    def test_rejects_cpu_device_and_window_lab(self):
        self.assertFalse(assess(self.log.replace("type=1", "type=4"), self.job)["accepted"])
        self.assertFalse(assess(self.log + "\n" + event("g2_present_window"), self.job)["accepted"])

    def test_real_client_requires_changing_pixels_and_successful_guest_exit(self):
        raw = self.log[:self.log.index("G2_WSI_SURFACE")] + "\n".join([
            "f" * 64 + "  /usr/bin/vkcube",
            "Selected GPU 0: Virtio-GPU Venus (Apple M99 Pro), type: IntegratedGpu,",
            "G2_WL_CONFIGURE ack=1",
            *(f"G2_WL_FRAME index={i} width=1280 height=720 stride=5120 format=1 "
              f"non_background=10000 rgb={i:08x}" for i in range(FRAMES)),
            "G2_WL_RESULT status=0 frames=8 changes=7",
            self.log[self.log.index('{"event": "g2_venus_reply"'):],
        ])
        raw = raw.replace(str(APERTURE), str(2 * APERTURE))
        def verify(log):
            return assess(log, self.job, wayland_extent=(1280, 720))
        result = verify(raw)
        self.assertTrue(result["accepted"], result["errors"])
        self.assertTrue(result["wayland_wsi"])
        self.assertFalse(result["headless"] or result["physical_display"])
        for invalid in (raw.replace("00000007", "00000006"), raw.replace("width=1280", "width=640"),
                        raw.replace("stride=5120", "stride=2560"), raw.replace("index=5", "index=6"),
                        raw.replace("exit=0", "exit=1"), raw.replace("status=0", "status=139"),
                        raw.replace("type: IntegratedGpu", "type: Cpu"), raw.replace("ack=1", "ack=0"),
                        raw.replace("non_background=10000", "non_background=0"),
                        raw.replace('"peak_blob_bytes": 9437184', '"peak_blob_bytes": 26000000')):
            self.assertNotEqual(invalid, raw)
            self.assertFalse(verify(invalid)["accepted"])
        self.assertFalse(assess(raw, self.job)["accepted"])

    def test_rejects_missing_duplicate_out_of_range_and_reordered_frames(self):
        first, second = "G2_WSI_FRAME frame=1 image=1", "G2_WSI_FRAME frame=2 image=2"
        for changed in (self.log.replace(first, ""), self.log.replace(first, second),
                        self.log.replace(first, first[:-1] + "4"),
                        self.log.replace(first + "\n" + second, second + "\n" + first)):
            self.assertFalse(assess(changed, self.job)["accepted"])

    def test_only_uniformly_absent_display_feedback_allows_transport_only(self):
        def check(a, b, arrival=2):
            return display_feedback([dict(received_s=1, presented_time=a),
                                     dict(received_s=arrival, presented_time=b)])
        self.assertTrue(check(1.5, 2.5))
        self.assertFalse(check(0, 0))
        for args in [(0, 2.5), (1.5, 0), (3, 2.5), (1.5, 2), (1.5, float("inf")),
                     (float("nan"), 2.5), (0, 0, 1), (0, 0, float("nan"))]:
            with self.subTest(args=args), self.assertRaises(ValueError):
                check(*args)

    def test_input_requires_independent_motion_feedback_and_counts_wait(self):
        ids = [n for n in range(9, 121) if n % 11]
        keys = [dict(sequence=n, reserved=True, ready_s=n + 0.1, sent_s=n + 0.2) for n in ids]
        pongs = [(n, n + 2, 5000) for n in ids]
        drawable = [dict(received_s=n, presented_time=n + 0.8) for n in range(1, BRIDGE_FRAMES + 1)]
        moving = False
        area, metal = [], []
        for n in range(1, BRIDGE_FRAMES + 1):
            if n - 3 in ids:
                moving = not moving
            metal.append({"changed": 14 if moving else 0})
            area.append((area[-1] if area else 2000) + (100 if moving else 1))
        result = key_metrics(keys, pongs, area, metal, drawable, True)
        self.assertEqual(result["response_frame_gaps"], [3])
        self.assertEqual(result["key_samples"], 102)
        self.assertEqual(result["key_ready_to_present_ms"]["p95"], 3700)
        self.assertEqual(result["key_send_to_present_ms"]["p95"], 3600)
        for invalid in (keys[:-1], keys[::-1], keys[:1] + keys[:-1], [keys[0] | {"sent_s": 0}] + keys[1:]):
            with self.assertRaises(ValueError):
                key_metrics(invalid, pongs, area, metal, drawable, True)
        for invalid in (pongs[::-1], pongs[:-1], [(9, 14, 100)] + pongs[1:]):
            with self.assertRaises(ValueError):
                key_metrics(keys, invalid, area, metal, drawable, True)
        with self.assertRaises(ValueError):
            key_metrics(keys, pongs, [2000] * BRIDGE_FRAMES, metal, drawable, True)
        with self.assertRaises(ValueError):
            key_metrics(keys, pongs, area, [{"changed": 0}] * BRIDGE_FRAMES, drawable, True)
        drawable[11]["presented_time"] = 0
        with self.assertRaises(ValueError):
            key_metrics(keys, pongs, area, metal, drawable, True)
        partial = key_metrics(keys, pongs, area, metal, drawable, True, display_feedback=False)
        self.assertIsNone(partial["key_ready_to_present_ms"])
        self.assertIsNone(partial["key_send_to_present_ms"])
        self.assertEqual(partial["key_ready_to_changed_frame_ms"]["p50"], 2900)

    def test_channel_requires_an_ordered_echo_and_seat_receipt(self):
        keys = [dict(sequence=i, sent_s=i) for i in (9, 10)]
        echoes = [dict(sequence=i, returned_s=i + 0.001) for i in (9, 10)]
        seat = [(9, 1), (10, 0)]
        result = channel_metrics(keys, echoes, seat)
        self.assertEqual(result["before_ack"], 1)
        self.assertEqual(result["input_rtt_ms"]["p95"], 1.0)
        for invalid in (echoes[:-1], echoes[::-1], echoes[:1] * 2,
                        echoes[:1] + [dict(sequence=10, returned_s=9)]):
            with self.assertRaises(ValueError):
                channel_metrics(keys, invalid, seat)
        for invalid in (seat[::-1], seat[:1], seat[:1] * 2, [(9, 2), (10, 0)]):
            with self.assertRaises(ValueError):
                channel_metrics(keys, echoes, invalid)

    def test_timed_motion_uses_real_pixels_and_keeps_metal_separate(self):
        clock = {"keys": 32, "start_s": 0.081, "interval_s": 0.024}
        deadlines = [81 + n * 24 for n in range(1, 33)]
        keys = [dict(sequence=n, reserved=True, ready_s=t / 1000, sent_s=t / 1000 + 0.0002)
                for n, t in enumerate(deadlines, 1)]
        # Synthetic 100 Hz returns. Each change occurs on the next frame.
        visible = [t // 10 + 1 for t in deadlines]
        pongs = [(n, v, 5000) for n, v in enumerate(visible, 1)]
        area, metal, returned = [], [], []
        moving = False
        for n in range(1, BRIDGE_FRAMES + 1):
            moving ^= n in visible
            area.append(2000)
            metal.append(dict(changed=200 if moving else 2, changed_rows=6 if moving else 1,
                              pixel_count=17280, completed_s=n / 100 + 0.001))
            returned.append(dict(received_s=n / 100, presented_time=0))

        def check():
            return key_metrics(keys, pongs, area, metal, returned, True, display_feedback=False, clock=clock)

        result = check()
        self.assertEqual(result["key_samples"], 32)
        self.assertIsNone(result["key_ready_to_present_ms"])
        self.assertAlmostEqual(result["receive_to_metal_callback_ms"]["p50"], 1)
        self.assertEqual(result["response_frame_gaps"], [1])
        for row, field, invalid in ((keys[0], "ready_s", 0.104), (metal[15], "completed_s", 0.14),
                                    (metal[24], "changed", 40), (metal[10], "changed_rows", 1)):
            before, row[field] = row[field], invalid
            with self.assertRaises(ValueError):
                check()
            row[field] = before

    def test_no_implicit_driver_fallback(self):
        path = "/lab/libkosmickrisp_icd.json"
        marker = "G2_VKR_PROVIDER driver_id=28 import=host_allocation"
        kk = {"VK_DRIVER_FILES": path}
        mvk = {"DYLD_LIBRARY_PATH": str(brew_prefix() / "opt/molten-vk/lib")}
        self.assertEqual(renderer_name(mvk, "", {}), "MoltenVK")
        self.assertEqual(renderer_name(kk, marker, {path: "sha"}), "KosmicKrisp")
        for env, raw, binding in [(mvk, marker, {}), (kk, "", {path: "sha"}),
                                  (kk, marker, {}), (kk | mvk, marker, {path: "sha"})]:
            with self.assertRaises(ValueError):
                renderer_name(env, raw, binding)

    def test_pacer_validates_callback_order_and_queue_depth(self):
        trace = "\n".join(["a" * 64 + "  g2-pacing.so", "G2_PACE_END frames=3 paced=1",
                           "G2_WL_INPUT key=1 queued_ns=19",
                           "G2_WL_INPUT key=2 queued_ns=21"] +
                          [f"G2_WL_FRAME index={n-1} commit_ns={n}6\n"
                           f"G2_PACE index={n} start={n}0 submit={n}1 returned={n}4 done={n}7"
                           for n in range(1, 4)])
        def parse(raw, paced=True):
            return pacing_metrics(raw, paced, count=3, warmup=1)
        self.assertEqual(parse(trace)["started_not_committed"], {"0": 1, "1": 1})
        for invalid in (trace.replace("done=17", "done=15"), trace.replace("done=27", "done=31"),
                        trace.replace("index=3", "index=2"), trace.replace("queued_ns=19", "queued_ns=22"),
                        trace.replace("paced=1", "paced=0"), trace.replace("commit_ns=16", "commit_ns=8")):
            with self.assertRaises(ValueError):
                parse(invalid)

    def test_rejects_cleanup_debt_and_missing_gpu_receipts(self):
        for changed in (self.log.replace('"pins": 0', '"pins": 1'),
                        self.log.replace('"code": 4352', '"code": 4608'),
                        self.log.replace('"gpu_context_fences": 18', '"gpu_context_fences": 0')):
            self.assertFalse(assess(changed, self.job)["accepted"])
        self.assertFalse(assess(self.log, self.job | {"owned_child_reaped": False})["accepted"])


if __name__ == "__main__":
    unittest.main()
