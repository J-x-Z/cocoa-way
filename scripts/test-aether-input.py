#!/usr/bin/env python3
"""Build the optional, pinned Aether endpoint and run it on an isolated ARM guest."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
REV = "39d6c140d4e92ea35b2273276d21ab37ff2f1ec1"
COMPILER = "724c488665c266763ead76cbaac0870994b696619f20949aefc73ecd01a21f55"
PINS = json.loads((ROOT / "native/aether-pins.json").read_bytes())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def queue_files(sdk):
    source = sdk / "sdk.json"
    queue = PINS["queue"]
    if not source.exists() and not source.is_symlink():
        return queue["rev"], None, queue["files"]
    systems = PINS["systems"]
    if source.is_symlink() or not source.is_file() or source.stat().st_size > 128 << 10:
        raise ValueError("invalid Systems manifest")
    raw = source.read_bytes()
    pin = hashlib.sha256(raw).hexdigest()
    build = next((name for name, known in systems["manifests"].items() if pin == known), None)
    if build is None:
        raise ValueError("unexpected Systems SDK build")
    data = json.loads(raw)
    if (data["abi"], data["system"], data["arch"]) != (1, "Darwin", "aarch64"):
        raise ValueError("expected Systems ABI 1 on Darwin arm64")
    source = systems["rev"] if build == systems["default"] else build
    return source, pin, {name: data["files"][name] for name in queue["files"]}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--sdk", type=Path, help="pinned Systems or queue-only macOS arm64 SDK")
    cli.add_argument("aether", nargs="?", type=Path, help=f"local checkout containing {REV[:7]}")
    cli.add_argument("compiler", nargs="?", type=Path, help="matching aethc-native executable")
    args = cli.parse_args()
    if ((args.sdk and (args.aether or args.compiler)) or
            (not args.sdk and not (args.aether and args.compiler))):
        cli.error("select --sdk DIR, or a local checkout and compiler")
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        cli.error("requires Apple Silicon")
    os.umask(0o077)
    out = ROOT / "target"
    out.mkdir(exist_ok=True)
    tmp = Path(tempfile.mkdtemp(prefix="input-queue-", dir=out))
    env = dict(os.environ, TMPDIR=str(tmp))

    def run(*cmd, data=None):
        return subprocess.run(cmd, check=True, timeout=90, cwd=tmp, input=data, env=env,
                              stdout=subprocess.PIPE).stdout

    test = ROOT / "tests/hvf/input"
    hvf = ROOT / "native/hvf"
    flags = ["-Wall", "-Wextra", "-Werror"]
    source, pin = REV, None
    if args.sdk:
        source, pin, files = queue_files(args.sdk)
        for name, expected in files.items():
            (tmp / name).parent.mkdir()
            src = args.sdk / name
            if src.parent.is_symlink() or src.is_symlink() or not src.is_file() or src.stat().st_size > 8 << 20:
                cli.error("invalid queue SDK: " + name)
            shutil.copyfile(src, tmp / name)
            if sha(tmp / name) != expected:
                cli.error("queue SDK pin mismatch: " + name)
        include, obj = "include", "lib/libaether_queue.a"
        run("xcrun", "clang", "-O2", "-std=c17", *flags, "-I", include, "-I", hvf,
            "-Dcw_input_send=cw_input_send_generic", "-c", hvf / "AetherInput.c", "-o", "generic.o")
        extra = ["-DCW_AQ_WRITE_U64=1", "generic.o"]
    else:
        compiler = tmp / "aethc-native"
        shutil.copyfile(args.compiler, compiler)
        if sha(compiler) != COMPILER:
            cli.error("different compiler; validate and pin a matching build first")
        compiler.chmod(0o500)
        # Never compile from an evolving worktree, or import its local build scripts.
        archive = run("git", "--no-replace-objects", "-C", args.aether.resolve(), "archive", REV,
                      "stdlib", "runtime/systems/asys_queue.h")
        run("/usr/bin/tar", "-xf", "-", data=archive)
        run(compiler, "build", tmp / "stdlib/sys_queue.aeth", "--sysroot", tmp,
            "--backend", "llvm", "-O2", "--emit-obj", "-o", "queue.o")
        include, obj, extra = "runtime/systems", "queue.o", []
    run("xcrun", "clang", "-target", "aarch64-none-elf", "-Oz", "-ffreestanding",
        "-fno-stack-protector", "-fno-jump-tables", "-mgeneral-regs-only", *flags,
        "-c", test / "Driver.c", "-o", "driver.o")
    run("ld.lld", "-e", "entry", "-Ttext=0x40000000", "--oformat=binary", "driver.o", "-o", "driver.bin")
    run("xcrun", "clang", "-O2", "-std=c17", *flags, *extra, "-I", include, "-I", hvf,
        hvf / "Session.c", hvf / "AetherInput.c", test / "Device.c", test / "Embed.S",
        obj, "-framework", "Hypervisor", "-o", "compare-ring")
    run("codesign", "--force", "--sign", "-", "--timestamp=none", "--entitlements",
        hvf / "entitlements.plist", "compare-ring")
    run("codesign", "--verify", "--strict", "compare-ring")
    rows = [json.loads(line) for line in run("./compare-ring").splitlines()]
    engines = ["c-fixed", "aether"] + (["aether-u64"] if args.sdk else [])
    expected = sorted((b, e) for b in (1, 8, 32) for e in engines for _ in range(2))
    if (sorted((r["batch"], r["engine"]) for r in rows) != expected or
            any(not r["samples"] or r["samples"] != r["reports"] // r["batch"] - 128 for r in rows)):
        raise ValueError("incomplete comparison")
    result = dict(schema="cocoa-way.hvf.virtio.input.v1", source=source, sdk_sha256=pin,
                  compiler_sha256=None if args.sdk else COMPILER,
                  object_sha256=sha(tmp / obj), driver_sha256=sha(tmp / "driver.bin"), abi=1,
                  header_sha256=sha(tmp / include / "asys_queue.h"),
                  adapter_sha256=sha(hvf / "AetherInput.c"), harness_sha256=sha(test / "Device.c"),
                  host=run("sysctl", "-n", "machdep.cpu.brand_string").decode().strip(),
                  clock="CLOCK_MONOTONIC_RAW; below-resolution values may be zero",
                  scope="split EVENT_IDX, synthetic EL1 driver, interrupt decision only; no OS or display",
                  order=["p50", "p95", "p99"], trials=rows)
    path = tmp / "result.json"
    path.write_text(json.dumps(result, indent=2) + "\n")
    print(path)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Input comparison unavailable: {error}")
