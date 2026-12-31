"""Pool four already-verified paced blocks, varying ONLY the attachment encoder."""
import argparse
import json
import re
import sys

sys.dont_write_bytecode = True
from Check import ROOT, STRESS_FRAMES, WARMUP, block, digest, host_events, tails, worktree_root


def command_timings(events, count=STRESS_FRAMES, warmup=WARMUP):
    host, gpu = [], []
    for part in events:
        if part["event"] != "g2_present_commands":
            continue
        values = part["encode_gpu_ns"]
        if (len(values) != 2 * min(20, count - len(host)) or not values or
                any(type(n) is not int or not 0 <= n <= 1_000_000_000 for n in values) or
                any(not n for n in values[1::2]) or part["end"] != len(host) + len(values)//2):
            raise ValueError("invalid or reordered Metal samples")
        host.extend(values[::2])
        gpu.extend(values[1::2])
    if len(host) != count:
        raise ValueError("incomplete Metal samples")
    return {"encode": host[warmup:], "command_gpu_including_validation": gpu[warmup:]}


def read(token):
    report, series = block(token, replay=True)
    directory = ROOT / ".build" / report["namespace"]
    attempt = json.loads((directory / "boot-attempt.json").read_bytes())
    path = ROOT / "evidence" / (report["name"] + ".log")
    events = host_events(path.read_text(errors="replace"))
    if digest(path) != report["log_sha256"]:
        raise ValueError("receipt changed")
    window, = (r for r in events if r["event"] == "g2_present_window")
    engine = window["engine"]
    mode = attempt["owned_environment"].get("G2_AETHER_PRESENT")
    if not (mode is None and engine == "native" or mode == "1" and
            re.fullmatch(r"aether-[0-9a-f]{64}", engine)):
        raise ValueError("requested engine and actual encoder differ")
    report["engine"] = engine
    series.update(command_timings(events))
    return report, series


def compare(blocks):
    reports = [r for r, _ in blocks]
    names = [r["engine"] for r in reports]
    if (len(names) != 4 or names != names[::-1] or len(set(names)) != 2 or
            "native" not in names or any(r["arm"] != "p" for r in reports)):
        raise ValueError("use exactly four paced native/SDK ABBA or BAAB boots")
    for key in ["clone", "name", "namespace", "log_sha256"]:
        if len({r[key] for r in reports}) != 4:
            raise ValueError("run reused: " + key)
    for key in ["device", "screen_hz", "runtime_sha256", "binaries", "renderer", "display_feedback"]:
        if any(r[key] != reports[0][key] for r in reports):
            raise ValueError("different profiles: " + key)
    if any(r["started"] >= r["finished"] for r in reports) or any(
            a["finished"] > b["started"] for a, b in zip(reports, reports[1:])):
        raise ValueError("overlapping or out-of-order boots")
    result = {}
    for name in sorted(set(names)):
        a, b = [s for r, s in blocks if r["engine"] == name]
        result[name] = tails({k: a[k]+b[k] for k in a})
    return dict(schema="cocoa-way.g2.attachment.v1", scope="1080p paced Linux vkcube, synthetic input deadlines",
                renderer=reports[0]["renderer"], device=reports[0]["device"], screen_hz=reports[0]["screen_hz"],
                runtime_sha256=reports[0]["runtime_sha256"], checker_sha256=digest(__file__),
                physical_scanout=False, drawable_feedback=reports[0]["display_feedback"],
                blocks=[{k: r[k] for k in ("name", "log_sha256", "engine", "frame_counts", "startup_missing")}
                        for r in reports], summary=result)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("boots", nargs=4)
    args = cli.parse_args()
    if not all(re.fullmatch(r"p0[0-9]{2}", name) for name in args.boots):
        cli.error("expected p0NN")
    worktree_root(str(ROOT))
    print(json.dumps(compare([read(token) for token in args.boots]), indent=2, allow_nan=False))
