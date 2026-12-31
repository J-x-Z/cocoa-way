#!/usr/bin/env python3
"""Replay only the first G2 turnover against Cocoa-Way admission and AG pool ABI 1."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SDK = runpy.run_path(str(ROOT / "scripts/aether-graphics.py"))
BUILD = "9b1ec0e"
PIN = SDK["PINS"][BUILD]
EXPORTS = {
    "6bd5d620c53781a9d74faa7e83a0125150911768cb28bdb7ddcfcadcb7f845e3": "g2-001",
    "cc627c0f2f6c6fd7870e1a161ec95d998ef287e4e660152bf6422e9417211c27": "g2-019",
}
MIB = 1 << 20
BLOB = 8 * MIB


def check(ok, message):
    if not ok:
        raise ValueError(message)


def admission(live, size, zero, prior_pool):
    # ResourcePlanner.bridge_admission for one 1080p VM, not an AG placement rule.
    if not 0 < size <= BLOB:
        return "blob_limit"
    if live + size <= 50 * MIB:
        return "base"
    if zero and size == BLOB and prior_pool and live + size <= 58 * MIB:
        return "turnover"
    return "aggregate_limit"


def read_trace(path):
    check(path.is_file() and path.stat().st_size <= 65536, "expected a bounded G2 export")
    raw = path.read_bytes()
    digest = sha256(raw).hexdigest()
    name = EXPORTS.get(digest)
    check(name and (path.stem not in EXPORTS.values() or path.stem == name),
          "expected an unmodified g2-001 or g2-019 export")
    data = json.loads(raw)
    model = data["turnover_model"]
    # Only guest CREATE replies charge bytes. The exporter knows there was no
    # earlier unref; host map serials do not identify allocations or releases.
    creates = [e for e in data["events"] if e["op"] in ("alloc", "alloc_failure")]
    prefix = [e for e in creates if e["after_metal"] < model["after_metal"]]
    request = creates[len(prefix)]
    live = sum(e["bytes"] for e in prefix)
    prior = [i for i, e in enumerate(prefix) if e["owner"] == request["owner"]
             and e["generation"] == request["generation"] and e["zero_id"] and e["bytes"] == BLOB]
    decision = admission(live, request["bytes"], request["zero_id"], bool(prior))
    check(len(prefix) == 11 and all(e["op"] == "alloc" for e in prefix) and len(prior) == 1
          and live == model["acknowledged_bytes"] == 51412992
          and live + request["bytes"] == model["projected_bytes"] == 59801600
          and request["code"] == model["observed_reply_code"]
          and decision == model["admission"] == "turnover", "inconsistent G2 turnover")
    control_size = BLOB - 16384
    control = admission(live, control_size, True, True)
    check(control == "aggregate_limit", "wrong-shape turnover was accepted")
    args = [prior[0], request["after_metal"], *(e["bytes"] for e in prefix)]
    return dict(trace=name, sha256=digest, observed=data["observed"], request=request,
                successful_creates=sum(e["op"] == "alloc" for e in creates),
                cw=dict(base_only=admission(live, request["bytes"], request["zero_id"], False),
                        control_bytes=control_size, control_admission=control,
                        scoped=decision, live_bytes=live, projected_bytes=live + BLOB)), args


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--sdk", type=Path, default=SDK["OUT"] / PIN)
    cli.add_argument("--trace", "--traces", type=Path, nargs="+", action="extend", required=True)
    args = cli.parse_args()
    check(1 <= len(args.trace) <= 2, "expected one or both G2 traces")
    traces = [read_trace(path) for path in args.trace]
    check(len({t["trace"] for t, _ in traces}) == len(traces), "duplicate G2 trace")
    for size, zero, prior, expected in [
        (BLOB, True, True, "turnover"), (BLOB, False, True, "aggregate_limit"),
        (BLOB, True, False, "aggregate_limit"), (BLOB - 1, True, True, "aggregate_limit"),
        (BLOB + 1, True, True, "blob_limit"), (0, True, True, "blob_limit"),
    ]:
        check(admission(50 * MIB, size, zero, prior) == expected, "CW turnover scope")
    check(admission(50 * MIB + 1, BLOB, True, True) == "aggregate_limit", "CW overflow")
    sdk = args.sdk.resolve(strict=True)
    info = SDK["verify"](sdk, PIN)
    out = ROOT / "target/aether-pool"
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as work:
        binary = Path(work) / "turnover"
        env = dict(os.environ, TMPDIR=work, CLANG_MODULE_CACHE_PATH=work)
        subprocess.run(["clang", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror",
                        "-iquote", sdk / "include", ROOT / "tests/graphics/pool/turnover.c",
                        sdk / "lib/libaether_graphics.a", "-o", binary], check=True, env=env)
        for report, values in traces:
            result = subprocess.run([binary], text=True, input=" ".join(map(str, values)),
                                    stdout=subprocess.PIPE, check=True, env=env, timeout=10)
            report["ag_bounded_model"] = [json.loads(line) for line in result.stdout.splitlines()]
    print(json.dumps(dict(build=BUILD, sdk_sha256=PIN, sdk_abi=info["abi"],
                          scope="First turnover only; 64 MiB private window, 16 KiB alignment. "
                                "Synthetic control plan, pin, two queue fences, retire and retry; no release IDs, "
                                "per-resource fence events, GPU timing or failure cause captured.",
                          traces=[report for report, _ in traces]), sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Offline pool test failed: {error}")
