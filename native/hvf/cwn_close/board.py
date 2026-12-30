"""Original lab03 identity, read-only lock and one private, clonefile-only fork."""
from contextlib import contextmanager
import ctypes
import fcntl
import json
import os
from pathlib import Path
import re
import stat
import subprocess

from diagnostics import inspect_boot_files
import lab_paths
import winarm_lab as w
from winarm_lab import require as need
from payload import SIZE, encode, pin, raw, sha

# Pins the owner result, which in turn pins the original board's run 98 receipt.
REFERENCE = "1b209d4162d603fa247e60d284dba4232e631323377ea2db34a8a9b6e11f9e10"
TPM = {"tpm2-00.permall", "tpm2-00.volatilestate", "tpm2-00.savestate"}


def node(path, mode=0o600, *, directory=False):
    # An original lab may belong to another checkout on this same external
    # volume. Do not retarget winarm_lab.TARGET, import code or write there.
    info = lab_paths.owned(path, w.TARGET.stat().st_dev, directory=directory)
    need(stat.S_IMODE(info.st_mode) == mode, "private original required: " + path.name)
    return info


@contextmanager
def locked(base):
    need(base.name == "winarm-lab03" and base.parent.name == "target"
         and base.parent.parent.parent == lab_paths.ROOT.parent, "expected an original lab03 board")
    for path in (base.parent.parent, base.parent):
        lab_paths.owned(path, w.TARGET.stat().st_dev)
    node(base, 0o700, directory=True)
    path = base / ".lock"
    before = node(path)
    fd = os.open(path, os.O_RDONLY | w.NOFOLLOW | os.O_NONBLOCK)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        need(os.path.samestat(before, os.fstat(fd)) and os.path.samestat(before, node(path)), "lock changed")
        yield fd
    finally:
        os.close(fd)


def verify_origin(base, manifest, current, fd):
    initial, origin = manifest["initial"], manifest["origin"]
    need(manifest["kind"] == "cw-winarm-disposable-v1" and manifest["path"] == str(base)
         and manifest["root"] == node(base, 0o700, directory=True).st_ino
         and manifest["lock"] == os.fstat(fd).st_ino and manifest["revision"] == w.REV
         and manifest["pins"] == {**w.PINS, w.HELPER: w.OPTIMIZED_HELPER}
         and current["disk"]["inode"] == initial["disk"]["inode"] and current["tpm_dir"] == initial["tpm_dir"],
         "not the original optimized lab03")
    source = origin["after"]
    need(origin["lab"] == str(base.parent / "winarm-lab02") and origin["stop"] == "guest-off"
         and origin["deploy"] is True and type(origin["run"]) is int and origin["run"] >= 2
         and re.fullmatch("[a-f0-9]{64}", origin["receipt_sha256"])
         and source["disk"]["inode"] not in (None, initial["disk"]["inode"])
         and source["disk"]["size"] == initial["disk"]["size"] == w.DISK_BYTES
         and source["tpm_dir"] not in (None, initial["tpm_dir"])
         and "tpm2-00.permall" in initial["tpm"] == source["tpm"]
         and initial["vars_sha256"] == source["vars_sha256"], "unrecognized lab03 origin")


def snapshot(base):
    disk = node(base / "system.raw")
    need(disk.st_size == w.DISK_BYTES and node(base / "vars.fd").st_size == w.VARS_BYTES, "disk size")
    tpm_dir = node(base / "tpm", 0o700, directory=True)
    tpm = {}
    for path in (base / "tpm").iterdir():
        need(path.name in TPM | {".lock"} and node(path).st_size <= 16 << 20, "unexpected TPM state")
        if path.name != ".lock":
            tpm[path.name] = sha(raw(path, limit=16 << 20, private=True))
    need("tpm2-00.permall" in tpm, "missing TPM state")
    return dict(disk=w.stamp(disk), allocated=disk.st_blocks * 512, vars_sha256=w.digest(base / "vars.fd"),
                tpm_dir=tpm_dir.st_ino, tpm=tpm)


