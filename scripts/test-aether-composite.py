#!/usr/bin/env python3
"""Opt-in CPU-only ABGR8888 comparison against the standalone Composite ABI 1 kit."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/aether-cpu-composite"
SOURCE = ROOT / "tests/aether/composite/compare.c"
KITS = {
    "ac1b41122d03f231ad9b9a9288d5344163fbf93e999af44861e9d33d0ab68680": "llvm-kit4",
    "c35086369c4892ee0870a48b9b38f308cde43c45aeb78c64dcdfe8faa480d863": "sdk-permute",
}
SIZES = "1,15,17,250,4096,4097,62500"


def snapshot(source, dest):
    # Execute only manifest-listed bytes, never a helper from the live tree.
    source = source.resolve(strict=True)
    manifest = source / "sdk.json"
    if manifest.is_symlink() or not manifest.is_file() or manifest.stat().st_size > 128 << 10:
        raise ValueError("invalid Composite manifest")
    raw = manifest.read_bytes()
    pin = sha256(raw).hexdigest()
    if pin not in KITS:
        raise ValueError("unexpected Composite SDK build")
    info = json.loads(raw)
    if (info["abi"], info["system"], info["arch"]) != (1, "Darwin", "aarch64"):
        raise ValueError("expected Darwin arm64 Composite ABI 1")
    for name, expected in info["files"].items():
        path = source / name
        if not path.is_relative_to(source) or path.resolve() != path or not path.is_file() or path.stat().st_size > 64 << 20:
            raise ValueError("unexpected SDK path: " + name)
        blob = path.read_bytes()
        if sha256(blob).hexdigest() != expected:
            raise ValueError("SDK hash mismatch: " + name)
        copy = dest / name
        copy.parent.mkdir(parents=True, exist_ok=True)
        copy.write_bytes(blob)
        copy.chmod(0o500 if name.startswith("bin/") else 0o400)
    return info, pin


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--sdk", required=True, type=Path, help="read-only pinned Composite SDK root")
    args = cli.parse_args()
    if (platform.system(), platform.machine()) != ("Darwin", "arm64"):
        cli.error("requires Apple Silicon")
    os.umask(0o077)
    if OUT.resolve() != OUT or ROOT.stat().st_dev == Path("/").stat().st_dev:
        cli.error("expected a local target directory on external storage")
    OUT.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(dir=OUT, prefix="run-"))
    llvm = Path(os.getenv("AETHER_LLVM_PREFIX", "/opt/homebrew/opt/llvm")).resolve(strict=True)
    model = work / "model"
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        sdk = Path(tmp) / "kit"
        info, pin = snapshot(args.sdk, sdk)
        env = dict(PATH=f"{llvm}/bin:/Library/Developer/CommandLineTools/usr/bin:/usr/bin:/bin",
                   AETHER_LLVM_PREFIX=str(llvm), AETHER_LLVM_CPU="native", AETHER_PYTHON=sys.executable,
                   SDKROOT="/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk",
                   MACOSX_DEPLOYMENT_TARGET=info["deployment_target"], OMP_NUM_THREADS="1",
                   HOME=tmp, TMPDIR=tmp, XDG_CACHE_HOME=tmp, CLANG_MODULE_CACHE_PATH=tmp + "/modules")

        def run(*cmd):
            return subprocess.run(cmd, cwd=work, env=env, check=True, timeout=60,
                                  stdout=subprocess.PIPE, text=True).stdout

        run(sdk / "bin/aether-opt", "build", sdk / "examples/composite/pixels.aeth",
            "--functions", "swizzle", "--backends", "llvm,direct-llvm,isa", "--level", "O3",
            "--sizes", SIZES, "--budget", "4", "--rounds", "3", "--warmup", "1",
            "--symbol", "cw_abgr", "-o", model)
        report = json.loads((model / "report.json").read_bytes())
        run(sdk / "bin/aether-cc", "-std=c17", "-O3", "-Wall", "-Wextra", "-Werror",
            "-I", sdk / "include", "-I", model, SOURCE, model / "libcw_abgr.a",
            sdk / "lib/libaether_composite.a", "-o", "compare")
        raw = run("./compare")

    (work / "samples.jsonl").write_text(raw)
    candidates = {c["id"]: c for c in report["candidates"]}
    rows = []
    for line in raw.splitlines():
        row = json.loads(line)
        step, = report["shapes"][str(row["pixels"])]["plan"]["steps"]
        kernel = candidates[step["id"]]
        row.update(backend=kernel["backend"], lanes=kernel["lanes"])
        for name, values in row.pop("samples").items():
            values.sort()
            row[name] = [values[(len(values) * p - 1) // 100] for p in (50, 95, 99)]
        rows.append(row)
    result = dict(sdk_sha256=pin, kit=KITS[pin], verified_files=len(info["files"]), abi=info["abi"],
                  sdk_cc=info["cc"], local_llvm=report["toolchain"]["llvm"],
                  host=report["hardware"], source_sha256=sha256(SOURCE.read_bytes()).hexdigest(),
                  binary_sha256=sha256((work / "compare").read_bytes()).hexdigest(),
                  sizes=SIZES, rejections=report["rejections"],
                  metric="hot in-place ns per batch, nearest-rank p50/p95/p99", rows=rows)
    path = work / "metrics.json"
    path.write_text(json.dumps(result, indent=2) + "\n")
    print(path)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        raise SystemExit(f"Composite CPU comparison failed: {exc}")
