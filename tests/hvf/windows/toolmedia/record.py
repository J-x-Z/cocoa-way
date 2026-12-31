"""Writable, disposable result media. Do not mount it on the host."""
from contextlib import ExitStack, suppress
from pathlib import Path
import fcntl
import os
import re
import tempfile
import uuid

from toolmedia import coast
import winarm_lab as w

MTOOLS_SHA = "9aa9a311833f8cb02117ca491fea1e19fcece0295f8efb4a70212b39f3d5b86d"
CASES = [(tag + mode, arch, driver, off)
         for mode, driver, off in [("HW", "hardware", 0), ("SW", "warp", 0), ("OS", "warp", 1)]
         for tag, arch in [("A", "ARM64"), ("X", "X64")]]
PERFORMANCE = [("APF", "ARM64", "warp", 0), ("XPF", "X64", "warp", 0)]


def script(*, performance=False):
    lines = [
        "@echo off", "setlocal EnableExtensions", "title Cocoa-Way / Coast D3D11",
        'if exist "%~dp0QA.LOG" exit /b 1', 'pushd "%~dp0" || exit /b 1',
        'if not exist "BIN\\ARM64.EXE" exit /b 1', 'if not exist "BIN\\X64.EXE" exit /b 1',
        "ver >QA.LOG", "echo arch=%PROCESSOR_ARCHITECTURE%>>QA.LOG",
        'reg query "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion" /v EditionID >>QA.LOG',
        'reg query "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion" /v DisplayVersion >>QA.LOG',
        'pnputil /enum-devices /connected /class Display >DISPLAY.TXT',
        'pnputil /enum-devices /connected /class Media >MEDIA.TXT',
        'pnputil /enum-devices /connected /class Net >NET.TXT',
    ]
    for tag, arch, driver, off in CASES + (PERFORMANCE if performance else []):
        frames, every = (1800, 0) if tag.endswith("PF") else (121, 60)
        lines.extend([f"echo {tag}: {arch} {driver} offscreen={off}",
                      f'BIN\\{arch}.EXE --frames {frames} --sync 0 --driver {driver} '
                      f'--sample-every {every} --offscreen {off} >{tag}.LOG 2>{tag}.ERR',
                      f'>>QA.LOG echo {tag}=%ERRORLEVEL%'])
    lines.extend([">>QA.LOG echo done", "type QA.LOG", "popd", "pause", "exit /b 0"])
    return coast.crlf("\n".join(lines) + "\n")


def prepare(work, source, *, performance=False, check_drivers=False, opener=None):
    """Prepare before reserving a run number. No guest-writable persistent input."""
    w.pinned(coast.MTOOLS, "mtools", expected=MTOOLS_SHA)
    pin = w.coast_identity(source)
    disk = work / coast.IMAGE
    created = w.copy_new(source, disk, opener=opener)
    w.require(w.digest(disk) == pin["sha256"], "Coast source changed")
    from toolmedia import drivercheck
    drivers = drivercheck.prepare(work, enabled=check_drivers)
    payload = script(performance=performance)
    coast.mtools(work, "mcopy", "-D", "s", "-", "::/QA.CMD", data=payload)
    w.require(coast.mtools(work, "mcopy", "::/QA.CMD", "-") == payload, "bad script on test media")
    for name, (arch, _, sha) in coast.PES.items():
        exe = "ARM64" if name == "ARM" else name
        w.require(coast.sha(coast.mtools(work, "mcopy", "::/BIN/" + exe + ".EXE", "-")) == sha,
                  f"incorrect {arch} program")
    w.require(os.path.samestat(created, w.node(disk, 0o600)), "Coast copy replaced")
    return dict(image=w.digest(disk), bytes=created.st_size, script=coast.sha(payload),
                performance=performance, drivercheck=drivers,
                owner=dict(device=created.st_dev, inode=created.st_ino))


def attach(run, source, *, performance=False, check_drivers=False):
    work = w.TARGET / ("coast-record-" + uuid.uuid4().hex)
    with w.new_private_tree(work) as (_, opener, verify):
        folder = w.node(work, 0o700, directory=True)
        info = prepare(work, source, performance=performance, check_drivers=check_drivers, opener=opener)
        verify()
        run.mkdir(mode=0o700)
        reserved = w.node(run, 0o700, directory=True)
        info["owner"]["run"] = reserved.st_ino
        # Publish without overwriting a pre-existing destination.
        try:
            os.link(work / coast.IMAGE, run / coast.IMAGE, follow_symlinks=False)
        except BaseException:
            with suppress(OSError):
                if os.path.samestat(reserved, run.lstat()):
                    run.rmdir()  # Only the still-empty reservation.
            raise
        copy = (work / coast.IMAGE).lstat()
        w.require(os.path.samestat(folder, work.lstat()) and copy.st_nlink == 2
                  and copy.st_ino == info["owner"]["inode"]
                  and os.path.samestat(copy, (run / coast.IMAGE).lstat()), "staged Coast copy changed")
        (work / coast.IMAGE).unlink()
        work.rmdir()
        _check_copy(run, info)
    return info


