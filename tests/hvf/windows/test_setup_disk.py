"""Run with python3 -B tests/hvf/windows/test_setup_disk.py on the external Mac tree."""

import os
from pathlib import Path
import stat
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import setup_disk as media


class SetupDiskTests(unittest.TestCase):
    def setUp(self):
        self.assertTrue(media.VOLUME.is_mount())
        self.assertEqual(media.TARGET.lstat().st_dev, media.VOLUME.stat().st_dev)
        temp = tempfile.TemporaryDirectory(dir=media.TARGET, prefix="test-win-setup-")
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.source = self.work / "Setup source"
        self.out = self.work / "Setup disk.raw"
        self.put("EfI/Boot/BOOTAA64.EFI", b"MZ\x00\xff")
        self.put("EfI/Microsoft/Boot/BcD", b"BCD fixture")
        self.put("Sources/BOOT.Wim", bytes(range(256)) * 4100)

    def put(self, name, data):
        path = self.source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as stream:
            stream.write(data)
        return path

    def build(self):
        return media.build(self.source, self.out, media.TOOLS)

    def test_split_setup_cli(self):
        self.put("Sources/INSTALL.SWM", b"first")
        self.put("Sources/Install2.swm", b"second")
        self.put("Sources/en-us/Windows Setup.dll.mui", b"resource")
        self.put("setup.exe", b"setup")
        self.put("Sources/.DS_Store", b"no")
        self.put("Sources/.other/secret", b"no")
        self.put("Sources/._Install2.swm", b"no")
        self.put("Sources/$OEM$/extra.cmd", b"no")
        self.put("AutoUnattend.xml", b"no")
        self.put("unrelated.txt", b"no")
        result = subprocess.run(
            [sys.executable, "-B", media.__file__, "--source", self.source,
             "--output", self.out, "--tools", media.TOOLS],
            capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("7 verified files", result.stdout)
        with self.out.open("rb") as disk:
            mbr = disk.read(512)
            self.assertEqual(mbr[510:], b"\x55\xaa")
            self.assertEqual((mbr[446], mbr[450]), (0x80, 0x0c))
            self.assertEqual(mbr[462:510], bytes(48))
            start, sectors = struct.unpack_from("<II", mbr, 454)
            self.assertEqual(start, 2048)
            self.assertEqual(disk.seek(0, 2), (start + sectors) * 512)
            disk.seek(start * 512)
            boot = disk.read(512)
            self.assertEqual(struct.unpack_from("<II", boot, 28), (start, sectors))
            self.assertEqual(struct.unpack_from("<H", boot, 11)[0], 512)
            self.assertEqual(boot[82:90], b"FAT32   ")
            reserved, fats = struct.unpack_from("<HB", boot, 14)
            fat_size, = struct.unpack_from("<I", boot, 36)
            self.assertGreaterEqual((sectors - reserved - fats * fat_size) // boot[13], 65525)
        info = self.out.stat()
        self.assertLess(info.st_blocks * 512, info.st_size)
        self.assertEqual(info.st_nlink, 1)
        self.assertEqual(stat.S_IMODE(info.st_mode), 0o600)
        listing = subprocess.check_output(
            [media.TOOLS / "mtools", "-c", "mdir", "-i", f"{self.out}@@1048576",
             "-a", "-b", "-s", "::/"], cwd=self.work,
            env={"HOME": str(self.work), "TMPDIR": str(self.work)}, text=True).casefold()
        for path in media.REQUIRED | {"sources/install.swm", "sources/install2.swm",
                                      "sources/en-us/windows setup.dll.mui", "setup.exe"}:
            self.assertIn("::/" + path + "\n", listing)
        for name in (".ds_store", ".other", "._install", "$oem$", "unattend", "unrelated"):
            self.assertNotIn(name, listing)

    def test_winpe_only_and_single_images(self):
        self.assertEqual(self.build()[0], 3)
        self.put("Sources/empty.txt", b"")
        wim = self.put("Sources/Install.WIM", b"payload")
        self.out = self.work / "wim.raw"
        self.assertEqual(self.build()[0], 5)
        wim.unlink()
        self.put("Sources/Install.ESD", b"payload")
        self.out = self.work / "esd.raw"
        # Exercise a Windows-sized partition without copying gigabytes of data.
        sectors = media.partition_size([], {
            "boot.wim": SimpleNamespace(st_size=800 * media.MIB),
            "install.esd": SimpleNamespace(st_size=3700 * media.MIB),
        })
        with patch.object(media, "partition_size", return_value=sectors):
            self.assertEqual(self.build()[0], 5)
        info = self.out.stat()
        self.assertGreater(info.st_size, 2**32)
        self.assertLess(info.st_blocks * 512, 64 * media.MIB)

    def test_bad_media(self):
        part = self.put("Sources/install2.swm", b"orphan")
        with self.assertRaisesRegex(ValueError, "install.swm"):
            self.build()
        part.unlink()
        large = self.put("Sources/install.wim", b"")
        with large.open("r+b") as stream:
            stream.truncate(2**32)
        with self.assertRaisesRegex(ValueError, "FAT32"):
            self.build()
        large.unlink()
        (self.source / "EfI/Microsoft/Boot/BcD").unlink()
        self.put("BOOT/BcD", b"BIOS BCD alone is not enough")
        with self.assertRaisesRegex(ValueError, "efi/microsoft/boot/bcd"):
            self.build()
        self.assertFalse(self.out.exists())

    def test_reject_links_and_special_files_before_open(self):
        real_stat = os.stat
        for mode, links in ((stat.S_IFREG, 2), (stat.S_IFLNK, 1), (stat.S_IFBLK, 1)):
            def synthetic_stat(name, *args, **kwargs):
                if name == "BcD":
                    self.assertFalse(kwargs["follow_symlinks"])
                    return SimpleNamespace(st_flags=0, st_mode=mode, st_nlink=links)
                return real_stat(name, *args, **kwargs)
            with patch.object(os, "stat", synthetic_stat), self.assertRaisesRegex(
                    ValueError, "single-link regular file"):
                self.build()
        self.assertFalse(self.out.exists())

    def test_output_guards(self):
        for path in (Path("/setup.raw"), self.source / "setup.raw", self.work / "../escape.raw",
                     self.work / "SETUP SOURCE/disk.raw", media.TARGET / "Windows-Arm-Lab/disk.raw"):
            with self.assertRaises(ValueError):
                media.build(self.source, path, media.TOOLS)
        with self.assertRaisesRegex(ValueError, "--tools"):
            media.build(self.source, self.out, self.work)
        with patch.object(media.shutil, "disk_usage", return_value=SimpleNamespace(free=0)):
            with self.assertRaisesRegex(ValueError, "free space"):
                self.build()
        self.assertFalse(self.out.exists())
        with self.out.open("xb") as stream:
            stream.write(b"existing")
        with self.assertRaises(FileExistsError):
            self.build()
        self.assertEqual(self.out.read_bytes(), b"existing")

    def test_exclusive_publish(self):
        populate = media.populate

        def race(*args):
            image = populate(*args)
            with self.out.open("xb") as stream:
                stream.write(b"other writer")
            return image

        with patch.object(media, "populate", race), self.assertRaises(FileExistsError):
            self.build()
        self.assertEqual(self.out.read_bytes(), b"other writer")

    def test_bad_readback_not_published(self):
        popen = subprocess.Popen

        def misread(args, **kwargs):
            if args[-2:] == ["::/EfI/Microsoft/Boot/BcD", "-"]:
                args[-2] = "::/EfI/Boot/BOOTAA64.EFI"
            return popen(args, **kwargs)

        with patch.object(subprocess, "Popen", misread), self.assertRaisesRegex(
                ValueError, "content mismatch"):
            self.build()
        self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
