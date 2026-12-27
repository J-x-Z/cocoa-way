"""CW_AETHER_SYSTEMS_SDK=/path/to/sdk python3 -B G2/Stress/Profile.py --avp"""
import argparse
from bisect import bisect_right
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import struct
import subprocess
import sys
import tempfile
from typing import NamedTuple

sys.dont_write_bytecode = True
import Latency
from Check import ROOT, STRESS_FRAMES, STRESS_KEYS, WARMUP, checked, digest, host_events, worktree_root

HERE = ROOT / "Stress"
MANIFEST = "03ea219a595d7320599267ba3da06567d5f9aa4aba06dc82870ba15f6af38d64"
HEADER, ARCHIVE = "include/asys_profile.h", "lib/libaether_profile.a"
LOGS = {
    "p034": "58d49bdd55101b443f157bd73ef9c3d88cec5fadfed7030f2129077a14b51d8d",
    "p035": "69d0bb1f9035084e4eb9acbcf08bd7b38bf7b3525768b138c19fc99ece984eca",
    "p036": "6dce5c8bbb995be4aa6f9eb658b93bef341c10d3b6772cc078005d73251275ee",
    "p037": "f85ca0dcdc61a64cb25fd0450c227276a91e1395fb1c49a03c69aca29360f99d",
}
SCHEMA = "cocoa-way.g2.host-queues.avp1.v1"
SOURCES = {1: "received_not_presented_at_ready", 2: "older_completed_not_presented_at_callback",
           3: "ready_to_send", 4: "send_to_changed_frame", 5: "changed_frame_to_metal_callback",
           6: "metal_callback_to_present"}


def stage_sdk(tmp):
    root = os.environ.get("CW_AETHER_SYSTEMS_SDK")
    if not root:
        raise ValueError("set CW_AETHER_SYSTEMS_SDK to the pinned Systems SDK directory")
    sdk = checked(str(Path(root).absolute()), directory=True)

    def copy(name, expected):
        src = checked(sdk / name)
        if src.stat().st_size > 1024**2:
            raise ValueError("oversize SDK file: " + name)
        dst = tmp / src.name
        shutil.copyfile(src, dst)
        if digest(dst) != expected:
            raise ValueError("SDK hash mismatch: " + name)
        return dst

    meta = json.loads(copy("sdk.json", MANIFEST).read_bytes())
    if (meta["compiler"] != "aethc 0.4.0-dev (self-hosted)" or meta["abi"] != 1
            or (meta["system"], meta["arch"], meta["target"]) != ("Darwin", "aarch64", "native")
            or meta["tools"]["aether-profile"] != "aether-profile 1 (AVP1, AVT1)"):
        raise ValueError("wrong Systems SDK version or platform")
    files = {name: meta["files"][name] for name in (HEADER, ARCHIVE)}
    for name, sha in files.items():
        copy(name, sha)
    return dict(compiler=meta["compiler"], abi=meta["abi"], manifest_sha256=MANIFEST, files=files)


def build(tmp):
    if (platform.system(), platform.machine()) != ("Darwin", "arm64"):
        raise ValueError("requires native macOS arm64")
    sdk = stage_sdk(tmp)
    env = dict(PATH="/usr/bin:/bin", HOME=str(tmp), TMPDIR=str(tmp), CLANG_MODULE_CACHE_PATH=str(tmp))
    subprocess.run(["/usr/bin/clang", "-target", "arm64-apple-macos12.0", "-std=c11", "-O2",
                    "-Wall", "-Wextra", "-Werror", "-I", tmp, f"-DKEYS={STRESS_KEYS}",
                    f"-DFRAMES={STRESS_FRAMES - WARMUP}", checked(HERE / "Profile.c"),
                    tmp / Path(ARCHIVE).name, "-o", tmp / "profile"],
                   cwd=tmp, env=env, check=True, timeout=30)
    return sdk, env


class Sample(NamedTuple):
    ready: int
    sent: int
    receipt: int
    callback: int
    present: int
    at_ready: int
    older: int
    intervening: int


def samples(events, spans):
    """Recover Latency's exact matched timestamps, not a new motion classifier."""
    keys = [e for e in events if e["event"] == "g2_wayland_key"]
    draw = sorted((e for e in events if e["event"] == "g2_present_drawable"),
                  key=lambda e: e["sequence"])[WARMUP:]
    metal = [e for e in events if e["event"] == "g2_wayland_metal"][WARMUP:]
    received = [d["received_s"] for d in draw]
    presented = [d["presented_time"] for d in draw]
    index = {round(t * 1e9): i for i, t in enumerate(received)}
    if len(keys) != STRESS_KEYS or len(index) != len(received) or len(index) != STRESS_FRAMES - WARMUP:
        raise ValueError("incomplete or ambiguous host timestamps")
    rows = []
    for k, delta, end in zip(keys, spans["key_ready_to_changed_frame"],
                             spans["key_ready_to_present"], strict=True):
        ready, sent = k["ready_s"], k["sent_s"]
        i = index.get(round((ready + delta / 1e9) * 1e9))
        if i is None or (received[i] - ready) * 1e9 != delta or (presented[i] - ready) * 1e9 != end:
            raise ValueError("host frame differs from matched latency")
        callback = metal[i]["completed_s"]
        # Half-open [receipt, presentation). At completion count only earlier frames;
        # their callbacks precede this one by the accepted checker's ordering rule.
        prior = bisect_right(received, ready)
        at_ready = prior - bisect_right(presented, ready)
        older = i - bisect_right(presented, callback)
        times = [round(t * 1e9) for t in (ready, sent, received[i], callback, presented[i])]
        if min(at_ready, older, i - prior) < 0 or (rows and rows[-1].present >= times[0]):
            raise ValueError("noncausal host queue")
        rows.append(Sample(*times, at_ready, older, i - prior))
    return rows


