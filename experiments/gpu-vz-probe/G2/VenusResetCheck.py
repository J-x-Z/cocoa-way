#!/usr/bin/env python3
"""Strict owned standard-ID16 live reset and bounded repeated-load evidence."""
import argparse
import errno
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
    if not re.fullmatch(r"run[0-9]{1,3}", args.name): parser.error("owned run required")
    root = worktree_root(str(Path(__file__).resolve().parent))
    build, evidence = lab_paths(root, metal=True, namespace=args.namespace)
    log = checked(root / "evidence" / (args.name + ".log"))
    job_file = checked(log.with_suffix(".log.json"))
    source_file = checked(evidence / (args.name + ".sources.json"))
    raw = log.read_text(errors="replace")
    job, manifest = json.loads(job_file.read_text()), json.loads(source_file.read_text())
    events = [json.loads(item) for item in re.findall(r'\{[^{}\r\n]*"event"[^{}\r\n]*\}', raw)]
    def named(name): return [item for item in events if item.get("event") == name]
    errors = []
    def require(good, label):
        if not good: errors.append(label)
    require(job["returncode"] == 0 and job["supervisor_failure"] is None and job["seconds"] < 180
            and job["growth_limit"] == 256 * 1024**2, "bounded normal Host exit")
    starts = named("g2_vm_started")
    require(len(starts) == 1 and starts[0].get("cpus") == 2 and starts[0].get("ram_bytes") == 2 * 1024**3
            and starts[0].get("networks") == 0, "one offline 2 CPU / 2 GiB VM")
    for marker in ("Kernel panic", "Oops:", "BUG:", "g2_deadline", "g2_forced_stop", "g2_stop_callbacks_unsettled",
                   "g2_venus_cleanup_debt", "g2_venus_gpu_debt", "g2_venus_reset_debt", "g2_venus_queue_failed",
                   "g2_venus_map_rejected", "g2_venus_reset_gate_safety_release", "g2_venus_reset_arm_failed"):
        require(marker not in raw, "failure marker: " + marker)
    require("G2_RESET_GUEST_RESULT exit=0" in raw and len(named("g2_guest_stopped")) == 1, "normal Guest shutdown")
    require("G2_RESET_OLD_PRODUCER_REAPED status=137" in raw and "G2_RESET_UNBOUND device=" in raw
            and "G2_RESET_REBOUND device=" in raw, "real owned old producer termination and driver unbind/rebind")
    pairs = re.findall(r"G2_RESET_LOAD worker=(\d+) round=(\d+)", raw)
    require(len(pairs) == 32 and set(pairs) == {(str(w), str(r)) for w in (1, 2) for r in range(1, 17)}, "two real producers, 16 successful rounds each")
    require(raw.count("G2_VENUS_GUEST_PASS checks=16399 allocations=1 frees=1") == 32, "32 complete every-byte GPU readbacks and native frees")
    require("G2_RESET_SLICE_PASS workers=2 rounds=16 completed=32 private_id62=false" in raw, "bounded load completed")
    requests, resets, settled = named("g2_venus_reset_requested"), named("g2_venus_actual_live_reset"), named("g2_venus_reset_settled")
    require(len(requests) == len(resets) == 1, "one actual live VZ reset, not just a request")
    if len(resets) == 1:
        reset = resets[0]
        require(reset.get("native_fence_status") == errno.EAGAIN and reset.get("pins", 0) >= 2
                and reset.get("maps", 0) >= 2 and reset.get("aliases", 0) >= 2 and reset.get("token") == 1,
                "actual reset callback while real GPU fence EAGAIN and native/VZ pages pinned")
    releases = named("g2_venus_gate_release")
    require(len(releases) == 1 and releases[0].get("status") == 0 and releases[0].get("actual_live_resets") == 1,
            "standard signal only after actual reset")
    require(len(settled) == 1 and all(settled[0].get(k) == 0 for k in ("resources", "maps", "pins")), "one fully drained reset settlement")
    pending, gpu_done = named("g2_venus_gpu_pending"), named("g2_venus_gpu_settled")
    require(len(pending) == len(gpu_done) == 33, "33 actual async submissions/fence settlements, including retired workload")
    retired = named("g2_venus_retired_gpu_readback")
    require(len(retired) == 1 and retired[0].get("matched") == 1 and retired[0].get("bytes") == 16384,
            "old pinned native page verified after actual completion before unmap")
    if all(len(items) >= 1 for items in (pending, requests, resets, releases, retired, gpu_done, settled)):
        order = [events.index(items[0]) for items in (pending, requests, resets, releases, retired, gpu_done, settled)]
        require(order == sorted(set(order)), "pending -> real reset -> signal -> readback/fence -> single settlement order")
        contexts = [e for e in named("g2_venus_reply") if e["command"] == 0x200]
        require(len(contexts) == 33 and all(events.index(e) > events.index(settled[0]) for e in contexts[1:]), "new contexts only after old generation settled")
        require(not any(e["command"] == 0x207 and e.get("ring") == 1 and e.get("generation") == contexts[0].get("generation")
                        for e in named("g2_venus_reply")), "no stale old-generation GPU ACK")
    active = {}
    maps, unmaps = named("g2_venus_map_callback"), named("g2_venus_unmap_callback")
    require(len(maps) == len(unmaps) == 66, "66 real VZ map/unmap pairs including reset debt")
    for event in events:
        if event.get("event") == "g2_venus_map_callback":
            require(event["success"] is True and event["bytes"] > 0 and event["offset"] >= 0
                    and all(event[k] % 16384 == 0 for k in ("host_pointer", "offset", "bytes"))
                    and event["offset"] + event["bytes"] <= event["aperture"] == 1024**2, "actual alias bounds/alignment")
            require(event["serial"] not in active and all(event["offset"] >= old["offset"] + old["bytes"]
                    or old["offset"] >= event["offset"] + event["bytes"] for old in active.values()), "no overlapping live aliases")
            active[event["serial"]] = event
        if event.get("event") == "g2_venus_unmap_callback":
            mapped = active.pop(event["serial"], {})
            require(event["success"] is True and all(event.get(k) == mapped.get(k) for k in ("host_pointer", "offset", "bytes", "aperture")), "same-backing real unmap")
    require(not active, "zero actual live aliases")
    if retired:
        old_unmaps = [e for e in unmaps if e["serial"] in (1, 2)]
        require(len(old_unmaps) == 2 and all(events.index(e) > events.index(retired[0]) for e in old_unmaps), "old aliases retained through GPU completion/readback")
    replies = named("g2_venus_reply")
    require(replies and all(e["code"] < 0x1200 for e in replies), "no unimplemented/error reply substituted for success")
    summaries = named("g2_venus_summary")
    summary = summaries[0] if len(summaries) == 1 else {}
    require(summary.get("renderer_closed") is True and summary.get("actual_live_resets") == 1
            and summary.get("gpu_context_fences") == 33 and summary.get("replies") == len(replies)
            and all(summary.get(k) == 0 for k in ("resources", "maps", "pins", "aliases", "failures")), "actual final native/alias zero cleanup")
    require(summary.get("native_opens") == summary.get("native_closes") and summary.get("native_closes", 0) >= 2, "all actual native sessions closed")
    quiescent = named("g2_venus_renderer_quiescent")
    require(len(quiescent) == summary.get("native_closes") and all(e.get("renderer_closed") is True
            and all(e.get(k) == 0 for k in ("close_result", "contexts", "resources", "maps", "pins", "aliases", "alias_pending"))
            and e.get("resident_bytes", 0) > 0 for e in quiescent), "zero-owned-debt checkpoints and real resident-memory measurements")
    changed = [raw for raw, digest in manifest.items() if hashlib.sha256(checked(root.parent / raw).read_bytes()).hexdigest() != digest]
    require(not changed, "source/binary inputs unchanged")
    for raw in ("G2/VenusResetCheck.py", "G2/Guest/venus-reset-run.sh", str(build / "g2-host")):
        require(raw in manifest, "source binding missing: " + raw)
    clone = clone_record(root, metal=True, namespace=args.namespace)
    for path in [build / "root.ext4", *map(Path, clone["protected_images"])]: stopped(path)
    try:
        os.kill(job["owned_pid"], 0); require(False, "owned Host pid remains")
    except ProcessLookupError: pass
    record = {"accepted": not errors, "errors": errors, "scope": "one real live reset plus 2x16 buffer rounds; no physical GPU crash/general Vulkan/long soak",
              "runtime": job, "summary": summary, "changed_inputs": changed, "quiescent": quiescent,
              "actual_resets": resets, "gpu_submissions": len(pending), "maps": len(maps), "unmaps": len(unmaps),
              "guest_go": False, "physical_gpu_reset": False, "clone_after": identity(build / "root.ext4"),
              "sha256": {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in (log, job_file, source_file, Path(__file__))}}
    with (evidence / (args.name + ".reset-assessment.json")).open("x") as output: json.dump(record, output, indent=2)
    print(json.dumps(record))
    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
