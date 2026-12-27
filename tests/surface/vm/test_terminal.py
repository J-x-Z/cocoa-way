"""Offline structure checks; never load or execute a guest binary."""
from pathlib import Path
import runpy
import shutil
import stat
import struct
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
TERMINAL = runpy.run_path(str(HERE / "terminal.py"))
CACHE = HERE.parents[2] / "target/terminal-debs"


def dynamic_names(data):
    # ELF64 little endian: SHT_DYNAMIC links to its own string table.
    offset, = struct.unpack_from("<Q", data, 40)
    stride, count = struct.unpack_from("<HH", data, 58)
    headers = [struct.unpack_from("<IIQQQQI", data, offset + i * stride) for i in range(count)]
    dynamic, = [h for h in headers if h[1] == 6]
    start, size, link = dynamic[4:]
    strings = headers[link][4]
    for tag, value in struct.iter_unpack("<qQ", data[start:start + size]):
        if tag in (1, 14):  # DT_NEEDED, DT_SONAME
            at = strings + value
            yield tag, data[at:data.index(b"\0", at)].decode("ascii")


class Terminal(unittest.TestCase):
    def test_manifest(self):
        paths = set()
        for path, digest, members in TERMINAL["PACKAGES"]:
            self.assertRegex(path, r"^debian(?:-security)?/pool/.*_(?:arm64|all)\.deb$")
            self.assertRegex(digest, r"^[0-9a-f]{64}$")
            for _, dst in members:
                self.assertFalse(Path(dst).is_absolute() or ".." in Path(dst).parts)
                self.assertNotIn(dst, paths)
                paths.add(dst)
        self.assertIn("weston-terminal", paths)
        self.assertNotIn("weston-simple-shm", paths)
        self.assertNotIn("bin/sh", paths)

    def test_bad_hash_before_unpack(self):
        path, _, members = TERMINAL["PACKAGES"][0]
        if not (CACHE / Path(path).name).is_file():
            self.skipTest("no cached Weston package")
        with patch("subprocess.check_output") as unpack:
            with self.assertRaisesRegex(ValueError, "unexpected Debian package"):
                list(TERMINAL["package_files"](CACHE, path, "0" * 64, members))
            unpack.assert_not_called()

    def test_offline_closure(self):
        if not CACHE.is_dir() or not shutil.which("xkbcli"):
            self.skipTest("requires terminal-debs and xkbcli")
        directories = {".", "usr", "usr/share"}
        data = {}
        for path, mode, payload in TERMINAL["files"](CACHE):
            self.assertIn(str(Path(path).parent), directories)
            self.assertNotIn(path, directories)
            self.assertNotIn(path, data)
            if stat.S_ISDIR(mode):
                self.assertEqual(payload, b"")
                directories.add(path)
            else:
                self.assertTrue(stat.S_ISREG(mode))
                self.assertTrue(payload)
                self.assertEqual(bool(mode & 0o111), payload.startswith(b"\x7fELF"))
                data[path] = payload

        self.assertNotIn("weston-simple-shm", data)
        self.assertTrue(data["example.xkb"].endswith(b"\0"))
        self.assertIn(b"/lib/ld-linux-aarch64.so.1\0", data["weston-terminal"])
        config = ET.fromstring(data["etc/fonts/fonts.conf"])
        self.assertEqual([d.text for d in config.findall("dir")], ["/usr/share/fonts"])
        for font in ("DejaVuSansMono.ttf", "DejaVuSansMono-Bold.ttf"):
            self.assertTrue(data["usr/share/fonts/" + font].startswith(b"\0\1\0\0"))
        pending = {"weston-terminal"}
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
        self.assertEqual(visited, {path for path, body in data.items() if body.startswith(b"\x7fELF")})


if __name__ == "__main__":
    unittest.main()
