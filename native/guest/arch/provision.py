"""Turn a verified seed into a first-boot game base on a private APFS clone.

No network, VirtioFS, clipboard, host credentials or prebooted VM are involved.
Only use the receipt digest from your own seed.py build. This is a developer
build input, not a trust-on-first-use importer for arbitrary guest images.
"""
import argparse
import ctypes
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import selectors
import shutil
import stat
import subprocess
import sys
import tempfile
import time


HERE = Path(__file__).resolve().parent
M = runpy.run_path(str(HERE / "materials.py"))
require, sha = M["require"], M["sha"]
GIB = 1 << 30
DISK = 8 * GIB
FLOOR = 300 * GIB
PHASE = "/var/lib/cw-bootstrap/"
SCRIPTS = {
    "cw-bootstrap.service": "/etc/systemd/system/cw-bootstrap.service",
    **{name: PHASE + name for name in ("mkinitcpio.conf", "g0-run.service", "provision.sh")},
}


def clone(seed, expected, disk):
    receipt = seed / "seed.json"
    size = receipt.lstat().st_size
    require(0 < size < 4096 and re.fullmatch("[0-9a-f]{64}", expected), "invalid seed receipt")
    index = json.loads(M["small"](receipt, (size, expected)))
    require(index["schema"] == 1 and index["phase"] == "before-upgrade"
            and index["guest_started"] is False and index["disk_bytes"] == DISK
            and tuple(index["kernel"]["Image"]) == M["IMAGE"]
            and index["packages_lock_sha256"] == M["LOCK"][1]
            and index["rootfs_sha256"] == M["ROOTFS"][1]
            and index["package_count"] == 98 and index["guest_inputs"] == PHASE[:-1],
            "different guest seed")
    # Never give the hypervisor the caller's path, even when the disk is read-only.
    libc = ctypes.CDLL(None, use_errno=True)
    libc.fclonefileat.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_int]
    with M["checked"](seed / "root.ext4", DISK, index["disk_sha256"]) as src:
        fcntl.flock(src, fcntl.LOCK_SH | fcntl.LOCK_NB)
        require(os.fstat(src.fileno()).st_uid == os.getuid(), "not an owner-built seed")
        if libc.fclonefileat(src.fileno(), -2, bytes(disk), 0):
            raise OSError(ctypes.get_errno(), "APFS clone required")
        st = disk.lstat()
        require(stat.S_ISREG(st.st_mode) and st.st_nlink == 1
                and not os.path.samestat(st, os.fstat(src.fileno())), "invalid scratch disk")
    disk.chmod(0o600)
    return index


def boot(work, qemu):
    cmd = [qemu, "-no-user-config", "-nodefaults", "-machine", "virt,gic-version=3",
           "-accel", "hvf", "-cpu", "host", "-smp", "2", "-m", "2048",
           "-no-reboot", "-display", "none", "-nic", "none", "-monitor", "none",
           "-serial", "stdio", "-drive", "if=none,id=root,file=base.ext4,format=raw",
           "-device", "virtio-blk-pci,drive=root", "-device", "virtio-rng-pci",
           "-kernel", "Image", "-append",
           "console=ttyAMA0 root=/dev/vda rw rootwait=20 panic=3 arm64.nosme "
           "cw.provision=1 systemd.unit=cw-bootstrap.service systemd.log_target=console "
           "systemd.mask=serial-getty@ttyAMA0.service systemd.show_status=no"]
    data = bytearray()
    end = time.monotonic() + 530
    with subprocess.Popen(cmd, env=dict(PATH="/usr/bin:/bin", TMPDIR=str(work), HOME=str(work)),
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          cwd=work) as proc, selectors.DefaultSelector() as poll:
        try:
            poll.register(proc.stdout, selectors.EVENT_READ)
            while True:
                left = end - time.monotonic()
                require(left > 0 and poll.select(left), "offline guest timeout")
                block = os.read(proc.stdout.fileno(), 65536)
                if not block:
                    break
                data.extend(block)
                require(len(data) <= 4 << 20, "offline guest log limit")
                sys.stdout.buffer.write(block)
                sys.stdout.buffer.flush()
            require(proc.wait(timeout=15) == 0, "offline guest exit")
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
    lines = data.decode("utf-8", "replace").splitlines()
    require(all(lines.count(marker) == 1 for marker in
                ("CW_ARCH_INSTALL", "CW_ARCH_PACKAGES=98", "CW_ARCH_READY"))
            and b"CW_ARCH_FAILED" not in data, "incomplete guest installation")
    return lines


