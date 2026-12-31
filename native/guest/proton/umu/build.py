"""Offline ARM64 UMU 11 kit. Python 3.14+ (stdlib with compression.zstd).

Use --inputs for files named by sources.json, or map original local files
individually with --input. --output is a private directory.
Nothing from the inputs is executed or extracted onto the build filesystem.
"""
import argparse
from compression import zstd
from contextlib import contextmanager
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import secrets
import stat
import struct
import tarfile


NAME = "cw-proton-aarch64.tar.zst"
UMU = "UMU-Proton-11.0-2e-aarch64"
PFX = "files/share/default_pfx_arm64/"
WIN = "files/lib/wine/aarch64-windows/"
UNIX = "files/lib/wine/aarch64-unix/"
INF = "files/share/wine/wine.inf"
DXVK = "dxvk-wine64.deb"
DLLS = {
    "d3d11.dll": "eda4d175dfdc5822380f1339b69894980c973539c50ade87a85082d412025636",
    "dxgi.dll": "c971b1435e74d3a871dec12e08d6650ad67b209f72c48f731a960a40f11ebd92",
}

# Include dynamically loaded services and delayed imports. Input, audio and
# Wayland drivers belong to the separate guest add-on, never the base kit.
WINDOWS = set("""
actxprxy.dll advapi32.dll advpack.dll apisetschema.dll avrt.dll bcrypt.dll bcryptprimitives.dll
cabinet.dll cfgmgr32.dll cmd.exe combase.dll comctl32.dll comdlg32.dll coml2.dll compstui.dll
conhost.exe crypt32.dll cryptbase.dll cryptnet.dll cryptsp.dll cryptui.dll d2d1.dll
d3d10_1.dll d3d10core.dll d3d11.dll d3dcompiler_47.dll dbghelp.dll dcomp.dll dhcpcsvc.dll dinput.dll
dinput8.dll dnsapi.dll dwmapi.dll dwrite.dll dxcore.dll dxgi.dll explorer.exe gdi32.dll
gdiplus.dll glu32.dll hid.dll hidclass.sys hidparse.sys hnetcfg.dll imagehlp.dll imm32.dll
iphlpapi.dll jsproxy.dll kerberos.dll kernel32.dll kernelbase.dll libarm64ecfex.dll
libwow64fex.dll localspl.dll mlang.dll mmdevapi.dll mountmgr.sys mpr.dll msacm32.dll
msasn1.dll msctf.dll msimg32.dll msv1_0.dll msvcp140.dll msvcp_win.dll msvcrt.dll mswsock.dll
ndis.sys netapi32.dll netprofm.dll netutils.dll newdev.dll nsi.dll nsiproxy.sys ntdll.dll
ntoskrnl.exe ole32.dll oleacc.dll oleaut32.dll olepro32.dll opengl32.dll plugplay.exe
powrprof.dll profapi.dll propsys.dll reg.exe regsvr32.exe rpcrt4.dll rpcss.exe rsaenh.dll
rundll32.exe samlib.dll sechost.dll secur32.dll services.exe setupapi.dll shcore.dll
shdocvw.dll shell32.dll shfolder.dll shlwapi.dll spoolss.dll spoolsv.exe start.exe stdole2.tlb
stdole32.tlb svchost.exe ucrtbase.dll uiautomationcore.dll url.dll urlmon.dll user32.dll userenv.dll uxtheme.dll
vcruntime140.dll version.dll vulkan-1.dll wbemprox.dll wevtsvc.dll win32u.dll
windows.storage.dll windowscodecs.dll wineboot.exe winebus.sys wined3d.dll winedevice.exe
winevulkan.dll winhttp.dll wininet.dll winmm.dll winspool.drv winsta.dll wintrust.dll
winusb.dll wldap32.dll wow64.dll wow64win.dll ws2_32.dll wsock32.dll wtsapi32.dll xmllite.dll xtajit64.dll
""".split())
SO = set("""
wine wine-preloader ntdll.so win32u.so mountmgr.so nsiproxy.so bcrypt.so
ws2_32.so crypt32.so dnsapi.so secur32.so msv1_0.so netapi32.so winevulkan.so
kerberos.so dwrite.so opengl32.so libarm64ecfex.so libwow64fex.so
""".split())
FIXED = {"LICENSE", "LICENSE.OFL", "PATENTS.AV1", "version", INF,
         "files/lib/wine/dxvk/version", "files/share/fex-emu/Config.json",
         "files/bin-arm64/wine", "files/bin-arm64/wineserver"}
