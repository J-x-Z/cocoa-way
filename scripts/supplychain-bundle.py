#!/usr/bin/env python3
"""Build and verify a macOS app using the same path in CI and releases.

Requires already-built --locked release binaries and native macOS tools. Never
downloads or starts a container/VM/image. Refuses an existing output directory.
Use --check to verify an existing bundle without changing it.
For a trusted local Linux viewer kit, pass --surface-kit DIR and the independently
approved --surface-kit-sha256 of its kit.json to both creation and verification.
"""

import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parent.parent
VM_HELPER = "cocoa-way-vm"
VIEWER = "cocoa-way-viewer"
MEDIA = "cocoa-way-tools.iso"
BRIDGE = "cocoa-way-bridge"
INSTALLER = "install.sh"
SURFACE_FILES = (VM_HELPER, VIEWER, MEDIA)
VIEWER_APP = "Cocoa-Way Viewer.app"
VIEWER_MAIN = VIEWER_APP + "/Contents/MacOS/" + VIEWER
VIEWER_DATA = tuple(VIEWER_APP + "/Contents/" + name for name in
                    ("Info.plist", "Resources/AppIcon.icns", "_CodeSignature/CodeResources"))
VIEWER_FILES = (VIEWER_MAIN, *VIEWER_DATA)
TOOLS = ("cocoa-wayctl", "cocoa-way-mcp", "cocoa-way-research-mcp")
EXECUTABLES = ("cocoa-way", *TOOLS, VM_HELPER)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def run(*command):
    return subprocess.check_output(command, text=True, cwd=ROOT)


def kit_file(path, limit):
    require(path.resolve(strict=True) == path and path.is_file(), f"Not a regular kit file: {path.name}")
    meta = path.stat()
    require(meta.st_nlink == 1 and 0 < meta.st_size <= limit, f"Invalid kit file: {path.name}")
    return path


def surface_member(directory, name, *, source=False):
    # macOS treats everything in Contents/MacOS as code, including ISO data.
    if not source and name == MEDIA:
        return directory.parent / "Resources" / name
    if not source and name in VIEWER_FILES:
        return directory.parent / "Helpers" / name
    return directory / name


def surface_files(pins):
    if VIEWER_MAIN in pins:
        return (VM_HELPER, MEDIA, *VIEWER_FILES)
    return SURFACE_FILES


def verify_surface_files(directory, pins, *, source=False):
    names = surface_files(pins)
    if source:
        names += (BRIDGE,) if VIEWER in names else (VIEWER, BRIDGE)
    elif VIEWER_MAIN in names:
        flat = directory / VIEWER
        require(not (flat.exists() or flat.is_symlink()), "Conflicting viewer binaries")
    for name in names:
        path = kit_file(surface_member(directory, name, source=source), 32 << 20)
        with path.open("rb") as stream:
            require(hashlib.file_digest(stream, "sha256").hexdigest() == pins.get(name),
                    f"Surface kit SHA-256 mismatch: {name}")
        if name == MEDIA:
            require(not path.stat().st_mode & 0o333, "Tools ISO must be read-only and non-executable")
        elif name not in VIEWER_DATA:
            require(os.access(path, os.X_OK), f"Non-executable kit file: {name}")


