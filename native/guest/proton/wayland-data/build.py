"""Rebuild the 335-member Wayland add-on offline (Python 3.14, zstd 1.5.7, LLVM/LLD 23.1.2).

Use original Arch Linux ARM packages and the UMU release from ../umu/sources.json.
Supply --sources containing wine/ and umu/ or both --wine-source and
--umu-source pointing at the separate source roots pinned in sources.json.
--unix is the archive driver, NOT the separate session WSI override. For a
fresh ../wayland build supply its independently approved receipt SHA-256.
That build may produce new output hashes; it does not change components.json.
No package scripts, Wine tools or guest binaries run on the build machine.
"""
import argparse
from compression import zstd
from contextlib import contextmanager
import hashlib
import io
import json
import lzma
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
PINS = json.loads((HERE / "sources.json").read_bytes())
UMU = "UMU-Proton-11.0-2e-aarch64"
XKB = "usr/share/xkeyboard-config-2/"
HEADER = "usr/include/alsa/pcm_ioplug.h"
ASOUND = "usr/lib/libasound.so.2"
PLUGIN = "usr/lib/libasound_module_pcm_cwqa.so"
UNIX = "aarch64-unix/winewayland.so"
PE = "aarch64-windows/winewayland.drv"
ARCHIVE = "wayland-umu.tar.zst"
LIST = "wayland-umu.sha256"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def sums(files):
    return "".join(f"{sha(data)}  {name}\n" for name, data in sorted(files.items())).encode("ascii")


def stamp(st):
    return st.st_dev, st.st_ino, st.st_size, st.st_ctime_ns, st.st_mtime_ns


@contextmanager
def source(path, limit):
    path = path.absolute()
    check(path.resolve(strict=True) == path, f"non-canonical source: {path.name}")
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as f:
        st = os.fstat(f.fileno())
        check(stat.S_ISREG(st.st_mode) and 0 < st.st_size <= limit, f"invalid source: {path.name}")
        yield f
        check(stamp(st) == stamp(os.fstat(f.fileno())) == stamp(path.lstat()),
              f"source changed: {path.name}")


def read(path, pin, limit=4 << 20):
    with source(path, limit) as f:
        data = f.read(limit + 1)
    check(0 < len(data) <= limit and sha(data) == pin, f"SHA-256 mismatch: {path.name}")
    return data


def member(archive, item):
    check(item.type in (tarfile.REGTYPE, tarfile.AREGTYPE) and not item.sparse
          and 0 < item.size < 4 << 20, f"invalid member: {item.name}")
    data = archive.extractfile(item).read()
    check(len(data) == item.size, f"short member: {item.name}")
    return data


def modules(path):
    pin = json.loads((HERE.parent / "umu/sources.json").read_bytes())["inputs"][UMU + ".tar.gz"]
    names = {UMU + "/files/" + ("share/default_pfx_arm64/" if n.startswith("drive_c/")
                                else "lib/wine/") + n: n for n in PINS["modules"]}
    files = {}
    with source(path, pin["bytes"]) as f:
        h, h512 = hashlib.sha256(), hashlib.sha512()
        while chunk := f.read(1 << 20):
            h.update(chunk)
            h512.update(chunk)
        check(f.tell() == pin["bytes"] and h.hexdigest() == pin["sha256"]
              and h512.hexdigest() == pin["sha512"], "wrong UMU release")
        f.seek(0)
        with tarfile.open(fileobj=f, mode="r|gz", bufsize=256 << 10, stream=True) as archive:
            for item in archive:
                name = names.get(item.name.removeprefix("./"))
                if name is not None:
                    check(name not in files, f"duplicate UMU member: {name}")
                    files[name] = member(archive, item)
    for name, pin in PINS["modules"].items():
        check(name in files and sha(files[name]) == pin, f"missing or changed UMU member: {name}")
    return files


def arch_name(package, name):
    if name == ".PKGINFO":
        return name
    if package == "xkeyboard-config":
        if name.startswith(XKB) or name == "usr/share/licenses/xkeyboard-config/COPYING":
            return name
        return None
    if package == "alsa-lib":
        if name == HEADER:
            return name
        targets = (ASOUND,)
    else:
        if name == "usr/share/licenses/libxkbcommon/LICENSE":
            return name
        targets = ("usr/lib/libxkbcommon.so.0", "usr/lib/libxkbregistry.so.0")
    for target in targets:
        if re.fullmatch(re.escape(target) + r"(?:\.\d+)*", name):
            return target