REGISTRY = {"system.reg", "user.reg", "userdef.reg", ".update-timestamp"}
LIBS = ("libfontconfig.so.1", "libfreetype.so.6", "libpng16.so.16", "libunwind.so.8")
DYNLOAD = {"_ctypes", "_json", "resource", "_bz2", "_lzma", "mmap", "termios", "_decimal"}


def check(ok, message):
    if not ok:
        raise ValueError(message)


def stamp(st):
    return st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns


@contextmanager
def verified(path, pin, *, seen=None):
    check(path.resolve(strict=True) == path, f"non-canonical input: {path.name}")
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as f:
        st = os.fstat(f.fileno())
        check(stat.S_ISREG(st.st_mode) and st.st_size == pin["bytes"], f"bad input: {path.name}")
        if seen is not None:
            identity = st.st_dev, st.st_ino
            check(identity not in seen, f"reused source file: {path.name}")
            seen.add(identity)
        hashes = {k: hashlib.new(k) for k in ("sha256", "sha512") if k in pin}
        while chunk := f.read(1 << 20):
            for h in hashes.values():
                h.update(chunk)
        check("sha256" in hashes and all(h.hexdigest() == pin[k] for k, h in hashes.items()),
              f"digest mismatch: {path.name}")
        f.seek(0)
        yield f
        check(stamp(st) == stamp(os.fstat(f.fileno())) == stamp(path.lstat()),
              f"input changed: {path.name}")


def collect(files, stream, root, select):
    size = sum(map(len, files.values()))
    with tarfile.open(fileobj=stream, mode="r|", bufsize=256 << 10, stream=True) as archive:
        for m in archive:
            # Wine's template contains upstream symlinks; the guest constructs
            # its own links. Only regular file contents can enter this kit.
            if m.type not in (tarfile.REGTYPE, tarfile.AREGTYPE):
                continue
            name = m.name.removeprefix("./")
            check(name.startswith(root) and not m.sparse and "\\" not in name
                  and not {"", ".", ".."}.intersection(name.split("/")), "unsafe member")
            dst = select(name[len(root):])
            if dst is None:
                continue
            size += m.size
            check(dst not in files and 0 <= m.size < 32 << 20 and size < 448 << 20
                  and re.fullmatch(r"[ -~]+", dst), f"duplicate or invalid member: {dst}")
            data = archive.extractfile(m).read()
            check(len(data) == m.size, f"truncated member: {dst}")
            files[dst] = data


def runtime(name):
    if name.startswith(PFX):
        rel = name[len(PFX):]
        if (rel in REGISTRY or rel.startswith("drive_c/windows/globalization/")
                or (rel.startswith("drive_c/windows/winsxs/") and "/x86_" not in rel)
                or (rel.startswith("drive_c/windows/system32/") and rel.count("/") == 3)):
            return name
    elif name.startswith(WIN) and name[len(WIN):] in WINDOWS:
        return name
    elif name.startswith(UNIX) and name[len(UNIX):] in SO:
        return name
    elif name in FIXED or name.startswith(("files/share/wine/nls/", "files/share/wine/fonts/")):
        return name
    elif name.startswith("files/lib/wine/dxvk/aarch64-windows/") and name.split("/")[-1] in DLLS:
        return "dxvk-proton/" + name.split("/")[-1]


def deb_data(blob):
    # The pinned Ubuntu archives use the three standard short ar members.
    check(blob.startswith(b"!<arch>\n"), "not a Debian package")
    pos = 8
    for label in (b"debian-binary", b"control.tar.zst", b"data.tar.zst"):
        hdr = blob[pos:pos + 60]
        check(hdr[:16].rstrip(b" /") == label and hdr[58:] == b"\x60\n", "bad deb ar header")
        pos += 60
        size = int(hdr[48:58])
        check(0 < size <= len(blob) - pos, "bad deb size")
        data = blob[pos:pos + size]
        pos += size + size % 2
        if label == b"debian-binary":
            check(data == b"2.0\n", "unknown deb version")
    check(pos == len(blob), "trailing deb data")
    return zstd.ZstdFile(io.BytesIO(data), "rb")