def load_surface_kit(directory, digest):
    require(digest and re.fullmatch("[0-9a-f]{64}", digest), "Expected --surface-kit-sha256 for kit.json")
    data = kit_file(directory / "kit.json", 64 << 10).read_bytes()
    require(hashlib.sha256(data).hexdigest() == digest, "Surface kit manifest SHA-256 mismatch")
    kit = json.loads(data)
    require(isinstance(kit, dict) and type(kit.get("version")) is int and kit["version"] == 1
            and kit.get("protocol") == "CWT1"
            and kit.get("host") == "macos-arm64" and kit.get("guest") == "linux-aarch64"
            and kit.get("worker_option") == "--surface-viewer" and kit.get("guest_mode") == "run-virtio"
            and kit.get("gtk_fixture") is False and "app_slot" not in kit and "app_presentation" not in kit,
            "Expected an interactive ARM64 Linux CWT1 kit, not a QA or app-slot kit")
    media = kit.get("bridge_media")
    require(isinstance(kit.get("app"), dict) and kit["app"].get("requires_approval") is True
            and kit["app"].get("clipboard") is False
            and kit.get("manual_start") == dict(option="--manual-start", offer="viewer_offer",
                                                start="viewer-start", skip="viewer-skip")
            and isinstance(media, dict) and media.get("read_only") is True
            and media.get("contents") in ([BRIDGE], [BRIDGE, INSTALLER])
            and media == dict(option="--bridge-media", label="COCOA_WAY",
                              read_only=True, contents=media["contents"]),
            "Missing one-shot approval or read-only bridge media contract")
    pins = kit.get("sha256")
    require(isinstance(pins, dict), "Missing kit digests")
    if "viewer_app" in kit:
        app_hashes = kit["viewer_app"]
        require(isinstance(app_hashes, dict) and set(app_hashes) == set(VIEWER_FILES),
                "Unexpected nested viewer contents")
        pins = {**pins, **app_hashes}
    verify_surface_files(directory, pins, source=True)
    # The raw Linux ELF is a reference only. Ship just the worker-pinned ISO.
    image = directory / MEDIA
    with image.open("rb") as stream:
        stream.seek(16 * 2048)
        header = stream.read(72)
    require(header[:7] == b"\x01CD001\x01" and header[40:].rstrip(b" ") == b"COCOA_WAY",
            "Expected a COCOA_WAY ISO 9660 primary volume")
    names = subprocess.check_output(["/usr/bin/bsdtar", "-tf", image]).splitlines()
    require([name for name in names if name not in (b".", b"./")] == [n.encode() for n in media["contents"]],
            "Tools ISO file list does not match the approved kit")
    require(hashlib.sha256(subprocess.check_output(["/usr/bin/bsdtar", "-xOf", image, BRIDGE])).hexdigest()
            == pins[BRIDGE], "Tools ISO does not contain the matching Linux bridge")
    if INSTALLER in media["contents"]:
        script = kit_file(ROOT / "scripts/linux-bridge-install.sh", 64 << 10)
        require(subprocess.check_output(["/usr/bin/bsdtar", "-xOf", image, INSTALLER]) == script.read_bytes(),
                "Tools ISO does not contain the matching Linux bridge installer")
    return {name: pins[name] for name in surface_files(pins)}


def check_surface_probe(worker):
    raw = subprocess.check_output([str(worker), "--probe"], cwd="/", stdin=subprocess.DEVNULL,
                                  env={"PATH": "/usr/bin:/bin:/usr/sbin:/sbin"}, timeout=15)
    caps = json.loads(raw)
    require(isinstance(caps, dict) and caps.get("state") == "ready" and caps.get("arch") == "arm64"
            and caps.get("surface_viewer") is True and caps.get("bridge_media") is True,
            "Packaged VM worker did not recognize the viewer and tools ISO")
    for field in ("cpus", "memory_mib"):
        low, high = caps.get("min_" + field), caps.get("max_" + field)
        require(type(low) is int and type(high) is int and 0 < low <= high, "Invalid VM capacity limits")


def inside(path, app):
    require(path.resolve().is_relative_to(app.resolve()), f"Path escapes app: {path}")
    require(path.is_file(), f"Missing bundled dependency: {path}")
    return path.resolve()


def system_library(name):
    # Normalize before checking so /usr/lib/../../opt is not mistaken for system.
    normalized = os.path.normpath(name)
    return normalized.startswith(("/usr/lib/", "/System/Library/"))


def expand_path(name, binary, executable):
    for prefix, base in (("@loader_path", binary.parent), ("@executable_path", executable.parent)):
        if name == prefix:
            return base
        if name.startswith(prefix + "/"):
            return base / name[len(prefix) + 1:]
    raise ValueError(f"External or unsupported load path in {binary}: {name}")


def rpaths(load_commands):
    return re.findall(r"cmd LC_RPATH\n.*?\n\s*path (.+?) \(offset \d+\)", load_commands)


def minimum_versions(load_commands):
    return re.findall(r"cmd LC_(?:BUILD_VERSION|VERSION_MIN_MACOSX)\n.*?\n\s*(?:minos|version) ([0-9.]+)", load_commands, re.DOTALL)


def version_tuple(version):
    parts = tuple(int(part) for part in version.split("."))
    return parts + (0,) * (3 - len(parts))


