#!/usr/bin/env python3
"""Verify one stopped sustained clone, or pool four verified ABBA blocks. Never boots."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT))
from Paths import checked, lab_paths, worktree_root
from VenusGraphicsCheck import host_events
from VenusGraphicsReceipt import renderer_name, verify_run
from VenusPresentationCheck import percentiles
from VenusWSICheck import NO_PRESENTATION, STEP_PROBE, STRESS_FRAMES, STRESS_KEYS, WARMUP, assess


def expand(raw):
    """Decode only complete, bounded batches. Host JSON can immediately follow serial text."""
    if (raw.count("G2_WLS_SIZE ") != 1 or not re.search(r"G2_WLS_SIZE 1920 1080\b", raw)
            or any(token in raw for token in ("G2_WL_FRAME ", "G2_WL_ACK ", "G2_PACE "))):
        raise ValueError("wrong extent or mixed trace formats")
    counts = {"WLS": 0, "PCS": 0}

    def batch(match):
        tag, payload = match.groups()
        rows = payload.split(" ")
        if len(rows) != min(6, STRESS_FRAMES - counts[tag]):
            raise ValueError("missing or extra trace samples")
        decoded = []
        for row in rows:
            i = counts[tag]
            if tag == "WLS":
                if not re.fullmatch(r"\d+:\d+:\d+:\d+:[0-9a-f]{8}:\d+:\d+:\d+:\d+", row):
                    raise ValueError("bad frame receipt")
                index, stride, fmt, area, rgb, commit, center, copy, delta = row.split(":")
                if index != str(i):
                    raise ValueError("unordered frame receipt")
                decoded.append(f"G2_WL_FRAME index={i} width=1920 height=1080 stride={stride} format={fmt} "
                               f"non_background={area} rgb={rgb} commit_ns={commit} coverage_delta={delta}\n"
                               f"G2_WL_ACK sequence={i+1} center={center} copy_ns={copy}")
            else:
                if not re.fullmatch(r"\d+:\d+:\d+:\d+:\d+", row):
                    raise ValueError("bad pacing receipt")
                index, start, submit, returned, done = row.split(":")
                if index != str(i + 1):
                    raise ValueError("unordered pacing receipt")
                decoded.append(f"G2_PACE index={index} start={start} submit={submit} returned={returned} done={done}")
            counts[tag] += 1
        return "\n".join(decoded)

    decoded = re.sub(r"G2_(WLS|PCS) ([^\r\n{]*)", batch, raw)
    if set(counts.values()) != {STRESS_FRAMES}:
        raise ValueError("incomplete sustained trace")
    return decoded


def intervals(times, scale):
    return [(b - a) * scale for a, b in zip(times, times[1:])]


def tails(series):
    result = {}
    for key, values in series.items():
        if not values:
            result[key + "_ms"] = None
            continue
        stats = dict(percentiles(values), n=len(values), max=round(max(values) / 1e6, 6))
        if key.endswith("_interval"):
            stats.update(over_25ms=sum(v > 25e6 for v in values),
                         span_s=round(sum(values) / 1e9, 6),
                         rate_hz=round(len(values) * 1e9 / sum(values), 3))
        result[key + "_ms"] = stats
    return result


def measure(raw, job, paced):
    # Report the first failure, not a secondary allocation or missing serial
    # batch after an already disconnected Wayland bridge.
    for event in host_events(raw):
        if event["event"] == "g2_present_disconnected" and event.get("reason") != "eof":
            raise ValueError("presentation disconnected: " + str(event.get("reason")))
        if event["event"] == "g2_venus_reply" and not 0x1100 <= event.get("code", 0) < 0x1200:
            raise ValueError("virtio reply failed: command=%s code=%s bytes=%s" % (
                event.get("command"), event.get("code"), event.get("blob_size")))
    raw = expand(raw)
    report = assess(raw, job, wayland_extent=(1920, 1080), bridge=True, reserve=True,
                    timed=True, split=True, paced=paced, sustained=True)
    if report["errors"] not in ([], [NO_PRESENTATION]):
        raise ValueError(report["errors"])
    data = report["timings"] or report["transport_only"]
    events = host_events(raw)
    window = next(e for e in events if e["event"] == "g2_present_window")
    hz = window["screen_hz"]
    if type(hz) is not int or not 60 <= hz <= 144 or not window["device"]:
        raise ValueError("unsupported screen profile")
    for tag in ("g2_wayland_key", "g2_wayland_key_echo", "g2_wayland_metal", "g2_present_drawable",
                "g2_input_clock", "g2_present_commands", "g2_motion_abort"):
        if raw.count('"' + tag + '"') != sum(e["event"] == tag for e in events):
            raise ValueError("malformed record: " + tag)
    if (raw.count("G2_WL_PONG ") != STRESS_KEYS or raw.count("G2_PACE_END ") != 1
            or not re.search(r"G2_ICD_GUEST_RESULT exit=0(?=[\r\n{]|$)", raw)
            or any(e.get("blob_size", 0) > 8 * 1024**2 for e in events if e["event"] == "g2_venus_reply")):
        raise ValueError("extra markers or excessive blob")
    bins = {}
    for binary in ("g2-pacing.so", "wayland-test", "/usr/bin/vkcube"):
        digest, = re.findall(r"([0-9a-f]{64})  " + re.escape(binary) + r"\b", raw)
        bins[binary] = digest
    # Both endpoints of every interval must be steady and in the same boot.
    frames = sorted((e for e in events if e["event"] == "g2_present_drawable"),
                    key=lambda e: e["sequence"])[WARMUP:]
    commits = [int(t) for t in re.findall(r"G2_WL_FRAME [^\r\n]+?commit_ns=(\d+)", raw)][WARMUP:]
    series = data.pop("series_ns")
    series["commit_interval"] = intervals(commits, 1)
    series["receipt_interval"] = intervals([f["received_s"] for f in frames], 1e9)
    series["present_interval"] = (intervals([f["presented_time"] for f in frames], 1e9)
                                  if data["display_feedback"] else [])
    for name in ("commit_interval", "receipt_interval", "present_interval"):
        if series[name] and not 22.5e9 <= sum(series[name]) * hz / 60 < 30e9:
            raise ValueError("steady span outside the sustained block budget: " + name)
    probe = (dict(motion_probe=STEP_PROBE, step_only_frames=data["step_only_frames"],
                  alternating_frames=data["alternating_frames"])
             if "motion_probe" in window else {})
    return dict(arm="p" if paced else "a", device=window["device"], screen_hz=hz, binaries=bins, **probe,
                display_feedback=data["display_feedback"], startup_missing=data["startup_missing"],
                frame_counts=data["frame_counts"], started_not_committed=data["started_not_committed"],
                color_only_frames=data["color_only_frames"],
                renderer_summary=report["renderer_summary"], tails=tails(series)), series


def assessment(feedback, data):
    return dict(accepted=feedback, errors=[] if feedback else [NO_PRESENTATION],
                timings=data if feedback else {}, transport_only={} if feedback else data,
                physical_scanout_timing=False, guest_go=False)


def combine(blocks):
    reports = [r for r, _ in blocks]
    if "".join(r["arm"] for r in reports) not in ("appa", "paap"):
        raise ValueError("expected trace/pace/pace/trace or reverse")
    for field in ("name", "namespace", "log_sha256", "clone"):
        if len({r[field] for r in reports}) != 4:
            raise ValueError("reused block: " + field)
    for field in ("renderer", "device", "screen_hz", "binaries", "runtime_sha256", "display_feedback"):
        if any(r[field] != reports[0][field] for r in reports):
            raise ValueError("incomparable runs: " + field)
    if (any(r["finished"] <= r["started"] for r in reports)
            or any(a["finished"] > b["started"] for a, b in zip(reports, reports[1:]))):
        raise ValueError("overlapping or reordered boots")
    arms = {}
    for letter, label in (("a", "trace"), ("p", "paced")):
        runs = [s for r, s in blocks if r["arm"] == letter]
        arms[label] = tails({key: runs[0][key] + runs[1][key] for key in runs[0]})
    return dict(assessment(reports[0]["display_feedback"], arms),
                blocks=[r["name"] for r in reports], renderer=reports[0]["renderer"],
                runtime_sha256=reports[0]["runtime_sha256"],
                steady_receipt_span_s=round(sum(sum(s["receipt_interval"]) for _, s in blocks) / 1e9, 6))


def digest(path):
    return hashlib.sha256(checked(path).read_bytes()).hexdigest()


def block(token, *, replay):
    name, ns = "run" + token[1:], f"metal-vz-graphics-present-wl-{token[0]}-{token[1:]}-hd"
    build, evidence = lab_paths(ROOT, metal=True, namespace=ns)
    out = evidence / (name + ".stress.json")
    log = ROOT / "evidence" / (name + ".log")
    job_file, manifest = log.with_suffix(".log.json"), evidence / (name + ".sources.json")
    attempt, clone = build / "boot-attempt.json", evidence / "clone.json"
    if not replay:
        verify_run(ROOT, ns, name, "venus-presentation", {
            "G2/Guest/venus-wayland.c", "G2/Guest/venus-pacing.c", "G2/Guest/venus-present.h",
            "G2/Renderer/Presentation.swift", str(build / "xdg-shell.xml")})
    # Replaying a checked block does not re-certify the disk. Recompute from
    # the original log, and require the same assessment AND input hashes.
    if checked(log).stat().st_size > 8 * 1024**2:
        raise ValueError("log limit")
    bound = {str(p): digest(p) for p in (log, job_file, manifest, attempt, clone, Path(__file__).resolve(),
             ROOT / "VenusWSICheck.py", ROOT / "VenusGraphicsReceipt.py", ROOT / "VenusPresentationCheck.py",
             ROOT / "VenusGraphicsCheck.py", ROOT / "Stress/Continuous.patch")}
    raw = log.read_text(errors="replace")
    job, sources, boot, disk = (json.loads(p.read_text()) for p in (job_file, manifest, attempt, clone))
    report, series = measure(raw, job, token[0] == "p")
    if not replay and report.get("motion_probe") != STEP_PROBE:
        raise ValueError("new sustained runs require both raw and step RGB receipts")
    # The guest checksum list embeds the unique XML path. Compare the XML
    # digest and every common source including stage, kernel and signed Host.
    runtime = {k.replace(ns, "<block>"): v for k, v in sources.items()
               if k not in (str(clone), str(build / "icd-inputs.sha256"))}
    runtime["source"] = disk["source"]
    runtime["identity"] = disk["source_identity"]
    report.update(name=name, namespace=ns, log_sha256=bound[str(log)], sha256=bound,
                  runtime_sha256=hashlib.sha256(json.dumps(runtime, sort_keys=True).encode()).hexdigest(),
                  renderer=renderer_name(boot["owned_environment"], raw, sources),
                  clone=disk["clone_identity"]["inode"], started=job["started_utc"], finished=job["finished_utc"])
    result = assessment(report["display_feedback"], report)
    if replay:
        if json.loads(checked(out).read_text()) != result:
            raise ValueError("changed since stopped-clone verification: " + token)
    else:
        with out.open("x") as stream:
            json.dump(result, stream, indent=2, allow_nan=False)
    return report, series


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("blocks", nargs="+", help="a001 or p002; supply four ordered tokens to pool")
    tokens = parser.parse_args().blocks
    if len(tokens) not in (1, 4) or not all(re.fullmatch(r"[ap]0[0-9]{2}", t) for t in tokens):
        parser.error("expected one or four [ap]0NN tokens")
    os.umask(0o077)
    worktree_root(str(ROOT))
    if len(tokens) == 1:
        report, _ = block(tokens[0], replay=False)
        result = assessment(report["display_feedback"], report)
    else:
        result = combine([block(token, replay=True) for token in tokens])
    print(json.dumps(result, indent=2, allow_nan=False))
    return 0 if result["accepted"] else 3


if __name__ == "__main__":
    raise SystemExit(main())
