"""Run with python -I scripts/bench/test_webp_icc.py in the opt-in Pillow environment."""

import importlib.util
from pathlib import Path
import struct
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("webp_icc", Path(__file__).with_name("webp_icc.py"))
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)


class ProfileEvidence(unittest.TestCase):
    def setUp(self):
        self.data = bench.fixture()

    def test_only_icc_and_container_length_change(self):
        original = list(bench.chunks(self.data))
        alpha = bench.decoded(self.data, bench.profile(bench.BASE)).getchannel("A")
        self.assertNotEqual(*alpha.getextrema())
        for name in bench.PINS:
            icc = bench.profile(name)
            with self.subTest(name):
                variant = bench.replace_profile(self.data, icc)
                parts = list(bench.chunks(variant))
                self.assertEqual(parts[:1] + parts[2:], original[:1] + original[2:])
                self.assertEqual(parts[1][8:], icc)
                self.assertEqual(len(self.data) - len(variant), 3024 - len(icc))
                decoded = bench.decoded(variant, icc)
                self.assertEqual(decoded.getchannel("A").tobytes(), alpha.tobytes())

    def test_compare_counts_pixels_once(self):
        first = bench.Image.new("RGB", (3, 1))
        second = first.copy()
        second.putdata([(0, 0, 0), (1, 1, 0), (1, 0, 3)])
        self.assertEqual(bench.compare(first, second), {
            "pixels": 3, "changed": 2, "over_one": 1, "max_channel_delta": 3,
        })

    def test_control_detects_bypassed_color_management(self):
        self.assertGreater(bench.control()["over_one"], 0)
        with patch.object(bench, "render", side_effect=lambda rgb, *_: rgb):
            with self.assertRaisesRegex(ValueError, "control"):
                bench.control()

    def test_both_destinations_and_candidates(self):
        report = bench.evaluate(self.data)
        self.assertEqual(set(report["candidates"]), set(bench.PINS) - {bench.BASE})
        for row in report["candidates"].values():
            self.assertEqual(set(row["destinations"]), {"srgb", "display_p3"})
            for result in row["destinations"].values():
                self.assertEqual(result["pixels"], 5120)
                self.assertLessEqual(result["max_channel_delta"], 1)

    def test_rejects_malformed_or_unexpected_baseline(self):
        icc = bench.profile("sRGB-v4.icc")
        duplicate = list(bench.chunks(self.data))[1]
        body = self.data[8:] + duplicate
        doubled = b"RIFF" + struct.pack("<I", len(body)) + body
        animated = bytearray(self.data)
        animated[20] |= 0x02
        padded_short = bytearray(self.data)
        struct.pack_into("<I", padded_short, 16, 9)
        for bad in [self.data[:-1], doubled, bench.replace_profile(self.data, icc),
                    bytes(animated), bytes(padded_short)]:
            with self.assertRaises(ValueError):
                bench.replace_profile(bad, icc)


if __name__ == "__main__":
    unittest.main()
