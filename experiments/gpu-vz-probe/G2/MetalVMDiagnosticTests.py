#!/usr/bin/env python3
"""Diagnostic receipts cannot waive runtime integrity or strict acceptance."""
import hashlib
import os
from pathlib import Path
import tempfile
import unittest

from MetalVMCheck import check_log_policy, check_manifest


class DiagnosticTests(unittest.TestCase):
    def test_deadline_remains_strict_failure(self):
        with self.assertRaisesRegex(ValueError, "g2_deadline"):
            check_log_policy("g2_deadline")
        self.assertEqual(check_log_policy("g2_deadline", diagnostic=True), ["g2_deadline"])
        self.assertEqual(check_log_policy("clean"), [])

    def test_diagnostic_rejects_all_other_failure_markers(self):
        for marker in ["G2_SHARED_FAIL", "G2_SHARED_BYTE_FAIL", "G2_GPU_CONTRACT_FAIL", "g2_forced_stop",
                       "g2_stop_callbacks_unsettled", "g2_lab_reply_cancelled", "BUG:", "Oops:",
                       "Kernel panic", '"event":"g2_metal_failed"']:
            with self.subTest(marker=marker), self.assertRaises(ValueError):
                check_log_policy("g2_deadline " + marker, diagnostic=True)

    def test_only_checker_revision_is_exempt_in_nonaccepting_diagnostic(self):
        root = Path(__file__).resolve().parent
        with tempfile.TemporaryDirectory(dir=root, prefix="vm-diagnostic-test-") as temporary:
            experiment = Path(temporary)
            (experiment / "G2").mkdir()
            source, checker = experiment / "G2/Device.swift", experiment / "G2/MetalVMCheck.py"
            source.write_bytes(b"runtime source fixture")
            checker.write_bytes(b"recorded checker fixture")
            digest = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
            manifest = {"G2/Device.swift": digest(source), "G2/MetalVMCheck.py": digest(checker)}
            check_manifest(manifest, experiment)
            checker.write_bytes(b"new diagnostic checker fixture")
            with self.assertRaises(ValueError): check_manifest(manifest, experiment)
            revision = check_manifest(manifest, experiment, diagnostic=True)
            self.assertEqual(revision["recorded_sha256"], manifest["G2/MetalVMCheck.py"])
            self.assertEqual(revision["diagnostic_sha256"], digest(checker))
            source.write_bytes(b"changed runtime fixture")
            with self.assertRaises(ValueError): check_manifest(manifest, experiment, diagnostic=True)


if __name__ == "__main__":
    os.umask(0o077)
    unittest.main()