def build(work, seed, receipt, kernel, tools, qemu):
    def run(*args, timeout=20):
        return subprocess.run(args, check=True, cwd=work, timeout=timeout, stdin=subprocess.DEVNULL,
                              capture_output=True).stdout

    def debug(command, *, write=False):
        flags = ["-w"] if write else []
        return run(tools / "sbin/debugfs", *flags, "-R", command, "base.ext4")

    disk = work / "base.ext4"
    (work / "Image").write_bytes(M["small"](kernel, M["IMAGE"]))
    index = clone(seed, receipt, disk)
    require(sha(debug("cat " + PHASE + "SHA256SUMS")) == index["package_sums_sha256"],
            "package inventory mismatch")
    # All writes and reads are relative to the private clone; no host mount.
    for name, destination in SCRIPTS.items():
        body = (HERE / name).read_bytes()
        (work / name).write_bytes(body)
        debug(f"write {name} {destination}", write=True)
        for field in ("uid", "gid"):
            debug(f"set_inode_field {destination} {field} 0", write=True)
        require(debug("cat " + destination) == body, "could not stage " + name)
    lines = boot(work, qemu)
    # Never clone the provisioner's machine identity or persistent entropy.
    # Only unlink paths on our powered-off, unpublished working image.
    for path in ("/etc/machine-id", "/var/lib/systemd/random-seed"):
        if b"Inode:" in debug("stat " + path):
            debug("rm " + path, write=True)
            require(b"Inode:" not in debug("stat " + path), "stale guest identity")
    run(tools / "sbin/e2fsck", "-fn", disk, timeout=180)
    require(debug("cat /etc/systemd/system/g0-run.service") == (HERE / "g0-run.service").read_bytes()
            and not debug("cat " + PHASE + "SHA256SUMS"), "incomplete cleanup")
    pins = {"Image": list(M["IMAGE"])}
    name = "g0-initramfs.img"
    debug(f"dump /boot/{name} {name}")
    initrd = work / name
    require(0 < initrd.stat().st_size <= 128 << 20, "unexpected boot archive")
    pins[name] = [initrd.stat().st_size, sha(initrd.read_bytes())]
    for key, (_, digest) in pins.items():
        require(lines.count(f"{digest}  /boot/{key}") == 1, "kernel export mismatch: " + key)
    with M["checked"](disk, DISK) as f:
        pins[disk.name] = [DISK, hashlib.file_digest(f, "sha256").hexdigest()]
    require(shutil.disk_usage(work).free > FLOOR, "300 GiB floor")
    return dict(schema=1, seed=receipt, packages=index["packages_lock_sha256"], files=pins)


def main():
    cmd = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cmd.add_argument("--seed", type=Path, required=True)
    cmd.add_argument("--seed-sha256", required=True, help="pinned SHA-256 of seed.json")
    cmd.add_argument("--kernel", type=Path, required=True, help="Image produced by materials.py")
    cmd.add_argument("--e2fsprogs", type=Path, required=True)
    cmd.add_argument("--qemu", type=Path, required=True)
    cmd.add_argument("--output", type=Path, required=True)
    a = cmd.parse_args()
    os.umask(0o077)
    src, dst = a.seed.absolute(), a.output.absolute()
    require(sys.platform == "darwin" and os.uname().machine == "arm64"
            and os.getuid() == os.geteuid() != 0, "unprivileged Apple silicon host required")
    dev = dst.parent.stat().st_dev
    require(dst.parent.resolve(strict=True) == dst.parent and src.resolve(strict=True) == src
            and src.stat().st_dev == dev != os.stat("/").st_dev
            and not dst.is_relative_to(src) and not os.path.lexists(dst)
            and shutil.disk_usage(dst.parent).free > FLOOR + DISK + GIB,
            "new external directory on the seed volume with 300 GiB reserve required")
    with tempfile.TemporaryDirectory(prefix=".cw-provision-", dir=dst.parent) as tmp:
        work = Path(tmp)
        ready = work / "ready"
        result = build(work, src, a.seed_sha256, a.kernel.absolute(),
                       a.e2fsprogs.resolve(strict=True), a.qemu.resolve(strict=True))
        ready.mkdir(mode=0o700)
        data = (json.dumps(result, sort_keys=True, indent=2) + "\n").encode("ascii")
        (work / "arch.json").write_bytes(data)
        for name in (*result["files"], "arch.json"):
            (work / name).chmod(0o400)
            (work / name).rename(ready / name)
        libc = ctypes.CDLL(None, use_errno=True)
        if libc.renamex_np(bytes(ready), bytes(dst), 4):  # RENAME_EXCL
            raise OSError(ctypes.get_errno(), "cannot publish boot kit")
        print(json.dumps({"arch_sha256": sha(data), "output": str(dst)}))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        raise SystemExit(f"Offline provision: {exc}") from None