def base98(base, fd, qa):
    need(os.path.samestat(os.fstat(fd), node(base / ".lock"))
         and not any(base.glob(".bridgevm-pair-*")), "source lock or redirected media")
    manifest = raw(base / "manifest.json", limit=65536, private=True)
    current = snapshot(base)
    verify_origin(base, json.loads(manifest), current, fd)
    runs = base / "runs"
    node(runs, 0o700, directory=True)
    history = sorted(runs.iterdir())
    need(len(history) == 98 and all(p.name == f"{i:06d}" and node(p, 0o700, directory=True)
                                    for i, p in enumerate(history, 1)), "expected sealed history through #98")
    receipt = raw(history[-1] / "receipt.json", limit=65536, private=True)
    ref = json.loads(raw(qa / "base98.json", REFERENCE))
    closed = json.loads(receipt)
    need(ref["run"] == 98 and ref["receipt_sha256"] == sha(receipt)
         and ref["files"]["receipt.json"] == pin(receipt) and ref["recording"] == closed["recording"]
         and closed["run"] == 98 and closed["phase"] == "system" and closed["stop"] == "guest-off"
         and closed["exit"] == 0 and closed["guest_fault"] is None and not closed.get("deploy")
         and not closed.get("install_gpu_candidate") and current == closed["after"]
         and all(closed[k] is True for k in ("persisted", "disks_match", "host_writeback", "tpm_commands",
                                             "coast_unchanged", "qa")), "unverified #98 shutdown")
    raw(base / "code.fd", w.PINS["code.fd"], limit=32 << 20, private=True)
    path = base / "system.raw"
    with os.fdopen(os.open(path, os.O_RDONLY | w.NOFOLLOW | os.O_NONBLOCK), "rb") as src:
        need(w.stamp(os.fstat(src.fileno())) == current["disk"], "replaced NVMe source")
        boot = inspect_boot_files(src, include_path=True)
        need(boot["files"] and all(e["exists"] and e["size"] for e in boot["files"].values()),
             "incomplete boot files")
    tools = base.parent / "winarm-coast-tools-qa/coast.raw"
    lab_paths.owned(tools.parent, w.TARGET.stat().st_dev)
    info = node(tools, 0o400)
    need(info.st_size in (16 << 20, 32 << 20), "original Coast size")
    coast_pin = w.COAST_PINS[f"coast{info.st_size >> 20}"]
    raw(tools, coast_pin, size=info.st_size, limit=32 << 20)
    return current, dict(path=str(base), run=98, reference=REFERENCE, receipt=sha(receipt),
                         snapshot=sha(encode(current)), manifest=sha(manifest),
                         coast=dict(w.stamp(info), sha256=coast_pin))


def stopped(files):
    check = subprocess.run(["/usr/sbin/lsof", "-nP", "-Fp", *files],
                           capture_output=True, timeout=15)
    need(check.returncode == 1 and not check.stdout and not check.stderr,
              "source media open or holder check unavailable")


def clone_file(source, destination):
    # No byte-copy fallback, even for a small or sparse file.
    before = node(source)
    w.node(destination.parent, 0o700, directory=True)
    clone = ctypes.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True).fclonefileat
    clone.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint32]
    clone.restype = ctypes.c_int
    with os.fdopen(os.open(source, os.O_RDONLY | w.NOFOLLOW | os.O_NONBLOCK), "rb") as src:
        need(os.path.samestat(before, os.fstat(src.fileno())), "source replaced before clone")
        parent = os.open(destination.parent, os.O_RDONLY | os.O_DIRECTORY | w.NOFOLLOW)
        try:
            if clone(src.fileno(), parent, os.fsencode(destination.name), 0):
                err = ctypes.get_errno()
                raise OSError(err, os.strerror(err), destination)
        finally:
            os.close(parent)
    after = w.node(destination, 0o600)
    need(w.stamp(before) == w.stamp(node(source))
              and after.st_size == before.st_size and not os.path.samestat(before, after),
              "clone aliases source, changed or truncated")