def replay(token, report, spans):
    raw = checked(ROOT / "evidence" / (report["name"] + ".log")).read_bytes()
    if report["log_sha256"] != LOGS[token] or hashlib.sha256(raw).hexdigest() != LOGS[token]:
        raise ValueError("not the accepted 2026-12-26 log: " + token)
    rows = samples(host_events(raw.decode(errors="replace")), spans)
    if Counter(str(r.intervening + 1) for r in rows) != report["frame_counts"]:
        raise ValueError("different response frame gaps")
    return rows


def analyze(tmp, env, report, rows):
    identity = [SCHEMA, report["runtime_sha256"], report["engine"], report["device"],
                report["renderer"], report["screen_hz"]]
    workload = hashlib.sha256(json.dumps(identity).encode()).hexdigest()[:16]
    data = struct.pack("<Q", int(workload, 16)) + b"".join(struct.pack("<7Q", *r[:7]) for r in rows)
    result = subprocess.run([tmp / "profile"], cwd=tmp, env=env, input=data,
                            stdout=subprocess.PIPE, check=True, timeout=10)
    avp = json.loads(result.stdout)
    if (avp["workload"] != workload or avp["max_depth"] != max(max(r.at_ready, r.older) for r in rows)
            or avp["device_ns"] != sum(r.present - r.ready for r in rows)):
        raise ValueError("AVP and host measurements disagree: " + str(avp))
    return avp


def summarize(rows, hz):
    """Condition on each key's actual backlog; never subtract aggregate percentiles."""
    def group(items):
        n = len(items)
        pre = [r.receipt - r.ready for r in items]
        post = [r.present - r.callback for r in items]
        return dict(keys=n, mean_ms=dict(
            ready_to_send=round(sum(r.sent - r.ready for r in items) / n / 1e6, 6),
            ready_to_receipt=round(sum(pre) / n / 1e6, 6),
            receipt_to_callback=round(sum(r.callback - r.receipt for r in items) / n / 1e6, 6),
            callback_to_present=round(sum(post) / n / 1e6, 6),
            ready_to_present=round(sum(r.present - r.ready for r in items) / n / 1e6, 6)),
            ready_to_receipt_over_period=sum(x * hz > 10**9 for x in pre),
            callback_to_present_over_period=sum(x * hz > 10**9 for x in post),
            callback_to_present_longer_than_ready_to_receipt=sum(b > a for a, b in zip(pre, post)))

    result = {"all": group(rows)}
    for attr in ("intervening", "at_ready", "older"):
        groups = {}
        for row in rows:
            groups.setdefault(str(getattr(row, attr)), []).append(row)
        result["by_" + attr] = {k: group(v) for k, v in sorted(groups.items())}
    return result


def profile():
    worktree_root(str(ROOT))
    blocks = [Latency.read(t) for t in LOGS]
    comparison = Latency.Presenter.compare(blocks)  # same ABBA and environment gates as Latency.compare
    pooled, boots = {}, []
    with tempfile.TemporaryDirectory(prefix=".avp-", dir=HERE) as directory:
        tmp = Path(directory)
        sdk, env = build(tmp)
        for token, (report, spans) in zip(LOGS, blocks, strict=True):
            rows = replay(token, report, spans)
            avp = analyze(tmp, env, report, rows)
            boots.append(dict(token=token, engine=report["engine"], log_sha256=LOGS[token], avp=avp))
            pooled.setdefault(report["engine"], []).extend(rows)
    hz = comparison["screen_hz"]
    return dict(schema=SCHEMA, sdk=sdk, latency_sha256=digest(Latency.__file__),
                scope="Offline paced 1080p vkcube; host synthetic key deadline to matched drawable presentedTime",
                device=comparison["device"], renderer=comparison["renderer"], screen_hz=hz,
                runtime_sha256=comparison["runtime_sha256"], physical_scanout=False, guest_clock=False,
                sources=SOURCES, boots=boots,
                bounds=dict(keys_per_boot=STRESS_KEYS, warmup_excluded=WARMUP,
                            steady_frames_per_boot=STRESS_FRAMES - WARMUP,
                            time="Rounded host ns; first ready through last matched presentation per boot",
                            origin="AVP_EXTERNAL (2); key is the within-boot input sequence; event flags zero",
                            pressure_control="Separate first two records, one slot; hints 1 = AVP_PARTIAL"),
                interpretation=dict(
                    at_ready="Steady frames received but not presented at ready",
                    intervening="Receipts after ready and before the matched receipt, not queue depth",
                    older="Earlier frames completed but not presented at the matched callback; excludes self",
                    latency="Four disjoint host spans per key; device_ns is their sum, not GPU busy time",
                    period="One nominal display period for comparison only, not a deadline or a missed frame",
                    limits="Observed outstanding frames, not driver occupancy. Dispatch is part of ready_to_receipt."),
                summary={engine: summarize(rows, hz) for engine, rows in pooled.items()})


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--avp", action="store_true", required=True,
                     help="verify the pinned SDK and replay only p034 p035 p036 p037")
    cli.parse_args()
    print(json.dumps(profile(), indent=2, allow_nan=False))
