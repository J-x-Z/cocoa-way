#!/usr/bin/env python3
"""Run only a new owned process group, with a wall-clock deadline and raw logs."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument("--seconds", type=int, required=True)
parser.add_argument("--log", type=Path, required=True)
parser.add_argument("--profile", choices=["g0", "arch"], default=os.environ.get("G0_BUDGET_PROFILE", "g0"))
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
start = time.monotonic()
command = args.command[1:] if args.command[:1] == ["--"] else args.command
root = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(root / "G2"))
from Paths import lab_root
lab_root(root, create=True)
log = args.log.resolve()
if not log.is_relative_to(root) or not (0 < args.seconds <= 180) or not command:
    parser.error("log must be owned, deadline must be 1..180 seconds, command is required")
log.parent.mkdir(parents=True, exist_ok=True)
baseline_path = root / "evidence/advancement-baseline.json"
def allocated(path, timeout):
    result = subprocess.run(["du", "-sk", str(path)], capture_output=True, text=True, timeout=timeout)
    if not result.stdout.split():
        raise RuntimeError("footprint unavailable: " + result.stderr)
    return int(result.stdout.split()[0]) * 1024

if args.profile == "arch":
    arch_tree = root / ".build/arch"
    arch_tree.mkdir(parents=True, exist_ok=True)
    snapshot = root / "evidence/arch/footprint-baseline.json"
    if not snapshot.exists():
        whole = allocated(root, 60)
        tree = allocated(arch_tree, 10)
        if whole - tree > 3 * 1024**3:
            raise SystemExit("non-Arch files exceed fixed 3 GiB allowance")
        snapshot.parent.mkdir(parents=True, exist_ok=True)
        snapshot.write_text(json.dumps({"whole_bytes": whole, "arch_bytes": tree,
            "outside_bytes": whole - tree, "fixed_outside_allowance_bytes": 3 * 1024**3}, indent=2) + "\n")

def footprint():
    # Temp directories can vanish during traversal; du still emits the root total.
    if args.profile == "arch":
        # Only Arch artifacts grow in this continuation. Allow a conservative
        # 3 GiB for measured <2 GiB legacy trees plus source/log/compiler growth.
        return 3 * 1024**3 + allocated(arch_tree, 10)
    return allocated(root, 2)
hard_limit = (10 if args.profile == "arch" else 2) * 1024**3
stop_margin = (512 if args.profile == "arch" else 256) * 1024**2
if args.profile == "arch":
    # Conservative new authorization: cap the entire experiment, not just new files.
    baseline = 0
elif baseline_path.exists():
    baseline = json.loads(baseline_path.read_text())["allocated_bytes"]
else:
    baseline = footprint()
    baseline_path.write_text(json.dumps({"allocated_bytes": baseline, "added_hard_limit_bytes": 2 * 1024**3,
        "stop_margin_bytes": 256 * 1024**2}, indent=2) + "\n")
reserve = 15 if args.profile == "arch" else 5
work_limit = args.seconds - reserve if args.seconds > reserve * 2 else args.seconds
initial_added = footprint() - baseline
if initial_added >= hard_limit - stop_margin:
    raise SystemExit("allocated footprint reached the profile safety stop; refusing to spawn")
with log.open("wb") as output:
    process = subprocess.Popen(command, stdout=output, stderr=subprocess.STDOUT,
                               start_new_session=True, cwd=root)
    timed_out = False
    budget_exceeded = False
    monitor_error = None
    peak_added = initial_added
    try:
        while True:
            try:
                code = process.wait(timeout=min(1, max(0.01, work_limit - (time.monotonic() - start))))
                break
            except subprocess.TimeoutExpired:
                if time.monotonic() - start >= work_limit:
                    raise
                peak_added = max(peak_added, footprint() - baseline)
                if peak_added >= hard_limit - stop_margin:
                    budget_exceeded = True
                    raise
    except BaseException as error:
        timed_out = isinstance(error, subprocess.TimeoutExpired) and not budget_exceeded
        if not isinstance(error, subprocess.TimeoutExpired): monitor_error = repr(error)
        if process.poll() is None:
            try: os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError: pass
        try:
            code = process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            try: os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError: pass
            code = process.wait()
try:
    final_added = footprint() - baseline
    peak_added = max(peak_added, final_added)
except BaseException as error:
    final_added = None
    monitor_error = monitor_error or repr(error)
receipt = {"command": command, "pid": process.pid, "returncode": code,
           "profile": args.profile, "hard_limit_bytes": hard_limit, "baseline_bytes": baseline,
           "footprint_method": "arch allocated + fixed 3 GiB outside allowance" if args.profile == "arch" else "whole tree allocated",
           "timed_out": timed_out, "budget_exceeded": budget_exceeded,
           "monitor_error": monitor_error, "peak_added_allocated_bytes": peak_added,
           "added_allocated_bytes": final_added, "elapsed_seconds": time.monotonic() - start}
log.with_suffix(log.suffix + ".receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
print(json.dumps(receipt))
sys.exit(125 if monitor_error or budget_exceeded else 124 if timed_out else code if code >= 0 else 128 - code)