def clean(system):
    need(system["exit"] == 0 and system["stop"] == "guest-off" and system["guest_fault"] is None
         and system["ramfb"] and all(system[k] is True for k in ("host_writeback", "disks_match",
             "tpm_commands", "uefi_banner", "uefi_nvme_start")), "not a clean system shutdown")


class Clone:
    """Only a fresh plan's child is reclaimable. A partial or uncertain boot is retained."""
    def __init__(self, run, path):
        self.run, self.path = run, path
        self.root = self.location()
        self.members = {}
        self.tpm = None

    def location(self):
        run, path = self.run, self.path
        need(run.parents[2] == w.TARGET and re.fullmatch("winarm-cwnc-plan-[0-9a-f]{16}", run.parents[1].name)
             and run.parent.name == "runs" and run.name == "000001" and path.parent == run
             and re.fullmatch("clone-[a-z0-9_]{8}", path.name), "not this one-shot clone")
        for parent in (run.parents[1], run.parent, run):
            w.node(parent, 0o700, directory=True)
        return w.node(path, 0o700, directory=True)

    def create(self, base, meta):
        path = self.path
        names = [Path("system.raw"), Path("vars.fd"), *(Path("tpm") / n for n in meta["tpm"])]
        stopped([base / name for name in names])
        (path / "tpm").mkdir(mode=0o700)
        self.tpm = w.node(path / "tpm", 0o700, directory=True)
        for name in names:
            clone_file(base / name, path / name)
            self.members[path / name] = w.node(path / name, 0o600)
        self.members[path / "code.fd"] = w.copy_new(base / "code.fd", path / "code.fd")
        w.pinned(path / "code.fd", "code.fd")
        fresh = w.snapshot(path)
        need(fresh["disk"]["inode"] != meta["disk"]["inode"] and fresh["tpm_dir"] != meta["tpm_dir"]
             and fresh["vars_sha256"] == meta["vars_sha256"] and fresh["tpm"] == meta["tpm"]
             and w.boot_files(path)["complete"], "clone does not match sealed state")
        return fresh

    def collect(self, fresh, out):
        disk = self.run / "coast.raw"
        stopped([disk, self.path / "system.raw", self.path / "vars.fd"])
        out["system"] = w.evidence(self.path, self.run, "system", out["exit"], disk, record={"bytes": SIZE})
        clean(out["system"])
        now = w.snapshot(self.path)
        need(now["disk"]["inode"] == fresh["disk"]["inode"] and now["tpm_dir"] == fresh["tpm_dir"]
             and {"tpm2-00.permall"} <= now["tpm"].keys() <= TPM, "private board identity changed")
        out["final"] = sha(encode(now))

    def reclaim(self, out):
        started = "vm_pid" in out
        if started:
            need(out.get("exit") == 0 and out.get("renderer_stopped") and out.get("pipes_closed")
                 and "final" in out, "shutdown not proven; retain private clone")
            clean(out["system"])
        need(os.path.samestat(self.location(), self.root), "replaced clone")
        tpm = self.path / "tpm"
        files = set(self.path.iterdir())
        if self.tpm:
            need(os.path.samestat(self.tpm, w.node(tpm, 0o700, directory=True)), "replaced TPM")
            files.remove(tpm)
            for f in tpm.iterdir():
                need(f.name in TPM | {".lock"} and (started or f in self.members), "unexpected TPM member")
                files.add(f)
        need(all(f in self.members or f.parent == tpm for f in files), "unexpected clone member")
        before = {f: w.node(f, 0o600) for f in files}
        for f, identity in self.members.items():
            # libtpms can atomically replace its own state at shutdown.
            if not started or f.parent != tpm:
                need(f in before and os.path.samestat(identity, before[f]), "replaced clone member")
        if before:
            stopped(list(before))
        need(os.path.samestat(self.location(), self.root)
             and all(w.stamp(s) == w.stamp(w.node(f, 0o600)) for f, s in before.items()),
             "clone changed during holder check")
        for f, identity in before.items():
            need(os.path.samestat(identity, w.node(f, 0o600)), "changed clone member")
            f.unlink()
        if self.tpm:
            tpm.rmdir()
        self.path.rmdir()
        out["reclaimed"] = not os.path.lexists(self.path)
