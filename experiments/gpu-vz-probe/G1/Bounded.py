#!/usr/bin/env python3
"""Deadline/owned-process-group supervisor. All receipts remain ignored in G1."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

root = Path(__file__).resolve().parent
os.umask(0o077)
parser = argparse.ArgumentParser()
parser.add_argument("--seconds", type=int, default=180)
parser.add_argument("--log", required=True)
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
sys.dont_write_bytecode = True
sys.path.insert(0, str(root.parent / "G2"))
from Paths import budget_device, lab_root
lab_root(root, create=True)
command = args.command[1:] if args.command[:1] == ["--"] else args.command
log = (root / "evidence" / args.log).resolve()
if not log.is_relative_to(root / "evidence") or not 10 <= args.seconds <= 180 or not command:
    parser.error("owned log, 10..180 seconds and command required")
log.parent.mkdir(parents=True, exist_ok=True)
if log.exists() or log.is_symlink() or log.with_suffix(log.suffix + ".json").exists():
    parser.error("logs are append-only evidence: choose a new name")
limit = 10 * 1024**3
reserve = 512 * 1024**2
clone_receipt = root / "evidence/clone-budget.json"
baseline = json.loads(clone_receipt.read_text()) if clone_receipt.exists() else None
device = budget_device(root, baseline) if baseline else None
def footprint():
    global baseline
    if baseline is None and clone_receipt.exists():
        baseline = json.loads(clone_receipt.read_text())
    if baseline:
        fields = subprocess.check_output(["df", "-k", str(root)], text=True, timeout=5).splitlines()[-1].split()
        if fields[0] != device: raise RuntimeError("external volume changed")
        delta = int(fields[2]) * 1024 - baseline["volume_used_before"]
        return baseline["whole_before_bytes"] + max(0, delta)
    return int(subprocess.check_output(["du", "-sk", str(root.parent)], text=True, timeout=30).split()[0]) * 1024
before = footprint()
if before >= limit - reserve:
    raise SystemExit("experiment reached 10 GiB safety reserve before launch")
start = time.monotonic()
maximum = before
with log.open("xb") as output:
    child = subprocess.Popen(command, stdout=output, stderr=subprocess.STDOUT,
                             cwd=root.parent, start_new_session=True)
    failure = None
    try:
        next_storage = time.monotonic()
        while child.poll() is None:
            if time.monotonic() - start >= args.seconds - 10:
                raise TimeoutError("owned job deadline")
            if log.stat().st_size > 8 * 1024**2:
                raise RuntimeError("8 MiB raw log limit")
            if time.monotonic() >= next_storage:
                maximum = max(maximum, footprint())
                if maximum >= limit - reserve:
                    raise RuntimeError("10 GiB experiment safety reserve")
                next_storage = time.monotonic() + 3
            time.sleep(0.25)
    except BaseException as error:
        failure = repr(error)
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGTERM)
        try:
            child.wait(timeout=6)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait(timeout=3)
receipt = {"command": command, "returncode": child.returncode, "supervisor_failure": failure,
           "seconds": time.monotonic() - start, "owned_pid": child.pid,
           "footprint_before": before, "maximum_sampled_footprint": maximum,
           "footprint_method": "preclone du; postclone baseline du plus nonnegative whole-volume df delta",
           "storage_boundary": "conservative with concurrent volume growth; not an enforced filesystem quota"}
log.with_suffix(log.suffix + ".json").write_text(json.dumps(receipt, indent=2) + "\n")
print(json.dumps(receipt))
sys.exit(124 if failure else child.returncode if child.returncode >= 0 else 128 - child.returncode)
