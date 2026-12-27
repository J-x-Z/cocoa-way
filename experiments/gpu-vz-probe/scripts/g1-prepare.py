#!/usr/bin/env python3
"""Clone the stopped G0 image with clonefile(2), never a full-copy fallback."""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys

os.umask(0o077)
parser = argparse.ArgumentParser()
parser.add_argument("--verify", action="store_true", help="separate bounded full clone hash verification")
args = parser.parse_args()
experiment = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(experiment / "G2"))
from Paths import checked, lab_root, stopped, usage, volume
root = lab_root(experiment / "G1", create=True)
source = checked(experiment / ".build/arch/root.ext4")
filesystem = volume(root)
if volume(source)["uuid"] != filesystem["uuid"]:
    raise SystemExit("G0 and its clone must be on the same external volume")
destination = root / ".build/root.ext4"
receipt = root / "evidence/clone.json"
for folder in [root, root / ".build", root / "evidence", source.parent]:
    if folder != folder.resolve() or folder.is_symlink() or folder.stat().st_uid != os.getuid() or folder.stat().st_mode & 0o022:
        raise SystemExit("unsafe owned directory")
if source.is_symlink() or not stat.S_ISREG(source.stat().st_mode) or destination.is_symlink() or receipt.exists() or receipt.is_symlink():
    raise SystemExit("refusing unsafe source or existing G1 disk/receipt")
stopped(source)
def used():
    return usage(root, filesystem["device"])["used"]
def digest(path):
    value = hashlib.sha256()
    with path.open("rb") as stream:
        while data := stream.read(4 * 1024**2): value.update(data)
    return value.hexdigest()
if args.verify:
    budget = json.loads(checked(root / "evidence/clone-budget.json").read_text())
    if budget["volume_uuid"] != filesystem["uuid"]:
        raise SystemExit("G1 baseline volume changed")
    if not destination.is_file() or destination.stat().st_ino == source.stat().st_ino or destination.stat().st_size != source.stat().st_size:
        raise SystemExit("clone identity/size mismatch")
    cloned_hash = digest(destination)
    delta = used() - budget["volume_used_before"]
    if cloned_hash != budget["source_sha256"] or delta > 64 * 1024**2:
        raise SystemExit("clone hash/physical allocation check failed; preserve failed artifact")
    record = dict(budget, source=str(source), clone=str(destination), clone_sha256_before_boot=cloned_hash,
                  logical_bytes=source.stat().st_size, volume_used_after=used(), whole_volume_delta_bytes=delta,
                  accounting_boundary="whole-volume df delta, conservative with concurrent growth; not exact clone physical allocation",
                  method="clonefile-only creation path; distinct inode and identical full SHA256; separately bounded verification",
                  creation_receipt_available=root.joinpath("evidence/clone-created.json").exists())
    with receipt.open("x") as stream: stream.write(json.dumps(record, indent=2) + "\n")
    print(json.dumps(record))
    raise SystemExit(0)
if destination.exists(): raise SystemExit("existing G1 clone: use --verify, never overwrite")
whole = int(subprocess.check_output(["du", "-sk", str(experiment)], text=True, timeout=30).split()[0]) * 1024
if whole >= (10 * 1024**3 - 512 * 1024**2):
    raise SystemExit("whole experiment already at its 10 GiB safety stop")
original_hash = digest(source)
volume_before = used()
budget = {"whole_before_bytes": whole, "volume_used_before": volume_before,
          "volume_uuid": filesystem["uuid"],
          "source_sha256": original_hash, "stage": "pre-clone", "budget_limit_bytes": 10 * 1024**3}
with root.joinpath("evidence/clone-budget.json").open("x") as stream:
    stream.write(json.dumps(budget, indent=2) + "\n")
system = ctypes.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True)
system.clonefile.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_int]
system.clonefile.restype = ctypes.c_int
if system.clonefile(bytes(source), bytes(destination), 0) != 0:
    error = ctypes.get_errno()
    raise SystemExit(f"clonefile failed errno={error}; no copy fallback attempted")
volume_after = used()
if destination.stat().st_ino == source.stat().st_ino or destination.stat().st_size != source.stat().st_size:
    raise SystemExit("clone identity/size mismatch")
if volume_after - volume_before > 64 * 1024**2:
    raise SystemExit("clone hash/physical allocation check failed; preserve failed artifact")
record = {"source": str(source), "clone": str(destination), "source_sha256": original_hash,
          "logical_bytes": source.stat().st_size,
          "whole_before_bytes": whole, "volume_used_before": volume_before,
          "volume_used_after": volume_after, "clone_volume_delta_bytes": volume_after - volume_before,
          "method": "successful clonefile syscall, distinct inode; run --verify before boot; no full copy fallback",
          "budget_limit_bytes": 10 * 1024**3}
with root.joinpath("evidence/clone-created.json").open("x") as stream: stream.write(json.dumps(record, indent=2) + "\n")
print(json.dumps(record))
