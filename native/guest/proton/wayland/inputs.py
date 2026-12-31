"""Stage the offline inputs for wayland/build.py (macOS, Python 3.14+).

Supply the four original archives named in sources.json. Use the result as
--sysroot OUT/sysroot --wine-unix OUT/aarch64-unix. No package scripts run.
"""

import argparse
from contextlib import ExitStack
import ctypes
import gzip
import json
import lzma
import os
from pathlib import Path
import re
import sys
import tarfile
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from umu.build import UMU, UNIX, collect, verified
from wayland.build import HERE, PINS, ROOT, digest, put, require


ARCH = {
    "linux-headers": ("linux-api-headers-7.3-1-aarch64.pkg.tar.xz", 1521832),
    "wayland": ("wayland-1.26.0-1-aarch64.pkg.tar.xz", 143632),
    "xkbcommon": ("libxkbcommon-1.13.3-1-aarch64.pkg.tar.xz", 264388),
}
RELEASE = UMU + ".tar.gz"


def arch_member(name):
    # Never follow the .so links. Give the pinned regular library its linker name.
    if name.startswith("usr/lib/"):
        name = re.sub(r"(?<=\.so)(?:\.[0-9]+)+$", "", name)
    if name in PINS["sysroot"]:
        return name


def wine_member(name):
    if name.startswith(UNIX) and name[len(UNIX):] in PINS["unix"]:
        return name[len(UNIX):]


def inputs(args):
    release = json.loads((HERE.parent / "umu/sources.json").read_bytes())["inputs"][RELEASE]
    require(release["sha256"] == PINS["packages"][RELEASE], "UMU pin mismatch")
    arch, unix = {}, {}
    with ExitStack() as stack:
        # Authenticate all four streams before parsing any. Reuse the open
        # descriptors and check identity again before publishing any bytes.
        packages = []
        for key, (name, size) in ARCH.items():
            path = getattr(args, key.replace("-", "_")).absolute()
            pin = dict(bytes=size, sha256=PINS["packages"][name])
            packages.append(stack.enter_context(verified(path, pin)))
        umu = stack.enter_context(verified(args.umu.absolute(), release))
        for package in packages:
            with lzma.LZMAFile(package, format=lzma.FORMAT_XZ) as stream:
                collect(arch, stream, "", arch_member)
        with gzip.GzipFile(fileobj=umu) as stream:
            collect(unix, stream, UMU + "/", wine_member)

    for files, key, count in ((arch, "sysroot", 28), (unix, "unix", 2)):
        require(len(files) == count and files.keys() == PINS[key].keys(), "incomplete " + key)
        for name, data in files.items():
            require(digest(data) == PINS[key][name], "input drift: " + name)
    return {"sysroot": arch, "aarch64-unix": unix}


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for key, (name, _) in ARCH.items():
        parser.add_argument("--" + key, type=Path, required=True, help=name)
    parser.add_argument("--umu", type=Path, required=True, help=RELEASE)
    parser.add_argument("--output", type=Path, required=True, help="new directory under target/tmp")
    args = parser.parse_args()
    out = args.output.absolute()
    os.umask(0o077)
    scratch = ROOT / "target/tmp"
    if out.parent == scratch and scratch.resolve() == scratch:
        scratch.mkdir(mode=0o700, parents=True, exist_ok=True)
    require(out.parent.resolve(strict=True) == out.parent and out.parent.is_relative_to(scratch)
            and out.name not in ("", ".", "..") and not os.path.lexists(out), "unsafe or existing output")
    groups = inputs(args)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".wayland-inputs-") as tmp:
        result = Path(tmp) / "result"
        for folder, files in groups.items():
            for name, data in files.items():
                path = result / folder / name
                put(path, data)
                path.chmod(0o400)
        rename = ctypes.CDLL(None, use_errno=True).renamex_np
        rename.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
        if rename(bytes(result), bytes(out), 4):  # RENAME_EXCL
            raise OSError(ctypes.get_errno(), "exclusive input publication failed")
    print(json.dumps(dict(output=str(out), files={k: len(v) for k, v in groups.items()})))


if __name__ == "__main__":
    try:
        main()
    except (OSError, EOFError, ValueError, KeyError, tarfile.TarError, lzma.LZMAError) as exc:
        sys.exit(f"Wayland inputs failed: {exc}")
