"""Writable, disposable result media. Do not mount it on the host."""
from pathlib import Path
import os
import re
import tempfile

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


def prepare(work, source, *, performance=False, check_drivers=False):
    """Prepare before reserving a run number. No guest-writable persistent input."""
    w.pinned(coast.MTOOLS, "mtools", expected=MTOOLS_SHA)
    pin = w.coast_identity(source)
    disk = work / coast.IMAGE
    w.copy_new(source, disk)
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
    return dict(image=w.digest(disk), bytes=w.node(disk, 0o600).st_size, script=coast.sha(payload),
                performance=performance, drivercheck=drivers)


def attach(run, source, *, performance=False, check_drivers=False):
    with tempfile.TemporaryDirectory(dir=w.TARGET, prefix="coast-record-") as tmp:
        work = Path(tmp)
        info = prepare(work, source, performance=performance, check_drivers=check_drivers)
        run.mkdir(mode=0o700)
        (work / coast.IMAGE).rename(run / coast.IMAGE)
    return info


def results(lab, number):
    """Read only named logs from a closed test disk. Never mount a guest filesystem."""
    w.external_volume()
    w.pinned(coast.MTOOLS, "mtools", expected=MTOOLS_SHA)
    with w.locked(lab) as fd:
        state = w.inspect_locked(lab, fd)
        w.require(1 <= number <= state["runs"], "unknown run")
        run = lab / "runs" / f"{number:06d}"
        receipt = w.read_json(run / "receipt.json")
        disk = run / coast.IMAGE
        info = receipt.get("recording")
        w.require(receipt.get("run") == number and receipt.get("qa") and info
                  and receipt.get("coast_unchanged") and receipt.get("persisted")
                  and receipt.get("stop") in ("guest-off", "guest-reset") and not receipt.get("guest_fault"),
                  "not a closed QA run")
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
        dest = Path(tempfile.mkdtemp(prefix="coast-results-", dir=run))
        for name, data in files.items():
            with (dest / name).open("xb") as out:
                os.fchmod(out.fileno(), 0o600)
                out.write(data)
        metadata = dict(kind="winarm-coast-results-v1", run=number, disk=info["after_sha256"], exits=exits,
                        script=info["script"], files={name: coast.pin(data) for name, data in files.items()})
        if drivers:
            metadata["drivercheck"] = drivers
        w.write_json(dest / "results.json", metadata)
        return dict(directory=str(dest), exits=exits, graphics_verified=False)
