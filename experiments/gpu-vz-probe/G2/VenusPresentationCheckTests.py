import unittest

from VenusPresentationCheck import BENCH_FRAMES, BLOCK, percentiles, timings


def fixture(*, latency=True, reverse=False):
    host, lines = [], []
    challenge, due = 0, 100.013
    for i in range(BENCH_FRAMES):
        middle = i // BLOCK in (1, 2)
        ready = i > 0 and latency and (middle != reverse)
        period = 13000000 if latency or middle else 43000000
        lines.append(f"G2_TIMING {i+1} 10000 90000 12900000 {period}")
        sample = 100 + 0.013 * i
        event = 0
        if i and sample >= due:
            challenge = (challenge + 1) % 4
            event = due
            due += 0.0275
        host.append(dict(sequence=i+1, ring0_ns=200, ring1_ns=800, gpu_ns=400,
                         main_turn_ns=400, composite_ns=4000,
                         drawable_wait_ns=0 if ready else 1000, pre_wait_ns=1000 if ready else 0,
                         sampled_s=sample if i else 0, scheduled_s=event, challenge=challenge,
                         returned_s=sample + 0.001, presented_s=sample + (0.025 if ready else 0.038)))
    lines.append("G2_TIMING_PASS width=1280 height=720 frames=600 corners=2400")
    if latency:
        lines.append("G2_LATENCY_PASS challenge_bits=2")
    return "\n".join(lines), host


class PresentationTests(unittest.TestCase):
    def test_host_time_is_measured_including_wait_before_sample(self):
        for reverse in (False, True):
            raw, host = fixture(reverse=reverse)
            host[-1]["presented_s"] = 0  # trailing callback outside both arms
            data = timings(raw, host, latency=True, reverse=reverse)
            for name, sample_ms in (("early_sample", 38), ("ready_sample", 25)):
                arm = data[name]
                self.assertEqual(arm["samples"], 260)
                self.assertEqual(arm["valid_present_pairs"], 258)
                self.assertEqual(arm["sample_to_present_ms"]["p95"], sample_ms)
                self.assertGreater(arm["event_to_present_ms"]["p95"], sample_ms)
            with self.assertRaises(ValueError):
                timings(raw, host, latency=True, reverse=not reverse)

    def test_rejects_noncausal_or_missing_feedback_and_writes(self):
        for key, value in (("returned_s", 0), ("presented_s", 0), ("presented_s", float("nan")),
                           ("presented_s", 1), ("pre_wait_ns", 0), ("sequence", 500),
                           ("scheduled_s", 0.25), ("ring0_ns", -1), ("main_turn_ns", None)):
            with self.subTest(field=key, value=value):
                raw, host = fixture()
                host[200][key] = value
                with self.assertRaises(ValueError):
                    timings(raw, host, latency=True)

    def test_rejects_stale_challenge_or_skipped_event(self):
        for field in ("challenge", "scheduled_s"):
            raw, host = fixture()
            host[1][field] = 0
            with self.assertRaises(ValueError):
                timings(raw, host, latency=True)

    def test_missing_present_does_not_become_fps(self):
        raw, host = fixture(latency=False)
        host[150 + 100]["presented_s"] = 0
        data = timings(raw, host)
        self.assertEqual(data["paced"]["ack_interval_ms"]["p50"], 43)
        self.assertNotIn("presents_per_second", data["vsync_only"])
        self.assertEqual(data["vsync_only"]["valid_present_pairs"], 266)
        with self.assertRaises(ValueError):
            timings(raw.replace("43000000", "13000000"), host)

    def test_native_control_and_sample_integrity(self):
        raw, _ = fixture(latency=False)
        raw += "\nG2_GRAPHICS_DEVICE vendor=4203 type=1 driver_id=14 name=Apple M99 Pro"
        self.assertEqual(timings(raw)["native"]["samples"], 540)
        kk = raw.replace("driver_id=14", "driver_id=28")
        self.assertEqual(timings(kk, native_kk=True)["native"]["samples"], 540)
        with self.assertRaises(ValueError):
            timings(kk)
        with self.assertRaises(ValueError):
            timings(raw, native_kk=True)
        self.assertEqual(percentiles([1_000_000, 2_000_000])["p50"], 1)
        for invalid in (raw.replace("driver_id=14", "driver_id=22"), raw.replace("type=1", "type=4"),
                        raw.replace("G2_TIMING 43 ", "G2_TIMING 42 "), raw.split("\n", 1)[1],
                        raw.replace("90000", "50000000")):
            with self.assertRaises(ValueError):
                timings(invalid)


if __name__ == "__main__":
    unittest.main()
