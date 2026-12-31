"""Bounded metadata-only checks for the lab's 512-byte LBA, single-ESP disk."""

from binascii import crc32
from struct import Struct, unpack_from
from uuid import UUID


_SECTOR = 512
_HEADER = Struct("<8s4I4Q16sQIII")
_ESP = UUID("c12a7328-f81f-11d2-ba4b-00a0c93ec93b").bytes_le
_MAX_TABLE = 1 << 20
_MAX_DIR_BYTES = 1 << 20
_MAX_DIR_CLUSTERS = 512
_PATHS = (
    "EFI/Microsoft/Boot/bootmgfw.efi",
    "EFI/Microsoft/Boot/BCD",
    "EFI/BOOT/BOOTAA64.EFI",
)


def _check(ok, message):
    if not ok:
        raise ValueError(message)


def _read(fp, offset, size, limit):
    _check(0 <= offset <= limit and 0 < size <= limit - offset, "out of bounds read")
    fp.seek(offset)
    data = fp.read(size)
    _check(len(data) == size, "short disk read")
    return data


def _gpt_copy(fp, sectors, primary):
    here, other = (1, sectors - 1) if primary else (sectors - 1, 1)
    raw = _read(fp, here * _SECTOR, _SECTOR, sectors * _SECTOR)
    (signature, revision, length, checksum, reserved, current, alternate, first, last,
     disk_id, table, count, width, table_crc) = _HEADER.unpack_from(raw)
    _check(signature == b"EFI PART" and revision == 0x10000 and reserved == 0
           and _HEADER.size <= length <= _SECTOR, "invalid GPT header")
    _check(crc32(raw[:16] + bytes(4) + raw[20:length]) == checksum, "GPT header CRC")
    _check((current, alternate) == (here, other) and 2 <= first <= last < sectors - 1,
           "invalid GPT LBA range")
    size = count * width
    _check(0 < count <= 4096 and width >= 128 and not width & (width - 1)
           and size <= _MAX_TABLE, "invalid GPT entry budget")
    end = table + (size + _SECTOR - 1) // _SECTOR
    _check((2 <= table and end <= first) if primary else (last < table and end <= here),
           "GPT entry array out of bounds")
    entries = _read(fp, table * _SECTOR, size, sectors * _SECTOR)
    _check(crc32(entries) == table_crc, "GPT entry CRC")
    return first, last, disk_id, width, entries


def _esp(fp, size):
    _check(size >= 6 * _SECTOR and not size % _SECTOR, "invalid NVMe image length")
    sectors = size // _SECTOR
    primary = _gpt_copy(fp, sectors, True)
    _check(primary == _gpt_copy(fp, sectors, False), "GPT copies disagree")
    first, last, _, width, entries = primary
    partitions = []
    esp = None
    for pos in range(0, len(entries), width):
        kind, guid, start, end = unpack_from("<16s16sQQ", entries, pos)
        if kind == bytes(16):
            continue
        _check(first <= start <= end <= last, "GPT partition out of bounds")
        partitions.append((start, end))
        if kind == _ESP:
            _check(esp is None, "multiple ESPs")
            guid = str(UUID(bytes_le=guid)).upper()
            path = f"HD({pos // width + 1},GPT,{guid},0x{start:X},0x{end - start + 1:X})"
            esp = (start * _SECTOR, (end - start + 1) * _SECTOR, path)
    partitions.sort()
    for left, right in zip(partitions, partitions[1:]):
        _check(left[1] < right[0], "overlapping GPT partitions")
    return esp


def _long_name(slot, short):
    # All allowlisted components fit in one VFAT slot (including the NUL).
    # In particular, MICROS~1 alone is not evidence of a Microsoft directory.
    if not slot or slot[0] != 0x41 or slot[12] or slot[26:28] != bytes(2):
        return None
    checksum = 0
    for byte in short:
        checksum = (((checksum & 1) << 7) + (checksum >> 1) + byte) & 255
    if checksum != slot[13]:
        return None
    text = slot[1:11] + slot[14:26] + slot[28:32]
    for i in range(0, 26, 2):
        if text[i:i + 2] == bytes(2):
            if text[i + 2:] == b"\xff" * (24 - i):
                return text[:i:2].upper()
            return None
        if text[i + 1] or text[i] > 127:
            return None
    return None


