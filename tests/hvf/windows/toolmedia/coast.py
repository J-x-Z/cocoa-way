"""Build offline Coast media for full Windows 11 Arm, not WinPE.

python3 -IB tests/hvf/windows/toolmedia/coast.py [--mib 16|32]
Use the resulting coast.raw as a read-only data disk. Never mount it here.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import lab_paths
from lab_paths import ROOT
OUT = ROOT / "target/winarm-coast-tools-qa"
SOURCE = ROOT / "experiments/windows-graphics/d3d11-scene/out"
MTOOLS = ROOT / "target/windows-arm-lab/mtools-4.0.50/mtools"
IMAGE = "coast.raw"
RECEIPT = "receipt.json"
SECTOR, START = 512, 2048
EPOCH = "946684800"  # 2000-01-01 UTC
PES = {
    "ARM": ("arm64", 0xAA64, "359d2a85ed5c565fe05a7670d6d96fd0a373978ea3f08d1d8b0bfa29c8fbb19e"),
    "X64": ("x86_64", 0x8664, "e2e8099d66b07087dda30c9ac6c5652b296eea202b643576c7ee6982ea8ceb2b"),
}
MODES = {"121": (121, 60, 0), "1800": (1800, 0, 0), "OFF": (121, 60, 1)}


def crlf(text):
    return text.replace("\n", "\r\n").encode("ascii")


README = crlf(r"""Coast v1 - full Windows 11 on Arm, not WinPE. Attach READ-ONLY.
Double-click ONE .CMD at a time as a normal user. No install. Keep visible.
ARM-121.CMD   ARM64 native           X64-121.CMD   x64 emulation
ARM-1800.CMD  optional timing        X64-1800.CMD  optional timing
ARM-OFF.CMD   optional offscreen     X64-OFF.CMD   optional offscreen
Record the Windows build separately (Prism: Windows 11 on Arm 24H2 or later).
Do not infer the emulator or physical GPU from a filename or hardware request.

Both columns: 960x540 D3D11 hardware only, sync 0. No WARP retry.
121: window, sample frames 0/60/120. 1800: window, no readback.
OFF: same samples as 121, no window or Present. Not a window pass.
Esc/closing/occlusion may invalidate a window run. Run again for a new log.

Each click prints a new %TEMP%\CW-COAST-... directory. No overwrite.
COAST.LOG = raw stdout only. Pass this file alone to G2/Games/coast.py.
RUN.LOG = command, stderr and process exit code. Require exit 0 as well
as a valid parsed receipt. An empty log is NOT success. Keep both logs.
Check arch, native_machine, target, frames and samples against the run.
Present returns are not display timestamps or GPU completion measurements.
""")


def launcher(tag, exe, args):
    # md is the exclusive claim: never enter an existing run on collision.
    return crlf(fr"""@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "ERRORLEVEL="