def resolve_dependency(name, binary, executable, search_paths, app):
    require("pixman" not in name.lower(), f"Unexpected pixman linkage: {name}")
    if system_library(name):
        return None
    if name.startswith("@rpath/"):
        candidates = [path / name[len("@rpath/"):] for path in search_paths]
        require(candidates, f"No rpath for {name} in {binary}")
        # Reject an escaping candidate even if another rpath would resolve it.
        for path in candidates:
            require(path.resolve().is_relative_to(app.resolve()), f"rpath escapes app: {path}")
        matches = [inside(path, app) for path in candidates if path.is_file()]
        require(matches and len(set(matches)) == 1, f"Missing or ambiguous rpath dependency: {name}")
        return matches[0]
    return inside(expand_path(name, binary, executable), app)


PREVIEW_ID = "com.jxz.cocoa-way.preview"
PREVIEW_HELP = "Developer Preview.html"
PREVIEW_GUIDE = ROOT / "native/preview/DeveloperPreview.html"


def check_bundle(app, version, arch, surface=None, *, preview=False):
    app = app.resolve()
    with (app / "Contents/Info.plist").open("rb") as stream:
        info = plistlib.load(stream)
    require(info["CFBundleVersion"] == info["CFBundleShortVersionString"] == version, "Bundle version mismatch")
    require(info["CFBundleExecutable"] == "cocoa-way", "Wrong bundle executable")
    require(info["CFBundleIdentifier"] == (PREVIEW_ID if preview else "com.jxz.cocoa-way"),
            "Wrong application channel")
    machines = preview == "machines"
    require(info.get("CWPreviewEdition") == ("machines" if machines else None), "Wrong preview edition")
    if preview:
        guide = inside(app / "Contents/Resources" / PREVIEW_HELP, app)
        require(guide.read_bytes() == PREVIEW_GUIDE.read_bytes(), "Preview guide mismatch")
    require(info.get("CFBundleIconFile") == "AppIcon.icns", "Wrong application icon")
    icon = inside(app / "Contents/Resources/AppIcon.icns", app)
    require(icon.read_bytes() == (ROOT / "assets/AppIcon.icns").read_bytes(), "Application icon mismatch")
    for name in ("LICENSE", "NOTICE"):
        inside(app / "Contents/Resources/AetherGlass" / name, app)
    declared_minimum = version_tuple(info["LSMinimumSystemVersion"])
    if preview:
        floor = "26.0" if machines else "27.0"
        require(arch == "arm64" and declared_minimum >= version_tuple(floor),
                f"This preview requires Apple Silicon and macOS {floor} or later")
        if machines:
            require(surface is not None and VIEWER_MAIN in surface, "Missing VM App Windows kit")
            inside(app / "Contents/Resources/LICENSE", app)
    macos = app / "Contents/MacOS"
    require(not ((macos / MEDIA).exists() or (macos / MEDIA).is_symlink()), "Tools media in code directory")
    binaries = [macos / name for name in EXECUTABLES]
    vm_helper = macos / VM_HELPER
    viewer_app = app / "Contents/Helpers" / VIEWER_APP
    if surface is None or VIEWER_MAIN not in surface:
        require(not (viewer_app.exists() or viewer_app.is_symlink()), "Unexpected nested viewer")
    if surface is not None:
        require(arch == "arm64" and declared_minimum >= version_tuple("14.0"), "Invalid surface kit target")
        verify_surface_files(macos, surface)
        if VIEWER_MAIN in surface:
            run("codesign", "--verify", "--strict", str(viewer_app))
            binaries.append(surface_member(macos, VIEWER_MAIN))
        else:
            binaries.append(macos / VIEWER)
    else:
        require(not any(p.exists() or p.is_symlink() for p in
                        (macos / VIEWER, surface_member(macos, MEDIA))),
                "Unexpected surface kit files; specify the approved kit for --check")
    framework_dir = app / "Contents/Frameworks"
    require(framework_dir.is_dir() and not framework_dir.is_symlink(), "Missing/invalid Frameworks directory")
    for path in framework_dir.rglob("*"):
        require(not path.is_symlink(), f"Symlinked framework needs review: {path}")
    libraries = [path for path in framework_dir.rglob("*") if path.is_file()]
    for binary in binaries + libraries:
        inside(binary, app)
        require(not binary.is_symlink(), f"Symlinked Mach-O: {binary}")
        require(arch in run("lipo", "-archs", str(binary)).split(), f"Wrong architecture in {binary}")
        commands = run("otool", "-l", str(binary))
        minimums = minimum_versions(commands)
        require(minimums, f"No macOS deployment target in {binary}")
        # Only the stock worker has an independent macOS 13 launch guard.
        allowed = version_tuple("13.0") if binary == vm_helper and surface is None else declared_minimum
        require(all(version_tuple(value) <= allowed for value in minimums),
                f"Bundle understates minimum macOS for {binary}")
        for entry in rpaths(commands):
            path = expand_path(entry, binary, binaries[0])
            require(path.resolve().is_relative_to(app), f"External LC_RPATH in {binary}: {entry}")
        run("codesign", "--verify", "--strict", str(binary))
        raw = subprocess.check_output(["codesign", "-d", "--entitlements", "-", "--xml", str(binary)],
                                      stderr=subprocess.DEVNULL)
        expected = {"com.apple.security.virtualization": True} if binary == vm_helper else {}
        require((plistlib.loads(raw) if raw else {}) == expected, f"Unexpected entitlements: {binary}")
    visited = set()
    for executable in binaries:
        require(os.access(executable, os.X_OK), f"Non-executable helper: {executable}")
        executable_rpaths = [expand_path(name, executable, executable)
                             for name in rpaths(run("otool", "-l", str(executable)))]
        pending = [executable]
        per_executable = set()
        while pending:
            binary = pending.pop()
            if binary in per_executable:
                continue
            per_executable.add(binary)
            visited.add(binary)
            search_paths = [expand_path(name, binary, executable)
                            for name in rpaths(run("otool", "-l", str(binary)))] + executable_rpaths
            for line in run("otool", "-L", str(binary)).splitlines()[1:]:
                name = line.strip().rsplit(" (compatibility version ", 1)[0]
                require(name, f"Malformed dependency in {binary}")
                resolved = resolve_dependency(name, binary, executable, search_paths, app)
                if resolved:
                    pending.append(resolved)
    require(set(libraries).issubset(visited), "Bundle has unexpected unreferenced framework files")
    resources = app / "Contents/Resources"
    for relative in ("rules/evdev", "keycodes/evdev", "symbols/us"):
        inside(resources / "xkb" / relative, app)
    run("bash", "scripts/bundle-example-resources.sh", "--check", str(resources / "container-images"))
    run("codesign", "--verify", "--deep", "--strict", str(app))
    if surface is not None:
        check_surface_probe(vm_helper)
    if machines:
        # Do not read a developer's app-library selection or trust just the plist.
        with tempfile.TemporaryDirectory(dir=app.parent) as home:
            result = json.loads(subprocess.check_output(
                [macos / "cocoa-wayctl", "--json", "app-preview"], cwd=home,
                env={"HOME": home, "PATH": "/usr/bin:/bin", "CFFIXED_USER_HOME": home},
                timeout=15))
        require(result.get("ok") and result["data"].get("vm_preview") is True
                and result["data"]["library"]["paired_directory"] is None,
                "The VM preview requires an unpaired vm-preview build")
    # Check installed siblings without relying on the checkout or a PATH copy.
    for name in TOOLS:
        args = ["--help"] if name == "cocoa-wayctl" else []
        subprocess.run([str(macos / name), *args], cwd="/", check=True, input=b"",
                       stdout=subprocess.DEVNULL, timeout=15)
    print(f"Verified {len(binaries)} executables, {len(libraries)} transitive dylibs, resources and ad-hoc signatures")


