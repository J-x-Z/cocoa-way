"""Rebuild the optional Wine i386 files for the ARM64 Proton prefix offline.

Paths are relative to kit/. The prefix assembler supplies Wine's module
links and reuses system32/*.nls and i386-windows/comctl32.dll. The x86
WinSxS common-controls image stays at its own path. No DXVK or registry
files are included.
"""
import argparse
from contextlib import ExitStack
import gzip
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import re
import secrets
import stat
import sys
import tarfile


SOURCE_URL = ("https://github.com/Open-Wine-Components/umu-proton/releases/download/"
              "UMU-Proton-11.0-2e/UMU-Proton-11.0-2e-aarch64.tar.gz")
NAME = "wow64.tar.gz"
SIZE = 66995450
SHA256 = "de77d81ae14eabd0b73709760211365144beac508460adb49e53d7e95434eeb4"
UMU = "UMU-Proton-11.0-2e-aarch64"
SOURCE_SIZE = 592003589
SOURCE_SHA256 = "ba50374a2c0a6898074e1481f51802e2cfb3b617d1a9c40fe8a56dfc88da690e"
I386 = "files/lib/wine/i386-windows/"
WINDOWS = "files/share/default_pfx_arm64/drive_c/windows/"
SYSWOW64 = WINDOWS + "syswow64/"
WINSXS = WINDOWS + "winsxs/"

# Wine's own PE32 modules, not the DLLs in files/lib/wine/dxvk/.
PINS = {
    "comctl32.dll": (1404928, "b65961e3359a444c8e8781217f7c2a424aad4b6922d4657a6542d003e88328cd"),
    "d3d11.dll": (712704, "26bc203de88cbbe065f3f3f20d5170a12936659541215b4d5deccd68c1101834"),
    "dxgi.dll": (409600, "813cc2968b453b032c059b1846adb75d133d5f0802d6527d8dfc64f761bdd39c"),
    "kernel32.dll": (602112, "815e2cd2714d9b62cdb30608aa86a12bbba6a14d81a79c02c01079ee3a31d46e"),
    "kernelbase.dll": (3055616, "9357ad39901ab94ce423d1f5d480979e11cba7e3ab3964c64ad54fde4e975c32"),
    "msi.dll": (1531904, "72f697cdad7ace7d8ad644ddeebae264df1227a22e5d52130850f15cc2c6c367"),
    "msiexec.exe": (106496, "59255328658829efcece1f38f19c7fa490b285eba46f024a8d23962525431c21"),
    "ntdll.dll": (909312, "710676dfedf0f342c0d9afdb9b5c572f8faab7119175561d9b76b239caadeb95"),
    "setupapi.dll": (741376, "dbc694d9f9ab9f70ad27564a17a5a6e20292cb2c39172f468c4194bbc4552b17"),
    "user32.dll": (2191360, "f7cbf4c71f57022c1a19f9b7db65a31992eccb8de5ea3e6b690c173b908a364d"),
    "vulkan-1.dll": (49152, "6da7a340b82831d9c6f7854cbbb6fd4ee8faabbba400456f34f5da377a016691"),
    "win32u.dll": (368640, "822930e0beb0542a75ea3dd7656bcd524e48476c1db1639a65ad2b34c9b8913d"),
    "winevulkan.dll": (339968, "412a97fbc91bf6404c1719af0256c8360e9b9150d0b94864c1b40ad0f7cf0fe7"),
}
_COUNTS = {I386: (831, 219680768), SYSWOW64: (63, 2545869), WINSXS: (11, 1638861)}


def _group(name):
    if name.startswith(I386):
        return I386
    if name.startswith(SYSWOW64) and not name.endswith(".nls") and name != SYSWOW64 + "comctl32.dll":
        return SYSWOW64
    if name.startswith((WINSXS + "x86_", WINSXS + "manifests/x86_")):
        return WINSXS
    return None


def _check_pe(leaf, data):
    offset = int.from_bytes(data[60:64], "little")
    if not (data[:2] == b"MZ" and 64 <= offset <= len(data) - 26
            and data[offset:offset + 6] == b"PE\0\0\x4c\x01"
            and data[offset + 24:offset + 26] == b"\x0b\x01"):
        raise ValueError("expected i386 Wine PE32: " + leaf)
    if leaf in PINS and (len(data), sha256(data).hexdigest()) != PINS[leaf]:
        raise ValueError("unexpected i386 Wine module: " + leaf)


