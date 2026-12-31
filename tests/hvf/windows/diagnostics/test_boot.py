"""Run from tests/hvf/windows: python3 -B -S -m unittest diagnostics.test_boot"""

from binascii import crc32
from io import RawIOBase
from struct import pack_into
import unittest
from unittest.mock import patch
from uuid import UUID

if __package__:
    from . import boot, inspect_boot_files
else:
    import boot
    from boot import inspect_boot_files


SECTOR, SECTORS = 512, 70000
START, LENGTH, RESERVED, FAT = 2048, 66656, 32, 520
DATA = START + RESERVED + 2 * FAT
ESP = UUID("c12a7328-f81f-11d2-ba4b-00a0c93ec93b").bytes_le
LOADER = "EFI/Microsoft/Boot/bootmgfw.efi"
BCD = "EFI/Microsoft/Boot/BCD"
FALLBACK = "EFI/BOOT/BOOTAA64.EFI"


def record(name, cluster, size=None):
    entry = bytearray(32)
    pack_into("<11sB8xH4xHI", entry, 0, name.ljust(11, b" "), 0x10 if size is None else 0x26,
              cluster >> 16, cluster & 65535, size or 0)
    return entry


class Disk(RawIOBase):
    """Sparse read-only fixture. Any access outside named metadata fails the test."""

    def __init__(self):
        self.position = 37
        self.regions = {}
        self.table = bytearray(128 * 128)
        pack_into("<16s16sQQ", self.table, 0, ESP, b"e" * 16, START, START + LENGTH - 1)
        pack_into("<16s16sQQ", self.table, 128, b"n" * 16, b"p" * 16, START + LENGTH, SECTORS - 34)
        self.gpt()
        self.bpb = self.regions[START * SECTOR] = bytearray(SECTOR)
        pack_into("<HBHB", self.bpb, 11, SECTOR, 1, RESERVED, 2)
        pack_into("<IIHHI", self.bpb, 32, LENGTH, FAT, 0x81, 0, 2)
        self.bpb[510:] = b"\x55\xaa"
        self.directory(2, record(b"IGNORED", 123), record(b"EFI", 3))
        # The single VFAT slot ends a cluster; its short entry starts the next.
        slot = bytearray(32)
        slot[0], slot[11] = 0x41, 0x0f
        for byte in b"MICROS~1   ":
            slot[13] = (((slot[13] & 1) << 7) + (slot[13] >> 1) + byte) % 256
        text = "Microsoft\0".encode("utf-16le") + b"\xff" * 6
        slot[1:11], slot[14:26], slot[28:32] = text[:10], text[10:22], text[22:]
        self.directory(3, b"\xe5" * (SECTOR - 32), slot)
        self.link(3, 4)
        self.directory(4, record(b"MICROS~1", 5), record(b"BOOT", 65540))
        self.directory(5, record(b"Boot", 6))
        self.directory(6, record(b"BOOTMGFWEFI", 100, 2345678), record(b"BCD", 200, 65536))
        self.directory(65540, record(b"BOOTAA64EFI", 300, 345678))

    def gpt(self):
        for lba, other, table in [(1, SECTORS - 1, 2), (SECTORS - 1, 1, SECTORS - 33)]:
            data = self.regions[lba * SECTOR] = bytearray(SECTOR)
            pack_into("<8s4I4Q16sQIII", data, 0, b"EFI PART", 65536, 92, 0, 0,
                      lba, other, 34, SECTORS - 34, b"d" * 16, table, 128, 128, crc32(self.table))
            self.seal(data)
            self.regions[table * SECTOR] = self.table.copy()

    @staticmethod
    def seal(header):
        pack_into("<I", header, 16, 0)
        pack_into("<I", header, 16, crc32(header[:92]))

    def link(self, cluster, target):
        pos = (START + RESERVED + FAT) * SECTOR + cluster * 4
        self.regions[pos] = target.to_bytes(4, "little")

    def directory(self, cluster, *entries):
        self.link(cluster, 0xffffffff)
        self.regions[(DATA + cluster - 2) * SECTOR] = bytearray(b"".join(entries).ljust(SECTOR, b"\0"))

    def seek(self, offset, whence=0):
        self.position = (0, self.position, SECTORS * SECTOR)[whence] + offset
        return self.position

    def read(self, size=-1):
        data = self.regions.get(self.position)
        if data is None or len(data) != size:
            raise AssertionError("unexpected read outside allowed metadata")
        self.position += size
        return bytes(data)


