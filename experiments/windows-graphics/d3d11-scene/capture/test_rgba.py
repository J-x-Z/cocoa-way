"""Coast capture verifier tests. Synthetic stdout and pixels stay in a private fixture directory."""
from contextlib import redirect_stdout
from hashlib import sha256
from io import StringIO
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import rgba


sys.path.insert(0, str(HERE.parents[3] / "tests/hvf/windows"))
import lab_paths

FIXTURES = lab_paths.TARGET / "hvf-fixtures"
WINDOWS = FIXTURES / "coast-results"
HEADER = """scene=coast-v1 arch=x86_64 size=960x540 period=960 frames=121 sync=0 sample_every=60 request=hardware
wow64_process_machine=unknown native_machine=unknown
target=offscreen
create=hardware hr=0x00000000
adapter="Test adapter" vendor=1234 device=5678 luid=0000000000000000 flags=0x0 feature_level=0xb000
driver=hardware warp_fallback=0 dxgi_software=0 software_hint=0 software=not_reported dxgi_driver_version=unknown version_hr=0x80004005
compile=vs_4_0 hr=0x00000000 us=1.000
shader=vs_4_0 bytecode=612 create_hr=0x00000000
compile=ps_4_0 hr=0x00000000 us=1.000
shader=ps_4_0 bytecode=3668 create_hr=0x00000000
qpc_hz=24000000 readback_bytes_per_sample=2073600
"""
TRAILER = "reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0\nexit=0\n"


def picture(frame):
    # A vertical step at x=480. Neither sky nor road masks are derived from its color.
    return (bytes((10, 20, 30, 255)) * 480 + bytes((70, 100 + frame, 130, 255)) * 480) * 540


def group(path, images):
    path.mkdir()
    log = path / "COAST.LOG"
    body = HEADER
    for i, data in zip(rgba.FRAMES, images):
        (path / f"{i}.rgba").write_bytes(data)
        sample = rgba.fingerprint(data)
        body += f"pixel={i} hash={sample['fnv1a64']} nonuniform={sample['nonuniform']}\n"
    log.write_bytes((body + TRAILER).replace("\n", "\r\n").encode())
    return path, log


def invoke(*args):
    out = StringIO()
    with redirect_stdout(out):
        code = rgba.main(list(map(str, args)))
    return code, json.loads(out.getvalue())


class CaptureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        lab_paths.external_volume()

    def setUp(self):
        work = TemporaryDirectory(dir=lab_paths.TARGET, prefix=".rgba-test-")
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)

    def test_verified_and_exact(self):
        images = list(map(picture, rgba.FRAMES))
        left = group(self.root / "a", images)
        right = group(self.root / "b", images)
        code, result = invoke("verify", *left)
        self.assertEqual((code, result["status"]), (0, "verified"))
        self.assertEqual(result["input"]["rgba_sha256"], sha256(b"".join(images)).hexdigest())
        self.assertEqual(result["input"]["log_sha256"], sha256(left[1].read_bytes()).hexdigest())
        code, result = invoke("compare", *left, *right)
        self.assertEqual((code, result["status"]), (0, "identical"))
        self.assertEqual(result["regions"]["full"]["pixels"], 1555200)
        self.assertEqual(result["regions"]["edge"]["pixels"], 3 * 2 * 540)
        self.assertEqual(result["regions"]["foreground"]["pixels"], 281876)
        self.assertEqual(result["regions"]["foreground_interior"]["different_pixels"], 0)
        self.assertEqual(result["channel_order"]["best_candidate_layout"], "RGBA")
        self.assertEqual(invoke("compare", *left, *left)[0], 2)

    def test_edge_and_interior(self):
        images = list(map(picture, rgba.FRAMES))
        left = group(self.root / "a", images)
        changed = bytearray(images[1])
        changed[4 * (400 * 960 + 479)] += 10       # foreground edge
        changed[4 * (400 * 960 + 400) + 1] += 2   # foreground interior
        changed[4 * (10 * 960 + 900) + 3] -= 1    # sky
        right = group(self.root / "b", [images[0], changed, images[2]])
        code, result = invoke("compare", *left, *right)
        self.assertEqual((code, result["status"]), (1, "different"))
        areas = result["regions"]
        self.assertEqual([areas[k]["different_pixels"] for k in rgba.REGIONS], [3, 1, 2, 2, 1, 1])
        self.assertEqual(areas["full"]["gt1_pixels"], 2)
        self.assertEqual(areas["full"]["gt8_pixels"], 1)
        self.assertEqual(areas["foreground_edge"]["channels"]["R"]["max_abs"], 10)
        self.assertEqual(areas["foreground_interior"]["channels"]["G"]["sum_abs"], 2)
        self.assertEqual(areas["full"]["channels"]["A"]["changed"], 1)
        self.assertEqual(result["frames"][1]["first_difference"]["x"], 900)
        self.assertEqual(result["frames"][1]["first_difference"]["y"], 10)
        self.assertEqual(result["channel_order"]["identity_sum_abs"], 13)

    def test_bgra_diagnostic_never_changes_verdict(self):
        images = list(map(picture, rgba.FRAMES))
        swapped = []
        for image in images:
            data = bytearray(image)
            data[0::4], data[2::4] = image[2::4], image[0::4]
            swapped.append(data)
        left, right = group(self.root / "a", images), group(self.root / "b", swapped)
        code, result = invoke("compare", *left, *right)
        self.assertEqual((code, result["status"]), (1, "different"))
        self.assertEqual(result["channel_order"]["best_candidate_layout"], "BGRA")
        self.assertEqual(result["channel_order"]["best_sum_abs"], 0)
        self.assertEqual(result["regions"]["full"]["different_pixels"], 1555200)
        self.assertEqual(result["regions"]["foreground_interior"]["after_layout_different_pixels"], 0)
        self.assertEqual(result["regions"]["full"]["channels"]["G"]["changed"], 0)

    def test_untrusted_samples(self):
        path, log = group(self.root / "a", map(picture, rgba.FRAMES))
        image = path / "0.rgba"
        original = image.read_bytes()
        for broken in (b"", original[:-1], original + b"x", original[:-1] + b"\x00"):
            image.write_bytes(broken)
            with self.subTest(size=len(broken)):
                self.assertEqual(invoke("verify", path, log)[0], 2)
        image.unlink()
        self.assertEqual(invoke("verify", path, log)[0], 2)
        image.symlink_to(path / "60.rgba")
        self.assertEqual(invoke("verify", path, log)[0], 2)
        image.unlink()
        image.write_bytes(original)
        log.write_bytes(log.read_bytes().replace(b"nonuniform=259200", b"nonuniform=259201", 1))
        code, result = invoke("verify", path, log)
        self.assertEqual(code, 2)
        self.assertIn("nonuniform", result["error"])
        log.unlink()
        self.assertEqual(invoke("verify", path, log)[0], 2)

    def test_bad_receipts(self):
        samples = "".join(f"pixel={i} hash={i+1:016x} nonuniform=10\n" for i in rgba.FRAMES)
        valid = HEADER + samples + TRAILER
        self.assertEqual(rgba.parse_log(valid.encode("utf-16"))["target"], "offscreen")
        for old, new in [
            ("960x540", "540x960"), ("sync=0", "sync=1"), ("sample_every=60", "sample_every=0"),
            ("warp_fallback=0", "warp_fallback=1"), ("pixel=60", "pixel=61"),
            ("000000000000003d", "0000000000000001"), ("nonuniform=10", "nonuniform=0"),
            ("nonuniform=10", "nonuniform=518400"), ("readback_bytes=6220800", "readback_bytes=0"),
            ("reason=complete", "reason=capture_failed"), ("draws=121", "draws=120"),
            ("exit=0", "exit=1"), ("exit=0", ""), ("exit=0", "error=capture_close\nexit=0"),
            ("exit=0", "exit=0\nexit=0"), ("samples=3", "samples=2"),
        ]:
            self.assertIn(old, valid)
            with self.subTest(change=old), self.assertRaises(ValueError):
                rgba.parse_log(valid.replace(old, new, 1).encode())

    def test_native_stdout_binds_output_directory(self):
        path, log = group(self.root / "native", map(picture, rgba.FRAMES))
        header = (HEADER.splitlines()[0].replace("x86_64", "arm64") + "\n"
                  + "input=vs_4_0 bytecode=612 sha256=" + "a" * 64 + "\n"
                  + "input=ps_4_0 bytecode=3668 sha256=" + "b" * 64 + "\n"
                  + f"target=offscreen backend=dxmt mode=control abi=1 output={path}\n")
        samples = log.read_text().removeprefix(HEADER)
        log.write_bytes((header + samples).encode())
        self.assertEqual(rgba.verify(path, log)["input"]["mode"], "control")
        log.write_bytes((header.replace(str(path), str(self.root)) + samples).encode())
        with self.assertRaisesRegex(ValueError, "output path mismatch"):
            rgba.verify(path, log)

    def test_windows_logs_only_if_available(self):
        if not WINDOWS.exists():
            self.skipTest("local Windows stdout fixtures unavailable")
        lab_paths.target_directory(WINDOWS)
        pins = json.loads((WINDOWS / "results.json").read_bytes())
        for tag in ("AOS", "XOS", "ASW", "XSW"):
            name = tag + ".LOG"
            data = (WINDOWS / name).read_bytes()
            self.assertEqual(sha256(data).hexdigest(), pins["files"][name]["sha256"])
            self.assertEqual(pins["exits"][tag], 0)
            info = rgba.parse_log(data)
            self.assertEqual(info["arch"], "arm64" if tag[0] == "A" else "x86_64")
            self.assertEqual(info["target"], "offscreen" if tag.endswith("OS") else "swapchain")
            self.assertEqual([s["fnv1a64"] for s in info["samples"]],
                             ["3949b37aacbb7d8c", "7251cf5c1853a017", "4214907c020bc8a1"])
        for tag in ("AHW", "XHW", "APF", "XPF"):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                rgba.parse_log((WINDOWS / (tag + ".LOG")).read_bytes())
        swap = (WINDOWS / "ASW.LOG").read_bytes()
        for old, new in [(b"\n60,", b"\n61,"), (b"present_ok=121", b"present_ok=0"),
                         (b"0x00000000,3949", b"0x80004005,3949")]:
            self.assertIn(old, swap)
            with self.subTest(change=old), self.assertRaises(ValueError):
                rgba.parse_log(swap.replace(old, new, 1))

    def test_native_pixels_only_if_available(self):
        folders = [FIXTURES / "control", FIXTURES / "npt2"]
        if not all(p.exists() for p in folders):
            self.skipTest("local DXMT raw fixtures unavailable")
        for path in folders:
            lab_paths.target_directory(path)
        ref, cand = [[(p / f"{i}.rgba").read_bytes() for i in rgba.FRAMES] for p in folders]
        self.assertEqual(ref, cand)
        self.assertEqual([rgba.fingerprint(data)["fnv1a64"] for data in ref],
                         ["9ab4e200a65b44be", "34da59892f50a52a", "ba357d2f39001740"])
        if WINDOWS.exists():
            with self.assertRaisesRegex(ValueError, "fnv1a64"):
                rgba.verify(folders[0], WINDOWS / "AOS.LOG")


if __name__ == "__main__":
    unittest.main()
