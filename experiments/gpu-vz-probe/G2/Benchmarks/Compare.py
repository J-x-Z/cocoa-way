#!/usr/bin/env python3
"""Compare saved frame intervals only. JSON to stdout; no launches or file writes."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import sys

sys.dont_write_bytecode = True
UNITS = {"display": "FPS", "host_receipt": "receipts/s", "guest_commit": "commits/s",
         "serial_period": "iterations/s"}
CONTROLS = "app version scene resolution quality device pacing sampling".split()
TELEMETRY = ("input_latency_ms cpu_time_ms gpu_time_ms memory_bytes power_w "
             "shader_stutter_ms resource_allocations copy_bandwidth_GB_s").split()


def known(value):
    return isinstance(value, str) and value.strip().lower() not in ("", "unknown", "n/a", "unrecorded", "missing")


def distribution(samples, *, intervals=False):
    if not isinstance(samples, list) or not samples or any(
            type(x) not in (int, float) or not math.isfinite(x) or x < (1 if intervals else 0)
            for x in samples):
        raise ValueError("need finite intervals >= 1 ns or nonnegative telemetry samples")
    values = sorted(samples)
    n = len(values)
    scale = 1e6 if intervals else 1
    stats = {f"p{p}": round(values[(n * p - 1) // 100] / scale, 6) for p in (50, 95, 99)}
    return values, dict(n=n, mean=round(math.fsum(values) / n / scale, 6), **stats)


def cadence(boundary, clock, samples):
    values, ms = distribution(samples, intervals=True)
    n = len(values)
    rate = {"unit": UNITS[boundary], "average": round(n * 1e9 / math.fsum(values), 6)}
    for key, minimum in (("low_1pct", 100), ("low_0_1pct", 1000)):
        k = n // minimum
        rate[key] = dict(tail_n=k, minimum_n=minimum,
                         value=round(k * 1e9 / math.fsum(values[-k:]), 6) if k else None)
    return dict(clock=clock, interval_ms=ms, rate=rate)


def summarize(row):
    if not known(row["run"]) or not known(row["backend"]) or not isinstance(row["controls"], dict):
        raise ValueError("expected run, backend and controls")
    if any(v is not None and not isinstance(v, str) for v in row["controls"].values()):
        raise ValueError("control values must be strings or null")
    if not row["intervals"] or not set(row["intervals"]) <= UNITS.keys():
        raise ValueError("unknown or missing timing boundary")
    metrics = {name: cadence(name, *pair) for name, pair in row["intervals"].items()}
    metrics.setdefault("display", None)
    return {**row, "intervals": metrics,
            "telemetry": {**dict.fromkeys(TELEMETRY), **row.get("telemetry", {})}}


def load_series(path):
    raw = path.read_bytes()
    data = json.loads(raw)
    if not isinstance(data, dict) or not isinstance(data.get("telemetry", {}), dict) or data.keys() - {
            "run", "backend", "controls", "boundary", "clock", "intervals_ns", "telemetry"}:
        raise ValueError("unexpected series format")
    clock = data.get("clock")
    if clock is not None and not known(clock):
        raise ValueError("use a named clock or null")
    telemetry = {}
    for key, item in data.get("telemetry", {}).items():
        if key not in TELEMETRY or not known(item["clock"]):
            raise ValueError("unknown metric or unnamed telemetry clock: " + key)
        telemetry[key] = dict(clock=item["clock"], **distribution(item["values"])[1])
    return dict(run=data["run"], backend=data["backend"], controls=data["controls"],
                intervals={data["boundary"]: (clock, data["intervals_ns"])}, telemetry=telemetry,
                evidence={"file": str(path), "sha256": hashlib.sha256(raw).hexdigest()})


def compare(a, b, *, serial_pair=False):
    left, right = a["controls"], b["controls"]
    reasons = []
    for key in sorted(set(CONTROLS) | left.keys() | right.keys()):
        if not known(left.get(key)) or not known(right.get(key)):
            reasons.append("unknown control: " + key)
        elif left[key] != right[key]:
            reasons.append("different control: " + key)
    x, y = a["intervals"], b["intervals"]
    boundaries = {k for k in x if x[k]}
    if boundaries != {k for k in y if y[k]}:
        reasons.append("different timing boundaries")
    for k in sorted(boundaries.intersection(k for k in y if y[k])):
        if not known(x[k]["clock"]) or not known(y[k]["clock"]):
            reasons.append("missing clock or series: " + k)
        elif x[k]["clock"] != y[k]["clock"] and not (serial_pair and k == "serial_period"):
            reasons.append("different clocks: " + k)
    result = dict(reference=a["run"], candidate=b["run"], comparable=not reasons, reasons=reasons)
    if not reasons:
        result["candidate_minus_reference_ms"] = {
            k: {p: round(y[k]["interval_ms"][p] - x[k]["interval_ms"][p], 6)
                for p in ("mean", "p50", "p95", "p99")} for k in sorted(boundaries)}
        if serial_pair:
            result["scope"] = "Matched serial work only; different timers and runtime paths, not display FPS."
    return result


def group(name, rows, *, serial_pair=False):
    runs = [summarize(row) for row in rows]
    if not runs or len({r["run"] for r in runs}) != len(runs):
        raise ValueError("expected distinct run IDs")
    return dict(group=name, runs=runs,
                comparisons=[compare(runs[0], r, serial_pair=serial_pair) for r in runs[1:]])


def table(groups):
    print("Boundary | n | p50/p95/p99 ms | avg / 1% low / 0.1% low | unit | clock")
    for g in groups:
        print("[" + g["group"] + "]")
        for row in g["runs"]:
            print(row["run"], row["backend"])
            for name, metric in row["intervals"].items():
                if metric is None:
                    print("  display FPS: unavailable")
                    continue
                ms, rate = metric["interval_ms"], metric["rate"]
                pct = "/".join(f"{ms[k]:.3f}" for k in ("p50", "p95", "p99"))
                values = [rate["average"], rate["low_1pct"]["value"], rate["low_0_1pct"]["value"]]
                rates = " / ".join("-" if v is None else f"{v:.3f}" for v in values)
                print(f"  {name} | {ms['n']} | {pct} | {rates} | {rate['unit']} | {metric['clock'] or 'unknown'}")
        for pair in g["comparisons"]:
            if not pair["comparable"]:
                print("  Not comparable:", pair["candidate"], ", ".join(pair["reasons"]))
    print("Within groups only. - = insufficient samples. No physical scanout verification.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--table", action="store_true", help="compact cadence view instead of full JSON")
    parser.add_argument("--series", nargs="+", type=Path, help="JSON files, first is reference")
    parser.add_argument("--stress", nargs=4, help="four sealed ABBA tokens, e.g. p019 a020 a021 p022")
    parser.add_argument("--wine", nargs="+", help="WineControl pair-IDs, one matched comparison per pair")
    parser.add_argument("--venus", nargs="+", help="FHD offscreen run numbers with direct controls")
    parser.add_argument("--wsi", nargs="+", action="append", help="one group of short FHD timed Wayland runs")
    args = parser.parse_args()
    groups = []
    try:
        if args.series:
            groups.append(group("supplied; controls are caller declarations", map(load_series, args.series)))
        if args.stress or args.wine or args.venus or args.wsi:
            import Saved
            if args.stress:
                groups.append(group("sustained pacing", Saved.stress(args.stress)))
            for tokens in args.wsi or []:
                groups.append(group("short Wayland", map(Saved.wsi, tokens)))
            for pair in args.wine or []:
                groups.append(group(pair, Saved.wine(pair), serial_pair=True))
            for token in args.venus or []:
                groups.append(group("Venus " + token, Saved.venus(token), serial_pair=True))
        if not groups:
            parser.error("select saved evidence or --series")
        if args.table:
            return table(groups)
        print(json.dumps(dict(groups=groups, scope="Within groups only; null = not measured or insufficient.",
                              physical_scanout_verified=False), indent=2, allow_nan=False))
    except (OSError, ValueError, KeyError, TypeError, IndexError, OverflowError) as exc:
        parser.error(f"cannot report: {exc}")


if __name__ == "__main__":
    main()
