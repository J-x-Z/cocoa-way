"""Windows Coast export tests. Mutations are in memory; the real export is read only."""
from hashlib import sha256
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

if sys.flags.isolated or getattr(sys.flags, "safe_path", False):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

from CoastTests import window
import WindowsCoast as wc


REAL = os.environ.get("CW_WINDOWS_COAST_RESULTS")
TAGS = ("AHW", "XHW", "ASW", "XSW", "AOS", "XOS")


def fixture():
    # Reuse the synthetic swapchain rows from the single-log parser regression.
    swap = window(121, 60).replace("sync=1", "sync=0").replace("request=auto", "request=hardware")
    warp = (swap.replace("hardware", "warp").replace("1234 device=abcd", "1414 device=008c")
            .replace("flags=0x0", "flags=0x2").replace("dxgi_software=0 software_hint=0 software=not_reported",
                                                      "dxgi_software=1 software_hint=1 software=yes"))
    off = warp.split("frame,")[0].replace("swapchain", "offscreen")
    off += "".join(f"pixel={i} hash={i+1:016x} nonuniform=1234\n" for i in (0, 60, 120))
    off += "reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0\nexit=0\n"
    files = {name: b"" for name in wc.REQUIRED}
    for tag in TAGS:
        log = {"HW": swap, "SW": warp, "OS": off}[tag[1:]]
        files[tag + ".LOG"] = (log if tag[0] == "A" else log.replace("arm64", "x86_64")).encode()
    files["QA.LOG"] = b"\xff\r\narch=ARM64\r\nAHW=0\r\nXHW=0\r\nASW=0\r\nXSW=0\r\nAOS=0\r\nXOS=0\r\ndone\r\n"
    return files


def run(files, *, exits=None, damage=None):
    pins = {name: dict(bytes=len(data), sha256=sha256(data).hexdigest()) for name, data in files.items()}
    meta = dict(kind="winarm-coast-results-v1", run=1, script="a"*64, disk="b"*64, files=pins,
                exits={**dict.fromkeys(TAGS, 0), **(exits or {})})
    data = {**files, "results.json": json.dumps(meta).encode()}
    if damage:
        data.update(damage)
    with patch.object(wc, "read", side_effect=lambda path: data[path.name]):
        return wc.summarize(".")


