"""Populate a fresh, unmounted Arch ARM64 ext4 seed. Never boot it here.

python3 -IBS seed.py --inputs CACHE --e2fsprogs PREFIX --output NEW_DIRECTORY

The verified package set and detached signatures are staged for the owner's
offline guest provisioning step, not installed by the host. No guest program
is executed. The disk contains no copy of the rootfs tarball or host share.
"""
import argparse
import base64
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import stat
import struct
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
M = runpy.run_path(str(HERE / "materials.py"))
require, sha = M["require"], M["sha"]
SEED = "var/lib/cw-bootstrap"
GIB = 1 << 30
DISK = 8 * GIB
FLOOR = 300 * GIB


def acl(text):
    # Linux POSIX ACL xattr ABI. libext2fs handles the on-disk encoding.
    entries = []
    for record in text.split(","):
        tag, name, perms, *ids = record.split(":")
        require(len(perms) == 3 and all(a in (b, "-") for a, b in zip(perms, "rwx")),
                "unexpected ACL permissions")
        bits = sum(bit for bit, p in zip((4, 2, 1), perms) if p != "-")
        if name:
            require(tag == "group" and len(ids) == 1, "unexpected ACL principal")
            entries.append((8, int(ids[0]), bits))
        else:
            entries.append(({"user": 1, "group": 4, "mask": 16, "other": 32}[tag], 0xffffffff, bits))
    return struct.pack("<I", 2) + b"".join(
        struct.pack("<HHI", tag, mode, ident) for tag, ident, mode in sorted(entries))


def attrs(pax):
    extra = {k: v for k, v in pax.items() if k not in ("linkpath", "mtime")}
    cap = extra.pop("SCHILY.xattr.security.capability", None)
    if cap is not None:
        raw = cap.encode("utf-8", "surrogateescape")
        encoded = base64.b64encode(raw).rstrip(b"=").decode("ascii")
        require(encoded == extra.pop("LIBARCHIVE.xattr.security.capability"), "capability mismatch")
        yield b"security.capability", raw
    for kind in ("access", "default"):
        value = extra.pop("SCHILY.acl." + kind, None)
        if value:
            yield b"system.posix_acl_" + kind.encode(), acl(value)
    require(not extra, "unsupported archive metadata")


def lock_logins(data):
    rows = data.splitlines(keepends=True)
    locked = set()
    for i, row in enumerate(rows):
        fields = row.split(b":")
        if fields[0] in (b"root", b"alarm"):
            locked.add(fields[0])
            fields[1] = b"!"
            rows[i] = b":".join(fields)
    require(len(locked) == 2, "unexpected base account layout")
    return b"".join(rows)


class Writer:
    def __init__(self, path, lib):
        self.lib = c.CDLL(str(lib))
        u, s = c.c_uint, c.c_char_p
        for op, args in {
            "cw_open": [s], "cw_close": [], "cw_attr": [u, s, s, u],
            "cw_add": [u, s, u, u, u, u, s, u, u, c.POINTER(u)]
        }.items():
            fn = getattr(self.lib, op)
            fn.argtypes, fn.restype = args, c.c_long
        self.nodes = {"": (stat.S_IFDIR, 2)}
        self.call("cw_open", "seed", os.fsencode(path))

    def call(self, op, name, *args):
        rc = getattr(self.lib, op)(*args)
        require(not rc, f"{op}: {name}, libext2fs error {rc}")

    def add(self, name, mode, data=b"", uid=0, gid=0, stamp=0, link=0):
        parent, _, leaf = name.rpartition("/")
        require(name not in self.nodes and name != "lost+found" and "\0" not in name
                and not {"", ".", ".."}.intersection(name.split("/")), "unsafe or duplicate member")
        kind, directory = self.nodes[parent]
        require(kind == stat.S_IFDIR and 0 <= uid <= 65535 and 0 <= gid <= 65535
                and 0 <= stamp < 1 << 32 and len(data) <= 128 << 20, f"invalid member: {name}")
        ino = c.c_uint()
        self.call("cw_add", name, directory, os.fsencode(leaf), mode, uid, gid, int(stamp),
                  data, len(data), link, c.byref(ino))
        self.nodes[name] = stat.S_IFMT(mode), ino.value
        return ino.value

    def rootfs(self, src):
        count = total = 0
        with tarfile.open(fileobj=src, mode="r:gz", stream=True) as archive:
            for entry in archive:
                name = entry.name.removeprefix("./")
                count += 1
                total += entry.size
                require(count <= 49104 and total <= 2112939831 and not entry.sparse
                        and 0 <= entry.size <= 64 << 20, "unexpected rootfs size")
                data, link = b"", 0
                if entry.isdir():
                    kind = stat.S_IFDIR
                elif entry.issym():
                    kind, data = stat.S_IFLNK, os.fsencode(entry.linkname)
                    require(data and b"\0" not in data and len(data) < 4096, "invalid symlink")
                elif entry.islnk():
                    kind, link = self.nodes[entry.linkname.removeprefix("./")]
                    require(kind == stat.S_IFREG, "non-regular hardlink")
                elif entry.type in (tarfile.REGTYPE, tarfile.AREGTYPE):
                    kind = stat.S_IFREG
                    data = archive.extractfile(entry).read()
                    require(len(data) == entry.size, "short member")
                    if name == "etc/shadow":
                        data = lock_logins(data)
                else:
                    raise ValueError(f"special member: {name}")
                ino = self.add(name, kind | (entry.mode & 0o7777), data,
                               entry.uid, entry.gid, entry.mtime, link)
                for key, value in attrs(entry.pax_headers):
                    self.call("cw_attr", name, ino, key, value, len(value))
        require((count, total) == (49104, 2112939831), "incomplete Arch rootfs")
        for unit in ("sshd.service", "sshd.socket"):
            self.add("etc/systemd/system/" + unit, stat.S_IFLNK | 0o777, b"/dev/null")

    def stage(self, root, index):
        self.add(SEED, stat.S_IFDIR | 0o700)
        self.add(SEED + "/packages", stat.S_IFDIR | 0o700)
        sums = []

        def put(name, data):
            self.add(SEED + "/" + name, stat.S_IFREG | 0o400, data)
            sums.append(f"{sha(data)}  {name}\n")

        lock = M["small"](HERE / "packages.lock.json", M["LOCK"])
        put("packages.lock.json", lock)
        rows = ["|".join(str(r[k]) for k in ("name", "version", "size", "sha256", "url"))
                for r in json.loads(lock)]
        put("package-plan.rows", ("\n".join(rows) + "\n").encode("ascii"))
        for name, pin in sorted(index["inputs"].items()):
            if name == "build-system.asc" or name.startswith("packages/"):
                put(name, M["small"](root / name, pin))
        require(len(sums) == 199, "incomplete package set")
        self.add(SEED + "/SHA256SUMS", stat.S_IFREG | 0o400, "".join(sums).encode("ascii"))
        return sha("".join(sums).encode("ascii"))


