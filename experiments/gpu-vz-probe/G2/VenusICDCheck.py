#!/usr/bin/env python3
"""Strict stock Arch Mesa ICD startup acceptance; no rendering/reset claim."""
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
            and drivers[0].get("capset_id") == 4 and drivers[0].get("blob_alignment") == 16384
            and drivers[0].get("region_bytes") == 2 * 1024**2
            and drivers[0].get("features_low", 0) & 0x39 == 0x39, "actual standard 16KiB alignment negotiation")
    for marker in ["G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
                   "vulkan-virtio 1:26.2.5-1", "vulkan-tools 1.4.363.0-1", "vulkan-icd-loader 1.4.363.0-1",
                   "5d8bc95a37949dfe35b731b1aa4ccb72ee16dd15409ae7234e9612b5a760921f  /usr/lib/libvulkan_virtio.so",
                   "G2_ICD_SUMMARY_RESULT exit=0", "G2_ICD_PROGRAM_RESULT exit=0", "G2_ICD_GUEST_RESULT exit=0",
                   "G2_ICD_CALL operation=vkCreateInstance result=0",
                   "G2_ICD_CALL operation=vkEnumeratePhysicalDevices_list result=0",
                   "G2_ICD_CALL operation=vkCreateDevice result=0", "G2_ICD_DEVICE_DESTROYED",
                   "G2_ICD_INSTANCE_DESTROYED", "G2_ICD_SMOKE_PASS app_memory_allocations=0 app_queue_submits=0 stock_icd=true",
                   "G2_ICD_SLICE_PASS guest_go_not_promoted=true"]:
        require(marker in raw, "Guest evidence missing: " + marker)
    require(re.search(r"G2_ICD_PHYSICAL [^\r\n]*vendor=4203 type=(?!4\b)\d+ driver_id=22 ", raw),
            "real native-backed Mesa Venus physical device, not software fallback")
    for marker in ["G2_ICD_FAIL", "g2_deadline", "g2_forced_stop", "g2_stop_callbacks_unsettled",
                   "g2_venus_cleanup_debt", "g2_venus_queue_failed", "g2_venus_map_rejected", "Kernel panic", "BUG:", "Oops:"]:
        require(marker not in raw, "failure marker: " + marker)
    replies = named("g2_venus_reply")
    require(replies and all(item["code"] < 0x1200 for item in replies), "all standard replies successful")
    maps = [item for item in replies if item["command"] == 0x208 and item["code"] == 0x1106]
    unmaps = [item for item in replies if item["command"] == 0x209 and item["code"] == 0x1100]
    require(len(maps) >= 2 and len(maps) == len(unmaps), "actual ICD transport maps and unmaps balanced")
    summaries = named("g2_venus_summary")
    summary = summaries[0] if len(summaries) == 1 else {}
    require(summary.get("replies") == len(replies), "every reply captured")
    require(summary.get("renderer_closed") is True
            and all(summary.get(key) == 0 for key in ("resources", "maps", "pins", "failures")), "native renderer closed without debt")
    require(0 < summary.get("peak_blob_bytes", 0) <= 2 * 1024**2, "bounded actual ICD transport storage")
    actual_maps = named("g2_venus_map_callback")
    actual_unmaps = named("g2_venus_unmap_callback")
    require(len(actual_maps) == len(maps) and len(actual_unmaps) == len(unmaps), "all actual VZ callbacks captured")
    by_serial = {item["serial"]: item for item in actual_maps}
    require(len(by_serial) == len(actual_maps), "distinct actual map serials")
    for item in actual_maps:
        require(item.get("success") is True and item["offset"] % 16384 == 0 and item["bytes"] % 16384 == 0
                and item["host_pointer"] % 16384 == 0 and item["offset"] + item["bytes"] <= item["aperture"] == 2 * 1024**2,
                "actual map pointer/alignment/aperture bounds")
        for other in actual_maps:
            if other["monotonic_ns"] < item["monotonic_ns"] and not any(
                    end["serial"] == other["serial"] and end["monotonic_ns"] < item["monotonic_ns"] for end in actual_unmaps):
                require(item["offset"] >= other["offset"] + other["bytes"]
                        or other["offset"] >= item["offset"] + item["bytes"], "live actual VZ aliases do not overlap")
    for item in actual_unmaps:
        mapped = by_serial.get(item["serial"], {})
        require(item.get("success") is True and all(item.get(key) == mapped.get(key) for key in
                    ("host_pointer", "offset", "bytes", "aperture"))
                and item["monotonic_ns"] > mapped.get("monotonic_ns", item["monotonic_ns"]),
                "actual same-backing unmap completion order")
    quiescent = named("g2_venus_renderer_quiescent")
    require(len(quiescent) == 2, "both actual native renderer sessions quiesced before VM stop")
    stops = named("g2_guest_stopped")
    require(len(stops) == 1 and all(events.index(item) < events.index(stops[0]) for item in quiescent),
            "actual native quiescence before Guest stop, not a post-exit counter")
    previous = 0
    for index, item in enumerate(quiescent, 1):
        require(item.get("renderer_closed") is True and item.get("native_opens") == item.get("native_closes") == index
                and all(item.get(key) == 0 for key in ("close_result", "contexts", "resources", "maps", "pins", "aliases", "alias_pending")),
                "actual renderer close with zero native/alias debt")
        matching = [event for event in actual_maps if previous < event["monotonic_ns"] < item["monotonic_ns"]]
        require(len(matching) == 2 and all(any(unmap["serial"] == event["serial"]
                    and unmap["monotonic_ns"] < item["monotonic_ns"] for unmap in actual_unmaps) for event in matching),
                "native close follows both completed VZ unmaps")
        previous = item["monotonic_ns"]
    require(summary.get("native_opens") == summary.get("native_closes") == 2 and summary.get("aliases") == 0,
            "final actual session and alias cleanup")
    require(len(named("g2_guest_stopped")) == 1, "normal Guest shutdown")
    changed = [name for name, digest in manifest.items()
               if hashlib.sha256(checked(root.parent / name).read_bytes()).hexdigest() != digest]
    require(not changed, "runtime input changed: " + ", ".join(changed))
    for name in (str(build / "g2-host"), "G2/Guest/venus-icd-smoke.c", "G2/Guest/venus-icd-run.sh", "G2/VenusICDCheck.py"):
        require(name in manifest, "source/binary binding missing: " + name)
    clone = clone_record(root, metal=True, namespace=args.namespace)
    stopped(build / "root.ext4")
    for path in clone["protected_images"]:
        stopped(Path(path))
    try:
        os.kill(job["owned_pid"], 0)
        require(False, "owned Host pid still present")
    except ProcessLookupError:
        pass
    record = {"accepted": not errors, "errors": errors, "scope": "stock Mesa ICD enumerate/create-device/destroy only",
              "guest_go": False, "rendering_acceptance": False, "inflight_reset_acceptance": False,
              "runtime": job, "summary": summary, "successful_vz_maps": len(maps), "successful_vz_unmaps": len(unmaps),
              "actual_map_callbacks": actual_maps, "actual_unmap_callbacks": actual_unmaps, "actual_native_quiescence": quiescent,
              "failed_replies": [item for item in replies if item["code"] >= 0x1200], "changed_runtime_inputs": changed,
              "guest_results": re.findall(r"G2_ICD_(?:SUMMARY|PROGRAM|GUEST)_RESULT exit=(\d+)", raw),
              "historical_images_unchanged_and_stopped": True, "owned_host_pid_absent": True,
              "clone_after": identity(build / "root.ext4"), "sha256": {str(path): hashlib.sha256(path.read_bytes()).hexdigest()
                  for path in (log, job_file, manifest_file, Path(__file__))}}
    with evidence.joinpath(args.name + ".icd-assessment.json").open("x") as output:
        json.dump(record, output, indent=2)
    print(json.dumps(record))
    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
