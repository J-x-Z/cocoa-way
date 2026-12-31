#!/usr/bin/env python3
"""Recheck four stopped VZ runs: one Host, driver, workload and ABBA order."""
import argparse
from collections import defaultdict
import json
from pathlib import Path
import re
import sys
import time
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "WineControl"))
import Orbit as orbit
from Orbit import checked, percentiles, require, sha

ORDER = ("backoff", "signal", "signal", "backoff")
ROW = re.compile(r"G2_FENCE" + r" ([0-9]{1,20})" * 13 + r"\n")
END = re.compile(r"G2_FENCE_END (backoff|signal) count=([0-9]+) errors=0 pending=0\n")


class Fence(NamedTuple):
    context: int
    ring: int
    token: int
    seq: int
    start: int
    queued: int
    returned: int
    waiting: int
    ready: int
    published: int
    observed: int
    waits: int
    timeouts: int


def split_log(raw, mode):
    # stderr and the Guest serial stream share the supervisor's file. A whole
    # fprintf can land between a Guest write and its CRLF. Never skip a frame.
    tokens = [Fence(*map(int, m.groups())) for m in ROW.finditer(raw)]
    require(END.findall(raw) == [(mode, str(len(tokens)))] and 0 < len(tokens) <= 2048,
            "missing, failed or mismatched timeline")
    stripped = END.sub("", ROW.sub("", raw))
    require("G2_FENCE" not in stripped, "malformed timeline")
    return stripped, tokens


def match(tokens, submits):
    outstanding = None
    previous = 0
    index = [0, 0]
    matched = []
    for t in tokens:
        require(t.ring in (0, 1) and t.context == 1 and t.waits >= t.timeouts and
                previous <= t.start <= t.published <= t.observed and t.start > 0,
                "invalid or overlapping fence interval")
        previous = t.observed
        index[t.ring] += 1
        require(t.token == t.seq == index[t.ring], "fence identity/order")
        if not t.ring:
            require(not any((t.queued, t.returned, t.waiting, t.ready)), "unexpected queue stamp")
            outstanding = t
            continue
        require(outstanding is not None and
                t.start <= t.queued <= t.returned <= t.waiting <= t.ready <= t.published,
                "missing nested control or out-of-order Vulkan call")
        matched.append((outstanding, t))
        outstanding = None
    require(index == [len(submits), 600], "unmatched Host fences")
    by_control = {c.token for c, _ in matched}
    for i, r in enumerate(submits, 1):
        require(r["context"] == 1 and r["ring"] == int(i in by_control)
                and (i not in by_control or r["fenced"] is True), "different virtio command order")
    return matched


def breakdown(pairs):
    # Host monotonic only. WaitForFences is CPU-visible driver progress,
    # not a GPU timestamp. The Vulkan submit here is the empty queue marker.
    return {
        "nested_control_work": [c.published - c.start for c, _ in pairs],
        "nested_control_notify": [c.observed - c.published for c, _ in pairs],
        "marker_until_queue": [g.queued - g.start for _, g in pairs],
        "marker_submit": [g.returned - g.queued for _, g in pairs],
        "handoff_to_waiter": [g.waiting - g.returned for _, g in pairs],
        "driver_wait": [g.ready - g.waiting for _, g in pairs],
        "publish_after_wait": [g.published - g.ready for _, g in pairs],
        "marker_notify": [g.observed - g.published for _, g in pairs],
        "two_notifies": [c.observed - c.published + g.observed - g.published for c, g in pairs],
        "host_nested_through_marker": [g.observed - c.start for c, g in pairs],
    }

