#!/usr/bin/env python3
"""Sign and bind a fresh graphics candidate; does not clone or start the VM."""
import argparse
import hashlib
import json
import plistlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
from Paths import checked, worktree_root
from Games.fex.kit import files as fex_files, PROFILES
from VenusGraphicsReceipt import provider_environment


def sha(path):
    with checked(path).open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--name", required=True)
    p.add_argument("--compile-receipt", required=True, type=Path)
    p.add_argument("--kernel", required=True, type=Path)
    p.add_argument("--initrd", required=True, type=Path)
    mode = p.add_mutually_exclusive_group()
    p.add_argument("--presentation", action="store_true", help="also package an AppKit window for linear or Wayland labs")
    mode.add_argument("--benchmark", action="store_true", help="720p presentation with an identical native Vulkan control")
    mode.add_argument("--offscreen-benchmark", action="store_true", help="same 720p work, no window or vsock")
    mode.add_argument("--offscreen-orbit", action="store_true", help="720p indexed animation with depth and coherent readback")
    mode.add_argument("--wsi", action="store_true", help="bind the headless swapchain workload")
    mode.add_argument("--zink", action="store_true", help="bind the offscreen Mesa EGL/GLES workload")
    mode.add_argument("--dmabuf", action="store_true", help="probe DMA-BUF inside one offline guest; no host FD import")
    mode.add_argument("--dmabuf-slot", action="store_true", help="check one boot-local mappable staging resource against Metal")
    mode.add_argument("--fex-vk", choices=PROFILES, help="offline x86-64 Vulkan test route")
    mode.add_argument("--app-window", action="store_true", help="use the matching private CWT1 viewer")
    p.add_argument("--game-sha256", help="pin an offline ARM64 vkQuake build and the LibreQuake fixtures")
    mode.add_argument("--wayland", type=Path, metavar="XDG_SHELL_XML",
                      help="bind the single-client wl_shm vkcube lab using the pinned stable protocol")
    p.add_argument("--full-hd", action="store_true", help="use the isolated 1080p benchmark profile")
    args = p.parse_args()
    if args.game_sha256 is not None and not args.app_window:
        p.error("--game-sha256 requires --app-window")
    if args.app_window and args.presentation:
        p.error("the CWT1 viewer does not use the embedded presenter")
    if args.presentation and (args.wsi or args.zink or args.dmabuf or args.dmabuf_slot or args.fex_vk or args.offscreen_benchmark or args.offscreen_orbit):
        p.error("headless and offscreen runs cannot create a window")
    if args.offscreen_orbit and args.full_hd:
        p.error("the indexed scene fixes the image size at 1280x720")
    args.presentation = args.presentation or args.benchmark
    args.benchmark = args.benchmark or args.offscreen_benchmark or args.offscreen_orbit
    if args.full_hd and not (args.benchmark or args.wayland):
        p.error("full HD requires a benchmark or Wayland profile")
    root = worktree_root(str(Path(__file__).resolve().parent))
    receipt = checked(args.compile_receipt.absolute())
    if not re.fullmatch(r"venus-graphics-stage[0-9]{1,3}", args.name) or not receipt.is_relative_to(root / "evidence"):
        p.error("fresh stage and owned compile receipt required")
    compiled = json.loads(receipt.read_text())
    if compiled.get("vk_slot", False) and not args.dmabuf_slot:
        p.error("the Vulkan slot build can only be used with --dmabuf-slot")
    try:
        vee_env = provider_environment(root, compiled, args.fex_vk)
    except (ValueError, OSError) as error:
        p.error(str(error))
    if bool(compiled.get("surface_kit")) != args.app_window:
        raise SystemExit("the CWT1 kit needs a dedicated build and workload")
    if not compiled["pass"] or compiled["changed_inputs"] or any(
            sha(name) != digest for name, digest in compiled["hashes"].items()):
        raise SystemExit("graphics requires an unchanged, successful Host compilation")
    unsigned = checked(root / ".build" / receipt.parent.name / "g2-host-venus")
    if sha(unsigned) != compiled["binaries"]["g2-host-venus"]:
        raise SystemExit("unsigned Host differs from compile receipt")
    os.umask(0o077)
    stage = root / ".build" / args.name
    stage.mkdir()
    bundle = stage / "CocoaWayGPULab.app"
    host = bundle / "Contents/MacOS/g2-host" if args.presentation else stage / "g2-host"
    if args.presentation:
        host.parent.mkdir(parents=True)
        with (bundle / "Contents/Info.plist").open("xb") as output:
            plistlib.dump({"CFBundleIdentifier": "dev.cocoaway.gpu-presentation-lab",
                           "CFBundleExecutable": "g2-host", "CFBundleName": "Cocoa-Way GPU Lab",
                           "CFBundlePackageType": "APPL", "CFBundleVersion": "1"}, output)
    shutil.copyfile(unsigned, host)
    host.chmod(0o700)
    entitlements = checked(root.parent / "entitlements.plist")
    signed = bundle if args.presentation else host
    subprocess.run(["/usr/bin/codesign", "--sign", "-", "--entitlements", str(entitlements), str(signed)],
                   timeout=15, check=True)
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", str(signed)], timeout=15, check=True)
    tools = [root / name for name in ("VenusGraphicsCheck.py", "Guest/venus-present.h", "Guest/venus-graphics.c", "Guest/venus-graphics.vert",
                                     "Guest/venus-graphics.frag", "Guest/venus-graphics-run.sh", "Guest/venus-icd-run.sh")]
    if args.wsi:
        tools.append(root / "Guest/venus-wsi-smoke.c")
    if args.zink:
        tools.extend((root / "Guest/zink.c", root / "Guest/zink-caps.c"))
    if args.dmabuf:
        tools.extend((root / "Guest/dmabuf-caps.c", root / "Guest/dmabuf-caps.sh"))
    if args.dmabuf_slot:
        tools.extend((root / "Guest/dmabuf-slot.c", root / "Guest/dmabuf-slot.sh"))
    if args.fex_vk:
        tools.extend(root / name for name in fex_files(root, args.fex_vk))
    if vee_env:
        tools.append(root / "VenusGraphicsReceipt.py")
    if args.app_window:
        tools.extend((root / "Guest/app-window.sh", root / "Guest/app-slot.c", root / "Guest/venus-pacing.c"))
        if args.game_sha256 is not None:
            from Games.kit import files
            tools.extend(root / name for name in files(root, args.game_sha256))
    if args.wayland:
        # Compile in the disposable Guest with its own wayland-scanner.
        xml = stage / "xdg-shell.xml"
        shutil.copyfile(checked(args.wayland.absolute()), xml)
        if sha(xml) != "7ba7f9c8473deee674cb1f154a18abd0bb0cc072604fc055b0c15e459fc4c7df":
            raise SystemExit("expected stable xdg-shell.xml from wayland-protocols 0.32.13 (Rust crate)")
        tools += [xml, root / "Guest/venus-wayland.c", root / "Guest/venus-pacing.c"]
    shader_stem = "Guest/venus-graphics"
    if args.offscreen_orbit:
        # Keep the accepted fullscreen fixture unchanged. All three clients use
        # the same materialized translation unit and shader bytes.
        base = checked(root / "Guest/venus-graphics.c")
        if sha(base) != "1fb03e6adb3956f2f65e3eef1de7f1c0205763f6058db0765aec62b4f4882483":
            raise SystemExit("unexpected graphics fixture; review the indexed overlay")
        overlay = checked(root / "Orbit/orbit.patch")
        header = checked(root / "Orbit/orbit.h")
        shutil.copyfile(header, stage / "orbit.h")
        subprocess.run(["/usr/bin/patch", "-s", "-f", "-F", "0", "-o", "orbit.c", base, overlay],
                       cwd=stage, check=True, timeout=10)
        shader_stem = "Orbit/orbit"
        tools += [header, overlay, root / "WineControl/Control.h", stage / "orbit.c", stage / "orbit.h",
                  root / "Orbit/orbit.vert", root / "Orbit/orbit.frag"]
    if args.benchmark:
        for suffix in ("vert", "frag"):
            shader = stage / (suffix + ".spv")
            subprocess.run(["glslc", "-DG2_BENCH=1", f"-DG2_FULL_HD={int(args.full_hd)}", "--target-env=vulkan1.1",
                            str(root / (shader_stem + "." + suffix)), "-o", str(shader)],
                           check=True, timeout=15)
            tools.append(shader)
    paths = [Path(name) for name in compiled["hashes"]]
    if args.presentation:
        paths += [bundle / "Contents/Info.plist", bundle / "Contents/_CodeSignature/CodeResources"]
    paths += [host, receipt, entitlements, *tools, args.kernel.absolute(), args.initrd.absolute(),
              root.parent / "scripts/g2-run.py", root.parent / "scripts/g2-prepare.py", Path(__file__).resolve()]
    readiness = root / "evidence" / (args.name + "-readiness.json")
    with readiness.open("x") as output:
        json.dump({"guest_go": False, "presentation": args.presentation, "benchmark": args.benchmark,
                   "wsi": args.wsi, "wayland": bool(args.wayland), "orbit": args.offscreen_orbit,
                   "zink": args.zink, "app_window": args.app_window, "game_sha256": args.game_sha256,
                   "fex_vk": args.fex_vk, "dmabuf": args.dmabuf,
                   "dmabuf_slot": args.dmabuf_slot,
                   "vk_slot": compiled.get("vk_slot", False),
                   **({"vee_mvk": True} if vee_env else {}),
                   "full_hd": args.full_hd, "signed_host": str(host),
                   "guest_control_and_compile_receipt": str(receipt),
                   "artifacts_sha256": {str(path): sha(path) for path in paths}}, output, indent=2)
    print(readiness)


if __name__ == "__main__":
    main()
