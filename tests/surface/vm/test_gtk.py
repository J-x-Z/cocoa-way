"""Offline checks for the diskless GTK root. No guest execution."""
import hashlib
import lzma
from pathlib import Path
import re
import runpy
import shutil
import stat
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
GTK = runpy.run_path(str(HERE / "gtk.py"))
QT = runpy.run_path(str(HERE / "qt.py"))
FIREFOX = runpy.run_path(str(HERE / "firefox.py"))
dynamic_names = runpy.run_path(str(HERE / "test_terminal.py"))["dynamic_names"]
CACHE = GTK["CACHE"]
BASE = CACHE.with_name("terminal-debs")


class Gtk(unittest.TestCase):
    def test_manifest(self):
        destinations = set()
        packages = set()
        for path, digest, members in GTK["PACKAGES"]:
            self.assertRegex(path, r"^debian(?:-security)?/pool/.*_(?:arm64|all)\.deb$")
            self.assertRegex(digest, r"^[0-9a-f]{64}$")
            package = Path(path).name.split("_")[0]
            self.assertNotIn(package, packages)
            packages.add(package)
            for member, dst in members:
                for name in (member, dst):
                    self.assertFalse(Path(name).is_absolute() or ".." in Path(name).parts)
                self.assertNotIn(dst, destinations)
                destinations.add(dst)
        self.assertEqual(GTK["COMMAND"], "/gtk-app")
        self.assertEqual(GTK["ARGS"], ())
        self.assertIn("gtk-app", destinations)
        self.assertEqual(GTK["ENV"]["GDK_BACKEND"], "wayland")
        self.assertEqual(GTK["ENV"]["GSETTINGS_BACKEND"], "memory")
        self.assertEqual(GTK["ENV"]["NO_AT_BRIDGE"], "1")

    def test_index_pins(self):
        if not (BASE / "Packages.xz").is_file():
            self.skipTest("requires cached trixie indexes")
        for repo, name, digest in (
            ("debian", "Packages.xz", "5b9a010e6730e4019e90fcb81c92ad59f061955890d691b7d111637d3f8d3dab"),
            ("debian-security", "security-Packages.xz", "0690eeaff19960dc6a5e21b1e83aabbf7ccd5e43483bae28e52fdd9963838c69"),
        ):
            blob = (BASE / name).read_bytes()
            self.assertEqual(hashlib.sha256(blob).hexdigest(), digest)
            index = lzma.decompress(blob)
            pins = FIREFOX["PINS"]
            for path, pin, _ in GTK["PACKAGES"] + QT["PACKAGES"] + pins["PACKAGES"] + [pins["FIREFOX"]]:
                prefix, filename = path.split("/", 1)
                if prefix == repo:
                    start = index.index(b"\nFilename: " + filename.encode() + b"\n")
                    record = index[start:index.index(b"\n\n", start)]
                    self.assertIn(b"\nSHA256: " + pin.encode(), record)

    def test_qt_quick_offline_root(self):
        members = [(src, dst) for _, _, files in QT["PACKAGES"] for src, dst in files]
        self.assertEqual(len(members), len({dst for _, dst in members}))
        for src, dst in members:
            for name in (src, dst):
                self.assertFalse(Path(name).is_absolute() or ".." in Path(name).parts)
        if not QT["CACHE"].is_dir() or not BASE.is_dir() or not CACHE.is_dir() or not shutil.which("xkbcli"):
            self.skipTest("requires cached arm64 terminal, XKB and Qt packages")
        data = {}
        for path, _, body in QT["files"]():
            self.assertNotIn(path, data)
            data[path] = body
        self.assertEqual(QT["ENV"]["QT_QUICK_BACKEND"], "software")
        self.assertIn("qt/plugins/platforms/libqwayland-generic.so", data)
        self.assertIn("qt/plugins/wayland-shell-integration/libxdg-shell.so", data)
        self.assertIn("qt/qml/QtQuick/Window/qmldir", data)
        self.assertIn("qmlscene", data)
        self.assertTrue(data["example.xkb"].endswith(b"\0"))
        for path, body in data.items():
            if body.startswith(b"\x7fELF"):
                for tag, name in dynamic_names(body):
                    if tag == 1:
                        self.assertIn("lib/" + name, data.keys(), path)

    def test_firefox_offline_root(self):
        self.assertEqual(FIREFOX["ENV"]["GDK_BACKEND"], "wayland")
        self.assertEqual(FIREFOX["ENV"]["MOZ_ENABLE_WAYLAND"], "1")
        packages = FIREFOX["PINS"]
        if (not all((FIREFOX["CACHE"] / Path(p[0]).name).is_file()
                    for p in packages["PACKAGES"] + [packages["FIREFOX"]])
                or not all(d.is_dir() for d in (BASE, CACHE, QT["CACHE"]))
                or not shutil.which("xkbcli") or not shutil.which("glib-compile-schemas")):
            self.skipTest("requires cached arm64 browser, GTK, XKB and Qt packages")
        files = set()
        needed = set()
        for path, _, body in FIREFOX["files"]():
            files.add(path)
            if body.startswith(b"\x7fELF"):
                needed.update(name for tag, name in dynamic_names(body) if tag == 1)
        self.assertNotIn("gtk-app", files)
        self.assertIn(FIREFOX["COMMAND"][1:], files)
        self.assertIn(FIREFOX["ENV"]["GDK_PIXBUF_MODULE_FILE"][1:], files)
        self.assertIn("usr/share/mime/magic", files)
        self.assertIn(FIREFOX["APP"] + "/libxul.so", files)
        self.assertIn("libgtk-3.so.0", needed)
        for name in needed:
            options = {"lib/" + name, FIREFOX["APP"] + "/" + name}
            self.assertTrue(files & options, name)

    def test_bad_hash_before_unpack(self):
        path, _, members = GTK["PACKAGES"][0]
        if not (CACHE / Path(path).name).is_file():
            self.skipTest("requires cached GTK packages")
        with patch("subprocess.check_output") as unpack:
            with self.assertRaisesRegex(ValueError, "unexpected Debian package"):
                list(GTK["package_files"](CACHE, path, "0" * 64, members))
            unpack.assert_not_called()

    def check_icons(self, data):
        self.assertEqual(GTK["ENV"]["XDG_DATA_DIRS"], "/usr/share")
        root = "usr/share/icons/"
        theme = data[root + "Adwaita/index.theme"]
        self.assertIn(b"Inherits=AdwaitaLegacy,hicolor", theme)
        self.assertIn(b"[symbolic/places]", theme)
        self.assertIn(b"[16x16/legacy]", data[root + "AdwaitaLegacy/index.theme"])
        self.assertIn(b"[16x16/apps]", data[root + "hicolor/index.theme"])
        self.assertIn(root + "hicolor/16x16/apps/gtk3-widget-factory.png", data)
        self.assertIn(root + "Adwaita/symbolic/places/user-home-symbolic.svg", data)
        names = set()
        for path, payload in data.items():
            if path.startswith(root) and path.endswith((".svg", ".png")):
                names.add(Path(path).stem)
                if path.endswith(".svg"):
                    self.assertIn(b"<svg", payload[:256], path)
                else:
                    self.assertTrue(payload.startswith(b"\x89PNG\r\n\x1a\n"), path)
        # A few old emblem names resolve to full-color AdwaitaLegacy icons.
        for name in set(re.findall(rb"[a-z][a-z0-9-]*-symbolic\b", data["gtk-app"])):
            self.assertTrue(name.decode() in names or name[:-9].decode() in names, name)

        cache = data[GTK["ENV"]["GDK_PIXBUF_MODULE_FILE"][1:]]
        self.assertTrue(cache.startswith(b'"/lib/libpixbufloader_svg.so"\n"svg" 6 '))
        self.assertIn(b'"image/svg+xml" ""\n"svg" ""\n', cache)
        self.assertIn(b'" <svg" "*    " 100\n', cache)
        module = data["lib/libpixbufloader_svg.so"]
        for marker in (b"fill_info\0", b"fill_vtable\0", b"image/svg+xml\0", b" <svg\0*    \0"):
            self.assertIn(marker, module)
        self.assertIn(b"50:image/svg+xml:*.svg\n", data["usr/share/mime/globs2"])
        magic = data["usr/share/mime/magic"]
        self.assertTrue(magic.startswith(b"MIME-Magic\0\n"))
        rule = re.search(rb"\[80:image/svg\+xml\]\n>0=\x00\x04<svg\+(\d+)\n", magic)
        self.assertIsNotNone(rule)
        gtk = data["lib/libgtk-3.so.0"]
        start = gtk.index(b"<?xml", gtk.index(b"bullet-symbolic.svg"))
        self.assertLess(gtk.index(b"<svg", start) - start, int(rule[1]))

        packages = GTK["ICON_PACKAGES"]
        self.assertLessEqual(sum((CACHE / Path(p).name).stat().st_size for p, _, _ in packages), 40 << 20)
        extra = {dst for _, _, members in packages for _, dst in members}
        extra.update(p for p in data if p.startswith((root, "usr/share/mime/")))
        self.assertLess(len(cache) + sum(len(data[p]) for p in extra), 40 << 20)

    def test_offline_closure(self):
        if not CACHE.is_dir() or not BASE.is_dir():
            self.skipTest("requires gtk-debs and terminal-debs")
        for tool in ("xkbcli", "glib-compile-schemas"):
            if not shutil.which(tool):
                self.skipTest(f"requires {tool}")
        directories = {".", "usr", "usr/share"}
        data = {}
        for path, mode, payload in GTK["files"](CACHE):
            self.assertIn(str(Path(path).parent), directories)
            self.assertNotIn(path, directories)
            self.assertNotIn(path, data)
            self.assertNotIn("weston", path)
            if stat.S_ISDIR(mode):
                self.assertEqual(payload, b"")
                directories.add(path)
            else:
                self.assertTrue(stat.S_ISREG(mode))
                self.assertTrue(payload)
                self.assertEqual(bool(mode & 0o111), payload.startswith(b"\x7fELF"))
                data[path] = payload
        self.assertTrue(data["example.xkb"].endswith(b"\0"))
        self.assertIn("usr/share/X11/xkb", directories)
        self.assertIn("usr/share/X11/xkb/rules/evdev", data)
        self.assertIn("usr/share/X11/xkb/symbols/us", data)
        self.assertIn("/usr/share/fonts", data["etc/fonts/fonts.conf"].decode())
        self.assertIn("usr/share/fonts/DejaVuSansMono.ttf", data)
        self.assertIn(GTK["ENV"]["GDK_PIXBUF_MODULE_FILE"][1:], data)
        self.assertIn(b"image/png", data["usr/share/mime/magic"])
        self.check_icons(data)
        schemas = data[GTK["SCHEMAS"] + "/gschemas.compiled"]
        self.assertTrue(schemas.startswith(b"GVariant"))
        for name in (b"org.gtk.Settings.FileChooser", b"org.gnome.desktop.interface"):
            self.assertIn(name, schemas)
        app = data["gtk-app"]
        self.assertIn(b"/lib/ld-linux-aarch64.so.1\0", app)
        self.assertRegex(app, rb"app\.quit\0+<Primary>q\0")
        self.assertRegex(app, rb"win\.dark\0+<Primary>d\0")
        # GdkPixbuf opens the SVG module with dlopen, not DT_NEEDED.
        pending = {"gtk-app", "lib/libpixbufloader_svg.so"}
        visited = set()
        while pending:
            path = pending.pop()
            visited.add(path)
            elf = data[path]
            self.assertEqual(elf[:6], b"\x7fELF\x02\x01")
            self.assertEqual(elf[18:20], b"\xb7\0")
            names = list(dynamic_names(elf))
            if path.startswith("lib/"):
                self.assertIn((14, Path(path).name), names)
            pending.update("lib/" + name for tag, name in names if tag == 1)
            pending -= visited
        self.assertEqual(visited, {p for p, body in data.items() if body.startswith(b"\x7fELF")})


if __name__ == "__main__":
    unittest.main()
