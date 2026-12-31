#!/usr/bin/env python3
"""Reject mutated copies of the actual GPU evidence; never rewrite raw receipts."""
import argparse
import copy
import json
from pathlib import Path
import sys
import unittest

sys.dont_write_bytecode = True
from MetalCheck import validate_host

if __name__ != "__main__":
    raise unittest.SkipTest("run MetalCheckTests.py --name NAME against captured Metal output")

parser = argparse.ArgumentParser()
parser.add_argument("--name", required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parent
events = [json.loads(line) for line in (root / "evidence" / args.name / "metal-test.log").read_text().splitlines()]


class CheckerTests(unittest.TestCase):
    def test_positive_actual_gpu_receipt(self):
        self.assertEqual(validate_host(events)["gpu_submissions"], 31)

    def test_reject_missing_duplicate_and_failed(self):
        first = next(i for i, event in enumerate(events) if event["event"] == "g2_metal_host_case")
        for mutated in [events[:first] + events[first + 1:], events + [events[first]],
                        events + [{"event": "g2_metal_test_failed"}]]:
            with self.assertRaises(ValueError): validate_host(mutated)

    def test_reject_completion_alias_bytes_and_seed(self):
        for field, value in [("status", 3), ("gpu_start", 0), ("gpu_end", 0), ("same_allocation", False),
                             ("page_sha256", "0" * 64), ("host_pointer", "4097"), ("next_seed", 9), ("buffer_offset", 1)]:
            mutated = copy.deepcopy(events)
            item = next(i for i in mutated if i["event"] == "g2_metal_host_case")
            item[field] = value
            with self.subTest(field=field), self.assertRaises(ValueError): validate_host(mutated)

    def test_reject_leak_false_gate_or_guest_claim(self):
        for field, value in [("cleanup", {"allocations": 1, "metal_buffers": 0, "munmap_failures": 0}),
                             ("g2_gate", "GO"), ("guest_vulkan", True), ("submissions", 32)]:
            mutated = copy.deepcopy(events)
            next(i for i in mutated if i["event"] == "g2_metal_host_pass")[field] = value
            with self.subTest(field=field), self.assertRaises(ValueError): validate_host(mutated)


if __name__ == "__main__": unittest.main(argv=[sys.argv[0]])
