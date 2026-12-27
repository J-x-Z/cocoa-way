#!/usr/bin/env python3
"""Read-only stopped-clone filesystem check and bounded receipt export."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument("--name", required=True)
args = parser.parse_args()
if not re.fullmatch(r"run[0-9]{1,3}", args.name): parser.error("owned run name required")
os.umask(0o077)
root = Path(__file__).resolve().parent.parent / "G1"
sys.dont_write_bytecode = True
sys.path.insert(0, str(root.parent / "G2"))
from Paths import brew_prefix, checked, lab_root, stopped
lab_root(root)
disk = checked(root / ".build/root.ext4")
output = checked(root / "evidence" / args.name, directory=True)
stopped(disk)
tools = brew_prefix() / "opt/e2fsprogs/sbin"
subprocess.run([str(tools / "e2fsck"), "-fn", str(disk)], check=True, timeout=100)
for source, name in [("expected-640x480.raw", "guest-640x480.raw"), ("expected-800x600.raw", "guest-800x600.raw"),
                     ("dmesg.txt", "dmesg.txt"), ("interrupts-round1.txt", "interrupts-round1.txt"),
                     ("interrupts-round2.txt", "interrupts-round2.txt"), ("drm-test", "drm-test.elf")]:
    destination = output / name
    if destination.exists() or destination.is_symlink(): raise SystemExit("never overwrite prior exports")
    subprocess.run([str(tools / "debugfs"), "-R", f"dump /root/g1/{source} {name}", str(disk)],
                   cwd=output, check=True, timeout=10)
    if not destination.is_file() or destination.stat().st_size > 32 * 1024**2:
        raise SystemExit("missing or excessive export")
print("G1_OFFLINE_FSCK_AND_EXPORT_PASS")
