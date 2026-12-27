#!/usr/bin/env python3
"""Boot only the owned G1 clone; never the preserved G0 image."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument("--allow-boot", action="store_true", required=True)
parser.add_argument("--name", required=True)
args = parser.parse_args()
if not re.fullmatch(r"run[0-9]{1,3}", args.name):
    parser.error("name must be run1..run999")
os.umask(0o077)
experiment = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(experiment / "G2"))
from Paths import budget_device, checked, lab_root, stopped
root = lab_root(experiment / "G1")
clone = checked(root / ".build/root.ext4")
source = checked(experiment / ".build/arch/root.ext4")
record = json.loads(checked(root / "evidence/clone.json").read_text())
budget_device(root, record)
if record["clone"] != str(clone) or record["source"] != str(source) or source.samefile(clone):
    raise SystemExit("valid owned clone receipt required")
for disk in [clone, source]:
    stopped(disk)
output = root / "evidence" / args.name
output.mkdir(mode=0o700)
command = [sys.executable, str(root / "Bounded.py"), "--seconds", "180", "--log", args.name + ".log", "--",
           str(root / ".build/g1-host"), str(root), str(experiment / ".build/arch/Image"), str(clone),
           str(experiment / ".build/arch/g0-initramfs.img"), str(output)]
raise SystemExit(subprocess.run(command, cwd=experiment, timeout=180).returncode)
