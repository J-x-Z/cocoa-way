"""Offline only. The two evidence checks skip if their local stopped logs are absent."""

from contextlib import redirect_stderr, redirect_stdout
from io import BytesIO, StringIO
import json
from pathlib import Path
import unittest
from unittest.mock import patch

from Check import Mappings, export, main
from Planner import APERTURE, BASE, BLOB_LIMIT, KINDS, MAX_EVENTS, MIB, TURNOVER, plan

EVIDENCE = Path(__file__).resolve().parents[1] / "evidence"


def event(op, **fields):
    return dict(dict(vm=1, scope="gpu", owner=2, id=3, generation=0, op=op), **fields)


def alloc(kind="metal_buffer", size=4096, op="alloc", **fields):
    return event(op, kind=kind, bytes=size, **fields)


def fixture(*rows):
    data = b"\n".join(json.dumps(r).encode() for r in rows)
    return export(BytesIO(data), "fixture")


class Lifetimes(unittest.TestCase):
    def test_wait_is_not_completion_and_alias_blocks_release(self):
        result = fixture(alloc(), event("alias", token=5), event("submitted", token=7),
                         event("submitted", token=8), event("completed", token=8),
                         event("wait", token=7), event("release"), event("unalias", token=5),
                         event("completed", token=7), event("wait", token=7), event("release"),
                         alloc(op="reuse", generation=1), event("unalias", token=5), event("release"),
                         alloc(op="reuse", generation=1), event("completed", token=7),
                         event("release", generation=1))
        self.assertEqual([e["decision"] for e in result["events"]][5:],
                         ["wait_pending", "in_flight", "in_flight", "ok", "wait_complete",
                          "pinned", "still_live", "ok", "ok", "ok", "wrong_generation", "ok"])
        self.assertEqual(result["rejected"], 5)
        self.assertEqual(result["peak_declared_bytes"], 4096)
        self.assertEqual((result["aliases"], result["pending"], result["unreleased"]), (0, 0, 0))

    def test_generation_shape_and_failed_attempt(self):
        result = fixture(alloc(op="alloc_failure"), alloc(op="reuse"), alloc(), event("release"),
                         alloc(), alloc("iosurface", op="reuse", generation=1),
                         alloc(op="reuse", generation=1), event("release"))
        self.assertEqual([e["decision"] for e in result["events"]],
                         ["not_allocated", "no_prior_lifetime", "ok", "ok", "stale_generation",
                          "incompatible_reuse", "ok", "wrong_generation"])
        self.assertEqual(result["events"][0]["live_bytes"], 0)
        self.assertEqual(result["alloc_failures"], 1)
        self.assertEqual(result["live_bytes"], 4096)

    def test_scope_isolation_and_duplicate_tokens(self):
        result = fixture(alloc(), event("submitted", token=1), event("alias", token=1),
                         event("completed", token=1, vm=2), event("completed", token=1, owner=9),
                         event("unalias", token=1, scope="host"), event("release", scope="vm"),
                         event("completed", token=1, scope="guest"), event("submitted", token=1),
                         event("alias", token=1), event("wait", token=2))
        self.assertEqual(result["rejected"], 8)
        self.assertEqual((result["pending"], result["aliases"], result["unreleased"]), (1, 1, 1))

    def test_supported_types(self):
        rows = [alloc(kind, 0 if kind in {"fence", "timeline"} else 4096, id=i,
                      **({"zero_id": False} if kind == "blob" else {}))
                for i, kind in enumerate(sorted(KINDS))]
        result = fixture(*rows)
        self.assertEqual(result["source"], "synthetic")
        self.assertEqual(result["unreleased"], len(rows))
        self.assertEqual(result["rejected"], 0)
        self.assertNotIn("observed", result)

    def test_scoped_turnover_budget(self):
        def blob(i, size=BLOB_LIMIT, zero=False, **extra):
            return alloc("blob", size, id=i, zero_id=zero, **extra)

        base = [blob(i, zero=i == 0) for i in range(6)] + [blob(6, 2 * MIB)]
        result = fixture(*base, blob(7), blob(7, zero=True, owner=1),
                         blob(7, BLOB_LIMIT + 1, True), blob(7, zero=True), blob(8, zero=True),
                         event("release", id=0), blob(8, vm=2))
        self.assertEqual(result["events"][6]["live_bytes"], BASE)
        self.assertEqual([e["decision"] for e in result["events"]][7:],
                         ["aggregate_limit", "aggregate_limit", "blob_limit", "turnover",
                          "aggregate_limit", "ok", "base"])
        self.assertEqual(result["peak_declared_bytes"], TURNOVER)
        self.assertEqual(result["live_bytes"], TURNOVER)


