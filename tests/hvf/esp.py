"""Build one reproducible 18 MiB GPT disk with a FAT16 ESP. No host mounts."""
from binascii import crc32
from struct import pack_into
from uuid import UUID

SECTOR = 512
SECTORS = 36 * 1024
START = 2048
VOLUME = 32 * 1024


def disk(efi):
    if not 512 <= len(efi) <= 128 * 1024 or efi[:2] != b"MZ":
        raise ValueError("Expected the small EFI application")
    raw = bytearray(SECTOR * SECTORS)
    pack_into("<B3sB3sII", raw, 446, 0, b"\0\2\0", 0xee, b"\xff" * 3, 1, SECTORS - 1)
    raw[510:512] = b"\x55\xaa"
    ids = [UUID(x).bytes_le for x in (
        "C12A7328-F81F-11D2-BA4B-00A0C93EC93B", "e058d2f5-3293-4aa3-9e65-d01bd57618a4",
        "acc73a4b-7d45-4854-bdd5-1f9b43de13f6")]
    entries = bytearray(128 * 128)
    pack_into("<16s16sQQQ72s", entries, 0, ids[0], ids[1], START, START + VOLUME - 1, 0,
              "Cocoa-Way Test".encode("utf-16le"))
    for here, other, table in [(1, SECTORS - 1, 2), (SECTORS - 1, 1, SECTORS - 33)]:
        pos = here * SECTOR
        pack_into("<8s4I4Q16sQIII", raw, pos, b"EFI PART", 0x10000, 92, 0, 0, here, other,
                  34, SECTORS - 34, ids[2], table, 128, 128, crc32(entries))
        pack_into("<I", raw, pos + 16, crc32(raw[pos:pos + 92]))
        raw[table * SECTOR:(table + 32) * SECTOR] = entries

    # 2 sectors/cluster, 64 sectors/FAT, 512 root directory entries.
    fs = memoryview(raw)[START * SECTOR:(START + VOLUME) * SECTOR]
    pack_into("<3s8sHBHBHHBHHHIIBBBI11s8s", fs, 0, b"\xeb\x3c\x90", b"CWVM1   ",
              512, 2, 1, 2, 512, VOLUME, 0xf8, 64, 63, 255, START, 0, 0x80, 0, 0x29,
              0x4357564d, b"CWLAB      ", b"FAT16   ")
    fs[510:512] = b"\x55\xaa"
    last = 3 + (len(efi) + 1023) // 1024
    for fat in (SECTOR, 65 * SECTOR):
        pack_into("<HHHH", fs, fat, 0xfff8, 0xffff, 0xffff, 0xffff)
        for cluster in range(4, last + 1):
            pack_into("<H", fs, fat + cluster * 2, 0xffff if cluster == last else cluster + 1)

    def entry(where, name, cluster, size=0):
        pack_into("<11sB14xHI", fs, where, name.ljust(11, b" "), 0x20 if size else 0x10,
                  cluster, size)

    data = 161 * SECTOR
    entry(129 * SECTOR, b"EFI", 2)
    for base, cluster, parent in [(data, 2, 0), (data + 1024, 3, 2)]:
        entry(base, b".", cluster)
        entry(base + 32, b"..", parent)
    entry(data + 64, b"BOOT", 3)
    entry(data + 1024 + 64, b"BOOTAA64EFI", 4, len(efi))
    fs[data + 2048:data + 2048 + len(efi)] = efi
    return raw
