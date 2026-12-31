#!/usr/bin/env python3
"""Build the explicit single-app Linux viewer kit. No install, VM boot or network."""
import argparse
import ctypes
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
SWIFT = ROOT / "native/machines"
INSTALLER = "install.sh"


def panel_app(guest, release, choices):
    """Mirror Layout::bytes().is_empty() without executing a Linux ELF on macOS."""
    binary = guest.read_bytes()
    if not binary.startswith(b"\x7fELF\x02\x01") or binary[18:20] != b"\xb7\x00":
        raise ValueError("Expected an ARM64 Linux guest bridge.")
    fields = (b"--capabilities", b'"panel_app":', b'"panel_check":')
    if choices:
        fields += (b'"panel_choices":', b'"panel_clipboard":', b'"panel_clipboard_check":', b'"panel_decorations":')
    if not all(field in binary for field in fields):
        raise ValueError("Expected a panel bridge with app, check and offer capabilities.")
    # Only the OUT_DIR referenced by *this* executable's Cargo dep-info counts.
    # Other builds may have different feature flags or optional XKB data.
    dep = release / "cocoa-way-bridge.d"
    if dep.resolve(strict=True) != dep or not dep.is_file() or dep.stat().st_size > 1 << 20:
        raise ValueError("Unexpected bridge dependency file.")
    deps = dep.read_text().replace(r"\ ", " ")
    build = release / "build"
    pattern = re.escape(str(build)) + r"/(cocoa-wayland-lite-[0-9a-f]+)/out/panel-(us|gb|de|fr)\.xkb(?=\s|$)"
    entries = re.findall(pattern, deps)
    dirs = {directory for directory, _ in entries}
    if len(dirs) != 1:
        raise ValueError("Expected a single set of panel bridge keymap dependencies.")
    out = build / dirs.pop() / "out"
    selectable = b'"panel_layouts":' in binary and b"--layout" in binary
    codes = ("us", "gb", "de", "fr") if selectable else ("us",)
    if {code for _, code in entries} != set(codes):
        raise ValueError("Panel keyboard dependencies do not match the staged guest bridge.")
    layouts = []
    for code in codes:
        path = out / f"panel-{code}.xkb"
        if path.resolve(strict=True) != path or not path.is_file() or path.stat().st_size > 1 << 20:
            raise ValueError(f"Unexpected panel keymap dependency: {code}")
        data = path.read_bytes()
        symbols = f'xkb_symbols "pc_{code}'.encode()
        if not data and code != "us":
            if symbols in binary:
                raise ValueError(f"Stale empty keymap for embedded layout: {code}")
            continue
        if (not data.startswith(b"xkb_keymap {") or not data.endswith(b"\0")
                or (code != "us" and symbols not in data)
                or data.count(b"\0") != 1 or data not in binary):
            raise ValueError(f"Missing or mismatched embedded panel keymap: {code}")
        layouts.append(code)
    app = dict(command="cocoa-way-bridge app /absolute/program", keyboard="us",
               requires_approval=True, clipboard=False, pacing_option="--paced",
               capabilities="cocoa-way-bridge --capabilities", check="cocoa-way-bridge check /absolute/program")
    if selectable:
        app.update(panel_layouts=layouts, panel_layouts_source="embedded-keymaps")
        if len(layouts) > 1:
            app["layout_option"] = "--layout"
    return app


