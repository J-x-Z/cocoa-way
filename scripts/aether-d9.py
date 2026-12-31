#!/usr/bin/env python3
"""D9 macOS arm64 host only. Verify the bundle or replay one window, never a Guest.

CSV header kind,serial,ns or .jsonl objects with the same keys and integer values.
offer: full dirty frame, strictly increasing positive serial, no deadline.
finish: recorded host completion for an earlier offer, once per serial (not FIFO).
input: notification only; serial is informational and may be zero.
Use one relative monotonic ns clock. Timers win ties, then rows run in file order.
Snapshot serials are zero if absent. A finish without a live ticket never frees
another frame. By default a later SUBMIT for that frame is cancelled, not timed.
With --strict the first such finish stops replay before that row. Counts and
waits cover the processed prefix; timeline totals and SHA-256 cover the full file.
"""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import runpy
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
GRAPHICS = runpy.run_path(str(ROOT / "scripts/aether-graphics.py"))
PIN = json.loads((ROOT / "native/aether-pins.json").read_bytes())["host-bundles"]["83fd9e4"]
FIELDS = ("kind", "serial", "ns")
MAX = (1 << 64) - 1


def require(ok, message):
    if not ok:
        raise ValueError(message)


def checked(path, digest):
    require(path.resolve() == path and path.is_file() and path.stat().st_size <= 64 << 20,
            f"invalid SDK path: {path}")
    data = path.read_bytes()
    require(sha256(data).hexdigest() == digest, f"SHA-256 mismatch: {path}")
    return data


def verify(root):
    manifest = json.loads(checked(root / "manifest.json", PIN["manifest"]))
    require(manifest["source_commit"] == PIN["rev"] and manifest["version"] == PIN["version"]
            and manifest["platform"] == {"system": "Darwin", "machine": "arm64"}, "wrong host bundle")
    counts = {}
    for name in ("graphics", "systems", "surface", "composite"):
        sdk = root / name
        require(manifest[name]["sdk"] == f"{name}/sdk.json" and manifest[name]["abi"] == 1
                and sdk.resolve() == sdk, f"invalid {name} bundle entry")
        if name == "graphics":
            graphics = info = GRAPHICS["verify"](sdk, PIN[name])
        else:
            info = json.loads(checked(sdk / "sdk.json", PIN[name]))
            require((info["abi"], info["system"], info["arch"], info["target"]) ==
                    (1, "Darwin", "aarch64", "native"), f"wrong {name} target")
            for path, digest in info["files"].items():
                checked(sdk / path, digest)
        counts[name] = len(info["files"])
    return graphics["files"], counts


def normalize(raw, jsonl):
    rows = iter(raw.decode("utf-8-sig").splitlines())
    if not jsonl:
        require(next(rows, None) == ",".join(FIELDS), "expected CSV header kind,serial,ns")
    data = bytearray()
    open_frames = set()
    last = frame = offers = finishes = 0
    for line, row in enumerate(rows, 1 if jsonl else 2):
        error = f"bad timeline row {line}"
        if jsonl:
            event = json.loads(row)
            require(isinstance(event, dict) and event.keys() == set(FIELDS), error)
            kind, serial, ns = (event[k] for k in FIELDS)
        else:
            parts = row.split(",")
            require(len(parts) == 3 and all(s.isascii() and s.isdecimal() for s in parts[1:]), error)
            kind, serial, ns = parts[0], int(parts[1]), int(parts[2])
        require(type(serial) is int and 0 <= serial <= MAX and type(ns) is int and last <= ns < MAX,
                error + ": expected uint64 serial and nondecreasing ns below UINT64_MAX")
        if kind == "offer":
            require(serial > frame, error + ": offer serial must increase from zero")
            frame = serial
            offers += 1
            open_frames.add(serial)
        elif kind == "finish":
            require(serial in open_frames, error + ": unknown or duplicate finish")
            open_frames.remove(serial)
            finishes += 1
        else:
            require(kind == "input", error + ": expected offer, input or finish")
        data.extend(f"{kind},{serial},{ns}\n".encode())
        last = ns
    require(offers, "timeline needs at least one offer")
    return data, offers, finishes