class _Fat32:
    def __init__(self, fp, offset, length):
        self.fp, self.offset, self.length = fp, offset, length
        boot = self.read(0, _SECTOR)
        bps, spc, reserved, copies, roots, small, _, fat16 = unpack_from("<HBHBHHBH", boot, 11)
        total, fat_size, flags, version, self.root = unpack_from("<IIHHI", boot, 32)
        _check(boot[510:512] == b"\x55\xaa" and bps == _SECTOR and reserved > 0
               and copies in (1, 2) and not (roots or small or fat16 or version)
               and 1 <= spc <= 128 and not spc & (spc - 1), "invalid FAT32 BPB")
        active = flags & 15 if flags & 0x80 else 0
        start = reserved + copies * fat_size
        _check(active < copies and start < total <= length // bps, "FAT32 extent out of bounds")
        clusters = (total - start) // spc
        _check(65525 <= clusters and clusters + 1 < 0x0ffffff0
               and (clusters + 2) * 4 <= fat_size * bps, "invalid FAT32 cluster count or FAT size")
        self.length = total * bps
        self.fat = (reserved + active * fat_size) * bps
        self.data = start * bps
        self.cluster_size = spc * bps
        self.last = clusters + 1
        self.seen = set()

    def read(self, pos, size):
        _check(pos >= 0, "negative ESP offset")
        return _read(self.fp, self.offset + pos, size, self.offset + self.length)

    def chain(self, cluster):
        # One visited set catches both FAT cycles and cross-linked directories.
        while True:
            _check(2 <= cluster <= self.last, "directory cluster out of bounds")
            _check(cluster not in self.seen, "directory loop or cross-link")
            self.seen.add(cluster)
            _check(len(self.seen) <= _MAX_DIR_CLUSTERS and
                   len(self.seen) * self.cluster_size <= _MAX_DIR_BYTES, "directory budget exceeded")
            yield self.data + (cluster - 2) * self.cluster_size
            cluster = int.from_bytes(self.read(self.fat + 4 * cluster, 4), "little") & 0x0fffffff
            if cluster >= 0x0ffffff8:
                return

    def directory(self, cluster, wanted):
        found = {}
        slot = None
        ended = False
        for pos in self.chain(cluster):
            # Check the remaining FAT links, but never read slots past end-of-directory.
            if ended:
                continue
            block = self.read(pos, self.cluster_size)
            for i in range(0, len(block), 32):
                entry = block[i:i + 32]
                if entry[0] == 0:
                    ended = True
                    break
                attr = entry[11]
                if entry[0] == 0xe5:
                    slot = None
                    continue
                if attr == 0x0f:
                    slot = entry
                    continue
                previous, slot = slot, None
                if attr & 0x08:
                    continue
                base, ext = entry[:8].rstrip(b" "), entry[8:11].rstrip(b" ")
                short = (base + (b"." + ext if ext else b"")).upper()
                long = _long_name(previous, entry[:11])
                key = short if short in wanted else long
                if key not in wanted:
                    continue
                _check(key not in found, "duplicate boot entry")
                hi, lo, size = unpack_from("<H4xHI", entry, 20)
                child = (hi << 16) | lo
                is_dir = isinstance(wanted[key], dict)
                _check(bool(attr & 0x10) == is_dir and not (is_dir and size), "invalid boot entry type")
                _check(2 <= child <= self.last or (not is_dir and not child and not size),
                       "boot entry cluster out of bounds")
                _check(size <= (self.last - 1) * self.cluster_size, "invalid boot file length")
                found[key] = (child, size)
        return found

    def walk(self, cluster, tree, files):
        for name, (child, size) in self.directory(cluster, tree).items():
            node = tree[name]
            if isinstance(node, dict):
                self.walk(child, node, files)
            else:
                files[node] = dict(exists=True, size=size)


def inspect_boot_files(fp, *, include_path=False):
    """Return JSON-ready metadata from a seekable binary stream; retain its position.

    Both GPT copies must validate. A valid GPT without an ESP reports esp_fat32=False.
    Missing entries have size=None. Invalid or ambiguous metadata raises ValueError.
    File lengths are directory metadata, not payload verification or proof of boot.
    """
    position = fp.tell()
    try:
        esp = _esp(fp, fp.seek(0, 2))
        files = {path: dict(exists=False, size=None) for path in _PATHS}
        if esp:
            volume = _Fat32(fp, *esp[:2])
            tree = {}
            for path in _PATHS:
                node = tree
                *parents, name = path.upper().encode("ascii").split(b"/")
                for part in parents:
                    node = node.setdefault(part, {})
                node[name] = path
            volume.walk(volume.root, tree, files)
        result = dict(gpt_valid=True, esp_fat32=esp is not None, files=files)
        if include_path and esp:
            result["boot_path"] = esp[2] + r"/\EFI\Microsoft\Boot\bootmgfw.efi"
        return result
    finally:
        fp.seek(position)