def _select(source):
    files, seen = {}, set()
    remaining = dict(_COUNTS)
    root = UMU + "/"
    with gzip.GzipFile(fileobj=source, mode="rb") as raw, \
            tarfile.open(fileobj=raw, mode="r|", bufsize=128 << 10) as archive:
        for item in archive:
            if item.type not in (tarfile.REGTYPE, tarfile.AREGTYPE) or not item.name.startswith(root):
                continue
            name = item.name[len(root):]
            group = _group(name)
            if not group:
                continue
            count, size = remaining[group]
            if (not count or not 0 < item.size <= min(size, 12 << 20)
                    or name.lower() in seen or item.sparse is not None
                    or not re.fullmatch(r"(?:[A-Za-z0-9_+-][A-Za-z0-9_.+-]*/)*[A-Za-z0-9_+-][A-Za-z0-9_.+-]*", name)):
                raise ValueError("invalid Wine archive member")
            data = archive.extractfile(item).read()
            if len(data) != item.size:
                raise ValueError("short Wine member")
            if group == I386:
                _check_pe(name[len(I386):], data)
            seen.add(name.lower())
            files[name] = data
            remaining[group] = count - 1, size - len(data)
    if any(value != (0, 0) for value in remaining.values()) or not all(I386 + k in files for k in PINS):
        raise ValueError("incomplete i386 Wine payload")
    return files


def _stamp(info):
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def build(path: Path) -> bytes:
    """Verify the complete local release before parsing it. Never extract to disk."""
    if not path.is_absolute() or path.name != UMU + ".tar.gz" or path.resolve(strict=True) != path:
        raise ValueError("expected the absolute path to the original ARM64 UMU archive")
    flags = os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(path, flags), "rb") as source:
        info = os.fstat(source.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size != SOURCE_SIZE:
            raise ValueError("unexpected UMU archive type or size")
        digest = sha256()
        while chunk := source.read(1 << 20):
            digest.update(chunk)
        if digest.hexdigest() != SOURCE_SHA256:
            raise ValueError("unexpected UMU archive digest")
        source.seek(0)
        files = _select(source)
        if _stamp(os.fstat(source.fileno())) != _stamp(info) or _stamp(path.lstat()) != _stamp(info):
            raise ValueError("UMU archive changed while reading")

    # Rebuild headers from scratch: no source paths, owners, times or PAX metadata.
    out = io.BytesIO()
    with gzip.GzipFile(filename="", fileobj=out, mode="wb", compresslevel=9, mtime=0) as compressed, \
            tarfile.open(fileobj=compressed, mode="w|", format=tarfile.USTAR_FORMAT) as archive:
        for name in sorted(files):
            data = files.pop(name)
            member = tarfile.TarInfo(name)
            member.size = len(data)
            member.mode = 0o444
            member.mtime = 0
            archive.addfile(member, io.BytesIO(data))
    data = out.getvalue()
    if len(data) != SIZE or sha256(data).hexdigest() != SHA256:
        raise ValueError("WoW64 archive differs from the pinned build")
    return data


def _directory(stack, name, parent=None):
    fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)
    stack.callback(os.close, fd)
    info = os.fstat(fd)
    if info.st_uid != os.geteuid() or info.st_mode & 0o022:
        raise ValueError("unsafe output directory")
    return fd


def _publish(directory, data):
    # A same-directory hard link publishes only a complete file, never replacing
    # an existing name even if another builder finishes while we are packing.
    tmp = ".wow64-" + secrets.token_hex(16)
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600,
                 dir_fd=directory)
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(data)
            f.flush()
            os.fchmod(f.fileno(), 0o400)
            os.fsync(f.fileno())
        os.link(tmp, NAME, src_dir_fd=directory, dst_dir_fd=directory, follow_symlinks=False)
    finally:
        os.unlink(tmp, dir_fd=directory)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--source", required=True, type=Path, help=UMU + ".tar.gz (local release)")
    parser.add_argument("--output", required=True, type=Path, help="new in-project file named " + NAME)
    args = parser.parse_args()
    here = Path(__file__).resolve().parent
    component = json.loads((here / "components.json").read_bytes())["wow64"][NAME]
    if component != [SIZE, SHA256]:
        raise ValueError("unexpected WoW64 component pin")

    root = here.parents[2]
    out = args.output.absolute()
    if (out.name != NAME or not out.is_relative_to(root)
            or any(p.casefold() in ("..", ".git") for p in out.parts)):
        raise ValueError("expected an in-project output path ending in " + NAME)
    # Pin each directory through publication. Only the last directory may be new.
    parts = out.parent.relative_to(root).parts
    with ExitStack() as stack:
        directory = _directory(stack, root)
        created = None
        try:
            for i, part in enumerate(parts):
                try:
                    directory = _directory(stack, part, directory)
                except FileNotFoundError:
                    if i != len(parts) - 1:
                        raise
                    os.mkdir(part, 0o700, dir_fd=directory)
                    created = directory
                    directory = _directory(stack, part, directory)
            try:
                os.stat(NAME, dir_fd=directory, follow_symlinks=False)
            except FileNotFoundError:
                pass
            else:
                raise FileExistsError("output already exists: " + NAME)
            _publish(directory, build(args.source.absolute()))
        except BaseException:
            if created is not None:
                os.rmdir(parts[-1], dir_fd=created)
            raise
    print(json.dumps(dict(file=NAME, bytes=SIZE, sha256=SHA256, source=SOURCE_URL)))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, EOFError, tarfile.TarError) as exc:
        sys.exit(f"WoW64 build failed: {exc}")
