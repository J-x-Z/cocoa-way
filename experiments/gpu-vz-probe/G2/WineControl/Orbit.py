#!/usr/bin/env python3
"""Compare one serial indexed scene on Venus, Wine and each provider's native control.

Use after Build.py, Run.py --smoke and VenusGraphicsStage.py --offscreen-orbit.
--build does not boot a VM or launch the PE. --controls runs only the two native
binaries and the PE. --compare reopens a stopped g2-run boot and matched logs.
"""
import argparse
import fcntl
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

from Build import BREW_PREFIX, DLL, ENV, G2, HERE, LLVM, MVK, OUT, require, run, sha, windows
import Run
from Check import timings

sys.path.insert(0, str(G2))
from Paths import apple_gpu, checked, operation_lock, worktree_root
from VenusGraphicsReceipt import verify_run
from VenusPresentationCheck import HD, host_checks, percentiles

BREW = (BREW_PREFIX / "opt/molten-vk/lib/libMoltenVK.dylib").resolve()
BREW_SHA = "e21bceade8d0638bb2bc041f3166fbd54da19fa0958d8bbaff584afd7958d542"
FIXTURE = {
    "orbit.c": "f2e0bbb7e2f1c0e46d45e8fede5cb22262105f71950000bbe2a35c4dd39a130a",
    "orbit.h": "5945b490961279e0f73e135e7bbc6156a03769279cd2cef645ff0c90738060df",
    "vert.spv": "a69a5ca0c5b8f2511a5e00dee7e345ed1c403c8e52974fcebfb00b5d321f6ef9",
    "frag.spv": "7915e79de302341e7f6e70df1f07a10e5a2b96e549a6ad2804b7123b950eedf6",
}
FLAGS = ["-DG2_BENCH=1", "-DG2_FULL_HD=0", "-DG2_ORBIT=1"]
ARMS = ("native_brew", "native_universal", "wine")
PROGRAMS = ("native_brew", "native_universal", "orbit.exe")
SHADERS = ("vert.spv", "frag.spv")


def verify_stage(revision):
    stage = G2 / ".build" / ("venus-graphics-stage" + revision)
    readiness = checked(G2 / "evidence" / (stage.name + "-readiness.json"))
    metadata = json.loads(readiness.read_text())
    require(metadata["orbit"] and metadata["benchmark"] and not metadata["presentation"]
            and not metadata["full_hd"] and not metadata["guest_go"], "wrong staged mode")
    inputs = metadata["artifacts_sha256"]
    for name, digest in FIXTURE.items():
        path = checked(stage / name)
        require(inputs[str(path)] == digest, "unrecognized staged input: " + name)
        sha(path, digest)
    sha(checked(HERE / "Control.h"), inputs[str(HERE / "Control.h")])
    sha(checked(BREW), BREW_SHA)
    return stage, readiness


