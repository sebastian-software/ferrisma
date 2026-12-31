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
    let d0 = transpose_4x4_vals([in_[0], in_[2], in_[4], in_[6]]);
    out[0] = d0[0];
    out[2] = d0[1];
    out[4] = d0[2];
    out[6] = d0[3];

    let a = transpose_4x4_vals([in_[1], in_[3], in_[5], in_[7]]);
    out[8] = a[0];
    out[10] = a[1];
    out[12] = a[2];
    out[14] = a[3];

    let b = transpose_4x4_vals([in_[8], in_[10], in_[12], in_[14]]);
    out[1] = b[0];
    out[3] = b[1];
    out[5] = b[2];
    out[7] = b[3];

    let d1 = transpose_4x4_vals([in_[9], in_[11], in_[13], in_[15]]);
    out[9] = d1[0];
    out[11] = d1[1];
    out[13] = d1[2];
    out[15] = d1[3];
    out
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_8x8(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 16 initialized, 16-byte-aligned `__m128i` values
    // and `out` points to 16 writable, 16-byte-aligned `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 16]).read();
    (out as *mut [__m128i; 16]).write(transpose_8x8_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16x16_arr(in_: &[__m128i; 64]) -> [__m128i; 64] {
    let mut out = [_mm_setzero_si128(); 64];
    for r in 0..4usize {
        let diag = r * 16 + r;
        let d = transpose_4x4_vals([in_[diag], in_[diag + 4], in_[diag + 8], in_[diag + 12]]);
        out[diag] = d[0];
        out[diag + 4] = d[1];
        out[diag + 8] = d[2];
        out[diag + 12] = d[3];

        for c in (r + 1)..4usize {
            let rc = r * 16 + c;
            let cr = c * 16 + r;
            let a = transpose_4x4_vals([in_[rc], in_[rc + 4], in_[rc + 8], in_[rc + 12]]);
            let b = transpose_4x4_vals([in_[cr], in_[cr + 4], in_[cr + 8], in_[cr + 12]]);
            out[cr] = a[0];
            out[cr + 4] = a[1];
            out[cr + 8] = a[2];
            out[cr + 12] = a[3];
            out[rc] = b[0];
            out[rc + 4] = b[1];
            out[rc + 8] = b[2];
            out[rc + 12] = b[3];
        }
    }
    out
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16x16(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 64 initialized, 16-byte-aligned `__m128i` values
    // and `out` points to 64 writable, 16-byte-aligned `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 64]).read();
    (out as *mut [__m128i; 64]).write(transpose_16x16_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_8nx8n_core(
    width: i32,
    height: i32,
    mut load: impl FnMut(isize) -> __m128i,
    mut store: impl FnMut(isize, __m128i),
) {
    let numcol = height >> 2;
    let numrow = width >> 2;
    for j in 0..numrow {
        for i in 0..numcol {
            let in_base = (i * width + j) as isize;
            let nr = numrow as isize;
            let y = transpose_4x4_vals([
                load(in_base),
                load(in_base + nr),
                load(in_base + 2 * nr),
                load(in_base + 3 * nr),
            ]);
            let out_base = (j * height + i) as isize;
            let nc = numcol as isize;
            store(out_base, y[0]);
            store(out_base + nc, y[1]);
            store(out_base + 2 * nc, y[2]);
            store(out_base + 3 * nc, y[3]);
        }
    }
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
    transpose_8nx8n_core(
        width,
        height,
        |off| *input.offset(off),
        |off, v| *output.offset(off) = v,
    );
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
