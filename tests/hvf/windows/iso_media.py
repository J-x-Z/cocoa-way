"""Build an offline ARM64 Windows Setup ISO for QEMU on macOS (hdiutil + 7zz)."""

import argparse
import ctypes
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import tempfile

from setup_disk import MIB, REQUIRED, ROOTS, TARGET, VOLUME, directory, inside, publish
import lab_paths


LAB = TARGET / "winiso-lab"
DARWIN = ctypes.CDLL(None, use_errno=True)
EFI = "efi/microsoft/boot/efisys.bin"
WIM = "sources/install.wim"


def inventory(source):
    # Same allowlist as setup_disk, without the FAT32 file-size limit.
    files = {}
    seen = set()

    def visit(parent):
        fd = directory(source / parent)
        try:
            for name in sorted(os.listdir(fd)):
                lower = name.casefold()
                if (name.startswith(".") or (not parent and lower not in ROOTS)
                        or lower in {"autounattend.xml", "unattend.xml", "$oem$"}):
                    continue
                path = parent + name
                key = path.casefold()
                if lower.endswith(".esd"):
                    raise ValueError("expected install.wim or split SWMs, not ESD")
                info = os.stat(name, dir_fd=fd, follow_symlinks=False)
                if info.st_flags & stat.UF_HIDDEN:
                    continue
                if (key in seen or name.endswith((" ", "."))
                        or re.search(r'[\x00-\x1f<>:"\\|?*\[\]]', name)):
                    raise ValueError(f"ambiguous or invalid Windows name: {path}")
                seen.add(key)
                if stat.S_ISDIR(info.st_mode):
                    visit(path + "/")
                elif not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
                    raise ValueError(f"not a single-link regular file: {path}")
                elif info.st_size >= 2**32 and key != WIM:
                    raise ValueError(f"only install.wim may exceed ISO level 2: {path}")
                else:
                    files[key] = (path, info)
        finally:
            os.close(fd)

    visit("")
    parts = {key for key in files if re.fullmatch(r"sources/install[^/]*\.swm", key)}
    if (WIM in files) == bool(parts):
        raise ValueError("supply either install.wim or a single contiguous install.swm set")
    images = {f"sources/install{i if i > 1 else ''}.swm" for i in range(1, len(parts) + 1)}
    for key in REQUIRED | {EFI} | (images or {WIM}):
        if key not in files or not files[key][1].st_size:
            raise ValueError(f"missing or empty {key}")
    return files


def check_catalog(iso, boot):
    with iso.open("rb") as stream:
        stream.seek(17 * 2048)
        record = stream.read(2048)
        if not record.startswith(b"\0CD001\1EL TORITO SPECIFICATION") or len(record) != 2048:
            raise ValueError("missing El Torito descriptor")
        stream.seek(struct.unpack_from("<I", record, 71)[0] * 2048)
        entry = stream.read(64)
        if (len(entry) != 64 or entry[:2] != b"\x01\xef" or entry[30:34] != b"\x55\xaa\x88\0"
                or sum(struct.unpack_from("<16H", entry)) & 0xffff):
            raise ValueError("invalid UEFI no-emulation boot catalog")
        sectors, lba = struct.unpack_from("<HI", entry, 38)
        stream.seek(lba * 2048)
        if sectors * 512 != boot.stat().st_size or stream.read(sectors * 512) != boot.read_bytes():
            raise ValueError("El Torito image differs from efisys.bin")


def check_loader(data):
    pe = int.from_bytes(data[60:64], "little")
    if (not data.startswith(b"MZ") or pe < 64 or data[pe:pe + 6] != b"PE\0\0\x64\xaa"
            or data[pe + 24:pe + 26] != b"\x0b\x02" or data[pe + 92:pe + 94] != b"\x0a\0"):
        raise ValueError("expected an ARM64 PE32+ EFI application")


def seven_zip():
    return lab_paths.installed(lab_paths.brew(), "bin/7zz", executable=True)


