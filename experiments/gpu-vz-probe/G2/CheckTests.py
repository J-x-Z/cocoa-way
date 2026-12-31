#!/usr/bin/env python3
"""Read-only checker replay and hostile receipt fixtures, without booting a VM."""
if not __debug__: raise SystemExit("must run without Python optimization")
import contextlib
import argparse
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import unittest
from unittest.mock import patch

if __name__ != "__main__":
    raise unittest.SkipTest("run CheckTests.py --name NAME against a captured VM session")

parser = argparse.ArgumentParser()
parser.add_argument("--name", required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parent
checker = root / "Check.py"
log_path = root / f"evidence/{args.name}.log"
kernel_path = root / f"evidence/{args.name}/dmesg.txt"
watchdog_path = root / f"evidence/{args.name}.log.json"
manifest_path = root / f"evidence/{args.name}.sources.json"
acceptance = root / f"evidence/{args.name}/acceptance.json"
original_read = Path.read_text
original_open = Path.open
log = original_read(log_path, errors="replace")
kernel = original_read(kernel_path, errors="replace")
def run(overrides):
    def read(path, *args, **kwargs):
        return overrides[path] if path in overrides else original_read(path, *args, **kwargs)
    def output(path, mode="r", *args, **kwargs):
        if path == acceptance and mode == "x": return io.StringIO()
        return original_open(path, mode, *args, **kwargs)
    previous = sys.argv
    try:
        sys.argv = [str(checker), "--name", args.name]
        with patch.object(Path, "read_text", read), patch.object(Path, "open", output), contextlib.redirect_stdout(io.StringIO()):
            runpy.run_path(str(checker), run_name="__main__")
    finally: sys.argv = previous
run({})
cases = {
    "failed-watchdog": {watchdog_path: json.dumps({"returncode": 1, "supervisor_failure": None})},
    "missing-map": {log_path: log.replace('"maps":34', '"maps":33')},
    "false-feature": {log_path: log.replace('"gpu_features":0', '"gpu_features":1')},
    "wrong-actual-guest-page": {kernel_path: kernel.replace("guest_page=4096", "guest_page=16384")},
    "replayed-serial-does-not-count": {kernel_path: kernel.replace("G2_SHARED_COHERENCE_PASS", "G2_REMOVED_PASS", 1)},
    "missing-max-seed": {kernel_path: kernel.replace("G2_MAX_SEED_PASS", "G2_REMOVED_PASS", 1)},
    "incorrect-wrapped-seed": {kernel_path: kernel.replace("next_seed=0", "next_seed=1")},
    "missing-unload": {kernel_path: kernel.replace("G2_SHARED_REMOVE_PASS", "G2_REMOVED_REMOVE", 1)},
    "changed-source": {manifest_path: json.dumps({"G2/Guest/gpu-contract.c": "0" * 64})},
}
for label, overrides in cases.items():
    try: run(overrides)
    except SystemExit as error:
        if not str(error).startswith("G2_CHECK_FAIL:"): raise
    else: raise SystemExit("fixture accepted: " + label)
for flags, optimization in [(["-O"], None), (["-OO"], None), ([], "1"), ([], "2")]:
    environment = dict(os.environ); environment.pop("PYTHONOPTIMIZE", None)
    if optimization: environment["PYTHONOPTIMIZE"] = optimization
    result = subprocess.run([sys.executable, *flags, str(checker), "--help"], env=environment,
                            capture_output=True, text=True, timeout=10)
    if result.returncode != 1 or result.stderr.strip() != "must run without Python optimization":
        raise SystemExit("optimization guard failed")
print(json.dumps({"event": "G2_CHECK_TESTS_PASS", "normal_acceptance_readonly_replay": True,
                  "negative_fixtures": list(cases), "optimization_rejects": 4, "original_receipt_preserved": True}))
