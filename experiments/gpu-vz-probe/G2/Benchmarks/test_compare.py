"""Synthetic statistics tests and read-only regression checks for the retained G2 logs."""
import json
import unittest
from unittest.mock import Mock

import Compare as c
import Saved


def series(run, boundary="display", clock="test clock", **changes):
    data = dict(run=run, backend="fixture", controls=dict.fromkeys(c.CONTROLS, "fixed"),
                boundary=boundary, clock=clock, intervals_ns=[10_000_000, 30_000_000])
    data.update(changes)
    file = Mock()
    file.read_bytes.return_value = json.dumps(data).encode()
    return c.load_series(file)


class Statistics(unittest.TestCase):
    def test_nearest_rank_and_elapsed_fps(self):
        out = c.summarize(series("a"))["intervals"]["display"]
        self.assertEqual(out["interval_ms"], dict(n=2, mean=20, p50=10, p95=30, p99=30))
        self.assertEqual(out["rate"]["unit"], "FPS")
        self.assertEqual(out["rate"]["average"], 50)
        self.assertIsNone(out["rate"]["low_1pct"]["value"])

    def test_lows_use_slowest_whole_tail_not_percentile(self):
        for minimum, key in ((100, "low_1pct"), (1000, "low_0_1pct")):
            def low(n):
                samples = [40_000_000, 10_000_000] + [1_000_000] * (n - 2)
                return c.cadence("display", "test", samples)["rate"][key]
            self.assertIsNone(low(minimum - 1)["value"])
            self.assertEqual(low(minimum)["value"], 25)
            self.assertEqual(low(2 * minimum + 1), dict(tail_n=2, minimum_n=minimum, value=40))

    def test_bad_samples(self):
        for bad in ([], [True], [0], [-1], ["1"], [float("nan")], [float("inf")]):
            with self.assertRaises(ValueError):
                c.summarize(series("bad", intervals_ns=bad))

    def test_controls_and_clocks(self):
        a, b = series("a"), series("b", backend="another")
        self.assertTrue(c.group("matched", [a, b])["comparisons"][0]["comparable"])
        for other in (series("c", "serial_period"), series("d", clock=None), series("e", clock="other"),
                      series("f", controls={}), series("g", controls={**a["controls"], "quality": "low"})):
            diff = c.group("mismatch", [a, other])["comparisons"][0]
            self.assertFalse(diff["comparable"])
            self.assertTrue(diff["reasons"])
            self.assertNotIn("candidate_minus_reference_ms", diff)
        with self.assertRaises(ValueError):
            c.group("duplicate", [a, a])

    def test_telemetry(self):
        gpu = {"gpu_time_ms": dict(clock="device", values=[0, 4])}
        t = c.summarize(series("a", telemetry=gpu))["telemetry"]
        self.assertEqual(t["gpu_time_ms"]["mean"], 2)
        self.assertIsNone(t["power_w"])
        with self.assertRaises(ValueError):
            series("b", telemetry={"gpu_time_ms": dict(clock=None, values=[1])})


class Replay(unittest.TestCase):
    def test_invalid_ids_never_fall_back_to_live_checks(self):
        for fn, args in ((Saved.venus, "../"), (Saved.wsi, "a1"), (Saved.wine, "pair-../"),
                         (Saved.stress, ["a001/"])):
            with self.assertRaises(ValueError):
                list(fn(args))

    @unittest.skipUnless((Saved.ROOT / "evidence/run022.log").exists(), "no sealed ABBA logs")
    def test_steady_only(self):
        runs = c.group("stress", Saved.stress(["p019", "a020", "a021", "p022"]))["runs"]
        for row in runs:
            self.assertIsNone(row["intervals"]["display"])
            recv = row["intervals"]["host_receipt"]
            self.assertEqual(recv["interval_ms"]["n"], 2880)
            self.assertEqual(recv["rate"]["unit"], "receipts/s")
            self.assertEqual(recv["rate"]["low_0_1pct"]["tail_n"], 2)
            self.assertEqual(row["telemetry"]["key_ready_to_changed_frame_ms"]["n"], 320)
            self.assertIsNone(row["telemetry"]["gpu_time_ms"])

    @unittest.skipUnless(Saved.wine_check.OUT.is_dir(), "no Wine captures")
    def test_serial_period_is_not_fence_or_display(self):
        pair = "pair-1798283812945061000"
        a, b = c.group(pair, Saved.wine(pair), serial_pair=True)["runs"]
        self.assertIsNone(a["intervals"]["display"])
        period = b["intervals"]["serial_period"]
        self.assertEqual(period["rate"]["unit"], "iterations/s")
        self.assertEqual(period["interval_ms"]["n"], 540)
        self.assertIsNone(period["rate"]["low_0_1pct"]["value"])
        self.assertEqual(period["interval_ms"]["p50"], 0.6447)
        self.assertEqual(b["telemetry"]["submit_to_fence_ms"]["p50"], 0.6415)

    @unittest.skipUnless((Saved.ROOT / "evidence/run194.log").exists(), "no short Wayland captures")
    def test_short_backend_pair(self):
        group = c.group("short", map(Saved.wsi, ["p190", "p194", "a193"]))
        self.assertEqual([x["comparable"] for x in group["comparisons"]], [True, False])
        for row in group["runs"]:
            self.assertEqual(row["intervals"]["host_receipt"]["interval_ms"]["n"], 119)
            self.assertIsNone(row["intervals"]["display"])


if __name__ == "__main__":
    unittest.main()
