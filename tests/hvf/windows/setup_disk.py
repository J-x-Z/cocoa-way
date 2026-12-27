"""Build offline Windows ARM64 setup media for BridgeVM NSID 1 (macOS)."""

import argparse
import ctypes
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile


sys.path.insert(0, str(Path(__file__).resolve().parent))
from lab_paths import TARGET, VOLUME, external_volume
LAB = TARGET / "windows-arm-lab"
TOOLS = LAB / "mtools-4.0.50"
SECTOR = 512
START = 2048
OFFSET = START * SECTOR
CLUSTER = 8 * SECTOR
MIB = 1024 * 1024
REQUIRED = {"efi/boot/bootaa64.efi", "efi/microsoft/boot/bcd", "sources/boot.wim"}
ROOTS = {"efi", "boot", "sources", "support", "upgrade", "bootmgr", "bootmgr.efi",
         "setup.exe", "autorun.inf"}


def directory(path):
    return os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW_ANY)


def inside(path, root):
    return Path(str(path).casefold()).is_relative_to(str(root).casefold())


def inventory(source):
    files = {}
    folders = []
    seen = set()

    def visit(relative):
        fd = directory(source / relative)
        try:
            for name in sorted(os.listdir(fd)):
                lower = name.casefold()
                if name.startswith(".") or (not relative and lower not in ROOTS):
                    continue
                if lower in {"autounattend.xml", "unattend.xml", "$oem$"}:
                    continue
                path = relative + name
                info = os.stat(name, dir_fd=fd, follow_symlinks=False)
                if info.st_flags & stat.UF_HIDDEN:
                    continue
                if (path.casefold() in seen or name.endswith((" ", ".")) or
                        re.search(r'[\x00-\x1f<>:"\\|?*\[\]]', name)):
                    raise ValueError(f"ambiguous or invalid FAT name: {path}")
                seen.add(path.casefold())
                if stat.S_ISDIR(info.st_mode):
                    folders.append(path)
                    visit(path + "/")
                elif not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
                    raise ValueError(f"not a single-link regular file: {path}")
                elif info.st_size >= 2**32:
                    raise ValueError(f"{path} exceeds FAT32; supply pre-split install.swm parts")
                else:
                    files[path] = info
        finally:
            os.close(fd)

    visit("")
    names = {path.casefold(): info.st_size for path, info in files.items()}
    for path in REQUIRED:
        if not names.get(path):
            raise ValueError(f"missing or empty {path}")
    split = set()
    for path, size in names.items():
        match = re.fullmatch(r"sources/install(\d*)\.swm", path)
        if match:
            split.add(path)
        if not size and (match or path in {"sources/install.esd", "sources/install.wim"}):
            raise ValueError(f"empty {path}")
    for i in range(1, len(split) + 1):
        expected = f"sources/install{i if i > 1 else ''}.swm"
        if expected not in split:
            raise ValueError(f"missing split image part {expected}")
    return folders, files


