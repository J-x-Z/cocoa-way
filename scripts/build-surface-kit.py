#!/usr/bin/env python3
"""Build the explicit single-app Linux viewer kit. No install, VM boot or network."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
SWIFT = ROOT / "native/machines"


def bridge_media(guest):
    """Produce a read-only Linux tools disk, not a share of the build directory."""
    image = guest.with_name("cocoa-way-tools.iso")
    bridge = guest.read_bytes()
    # Feed bsdtar just one file. No working paths, macOS metadata or host UID.
    source = io.BytesIO()
    with tarfile.open(fileobj=source, mode="w") as archive:
        info = tarfile.TarInfo("cocoa-way-bridge")
        info.size, info.mode = len(bridge), 0o555
        archive.addfile(info, io.BytesIO(bridge))
    env = dict(os.environ, TMPDIR=str(image.parent))
    tar = "/usr/bin/bsdtar"
    subprocess.run([tar, "-cf", image, "--format=iso9660", "--options=iso9660:volume-id=COCOA_WAY",
                    "@-"], input=source.getvalue(), check=True, env=env)
    image.chmod(0o400)
    names = subprocess.check_output([tar, "-tf", image]).splitlines()
    if ([n for n in names if n not in (b".", b"./")] != [b"cocoa-way-bridge"]
            or subprocess.check_output([tar, "-xOf", image, "cocoa-way-bridge"]) != bridge):
        raise ValueError("The Linux tools disk did not round-trip the bridge.")
    return image


def build(*, gtk_fixture=False, guest_tools=False, panel=False, app_slot=False):
    if app_slot and (gtk_fixture or guest_tools or panel):
        raise ValueError("the disposable app-slot kit is not a panel or catalog build")
    if panel and gtk_fixture:
        raise ValueError("Do not pair the interactive panel with a scripted QA viewer.")
    if sys.platform != "darwin" or platform.machine() != "arm64" or int(platform.mac_ver()[0].split(".")[0]) < 14:
        raise SystemExit("Expected Apple Silicon and macOS 14 or newer.")
    bridge = runpy.run_path(str(ROOT / "scripts/test-wayland-bridge.py"))
    cache = TARGET / "surface-vm-qa/modules"
    if any(p.resolve() != p for p in (cache, bridge["PROBE"])) or ROOT.stat().st_dev == Path("/").stat().st_dev:
        raise SystemExit("Use a checkout with build outputs on an external volume.")
    cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="surface-kit-", dir=TARGET))
    print(folder, flush=True)
    bridge["build"](folder, "gtk", viewer=True, panel_keymap=True, app_slot=app_slot)
    viewer, guest, worker = (folder / name for name in ("cocoa-way-viewer", "cocoa-way-bridge", "cocoa-way-vm"))
    for program, source in [(viewer, bridge["PROBE"]), (guest, bridge["PROBE"] / bridge["ARCH"])]:
        path = source / "release" / program.name
        if path.resolve(strict=True) != path or not path.is_file():
            raise ValueError(f"Unexpected build product: {path}")
        shutil.copyfile(path, program)
        program.chmod(0o700)

    def run(*args):
        subprocess.run(args, cwd=ROOT, check=True, env=dict(os.environ, TMPDIR=str(folder)),
                       stdin=subprocess.DEVNULL)

    run("/usr/bin/codesign", "--force", "--timestamp=none", "--sign", "-", viewer)
    media = bridge_media(guest)
    pin = folder / "ViewerPin.swift"
    pin.write_text("enum ViewerPin {\n"
                   f"static let sha256: [UInt8] = {list(hashlib.sha256(viewer.read_bytes()).digest())}\n"
                   f"static let media: [UInt8] = {list(hashlib.sha256(media.read_bytes()).digest())}\n"
                   "}\n")
    run("xcrun", "--sdk", "macosx", "swiftc", "-O", "-warnings-as-errors", "-D", "SURFACE_KIT",
        *(["-D", "SURFACE_GTK_QA"] if gtk_fixture else []),
        "-module-cache-path", cache, "-target", "arm64-apple-macosx14.0", "-no-stdlib-rpath",
        "-module-name", "CocoaWayVM", "-framework", "Virtualization", "-framework", "AppKit",
        "-framework", "Security", *sorted(SWIFT.glob("*.swift")),
        *sorted((ROOT / "native/guest").glob("*.swift")), pin, "-o", worker)
    pin.unlink()
    run("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none",
        "--entitlements", SWIFT / "entitlements.plist", worker)
    for exe in (worker, viewer):
        run("/usr/bin/codesign", "--verify", "--strict", exe)
    meta = dict(version=1, protocol="CWT1", guest="linux-aarch64", host="macos-arm64",
                worker_option="--surface-viewer", guest_mode="run-virtio", gtk_fixture=gtk_fixture,
                app=dict(command="cocoa-way-bridge app /absolute/program", keyboard="us",
                         requires_approval=True, clipboard=False, pacing_option="--paced"),
                manual_start=dict(option="--manual-start", offer="viewer_offer",
                                  start="viewer-start", skip="viewer-skip"),
                bridge_media=dict(option="--bridge-media", label="COCOA_WAY", read_only=True,
                                  contents=[guest.name]),
                sha256={p.name: bridge["digest"](p) for p in (worker, viewer, guest, media)})
    if app_slot:
        meta["app_slot"] = "CWT1_SLOT1"
    if panel:
        # The panel resolves the VM worker next to itself. Never replace an
        # installed helper or pass a guest-controlled path to the application.
        env = dict(os.environ, CARGO_TARGET_DIR=str(TARGET), TMPDIR=str(folder))
        subprocess.run(["cargo", "build", "--offline", "--locked", "-j2", "-p", "cocoa-way",
                        "--bin", "cocoa-way"], cwd=ROOT, env=env, check=True, stdin=subprocess.DEVNULL)
        source = TARGET / "debug/cocoa-way"
        if source.resolve(strict=True) != source or not source.is_file():
            raise ValueError("Unexpected panel build product.")
        app = folder / "cocoa-way"
        shutil.copyfile(source, app)
        app.chmod(0o700)
        run("/usr/bin/codesign", "--verify", "--strict", app)
        probe = subprocess.run([worker, "--probe"], check=True, cwd=folder, timeout=15,
                               stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        caps = json.loads(probe.stdout)
        if not (caps.get("surface_viewer") is True and caps.get("bridge_media") is True):
            raise ValueError("Panel worker did not recognize the matching viewer and tools disk.")
        meta["sha256"][app.name] = bridge["digest"](app)
        meta["panel"] = dict(boot="linux", manual_start=True, on_demand=True)
    if guest_tools:
        agent = folder / "cocoa-way-guest"
        env = runpy.run_path(str(ROOT / "tests/surface/vm/run.py"))["environment"]()
        subprocess.run(["go", "build", "-trimpath", "-buildvcs=false", "-p", "2", "-o", agent, "."],
                       env=env, cwd=ROOT / "guest-tools", check=True, stdin=subprocess.DEVNULL)
        meta["sha256"][agent.name] = bridge["digest"](agent)
        meta["catalog"] = dict(worker_prefix="--guest-tools", guest_option="--publish-apps")
    (folder / "kit.json").write_text(json.dumps(meta, indent=2) + "\n")
    print("Verified local kit. Nothing installed or started.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--guest-tools", action="store_true", help="include the Linux read-only catalog helper")
    parser.add_argument("--panel", action="store_true", help="include the Mac development panel")
    parser.add_argument("--app-slot", action="store_true", help="G2 offline staging lab only")
    args = parser.parse_args()
    os.umask(0o077)
    build(guest_tools=args.guest_tools, panel=args.panel, app_slot=args.app_slot)