class Bounds(unittest.TestCase):
    def test_strict_numeric_and_text_allowlist(self):
        for row in (alloc(vm=True), alloc(size=-1), alloc(generation=0.5), alloc("/secret"),
                    alloc(payload="raw"), alloc(scope="device-name"), alloc("blob", zero_id=1),
                    event("wait", token=0)):
            with self.assertRaises(ValueError):
                fixture(row)
        for data in (b'{"op":"release","op":"alloc"}', b" " * 8192 + b"{}", b""):
            with self.assertRaises(ValueError):
                export(BytesIO(data), "fixture")
        with self.assertRaises(ValueError):
            plan([event("release")] * (MAX_EVENTS + 1))

    def test_redacted_error(self):
        error, output = StringIO(), StringIO()
        with patch("builtins.open", side_effect=OSError), redirect_stderr(error), redirect_stdout(output):
            self.assertEqual(main(["log", "not-a-real-path/private.log"]), 2)
        self.assertNotIn("private.log", error.getvalue())
        self.assertEqual(output.getvalue(), "")

    def test_pending_map_intervals_and_no_pointer_output(self):
        maps = Mappings()

        def emit(op, serial, offset):
            return maps.observe(dict(event="g2_venus_" + op, serial=serial, offset=offset,
                                     bytes=BLOB_LIMIT, aperture=APERTURE, success=True,
                                     host_pointer="/private/never-export"))

        emit("map_begin", 1, 0)
        with self.assertRaises(ValueError):
            emit("map_begin", 2, 0)
        self.assertNotIn("private", json.dumps(emit("map_callback", 1, 0)))
        emit("unmap_begin", 1, 0)
        with self.assertRaises(ValueError):
            emit("map_begin", 2, 0)
        emit("unmap_callback", 1, 0)
        emit("map_begin", 2, 0)
        with self.assertRaises(ValueError):
            emit("map_callback", 2, BLOB_LIMIT)
        with self.assertRaises(ValueError):
            emit("map_begin", 3, APERTURE)


class StoppedLogs(unittest.TestCase):
    def replay(self, name):
        path = EVIDENCE / name
        if not path.is_file():
            self.skipTest("local G2 evidence absent")
        with path.open("rb") as stream:
            result = export(stream, "log")
        self.assertEqual(result["source"], "g2_log")
        self.assertEqual(result["turnover_model"]["acknowledged_bytes"], 51412992)
        self.assertEqual(result["turnover_model"]["projected_bytes"], 59801600)
        self.assertEqual(result["turnover_model"]["over_base_bytes"], 7372800)
        self.assertEqual(result["turnover_model"]["admission"], "turnover")
        self.assertTrue(result["observed"]["final"]["renderer_closed"])
        self.assertEqual(result["observed"]["final"]["resources"], 0)
        encoded = json.dumps(result)
        for field in ("host_pointer", "center", "device", "location", "blob_id"):
            self.assertFalse(f'"{field}":' in encoded, field)
        self.assertFalse("G2_" in encoded or "/" in encoded)
        return result

    def test_001_failure_is_not_hidden_by_clean_shutdown(self):
        report = self.replay("run001.log")
        observed = report["observed"]
        self.assertEqual(observed["first_reply_error"],
                         dict(command=268, code=4608, after_metal=494, after_drawables=493))
        self.assertEqual(observed["alloc_failures"], 131)
        self.assertEqual(observed["peak_blob_bytes"], 51494912)
        self.assertEqual(observed["peak_simultaneous_8mib_maps"], 1)
        self.assertEqual(observed["final"]["failures"], 0)
        self.assertEqual(report["turnover_model"]["observed_reply_code"], 0x1200)

    def test_019_overlap(self):
        report = self.replay("run019.log")
        observed = report["observed"]
        self.assertEqual(observed["metal_callbacks"], 1449)
        self.assertEqual(observed["reply_errors"], 0)
        self.assertEqual(observed["peak_blob_bytes"], 59801600)
        self.assertEqual(observed["peak_mapped_bytes"], 59801600)
        self.assertEqual(observed["peak_simultaneous_8mib_maps"], 2)
        self.assertEqual(report["turnover_model"]["after_metal"], 495)
        self.assertEqual(report["turnover_model"]["observed_reply_code"], 0x1100)


if __name__ == "__main__":
    unittest.main()