def replay(binary, raw, jsonl, period, strict=False):
    data, offers, finishes = normalize(raw, jsonl)
    command = [binary, str(period)]
    if strict:
        command.append("--strict")
    result = subprocess.run(command, input=data, stdout=subprocess.PIPE,
                            check=True, timeout=60).stdout.splitlines()
    stats = json.loads(result.pop())
    waits = sorted(map(int, result))
    if strict:
        conflict = stats["first_incompatible"]
        stats.update(strict=True, compatible=conflict is None, truncated=conflict is not None,
                     timeline_offers=offers, timeline_finishes=finishes)
        # A validated finish is unique. Check the native stop against the original row.
        end = len(data)
        if conflict:
            end = data.index(f"finish,{conflict['serial']},{conflict['finish_ns']}\n".encode())
            offers = data.count(b"offer,", 0, end)
            finishes = data.count(b"finish,", 0, end)
        require(stats["processed_events"] == data.count(b"\n", 0, end)
                and stats["finish_without_ticket"] == int(conflict is not None)
                and stats["cancelled_past_finish"] == 0, "strict prefix mismatch")
    else:
        finishes -= stats["finish_without_ticket"]
    require(stats["submit"] == len(waits) + stats["cancelled_past_finish"]
            and stats["matched_finish"] + bool(stats["inflight_serial_at_eof"]) == len(waits)
            and stats["matched_finish"] == finishes
            and stats["submit"] + stats["replaced"] + stats["drop"] + bool(stats["pending_serial_at_eof"]) == offers,
            "shadow accounting mismatch")
    if strict:
        for name in ("pending", "inflight"):
            stats[f"{name}_serial_at_stop"] = stats.pop(f"{name}_serial_at_eof")
    stats.update(offers=offers, policy="LOW_LATENCY+GAME", max_inflight=1,
                 period_ns=period, timeline_sha256=sha256(raw).hexdigest(),
                 offer_to_shadow_submit_ns={"n": len(waits), **{
                     f"p{p}": waits[(len(waits)*p-1)//100] if waits else None for p in (50, 95, 99)}})
    return stats


def self_test(binary):
    trace = (b"kind,serial,ns\ninput,0,0\noffer,7,0\noffer,10,1\noffer,11,2\n"
             b"finish,10,4\ninput,1,5\nfinish,7,12\nfinish,11,14\noffer,42,15\nfinish,42,25\n")
    records = [row.split(",") for row in trace.decode().splitlines()[1:]]
    lines = "\n".join(json.dumps(dict(kind=k, serial=int(s), ns=int(t))) for k, s, t in records)
    a = replay(binary, trace, False, 10)
    b = replay(binary, lines.encode(), True, 10)
    require(dict(a, timeline_sha256=None) == dict(b, timeline_sha256=None)
            and a["matched_finish"] == 3 and a["replaced"] == a["blocked_polls"] == 1
            and a["input"] == 2 and a["finish_without_ticket"] == a["peak"] == 1
            and a["offer_to_shadow_submit_ns"] == dict(n=3, p50=7, p95=10, p99=10), "replay mismatch")
    early = (b"kind,serial,ns\noffer,1,0\nfinish,1,1\noffer,2,2\nfinish,2,3\n"
             b"offer,3,11\noffer,4,20\n")
    tail = replay(binary, early, False, 10)
    require(tail["cancelled_past_finish"] == tail["matched_finish"] == 1
            and tail["inflight_serial_at_eof"] == 3 and tail["pending_serial_at_eof"] == 4,
            "bad tail accounting")
    stop = replay(binary, early, False, 10, strict=True)
    require(stop["truncated"] and not stop["compatible"] and stop["processed_events"] == 3
            and stop["offers"] == 2 and stop["timeline_offers"] == 4
            and stop["submit"] == stop["matched_finish"] == 1 and stop["pending_serial_at_stop"] == 2
            and stop["first_incompatible"] == dict(serial=2, finish_ns=3, earliest_submit_ns=10),
            "strict replay advanced past an early finish")
    replaced = replay(binary, lines.encode(), True, 10, strict=True)
    require(replaced["processed_events"] == 4 and replaced["replaced"] == 1
            and replaced["inflight_serial_at_stop"] == 7 and replaced["pending_serial_at_stop"] == 11
            and replaced["matched_finish"] == 0
            and replaced["first_incompatible"] == dict(serial=10, finish_ns=4, earliest_submit_ns=None),
            "replaced frame consumed another ticket")
    busy = b"kind,serial,ns\noffer,1,0\noffer,2,1\n"
    blocked = replay(binary, busy + b"finish,2,11\nfinish,1,12\n", False, 10, strict=True)
    require(blocked["blocked_polls"] and blocked["inflight_serial_at_stop"] == 1
            and blocked["first_incompatible"] == dict(serial=2, finish_ns=11, earliest_submit_ns=None),
            "blocked frame predicted a submission without a free slot")
    ties = replay(binary, busy + b"finish,1,12\nfinish,2,12\noffer,3,13\nfinish,3,22\n", False, 10, strict=True)
    require(ties["compatible"] and not ties["truncated"] and ties["first_incompatible"] is None
            and ties["processed_events"] == 6 and ties["matched_finish"] == ties["submit"] == 3
            and ties["blocked_polls"] and ties["peak"] == 1, "missed same-time unblock or timer")
    for bad in (b"offer,42,26", b"offer,43,24", b"finish,42,26", b"input,0,18446744073709551615"):
        try:
            normalize(trace + bad, False)
        except ValueError:
            continue
        raise ValueError("invalid timeline accepted")
    return "passed"


def main():
    cli = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    cli.add_argument("--sdk", type=Path, required=True, help="read-only D9 bundle root containing manifest.json")
    action = cli.add_mutually_exclusive_group(required=True)
    action.add_argument("--check", action="store_true", help="verify manifests and all four SDK inventories only")
    action.add_argument("--self-test", action="store_true", help="synthetic traces only")
    action.add_argument("--timeline", type=Path, help="CSV (default) or .jsonl")
    cli.add_argument("--period-ns", type=int, default=16666667, help="fixed refresh period in ns (default: 16666667)")
    cli.add_argument("--strict", action="store_true", help="stop at the first finish without a matching live ticket")
    args = cli.parse_args()
    require(1 <= args.period_ns <= 10**9, "period must be 1..1000000000 ns")
    root = args.sdk.resolve(strict=True)
    files, counts = verify(root)
    report = dict(candidate=PIN["candidate"], rev=PIN["rev"], version=PIN["version"],
                  manifest_sha256=PIN["manifest"], abi=1, verified_sdk_files=counts,
                  scope="macOS arm64 host only; no Guest, GPU, queue or display")
    if not args.check:
        require((platform.system(), platform.machine()) == ("Darwin", "arm64"), "requires Apple Silicon")
        require(ROOT.parent.stat().st_dev != Path("/").stat().st_dev, "expected external work volume")
        with tempfile.TemporaryDirectory(prefix="cw-d9-", dir=ROOT.parent) as tmp:
            work = Path(tmp)
            for name in ("include/gfx_pool.h", "lib/libaether_graphics.a"):
                (work / Path(name).name).write_bytes(checked(root / "graphics" / name, files[name]))
            binary = work / "pace"
            env = dict(PATH="/usr/bin:/bin", TMPDIR=tmp, HOME=tmp, CLANG_MODULE_CACHE_PATH=tmp)
            subprocess.run(["clang", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-iquote", tmp,
                            ROOT / "native/graphics/AetherPaceD9.c", work / "libaether_graphics.a", "-o", binary],
                           cwd=tmp, env=env, check=True, timeout=60)
            if args.self_test:
                report["synthetic"] = self_test(binary)
            else:
                path = args.timeline
                require(path.is_file() and path.stat().st_size <= 64 << 20, "expected timeline file <= 64 MiB")
                report["shadow"] = replay(binary, path.read_bytes(), path.suffix.lower() == ".jsonl",
                                          args.period_ns, args.strict)
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise SystemExit(f"D9: {error}")