set "RANDOM="
if not defined TEMP goto failed
if not "%TEMP:~1,2%"==":\" goto failed
if /i "%TEMP:~0,2%"=="%~d0" goto failed
if not exist "%TEMP%\." goto failed
set "RUN=%TEMP%\CW-COAST-{tag}-%RANDOM%-%RANDOM%"
md "%RUN%" || goto failed
pushd "%RUN%" || goto failed
echo {tag} - keep the scene visible until it closes.
echo Log: "%RUN%\COAST.LOG"
>"%RUN%\RUN.LOG" echo BIN\{exe} {args}
"%~dp0BIN\{exe}" {args} >"%RUN%\COAST.LOG" 2>>"%RUN%\RUN.LOG"
set "RC=%ERRORLEVEL%"
>>"%RUN%\RUN.LOG" echo process_exit=%RC%
popd
echo Process exit: %RC%
echo Logs: "%RUN%"
pause
exit /b %RC%
:failed
echo Cannot create a new local TEMP directory. Scene not started.
pause
exit /b 1
""")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checked_pe(source, machine, digest):
    if source.resolve(strict=True) != source or source.stat().st_size != 15872:
        raise ValueError(f"unexpected PE path or length: {source}")
    data = source.read_bytes()
    if sha(data) != digest:
        raise ValueError(f"SHA-256 mismatch: {source}")
    offset, = struct.unpack_from("<I", data, 60)
    if (data[:2] != b"MZ" or offset + 94 > len(data)
            or struct.unpack_from("<4sH", data, offset) != (b"PE\0\0", machine)
            or struct.unpack_from("<H", data, offset + 24)[0] != 0x20B
            or struct.unpack_from("<H", data, offset + 24 + 68)[0] != 3):
        raise ValueError(f"unexpected PE32+ console header: {source}")
    return data


def payload():
    files = {"README.TXT": README}
    for prefix, (arch, machine, digest) in PES.items():
        exe = "ARM64.EXE" if prefix == "ARM" else "X64.EXE"
        files["BIN/" + exe] = checked_pe(SOURCE / f"d3d11-scene-{arch}.exe", machine, digest)
        for mode, (frames, every, off) in MODES.items():
            tag = f"{prefix}-{mode}"
            args = (f"--frames {frames} --sync 0 --driver hardware "
                    f"--sample-every {every} --offscreen {off}")
            files[tag + ".CMD"] = launcher(tag, exe, args)
    return files


def mtools(work, command, *args, data=b""):
    # Darwin's C locale can make mtools add spurious long-name entries.
    env = dict(HOME=str(work), TMPDIR=str(work), PATH="/usr/bin:/bin",
               LC_ALL="en_US.UTF-8", MTOOLS_NO_VFAT="1", TZ="UTC", SOURCE_DATE_EPOCH=EPOCH)
    return subprocess.run([MTOOLS, "-c", command, "-i", f"{IMAGE}@@{START * SECTOR}", *args],
                          input=data, stdout=subprocess.PIPE, env=env, cwd=work,
                          check=True, timeout=30).stdout


def partition(sectors):
    def chs(lba):
        cylinder, rem = divmod(lba, 255 * 63)
        head, sector = divmod(rem, 63)
        return bytes((head, 1 + sector, cylinder))

    mbr = bytearray(SECTOR)
    mbr[440:444] = b"CWC1"
    struct.pack_into("<B3sB3sII", mbr, 446, 0, chs(START), 0x0E,
                     chs(START + sectors - 1), START, sectors)
    mbr[510:] = b"\x55\xaa"
    return mbr


def pin(data):
    return {"bytes": len(data), "sha256": sha(data)}


def prepare(work, mib):
    if mib not in (16, 32):
        raise ValueError("expected 16 or 32 MiB including the MBR gap")
    files = payload()
    sectors = (mib << 20) // SECTOR - START
    image = work / IMAGE
    with image.open("xb") as disk:
        disk.write(partition(sectors))
        disk.truncate(mib << 20)
    mtools(work, "mformat", "-H", str(START), "-h", "255", "-n", "63",
           "-T", str(sectors), "-c", "4", "-N", "434f4153", "-v", "CWCOAST", "::")
    # Leave the FAT16 BPB and signature, not mformat's BIOS message routine.
    with image.open("r+b") as disk:
        disk.seek(START * SECTOR + 62)
        disk.write(bytes(510 - 62))
    mtools(work, "mmd", "::/BIN")
    for name, data in files.items():
        mtools(work, "mcopy", "-D", "s", "-", "::/" + name, data=data)
    mtools(work, "mattrib", "+r", "::/*.CMD", "::/README.TXT", "::/BIN/*.EXE")
    image.chmod(0o400)
    for name, data in files.items():
        if mtools(work, "mcopy", "::/" + name, "-") != data:
            raise ValueError(f"FAT read-back mismatch: {name}")
    receipt = dict(kind="winarm-coast-tools-v1", guest_executed=False, attach_read_only=True,
                   mtools_sha256=sha(MTOOLS.read_bytes()), source_date_epoch=int(EPOCH),
                   sources={p: f"d3d11-scene-{a}.exe" for p, (a, _, _) in PES.items()},
                   files={name: pin(data) for name, data in files.items()},
                   image=pin(image.read_bytes()))
    with (work / RECEIPT).open("x", encoding="ascii") as f:
        json.dump(receipt, f, indent=2, sort_keys=True)
        f.write("\n")
    return receipt


def publish(mib):
    lab_paths.external_volume()
    lab_paths.owned(MTOOLS, ROOT.stat().st_dev, directory=False)
    lab_paths.target_directory(OUT, create=True)
    if any(os.path.lexists(OUT / name) for name in (IMAGE, RECEIPT)):
        raise FileExistsError(f"refusing to replace Coast media in {OUT}")
    with tempfile.TemporaryDirectory(dir=OUT) as tmp:
        work = Path(tmp)
        receipt = prepare(work, mib)
        for name in (IMAGE, RECEIPT):
            os.link(work / name, OUT / name)
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mib", type=int, choices=(16, 32), default=16)
    os.umask(0o077)
    result = publish(parser.parse_args().mib)
    print(result["image"]["sha256"], OUT / IMAGE)
    print(OUT / RECEIPT)
