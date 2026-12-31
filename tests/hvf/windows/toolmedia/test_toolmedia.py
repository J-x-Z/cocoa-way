"""Run python3 -B tests/hvf/windows/toolmedia/test_toolmedia.py after build.py.

Only read the published image. No mount, virtual machine or guest execution.
"""

import hashlib
import json
import struct
import unittest

import build as media


class ToolMediaTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.receipt = json.loads((media.OUT / "receipt.json").read_bytes())

    def check_pin(self, data, pin):
        self.assertEqual(len(data), pin["bytes"])
        self.assertEqual(hashlib.sha256(data).hexdigest(), pin["sha256"])

    def test_data_disk(self):
        path = media.OUT / "tools.raw"
        self.assertEqual(path.resolve(strict=True), path)
        self.assertEqual(path.stat().st_nlink, 1)
        self.assertLessEqual(path.stat().st_size, 64 << 20)
        raw = path.read_bytes()
        self.check_pin(raw, self.receipt["image"])
        self.assertEqual(raw[:440], bytes(440))
        self.assertEqual(raw[462:512], bytes(48) + b"\x55\xaa")
        self.assertEqual((raw[446], raw[450]), (0, 0x0E))
        start, sectors = struct.unpack_from("<II", raw, 454)
        self.assertEqual(start, 2048)
        self.assertEqual(len(raw), (start + sectors) * 512)
        boot = raw[start * 512:][:512]
        self.assertEqual(boot[510:], b"\x55\xaa")
        self.assertEqual(boot[43:62], b"CWTOOLS    FAT16   ")
        self.assertEqual(struct.unpack_from("<II", boot, 28), (start, sectors))
        self.assertEqual(struct.unpack_from("<HB", boot, 11), (512, 4))
        reserved, fats, entries = struct.unpack_from("<HBH", boot, 14)
        fat_size, = struct.unpack_from("<H", boot, 22)
        clusters = (sectors - reserved - fats * fat_size - (entries + 15) // 16) // 4
        self.assertTrue(4085 <= clusters < 65525)

    def test_manual_console_only(self):
        names = ["GUEST.EXE", "QA.CMD", "QA.REQ", "DX.EXE", "NPT2.EXE"]
        listing = media.mtools(media.OUT, "mdir", "-a", "-b", "::/")
        self.assertCountEqual(listing.decode().splitlines(), ["::/" + n for n in names])
        self.assertCountEqual(self.receipt["files"], names)
        files = {}
        for name in names:
            data = media.mtools(media.OUT, "mcopy", "::/" + name, "-")
            self.check_pin(data, self.receipt["files"][name])
            files[name] = data
        self.assertEqual(files["QA.CMD"], b'@"%~dp0GUEST.EXE" < "%~dp0QA.REQ" >CON\r\n'
                         b'@echo CW_GUEST_EXIT=%ERRORLEVEL%\r\n@"%~dp0DX.EXE"\r\n'
                         b'@echo CW_D3D11_EXIT=%ERRORLEVEL%\r\n@"%~dp0NPT2.EXE"\r\n'
                         b'@echo CW_PACKET_EXIT=%ERRORLEVEL%\r\n')
        expected = b"".join(
            b'{"v":1,"id":%d,"method":"%s"}\r\n' % (i, method)
            for i, method in enumerate((b"hello", b"status", b"apps.list"), 1))
        self.assertEqual(files["QA.REQ"], expected)

        self.check_exe(files["GUEST.EXE"], b"guest-tools")
        self.check_exe(files["DX.EXE"], b"experiments/windows-graphics/probe")
        self.check_exe(files["NPT2.EXE"], b"experiments/windows-graphics/neptune/packet")

    def check_exe(self, exe, module):
        self.assertEqual(exe[:2], b"MZ")
        pe, = struct.unpack_from("<I", exe, 60)
        self.assertEqual(struct.unpack_from("<4sH", exe, pe), (b"PE\0\0", 0xAA64))
        self.assertEqual(struct.unpack_from("<H", exe, pe + 24)[0], 0x20B)
        self.assertEqual(struct.unpack_from("<H", exe, pe + 24 + 68)[0], 3)  # Console
        for record in (b"path\tcocoa-way/" + module, b"build\tGOARCH=arm64",
                       b"build\tGOOS=windows", b"build\tCGO_ENABLED=0"):
            self.assertTrue(record + b"\n" in exe, record)


if __name__ == "__main__":
    unittest.main()
