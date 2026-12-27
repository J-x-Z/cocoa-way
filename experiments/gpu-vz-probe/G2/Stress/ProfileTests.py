"""Run with --avp to include the pinned SDK and the actual four-boot CLI replay."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
import Profile

REPLAY = __name__ == "__main__" and "--avp" in sys.argv


class QueueTests(unittest.TestCase):
    def setUp(self):
        # One warmup and three steady frames. At ready, #2 is pending; #3 is
        # received before the matched #4. Both are initially pending at callback.
        self.events = [dict(event="g2_wayland_key", ready_s=2.5, sent_s=2.75)]
        for i, presented in enumerate([0, 4.25, 5.25, 6], 1):
            self.events.append(dict(event="g2_wayland_metal", sequence=i, completed_s=i + .125))
            self.events.insert(0, dict(event="g2_present_drawable", sequence=i,
                                       received_s=i, presented_time=presented))
        self.spans = dict(key_ready_to_changed_frame=[1.5e9], key_ready_to_present=[3.5e9])

    def read(self):
        with patch.multiple(Profile, STRESS_FRAMES=4, WARMUP=1, STRESS_KEYS=1):
            return Profile.samples(self.events, self.spans)[0]

    def test_only_outstanding_frames_in_the_steady_window(self):
        self.assertEqual(self.read()[-3:], (1, 2, 1))
        self.events[2]["presented_time"] = 4.125  # presentation at the callback is no longer pending
        self.assertEqual(self.read()[-3:], (1, 1, 1))
        self.events[2]["presented_time"] = 2.5
        self.assertEqual(self.read()[-3:], (0, 1, 1))

    def test_reject_other_receipt_or_presentation(self):
        for key in self.spans:
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "matched latency"):
                with patch.dict(self.spans, {key: [self.spans[key][0] + 1]}):
                    self.read()

    def test_pairing_and_period_are_per_key(self):
        rows = [Profile.Sample(1, 2, 10_000_001, 12_000_001, 23_000_001, 1, 0, 0),
                Profile.Sample(1, 2, 15_000_001, 16_000_001, 18_000_001, 2, 1, 1)]
        report = Profile.summarize(rows, 100)
        self.assertEqual(report["all"]["ready_to_receipt_over_period"], 1)
        self.assertEqual(report["all"]["callback_to_present_longer_than_ready_to_receipt"], 1)
        self.assertEqual(report["by_intervening"]["1"]["mean_ms"]["ready_to_receipt"], 15)
        self.assertEqual(report["by_older"]["0"]["mean_ms"]["callback_to_present"], 11)


@unittest.skipUnless(REPLAY, "explicit --avp required")
class OfflineTests(unittest.TestCase):
    def test_only_verified_copies_reach_clang(self):
        digest = Profile.digest
        for bad in ("sdk.json", "asys_profile.h", "libaether_profile.a"):
            with self.subTest(bad=bad), tempfile.TemporaryDirectory(dir=Profile.HERE) as tmp:
                def mismatch(path):
                    self.assertEqual(path.parent, Path(tmp))
                    return "0" * 64 if path.name == bad else digest(path)

                with patch.object(Profile, "digest", mismatch), patch.object(subprocess, "run") as run:
                    with self.assertRaisesRegex(ValueError, "SDK hash mismatch"):
                        Profile.build(Path(tmp))
                    run.assert_not_called()

    def test_sealed_cli_and_independent_overflow(self):
        cli = [sys.executable, "-B", Profile.HERE / "Profile.py"]
        self.assertEqual(subprocess.run(cli, capture_output=True, timeout=10).returncode, 2)
        result = json.loads(subprocess.check_output(cli + ["--avp"], timeout=90))
        self.assertEqual([b["token"] for b in result["boots"]], list(Profile.LOGS))
        self.assertFalse(result["guest_clock"] or result["physical_scanout"])
        self.assertEqual(len(result["summary"]), 2)
        for boot in result["boots"]:
            avp = boot["avp"]
            self.assertEqual((avp["abi"], avp["origin"], avp["period"]), (1, 2, 1))
            self.assertEqual((avp["events"], avp["exported"], avp["batches"]), (960, 960, 15))
            self.assertEqual((avp["queue_samples"], avp["latency_samples"]), (320, 640))
            self.assertLess(avp["first_ns"], avp["last_ns"])
            self.assertEqual((avp["dropped"], avp["filtered"], avp["queued"], avp["hints"]), (0, 0, 0, 0))
            self.assertEqual(avp["pressure_control"],
                             dict(capacity=1, events=2, exported=1, dropped=1, hints=1))
        for arm in result["summary"].values():
            self.assertEqual(arm["all"]["keys"], 320)
            for name in ("by_at_ready", "by_older", "by_intervening"):
                self.assertEqual(sum(g["keys"] for g in arm[name].values()), 320)
        print(json.dumps(result))


if __name__ == "__main__":
    if REPLAY:
        sys.argv.remove("--avp")
    unittest.main()