def arch(path, pin, package):
    # Bound expansion and verify the normalized inventory after alias resolution.
    decoder = lzma.LZMADecompressor(format=lzma.FORMAT_XZ, memlimit=128 << 20)
    data = decoder.decompress(read(path, pin, 8 << 20), max_length=32 << 20)
    check(decoder.eof and not decoder.unused_data, f"bad or oversized Arch package: {package}")
    files, aliases = {}, {}
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:", stream=True) as archive:
        for item in archive:
            name = arch_name(package, item.name.removeprefix("./"))
            if name is None or item.isdir():
                continue
            if item.issym():
                if name.startswith("usr/lib/"):
                    # Take the actual library above, never follow a SONAME symlink.
                    continue
                check(name in {XKB + "rules/xorg" + ext for ext in ("", ".lst", ".xml")}
                      and item.linkname == Path(name).name.replace("xorg", "base")
                      and name not in aliases and name not in files, f"bad keyboard alias: {name}")
                aliases[name] = XKB + "rules/" + item.linkname
                continue
            check(re.fullmatch(r"[-a-zA-Z0-9_+./]+", name) and name not in files and name not in aliases
                  and not {"", ".", ".."}.intersection(name.split("/")), f"bad Arch member: {name}")
            files[name] = member(archive, item)
    check(("pkgname = " + package).encode() in files.pop(".PKGINFO", b"").splitlines(),
          f"expected Arch {package}")
    for name, target in aliases.items():
        files[name] = files[target]
    if package == "xkeyboard-config":
        lock = PINS[package]
        check(len(files) == lock["members"] and sha(sums(files)) == lock["sha256sums"],
              "xkeyboard-config contents or aliases differ")
    else:
        pins = {ASOUND: PINS["alsa"][ASOUND]} if package == "alsa-lib" else PINS[package]
        for name, expected in pins.items():
            check(name in files and sha(files[name]) == expected, f"missing or changed {name}")
    return files


def pcm(work, header, lib, clang, lld):
    so = Path(PLUGIN).name
    (work / "libasound.so.2").write_bytes(lib)
    (work / "pcm_ioplug.h").write_bytes(header)
    shutil.copyfile(HERE / "pcm_guest.c", work / "pcm_guest.c")
    shutil.copyfile(HERE.parents[2] / "graphics/core/pcm.h", work / "pcm.h")
    env = dict(PATH=os.defpath, LC_ALL="C", HOME=str(work), TMPDIR=str(work),
               CLANG_MODULE_CACHE_PATH=str(work / "cache"))

    def run(tool, *args):
        path = shutil.which(str(tool))
        check(path, f"missing build tool: {tool}")
        subprocess.run([os.path.abspath(path), *args], cwd=work, env=env, stdin=subprocess.DEVNULL,
                       timeout=30, check=True)

    run(clang, "--no-default-config", "--target=aarch64-linux-gnu", "-ffreestanding",
        "-std=c11", "-fno-ident", "-fvisibility=hidden", "-fPIC", "-Os", "-Wall", "-Wextra",
        "-Werror", "-c", "pcm_guest.c", "-o", "pcm_guest.o")
    run(lld, "--threads=1", "-shared", "-z", "now", "-z", "relro", "-z", "noexecstack",
        "-soname", so, "pcm_guest.o", "libasound.so.2", "-o", so)
    # Pin the entire playback-only ELF, not just its exported entry points.
    return read(work / so, PINS["alsa"][PLUGIN])


def drivers(args):
    pin = PINS["drivers"][UNIX]
    if args.driver_receipt_sha256:
        root = HERE.parent / "wayland"
        rec = json.loads(read(args.unix.with_name("receipt.json"), args.driver_receipt_sha256, 65536))
        read(root / "build.py", rec["recipe"])
        lock = json.loads(read(root / "sources.json", rec["sources"]))
        abi = rec["abi"]
        check(rec["schema"] == 1 and rec["executed_target"] is False and lock["arm64x"] == PINS["drivers"][PE]
              and abi["edid"] == lock["edid"] and abi["views"] == 2 and abi["imports_per_view"] == 36
              and abi["user"] == 108 and abi["vulkan"] == 47 and abi["unix_entries"] == abi["wow64_entries"] == 3,
              "incompatible Wayland driver receipt")
        pin = PINS["preview"]["winewayland.so"]
    files = {UNIX: read(args.unix, pin), PE: read(args.pe, PINS["drivers"][PE])}
    if args.driver_receipt_sha256:
        expected = {Path(k).name: dict(bytes=len(v), sha256=sha(v)) for k, v in files.items()}
        check(expected == rec["drivers"] and files[UNIX][:6] == b"\x7fELF\x02\x01"
              and files[UNIX][16:20] == b"\x03\x00\xb7\x00", "incorrect Wayland driver pair")
    return files