def bridge_media(guest, *, installer=True):
    """Produce a read-only Linux tools disk, not a share of the build directory."""
    image = guest.with_name("cocoa-way-tools.iso")
    files = {"cocoa-way-bridge": (guest.read_bytes(), 0o555)}
    if installer:
        script = ROOT / "scripts/linux-bridge-install.sh"
        if (script.resolve(strict=True) != script or not script.is_file()
                or not 0 < script.stat().st_size <= 64 << 10):
            raise ValueError("Expected a regular Linux bridge installer.")
        files[INSTALLER] = (script.read_bytes(), 0o444)
    # Feed bsdtar only these bytes. No working paths, macOS metadata or host UID.
    source = io.BytesIO()
    with tarfile.open(fileobj=source, mode="w") as archive:
        for name, (data, mode) in files.items():
            info = tarfile.TarInfo(name)
            info.size, info.mode = len(data), mode
            archive.addfile(info, io.BytesIO(data))
    env = dict(os.environ, TMPDIR=str(image.parent))
    tar = "/usr/bin/bsdtar"
    subprocess.run([tar, "-cf", image, "--format=iso9660", "--options=iso9660:volume-id=COCOA_WAY",
                    "@-"], input=source.getvalue(), check=True, env=env)
    image.chmod(0o400)
    names = subprocess.check_output([tar, "-tf", image]).splitlines()
    if [n for n in names if n not in (b".", b"./")] != [name.encode() for name in files]:
        raise ValueError("Unexpected Linux tools disk contents.")
    for name, (data, _) in files.items():
        if subprocess.check_output([tar, "-xOf", image, name]) != data:
            raise ValueError(f"The Linux tools disk did not round-trip {name}.")
    return image


def app_viewer(folder, viewer, run):
    # Sign this copy as a nested app before pinning its executable. The flat
    # viewer still serves standalone CLI kits without a bundle or Dock identity.
    app = folder / "Cocoa-Way Viewer.app"
    contents = app / "Contents"
    binary = contents / "MacOS" / viewer.name
    binary.parent.mkdir(parents=True)
    shutil.copyfile(viewer, binary)
    binary.chmod(0o700)
    (contents / "Resources").mkdir()
    shutil.copyfile(ROOT / "assets/AppIcon.icns", contents / "Resources/AppIcon.icns")
    info = dict(CFBundleIdentifier="com.jxz.cocoa-way.viewer", CFBundleExecutable=viewer.name,
                CFBundleName="Cocoa-Way Viewer", CFBundlePackageType="APPL", CFBundleVersion="1",
                CFBundleIconFile="AppIcon.icns", LSMinimumSystemVersion="14.0",
                NSHighResolutionCapable=True, NSSupportsAutomaticGraphicsSwitching=True)
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    run("/usr/bin/codesign", "--force", "--timestamp=none", "--sign", "-", app)
    run("/usr/bin/codesign", "--verify", "--strict", app)
    return binary, {path.relative_to(folder).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
                    for path in sorted(contents.rglob("*")) if path.is_file()}


def build(*, gtk_fixture=False, guest_tools=False, panel=False, app_slot=False, guest_rustc=None, output=None):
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
    if output is not None:
        output = output.absolute()
        if (os.path.lexists(output) or output.parent.resolve(strict=True) != output.parent
                or output.parent.stat().st_dev != TARGET.stat().st_dev):
            raise ValueError("Expected a fresh --output on the checkout volume.")
    if shutil.disk_usage(TARGET).free < 302 << 30:
        raise ValueError("Reserve 300 GiB plus 2 GiB for this build.")
    # Never expose an unfinished kit, including to a concurrent preview builder.
    with tempfile.TemporaryDirectory(prefix=".cw-surface-", dir=TARGET) as staging:
        work = Path(staging)
        folder = work / "kit"
        folder.mkdir(mode=0o700)
        output = output or TARGET / ("surface-kit-" + work.name.removeprefix(".cw-surface-"))
        print(output, flush=True)
        assemble(folder, bridge, cache, gtk_fixture, guest_tools, panel, app_slot, guest_rustc)
        rename = ctypes.CDLL(None, use_errno=True).renamex_np
        rename.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
        if rename(bytes(folder), bytes(output), 4):  # Darwin RENAME_EXCL
            raise OSError(ctypes.get_errno(), "exclusive kit publication failed", str(output))
    print("Verified local kit. Nothing installed or started.")
    return output


