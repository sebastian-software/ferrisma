"""Regression checks for the libaom translation-overhead rewrites (issue #121)."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools'))
import optimize_aom_overheads as opt


SAMPLE_UNIT = """use ::c2rust_bitfields;
#[derive(Copy, Clone, BitfieldStruct)]
#[repr(C)]
pub struct TokenExtra {
    #[bitfield(name = "token", ty = "uint8_t", bits = "0..=2")]
    #[bitfield(name = "reserved", ty = "uint8_t", bits = "3..=3")]
    #[bitfield(name = "color_ctx", ty = "int8_t", bits = "4..=7")]
    pub token_reserved_color_ctx: [u8; 1],
}
"""

SAMPLE_MB_MODE_INFO = """use ::c2rust_bitfields;
#[derive(Copy, Clone, BitfieldStruct)]
#[repr(C)]
pub struct MB_MODE_INFO {
    pub bsize: BLOCK_SIZE,
    #[bitfield(name = "segment_id", ty = "uint8_t", bits = "0..=2")]
    #[bitfield(name = "seg_id_predicted", ty = "uint8_t", bits = "3..=3")]
    #[bitfield(name = "ref_mv_idx", ty = "uint8_t", bits = "4..=5")]
    #[bitfield(name = "skip_mode", ty = "uint8_t", bits = "6..=6")]
    #[bitfield(name = "use_intrabc", ty = "uint8_t", bits = "7..=7")]
    #[bitfield(name = "comp_group_idx", ty = "uint8_t", bits = "8..=8")]
    #[bitfield(name = "compound_idx", ty = "uint8_t", bits = "9..=9")]
    #[bitfield(name = "use_wedge_interintra", ty = "uint8_t", bits = "10..=10")]
    #[bitfield(name = "cdef_strength", ty = "int8_t", bits = "11..=14")]
    pub segment_id_seg_id_predicted_ref_mv_idx_skip_mode_use_intrabc_comp_group_idx_compound_idx_use_wedge_interintra_cdef_strength: [u8; 2],
    #[bitfield(padding)]
    pub c2rust_padding: [u8; 7],
}
"""


class OptimizeAomOverheadsTest(unittest.TestCase):
    def test_token_extra_bitfield_rewrite_and_idempotency(self):
        counts = {}
        rewritten = opt.rewrite_bitfields(SAMPLE_UNIT, counts)
        self.assertEqual(counts['bitfield-structs'], 1)
        self.assertEqual(counts['bitfield-imports'], 1)
        self.assertNotIn('BitfieldStruct', rewritten)
        self.assertNotIn('c2rust_bitfields', rewritten)
        self.assertIn(opt.CANONICAL_IMPLS['TokenExtra'], rewritten)
        self.assertEqual(opt.rewrite_bitfields(rewritten, {}), rewritten)
        self.assertEqual(opt.verify_canonical('sample.rs', rewritten, {}), [])

    def test_mb_mode_info_bitfield_rewrite_preserves_padding_and_sign_extension(self):
        counts = {}
        rewritten = opt.rewrite_bitfields(SAMPLE_MB_MODE_INFO, counts)
        self.assertEqual(counts['bitfield-structs'], 1)
        self.assertIn('pub c2rust_padding: [u8; 7],', rewritten)
        self.assertNotIn('#[bitfield(padding)]', rewritten)
        self.assertIn(opt.CANONICAL_IMPLS['MB_MODE_INFO'], rewritten)
        # Signed 4-bit field at bits 11..=14 (bits 3..=6 of byte 1):
        # left shift by 1 into MSB, then arithmetic right shift by 4.
        self.assertIn('<< 1) as int8_t) >> 4', rewritten)
        self.assertEqual(opt.rewrite_bitfields(rewritten, {}), rewritten)
        self.assertEqual(opt.verify_canonical('sample.rs', rewritten, {}), [])

    def test_verify_canonical_detects_tampered_bitfield_impl(self):
        rewritten = opt.rewrite_bitfields(SAMPLE_UNIT, {})
        tampered = rewritten.replace('>> 4', '>> 3')
        errors = opt.verify_canonical('sample.rs', tampered, {})
        self.assertEqual(len(errors), 1)
        self.assertIn('TokenExtra', errors[0])

    def test_verify_canonical_detects_unrewritten_zero_init(self):
        edit = opt.ZERO_INIT_EDITS[0]
        edits_by_file = {edit['file']: [edit]}
        errors = opt.verify_canonical(edit['file'], edit['old'], edits_by_file)
        self.assertEqual(len(errors), 1)
        self.assertIn('zero-init', errors[0])

    def test_bitfield_math_matches_c_signed_and_unsigned_semantics(self):
        # Verify signed 4-bit cdef_strength (bits 11..=14 => byte 1 bits 3..=6)
        # over all 16 signed values (-8..=7) and all possible surrounding bits.
        for val in range(-8, 8):
            for other in (0x00, 0x07, 0x80, 0x87):
                b1 = (other & ~(0x0F << 3)) | (((val & 0xFF) & 0x0F) << 3)
                # Rust: ((b1 << 1) as i8) >> 4
                shifted = (b1 << 1) & 0xFF
                as_i8 = shifted - 256 if shifted >= 128 else shifted
                got = as_i8 >> 4
                self.assertEqual(got, val)
                # Surrounding bits must be preserved untouched.
                self.assertEqual(b1 & ~(0x0F << 3), other & ~(0x0F << 3))

        # Verify signed 4-bit color_ctx (bits 4..=7 => byte 0 bits 4..=7).
        for val in range(-8, 8):
            for low in range(16):
                b0 = (low & ~0xF0) | (((val & 0xFF) & 0x0F) << 4)
                as_i8 = b0 - 256 if b0 >= 128 else b0
                got = as_i8 >> 4
                self.assertEqual(got, val)
                self.assertEqual(b0 & 0x0F, low)


if __name__ == '__main__':
    unittest.main()
