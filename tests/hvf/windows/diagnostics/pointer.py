#!/usr/bin/env python3
"""Read cursor-*.json from one or more run directories, never combining trials."""

import argparse
import json
import math
import os
from pathlib import Path
import stat


COUNT = 100  # tests/hvf/console/CursorTrial.swift, excluding calibration
STAMPS = ("enqueue", "published", "received", "presented")
STAGES = (("enqueue", "published"), ("published", "received"), ("enqueue", "received"),
          ("received", "presented"), ("published", "presented"), ("enqueue", "presented"))
SCOPE = ("Synthetic HID enqueue through BVFB and exact-sequence Metal presentedTime; "
         "not physical input, scanout or photon latency.")
MAX_BYTES = 128 * 1024


def _unique(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate JSON key")
    return obj


def _decode(data):
    if len(data) > MAX_BYTES:
        raise ValueError("oversized report")
    return json.loads(data.decode("utf-8"), object_pairs_hook=_unique)


def _read(path):
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError("not a regular file")
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as fp:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise ValueError("not a regular file")
        return _decode(fp.read(MAX_BYTES + 1))


def _stamp(value):
    # All four stamps share the host uptime domain; BVFB byte 48 is UInt64 ns.
    return (type(value) in (int, float) and 0 < value <= (2**64 - 1) / 1e9
            and math.isfinite(value))


def _validate_rows(rows):
    errors = []
    if any(type(row) is not dict for row in rows):
        return ["non-object row"]
    for field in STAMPS:
        missing = sum(field not in row for row in rows)
        if missing:
            errors.append(f"{field} missing in {missing} rows")
    previous = None
    for i, row in enumerate(rows):
        seq = row.get("sequence")
        if type(seq) is not int or not 0 < seq < 2**64 or seq % 2:
            return errors + [f"row {i+1}: invalid BVFB sequence"]
        if previous and seq <= previous["sequence"]:
            return errors + [f"row {i+1}: sequence did not increase"]
        for field in STAMPS:
            if field in row and not _stamp(row[field]):
                return errors + [f"row {i+1}: invalid {field} timestamp"]
        stamps = [row[key] for key in STAMPS if key in row]
        if stamps != sorted(stamps):
            return errors + [f"row {i+1}: timestamps out of order"]
        if previous and not errors:
            # CursorTrial waits for acceptance, not the asynchronous Metal callback.
            if previous["received"] > row["enqueue"]:
                return [f"row {i+1}: enqueue before previous receive"]
            if previous["presented"] >= row["presented"]:
                return [f"row {i+1}: presented time did not increase"]
            # advance() schedules the next step after emitting this one. Allow
            # 1 us for conversion of Double seconds to a dispatch deadline.
            delay = (176 + ((i - 1) * 37) % 89) / 1000
            if row["enqueue"] - previous["enqueue"] + 1e-6 < delay:
                return [f"row {i+1}: enqueue before scheduled step"]
        previous = row
    return errors


def _percentiles(rows, start, end):
    values = sorted((row[end] - row[start]) * 1000 for row in rows)
    return {f"p{p}": round(values[(p * len(values) + 99) // 100 - 1], 6) for p in (50, 95, 99)}


def trial(raw, report):
    """Validate in recorded order. Never return a partial stage distribution."""
    result = dict(raw=raw, status="rejected")
    errors = []
    if type(report) is not dict or report.get("kind") != "coast-pointer-v1":
        return dict(result, reasons=["invalid trial kind"])
    active = report.get("active")
    if type(active) is not bool or raw.startswith("cursor-base-" if active else "cursor-active-"):
        errors.append("invalid or inconsistent active mode")
    else:
        result["active"] = active
    if not isinstance(report.get("scope"), str) or not report["scope"].strip():
        errors.append("missing scope")
    if "error" in report:
        error = report["error"]
        errors.append("trial error: " + (error[:200] if isinstance(error, str) else "invalid record"))
    for field, expected in (("attempted", COUNT), ("missing", 0)):
        value = report.get(field)
        if type(value) is int:
            result[field] = value
        if type(value) is not int or value != expected:
            errors.append(f"{field} must be {expected}")
    rows = report.get("rows")
    if not isinstance(rows, list):
        return dict(result, reasons=errors + ["missing or invalid rows"])
    result["rows"] = len(rows)
    if len(rows) != COUNT:
        errors.append(f"expected {COUNT} rows")
    if ("attempted" in result and "missing" in result
            and result["attempted"] - result["missing"] != len(rows)):
        errors.append("attempted - missing differs from rows")
    if len(rows) <= COUNT:
        errors.extend(_validate_rows(rows))
    if errors:
        return dict(result, reasons=errors)
    return dict(result, status="complete", first_sequence=rows[0]["sequence"],
                last_sequence=rows[-1]["sequence"],
                ms={f"{a}_to_{b}": _percentiles(rows, a, b) for a, b in STAGES})


def analyze(runs):
    trials, errors = [], []
    for run in map(Path, runs):
        try:
            if not stat.S_ISDIR(run.lstat().st_mode):
                raise ValueError("not a run directory")
            paths = sorted(p for p in run.iterdir() if p.match("cursor-*.json"))
            if not paths:
                raise ValueError("no cursor-*.json")
        except (OSError, ValueError) as exc:
            errors.append(dict(run=str(run), reason=str(exc)))
            continue
        for path in paths:
            try:
                item = trial(path.name, _read(path))
            except (OSError, ValueError, RecursionError) as exc:
                item = dict(raw=path.name, status="rejected", reasons=[str(exc)])
            trials.append(dict(run=str(run), **item))
    complete = sum(t["status"] == "complete" for t in trials)
    return dict(scope=SCOPE, method="nearest-rank", complete=complete,
                rejected=len(trials) - complete, run_errors=errors, trials=trials)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", type=Path)
    parser.add_argument("--json", action="store_true", help="emit one JSON report")
    args = parser.parse_args(argv)
    result = analyze(args.runs)
    if args.json:
        print(json.dumps(result, allow_nan=False))
    else:
        print(SCOPE)
        print(f"nearest-rank ms: P50 P95 P99 | complete={result['complete']} rejected={result['rejected']}")
        for err in result["run_errors"]:
            print(f"{err['run']}: {err['reason']}")
        for t in result["trials"]:
            print(f"{t['run']}/{t['raw']} {t['status']} rows={t.get('rows', '?')} "
                  f"attempted={t.get('attempted', '?')} missing={t.get('missing', '?')}")
            for reason in t.get("reasons", []):
                print("  " + reason)
            for stage, stats in t.get("ms", {}).items():
                print(f"  {stage:24} {stats['p50']:9.3f} {stats['p95']:9.3f} {stats['p99']:9.3f}")
    return int(bool(result["run_errors"]) or not result["complete"])


if __name__ == "__main__":
    raise SystemExit(main())
