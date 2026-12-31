#!/usr/bin/env python3
"""Strict standard ID16 Venus slice acceptance, never general Guest GO/reset."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
from Paths import checked, clone_record, identity, lab_paths, stopped, worktree_root


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--namespace", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"run[0-9]{1,3}", args.name):
        parser.error("owned run name required")
    root = worktree_root(str(Path(__file__).resolve().parent))
    build, evidence = lab_paths(root, metal=True, namespace=args.namespace)
    log = checked(root / "evidence" / (args.name + ".log"))
    job_file = checked(log.with_suffix(".log.json"))
    manifest_file = checked(evidence / (args.name + ".sources.json"))
    raw = log.read_text(errors="replace")
    job = json.loads(job_file.read_text())
    manifest = json.loads(manifest_file.read_text())
    events = [json.loads(item) for item in re.findall(r'\{[^{}\r\n]*"event"[^{}\r\n]*\}', raw)]
    def named(name):
        return [item for item in events if item.get("event") == name]
    errors = []
    def require(value, label):
        if not value:
            errors.append(label)
    require(job["returncode"] == 0 and job["supervisor_failure"] is None
            and job["seconds"] < 180 and job["growth_limit"] == 256 * 1024**2,
            "bounded normal Host exit")
    starts = named("g2_vm_started")
    require(len(starts) == 1 and starts[0].get("cpus") == 2
            and starts[0].get("ram_bytes") == 2 * 1024**3 and starts[0].get("networks") == 0,
            "one offline 2 CPU / 2 GiB VM")
    drivers = named("g2_venus_driver_ok")
    require(len(drivers) == 1 and drivers[0].get("device_id") == 16
            and drivers[0].get("capset_id") == 4, "actual ID16 driver negotiation")
    for marker in ["G2_VENUS_GUEST_OPEN status=0 ", "G2_VENUS_GUEST_GPU_PASS submissions=1 fence=1 bytes=16384 filled=8192 ",
                   "G2_VENUS_GUEST_PASS checks=", "allocations=1 frees=1 standard_id16=true private_id62=false",
                   "G2_VENUS_SLICE_PASS guest_go_not_promoted=true", "G2_VENUS_GUEST_RESULT exit=0"]:
        require(marker in raw, "Guest evidence missing: " + marker)
    for marker in ["G2_VENUS_GUEST_FAIL", "g2_deadline", "g2_forced_stop", "g2_stop_callbacks_unsettled",
                   "g2_venus_cleanup_debt", "g2_venus_queue_failed", "Kernel panic", "BUG:", "Oops:"]:
        require(marker not in raw, "failure marker: " + marker)
    replies = named("g2_venus_reply")
    require(replies and all(item["code"] < 0x1200 for item in replies), "all standard command replies successful")
    maps = [item for item in replies if item["command"] == 0x208 and item["code"] == 0x1106]
    require(len(maps) == 2, "two actual VZ map callbacks acknowledged")
    summaries = named("g2_venus_summary")
    summary = summaries[0] if len(summaries) == 1 else {}
    require(summary.get("replies") == len(replies), "every command reply captured")
    require(summary.get("submissions", 0) > 0 and summary.get("gpu_context_fences") == 1,
            "actual renderer ring-1 GPU fence")
    require(summary.get("renderer_closed") is True
            and all(summary.get(key) == 0 for key in ("resources", "maps", "pins", "failures")),
            "closed native renderer with zero resources/maps/pins/failures")
    require(len(named("g2_guest_stopped")) == 1, "one normal Guest shutdown")
    changed = [name for name, digest in manifest.items()
               if hashlib.sha256(checked(root.parent / name).read_bytes()).hexdigest() != digest]
    require(not changed, "runtime inputs changed since launch: " + ", ".join(changed))
    for key in (str(build / "g2-host"), str(root / ".build/venus-guest-stage/venus-queue.aarch64"),
                "G2/Renderer/GuestDevice.swift", "G2/Renderer/GuestBoundary.swift"):
        require(key in manifest, "source/binary binding missing: " + key)
    clone = clone_record(root, metal=True, namespace=args.namespace)
    stopped(build / "root.ext4")
    for path in clone["protected_images"]:
        stopped(Path(path))
    try:
        os.kill(job["owned_pid"], 0)
        require(False, "owned Host pid still present")
    except ProcessLookupError:
        pass
    destination = evidence / (args.name + ".assessment.json")
    record = {"accepted": not errors, "errors": errors, "scope": "standard Venus buffer/fill slice only",
              "guest_go": False, "inflight_reset_acceptance": False, "runtime": job,
              "guest_result": re.findall(r"G2_VENUS_GUEST_RESULT exit=(\d+)", raw),
              "guest_gpu_pass": "G2_VENUS_GUEST_GPU_PASS" in raw, "summary": summary,
              "successful_vz_maps": len(maps), "failed_replies": [item for item in replies if item["code"] >= 0x1200],
              "changed_runtime_inputs": changed, "historical_images_unchanged_and_stopped": True,
              "owned_host_pid_absent": True, "clone_after": identity(build / "root.ext4"),
              "sha256": {str(path): hashlib.sha256(path.read_bytes()).hexdigest()
                         for path in (log, job_file, manifest_file, Path(__file__))}}
    with destination.open("x") as output:
        json.dump(record, output, indent=2)
    print(json.dumps(record))
    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
