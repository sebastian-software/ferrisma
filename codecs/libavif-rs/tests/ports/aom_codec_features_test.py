#!/usr/bin/env python3
"""Unit tests for tools/aom_codec_features.py."""
from pathlib import Path
import sys
import unittest

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / 'tools'))
import aom_codec_features as subject


class AomCodecFeaturesTest(unittest.TestCase):
    def test_avif_rewrite_is_idempotent_and_leaves_avm_untouched(self):
        sample = (
            'static mut availableCodecs = [\n'
            + subject.AVIF_AOM_OLD
            + '\n        #[cfg(feature = "avm")]\n'
            + '        {\n'
            + '            let mut init = AvailableCodec {\n'
            + '                choice: AVIF_CODEC_CHOICE_AVM,\n'
            + '                flags: (AVIF_CODEC_FLAG_CAN_DECODE as core::ffi::c_int\n'
            + '                    | AVIF_CODEC_FLAG_CAN_ENCODE as core::ffi::c_int) as uint32_t,\n'
            + '            };\n'
            + '            init\n'
            + '        },\n'
            + '];\n'
        )
        rewritten = subject.rewrite_avif(sample, 'sample/avif.rs')
        self.assertIn('cfg!(feature = "codec-aom-decode")', rewritten)
        self.assertIn('cfg!(feature = "codec-aom-encode")', rewritten)
        self.assertIn(
            'choice: AVIF_CODEC_CHOICE_AVM,\n'
            '                flags: (AVIF_CODEC_FLAG_CAN_DECODE as core::ffi::c_int\n'
            '                    | AVIF_CODEC_FLAG_CAN_ENCODE as core::ffi::c_int) as uint32_t,',
            rewritten,
        )
        self.assertEqual(subject.rewrite_avif(rewritten, 'sample/avif.rs'), rewritten)

    def test_codec_aom_rewrite_is_idempotent(self):
        sample = (
            subject.DESTROY_OLD
            + subject.GET_NEXT_IMAGE_OLD
            + '    // decode body\n}\n'
            + subject.ENCODE_IMAGE_OLD
            + '    // encode body\n}\n'
            + subject.ENCODE_FINISH_OLD
            + '    // finish body\n}\n'
            + 'pub unsafe extern "C" fn avifCodecCreateAOM() -> *mut avifCodec {\n'
            + subject.CREATE_AOM_OLD
            + '\n}\n'
        )
        rewritten = subject.rewrite_codec_aom(sample, 'sample/codec_aom.rs')
        self.assertEqual(rewritten.count('#[cfg(feature = "codec-aom-decode")]'), 3)
        self.assertEqual(rewritten.count('#[cfg(feature = "codec-aom-encode")]'), 4)
        self.assertEqual(subject.rewrite_codec_aom(rewritten, 'sample/codec_aom.rs'), rewritten)

    def test_non_matching_unit_fails_closed(self):
        with self.assertRaises(SystemExit):
            subject.rewrite_avif('pub fn unrelated() {}\n', 'bad/avif.rs')
        with self.assertRaises(SystemExit):
            subject.rewrite_codec_aom('pub fn unrelated() {}\n', 'bad/codec_aom.rs')


if __name__ == '__main__':
    unittest.main()