def support(pkg, name):
    if name == f"usr/share/doc/{pkg}/copyright":
        return "notices/" + pkg
    if pkg == "dxvk-wine64":
        for dll in DLLS:
            if name == "usr/lib/dxvk/wine64/" + dll + ".so":
                return "dxvk26/" + dll
        return None
    path = name.removeprefix("usr/")
    if path == "bin/python3.12" or (path.startswith("lib/python3.12/") and
            (path.endswith(".py") or ("/lib-dynload/" in path
             and path.rsplit("/", 1)[1].split(".")[0] in DYNLOAD))):
        return "python/" + path
    for lib in LIBS:
        if path.startswith("lib/aarch64-linux-gnu/" + lib + "."):
            return "arm-libs/" + lib


def pe(data, name, expected):
    def u32(i):
        return struct.unpack_from("<I", data, i)[0]

    h = u32(60)
    check(data[:2] == b"MZ" and data[h:h+4] == b"PE\0\0"
          and data[h+24:h+26] == b"\x0b\x02", "not PE32+: " + name)
    machine, count = struct.unpack_from("<HH", data, h+4)
    table = h + 24 + struct.unpack_from("<H", data, h+20)[0]
    sections = [struct.unpack_from("<III", data, table + 40*i + 12) for i in range(count)]

    def offset(rva):
        for base, size, start in sections:
            if base <= rva < base + size:
                return start + rva - base
        raise ValueError("unmapped PE address: " + name)

    def directory(index):
        return u32(h+136 + index*8) if index < u32(h+132) else 0

    if expected:
        # ARM64EC and plain amd64 have the same COFF machine number.
        hybrid = False
        if directory(10):
            config = offset(directory(10))
            if u32(config) >= 208:
                ptr = struct.unpack_from("<Q", data, config+200)[0]
                base = struct.unpack_from("<Q", data, h+48)[0]
                hybrid = bool(ptr and u32(offset(ptr - base)))
        check((machine, hybrid) == expected, "wrong PE ABI: " + name)
    for index, stride, field in ((1, 20, 12), (13, 32, 4)):
        if directory(index):
            pos = offset(directory(index)) + field
            while u32(pos):
                start = offset(u32(pos))
                yield data[start:data.index(b"\0", start)].decode("ascii").lower()
                pos += stride


# Libraries provided by the guest root image, not taken from the build host.
GUEST_LIBS = set("""
libc.so.6 libgcc_s.so.1 libstdc++.so.6 libm.so.6 libresolv.so.2 libexpat.so.1
libz.so.1 libffi.so.8 libbz2.so.1.0 liblzma.so.5 libbrotlidec.so.1 libbrotlicommon.so.1
libuuid.so.1 libssl.so.3 libcrypto.so.3 libdl.so.2 libpthread.so.0 ld-linux-aarch64.so.1
libvulkan.so.1
""".split())


def elf(data, name):
    check(data[4:6] == b"\2\1" and data[18:20] == b"\xb7\0", "not AArch64 ELF: " + name)
    table = struct.unpack_from("<Q", data, 32)[0]
    size, count = struct.unpack_from("<HH", data, 54)
    loads, needed = [], []
    strings = None
    for i in range(count):
        kind, _, start, addr, _, length = struct.unpack_from("<IIQQQQ", data, table+i*size)
        if kind == 1:  # PT_LOAD
            loads.append((addr, length, start))
        elif kind == 3:
            check(data[start:start+length] == b"/lib/ld-linux-aarch64.so.1\0", "loader: " + name)
        elif kind == 2:  # PT_DYNAMIC
            for tag, value in struct.iter_unpack("<QQ", memoryview(data)[start:start+length]):
                if tag == 0:
                    break
                if tag == 1:
                    needed.append(value)
                if tag == 5:
                    strings = value
    if needed:
        check(strings is not None, "missing ELF string table: " + name)
        for addr, length, start in loads:
            if addr <= strings < addr + length:
                for value in needed:
                    at = start + strings - addr + value
                    yield data[at:data.index(b"\0", at, start+length)].decode("ascii")
                return
        raise ValueError("unmapped ELF string table: " + name)


def inspect(files):
    expected = {WIN + "ntdll.dll": (0xaa64, True), WIN + "kernel32.dll": (0xaa64, True),
                WIN + "libarm64ecfex.dll": (0x8664, True)}
    for dll in DLLS:
        expected["dxvk-proton/" + dll] = (0x8664, True)
        expected["dxvk26/" + dll] = (0x8664, False)
    system = PFX + "drive_c/windows/system32/"
    libs = GUEST_LIBS | {n.split("/")[-1] for n, d in files.items() if d.startswith(b"\x7fELF")}
    for name, data in files.items():
        if name in expected or (name.startswith((WIN, system))
                                and name.endswith((".dll", ".exe", ".sys", ".drv"))):
            for dll in pe(data, name, expected.get(name)):
                check(dll.startswith(("api-ms-", "ext-ms-")) or WIN + dll in files
                      or system + dll in files, f"{name}: missing PE import {dll}")
        elif data.startswith(b"\x7fELF"):
            for lib in elf(data, name):
                check(lib in libs, f"{name}: missing guest library {lib}")