def _check_copy(run, info):
    image = w.node(run / coast.IMAGE, 0o600)
    folder = w.node(run, 0o700, directory=True)
    w.require(info["owner"] == dict(device=image.st_dev, inode=image.st_ino, run=folder.st_ino)
              and image.st_size == info["bytes"]
              and ("after_stamp" not in info or w.stamp(image) == info["after_stamp"]), "Coast copy changed")
    return image


def _verified_export(run, receipt, receipt_sha, expected=None):
    ref = w.read_json(run / "coast-export.json")
    w.require(expected is None or ref == expected, "export reference changed")
    name = ref.get("directory")
    w.require(ref.get("receipt") == receipt_sha and isinstance(name, str)
              and re.fullmatch(r"coast-results-[A-Za-z0-9_-]{1,64}", name), "wrong Coast export")
    dest = run / name
    w.require(w.node(dest, 0o700, directory=True).st_ino == ref.get("inode"), "export replaced")
    manifest = dest / "results.json"
    data = w.read_json(manifest)
    info = receipt["recording"]
    w.require(w.digest(manifest) == ref.get("sha256") and data.get("kind") == "winarm-coast-results-v1"
              and data.get("run") == receipt["run"] and data.get("disk") == info["after_sha256"]
              and data.get("script") == info["script"], "Coast manifest changed")
    files = {"QA.LOG", "DISPLAY.TXT", "MEDIA.TXT", "NET.TXT"}
    cases = CASES + (PERFORMANCE if info["performance"] else [])
    files.update(tag + ext for tag, *_ in cases for ext in (".LOG", ".ERR"))
    if info["drivercheck"]:
        from toolmedia import drivercheck
        files.update("DRV-" + name for name in drivercheck.LOGS)
    w.require(set(data["files"]) == files and set(os.listdir(dest)) == files | {"results.json"},
              "incomplete Coast export")
    for name in files:
        path = dest / name
        w.require(w.node(path, 0o600).st_size <= 1 << 20
                  and coast.pin(path.read_bytes()) == data["files"][name], "Coast log changed")
    return dict(directory=str(dest), exits=data["exits"], graphics_verified=False, reclaimed=True)


def _can_reclaim(receipt, state, exits, drivers, files):
    info = receipt["recording"]
    source = receipt.get("coast") or {}
    # Legacy receipts have hashes, not proof of ownership. They remain extractable.
    if not (info.get("owner") and info.get("after_stamp") and state["matches_previous"]
            and isinstance(source.get("inode"), int) and source.get("size") == info["bytes"]
            and source.get("sha256") == w.COAST_PINS[f'coast{info["bytes"] >> 20}']
            and info["owner"]["inode"] not in (source["inode"], state["current"]["disk"]["inode"])):
        return False
    required = ("qa", "persisted", "coast_unchanged", "host_writeback", "disks_match",
                "tpm_commands", "uefi_banner", "uefi_nvme_start")
    if not (receipt.get("phase") == "system" and receipt["stop"] == "guest-off"
            and receipt.get("exit") == 0 and receipt.get("guest_fault", True) is None
            and receipt.get("ramfb") and all(receipt.get(key) is True for key in required)):
        return False
    if any(exits.values()) or not all(files[tag + ".LOG"] for tag in exits):
        return False
    return info.get("drivercheck") is None or (
        drivers is not None and not any(drivers["exits"].values()) and all(drivers["reported_verified"].values()))


