"""In-memory provider receipts only. No Host, driver, clone or evidence writes."""
import hashlib
import io
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import KosmicKrisp
from Renderer import VeeMoltenVK as vee
import VenusGraphicsReceipt as receipts


class ProviderTests(unittest.TestCase):
    root = Path("/fixture/G2")
    namespace = "metal-vz-graphics-fex-veneer-123"

    def setUp(self):
        self.env = {"DYLD_LIBRARY_PATH": str(vee.library_dir(self.root))}
        self.pins = receipts.vee_pins(self.root)
        self.enterContext(patch.object(vee, "inputs", return_value=self.pins))
        self.inputs = dict.fromkeys(receipts.vee_sources(self.root), "source") | self.pins
        self.compiled = {"pass": True, "vee_mvk": True, "vee_mvk_loaded": True, "changed_inputs": [],
                         "build": str(self.root / ".build/renderer-native-20261105/out-thread"),
                         "hashes": self.inputs}
        self.ready = {"vee_mvk": True, "fex_vk": "veneer", "artifacts_sha256": self.inputs}

    def test_preflight(self):
        check = receipts.provider_environment
        self.assertEqual(check(self.root, self.compiled, "veneer"), self.env)
        self.assertEqual(check(self.root, self.compiled, "veneer", ready=self.ready), self.env)
        for change in ({"kosmickrisp": True}, {"timeline": True}, {"vee_mvk_loaded": False},
                       {"vee_mvk": False}, {"hashes": self.pins}, {"changed_inputs": ["changed"]}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                check(self.root, self.compiled | change, "veneer")
        for ready in ({}, self.ready | {"artifacts_sha256": self.pins}):
            with self.assertRaises(ValueError):
                check(self.root, self.compiled, "veneer", ready=ready)

    def test_solid_requires_pinned_kk_before_stage_and_run(self):
        tree = self.root / ".build/kk"
        sdk = {str(tree / "macOS" / p): sha for p, sha in KosmicKrisp.SDK.items()}
        kk = {"build": str(tree / "out"), "kosmickrisp": True, "hashes": sdk}
        stock = {"hashes": {}}
        check = receipts.provider_environment
        for ready in (None, {"artifacts_sha256": sdk}):
            self.assertEqual(check(self.root, stock, "veneer", ready=ready), {})
            self.assertEqual(check(self.root, kk, "solid", ready=ready), {})
            for bad in (stock, self.compiled, kk | {"hashes": {}}, kk | {"vee_mvk": True}):
                with self.assertRaisesRegex(ValueError, "SOLID"):
                    check(self.root, bad, "solid", ready=ready)
        with self.assertRaisesRegex(ValueError, "SOLID"):
            check(self.root, kk, "solid", ready={"artifacts_sha256": {}})

    def test_no_fallback(self):
        stock = {"DYLD_LIBRARY_PATH": str(self.root / "opt/molten-vk/lib")}
        icd = "/test/libkosmickrisp_icd.json"
        kk = {"VK_DRIVER_FILES": icd}
        marker = "G2_VKR_PROVIDER driver_id=28 import=host_allocation"
        name = receipts.renderer_name
        self.assertEqual(name(kk, "", {icd: "sha"}, rejected=True), "KosmicKrisp")
        for env, raw, hashes in ((self.env, vee.MARKER, {}), (self.env | kk, vee.MARKER, self.pins),
                                 (self.env, vee.MARKER + "\n" + marker, self.pins),
                                 (stock, vee.MARKER, {}), (stock, "", self.pins),
                                 (kk, marker + "\n" + vee.MARKER, {icd: "sha"}),
                                 (self.env, "G2_VEE_MVK_REJECT", self.pins)):
            with self.assertRaises(ValueError):
                name(env, raw, hashes, root=self.root, rejected=True)

    def test_verified_run_and_early_rejection(self):
        root = self.root
        build, evidence = root / ".build" / self.namespace, root / "evidence" / self.namespace
        host, disk = build / "g2-host", build / "root.ext4"
        stage = root / "evidence/venus-graphics-stage123-readiness.json"
        receipt = root / "evidence/renderer-vee/receipt.json"
        log = root / "evidence/run123.log"
        attempt = {"run": "run123", "profile": "venus-graphics", "disk": str(disk),
                   "owned_environment": self.env, "vee_mvk_readiness": str(stage)}
        cmd = [str(host), "--allow-boot", "--root", str(root), "--image", str(disk), "--kernel",
               "/kernel", "--initrd", "/initrd", "--venus-graphics-lab", "--namespace", self.namespace]
        data = {log.with_suffix(".log.json"): json.dumps({"command": cmd})}
        self.enterContext(patch.object(receipts, "clone_record"))
        self.enterContext(patch.object(receipts, "stopped"))
        self.enterContext(patch.object(receipts, "lab_paths", return_value=(build, evidence)))
        self.enterContext(patch.object(receipts, "checked", side_effect=Path))
        self.enterContext(patch.object(Path, "read_text", lambda p, **_: data[p]))
        self.enterContext(patch.object(Path, "open", lambda p, *_: io.BytesIO(data.get(p, "").encode())))
        # Rehash synthetic bytes through the same manifest loop as a real boot.
        empty = hashlib.sha256(b"").hexdigest()
        self.enterContext(patch.object(vee, "PINS", dict.fromkeys(vee.PINS, empty)))
        self.pins.update(receipts.vee_pins(root))
        self.inputs.update(dict.fromkeys(self.inputs, empty))
        data[receipt] = json.dumps(self.compiled)
        artifacts = self.inputs | {str(receipt): hashlib.sha256(data[receipt].encode()).hexdigest(),
                                   str(host): empty, str(root / "VenusGraphicsReceipt.py"): empty}
        data[stage] = json.dumps(self.ready | {"guest_control_and_compile_receipt": str(receipt),
                                              "artifacts_sha256": artifacts, "signed_host": str(host)})
        hashes = artifacts | {str(stage): hashlib.sha256(data[stage].encode()).hexdigest()}
        for key in ("G2/Guest/venus-icd-run.sh", "G2/Guest/venus-graphics-run.sh", "scripts/g2-run.py",
                    str(build / "icd-inputs.sha256"), str(evidence / "clone.json"), "/kernel", "/initrd"):
            hashes[key] = empty

        def verify(raw):
            data[log] = raw
            data[build / "boot-attempt.json"] = json.dumps(attempt)
            data[evidence / "run123.sources.json"] = json.dumps(hashes)
            return receipts.verify_run(root, self.namespace, "run123", "venus-graphics", set(),
                                       allow_rejection=True)[-1]

        self.assertEqual(verify(vee.MARKER)["renderer"], "VeeMoltenVK")
        for raw in ("CW_PE_FAIL create", vee.MARKER + "\nCW_PE_FAIL create"):
            job = verify(raw)
            self.assertIsNone(job["renderer"])
            self.assertEqual(job["requested_renderer"], "VeeMoltenVK")
        for raw in ("", vee.MARKER + "\n" + vee.MARKER, "G2_VEE_MVK_REJECT\nCW_PE_FAIL create"):
            with self.assertRaises(ValueError):
                verify(raw)
        validator = str(root / "VenusGraphicsReceipt.py")
        del hashes[validator]
        with self.assertRaisesRegex(ValueError, "inconsistent"):
            verify(vee.MARKER)
        hashes[validator] = empty
        del hashes[str(receipt)]
        with self.assertRaisesRegex(ValueError, "receipt binding"):
            verify(vee.MARKER)


if __name__ == "__main__":
    unittest.main()
