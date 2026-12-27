"""Run with python3 -IB tests/hvf/windows/toolmedia/drivercheck/test_drivercheck.py."""

import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from toolmedia import coast, drivercheck as dc, record


def fixture():
    logs = {"DRVCHK.CMD": coast.crlf((dc.HERE / "DRVCHK.CMD").read_text("ascii")),
            "DRVLOG/STATE.LOG": coast.crlf("arch=ARM64\nenvironment=0\ndisplay=0\npci=0\ngpu=0\ndod=1\ndone\n"),
            "DRVLOG/ENV.TXT": b"ARM64", "DRVLOG/DISP.TXT": b"Display",
            "DRVLOG/PCI.TXT": "\u786c\u4ef6 ID:\r\n    PCI\\VEN_1AF4&DEV_1050\r\n".encode("gbk")}
    for tag, stem, kind in (("GPU", "viogpu3d", "3d_candidate"), ("DOD", "viogpudo", "display_only")):
        report = dict(schema="triton.driver.verify.v1", process_arch="arm64", release="v0.6",
                      status=kind, catalog=stem + ".cat", windows_trust="verified",
                      catalog_membership="verified", driver_action_verify="verified",
                      kernel_policy="not_checked", wddm="not_tested", hardware_3d="not_tested",
                      redistribution="not_cleared",
                      checks={n: {"authenticode": "0x00000000", "driver": "0x00000000"}
                              for n in dc.MEMBERS[tag]})
        logs["DRVLOG/" + tag + ".JSN"] = json.dumps(report).encode()
        logs["DRVLOG/" + tag + ".ERR"] = b""
    return logs


class DriverCheck(unittest.TestCase):
    def test_opt_in(self):
        self.assertIsNone(dc.prepare(None))
        self.assertIsNone(dc.prepare(None, enabled=False))
        for flag in (1, "true", None):
            with self.assertRaises(ValueError):
                dc.prepare(None, enabled=flag)

    def test_only_evidence(self):
        raw = fixture()
        for codec in ("gbk", "utf-16-le"):
            raw["DRVLOG/PCI.TXT"] = fixture()["DRVLOG/PCI.TXT"].decode("gbk").encode(codec)
            files, result = dc.collect(raw.__getitem__)
            self.assertEqual(files["DRV-PCI.TXT"], raw["DRVLOG/PCI.TXT"])
            self.assertEqual(result["pci_id"], "observed")
            self.assertEqual(result["reported_verified"], {"GPU": True, "DOD": True})
            self.assertEqual(result["hardware_3d"], "not_tested")
            self.assertEqual(result["kernel_policy"], "not_checked")

    def test_unconfirmed(self):
        raw = fixture()
        gpu = json.loads(raw["DRVLOG/GPU.JSN"])
        gpu["checks"]["viogpu3d.inf"]["driver"] = "0x800B0109"
        raw["DRVLOG/GPU.JSN"] = json.dumps(gpu).encode()
        raw["DRVLOG/DOD.JSN"] = b""
        raw["DRVLOG/PCI.TXT"] = b"PCI\\VEN_1AF4&DEV_10501\r\n"
        files, result = dc.collect(raw.__getitem__)
        self.assertEqual(result["reported_verified"], {"GPU": False, "DOD": False})
        self.assertEqual(result["pci_id"], "not_observed")
        self.assertIn(b"0x800B0109", files["DRV-GPU.JSN"])
        raw = fixture()
        del gpu["checks"]["viogpu3d.inf"]
        raw["DRVLOG/GPU.JSN"] = json.dumps(gpu).encode()
        raw["DRVLOG/STATE.LOG"] = raw["DRVLOG/STATE.LOG"].replace(b"dod=1", b"dod=0").replace(b"pci=0", b"pci=2")
        _, result = dc.collect(raw.__getitem__)
        self.assertFalse(any(result["reported_verified"].values()))
        self.assertEqual(result["pci_id"], "unknown")

    def test_incomplete_or_changed(self):
        for key, data in (("DRVLOG/STATE.LOG", b"arch=ARM64\r\n"), ("DRVCHK.CMD", b"changed"),
                          ("DRVLOG/ENV.TXT", bytes((1 << 20) + 1))):
            raw = fixture()
            raw[key] = data
            with self.assertRaises(ValueError):
                dc.collect(raw.__getitem__)

    def test_batch_scope(self):
        script = fixture()["DRVCHK.CMD"].decode("ascii").lower()
        self.assertIn("md drvlog || goto failed", script)
        self.assertEqual(script.count("pnputil.exe"), 2)
        self.assertEqual(script.count('pnputil.exe" /enum-devices /connected'), 2)
        self.assertIn("/bus pci /deviceids /drivers", script)
        self.assertNotIn("/deviceid ", script)
        self.assertEqual(script.count('reg.exe" query "hklm\\'), 2)
        self.assertEqual(script.count(r'drv06\verify.exe" "%~dp0drv06'), 2)
        for bad in ("powershell", "certutil", "bcdedit", "/install", "/add-driver", "rundll32",
                    "reg add", "accepteula", "%temp%", "%userprofile%", "%*", "qa.cmd"):
            self.assertNotIn(bad, script)

    @unittest.skipUnless(all(p.is_file() for p in (
        coast.MTOOLS, coast.OUT / coast.IMAGE, dc.TARGET / "driver-verify/driver-verify-arm64.exe",
        *(dc.TARGET / "triton-driver" / a[0] for a in dc.ARCHIVES.values()))), "local pinned lab kit absent")
    def test_disposable_fat(self):
        # Keep both the disposable disk and the pinned inputs under this checkout.
        dc.w.external_volume()
        with tempfile.TemporaryDirectory(dir=dc.TARGET) as tmp:
            work = Path(tmp)
            image = work / coast.IMAGE
            shutil.copyfile(coast.OUT / coast.IMAGE, image)
            image.chmod(0o600)
            info = dc.prepare(work, enabled=True)
            self.assertEqual(len(info["files"]), 20)
            self.assertEqual(info["files"]["DRV06/VERIFY.EXE"]["sha256"], dc.VERIFY[1])
            self.assertEqual(coast.mtools(work, "mcopy", "::/DRVCHK.CMD", "-"), fixture()["DRVCHK.CMD"])
            before = dc.w.digest(image)
            with self.assertRaises(ValueError):
                dc.prepare(work, enabled=True)
            self.assertEqual(before, dc.w.digest(image))
            coast.mtools(work, "mcopy", "-D", "s", "-", "::/QA.CMD", data=record.script())
            self.assertEqual(coast.mtools(work, "mcopy", "::/QA.CMD", "-"), record.script())
            for name, data in coast.payload().items():
                self.assertEqual(coast.mtools(work, "mcopy", "::/" + name, "-"), data)
            coast.mtools(work, "mmd", "::/DRVLOG")
            expected = fixture()
            for name in dc.LOGS:
                key = "DRVLOG/" + name
                coast.mtools(work, "mcopy", "-D", "s", "-", "::/" + key, data=expected[key])
            actual = dc.collect(lambda name: coast.mtools(work, "mcopy", "::/" + name, "-"))
            self.assertEqual(actual, dc.collect(expected.__getitem__))


if __name__ == "__main__":
    unittest.main()