def results(lab, number):
    """Export named logs without mounting. Retire only a verified, owned QA copy."""
    w.external_volume()
    with w.locked(lab) as fd, ExitStack() as stack:
        state = w.inspect_locked(lab, fd)
        w.require(1 <= number <= state["runs"], "unknown run")
        run = lab / "runs" / f"{number:06d}"
        receipt_path = run / "receipt.json"
        before = w.stamp(w.node(receipt_path, 0o600))
        receipt = w.read_json(receipt_path)
        receipt_sha = w.digest(receipt_path)
        w.require(w.stamp(w.node(receipt_path, 0o600)) == before, "receipt changed")
        disk = run / coast.IMAGE
        info = receipt.get("recording")
        w.require(receipt.get("run") == number and receipt.get("qa") and info
                  and receipt.get("coast_unchanged") and receipt.get("persisted")
                  and receipt.get("stop") in ("guest-off", "guest-reset") and not receipt.get("guest_fault"),
                  "not a closed QA run")
        if not os.path.lexists(disk):
            w.require(info.get("owner") and info.get("after_stamp"), "missing result media")
            return _verified_export(run, receipt, receipt_sha)
        w.pinned(coast.MTOOLS, "mtools", expected=MTOOLS_SHA)
        if "owner" in info:
            _check_copy(run, info)
        w.require(w.node(disk, 0o600).st_size == info["bytes"] in (16 << 20, 32 << 20)
                  and w.digest(disk) == info["after_sha256"], "result media changed")

        def read(name):
            data = coast.mtools(run, "mcopy", "::/" + name, "-")
            w.require(len(data) <= 1 << 20, "oversized record: " + name)
            return data

        performance = info.get("performance", False)
        w.require(type(performance) is bool and
                  coast.sha(read("QA.CMD")) == info["script"] == coast.sha(script(performance=performance)),
                  "changed guest script")
        for name, (_, _, sha) in coast.PES.items():
            exe = "ARM64" if name == "ARM" else name
            w.require(coast.sha(read("BIN/" + exe + ".EXE")) == sha, "changed executable")
        files = {name: read(name) for name in ("QA.LOG", "DISPLAY.TXT", "MEDIA.TXT", "NET.TXT")}
        summary = files["QA.LOG"].decode("ascii", errors="replace").splitlines()
        w.require(summary and "arch=ARM64" in summary and summary[-1] == "done", "incomplete batch")
        exits = {}
        for tag, *_ in CASES + (PERFORMANCE if performance else []):
            codes = [line[len(tag)+1:] for line in summary if line.startswith(tag + "=")]
            w.require(len(codes) == 1 and re.fullmatch(r"-?\d{1,10}", codes[0]), "missing exit code: " + tag)
            exits[tag] = int(codes[0])
            for ext in (".LOG", ".ERR"):
                files[tag + ext] = read(tag + ext)
        drivers = None
        if info.get("drivercheck"):
            from toolmedia import drivercheck
            drivercheck.verify_payload(run, info["drivercheck"])
            extra, drivers = drivercheck.collect(read)
            files.update(extra)
        w.require(w.digest(disk) == info["after_sha256"], "changed during extraction")
        expected = {"receipt.json", "display.fb", "engine.log", "serial.log", coast.IMAGE}
        retire = _can_reclaim(receipt, state, exits, drivers, files) and set(os.listdir(run)) == expected
        if retire:
            host = {name: w.stamp(w.node(run / name, 0o600)) for name in expected - {coast.IMAGE}}
            w.require(all(s["size"] for s in host.values()), "empty host evidence")
            dfd = os.open(run, os.O_RDONLY | os.O_DIRECTORY | w.NOFOLLOW)
            stack.callback(os.close, dfd)
            image = os.open(coast.IMAGE, os.O_RDONLY | os.O_NONBLOCK | w.NOFOLLOW, dir_fd=dfd)
            stack.callback(os.close, image)
            fcntl.flock(image, fcntl.LOCK_EX | fcntl.LOCK_NB)
            w.require(os.path.samestat(os.fstat(image), _check_copy(run, info)), "disk replaced")
        dest = Path(tempfile.mkdtemp(prefix="coast-results-", dir=run))
        for name, data in files.items():
            with (dest / name).open("xb") as out:
                os.fchmod(out.fileno(), 0o600)
                out.write(data)
                out.flush()
                os.fsync(out.fileno())
        metadata = dict(kind="winarm-coast-results-v1", run=number, disk=info["after_sha256"], exits=exits,
                        script=info["script"], files={name: coast.pin(data) for name, data in files.items()})
        if drivers:
            metadata["drivercheck"] = drivers
        w.write_json(dest / "results.json", metadata)
        if not retire:
            return dict(directory=str(dest), exits=exits, graphics_verified=False, reclaimed=False)

        # Keep the original receipt immutable. Publish the retrieval index only
        # after the exported contents, and re-read the entire set before unlink.
        export = os.open(dest, os.O_RDONLY | os.O_DIRECTORY | w.NOFOLLOW)
        stack.callback(os.close, export)
        os.fsync(export)
        w.require(w.read_json(dest / "results.json") == metadata, "invalid Coast export")
        ref = dict(receipt=receipt_sha, directory=dest.name, inode=os.fstat(export).st_ino,
                   sha256=w.digest(dest / "results.json"))
        w.write_json(run / "coast-export.json", ref)
        os.fsync(dfd)
        saved = _verified_export(run, receipt, receipt_sha, ref)
        w.require(host["receipt.json"] == before
                  and all(w.stamp(w.node(run / name, 0o600)) == s for name, s in host.items())
                  and set(os.listdir(dfd)) == expected | {dest.name, "coast-export.json"}
                  and os.fstat(dfd).st_ino == info["owner"]["run"]
                  and os.path.samestat(os.fstat(image), _check_copy(run, info)),
                  "run changed during export")
        os.unlink(coast.IMAGE, dir_fd=dfd)
        return saved
