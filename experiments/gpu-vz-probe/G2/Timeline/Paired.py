#!/usr/bin/env python3
"""Reopen four interleaved Orbit VM + native + Wine trials, never run a new client."""
import argparse
from collections import defaultdict
from datetime import datetime
import json
from pathlib import Path
import re
import time

from Compare import ORDER, ROOT, checked, compare, orbit, require, sha


def parse(pairs):
    matches = [re.fullmatch(r"([0-9]{3}):(sample-[0-9]{19})", s) for s in pairs]
    require(len(matches) == len(ORDER) and all(matches), "expected four NNN:sample-<ns>")
    runs, names = zip(*(m.groups() for m in matches))
    require(len(set(names)) == len(set(runs)) == len(ORDER), "repeated trial")
    return runs, names


def interval(trial, first, order, start_ns, completed_ns, end_ns):
    # Supervisor records have second granularity. Use wall times only to
    # reject stale or visibly overlapping pairings, never to measure latency.
    require(tuple(order) == (orbit.ARMS if first else orbit.ARMS[::-1]), "different control order")
    stamps = [start_ns, *completed_ns, end_ns]
    require(stamps == sorted(stamps), "control files out of order")
    vm = tuple(int(datetime.fromisoformat(trial[k].replace("Z", "+00:00")).timestamp())
               for k in ("start_utc", "end_utc"))
    native = (start_ns // 10**9, end_ns // 10**9)
    a, b = (vm, native) if first else (native, vm)
    require(a[0] <= a[1] <= b[0] <= b[1] and b[1] - a[0] <= 120, "not adjacent trials")
    return a[0], b[1]


def paired(stage, directory, pairs):
    runs, names = parse(pairs)
    directory = checked(directory, directory=True)
    label = re.fullmatch(r"orbit-([0-9]{3})", directory.name)
    require(label and directory.parent.name == orbit.OUT.name, "expected Orbit controls")
    older = directory.parent.parent / ("venus-graphics-stage" + label[1])
    signature = orbit.binaries(checked(older, directory=True), directory)
    data = compare(stage, runs)
    pooled = defaultdict(lambda: defaultdict(list))
    devices, previous = set(), 0
    for i, (trial, name) in enumerate(zip(data["trials"], names, strict=True)):
        d = checked(directory / name, directory=True)
        order, rows, paths = orbit.read_controls(d, signature)
        start, end = interval(trial, i % 2 == 0, order, int(name.split("-")[1]),
                              [(d / (role + ".log")).stat().st_mtime_ns for role in order],
                              paths[0].stat().st_mtime_ns)
        require(previous <= start, "overlapping pairs")
        previous = end
        trial["controls"] = {"sample": name, "order": order, "vm_first": i % 2 == 0,
                             "sha256": {str(p): sha(p) for p in paths}}
        for role, (scene, frames) in rows.items():
            require(scene["probe"] == trial["scene"]["probe"], "different animation or pixels")
            devices.add(scene["gpu_id"])
            trial["controls"][role] = orbit.metrics(frames)
            pooled[trial["mode"]][role].extend(frames)
    require(len(devices) == 1, "changed control GPU")
    for mode, controls in pooled.items():
        data["groups"][mode]["controls"] = {k: orbit.metrics(v) for k, v in controls.items()}
    data.update(pair_checker_sha256=sha(__file__), reader_sha256=sha(orbit.__file__),
                control_build_sha256=signature, control_device=devices.pop(),
                limits="Sequential trials. No WSI, input or display; not game FPS. No cross-clock deltas.")
    return data


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--stage", required=True)
    p.add_argument("--controls", type=Path, required=True)
    p.add_argument("pairs", nargs=4)
    a = p.parse_args()
    require(re.fullmatch("[0-9]{3}", a.stage), "three-digit revision only")
    orbit.worktree_root(str(ROOT))
    with orbit.operation_lock(ROOT):
        result = paired(a.stage, a.controls, a.pairs)
        out = ROOT / "evidence" / f"paired-{time.time_ns()}.json"
        with out.open("x") as f:
            json.dump(result, f, indent=2, allow_nan=False)
        print(out)