class WindowsCoastTests(unittest.TestCase):
    def test_real_windows_run_if_present(self):
        if not REAL:
            self.skipTest("local Windows run unavailable")
        result = wc.summarize(Path(REAL))
        # The second capture includes driver diagnostics as well as the same six scenes.
        captures = {
            (4, 16): "753e37261b758d25625749237f9d59396849120b2e7a9268e63451476404f093",
            (7, 28): "3e028c16321245f1bc3327a489e3be7288ee70db5db4822eb81af2103dbfc683",
        }
        capture = result["run"], result["verified_files"]
        self.assertIn(capture, captures)
        self.assertEqual(result["results_sha256"], captures[capture])
        self.assertFalse(result["hardware_passed"])
        cases = result["cases"]
        self.assertEqual([cases[t]["exit"] for t in TAGS], [1, 1, 0, 0, 0, 0])
        for tag in TAGS[:2]:
            self.assertEqual(cases[tag]["reason"], "software_adapter_rejected")
            self.assertEqual(cases[tag]["create_hr"], "0x00000000")
            self.assertEqual(cases[tag]["device_removed_reason"], "0x00000000")
            self.assertEqual(cases[tag]["adapter"]["name"], "Microsoft Basic Render Driver")
            self.assertFalse(cases[tag]["adapter"]["dxgi_software"])
            self.assertTrue(cases[tag]["adapter"]["software_hint"])
        self.assertEqual(result["warp"]["checks"], [[0, "3949b37aacbb7d8c", 516731],
                                                   [60, "7251cf5c1853a017", 516431],
                                                   [120, "4214907c020bc8a1", 516128]])
        self.assertEqual([cases[t]["present_calls"] for t in TAGS[2:]], [121, 121, 0, 0])

    def test_hardware_success_is_separate_from_warp(self):
        result = run(fixture())
        self.assertTrue(result["hardware_passed"])
        self.assertTrue(result["warp"]["readbacks_match"])
        self.assertFalse(result["warp"]["accelerated"])
        for key in ("fps", "dxgi_return", "present_call_ns", "frame_us_p50"):
            self.assertNotIn(key, json.dumps(result))
        files = fixture()
        files["AHW.LOG"] = files["ASW.LOG"].replace(b"warp", b"hardware").replace(b"hardware_fallback", b"warp_fallback")
        with self.assertRaisesRegex(ValueError, "AHW"):
            run(files)

    def test_create_failure_is_not_software_rejection(self):
        files = fixture()
        files["XHW.LOG"] = files["XHW.LOG"].split(b"create=")[0] + b"create=hardware hr=0x887a0004\nexit=1\n"
        files["QA.LOG"] = files["QA.LOG"].replace(b"XHW=0", b"XHW=1")
        result = run(files, exits={"XHW": 1})
        self.assertFalse(result["hardware_passed"])
        self.assertEqual(result["cases"]["XHW"]["reason"], "create_failed")
        self.assertEqual(result["cases"]["XHW"]["hr"], "0x887a0004")

    def test_rejection_needs_matching_adapter_and_reason(self):
        files = fixture()
        files["QA.LOG"] = files["QA.LOG"].replace(b"AHW=0", b"AHW=1")
        header = files["AHW.LOG"].split(b"compile=")[0]
        failed = (header.replace(b"Test GPU", b"Basic Render")
                  .replace(b"software_hint=0 software=not_reported", b"software_hint=1 software=suspected")
                  + b"error=software_adapter_rejected\ndevice_removed_reason=0x00000000\nexit=1\n")
        files["AHW.LOG"] = failed
        self.assertEqual(run(files, exits={"AHW": 1})["cases"]["AHW"]["reason"], "software_adapter_rejected")
        for old, new in [(b"Basic Render", b"Test GPU"), (b"error=", b"reason="),
                         (b"flags=0x0", b"flags=0x2"), (b"warp_fallback=0", b"warp_fallback=1"),
                         (b"device_removed_reason=0x00000000\n", b"")]:
            files["AHW.LOG"] = failed.replace(old, new)
            with self.subTest(change=old), self.assertRaisesRegex(ValueError, "AHW"):
                run(files, exits={"AHW": 1})

    def test_rehashed_readbacks_must_match_across_cases(self):
        for old, new in [(b"0000000000000079", b"000000000000007a"), (b"nonuniform=1234", b"nonuniform=1235")]:
            files = fixture()
            files["XOS.LOG"] = files["XOS.LOG"].replace(old, new, 1)
            with self.subTest(change=old), self.assertRaisesRegex(ValueError, "XOS: WARP readbacks differ"):
                run(files)

    def test_sha_size_and_required_records(self):
        files = fixture()
        for name, changed in [("ASW.LOG", files["ASW.LOG"].replace(b"1234", b"1235")),
                              ("XHW.ERR", b"unexpected"), ("QA.LOG", b""), ("DISPLAY.TXT", b"x")]:
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "bytes/SHA-256"):
                run(files, damage={name: changed})
        for name in ("XOS.LOG", "ASW.ERR", "XHW.LOG"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                run({k: v for k, v in files.items() if k != name})

    def test_rehashed_invalid_receipts(self):
        for name, old, new in [
            ("QA.LOG", b"ASW=0", b"ASW=1"), ("QA.LOG", b"done", b"XOS=0\ndone"),
            ("QA.LOG", b"done", b""), ("QA.LOG", b"arch=ARM64", b"arch=X64"),
            ("AHW.LOG", b"exit=0", b"exit=1"), ("ASW.LOG", b"exit=0", b"exit=0\nexit=0"),
            ("AOS.LOG", b"arm64", b"x86_64"), ("XOS.LOG", b"0xaa64", b"0x8664"),
            ("XSW.LOG", b"swapchain", b"offscreen"), ("ASW.LOG", b"request=warp", b"request=auto"),
            ("ASW.LOG", b"sample_every=60", b"sample_every=0"), ("XSW.LOG", b"sync=0", b"sync=1"),
            ("AOS.LOG", b"pixel=60", b"pixel=61"), ("XSW.LOG", b"present_ok=121", b"present_ok=120"),
            ("ASW.LOG", b"flags=0x2", b"flags=0x0"), ("XSW.LOG", b"readback_bytes=6220800", b"readback_bytes=0"),
        ]:
            files = fixture()
            self.assertIn(old, files[name])
            files[name] = files[name].replace(old, new, 1)
            with self.subTest(name=name, change=old), self.assertRaises(ValueError):
                run(files)

    def test_exit_types_and_nonzero_warp(self):
        for value in (False, 0.0, "0", 1):
            with self.subTest(value=value), self.assertRaises(ValueError):
                run(fixture(), exits={"ASW": value})
        files = fixture()
        files["QA.LOG"] = files["QA.LOG"].replace(b"ASW=0", b"ASW=1")
        files["ASW.LOG"] = files["ASW.LOG"].replace(b"exit=0", b"exit=1")
        with self.assertRaisesRegex(ValueError, "WARP validation failed"):
            run(files, exits={"ASW": 1})

    def test_extra_cases_cannot_replace_or_shadow_controls(self):
        files = fixture()
        original = run(files)
        files["APERF.LOG"] = b"unrelated performance case"
        files["QA.LOG"] = files["QA.LOG"].replace(b"done", b"APERF=0\ndone")
        self.assertEqual(run(files, exits={"APERF": 0})["cases"], original["cases"])
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            run(files, exits={"asw": 0})
        with self.assertRaisesRegex(ValueError, "duplicate"):
            run(files, damage={"results.json": b'{"files":{"ASW.LOG":1,"ASW.LOG":2}}'})
        files["asw.log"] = files["APERF.LOG"]
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            run(files)
        del files["ASW.LOG"]
        with self.assertRaisesRegex(ValueError, "missing"):
            run(files)


if __name__ == "__main__":
    unittest.main()
