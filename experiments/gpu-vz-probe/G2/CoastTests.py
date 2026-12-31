"""Coast parser regression only. Generated ARM64 stdout is not hardware evidence."""
import hashlib
from pathlib import Path
import unittest

from Games.coast import parse, parse_warp


LOGS = Path(__file__).parent / ".build/wine-control-20261226"
REAL = {
    "1798365220115696000": "59915a70494b46aa4ec0504878d93bdfb81e4fd2eca2d18d8c80876f49f2b961",
    "1798366081345041000": "1a694a149c122a3f0eef40030714f50e448629e8f13aee1159de2f9aca5b7794",
    "1798366098437677000": "90e740b4f7c9be8e387ac598e199496b6178584b16d4cc42f6b16a8839bcfdb3",
}
HEADER = """scene=coast-v1 arch=arm64 size=960x540 period=960 frames={} sync=1 sample_every={} request=auto
wow64_process_machine=0x0000 native_machine=0xaa64
target=swapchain
create=hardware hr=0x00000000
adapter="Test GPU" vendor=1234 device=abcd luid=0123456789abcdef flags=0x0 feature_level=0xa100
driver=hardware warp_fallback=0 dxgi_software=0 software_hint=0 software=not_reported dxgi_driver_version=unknown version_hr=0x80004005
compile=vs_4_0 hr=0x00000000 us=25.123
shader=vs_4_0 bytecode=800 create_hr=0x00000000
compile=ps_4_0 hr=0x00000000 us=50.567
shader=ps_4_0 bytecode=1024 create_hr=0x00000000
qpc_hz=1000000000 readback_bytes_per_sample=2073600
frame,frame_us,draw_us,readback_us,present_us,present_hr,rgba8_fnv1a64,different_from_first_pixel"""


def window(n=4, every=2):
    rows = [HEADER.format(n, every)]
    samples = elapsed = 0
    for i in range(n):
        sample = every and (i % every == 0 or i == n - 1)
        pix = f"{i+1:016x},1234" if sample else ","
        samples += bool(sample)
        # Only the long fixture has outliers; both are above its p99.
        us = (25000 if i == 0 else 40000 if i == n-1 else 10000) if n >= 1000 else 10000
        elapsed += us
        rows.append(f"{i},{us}.000,10.000,{int(bool(sample))}.000,3.123,0x00000000,{pix}")
    rows += [f"reason=complete attempted_present={n} present_ok={n} samples={samples} "
             f"readback_bytes={samples*2073600} elapsed_us={elapsed}.000",
             "frame_us_p50=10000.000 p95=10000.000 p99=10000.000 mode=" +
             ("validation" if every else "performance"), "exit=0"]
    return "\r\n".join(rows) + "\r\n"


