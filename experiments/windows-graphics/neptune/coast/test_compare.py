"""Run with python3 -I -B -S test_compare.py. No files are generated."""
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("coast_compare", Path(__file__).with_name("compare.py"))
coast = importlib.util.module_from_spec(spec)
spec.loader.exec_module(coast)


def cli(*args):
    output = io.StringIO()
    with contextlib.redirect_stdout(output):
        code = coast.main(["--json", *args])
    return code, json.loads(output.getvalue())


class PixelTests(unittest.TestCase):
    def test_fnv_and_nonuniform(self):
        self.assertEqual(coast.fnv1a64(b""), "cbf29ce484222325")
        self.assertEqual(coast.fnv1a64(b"foobar"), "85944171f73967e8")
        # The unaligned AA sequence must not count as a matching pixel.
        sample = coast.fingerprint(b"AAAB" + b"AAAB" + b"AAAA" + b"BAAA")
        self.assertEqual(sample["nonuniform"], 2)
        self.assertEqual(coast.pixel_line(60, sample),
                         f"pixel=60 hash={sample['fnv1a64']} nonuniform=2")

    def test_channel_statistics_and_coordinates(self):
        a = bytearray(4 * (coast.WIDTH + 2))
        b = bytearray(a)
        a[-8:] = bytes([2, 9, 8, 0, 23, 17, 0, 255])
        b[-8:] = bytes([0, 9, 7, 255, 20, 17, 0, 255])
        diff = coast.difference(a, b)
        self.assertEqual(diff["different_pixels"], 2)
        self.assertEqual(diff["first_difference"],
                         dict(x=0, y=1, reference=[2, 9, 8, 0], candidate=[0, 9, 7, 255]))
        self.assertEqual(diff["channels"]["R"],
                         dict(changed=2, max_abs=3, sum_abs=5, mean_abs=5 / (coast.WIDTH + 2)))
        self.assertEqual([diff["channels"][c]["max_abs"] for c in "RGBA"], [3, 0, 1, 255])

    def test_raw_pair_never_tolerates_one_alpha_bit(self):
        a = b"\x01\x02\x03\xff" + bytes(coast.SIZE - 4)
        b = a[:-1] + b"\x01"
        with patch.object(coast, "read_file", side_effect=[(a, 1), (b, 2)]):
            code, report = cli("0.rgba", "another-route.rgba")
        self.assertEqual(code, 1)
        self.assertEqual(report["scope"], "raw-file-pair")
        self.assertIsNone(report["verified_log_inputs"])
        self.assertFalse(report["pixels_identical"])
        diff = report["frames"][0]["difference"]
        self.assertEqual(diff["different_pixels"], 1)
        self.assertEqual(diff["channels"]["A"]["sum_abs"], 1)
        self.assertEqual((diff["first_difference"]["x"], diff["first_difference"]["y"]),
                         (959, 539))

    def test_alias_and_invalid_size(self):
        with patch.object(coast, "read_file", side_effect=[(b"a", 9), (b"a", 9)]):
            self.assertEqual(cli("0.rgba", "alias.rgba")[0], 2)
        with self.assertRaisesRegex(ValueError, "expected 2073600 bytes"):
            coast.read_file(Path(__file__), coast.SIZE)
        self.assertEqual(cli("a.rgba")[0], 2)

    def test_incomplete_or_ambiguous_pair(self):
        with patch.object(Path, "glob", return_value=[Path("."), Path("..")]):
            with self.assertRaisesRegex(ValueError, "expected one"):
                coast.default_pair(Path("."))
        with patch.object(Path, "glob", side_effect=[[Path("."), Path(__file__)], [Path("..")]]):
            self.assertEqual(coast.default_pair(Path(".")), (Path("."), Path("..")))
        with patch.object(coast, "read_file", side_effect=FileNotFoundError("missing sample")):
            self.assertEqual(cli(".", "..")[0], 2)

    def test_repeated_or_uniform_frames_fail_even_when_equal(self):
        for frames in [(b"aaaabbbb", b"ccccdddd", b"aaaabbbb"),
                       (b"aaaaaaaa", b"bbbbcccc", b"ddddeeee")]:
            reads = [(data, i) for i, data in enumerate(f for f in frames for _ in range(2))]
            with patch.object(coast, "read_file", side_effect=reads):
                code, report = cli(".", "..")
            self.assertEqual(code, 2)
            self.assertTrue(report["issues"])
            self.assertTrue(report["pixels_identical"])

    def test_log_binding(self):
        frames = [bytes([i, 0, 1, 2, 3, 4, 5, 6]) for i in coast.FRAMES]
        samples = "\n".join(coast.pixel_line(i, coast.fingerprint(data))
                            for i, data in zip(coast.FRAMES, frames))

        def log(mode, output):
            return (
                "scene=coast-v1 arch=arm64 size=960x540 period=960 frames=121 sync=0 sample_every=60 request=hardware\n"
                f"input=vs_4_0 bytecode=64 sha256={'a' * 64}\n"
                f"input=ps_4_0 bytecode=128 sha256={'b' * 64}\n"
                f"target=offscreen backend=dxmt mode={mode} abi=1 output={output}\n"
                f"{samples}\nreason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0\nexit=0\n"
            )

        def run(candidate):
            reads = [(data, i) for i, data in enumerate(f for f in frames for _ in range(2))]
            reads.extend([(log("control", Path.cwd()).encode(), 6), (candidate.encode(), 7)])
            with patch.object(coast, "read_file", side_effect=reads):
                return cli(".", "..", "--logs", "control.log", "npt2.log")

        good = log("npt2", Path.cwd().parent)
        code, report = run(good)
        self.assertEqual(code, 0)
        self.assertEqual(report["verified_log_inputs"]["candidate_mode"], "npt2")
        for bad in [good.replace("npt2", "control", 1), good.replace("output=", "output=/wrong"),
                    good.replace("b" * 64, "c" * 64), good.replace("hash=", "hash=f", 1),
                    good.replace("exit=0", "exit=1"), good + "exit=0\n"]:
            self.assertEqual(run(bad)[0], 2)

    def test_existing_native_samples(self):
        fixtures = coast.BUILD.parent / "hvf-fixtures"
        left, right = fixtures / "control", fixtures / "npt2"
        if not left.exists() and not right.exists():
            self.skipTest("local Coast captures absent")
        expected = [
            ("9ab4e200a65b44be", 516713, "94ee8bcd577383ab0ef53a5c0f57ada7f6650d063b7244c4e449a8ed158416e9"),
            ("34da59892f50a52a", 516411, "62426d3c4db312362765b0eb4a733eef715a5e30115abd6d773365e7738f6320"),
            ("ba357d2f39001740", 516109, "1ea831c6dcdc94a8453434f7c011ccd4e4382c20d01816461c3e68e6a8ba280d"),
        ]
        code, report = cli(str(left), str(right))
        self.assertEqual(code, 0)
        self.assertEqual(report["different_pixels"], 0)
        self.assertIsNone(report["verified_log_inputs"])
        self.assertEqual([row["frame"] for row in report["frames"]], [0, 60, 120])
        for row, (fnv, nonuniform, sha) in zip(report["frames"], expected):
            for side in ("reference", "candidate"):
                self.assertEqual(row[side], dict(fnv1a64=fnv, nonuniform=nonuniform, sha256=sha))


if __name__ == "__main__":
    unittest.main()
