import unittest
from unittest.mock import patch

import Latency
from Check import STRESS_FRAMES, STRESS_KEYS, WARMUP, host_events, measure, tails
from Stress.CheckTests import JOB, fixture


class LatencyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        raw = fixture(paced=True, hz=75)
        cls.events = host_events(raw)
        _, cls.series = measure(raw, JOB, True)
        # Distinct counters expose off-by-one and warmup indexing errors.
        cls.series["encode"] = list(range(WARMUP + 1, STRESS_FRAMES + 1))
        cls.series["command_gpu_including_validation"] = [10000 + n for n in cls.series["encode"]]

    def test_first_matching_frame_including_stops(self):
        spans = Latency.segments(self.events, self.series)
        keys = [e for e in self.events if e["event"] == "g2_wayland_key"]
        frames = [int((k["ready_s"] + 0.00003) * 75) + 1 for k in keys]
        self.assertEqual(spans["matched_encode"], frames)
        self.assertEqual(spans["matched_command_gpu_including_validation"], [10000 + n for n in frames])
        self.assertTrue(all(len(samples) == STRESS_KEYS for samples in spans.values()))
        self.assertEqual(spans["send_to_changed_frame"],
                         [(n / 75 - k["sent_s"]) * 1e9 for n, k in zip(frames, keys)])
        self.assertNotIn("guest_key_to_pong", spans)

    def test_raw_only_excursion_never_supplies_latency(self):
        raw = fixture(paced=True, hz=75, step_frames={28: (80, 5, 0, 0, 0)})
        events = host_events(raw)
        _, series = measure(raw, JOB, True)
        series.update({name: self.series[name] for name in ("encode", "command_gpu_including_validation")})
        self.assertEqual(Latency.segments(events, series), Latency.segments(self.events, self.series))
        batch = next(e for e in events if e.get("end") == 40)
        batch["raw_rgb"][14:16] = [136, 5]
        with self.assertRaisesRegex(ValueError, "ambiguous raw RGB"):
            Latency.segments(events, series)

    def test_differences_before_percentiles(self):
        events = [e.copy() for e in self.events]
        series = self.series.copy()
        series["key_ready_to_present"] = []
        draw = [e for e in events if e["event"] == "g2_present_drawable"]
        keys = [e for e in events if e["event"] == "g2_wayland_key"]
        for k, delta in zip(keys, series["key_ready_to_changed_frame"], strict=True):
            d = draw[round((k["ready_s"] + delta / 1e9) * 75) - 1]
            d["presented_time"] = d["received_s"] + (0.024 if delta < 7e6 else 0.016)
            series["key_ready_to_present"].append((d["presented_time"] - k["ready_s"]) * 1e9)
        data = tails(Latency.segments(events, series))
        self.assertEqual(data["changed_frame_to_present_ms"]["p95"], 24)
        self.assertEqual(data["metal_callback_to_present_ms"]["p99"], 23)
        self.assertNotAlmostEqual(data["key_ready_to_present_ms"]["p95"] -
                                  data["key_ready_to_changed_frame_ms"]["p95"], 24)

    def test_bad_or_misaligned_rows_fail_closed(self):
        for name, change in (("wayland_key", {"sequence": 2}), ("wayland_key", {"sent_s": float("nan")}),
                             ("wayland_metal", {"completed_s": float("inf")}),
                             ("wayland_metal", {"changed": 250, "changed_rows": 6}),
                             ("present_drawable", {"sequence": WARMUP}),
                             ("present_drawable", {"presented_time": 0}),
                             ("present_drawable", {"presented_time": (WARMUP + 1) / 75 + 0.0005})):
            idx = next(i for i, e in enumerate(self.events) if e["event"] == "g2_" + name
                       and e["sequence"] == (1 if name == "wayland_key" else WARMUP + 1))
            events = self.events.copy()
            events[idx] = events[idx] | change
            with self.subTest(name=name, change=change), self.assertRaises(ValueError):
                Latency.segments(events, self.series)
        for name, values in (("encode", self.series["encode"][:-1]),
                             ("command_gpu_including_validation", [2000000] * len(self.series["encode"])),
                             ("key_ready_to_present", self.series["key_ready_to_present"][::-1])):
            with self.subTest(name=name), self.assertRaises(ValueError):
                Latency.segments(self.events, self.series | {name: values})

    def test_no_transport_only_fallback(self):
        with patch.object(Latency.Presenter, "read", return_value=({"display_feedback": False}, {})):
            with self.assertRaisesRegex(ValueError, "drawable feedback"):
                Latency.read("p034")


if __name__ == "__main__":
    unittest.main()
