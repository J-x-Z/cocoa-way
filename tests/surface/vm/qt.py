"""Diskless Qt Quick Wayland client. No package installs, JIT cache or host fonts."""
from pathlib import Path
import runpy
import stat

HERE = Path(__file__).resolve().parent
GTK = runpy.run_path(str(HERE / "gtk.py"))
CACHE = GTK["CACHE"].with_name("qt-debs")
T = GTK["TERMINAL"]
PACKAGES = runpy.run_path(str(HERE / "qt_packages.py"))["PACKAGES"]
ENV = {
    "LD_LIBRARY_PATH": "/lib", "XDG_RUNTIME_DIR": "/tmp", "HOME": "/tmp",
    "LC_ALL": "C.UTF-8", "FONTCONFIG_FILE": "/etc/fonts/fonts.conf",
    "QT_QPA_PLATFORM": "wayland", "QT_QUICK_BACKEND": "software",
    "QT_PLUGIN_PATH": "/qt/plugins", "QML_IMPORT_PATH": "/qt/qml",
    "QML_DISABLE_DISK_CACHE": "1", "QT_WAYLAND_SHELL_INTEGRATION": "xdg-shell",
    "QT_WAYLAND_DISABLE_WINDOWDECORATION": "1",
}
MEMBERS = {"lib/libicudata.so.76": 32, "lib/libcrypto.so.3": 7,
           **{f"lib/libQt6{name}.so.6": 8 for name in ("Quick", "Widgets", "Gui", "Qml", "Core")}}


def files(cache=CACHE):
    cache = Path(cache).absolute()
    base = cache.with_name("terminal-debs")
    yield from GTK["base_files"](base)
    path, digest = T["BASE"]["libc6"]
    yield from T["package_files"](base, path, digest,
                                  [(T["LIB"] + "libresolv.so.2", "lib/libresolv.so.2")])
    xkb = next(p for p in GTK["PACKAGES"] if Path(p[0]).name.startswith("xkb-data_"))
    rules = dict(GTK["package_files"](GTK["CACHE"], *xkb))
    for part in GTK["PC105"]:
        yield f"{GTK['XKB']}/{part}", stat.S_IFDIR | 0o755, b""
    for name, data in rules.items():
        yield name, stat.S_IFREG | 0o444, data
    yield "example.xkb", stat.S_IFREG | 0o444, GTK["keymap_for"](cache, rules)
    yield "test.qml", stat.S_IFREG | 0o444, (HERE / "qt.qml").read_bytes()
    directories = {d for _, _, entries in PACKAGES for _, dst in entries if dst.startswith("qt/")
                   for d in Path(dst).parents if d != Path(".")}
    for directory in sorted(directories):
        yield str(directory), stat.S_IFDIR | 0o755, b""
    for path, digest, members in PACKAGES:
        names = [(src if src.startswith("./") else T["LIB"] + src, dst) for src, dst in members]
        for dst, data in GTK["package_files"](cache, path, digest, names,
                                               package_mib=10 if "libicu76_" in path else 8,
                                               member_mib=MEMBERS):
            if not dst.endswith("/qmldir") and (data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\xb7\0"):
                raise ValueError(f"wrong ELF architecture: {dst}")
            yield dst, stat.S_IFREG | (0o755 if dst == "qmlscene" else 0o444), data
