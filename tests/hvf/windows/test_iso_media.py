"""python3 -B tests/hvf/windows/test_iso_media.py [-v]; WINISO_LARGE=1 adds a 4 GiB test."""

import os
from pathlib import Path
import stat
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import iso_media as media


def fixture(machine=0xaa64):
    # A non-executable PE header in EFI/BOOT/BOOTAA64.EFI on a FAT12 floppy.
    loader = bytearray(512)
    loader[:2] = b"MZ"
    struct.pack_into("<I4sHH", loader, 60, 64, b"PE\0\0", machine, 1)
    struct.pack_into("<HHH", loader, 84, 112, 2, 0x20b)
    struct.pack_into("<H", loader, 156, 10)
    fat = bytearray(2880 * 512)
    fat[:11] = b"\xeb\x3c\x90MSDOS5.0"
    struct.pack_into("<HBHBHHBHHH", fat, 11, 512, 1, 1, 2, 224, 2880, 0xf0, 9, 18, 2)
    fat[54:62] = b"FAT12   "
    fat[510:512] = b"\x55\xaa"
    for sector in (1, 10):
        fat[sector * 512:sector * 512 + 8] = b"\xf0" + b"\xff" * 6 + b"\x0f"
    for sector, name, cluster in ((19, b"EFI", 2), (33, b"BOOT", 3), (34, b"BOOTAA64EFI", 4)):
        struct.pack_into("<11sB14xHI", fat, sector * 512, name.ljust(11),
                         16 if cluster < 4 else 32, cluster, 0 if cluster < 4 else len(loader))
    fat[35 * 512:36 * 512] = loader
    return loader, fat


class IsoTests(unittest.TestCase):
    def setUp(self):
        self.assertTrue(media.VOLUME.is_mount())
        self.assertEqual(media.LAB.lstat().st_dev, media.VOLUME.stat().st_dev)
        temp = tempfile.TemporaryDirectory(dir=media.LAB, prefix="test-iso-")
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.source = self.work / "Setup source"
        self.out = self.work / "Setup disc.iso"
        loader, fat = fixture()
        self.put("EfI/Boot/BOOTAA64.EFI", loader)
        self.boot = self.put("EfI/Microsoft/Boot/EFISYS.BIN", fat)
        self.put("EfI/Microsoft/Boot/BCD", b"synthetic BCD")
        self.put("Sources/Boot.wim", b"synthetic PE")

    def put(self, name, data):
        path = self.source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def inspect(self, *, isolate_catalog=False):
        self.assertEqual(stat.S_IMODE(self.out.stat().st_mode), 0o600)
        self.assertEqual(self.out.stat().st_nlink, 1)
        reader = media.LAB / "WindowsMediaTests"
        if reader.exists():
            arch = subprocess.check_output([reader, "--inspect", self.out], text=True)
            self.assertEqual(arch.strip(), "arm64")
            if isolate_catalog:
                # Mask the primary tree and stop before UDF: only El Torito can match.
                image = bytearray(self.out.read_bytes())
                image[16 * 2048] = 2
                image[18 * 2048 + 6] = 0
                only = self.work / "catalog-only.iso"
                only.write_bytes(image)
                arch = subprocess.check_output([reader, "--inspect", only], text=True)
                self.assertEqual(arch.strip(), "arm64")

    def test_split_cli(self):
        self.put("Sources/INSTALL.SWM", b"first")
        self.put("Sources/Install2.swm", b"second")
        self.put("Sources/en-us/Windows Setup.dll.mui", b"resource")
        for name in ("unrelated.txt", "Sources/.hidden", "Sources/$OEM$/extra.cmd",
                     "Sources/Unattend.xml", "AutoUnattend.xml"):
            self.put(name, b"omit")
        result = subprocess.run([sys.executable, "-B", media.__file__, "--source", self.source,
                                 "--output", self.out], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("7 verified files", result.stdout)
        self.inspect(isolate_catalog=True)
        listing = subprocess.check_output([media.seven_zip(), "l", "-mmt=1", "-tUdf", "-ba", self.out],
                                          text=True).casefold()
        for name in ("sources/install.swm", "sources/install2.swm", "windows setup.dll.mui"):
            self.assertIn(name, listing)
        for name in ("unrelated", ".hidden", "$oem$", "unattend"):
            self.assertNotIn(name, listing)

    def test_wim_and_exclusive_publish(self):
        self.put("Sources/install.wim", b"payload")
        with patch.object(media.DARWIN, "fclonefileat", return_value=-1):
            self.assertEqual(media.build(self.source, self.out), 5)
        self.inspect()
        with self.assertRaises(FileExistsError):
            media.build(self.source, self.out)

    @unittest.skipUnless(os.getenv("WINISO_LARGE") == "1", "opt-in large synthetic ISO")
    def test_large_wim(self):
        wim = self.put("Sources/Install.WIM", b"begin")
        with wim.open("r+b") as stream:
            stream.seek(2**32)
            stream.write(b"end")
        self.assertEqual(media.build(self.source, self.out), 5)
        self.inspect()
        listing = subprocess.check_output([media.seven_zip(), "l", "-mmt=1", "-tUdf", "-ba", self.out],
                                          text=True)
        self.assertRegex(listing, r"4294967299\s+\d+\s+Sources/Install.WIM")

    def test_invalid_input(self):
        for path in (self.source / "out.iso", self.work / "../escape.iso",
                     media.TARGET / "escape.iso", self.work / "out.raw"):
            with self.assertRaises(ValueError):
                media.build(self.source, path)
        with self.assertRaisesRegex(ValueError, "install.wim"):
            media.build(self.source, self.out)
        part = self.put("Sources/install2.swm", b"part")
        with self.assertRaisesRegex(ValueError, "install.swm"):
            media.build(self.source, self.out)
        wim = self.put("Sources/install.wim", b"data")
        with self.assertRaisesRegex(ValueError, "either"):
            media.build(self.source, self.out)
        part.unlink()
        part.symlink_to(wim)
        with self.assertRaisesRegex(ValueError, "single-link"):
            media.build(self.source, self.out)
        part.unlink()
        self.boot.write_bytes(fixture(0x8664)[1])
        with self.assertRaisesRegex(ValueError, "ARM64"):
            media.build(self.source, self.out)
        self.boot.unlink()
        with self.assertRaisesRegex(ValueError, "efisys.bin"):
            media.build(self.source, self.out)
        self.assertFalse(self.out.exists())

    def test_bad_readback_not_published(self):
        self.put("Sources/install.wim", b"payload")
        check = media.check_catalog

        def corrupt(iso, boot):
            check(iso, boot)
            (boot.parents[3] / "Sources/install.wim").write_bytes(b"changed")

        with patch.object(media, "check_catalog", corrupt), self.assertRaisesRegex(
                ValueError, "UDF readback"):
            media.build(self.source, self.out)
        self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
