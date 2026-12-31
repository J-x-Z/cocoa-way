#!/usr/bin/env python3
"""Accept only this partial lab slice, never promote it to a G2 gate GO."""
if not __debug__:
    raise SystemExit("must run without Python optimization")

import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import sys

sys.dont_write_bytecode = True
from Paths import clone_record, stopped, worktree_root

def require(condition, reason):
    if not condition: raise SystemExit("G2_CHECK_FAIL: " + reason)

parser = argparse.ArgumentParser()
parser.add_argument("--name", required=True)
args = parser.parse_args()
require(re.fullmatch(r"run[0-9]{1,3}", args.name), "owned run name")
root = Path(__file__).resolve().parent
worktree_root(str(root))
log = root.joinpath(f"evidence/{args.name}.log").read_text(errors="replace")
watchdog = json.loads(root.joinpath(f"evidence/{args.name}.log.json").read_text())
inspection = json.loads(root.joinpath(f"evidence/inspect-{args.name}.log.json").read_text())
require(watchdog["returncode"] == 0 and watchdog["supervisor_failure"] is None, "VM supervisor")
require(inspection["returncode"] == 0 and inspection["supervisor_failure"] is None, "offline inspection")
require("G2_OFFLINE_FSCK_EXPORT_PASS" in root.joinpath(f"evidence/inspect-{args.name}.log").read_text(), "read-only fsck/export")
for marker in ["G2_ACCOUNT_KERNEL_POLICY_PASS", "G2_LAB_ROUND_PASS round=1", "G2_LAB_ROUND_PASS round=2",
               "G2_GPU_CONTRACT_PASS host_visible_blob=false guest_ram_mmap=true gate2_go=false",
               "G2_SLICE_PASS gate2_go=false", "G2_GUEST_RESULT exit=0"]:
    require(marker in log, marker)
for forbidden in ["G2_SHARED_FAIL", "G2_SHARED_BYTE_FAIL", "G2_GPU_CONTRACT_FAIL", "g2_forced_stop", "g2_deadline",
                  "g2_stop_callbacks_unsettled", "BUG:", "Oops:", "Kernel panic", "error:"]:
    require(forbidden not in log, forbidden)
for parameter in [1, 3, 4, 6]: require(f"G2_GPU_GETPARAM param={parameter} value=0" in log, "GPU capability off")
for memory in [1, 2, 3]: require(f"G2_GPU_BLOB_REJECT_PASS memory={memory} errno=22" in log, "blob ioctl rejects")
events = []
for line in log.splitlines():
    start = line.find('{"')
    if start < 0: continue
    try: events.append(json.loads(line[start:]))
    except json.JSONDecodeError: pass
def named(event): return [item for item in events if item.get("event") == event]
require(len(named("g2_guest_stopped")) == 1, "real normal shutdown")
summaries = named("g2_lab_summary")
require(len(summaries) == 1, "one lab summary")
summary = summaries[0]
for key, value in {"maps": 34, "unmaps": 34, "verified": 34, "rejected": 2, "replies": 138, "failures": 0,
                   "resident_after_stop": 0, "pending_after_stop": 0, "host_allocations_after_stop": 0}.items():
    require(summary.get(key) == value, "lab " + key)
for event in ["g2_vz_map_callback", "g2_vz_unmap_callback"]:
    values = named(event)
    require(len(values) == 34 and all(value["success"] and not value["cancelled"] for value in values), event)
for item in named("g2_vz_map_callback"):
    require(item["host_bytes"] == 16384 and item["logical"] in [4096, 8192, 12288, 16384], "actual map granules")
require(len(named("g2_lab_driver_ok")) == 2, "two real driver generations")
require(all(item["host_page"] == 16384 and item["region_id"] == 1 for item in named("g2_lab_driver_ok")), "host page and region ID")
require(len(named("g2_gpu_driver_ok")) >= 1 and all(item["gpu_features"] == 0 and item["host_visible_regions"] == 0
        for item in named("g2_gpu_driver_ok")), "no false GPU host-visible advertisement")
gpu = named("g2_gpu_summary")
require(len(gpu) == 1 and gpu[0]["failures"] == 0 and gpu[0]["resource_bytes"] == 0, "GPU baseline stopped")
output = root / "evidence" / args.name
kernel = output.joinpath("dmesg.txt").read_text(errors="replace")
require(kernel.count("G2_SHARED_COHERENCE_PASS cycles=16 callbacks=65 every_byte=true zero_padding=true direct_shared=true") == 2, "two kernel passes, not replayed serial dmesg")
require(kernel.count("G2_SHARED_BEGIN guest_page=4096 host_granule=16384 region_id=1 cycles=16") == 2, "actual 4 KiB guest kernel")
require(kernel.count("G2_MAX_SEED_PASS seed=4294967295 next_seed=0 logical=4096 callbacks=69 zero_padding=true") == 2,
        "two actual UINT32_MAX guest writes and host wrap-to-zero checks")
require(kernel.count("G2_SHARED_REMOVE_PASS") == 2, "two module unloads")
require(output.joinpath("g2_shared62.c").read_bytes() == root.joinpath("Guest/g2_shared62.c").read_bytes(), "actual compiled module source")
manifest = json.loads(root.joinpath(f"evidence/{args.name}.sources.json").read_text())
for name, digest in manifest.items():
    require(hashlib.sha256(root.parent.joinpath(name).read_bytes()).hexdigest() == digest, "runtime source/binary changed: " + name)
clone = clone_record(root)
stopped(root / ".build/root.ext4")
stopped(Path(clone["source"]))
require("G2/evidence/clone.json" in manifest and clone["source_closeout"] in manifest, "new clone/source provenance bound")
started = named("g2_vm_started")
require(len(started) == 1 and started[0].get("cpus") == 2 and started[0].get("ram_bytes") == 2 * 1024**3
        and started[0].get("networks") == 0, "one 2 CPU/2 GiB offline VM")
require(0 < watchdog["seconds"] <= 180, "bounded VM lifetime")
binaries = {}
for name in ["g2_shared62.ko", "gpu-contract.elf"]:
    data = output.joinpath(name).read_bytes()
    require(data[:4] == b"\x7fELF" and struct.unpack_from("<H", data, 18)[0] == 183, "actual AArch64 ELF")
    binaries[name] = hashlib.sha256(data).hexdigest()
record = {"slice": "PASS bounded public-VZ shared-memory lab", "g2_gate": "NOT_GO_PARTIAL",
          "guest_page": 4096, "host_page": 16384, "lab_device_id": 62, "shared_region_id": 1,
          "stock_gpu_host_visible_blob": False, "gpu_feature_bits": 0,
          "coherent_cycles": 34, "original_cycles": 32, "max_seed_cycles": 2,
          "kernel_generations": 2, "summary": summary, "binary_sha256": binaries,
          "manifest_sha256": hashlib.sha256(root.joinpath(f"evidence/{args.name}.sources.json").read_bytes()).hexdigest(),
          "lifecycle": watchdog, "clone": clone, "historical_source_unchanged": True, "disk_holders_after_stop": 0,
          "remaining": ["real rendering-context provider before VIRGL/CONTEXT_INIT/HOST3D blobs",
                        "standard GPU MAP_BLOB/UNMAP_BLOB and tested 16 KiB alignment negotiation",
                        "real async GPU fences/cancellation, cache modes and long concurrent stress"]}
with output.joinpath("acceptance.json").open("x") as stream: json.dump(record, stream, indent=2)
print(json.dumps(record))
