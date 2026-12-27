import unittest

from Paired import interval, orbit, parse


class Pairing(unittest.TestCase):
    def test_distinct_names(self):
        pairs = [f"{130+i}:sample-{10**18+i}" for i in range(4)]
        self.assertEqual(parse(pairs)[0], ("130", "131", "132", "133"))
        for bad in [pairs[1:], pairs + pairs[:1], pairs[:3] + [pairs[0]],
                    pairs[:3] + [pairs[3].replace("133:", "132:")],
                    pairs[:3] + [pairs[3].replace("003", "002")],
                    pairs[:3] + [pairs[3] + "/other"]]:
            with self.assertRaises(SystemExit):
                parse(bad)

    def test_interleaving_in_whole_seconds(self):
        trial = {"start_utc": "1970-01-01T00:00:20Z", "end_utc": "1970-01-01T00:00:37Z"}

        def check(vm_first, order, start, stamps, end):
            return interval(trial, vm_first, order, start * 10**9, [s * 10**9 for s in stamps], end * 10**9)

        order = orbit.ARMS
        self.assertEqual(check(True, order, 37, [37, 39, 40], 40), (20, 40))
        self.assertEqual(check(False, order[::-1], 1, [4, 10, 19], 20), (1, 37))
        for bad in [(True, order[::-1], 37, [37, 39, 40], 40), (False, order, 1, [4, 10, 19], 20),
                    (True, order, 36, [37, 39, 40], 40), (False, order[::-1], 1, [4, 10, 19], 21),
                    (True, order, 37, [39, 38, 40], 40), (True, order, 160, [162, 163, 164], 165)]:
            with self.assertRaises(SystemExit):
                check(*bad)

    def test_excludes_only_startup_per_process(self):
        slow = (1_000_000, 16_000_000, 10, 18_000_000)
        fast = (1_000, 16_000, 10, 18_000)
        result = orbit.metrics(([slow] * 15 + [fast] * 585) * 2)
        self.assertEqual(result["steady_samples"], 1170)
        self.assertEqual(result["longest_submit_to_fence_ms"], 0.017)
        self.assertEqual(result["fences_over_1_60_s"], 0)
        result = orbit.metrics([fast] * 599 + [slow])
        self.assertEqual(result["longest_submit_to_fence_ms"], 17)
        self.assertEqual(result["fences_over_1_60_s"], 1)
