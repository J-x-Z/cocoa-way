#!/usr/bin/env python3
"""Host-only process-group deadline/RSS/log/storage supervisor, no VM operations."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
import time

root = Path(__file__).resolve().parent
experiment = root.parents[1]
sys.dont_write_bytecode = True
sys.path.insert(0, str(root.parent))
from Paths import brew_prefix, budget_device, checked, lab_root
os.umask(0o077)
parser = argparse.ArgumentParser()
parser.add_argument("--seconds", type=int, default=60)
parser.add_argument("--log", required=True)
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
command = args.command[1:] if args.command[:1] == ["--"] else args.command
if not 10 <= args.seconds <= 180 or not command or Path(args.log).name != args.log:
    parser.error("10..180 seconds, log basename and command required")
lab_root(root, create=True)
log = root / "evidence" / args.log
sidecar = log.with_suffix(log.suffix + ".json")
if any(path.exists() or path.is_symlink() for path in [log, sidecar]): raise SystemExit("choose new evidence name")
baseline = json.loads(checked(experiment / "G1/evidence/clone-budget.json").read_text())
device = budget_device(root, baseline)
prefix = brew_prefix()
def accounted():
    fields = subprocess.check_output(["df", "-k", str(root)], text=True, timeout=5).splitlines()[-1].split()
    if fields[0] != device: raise RuntimeError("external volume changed")
    return baseline["whole_before_bytes"] + max(0, int(fields[2]) * 1024 - baseline["volume_used_before"])
before = accounted()
if before >= 10 * 1024**3 - 512 * 1024**2: raise SystemExit("experiment safety reserve reached")
environment = dict(os.environ)
environment["HOMEBREW_PREFIX"] = str(prefix)
removed = sorted(key for key in environment if key.startswith(("VK_", "MVK_")))
for key in removed: environment.pop(key)
for directory in ["home", "tmp", "cache"]:
    folder = root / ".build" / directory
    folder.mkdir(exist_ok=True)
    checked(folder, directory=True)
environment.update(HOME=str(root / ".build/home"), TMPDIR=str(root / ".build/tmp") + "/",
                   XDG_CACHE_HOME=str(root / ".build/cache"), MVK_CONFIG_LOG_LEVEL="2")
def limits():
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    resource.setrlimit(resource.RLIMIT_CPU, (20, 25))
    resource.setrlimit(resource.RLIMIT_FSIZE, (16 * 1024**2, 16 * 1024**2))
    signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
def input_hashes():
    headers = prefix / "opt/vulkan-headers/include"
    paths = [root / name for name in ["Provider.m", "Makefile", "Bounded.py", "../Paths.py"]]
    paths += [prefix / "opt/molten-vk/lib/libMoltenVK.dylib"]
    paths += [headers / "vulkan" / name for name in ["vk_platform.h", "vulkan.h", "vulkan_core.h", "vulkan_metal.h"]]
    paths += sorted(headers.joinpath("vk_video").glob("*.h"))
    result = {}
    for path in paths:
        if path.stat().st_size > 64 * 1024**2: raise RuntimeError("unexpected provider input size")
        with path.open("rb") as source:
            result[str(path.resolve())] = hashlib.file_digest(source, "sha256").hexdigest()
    return result
inputs = input_hashes()
start = time.monotonic()
maximum = before
maximum_rss = 0
failure = None
with log.open("xb") as output:
    child = subprocess.Popen(command, cwd=root, env=environment, stdout=output, stderr=subprocess.STDOUT,
                             start_new_session=True, preexec_fn=limits)
    try:
        sample_at = start
        while child.poll() is None:
            now = time.monotonic()
            if now - start >= args.seconds - 8: raise TimeoutError("owned host-only deadline")
            if log.stat().st_size > 2 * 1024**2: raise RuntimeError("2 MiB log limit")
            if now >= sample_at:
                rows = subprocess.check_output(["ps", "-axo", "pgid=,rss="], text=True, timeout=5).splitlines()
                rss = sum(int(row.split()[1]) * 1024 for row in rows if len(row.split()) == 2 and int(row.split()[0]) == child.pid)
                maximum_rss = max(maximum_rss, rss)
                if rss > 512 * 1024**2: raise RuntimeError("512 MiB owned-group RSS limit")
                maximum = max(maximum, accounted())
                if maximum >= 10 * 1024**3 - 512 * 1024**2: raise RuntimeError("experiment safety reserve")
                sample_at = now + 0.1
            time.sleep(0.05)
    except BaseException as error:
        failure = repr(error)
        if child.poll() is None: os.killpg(child.pid, signal.SIGTERM)
        try: child.wait(timeout=4)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGKILL); child.wait(timeout=3)
after_inputs = input_hashes()
if after_inputs != inputs: failure = failure or "provider inputs changed during job"
maximum = max(maximum, accounted())
if maximum >= 10 * 1024**3 - 512 * 1024**2: failure = failure or "experiment safety reserve"
if log.stat().st_size > 2 * 1024**2: failure = failure or "2 MiB log limit"
receipt = {"command": command, "returncode": child.returncode, "supervisor_failure": failure,
           "seconds": time.monotonic() - start, "owned_pid": child.pid, "maximum_sampled_group_rss": maximum_rss,
           "child_rusage_peak_rss_bytes_darwin": resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss,
           "input_sha256": inputs, "inputs_unchanged": inputs == after_inputs,
           "accounted_before": before, "accounted_maximum": maximum, "removed_environment_key_names": removed,
           "limits": {"cpu_soft_seconds": 20, "cpu_hard_seconds": 25, "file_bytes": 16 * 1024**2,
                      "log_bytes": 2 * 1024**2, "sampled_group_rss_bytes": 512 * 1024**2},
           "file_limit_policy": "SIGXFSZ ignored, write returns EFBIG; file bound unchanged; core dumps disabled",
           "storage_boundary": "original experiment baseline plus whole-volume delta, conservative with concurrent growth, not exact unique extents; unrelated deletion may mask growth"}
with sidecar.open("x") as output: json.dump(receipt, output, indent=2)
print(json.dumps(receipt))
raise SystemExit(124 if failure else child.returncode if child.returncode >= 0 else 128 - child.returncode)