def prepare(root, work, tools, gpgv, cc):
    env = dict(PATH=os.defpath, HOME=str(work), TMPDIR=str(work), LC_ALL="C",
               CLANG_MODULE_CACHE_PATH=str(work / "cache"), XCRUN_NO_CACHE="1")

    def run(*args, timeout=90):
        result = subprocess.run(args, cwd=work, env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=timeout)
        if result.returncode:
            raise ValueError((result.stdout + result.stderr)[-1600:].decode(errors="replace"))
        return result.stdout

    helper = work / "ext4.dylib"
    run(cc, "-std=c17", "-O2", "-Wall", "-Wextra", "-Werror", "-dynamiclib",
        "-I", tools / "include", HERE / "ext4.c", "-L", tools / "lib", "-lext2fs", "-lcom_err",
        "-o", helper)
    print("Verifying the signed rootfs and package set...", flush=True)
    index = M["collect"](root, work, gpgv)
    require(shutil.disk_usage(work).free > FLOOR + DISK + GIB, "300 GiB reserve")
    disk = work / "root.ext4"
    # Never format a supplied path or existing image.
    with disk.open("xb") as f:
        f.truncate(DISK)
    run(tools / "sbin/mke2fs", "-q", "-t", "ext4", "-b", "4096", "-I", "256",
        "-L", "G0_ARCH", "-m", "0", "-O", "extent", "-E",
        "nodiscard,lazy_itable_init=1,lazy_journal_init=1,root_owner=0:0", disk, str(DISK // 4096))
    print("Populating the new ext4 seed...", flush=True)
    writer = Writer(disk, helper)
    try:
        with M["checked"](root / "rootfs.tar.gz", *M["ROOTFS"]) as src:
            writer.rootfs(src)
        sums = writer.stage(root, index)
    finally:
        writer.call("cw_close", "seed")
    require(disk.stat().st_size == DISK and shutil.disk_usage(work).free > FLOOR, "disk bounds")
    print("Checking filesystem and package inventory...", flush=True)
    run(tools / "sbin/e2fsck", "-fn", disk, timeout=180)
    debugfs = tools / "sbin/debugfs"
    require(sha(run(debugfs, "-R", "cat /" + SEED + "/SHA256SUMS", disk)) == sums,
            "package inventory readback")
    with disk.open("rb", buffering=0) as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    return dict(schema=1, phase="before-upgrade", kernel=index["kernel"], disk_bytes=DISK,
                disk_sha256=digest, rootfs_sha256=M["ROOTFS"][1], package_count=index["package_count"],
                packages_lock_sha256=index["packages_lock_sha256"], package_sums_sha256=sums,
                guest_inputs="/" + SEED, guest_started=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--inputs", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--e2fsprogs", type=Path, required=True)
    args = parser.parse_args()
    root, out = args.inputs.absolute(), args.output.absolute()
    require(root.is_dir() and root.resolve(strict=True) == root, "expected canonical input cache")
    require(out.parent.resolve(strict=True) == out.parent and not out.is_relative_to(root)
            and out.parent.stat().st_dev != os.stat("/").st_dev, "expected separate external output")
    require(shutil.disk_usage(out.parent).free > FLOOR + DISK + GIB, "300 GiB reserve")
    gpgv, cc = shutil.which("gpgv"), shutil.which("clang")
    require(gpgv and cc, "missing gpgv or clang")
    os.umask(0o077)
    out.mkdir(mode=0o700)
    try:
        with tempfile.TemporaryDirectory(prefix=".seed-", dir=out) as tmp:
            work = Path(tmp)
            receipt = prepare(root, work, args.e2fsprogs.resolve(strict=True),
                              os.path.abspath(gpgv), os.path.abspath(cc))
            (work / "seed.json").write_text(json.dumps(receipt, sort_keys=True, indent=2) + "\n",
                                            encoding="ascii")
            for name in ("root.ext4", "seed.json"):
                (work / name).chmod(0o400)
                os.link(work / name, out / name)
    except BaseException:
        if not any(out.iterdir()):
            out.rmdir()
        raise
    print(json.dumps(receipt, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, EOFError, tarfile.TarError, subprocess.SubprocessError) as error:
        raise SystemExit(f"Arch seed: {error}") from None
