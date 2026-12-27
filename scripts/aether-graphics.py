#!/usr/bin/env python3
"""Verify, snapshot and test an optional SDK. Never used by a normal build."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target" / "aether-graphics"
GRAPHICS = json.loads((ROOT / "native/aether-pins.json").read_bytes())["graphics"]
PINS = GRAPHICS["manifests"]
DEFAULT_BUILD = GRAPHICS["default"]


def digest(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 64 << 20:
        raise ValueError(f"Invalid SDK file: {path.name}")
    return sha256(path.read_bytes()).hexdigest()


def verify(sdk, pin):
    manifest = sdk / "sdk.json"
    if manifest.is_symlink() or not manifest.is_file() or manifest.stat().st_size > 128 << 10:
        raise ValueError("Invalid SDK manifest")
    raw = manifest.read_bytes()
    if sha256(raw).hexdigest() != pin:
        raise ValueError("SDK build is not pinned by Cocoa-Way")
    data = json.loads(raw)
    if (data["abi"], data["system"], data["arch"]) != (1, "Darwin", "arm64"):
        raise ValueError("Expected Aether Graphics ABI 1 on Darwin arm64")
    for path, expected in data["files"].items():
        child = sdk / path
        if not child.resolve().is_relative_to(sdk.resolve()) or digest(child) != expected:
            raise ValueError(f"SDK payload mismatch: {path}")
    return data


def snapshot(source, pin):
    target = OUT / pin
    if source:
        source = source.resolve(strict=True)
        manifest = verify(source, pin)
        if not target.exists():
            OUT.mkdir(parents=True, exist_ok=True)
            with tempfile.TemporaryDirectory(dir=OUT) as scratch:
                dest = Path(scratch) / "sdk"
                for path in ["sdk.json", *manifest["files"]]:
                    (dest / path).parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(source / path, dest / path)
                verify(dest, pin)
                dest.rename(target)
    info = verify(target, pin)
    if {str(p.relative_to(target)) for p in (target / "include").iterdir()} != {
            name for name in info["files"] if name.startswith("include/")}:
        raise ValueError("Unexpected SDK include path")
    return target, info


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--sdk", type=Path, help="read-only SDK root; omit to use the verified snapshot")
    cli.add_argument("--build", choices=PINS, help="build to replay; detected from --sdk")
    action = cli.add_mutually_exclusive_group()
    action.add_argument("--check", action="store_true", help="verify and cache only")
    action.add_argument("--drawable", action="store_true", help="CAMetalLayer compatibility probe (no VM)")
    cli.add_argument("--blocks", type=int, default=51, choices=range(1, 251), metavar="1..250")
    args = cli.parse_args()
    build = args.build or DEFAULT_BUILD
    if args.sdk and not args.build:
        sha = digest(args.sdk / "sdk.json")
        build = next((k for k, v in PINS.items() if v == sha), None)
        if not build:
            cli.error("unknown Graphics SDK build")
    pin = PINS[build]
    pkg, manifest = snapshot(args.sdk, pin)
    if args.check:
        print(json.dumps(dict(build=build, abi=manifest["abi"], pin=pin, files=len(manifest["files"]))))
        return
    if (platform.system(), platform.machine()) != ("Darwin", "arm64"):
        cli.error("A Metal test requires macOS arm64")
    work = Path(tempfile.mkdtemp(dir=OUT, prefix="run-"))
    test = work / "compare"
    suite = "Drawable.swift" if args.drawable else "Compare.swift"
    sources = [ROOT / "native/graphics/AetherFrame.swift", ROOT / "tests/graphics" / suite]
    flags = [] if build == "8bd3d59" else ["-DCW_AETHER_POINTWISE"]
    subprocess.run(["xcrun", "swiftc", "-O", "-warnings-as-errors", "-parse-as-library",
                    "-module-cache-path", OUT / "modules", "-DCW_AETHER_GRAPHICS", "-I", pkg / "include",
                    *flags, *sources, pkg / "lib/libaether_graphics.a", "-framework", "Foundation",
                    "-framework", "Metal", "-framework", "QuartzCore", "-framework", "IOSurface",
                    "-o", test], check=True)
    if args.drawable:
        subprocess.run([test, pkg / "kernels/gfx_present.metal"], timeout=15, check=True)
        return
    result = subprocess.run([test, pkg / "kernels/gfx_present.metal", str(args.blocks)],
                            timeout=120, check=True, stdout=subprocess.PIPE, env={
                                "PATH": "/usr/bin:/bin", "HOME": os.environ["HOME"],
                                "TMPDIR": str(work) + "/"})
    metrics = json.loads(result.stdout)
    metrics.update(build=build, sdk_sha256=pin, sdk_abi=manifest["abi"],
                   sources={s.name: digest(s) for s in sources}, binary=digest(test))
    path = work / "metrics.json"
    path.write_text(json.dumps(metrics, sort_keys=True) + "\n")
    print(path)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Offline test unavailable: {error}. Native rendering is unchanged.")