def populate(work, source, files):
    binary = seven_zip()
    tree = work / "WINSETUP"
    iso = work / "setup.iso"
    boot = tree / files[EFI][0]
    size = files[EFI][1].st_size
    if size % 512 or not 2 <= size // 512 <= 65535:
        raise ValueError("invalid efisys.bin sector count")
    for path, info in files.values():
        staged = tree / path
        staged.parent.mkdir(parents=True, exist_ok=True)
        fd = os.open(source / path, os.O_RDONLY | os.O_NOFOLLOW_ANY | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as src:
            current = os.fstat(fd)
            if (not os.path.samestat(info, current) or current.st_nlink != 1
                    or not stat.S_ISREG(current.st_mode) or current.st_ctime_ns != info.st_ctime_ns
                    or current.st_size != info.st_size or current.st_mtime_ns != info.st_mtime_ns):
                raise ValueError(f"source changed: {path}")
            # Clone from the checked descriptor on APFS, copy across volumes.
            if info.st_flags or DARWIN.fclonefileat(fd, -2, os.fsencode(staged), 2):
                with staged.open("xb") as dst:
                    shutil.copyfileobj(src, dst, MIB)
            if staged.stat().st_size != info.st_size or os.fstat(fd).st_ctime_ns != info.st_ctime_ns:
                raise ValueError(f"source changed: {path}")

    # macOS protects the Library it creates under the designated home from deletion.
    env = {"HOME": str(LAB), "CFFIXED_USER_HOME": str(LAB), "TMPDIR": str(work),
           "LC_ALL": "en_US.UTF-8"}

    def seven(*args, cwd=work):
        return subprocess.check_output([binary, *args, "-mmt=1"], cwd=cwd, env=env,
                                       stdin=subprocess.DEVNULL)

    with (tree / files["efi/boot/bootaa64.efi"][0]).open("rb") as loader:
        check_loader(loader.read(65536))
    check_loader(seven("x", "-tFAT", "-so", "-ssc-", boot, "EFI/BOOT/BOOTAA64.EFI"))

    # hdiutil writes ISO level 2. Keep a large WIM only in the shared UDF view.
    hide = []
    if WIM in files and files[WIM][1].st_size >= 2**32:
        hide = ["-hide-iso", tree / files[WIM][0]]
    subprocess.run(["/usr/bin/hdiutil", "makehybrid", "-iso", "-udf", "-udf-version", "1.02",
                    "-eltorito-boot", boot, "-eltorito-platform", "239", "-no-emul-boot",
                    "-boot-load-size", str(size // 512), *hide, "-o", iso, tree],
                   check=True, cwd=work, env=env, stdin=subprocess.DEVNULL)
    iso.chmod(0o600)
    check_catalog(iso, boot)
    # Compare 7-Zip's aggregate of file hashes and relative names without mounting.
    expected = seven("h", "-scrcSHA256", "-r", "*", cwd=tree)
    actual = seven("t", "-scrcSHA256", "-tUdf", iso)
    digest = rb"^SHA256 for data and names:\s+([0-9a-fA-F-]+)$"
    match = re.search(digest, expected, re.M)
    if not match or re.findall(digest, actual, re.M) != [match[1]]:
        raise ValueError("UDF readback differs from the setup tree")
    return iso


def build(source, output):
    lab_paths.external_volume()
    if not hasattr(os, "O_NOFOLLOW_ANY"):
        raise ValueError("build setup ISOs from a macOS checkout on an external volume")
    source, output = Path(source).absolute(), Path(output).absolute()
    if (".." in source.parts or ".." in output.parts or not output.is_relative_to(LAB)
            or output.suffix.lower() != ".iso" or inside(output, source)
            or not VOLUME.is_mount() or VOLUME.stat().st_dev == Path("/").stat().st_dev):
        raise ValueError(f"expected a new .iso under {LAB} outside the source")
    destination = directory(output.parent)
    try:
        if not (os.fstat(destination).st_dev == LAB.lstat().st_dev == VOLUME.stat().st_dev):
            raise ValueError("output must be on the external volume")
        if os.path.lexists(output):
            raise FileExistsError(f"refusing to overwrite {output}")
        files = inventory(source)
        needed = sum(info.st_size + 16384 for _, info in files.values())
        if shutil.disk_usage(LAB).free < 2 * needed + 64 * MIB:
            raise ValueError("insufficient external free space for staging and ISO")
        with tempfile.TemporaryDirectory(dir=LAB, prefix="win-iso-") as tmp:
            iso = populate(Path(tmp), source, files)
            publish(iso, output, destination)
        return len(files)
    finally:
        os.close(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="stock extracted setup tree")
    parser.add_argument("--output", type=Path, required=True, help=f"new .iso under {LAB}")
    args = parser.parse_args()
    try:
        count = build(args.source, args.output)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    print(f"{args.output}: {count} verified files; ARM64 UEFI, ISO 9660 + UDF 1.02")
