"""Generated receipts for the parser, never reported as performance samples."""
import unittest

from Games.frames import rates, sections
from GameCheck import gameplay, namespace, stamp, timeline


def stream(rx, n=362):
    rows = ["CW_GAME_START 640 360 120", "CW_PANEL_MODE 1920 1080 1000 75000", "CW_VIEWER_DEPTH 2"]
    for i in range(1, n + 1):
        if i in (40, 42) or i % 480 in (70, 178, 198, 306):
            code, down = {40: (67, 1), 42: (67, 0), 70: (106, 1), 178: (106, 0),
                          198: (105, 1), 306: (105, 0)}[i % 480]
            rows.append(f"CW_GAME_KEY {code} {down} {i}.000000001")
        if rx:
            rows.append(f"CW_GAME_RX {i} {i}.000000000 {i}")
            continue
        retained = i == 3
        rows.append(f"CW_GAME_IN {i} {i}.000000000 {i if not retained else 2} {int(retained)}")
        if not retained:
            rows.append(f"CW_DRAW {i} {i}.000000010 {i}.000000020 {i}.000000030 {i}.000000040")
            if i != 4:
                rows.append(f"CW_GAME_SHOWN {i} {i}.000000050")
    ack = 9 if n == 362 else 17
    rows.append("CW_GAME_RECEIVED 362 362 9 9" if rx else
                f"CW_GAME_END {n} {n-1} {n-2} {n-2} {ack} {ack}")
    return "\n".join(rows) + "\n"


class GameCheckTests(unittest.TestCase):
    def test_depth_is_bound_to_trace(self):
        self.assertEqual(namespace("225", False, 2), "metal-vz-graphics-app-play-two-225")
        with self.assertRaises(ValueError):
            namespace("225", True, 1)
        data = stream(False, 1440)
        check = timeline(data, False, 2)
        self.assertEqual(check["input_edges"], 14)
        self.assertIsNotNone(check["metal_presented_time"]["steady"]["low_01pct_fps"])
        for sample, depth in ((stream(False), 2), (data, 1), (data, None)):
            with self.assertRaises(ValueError):
                timeline(sample, False, depth)

    def test_clocks(self):
        self.assertEqual(stamp("333333.000000121"), 333333000000121)
        for bad in ["1.3", "1e9", "-1.000000000", "nan"]:
            with self.assertRaises(ValueError):
                stamp(bad)
        for bad in ([10], [10, 10], [10, 20, 15]):
            with self.assertRaises(ValueError):
                rates(bad)
        # Exactly 1000 intervals, including 2 long ones.
        points = [0, 40_000_000] + [70_000_000 + 10_000_000 * i for i in range(999)]
        both = sections(points)
        self.assertEqual(both["all"]["low_1pct_fps"], 66.667)
        self.assertEqual(both["all"]["low_01pct_fps"], 25.)
        self.assertIsNone(both["steady"]["low_01pct_fps"])
        self.assertEqual(both["steady"]["avg_fps"], 100.)
        self.assertEqual(both["all"]["frame_ns"]["p99"], 10000000)

    def test_endpoints(self):
        rx = timeline(stream(True), True)
        self.assertIsNone(rx["metal_presented_time"])
        self.assertIsNone(rx["host_input_to_photon_ns"])
        shown = timeline(stream(False), False)
        self.assertEqual(shown["unchanged"], 1)
        self.assertEqual(shown["missing_presented_time"], 1)
        self.assertEqual(shown["host_commands"]["gpu_to_display_ns"]["p99"], 10)
        self.assertEqual(shown["receive_to_presented_ns"]["p99"], 50)
        self.assertEqual(shown["metal_presented_time"]["all"]["frames"], 360)
        with self.assertRaises(ValueError):
            timeline(stream(True), False)

    def test_reject_invalid_samples(self):
        data = stream(False)
        for original, changed in [
            ("CW_GAME_KEY 106 0", "CW_GAME_KEY 106 1"),
            ("40.000000001", "42.000000002"),
            ("CW_GAME_IN 2 2.000000000 2 0", "CW_GAME_IN 2 2.000000000 2 1"),
            ("CW_GAME_SHOWN 1 ", "CW_GAME_SHOWN 3 "),
            ("CW_DRAW 2 ", "CW_DRAW 3 "),
            ("5.000000030", "5.000000019"),
            ("5.000000050", "5.000000039"),
            ("360 9 9", "360 9 8"),
            ("CW_VIEWER_DEPTH", "CW_VIEWER_OCCLUDED 1\nCW_VIEWER_DEPTH"),
        ]:
            with self.subTest(field=original), self.assertRaises(ValueError):
                timeline(data.replace(original, changed, 1), False)

    def test_real_camera_changes_required(self):
        data = ("execing cwprobe.cfg\nplayer entered the game\nTainted Tech Threshold\n"
                "LibreQuake Version V0.09-beta\nG2_GAME_TIME elapsed=5.3 user=0.2 system=1.6\n")
        for edge, yaw in zip(("R1", "R0", "L1", "L0"), (90, 248, 248, 89)):
            data += f": CW_TURN {edge}\nViewpos: (1 2 0) 0 {yaw} 0\n"
        self.assertEqual(gameplay(data)["yaw_deg"][-1], 89)
        for bad in (data.replace("248", "90"), data.replace("R0", "L0"), data + "Download failed:"):
            with self.assertRaises(ValueError):
                gameplay(bad)