def create_bundle(app, version, kit=None, surface=None, release=None, *, preview=False, notices=None):
    release = release or ROOT / "target/release"
    require(not app.exists() and not app.is_symlink(), f"Output already exists: {app}")
    binaries = app / "Contents/MacOS"
    resources = app / "Contents/Resources"
    binaries.mkdir(parents=True)
    resources.mkdir()
    for name in EXECUTABLES:
        if name != VM_HELPER:
            shutil.copy2(release / name, binaries / name)
    if kit is None:
        run("bash", "scripts/build-vm-helper.sh", str(binaries / VM_HELPER))
    else:
        for member in surface_files(surface):
            dest = surface_member(binaries, member)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(kit / member, dest)
            dest.chmod(0o444 if member == MEDIA or member in VIEWER_DATA else 0o755)
        verify_surface_files(binaries, surface)
    shutil.copy2(ROOT / "assets/AppIcon.icns", resources / "AppIcon.icns")
    credits = resources / "AetherGlass"
    credits.mkdir()
    for name in ("LICENSE", "NOTICE"):
        shutil.copy2(ROOT / "src/container_mode/glass" / name, credits / name)
    info = {
        "CFBundleExecutable": "cocoa-way", "CFBundleIdentifier": "com.jxz.cocoa-way",
        "CFBundleName": "Cocoa-Way", "CFBundleDisplayName": "Cocoa-Way",
        "CFBundleVersion": version, "CFBundleShortVersionString": version,
        "CFBundlePackageType": "APPL", "CFBundleIconFile": "AppIcon.icns",
        "LSMinimumSystemVersion": "14.0" if kit else "11.0", "NSHighResolutionCapable": True,
        "LSApplicationCategoryType": "public.app-category.developer-tools",
    }
    if preview:
        # The paired build has an external arm64-apple-macos27.0 runtime.
        # The standalone edition ships no Linux system image or game engine.
        if preview == "machines":
            info["CWPreviewEdition"] = "machines"
            shutil.copyfile(ROOT / "LICENSE", resources / "LICENSE")
            if notices is not None:
                shutil.copyfile(notices, resources / "Third-Party Notices.zip")
        info.update(CFBundleIdentifier=PREVIEW_ID, CFBundleName="Cocoa-Way Preview",
                    LSMinimumSystemVersion="26.0" if preview == "machines" else "27.0",
                    CFBundleDisplayName="Cocoa-Way 3.0 Developer Preview")
        shutil.copyfile(PREVIEW_GUIDE, resources / PREVIEW_HELP)
    with (app / "Contents/Info.plist").open("wb") as stream:
        plistlib.dump(info, stream)
    run("bash", "scripts/bundle-example-resources.sh", str(resources / "container-images"))
    run("bash", "scripts/bundle-macos-app.sh", str(app), *(["--preserve-surface-kit"] if kit else []))


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("app", type=Path)
    parser.add_argument("--version")
    parser.add_argument("--developer-preview", action="store_true",
                        help="mark a paired pre-release build; never use the release identifier")
    parser.add_argument("--arch", default=platform.machine())
    parser.add_argument("--cargo-release", type=Path, help="explicit local Cargo release directory")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--surface-kit", type=Path, help="explicit trusted local build-surface-kit.py directory")
    parser.add_argument("--surface-kit-sha256", help="approved SHA-256 of the staged kit.json")
    args = parser.parse_args()
    require(platform.system() == "Darwin", "Native macOS bundle tools are required")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    if args.developer_preview:
        require(args.version is None and (args.check or args.cargo_release and
                os.environ.get("COCOA_WAY_SESSION_PINFILE")), "only for paired, untagged builds")
        version = "3.0.0"
    require(args.version in (None, version), "Release tag/package version mismatch")
    app = args.app.absolute()
    require((args.surface_kit is None) == (args.surface_kit_sha256 is None),
            "Specify both --surface-kit and --surface-kit-sha256, or neither")
    kit = surface = None
    if args.surface_kit is not None:
        require(args.arch == platform.machine() == "arm64" and version_tuple(platform.mac_ver()[0]) >= (14, 0, 0),
                "Surface kits require Apple Silicon and macOS 14 or newer")
        kit = args.surface_kit.absolute()
        surface = load_surface_kit(kit, args.surface_kit_sha256)
    if args.check:
        check_bundle(app, version, args.arch, surface, preview=args.developer_preview)
        return

    require(not app.exists() and not app.is_symlink(), f"Output already exists: {app}")
    app.parent.mkdir(parents=True, exist_ok=True)
    # Both bundle variants must pass the same checks before they become visible.
    # RENAME_EXCL also protects a directory created by a competing build.
    with tempfile.TemporaryDirectory(dir=app.parent, prefix=".cw-bundle-") as staging:
        candidate = Path(staging) / app.name
        create_bundle(candidate, version, kit, surface, args.cargo_release, preview=args.developer_preview)
        check_bundle(candidate, version, args.arch, surface, preview=args.developer_preview)
        rename = ctypes.CDLL(None, use_errno=True).renamex_np
        rename.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint]
        if rename(os.fsencode(candidate), os.fsencode(app), 0x00000004) != 0:
            err = ctypes.get_errno()
            raise OSError(err, os.strerror(err), str(app))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit(f"bundle check failed: {error}") from error
