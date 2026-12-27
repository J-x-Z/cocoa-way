#!/usr/bin/env python3
"""Read-only environment/holder inspection; write only a new ignored receipt."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parent
experiment = root.parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(experiment / "G2"))
from Paths import budget_device, checked, lab_root
lab_root(root)
os.umask(0o077)
def command(args):
    result = subprocess.run(args, capture_output=True, text=True, timeout=30)
    return {"command": args, "returncode": result.returncode, "stdout": result.stdout, "stderr": result.stderr}
clone = json.loads(checked(root / "evidence/clone.json").read_text())
disks = [experiment / ".build/arch/root.ext4", root / ".build/root.ext4"]
holders = [command(["/usr/sbin/lsof", "-t", str(disk)]) for disk in disks]
if any(result["returncode"] != 1 for result in holders): raise SystemExit("disk holder or lsof failure")
processes = command(["pgrep", "-fal", "/G1/.build/g1-host|G1/Bounded.py|scripts/g1-prepare.py|scripts/g1-build.sh"])
if processes["returncode"] != 1: raise SystemExit("owned process still active")
sdk = subprocess.check_output(["xcrun", "--show-sdk-path"], text=True, timeout=10).strip()
headers = Path(sdk) / "System/Library/Frameworks/Virtualization.framework/Headers"
header_hashes = {}
for name in ["VZCustomVirtioDevice.h", "VZCustomVirtioDeviceConfiguration.h", "VZCustomVirtioDeviceDelegate.h",
             "VZVirtioQueueElement.h", "VZGuestMemoryMapping.h", "VZVirtioDeviceSpecificConfiguration.h"]:
    header_hashes[name] = hashlib.sha256((headers / name).read_bytes()).hexdigest()
files = [path for path in root.rglob("*") if path.is_file() and not any(part in {".build", "evidence"} for part in path.relative_to(root).parts)]
files += list(experiment.joinpath("scripts").glob("g1-*"))
manifest = {str(path.relative_to(experiment)): hashlib.sha256(path.read_bytes()).hexdigest() for path in sorted(files)}
fields = subprocess.check_output(["df", "-k", str(root)], text=True, timeout=5).splitlines()[-1].split()
used = int(fields[2]) * 1024
available = int(fields[3]) * 1024
accounted = clone["whole_before_bytes"] + max(0, used - clone["volume_used_before"])
if fields[0] != budget_device(root, clone) or accounted >= 10 * 1024**3 - 512 * 1024**2:
    raise SystemExit("external volume identity or physical-budget safety reserve failed")
stats = {str(path.relative_to(experiment)): {"inode": path.stat().st_ino, "size": path.stat().st_size,
         "mtime_ns": path.stat().st_mtime_ns, "allocated_blocks_512": path.stat().st_blocks} for path in disks}
record = {"sdk": sdk, "header_sha256": header_hashes, "source_sha256": manifest,
          "environment": [command(["sw_vers"]), command(["xcodebuild", "-version"]),
                          command(["xcrun", "swiftc", "--version"]), command(["uname", "-m"]),
                          command(["sysctl", "-n", "hw.pagesize"])],
          "disk_holders": holders, "owned_processes": processes, "disk_stats": stats,
          "source_original_not_rehashed_after_boot": True,
          "source_preservation_basis": "source was read-only during cloning, only G1 clone attached to VZ; unchanged mtime; no current holders",
          "storage": {"device": fields[0], "before_used_bytes": clone["volume_used_before"],
              "after_used_bytes": used, "after_available_bytes": available,
              "whole_volume_delta_bytes": used - clone["volume_used_before"], "accounted_experiment_bytes": accounted,
              "cap_bytes": 10 * 1024**3, "preclone_experiment_bytes": clone["whole_before_bytes"],
              "du_including_clone": command(["du", "-sk", str(experiment)]),
              "boundary": "whole-volume df delta, conservative with concurrent growth; not exact clone physical allocation. du double-counts shared APFS clone extents. No filesystem quota claimed.",
              "before_available_bytes": None, "before_available_boundary": "not captured; before/after used-block counters were captured"}}
with root.joinpath("evidence/closeout.json").open("x") as stream: stream.write(json.dumps(record, indent=2) + "\n")
print(json.dumps({"event": "G1_CLOSEOUT_PASS", "source_files": len(manifest), "accounted_bytes": accounted,
                  "remaining_cap_bytes": 10 * 1024**3 - accounted, "disk_holders": 0, "owned_processes": 0}))
