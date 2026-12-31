"""Read-only unit tests: python3 -I -B -S test_prepare.py"""
import hashlib
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import prepare as p


class BridgeTests(unittest.TestCase):
    def setUp(self):
        self.out = p.TARGET / "venus-local-fixture"
        self.prefix = self.out / "prefix"
        self.contract = p.interface(self.prefix)
        self.receipt = self.out / "bridge.json"
        self.raw = json.dumps({
            "schema": "cw-venus-host-v1", "revision": p.REV,
            "runtime_sha256": {"lib": "original"}, "interface": self.contract
        }).encode()
        self.pin = hashlib.sha256(self.raw).hexdigest()

    def test_opt_in_only(self):
        self.assertEqual(self.contract["cargo_args"], ["--features", "venus"])
        self.assertEqual(self.contract["build_env"], {"BRIDGEVM_VENUS_PREFIX": str(self.prefix)})
        env = self.contract["renderer_env"]
        self.assertEqual(env["NPT_D3D11_LIBRARY_PATH"], env["NPT_DXGI_LIBRARY_PATH"])
        self.assertEqual(env["DXMT_SHADER_CACHE"], "0")
        self.assertFalse(any(k.startswith(("DYLD_", "BRIDGEVM_")) for k in env))

    def test_receipt_pin_and_runtime_both_required(self):
        with patch.object(Path, "read_bytes", return_value=self.raw), \
                patch.object(p, "artifacts", return_value={"lib": "original"}) as artifacts:
            with self.assertRaisesRegex(ValueError, "pin"):
                p.checked_interface(self.receipt, "0" * 64)
            artifacts.assert_not_called()
            self.assertEqual(p.checked_interface(self.receipt, self.pin), self.contract)
            artifacts.return_value = {"lib": "different"}
            with self.assertRaisesRegex(ValueError, "runtime"):
                p.checked_interface(self.receipt, self.pin)

    def test_linker_alias_cannot_escape(self):
        with patch.object(Path, "is_symlink", return_value=True), \
                patch.object(Path, "readlink", return_value=Path("/other/libvirglrenderer.1.dylib")):
            with self.assertRaisesRegex(ValueError, "alias"):
                p.artifacts(self.prefix)

    def test_worker_and_fence_must_be_real(self):
        lib = self.prefix / "lib" / p.DXMT.name
        worker = (f"loaded D3D11 library: {lib}\nloaded DXGI library: {lib}\n"
                  "backend library: directx-native ABI 1\ncreated Neptune context 7 (cw-local-npt)\n")
        marker = 'CW_BRIDGE {"cpu_fence":41}\n'
        dxmt = "dxmt abi=1 hr=0x00000000 level=0xb000 device=1 immediate=1"
        mvk = "mvk private=1 instance_proc=1"
        with patch.object(Path, "read_text") as read:
            read.side_effect = [worker + marker, dxmt, mvk]
            self.assertEqual(p.evidence(self.out), {"cpu_fence": 41})
            for log in ("", worker + "context_create_fence ctx=7 ring=0 fence=41 ret=-1\n",
                        worker.replace(str(lib), "/foreign"), worker + "submit_fence(ring 0) failed\n"):
                read.side_effect = [log + marker, dxmt, mvk]
                with self.assertRaises(ValueError):
                    p.evidence(self.out)


if __name__ == "__main__":
    unittest.main()