def partition_size(folders, files):
    # Round data up by cluster, allow one extra cluster per entry, both FATs
    # and spare space. Even a tiny fixture must have >= 65525 data clusters.
    data = sum((f.st_size + CLUSTER - 1) // CLUSTER for f in files.values())
    used = (data + len(folders) + len(files)) * CLUSTER
    size = max(272, (used + used // 100) // MIB + 17) * MIB
    if size // CLUSTER >= 0x0FFFFFF0:
        raise ValueError("setup tree too large for FAT32")
    if shutil.disk_usage(TARGET).free < OFFSET + size + 64 * MIB:
        raise ValueError("insufficient external free space for setup disk")
    return size // SECTOR


def mbr(sectors):
    def chs(lba):
        cylinder, rest = divmod(min(lba, 1024 * 255 * 63 - 1), 255 * 63)
        head, sector = divmod(rest, 63)
        return bytes((head, sector + 1 | (cylinder >> 8) << 6, cylinder & 255))

    header = bytearray(SECTOR)
    header[440:444] = os.urandom(4)
    struct.pack_into("<B3sB3sII", header, 446, 0x80, chs(START), 0x0C,
                     chs(START + sectors - 1), START, sectors)
    header[510:] = b"\x55\xaa"
    return header


def populate(work, tools, source, folders, files, sectors):
    fd = directory(tools)
    try:
        binary = os.stat("mtools", dir_fd=fd, follow_symlinks=False)
        if not stat.S_ISREG(binary.st_mode) or binary.st_nlink != 1:
            raise ValueError("expected the pinned single-link mtools binary")
    finally:
        os.close(fd)

    raw = work / "setup.raw"
    header = mbr(sectors)
    with raw.open("xb") as disk:
        os.fchmod(disk.fileno(), 0o600)
        disk.write(header)
        disk.truncate(OFFSET + sectors * SECTOR)

    # Use only the pinned multicall binary. The image name is private and
    # constant, never a user-supplied mtools device string.
    def command(tool, *args, **options):
        return subprocess.Popen(
            [tools / "mtools", "-c", tool, "-i", f"{raw.name}@@{OFFSET}", *args],
            cwd=work, env={"HOME": str(work), "TMPDIR": str(work), "LC_ALL": "en_US.UTF-8"},
            **options)

    def run(*args, stdin=subprocess.DEVNULL):
        with command(*args, stdin=stdin) as process:
            if process.wait():
                raise ValueError(f"mtools failed: {' '.join(args)}")

    run("mformat", "-F", "-H", str(START), "-h", "255", "-n", "63", "-T",
        str(sectors), "-c", str(CLUSTER // SECTOR), "-v", "WINSETUP", "::")
    for folder in folders:
        run("mmd", "::/" + folder)

    def original(path, info):
        fd = os.open(source / path, os.O_RDONLY | os.O_NOFOLLOW_ANY | os.O_NONBLOCK)
        stream = os.fdopen(fd, "rb")
        current = os.fstat(fd)
        if (not os.path.samestat(info, current) or not stat.S_ISREG(current.st_mode) or
                current.st_nlink != 1 or current.st_ctime_ns != info.st_ctime_ns or
                current.st_size != info.st_size or current.st_mtime_ns != info.st_mtime_ns):
            stream.close()
            raise ValueError(f"source changed: {path}")
        return stream

    for path, info in files.items():
        with original(path, info) as stream:
            run("mcopy", "-D", "s", "-", "::/" + path, stdin=stream)

    with raw.open("rb") as disk:
        if disk.read(SECTOR) != header or disk.seek(0, 2) != OFFSET + sectors * SECTOR:
            raise ValueError("invalid MBR or disk size")
        disk.seek(OFFSET)
        boot = disk.read(SECTOR)
        if (struct.unpack_from("<HB", boot, 11) != (SECTOR, CLUSTER // SECTOR) or
                struct.unpack_from("<II", boot, 28) != (START, sectors) or
                boot[82:90] != b"FAT32   " or boot[510:] != b"\x55\xaa"):
            raise ValueError("invalid FAT32 boot sector")

    # Read back from the completed partition, without a second extracted tree.
    for path, info in files.items():
        with original(path, info) as stream, command(
                "mcopy", "::/" + path, "-", stdout=subprocess.PIPE,
                stdin=subprocess.DEVNULL) as reader:
            while chunk := reader.stdout.read(MIB):
                if chunk != stream.read(len(chunk)):
                    raise ValueError(f"content mismatch: {path}")
            if reader.wait() or stream.read(1):
                raise ValueError(f"incomplete image file: {path}")
    return raw


def build(source, output, tools):
    external_volume()
    if not hasattr(os, "O_NOFOLLOW_ANY"):
        raise ValueError("build setup disks from a macOS checkout on an external volume")
    source, output, tools = (Path(p).absolute() for p in (source, output, tools))
    if tools != TOOLS:
        raise ValueError(f"--tools must be {TOOLS}")
    for path in (source, output):
        if ".." in path.parts or inside(path, LAB):
            raise ValueError(f"invalid setup path: {path}")
    if (not output.is_relative_to(TARGET) or inside(output, source) or
            not VOLUME.is_mount() or VOLUME.stat().st_dev == Path("/").stat().st_dev):
        raise ValueError("output must be a new external target file outside the source")
    destination = directory(output.parent)
    try:
        if not (os.fstat(destination).st_dev == TARGET.lstat().st_dev == VOLUME.stat().st_dev):
            raise ValueError("target and output must be on the external volume")
        if os.path.lexists(output):
            raise FileExistsError(f"refusing to overwrite {output}")
        folders, files = inventory(source)
        sectors = partition_size(folders, files)
        with tempfile.TemporaryDirectory(dir=TARGET, prefix="win-setup-") as tmp:
            raw = populate(Path(tmp), tools, source, folders, files, sectors)
            publish(raw, output, destination)
        return len(files), sectors
    finally:
        os.close(destination)


def publish(source, output, destination):
    # Darwin RENAME_EXCL publishes atomically without replacing a racing destination.
    rename = ctypes.CDLL(None, use_errno=True).renameatx_np
    if rename(destination, os.fsencode(source), destination, os.fsencode(output.name), 4):
        error = ctypes.get_errno()
        raise OSError(error, os.strerror(error), str(output))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="extracted Windows setup tree")
    parser.add_argument("--output", type=Path, required=True, help=f"new raw file under {TARGET}")
    parser.add_argument("--tools", type=Path, required=True, help=str(TOOLS))
    args = parser.parse_args()
    try:
        count, sectors = build(args.source, args.output, args.tools)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(f"{args.output}: {count} verified files; MBR active 0x0c FAT32, "
          f"LBA {START}, {sectors} x {SECTOR} bytes")


if __name__ == "__main__":
    main()
