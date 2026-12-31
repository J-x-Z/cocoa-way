"""Package only the new, private output of prepare.py, never a used runtime."""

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
RUNTIME = "Cocoa-Way Runtime"
GUIDE = "Developer Preview.html"
BASE = "/assets/runtime/base.ext4"


def store(source, blobs):
    # Name by expanded bytes. No original host paths, timestamps, xattrs or ACLs.
    tmp = blobs / "writing"
    digest = hashlib.sha256()
    with source.open("rb") as src, tmp.open("xb") as output:
        with gzip.GzipFile(filename="", fileobj=output, mode="wb", mtime=0, compresslevel=1) as sink:
            while data := src.read(2 << 20):
                digest.update(data)
                sink.write(data)
    label = digest.hexdigest()
    final = blobs / (label + ".gz")
    if final.exists():
        tmp.unlink()
    else:
        tmp.rename(final)
    return label


def payload(product, blobs, base):
    if {p.name for p in product.iterdir()} - {
            "Cocoa-Way.app", RUNTIME, "Cocoa-Way Windows ARM64 Tools.iso"}:
        raise ValueError("unexpected preview contents")
    files = []
    base_seen = False
    for source in sorted(product.rglob("*")):
        path = source.relative_to(product).as_posix()
        meta = source.lstat()
        if any(p in ("state", ".git", ".DS_Store", "runs") for p in Path(path).parts):
            raise ValueError("not a fresh product: " + path)
        if stat.S_ISDIR(meta.st_mode):
            continue
        mode = stat.S_IMODE(meta.st_mode)
        if not stat.S_ISREG(meta.st_mode) or meta.st_nlink != 1 or mode & 0o7022:
            raise ValueError("unpackable file: " + path)
        disk = path.startswith(RUNTIME + "/") and path.endswith(BASE)
        # All variants were just cloned from the same verified immutable source.
        # At installation the other generations get separate APFS clone identities.
        digest = base[1] if disk and base_seen else store(source, blobs)
        if disk:
            if (meta.st_size, digest) != tuple(base):
                raise ValueError("unexpected base disk")
            base_seen = True
        files.append(dict(path=path, mode=mode, bytes=meta.st_size, sha256=digest))
    if not base_seen:
        raise ValueError("missing base disk")
    return json.dumps(files, sort_keys=True, separators=(",", ":")).encode()


def package(product, work, base):
    if shutil.disk_usage(work).free < 320 << 30:
        raise ValueError("reserve 300 GiB plus 20 GiB for setup packaging")
    print("Building local Developer Preview installer (one compressed base image)", flush=True)
    app = work / "Install Cocoa-Way.app"
    mac = app / "Contents/MacOS"
    resources = app / "Contents/Resources"
    blobs = resources / "Payload"
    blobs.mkdir(parents=True)
    mac.mkdir()
    catalog = payload(product, blobs, base)
    (resources / "Files.json").write_bytes(catalog)
    shutil.copyfile(ROOT / "assets/AppIcon.icns", resources / "AppIcon.icns")
    with (product / "Cocoa-Way.app/Contents/Info.plist").open("rb") as f:
        info = plistlib.load(f)
    if info["CFBundleIdentifier"] != "com.jxz.cocoa-way.preview":
        raise ValueError("not a Developer Preview")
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
        archive.write(ROOT / "native/preview/DeveloperPreview.html", GUIDE)
    print("Private offline installer:", ZIP, flush=True)
