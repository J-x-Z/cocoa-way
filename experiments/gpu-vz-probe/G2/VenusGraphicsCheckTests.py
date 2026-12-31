import base64
import hashlib
import unittest

from VenusGraphicsCheck import expected_pixels, guest_markers, host_events, verify_pixels


def serial(pixels):
    encoded = base64.b64encode(pixels).decode("ascii")
    return "G2_GRAPHICS_SHA256 " + hashlib.sha256(pixels).hexdigest() + "\n" + "\n".join(
        "G2_GRAPHICS_DATA " + encoded[i:i + 72] for i in range(0, len(encoded), 72)
    )


class ReadbackTests(unittest.TestCase):
    def test_decodes_exact_pixels(self):
        pixels = expected_pixels()
        self.assertEqual(len(pixels), 32768)
        self.assertEqual(verify_pixels(serial(pixels))[0], pixels)

    def test_rejects_changed_pixels_even_with_matching_producer_digest(self):
        pixels = expected_pixels()
        with self.assertRaises(ValueError):
            verify_pixels(serial(bytes((pixels[0] ^ 255,)) + pixels[1:]))

    def test_rejects_missing_or_repeated_serial_chunks(self):
        lines = serial(expected_pixels()).splitlines()
        for altered in (lines[:-1], lines + [lines[-1]]):
            with self.assertRaises(ValueError):
                verify_pixels("\n".join(altered))

    def test_rejects_a_stale_frame_despite_correct_producer_digest(self):
        pixels = expected_pixels()
        with self.assertRaises(ValueError):
            verify_pixels(serial(pixels[:4096] * 8))

    def test_accepts_serial_output_prefixed_by_the_guest_journal(self):
        pixels = expected_pixels()
        raw = "\r\n".join("[   19.861766] bash[330]: " + line for line in serial(pixels).splitlines())
        self.assertEqual(verify_pixels(guest_markers(raw))[0], pixels)

    def test_preserves_host_replies_on_mixed_serial_lines(self):
        first = '{"code":4352,"event":"g2_venus_reply","ring":0}'
        second = '{"event":"g2_venus_summary","replies":1}'
        mixed = "[   17.741416] bash[334]: G2_GRAPHICS_PIXEL_PASS pixels=1024" + first + "\n\r\n" + second
        self.assertEqual([event["event"] for event in host_events(mixed)], ["g2_venus_reply", "g2_venus_summary"])


if __name__ == "__main__":
    unittest.main()
