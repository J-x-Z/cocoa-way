#!/usr/bin/env python3
"""Own process group, append-only evidence and <=180s including cleanup."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

sys.dont_write_bytecode = True
from Paths import usage, volume, worktree_root
from ProcessCleanup import stop_owned

os.umask(0o077)
parser = argparse.ArgumentParser()
parser.add_argument("--root", required=True)
parser.add_argument("--seconds", type=int, default=180)
parser.add_argument("--log", required=True)
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
root = worktree_root(args.root)
command = args.command[1:] if args.command[:1] == ["--"] else args.command
log = root / "evidence" / args.log
sidecar = log.with_suffix(log.suffix + ".json")
if Path(args.log).name != args.log or not 30 <= args.seconds <= 180 or not command:
    parser.error("owned basename, 30..180 seconds and command required")
log.parent.mkdir(mode=0o700, exist_ok=True)
if any(path.exists() or path.is_symlink() for path in [log, sidecar]):
    raise SystemExit("choose a new evidence name")
filesystem = volume(root)
baseline = usage(root, filesystem["device"])
growth_limit = 256 * 1024**2
def accounted():
    current = usage(root, filesystem["device"])
    if current["available"] < 2 * 1024**3: raise RuntimeError("disk safety reserve")
    return max(0, current["used"] - baseline["used"])
before = accounted()
if before >= growth_limit: raise SystemExit("run storage reserve reached")
start = time.monotonic()
started_utc = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
maximum = before
failure = None
cleanup_errors = []
def interrupted(signum, frame):
    raise InterruptedError(f"supervisor signal {signum}")
signal.signal(signal.SIGTERM, interrupted)
with log.open("xb") as output:
    child = subprocess.Popen(command, stdout=output, stderr=subprocess.STDOUT, cwd=root.parent, start_new_session=True)
    try:
        sample_at = start
        while child.poll() is None:
            now = time.monotonic()
            if now - start >= args.seconds - 15: raise TimeoutError("owned job deadline")
            if log.stat().st_size > 8 * 1024**2: raise RuntimeError("8 MiB log limit")
            if now >= sample_at:
                maximum = max(maximum, accounted()); sample_at = now + 3
                if maximum >= growth_limit: raise RuntimeError("run whole-volume growth limit")
            time.sleep(0.1)
    except BaseException as error:
        failure = repr(error)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        cleanup_errors = stop_owned(child)
receipt = {"command": command, "returncode": child.returncode, "supervisor_failure": failure,
           "cleanup_errors": cleanup_errors, "owned_child_reaped": child.poll() is not None,
           "seconds": time.monotonic() - start, "owned_pid": child.pid,
           "started_utc": started_utc, "finished_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
           "volume": filesystem, "whole_volume_growth_maximum": maximum, "growth_limit": growth_limit,
           "storage_boundary": "nonnegative whole-volume df delta from this job; concurrent growth is counted, unrelated deletion may mask growth; not a quota"}
with sidecar.open("x") as output: json.dump(receipt, output, indent=2)
print(json.dumps(receipt))
raise SystemExit(124 if failure or cleanup_errors or child.returncode is None else child.returncode if child.returncode >= 0 else 128 - child.returncode)
