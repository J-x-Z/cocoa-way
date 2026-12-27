#!/usr/bin/env python3
"""Stopped-clone read-only fsck and exports; no image repair or mounting."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "G2"))
from Paths import brew_prefix, clone_record, lab_paths, operation_lock, stopped, worktree_root

parser = argparse.ArgumentParser()
parser.add_argument("--root", required=True)
parser.add_argument("--name", required=True)
parser.add_argument("--metal-lab", action="store_true")
parser.add_argument("--namespace", help="fresh metal-vz- basename, only with --metal-lab")
args = parser.parse_args()
if not re.fullmatch(r"run[0-9]{1,3}", args.name): parser.error("owned run name required")
os.umask(0o077)
root = worktree_root(args.root)
build, evidence = lab_paths(root, metal=args.metal_lab, namespace=args.namespace)
disk = build / "root.ext4"
lock = operation_lock(root)
lock.__enter__()
clone_record(root, metal=args.metal_lab, namespace=args.namespace)
stopped(disk)
output = evidence / args.name
output.mkdir(mode=0o700)
tools = brew_prefix() / "opt/e2fsprogs/sbin"
subprocess.run([str(tools / "e2fsck"), "-fn", str(disk)], check=True, timeout=100)
for source, name in [("module/g2_shared62.ko", "g2_shared62.ko"), ("module/g2_shared62.c", "g2_shared62.c"),
                     ("gpu-contract", "gpu-contract.elf"), ("dmesg.txt", "dmesg.txt"),
                     ("interrupts-round1.txt", "interrupts-round1.txt"), ("interrupts-round2.txt", "interrupts-round2.txt")]:
    destination = output / name
    subprocess.run([str(tools / "debugfs"), "-R", f"dump /root/g2/{source} {name}", str(disk)], cwd=output, check=True, timeout=10)
    if not destination.is_file() or destination.stat().st_size > 32 * 1024**2:
        raise SystemExit("missing/excessive export")
print("G2_OFFLINE_FSCK_EXPORT_PASS")
clone_record(root, metal=args.metal_lab, namespace=args.namespace)
lock.__exit__(None, None, None)