def build(stage, directory):
    directory.mkdir(mode=0o700)
    for name in FIXTURE:
        shutil.copyfile(stage / name, directory / name)
    os.chdir(directory)
    try:
        source = Path("orbit.c").read_text() + Path("orbit.h").read_text()
        calls = set(re.findall(r"\b(vk[A-Z]\w*)\s*\(", source))
        require("vkCmdDrawIndexed" in calls and len(calls) == 55, "unexpected Vulkan entry points")
        for exe, provider in zip(PROGRAMS[:2], (BREW, OUT / MVK)):
            run("clang", "-arch", "arm64", "-std=c17", "-O2", "-Wall", "-Wextra", "-Werror", *FLAGS,
                "-I" + str(HERE), f"-I{BREW_PREFIX}/include", f'-DG2_EXPECTED_GPU="{apple_gpu()}"', "orbit.c", provider,
                "-Wl,-rpath," + str(provider.parent), "-o", exe)
            native = set(re.findall(r"\b_(vk[A-Z]\w*)\b", run("nm", "-u", exe)))
            install_name = run("otool", "-D", provider).splitlines()[-1].strip()
            require(native == calls and run("lipo", "-archs", exe).strip() == "arm64"
                    and (Path(install_name).resolve() == BREW if provider == BREW
                         else install_name == "@rpath/libMoltenVK.dylib")
                    and "\t" + install_name + " (" in run("otool", "-L", exe)
                    and str(provider.parent) in run("otool", "-l", exe), "native imports/provider differ")
        Path("vulkan-1.def").write_text("LIBRARY vulkan-1.dll\nEXPORTS\n" + "\n".join(sorted(calls)) + "\n")
        run(LLVM / "llvm-dlltool", "-m", "i386:x86-64", "-d", "vulkan-1.def", "-l", "libvulkan-1.a")
        pe = windows("orbit.c", "orbit.exe", flags=FLAGS)
        require("COFF-x86-64" in pe and "Name: vulkan-1.dll" in pe
                and set(re.findall(r"Symbol: (vk[A-Z]\w*) ", pe)) == calls, "unexpected PE imports")
        exports = run(LLVM / "llvm-readobj", "--coff-exports", OUT / DLL / "vulkan-1.dll")
        wine = run(LLVM / "llvm-readobj", "--coff-exports", OUT / DLL / "winevulkan.dll")
        require(calls <= set(re.findall(r"Name: (vk\w+)\n  ForwardedTo: winevulkan\.\1\n", exports))
                & set(re.findall(r"Name: (vk\w+)\n", wine)), "Wine does not forward all scene calls")
        receipt = {"stage": stage.name, "calls": sorted(calls), "flags": FLAGS,
                   "programs": {name: sha(name) for name in PROGRAMS},
                   "fixture": {name: sha(name, digest) for name, digest in FIXTURE.items()},
                   "brew": sha(BREW), "universal": sha(OUT / MVK), "platform": sha(HERE / "Control.h")}
        with Path("build.json").open("x") as output:
            json.dump(receipt, output, indent=2)
        print(directory / "build.json")
    finally:
        os.chdir(OUT)


def binaries(stage, directory):
    Run.private(directory)
    metadata = json.loads(checked(directory / "build.json").read_text())
    require(metadata["stage"] == stage.name and metadata["fixture"] == FIXTURE
            and metadata["platform"] == sha(HERE / "Control.h")
            and metadata["brew"] == sha(BREW) and metadata["universal"] == sha(checked(directory.parent / MVK)),
            "control inputs have changed")
    for name in PROGRAMS:
        sha(checked(directory / name), metadata["programs"][name])
    for name in FIXTURE:
        sha(checked(directory / name), FIXTURE[name])
    return sha(directory / "build.json")


def samples(raw, role):
    guest = role == "venus"
    if not guest and role not in ARMS:
        raise ValueError("wrong control")
    if guest:
        raw = re.sub(r'\{[^\n{}]*"event"\s*:\s*"g2_[a-z0-9_]+"[^\n{}]*\}', "", raw)
        records = [m.group(1) for m in re.finditer(
            r"(?m)^\[\s*\d+\.\d+\] bash\[\d+\]: (G2_(?:GRAPHICS_|ORBIT_|TIMING )[^\r\n]*)", raw)]
    else:
        lines = raw.splitlines()
        identity = (r"CONTROL wine-x64 version=11\.0 qpc_hz=[1-9]\d*" if role == "wine"
                    else "CONTROL native-arm64 clock=monotonic")
        if len(lines) != 606 or not re.fullmatch(identity, lines[0]) or not re.fullmatch(
                r"CONTROL driver=10402 device=\d+ subset=" + ("[01]" if role == "wine" else "1"), lines[2]):
            raise ValueError("unexpected native or Wine provider")
        records = [lines[1], *lines[3:]]
    gpu = apple_gpu()
    device = f"22 name=Virtio-GPU Venus ({gpu})" if guest else f"14 name={gpu}"
    if (len(records) != 604 or records[0] != "G2_GRAPHICS_DEVICE vendor=4203 type=1 driver_id=" + device
            or records[2] != "G2_GRAPHICS_PIPELINE stages=vertex,fragment"
            or raw.count("G2_TIMING ") != 600 or raw.count("G2_ORBIT_PASS") != 1
            or "G2_ORBIT_FAIL" in raw or "G2_TIMING_PASS" in raw):
        raise ValueError("missing or inconsistent indexed scene")
    resources = re.fullmatch(r"G2_ORBIT_RESOURCES color=(\d+) depth=(\d+) shared=(\d+) readback=3686400", records[1])
    result = re.fullmatch(r"G2_ORBIT_PASS width=1280 height=720 frames=600 draws=10 indices=192 "
                          r"cycle=64 covered=(\d+) changes=599 digest=(\d+)", records[-1])
    if (not resources or not result or not all(3686400 <= int(n) <= 4194304 for n in resources.groups())
            or int(resources[3]) < 3686400 + 796 or not 600 * 120 <= int(result[1]) <= 600 * 380
            or not 0 < int(result[2]) <= 0xffffffff):
        raise ValueError("unexpected buffer sizes, coverage or animation")
    timings(records[3:-1])  # 1..600 in order; every subinterval must fit into its frame.
    values = [tuple(map(int, line.split()[2:])) for line in records[3:-1]]
    return {"probe": records[-1], "resources": records[1],
            "gpu_id": None if guest else int(lines[2].split("device=")[1].split()[0])}, values


