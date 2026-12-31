#!/usr/bin/env python3
"""One APFS clone of an explicitly selected, accepted stopped G1/G2 image."""
import argparse
import ctypes
import fcntl
import hashlib
import json
import os
from pathlib import Path
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "G2"))
from Paths import checked, identity, lab_paths, operation_lock, stopped, usage, volume, worktree_root

parser = argparse.ArgumentParser()
parser.add_argument("--root", required=True)
parser.add_argument("--source-image", required=True)
parser.add_argument("--source-closeout", required=True)
parser.add_argument("--metal-lab", action="store_true")
parser.add_argument("--namespace", help="fresh metal-vz- basename, only with --metal-lab")
parser.add_argument("--runtime-readiness", help="verify and print owned runtime hashes before cloning")
args = parser.parse_args()
os.umask(0o077)
root = worktree_root(args.root)
source = checked(args.source_image)
closeout = checked(args.source_closeout)
if (source.parent.name != ".build" or source.name != "root.ext4"
        or source.parent.parent.name not in {"G1", "G2"}
        or closeout != source.parent.parent / "evidence/closeout.json"
        or source.is_relative_to(root.parents[2])):
    parser.error("explicit historical G1/G2 root.ext4 and matching closeout required")
build, evidence = lab_paths(root, metal=args.metal_lab, namespace=args.namespace)
for directory in [build, evidence]:
    directory.mkdir(mode=0o700, exist_ok=True)
    checked(directory, directory=True)
disk = build / "root.ext4"
receipt = evidence / "clone.json"
with operation_lock(root):
    if any(path.exists() or path.is_symlink() for path in [disk, receipt]):
        raise SystemExit("never replace prior image or receipt")
    old_stats = json.loads(closeout.read_text())["disk_stats"]
    protected = {}
    for name, expected in old_stats.items():
        path = checked(closeout.parents[2] / name)
        stopped(path)
        actual = identity(path)
        if any(actual[key] != expected[key] for key in actual if key != "device"):
            raise SystemExit("protected historical image differs from closeout: " + name)
        protected[str(path)] = actual
    accepted = old_stats[str(source.relative_to(closeout.parents[2]))]
    original = identity(source)
    if any(original[key] != accepted[key] for key in original if key != "device"):
        raise SystemExit("source differs from accepted stopped snapshot")
    filesystem = volume(root)
    if volume(source)["uuid"] != filesystem["uuid"]:
        raise SystemExit("source and destination must share an external APFS volume")
    before = usage(root, filesystem["device"])
    if before["available"] < 2 * 1024**3:
        raise SystemExit("insufficient disk reserve")
    runtime = {}
    if args.runtime_readiness:
        runtime_file = checked(args.runtime_readiness)
        if not runtime_file.is_relative_to(root / "evidence"):
            raise SystemExit("runtime readiness must be owned G2 evidence")
        runtime = json.loads(runtime_file.read_text())["artifacts_sha256"]
        for name, expected in runtime.items():
            if hashlib.sha256(checked(name).read_bytes()).hexdigest() != expected:
                raise SystemExit("runtime changed before clone: " + name)
        runtime = dict(runtime)
        runtime[str(runtime_file)] = hashlib.sha256(runtime_file.read_bytes()).hexdigest()
    preclone = {"source": str(source), "source_identity": original,
                "source_closeout": str(closeout), "protected_images": protected,
                "target": str(disk), "target_absent": True,
                "source_and_protected_stopped": True,
                "volume": filesystem, "space_before": before, "runtime_sha256": runtime}
    with evidence.joinpath("preclone.json").open("x") as output:
        json.dump(preclone, output, indent=2)
    print(json.dumps({"preclone": preclone}), flush=True)
    source_fd = os.open(source, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        fcntl.flock(source_fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
        system = ctypes.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True)
        system.fclonefileat.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_int]
        system.fclonefileat.restype = ctypes.c_int
        result = system.fclonefileat(source_fd, -2, os.fsencode(disk), 0)  # Darwin AT_FDCWD
        if result:
            raise SystemExit(f"fclonefileat errno={ctypes.get_errno()}; no full-copy fallback")
        os.chmod(disk, 0o600)
        cloned = identity(disk)
        after = usage(root, filesystem["device"])
        if identity(source) != original or cloned["inode"] == original["inode"]:
            raise SystemExit("source changed or clone is not independent")
        if after["used"] - before["used"] > 64 * 1024**2:
            raise SystemExit("whole-volume clone delta exceeded 64 MiB; preserve artifacts")
        record = {"root": str(root), "source": str(source), "source_identity": original,
                  "protected_images": protected,
                  "source_closeout": str(closeout), "source_closeout_sha256": hashlib.sha256(closeout.read_bytes()).hexdigest(),
                  "writable_clone": str(disk), "clone_identity": cloned,
                  "clone_call": {"api": "fclonefileat", "returncode": result},
                  "volume": filesystem, "before": before, "after": after,
                  "boundary": "one APFS clone from a read-only descriptor; historical stat matches closeout; no full-image hash or old runtime acceptance reused"}
        with receipt.open("x") as output:
            json.dump(record, output, indent=2)
    finally:
        os.close(source_fd)
print(json.dumps(record))
