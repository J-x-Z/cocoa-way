#!/usr/bin/env python3
"""Build a non-bootable Windows ARM64 diagnostics CD offline, without running the guest."""
import argparse
import hashlib
import io
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parents[1]
TMP = ROOT / "target" / "tmp"
EXE = "cocoa-way-guest-windows-arm64.exe"
FLAG = "--virtio-diagnostics-d3d12"
GRAPHICS_FLAG = "--graphics-local"
TAR = "/usr/bin/bsdtar"
BLOCK = 2048

CMD = """@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "ERRORLEVEL="
"%~dp0{exe}" {flag}
set "status=%ERRORLEVEL%"
echo Guest Tools exit code: %status%
pause
exit /b %status%
"""
README = """Cocoa-Way Guest Tools for Windows ARM64

Use Start + Diagnostics & Tools ISO with an installed Windows ARM64 guest.
Nothing is installed or started automatically. Choose one:

Graphics.cmd: Double-click to check adapters and D3D11/D3D12 in Windows only.
No VirtIO serial driver needed. Nothing is saved or sent to Cocoa-Way.
This is not a benchmark or a driver. Exit 0 means the report was printed.

Diagnostics.cmd: Double-click to send D3D11/D3D12 results to Cocoa-Way.
Requires the signed VirtIO serial driver and permission to use the port.
0 = exchange completed; 1 = port or protocol error; 2 = bad option; 3 = timeout.
Neither check proves host GPU acceleration.
"""


def guest(work: Path, env: dict) -> bytes:
    path = work / EXE
    src = ROOT / "guest-tools"
    # Go can lower argument comparisons to immediate instructions on ARM64.
    main = (src / "main.go").read_text(encoding="utf-8")
    for name, flag in (("diagnosticsD3D12Flag", FLAG), ("localGraphicsFlag", GRAPHICS_FLAG)):
        if not re.search(r'^\s*' + name + r'\s*=\s*"' + re.escape(flag) + r'"\s*$', main, re.MULTILINE):
            raise ValueError(f"Guest Tools no longer declare the expected option: {flag}")
    go = dict(env, GOOS="windows", GOARCH="arm64", CGO_ENABLED="0", GOMAXPROCS="1",
              GOENV="off", GOWORK="off", GOPROXY="off", GOSUMDB="off", GOTOOLCHAIN="local",
              GOTMPDIR=str(work), GOCACHE=str(work / "cache"), GOPATH=str(work / "go"),
              GOMODCACHE=str(work / "mod"))
    subprocess.run(["go", "build", "-p", "1", "-buildvcs=false", "-trimpath", "-mod=readonly",
                    "-o", path, "."], cwd=src, env=go,
                   stdin=subprocess.DEVNULL, check=True)
    data = path.read_bytes()
    pe = int.from_bytes(data[60:64], "little")
    if (data[:2] != b"MZ" or data[pe:pe + 6] != b"PE\0\0\x64\xaa"
            or data[pe + 24:pe + 26] != b"\x0b\x02" or data[pe + 92:pe + 94] != b"\x03\0"):
        raise ValueError("Expected a Windows ARM64 PE32+ console executable.")
    if b"CW_WINDOWS_D3D12_V1\n" not in data or b"graphics_d3d12" not in data:
        raise ValueError("Missing Windows D3D12 diagnostics protocol.")
    if b"Local graphics check only." not in data:
        raise ValueError("Missing local Windows graphics report.")
    return data


