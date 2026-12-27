"""Check the offline sound fixture without booting a guest or opening a device."""
import hashlib
import importlib.util
from pathlib import Path
import re
import stat
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("sound", Path(__file__).with_name("sound.py"))
sound = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(sound)


class Sound(unittest.TestCase):
    def setUp(self):
        if sound.CACHE.resolve() != sound.CACHE or not sound.CACHE.is_dir():
            self.skipTest("requires local target/sound-debs")

    def scratch(self):
        temp = tempfile.TemporaryDirectory(dir=sound.CACHE)
        self.addCleanup(temp.cleanup)
        path = Path(temp.name)
        cache = patch.object(sound, "CACHE", path)
        cache.start()
        self.addCleanup(cache.stop)
        return path

    def test_bad_digest_before_unpack(self):
        source = self.scratch() / sound.DEB
        source.write_bytes(b"not a package")
        with patch.object(sound, "DEB_SIZE", source.stat().st_size), patch("tarfile.open") as unpack:
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                sound.modules()
            unpack.assert_not_called()

    def test_no_overwrite_or_follow(self):
        image = self.scratch() / "Image"
        data = bytes(64)
        image.write_bytes(data)
        with patch.multiple(sound, IMAGE_SIZE=len(data), KERNEL=hashlib.sha256(data).hexdigest()):
            with self.assertRaisesRegex(ValueError, "magic"):
                sound.prepare()
        self.assertEqual(image.read_bytes(), data)
        other = image.rename(image.with_name("other"))
        image.symlink_to(other.name)
        with self.assertRaises(OSError):
            sound.prepare()
        self.assertTrue(image.is_symlink())
        self.assertEqual(other.read_bytes(), data)

    def test_publication_race(self):
        image = self.scratch() / "Image"

        def competing_writer(directory, output):
            output.write(b"new")
            image.write_bytes(b"unrelated")

        with patch.object(sound, "_extract", competing_writer), self.assertRaises(FileExistsError):
            sound.prepare()
        self.assertEqual(image.read_bytes(), b"unrelated")
        self.assertEqual(list(image.parent.iterdir()), [image])

    def test_prepared_image(self):
        image = sound.CACHE / "Image"
        if not image.exists():
            self.skipTest("run sound.py first")
        before = image.lstat()
        self.assertEqual(sound.prepare(), image)
        self.assertEqual(before.st_ino, image.lstat().st_ino)
        self.assertEqual(before.st_size, 37_732_288)
        with image.open("rb") as src:
            self.assertEqual(src.read(64)[56:60], b"ARM\x64")

    def test_module_closure(self):
        if not (sound.CACHE / sound.DEB).exists():
            self.skipTest("requires the pinned arm64 kernel package")
        entries = sound.modules()
        self.assertIsInstance(entries, list)
        self.assertEqual([name for name, _, _ in entries],
                         ["virtio-rng.ko", "soundcore.ko", "snd.ko", "snd-timer.ko", "snd-pcm.ko", "virtio_snd.ko"])
        loaded = set()
        for name, mode, data in entries:
            self.assertEqual(mode, stat.S_IFREG | 0o444)
            self.assertEqual(data[:6], b"\x7fELF\x02\x01")
            self.assertEqual(data[16:20], b"\x01\0\xb7\0")  # ET_REL, EM_AARCH64
            self.assertIn(b"vermagic=6.12.117+deb13-arm64 SMP mod_unload modversions aarch64\0", data)
            self.assertTrue(data.endswith(b"~Module signature appended~\n"))
            module = name[:-3].encode()
            self.assertIn(b"name=" + module.replace(b"-", b"_") + b"\0", data)
            [depends] = re.findall(rb"depends=([^\0]*)\0", data)
            self.assertLessEqual(set(depends.split(b",")) - {b""}, loaded)
            loaded.add(module)
        self.assertIn(b"alias=virtio:d00000019v*\0", entries[-1][2])


if __name__ == "__main__":
    unittest.main()
