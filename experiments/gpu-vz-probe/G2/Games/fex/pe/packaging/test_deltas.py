"""Small offline regression tests. No Wine, compiler, toolchain or lab inputs."""
import io
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import deltas as d


class DeltaTests(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(dir=d.HERE)
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.files = {"pins.json": b"{}\n", d.WIN + d.DLL: b"fixture"}
        self.data = d.pack(d.BOOTSTRAP, self.files)

    def pair(self, data, sidecar=None):
        path = self.root / (d.BOOTSTRAP + ".tar.gz")
        with path.open("xb") as out:
            out.write(data)
        with path.with_suffix(".gz.sha256").open("xb") as out:
            out.write(d.manifest({path.name: d.digest(data)}) if sidecar is None else sidecar)
        return path

    def test_deterministic_archive(self):
        self.assertEqual(self.data, d.pack(d.BOOTSTRAP, dict(reversed(self.files.items()))))
        with tarfile.open(fileobj=io.BytesIO(self.data)) as archive:
            self.assertTrue(all(m.isfile() and m.mode == 0o644 and m.mtime == 0 for m in archive))
        unpacked = {}
        d.archive(self.pair(self.data), d.BOOTSTRAP, d.digest(self.data), unpacked.__setitem__)
        self.assertEqual(unpacked, self.files)

    def test_wrong_pin_and_sidecar(self):
        path = self.pair(self.data, b"incorrect\n")
        with self.assertRaisesRegex(SystemExit, "archive hash"):
            d.archive(path, d.BOOTSTRAP, "0" * 64, self.fail)
        with self.assertRaisesRegex(SystemExit, "sidecar"):
            d.archive(path, d.BOOTSTRAP, d.digest(self.data), self.fail)

    def test_inner_manifest_even_if_outer_hash_matches(self):
        with patch.object(d, "manifest", return_value=b"incorrect\n"):
            bad = d.pack(d.BOOTSTRAP, self.files)
        with self.assertRaisesRegex(SystemExit, "internal manifest"):
            d.archive(self.pair(bad), d.BOOTSTRAP, d.digest(bad), lambda *_: None)

    def test_existing_pair_or_dangling_link_is_not_replaced(self):
        for name in d.PINS:
            for suffix in (".tar.gz", ".tar.gz.sha256"):
                with (self.root / (name + suffix)).open("xb") as f:
                    f.write(b"fixture")
        output = self.root / "new"
        d.publish(self.root, output)
        before = {p: p.stat().st_ino for p in output.iterdir()}
        self.assertEqual(len(before), 4)
        with self.assertRaises(FileExistsError):
            d.publish(self.root, output)
        self.assertEqual(before, {p: p.stat().st_ino for p in output.iterdir()})
        link = self.root / "link"
        link.symlink_to("absent")
        with self.assertRaises(FileExistsError):
            d.publish(self.root, link)
        self.assertTrue(link.is_symlink())


if __name__ == "__main__":
    unittest.main()