def input_paths(pins, inputs, dxvk, mappings):
    expected = {"COPYING.LIB", "LICENSE.DXVK", "LICENSE.FEX", "LICENSE.proton",
                "filelock.py", "proton", UMU + ".tar.gz", UMU + ".sha512sum", DXVK,
                "libfontconfig1.deb", "libfreetype6.deb", "libpng16-16t64.deb", "libunwind8.deb",
                "libpython3.12-minimal.deb", "python3.12-minimal.deb", "libpython3.12-stdlib.deb"}
    check(pins.keys() == expected, "wrong source list")
    # Only change where bytes are read. The original manifest is packed verbatim
    # in canonical form and remains the sole authority for names and digests.
    paths = {}
    if dxvk is not None:
        mappings = (*mappings, f"{DXVK}={dxvk}")
    for item in mappings:
        name, sep, path = item.partition("=")
        check(name and sep and path, "expected --input LOGICAL=PATH")
        check(name in pins, f"unknown input name: {name}")
        check(name not in paths, f"duplicate input mapping: {name}")
        paths[name] = Path(path).absolute()
    for name in pins:
        if name not in paths:
            check(inputs is not None, f"missing input: {name} (use --inputs or --input)")
            paths[name] = inputs / name
    check(len(set(paths.values())) == len(paths), "multiple inputs use the same path")
    return paths


