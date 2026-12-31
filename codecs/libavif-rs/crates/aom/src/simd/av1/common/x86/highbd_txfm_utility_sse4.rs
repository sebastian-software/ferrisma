/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/common/x86/highbd_txfm_utility_sse4.h
// (ADR 0056, ADR 0058). Names, order, and intrinsic sequences follow the
// original. Every helper carries the smallest target feature its own
// intrinsics need: `sse2` for the transposes, `sse4.1` for the half
// butterflies (`_mm_mullo_epi32`).
//
// Translation notes:
// - TRANSPOSE_4X4 stays a macro (macro_rules, importable as
//   `crate::simd::av1__common__x86__highbd_txfm_utility_sse4::TRANSPOSE_4X4`)
//   because its last four arguments are assignment targets. It evaluates its
//   arguments exactly as the C macro does (x0..x3 twice each, before any
//   output is written).
// - Array parameters stay raw pointers (`in[i]` -> `*in_.add(i)`).
// - half_btf_sse4_1 and half_btf_0_sse4_1 pass their run-time `bit` to
//   `_mm_srai_epi32`. GCC and Clang lower a non-constant count to PSRAD xmm,
//   xmm with the count zero-extended by MOVD, so it is translated with the
//   count-register intrinsic `_mm_sra_epi32(x, _mm_cvtsi32_si128(bit))`, which
//   is bit-identical for every `int` count. The callers pass table-driven
//   `cos_bit` values, so a const-generic signature is not possible.
// - The function-pointer typedefs become `Option<unsafe fn(..)>` aliases, as in
//   the Neon translations, so dispatch tables can hold NULL entries.
// - The prototype of av1_highbd_inv_txfm2d_add_universe_sse4_1 declares a
//   function defined in highbd_inv_txfm_sse4.c; it belongs to that file's
//   translation and is not repeated here.

use core::arch::x86_64::*;