class BootTests(unittest.TestCase):
    def setUp(self):
        self.disk = Disk()

    def tearDown(self):
        self.assertFalse(self.disk.closed)
        self.assertEqual(self.disk.tell(), 37)
        self.disk.close()

    def test_valid_active_fat_and_split_name(self):
        self.assertEqual(inspect_boot_files(self.disk), dict(gpt_valid=True, esp_fat32=True, files={
            LOADER: dict(exists=True, size=2345678),
            BCD: dict(exists=True, size=65536),
            FALLBACK: dict(exists=True, size=345678),
        }))

    def test_absent_deleted_empty_and_volume_label(self):
        label = record(b"BOOTMGFWEFI", 100, 42)
        label[11] = 8
        self.disk.directory(6, label, record(b"\xe5OOTMGFWEFI", 100, 70), record(b"BCD", 0, 0))
        self.disk.directory(65540)
        files = inspect_boot_files(self.disk)["files"]
        self.assertEqual(files[LOADER], dict(exists=False, size=None))
        self.assertEqual(files[BCD], dict(exists=True, size=0))
        self.assertEqual(files[FALLBACK], dict(exists=False, size=None))

    def test_no_short_alias_guess(self):
        self.disk.regions[(DATA + 1) * SECTOR][-32 + 13] ^= 1
        files = inspect_boot_files(self.disk)["files"]
        self.assertFalse(files[LOADER]["exists"] or files[BCD]["exists"])
        self.assertTrue(files[FALLBACK]["exists"])

    def test_no_esp(self):
        self.disk.table[:16] = bytes(16)
        self.disk.gpt()
        del self.disk.regions[START * SECTOR]
        result = inspect_boot_files(self.disk)
        self.assertFalse(result["esp_fat32"])
        self.assertTrue(all(not item["exists"] for item in result["files"].values()))

    def test_both_gpt_crcs(self):
        for sector in (1, 2, SECTORS - 1, SECTORS - 33):
            with self.subTest(sector=sector):
                self.disk.gpt()
                self.disk.regions[sector * SECTOR][56] ^= 1
                with self.assertRaisesRegex(ValueError, "CRC"):
                    inspect_boot_files(self.disk)

    def test_conflicting_valid_copies(self):
        backup = self.disk.regions[(SECTORS - 1) * SECTOR]
        backup[56] ^= 1
        self.disk.seal(backup)
        with self.assertRaisesRegex(ValueError, "copies disagree"):
            inspect_boot_files(self.disk)

    def test_gpt_extents_and_budgets(self):
        for offset, fmt, value in [(72, "<Q", START), (80, "<I", 0xffffffff),
                                   (84, "<I", 127), (32, "<Q", SECTORS)]:
            with self.subTest(offset=offset):
                self.disk.gpt()
                header = self.disk.regions[SECTOR]
                pack_into(fmt, header, offset, value)
                self.disk.seal(header)
                with self.assertRaisesRegex(ValueError, "GPT"):
                    inspect_boot_files(self.disk)

    def test_partition_ranges(self):
        for end in (START - 1, START + LENGTH, SECTORS):
            with self.subTest(end=end):
                pack_into("<Q", self.disk.table, 40, end)
                self.disk.gpt()
                with self.assertRaisesRegex(ValueError, "GPT"):
                    inspect_boot_files(self.disk)

    def test_multiple_esps(self):
        self.disk.table[128:144] = ESP
        self.disk.gpt()
        with self.assertRaisesRegex(ValueError, "multiple ESPs"):
            inspect_boot_files(self.disk)

    def test_fat_geometry(self):
        saved = self.disk.bpb.copy()
        for offset, fmt, value in [(13, "B", 3), (32, "<I", LENGTH + 1), (36, "<I", 1),
                                   (40, "<H", 0x82), (44, "<I", 0xfffffff), (510, "B", 0)]:
            with self.subTest(offset=offset):
                self.disk.bpb[:] = saved
                pack_into(fmt, self.disk.bpb, offset, value)
                with self.assertRaises(ValueError):
                    inspect_boot_files(self.disk)

    def test_directory_cycle_even_after_end_marker(self):
        self.disk.link(4, 3)
        with self.assertRaisesRegex(ValueError, "loop"):
            inspect_boot_files(self.disk)
        self.disk.link(4, 0x0ffffff8)
        self.disk.directory(5, record(b"BOOT", 2))
        with self.assertRaisesRegex(ValueError, "loop"):
            inspect_boot_files(self.disk)

    def test_directory_limits_and_bad_links(self):
        for key in ("_MAX_DIR_BYTES", "_MAX_DIR_CLUSTERS"):
            with self.subTest(key=key), patch.object(boot, key, 1):
                with self.assertRaisesRegex(ValueError, "directory budget"):
                    inspect_boot_files(self.disk)
        for target in (0, 1, 70000, 0x0ffffff7):
            self.disk.link(3, target)
            with self.assertRaisesRegex(ValueError, "cluster out of bounds"):
                inspect_boot_files(self.disk)

    def test_file_bounds_and_duplicate(self):
        for entries in ((record(b"BCD", 70000, 1),), (record(b"BCD", 8, 0xffffffff),),
                        (record(b"BCD", 8, 1), record(b"BCD", 9, 2))):
            self.disk.directory(6, *entries)
            with self.assertRaises(ValueError):
                inspect_boot_files(self.disk)

    def test_short_read(self):
        with patch.object(self.disk, "read", return_value=b""):
            with self.assertRaisesRegex(ValueError, "short disk read"):
                inspect_boot_files(self.disk)


if __name__ == "__main__":
    unittest.main()
