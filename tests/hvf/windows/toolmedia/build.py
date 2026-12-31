r"""Build a second, read-only WinPE test disk. Run with python3 -B build.py.

Use only with isolated WinPE and no installed C: system: the existing
apps.list checks C:'s machine Start menu. With no menu, catalog_unavailable
is expected. Attach tools.raw read-only and manually type D:\QA.CMD in cmd
(substitute the assigned drive). Nothing on this medium runs at boot.
"""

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
OUT = ROOT / "target/winpe-tools-npt2"
MTOOLS = ROOT / "target/windows-arm-lab/mtools-4.0.50/mtools"
SECTOR, START, SECTORS = 512, 2048, 65536
IMAGE = "tools.raw"
COMMAND = (b'@"%~dp0GUEST.EXE" < "%~dp0QA.REQ" >CON\r\n'
           b'@echo CW_GUEST_EXIT=%ERRORLEVEL%\r\n'
           b'@"%~dp0DX.EXE"\r\n'
           b'@echo CW_D3D11_EXIT=%ERRORLEVEL%\r\n'
           b'@"%~dp0NPT2.EXE"\r\n'
           b'@echo CW_PACKET_EXIT=%ERRORLEVEL%\r\n')
REQUESTS = (b'{"v":1,"id":1,"method":"hello"}\r\n'
            b'{"v":1,"id":2,"method":"status"}\r\n'
            b'{"v":1,"id":3,"method":"apps.list"}\r\n')


def environment(work):
    return dict(HOME=str(work), TMPDIR=str(work), GOTMPDIR=str(work),
                GOCACHE=str(work / "cache"), GOPATH=str(work / "gopath"),
                GOMODCACHE=str(work / "mod"), GOENV="off", GOWORK="off",
                GOTOOLCHAIN="local", GOPROXY="off", GOSUMDB="off", GOVCS="*:off",
                GOOS="windows", GOARCH="arm64", CGO_ENABLED="0", GOMAXPROCS="2",
                PATH="/usr/bin:/bin", LC_ALL="C")


def mtools(work, tool, *args, data=b""):
    return subprocess.run(
        [MTOOLS, "-c", tool, "-i", f"{IMAGE}@@{START * SECTOR}", *args],
        cwd=work, env=environment(work), input=data, stdout=subprocess.PIPE,
        check=True, timeout=30).stdout


def partition():
    def chs(lba):
        cylinder, rest = divmod(lba, 255 * 63)
        head, sector = divmod(rest, 63)
        return bytes((head, sector + 1, cylinder))

    # One inactive FAT16 LBA partition, no MBR boot code.
    mbr = bytearray(SECTOR)
    mbr[440:444] = os.urandom(4)
    struct.pack_into("<B3sB3sII", mbr, 446, 0, chs(START), 0x0E,
                     chs(START + SECTORS - 1), START, SECTORS)
    mbr[510:] = b"\x55\xaa"
    return mbr


def pin(data):
    return dict(bytes=len(data), sha256=hashlib.sha256(data).hexdigest())


def prepare(work):
    go = lab_paths.installed(lab_paths.brew(), "bin/go", executable=True)
    lab_paths.owned(MTOOLS, ROOT.stat().st_dev, directory=False)
    flags = ["build", "-mod=readonly", "-buildvcs=false", "-trimpath"]
    env = environment(work)
    sources = {"GUEST.EXE": "guest-tools", "DX.EXE": "experiments/windows-graphics/probe",
               "NPT2.EXE": "experiments/windows-graphics/neptune/packet"}
    files = {"QA.CMD": COMMAND, "QA.REQ": REQUESTS}
    for name, folder in sources.items():
        exe = work / name
        subprocess.run([go, *flags, "-o", exe, "."], cwd=ROOT / folder,
                       env=env, stdin=subprocess.DEVNULL, check=True, timeout=180)
        files[name] = exe.read_bytes()
    version = subprocess.check_output([go, "version"], cwd=work, env=env, text=True)
    image = work / IMAGE
    with image.open("xb") as disk:
        disk.write(partition())
        disk.truncate((START + SECTORS) * SECTOR)
    mtools(work, "mformat", "-H", str(START), "-h", "255", "-n", "63",
           "-T", str(SECTORS), "-c", "4", "-v", "CWTOOLS", "::")
    for name, data in files.items():
        mtools(work, "mcopy", "-D", "s", "-", "::/" + name, data=data)
    for name, data in files.items():
        if mtools(work, "mcopy", "::/" + name, "-") != data:
            raise ValueError(f"FAT read-back mismatch: {name}")

    receipt = dict(kind="winpe-tools-offline-v1", guest_executed=False,
                   sources=sources, target="windows/arm64", cgo=False,
                   go=version.strip(), flags=flags, mtools=str(MTOOLS),
                   mtools_sha256=pin(MTOOLS.read_bytes())["sha256"],
                   files={name: pin(data) for name, data in files.items()},
                   image=pin(image.read_bytes()))
    (work / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")


def main():
    lab_paths.external_volume()
    os.umask(0o077)
    if (os.geteuid() == 0 or OUT.resolve() != OUT or
            OUT.parent.stat().st_dev == Path("/").stat().st_dev):
        raise ValueError("use an unprivileged external checkout, without target symlinks")
    lab_paths.target_directory(OUT, create=True)
    if any(os.path.lexists(OUT / name) for name in (IMAGE, "receipt.json")):
        raise FileExistsError(f"refusing to replace existing fixture in {OUT}")
    with tempfile.TemporaryDirectory(dir=OUT) as tmp:
        work = Path(tmp)
        prepare(work)
        # Hard links publish completed files exclusively, never replacing a disk.
        for name in (IMAGE, "receipt.json"):
            os.link(work / name, OUT / name)
    print(OUT / IMAGE, OUT / "receipt.json", sep="\n")


if __name__ == "__main__":
    main()
