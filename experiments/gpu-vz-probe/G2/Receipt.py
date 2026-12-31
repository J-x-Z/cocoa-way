#!/usr/bin/env python3
"""Final read-only inspection and new ignored source/environment/storage receipt."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

sys.dont_write_bytecode = True
from Paths import brew_prefix, budget_device, checked, worktree_root
root = Path(__file__).resolve().parent
worktree_root(root)
experiment = root.parent
os.umask(0o077)
def command(args):
    result = subprocess.run(args, capture_output=True, text=True, timeout=30)
    return {"command": args, "returncode": result.returncode, "stdout": result.stdout, "stderr": result.stderr}
def identity(path):
    info = path.stat()
    return {"inode": info.st_ino, "size": info.st_size, "mtime_ns": info.st_mtime_ns,
            "allocated_blocks_512": info.st_blocks}
prior = json.loads(experiment.joinpath("G1/evidence/closeout.json").read_text())
for name in [".build/arch/root.ext4", "G1/.build/root.ext4"]:
    if identity(experiment / name) != prior["disk_stats"][name]:
        raise SystemExit("protected source identity changed: " + name)
core = experiment / "G1/Core.swift"
if hashlib.sha256(core.read_bytes()).hexdigest() != prior["source_sha256"]["G1/Core.swift"]:
    raise SystemExit("reused G1 pure core changed")
disks = [experiment / ".build/arch/root.ext4", experiment / "G1/.build/root.ext4",
         root / ".build/g1-backup.ext4", root / ".build/root.ext4"]
holders = [command(["/usr/sbin/lsof", "-t", str(path)]) for path in disks]
if any(item["returncode"] != 1 for item in holders): raise SystemExit("disk holder or lsof failure")
processes = command(["pgrep", "-fal", "/G2/.build/g2-host|G2/Bounded.py|scripts/g2-build.sh"])
if processes["returncode"] != 1: raise SystemExit("owned process remains")
files = [path for path in root.rglob("*") if path.is_file() and not any(part in {".build", "evidence"} for part in path.relative_to(root).parts)]
files += list(experiment.joinpath("scripts").glob("g2-*"))
manifest = {str(path.relative_to(experiment)): hashlib.sha256(path.read_bytes()).hexdigest() for path in sorted(files)}
sdk = subprocess.check_output(["xcrun", "--show-sdk-path"], text=True, timeout=10).strip()
headers = Path(sdk) / "System/Library/Frameworks/Virtualization.framework/Headers"
header_hashes = {name: hashlib.sha256((headers / name).read_bytes()).hexdigest() for name in
    ["VZVirtioSharedMemoryRegion.h", "VZVirtioSharedMemoryRegionConfiguration.h", "VZGuestMemoryMapping.h", "VZCustomVirtioDeviceDelegate.h"]}
guest_header = command([str(brew_prefix() / "opt/e2fsprogs/sbin/debugfs"), "-R",
    "cat /usr/lib/modules/7.2.11-1-aarch64-ARCH/build/include/uapi/linux/virtio_gpu.h", str(root / ".build/root.ext4")])
if guest_header["returncode"] != 0 or "#define VIRTIO_GPU_F_BLOB_ALIGNMENT      5" not in guest_header["stdout"]:
    raise SystemExit("matching guest alignment header not confirmed")
with root.joinpath("evidence/kernel-virtio-gpu-uapi.h").open("x") as output: output.write(guest_header["stdout"])
fields = subprocess.check_output(["df", "-k", str(root)], text=True, timeout=5).splitlines()[-1].split()
baseline = json.loads(checked(experiment / "G1/evidence/clone-budget.json").read_text())
used = int(fields[2]) * 1024
accounted = baseline["whole_before_bytes"] + max(0, used - baseline["volume_used_before"])
if fields[0] != budget_device(root, baseline) or accounted >= 10 * 1024**3 - 512 * 1024**2:
    raise SystemExit("external volume or safety reserve changed")
module = root.joinpath("evidence/run3/g2_shared62.ko").read_bytes()
vermagic = re.findall(rb"vermagic=([^\x00]+)", module)
record = {"g2_gate": "NOT_GO_PARTIAL", "source_sha256": manifest, "sdk": sdk, "header_sha256": header_hashes,
          "guest_header_sha256": hashlib.sha256(guest_header["stdout"].encode()).hexdigest(),
          "matching_guest_headers_have_blob_alignment_bit5": True, "alignment_feature_negotiated": False,
          "module_vermagic": [item.decode(errors="replace") for item in vermagic],
          "environment": [command(["sw_vers"]), command(["xcodebuild", "-version"]),
                          command(["xcrun", "swiftc", "--version"]), command(["sysctl", "-n", "hw.pagesize"])],
          "disk_stats": {str(path.relative_to(experiment)): dict(identity(path), mode=oct(path.stat().st_mode & 0o777)) for path in disks},
          "protected_G0_G1_disk_identities_unchanged": True, "reused_G1_core_unchanged": True,
          "disk_holders": holders, "owned_processes": processes,
          "storage": {"device": fields[0], "used_now": used, "available_now": int(fields[3]) * 1024,
              "original_experiment_baseline": baseline["whole_before_bytes"], "whole_volume_delta": used - baseline["volume_used_before"],
              "accounted_experiment_bytes": accounted, "cap_bytes": 10 * 1024**3,
              "du_with_shared_extents_recounted": command(["du", "-sk", str(experiment)]),
              "boundary": "baseline experiment du plus nonnegative whole-volume df delta; conservative with concurrent growth, not exact clone-exclusive bytes; unrelated deletion can mask growth; no quota claimed"}}
with root.joinpath("evidence/closeout.json").open("x") as output: json.dump(record, output, indent=2)
print(json.dumps({"event": "G2_CLOSEOUT_PASS", "source_files": len(manifest), "accounted_bytes": accounted,
                  "remaining_cap_bytes": 10 * 1024**3 - accounted, "disk_holders": 0, "owned_processes": 0,
                  "g2_gate": "NOT_GO_PARTIAL", "module_vermagic": record["module_vermagic"]}))
