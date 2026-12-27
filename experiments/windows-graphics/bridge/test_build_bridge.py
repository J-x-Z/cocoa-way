"""Read-only QA contract tests. Run with python3 -I -B -S test_build_bridge.py."""
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_bridge as b


RECEIPT = b.TARGET / "venus-local-fixture/bridge.json"
PREFIX = RECEIPT.parent / "prefix"
CANDIDATE = b.TARGET / "winarm-build-fixture/Contents"
PIN = "380bf0d1c6c614e4935425b70b3da80b737a318aec4cab7877a73fd43bdafec3"


class BridgeTests(unittest.TestCase):
    def test_patch_modes_and_pins(self):
        names = ["keyboard", "nvme-setup", "readonly-source", "input-socket", "frame-notify"]
        for interactive, notify, count in [(False, False, 2), (True, False, 4), (True, True, 5)]:
            self.assertEqual([n for n, _ in b.patches(interactive, notify)], names[:count])
        with self.assertRaises(ValueError):
            b.patches(False, True)
        for name, pin in b.patches(True, True):
            self.assertEqual(b.w.digest(b.ROOT / f"native/hvf/patches/{name}.patch"), pin)

    def test_only_checked_renderer_search_path(self):
        load = "Load command 0\n cmd LC_LOAD_DYLIB\n name @rpath/libvirglrenderer.1.dylib (offset 24)\n"
        path = f"Load command 1\n cmd LC_RPATH\n path {PREFIX}/lib (offset 12)\n"
        b.check_link(load + path, prefix=PREFIX)
        for text in (load, load + path + path, load + path.replace(str(PREFIX), "/other"),
                     load + path + "Load command 2\n cmd LC_DYLD_ENVIRONMENT\n",
                     load.replace("@rpath", "/other") + path):
            with self.assertRaises(ValueError):
                b.check_link(text, prefix=PREFIX)

    def test_overlay_preserves_board_and_pass_fds(self):
        lab = b.TARGET / "winarm-fixture"
        run = lab / "runs/000001"
        env = b.w.environment(lab, run, "system", None, None)
        del env["BRIDGEVM_INPUT_CONTROL"]
        env.update(CW_INPUT_FD="10", CW_FRAME_NOTIFY_FD="11")
        overlay = b.graphics_env(b.venus.interface(PREFIX))
        self.assertEqual(set(overlay) & env.keys(), {"BRIDGEVM_RAMFB"})
        self.assertEqual((env | overlay)["BRIDGEVM_RAMFB"], "1")
        self.assertEqual(overlay["BRIDGEVM_VIRTIO_GPU_PCI_DEVICE_ID"], "0x1050")
        self.assertEqual(overlay["BRIDGEVM_VIRTIO_GPU_HOSTMEM_MIB"], "512")
        self.assertEqual(overlay["BRIDGEVM_VIRTIO_GPU"], overlay["BRIDGEVM_VIRTIO_GPU_3D"])
        self.assertEqual(overlay["NPT_BACKEND"], "dxmt")
        self.assertNotIn("BRIDGEVM_VIRTIO_GPU_3D_BIND_ID", overlay)
        for key, value in overlay.items():
            self.assertFalse(key.startswith(("DYLD_", "CW_")))
            if key.endswith("_LIBRARY_PATH") or key in ("VK_ICD_FILENAMES", "RENDER_SERVER_EXEC_PATH"):
                self.assertTrue(Path(value).is_relative_to(PREFIX))

    def test_reject_non_stage_and_wrong_hash(self):
        with self.assertRaises(ValueError):
            b.check_candidate(b.TARGET / "winarm-fixture/Contents", PIN, RECEIPT)
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            b.check_candidate(CANDIDATE, "", RECEIPT)
        with patch.object(b.w, "node"), patch.object(b.w, "pinned", side_effect=ValueError("unrecognized")) as pin:
            with self.assertRaisesRegex(ValueError, "unrecognized"):
                b.check_candidate(CANDIDATE, "0" * 64, RECEIPT)
            pin.assert_called_once_with(CANDIDATE / b.w.HELPER, b.w.HELPER, expected="0" * 64)

    def test_no_private_defaults(self):
        with patch.object(sys, "argv", ["build_bridge.py", "--check"]), redirect_stderr(StringIO()), \
                self.assertRaises(SystemExit) as error:
            b.main()
        self.assertEqual(error.exception.code, 2)
        with patch.object(b.w, "node"), patch.object(b.venus, "checked_interface",
                side_effect=ValueError("receipt pin mismatch")) as check:
            with self.assertRaisesRegex(ValueError, "receipt pin"):
                b.stack(RECEIPT)
            check.assert_called_once_with(RECEIPT, b.PIN)

    def test_candidate_check_is_read_only(self):
        result = StringIO()
        expected = b.graphics_env(b.venus.interface(PREFIX))
        args = ["build_bridge.py", "--check", str(CANDIDATE), "--receipt", str(RECEIPT),
                "--helper-sha256", PIN]
        with patch.object(sys, "argv", args), patch.object(b.w, "external_volume"), \
                patch.object(b.os, "umask", side_effect=AssertionError("unexpected umask change")), \
                patch.object(b, "build", side_effect=AssertionError("unexpected build")), \
                patch.object(b.venus, "run", side_effect=AssertionError("unexpected write")), \
                patch.object(b, "check_candidate", return_value=expected) as check, redirect_stdout(result):
            b.main()
        check.assert_called_once_with(CANDIDATE, PIN, RECEIPT)
        self.assertEqual(json.loads(result.getvalue()), expected)


if __name__ == "__main__":
    unittest.main()
