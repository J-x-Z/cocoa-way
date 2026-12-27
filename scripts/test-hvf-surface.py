#!/usr/bin/env python3
"""Build and unit-test offline. Only --live starts the diskless EL1/Metal fixture."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target/hvf-surface"
TEST = ROOT / "tests/hvf/surface"
HVF = ROOT / "native/hvf"
EMBED = ROOT / "tests/hvf/input/Embed.S"
WARM, SAMPLES = 8, 128  # full + local pairs
FRAME = 256 * 256 * 4


def percentiles(values):
    data = sorted(values)
    return [data[(p * len(data) - 1) // 100] for p in (50, 95, 99)] if data else None


def summarize(rows):
    if len(rows) != 2 * (WARM + SAMPLES):
        raise ValueError("incomplete trial")
    for i, row in enumerate(rows):
        size = FRAME if i % 2 == 0 else 64 * 16 * 4
        if (row["generation"] != i + 1 or row["first"] != (i // 2) % 2 or
                row["updated_bytes"] != size or row["no_copy"]["staged_bytes"] != 0 or
                row["cpu_copy"]["staged_bytes"] != size or row["no_copy"]["copy_calls"] != 0 or
                row["cpu_copy"]["copy_calls"] != (1 if i % 2 == 0 else 16)):
            raise ValueError(f"invalid handoff or staging at generation {i + 1}")
    result = {}
    for index, name in enumerate(("full", "local")):
        frames = rows[2 * WARM + index::2]
        group = dict(samples=len(frames), updated_bytes=sum(f["updated_bytes"] for f in frames),
                     guest_step_ns=percentiles(f["guest_step_ns"] for f in frames))
        for path in ("no_copy", "cpu_copy"):
            uploads = [f[path] for f in frames]
            gpu = [u["gpu_ns"] for u in uploads if u["gpu_ns"] > 0]
            group[path] = dict(staged_bytes=sum(u["staged_bytes"] for u in uploads),
                               copy_calls=sum(u["copy_calls"] for u in uploads),
                               blit_bytes=group["updated_bytes"], upload_blits=len(uploads),
                               stage_ns=percentiles(u["stage_ns"] for u in uploads) if path == "cpu_copy" else None,
                               submit_ns=percentiles(u["submit_ns"] for u in uploads),
                               gpu_ns=percentiles(gpu), gpu_samples=len(gpu),
                               wait_ns=percentiles(u["wait_ns"] for u in uploads))
        result[name] = group
    return result


def summarize_pipeline(rows, depth):
    warm = 2 * WARM
    if depth not in (1, 2) or len(rows) != 2 * (WARM + SAMPLES):
        raise ValueError("incomplete pipeline trial")
    for i, r in enumerate(rows):
        where = f"pipeline depth {depth} generation {i + 1}"
        begin, submitted, released = r["begin_ns"], r["submitted_ns"], r["released_ns"]
        end = warm if i < warm else len(rows)
        if (r["depth"] != depth or r["generation"] != i + 1 or r["slot"] != 1 + i % depth or
                r["updated_bytes"] != (FRAME if i % 2 == 0 else 4096)):
            raise ValueError(f"{where}: unexpected handoff")
        if (r["drain"] != (i >= end - depth) or r["waited"] not in (0, 1) or
                not 0 <= r["blocked_ns"] <= released - submitted or
                (not r["waited"] and r["blocked_ns"])):
            raise ValueError(f"{where}: invalid credit wait")
        # A fast callback can precede the producer's timestamp after commit returns.
        if (not 0 < begin <= begin + r["guest_step_ns"] <= min(submitted, r["notified_ns"]) or
                r["notified_ns"] > released or r["check_ns"] < 0):
            raise ValueError(f"{where}: invalid notification timing")
        if i and (begin < rows[i - 1]["submitted_ns"] or released < rows[i - 1]["released_ns"]):
            raise ValueError(f"{where}: out-of-order submission or retirement")
        if i >= depth and begin < rows[i - depth]["released_ns"]:
            raise ValueError(f"{where}: slot reused before retirement")
        if i == warm and begin < rows[i - 1]["released_ns"]:
            raise ValueError(f"{where}: warmup not drained")

    measured = rows[warm:]
    elapsed = measured[-1]["released_ns"] - measured[0]["begin_ns"]
    if elapsed <= 0:
        raise ValueError("empty pipeline interval")

    def waits(frames, drain):
        times = [r["blocked_ns"] for r in frames if r["drain"] == drain and r["waited"]]
        return dict(count=len(times), total_ns=sum(times), ns=percentiles(times))

    def group(frames):
        return dict(
            samples=len(frames), updates_per_second=len(frames) * 1e9 / elapsed,
            upload_blits=len(frames), upload_bytes=sum(r["updated_bytes"] for r in frames),
            test_readback_blits=len(frames), test_readback_bytes=len(frames) * FRAME,
            post_run_check_ns=sum(r["check_ns"] for r in frames),
            guest_step_ns=percentiles(r["guest_step_ns"] for r in frames),
            begin_to_notification_ns=percentiles(r["notified_ns"] - r["begin_ns"] for r in frames),
            producer_waits=waits(frames, False), drain_waits=waits(frames, True),
        )

    return dict(
        depth=depth, verified_including_warmup=len(rows), elapsed_ns=elapsed,
        shared_pixel_bytes=FRAME * depth, test_sink_bytes_including_warmup=FRAME * len(rows),
        post_run_check_ns_including_warmup=sum(r["check_ns"] for r in rows),
        begins_before_prior_notification=sum(
            cur["begin_ns"] < prev["notified_ns"] for prev, cur in zip(measured, measured[1:])),
        total=group(measured), full=group(measured[::2]), local=group(measured[1::2]),
    )


def main():
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--live", action="store_true", help="run the signed HVF and Metal comparison")
    cli.add_argument("--pipeline", action="store_true",
                     help="also build the one/two-slot overlap trial (run only with --live)")
    args = cli.parse_args()
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        cli.error("requires Apple Silicon")
    if TARGET.resolve() != TARGET or ROOT.stat().st_dev == Path("/").stat().st_dev:
        cli.error("expected a worktree and non-symlink target on external storage")
    os.umask(0o077)
    TARGET.mkdir(parents=True, exist_ok=True)
    if TARGET.stat().st_dev != ROOT.stat().st_dev:
        cli.error("target must stay on the worktree volume")
    out = Path(tempfile.mkdtemp(prefix="live-" if args.live else "build-", dir=TARGET))
    env = dict(os.environ, TMPDIR=str(out), CLANG_MODULE_CACHE_PATH=str(out / "modules"))

    def run(*cmd):
        return subprocess.run(cmd, cwd=out, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              timeout=30, check=True).stdout

    flags = ["-std=c17", "-Wall", "-Wextra", "-Werror"]
    if args.pipeline:
        flags.extend(["-DENABLE_PIPELINE", f"-DWARM={WARM}"])
    run("xcrun", "clang", "-target", "aarch64-none-elf", "-O2", "-ffreestanding",
        "-fno-stack-protector", "-fno-jump-tables", "-mgeneral-regs-only", *flags,
        "-c", TEST / "Guest.c", "-o", "driver.o")
    run("ld.lld", "-e", "entry", "-Ttext=0x40000000", "--oformat=binary",
        "driver.o", "-o", "driver.bin")
    size = (out / "driver.bin").stat().st_size
    if not 0 < size <= os.sysconf("SC_PAGE_SIZE") or size % 4:
        raise ValueError("guest must fit the single executable session page")
    run("xcrun", "clang", "-O2", *flags, "-c", HVF / "Session.c", "-o", "session.o")
    run("xcrun", "clang", "-O2", *flags, "-fobjc-arc", "-I", HVF, f"-DPAIRS={WARM + SAMPLES}",
        TEST / "Surface.m", EMBED, "session.o", "-framework", "Hypervisor", "-framework", "Metal",
        "-framework", "Foundation", "-o", "surface")
    run("codesign", "--force", "--sign", "-", "--timestamp=none", "--entitlements",
        HVF / "entitlements.plist", "surface")
    run("codesign", "--verify", "--strict", "surface")
    run("xcrun", "clang", "-O2", *flags, TEST / "Unit.c", "-o", "unit")
    unit = run("./unit").decode().strip()
    sources = [Path(__file__).resolve(), TEST / "Layout.h", TEST / "Host.h", TEST / "Unit.c",
               TEST / "Guest.c", TEST / "Surface.m", EMBED, HVF / "Session.c", HVF / "Session.h",
               HVF / "entitlements.plist"]
    report = dict(schema="cocoa-way.hvf.surface.v1", live=args.live, unit=unit,
                  macos=platform.mac_ver()[0], host=run("sysctl", "-n", "machdep.cpu.brand_string").decode().strip(),
                  sha256={str(p.relative_to(ROOT)): hashlib.sha256(p.read_bytes()).hexdigest()
                          for p in sources + [out / "driver.bin", out / "surface", out / "unit"]})
    if args.pipeline:
        report["pipeline"] = dict(live=args.live, depths=[1, 2, 2, 1])
    if args.live:
        raw = run("./surface", "--live")
        (out / "verified.jsonl").write_bytes(raw)
        rows = [json.loads(line) for line in raw.splitlines()]
        report.update(
            scope="Trusted EL1, paused sole vCPU, host-owned 256x256 BGRA8, 64x16 patches; "
                  "host blits to private Metal textures, no direct guest GPU access or presentation",
            comparison="Same handoff, alternating first path by pair (0=no_copy); serialized, depth one",
            order=["p50", "p95", "p99"], warmup_pairs=WARM,
            timing="CLOCK_MONOTONIC_RAW: guest_step=hv_vcpu_run, stage=CPU pixel copy, submit=encode+commit, "
                   "wait=commit return to completion. GPU timestamps overlap CPU intervals; zero excluded.",
            bytes="Totals per measured group; copy_calls counts explicit pixel memcpy calls, not driver copies",
            verified_jsonl_sha256=hashlib.sha256(raw).hexdigest(),
            groups=summarize(rows), verified_handoffs_including_warmup=len(rows),
            test_only_readback_bytes_including_warmup=len(rows) * 2 * FRAME,
            not_measured=["wakeups", "driver copies", "physical bandwidth", "display drops", "presentation"],
        )
        if args.pipeline:
            trials = []
            pool = {1: [], 2: []}
            for index, depth in enumerate(report["pipeline"]["depths"], 1):
                raw = run("./surface", "--live", "--pipeline", str(depth))
                records = [json.loads(line) for line in raw.splitlines()]
                trial = summarize_pipeline(records, depth)
                pool[depth].extend(records[2 * WARM:])
                path = out / f"pipeline-{index}-depth-{depth}.jsonl"
                path.write_bytes(raw)
                trial.update(file=path.name, sha256=hashlib.sha256(raw).hexdigest())
                trials.append(trial)
            report["pipeline"].update(
                comparison="Separate trusted EL1 trials in ABBA order. Same alternating full/local work, "
                           "one retained private texture and one ordered queue per trial, no CPU pixel staging.",
                timing="CLOCK_MONOTONIC_RAW ns, p50/p95/p99. Begin immediately before hv_vcpu_run to "
                       "successful Metal callback, not presentation. Warmup drained. Throughput uses first "
                       "measured begin through final credit retirement including drain. Full/local rates "
                       "are contributions over this same mixed interval, not isolated workloads.",
                waits="Per returning generation: unavailable credit probes and time in subsequent blocking "
                      "waits, final drain separate. Not OS wakeups. Overlap counts starts before the prior "
                      "callback, not proof of concurrent GPU execution.",
                overhead="Each timed command includes one test-only full texture-to-buffer snapshot. "
                         "Readback time is not isolated. Full CPU pixel checks and JSON output follow drain. "
                         "Do not compare directly with the separate untimed readback in the copy contrast.",
                trials=trials,
                pooled={d: dict(samples=len(batch),
                                updates_per_second=len(batch) * 1e9 / sum(
                                    t["elapsed_ns"] for t in trials if t["depth"] == d),
                                begin_to_notification_ns=percentiles(
                                    r["notified_ns"] - r["begin_ns"] for r in batch),
                                producer_waits=sum(r["waited"] for r in batch if not r["drain"]))
                        for d, batch in pool.items()},
            )
    path = out / "result.json"
    path.write_text(json.dumps(report, indent=2) + "\n")
    print(path)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise SystemExit(f"HVF surface fixture unavailable: {error}")
