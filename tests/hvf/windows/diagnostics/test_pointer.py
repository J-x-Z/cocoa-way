"""From tests/hvf/windows: python3 -B -S -m unittest diagnostics.test_pointer"""

from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import unittest

if __package__:
    from . import pointer
else:
    import pointer


RAW = "cursor-active-fixture.json"
RUNS = Path(__file__).resolve().parents[4] / "target/hvf-fixtures/pointer"


def fixture():
    # Opposite component ranks: each total is 101 ms, never a sum of quantiles.
    rows = [dict(sequence=4*i + 2, enqueue=1000+i, published=1000+i + (i+1)/1000,
                 received=1000+i + .101, presented=1000+i + .111) for i in range(100)]
    return dict(kind="coast-pointer-v1", scope="synthetic", attempted=100, missing=0,
                active=True, rows=rows)


class PointerTests(unittest.TestCase):
    def rejected(self, doc):
        result = pointer.trial(RAW, doc)
        self.assertEqual(result["status"], "rejected")
        self.assertTrue(result["reasons"])
        self.assertNotIn("ms", result)

    def test_nearest_rank_and_independent_stage_differences(self):
        doc = fixture()
        result = pointer.trial(RAW, doc)
        self.assertEqual(result["status"], "complete")
        self.assertEqual((result["first_sequence"], result["last_sequence"]), (2, 398))
        self.assertEqual(result["ms"], {
            "enqueue_to_published": dict(p50=50, p95=95, p99=99),
            "published_to_received": dict(p50=50, p95=95, p99=99),
            "enqueue_to_received": dict(p50=101, p95=101, p99=101),
            "received_to_presented": dict(p50=10, p95=10, p99=10),
            "published_to_presented": dict(p50=60, p95=105, p99=109),
            "enqueue_to_presented": dict(p50=111, p95=111, p99=111),
        })
        doc["active"] = False
        self.assertEqual(pointer.trial("cursor-base-fixture.json", doc)["status"], "complete")

    def test_counts_errors_and_schema(self):
        doc = fixture()
        for bad in (None, [], {"kind": "other"}, {"active": False}, {"active": 1},
                    {"scope": ""}, {"attempted": 100.0}, {"attempted": 99}, {"attempted": True},
                    {"missing": 1}, {"missing": False}, {"error": "interrupted"}, {"error": ""},
                    {"rows": doc["rows"][:-1]}, {"rows": doc["rows"] * 2}, {"rows": [None]*100}):
            with self.subTest(field=list(bad) if bad else None):
                self.rejected(dict(doc, **bad) if isinstance(bad, dict) else bad)
        for key in doc:
            self.rejected({k: v for k, v in doc.items() if k != key})

    def test_bvfb_serial(self):
        for seq in (0, -2, 201, 202.0, True, 2**64, 198, 196, "202", None):
            doc = fixture()
            doc["rows"][50]["sequence"] = seq
            with self.subTest(seq=seq):
                self.rejected(doc)
        doc = fixture()
        del doc["rows"][50]["sequence"]
        self.rejected(doc)

    def test_no_partial_or_nonfinite_samples(self):
        for key in pointer.STAMPS:
            doc = fixture()
            row = doc["rows"][49]
            del row[key]
            self.rejected(doc)
            for value in (None, True, "1049", -1, 0, float("nan"), float("inf"), -float("inf"), 1e308):
                row[key] = value
                with self.subTest(field=key, value=value):
                    self.rejected(doc)

    def test_clock_order_and_async_present(self):
        for change in (dict(published=999.99), dict(received=1000.0001), dict(presented=1000.01),
                       dict(received=1001.01, presented=1001.02), dict(presented=1001.2)):
            doc = fixture()
            doc["rows"][0].update(change)
            self.rejected(doc)
        doc = fixture()
        for field in pointer.STAMPS:
            doc["rows"][1][field] -= .85  # 150 ms: before the first scheduled advance
        self.rejected(doc)
        doc = fixture()
        doc["rows"][0]["presented"] = 1001.01  # after the next enqueue is legal
        self.assertEqual(pointer.trial(RAW, doc)["status"], "complete")

    def test_bounded_input_and_unusable_run(self):
        for data in (b"{", b"\xff", b'{"rows": [], "rows": []}', b" " * (pointer.MAX_BYTES + 1)):
            with self.assertRaises(ValueError):
                pointer._decode(data)
        with redirect_stdout(StringIO()) as out:
            rc = pointer.main(["--json", __file__])
        self.assertNotEqual(rc, 0)
        self.assertTrue(json.loads(out.getvalue())["run_errors"])

    @unittest.skipUnless(all((RUNS / n).is_dir() for n in ("000005", "000006", "000008")),
                         "local lab captures not present")
    def test_real_mixed_runs(self):
        with redirect_stdout(StringIO()) as out:
            rc = pointer.main(["--json", *(str(RUNS / n) for n in ("000005", "000006", "000008"))])
        self.assertEqual(rc, 0)
        report = json.loads(out.getvalue())
        self.assertEqual((report["complete"], report["rejected"]), (4, 4))
        trials = {t["raw"].split("-")[2]: t for t in report["trials"]}
        for key in ("4CF0F5F1", "4FCE78B0", "5CC99F88", "EBA6C194"):
            self.assertNotIn("ms", trials[key])
            self.assertEqual(trials[key]["status"], "rejected")
        self.assertIn("published missing in 100 rows", trials["EBA6C194"]["reasons"])
        self.assertIn("trial error", trials["4FCE78B0"]["reasons"][0])
        for key, p50, p99 in (("5755BF06", 13.363917, 52.793750), ("71B38BCF", 13.367375, 52.797417),
                              ("0922379E", .383501, 39.481375), ("579B8C5F", .386959, 46.561917)):
            self.assertEqual(trials[key]["status"], "complete")
            ms = trials[key]["ms"]
            self.assertAlmostEqual(ms["published_to_received"]["p50"], p50, delta=.0000011)
            self.assertAlmostEqual(ms["enqueue_to_presented"]["p99"], p99, delta=.0000011)


if __name__ == "__main__":
    unittest.main()
