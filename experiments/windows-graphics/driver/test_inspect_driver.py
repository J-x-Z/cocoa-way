"""Offline. Real-asset tests use only the ignored scratch copies, never downloads."""

import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import unittest
from unittest.mock import patch
import zipfile

import inspect_driver as driver


SCRATCH = Path(__file__).resolve().parents[3] / "target" / "triton-driver"
GPU = SCRATCH / driver._3D.name
DOD = SCRATCH / driver._DOD.name
ROOT = "drivers/viogpu3d/"


class RejectionTests(unittest.TestCase):
    def test_no_disclosure_or_zip_parsing_on_bad_input(self):
        with patch.object(zipfile, "ZipFile", side_effect=AssertionError):
            for path, reason in [(Path(__file__), "size_mismatch"),
                                 (Path(__file__).parent, "not_regular_file"),
                                 (SCRATCH / "absent.zip", "unreadable")]:
                with self.subTest(reason=reason):
                    result = driver.inspect_archive(path)
                    self.assertEqual(result["status"], "unknown")
                    self.assertEqual(result["reason"], reason)
                    self.assertNotIn(str(path), json.dumps(result))

    def test_same_size_impostor(self):
        with patch.object(Path, "lstat") as info, patch.object(Path, "open") as source:
            info.return_value.st_mode = 0o100644
            info.return_value.st_size = driver._3D.size
            source.return_value = io.BytesIO(bytes(driver._3D.size))
            result = driver.inspect_archive(GPU)
        self.assertEqual(result["status"], "unknown")
        self.assertEqual(result["reason"], "digest_mismatch")


@unittest.skipUnless(GPU.is_file() and DOD.is_file(), "requires both pinned v0.6 ZIPs")
class AssetTests(unittest.TestCase):
    def test_cli_contract(self):
        for path, status, code in [(GPU, "3d_candidate", 0), (DOD, "display_only", 1),
                                   (Path(__file__), "unknown", 2)]:
            with self.subTest(status=status):
                run = subprocess.run([sys.executable, "-IB", driver.__file__, str(path)],
                                     capture_output=True, check=False)
                self.assertEqual(run.returncode, code, run.stderr)
                self.assertLess(len(run.stdout), 2048)
                obj = driver.inspect_archive(path)
                self.assertEqual(run.stdout.strip(), json.dumps(
                    obj, sort_keys=True, separators=(",", ":")).encode())
                self.assertEqual(obj["schema"], "triton.driver.v1")
                self.assertEqual(obj["status"], status)
                self.assertEqual(obj["windows_trust"], "not_checked")
                self.assertEqual(obj["catalog_membership"], "not_checked")
                self.assertEqual(obj["hardware_3d"], "not_tested")
                self.assertEqual(obj["redistribution"], "not_cleared")

    def test_dod_is_not_3d_even_when_renamed(self):
        with patch.object(Path, "lstat", return_value=DOD.stat()), \
                patch.object(Path, "open", return_value=io.BytesIO(DOD.read_bytes())):
            result = driver.inspect_archive(GPU)
        self.assertEqual(result["status"], "display_only")
        self.assertIsNone(result["inf"]["d3d_umd"])
        self.assertFalse(result["source_stamps"])

    def test_mutation_rejected_before_zip_parse(self):
        data = bytearray(GPU.read_bytes())
        data[-1] ^= 1
        with patch.object(Path, "open", return_value=io.BytesIO(data)), \
                patch.object(zipfile, "ZipFile", side_effect=AssertionError):
            self.assertEqual(driver.inspect_archive(GPU)["reason"], "digest_mismatch")

    def test_inf_must_bind_real_target_and_drivers(self):
        with zipfile.ZipFile(GPU) as z:
            inf = z.read(ROOT + "viogpu3d.inf")
        for field in [b"NTARM64", b"DEV_1050", b"viogpu3d.cat", b"100.6.101.58000",
                      b"ServiceBinary", b"UserModeDriverName,", b"VulkanDriverName,",
                      b"68b837cda8"]:
            with self.subTest(field=field), self.assertRaises((ValueError, KeyError)):
                driver._inf(inf.replace(field, b"wrong", 1), "viogpu3d")

    def test_missing_extra_or_duplicate_file(self):
        with zipfile.ZipFile(GPU) as z:
            names = z.namelist()
            for changed in [names + ["../extra"], names + [names[0]],
                            [n for n in names if not n.endswith(".cat")]]:
                with patch.object(z, "namelist", return_value=changed), \
                        self.assertRaisesRegex(ValueError, "zip_members"):
                    driver._payload(z, driver._3D)

    def test_arm64_machine_alone_does_not_establish_arm64x(self):
        with zipfile.ZipFile(GPU) as z:
            for base in ("neptune_umd", "vulkan_virtio"):
                name = base + ".dll"
                native = z.read(ROOT + base + "_arm64.dll")
                front = bytearray(z.read(ROOT + name))
                self.assertEqual(driver._pe(native, name), "arm64")
                self.assertEqual(driver._pe(front, name), "arm64x")
                # Mutate the unique v1 DVRT record's ARM64X symbol in memory.
                marker = struct.pack("<IIQ", 1, 80 if base == "neptune_umd" else 980, 6)
                self.assertEqual(front.count(marker), 1)
                front[front.index(marker) + 8] = 7
                with self.assertRaisesRegex(ValueError, "arm64x_relocations"):
                    driver._pe(front, name)
                with patch.object(z, "read", side_effect=_replace(z.read, ROOT + name, native)), \
                        self.assertRaisesRegex(ValueError, "pe_architecture"):
                    driver._payload(z, driver._3D)

    def test_icd_substitution_rejected(self):
        with zipfile.ZipFile(GPU) as z:
            path = ROOT + "virtio_icd.json"
            changed = z.read(path).replace(b"vulkan_virtio.dll", b"other.dll")
            with patch.object(z, "read", side_effect=_replace(z.read, path, changed)), \
                    self.assertRaisesRegex(ValueError, "icd_target"):
                driver._payload(z, driver._3D)


def _replace(read, path, replacement):
    return lambda name: replacement if name == path else read(name)
