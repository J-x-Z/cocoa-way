"""After coast.py, run python3 -IB tests/hvf/windows/toolmedia/test_coast.py.

Read the published disk without mounting. Rebuild in private sibling directories
one at a time (at most 64 MiB of images, including the published one).
"""

import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import tempfile
import unittest


spec = importlib.util.spec_from_file_location("coast_media", Path(__file__).with_name("coast.py"))
media = importlib.util.module_from_spec(spec)
spec.loader.exec_module(media)

ARCHES = {
    "ARM": ("ARM64.EXE", 0xAA64, "359d2a85ed5c565fe05a7670d6d96fd0a373978ea3f08d1d8b0bfa29c8fbb19e"),
    "X64": ("X64.EXE", 0x8664, "e2e8099d66b07087dda30c9ac6c5652b296eea202b643576c7ee6982ea8ceb2b"),
}
PROFILES = {"121": (121, 60, 0), "1800": (1800, 0, 0), "OFF": (121, 60, 1)}


def pin(data):
    return {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}


class CoastTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.image = media.OUT / "coast.raw"
        cls.receipt = media.OUT / "receipt.json"
        for path in (cls.image, cls.receipt):
            if path.resolve(strict=True) != path or path.stat().st_nlink != 1:
                raise ValueError(f"expected a private regular fixture: {path}")
        if cls.image.stat().st_size not in (16 << 20, 32 << 20):
            raise ValueError("wrong whole-disk size")
        cls.raw = cls.image.read_bytes()
        cls.record = json.loads(cls.receipt.read_bytes())
        cls.files = {name: media.mtools(media.OUT, "mcopy", "::/" + name, "-")
                     for name in ["README.TXT", "BIN/ARM64.EXE", "BIN/X64.EXE"] +
                     [f"{arch}-{mode}.CMD" for arch in ARCHES for mode in PROFILES]}

    def check_fat(self, raw):
        self.assertEqual(raw[:440], bytes(440))
        self.assertEqual(raw[440:446], b"CWC1\0\0")
        self.assertEqual((raw[446], raw[450]), (0, 0x0E))
        self.assertEqual(raw[462:512], bytes(48) + b"\x55\xaa")
        start, count = struct.unpack_from("<II", raw, 454)
        self.assertEqual((start, count), (2048, len(raw) // 512 - 2048))
        base = start * 512
        self.assertFalse(any(raw[512:base]))
        boot = raw[base:base + 512]
        self.assertEqual(boot[43:62], b"CWCOAST    FAT16   ")
        self.assertEqual(boot[62:], bytes(448) + b"\x55\xaa")
        self.assertEqual(struct.unpack_from("<II", boot, 28), (2048, 0))
        self.assertEqual(struct.unpack_from("<HBHBHH", boot, 11), (512, 4, 1, 2, 512, count))
        fat_bytes = struct.unpack_from("<H", boot, 22)[0] * 512
        first = base + 512
        root = first + 2 * fat_bytes
        data = root + 512 * 32
        fat = raw[first:first + fat_bytes]
        self.assertEqual(fat, raw[first + fat_bytes:root])
        clusters = (len(raw) - data) // 2048
        self.assertTrue(4085 <= clusters < 65525 and clusters + 2 <= len(fat) // 2)

        # Independently follow FAT16 chains and allow only named 8.3 entries.
        used = set()

        def chain(entry):
            cluster, = struct.unpack_from("<H", entry, 26)
            content = bytearray()
            while cluster < 0xFFF8:
                self.assertTrue(2 <= cluster < clusters + 2 and cluster not in used)
                used.add(cluster)
                pos = data + (cluster - 2) * 2048
                content.extend(raw[pos:pos + 2048])
                cluster, = struct.unpack_from("<H", fat, 2 * cluster)
            return content

        def entries(block):
            result = {}
            for i in range(0, len(block), 32):
                entry = block[i:i + 32]
                if not entry[0]:
                    self.assertFalse(any(block[i:]))
                    break
                name = entry[:8].decode("ascii").rstrip()
                ext = entry[8:11].decode("ascii").rstrip()
                name += "." + ext if ext else ""
                self.assertNotIn(name, result)
                self.assertEqual(entry[22:26], b"\0\0\x21\x28")  # 2000-01-01 UTC
                result[name] = entry
            return result

        files = entries(raw[root:data])
        self.assertEqual(files.pop("CWCOAST")[11], 8)
        folder = files.pop("BIN")
        self.assertEqual(folder[11], 16)
        sub = entries(chain(folder))
        for name in (".", ".."):
            self.assertEqual(sub.pop(name)[11], 16)
        files.update({"BIN/" + name: entry for name, entry in sub.items()})
        self.assertEqual(files.keys(), self.files.keys())
        for name, entry in files.items():
            self.assertEqual(entry[11], 0x21, name)  # read-only + archive
            size, = struct.unpack_from("<I", entry, 28)
            self.assertEqual(size, len(self.files[name]))
            self.assertEqual(chain(entry)[:size], self.files[name], name)

    def test_published_read_only_disk(self):
        self.assertFalse(self.image.stat().st_mode & 0o222)
        self.assertFalse(self.record["guest_executed"])
        self.assertTrue(self.record["attach_read_only"])
        self.assertEqual(pin(self.raw), self.record["image"])
        self.assertEqual({k: pin(v) for k, v in self.files.items()}, self.record["files"])
        self.check_fat(self.raw)

    def test_pinned_consoles_and_reject_swaps(self):
        for tag, (exe, machine, digest) in ARCHES.items():
            data = self.files["BIN/" + exe]
            self.assertEqual(hashlib.sha256(data).hexdigest(), digest)
            offset, = struct.unpack_from("<I", data, 60)
            self.assertEqual(struct.unpack_from("<4sH", data, offset), (b"PE\0\0", machine))
            self.assertEqual(struct.unpack_from("<H", data, offset + 24)[0], 0x20B)
            self.assertEqual(struct.unpack_from("<H", data, offset + 92)[0], 3)
            source = media.SOURCE / self.record["sources"][tag]
            self.assertEqual(source.read_bytes(), data)
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                media.checked_pe(source, machine, "0" * 64)
            with self.assertRaisesRegex(ValueError, "PE32"):
                media.checked_pe(source, machine ^ 1, digest)

    def test_manual_profiles_and_log_isolation(self):
        for arch, (exe, _, _) in ARCHES.items():
            for mode, (frames, every, off) in PROFILES.items():
                tag = f"{arch}-{mode}"
                text = self.files[tag + ".CMD"].decode("ascii")
                lines = text.splitlines()
                self.assertEqual(text, "\r\n".join(lines) + "\r\n")
                self.assertEqual(lines[0:2], ["@echo off", "setlocal EnableExtensions DisableDelayedExpansion"])
                self.assertNotRegex(text.lower(), r"powershell|runas|reg\.exe|schtasks|start |%[1-9*]|del ")
                self.assertIn('if not defined TEMP goto failed', lines)
                self.assertIn('if /i "%TEMP:~0,2%"=="%~d0" goto failed', lines)
                claim = lines.index(fr'set "RUN=%TEMP%\CW-COAST-{tag}-%RANDOM%-%RANDOM%"')
                self.assertEqual(lines[claim + 1:claim + 3],
                                 ['md "%RUN%" || goto failed', 'pushd "%RUN%" || goto failed'])
                cmd = (fr"BIN\{exe} --frames {frames} --sync 0 --driver hardware "
                       f"--sample-every {every} --offscreen {off}")
                redirect = [
                    fr'>"%RUN%\RUN.LOG" echo {cmd}',
                    fr'"%~dp0BIN\{exe}" {cmd.split(" ", 1)[1]} >"%RUN%\COAST.LOG" 2>>"%RUN%\RUN.LOG"',
                    r'>>"%RUN%\RUN.LOG" echo process_exit=%RC%',
                ]
                self.assertEqual([line for line in lines if ">" in line], redirect)
                run = lines.index(redirect[1])
                self.assertGreater(run, claim + 2)
                self.assertEqual(lines[run + 1], 'set "RC=%ERRORLEVEL%"')
                self.assertIn(r'echo Logs: "%RUN%"', lines[run:])
                self.assertIn("exit /b %RC%", lines[run:])
                self.assertEqual(lines[-1], "exit /b 1")

    def test_refuse_existing_or_invalid(self):
        with self.assertRaises(FileExistsError):
            media.publish(16)
        with self.assertRaises(ValueError):
            media.prepare(media.OUT, 64)

    def test_reproducible_and_both_capacities(self):
        for mib in (16, 32):
            with tempfile.TemporaryDirectory(dir=media.OUT) as tmp:
                work = Path(tmp)
                result = media.prepare(work, mib)
                data = (work / "coast.raw").read_bytes()
                self.assertEqual(len(data), mib << 20)
                self.assertEqual(pin(data), result["image"])
                if len(data) == len(self.raw):
                    self.assertTrue(data == self.raw, "disk differs from published bytes")
                    self.assertEqual((work / "receipt.json").read_bytes(), self.receipt.read_bytes())
                else:
                    self.check_fat(data)


if __name__ == "__main__":
    unittest.main()
