import json
import unittest

from Check import STRESS_FRAMES, STRESS_KEYS, WARMUP, combine, expand, measure, tails
from VenusWSICheck import STEP_PROBE

JOB = dict(returncode=0, owned_child_reaped=True, supervisor_failure=None, cleanup_errors=[],
           seconds=38, whole_volume_growth_maximum=4096, growth_limit=256 * 1024**2)


def fixture(*, paced=False, feedback=True, presentation_delay=0.02, hz=60, step_frames=None, cycle=None):
    lines = []

    def event(name, **data):
        lines.append(json.dumps(dict(event="g2_" + name, **data)))

    event("vm_started", cpus=2, ram_bytes=2 * 1024**3, networks=0)
    step = step_frames is not None
    event("present_window", device="test", screen_hz=hz, **({"motion_probe": STEP_PROBE} if step else {}))
    event("venus_driver_ok", device_id=16, capset_id=4, blob_alignment=16384, region_bytes=64 * 1024**2)
    event("present_texture", width=1920, height=1080)
    event("venus_reply", code=4352)
    lines += ["G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
              *["f" * 64 + "  " + b for b in ("g2-pacing.so", "wayland-test", "/usr/bin/vkcube")],
              "Selected GPU 0: Virtio-GPU Venus (Apple M99 Pro), type: IntegratedGpu,", "G2_WL_CONFIGURE ack=1"]
    start = WARMUP / hz + 0.002
    period = 0.1437 * (60 / hz)
    event("input_clock", keys=STRESS_KEYS, interval_s=period, start_s=start)
    transitions = set()
    for key in range(1, STRESS_KEYS + 1):
        ready = start + key * period
        origin = int((ready + 0.00003) * hz)
        transitions.add(origin + (1 if paced else 3))
        event("wayland_key", sequence=key, reserved=True, ready_s=ready, sent_s=ready + 0.00001)
        event("wayland_key_echo", sequence=key, returned_s=ready + 0.00003)
        lines += [f"G2_WL_INPUT key={key} before_ack=1 queued_ns={int(ready * 1e9)}",
                  f"G2_WL_PONG key={key} next_frame={origin+1} dispatch_ns=10000"]
    moving = False
    changes = 0
    frames, trace, raw_rgb = [], [], []
    for n in range(1, STRESS_FRAMES + 1):
        moving ^= n in transitions
        changed, rows = (250, 6) if moving else (0, 0)
        delta = 90000 if n == 1 else 128 if moving else 0
        raw, raw_rows = changed, rows
        if step:
            default = (raw, raw_rows, changed, rows, 600 if moving else delta)
            raw, raw_rows, changed, rows, delta = step_frames.get(n, default)
            raw_rgb.extend((raw, raw_rows))
            if n % 20 == 0 or n == STRESS_FRAMES:
                event("present_commands", end=n, raw_rgb=raw_rgb, encode_gpu_ns=[1, 1] * (len(raw_rgb) // 2))
                raw_rgb = []
        changes += int(bool(raw))
        center = (cycle or {}).get(n, changes)
        event("wayland_metal", sequence=n, center=center, pixel_count=17280, completed_s=n / hz + 0.001,
              changed=changed, changed_rows=rows)
        event("present_drawable", sequence=n, received_s=n / hz,
              presented_time=n / hz + presentation_delay if feedback and n > WARMUP else 0)
        t = int(n * 1e9 / hz)
        trace.append(f"{n}:{t-1500}:{t-1000}:{t-100}:{t+100 if paced else 0}")
        frames.append(f"{n-1}:7680:1:90000:{center:08x}:{t}:{center}:50000:{delta}")
    lines += ["G2_PCS " + " ".join(trace[i:i+6]) for i in range(0, len(trace), 6)]
    lines += [f"G2_PACE_END frames={STRESS_FRAMES} paced={int(paced)}", "G2_WLS_SIZE 1920 1080"]
    lines += ["G2_WLS " + " ".join(frames[i:i+6]) for i in range(0, len(frames), 6)]
    lines += [f"G2_WL_RESULT status=0 frames={STRESS_FRAMES} changes={changes}", "G2_ICD_GUEST_RESULT exit=0"]
    event("present_disconnected", reason="eof", frames=STRESS_FRAMES)
    drained = dict(renderer_closed=True, resources=0, maps=0, pins=0, aliases=0)
    event("venus_renderer_quiescent", **drained, contexts=0, alias_pending=0, close_result=0)
    event("guest_stopped")
    event("venus_summary", **drained, replies=1, native_opens=1, native_closes=1, failures=0,
          gpu_context_fences=STRESS_FRAMES, peak_blob_bytes=50 * 1024**2)
    return "\n".join(lines)


class SustainedTests(unittest.TestCase):
    def test_step_probe_requires_two_independent_motion_signals(self):
        # 75 Hz fixture: first motion at 17, stop at 26, next start at 35.
        excursion = (80, 5, 0, 0, 0)
        report, series = measure(fixture(paced=True, hz=75, step_frames={
            27: (23, 4, 2, 1, 0), 28: excursion, 29: (10, 4, 5, 2, 2)}), JOB, True)
        self.assertEqual((report["step_only_frames"], report["color_only_frames"]), (1, 2))
        self.assertEqual(len(series["key_ready_to_present"]), 160)
        for n, observation in [
                (17, (250, 6, 250, 6, 0)), (17, (250, 6, 250, 6, 20)),
                (17, (250, 6, 20, 5, 600)), (17, (250, 6, 250, 3, 600)),
                (26, excursion), (28, (80, 5, 1, 1, 0)), (28, (80, 5, 0, 0, 2)), (28, (80, 3, 0, 0, 0)),
                (28, (136, 5, 0, 0, 0)), (28, (23, 4, 2, 1, 2)),
                (28, (10, 4, 5, 2, 600)), (28, (250, 6, 250, 6, 600)),
                (28, (3, 4, 0, 0, 0)), (28, (3, 1, 2, 2, 0))]:
            with self.subTest(n=n, observation=observation), self.assertRaises(ValueError):
                measure(fixture(paced=True, hz=75, step_frames={n: observation}), JOB, True)
        # Trace can have older frames in flight when the next key is due.
        # Do not explain away a raw motion edge in that interval as drift.
        measure(fixture(hz=75, step_frames={}), JOB, False)
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            measure(fixture(hz=75, step_frames={17: excursion}), JOB, False)

    def test_alternating_one_code_at_stop_needs_both_hashes_and_zero_contour(self):
        observed = {i: (222, 7, 0, 0, 0) for i in range(26, 34)}
        cycle = {i: (10 if i % 2 == 0 else 9) for i in observed}
        cycle[34] = cycle[33]
        raw = fixture(paced=True, hz=75, step_frames=observed, cycle=cycle)
        report, series = measure(raw, JOB, True)
        self.assertEqual(report["alternating_frames"], 8)
        self.assertEqual(len(series["key_ready_to_present"]), 160)
        for broken in [raw.replace("25:7680:1:90000:0000000a:", "25:7680:1:90000:abcd1234:"),
                       fixture(paced=True, hz=75, step_frames={**observed, 26: (222, 7, 0, 0, 2)}, cycle=cycle),
                       fixture(paced=True, hz=75, step_frames=observed, cycle={**cycle, 26: 73}),
                       fixture(paced=True, hz=75, step_frames={**observed, 26: (222, 7, 1, 1, 0)}, cycle=cycle)]:
            with self.assertRaises(ValueError):
                measure(broken, JOB, True)

    def test_step_probe_rejects_lost_samples_and_wrong_guest_epoch(self):
        raw = fixture(paced=True, hz=75, step_frames={})
        for old, new in [
                ('"raw_rgb":', '"missing":'), ('"end": 20,', '"end": 21,'),
                ('"motion_probe":', '"other":'), (STEP_PROBE, "unknown"),
                ('"raw_rgb": [0, 0, 0, 0,', '"raw_rgb": [0, 0, 1, 1,'),
                ("16:7680:1:90000:00000001:", "16:7680:1:90000:00000000:"),
                ("next_frame=17 ", "next_frame=18 "), ("dispatch_ns=10000", "dispatch_ns=20000000"),
                ("G2_WL_PONG key=1 ", "G2_WL_PONG key=2 ")]:
            bad = raw.replace(old, new, 1)
            self.assertNotEqual(raw, bad)
            with self.subTest(old=old), self.assertRaises(ValueError):
                measure(bad, JOB, True)
        with self.assertRaisesRegex(ValueError, "incomplete raw RGB"):
            measure("\n".join(line for line in raw.splitlines() if '"end": 1449,' not in line), JOB, True)
        # An omitted response, even with all 160 pongs, cannot be credited to
        # a late but otherwise perfect motion frame on the paced path.
        with self.assertRaisesRegex(ValueError, "Guest dispatch"):
            measure(fixture(paced=True, hz=75, step_frames={17: (0, 0, 0, 0, 0)}), JOB, True)

    def test_display_rate_controls_full_input_trace(self):
        for hz in [60, 75, 120, 144]:
            data, samples = measure(fixture(paced=True, hz=hz), JOB, True)
            self.assertEqual(data["screen_hz"], hz)
            self.assertEqual(len(samples["key_ready_to_present"]), STRESS_KEYS)
            self.assertEqual(data["tails"]["receipt_interval_ms"]["rate_hz"], hz)
        with self.assertRaises(ValueError):
            measure(fixture(hz=75).replace('"screen_hz": 75', '"screen_hz": 60'), JOB, False)

    def test_pools_raw_samples_and_excludes_boot_gaps(self):
        for feedback in (True, False):
            runs = {letter: measure(fixture(paced=letter == "p", feedback=feedback), JOB, letter == "p")
                    for letter in "ap"}
            blocks = []
            for i, arm in enumerate("appa"):
                meta, series = runs[arm]
                blocks.append((dict(meta, name=i, clone=i, namespace=i, log_sha256=i, renderer="test",
                                    runtime_sha256="same", started=100*i, finished=100*i+39), series))
            result = combine(blocks)
            self.assertEqual(result["accepted"], feedback)
            self.assertEqual(result["steady_receipt_span_s"], 96)
            arms = result["timings"] or result["transport_only"]
            for data in arms.values():
                self.assertEqual(data["key_ready_to_changed_frame_ms"]["n"], 320)
                self.assertEqual(data["receipt_interval_ms"]["n"], 2880)
                self.assertEqual(data["present_interval_ms"] is not None, feedback)
                self.assertEqual(data["key_ready_to_present_ms"] is not None, feedback)
            if feedback:
                self.assertEqual(arms["paced"]["present_interval_ms"]["rate_hz"], 60)
                self.assertGreater(arms["trace"]["key_ready_to_present_ms"]["p99"],
                                   arms["paced"]["key_ready_to_present_ms"]["p99"])
            for change in (dict(renderer="other"), dict(runtime_sha256="other"), dict(clone=1),
                           dict(display_feedback=not feedback), dict(finished=110), dict(arm="p")):
                with self.subTest(change=change), self.assertRaises(ValueError):
                    combine([(blocks[0][0] | change, blocks[0][1]), *blocks[1:]])

    def test_rejects_lost_or_mixed_records(self):
        raw = fixture()
        for changed in (raw.replace("G2_WLS 0:", "G2_WLS 1:"), raw.replace("G2_PCS 1:", "G2_PCS 0:"),
                        raw.replace("G2_PCS ", "", 1), raw + "\nG2_WL_ACK sequence=1",
                        raw.replace("1920 1080", "1280 720"), raw.replace("00000000:", "zzzzzzzz:", 1)):
            with self.assertRaises(ValueError):
                expand(changed)

    def test_rejects_partial_display_feedback_overlap_and_other_failures(self):
        raw = fixture(feedback=False)
        for old, new in [('"presented_time": 0}', '"presented_time": 1}'),
                         ('"screen_hz": 60', '"screen_hz": 75'), ('"keys": 160', '"keys": 32'),
                         ('"interval_s": 0.1437', '"interval_s": 0.0397'), ("paced=0", "paced=1"),
                         ("G2_WL_INPUT key=1 ", "G2_WL_INPUT key=2 "), ('"pins": 0', '"pins": 1'),
                         ('"networks": 0', '"networks": 1'), ('"changed_rows": 6', '"changed_rows": 2')]:
            changed = raw.replace(old, new, WARMUP + 1 if "presented_time" in old else 1)
            self.assertNotEqual(changed, raw)
            with self.subTest(old=old), self.assertRaises(ValueError):
                measure(changed, JOB, False)
        with self.assertRaisesRegex(ValueError, "overlapping"):
            measure(fixture(presentation_delay=0.15), JOB, False)

    def test_failing_reply_precedes_incomplete_frame_record(self):
        reply = json.dumps(dict(event="g2_venus_reply", code=4608, command=268, blob_size=8388608))
        lost = json.dumps(dict(event="g2_present_disconnected", reason="overlapping timed stimuli"))
        with self.assertRaisesRegex(ValueError, "command=268 code=4608 bytes=8388608"):
            measure(reply + "\n" + lost, JOB, False)
        with self.assertRaisesRegex(ValueError, "overlapping timed stimuli"):
            measure(lost + "\n" + reply, JOB, False)

    def test_only_live_transport_pools_qualify_for_rollover_headroom(self):
        from VenusWSICheck import pool_rollover
        raw = fixture(feedback=False).replace(str(50 * 1024**2), str(57 * 1024**2))
        with self.assertRaisesRegex(ValueError, "bounded backing"):
            measure(raw, JOB, False)
        pool = dict(event="g2_venus_reply", command=268, code=4352, blob_size=8388608,
                    blob_id=0, blob_flags=1, blob_mem=2)
        first = dict(event="g2_venus_map_callback", success=True, bytes=8388608, serial=4)
        second = dict(first, serial=12)
        self.assertTrue(pool_rollover([pool, first, pool, second]))
        self.assertFalse(pool_rollover([pool, first, dict(pool, blob_id=1), second]))
        self.assertFalse(pool_rollover([pool, first, pool, first]))
        retired = dict(first, event="g2_venus_unmap_callback")
        self.assertFalse(pool_rollover([pool, first, retired, pool, second]))

    def test_color_only_drift_requires_an_unchanged_full_silhouette(self):
        raw = fixture(feedback=False)
        mark = '"changed": 0, "changed_rows": 0'
        revised = raw.replace(mark, '"changed": 21, "changed_rows": 3')
        report, _ = measure(revised, JOB, False)
        self.assertGreater(report["color_only_frames"], 0)
        altered = revised.replace(":50000:0", ":50000:2")
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            measure(altered, JOB, False)

    def test_contour_is_not_a_net_area_difference(self):
        raw = fixture(feedback=False)
        def with_delta(n):
            return raw.replace(":50000:0", f":50000:{n}")
        measure(with_delta(20), JOB, False)
        for n, error in [(21, "silhouette"), (2026, "ambiguous")]:
            with self.subTest(n=n), self.assertRaisesRegex(ValueError, error):
                measure(with_delta(n), JOB, False)
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            measure(raw.replace(":50000:128", ":50000:0"), JOB, False)

    def test_exposes_p99_and_single_frame_outlier_separately(self):
        metrics = tails({"commit_interval": [16e6]*99 + [60e6]})["commit_interval_ms"]
        self.assertEqual((metrics["p99"], metrics["max"], metrics["over_25ms"]), (16, 60, 1))


if __name__ == "__main__":
    unittest.main()
