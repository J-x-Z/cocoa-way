#!/usr/bin/env python3
"""Mutate real receipt copies; never rewrite the retained runtime evidence."""
import copy
import json
from pathlib import Path
import subprocess
import sys
import unittest
from Check import ROOT, events, provider, sha, validate


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        directory = ROOT / "evidence"
        self.rows = events(directory.joinpath("run4.log").read_text())
        self.build = json.loads(directory.joinpath("build3.log.json").read_text())
        self.run = json.loads(directory.joinpath("run4.log.json").read_text())
        self.binary = sha(ROOT / ".build/provider-probe")
        self.library = sha(provider())

    def check(self):
        return validate(self.rows, self.build, self.run, self.binary, self.library)

    def row(self, name):
        return next(row for row in self.rows if row["event"] == name)

    def test_actual_pass_and_narrow_gate(self):
        result = self.check()
        self.assertEqual(result["g2_gate"], "NOT_GO_PARTIAL")
        self.assertEqual(result["current_upstream_linux_fd_venus_path"], "NO_GO")

    def test_negative_fixtures(self):
        pristine = copy.deepcopy(self.rows)
        mutations = [
            ("provider_runtime_identity", "binary_sha256", "0" * 64),
            ("provider_runtime_identity", "library_sha256", "0" * 64),
            ("provider_host_visible_memory", "sha256", "0" * 64),
            ("provider_host_pointer_import", "pass", False),
            ("provider_matrix", "external_memory_fd", True),
            ("provider_probe_complete", "g3_enabled", True),
            ("provider_probe_complete", "vm_boot", True),
            ("provider_probe_complete", "device_and_instance_destroyed", False),
        ]
        for event, key, value in mutations:
            with self.subTest(event=event, key=key):
                self.rows = copy.deepcopy(pristine)
                self.row(event)[key] = value
                with self.assertRaises(ValueError): self.check()

    def test_missing_duplicate_completion(self):
        self.rows.pop()
        with self.assertRaises(ValueError): self.check()
        self.setUp()
        self.rows.append(copy.deepcopy(self.rows[-1]))
        with self.assertRaises(ValueError): self.check()

    def test_leak_and_fd_masks(self):
        self.row("provider_probe_complete")["tracked_live_resources"]["memory"] = 1
        with self.assertRaises(ValueError): self.check()
        self.setUp()
        self.row("provider_matrix")["opaque_fd_buffer"]["features"] = 2
        with self.assertRaises(ValueError): self.check()

    def test_failure_and_changed_inputs(self):
        self.run["returncode"] = -25
        with self.assertRaises(ValueError): self.check()
        self.setUp()
        self.run["inputs_unchanged"] = False
        with self.assertRaises(ValueError): self.check()

    def test_malformed_json_and_diagnostics_only(self):
        with self.assertRaises(json.JSONDecodeError): events('{"event":')
        self.assertEqual(events("provider error\n"), [])
        self.rows = []
        with self.assertRaises(ValueError): self.check()

    def test_optimization_guard(self):
        result = subprocess.run([sys.executable, "-B", "-O", str(ROOT / "Check.py")], capture_output=True, text=True, timeout=5)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("must run without Python optimization", result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
