#!/usr/bin/env python3
"""Mutate only in-memory copies of the current real-Metal lifecycle evidence."""
import argparse
import copy
import json
from pathlib import Path
import sys
import unittest

sys.dont_write_bytecode = True
from MetalCheck import validate_lifecycle

if __name__ != "__main__":
    raise unittest.SkipTest("run MetalLifecycleCheckTests.py --name NAME against captured Metal output")

parser = argparse.ArgumentParser()
parser.add_argument("--name", required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parent
events = [json.loads(line) for line in (root / "evidence" / args.name / "metal-lifecycle-test.log").read_text().splitlines()]


class LifecycleCheckerTests(unittest.TestCase):
    def test_actual(self):
        self.assertEqual(validate_lifecycle(events)["gpu_submissions"], 11)

    def test_missing_duplicate_failure(self):
        for name in ["g2_metal_delivery_ownership", "g2_metal_cancelled_completion", "g2_metal_current_completion", "g2_metal_lifecycle_pass"]:
            index = next(i for i, event in enumerate(events) if event["event"] == name)
            for mutated in [events[:index] + events[index + 1:], events + [events[index]]]:
                with self.subTest(name=name), self.assertRaises(ValueError): validate_lifecycle(mutated)
        with self.assertRaises(ValueError): validate_lifecycle(events + [{"event": "g2_metal_lifecycle_failed"}])

    def test_corrupt_fields(self):
        mutations = {
            "g2_metal_delivery_ownership": [("status", 3), ("page_sha256", "0" * 64), ("gpu_start", 0),
                ("same_allocation", False), ("host_pointer", "4097"), ("next_seed", 1),
                ("concurrent_rejects", 5), ("callback_readback", False), ("pre_submit_rollback", False)],
            "g2_metal_cancelled_completion": [("cancelled", False), ("reply_success", True), ("gpu_pending", 0),
                ("provider_pending", 0), ("unmap_blocked", False), ("resident", 0), ("pending_after", 1),
                ("resident_after", 1), ("old_generation", 1), ("current_generation", 1), ("resident_at_delivery", 0),
                ("cleanup_retry", False), ("duplicate_rejected", False), ("gpu_completed_before_cancel", True),
                ("reused_before_delivery", False)],
            "g2_metal_current_completion": [("reply_success", False), ("duplicate_rejected", False),
                ("current_handle", 1), ("generation", 0), ("submission", 2)],
            "g2_metal_lifecycle_pass": [("totals", {"created": 12, "released": 13}),
                ("cleanup", {"allocations": 1, "metal_buffers": 1, "munmap_failures": 0}),
                ("provider", {"submissions": 11, "gpu_completed": 11, "pending": 1}),
                ("vm_boot", True), ("guest_vulkan", True), ("vz_callbacks_executed", True), ("g2_gate", "GO")],
        }
        for name, fields in mutations.items():
            for field, value in fields:
                mutated = copy.deepcopy(events)
                next(i for i in mutated if i["event"] == name)[field] = value
                with self.subTest(name=name, field=field), self.assertRaises(ValueError): validate_lifecycle(mutated)


if __name__ == "__main__": unittest.main(argv=[sys.argv[0]])
