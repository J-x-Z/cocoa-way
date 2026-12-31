from io import BytesIO
import json
import unittest
from Games.markers import analyse, decode, read_receipt


def sample(n, shown):
    return dict(event="g2_app_marker", marker_v=1, matched=n, shown=shown)


class Markers(unittest.TestCase):
    def test_keeps_missing_frames_and_uses_source_cut(self):
        receipt = sample(18, "2:0:12000,60:1900000:1920000,62:1960000:1980000,300:10150000:10170000")
        data = analyse(receipt)
        self.assertEqual(data["steady"]["frames"], 3)
        self.assertEqual(data["all"]["rx_to_present_ns"]["p50"], 20000000)
        self.assertEqual(data["unobserved"], 297)
        self.assertEqual(data["steady_unobserved"], 238)
        self.assertIsNone(data["steady"]["low_1pct_fps"])

    def test_rejects_bad_marker_and_timestamps(self):
        self.assertEqual(decode(sample(0, "")), [])
        for value in ("-1:0:1", "301:0:1", "0:11:10", "0:0:1,0:1:2", "1:0:1,0:0:2",
                      "0:0:1,1:0:1", "0:0:1,1:0:0", "1:0:2,", "0:0:400000000"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                decode(sample(2, value))
        for event in (sample(0, "0:0:1"), sample(True, "0:0:1"), sample(1, "0:0:1"),
                      sample(0, ""), dict(sample(0, ""), marker_v=True)):
            with self.assertRaises(ValueError):
                analyse(event)

    def test_complete(self):
        event = sample(301, ",".join(f"{i}:{i*33333}:{i*33333+20000}" for i in range(301)))
        data = analyse(event)
        self.assertEqual(data["all"]["avg_fps"], 30.0)
        self.assertEqual(data["steady"]["low_1pct_fps"], 30.0)
        self.assertEqual(data["steady"]["rx_to_present_ns"]["n"], 241)
        self.assertIsNone(data["steady"]["low_01pct_fps"])

    def test_single_receipt(self):
        packet = json.dumps(sample(2, "0:0:1,300:100:101")).encode()
        self.assertEqual(read_receipt(BytesIO(packet))["unobserved"], 299)
        for bad in (packet + packet, packet + b" " * 16384, b'{"matched":5,' + packet[1:]):
            with self.assertRaises(ValueError):
                read_receipt(BytesIO(bad))


if __name__ == "__main__":
    unittest.main()
