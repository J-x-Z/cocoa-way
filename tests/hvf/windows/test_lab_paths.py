"""Run with python3 -IBS tests/hvf/windows/test_lab_paths.py. No real runtime or media."""
import os
from pathlib import Path
import plistlib
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lab_paths as paths


class Boundaries(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        paths.external_volume()

    def test_mount_identity(self):
        info = dict(MountPoint=str(paths.VOLUME), Internal=False, FilesystemType="apfs", WritableVolume=True)
        for change in (dict(Internal=True), dict(MountPoint="/"), dict(FilesystemType="other"),
                       dict(WritableVolume=False)):
            with self.subTest(change=change), patch.object(subprocess, "check_output",
                    return_value=plistlib.dumps(info | change)), self.assertRaises(ValueError):
                paths.external_volume()
        with patch.object(paths, "VOLUME", None), self.assertRaises(ValueError):
            paths.external_volume()
        with patch.object(paths, "TARGET", paths.ROOT.parent / "target"), self.assertRaises(ValueError):
            paths.external_volume()

    def test_paths_and_permissions(self):
        with tempfile.TemporaryDirectory(dir=paths.TARGET) as tmp:
            root = Path(tmp)
            folder = paths.target_directory(root / "real", create=True)
            (root / "alias").symlink_to(folder)
            for bad in (root / "alias/child", root / "../child", paths.ROOT):
                with self.assertRaises(ValueError):
                    paths.target_directory(bad, create=True)
            self.assertFalse((folder / "child").exists())
            folder.chmod(0o777)
            with self.assertRaises(ValueError):
                paths.target_directory(folder)
            file = root / "helper"
            file.touch(mode=0o700)
            os.link(file, root / "other")
            with self.assertRaises(ValueError):
                paths.owned(file, root.stat().st_dev, directory=False)

    def test_installations_do_not_fall_back_to_path(self):
        with patch.dict(os.environ, {}, clear=True):
            for lookup in (paths.brew, paths.xcode):
                with self.assertRaises(ValueError):
                    lookup()
        with tempfile.TemporaryDirectory(dir=paths.TARGET) as tmp:
            root = Path(tmp)
            prefix = root / "brew"
            (prefix / "bin").mkdir(parents=True)
            (prefix / "Cellar").mkdir()
            (root / "foreign").touch(mode=0o700)
            (prefix / "bin/tool").symlink_to(root / "foreign")
            with patch.dict(os.environ, HOMEBREW_PREFIX=str(prefix)), self.assertRaises(ValueError):
                paths.installed(paths.brew(), "bin/tool", executable=True)

    def test_reference_and_helper_fail_closed(self):
        api = runpy.run_path(str(paths.ROOT / "scripts/build-winarm-runtime.py"))
        w = api["w"]
        with patch.object(paths, "owned"), patch.object(runpy, "run_path", return_value={}), self.assertRaises(ValueError):
            api["helper"]()
        with patch.object(paths, "owned", side_effect=FileNotFoundError), \
                patch.object(runpy, "run_path") as run, self.assertRaises(FileNotFoundError):
            api["helper"]()
        run.assert_not_called()
        with patch.object(paths, "target_directory"), patch.object(subprocess, "check_output") as git:
            for source, rev in ((paths.ROOT, w.REV), (w.BRIDGE, "wrong")):
                git.return_value = f"{source}\n{rev}\n"
                with self.assertRaises(ValueError):
                    paths.reference(w.BRIDGE, w.REV)
            git.return_value = f"{w.BRIDGE}\n{w.REV}\n"
            paths.reference(w.BRIDGE, w.REV)

    def test_sandbox_write_boundary(self):
        with tempfile.TemporaryDirectory(dir=paths.TARGET) as tmp:
            root = Path(tmp)
            child = paths.target_directory(root / 'space " quoted', create=True)
            command = paths.sandbox(child)
            for file, allowed in ((child / "ok", True), (root / "denied", False)):
                result = subprocess.run([*command, "/usr/bin/touch", file],
                                        stderr=subprocess.PIPE, timeout=10)
                self.assertEqual(result.returncode == 0, allowed)
                self.assertEqual(file.exists(), allowed)


if __name__ == "__main__":
    unittest.main()