def base_files(paths, manifest, seen):
    files = {"sources.json": (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode()}
    pins = manifest["inputs"]
    for name, pin in pins.items():
        if name == DXVK:
            continue
        with verified(paths[name], pin, seen=seen) as f:
            if name == UMU + ".tar.gz":
                before = len(files), sum(map(len, files.values()))
                with gzip.GzipFile(fileobj=f, mode="rb") as source:
                    collect(files, source, UMU + "/", runtime)
                check((len(files) - before[0], sum(map(len, files.values())) - before[1])
                      == (398, 223116802) and sum(n.startswith(PFX) for n in files) == 94,
                      "unexpected ARM64 release subset")
            elif name == UMU + ".sha512sum":
                check(f.read().split() == [pins[UMU + ".tar.gz"]["sha512"].encode(),
                                           (UMU + ".tar.gz").encode()], "bad upstream SHA512")
            elif name.endswith(".deb"):
                with deb_data(f.read()) as source:
                    collect(files, source, "", lambda n: support(name[:-4], n))
            else:
                files[name] = f.read()
    required = (FIXED | {PFX + n for n in REGISTRY} | {WIN + n for n in WINDOWS}
                | {UNIX + n for n in SO} | {"arm-libs/" + n for n in LIBS}
                | {"dxvk-proton/" + n for n in DLLS}
                | {"python/bin/python3.12", "proton", "filelock.py", "COPYING.LIB",
                   "LICENSE.proton", "LICENSE.FEX", "LICENSE.DXVK"})
    check(not required - files.keys(), f"missing files: {sorted(required - files.keys())}")
    check(files["version"].split()[-1] == b"UMU-Proton-11.0-2e", "wrong UMU release")
    for name in (INF, PFX + "system.reg"):
        check(b"libarm64ecfex.dll" in files[name], "missing FEX registration: " + name)
    return files


def assemble(inputs, dxvk=None, *, mappings=()):
    manifest = json.loads(Path(__file__).with_name("sources.json").read_bytes())
    paths = input_paths(manifest["inputs"], inputs, dxvk, mappings)
    seen = set()
    # Non-hybrid DXVK 2.6 is a separate dependency of the x64 guest entry.
    # UMU's own ARM64EC DXVK cannot substitute for either of these files.
    files = {}
    with verified(paths[DXVK], manifest["inputs"][DXVK], seen=seen) as f, deb_data(f.read()) as source:
        collect(files, source, "", lambda n: support("dxvk-wine64", n))
    check(hashlib.sha256(files["notices/dxvk-wine64"]).hexdigest() ==
          "026f6384c140a69eddbdb0e16e8a9913e9fa705628389ef1735fba89bb2fc2a5",
          "wrong DXVK copyright")
    for dll, pin in DLLS.items():
        check(hashlib.sha256(files["dxvk26/" + dll]).hexdigest() == pin, "wrong DXVK " + dll)
    files.update(base_files(paths, manifest, seen))
    inspect(files)
    return files


def pack(files, output):
    check(not any(n == "app" or n.startswith("app/") for n in files), "nonempty app")
    sums = "".join(
        f"{hashlib.sha256(files[n]).hexdigest()}  {n}\n" for n in sorted(files)
    ).encode("ascii")
    files = {**files, "SHA256SUMS": sums}
    check(sum(map(len, files.values())) < 448 << 20, "unpacked kit too large")
    # Wine compares these times before deciding whether to run wineboot.
    stamp = int(files[PFX + ".update-timestamp"].strip())
    executables = {"python/bin/python3.12", "proton", "files/bin-arm64/wine",
                   "files/bin-arm64/wineserver", UNIX + "wine", UNIX + "wine-preloader"}
    options = {zstd.CompressionParameter.compression_level: 6,
               zstd.CompressionParameter.checksum_flag: 1, zstd.CompressionParameter.nb_workers: 0}
    with zstd.ZstdFile(output, "wb", options=options) as compressed, \
            tarfile.open(fileobj=compressed, mode="w|", format=tarfile.PAX_FORMAT) as archive:
        for name in sorted([*files, "app/"]):
            member = tarfile.TarInfo("kit/" + name)
            if name == "app/":
                member.type = tarfile.DIRTYPE
                member.mode = 0o700
                archive.addfile(member)
                continue
            data = files[name]
            member.mode = 0o755 if name in executables else 0o644
            member.size = len(data)
            member.mtime = stamp if name == INF else 0
            archive.addfile(member, io.BytesIO(data))


def publish(directory, files):
    tmp = ".umu-" + secrets.token_hex(16)
    fd = os.open(tmp, os.O_RDWR | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600, dir_fd=directory)
    try:
        with os.fdopen(fd, "w+b") as output:
            pack(files, output)
            size = output.tell()
            check(0 < size < 160 << 20, "invalid packed kit size")
            output.seek(0)
            digest = hashlib.file_digest(output, "sha256").hexdigest()
            pins = json.loads((Path(__file__).resolve().parent.parent / "components.json").read_bytes())
            check([size, digest] == pins["assets"]["runtime/guest-inputs/Ready/" + NAME],
                  "packed UMU kit does not match components.json")
            os.fchmod(fd, 0o400)
            os.fsync(fd)
        os.link(tmp, NAME, src_dir_fd=directory, dst_dir_fd=directory, follow_symlinks=False)
        return size, digest
    finally:
        os.unlink(tmp, dir_fd=directory)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False,
                                     epilog="Example: --inputs raw --input LICENSE.FEX=fex/LICENSE "
                                            "--input LICENSE.DXVK=dxvk/LICENSE --output out")
    parser.add_argument("--inputs", type=Path, action="append", default=[], metavar="DIR",
                        help="directory for unmapped inputs (omit only if all are mapped)")
    parser.add_argument("--input", action="append", default=[], metavar="LOGICAL=PATH",
                        help="map one sources.json input to a local file; repeat for different names")
    parser.add_argument("--dxvk", action="append", default=[], metavar="PATH",
                        help="alias for --input dxvk-wine64.deb=PATH (original Ubuntu amd64 deb)")
    parser.add_argument("--output", type=Path, required=True, help="existing private 0700 directory")
    args = parser.parse_args()
    check(len(args.inputs) <= 1 and len(args.dxvk) <= 1, "use --inputs and --dxvk at most once each")
    inputs = args.inputs[0].absolute() if args.inputs else None
    out = args.output.absolute()
    check(out.resolve(strict=True) == out, "non-canonical output directory")
    directory = os.open(out, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        st = os.fstat(directory)
        check(st.st_uid == os.geteuid() and stat.S_IMODE(st.st_mode) == 0o700,
              "expected private 0700 output directory")
        check(not os.path.lexists(out / NAME), "output already exists")
        files = assemble(inputs, args.dxvk[0] if args.dxvk else None, mappings=args.input)
        size, digest = publish(directory, files)
        print(f"{NAME} {size} {digest}")
    finally:
        os.close(directory)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, EOFError, struct.error, tarfile.TarError,
            zstd.ZstdError) as error:
        raise SystemExit(f"UMU build failed: {error}") from None