def metrics(rows):
    # One continuous animation per process. Report first frame separately;
    # remove only its initial 15 frames, never internal control boundaries.
    steady = [row for i, row in enumerate(rows) if i % 600 >= 15]
    periods = sorted(row[3] for row in steady)
    until_fence = [s + w for s, w, _, _ in steady]
    tail = periods[-((len(periods) + 99) // 100):]
    return {"frames": len(rows), "steady_samples": len(steady),
            "first_fence_ms": [(s + w) / 1e6 for s, w, _, _ in rows[::600]],
            "submit_ms": percentiles(s for s, _, _, _ in steady),
            "wait_ms": percentiles(w for _, w, _, _ in steady),
            "submit_to_fence_ms": percentiles(until_fence),
            "longest_submit_to_fence_ms": max(until_fence) / 1e6,
            "fences_over_1_60_s": sum(ns * 60 > 1_000_000_000 for ns in until_fence),
            "cpu_probe_ms": percentiles(c for _, _, c, _ in steady),
            "period_ms": percentiles(periods),
            "serial_frames_per_s": round(len(periods) * 1e9 / sum(periods), 2),
            "slowest_one_percent_frames_per_s": round(len(tail) * 1e9 / sum(tail), 2)}


def controls(stage, directory, receipt, reverse):
    signature = binaries(stage, directory)
    result = directory / f"sample-{time.time_ns()}"
    result.mkdir(mode=0o700)
    order = list(reversed(ARMS)) if reverse else list(ARMS)
    shaders = [str(Path(directory.name) / name) for name in SHADERS]
    print("output", result, flush=True)
    logs = {}
    for role in order:
        path = result / role
        log, error = path.with_suffix(".log"), path.with_suffix(".stderr")
        if role == "wine":
            Run.wine(str(Path(directory.name) / "orbit.exe"), "--offscreen", str(path), shaders=shaders)
        else:
            with log.open("xb") as out, error.open("xb") as err:
                subprocess.run(Run.command(None, directory / role, *shaders, "--offscreen"),
                               env={**ENV, "MVK_CONFIG_LOG_LEVEL": "3"},
                               stdin=subprocess.DEVNULL, stdout=out, stderr=err, check=True, timeout=30,
                               start_new_session=True)
        detail, rows = samples(log.read_text(), role)
        diagnostics = error.read_text(errors="replace")
        require("MoltenVK version 1.4.2," in diagnostics and "[mvk-error]" not in diagnostics,
                "check provider diagnostics for " + role)
        logs[role] = {"stdout": sha(log), "stderr": sha(error), "exit": 0, "device": detail["gpu_id"]}
        print(role, detail["probe"], metrics(rows)["submit_to_fence_ms"], flush=True)
    require(signature == binaries(stage, directory), "input changed during measurement")
    with (result / "record.json").open("x") as output:
        json.dump({"build": signature, "smoke": receipt.name, "logs": logs, "order": order,
                   "wine_server_exit": 0, "socket_removed": True}, output, indent=2)


def read_controls(result, signature):
    """Reopen a completed set, never start or modify its Wine prefix."""
    record = checked(result / "record.json")
    meta = json.loads(record.read_text())
    require(meta["build"] == signature and meta["socket_removed"] is True and meta["wine_server_exit"] == 0
            and tuple(meta["order"]) in (ARMS, ARMS[::-1]), "control status, inputs or order changed")
    paths, rows = [record], {}
    for role in ARMS:
        paths.extend([result / (role + ".log"), result / (role + ".stderr")])
        item = meta["logs"][role]
        require(item["exit"] == 0 and sha(checked(paths[-2])) == item["stdout"]
                and sha(checked(paths[-1])) == item["stderr"], "mismatched control logs")
        rows[role] = samples(paths[-2].read_text(), role)
        require(rows[role][0]["gpu_id"] == item["device"], "control device changed")
    return meta["order"], rows, paths


def compare(stage, directory, readiness, pairs):
    rows = {arm: [] for arm in (*ARMS, "venus")}
    traces, probes, devices = [], set(), set()
    signature = binaries(stage, directory)
    used = set()
    for pair in pairs:
        match = re.fullmatch(r"([0-9]{3}):(sample-[0-9]+)", pair)
        require(match and used.isdisjoint(match.groups()), "need unique NNN:sample-ID pairs")
        used.update(match.groups())
        n, sample = match.groups()
        order, controls, paths = read_controls(directory / sample, signature)
        namespace = f"metal-vz-graphics-offscreen-bench-orbit-{n}-720"
        build = G2 / ".build" / namespace
        files = [str(build / filename) for filename in FIXTURE]
        log, status, manifest, attempt, job = verify_run(
            G2, namespace, "run" + n, "venus-graphics", files + [str(readiness), str(BREW)])
        inputs = json.loads(manifest.read_text())
        require(inputs[str(BREW)] == BREW_SHA and job["renderer"] == "MoltenVK"
                and all(inputs[str(build / name)] == h for name, h in FIXTURE.items()), "different VM workload")
        raw = log.read_text(errors="replace")
        checks, summary = host_checks(raw, job, benchmark=True, extent=HD)
        require(not checks.errors and raw.count("G2_ICD_GUEST_RESULT exit=0") == 1
                and not checks.named("g2_present_window") and not checks.named("g2_bench_host"),
                "invalid offscreen VM: " + str(checks.errors))
        paths.extend([log, status, manifest, attempt])
        measures = {}
        for role, (data, frames) in {**controls, "venus": samples(raw, "venus")}.items():
            probes.add(data["probe"])
            if role != "venus":
                devices.add(data["gpu_id"])
            measures[role] = metrics(frames)
            rows[role].extend(frames)
        traces.append({"pair": pair, "controls": order, "renderer": summary, "metrics": measures,
                       "sha256": {str(p): sha(p) for p in paths}})
    require(len(probes) == len(devices) == 1, "GPU or sampled readback mismatch")
    return {"scope": "1280x720 serial indexed Vulkan, depth and readback; no presentation or input",
            "sample_rule": "drop first 15 frames per run, nearest rank, no clock subtraction across machines",
            "probe": probes.pop(), "fixture": FIXTURE, "control_build_sha256": signature, "trials": traces,
            "pooled": {role: metrics(all_rows) for role, all_rows in rows.items()}}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--stage", required=True)
    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument("--build", action="store_true")
    mode.add_argument("--controls", choices=["native-first", "wine-first"])
    mode.add_argument("--compare", nargs="+", metavar="NNN:sample-ID")
    args = p.parse_args()
    require(re.fullmatch(r"[0-9]{1,3}", args.stage), "numeric stage required")
    os.umask(0o077)
    worktree_root(str(G2))
    stage, readiness = verify_stage(args.stage)
    directory = OUT / ("orbit-" + args.stage)
    if args.compare:
        with operation_lock(G2):
            report = compare(stage, directory, readiness, args.compare)
            dest = G2 / "evidence" / f"orbit-{time.time_ns()}.json"
            with dest.open("x") as output:
                json.dump(report, output, indent=2)
        print(dest)
        print({role: data["submit_to_fence_ms"] for role, data in report["pooled"].items()})
        return
    with (OUT / "build.json").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        hashes = Run.inputs()
        if args.build:
            build(stage, directory)
        else:
            controls(stage, directory, Run.ready(hashes), args.controls == "wine-first")


if __name__ == "__main__":
    main()