def assemble(folder, bridge, cache, gtk_fixture, guest_tools, panel, app_slot, guest_rustc):
    bridge["build"](folder, "gtk", viewer=True, panel_keymap=True, app_slot=app_slot,
                    guest_rustc=guest_rustc)
    viewer, guest, worker = (folder / name for name in ("cocoa-way-viewer", "cocoa-way-bridge", "cocoa-way-vm"))
    for program, source in [(viewer, bridge["PROBE"]), (guest, bridge["PROBE"] / bridge["ARCH"])]:
        path = source / "release" / program.name
        if path.resolve(strict=True) != path or not path.is_file():
            raise ValueError(f"Unexpected build product: {path}")
        shutil.copyfile(path, program)
        program.chmod(0o700)

    choices = not gtk_fixture and not app_slot
    app_info = panel_app(guest, bridge["PROBE"] / bridge["ARCH"] / "release", choices)
    if choices:
        app_info.update(offer="cocoa-way-bridge offer /absolute/first /absolute/second", max_choices=8,
                        manual_clipboard=dict(option="--clipboard", default=False, formats=["utf8", "png"],
                                              check="cocoa-way-bridge check --clipboard /absolute/program"))

    def run(*args):
        subprocess.run(args, cwd=ROOT, check=True, env=dict(os.environ, TMPDIR=str(folder)),
                       stdin=subprocess.DEVNULL)

    run("/usr/bin/codesign", "--force", "--timestamp=none", "--sign", "-", viewer)
    packaged, app_hashes = (viewer, {}) if gtk_fixture or app_slot else app_viewer(folder, viewer, run)
    media = bridge_media(guest, installer=choices)
    pin = folder / "ViewerPin.swift"
    pin.write_text("enum ViewerPin {\n"
                   f"static let sha256: [UInt8] = {list(hashlib.sha256(viewer.read_bytes()).digest())}\n"
                   f"static let packaged: [UInt8] = {list(hashlib.sha256(packaged.read_bytes()).digest())}\n"
                   f"static let media: [UInt8] = {list(hashlib.sha256(media.read_bytes()).digest())}\n"
                   "}\n")
    run("xcrun", "--sdk", "macosx", "swiftc", "-O", "-warnings-as-errors", "-D", "SURFACE_KIT",
        *(["-D", "SURFACE_GTK_QA"] if gtk_fixture else []),
        *(["-D", "CW_PANEL_CHOICES", "-D", "CW_PANEL_CLIPBOARD"] if choices else []),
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
                app=app_info,
                manual_start=dict(option="--manual-start", offer="viewer_offer",
                                  start="viewer-start", skip="viewer-skip"),
                bridge_media=dict(option="--bridge-media", label="COCOA_WAY", read_only=True,
                                  contents=[guest.name, INSTALLER] if choices else [guest.name]),
                sha256={p.name: bridge["digest"](p) for p in (worker, viewer, guest, media)})
    if app_hashes:
        meta["viewer_app"] = app_hashes
    if app_slot:
        meta["app_slot"] = "CWT1_SLOT1"
        meta["app_presentation"] = "CWT1_PRESENT1"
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


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cargo = runpy.run_path(str(ROOT / "scripts/cargo_sources.py"))
    cargo["arguments"](parser)
    parser.add_argument("--output", type=Path, help="new kit directory on the checkout volume, e.g. BUILDS/surface")
    parser.add_argument("--guest-tools", action="store_true", help="include the Linux read-only catalog helper")
    parser.add_argument("--guest-rustc", type=Path,
                        help="absolute guest rustc path with sibling cargo and aarch64-unknown-linux-musl (default: nightly)")
    parser.add_argument("--panel", action="store_true", help="include the Mac development panel")
    parser.add_argument("--app-slot", action="store_true", help="G2 offline staging lab only")
    args = parser.parse_args()
    os.umask(0o077)
    with cargo["selected"](args):
        build(guest_tools=args.guest_tools, panel=args.panel, app_slot=args.app_slot,
              guest_rustc=args.guest_rustc, output=args.output)
