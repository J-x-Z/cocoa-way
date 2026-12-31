"""Verify original Arch Linux ARM inputs offline and export only Image + index.json.

python3 -IBS materials.py --inputs CACHE --output NEW_DIRECTORY

CACHE: build-system.asc, rootfs.tar.gz and its .sig, packages/ containing the
archives listed in packages.lock.json and their .sig files. An original
package-plan.json, if present, must be byte-identical to the reviewed lock.
The index contains no absolute paths. It is not a new signing authority:
bootstrap must recheck the named bytes and preserve pacman's signature policy.
"""
import argparse
import base64
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tarfile
import tempfile


LOCK = (32718, "e41b7fb26fe1ea0d2a16d5e60b84e9ea1f65f5e3e2566004110035d7c290fe5c")
ROOTFS = (829367415, "42a4eeaa038994ffd31fa173256ef2f0ef511358eeb41b9ea1f8626391b9b319")
ROOT_SIG = (566, "0157d8cd6261c85205931c766b754d6d56112b28800666fb64add1de192ebe11")
KEY = (7139, "4b99fbd60aae9f7f6d4392e3095f295ca27bcf060755483d6157ecb6e9b4cd21")
RING = "7d16118c2baf65e53a4ac5caff23953756b2815c7028b710b23ca3d297a29698"
SIGNER = "68B3537F39A313B3E574D06777193F152BDBE6A6"
PACKAGE_SIGS = "753b577156d8f240a96f04a366da1787c2c0ec499566fd5862402b0fa0074f6c"
IMAGE = (50485760, "c0913c0aecc547cbb8040cc73b8ee0ad92a377b8d8f70a5f3d3f4f7747e552a1")
KERNEL = "linux-aarch64-7.2.11-1-aarch64.pkg.tar.xz"


def require(ok, error):
    if not ok:
        raise ValueError(error)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def stamp(st):
    return st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns


@contextmanager
def checked(path, size, digest=None):
    require(path.resolve(strict=True) == path, f"non-canonical input: {path.name}")
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb", buffering=0) as f:
        st = os.fstat(f.fileno())
        require(stat.S_ISREG(st.st_mode) and st.st_size == size, f"wrong input type/size: {path.name}")
        if digest is not None:
            require(hashlib.file_digest(f, "sha256").hexdigest() == digest, f"wrong SHA-256: {path.name}")
            f.seek(0)
        yield f
        require(stamp(st) == stamp(os.fstat(f.fileno())) == stamp(path.lstat()),
                f"input changed: {path.name}")


def small(path, pin):
    with checked(path, *pin) as f:
        data = f.read(pin[0] + 1)
    require(len(data) == pin[0], f"short read: {path.name}")
    return data


def plan(root):
    rows = json.loads(small(Path(__file__).resolve().with_name("packages.lock.json"), LOCK))
    if os.path.lexists(root / "package-plan.json"):
        small(root / "package-plan.json", LOCK)
    packages = {r["filename"]: (r["size"], r["sha256"]) for r in rows}
    require(len(rows) == len(packages) == 98 and KERNEL in packages
            and sum(size for size, _ in packages.values()) == 293509860
            and all(re.fullmatch(r"[\w+.@~:-]+\.pkg\.tar\.xz", name) for name in packages),
            "invalid package inventory")
    return packages


def keyring(root, work):
    armor = small(root / "build-system.asc", KEY)
    body = armor.partition(b"\n\n")[2].partition(b"\n=")[0].replace(b"\n", b"")
    key = base64.b64decode(body, validate=True)
    require(sha(key) == RING, "unexpected Arch Linux ARM public key")
    (work / "arch.gpg").write_bytes(key)


def verify(gpgv, work, f, signature, name):
    # The signed data comes from the same descriptor as the SHA-256 check.
    sig = work / "input.sig"
    sig.write_bytes(signature)
    result = subprocess.run([gpgv, "--homedir", work, "--keyring", work / "arch.gpg",
                             "--status-fd", "1", sig, "-"], cwd=work, stdin=f, capture_output=True,
                            env=dict(HOME=str(work), TMPDIR=str(work), LC_ALL="C", PATH=os.defpath),
                            timeout=90)
    rows = [line.split() for line in result.stdout.decode("ascii").splitlines()]
    good = [row for row in rows if row[:2] == ["[GNUPG:]", "VALIDSIG"]]
    require(result.returncode == 0 and len(good) == 1 and len(good[0]) == 12
            and good[0][2] == good[0][11] == SIGNER and good[0][9] in ("8", "10")
            and good[0][10] == "00"
            and sum(row[:2] == ["[GNUPG:]", "GOODSIG"] for row in rows) == 1,
            f"Arch Linux ARM signature not verified: {name}")


