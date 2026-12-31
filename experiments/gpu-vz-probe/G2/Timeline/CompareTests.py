"""Check that timing reports cannot silently skip or shift observations."""
import unittest
from Compare import Fence, match, split_log


class Timelines(unittest.TestCase):
    def setUp(self):
        self.rows = []
        self.cmd = []
        for n in range(1, 601):
            s = n * 12
            self.rows.extend([
                Fence(1, 0, n, n, s, 0, 0, 0, 0, s+1, s+2, 1, 0),
                Fence(1, 1, n, n, s+2, s+3, s+4, s+5, s+7, s+8, s+9, 1, 0)])
            self.cmd.append(dict(context=1, ring=1, fenced=True))

    def test_mixed_stream(self):
        message = "G2_FENCE " + " ".join(map(str, self.rows[0])) + "\n"
        end = "G2_FENCE_END signal count=1 errors=0 pending=0\n"
        log = "G2_TIM" + message + "ING 1\r\n" + end
        self.assertEqual(split_log(log, "signal"), ("G2_TIMING 1\r\n", self.rows[:1]))
        for bad in [log + end, log.replace("count=1", "count=2"), log.replace("errors=0", "errors=1"),
                    log.replace("signal", "backoff"), log + "G2_FENCE 1", log.replace(message, "")]:
            with self.assertRaises(SystemExit):
                split_log(bad, "signal")

    def test_anchors(self):
        self.assertEqual(len(match(self.rows, self.cmd)), 600)
        for edit in [dict(seq=2), dict(token=2), dict(context=2), dict(observed=999),
                     dict(returned=10), dict(timeouts=2), dict(published=13)]:
            with self.assertRaises(SystemExit):
                match([self.rows[0], self.rows[1]._replace(**edit), *self.rows[2:]], self.cmd)
        for bad in [self.rows[1:], self.rows[:-2], self.rows[:3] + self.rows[4:]]:
            with self.assertRaises(SystemExit):
                match(bad, self.cmd)
        self.cmd[-1]["ring"] = 0
        with self.assertRaises(SystemExit):
            match(self.rows, self.cmd)


if __name__ == "__main__":
    unittest.main()
