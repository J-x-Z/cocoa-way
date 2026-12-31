#!/usr/bin/env python3
"""Accept only one bounded private ID62 VZ/Metal alias prerequisite, never G2 GO."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import sys

sys.dont_write_bytecode = True
from MetalCheck import check_completion, require
from Paths import clone_record, lab_paths, stopped, worktree_root


def check_log_policy(raw, *, diagnostic=False):
    issues = []
    for forbidden in ["G2_SHARED_FAIL", "G2_SHARED_BYTE_FAIL", "G2_GPU_CONTRACT_FAIL", "g2_forced_stop", "g2_deadline",
                      "g2_stop_callbacks_unsettled", "g2_lab_reply_cancelled", "BUG:", "Oops:", "Kernel panic", '"event":"g2_metal_failed"']:
        if diagnostic and forbidden == "g2_deadline" and forbidden in raw:
            issues.append(forbidden)
        else:
            require(forbidden not in raw, forbidden)
    return issues


def check_manifest(manifest, experiment, *, diagnostic=False):
    verifier = {}
    for name, digest in manifest.items():
        current = hashlib.sha256((experiment / name).read_bytes()).hexdigest()
        if diagnostic and name == "G2/MetalVMCheck.py":
            # This checker is not linked into the Host; never exempt runtime inputs.
            require(re.fullmatch(r"[a-f0-9]{64}", digest), "recorded checker hash")
            verifier = {"recorded_sha256": digest, "diagnostic_sha256": current}
        else:
            require(current == digest, "runtime source/binary changed: " + name)
    return verifier


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--namespace", help="fresh metal-vz- basename")
    parser.add_argument("--diagnostic", action="store_true", help="workload checks only; records deadline failure and never writes acceptance")
    args = parser.parse_args()
    require(re.fullmatch(r"run[0-9]{1,3}", args.name), "run name")
    root = worktree_root(str(Path(__file__).resolve().parent))
    build, evidence = lab_paths(root, metal=True, namespace=args.namespace)
    raw = (root / "evidence" / (args.name + ".log")).read_text(errors="replace")
    watchdog = json.loads((root / "evidence" / (args.name + ".log.json")).read_text())
    inspection = json.loads((root / "evidence" / ("inspect-" + args.name + ".log.json")).read_text())
    for job in [watchdog, inspection]:
        require(job["returncode"] == 0 and job["supervisor_failure"] is None and job["seconds"] < 180, "bounded clean lifecycle")
    require("G2_OFFLINE_FSCK_EXPORT_PASS" in (root / "evidence" / ("inspect-" + args.name + ".log")).read_text(), "read-only filesystem/export")
    issues = check_log_policy(raw, diagnostic=args.diagnostic)
    for marker in ["G2_ACCOUNT_KERNEL_POLICY_PASS", "G2_LAB_ROUND_PASS round=1", "G2_LAB_ROUND_PASS round=2",
                   "G2_GPU_CONTRACT_PASS host_visible_blob=false guest_ram_mmap=true gate2_go=false",
                   "G2_SLICE_PASS gate2_go=false", "G2_GUEST_RESULT exit=0"]:
        require(marker in raw, marker)
    events = []
    for line in raw.splitlines():
        if '{"' in line:
            try: events.append(json.loads(line[line.index('{"'):]))
            except json.JSONDecodeError: pass
    def named(name): return [i for i in events if i.get("event") == name]
    require(len(named("g2_guest_stopped")) == 1, "normal poweroff")
    started = named("g2_vm_started")
    require(len(started) == 1 and started[0]["cpus"] == 2 and started[0]["ram_bytes"] == 2 * 1024**3
            and started[0]["networks"] == 0, "one 2 CPU 2 GiB offline VM")
    providers = named("g2_metal_provider")
    require(len(providers) == 1 and providers[0]["unified_memory"] is True
            and providers[0]["gpu_feature_bits"] == 0 and providers[0]["g2_gate"] == "NOT_GO_PARTIAL", "Metal opt-in")
    maps, gpu = named("g2_vz_map_callback"), named("g2_metal_completed")
    unmaps = named("g2_vz_unmap_callback")
    require(len(maps) == len(gpu) == len(unmaps) == 34, "all map/GPU/unmap cycles")
    for index, (mapped, completed, unmapped) in enumerate(zip(maps, gpu, unmaps)):
        cycle = index % 17
        logical, offset, seed = ((cycle % 4 + 1) * 4096, cycle % 4 * 16384, cycle * 7919 + 117) if cycle < 16 else (4096, 0, 0xffffffff)
        require(mapped["success"] is True and mapped["cancelled"] is False and mapped["metal_backed"] is True
                and mapped["host_bytes"] == 16384 and mapped["logical"] == logical and mapped["offset"] == offset, "actual VZ map")
        require(completed["host_pointer"] == mapped["host_pointer"] and completed["window_offset"] == offset
                and completed["logical"] == logical and completed["seed"] == seed and completed["buffer_offset"] == 0
                and completed["submission"] == index + 1 and completed["cancelled"] is False, "same VZ/GPU allocation and exact pattern")
        check_completion(completed)
        require(unmapped["success"] is True and unmapped["cancelled"] is False, "VZ unmap")
    summaries = named("g2_lab_summary")
    expected = {"maps": 34, "unmaps": 34, "verified": 34, "rejected": 2, "failures": 0, "replies": 138,
                "resident_after_stop": 0, "pending_after_stop": 0, "host_allocations_after_stop": 0,
                "gpu_completed": 34, "gpu_pending_after_stop": 0,
                "backing_cleanup": {"allocations": 0, "metal_buffers": 0, "munmap_failures": 0}}
    require(len(summaries) == 1 and all(summaries[0].get(k) == v for k, v in expected.items()), "owned stop cleanup")
    require(len(named("g2_lab_driver_ok")) == 2 and all(i["host_page"] == 16384 for i in named("g2_lab_driver_ok")), "host page/generations")
    generations, active = {}, None
    for event in events:
        if event.get("event") == "g2_lab_reset":
            active = None
        elif event.get("event") == "g2_lab_driver_ok":
            active = event["generation"]
            require(active not in generations, "distinct actual driver generations")
            generations[active] = [0, 0, 0]
        elif event.get("event") in ["g2_vz_map_callback", "g2_metal_completed", "g2_vz_unmap_callback"]:
            require(active is not None, "callback in a current ready generation")
            index = ["g2_vz_map_callback", "g2_metal_completed", "g2_vz_unmap_callback"].index(event["event"])
            generations[active][index] += 1
    require(len(generations) == 2 and all(counts == [17, 17, 17] for counts in generations.values()), "17 current map/GPU/unmap cycles per generation")
    require(named("g2_gpu_driver_ok") and all(i["gpu_features"] == 0 and i["host_visible_regions"] == 0
            for i in named("g2_gpu_driver_ok")), "no unsupported standard features")
    require(len(named("g2_gpu_summary")) == 1 and named("g2_gpu_summary")[0]["failures"] == 0
            and named("g2_gpu_summary")[0]["resource_bytes"] == 0, "baseline GPU cleanup")
    for param in [1, 3, 4, 6]: require(f"G2_GPU_GETPARAM param={param} value=0" in raw, "capability remains off")
    for memory in [1, 2, 3]: require(f"G2_GPU_BLOB_REJECT_PASS memory={memory} errno=22" in raw, "blob remains rejected")
    exported = evidence / args.name
    kernel = (exported / "dmesg.txt").read_text()
    for marker in ["G2_SHARED_BEGIN guest_page=4096 host_granule=16384 region_id=1 cycles=16",
                   "G2_SHARED_COHERENCE_PASS cycles=16 callbacks=65 every_byte=true zero_padding=true direct_shared=true",
                   "G2_MAX_SEED_PASS seed=4294967295 next_seed=0 logical=4096 callbacks=69 zero_padding=true",
                   "G2_SHARED_REMOVE_PASS"]:
        require(kernel.count(marker) == 2, "actual exported kernel, not serial replay: " + marker)
    require((exported / "g2_shared62.c").read_bytes() == (root / "Guest/g2_shared62.c").read_bytes(), "actual guest source")
    manifest_file = evidence / (args.name + ".sources.json")
    manifest = json.loads(manifest_file.read_text())
    verifier = check_manifest(manifest, root.parent, diagnostic=args.diagnostic)
    clone = clone_record(root, metal=True, namespace=args.namespace)
    stopped(build / "root.ext4"); stopped(Path(clone["source"]))
    require(str(build / "g2-host") in manifest and "G2/MetalBacking.swift" in manifest, "bound signed host/Metal source")
    files = {}
    for name in ["g2_shared62.ko", "gpu-contract.elf"]:
        data = (exported / name).read_bytes()
        require(data[:4] == b"\x7fELF" and struct.unpack_from("<H", data, 18)[0] == 183, "real AArch64 guest binary")
        files[name] = hashlib.sha256(data).hexdigest()
    record = {"prerequisite": "PASS VZ/Metal workload only; NOT strict VM acceptance" if args.diagnostic else "PASS bounded VZ/Metal same-allocation GPU work", "g2_gate": "NOT_GO_PARTIAL",
              "vm_accepted": not args.diagnostic, "strict_lifecycle_issues": issues, "verifier_revision": verifier,
              "guest_vulkan": False, "standard_gpu_blob_context_fence": False, "summary": summaries[0],
              "inflight_reset_acceptance": False,
              "generation_cycles": generations,
              "lifecycle": watchdog, "inspection": inspection, "clone": clone, "guest_binaries": files,
              "manifest_sha256": hashlib.sha256(manifest_file.read_bytes()).hexdigest()}
    destination = exported / ("workload-diagnostic.json" if args.diagnostic else "acceptance.json")
    with destination.open("x") as output: json.dump(record, output, indent=2)
    print(json.dumps(record))


if __name__ == "__main__": main()