def assemble(args, work):
    files = drivers(args)
    roots = {"wine": args.wine_source, "umu": args.umu_source,
             "protocols": args.wine_source / "dlls/winewayland.drv"}
    for name, pin in PINS["notices"].items():
        group, leaf = name.split("/", 1)
        files["notices/" + name] = read(roots[group] / leaf, pin)
    packages = PINS["packages"]
    alsa = arch(args.alsa, packages["alsa-lib-1.2.16.1-1-aarch64.pkg.tar.xz"], "alsa-lib")
    xkb = arch(args.xkbcommon, packages["libxkbcommon-1.13.3-1-aarch64.pkg.tar.xz"], "libxkbcommon")
    keyboard = arch(args.xkeyboard_config, packages["xkeyboard-config-2.49-1-any.pkg.tar.xz"], "xkeyboard-config")
    check(HEADER in alsa, f"missing Arch header: {HEADER}")
    files[PLUGIN] = pcm(work, alsa.pop(HEADER), alsa[ASOUND], args.clang, args.lld)
    for group in (alsa, xkb, keyboard, modules(args.umu)):
        check(not files.keys() & group.keys(), "overlapping add-on files")
        files.update(group)
    check(len(files) == 335 and sum(map(len, files.values())) < 20 << 20, "invalid add-on inventory")
    return files


def verify_outputs(outputs, pins):
    for name in (LIST, ARCHIVE):
        data = outputs[name]
        digest = sha(data)
        check([len(data), digest] == pins[name],
              f"unexpected {name}: {digest} (libzstd {zstd.zstd_version})")


def pack(files):
    check(len(files) == 335 and UNIX in files, "missing add-on members")
    pins = PINS["preview"]
    if sha(files[UNIX]) == PINS["drivers"][UNIX]:
        pins = json.loads((HERE.parent / "components.json").read_bytes())["session"]
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w:zst", format=tarfile.USTAR_FORMAT) as archive:
        for name, data in sorted(files.items()):
            entry = tarfile.TarInfo(name)
            entry.mode, entry.size = 0o644, len(data)
            archive.addfile(entry, io.BytesIO(data))
    outputs = {LIST: sums(files), ARCHIVE: out.getvalue()}
    verify_outputs(outputs, pins)
    return outputs


def build(args):
    out = args.output.absolute()
    st = out.lstat()
    check(out.resolve(strict=True) == out and stat.S_ISDIR(st.st_mode)
          and st.st_uid == os.geteuid() and stat.S_IMODE(st.st_mode) == 0o700,
          "expected a private 0700 output directory")
    check(not any(os.path.lexists(out / name) for name in (LIST, ARCHIVE)), "output already exists")
    with tempfile.TemporaryDirectory(dir=args.work or out, prefix=".wayland-") as tmp:
        work = Path(tmp)
        outputs = pack(assemble(args, work))
        for name, data in outputs.items():
            (work / name).write_bytes(data)
            (work / name).chmod(0o400)
        # Never replace a component. Make the archive available last.
        os.link(work / LIST, out / LIST)
        try:
            os.link(work / ARCHIVE, out / ARCHIVE)
        except OSError:
            if (work / LIST).samefile(out / LIST):
                (out / LIST).unlink()
            raise
    return {name: [len(data), sha(data)] for name, data in outputs.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    roots = parser.add_mutually_exclusive_group(required=True)
    roots.add_argument("--sources", type=Path, help="source tree containing wine/ and umu/")
    roots.add_argument("--wine-source", type=Path, help="Valve Wine source root (requires --umu-source)")
    parser.add_argument("--umu-source", type=Path, help="UMU source root (requires --wine-source)")
    for name, hint in (
        ("umu", UMU + ".tar.gz"),
        ("alsa", "Arch ARM alsa-lib-1.2.16.1-1 package"),
        ("xkbcommon", "Arch ARM libxkbcommon-1.13.3-1 package"),
        ("xkeyboard-config", "Arch ARM xkeyboard-config-2.49-1 package"),
        ("unix", "compiled AArch64 winewayland.so for the archive"),
        ("pe", "compiled ARM64X winewayland.drv"),
        ("output", "existing private 0700 directory"),
    ):
        parser.add_argument("--" + name, type=Path, required=True, help=hint)
    parser.add_argument("--work", type=Path, help="scratch parent on the same filesystem as --output")
    parser.add_argument("--driver-receipt-sha256", help="approved ../wayland receipt.json SHA-256 next to --unix")
    parser.add_argument("--clang", default="clang")
    parser.add_argument("--lld", default="ld.lld")
    args = parser.parse_args()
    if (args.wine_source is None) != (args.umu_source is None):
        parser.error("use --sources alone or supply both --wine-source and --umu-source")
    if args.sources is not None:
        args.wine_source = args.sources / "wine"
        args.umu_source = args.sources / "umu"
    print(json.dumps(build(args), sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, EOFError, lzma.LZMAError, tarfile.TarError,
            subprocess.SubprocessError, zstd.ZstdError) as error:
        raise SystemExit(f"Wayland add-on build failed: {error}") from None
