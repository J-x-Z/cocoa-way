"""Package a fresh paired or machines-only Developer Preview, never a used runtime."""

import gzip
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shutil
import stat
import subprocess
import zipfile


ROOT = Path(__file__).resolve().parents[3]
ZIP = "Cocoa-Way-3.0-Developer-Preview-arm64.zip"
APP = "Cocoa-Way.app"
TOOLS = "Cocoa-Way Windows ARM64 Tools.iso"
RUNTIME = "Cocoa-Way Runtime"
GUIDE = "Developer Preview.html"
BASE = "/assets/runtime/base.ext4"
CONTENTS = APP + "/Contents/"
BRIDGE = CONTENTS + "Resources/cocoa-way-tools.iso"
EMBEDDED = CONTENTS + "Resources/" + GUIDE
MAIN = CONTENTS + "MacOS/cocoa-way"
HELPER = MAIN + "-vm"
INFO = CONTENTS + "Info.plist"


def store(source, blobs, size):
    # Name by expanded bytes. No original host paths, timestamps, xattrs or ACLs.
    tmp = blobs / "writing"
    digest = hashlib.sha256()
    with source.open("rb") as src, tmp.open("xb") as output:
        with gzip.GzipFile(filename="", fileobj=output, mode="wb", mtime=0, compresslevel=1) as sink:
            count = 0
            while data := src.read(2 << 20):
                count += len(data)
                if count > size:
                    raise ValueError("preview file grew while packaging")
                digest.update(data)
                sink.write(data)
            if count != size:
                raise ValueError("preview file shrank while packaging")
    label = digest.hexdigest()
    final = blobs / (label + ".gz")
    if final.exists():
        tmp.unlink()
    else:
        tmp.rename(final)
    return label


def vm_file(path, meta):
    # Mirror the installer: the edition label alone cannot admit a runtime.
    if path in (TOOLS, BRIDGE):
        return meta.st_size <= 32 << 20
    if not path.startswith(CONTENTS) or meta.st_size > 512 << 20:
        return False
    if path == INFO:
        return meta.st_size <= 1 << 20
    if path.startswith(CONTENTS + "MacOS/"):
        return path[len(CONTENTS + "MacOS/"):] in {
            "cocoa-way", "cocoa-wayctl", "cocoa-way-mcp", "cocoa-way-research-mcp",
            "cocoa-way-vm", "cocoa-way-viewer"} and bool(meta.st_mode & 0o100)
    return (path[len(CONTENTS):].startswith(("Resources/", "Frameworks/", "Helpers/", "_CodeSignature/"))
            and not path.lower().endswith((".iso", ".ext4", ".qcow2", ".img", ".raw", ".exe", ".dll")))


def payload(product, blobs, base, *, machines=False):
    names = {p.name for p in product.iterdir()}
    if product.is_symlink() or names - {APP, RUNTIME, TOOLS}:
        raise ValueError("unexpected preview contents")
    if machines:
        if (base is not None or names != {APP, TOOLS} or not stat.S_ISDIR((product / APP).lstat().st_mode)
                or not stat.S_ISREG((product / TOOLS).lstat().st_mode)):
            raise ValueError("expected only the app and Windows ARM64 tools disc")
    elif base is None:
        raise ValueError("missing base disk pin")
    files = []
    base_seen = False
    paths = set()
    expanded = 0
    for source in sorted(product.rglob("*")):
        path = source.relative_to(product).as_posix()
        meta = source.lstat()
        if any(p in ("state", ".git", ".DS_Store", "runs") for p in Path(path).parts):
            raise ValueError("not a fresh product: " + path)
        if machines:
            if (len(path.encode()) > 1024 or path.lower() in paths
                    or any(c in ":\\" or ord(c) < 32 or 127 <= ord(c) <= 159 for c in path)
                    or any(p.lower() in (RUNTIME.lower(), "fteready", "guest-inputs", "g2-host", "cw-fte")
                           for p in Path(path).parts)):
                raise ValueError("invalid machines preview path: " + path)
            paths.add(path.lower())
        if stat.S_ISDIR(meta.st_mode):
            continue
        mode = stat.S_IMODE(meta.st_mode)
        if (not stat.S_ISREG(meta.st_mode) or meta.st_nlink != 1 or mode & 0o7022
                or not 0 < meta.st_size <= 8 << 30):
            raise ValueError("unpackable file: " + path)
        expanded += meta.st_size
        if machines and (not vm_file(path, meta) or len(files) >= 4096 or expanded > 2 << 30):
            raise ValueError("unexpected or oversized machines preview file: " + path)
        disk = path.startswith(RUNTIME + "/") and path.endswith(BASE)
        # All variants were just cloned from the same verified immutable source.
        # At installation the other generations get separate APFS clone identities.
        digest = base[1] if disk and base_seen else store(source, blobs, meta.st_size)
        if disk:
            if (meta.st_size, digest) != tuple(base):
                raise ValueError("unexpected base disk")
            base_seen = True
        files.append(dict(path=path, mode=mode, bytes=meta.st_size, sha256=digest))
    if machines:
        required = {INFO, MAIN, HELPER, TOOLS, BRIDGE, EMBEDDED}
        if not required.issubset(item["path"] for item in files):
            raise ValueError("incomplete machines preview")
    elif not base_seen:
        raise ValueError("missing base disk")
    return json.dumps(files, sort_keys=True, separators=(",", ":")).encode()


