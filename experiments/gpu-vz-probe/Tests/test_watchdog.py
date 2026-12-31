import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "evidence/advance-watchdog-tests"
OUT.mkdir(exist_ok=True)

class WatchdogTests(unittest.TestCase):
    def run_case(self, name, seconds, sleep, env=None):
        log = OUT / (name + ".log")
        command = [sys.executable, str(ROOT / "scripts/bounded.py"), "--seconds", str(seconds),
                   "--log", str(log), "--", sys.executable, "-c", "import time; time.sleep(" + str(sleep) + ")"]
        result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, env=env, timeout=15)
        receipt = json.loads(log.with_suffix(".log.receipt.json").read_text())
        with self.assertRaises(ProcessLookupError): os.kill(receipt["pid"], 0)
        return result, receipt

    def test_deadline_kills_owned_child(self):
        result, receipt = self.run_case("deadline", 1, 10)
        self.assertEqual(result.returncode, 124)
        self.assertTrue(receipt["timed_out"])
        self.assertIsNone(receipt["monitor_error"])

    def test_transient_du_exit_does_not_drop_deadline(self):
        directory = ROOT / ".build/watchdog-bin"
        directory.mkdir(exist_ok=True)
        link = directory / "du"
        if not link.exists(): link.symlink_to(ROOT / "Tests/du-transient")
        os.chmod(ROOT / "Tests/du-transient", 0o755)
        env = dict(os.environ, PATH=str(directory) + ":" + os.environ["PATH"])
        result, receipt = self.run_case("transient-du", 4, 1.2, env)
        self.assertEqual(result.returncode, 0)
        self.assertIsNone(receipt["monitor_error"])

    def test_monitor_failure_kills_owned_child(self):
        directory = ROOT / ".build/watchdog-fatal-bin"
        directory.mkdir(exist_ok=True)
        link = directory / "du"
        if not link.exists(): link.symlink_to(ROOT / "Tests/du-monitor-failure")
        os.chmod(ROOT / "Tests/du-monitor-failure", 0o755)
        armed = directory / "armed"
        armed.unlink(missing_ok=True)
        env = dict(os.environ, PATH=str(directory) + ":" + os.environ["PATH"], G0_DU_ARMED=str(armed))
        result, receipt = self.run_case("monitor-failure", 5, 10, env)
        self.assertEqual(result.returncode, 125)
        self.assertIsNotNone(receipt["monitor_error"])

if __name__ == "__main__": unittest.main()
