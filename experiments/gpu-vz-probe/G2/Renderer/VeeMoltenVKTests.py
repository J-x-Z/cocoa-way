"""Offline selection tests: no Host, driver, Vulkan, VM or renderer processes."""
from contextlib import redirect_stderr
import hashlib
import io
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import Run
from Renderer import VeeMoltenVK as vee


class SelectionTests(unittest.TestCase):
    def parse(self, *flags):
        return Run.parse_args(["--name", "renderer-test", "--build", "/unused", *flags])[1]

    def test_cli(self):
        self.assertFalse(self.parse("--guest-wire").vee_mvk_build)
        self.assertFalse(self.parse("--guest-wire", "--kosmickrisp-build", "job.json").vee_mvk_build)
        self.assertTrue(self.parse("--guest-wire", "--vee-mvk-build").vee_mvk_build)
        for flags in ([], ["--queue"], ["--guest-wire", "--timeline-build"],
                      ["--guest-wire", "--kosmickrisp-build", "job.json"]):
            with self.subTest(flags=flags), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                self.parse("--vee-mvk-build", *flags)

    def test_load_receipt(self):
        self.assertTrue(vee.loaded("setup\n" + vee.MARKER + "\n"))
        for raw in ("", vee.MARKER + "0", vee.MARKER.replace(vee.LIBRARY_SHA256, "0" * 64),
                    vee.MARKER + "\n" + vee.MARKER, vee.MARKER + "\nG2_VKR_PROVIDER driver_id=28",
                    vee.MARKER + "\nG2_VEE_MVK_REJECT"):
            self.assertFalse(vee.loaded(raw))


class ProviderTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parent)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.lib = vee.library_dir(self.root)
        self.lib.mkdir(parents=True, mode=0o700)
        pins = {}
        for name in vee.PINS:
            data = name.encode()
            (self.lib.parent / name).write_bytes(data)
            pins[name] = hashlib.sha256(data).hexdigest()
        for name in vee.ALIASES:
            (self.lib / name).symlink_to(vee.LIBRARY)
        self.enterContext(patch.object(vee, "PINS", pins))
        self.enterContext(patch.dict(os.environ, {}, clear=True))
        self.receipt = {"pass": True, "changed_inputs": [], "vee_mvk": True, "vee_mvk_loaded": True,
                        "build": str(self.root / ".build/renderer-native-20261105/out-thread"),
                        "hashes": vee.inputs(self.root)}

    def test_canonical_inputs_and_environment(self):
        self.assertEqual(vee.environment(self.root, self.receipt), {"DYLD_LIBRARY_PATH": str(self.lib)})
        self.assertFalse(os.environ)
        self.assertEqual(len(self.receipt["hashes"]), 3)
        for filename in self.receipt["hashes"]:
            self.assertEqual(Path(filename), Path(filename).resolve())

    def test_stale_or_mixed_receipt(self):
        for change in ({"vee_mvk": False}, {"vee_mvk_loaded": False}, {"pass": False},
                       {"timeline": True}, {"kosmickrisp": True}, {"build": "/other"},
                       {"hashes": {}}, {"changed_inputs": ["unexpected"]}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                vee.environment(self.root, self.receipt | change)

    def test_alias_and_inventory(self):
        alias = self.lib / vee.ALIASES[0]
        alias.unlink()
        alias.symlink_to(self.lib / vee.LIBRARY)
        with self.assertRaises(ValueError):
            vee.inputs(self.root)
        alias.unlink()
        alias.symlink_to(vee.LIBRARY)
        (self.lib / "unrelated.dylib").touch()
        with self.assertRaises(ValueError):
            vee.inputs(self.root)

    def test_changed_inputs_and_overrides(self):
        for name in ("DYLD_LIBRARY_PATH", "VK_DRIVER_FILES", "MVK_CONFIG_DEBUG", "MESA_SHADER_CACHE_DIR"):
            with patch.dict(os.environ, {name: "/other"}), self.assertRaises(ValueError):
                vee.inputs(self.root)
        for name in vee.PINS:
            path = self.lib.parent / name
            path.write_bytes(b"changed")
            with self.subTest(file=name), self.assertRaises(ValueError):
                vee.inputs(self.root)
            path.write_bytes(name.encode())


if __name__ == "__main__":
    unittest.main()