def verify(image: bytes, files: dict) -> None:
    # Rock Ridge names seen by bsdtar can differ from those Windows sees.
    # Check the two flat trees and their shared extents, including Joliet case.
    if (len(image) % BLOCK or any(image[:16 * BLOCK]) or
            [image[i * BLOCK:i * BLOCK + 7] for i in (16, 17, 18)] !=
            [b"\x01CD001\x01", b"\x02CD001\x01", b"\xffCD001\x01"]):
        raise ValueError("Expected a non-bootable ISO 9660 data disc.")

    def extent(record):
        return (int.from_bytes(record[2:6], "little") * BLOCK, int.from_bytes(record[10:14], "little"))

    primary = []
    joliet = {}
    for sector in (16, 17):
        volume = image[sector * BLOCK:(sector + 1) * BLOCK]
        if sector == 17 and volume[88:91] not in (b"%/@", b"%/C", b"%/E"):
            raise ValueError("Missing Joliet volume.")
        start, size = extent(volume[156:190])
        root = image[start:start + size]
        if size != BLOCK or len(root) != BLOCK:
            raise ValueError("Unexpected tools disc root.")
        pos = 0
        while pos < size and root[pos]:
            record = root[pos:pos + root[pos]]
            if len(record) < 34 or not 0 < record[32] <= len(record) - 33:
                raise ValueError("Invalid tools disc directory entry.")
            pos += len(record)
            name = record[33:33 + record[32]]
            if name in (b"\0", b"\x01") and record[25] == 2:
                continue
            if record[25] != 0:
                raise ValueError("Unexpected directory or hidden file.")
            if sector == 16:
                primary.append(extent(record))
            else:
                key = name.decode("utf-16-be")
                if key in joliet:
                    raise ValueError("Duplicate Joliet name.")
                joliet[key] = extent(record)
        if any(root[pos:]):
            raise ValueError("Unexpected directory padding.")
    if joliet.keys() != files.keys() or sorted(primary) != sorted(joliet.values()):
        raise ValueError("Unexpected tools disc contents.")
    for name, (start, size) in joliet.items():
        if size != len(files[name]) or image[start:start + size] != files[name]:
            raise ValueError(f"Tools disc content mismatch: {name}")


def build(output: Path) -> Path:
    if not output.is_absolute() or output.suffix.lower() != ".iso" or output.parent.resolve(strict=True) != output.parent:
        raise ValueError("--output requires an absolute .iso path in an existing, non-symlinked directory.")
    if os.path.lexists(output):
        raise FileExistsError("Refusing to replace an existing output.")
    if TMP.resolve() != TMP or ROOT.stat().st_dev == Path("/").stat().st_dev:
        raise ValueError("Use a checkout with target/tmp on an external volume.")
    TMP.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="windows-tools-build-", dir=TMP) as folder:
        env = dict(PATH=os.environ.get("PATH", os.defpath), LC_ALL="C", HOME=folder, TMPDIR=folder)
        def command(flag):
            return CMD.format(exe=EXE, flag=flag).replace("\n", "\r\n").encode("ascii")

        files = {EXE: guest(Path(folder), env),
                 "Diagnostics.cmd": command(FLAG),
                 "Graphics.cmd": command(GRAPHICS_FLAG),
                 "README.txt": README.replace("\n", "\r\n").encode("ascii")}
        source = io.BytesIO()
        with tarfile.open(fileobj=source, mode="w") as archive:
            for name, data in files.items():
                info = tarfile.TarInfo(name)
                info.mode, info.size = 0o444, len(data)
                archive.addfile(info, io.BytesIO(data))
        image = subprocess.check_output(
            [TAR, "-cf", "-", "--format=iso9660", "--options=iso9660:volume-id=COCOA_WAY_WIN,iso9660:joliet", "@-"],
            input=source.getvalue(), env=env, cwd=folder)
        verify(image, files)

    # Publish only checked bytes; O_EXCL also rejects a late replacement or symlink.
    fd = os.open(output, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o400)
    created = os.fstat(fd)
    try:
        with os.fdopen(fd, "wb") as out:
            out.write(image)
    except BaseException:
        if os.path.samestat(created, output.lstat()):
            output.unlink()
        raise
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    try:
        result = build(parser.parse_args().output)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")
    print(f"{hashlib.sha256(result.read_bytes()).hexdigest()}  {result}")