def package(product, work, base):
    _package(product, work, base, machines=False)


def package_vm(product, work):
    """Build the same Setup without a game library or guest OS."""
    _package(product, work, None, machines=True)


def _package(product, work, base, *, machines):
    if shutil.disk_usage(work).free < 320 << 30:
        raise ValueError("reserve 300 GiB plus 20 GiB for setup packaging")
    if work.resolve().is_relative_to(product.resolve()):
        raise ValueError("setup workspace must be outside the product")
    print("Building Developer Preview installer", "(machines)" if machines else "(one compressed base image)", flush=True)
    app = work / "Install Cocoa-Way.app"
    app.mkdir()
    mac = app / "Contents/MacOS"
    resources = app / "Contents/Resources"
    blobs = resources / "Payload"
    blobs.mkdir(parents=True)
    mac.mkdir()
    catalog = payload(product, blobs, base, machines=machines)
    guide = (ROOT / "native/preview/DeveloperPreview.html").read_bytes()
    raw_info = (product / INFO).read_bytes()
    info = plistlib.loads(raw_info)
    if info.get("CFBundleIdentifier") != "com.jxz.cocoa-way.preview":
        raise ValueError("not a Developer Preview")
    if machines:
        hashes = {item["path"]: item["sha256"] for item in json.loads(catalog)}
        if (info.get("CWPreviewEdition") != "machines" or info.get("LSMinimumSystemVersion") != "26.0"
                or info.get("CFBundleExecutable") != "cocoa-way"
                or hashes[INFO] != hashlib.sha256(raw_info).hexdigest()
                or hashes[EMBEDDED] != hashlib.sha256(guide).hexdigest()):
            raise ValueError("wrong machines preview identity, deployment target or guide")
    elif info.get("CWPreviewEdition") == "machines":
        raise ValueError("machines preview cannot contain a paired runtime")
    (resources / "Files.json").write_bytes(catalog)
    shutil.copyfile(ROOT / "assets/AppIcon.icns", resources / "AppIcon.icns")
    info.update(CFBundleIdentifier="com.jxz.cocoa-way.preview.setup",
                CFBundleName="Install Cocoa-Way", CFBundleDisplayName="Install Cocoa-Way",
                CFBundleExecutable="Setup", CWInventory=hashlib.sha256(catalog).hexdigest())
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
    env = dict(os.environ, TMPDIR=str(work), CLANG_MODULE_CACHE_PATH=str(work / "modules"),
               SWIFT_MODULE_CACHE_PATH=str(work / "swiftmodules"))
    minimum = info["LSMinimumSystemVersion"]
    subprocess.run(["/usr/bin/xcrun", "--sdk", "macosx", "swiftc", "-O", "-parse-as-library",
                    "-target", "arm64-apple-macos" + minimum, "-module-cache-path", work / "swiftmodules",
                    ROOT / "native/preview/Install.swift", "-o", mac / "Setup"],
                   cwd=work, env=env, check=True, timeout=300)
    (mac / "Setup").chmod(0o755)
    subprocess.run(["/usr/bin/codesign", "--sign", "-", "--timestamp=none", app], check=True, env=env)
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", app], check=True, env=env)
    # Stored members are already gzip streams. Avoid double compression and
    # keep the archive readable by Archive Utility without a package manager.
    with zipfile.ZipFile(product / ZIP, "x", compression=zipfile.ZIP_STORED) as archive:
        for path in sorted(app.rglob("*")):
            if path.is_file():
                archive.write(path, path.relative_to(work))
        archive.writestr(GUIDE, guide)
    print("Offline installer:", ZIP, flush=True)
