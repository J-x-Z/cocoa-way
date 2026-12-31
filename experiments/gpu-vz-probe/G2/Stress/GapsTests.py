import unittest

from Gaps import analyze, split


class GapTest(unittest.TestCase):
    def test_guest_breakdown_excludes_overlaps(self):
        before = 10, 15, 19, 40, 20, 8
        for returned, after in ((55, 10), (70, 0)):
            spans = split(before, (41, 53, returned, 80, 65, 7))
            self.assertEqual(sum(list(spans.values())[:4]), 45)
            self.assertEqual(spans["guest_commit_gap"], 45)
            self.assertEqual(spans["return_to_commit_nonoverlap"], after)

    def test_rejects_trace_reordering_and_unfinished_copy(self):
        for end, copy in ((60, 1), (70, 11)):
            with self.assertRaises(ValueError):
                split((10, 15, 17, 40, 21, 8), (42, 50, 61, end, 60, copy))

    def test_refuse_unpaced_and_duplicate_runs(self):
        for blocks in ([], ["a020"], ["p019", "p019"], ["p019/../"]):
            with self.assertRaises(ValueError):
                analyze(blocks)


if __name__ == "__main__":
    unittest.main()