def kernel(f, destination):
    f.seek(0)
    releases = set()
    found = False
    with tarfile.open(fileobj=f, mode="r|xz", bufsize=256 << 10) as archive:
        for entry in archive:
            name = entry.name.removeprefix("./")
            match = re.fullmatch(r"usr/lib/modules/([^/]+)/modules\.builtin", name)
            if match and entry.isreg():
                releases.add(match[1])
            if name != "boot/Image":
                continue
            require(not found and entry.type in (tarfile.REGTYPE, tarfile.AREGTYPE)
                    and not entry.sparse and entry.size == IMAGE[0], "invalid or duplicate boot/Image")
            with archive.extractfile(entry) as src, destination.open("xb") as dst:
                shutil.copyfileobj(src, dst, length=1 << 20)
            found = True
    require(found and len(releases) == 1, "missing kernel or ambiguous module release")
    with checked(destination, *IMAGE) as image:
        require(image.read(64)[56:60] == b"ARM\x64", "not an arm64 Linux Image")
    return releases.pop()


def collect(root, work, gpgv):
    packages = plan(root)
    keyring(root, work)
    inputs = {"build-system.asc": KEY, "rootfs.tar.gz": ROOTFS, "rootfs.tar.gz.sig": ROOT_SIG}
    signatures = {}
    for name in sorted(packages):
        sig = name + ".sig"
        signatures[sig] = small(root / "packages" / sig, (566,))
        inputs["packages/" + sig] = (len(signatures[sig]), sha(signatures[sig]))
    listing = "".join(f"{sha(data)}  {name}\n" for name, data in signatures.items())
    require(sha(listing.encode("ascii")) == PACKAGE_SIGS, "package signature set differs from lock")
    with checked(root / "rootfs.tar.gz", *ROOTFS) as f:
        verify(gpgv, work, f, small(root / "rootfs.tar.gz.sig", ROOT_SIG), "rootfs.tar.gz")
    for name, pin in packages.items():
        path = "packages/" + name
        with checked(root / path, *pin) as f:
            verify(gpgv, work, f, signatures[name + ".sig"], name)
            if name == KERNEL:
                release = kernel(f, work / "Image")
        inputs[path] = pin
    return dict(schema=1, arch="aarch64", signer=SIGNER, inputs=inputs,
                packages_lock_sha256=LOCK[1], package_count=len(packages),
                kernel=dict(package="packages/" + KERNEL, member="boot/Image",
                            release=release, Image=IMAGE))


def main():
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--inputs", type=Path, required=True)
    cli.add_argument("--output", type=Path, required=True)
    args = cli.parse_args()
    root, out = args.inputs.absolute(), args.output.absolute()
    require(root.resolve(strict=True) == root and root.is_dir(), "expected canonical cache directory")
    require(out.parent.resolve(strict=True) == out.parent and not out.is_relative_to(root),
            "output must be outside the input cache")
    gpgv = shutil.which("gpgv")
    require(gpgv, "gpgv is required for offline verification")
    out.mkdir(mode=0o700)
    try:
        with tempfile.TemporaryDirectory(dir=out, prefix=".verify-") as tmp:
            work = Path(tmp)
            index = collect(root, work, os.path.abspath(gpgv))
            data = (json.dumps(index, sort_keys=True, indent=2) + "\n").encode("ascii")
            (work / "index.json").write_bytes(data)
            for name in ("Image", "index.json"):
                (work / name).chmod(0o400)
                os.link(work / name, out / name)
    except BaseException:
        if not any(out.iterdir()):
            out.rmdir()
        raise
    print(json.dumps(dict(package_count=index["package_count"], kernel=index["kernel"],
                          index_sha256=sha(data)), sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, EOFError, tarfile.TarError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Arch materials: {error}") from None