def read_trial(n, mode, readiness, compile_path, host_sha, library):
    ns = f"metal-vz-graphics-offscreen-bench-orbit-{n}-720"
    build = ROOT / ".build" / ns
    paths = [build / f for f in orbit.FIXTURE] + [readiness, compile_path, library, orbit.BREW]
    log, status, manifest, attempt, job = orbit.verify_run(
        ROOT, ns, "run" + n, "venus-graphics", list(map(str, paths)))
    hashes = json.loads(manifest.read_text())
    clone = json.loads((manifest.parent / "clone.json").read_text())
    environment = json.loads(attempt.read_text())["owned_environment"]
    require(environment.get("G2_TIMELINE") == mode and hashes[str(build / "g2-host")] == host_sha and
            hashes[str(orbit.BREW)] == orbit.BREW_SHA and job["renderer"] == "MoltenVK" and
            all(hashes[str(build / f)] == h for f, h in orbit.FIXTURE.items()), "wrong arm or workload")
    # read_text translates partial line endings. Preserve raw CR/LF until
    # complete, atomic worker records have been removed from the shared log.
    raw, tokens = split_log(log.read_bytes().decode(errors="replace"), mode)
    checks, summary = orbit.host_checks(raw, job, benchmark=True, extent=orbit.HD)
    require(not checks.errors and raw.count("G2_ICD_GUEST_RESULT exit=0") == 1 and
            not checks.named("g2_present_window") and not checks.named("g2_bench_host"),
            "invalid offscreen boot: " + str(checks.errors))
    submits = [r for r in checks.named("g2_venus_reply") if r["command"] == 0x207]
    require(len(submits) == summary["submissions"], "different submission total")
    pairs = match(tokens, submits)
    scene, guest = orbit.samples(raw, "venus")
    require(len(guest) == len(pairs), "frame count")
    steady = pairs[15:]
    worst = max(range(15, len(guest)), key=lambda i: sum(guest[i][:2]))
    submit, wait, _, _ = guest[worst]
    data = {"run": n, "mode": mode, "source": clone["source"], "scene": scene, "summary": summary,
            "slowest_steady": {"frame_index_zero_based": worst, "guest_submit_ns": submit,
                               "guest_wait_ns": wait, "host_ns": {
                                   k: v[0] for k, v in breakdown([pairs[worst]]).items()}},
            "boot_sha256": [hashes[p] for p in (job["command"][7], job["command"][9])],
            "start_utc": job["started_utc"], "end_utc": job["finished_utc"],
            "evidence": {str(p): sha(p) for p in (log, status, manifest, attempt)},
            "fences": len(tokens), "timeouts": sum(t.timeouts for t in tokens),
            "wait_attempts": sum(t.waits for t in tokens),
            "guest": orbit.metrics(guest), "host_ms": {k: percentiles(v) for k, v in breakdown(steady).items()}}
    return data, guest, steady


def aggregate(guest, pairs):
    host = breakdown(pairs)
    samples = [s + w for i, (s, w, _, _) in enumerate(guest) if i % 600 >= 15]
    require(len(samples) == len(pairs), "same-frame sample count")
    slowest = sorted(range(len(pairs)), key=samples.__getitem__, reverse=True)[:(len(samples) + 19) // 20]
    return {"guest": orbit.metrics(guest),
            "host_ms": {k: percentiles(v) for k, v in host.items()},
            "host_ms_for_slowest_guest_5pct": {k: percentiles(v[i] for i in slowest) for k, v in host.items()}}


def compare(stage, runs):
    _, readiness = orbit.verify_stage(stage)
    ready = json.loads(readiness.read_text())
    host_sha = sha(checked(ready["signed_host"]), ready["artifacts_sha256"][ready["signed_host"]])
    receipt = checked(ready["guest_control_and_compile_receipt"])
    compile_job = json.loads(receipt.read_text())
    require(compile_job["pass"] and not compile_job["changed_inputs"] and compile_job["timeline"]
            and not compile_job["kosmickrisp"] and not compile_job["aether_present"], "unexpected renderer")
    lib = checked(Path(compile_job["build"]) / "src/libvirglrenderer.1.dylib")
    signature = sha(lib, compile_job["hashes"][str(lib)])
    require(len(set(runs)) == len(ORDER), "independent boots required")
    trials, guest, host = [], defaultdict(list), defaultdict(list)
    for n, mode in zip(runs, ORDER, strict=True):
        t, frames, pairs = read_trial(n, mode, readiness, receipt, host_sha, lib)
        require(not trials or (trials[-1]["end_utc"] <= t["start_utc"] and
                all(t[k] == trials[0][k] for k in ("source", "scene", "boot_sha256"))),
                "boot order or input mismatch")
        trials.append(t)
        guest[mode].extend(frames)
        host[mode].extend(pairs)
    return {"scope": "serial 720p orbit, readback, no drawable. Host marker wait is not pure GPU time.",
            "alignment": "1..600 matching ordered fences per run; distinct clocks, no timestamp subtraction across VM",
            "skip_initial_per_run": 15, "host_sha256": host_sha, "renderer_sha256": signature,
            "moltenvk_sha256": orbit.BREW_SHA, "checker_sha256": sha(__file__), "trials": trials,
            "groups": {m: aggregate(guest[m], host[m]) for m in guest}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", required=True)
    parser.add_argument("runs", nargs=4, metavar="NNN")
    args = parser.parse_args()
    require(all(re.fullmatch("[0-9]{3}", x) for x in (args.stage, *args.runs)), "three-digit jobs only")
    orbit.worktree_root(str(ROOT))
    with orbit.operation_lock(ROOT):
        result = compare(args.stage, args.runs)
        out = ROOT / "evidence" / f"timeline-{time.time_ns()}.json"
        with out.open("x") as f:
            json.dump(result, f, indent=2, allow_nan=False)
        print(out)
        for arm, section in result["groups"].items():
            print(arm, section["guest"]["submit_to_fence_ms"], section["host_ms"]["marker_notify"])