macro_rules! TRANSPOSE_4X4 {
    ($x0:expr, $x1:expr, $x2:expr, $x3:expr, $y0:expr, $y1:expr, $y2:expr, $y3:expr) => {{
        let u0: ::core::arch::x86_64::__m128i;
        let u1: ::core::arch::x86_64::__m128i;
        let u2: ::core::arch::x86_64::__m128i;
        let u3: ::core::arch::x86_64::__m128i;
        u0 = ::core::arch::x86_64::_mm_unpacklo_epi32($x0, $x1);
        u1 = ::core::arch::x86_64::_mm_unpackhi_epi32($x0, $x1);
        u2 = ::core::arch::x86_64::_mm_unpacklo_epi32($x2, $x3);
        u3 = ::core::arch::x86_64::_mm_unpackhi_epi32($x2, $x3);
        $y0 = ::core::arch::x86_64::_mm_unpacklo_epi64(u0, u2);
        $y1 = ::core::arch::x86_64::_mm_unpackhi_epi64(u0, u2);
        $y2 = ::core::arch::x86_64::_mm_unpacklo_epi64(u1, u3);
        $y3 = ::core::arch::x86_64::_mm_unpackhi_epi64(u1, u3);
    }};
}
// Unused until the SSE4.1 transform translations import it.
#[allow(unused_imports)]
pub(crate) use TRANSPOSE_4X4;

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_4x4_vals(x: [__m128i; 4]) -> [__m128i; 4] {
    let u0 = _mm_unpacklo_epi32(x[0], x[1]);
    let u1 = _mm_unpackhi_epi32(x[0], x[1]);
    let u2 = _mm_unpacklo_epi32(x[2], x[3]);
    let u3 = _mm_unpackhi_epi32(x[2], x[3]);
    [
        _mm_unpacklo_epi64(u0, u2),
        _mm_unpackhi_epi64(u0, u2),
        _mm_unpacklo_epi64(u1, u3),
        _mm_unpackhi_epi64(u1, u3),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_8x8_arr(in_: &[__m128i; 16]) -> [__m128i; 16] {
    let mut out = [_mm_setzero_si128(); 16];
    TRANSPOSE_4X4!(in_[0], in_[2], in_[4], in_[6], out[0], out[2], out[4], out[6]);
    TRANSPOSE_4X4!(in_[1], in_[3], in_[5], in_[7], out[8], out[10], out[12], out[14]);
    TRANSPOSE_4X4!(in_[8], in_[10], in_[12], in_[14], out[1], out[3], out[5], out[7]);
    TRANSPOSE_4X4!(in_[9], in_[11], in_[13], in_[15], out[9], out[11], out[13], out[15]);
    out
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_8x8(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 16 initialized `__m128i` values and `out`
    // points to 16 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 16]).read();
    (out as *mut [__m128i; 16]).write(transpose_8x8_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16x16_arr(in_: &[__m128i; 64]) -> [__m128i; 64] {
    let mut out = [_mm_setzero_si128(); 64];
    // Upper left 8x8
    TRANSPOSE_4X4!(in_[0], in_[4], in_[8], in_[12], out[0], out[4], out[8], out[12]);
    TRANSPOSE_4X4!(in_[1], in_[5], in_[9], in_[13], out[16], out[20], out[24], out[28]);
    TRANSPOSE_4X4!(in_[16], in_[20], in_[24], in_[28], out[1], out[5], out[9], out[13]);
    TRANSPOSE_4X4!(in_[17], in_[21], in_[25], in_[29], out[17], out[21], out[25], out[29]);

    // Upper right 8x8
    TRANSPOSE_4X4!(in_[2], in_[6], in_[10], in_[14], out[32], out[36], out[40], out[44]);
    TRANSPOSE_4X4!(in_[3], in_[7], in_[11], in_[15], out[48], out[52], out[56], out[60]);
    TRANSPOSE_4X4!(in_[18], in_[22], in_[26], in_[30], out[33], out[37], out[41], out[45]);
    TRANSPOSE_4X4!(in_[19], in_[23], in_[27], in_[31], out[49], out[53], out[57], out[61]);

    // Lower left 8x8
    TRANSPOSE_4X4!(in_[32], in_[36], in_[40], in_[44], out[2], out[6], out[10], out[14]);
    TRANSPOSE_4X4!(in_[33], in_[37], in_[41], in_[45], out[18], out[22], out[26], out[30]);
    TRANSPOSE_4X4!(in_[48], in_[52], in_[56], in_[60], out[3], out[7], out[11], out[15]);
    TRANSPOSE_4X4!(in_[49], in_[53], in_[57], in_[61], out[19], out[23], out[27], out[31]);

    // Lower right 8x8
    TRANSPOSE_4X4!(in_[34], in_[38], in_[42], in_[46], out[34], out[38], out[42], out[46]);
    TRANSPOSE_4X4!(in_[35], in_[39], in_[43], in_[47], out[50], out[54], out[58], out[62]);
    TRANSPOSE_4X4!(in_[50], in_[54], in_[58], in_[62], out[35], out[39], out[43], out[47]);
    TRANSPOSE_4X4!(in_[51], in_[55], in_[59], in_[63], out[51], out[55], out[59], out[63]);
    out
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16x16(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 64 initialized `__m128i` values and `out`
    // points to 64 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 64]).read();
    (out as *mut [__m128i; 64]).write(transpose_16x16_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_8nx8n(
    input: *const __m128i,
    output: *mut __m128i,
    width: i32,
    height: i32,
) {
    // SAFETY: caller guarantees `width >= 0` and `height >= 0` are multiples of 4, `input` points
    // to `(height / 4) * width` initialized `__m128i` values, and `output` points to
    // `(width / 4) * height` writable `__m128i` slots not overlapping `input`.
    let numcol = height >> 2;
    let numrow = width >> 2;
    for j in 0..numrow {
        for i in 0..numcol {
            let in_base = (i * width + j) as isize;
            let nr = numrow as isize;
            let y = transpose_4x4_vals([
                *input.offset(in_base),
                *input.offset(in_base + nr),
                *input.offset(in_base + 2 * nr),
                *input.offset(in_base + 3 * nr),
            ]);
            let out_base = (j * height + i) as isize;
            let nc = numcol as isize;
            *output.offset(out_base) = y[0];
            *output.offset(out_base + nc) = y[1];
            *output.offset(out_base + 2 * nc) = y[2];
            *output.offset(out_base + 3 * nc) = y[3];
        }
    }
}

// Note:
//  rounding = 1 << (bit - 1)
#[inline]
#[target_feature(enable = "sse4.1")]
fn half_btf_vals_sse4_1(
    w0: __m128i,
    n0: __m128i,
    w1: __m128i,
    n1: __m128i,
    rounding: __m128i,
    bit: i32,
) -> __m128i {
    let x = _mm_mullo_epi32(w0, n0);
    let y = _mm_mullo_epi32(w1, n1);
    let x = _mm_add_epi32(_mm_add_epi32(x, y), rounding);
    // _mm_srai_epi32(x, bit) with a run-time count.
    _mm_sra_epi32(x, _mm_cvtsi32_si128(bit))
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub unsafe fn half_btf_sse4_1(
    w0: *const __m128i,
    n0: *const __m128i,
    w1: *const __m128i,
    n1: *const __m128i,
    rounding: *const __m128i,
    bit: i32,
) -> __m128i {
    // SAFETY: caller guarantees `w0`, `n0`, `w1`, `n1`, and `rounding` each point to an
    // initialized, 16-byte-aligned `__m128i`.
    half_btf_vals_sse4_1(*w0, *n0, *w1, *n1, *rounding, bit)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn half_btf_0_vals_sse4_1(w0: __m128i, n0: __m128i, rounding: __m128i, bit: i32) -> __m128i {
    let x = _mm_add_epi32(_mm_mullo_epi32(w0, n0), rounding);
    // _mm_srai_epi32(x, bit) with a run-time count.
    _mm_sra_epi32(x, _mm_cvtsi32_si128(bit))
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub unsafe fn half_btf_0_sse4_1(
    w0: *const __m128i,
    n0: *const __m128i,
    rounding: *const __m128i,
    bit: i32,
) -> __m128i {
    // SAFETY: caller guarantees `w0`, `n0`, and `rounding` each point to an initialized,
    // 16-byte-aligned `__m128i`.
    half_btf_0_vals_sse4_1(*w0, *n0, *rounding, bit)
}

pub type transform_1d_sse4_1 =
    Option<unsafe fn(*mut __m128i, *mut __m128i, i32, i32, i32, i32)>;

pub type fwd_transform_1d_sse4_1 = Option<unsafe fn(*mut __m128i, *mut __m128i, i32, i32)>;
