#!/usr/bin/env python3
"""Build the standalone arm64 VM preview from source, not from an installed app."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import zipfile


ROOT = Path(__file__).resolve().parents[1]
VERSION = "3.0.0"


def build_host(work, iso, offline):
    target = ROOT / "target/vm-preview"
    env = dict(os.environ, TMPDIR=str(work), CARGO_TARGET_DIR=str(target), CARGO_INCREMENTAL="0")
    # An inherited pairing from a game build must never bind the public app.
    for key in ("SESSION", "WOW64", "X86"):
        env.pop("COCOA_WAY_" + key + "_PINFILE", None)
    env["COCOA_WAY_WINDOWS_TOOLS_SHA256"] = hashlib.sha256(iso.read_bytes()).hexdigest()
    cargo = Path(env.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        f"--remap-path-prefix={src}={dst}" for src, dst in
        ((ROOT, "cocoa-way"), (cargo, "cargo"), (Path.home(), "home")))
    cmd = ["cargo", "build", "--release", "--locked", "--features", "vm-preview", "--bins", "-j3"]
    if offline:
        cmd.append("--offline")
    subprocess.run(cmd, env=env, cwd=ROOT, check=True)
    return target / "release"


def build(kit, digest, out, notices, offline):
    bundle = runpy.run_path(str(ROOT / "scripts/supplychain-bundle.py"))
    windows = runpy.run_path(str(ROOT / "scripts/build-windows-tools.py"))
    setup = runpy.run_path(str(ROOT / "native/guest/proton/preview_setup.py"))
    if not out.is_absolute() or out.parent.resolve(strict=True) != out.parent or out.name != setup["ZIP"]:
        raise ValueError("Use a new absolute path ending in " + setup["ZIP"])
    if os.path.lexists(out):
        raise FileExistsError(out)
    if ROOT.stat().st_dev == Path("/").stat().st_dev or ROOT.stat().st_dev != out.parent.stat().st_dev:
        raise ValueError("Use an external checkout and output on the same volume.")
    if (ROOT / "target").resolve() != ROOT / "target" or shutil.disk_usage(ROOT).free < 320 << 30:
        raise ValueError("Use a local target directory and reserve space for the build.")
    if notices and (not notices.is_file() or not zipfile.is_zipfile(notices)):
        raise ValueError("Expected a ZIP of license notices")
    surface = bundle["load_surface_kit"](kit, digest)
    if bundle["VIEWER_MAIN"] not in surface:
        raise ValueError("Use the interactive kit with the bundled viewer.")
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".cw-vm-") as temp:
        work = Path(temp)
        product = work / "product"
        product.mkdir()
        iso = product / setup["TOOLS"]
        windows["build"](iso)
        release = build_host(work, iso, offline)
        app = product / setup["APP"]
        bundle["create_bundle"](app, VERSION, kit, surface, release, preview="machines", notices=notices)
        bundle["check_bundle"](app, VERSION, "arm64", surface, preview="machines")
        ctl = app / "Contents/MacOS/cocoa-wayctl"
        plan = subprocess.check_output([ctl, "--json", "machine-plan", "windows-hvf"],
                                       cwd=work, timeout=15, env={"HOME": temp, "PATH": "/usr/bin:/bin"})
        tools = json.loads(plan)["data"]["profiles"][0]["guest_diagnostics"]["tools_iso"]
        if not tools["paired_build"]:
            raise ValueError("Windows tools ISO pin missing")
        setup["package_vm"](product, work)
        os.link(product / out.name, out)
    print("Installer:", out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--surface-kit", required=True, type=Path)
    parser.add_argument("--surface-kit-sha256", required=True)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--notices", type=Path, help="Third-party license ZIP for distribution")
    parser.add_argument("--offline", action="store_true", help="Use cached Cargo dependencies only")
    args = parser.parse_args()
    os.chdir(ROOT)
    build(args.surface_kit, args.surface_kit_sha256, args.output, args.notices, args.offline)
