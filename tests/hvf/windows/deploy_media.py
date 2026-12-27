"""Offline deployment overlay. Only a private clone of our stock two-part Setup image."""
from pathlib import Path
import os
import subprocess
import hashlib

import winarm_lab as w
from setup_disk import OFFSET, TOOLS


SCRIPTS = {
    "pe.xml": ("433695bf0f7c2e9ede0e1d290030d7092b9a9ef7cb2c097e819b4503a77be316",
               ("autounattend.xml", "sources/autounattend.xml")),
    "diskpart.txt": ("e5756df0fa4e994ada9a5c951c9524e8979f8aeb2caa752254061add0583b4de",
                     ("cwdisk.txt",)),
    "cwapply.cmd": ("e875ddb1002c36127b6e0efe8f4b2f914ed3418f29e708baa52e03287ef8dd9e",
                    ("cwapply.cmd",)),
}


def payload():
    for name, (expected, destinations) in SCRIPTS.items():
        data = (Path(__file__).parent / "deploy" / name).read_bytes()
        w.require(hashlib.sha256(data).hexdigest() == expected, "deploy script changed: " + name)
        for target in destinations:
            yield target, data.replace(b"\n", b"\r\n")


OVERLAY_SHA = "dd185304626a92f8294a207ea04743420620b76099f509299bacc03632e1a8fb"
DEPLOY = "windows-deploy-media"


def verified():
    w.external_volume()
    raw = w.TARGET / DEPLOY / "setup.raw"
    if os.path.lexists(raw):
        w.node(raw.parent, 0o700, directory=True)
        w.node(raw, 0o400)
        return raw, w.pinned(raw, "deployment image", w.MEDIA_BYTES, expected=OVERLAY_SHA)
    # FAT timestamps can differ between fresh overlays. Verify all inputs in
    # this process instead of accepting a checksum from an adjacent file.
    raw = prepare()
    stamp = w.stamp(w.node(raw, 0o400))
    sha = w.digest(raw)
    w.require(w.stamp(w.node(raw, 0o400)) == stamp and stamp["size"] == w.MEDIA_BYTES,
              "deployment image changed")
    return raw, dict(stamp, sha256=sha)


def prepare():
    w.external_volume()
    work = w.TARGET / DEPLOY
    work.mkdir(mode=0o700, exist_ok=True)
    w.node(work, 0o700, directory=True)
    raw = work / "setup.raw"
    if not os.path.lexists(raw):
        w.installer_identity(w.TARGET / "ms-win11-setup.raw")
        subprocess.run(["/bin/cp", "-cn", w.TARGET / "ms-win11-setup.raw", raw], check=True, timeout=900)
    w.node(raw, 0o600)
    origin = w.pinned(raw, "installer", w.MEDIA_BYTES)
    return overlay(origin)


def overlay(origin):
    work = w.TARGET / DEPLOY
    w.node(work, 0o700, directory=True)
    raw = work / "setup.raw"
    tool = TOOLS / "mtools"
    w.pinned(tool, "mtools", expected="9aa9a311833f8cb02117ca491fea1e19fcece0295f8efb4a70212b39f3d5b86d")
    w.require(dict(w.stamp(w.node(raw, 0o600)), sha256=w.PINS["installer"]) == origin
              and origin["size"] == w.MEDIA_BYTES, "stock image changed")
    print("stock image verified", flush=True)
    env = {"HOME": str(work), "TMPDIR": str(work), "LC_ALL": "en_US.UTF-8", "TZ": "UTC"}
    copy = [tool, "-c", "mcopy", "-i", f"setup.raw@@{OFFSET}"]
    for name, body in payload():
        dest = "::/" + name
        subprocess.run([*copy, "-D", "s", "-", dest], input=body, cwd=work, env=env, check=True, timeout=30)
        actual = subprocess.check_output([*copy, dest, "-"], cwd=work, env=env, timeout=30)
        w.require(actual == body, "incorrect FAT deployment file " + name)
    os.chmod(raw, 0o400)
    w.node(raw, 0o400)
    return raw


if __name__ == "__main__":
    os.umask(0o077)
    raw = prepare()
    print(raw, w.digest(raw), flush=True)