class CoastTests(unittest.TestCase):
    def test_warp_is_a_separate_software_control(self):
        log = (window().replace("request=auto", "request=warp")
               .replace("create=hardware", "create=warp").replace("driver=hardware", "driver=warp")
               .replace("vendor=1234 device=abcd", "vendor=1414 device=008c").replace("flags=0x0", "flags=0x2")
               .replace("dxgi_software=0 software_hint=0 software=not_reported",
                        "dxgi_software=1 software_hint=1 software=yes"))
        self.assertEqual(parse_warp(log)["adapter"]["software"], "yes")
        with self.assertRaises(ValueError):
            parse(log)
        for invalid in (window(), log.replace("request=warp", "request=auto"),
                        log.replace("1414", "1415"), log.replace("warp_fallback=0", "warp_fallback=1")):
            with self.assertRaises(ValueError):
                parse_warp(invalid)

    def test_real_receipts_if_present(self):
        runs = []
        for stamp, digest in REAL.items():
            path = LOGS / f"coast-{stamp}.log"
            if not path.exists():
                self.skipTest("local Wine receipts unavailable")
            data = path.read_bytes()
            self.assertEqual(hashlib.sha256(data).hexdigest(), digest)
            runs.append(parse(data.decode()))
        off, validation, perf = runs
        self.assertEqual((off["arch"], off["target"], off["present_calls"]), ("x86_64", "offscreen", 0))
        self.assertIsNone(off["dxgi_return"])
        self.assertIsNone(off["present_call_ns"])
        self.assertEqual(off["pixels"], validation["pixels"])
        self.assertEqual(off["pixels"]["checks"], [[0, "9ab4e200a65b44be", 516713],
                                                   [60, "34da59892f50a52a", 516411],
                                                   [120, "ba357d2f39001740", 516109]])
        self.assertEqual(validation["dxgi_return"]["all"]["frame_ns"]["p50"], 301100)
        self.assertEqual(perf["pixels"]["samples"], 0)
        self.assertEqual(perf["present_call_ns"]["steady"]["p99"], 14194700)
        self.assertEqual(perf["dxgi_return"]["steady"]["low_01pct_fps"], 34.944)

    def test_arm64_and_last_sample(self):
        result = parse(window().replace("shader=vs_4_0", "compiler=vs_4_0 warning X1234\r\n\r\nshader=vs_4_0"))
        self.assertEqual((result["arch"], result["native_machine"]), ("arm64", "0xaa64"))
        self.assertEqual(result["adapter"]["feature_level"], "0xa100")
        self.assertEqual(result["adapter"]["version_hr"], "0x80004005")
        self.assertEqual(result["shaders"]["vs_4_0"]["compile_us"], 25.123)
        self.assertEqual([c[0] for c in result["pixels"]["checks"]], [0, 2, 3])
        self.assertEqual(result["present_call_ns"]["all"]["p50"], 3123)
        self.assertIsNone(result["dxgi_return"]["steady"])
        self.assertIsNone(parse(window(1, 0))["dxgi_return"]["all"])

    def test_offscreen_repeat_and_incomplete_receipts(self):
        header = HEADER.format(961, 960).split("frame,")[0]
        raw = header.replace("swapchain", "offscreen").replace("sync=1", "sync=0") + (
            "pixel=0 hash=abcdef0123456789 nonuniform=500000\n"
            "pixel=960 hash=abcdef0123456789 nonuniform=500000\n"
            "reason=complete draws=961 samples=2 readback_bytes=4147200 present_calls=0\nexit=0\n")
        self.assertEqual(parse(raw)["pixels"]["distinct_hashes"], 1)
        for a, b in [("sync=0", "sync=1"), ("pixel=960", "pixel=959"), ("draws=961", "draws=960"),
                     ("present_calls=0", "present_calls=1"), ("500000", "518400"), ("exit=0", "")]:
            with self.subTest(change=(a, b)), self.assertRaises(ValueError):
                parse(raw.replace(a, b, 1))

    def test_return_boundaries(self):
        result = parse(window(1001, 0))
        gaps, calls = result["dxgi_return"], result["present_call_ns"]
        self.assertEqual(result["start_to_first_return_ns"], 25000000)
        self.assertEqual(gaps["all"]["frame_ns"]["n"], 1000)
        self.assertEqual(gaps["warmup"]["frame_ns"]["n"], 59)
        self.assertEqual(gaps["steady"]["frame_ns"]["n"], 940)
        self.assertEqual((calls["warmup"]["n"], calls["steady"]["n"]), (60, 941))
        self.assertEqual(gaps["all"]["low_1pct_fps"], 76.923)
        self.assertEqual(gaps["all"]["low_01pct_fps"], 25)
        self.assertIsNone(gaps["steady"]["low_01pct_fps"])
        self.assertIsNone(parse(window(1000, 0))["dxgi_return"]["all"]["low_01pct_fps"])

    def test_reject_inconsistent_evidence(self):
        raw = window()
        for a, b in [
            ("arch=arm64", "arch=x86"), ("request=auto", "request=warp"),
            ("create=hardware", "create=hardware hr=0x80004005\r\ncreate=warp"),
            ("driver=hardware", "driver=warp"), ("warp_fallback=0", "warp_fallback=1"),
            ("dxgi_software=0", "dxgi_software=1"), ("software_hint=0", "software_hint=1"),
            ("software=not_reported", "software=suspected"), ("flags=0x0", "flags=0x3"),
            ("Test GPU", "LLVMpipe"), ("1234 device=abcd", "1414 device=008c"),
            ("compile=ps_4_0", "compile=vs_4_0"), ("create_hr=0x00000000", "create_hr=0x80004005"),
            ("1,10000.", "0,10000."), ("3.123", "nan"), ("10.000,", "20000.000,"),
            ("0x00000000,", "0x087a0001,"), ("0.000,3.123", "1.000,3.123"),
            ("0000000000000003,", "0000000000000001,"), (",1234\r", ",0\r"),
            ("0000000000000004,1234", ","), ("readback_bytes=6220800", "readback_bytes=0"),
            ("present_ok=4", "present_ok=3"), ("reason=complete", "reason=occluded"),
            ("40000.000", "40001.000"), ("p95=10000.000", "p95=9999.000"),
            ("mode=validation", "mode=performance"), ("exit=0", ""), ("exit=0", "exit=1"),
            ("exit=0", "exit=0\r\nexit=0"),
        ]:
            with self.subTest(change=(a, b)), self.assertRaises(ValueError):
                parse(raw.replace(a, b, 1))


if __name__ == "__main__":
    unittest.main()
