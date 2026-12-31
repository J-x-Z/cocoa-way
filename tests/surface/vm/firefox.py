"""Offline arm64 Firefox ESR runtime. The guest supplies uid 65534 and Wayland."""
from pathlib import Path
import runpy
import stat
import tempfile

HERE = Path(__file__).resolve().parent
GTK = runpy.run_path(str(HERE / "gtk.py"))
TERMINAL = GTK["TERMINAL"]
QT_PACKAGES = runpy.run_path(str(HERE / "qt_packages.py"))["PACKAGES"]
PINS = runpy.run_path(str(HERE / "firefox_packages.py"))
CACHE = GTK["CACHE"].with_name("firefox-debs")
APP = PINS["APP"]
COMMAND = "/" + APP + "/firefox-esr"
ENV = {
    **GTK["ENV"],
    "LD_LIBRARY_PATH": "/" + APP + ":/lib", "TMPDIR": "/tmp",
    "USER": "nobody", "LOGNAME": "nobody", "XDG_SESSION_TYPE": "wayland",
    "MOZ_ENABLE_WAYLAND": "1", "MOZ_NO_REMOTE": "1", "LIBGL_ALWAYS_SOFTWARE": "1",
}
DIR = stat.S_IFDIR | 0o755
DATA = stat.S_IFREG | 0o444
ELF = stat.S_IFREG | 0o755


def gtk_files(cache):
    base = cache.with_name("terminal-debs")
    # GTK's symbolic window controls need the registered SVG and PNG types.
    with tempfile.TemporaryDirectory(dir=cache) as tmp:
        yield from GTK["files"](cache.with_name("gtk-debs"), scratch=Path(tmp), widget=False)
    # Firefox also looks up these glibc compatibility DSOs at runtime.
    compat = ("libdl.so.2", "libpthread.so.0", "libresolv.so.2", "librt.so.1")
    yield from TERMINAL["package_files"](base, *TERMINAL["BASE"]["libc6"],
                                         [(TERMINAL["LIB"] + n, "lib/" + n) for n in compat])
    yield "etc/passwd", DATA, b"nobody:x:65534:65534:nobody:/tmp:/usr/sbin/nologin\n"
    yield "etc/group", DATA, b"nogroup:x:65534:\n"


def runtime_files(cache):
    yield from gtk_files(cache)
    stdcpp, = [p for p in QT_PACKAGES if Path(p[0]).name.startswith("libstdc++6_")]
    for directory, packages in ((cache.with_name("qt-debs"), [stdcpp]), (cache, PINS["PACKAGES"])):
        for path, digest, members in packages:
            names = [(TERMINAL["LIB"] + src, dst) for src, dst in members]
            for dst, data in GTK["package_files"](directory, path, digest, names):
                yield dst, ELF, data

    package = PINS["FIREFOX"]
    directories = {parent for _, dst in package[2] for parent in Path(dst).parents
                   if parent == Path(APP) or Path(APP) in parent.parents}
    for directory in sorted(directories):
        yield str(directory), DIR, b""
    binaries = {APP + "/" + name for name in PINS["PROGRAMS"] + PINS["LIBRARIES"]}
    for dst, data in GTK["package_files"](cache, *package, package_mib=69,
                                          member_mib=PINS["MEMBER_MIB"]):
        yield dst, ELF if dst in binaries else DATA, data
        if dst == COMMAND[1:]:
            # Debian's firefox-bin alias, with no symlink in the initrd.
            yield APP + "/firefox-bin", ELF, data


def files(cache=CACHE):
    """Yield parent-first newc entries. archive() already supplies usr and usr/share."""
    cache = Path(cache).absolute()
    if cache.resolve() != cache or not cache.is_dir():
        raise ValueError(f"expected local Firefox package directory: {cache}")
    directories = {".", "usr", "usr/share"}
    seen = set(directories)
    total = 0
    for name, mode, data in runtime_files(cache):
        path = Path(name)
        if (not name or len(name) > 255 or path.is_absolute() or str(path) != name
                or ".." in path.parts or "\0" in name or name in seen
                or str(path.parent) not in directories):
            raise ValueError(f"invalid Firefox fixture path: {name}")
        seen.add(name)
        if stat.S_ISDIR(mode) and not data:
            directories.add(name)
        elif not stat.S_ISREG(mode) or not data:
            raise ValueError(f"invalid Firefox fixture entry: {name}")
        if mode == ELF and (data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\xb7\0"):
            raise ValueError(f"wrong ELF architecture: {name}")
        total += len(data)
        if total > 352 << 20:
            raise ValueError("Firefox fixture exceeds size limit")
        yield name, mode, data
