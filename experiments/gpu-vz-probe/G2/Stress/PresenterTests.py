import unittest
from Presenter import compare, command_timings


def samples():
    blocks = []
    for i, name in enumerate(("native", "aether", "aether", "native")):
        blocks.append((dict(engine=name, name=i, namespace=i, clone=i, arm="p", log_sha256=str(i),
                            started=10*i, finished=10*i+5, device="test", screen_hz=75, frame_counts={},
                            startup_missing=0, runtime_sha256="same", binaries={}, renderer="MoltenVK",
                            display_feedback=True),
                       {"encode": [i+1, i+2], "key_ready_to_present": [1, 2]}))
    return blocks


class PresenterTests(unittest.TestCase):
    def test_pool_by_engine_not_mean(self):
        data = compare(samples())
        self.assertFalse(data["physical_scanout"])
        self.assertEqual(data["summary"]["native"]["encode_ms"]["n"], 4)
        self.assertEqual(data["summary"]["native"]["encode_ms"]["p50"], 0.000002)
        self.assertEqual(data["summary"]["aether"]["encode_ms"]["p50"], 0.000003)

    def test_require_common_runtime_and_fresh_images(self):
        for key, value in (("engine", "other"), ("name", 0), ("arm", "a"),
                           ("runtime_sha256", "changed"), ("screen_hz", 60),
                           ("display_feedback", False), ("started", 0), ("clone", 0)):
            blocks = samples()
            blocks[2][0][key] = value
            with self.assertRaises(ValueError, msg=key):
                compare(blocks)

    def test_complete_batches(self):
        batches = [{"event": "g2_present_commands", "end": 20, "encode_gpu_ns": [15, 91]*20},
                   {"event": "g2_present_commands", "end": 23, "encode_gpu_ns": [24, 100]*3}]
        self.assertEqual(command_timings(batches, count=23, warmup=18)["encode"], [15, 15, 24, 24, 24])
        for trial in (batches[::-1], batches[:1], batches + [batches[1]],
                      [batches[0], dict(batches[1], encode_gpu_ns=[11, 12, 13, 0, 14, 17])]):
            with self.assertRaises(ValueError):
                command_timings(trial, count=23, warmup=18)


if __name__ == "__main__":
    unittest.main()
