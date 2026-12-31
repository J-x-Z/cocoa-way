#!/usr/bin/env python3
"""Real owned Guest producer SIGKILL while native GPU is timeline-gated."""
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


def contexts_follow_first_close(events):
    contexts = [i for i, event in enumerate(events) if event.get("event") == "g2_venus_reply" and event.get("command") == 0x200]
    closes = [i for i, event in enumerate(events) if event.get("event") == "g2_venus_renderer_quiescent"]
    return len(contexts) == 3 and bool(closes) and all(i > closes[0] for i in contexts[1:])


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
    events = [json.loads(s) for s in re.findall(r'\{[^{}\r\n]*"event"[^{}\r\n]*\}', raw)]
    def named(name): return [e for e in events if e.get("event") == name]
    errors = []
    def require(good, label):
        if not good: errors.append(label)
    require(job["returncode"] == 0 and job["supervisor_failure"] is None and job["seconds"] < 180
            and job["growth_limit"] == 256 * 1024**2, "bounded normal Host exit")
    starts = named("g2_vm_started")
    require(len(starts) == 1 and starts[0].get("cpus") == 2 and starts[0].get("ram_bytes") == 2 * 1024**3
            and starts[0].get("networks") == 0, "one offline 2 CPU / 2 GiB VM")
    for marker in ("Kernel panic", "BUG:", "Oops:", "g2_deadline", "g2_forced_stop", "g2_stop_callbacks_unsettled",
                   "g2_venus_cleanup_debt", "g2_venus_gpu_debt", "g2_venus_reset_debt", "g2_venus_queue_failed",
                   "g2_venus_reset_gate_safety_release", "g2_venus_map_rejected", "g2_venus_reset_arm_failed"):
        require(marker not in raw, "failure marker: " + marker)
    armed, held, releases = named("g2_venus_fault_armed"), named("g2_venus_fault_gate_observed"), named("g2_venus_gate_release")
    for items in (armed, held):
        require(len(items) == 1 and items[0].get("native_fence_status") == errno.EAGAIN and items[0].get("pins") == 2
                and items[0].get("aliases") == 2, "actual incomplete GPU fence retains both pins/aliases")
    killed = "G2_FAULT_OLD_PRODUCER_REAPED status=137"
    require(killed in raw and "G2_FAULT_NATIVE_DRAINED" in raw, "actual owned SIGKILL and drained checkpoint")
    if armed and held and killed in raw:
        require(raw.index('"g2_venus_fault_armed"') < raw.index(killed) < raw.index('"g2_venus_fault_gate_observed"'),
                "Guest death reaped between real not-ready observations, before signal")
    require(len(releases) == 1 and releases[0].get("status") == 0 and releases[0].get("actual_live_resets") == 0,
            "standard drain signal, not a fake/physical reset")
    require(not named("g2_venus_actual_live_reset") and not named("g2_venus_reset_requested"), "fault case did not substitute a reset")
    require(raw.count("G2_VENUS_GUEST_PASS checks=16399 allocations=1 frees=1") == 2
            and "G2_FAULT_SLICE_PASS workers=2 rounds=1 completed=2" in raw, "two new real contexts/readbacks after fault cleanup")
    pending, done = named("g2_venus_gpu_pending"), named("g2_venus_gpu_settled")
    require(len(pending) == len(done) == 3, "old faulted plus two new native fences actually completed")
    quiescent = named("g2_venus_renderer_quiescent")
    require(len(quiescent) >= 2 and all(e.get("renderer_closed") is True and e.get("resident_bytes", 0) > 0
            and all(e.get(k) == 0 for k in ("close_result", "contexts", "resources", "maps", "pins", "aliases", "alias_pending"))
            for e in quiescent), "actual native closes and zero fault cleanup debt")
    require(contexts_follow_first_close(events), "replacement contexts follow old native finalization")
    active = {}
    maps, unmaps = named("g2_venus_map_callback"), named("g2_venus_unmap_callback")
    require(len(maps) == len(unmaps) == 6, "six real VZ map/unmap pairs")
    for e in events:
        if e.get("event") == "g2_venus_map_callback":
            require(e["success"] is True and e["bytes"] > 0 and e["offset"] >= 0
                    and all(e[k] % 16384 == 0 for k in ("host_pointer", "offset", "bytes"))
                    and e["offset"] + e["bytes"] <= e["aperture"] == 1024**2, "actual map alignment/bounds")
            require(e["serial"] not in active and all(e["offset"] >= old["offset"] + old["bytes"]
                    or old["offset"] >= e["offset"] + e["bytes"] for old in active.values()), "no overlapping aliases")
            active[e["serial"]] = e
        if e.get("event") == "g2_venus_unmap_callback":
            mapped = active.pop(e["serial"], {})
            require(e["success"] is True and all(e.get(k) == mapped.get(k) for k in ("host_pointer", "offset", "bytes", "aperture")), "actual same-backing unmap")
    require(not active, "no aliases left")
    if done:
        require(all(events.index(e) > events.index(done[0]) for e in unmaps if e["serial"] in (1, 2)), "faulted aliases retained until actual GPU settlement")
    replies = named("g2_venus_reply")
    require(replies and all(e["code"] < 0x1200 for e in replies), "no protocol error substituted for fault cleanup")
    summaries = named("g2_venus_summary")
    summary = summaries[0] if len(summaries) == 1 else {}
    require(summary.get("renderer_closed") is True and summary.get("gpu_context_fences") == 3 and summary.get("actual_live_resets") == 0
            and summary.get("replies") == len(replies) and summary.get("native_opens") == summary.get("native_closes") == len(quiescent)
            and all(summary.get(k) == 0 for k in ("resources", "maps", "pins", "aliases", "failures")), "native/alias zero final cleanup")
    require("G2_RESET_GUEST_RESULT exit=0" in raw and len(named("g2_guest_stopped")) == 1, "normal Guest shutdown")
    changed = [name for name, digest in manifest.items() if hashlib.sha256(checked(root.parent / name).read_bytes()).hexdigest() != digest]
    require(not changed, "source-bound runtime unchanged")
    for path in ("G2/VenusFaultCheck.py", "G2/Guest/venus-reset-run.sh", str(build / "g2-host")):
        require(path in manifest, "source binding: " + path)
    clone = clone_record(root, metal=True, namespace=args.namespace)
    for path in [build / "root.ext4", *map(Path, clone["protected_images"])]: stopped(path)
    try: os.kill(job["owned_pid"], 0); require(False, "owned Host pid remains")
    except ProcessLookupError: pass
    record = {"accepted": not errors, "errors": errors, "runtime": job, "summary": summary,
              "scope": "real owned Guest SIGKILL before native completion; not GPU hardware crash/reset or forced VM stop",
              "changed_inputs": changed, "quiescent": quiescent, "clone_after": identity(build / "root.ext4"),
              "guest_go": False, "sha256": {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in (log, job_file, source_file, Path(__file__))}}
    with (evidence / (args.name + ".fault-assessment.json")).open("x") as output: json.dump(record, output, indent=2)
    print(json.dumps(record))
    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
