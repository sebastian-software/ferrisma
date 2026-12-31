/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/x86/intrapred_avx2.c (ADR 0056,
// ADR 0058). Upstream compiles this file with -mavx2.
//
// Only the high-bitdepth directional predictors are translated:
// av1_highbd_dr_prediction_z1_avx2, av1_highbd_dr_prediction_z2_avx2 and
// av1_highbd_dr_prediction_z3_avx2, with the CONFIG_AV1_HIGHBITDEPTH tables
// and transposes and the static helpers they call.
// Pure-vector mask loaders, transposes, and per-row interpolation kernels run
// in safe `#[target_feature(enable = "avx2")]` functions; raw-pointer RTCD
// entrypoints and buffer load/store loops remain `unsafe fn` with explicit
// `SAFETY:` comments.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use core::arch::x86_64::*;
use ptr_ops::*;

use crate::simd::aom_dsp__x86__intrapred_utils::{
    transpose, transpose16x16_sse2, transpose4x16_sse2, transpose_TX_16X16, EvenOddMaskx,
    LoadMaskx, LoadMaskz2,
};
use crate::simd::aom_dsp__x86__intrapred_x86::*;
use crate::simd::aom_dsp__x86__lpf_common_sse2::*;
use crate::simd::aom_dsp__x86__synonyms::*;

#[repr(C, align(16))]
struct Aligned16<T>(T);

#[repr(C, align(32))]
struct Aligned32<T>(T);

// CONFIG_AV1_HIGHBITDEPTH
#[rustfmt::skip]
static HighbdLoadMaskx: Aligned16<[[u8; 16]; 8]> = Aligned16([
    [ 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15 ],
    [ 0, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 ],
    [ 0, 1, 0, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 3, 4, 5, 6, 7 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 3, 4, 5 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 2, 3 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1 ],
]);

#[rustfmt::skip]
static HighbdEvenOddMaskx4: Aligned16<[[u8; 16]; 4]> = Aligned16([
    [ 0, 1, 4, 5, 8, 9, 12, 13, 2, 3, 6, 7, 10, 11, 14, 15 ],
    [ 0, 1, 2, 3, 6, 7, 10, 11, 14, 15, 4, 5, 8, 9, 12, 13 ],
    [ 0, 1, 0, 1, 4, 5, 8, 9, 12, 13, 0, 1, 6, 7, 10, 11 ],
    [ 0, 1, 0, 1, 0, 1, 6, 7, 10, 11, 14, 15, 0, 1, 8, 9 ],
]);

#[rustfmt::skip]
static HighbdEvenOddMaskx: Aligned16<[[u8; 32]; 8]> = Aligned16([
    [ 0, 1, 4, 5, 8,  9,  12, 13, 16, 17, 20, 21, 24, 25, 28, 29,
      2, 3, 6, 7, 10, 11, 14, 15, 18, 19, 22, 23, 26, 27, 30, 31 ],
    [ 0, 1, 2, 3, 6, 7, 10, 11, 14, 15, 18, 19, 22, 23, 26, 27,
      0, 1, 4, 5, 8, 9, 12, 13, 16, 17, 20, 21, 24, 25, 28, 29 ],
    [ 0, 1, 0, 1, 4, 5, 8,  9,  12, 13, 16, 17, 20, 21, 24, 25,
      0, 1, 0, 1, 6, 7, 10, 11, 14, 15, 18, 19, 22, 23, 26, 27 ],
    [ 0, 1, 0, 1, 0, 1, 6, 7, 10, 11, 14, 15, 18, 19, 22, 23,
      0, 1, 0, 1, 0, 1, 8, 9, 12, 13, 16, 17, 20, 21, 24, 25 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 8,  9,  12, 13, 16, 17, 20, 21,
      0, 1, 0, 1, 0, 1, 0, 1, 10, 11, 14, 15, 18, 19, 22, 23 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 10, 11, 14, 15, 18, 19,
      0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 12, 13, 16, 17, 20, 21 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 12, 13, 16, 17,
      0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 14, 15, 18, 19 ],
    [ 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 14, 15,
      0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 16, 17 ],
]);

#[rustfmt::skip]
static HighbdBaseMask: Aligned32<[[u16; 16]; 17]> = Aligned32([
    [ 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff ],
]);

#[inline]
#[target_feature(enable = "avx2")]
fn load_mask128(row: &[u8; 16]) -> __m128i {
    _mm_setr_epi8(
        row[0] as i8,
        row[1] as i8,
        row[2] as i8,
        row[3] as i8,
        row[4] as i8,
        row[5] as i8,
        row[6] as i8,
        row[7] as i8,
        row[8] as i8,
        row[9] as i8,
        row[10] as i8,
        row[11] as i8,
        row[12] as i8,
        row[13] as i8,
        row[14] as i8,
        row[15] as i8,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_even_odd_mask_hi(idx: usize) -> __m128i {
    let row = &HighbdEvenOddMaskx.0[idx];
    _mm_setr_epi8(
        row[16] as i8,
        row[17] as i8,
        row[18] as i8,
        row[19] as i8,
        row[20] as i8,
        row[21] as i8,
        row[22] as i8,
        row[23] as i8,
        row[24] as i8,
        row[25] as i8,
        row[26] as i8,
        row[27] as i8,
        row[28] as i8,
        row[29] as i8,
        row[30] as i8,
        row[31] as i8,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_even_odd_mask_lo(idx: usize) -> __m128i {
    let row = &HighbdEvenOddMaskx.0[idx];
    _mm_setr_epi8(
        row[0] as i8,
        row[1] as i8,
        row[2] as i8,
        row[3] as i8,
        row[4] as i8,
        row[5] as i8,
        row[6] as i8,
        row[7] as i8,
        row[8] as i8,
        row[9] as i8,
        row[10] as i8,
        row[11] as i8,
        row[12] as i8,
        row[13] as i8,
        row[14] as i8,
        row[15] as i8,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn base_mask128(base_min_diff: i32) -> __m128i {
    let r = &HighbdBaseMask.0[base_min_diff as usize];
    _mm_setr_epi16(
        r[0] as i16,
        r[1] as i16,
        r[2] as i16,
        r[3] as i16,
        r[4] as i16,
        r[5] as i16,
        r[6] as i16,
        r[7] as i16,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn base_mask256(base_min_diff: i32) -> __m256i {
    let r = &HighbdBaseMask.0[base_min_diff as usize];
    _mm256_setr_epi16(
        r[0] as i16,
        r[1] as i16,
        r[2] as i16,
        r[3] as i16,
        r[4] as i16,
        r[5] as i16,
        r[6] as i16,
        r[7] as i16,
        r[8] as i16,
        r[9] as i16,
        r[10] as i16,
        r[11] as i16,
        r[12] as i16,
        r[13] as i16,
        r[14] as i16,
        r[15] as i16,
    )
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn highbd_transpose16x4_8x8_sse2(x: &[__m128i; 16]) -> [__m128i; 8] {
    let mut r0 = _mm_unpacklo_epi16(x[0], x[1]);
    let mut r1 = _mm_unpacklo_epi16(x[2], x[3]);
    let mut r2 = _mm_unpacklo_epi16(x[4], x[5]);
    let mut r3 = _mm_unpacklo_epi16(x[6], x[7]);

    let mut r4 = _mm_unpacklo_epi16(x[8], x[9]);
    let mut r5 = _mm_unpacklo_epi16(x[10], x[11]);
    let mut r6 = _mm_unpacklo_epi16(x[12], x[13]);
    let mut r7 = _mm_unpacklo_epi16(x[14], x[15]);

    let r8 = _mm_unpacklo_epi32(r0, r1);
    let r9 = _mm_unpackhi_epi32(r0, r1);
    let r10 = _mm_unpacklo_epi32(r2, r3);
    let r11 = _mm_unpackhi_epi32(r2, r3);

    let r12 = _mm_unpacklo_epi32(r4, r5);
    let r13 = _mm_unpackhi_epi32(r4, r5);
    let r14 = _mm_unpacklo_epi32(r6, r7);
    let r15 = _mm_unpackhi_epi32(r6, r7);

    r0 = _mm_unpacklo_epi64(r8, r9);
    r1 = _mm_unpackhi_epi64(r8, r9);
    r2 = _mm_unpacklo_epi64(r10, r11);
    r3 = _mm_unpackhi_epi64(r10, r11);

    r4 = _mm_unpacklo_epi64(r12, r13);
    r5 = _mm_unpackhi_epi64(r12, r13);
    r6 = _mm_unpacklo_epi64(r14, r15);
    r7 = _mm_unpackhi_epi64(r14, r15);

    [
        _mm_unpacklo_epi64(r0, r2),
        _mm_unpacklo_epi64(r4, r6),
        _mm_unpacklo_epi64(r1, r3),
        _mm_unpacklo_epi64(r5, r7),
        _mm_unpackhi_epi64(r0, r2),
        _mm_unpackhi_epi64(r4, r6),
        _mm_unpackhi_epi64(r1, r3),
        _mm_unpackhi_epi64(r5, r7),
    ]
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_transpose4x16_avx2(x: &[__m256i; 4]) -> [__m256i; 4] {
    let w0 = _mm256_unpacklo_epi16(x[0], x[1]);
    let w1 = _mm256_unpacklo_epi16(x[2], x[3]);
    let w2 = _mm256_unpackhi_epi16(x[0], x[1]);
    let w3 = _mm256_unpackhi_epi16(x[2], x[3]);

    let ww0 = _mm256_unpacklo_epi32(w0, w1);
    let ww1 = _mm256_unpacklo_epi32(w2, w3);
    let d0 = _mm256_unpacklo_epi64(ww0, ww1);
    let d1 = _mm256_unpackhi_epi64(ww0, ww1);

    let ww0 = _mm256_unpackhi_epi32(w0, w1);
    let ww1 = _mm256_unpackhi_epi32(w2, w3);
    let d2 = _mm256_unpacklo_epi64(ww0, ww1);
    let d3 = _mm256_unpackhi_epi64(ww0, ww1);
    [d0, d1, d2, d3]
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_transpose8x16_16x8_avx2(x: &[__m256i; 8]) -> [__m256i; 8] {
    let w0 = _mm256_unpacklo_epi16(x[0], x[1]);
    let w1 = _mm256_unpacklo_epi16(x[2], x[3]);
    let w2 = _mm256_unpacklo_epi16(x[4], x[5]);
    let w3 = _mm256_unpacklo_epi16(x[6], x[7]);

    let ww0 = _mm256_unpacklo_epi32(w0, w1);
    let ww1 = _mm256_unpacklo_epi32(w2, w3);
    let d0 = _mm256_unpacklo_epi64(ww0, ww1);
    let d1 = _mm256_unpackhi_epi64(ww0, ww1);

    let ww0 = _mm256_unpackhi_epi32(w0, w1);
    let ww1 = _mm256_unpackhi_epi32(w2, w3);
    let d2 = _mm256_unpacklo_epi64(ww0, ww1);
    let d3 = _mm256_unpackhi_epi64(ww0, ww1);

    let w0 = _mm256_unpackhi_epi16(x[0], x[1]);
    let w1 = _mm256_unpackhi_epi16(x[2], x[3]);
    let w2 = _mm256_unpackhi_epi16(x[4], x[5]);
    let w3 = _mm256_unpackhi_epi16(x[6], x[7]);

    let ww0 = _mm256_unpacklo_epi32(w0, w1);
    let ww1 = _mm256_unpacklo_epi32(w2, w3);
    let d4 = _mm256_unpacklo_epi64(ww0, ww1);
    let d5 = _mm256_unpackhi_epi64(ww0, ww1);

    let ww0 = _mm256_unpackhi_epi32(w0, w1);
    let ww1 = _mm256_unpackhi_epi32(w2, w3);
    let d6 = _mm256_unpacklo_epi64(ww0, ww1);
    let d7 = _mm256_unpackhi_epi64(ww0, ww1);
    [d0, d1, d2, d3, d4, d5, d6, d7]
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_transpose16x16_avx2(x: &[__m256i; 16]) -> [__m256i; 16] {
    let mut dd = [_mm256_setzero_si256(); 16];
    let lo = highbd_transpose8x16_16x8_avx2((&x[0..8]).try_into().unwrap());
    let hi = highbd_transpose8x16_16x8_avx2((&x[8..16]).try_into().unwrap());
    for i in 0..8 {
        dd[i] = lo[i];
        dd[i + 8] = hi[i];
    }
    let mut d = [_mm256_setzero_si256(); 16];
    for i in 0..8 {
        d[i] = _mm256_insertf128_si256::<1>(dd[i], _mm256_castsi256_si128(dd[i + 8]));
        d[i + 8] = _mm256_insertf128_si256::<0>(dd[i + 8], _mm256_extracti128_si256::<1>(dd[i]));
    }
    d
}

// Pure-SIMD interpolation kernels for high-bitdepth zone 1 and zone 2 predictors.

#[inline]
#[target_feature(enable = "avx2")]
fn z1_4_16bit_row(
    mut a0_128: __m128i,
    mut a1_128: __m128i,
    a_mbase_x: __m128i,
    max_base_x128: __m128i,
    a16: __m256i,
    c3f: __m256i,
    base: i32,
    x: i32,
    upsample_above: i32,
) -> __m128i {
    let (base_inc128, shift) = if upsample_above != 0 {
        a0_128 = _mm_shuffle_epi8(a0_128, load_mask128(&HighbdEvenOddMaskx4.0[0]));
        a1_128 = _mm_srli_si128::<8>(a0_128);
        (
            _mm_setr_epi16(
                base as i16,
                (base + 2) as i16,
                (base + 4) as i16,
                (base + 6) as i16,
                (base + 8) as i16,
                (base + 10) as i16,
                (base + 12) as i16,
                (base + 14) as i16,
            ),
            _mm256_srli_epi16::<1>(_mm256_and_si256(
                _mm256_sll_epi16(
                    _mm256_set1_epi16(x as i16),
                    _mm_cvtsi32_si128(upsample_above),
                ),
                _mm256_set1_epi16(0x3f),
            )),
        )
    } else {
        (
            _mm_setr_epi16(
                base as i16,
                (base + 1) as i16,
                (base + 2) as i16,
                (base + 3) as i16,
                (base + 4) as i16,
                (base + 5) as i16,
                (base + 6) as i16,
                (base + 7) as i16,
            ),
            _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f)),
        )
    };
    let a0 = _mm256_castsi128_si256(a0_128);
    let a1 = _mm256_castsi128_si256(a1_128);
    let diff = _mm256_sub_epi16(a1, a0);
    let a32 = _mm256_add_epi16(_mm256_slli_epi16::<5>(a0), a16);
    let res = _mm256_srli_epi16::<5>(_mm256_add_epi16(a32, _mm256_mullo_epi16(diff, shift)));
    let res1 = _mm256_castsi256_si128(res);
    let mask128 = _mm_cmpgt_epi16(max_base_x128, base_inc128);
    _mm_blendv_epi8(a_mbase_x, res1, mask128)
}

#[inline]
#[target_feature(enable = "avx2")]
fn z1_4_32bit_row(
    a0_raw: __m128i,
    a1_raw: __m128i,
    a_mbase_x: __m128i,
    max_base_x128: __m128i,
    a16: __m256i,
    base: i32,
    x: i32,
    upsample_above: i32,
) -> __m128i {
    let mut a0 = _mm256_cvtepu16_epi32(a0_raw);
    let mut a1 = _mm256_cvtepu16_epi32(a1_raw);
    let (base_inc128, shift) = if upsample_above != 0 {
        a0 = _mm256_permutevar8x32_epi32(a0, _mm256_set_epi32(7, 5, 3, 1, 6, 4, 2, 0));
        a1 = _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(a0));
        (
            _mm_setr_epi32(base, base + 2, base + 4, base + 6),
            _mm256_srli_epi32::<1>(_mm256_and_si256(
                _mm256_sll_epi32(_mm256_set1_epi32(x), _mm_cvtsi32_si128(upsample_above)),
                _mm256_set1_epi32(0x3f),
            )),
        )
    } else {
        (
            _mm_setr_epi32(base, base + 1, base + 2, base + 3),
            _mm256_srli_epi32::<1>(_mm256_and_si256(
                _mm256_set1_epi32(x),
                _mm256_set1_epi32(0x3f),
            )),
        )
    };
    let diff = _mm256_sub_epi32(a1, a0);
    let a32 = _mm256_add_epi32(_mm256_slli_epi32::<5>(a0), a16);
    let res = _mm256_srli_epi32::<5>(_mm256_add_epi32(a32, _mm256_mullo_epi32(diff, shift)));
    let res1 = _mm256_castsi256_si128(res);
    let res1 = _mm_packus_epi32(res1, res1);
    let mask128 = _mm_cmpgt_epi32(max_base_x128, base_inc128);
    let mask128 = _mm_packs_epi32(mask128, mask128);
    _mm_blendv_epi8(a_mbase_x, res1, mask128)
}

#[inline]
#[target_feature(enable = "avx2")]
fn z1_8_32bit_row(
    a0_raw: __m128i,
    a1_raw: __m128i,
    a0_1_raw: __m128i,
    a_mbase_x: __m256i,
    max_base_x256: __m256i,
    a16: __m256i,
    base: i32,
    x: i32,
    upsample_above: i32,
) -> __m128i {
    let mut a0 = _mm256_cvtepu16_epi32(a0_raw);
    let mut a1 = _mm256_cvtepu16_epi32(a1_raw);
    let (base_inc256, shift) = if upsample_above != 0 {
        let perm = _mm256_set_epi32(7, 5, 3, 1, 6, 4, 2, 0);
        a0 = _mm256_permutevar8x32_epi32(a0, perm);
        a1 = _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(a0));
        let a0_1 = _mm256_permutevar8x32_epi32(_mm256_cvtepu16_epi32(a0_1_raw), perm);
        let a1_1 = _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(a0_1));
        a0 = _mm256_inserti128_si256::<1>(a0, _mm256_castsi256_si128(a0_1));
        a1 = _mm256_inserti128_si256::<1>(a1, _mm256_castsi256_si128(a1_1));
        (
            _mm256_setr_epi32(
                base,
                base + 2,
                base + 4,
                base + 6,
                base + 8,
                base + 10,
                base + 12,
                base + 14,
            ),
            _mm256_srli_epi32::<1>(_mm256_and_si256(
                _mm256_sll_epi32(_mm256_set1_epi32(x), _mm_cvtsi32_si128(upsample_above)),
                _mm256_set1_epi32(0x3f),
            )),
        )
    } else {
        (
            _mm256_setr_epi32(
                base,
                base + 1,
                base + 2,
                base + 3,
                base + 4,
                base + 5,
                base + 6,
                base + 7,
            ),
            _mm256_srli_epi32::<1>(_mm256_and_si256(
                _mm256_set1_epi32(x),
                _mm256_set1_epi32(0x3f),
            )),
        )
    };
    let diff = _mm256_sub_epi32(a1, a0);
    let a32 = _mm256_add_epi32(_mm256_slli_epi32::<5>(a0), a16);
    let res = _mm256_srli_epi32::<5>(_mm256_add_epi32(a32, _mm256_mullo_epi32(diff, shift)));
    let res1 = _mm256_packus_epi32(
        res,
        _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(res)),
    );
    let mask256 = _mm256_cmpgt_epi32(max_base_x256, base_inc256);
    let mask256 = _mm256_packs_epi32(
        mask256,
        _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(mask256)),
    );
    _mm256_castsi256_si128(_mm256_blendv_epi8(a_mbase_x, res1, mask256))
}

#[inline]
#[target_feature(enable = "avx2")]
fn z1_8_16bit_row(
    mut a0_x128: __m128i,
    mut a1_x128: __m128i,
    a_mbase_x: __m256i,
    max_base_x256: __m256i,
    a16: __m256i,
    c3f: __m256i,
    base: i32,
    x: i32,
    upsample_above: i32,
) -> __m128i {
    let (base_inc256, shift) = if upsample_above != 0 {
        let m_lo = load_even_odd_mask_lo(0);
        let m_hi = load_even_odd_mask_hi(0);
        let atmp0 = _mm_shuffle_epi8(a0_x128, m_lo);
        let atmp1 = _mm_shuffle_epi8(a1_x128, m_lo);
        let atmp2 = _mm_shuffle_epi8(a0_x128, m_hi);
        let atmp3 = _mm_shuffle_epi8(a1_x128, m_hi);
        let mask0 = _mm_cmpgt_epi8(m_lo, _mm_set1_epi8(15));
        a0_x128 = _mm_blendv_epi8(atmp0, atmp1, mask0);
        let mask1 = _mm_cmpgt_epi8(m_hi, _mm_set1_epi8(15));
        a1_x128 = _mm_blendv_epi8(atmp2, atmp3, mask1);
        (
            _mm256_setr_epi16(
                base as i16,
                (base + 2) as i16,
                (base + 4) as i16,
                (base + 6) as i16,
                (base + 8) as i16,
                (base + 10) as i16,
                (base + 12) as i16,
                (base + 14) as i16,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ),
            _mm256_srli_epi16::<1>(_mm256_and_si256(
                _mm256_sll_epi16(
                    _mm256_set1_epi16(x as i16),
                    _mm_cvtsi32_si128(upsample_above),
                ),
                c3f,
            )),
        )
    } else {
        (
            _mm256_setr_epi16(
                base as i16,
                (base + 1) as i16,
                (base + 2) as i16,
                (base + 3) as i16,
                (base + 4) as i16,
                (base + 5) as i16,
                (base + 6) as i16,
                (base + 7) as i16,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ),
            _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f)),
        )
    };
    let a0 = _mm256_castsi128_si256(a0_x128);
    let a1 = _mm256_castsi128_si256(a1_x128);
    let diff = _mm256_sub_epi16(a1, a0);
    let a32 = _mm256_add_epi16(_mm256_slli_epi16::<5>(a0), a16);
    let res = _mm256_srli_epi16::<5>(_mm256_add_epi16(a32, _mm256_mullo_epi16(diff, shift)));
    let mask256 = _mm256_cmpgt_epi16(max_base_x256, base_inc256);
    _mm256_castsi256_si128(_mm256_blendv_epi8(a_mbase_x, res, mask256))
}

#[inline]
#[target_feature(enable = "avx2")]
fn interp_8_32bit_to_16bit(
    a0_raw: __m128i,
    a1_raw: __m128i,
    a16: __m256i,
    shift: __m256i,
) -> __m256i {
    let a0 = _mm256_cvtepu16_epi32(a0_raw);
    let a1 = _mm256_cvtepu16_epi32(a1_raw);
    let diff = _mm256_sub_epi32(a1, a0);
    let a32 = _mm256_add_epi32(_mm256_slli_epi32::<5>(a0), a16);
    let res = _mm256_srli_epi32::<5>(_mm256_add_epi32(a32, _mm256_mullo_epi32(diff, shift)));
    _mm256_packus_epi32(
        res,
        _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(res)),
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn z1_blend_16(
    res0: __m256i,
    res1: __m256i,
    a_mbase_x: __m256i,
    max_base_x256: __m256i,
    base: i32,
) -> __m256i {
    let combined = _mm256_inserti128_si256::<1>(res0, _mm256_castsi256_si128(res1));
    let base_inc256 = _mm256_setr_epi16(
        base as i16,
        (base + 1) as i16,
        (base + 2) as i16,
        (base + 3) as i16,
        (base + 4) as i16,
        (base + 5) as i16,
        (base + 6) as i16,
        (base + 7) as i16,
        (base + 8) as i16,
        (base + 9) as i16,
        (base + 10) as i16,
        (base + 11) as i16,
        (base + 12) as i16,
        (base + 13) as i16,
        (base + 14) as i16,
        (base + 15) as i16,
    );
    let mask256 = _mm256_cmpgt_epi16(max_base_x256, base_inc256);
    _mm256_blendv_epi8(a_mbase_x, combined, mask256)
}

#[inline]
#[target_feature(enable = "avx2")]
fn z1_16_16bit_chunk(
    a0: __m256i,
    a1: __m256i,
    a_mbase_x: __m256i,
    max_base_x256: __m256i,
    a16: __m256i,
    shift: __m256i,
    base: i32,
) -> __m256i {
    let diff = _mm256_sub_epi16(a1, a0);
    let a32 = _mm256_add_epi16(_mm256_slli_epi16::<5>(a0), a16);
    let res = _mm256_srli_epi16::<5>(_mm256_add_epi16(a32, _mm256_mullo_epi16(diff, shift)));
    let base_inc256 = _mm256_setr_epi16(
        base as i16,
        (base + 1) as i16,
        (base + 2) as i16,
        (base + 3) as i16,
        (base + 4) as i16,
        (base + 5) as i16,
        (base + 6) as i16,
        (base + 7) as i16,
        (base + 8) as i16,
        (base + 9) as i16,
        (base + 10) as i16,
        (base + 11) as i16,
        (base + 12) as i16,
        (base + 13) as i16,
        (base + 14) as i16,
        (base + 15) as i16,
    );
    let mask256 = _mm256_cmpgt_epi16(max_base_x256, base_inc256);
    _mm256_blendv_epi8(a_mbase_x, res, mask256)
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_4xN_internal_avx2(
    N: i32,
    dst: &mut [__m128i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
) {
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((N + 4) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x128 = _mm_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dst[i as usize] = a_mbase_x;
            }
            return;
        }
        let a0_128 = load_above_128(base as isize);
        let a1_128 = load_above_128(base as isize + 1);
        dst[r as usize] = z1_4_16bit_row(
            a0_128,
            a1_128,
            a_mbase_x,
            max_base_x128,
            a16,
            c3f,
            base,
            x,
            upsample_above,
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
    N: i32,
    dst: &mut [__m128i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
) {
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((N + 4) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x128 = _mm_set1_epi32(max_base_x);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dst[i as usize] = a_mbase_x;
            }
            return;
        }
        let a0_raw = load_above_128(base as isize);
        let a1_raw = load_above_128(base as isize + 1);
        dst[r as usize] = z1_4_32bit_row(
            a0_raw,
            a1_raw,
            a_mbase_x,
            max_base_x128,
            a16,
            base,
            x,
            upsample_above,
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_4xN_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    dx: i32,
    bd: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
    store_dst_64: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_128,
        );
    }
    for i in 0..N {
        store_dst_64(stride * i as isize, dstvec[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
    N: i32,
    dst: &mut [__m128i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
) {
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((8 + N) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi32(max_base_x);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dst[i as usize] = _mm256_castsi256_si128(a_mbase_x);
            }
            return;
        }
        let a0_raw = load_above_128(base as isize);
        let a1_raw = load_above_128(base as isize + 1);
        let a0_1_raw = if upsample_above != 0 {
            load_above_128(base as isize + 8)
        } else {
            _mm_setzero_si128()
        };
        dst[r as usize] = z1_8_32bit_row(
            a0_raw,
            a1_raw,
            a0_1_raw,
            a_mbase_x,
            max_base_x256,
            a16,
            base,
            x,
            upsample_above,
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_8xN_internal_avx2(
    N: i32,
    dst: &mut [__m128i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
) {
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((8 + N) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dst[i as usize] = _mm256_castsi256_si128(a_mbase_x);
            }
            return;
        }
        let a0_x128 = load_above_128(base as isize);
        let a1_x128 = if upsample_above != 0 {
            load_above_128(base as isize + 8)
        } else {
            load_above_128(base as isize + 1)
        };
        dst[r as usize] = z1_8_16bit_row(
            a0_x128,
            a1_x128,
            a_mbase_x,
            max_base_x256,
            a16,
            c3f,
            base,
            x,
            upsample_above,
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_8xN_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    dx: i32,
    bd: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_128,
        );
    }
    for i in 0..N {
        store_dst_128(stride * i as isize, dstvec[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
    N: i32,
    dstvec: &mut [__m256i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
) {
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (16 + N) - 1;
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dstvec[i as usize] = a_mbase_x;
            }
            return;
        }
        let shift = _mm256_srli_epi32::<1>(_mm256_and_si256(
            _mm256_set1_epi32(x),
            _mm256_set1_epi32(0x3f),
        ));
        let res0 = interp_8_32bit_to_16bit(
            load_above_128(base as isize),
            load_above_128(base as isize + 1),
            a16,
            shift,
        );
        let res1 = if max_base_x - base > 8 {
            interp_8_32bit_to_16bit(
                load_above_128(base as isize + 8),
                load_above_128(base as isize + 9),
                a16,
                shift,
            )
        } else {
            a_mbase_x
        };
        dstvec[r as usize] = z1_blend_16(res0, res1, a_mbase_x, max_base_x256, base);
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_16xN_internal_avx2(
    N: i32,
    dstvec: &mut [__m256i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_256: &impl Fn(isize) -> __m256i,
) {
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (16 + N) - 1;
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dstvec[i as usize] = a_mbase_x;
            }
            return;
        }
        let shift = _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        let a0 = load_above_256(base as isize);
        let a1 = load_above_256(base as isize + 1);
        dstvec[r as usize] = z1_16_16bit_chunk(a0, a1, a_mbase_x, max_base_x256, a16, shift, base);
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_16xN_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    dx: i32,
    bd: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_above_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 64];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_128,
        );
    }
    for i in 0..N {
        store_dst_256(stride * i as isize, dstvec[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
    N: i32,
    dstvec: &mut [__m256i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
) {
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (32 + N) - 1;
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dstvec[i as usize] = a_mbase_x;
                dstvec[(i + N) as usize] = a_mbase_x;
            }
            return;
        }
        let shift = _mm256_srli_epi32::<1>(_mm256_and_si256(_mm256_set1_epi32(x), c3f));
        for j in (0..32).step_by(16) {
            let mdif = max_base_x - (base + j);
            let res1 = if mdif <= 0 {
                a_mbase_x
            } else {
                let res0 = interp_8_32bit_to_16bit(
                    load_above_128((base + j) as isize),
                    load_above_128((base + 1 + j) as isize),
                    a16,
                    shift,
                );
                let res_hi = if mdif > 8 {
                    interp_8_32bit_to_16bit(
                        load_above_128((base + 8 + j) as isize),
                        load_above_128((base + 9 + j) as isize),
                        a16,
                        shift,
                    )
                } else {
                    a_mbase_x
                };
                z1_blend_16(res0, res_hi, a_mbase_x, max_base_x256, base + j)
            };
            if j == 0 {
                dstvec[r as usize] = res1;
            } else {
                dstvec[(r + N) as usize] = res1;
            }
        }
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_32xN_internal_avx2(
    N: i32,
    dstvec: &mut [__m256i],
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_256: &impl Fn(isize) -> __m256i,
) {
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (32 + N) - 1;
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                dstvec[i as usize] = a_mbase_x;
                dstvec[(i + N) as usize] = a_mbase_x;
            }
            return;
        }
        let shift = _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        for j in (0..32).step_by(16) {
            let res = if max_base_x - (base + j) <= 0 {
                a_mbase_x
            } else {
                let a0 = load_above_256((base + j) as isize);
                let a1 = load_above_256((base + 1 + j) as isize);
                z1_16_16bit_chunk(a0, a1, a_mbase_x, max_base_x256, a16, shift, base + j)
            };
            if j == 0 {
                dstvec[r as usize] = res;
            } else {
                dstvec[(r + N) as usize] = res;
            }
        }
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_32xN_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    dx: i32,
    bd: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_above_256: &impl Fn(isize) -> __m256i,
    mut store_dst_256: impl FnMut(isize, __m256i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 128];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            N,
            &mut dstvec,
            upsample_above,
            dx,
            load_above_u16,
            load_above_128,
        );
    }
    for i in 0..N {
        store_dst_256(stride * i as isize, dstvec[i as usize]);
        store_dst_256(stride * i as isize + 16, dstvec[(i + N) as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z1_64xN_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_128: &impl Fn(isize) -> __m128i,
    mut store_dst_256: impl FnMut(isize, __m256i),
) {
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (64 + N) - 1;
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);

    let mut dst_off: isize = 0;
    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for _i in r..N {
                store_dst_256(dst_off, a_mbase_x);
                store_dst_256(dst_off + 16, a_mbase_x);
                store_dst_256(dst_off + 32, a_mbase_x);
                store_dst_256(dst_off + 48, a_mbase_x);
                dst_off += stride;
            }
            return;
        }
        let shift = _mm256_srli_epi32::<1>(_mm256_and_si256(
            _mm256_set1_epi32(x),
            _mm256_set1_epi32(0x3f),
        ));
        for j in (0..64).step_by(16) {
            let mdif = max_base_x - (base + j);
            let res1 = if mdif <= 0 {
                a_mbase_x
            } else {
                let res0 = interp_8_32bit_to_16bit(
                    load_above_128((base + j) as isize),
                    load_above_128((base + 1 + j) as isize),
                    a16,
                    shift,
                );
                let res_hi = if mdif > 8 {
                    interp_8_32bit_to_16bit(
                        load_above_128((base + 8 + j) as isize),
                        load_above_128((base + 9 + j) as isize),
                        a16,
                        shift,
                    )
                } else {
                    a_mbase_x
                };
                z1_blend_16(res0, res_hi, a_mbase_x, max_base_x256, base + j)
            };
            store_dst_256(dst_off + j as isize, res1);
        }
        x += dx;
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z1_64xN_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    dx: i32,
    load_above_u16: &impl Fn(isize) -> u16,
    load_above_256: &impl Fn(isize) -> __m256i,
    mut store_dst_256: impl FnMut(isize, __m256i),
) {
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (64 + N) - 1;
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(load_above_u16(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut dst_off: isize = 0;
    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for _i in r..N {
                store_dst_256(dst_off, a_mbase_x);
                store_dst_256(dst_off + 16, a_mbase_x);
                store_dst_256(dst_off + 32, a_mbase_x);
                store_dst_256(dst_off + 48, a_mbase_x);
                dst_off += stride;
            }
            return;
        }
        let shift = _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        for j in (0..64).step_by(16) {
            let res = if max_base_x - (base + j) <= 0 {
                a_mbase_x
            } else {
                let a0 = load_above_256((base + j) as isize);
                let a1 = load_above_256((base + 1 + j) as isize);
                z1_16_16bit_chunk(a0, a1, a_mbase_x, max_base_x256, a16, shift, base + j)
            };
            store_dst_256(dst_off + j as isize, res);
        }
        x += dx;
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_highbd_dr_prediction_z1_body(
    (stride, bw, bh, upsample_above, dx, bd): (isize, i32, i32, i32, i32, i32),
    load_above_u16: impl Fn(isize) -> u16,
    load_above_128: impl Fn(isize) -> __m128i,
    load_above_256: impl Fn(isize) -> __m256i,
    store_dst_64: impl Fn(isize, __m128i),
    store_dst_128: impl Fn(isize, __m128i),
    store_dst_256: impl Fn(isize, __m256i),
) {
    match bw {
        4 => highbd_dr_prediction_z1_4xN_avx2(
            bh,
            stride,
            upsample_above,
            dx,
            bd,
            &load_above_u16,
            &load_above_128,
            &store_dst_64,
        ),
        8 => highbd_dr_prediction_z1_8xN_avx2(
            bh,
            stride,
            upsample_above,
            dx,
            bd,
            &load_above_u16,
            &load_above_128,
            &store_dst_128,
        ),
        16 => highbd_dr_prediction_z1_16xN_avx2(
            bh,
            stride,
            upsample_above,
            dx,
            bd,
            &load_above_u16,
            &load_above_128,
            &load_above_256,
            &store_dst_256,
        ),
        32 => highbd_dr_prediction_z1_32xN_avx2(
            bh,
            stride,
            upsample_above,
            dx,
            bd,
            &load_above_u16,
            &load_above_128,
            &load_above_256,
            store_dst_256,
        ),
        64 => {
            if bd < 12 {
                highbd_dr_prediction_z1_64xN_avx2(
                    bh,
                    stride,
                    upsample_above,
                    dx,
                    &load_above_u16,
                    &load_above_256,
                    store_dst_256,
                );
            } else {
                highbd_dr_prediction_32bit_z1_64xN_avx2(
                    bh,
                    stride,
                    upsample_above,
                    dx,
                    &load_above_u16,
                    &load_above_128,
                    store_dst_256,
                );
            }
        }
        _ => {}
    }
}

// Directional prediction, zone 1: 0 < angle < 90
#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z1_avx2(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    _left: *const u16,
    upsample_above: i32,
    dx: i32,
    _dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `bh` writable rows of `bw` `u16`s at `stride`, and `above` covers the directional extent.
    let w64 = _wru::<u16, i64>(dst);
    let s64 = move |o, v| w64(o, _mm_cvtsi128_si64(v));
    av1_highbd_dr_prediction_z1_body(
        (stride, bw, bh, upsample_above, dx, bd),
        _rd(above),
        _rdu(above),
        _rdu(above),
        s64,
        _wru(dst),
        _wru(dst),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_transpose_vecs(
    src: &[__m256i],
    pitch_src_vecs: usize,
    pitch_dst: isize,
    width: i32,
    height: i32,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut j = 0;
    while j < height {
        let mut i = 0;
        while i < width {
            let mut r = [_mm256_setzero_si256(); 16];
            for k in 0..16usize {
                r[k] = src[(i as usize + k) * pitch_src_vecs + (j as usize >> 4)];
            }
            let d = highbd_transpose16x16_avx2(&r);
            for k in 0..16usize {
                store_dst_256((j as isize + k as isize) * pitch_dst + i as isize, d[k]);
            }
            i += 16;
        }
        j += 16;
    }
}

// Pure-SIMD zone 2 helpers.

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx4_32bit_x(
    mut a0_x128: __m128i,
    base_shift: i32,
    y: i32,
    dx: i32,
    upsample_above: i32,
    c3f: __m128i,
) -> (__m256i, __m256i, __m256i) {
    let a1_x128;
    let shift;
    if upsample_above != 0 {
        a0_x128 = _mm_shuffle_epi8(
            a0_x128,
            load_mask128(&HighbdEvenOddMaskx4.0[base_shift as usize]),
        );
        a1_x128 = _mm_srli_si128::<8>(a0_x128);
        shift = _mm256_castsi128_si256(_mm_srli_epi32::<1>(_mm_and_si128(
            _mm_sll_epi32(
                _mm_setr_epi32(
                    -y * dx,
                    (1 << 6) - y * dx,
                    (2 << 6) - y * dx,
                    (3 << 6) - y * dx,
                ),
                _mm_cvtsi32_si128(upsample_above),
            ),
            c3f,
        )));
    } else {
        a0_x128 = _mm_shuffle_epi8(
            a0_x128,
            load_mask128(&HighbdLoadMaskx.0[base_shift as usize]),
        );
        a1_x128 = _mm_srli_si128::<2>(a0_x128);
        shift = _mm256_castsi128_si256(_mm_srli_epi32::<1>(_mm_and_si128(
            _mm_setr_epi32(
                -y * dx,
                (1 << 6) - y * dx,
                (2 << 6) - y * dx,
                (3 << 6) - y * dx,
            ),
            c3f,
        )));
    }
    (
        _mm256_cvtepu16_epi32(a0_x128),
        _mm256_cvtepu16_epi32(a1_x128),
        shift,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx4_32bit_y_idx(
    r: i32,
    dy: i32,
    frac_bits_y: i32,
    min_base_y128: __m128i,
) -> (__m128i, [i32; 4]) {
    let r6 = _mm_set1_epi32(r << 6);
    let dy128 = _mm_set1_epi32(dy);
    let c1234 = _mm_setr_epi32(1, 2, 3, 4);
    let y_c128 = _mm_sub_epi32(r6, _mm_mullo_epi32(c1234, dy128));
    let mut base_y_c128 = _mm_sra_epi32(y_c128, _mm_cvtsi32_si128(frac_bits_y));
    let mask128 = _mm_cmpgt_epi32(min_base_y128, base_y_c128);
    base_y_c128 = _mm_andnot_si128(mask128, base_y_c128);
    (
        y_c128,
        [
            _mm_extract_epi32::<0>(base_y_c128),
            _mm_extract_epi32::<1>(base_y_c128),
            _mm_extract_epi32::<2>(base_y_c128),
            _mm_extract_epi32::<3>(base_y_c128),
        ],
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx4_32bit_finish(
    mut a0_x: __m256i,
    mut a1_x: __m256i,
    mut shift: __m256i,
    a0_y: __m128i,
    a1_y: __m128i,
    y_c128: __m128i,
    has_y: bool,
    upsample_left: i32,
    c3f: __m128i,
    a16: __m256i,
    base_min_diff: i32,
) -> __m128i {
    if has_y {
        let shifty = if upsample_left != 0 {
            _mm_srli_epi32::<1>(_mm_and_si128(
                _mm_sll_epi32(y_c128, _mm_cvtsi32_si128(upsample_left)),
                c3f,
            ))
        } else {
            _mm_srli_epi32::<1>(_mm_and_si128(y_c128, c3f))
        };
        a0_x = _mm256_inserti128_si256::<1>(a0_x, a0_y);
        a1_x = _mm256_inserti128_si256::<1>(a1_x, a1_y);
        shift = _mm256_inserti128_si256::<1>(shift, shifty);
    }
    let diff = _mm256_sub_epi32(a1_x, a0_x);
    let a32 = _mm256_add_epi32(_mm256_slli_epi32::<5>(a0_x), a16);
    let res = _mm256_srli_epi32::<5>(_mm256_add_epi32(a32, _mm256_mullo_epi32(diff, shift)));
    let resx = _mm256_castsi256_si128(res);
    let resx = _mm_packus_epi32(resx, resx);
    let resy = _mm256_extracti128_si256::<1>(res);
    let resy = _mm_packus_epi32(resy, resy);
    _mm_blendv_epi8(resx, resy, base_mask128(base_min_diff))
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z2_Nx4_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_left_u16: &impl Fn(isize) -> u16,
    store_dst_64: &impl Fn(isize, __m128i),
) {
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi32(16);
    let c3f = _mm_set1_epi32(0x3f);
    let min_base_y128 = _mm_set1_epi32(min_base_y);

    let mut dst_off: isize = 0;
    for r in 0..N {
        let y = r + 1;
        let base_x = (-y * dx) >> frac_bits_x;
        let base_shift = if base_x < (min_base_x - 1) {
            (min_base_x - base_x - 1) >> upsample_above
        } else {
            0
        };
        let base_min_diff = ((min_base_x - base_x + upsample_above) >> upsample_above).clamp(0, 4);
        let (a0_x, a1_x, shift) = if base_shift > 3 {
            (
                _mm256_setzero_si256(),
                _mm256_setzero_si256(),
                _mm256_setzero_si256(),
            )
        } else {
            let a0_x128 = load_above_128((base_x + base_shift) as isize);
            z2_nx4_32bit_x(a0_x128, base_shift, y, dx, upsample_above, c3f)
        };
        let (a0_y, a1_y, y_c128) = if base_x < min_base_x {
            let (yc, bc) = z2_nx4_32bit_y_idx(r, dy, frac_bits_y, min_base_y128);
            (
                _mm_setr_epi32(
                    load_left_u16(bc[0] as isize) as i32,
                    load_left_u16(bc[1] as isize) as i32,
                    load_left_u16(bc[2] as isize) as i32,
                    load_left_u16(bc[3] as isize) as i32,
                ),
                _mm_setr_epi32(
                    load_left_u16(bc[0] as isize + 1) as i32,
                    load_left_u16(bc[1] as isize + 1) as i32,
                    load_left_u16(bc[2] as isize + 1) as i32,
                    load_left_u16(bc[3] as isize + 1) as i32,
                ),
                yc,
            )
        } else {
            (
                _mm_setzero_si128(),
                _mm_setzero_si128(),
                _mm_setzero_si128(),
            )
        };
        let resxy = z2_nx4_32bit_finish(
            a0_x,
            a1_x,
            shift,
            a0_y,
            a1_y,
            y_c128,
            base_x < min_base_x,
            upsample_left,
            c3f,
            a16,
            base_min_diff,
        );
        store_dst_64(dst_off, resxy);
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx4_16bit_x(
    mut a0_x128: __m128i,
    base_shift: i32,
    y: i32,
    dx: i32,
    upsample_above: i32,
    c3f: __m128i,
) -> (__m256i, __m256i, __m256i) {
    let a1_x128;
    let shift;
    let base_v = _mm_setr_epi16(
        (-y * dx) as i16,
        ((1 << 6) - y * dx) as i16,
        ((2 << 6) - y * dx) as i16,
        ((3 << 6) - y * dx) as i16,
        0,
        0,
        0,
        0,
    );
    if upsample_above != 0 {
        a0_x128 = _mm_shuffle_epi8(
            a0_x128,
            load_mask128(&HighbdEvenOddMaskx4.0[base_shift as usize]),
        );
        a1_x128 = _mm_srli_si128::<8>(a0_x128);
        shift = _mm256_castsi128_si256(_mm_srli_epi16::<1>(_mm_and_si128(
            _mm_sll_epi16(base_v, _mm_cvtsi32_si128(upsample_above)),
            c3f,
        )));
    } else {
        a0_x128 = _mm_shuffle_epi8(
            a0_x128,
            load_mask128(&HighbdLoadMaskx.0[base_shift as usize]),
        );
        a1_x128 = _mm_srli_si128::<2>(a0_x128);
        shift = _mm256_castsi128_si256(_mm_srli_epi16::<1>(_mm_and_si128(base_v, c3f)));
    }
    (
        _mm256_castsi128_si256(a0_x128),
        _mm256_castsi128_si256(a1_x128),
        shift,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx4_16bit_y_idx(
    r: i32,
    dy: i32,
    frac_bits_y: i32,
    min_base_y128: __m128i,
) -> (__m128i, [i16; 4]) {
    let r6 = _mm_set1_epi16((r << 6) as i16);
    let dy128 = _mm_set1_epi16(dy as i16);
    let c1234 = _mm_setr_epi16(1, 2, 3, 4, 0, 0, 0, 0);
    let y_c128 = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234, dy128));
    let mut base_y_c128 = _mm_sra_epi16(y_c128, _mm_cvtsi32_si128(frac_bits_y));
    let mask128 = _mm_cmpgt_epi16(min_base_y128, base_y_c128);
    base_y_c128 = _mm_andnot_si128(mask128, base_y_c128);
    (
        y_c128,
        [
            _mm_extract_epi16::<0>(base_y_c128) as i16,
            _mm_extract_epi16::<1>(base_y_c128) as i16,
            _mm_extract_epi16::<2>(base_y_c128) as i16,
            _mm_extract_epi16::<3>(base_y_c128) as i16,
        ],
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_16bit_finish_128(
    mut a0_x: __m256i,
    mut a1_x: __m256i,
    mut shift: __m256i,
    a0_y: __m128i,
    a1_y: __m128i,
    y_c128: __m128i,
    has_y: bool,
    upsample_left: i32,
    c3f: __m128i,
    a16: __m256i,
    base_min_diff: i32,
) -> __m128i {
    if has_y {
        let shifty = if upsample_left != 0 {
            _mm_srli_epi16::<1>(_mm_and_si128(
                _mm_sll_epi16(y_c128, _mm_cvtsi32_si128(upsample_left)),
                c3f,
            ))
        } else {
            _mm_srli_epi16::<1>(_mm_and_si128(y_c128, c3f))
        };
        a0_x = _mm256_inserti128_si256::<1>(a0_x, a0_y);
        a1_x = _mm256_inserti128_si256::<1>(a1_x, a1_y);
        shift = _mm256_inserti128_si256::<1>(shift, shifty);
    }
    let diff = _mm256_sub_epi16(a1_x, a0_x);
    let a32 = _mm256_add_epi16(_mm256_slli_epi16::<5>(a0_x), a16);
    let res = _mm256_srli_epi16::<5>(_mm256_add_epi16(a32, _mm256_mullo_epi16(diff, shift)));
    let resx = _mm256_castsi256_si128(res);
    let resy = _mm256_extracti128_si256::<1>(res);
    _mm_blendv_epi8(resx, resy, base_mask128(base_min_diff))
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z2_Nx4_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_left_u16: &impl Fn(isize) -> u16,
    store_dst_64: &impl Fn(isize, __m128i),
) {
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi16(16);
    let c3f = _mm_set1_epi16(0x3f);
    let min_base_y128 = _mm_set1_epi16(min_base_y as i16);

    let mut dst_off: isize = 0;
    for r in 0..N {
        let y = r + 1;
        let base_x = (-y * dx) >> frac_bits_x;
        let base_shift = if base_x < (min_base_x - 1) {
            (min_base_x - base_x - 1) >> upsample_above
        } else {
            0
        };
        let base_min_diff = ((min_base_x - base_x + upsample_above) >> upsample_above).clamp(0, 4);
        let (a0_x, a1_x, shift) = if base_shift > 3 {
            (
                _mm256_setzero_si256(),
                _mm256_setzero_si256(),
                _mm256_setzero_si256(),
            )
        } else {
            let a0_x128 = load_above_128((base_x + base_shift) as isize);
            z2_nx4_16bit_x(a0_x128, base_shift, y, dx, upsample_above, c3f)
        };
        let (a0_y, a1_y, y_c128) = if base_x < min_base_x {
            let (yc, bc) = z2_nx4_16bit_y_idx(r, dy, frac_bits_y, min_base_y128);
            (
                _mm_setr_epi16(
                    load_left_u16(bc[0] as isize) as i16,
                    load_left_u16(bc[1] as isize) as i16,
                    load_left_u16(bc[2] as isize) as i16,
                    load_left_u16(bc[3] as isize) as i16,
                    0,
                    0,
                    0,
                    0,
                ),
                _mm_setr_epi16(
                    load_left_u16(bc[0] as isize + 1) as i16,
                    load_left_u16(bc[1] as isize + 1) as i16,
                    load_left_u16(bc[2] as isize + 1) as i16,
                    load_left_u16(bc[3] as isize + 1) as i16,
                    0,
                    0,
                    0,
                    0,
                ),
                yc,
            )
        } else {
            (
                _mm_setzero_si128(),
                _mm_setzero_si128(),
                _mm_setzero_si128(),
            )
        };
        let resxy = z2_16bit_finish_128(
            a0_x,
            a1_x,
            shift,
            a0_y,
            a1_y,
            y_c128,
            base_x < min_base_x,
            upsample_left,
            c3f,
            a16,
            base_min_diff,
        );
        store_dst_64(dst_off, resxy);
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx8_shuffle_x(
    mut a0_x128: __m128i,
    mut a1_x128: __m128i,
    base_shift: i32,
    upsample_above: i32,
) -> (__m128i, __m128i) {
    if upsample_above != 0 {
        let m_lo = load_even_odd_mask_lo(base_shift as usize);
        let m_hi = load_even_odd_mask_hi(base_shift as usize);
        let atmp0 = _mm_shuffle_epi8(a0_x128, m_lo);
        let atmp1 = _mm_shuffle_epi8(a1_x128, m_lo);
        let atmp2 = _mm_shuffle_epi8(a0_x128, m_hi);
        let atmp3 = _mm_shuffle_epi8(a1_x128, m_hi);
        let mask0 = _mm_cmpgt_epi8(m_lo, _mm_set1_epi8(15));
        a0_x128 = _mm_blendv_epi8(atmp0, atmp1, mask0);
        let mask1 = _mm_cmpgt_epi8(m_hi, _mm_set1_epi8(15));
        a1_x128 = _mm_blendv_epi8(atmp2, atmp3, mask1);
    } else {
        let m = load_mask128(&HighbdLoadMaskx.0[base_shift as usize]);
        a0_x128 = _mm_shuffle_epi8(a0_x128, m);
        a1_x128 = _mm_shuffle_epi8(a1_x128, m);
    }
    (a0_x128, a1_x128)
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx8_32bit_x(
    a0_raw: __m128i,
    a1_raw: __m128i,
    base_shift: i32,
    y: i32,
    dx: i32,
    upsample_above: i32,
    c3f: __m256i,
    a16: __m256i,
) -> __m128i {
    let (a0_x128, a1_x128) = z2_nx8_shuffle_x(a0_raw, a1_raw, base_shift, upsample_above);
    let base_v = _mm256_setr_epi32(
        -y * dx,
        (1 << 6) - y * dx,
        (2 << 6) - y * dx,
        (3 << 6) - y * dx,
        (4 << 6) - y * dx,
        (5 << 6) - y * dx,
        (6 << 6) - y * dx,
        (7 << 6) - y * dx,
    );
    let shift = if upsample_above != 0 {
        _mm256_srli_epi32::<1>(_mm256_and_si256(
            _mm256_sll_epi32(base_v, _mm_cvtsi32_si128(upsample_above)),
            c3f,
        ))
    } else {
        _mm256_srli_epi32::<1>(_mm256_and_si256(base_v, c3f))
    };
    _mm256_castsi256_si128(interp_8_32bit_to_16bit(a0_x128, a1_x128, a16, shift))
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx8_32bit_y_idx(
    r: i32,
    dy: i32,
    frac_bits_y: i32,
    min_base_y256: __m256i,
) -> (__m256i, [i32; 8]) {
    let r6 = _mm256_set1_epi32(r << 6);
    let dy256 = _mm256_set1_epi32(dy);
    let c256 = _mm256_setr_epi32(1, 2, 3, 4, 5, 6, 7, 8);
    let y_c256 = _mm256_sub_epi32(r6, _mm256_mullo_epi32(c256, dy256));
    let mut base_y_c256 = _mm256_sra_epi32(y_c256, _mm_cvtsi32_si128(frac_bits_y));
    let mask256 = _mm256_cmpgt_epi32(min_base_y256, base_y_c256);
    base_y_c256 = _mm256_andnot_si256(mask256, base_y_c256);
    let lo = _mm256_castsi256_si128(base_y_c256);
    let hi = _mm256_extracti128_si256::<1>(base_y_c256);
    (
        y_c256,
        [
            _mm_extract_epi32::<0>(lo),
            _mm_extract_epi32::<1>(lo),
            _mm_extract_epi32::<2>(lo),
            _mm_extract_epi32::<3>(lo),
            _mm_extract_epi32::<0>(hi),
            _mm_extract_epi32::<1>(hi),
            _mm_extract_epi32::<2>(hi),
            _mm_extract_epi32::<3>(hi),
        ],
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx8_32bit_y_interp(
    a0_y_128: __m128i,
    a1_y_128: __m128i,
    y_c256: __m256i,
    upsample_left: i32,
    c3f: __m256i,
    a16: __m256i,
) -> __m128i {
    let shift = if upsample_left != 0 {
        _mm256_srli_epi32::<1>(_mm256_and_si256(
            _mm256_sll_epi32(y_c256, _mm_cvtsi32_si128(upsample_left)),
            c3f,
        ))
    } else {
        _mm256_srli_epi32::<1>(_mm256_and_si256(y_c256, c3f))
    };
    _mm256_castsi256_si128(interp_8_32bit_to_16bit(a0_y_128, a1_y_128, a16, shift))
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z2_Nx8_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_left_u16: &impl Fn(isize) -> u16,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let a16 = _mm256_set1_epi32(16);
    let c3f = _mm256_set1_epi32(0x3f);
    let min_base_y256 = _mm256_set1_epi32(min_base_y);

    let mut dst_off: isize = 0;
    for r in 0..N {
        let y = r + 1;
        let base_x = (-y * dx) >> frac_bits_x;
        let base_shift = if base_x < (min_base_x - 1) {
            (min_base_x - base_x - 1) >> upsample_above
        } else {
            0
        };
        let base_min_diff = ((min_base_x - base_x + upsample_above) >> upsample_above).clamp(0, 8);
        let resx = if base_shift > 7 {
            _mm_setzero_si128()
        } else {
            let a0_raw = load_above_128((base_x + base_shift) as isize);
            let a1_raw = if upsample_above != 0 {
                load_above_128((base_x + 8 + base_shift) as isize)
            } else {
                load_above_128((base_x + 1 + base_shift) as isize)
            };
            z2_nx8_32bit_x(a0_raw, a1_raw, base_shift, y, dx, upsample_above, c3f, a16)
        };
        let resy = if base_x < min_base_x {
            let (y_c256, bc) = z2_nx8_32bit_y_idx(r, dy, frac_bits_y, min_base_y256);
            let a0_y_128 = _mm_setr_epi16(
                load_left_u16(bc[0] as isize) as i16,
                load_left_u16(bc[1] as isize) as i16,
                load_left_u16(bc[2] as isize) as i16,
                load_left_u16(bc[3] as isize) as i16,
                load_left_u16(bc[4] as isize) as i16,
                load_left_u16(bc[5] as isize) as i16,
                load_left_u16(bc[6] as isize) as i16,
                load_left_u16(bc[7] as isize) as i16,
            );
            let a1_y_128 = _mm_setr_epi16(
                load_left_u16(bc[0] as isize + 1) as i16,
                load_left_u16(bc[1] as isize + 1) as i16,
                load_left_u16(bc[2] as isize + 1) as i16,
                load_left_u16(bc[3] as isize + 1) as i16,
                load_left_u16(bc[4] as isize + 1) as i16,
                load_left_u16(bc[5] as isize + 1) as i16,
                load_left_u16(bc[6] as isize + 1) as i16,
                load_left_u16(bc[7] as isize + 1) as i16,
            );
            z2_nx8_32bit_y_interp(a0_y_128, a1_y_128, y_c256, upsample_left, c3f, a16)
        } else {
            resx
        };
        let resxy = _mm_blendv_epi8(resx, resy, base_mask128(base_min_diff));
        store_dst_128(dst_off, resxy);
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx8_16bit_x(
    a0_raw: __m128i,
    a1_raw: __m128i,
    base_shift: i32,
    y: i32,
    dx: i32,
    upsample_above: i32,
    c3f: __m128i,
) -> (__m256i, __m256i, __m256i) {
    let (a0_x128, a1_x128) = z2_nx8_shuffle_x(a0_raw, a1_raw, base_shift, upsample_above);
    let base_v = _mm_setr_epi16(
        (-y * dx) as i16,
        ((1 << 6) - y * dx) as i16,
        ((2 << 6) - y * dx) as i16,
        ((3 << 6) - y * dx) as i16,
        ((4 << 6) - y * dx) as i16,
        ((5 << 6) - y * dx) as i16,
        ((6 << 6) - y * dx) as i16,
        ((7 << 6) - y * dx) as i16,
    );
    let shift = if upsample_above != 0 {
        _mm256_castsi128_si256(_mm_srli_epi16::<1>(_mm_and_si128(
            _mm_sll_epi16(base_v, _mm_cvtsi32_si128(upsample_above)),
            c3f,
        )))
    } else {
        _mm256_castsi128_si256(_mm_srli_epi16::<1>(_mm_and_si128(base_v, c3f)))
    };
    (
        _mm256_castsi128_si256(a0_x128),
        _mm256_castsi128_si256(a1_x128),
        shift,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_nx8_16bit_y_idx(
    r: i32,
    dy: i32,
    frac_bits_y: i32,
    min_base_y128: __m128i,
) -> (__m128i, [i16; 8]) {
    let r6 = _mm_set1_epi16((r << 6) as i16);
    let dy128 = _mm_set1_epi16(dy as i16);
    let c1234 = _mm_setr_epi16(1, 2, 3, 4, 5, 6, 7, 8);
    let y_c128 = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234, dy128));
    let mut base_y_c128 = _mm_sra_epi16(y_c128, _mm_cvtsi32_si128(frac_bits_y));
    let mask128 = _mm_cmpgt_epi16(min_base_y128, base_y_c128);
    base_y_c128 = _mm_andnot_si128(mask128, base_y_c128);
    (
        y_c128,
        [
            _mm_extract_epi16::<0>(base_y_c128) as i16,
            _mm_extract_epi16::<1>(base_y_c128) as i16,
            _mm_extract_epi16::<2>(base_y_c128) as i16,
            _mm_extract_epi16::<3>(base_y_c128) as i16,
            _mm_extract_epi16::<4>(base_y_c128) as i16,
            _mm_extract_epi16::<5>(base_y_c128) as i16,
            _mm_extract_epi16::<6>(base_y_c128) as i16,
            _mm_extract_epi16::<7>(base_y_c128) as i16,
        ],
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z2_Nx8_avx2(
    N: i32,
    stride: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_left_u16: &impl Fn(isize) -> u16,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let a16 = _mm256_set1_epi16(16);
    let c3f = _mm_set1_epi16(0x3f);
    let min_base_y128 = _mm_set1_epi16(min_base_y as i16);

    let mut dst_off: isize = 0;
    for r in 0..N {
        let y = r + 1;
        let base_x = (-y * dx) >> frac_bits_x;
        let base_shift = if base_x < (min_base_x - 1) {
            (min_base_x - base_x - 1) >> upsample_above
        } else {
            0
        };
        let base_min_diff = ((min_base_x - base_x + upsample_above) >> upsample_above).clamp(0, 8);
        let (a0_x, a1_x, shift) = if base_shift > 7 {
            (
                _mm256_setzero_si256(),
                _mm256_setzero_si256(),
                _mm256_setzero_si256(),
            )
        } else {
            let a0_raw = load_above_128((base_x + base_shift) as isize);
            let a1_raw = if upsample_above != 0 {
                load_above_128((base_x + 8 + base_shift) as isize)
            } else {
                load_above_128((base_x + 1 + base_shift) as isize)
            };
            z2_nx8_16bit_x(a0_raw, a1_raw, base_shift, y, dx, upsample_above, c3f)
        };
        let (a0_y, a1_y, y_c128) = if base_x < min_base_x {
            let (yc, bc) = z2_nx8_16bit_y_idx(r, dy, frac_bits_y, min_base_y128);
            (
                _mm_setr_epi16(
                    load_left_u16(bc[0] as isize) as i16,
                    load_left_u16(bc[1] as isize) as i16,
                    load_left_u16(bc[2] as isize) as i16,
                    load_left_u16(bc[3] as isize) as i16,
                    load_left_u16(bc[4] as isize) as i16,
                    load_left_u16(bc[5] as isize) as i16,
                    load_left_u16(bc[6] as isize) as i16,
                    load_left_u16(bc[7] as isize) as i16,
                ),
                _mm_setr_epi16(
                    load_left_u16(bc[0] as isize + 1) as i16,
                    load_left_u16(bc[1] as isize + 1) as i16,
                    load_left_u16(bc[2] as isize + 1) as i16,
                    load_left_u16(bc[3] as isize + 1) as i16,
                    load_left_u16(bc[4] as isize + 1) as i16,
                    load_left_u16(bc[5] as isize + 1) as i16,
                    load_left_u16(bc[6] as isize + 1) as i16,
                    load_left_u16(bc[7] as isize + 1) as i16,
                ),
                yc,
            )
        } else {
            (
                _mm_setzero_si128(),
                _mm_setzero_si128(),
                _mm_setzero_si128(),
            )
        };
        let resxy = z2_16bit_finish_128(
            a0_x,
            a1_x,
            shift,
            a0_y,
            a1_y,
            y_c128,
            base_x < min_base_x,
            upsample_left,
            c3f,
            a16,
            base_min_diff,
        );
        store_dst_128(dst_off, resxy);
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_hxw_32bit_x_half(
    a0_raw: __m128i,
    a1_raw: __m128i,
    base_shift: i32,
    c0123: __m256i,
    j256: __m256i,
    ydx: __m256i,
    c3f: __m256i,
    a16: __m256i,
) -> __m256i {
    let m = load_mask128(&HighbdLoadMaskx.0[base_shift as usize]);
    let a0 = _mm_shuffle_epi8(a0_raw, m);
    let a1 = _mm_shuffle_epi8(a1_raw, m);
    let r6 = _mm256_slli_epi32::<6>(_mm256_add_epi32(c0123, j256));
    let shift = _mm256_srli_epi32::<1>(_mm256_and_si256(_mm256_sub_epi32(r6, ydx), c3f));
    interp_8_32bit_to_16bit(a0, a1, a16, shift)
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_hxw_32bit_y_idx(
    r: i32,
    j256: __m256i,
    c1234: __m256i,
    c8: __m256i,
    dy256: __m256i,
    min_base_y256: __m256i,
) -> (__m256i, __m256i, [i32; 16]) {
    const frac_bits_y: i32 = 6;
    let r6 = _mm256_set1_epi32(r << 6);
    let c256 = _mm256_add_epi32(j256, c1234);
    let y_c256 = _mm256_sub_epi32(r6, _mm256_mullo_epi32(c256, dy256));
    let mut b0 = _mm256_srai_epi32::<frac_bits_y>(y_c256);
    b0 = _mm256_andnot_si256(_mm256_cmpgt_epi32(min_base_y256, b0), b0);
    let c256_hi = _mm256_add_epi32(c256, c8);
    let y_c_1_256 = _mm256_sub_epi32(r6, _mm256_mullo_epi32(c256_hi, dy256));
    let mut b1 = _mm256_srai_epi32::<frac_bits_y>(y_c_1_256);
    b1 = _mm256_andnot_si256(_mm256_cmpgt_epi32(min_base_y256, b1), b1);
    let b0_lo = _mm256_castsi256_si128(b0);
    let b0_hi = _mm256_extracti128_si256::<1>(b0);
    let b1_lo = _mm256_castsi256_si128(b1);
    let b1_hi = _mm256_extracti128_si256::<1>(b1);
    (
        y_c256,
        y_c_1_256,
        [
            _mm_extract_epi32::<0>(b0_lo),
            _mm_extract_epi32::<1>(b0_lo),
            _mm_extract_epi32::<2>(b0_lo),
            _mm_extract_epi32::<3>(b0_lo),
            _mm_extract_epi32::<0>(b0_hi),
            _mm_extract_epi32::<1>(b0_hi),
            _mm_extract_epi32::<2>(b0_hi),
            _mm_extract_epi32::<3>(b0_hi),
            _mm_extract_epi32::<0>(b1_lo),
            _mm_extract_epi32::<1>(b1_lo),
            _mm_extract_epi32::<2>(b1_lo),
            _mm_extract_epi32::<3>(b1_lo),
            _mm_extract_epi32::<0>(b1_hi),
            _mm_extract_epi32::<1>(b1_hi),
            _mm_extract_epi32::<2>(b1_hi),
            _mm_extract_epi32::<3>(b1_hi),
        ],
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_32bit_z2_HxW_avx2(
    H: i32,
    W: i32,
    stride: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_left_u16: &impl Fn(isize) -> u16,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let min_base_x = -1;
    let min_base_y = -1;
    let _ = upsample_above;
    let _ = upsample_left;
    let frac_bits_x = 6;
    let a16 = _mm256_set1_epi32(16);
    let c1 = _mm256_srli_epi32::<4>(a16);
    let c8 = _mm256_srli_epi32::<1>(a16);
    let min_base_y256 = _mm256_set1_epi32(min_base_y);
    let c3f = _mm256_set1_epi32(0x3f);
    let dy256 = _mm256_set1_epi32(dy);
    let c0123 = _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7);
    let c1234 = _mm256_add_epi32(c0123, c1);

    let mut dst_off: isize = 0;
    for r in 0..H {
        let mut j = 0;
        while j < W {
            let j256 = _mm256_set1_epi32(j);
            let y = r + 1;
            let ydx = _mm256_set1_epi32(y * dx);
            let base_x = ((j << 6) - y * dx) >> frac_bits_x;
            let base_shift = if base_x < (min_base_x - 1) {
                min_base_x - base_x - 1
            } else {
                0
            };
            let base_min_diff = (min_base_x - base_x).clamp(0, 16);

            let resx0 = if base_shift > 7 {
                _mm256_setzero_si256()
            } else {
                z2_hxw_32bit_x_half(
                    load_above_128((base_x + base_shift) as isize),
                    load_above_128((base_x + base_shift + 1) as isize),
                    base_shift,
                    c0123,
                    j256,
                    ydx,
                    c3f,
                    a16,
                )
            };
            let base_shift8 = if (base_x + 8) < (min_base_x - 1) {
                min_base_x - (base_x + 8) - 1
            } else {
                0
            };
            let resx1 = if base_shift8 > 7 {
                _mm256_setzero_si256()
            } else {
                z2_hxw_32bit_x_half(
                    load_above_128((base_x + base_shift8 + 8) as isize),
                    load_above_128((base_x + base_shift8 + 9) as isize),
                    base_shift8,
                    c0123,
                    _mm256_add_epi32(j256, c8),
                    ydx,
                    c3f,
                    a16,
                )
            };
            let resx = _mm256_inserti128_si256::<1>(resx0, _mm256_castsi256_si128(resx1));

            let resy = if base_x < min_base_x {
                let (y_c256, y_c_1_256, bc) =
                    z2_hxw_32bit_y_idx(r, j256, c1234, c8, dy256, min_base_y256);
                let resy0 = interp_8_32bit_to_16bit(
                    _mm_setr_epi16(
                        load_left_u16(bc[0] as isize) as i16,
                        load_left_u16(bc[1] as isize) as i16,
                        load_left_u16(bc[2] as isize) as i16,
                        load_left_u16(bc[3] as isize) as i16,
                        load_left_u16(bc[4] as isize) as i16,
                        load_left_u16(bc[5] as isize) as i16,
                        load_left_u16(bc[6] as isize) as i16,
                        load_left_u16(bc[7] as isize) as i16,
                    ),
                    _mm_setr_epi16(
                        load_left_u16(bc[0] as isize + 1) as i16,
                        load_left_u16(bc[1] as isize + 1) as i16,
                        load_left_u16(bc[2] as isize + 1) as i16,
                        load_left_u16(bc[3] as isize + 1) as i16,
                        load_left_u16(bc[4] as isize + 1) as i16,
                        load_left_u16(bc[5] as isize + 1) as i16,
                        load_left_u16(bc[6] as isize + 1) as i16,
                        load_left_u16(bc[7] as isize + 1) as i16,
                    ),
                    a16,
                    _mm256_srli_epi32::<1>(_mm256_and_si256(y_c256, c3f)),
                );
                let resy1 = interp_8_32bit_to_16bit(
                    _mm_setr_epi16(
                        load_left_u16(bc[8] as isize) as i16,
                        load_left_u16(bc[9] as isize) as i16,
                        load_left_u16(bc[10] as isize) as i16,
                        load_left_u16(bc[11] as isize) as i16,
                        load_left_u16(bc[12] as isize) as i16,
                        load_left_u16(bc[13] as isize) as i16,
                        load_left_u16(bc[14] as isize) as i16,
                        load_left_u16(bc[15] as isize) as i16,
                    ),
                    _mm_setr_epi16(
                        load_left_u16(bc[8] as isize + 1) as i16,
                        load_left_u16(bc[9] as isize + 1) as i16,
                        load_left_u16(bc[10] as isize + 1) as i16,
                        load_left_u16(bc[11] as isize + 1) as i16,
                        load_left_u16(bc[12] as isize + 1) as i16,
                        load_left_u16(bc[13] as isize + 1) as i16,
                        load_left_u16(bc[14] as isize + 1) as i16,
                        load_left_u16(bc[15] as isize + 1) as i16,
                    ),
                    a16,
                    _mm256_srli_epi32::<1>(_mm256_and_si256(y_c_1_256, c3f)),
                );
                _mm256_inserti128_si256::<1>(resy0, _mm256_castsi256_si128(resy1))
            } else {
                _mm256_setzero_si256()
            };

            let resxy = _mm256_blendv_epi8(resx, resy, base_mask256(base_min_diff));
            store_dst_256(dst_off + j as isize, resxy);
            j += 16;
        }
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_hxw_16bit_x(
    lo_valid: bool,
    hi_valid: bool,
    a0_lo: __m128i,
    a1_lo: __m128i,
    a0_hi: __m128i,
    a1_hi: __m128i,
    base_shift: i32,
    base_shift1: i32,
    c0123: __m256i,
    j256: __m256i,
    ydx: __m256i,
    c3f: __m256i,
    a16: __m256i,
) -> __m256i {
    let (mut a0_x, mut a1_x) = if lo_valid {
        let m = load_mask128(&HighbdLoadMaskx.0[base_shift as usize]);
        (
            _mm256_castsi128_si256(_mm_shuffle_epi8(a0_lo, m)),
            _mm256_castsi128_si256(_mm_shuffle_epi8(a1_lo, m)),
        )
    } else {
        (_mm256_setzero_si256(), _mm256_setzero_si256())
    };
    if hi_valid {
        let m1 = load_mask128(&HighbdLoadMaskx.0[base_shift1 as usize]);
        a0_x = _mm256_inserti128_si256::<1>(a0_x, _mm_shuffle_epi8(a0_hi, m1));
        a1_x = _mm256_inserti128_si256::<1>(a1_x, _mm_shuffle_epi8(a1_hi, m1));
    }
    let r6 = _mm256_slli_epi16::<6>(_mm256_add_epi16(c0123, j256));
    let shift = _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_sub_epi16(r6, ydx), c3f));
    let diff = _mm256_sub_epi16(a1_x, a0_x);
    let a32 = _mm256_add_epi16(_mm256_slli_epi16::<5>(a0_x), a16);
    _mm256_srli_epi16::<5>(_mm256_add_epi16(a32, _mm256_mullo_epi16(diff, shift)))
}

#[inline]
#[target_feature(enable = "avx2")]
fn extract_i16x16(v: __m256i) -> [i16; 16] {
    let lo = _mm256_castsi256_si128(v);
    let hi = _mm256_extracti128_si256::<1>(v);
    [
        _mm_extract_epi16::<0>(lo) as i16,
        _mm_extract_epi16::<1>(lo) as i16,
        _mm_extract_epi16::<2>(lo) as i16,
        _mm_extract_epi16::<3>(lo) as i16,
        _mm_extract_epi16::<4>(lo) as i16,
        _mm_extract_epi16::<5>(lo) as i16,
        _mm_extract_epi16::<6>(lo) as i16,
        _mm_extract_epi16::<7>(lo) as i16,
        _mm_extract_epi16::<0>(hi) as i16,
        _mm_extract_epi16::<1>(hi) as i16,
        _mm_extract_epi16::<2>(hi) as i16,
        _mm_extract_epi16::<3>(hi) as i16,
        _mm_extract_epi16::<4>(hi) as i16,
        _mm_extract_epi16::<5>(hi) as i16,
        _mm_extract_epi16::<6>(hi) as i16,
        _mm_extract_epi16::<7>(hi) as i16,
    ]
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_hxw_16bit_y_idx(
    r: i32,
    j256: __m256i,
    c1234: __m256i,
    c1: __m256i,
    dy256: __m256i,
    min_base_y256: __m256i,
) -> (__m256i, [i16; 16], [i16; 16]) {
    const frac_bits_y: i32 = 6;
    let r6 = _mm256_set1_epi16((r << 6) as i16);
    let c256 = _mm256_add_epi16(j256, c1234);
    let mul16 = _mm256_min_epu16(
        _mm256_mullo_epi16(c256, dy256),
        _mm256_srli_epi16::<1>(min_base_y256),
    );
    let y_c256 = _mm256_sub_epi16(r6, mul16);
    let mut b0 = _mm256_srai_epi16::<frac_bits_y>(y_c256);
    b0 = _mm256_andnot_si256(_mm256_cmpgt_epi16(min_base_y256, b0), b0);
    let b1 = _mm256_add_epi16(b0, c1);
    (y_c256, extract_i16x16(b0), extract_i16x16(b1))
}

#[inline]
#[target_feature(enable = "avx2")]
fn z2_hxw_16bit_y_interp(
    a0_y: __m256i,
    a1_y: __m256i,
    y_c256: __m256i,
    c3f: __m256i,
    a16: __m256i,
) -> __m256i {
    let shifty = _mm256_srli_epi16::<1>(_mm256_and_si256(y_c256, c3f));
    let diff = _mm256_sub_epi16(a1_y, a0_y);
    let a32 = _mm256_add_epi16(_mm256_slli_epi16::<5>(a0_y), a16);
    _mm256_srli_epi16::<5>(_mm256_add_epi16(a32, _mm256_mullo_epi16(diff, shifty)))
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z2_HxW_avx2(
    H: i32,
    W: i32,
    stride: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_above_128: &impl Fn(isize) -> __m128i,
    load_left_u16: &impl Fn(isize) -> u16,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let min_base_x = -1;
    let min_base_y = -1;
    let _ = upsample_above;
    let _ = upsample_left;
    let frac_bits_x = 6;
    let a16 = _mm256_set1_epi16(16);
    let c1 = _mm256_srli_epi16::<4>(a16);
    let min_base_y256 = _mm256_set1_epi16(min_base_y as i16);
    let c3f = _mm256_set1_epi16(0x3f);
    let dy256 = _mm256_set1_epi16(dy as i16);
    let c0123 = _mm256_setr_epi16(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    let c1234 = _mm256_add_epi16(c0123, c1);

    let mut dst_off: isize = 0;
    for r in 0..H {
        let y = r + 1;
        let ydx = _mm256_set1_epi16((y * dx) as i16);
        let mut j = 0;
        while j < W {
            let j256 = _mm256_set1_epi16(j as i16);
            let base_x = ((j << 6) - y * dx) >> frac_bits_x;
            let base_shift = if base_x < (min_base_x - 1) {
                min_base_x - base_x - 1
            } else {
                0
            };
            let base_min_diff = (min_base_x - base_x).clamp(0, 16);
            let (a0_lo, a1_lo) = if base_shift < 8 {
                (
                    load_above_128((base_x + base_shift) as isize),
                    load_above_128((base_x + base_shift + 1) as isize),
                )
            } else {
                (_mm_setzero_si128(), _mm_setzero_si128())
            };
            let base_shift1 = if base_shift > 8 { base_shift - 8 } else { 0 };
            let (a0_hi, a1_hi) = if base_shift1 < 8 {
                (
                    load_above_128((base_x + base_shift1 + 8) as isize),
                    load_above_128((base_x + base_shift1 + 9) as isize),
                )
            } else {
                (_mm_setzero_si128(), _mm_setzero_si128())
            };
            let resx = z2_hxw_16bit_x(
                base_shift < 8,
                base_shift1 < 8,
                a0_lo,
                a1_lo,
                a0_hi,
                a1_hi,
                base_shift,
                base_shift1,
                c0123,
                j256,
                ydx,
                c3f,
                a16,
            );
            let resy = if base_x < min_base_x {
                let (y_c256, bc0, bc1) =
                    z2_hxw_16bit_y_idx(r, j256, c1234, c1, dy256, min_base_y256);
                let a0_y = _mm256_setr_epi16(
                    load_left_u16(bc0[0] as isize) as i16,
                    load_left_u16(bc0[1] as isize) as i16,
                    load_left_u16(bc0[2] as isize) as i16,
                    load_left_u16(bc0[3] as isize) as i16,
                    load_left_u16(bc0[4] as isize) as i16,
                    load_left_u16(bc0[5] as isize) as i16,
                    load_left_u16(bc0[6] as isize) as i16,
                    load_left_u16(bc0[7] as isize) as i16,
                    load_left_u16(bc0[8] as isize) as i16,
                    load_left_u16(bc0[9] as isize) as i16,
                    load_left_u16(bc0[10] as isize) as i16,
                    load_left_u16(bc0[11] as isize) as i16,
                    load_left_u16(bc0[12] as isize) as i16,
                    load_left_u16(bc0[13] as isize) as i16,
                    load_left_u16(bc0[14] as isize) as i16,
                    load_left_u16(bc0[15] as isize) as i16,
                );
                let a1_y = _mm256_setr_epi16(
                    load_left_u16(bc1[0] as isize) as i16,
                    load_left_u16(bc1[1] as isize) as i16,
                    load_left_u16(bc1[2] as isize) as i16,
                    load_left_u16(bc1[3] as isize) as i16,
                    load_left_u16(bc1[4] as isize) as i16,
                    load_left_u16(bc1[5] as isize) as i16,
                    load_left_u16(bc1[6] as isize) as i16,
                    load_left_u16(bc1[7] as isize) as i16,
                    load_left_u16(bc1[8] as isize) as i16,
                    load_left_u16(bc1[9] as isize) as i16,
                    load_left_u16(bc1[10] as isize) as i16,
                    load_left_u16(bc1[11] as isize) as i16,
                    load_left_u16(bc1[12] as isize) as i16,
                    load_left_u16(bc1[13] as isize) as i16,
                    load_left_u16(bc1[14] as isize) as i16,
                    load_left_u16(bc1[15] as isize) as i16,
                );
                z2_hxw_16bit_y_interp(a0_y, a1_y, y_c256, c3f, a16)
            } else {
                _mm256_setzero_si256()
            };
            let resxy = _mm256_blendv_epi8(resx, resy, base_mask256(base_min_diff));
            store_dst_256(dst_off + j as isize, resxy);
            j += 16;
        }
        dst_off += stride;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_highbd_dr_prediction_z2_body(
    (stride, bw, bh, upsample_above, upsample_left, dx, dy, bd): (
        isize,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
    ),
    load_above_128: impl Fn(isize) -> __m128i,
    load_left_u16: impl Fn(isize) -> u16,
    store_dst_64: impl Fn(isize, __m128i),
    store_dst_128: impl Fn(isize, __m128i),
    store_dst_256: impl Fn(isize, __m256i),
) {
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);
    match bw {
        4 => {
            if bd < 12 {
                highbd_dr_prediction_z2_Nx4_avx2(
                    bh,
                    stride,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                    &load_above_128,
                    &load_left_u16,
                    &store_dst_64,
                );
            } else {
                highbd_dr_prediction_32bit_z2_Nx4_avx2(
                    bh,
                    stride,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                    &load_above_128,
                    &load_left_u16,
                    &store_dst_64,
                );
            }
        }
        8 => {
            if bd < 12 {
                highbd_dr_prediction_z2_Nx8_avx2(
                    bh,
                    stride,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                    &load_above_128,
                    &load_left_u16,
                    &store_dst_128,
                );
            } else {
                highbd_dr_prediction_32bit_z2_Nx8_avx2(
                    bh,
                    stride,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                    &load_above_128,
                    &load_left_u16,
                    &store_dst_128,
                );
            }
        }
        _ => {
            if bd < 12 {
                highbd_dr_prediction_z2_HxW_avx2(
                    bh,
                    bw,
                    stride,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                    &load_above_128,
                    &load_left_u16,
                    &store_dst_256,
                );
            } else {
                highbd_dr_prediction_32bit_z2_HxW_avx2(
                    bh,
                    bw,
                    stride,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                    &load_above_128,
                    &load_left_u16,
                    &store_dst_256,
                );
            }
        }
    }
}

// Directional prediction, zone 2: 90 < angle < 180
#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z2_avx2(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `bh` writable rows of `bw` `u16`s at `stride`, and `above`/`left` cover the directional extent.
    let w64 = _wru::<u16, i64>(dst);
    let s64 = move |o, v| w64(o, _mm_cvtsi128_si64(v));
    av1_highbd_dr_prediction_z2_body(
        (stride, bw, bh, upsample_above, upsample_left, dx, dy, bd),
        _rdu(above),
        _rd(left),
        s64,
        _wru(dst),
        _wru(dst),
    );
}

// Directional prediction, zone 3 functions
#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_4x4_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    store_dst_64: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 4];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(
            4,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            4,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose4x8_8x4_low_sse2_val(dstvec[0], dstvec[1], dstvec[2], dstvec[3]);
    for i in 0..4 {
        store_dst_64(i as isize * stride, d[i]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_8x8_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 8];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose8x8_sse2_val(dstvec);
    for i in 0..8 {
        store_dst_128(i as isize * stride, d[i]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_4x8_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    store_dst_64: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 4];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(
            4,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            4,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose4x8_8x4_sse2_val(dstvec);
    for i in 0..8 {
        store_dst_64(i as isize * stride, d[i]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_8x4_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 8];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose8x8_low_sse2_val(dstvec);
    for i in 0..4 {
        store_dst_128(i as isize * stride, d[i]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_8x16_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 8];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose8x16_16x8_avx2(&dstvec);
    for i in 0..8 {
        store_dst_128(i as isize * stride, _mm256_castsi256_si128(d[i]));
    }
    for i in 8..16 {
        store_dst_128(i as isize * stride, _mm256_extracti128_si256::<1>(d[i - 8]));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_16x8_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d0 = highbd_transpose8x8_sse2_val(dstvec[0..8].try_into().unwrap());
    let d1 = highbd_transpose8x8_sse2_val(dstvec[8..16].try_into().unwrap());
    for i in 0..8 {
        store_dst_128(i as isize * stride, d0[i]);
        store_dst_128(i as isize * stride + 8, d1[i]);
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_4x16_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_64: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 4];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            4,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            4,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose4x16_avx2(&dstvec);
    for i in 0..4 {
        store_dst_64(i as isize * stride, _mm256_castsi256_si128(d[i]));
        let d1 = _mm256_bsrli_epi128::<8>(d[i]);
        store_dst_64((i as isize + 4) * stride, _mm256_castsi256_si128(d1));
        store_dst_64(
            (i as isize + 8) * stride,
            _mm256_extracti128_si256::<1>(d[i]),
        );
        store_dst_64(
            (i as isize + 12) * stride,
            _mm256_extracti128_si256::<1>(d1),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_16x4_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose16x4_8x8_sse2(&dstvec);
    for r in 0..4 {
        store_dst_128(r as isize * stride, d[2 * r]);
        store_dst_128(r as isize * stride + 8, d[2 * r + 1]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_8x32_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            8,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d0 = highbd_transpose8x16_16x8_avx2((&dstvec[0..8]).try_into().unwrap());
    let d1 = highbd_transpose8x16_16x8_avx2((&dstvec[8..16]).try_into().unwrap());
    for i in 0..8 {
        store_dst_128(i as isize * stride, _mm256_castsi256_si128(d0[i]));
        store_dst_128(
            (i as isize + 8) * stride,
            _mm256_extracti128_si256::<1>(d0[i]),
        );
        store_dst_128((i as isize + 16) * stride, _mm256_castsi256_si128(d1[i]));
        store_dst_128(
            (i as isize + 24) * stride,
            _mm256_extracti128_si256::<1>(d1[i]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_32x8_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    store_dst_128: &impl Fn(isize, __m128i),
) {
    let mut dstvec = [_mm_setzero_si128(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(
            32,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            32,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d0 = highbd_transpose8x8_sse2_val(dstvec[0..8].try_into().unwrap());
    let d1 = highbd_transpose8x8_sse2_val(dstvec[8..16].try_into().unwrap());
    let d2 = highbd_transpose8x8_sse2_val(dstvec[16..24].try_into().unwrap());
    let d3 = highbd_transpose8x8_sse2_val(dstvec[24..32].try_into().unwrap());
    for i in 0..8 {
        store_dst_128(i as isize * stride, d0[i]);
        store_dst_128(i as isize * stride + 8, d1[i]);
        store_dst_128(i as isize * stride + 16, d2[i]);
        store_dst_128(i as isize * stride + 24, d3[i]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_16x16_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let d = highbd_transpose16x16_avx2(&dstvec);
    for i in 0..16 {
        store_dst_256(i as isize * stride, d[i]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_32x32_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 64];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(
            32,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            32,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let tiles = [
        (0usize, 0isize, 0isize),
        (16, 0, 16),
        (32, 16, 0),
        (48, 16, 16),
    ];
    for (src_off, row_off, col_off) in tiles {
        let d = highbd_transpose16x16_avx2((&dstvec[src_off..src_off + 16]).try_into().unwrap());
        for j in 0..16 {
            store_dst_256((j as isize + row_off) * stride + col_off, d[j]);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_64x64_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dst_t = [_mm256_setzero_si256(); 64 * 4];
    if bd < 12 {
        highbd_dr_prediction_z1_64xN_avx2(
            64,
            64,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
            |o, v| dst_t[(o >> 4) as usize] = v,
        );
    } else {
        highbd_dr_prediction_32bit_z1_64xN_avx2(
            64,
            64,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
            |o, v| dst_t[(o >> 4) as usize] = v,
        );
    }
    highbd_transpose_vecs(&dst_t, 4, stride, 64, 64, store_dst_256);
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_16x32_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_128: &impl Fn(isize, __m128i),
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            16,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    let mut d = [_mm256_setzero_si256(); 32];
    for base in (0..32).step_by(8) {
        let t = highbd_transpose8x16_16x8_avx2((&dstvec[base..base + 8]).try_into().unwrap());
        d[base..base + 8].copy_from_slice(&t);
    }
    for j in (0..32).step_by(16) {
        for i in 0..8 {
            store_dst_128((i + j) as isize * stride, _mm256_castsi256_si128(d[i + j]));
            store_dst_128(
                (i + j) as isize * stride + 8,
                _mm256_castsi256_si128(d[i + j + 8]),
            );
        }
        for i in 8..16 {
            store_dst_256(
                (i + j) as isize * stride,
                _mm256_inserti128_si256::<0>(d[i + j], _mm256_extracti128_si256::<1>(d[i + j - 8])),
            );
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_32x16_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            32,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            32,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    for i in (0..32).step_by(16) {
        let d = highbd_transpose16x16_avx2((&dstvec[i..i + 16]).try_into().unwrap());
        for j in 0..16 {
            store_dst_256(j as isize * stride + i as isize, d[j]);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_32x64_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dst_t = [_mm256_setzero_si256(); 32 * 4];
    if bd < 12 {
        highbd_dr_prediction_z1_64xN_avx2(
            32,
            64,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
            |o, v| dst_t[(o >> 4) as usize] = v,
        );
    } else {
        highbd_dr_prediction_32bit_z1_64xN_avx2(
            32,
            64,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
            |o, v| dst_t[(o >> 4) as usize] = v,
        );
    }
    highbd_transpose_vecs(&dst_t, 4, stride, 32, 64, store_dst_256);
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_64x32_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dst_t = [_mm256_setzero_si256(); 64 * 2];
    highbd_dr_prediction_z1_32xN_avx2(
        64,
        32,
        upsample_left,
        dy,
        bd,
        load_left_u16,
        load_left_128,
        load_left_256,
        |o, v| dst_t[(o >> 4) as usize] = v,
    );
    highbd_transpose_vecs(&dst_t, 2, stride, 64, 32, store_dst_256);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_16x64_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dst_t = [_mm256_setzero_si256(); 16 * 4];
    if bd < 12 {
        highbd_dr_prediction_z1_64xN_avx2(
            16,
            64,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
            |o, v| dst_t[(o >> 4) as usize] = v,
        );
    } else {
        highbd_dr_prediction_32bit_z1_64xN_avx2(
            16,
            64,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
            |o, v| dst_t[(o >> 4) as usize] = v,
        );
    }
    highbd_transpose_vecs(&dst_t, 4, stride, 16, 64, store_dst_256);
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_dr_prediction_z3_64x16_avx2(
    stride: isize,
    upsample_left: i32,
    dy: i32,
    bd: i32,
    load_left_u16: &impl Fn(isize) -> u16,
    load_left_128: &impl Fn(isize) -> __m128i,
    load_left_256: &impl Fn(isize) -> __m256i,
    store_dst_256: &impl Fn(isize, __m256i),
) {
    let mut dstvec = [_mm256_setzero_si256(); 64];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            64,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_256,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            64,
            &mut dstvec,
            upsample_left,
            dy,
            load_left_u16,
            load_left_128,
        );
    }
    for i in (0..64).step_by(16) {
        let d = highbd_transpose16x16_avx2((&dstvec[i..i + 16]).try_into().unwrap());
        for j in 0..16 {
            store_dst_256(j as isize * stride + i as isize, d[j]);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_highbd_dr_prediction_z3_body(
    (stride, bw, bh, upsample_left, dx, dy, bd): (isize, i32, i32, i32, i32, i32, i32),
    load_left_u16: impl Fn(isize) -> u16,
    load_left_128: impl Fn(isize) -> __m128i,
    load_left_256: impl Fn(isize) -> __m256i,
    store_dst_64: impl Fn(isize, __m128i),
    store_dst_128: impl Fn(isize, __m128i),
    store_dst_256: impl Fn(isize, __m256i),
) {
    debug_assert!(dx == 1);
    debug_assert!(dy > 0);
    if bw == bh {
        match bw {
            4 => highbd_dr_prediction_z3_4x4_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &store_dst_64,
            ),
            8 => highbd_dr_prediction_z3_8x8_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &store_dst_128,
            ),
            16 => highbd_dr_prediction_z3_16x16_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &load_left_256,
                &store_dst_256,
            ),
            32 => highbd_dr_prediction_z3_32x32_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &load_left_256,
                &store_dst_256,
            ),
            64 => highbd_dr_prediction_z3_64x64_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &load_left_256,
                &store_dst_256,
            ),
            _ => {}
        }
    } else if bw < bh {
        if bw + bw == bh {
            match bw {
                4 => highbd_dr_prediction_z3_4x8_avx2(
                    stride,
                    upsample_left,
                    dy,
                    bd,
                    &load_left_u16,
                    &load_left_128,
                    &store_dst_64,
                ),
                8 => highbd_dr_prediction_z3_8x16_avx2(
                    stride,
                    upsample_left,
                    dy,
                    bd,
                    &load_left_u16,
                    &load_left_128,
                    &load_left_256,
                    &store_dst_128,
                ),
                16 => highbd_dr_prediction_z3_16x32_avx2(
                    stride,
                    upsample_left,
                    dy,
                    bd,
                    &load_left_u16,
                    &load_left_128,
                    &load_left_256,
                    &store_dst_128,
                    &store_dst_256,
                ),
                32 => highbd_dr_prediction_z3_32x64_avx2(
                    stride,
                    upsample_left,
                    dy,
                    bd,
                    &load_left_u16,
                    &load_left_128,
                    &load_left_256,
                    &store_dst_256,
                ),
                _ => {}
            }
        } else {
            match bw {
                4 => highbd_dr_prediction_z3_4x16_avx2(
                    stride,
                    upsample_left,
                    dy,
                    bd,
                    &load_left_u16,
                    &load_left_128,
                    &load_left_256,
                    &store_dst_64,
                ),
                8 => highbd_dr_prediction_z3_8x32_avx2(
                    stride,
                    upsample_left,
                    dy,
                    bd,
                    &load_left_u16,
                    &load_left_128,
                    &load_left_256,
                    &store_dst_128,
                ),
                16 => highbd_dr_prediction_z3_16x64_avx2(
                    stride,
                    upsample_left,
                    dy,
                    bd,
                    &load_left_u16,
                    &load_left_128,
                    &load_left_256,
                    &store_dst_256,
                ),
                _ => {}
            }
        }
    } else if bh + bh == bw {
        match bh {
            4 => highbd_dr_prediction_z3_8x4_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &store_dst_128,
            ),
            8 => highbd_dr_prediction_z3_16x8_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &store_dst_128,
            ),
            16 => highbd_dr_prediction_z3_32x16_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &load_left_256,
                &store_dst_256,
            ),
            32 => highbd_dr_prediction_z3_64x32_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &load_left_256,
                &store_dst_256,
            ),
            _ => {}
        }
    } else {
        match bh {
            4 => highbd_dr_prediction_z3_16x4_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &store_dst_128,
            ),
            8 => highbd_dr_prediction_z3_32x8_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &store_dst_128,
            ),
            16 => highbd_dr_prediction_z3_64x16_avx2(
                stride,
                upsample_left,
                dy,
                bd,
                &load_left_u16,
                &load_left_128,
                &load_left_256,
                &store_dst_256,
            ),
            _ => {}
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z3_avx2(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    _above: *const u16,
    left: *const u16,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `bh` writable rows of `bw` `u16`s at `stride`, and `left` covers the directional extent.
    let w64 = _wru::<u16, i64>(dst);
    let s64 = move |o, v| w64(o, _mm_cvtsi128_si64(v));
    av1_highbd_dr_prediction_z3_body(
        (stride, bw, bh, upsample_left, dx, dy, bd),
        _rd(left),
        _rdu(left),
        _rdu(left),
        s64,
        _wru(dst),
        _wru(dst),
    );
}

#[allow(dead_code)]
pub(crate) mod ptr_ops {
    //! Unsafe pointer-closure factories shared by `x86_c2r`-generated SIMD shims.
    //! Every factory is `unsafe fn` so safe `*_body` kernels never touch raw pointers (Rule A).

    macro_rules! _rd_pair {
        ($s:ident, $n:ident, $off:ident, $op:ident) => {
            #[inline]
            pub(crate) unsafe fn $s<P, T: Copy>(p: *const P) -> impl Fn(isize) -> T {
                // SAFETY: Caller guarantees `p.$off(o)` is readable as `T` for every offset `o`.
                move |o| unsafe { core::ptr::$op(p.$off(o).cast::<T>()) }
            }
            #[inline]
            pub(crate) unsafe fn $n<const N: usize, P, T: Copy>(
                ps: [*const P; N],
            ) -> impl Fn(usize, isize) -> T {
                // SAFETY: Caller guarantees `ps[i].$off(o)` is readable as `T` for every `(i, o)`.
                move |i, o| unsafe { core::ptr::$op(ps[i].$off(o).cast::<T>()) }
            }
        };
    }
    macro_rules! _wr_pair {
        ($s:ident, $n:ident, $off:ident, $op:ident) => {
            #[inline]
            pub(crate) unsafe fn $s<P, T: Copy>(p: *mut P) -> impl Fn(isize, T) {
                // SAFETY: Caller guarantees `p.$off(o)` is writable as `T` for every offset `o`.
                move |o, v| unsafe { core::ptr::$op(p.$off(o).cast::<T>(), v) }
            }
            #[inline]
            pub(crate) unsafe fn $n<const N: usize, P, T: Copy>(
                ps: [*mut P; N],
            ) -> impl Fn(usize, isize, T) {
                // SAFETY: Caller guarantees `ps[i].$off(o)` is writable as `T` for every `(i, o)`.
                move |i, o, v| unsafe { core::ptr::$op(ps[i].$off(o).cast::<T>(), v) }
            }
        };
    }
    _rd_pair!(_rdu, _rdu_n, offset, read_unaligned);
    _rd_pair!(_rdu_b, _rdu_bn, byte_offset, read_unaligned);
    _rd_pair!(_rda, _rda_n, offset, read);
    _rd_pair!(_rda_b, _rda_bn, byte_offset, read);
    _wr_pair!(_wru, _wru_n, offset, write_unaligned);
    _wr_pair!(_wru_b, _wru_bn, byte_offset, write_unaligned);
    _wr_pair!(_wra_b, _wra_bn, byte_offset, write);
    #[inline]
    pub(crate) unsafe fn _wra<P, T: Copy>(p: *mut P) -> impl Fn(isize, T) {
        // SAFETY: Caller guarantees `p.offset(o)` is writable and aligned as `T`.
        move |o, v| unsafe { core::ptr::write(p.offset(o).cast::<T>(), v) }
    }

    macro_rules! _rw_plain {
        ($rd:ident, $rdn:ident, $rdmn:ident, $wr:ident, $wrn:ident, $wra:ident) => {
            #[inline]
            pub(crate) unsafe fn $rd<T: Copy>(p: *const T) -> impl Fn(isize) -> T {
                // SAFETY: Caller guarantees every offset `o` passed to the closure is readable and in-bounds for `p`.
                move |o| unsafe { *p.offset(o) }
            }
            #[inline]
            pub(crate) unsafe fn $rdn<const N: usize, T: Copy>(
                ps: [*const T; N],
            ) -> impl Fn(usize, isize) -> T {
                // SAFETY: Caller guarantees every `(i, o)` selects a valid pointer `ps[i]` and readable in-bounds offset `o`.
                move |i, o| unsafe { *ps[i].offset(o) }
            }
            #[inline]
            pub(crate) unsafe fn $rdmn<const N: usize, T: Copy>(
                ps: [*mut T; N],
            ) -> impl Fn(usize, isize) -> T {
                // SAFETY: Caller guarantees every `(i, o)` selects a valid pointer `ps[i]` and readable in-bounds offset `o`.
                move |i, o| unsafe { *ps[i].offset(o) }
            }
            #[inline]
            pub(crate) unsafe fn $wr<T: Copy>(p: *mut T) -> impl Fn(isize, T) {
                // SAFETY: Caller guarantees every offset `o` passed to the closure is writable and in-bounds for `p`.
                move |o, v| unsafe { *p.offset(o) = v }
            }
            #[inline]
            pub(crate) unsafe fn $wrn<const N: usize, T: Copy>(
                ps: [*mut T; N],
            ) -> impl Fn(usize, isize, T) {
                // SAFETY: Caller guarantees every `(i, o)` selects a valid pointer `ps[i]` and writable in-bounds offset `o`.
                move |i, o, v| unsafe { *ps[i].offset(o) = v }
            }
            #[inline]
            pub(crate) unsafe fn $wra<T: Copy + core::ops::AddAssign>(
                p: *mut T,
            ) -> impl Fn(isize, T) {
                // SAFETY: Caller guarantees every offset `o` is readable/writable and in-bounds for `p`.
                move |o, v| unsafe { *p.offset(o) += v }
            }
        };
    }
    _rw_plain!(_rd, _rd_n, _rdm_n, _wr, _wr_n, _wr_add);

    #[inline]
    pub(crate) unsafe fn _rd_tab<const N: usize, T: Copy>(
        tab: *const [*const T; N],
    ) -> impl Fn(usize, isize) -> T {
        // SAFETY: Caller guarantees `(*tab)[ti].offset(o)` is readable and in-bounds for every `(ti, o)`.
        let p = tab.cast::<*const T>();
        move |ti, o| unsafe { *(*p.add(ti)).offset(o) }
    }
    #[inline]
    pub(crate) unsafe fn _rdu_tab<const N: usize, P, T: Copy>(
        tab: *const [*const P; N],
    ) -> impl Fn(usize, isize) -> T {
        // SAFETY: Caller guarantees `(*tab)[ti].offset(o)` is readable as `T` for every `(ti, o)`.
        let p = tab.cast::<*const P>();
        move |ti, o| unsafe { core::ptr::read_unaligned((*p.add(ti)).offset(o).cast::<T>()) }
    }
    #[inline]
    pub(crate) unsafe fn _wbytes<P>(p: *mut P) -> impl Fn(isize, u8, usize) {
        // SAFETY: Caller guarantees `p.offset(o)` is writable for `n` bytes for every `(o, n)`.
        move |o, v, n| unsafe { core::ptr::write_bytes(p.offset(o).cast::<u8>(), v, n) }
    }
    #[inline]
    pub(crate) unsafe fn _fn_var<P, Q, F>(
        a: *const P,
        b: *const Q,
    ) -> impl Fn(
        Option<unsafe fn(*const F, i32, *const F, i32, *mut u32, *mut i32)>,
        isize,
        i32,
        isize,
        i32,
        &mut u32,
        &mut i32,
    ) {
        // SAFETY: Caller guarantees `f` is `Some` and `a.offset(o0)` / `b.offset(o2)` satisfy `f`'s preconditions.
        move |f, o0, s0, o2, s2, sse, sum| unsafe {
            f.unwrap()(a.offset(o0).cast(), s0, b.offset(o2).cast(), s2, sse, sum)
        }
    }
    macro_rules! _fn_tx_pair {
        ($s:ident, $n:ident, ($($at:ident),*), ($($av:ident),*)) => {
            #[inline]
            pub(crate) unsafe fn $s<P, $($at),*>(p: *mut P) -> impl Fn(Option<unsafe fn(*const P, *mut P $(, $at)*)>, isize, isize $(, $at)*) {
                // SAFETY: Caller guarantees `f` is `Some` and `p.offset(o0)` / `p.offset(o1)` satisfy `f`'s preconditions.
                move |f, a, b $(, $av)*| unsafe { f.unwrap()(p.offset(a).cast_const(), p.offset(b) $(, $av)*) }
            }
            #[inline]
            pub(crate) unsafe fn $n<const N: usize, P, $($at),*>(ps: [*mut P; N]) -> impl Fn(usize, Option<unsafe fn(*const P, *mut P $(, $at)*)>, isize, isize $(, $at)*) {
                // SAFETY: Caller guarantees `f` is `Some` and `ps[i].offset(o0)` / `ps[i].offset(o1)` satisfy `f`'s preconditions.
                move |i, f, a, b $(, $av)*| unsafe { f.unwrap()(ps[i].offset(a).cast_const(), ps[i].offset(b) $(, $av)*) }
            }
        };
    }
    _fn_tx_pair!(_fn_tx2, _fn_tx2_n, (), ());
    _fn_tx_pair!(_fn_tx3, _fn_tx3_n, (A), (a));

    #[inline]
    pub(crate) unsafe fn _ldh_pd<P>(
        p: *const P,
    ) -> impl Fn(core::arch::x86_64::__m128d, isize) -> core::arch::x86_64::__m128d {
        // SAFETY: Caller guarantees `p.byte_offset(o)` is readable for 8 bytes for every offset `o`.
        move |a, o| unsafe { core::arch::x86_64::_mm_loadh_pd(a, p.byte_offset(o).cast()) }
    }
    macro_rules! _dptr_ops {
        ($drd:ident, $drdu:ident, $dwr:ident, $dwru:ident) => {
            #[inline]
            pub(crate) unsafe fn $drd<P, T: Copy>(
                p: *const *const P,
            ) -> impl Fn(isize, isize) -> T {
                // SAFETY: Caller guarantees `(*p.offset(di)).offset(o)` is readable as `T` for every `(di, o)`.
                move |d, o| unsafe { *(*p.offset(d)).offset(o).cast::<T>() }
            }
            #[inline]
            pub(crate) unsafe fn $drdu<P, T: Copy>(
                p: *const *const P,
            ) -> impl Fn(isize, isize) -> T {
                // SAFETY: Caller guarantees `(*p.offset(di)).offset(o)` is readable for `size_of::<T>()` bytes.
                move |d, o| unsafe {
                    core::ptr::read_unaligned((*p.offset(d)).offset(o).cast::<T>())
                }
            }
            #[inline]
            pub(crate) unsafe fn $dwr<P, T: Copy>(p: *const *mut P) -> impl Fn(isize, isize, T) {
                // SAFETY: Caller guarantees `(*p.offset(di)).offset(o)` is writable as `T` for every `(di, o)`.
                move |d, o, v| unsafe { *(*p.offset(d)).offset(o).cast::<T>() = v }
            }
            #[inline]
            pub(crate) unsafe fn $dwru<P, T: Copy>(p: *const *mut P) -> impl Fn(isize, isize, T) {
                // SAFETY: Caller guarantees `(*p.offset(di)).offset(o)` is writable for `size_of::<T>()` bytes.
                move |d, o, v| unsafe {
                    core::ptr::write_unaligned((*p.offset(d)).offset(o).cast::<T>(), v)
                }
            }
        };
    }
    _dptr_ops!(_drd, _drdu, _dwr, _dwru);

    macro_rules! _c0p2_n {
        ($n:ident, ($($at:ident),*), ($($av:ident),*)) => {
            #[inline]
            pub(crate) unsafe fn $n<P0, Q0, P1, Q1, $($at,)* R>(
                p0: *const P0, p1: *mut P1, f: unsafe fn(*const Q0, *mut Q1 $(, $at)*) -> R,
            ) -> impl Fn($($at),*) -> R {
                // SAFETY: Caller guarantees `p0`/`p1` and all call arguments satisfy `f`'s preconditions.
                move |$($av),*| unsafe { f(p0.cast(), p1.cast() $(, $av)*) }
            }
        };
    }
    _c0p2_n!(_c0p2_a3, (A, B, C), (a, b, c));
    _c0p2_n!(_c0p2_a4, (A, B, C, D), (a, b, c, d));

    #[inline]
    pub(crate) unsafe fn _c_ss<U0, Q0, U1, Q1, R>(
        f: unsafe fn(*mut Q0, *mut Q1) -> R,
    ) -> impl Fn(&mut [U0], isize, &mut [U1], isize) -> R {
        // SAFETY: Caller guarantees slice offsets satisfy `f`'s pointer and alignment preconditions.
        move |s0, o0, s1, o1| unsafe {
            f(
                s0.as_mut_ptr().offset(o0).cast(),
                s1.as_mut_ptr().offset(o1).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c_drz1<A, U, Q1, B, P, Q3, C, D, R>(
        p: *const P,
        f: unsafe fn(A, *mut Q1, B, *const Q3, C, D) -> R,
    ) -> impl Fn(A, &mut [U], isize, B, isize, C, D) -> R {
        // SAFETY: Caller guarantees `p.offset(o3)` and slice offsets satisfy `f`'s preconditions.
        move |a, s, o1, b, o3, c, d| unsafe {
            f(
                a,
                s.as_mut_ptr().offset(o1).cast(),
                b,
                p.offset(o3).cast(),
                c,
                d,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c_tr<U, Q0, A, P, Q2, B, C, D, R>(
        p: *mut P,
        f: unsafe fn(*const Q0, A, *mut Q2, B, C, D) -> R,
    ) -> impl Fn(&[U], isize, A, isize, B, C, D) -> R {
        // SAFETY: Caller guarantees `p.offset(o2)` and slice offsets satisfy `f`'s preconditions.
        move |s, o0, a, o2, b, c, d| unsafe {
            f(
                s.as_ptr().offset(o0).cast(),
                a,
                p.offset(o2).cast(),
                b,
                c,
                d,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c_drz2a<A, P0, Q0, B, P1, Q1, P2, Q2, C, D, E, F, R>(
        p0: *mut P0,
        p1: *const P1,
        p2: *const P2,
        f: unsafe fn(A, *mut Q0, B, *const Q1, *const Q2, C, D, E, F) -> R,
    ) -> impl Fn(A, B, C, D, E, F) -> R {
        // SAFETY: Caller guarantees `p0`/`p1`/`p2` satisfy `f`'s pointer preconditions.
        move |a, b, c, d, e, g| unsafe { f(a, p0.cast(), b, p1.cast(), p2.cast(), c, d, e, g) }
    }
    #[inline]
    pub(crate) unsafe fn _c_drz2b<A, B, P0, Q0, C, P1, Q1, P2, Q2, D, E, F, G, R>(
        p0: *mut P0,
        p1: *const P1,
        p2: *const P2,
        f: unsafe fn(A, B, *mut Q0, C, *const Q1, *const Q2, D, E, F, G) -> R,
    ) -> impl Fn(A, B, C, D, E, F, G) -> R {
        // SAFETY: Caller guarantees `p0`/`p1`/`p2` satisfy `f`'s pointer preconditions.
        move |a, b, c, d, e, g, h| unsafe {
            f(a, b, p0.cast(), c, p1.cast(), p2.cast(), d, e, g, h)
        }
    }
    #[inline]
    pub(crate) unsafe fn _c_sel2p<P, Q, P2, Q2, R>(
        ps: [*mut P; 2],
        p2: *mut P2,
        f: unsafe fn(*const Q, *const Q, *mut Q2) -> R,
    ) -> impl Fn((bool, isize), (bool, isize), isize) -> R {
        // SAFETY: Caller guarantees selected offsets in `ps` and `p2` satisfy `f`'s preconditions.
        move |(a, x), (b, y), z| unsafe {
            f(
                ps[a as usize].offset(x).cast(),
                ps[b as usize].offset(y).cast(),
                p2.offset(z).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c1a1p1b_a1<P0, Q0, A, P1, Q1, B, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, A, *mut Q1, B) -> R,
    ) -> impl Fn(isize, A, isize, B) -> R {
        // SAFETY: Caller guarantees `p0.offset(x)` and `p1.byte_offset(y)` satisfy `f`'s preconditions.
        move |x, a, y, b| unsafe { f(p0.offset(x).cast(), a, p1.byte_offset(y).cast(), b) }
    }
    #[inline]
    pub(crate) unsafe fn _c1a1_rm<const N: usize, P0, Q0, A, P1, Q1, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, A, &mut [Q1; N]) -> R,
    ) -> impl Fn(isize, A, isize) -> R {
        // SAFETY: Caller guarantees `p0.offset(x)` and `p1.offset(y)` as `&mut [Q1; N]` satisfy `f`'s preconditions.
        move |x, a, y| unsafe { f(p0.offset(x).cast(), a, &mut *(p1.offset(y) as *mut [Q1; N])) }
    }
    #[inline]
    pub(crate) unsafe fn _c1rm_a2<const N: usize, P0, Q0, P1, Q1, A, B, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, &mut [Q1; N], A, B) -> R,
    ) -> impl Fn(isize, isize, A, B) -> R {
        // SAFETY: Caller guarantees `p0.offset(x)` and `p1.offset(y)` as `&mut [Q1; N]` satisfy `f`'s preconditions.
        move |x, y, a, b| unsafe {
            f(
                p0.offset(x).cast(),
                &mut *(p1.offset(y) as *mut [Q1; N]),
                a,
                b,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c_cnn10<P0, P1, P2>(
        p0: *mut *const P0,
        p1: *const P1,
        p2: *mut *mut P2,
        f: unsafe fn(*mut *const P0, i32, i32, i32, *const P1, *mut *mut P2, i32, i32, i32, i32),
    ) -> impl Fn(i32, i32, i32, &P1, i32, i32, i32, i32) {
        // SAFETY: Caller guarantees `p0`/`p1`/`p2` satisfy `f`'s pointer preconditions.
        move |a, b, c, _, d, e, g, h| unsafe { f(p0, a, b, c, p1, p2, d, e, g, h) }
    }
    #[inline]
    pub(crate) unsafe fn _c_cnn8<P0, P1, P2>(
        p0: *mut *const P0,
        p1: *const P1,
        p2: *mut *mut P2,
        f: unsafe fn(*mut *const P0, i32, *const P1, *mut *mut P2, i32, i32, i32, i32),
    ) -> impl Fn(i32, &P1, i32, i32, i32, i32) {
        // SAFETY: Caller guarantees `p0`/`p1`/`p2` satisfy `f`'s pointer preconditions.
        move |a, _, b, c, d, e| unsafe { f(p0, a, p1, p2, b, c, d, e) }
    }
    #[inline]
    pub(crate) unsafe fn _c1a1_rm_a1<const N: usize, P0, Q0, A, P1, Q1, B, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, A, &mut [Q1; N], B) -> R,
    ) -> impl Fn(isize, A, isize, B) -> R {
        // SAFETY: Caller guarantees `p0.offset(x)` and `p1.offset(y)` as `&mut [Q1; N]` satisfy `f`'s preconditions.
        move |x, a, y, b| unsafe {
            f(
                p0.offset(x).cast(),
                a,
                &mut *(p1.offset(y) as *mut [Q1; N]),
                b,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c_a2p2<A, B, P0, Q0, P1, Q1, R>(
        p0: *mut P0,
        p1: *mut P1,
        f: unsafe fn(A, B, *mut Q0, *mut Q1) -> R,
    ) -> impl Fn(A, B, isize, isize) -> R {
        // SAFETY: Caller guarantees `p0.offset(x)` and `p1.offset(y)` satisfy `f`'s preconditions.
        move |a, b, x, y| unsafe { f(a, b, p0.offset(x).cast(), p1.offset(y).cast()) }
    }
    #[inline]
    pub(crate) unsafe fn _c_a2p1s<A, B, P0, Q0, U, Q1, R>(
        p0: *mut P0,
        f: unsafe fn(A, B, *mut Q0, *mut Q1) -> R,
    ) -> impl Fn(A, B, isize, &mut [U], isize) -> R {
        // SAFETY: Caller guarantees `p0.offset(x)` and `s` at offset `y` satisfy `f`'s preconditions.
        move |a, b, x, s, y| unsafe {
            f(a, b, p0.offset(x).cast(), s.as_mut_ptr().offset(y).cast())
        }
    }
    #[inline]
    pub(crate) unsafe fn _c0p2<P0, Q0, A, P1, Q1, B, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, A, *mut Q1, B) -> R,
    ) -> impl Fn(A, B) -> R {
        // SAFETY: Caller guarantees `p0`/`p1` satisfy `f`'s preconditions.
        move |a, b| unsafe { f(p0.cast(), a, p1.cast(), b) }
    }
    #[inline]
    pub(crate) unsafe fn _c_psel_a1<P0, Q0, P1, Q1, A, R>(
        p0: *mut P0,
        ps: [*mut P1; 2],
        f: unsafe fn(*mut Q0, *mut Q1, A) -> R,
    ) -> impl Fn(isize, (bool, isize), A) -> R {
        // SAFETY: Caller guarantees `p0.offset(x)` and `ps[s].offset(y)` satisfy `f`'s preconditions.
        move |x, (s, y), a| unsafe { f(p0.offset(x).cast(), ps[s as usize].offset(y).cast(), a) }
    }
    #[inline]
    pub(crate) unsafe fn _c_sel_a2<P, Q, A, B, R>(
        ps: [*mut P; 2],
        f: unsafe fn(*mut Q, A, B) -> R,
    ) -> impl Fn((bool, isize), A, B) -> R {
        // SAFETY: Caller guarantees `ps[s].offset(x)` satisfies `f`'s preconditions.
        move |(s, x), a, b| unsafe { f(ps[s as usize].offset(x).cast(), a, b) }
    }
    #[inline]
    pub(crate) unsafe fn _c_qphase2<U0, Q0, U1, Q1, S, Q2, U3, Q3, A, B, P6, Q6, P7, Q7, R>(
        p6: *mut P6,
        p7: *mut P7,
        f: unsafe fn(*mut Q0, *mut Q1, *const Q2, *const Q3, A, B, *mut Q6, *mut Q7) -> R,
    ) -> impl Fn(&mut [U0], isize, &mut [U1], isize, &S, &[U3], isize, A, B, isize, isize) -> R
    {
        // SAFETY: Caller guarantees slice offsets and `p6`/`p7` offsets satisfy `f`'s preconditions.
        move |a0, o0, a1, o1, a2, a3, o3, a4, a5, o6, o7| unsafe {
            f(
                a0.as_mut_ptr().offset(o0).cast(),
                a1.as_mut_ptr().offset(o1).cast(),
                (a2 as *const S).cast(),
                a3.as_ptr().offset(o3).cast(),
                a4,
                a5,
                p6.offset(o6).cast(),
                p7.offset(o7).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c1s1r<P0, Q0, U, Q1, S, R>(
        p0: *const P0,
        f: unsafe extern "C-unwind" fn(*const Q0, *mut Q1, *const S) -> R,
    ) -> impl Fn(isize, &mut [U], isize, &S) -> R {
        // SAFETY: Caller guarantees every `(o0, s, o1, r)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |o, s, d, r| unsafe { f(p0.offset(o).cast(), s.as_mut_ptr().offset(d).cast(), r) }
    }
    #[inline]
    pub(crate) unsafe fn _c2p1a2<P0, Q0, A, P1, Q1, B, R>(
        p0: *mut P0,
        p1: *mut P1,
        f: unsafe fn(*mut Q0, *mut Q0, A, *mut Q1, B) -> R,
    ) -> impl Fn(isize, isize, A, isize, B) -> R {
        // SAFETY: Caller guarantees every `(o0, o1, a, o3, b)` satisfies `f`'s pointer and target-feature preconditions.
        move |x, y, a, z, b| unsafe {
            f(
                p0.offset(x).cast(),
                p0.offset(y).cast(),
                a,
                p1.offset(z).cast(),
                b,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c2<P0, Q0, P1, Q1, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, *mut Q1) -> R,
    ) -> impl Fn(isize, isize) -> R {
        // SAFETY: Caller guarantees every `(o0, o1)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |x, y| unsafe { f(p0.offset(x).cast(), p1.offset(y).cast()) }
    }
    #[inline]
    pub(crate) unsafe fn _c2ca<P0, Q0, P1, Q1, A, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, *mut Q1, A) -> R,
    ) -> impl Fn(isize, isize, A) -> R {
        // SAFETY: Caller guarantees every `(o0, o1, a)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |x, y, a| unsafe { f(p0.offset(x).cast(), p1.offset(y).cast(), a) }
    }
    #[inline]
    pub(crate) unsafe fn _c1a2<P0, Q0, A, B, R>(
        p0: *mut P0,
        f: unsafe fn(*mut Q0, A, B) -> R,
    ) -> impl Fn(isize, A, B) -> R {
        // SAFETY: Caller guarantees every `(o0, a, b)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |o, a, b| unsafe { f(p0.offset(o).cast(), a, b) }
    }
    #[inline]
    pub(crate) unsafe fn _c3<P0, Q0, P1, Q1, P2, Q2, R>(
        p0: *const P0,
        p1: *const P1,
        p2: *mut P2,
        f: unsafe fn(*const Q0, *const Q1, *mut Q2) -> R,
    ) -> impl Fn(isize, isize, isize) -> R {
        // SAFETY: Caller guarantees every `(o0, o1, o2)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |a, b, c| unsafe {
            f(
                p0.offset(a).cast(),
                p1.offset(b).cast(),
                p2.offset(c).cast(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn _c1p2<P0, Q0, A, P1, Q1, B, R>(
        p0: *const P0,
        p1: *mut P1,
        f: unsafe fn(*const Q0, A, *mut Q1, B) -> R,
    ) -> impl Fn(isize, A, B) -> R {
        // SAFETY: Caller guarantees every `(o0, a, b)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |o, a, b| unsafe { f(p0.offset(o).cast(), a, p1.cast(), b) }
    }
    #[inline]
    pub(crate) unsafe fn _c2a3<P0, Q0, P1, Q1, A, B, C, R>(
        p0: *mut P0,
        p1: *mut P1,
        f: unsafe fn(*mut Q0, *mut Q1, A, B, C) -> R,
    ) -> impl Fn(isize, isize, A, B, C) -> R {
        // SAFETY: Caller guarantees every `(o0, o1, a, b, c)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |x, y, a, b, c| unsafe { f(p0.offset(x).cast(), p1.offset(y).cast(), a, b, c) }
    }
    #[inline]
    pub(crate) unsafe fn _c1s1a<P0, Q0, U, Q1, A, R>(
        p0: *mut P0,
        f: unsafe fn(*mut Q0, *mut Q1, A) -> R,
    ) -> impl Fn(isize, &mut [U], isize, A) -> R {
        // SAFETY: Caller guarantees every `(o0, s, o1, a)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |o, s, d, a| unsafe { f(p0.offset(o).cast(), s.as_mut_ptr().offset(d).cast(), a) }
    }
    #[inline]
    pub(crate) unsafe fn _cs1p<U, Q0, P1, Q1, R>(
        p1: *mut P1,
        f: unsafe fn(*const Q0, *mut Q1) -> R,
    ) -> impl Fn(&[U], isize, isize) -> R {
        // SAFETY: Caller guarantees every `(s, o0, o1)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |s, a, b| unsafe { f(s.as_ptr().offset(a).cast(), p1.offset(b).cast()) }
    }
    macro_rules! _cn_pair {
        ($n2:ident, $n3:ident, $q:tt) => {
            #[inline]
            pub(crate) unsafe fn $n2<const N: usize, P, Q, A, B, R>(ps: [*mut P; N], f: unsafe fn(*$q Q, *mut Q, A, B) -> R) -> impl Fn(usize, A, B) -> R {
                // SAFETY: Caller guarantees every `(i, a, b)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
                move |i, a, b| unsafe { f(ps[i].cast(), ps[i].cast(), a, b) }
            }
            #[inline]
            pub(crate) unsafe fn $n3<const N: usize, P, Q, A, B, C, R>(ps: [*mut P; N], f: unsafe fn(*$q Q, *mut Q, A, B, C) -> R) -> impl Fn(usize, A, B, C) -> R {
                // SAFETY: Caller guarantees every `(i, a, b, c)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
                move |i, a, b, c| unsafe { f(ps[i].cast(), ps[i].cast(), a, b, c) }
            }
        };
    }
    _cn_pair!(_cn_a2, _cn_a3, const);
    _cn_pair!(_cnm_a2, _cnm_a3, mut);
    #[inline]
    pub(crate) unsafe fn _cn_o1a2<const N: usize, P, Q, A, B, R>(
        ps: [*mut P; N],
        f: unsafe fn(*mut Q, A, B) -> R,
    ) -> impl Fn(usize, isize, A, B) -> R {
        // SAFETY: Caller guarantees every `(i, o, a, b)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |i, o, a, b| unsafe { f(ps[i].offset(o).cast(), a, b) }
    }
    #[inline]
    pub(crate) unsafe fn _c1_r<P, Q, R>(
        p: *const P,
        f: unsafe fn(*const Q) -> R,
    ) -> impl Fn(isize) -> R {
        // SAFETY: Caller guarantees every `o` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |o| unsafe { f(p.offset(o).cast()) }
    }
    #[inline]
    pub(crate) unsafe fn _c1v<A, P, Q, R>(
        p: *mut P,
        f: unsafe fn(A, *mut Q) -> R,
    ) -> impl Fn(A, isize) -> R {
        // SAFETY: Caller guarantees every `(a, o)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |a, o| unsafe { f(a, p.offset(o).cast()) }
    }
    #[inline]
    pub(crate) unsafe fn _c1b_a3<P, Q, A, B, C, R>(
        p: *const P,
        f: unsafe fn(*const Q, A, B, C) -> R,
    ) -> impl Fn(isize, A, B, C) -> R {
        // SAFETY: Caller guarantees every `(o, a, b, c)` satisfies `f`'s pointer, alignment, and target-feature preconditions.
        move |o, a, b, c| unsafe { f(p.byte_offset(o).cast(), a, b, c) }
    }
    #[inline]
    pub(crate) unsafe fn _w_sel<T: Copy>(ps: [*mut T; 2]) -> impl Fn((bool, isize), T) {
        // SAFETY: Caller guarantees every `(s, o)` selects a writable, aligned element of `ps[s as usize]`.
        move |(s, o), v| unsafe { *ps[s as usize].offset(o) = v }
    }
    #[inline]
    pub(crate) unsafe fn _wru_sel<P, T: Copy>(ps: [*mut P; 2]) -> impl Fn((bool, isize), T) {
        // SAFETY: Caller guarantees every `(s, o)` selects a writable region of `ps[s as usize]` for `T`.
        move |(s, o), v| unsafe {
            core::ptr::write_unaligned(ps[s as usize].offset(o).cast::<T>(), v)
        }
    }
    #[inline]
    pub(crate) unsafe fn _rdu_sel3<P, T: Copy>(ps: [*const P; 3]) -> impl Fn((u8, isize)) -> T {
        // SAFETY: Caller guarantees every `(t, o)` selects a readable region of `ps[t as usize]` for `T`.
        move |(t, o)| unsafe { core::ptr::read_unaligned(ps[t as usize].offset(o).cast::<T>()) }
    }
    #[inline]
    pub(crate) unsafe fn _tx3_sel<P, A>(
        ps: [*mut P; 2],
    ) -> impl Fn(Option<unsafe fn(*const P, *mut P, A)>, (bool, isize), (bool, isize), A) {
        // SAFETY: Caller guarantees `f` is `Some` and the selected pointers satisfy `f`'s preconditions.
        move |f, (a, x), (b, y), c| unsafe {
            f.unwrap()(ps[a as usize].offset(x), ps[b as usize].offset(y), c)
        }
    }
}

// From aom_dsp/intrapred_common.h.
const SMOOTH_WEIGHT_LOG2_SCALE: i32 = 8;

// Weights are quadratic from '1' to '1 / block_size', scaled by
// 2^SMOOTH_WEIGHT_LOG2_SCALE.
// Note these arrays are aligned to ensure NEON loads using a cast to uint32_t*
// have sufficient alignment. Using 8 preserves the potential for an alignment
// hint in load_weight_w8(). For that case, this could be increased to 16 to
// allow an aligned load in x86.
static smooth_weights: Aligned8Table<[u8; 124]> = Aligned8Table([
    255, 149, 85, 64, 255, 197, 146, 105, 73, 50, 37, 32, 255, 225, 196, 170, 145, 123, 102, 84,
    68, 54, 43, 33, 26, 20, 17, 16, 255, 240, 225, 210, 196, 182, 169, 157, 145, 133, 122, 111,
    101, 92, 83, 74, 66, 59, 52, 45, 39, 34, 29, 25, 21, 17, 14, 12, 10, 9, 8, 8, 255, 248, 240,
    233, 225, 218, 210, 203, 196, 189, 182, 176, 169, 163, 156, 150, 144, 138, 133, 127, 121, 116,
    111, 106, 101, 96, 91, 86, 82, 77, 73, 69, 65, 61, 57, 54, 50, 47, 44, 41, 38, 35, 32, 29, 27,
    25, 22, 20, 18, 16, 15, 13, 12, 10, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4,
]);

// bs = 4
// bs = 8
// bs = 16
// bs = 32
// bs = 64
static smooth_weights_u16: Aligned8Table<[u16; 124]> = Aligned8Table([
    255, 149, 85, 64, 255, 197, 146, 105, 73, 50, 37, 32, 255, 225, 196, 170, 145, 123, 102, 84,
    68, 54, 43, 33, 26, 20, 17, 16, 255, 240, 225, 210, 196, 182, 169, 157, 145, 133, 122, 111,
    101, 92, 83, 74, 66, 59, 52, 45, 39, 34, 29, 25, 21, 17, 14, 12, 10, 9, 8, 8, 255, 248, 240,
    233, 225, 218, 210, 203, 196, 189, 182, 176, 169, 163, 156, 150, 144, 138, 133, 127, 121, 116,
    111, 106, 101, 96, 91, 86, 82, 77, 73, 69, 65, 61, 57, 54, 50, 47, 44, 41, 38, 35, 32, 29, 27,
    25, 22, 20, 18, 16, 15, 13, 12, 10, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4,
]);

// block dimension = 4
// block dimension = 8
// block dimension = 16
// block dimension = 32
// block dimension = 64
// AOM_AOM_DSP_INTRAPRED_COMMON_H_

#[repr(C, align(8))]
struct Aligned8Table<T>(T);

// ---------------------------------------------------------------------------
// The 8-bit predictors of aom_dsp/x86/intrapred_avx2.c.

#[inline]
#[target_feature(enable = "avx2")]
fn dc_sum_64_body(_op0: impl Fn(isize) -> __m256i) -> __m256i {
    let x0: __m256i = _op0(0_isize);
    let x1: __m256i = _op0(32_isize);
    let zero: __m256i = _mm256_setzero_si256();
    let mut y0: __m256i = _mm256_sad_epu8(x0, zero);
    let mut y1: __m256i = _mm256_sad_epu8(x1, zero);
    y0 = _mm256_add_epi64(y0, y1);
    let mut u0: __m256i = _mm256_permute2x128_si256::<1>(y0, y0);
    y0 = _mm256_add_epi64(u0, y0);
    u0 = _mm256_unpackhi_epi64(y0, y0);
    return _mm256_add_epi16(y0, u0);
}

#[inline]
#[target_feature(enable = "avx2")]
fn dc_sum_32_body(_op0: impl Fn(isize) -> __m256i) -> __m256i {
    let x: __m256i = _op0(0_isize);
    let zero: __m256i = _mm256_setzero_si256();
    let mut y: __m256i = _mm256_sad_epu8(x, zero);
    let mut u: __m256i = _mm256_permute2x128_si256::<1>(y, y);
    y = _mm256_add_epi64(u, y);
    u = _mm256_unpackhi_epi64(y, y);
    return _mm256_add_epi16(y, u);
}

#[inline]
#[target_feature(enable = "avx2")]
fn row_store_32xh_ref_body(
    (r, height, stride): (__m256i, i32, isize),
    mut _op0: impl FnMut(isize, __m256i),
) {
    let mut dst: isize = 0;
    for i in 0..height {
        _op0(dst, r);
        dst = dst + (stride);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn row_store_32xh_ref(r: __m256i, height: i32, mut dst: *mut u8, stride: isize) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`) are valid for the region and alignment accessed by `row_store_32xh_ref`.
    row_store_32xh_ref_body((r, height, stride), _wru(dst));
}

#[inline]
#[target_feature(enable = "avx2")]
fn row_store_32x2xh_ref_body(
    (r0, r1, height, stride): (__m256i, __m256i, i32, isize),
    mut _op0: impl FnMut(isize, __m256i),
) {
    let mut dst: isize = 0;
    for i in 0..height {
        _op0(dst, r0);
        _op0(dst + 32_isize, r1);
        dst = dst + (stride);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn row_store_64xh_ref_body(
    (r, height, stride): (__m256i, i32, isize),
    mut _op0: impl FnMut(isize, __m256i),
) {
    let mut dst: isize = 0;
    for i in 0..height {
        _op0(dst, r);
        _op0(dst + 32_isize, r);
        dst = dst + (stride);
    }
}

//
//
//
//
//
//
//
//
// CONFIG_AV1_HIGHBITDEPTH
#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_32x32_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m256i,
    _op2: impl Fn(isize, __m256i),
) {
    let sum_above: __m256i = dc_sum_32_body(|_r0| _op0(0, _r0));
    let mut sum_left: __m256i = dc_sum_32_body(|_r0| _op0(1, _r0));
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum_left = _mm256_add_epi16(sum_left, thirtytwo);
    sum_left = _mm256_srai_epi16::<{ 6 }>(sum_left);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum_left, zero);
    row_store_32xh_ref_body((row, 32, stride), &_op2);
}

macro_rules! _w_intrapred_avx2_0 {
    ($name:ident, $a0:ident, $a1:ident) => {
        #[target_feature(enable = "avx2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            $a0(stride, $a1([above, left]), _wru(dst));
        }
    };
}
_w_intrapred_avx2_0!(
    aom_dc_predictor_32x32_avx2,
    aom_dc_predictor_32x32_avx2_body,
    _rdu_n
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_32x32_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_32_body(&_op0);
    let _ = 0_isize;
    let sixteen: __m256i = _mm256_set1_epi16(16);
    sum = _mm256_add_epi16(sum, sixteen);
    sum = _mm256_srai_epi16::<{ 5 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_32xh_ref_body((row, 32, stride), &_op1);
}

macro_rules! _w_intrapred_avx2_1 {
    ($name:ident, $a0:ident) => {
        #[target_feature(enable = "avx2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            $a0(stride, _rdu(above), _wru(dst));
        }
    };
}
_w_intrapred_avx2_1!(
    aom_dc_top_predictor_32x32_avx2,
    aom_dc_top_predictor_32x32_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_left_predictor_32x32_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_32_body(&_op0);
    let _ = 0_isize;
    let sixteen: __m256i = _mm256_set1_epi16(16);
    sum = _mm256_add_epi16(sum, sixteen);
    sum = _mm256_srai_epi16::<{ 5 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_32xh_ref_body((row, 32, stride), &_op1);
}

macro_rules! _w_intrapred_avx2_2 {
    ($name:ident, $a0:ident, $a1:ident) => {
        #[target_feature(enable = "avx2")]
        pub unsafe extern "C-unwind" fn $name(
            mut dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            $a0(stride, $a1(left), _wru(dst));
        }
    };
}
_w_intrapred_avx2_2!(
    aom_dc_left_predictor_32x32_avx2,
    aom_dc_left_predictor_32x32_avx2_body,
    _rdu
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_128_predictor_32x32_avx2_body(stride: isize, _op0: impl Fn(isize, __m256i)) {
    let _ = 0_isize;
    let _ = 0_isize;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_32xh_ref_body((row, 32, stride), &_op0);
}

macro_rules! _w_intrapred_avx2_3 {
    ($name:ident, $a0:ident) => {
        #[target_feature(enable = "avx2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            $a0(stride, _wru(dst));
        }
    };
}
_w_intrapred_avx2_3!(
    aom_dc_128_predictor_32x32_avx2,
    aom_dc_128_predictor_32x32_avx2_body
);

macro_rules! _w_intrapred_avx2_4 {
    ($name:ident, $a0:literal) => {
        #[target_feature(enable = "avx2")]
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            let row: __m256i = _mm256_loadu_si256(above as *const __m256i);
            let _ = left;
            row_store_32xh_ref(row, $a0, dst, stride);
        }
    };
}
_w_intrapred_avx2_4!(aom_v_predictor_32x32_avx2, 32);

// There are 32 rows togeter. This function does line:
// 0,1,2,3, and 16,17,18,19. The next call would do
// 4,5,6,7, and 20,21,22,23. So 4 times of calling
// would finish 32 rows.
#[inline]
#[target_feature(enable = "avx2")]
fn h_predictor_32x8line_ref_body(
    (row, stride): (__m256i, isize),
    mut _op0: impl FnMut(isize, __m256i),
) {
    let mut dst: isize = 0;
    let mut t: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let mut m: __m256i = _mm256_setzero_si256();
    let inc: __m256i = _mm256_set1_epi8(4);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 4 {
            t[i as usize] = _mm256_shuffle_epi8(row, m);
            let mut r0: __m256i = _mm256_permute2x128_si256::<0>(t[i as usize], t[i as usize]);
            let mut r1: __m256i = _mm256_permute2x128_si256::<0x11>(t[i as usize], t[i as usize]);
            _op0(dst, r0);
            _op0(dst + (stride << 4), r1);
            dst = dst + (stride);
            m = _mm256_add_epi8(m, inc);
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_h_predictor_32x32_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut dst: isize = 0;
    let _ = 0_isize;
    let left_col: __m256i = _op0(0_isize);
    let mut u: __m256i = _mm256_unpacklo_epi8(left_col, left_col);
    let mut v: __m256i = _mm256_unpacklo_epi8(u, u);
    h_predictor_32x8line_ref_body((v, stride), |o, v| _op1((dst) + o, v));
    dst = dst + (stride << 2);
    v = _mm256_unpackhi_epi8(u, u);
    h_predictor_32x8line_ref_body((v, stride), |o, v| _op1((dst) + o, v));
    dst = dst + (stride << 2);
    u = _mm256_unpackhi_epi8(left_col, left_col);
    v = _mm256_unpacklo_epi8(u, u);
    h_predictor_32x8line_ref_body((v, stride), |o, v| _op1((dst) + o, v));
    dst = dst + (stride << 2);
    v = _mm256_unpackhi_epi8(u, u);
    h_predictor_32x8line_ref_body((v, stride), |o, v| _op1((dst) + o, v));
}

_w_intrapred_avx2_2!(
    aom_h_predictor_32x32_avx2,
    aom_h_predictor_32x32_avx2_body,
    _rdu
);

// -----------------------------------------------------------------------------
// Rectangle
#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_32x16_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op2: impl Fn(isize, __m256i),
) {
    let top_sum: __m128i =
        crate::simd::aom_dsp__x86__intrapred_x86::dc_sum_32_sse2_body(|_r0| _op0(0, _r0));
    let mut left_sum: __m128i =
        crate::simd::aom_dsp__x86__intrapred_x86::dc_sum_16_sse2_body(|_r0| _op0(1, _r0));
    left_sum = _mm_add_epi16(top_sum, left_sum);
    let mut sum: u16 = _mm_cvtsi128_si32(left_sum) as u16;
    sum += 24;
    sum /= 48;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    row_store_32xh_ref_body((row, 16, stride), &_op2);
}

_w_intrapred_avx2_0!(
    aom_dc_predictor_32x16_avx2,
    aom_dc_predictor_32x16_avx2_body,
    _rda_n
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_32x64_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m256i,
    _op2: impl Fn(isize, __m256i),
) {
    let sum_above: __m256i = dc_sum_32_body(|_r0| _op0(0, _r0));
    let mut sum_left: __m256i = dc_sum_64_body(|_r0| _op0(1, _r0));
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let mut sum: u16 = _mm_cvtsi128_si32(_mm256_castsi256_si128(sum_left)) as u16;
    sum += 48;
    sum /= 96;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    row_store_32xh_ref_body((row, 64, stride), &_op2);
}

_w_intrapred_avx2_0!(
    aom_dc_predictor_32x64_avx2,
    aom_dc_predictor_32x64_avx2_body,
    _rdu_n
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_64x64_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m256i,
    _op2: impl Fn(isize, __m256i),
) {
    let sum_above: __m256i = dc_sum_64_body(|_r0| _op0(0, _r0));
    let mut sum_left: __m256i = dc_sum_64_body(|_r0| _op0(1, _r0));
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let mut sum: u16 = _mm_cvtsi128_si32(_mm256_castsi256_si128(sum_left)) as u16;
    sum += 64;
    sum /= 128;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    row_store_64xh_ref_body((row, 64, stride), &_op2);
}

_w_intrapred_avx2_0!(
    aom_dc_predictor_64x64_avx2,
    aom_dc_predictor_64x64_avx2_body,
    _rdu_n
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_64x32_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m256i,
    _op2: impl Fn(isize, __m256i),
) {
    let sum_above: __m256i = dc_sum_64_body(|_r0| _op0(0, _r0));
    let mut sum_left: __m256i = dc_sum_32_body(|_r0| _op0(1, _r0));
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let mut sum: u16 = _mm_cvtsi128_si32(_mm256_castsi256_si128(sum_left)) as u16;
    sum += 48;
    sum /= 96;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    row_store_64xh_ref_body((row, 32, stride), &_op2);
}

_w_intrapred_avx2_0!(
    aom_dc_predictor_64x32_avx2,
    aom_dc_predictor_64x32_avx2_body,
    _rdu_n
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_64x16_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m256i),
) {
    let sum_above: __m256i = dc_sum_64_body(&_op0);
    let mut sum_left: __m256i = _mm256_castsi128_si256(
        crate::simd::aom_dsp__x86__intrapred_x86::dc_sum_16_sse2_body(&_op1),
    );
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let mut sum: u16 = _mm_cvtsi128_si32(_mm256_castsi256_si128(sum_left)) as u16;
    sum += 40;
    sum /= 80;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    row_store_64xh_ref_body((row, 16, stride), &_op2);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_predictor_64x16_avx2`.
    aom_dc_predictor_64x16_avx2_body(stride, _rdu(above), _rda(left), _wru(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_32x16_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_32_body(&_op0);
    let _ = 0_isize;
    let sixteen: __m256i = _mm256_set1_epi16(16);
    sum = _mm256_add_epi16(sum, sixteen);
    sum = _mm256_srai_epi16::<{ 5 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_32xh_ref_body((row, 16, stride), &_op1);
}

_w_intrapred_avx2_1!(
    aom_dc_top_predictor_32x16_avx2,
    aom_dc_top_predictor_32x16_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_32x64_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_32_body(&_op0);
    let _ = 0_isize;
    let sixteen: __m256i = _mm256_set1_epi16(16);
    sum = _mm256_add_epi16(sum, sixteen);
    sum = _mm256_srai_epi16::<{ 5 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_32xh_ref_body((row, 64, stride), &_op1);
}

_w_intrapred_avx2_1!(
    aom_dc_top_predictor_32x64_avx2,
    aom_dc_top_predictor_32x64_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_64x64_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_64_body(&_op0);
    let _ = 0_isize;
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum = _mm256_add_epi16(sum, thirtytwo);
    sum = _mm256_srai_epi16::<{ 6 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_64xh_ref_body((row, 64, stride), &_op1);
}

_w_intrapred_avx2_1!(
    aom_dc_top_predictor_64x64_avx2,
    aom_dc_top_predictor_64x64_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_64x32_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_64_body(&_op0);
    let _ = 0_isize;
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum = _mm256_add_epi16(sum, thirtytwo);
    sum = _mm256_srai_epi16::<{ 6 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_64xh_ref_body((row, 32, stride), &_op1);
}

_w_intrapred_avx2_1!(
    aom_dc_top_predictor_64x32_avx2,
    aom_dc_top_predictor_64x32_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_64x16_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_64_body(&_op0);
    let _ = 0_isize;
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum = _mm256_add_epi16(sum, thirtytwo);
    sum = _mm256_srai_epi16::<{ 6 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_64xh_ref_body((row, 16, stride), &_op1);
}

_w_intrapred_avx2_1!(
    aom_dc_top_predictor_64x16_avx2,
    aom_dc_top_predictor_64x16_avx2_body
);

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_left_predictor_32x16_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m128i = crate::simd::aom_dsp__x86__intrapred_x86::dc_sum_16_sse2_body(&_op0);
    let _ = 0_isize;
    let eight: __m128i = _mm_set1_epi16(8);
    sum = _mm_add_epi16(sum, eight);
    sum = _mm_srai_epi16::<{ 4 }>(sum);
    let zero: __m128i = _mm_setzero_si128();
    let r: __m128i = _mm_shuffle_epi8(sum, zero);
    let row: __m256i = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(r), r);
    row_store_32xh_ref_body((row, 16, stride), &_op1);
}

_w_intrapred_avx2_2!(
    aom_dc_left_predictor_32x16_avx2,
    aom_dc_left_predictor_32x16_avx2_body,
    _rda
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_left_predictor_32x64_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_64_body(&_op0);
    let _ = 0_isize;
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum = _mm256_add_epi16(sum, thirtytwo);
    sum = _mm256_srai_epi16::<{ 6 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_32xh_ref_body((row, 64, stride), &_op1);
}

_w_intrapred_avx2_2!(
    aom_dc_left_predictor_32x64_avx2,
    aom_dc_left_predictor_32x64_avx2_body,
    _rdu
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_left_predictor_64x64_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_64_body(&_op0);
    let _ = 0_isize;
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum = _mm256_add_epi16(sum, thirtytwo);
    sum = _mm256_srai_epi16::<{ 6 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_64xh_ref_body((row, 64, stride), &_op1);
}

_w_intrapred_avx2_2!(
    aom_dc_left_predictor_64x64_avx2,
    aom_dc_left_predictor_64x64_avx2_body,
    _rdu
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_left_predictor_64x32_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m256i = dc_sum_32_body(&_op0);
    let _ = 0_isize;
    let sixteen: __m256i = _mm256_set1_epi16(16);
    sum = _mm256_add_epi16(sum, sixteen);
    sum = _mm256_srai_epi16::<{ 5 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    row_store_64xh_ref_body((row, 32, stride), &_op1);
}

_w_intrapred_avx2_2!(
    aom_dc_left_predictor_64x32_avx2,
    aom_dc_left_predictor_64x32_avx2_body,
    _rdu
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_left_predictor_64x16_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut sum: __m128i = crate::simd::aom_dsp__x86__intrapred_x86::dc_sum_16_sse2_body(&_op0);
    let _ = 0_isize;
    let eight: __m128i = _mm_set1_epi16(8);
    sum = _mm_add_epi16(sum, eight);
    sum = _mm_srai_epi16::<{ 4 }>(sum);
    let zero: __m128i = _mm_setzero_si128();
    let r: __m128i = _mm_shuffle_epi8(sum, zero);
    let row: __m256i = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(r), r);
    row_store_64xh_ref_body((row, 16, stride), &_op1);
}

_w_intrapred_avx2_2!(
    aom_dc_left_predictor_64x16_avx2,
    aom_dc_left_predictor_64x16_avx2_body,
    _rda
);

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_128_predictor_32x16_avx2_body(stride: isize, _op0: impl Fn(isize, __m256i)) {
    let _ = 0_isize;
    let _ = 0_isize;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_32xh_ref_body((row, 16, stride), &_op0);
}

_w_intrapred_avx2_3!(
    aom_dc_128_predictor_32x16_avx2,
    aom_dc_128_predictor_32x16_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_128_predictor_32x64_avx2_body(stride: isize, _op0: impl Fn(isize, __m256i)) {
    let _ = 0_isize;
    let _ = 0_isize;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_32xh_ref_body((row, 64, stride), &_op0);
}

_w_intrapred_avx2_3!(
    aom_dc_128_predictor_32x64_avx2,
    aom_dc_128_predictor_32x64_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_128_predictor_64x64_avx2_body(stride: isize, _op0: impl Fn(isize, __m256i)) {
    let _ = 0_isize;
    let _ = 0_isize;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_64xh_ref_body((row, 64, stride), &_op0);
}

_w_intrapred_avx2_3!(
    aom_dc_128_predictor_64x64_avx2,
    aom_dc_128_predictor_64x64_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_128_predictor_64x32_avx2_body(stride: isize, _op0: impl Fn(isize, __m256i)) {
    let _ = 0_isize;
    let _ = 0_isize;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_64xh_ref_body((row, 32, stride), &_op0);
}

_w_intrapred_avx2_3!(
    aom_dc_128_predictor_64x32_avx2,
    aom_dc_128_predictor_64x32_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_128_predictor_64x16_avx2_body(stride: isize, _op0: impl Fn(isize, __m256i)) {
    let _ = 0_isize;
    let _ = 0_isize;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_64xh_ref_body((row, 16, stride), &_op0);
}

_w_intrapred_avx2_3!(
    aom_dc_128_predictor_64x16_avx2,
    aom_dc_128_predictor_64x16_avx2_body
);

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
_w_intrapred_avx2_4!(aom_v_predictor_32x16_avx2, 16);

_w_intrapred_avx2_4!(aom_v_predictor_32x64_avx2, 64);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_v_predictor_64x64_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let row0: __m256i = _op0(0_isize);
    let row1: __m256i = _op0(32_isize);
    let _ = 0_isize;
    row_store_32x2xh_ref_body((row0, row1, 64, stride), &_op1);
}

_w_intrapred_avx2_1!(aom_v_predictor_64x64_avx2, aom_v_predictor_64x64_avx2_body);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_v_predictor_64x32_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let row0: __m256i = _op0(0_isize);
    let row1: __m256i = _op0(32_isize);
    let _ = 0_isize;
    row_store_32x2xh_ref_body((row0, row1, 32, stride), &_op1);
}

_w_intrapred_avx2_1!(aom_v_predictor_64x32_avx2, aom_v_predictor_64x32_avx2_body);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_v_predictor_64x16_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let row0: __m256i = _op0(0_isize);
    let row1: __m256i = _op0(32_isize);
    let _ = 0_isize;
    row_store_32x2xh_ref_body((row0, row1, 16, stride), &_op1);
}

_w_intrapred_avx2_1!(aom_v_predictor_64x16_avx2, aom_v_predictor_64x16_avx2_body);

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// -----------------------------------------------------------------------------
// PAETH_PRED
// Return 16 16-bit pixels in one row (__m256i)
#[inline]
#[target_feature(enable = "avx2")]
fn paeth_pred_core(left: __m256i, top: __m256i, topleft: __m256i) -> __m256i {
    let base: __m256i = _mm256_sub_epi16(_mm256_add_epi16(top, left), topleft);
    let mut pl: __m256i = _mm256_abs_epi16(_mm256_sub_epi16(base, left));
    let mut pt: __m256i = _mm256_abs_epi16(_mm256_sub_epi16(base, top));
    let mut ptl: __m256i = _mm256_abs_epi16(_mm256_sub_epi16(base, topleft));
    let mut mask1: __m256i = _mm256_cmpgt_epi16(pl, pt);
    mask1 = _mm256_or_si256(mask1, _mm256_cmpgt_epi16(pl, ptl));
    let mut mask2: __m256i = _mm256_cmpgt_epi16(pt, ptl);
    pl = _mm256_andnot_si256(mask1, left);
    ptl = _mm256_and_si256(mask2, topleft);
    pt = _mm256_andnot_si256(mask2, top);
    pt = _mm256_or_si256(pt, ptl);
    pt = _mm256_and_si256(mask1, pt);
    return _mm256_or_si256(pt, pl);
}

// Return 16 8-bit pixels in one row (__m128i)
#[inline]
#[target_feature(enable = "avx2")]
fn paeth_16x1_pred_core(left: __m256i, top: __m256i, topleft: __m256i) -> __m128i {
    let p0: __m256i = paeth_pred_core(left, top, topleft);
    let p1: __m256i = _mm256_permute4x64_epi64::<0xe>(p0);
    let p: __m256i = _mm256_packus_epi16(p0, p1);
    return _mm256_castsi256_si128(p);
}

#[inline]
#[target_feature(enable = "avx2")]
fn get_top_vector_body(_op0: impl Fn(isize) -> __m128i) -> __m256i {
    let x: __m128i = _op0(0_isize);
    let zero: __m128i = _mm_setzero_si128();
    let t0: __m128i = _mm_unpacklo_epi8(x, zero);
    let t1: __m128i = _mm_unpackhi_epi8(x, zero);
    return _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(t0), t1);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_16x8_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> u8,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let mut x: __m128i = _mm_cvtsi64_si128(_op0(0_isize));
    let l: __m256i = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(x), x);
    let tl16: __m256i = _mm256_set1_epi16(_op1(-1_isize) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector_body(&_op2);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 8 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x8_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x8_avx2`.
    aom_paeth_predictor_16x8_avx2_body(stride, _rdu(left), _rd(above), _rda(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "avx2")]
fn get_left_vector_body(_op0: impl Fn(isize) -> __m128i) -> __m256i {
    let x: __m128i = _op0(0_isize);
    return _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(x), x);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_16x16_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let l: __m256i = get_left_vector_body(|_r0| _op0(0, _r0));
    let tl16: __m256i = _mm256_set1_epi16(_op1(-1_isize) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector_body(|_r0| _op0(1, _r0));
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

macro_rules! _w_intrapred_avx2_5 {
    ($name:ident, $a0:ident, $a1:ident) => {
        #[target_feature(enable = "avx2")]
        pub unsafe extern "C-unwind" fn $name(
            mut dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            $a0(stride, _rda_n([left, above]), _rd(above), $a1(dst));
        }
    };
}
_w_intrapred_avx2_5!(
    aom_paeth_predictor_16x16_avx2,
    aom_paeth_predictor_16x16_avx2_body,
    _wra
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_16x32_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let mut l: __m256i = get_left_vector_body(|_r0| _op0(0, _r0));
    let tl16: __m256i = _mm256_set1_epi16(_op1(-1_isize) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector_body(|_r0| _op0(1, _r0));
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
    l = get_left_vector_body(|o| _op0(0, (16_isize) + o));
    rep = _mm256_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

_w_intrapred_avx2_5!(
    aom_paeth_predictor_16x32_avx2,
    aom_paeth_predictor_16x32_avx2_body,
    _wra
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_16x64_avx2_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(usize, isize) -> __m128i,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let tl16: __m256i = _mm256_set1_epi16(_op0(-1_isize) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector_body(|_r0| _op1(0, _r0));
    for j in 0..4 {
        let l: __m256i = get_left_vector_body(|o| _op1(1, ((j * 16) as isize) + o));
        let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
        for i in 0..16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x64_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x64_avx2`.
    aom_paeth_predictor_16x64_avx2_body(stride, _rd(above), _rda_n([above, left]), _wra(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// Return 32 8-bit pixels in one row (__m256i)
#[inline]
#[target_feature(enable = "avx2")]
fn paeth_32x1_pred_core(left: __m256i, top0: __m256i, top1: __m256i, topleft: __m256i) -> __m256i {
    let mut p0: __m256i = paeth_pred_core(left, top0, topleft);
    let mut p1: __m256i = _mm256_permute4x64_epi64::<0xe>(p0);
    let x0: __m256i = _mm256_packus_epi16(p0, p1);
    p0 = paeth_pred_core(left, top1, topleft);
    p1 = _mm256_permute4x64_epi64::<0xe>(p0);
    let x1: __m256i = _mm256_packus_epi16(p0, p1);
    return _mm256_permute2x128_si256::<0x20>(x0, x1);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_32x16_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m256i),
) {
    let mut dst: isize = 0;
    let l: __m256i = get_left_vector_body(|_r0| _op0(0, _r0));
    let t0: __m256i = get_top_vector_body(|_r0| _op0(1, _r0));
    let t1: __m256i = get_top_vector_body(|o| _op0(1, (16_isize) + o));
    let tl: __m256i = _mm256_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let r: __m256i = paeth_32x1_pred_core(l16, t0, t1, tl);
            _op3(dst, r);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

_w_intrapred_avx2_5!(
    aom_paeth_predictor_32x16_avx2,
    aom_paeth_predictor_32x16_avx2_body,
    _wru
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_32x32_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let mut l: __m256i = get_left_vector_body(|_r0| _op0(0, _r0));
    let t0: __m256i = get_top_vector_body(|_r0| _op0(1, _r0));
    let t1: __m256i = get_top_vector_body(|o| _op0(1, (16_isize) + o));
    let tl: __m256i = _mm256_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
            let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
            _op3(dst, r0);
            _op3(dst + 16_isize, r1);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
    l = get_left_vector_body(|o| _op0(0, (16_isize) + o));
    rep = _mm256_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
            let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
            _op3(dst, r0);
            _op3(dst + 16_isize, r1);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

_w_intrapred_avx2_5!(
    aom_paeth_predictor_32x32_avx2,
    aom_paeth_predictor_32x32_avx2_body,
    _wra
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_32x64_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let t0: __m256i = get_top_vector_body(|_r0| _op0(0, _r0));
    let t1: __m256i = get_top_vector_body(|o| _op0(0, (16_isize) + o));
    let tl: __m256i = _mm256_set1_epi16(_op1(-1_isize) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 4 {
            let l: __m256i = get_left_vector_body(|o| _op0(1, ((j * 16) as isize) + o));
            let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    let l16: __m256i = _mm256_shuffle_epi8(l, rep);
                    let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
                    let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
                    _op3(dst, r0);
                    _op3(dst + 16_isize, r1);
                    dst = dst + (stride);
                    rep = _mm256_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

macro_rules! _w_intrapred_avx2_6 {
    ($name:ident, $a0:ident) => {
        #[target_feature(enable = "avx2")]
        pub unsafe extern "C-unwind" fn $name(
            mut dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            $a0(stride, _rda_n([above, left]), _rd(above), _wra(dst));
        }
    };
}
_w_intrapred_avx2_6!(
    aom_paeth_predictor_32x64_avx2,
    aom_paeth_predictor_32x64_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_64x32_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let t0: __m256i = get_top_vector_body(|_r0| _op0(0, _r0));
    let t1: __m256i = get_top_vector_body(|o| _op0(0, (16_isize) + o));
    let t2: __m256i = get_top_vector_body(|o| _op0(0, (32_isize) + o));
    let t3: __m256i = get_top_vector_body(|o| _op0(0, (48_isize) + o));
    let tl: __m256i = _mm256_set1_epi16(_op1(-1_isize) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 2 {
            let l: __m256i = get_left_vector_body(|o| _op0(1, ((j * 16) as isize) + o));
            let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    let l16: __m256i = _mm256_shuffle_epi8(l, rep);
                    let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
                    let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
                    let r2: __m128i = paeth_16x1_pred_core(l16, t2, tl);
                    let r3: __m128i = paeth_16x1_pred_core(l16, t3, tl);
                    _op3(dst, r0);
                    _op3(dst + 16_isize, r1);
                    _op3(dst + 32_isize, r2);
                    _op3(dst + 48_isize, r3);
                    dst = dst + (stride);
                    rep = _mm256_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

_w_intrapred_avx2_6!(
    aom_paeth_predictor_64x32_avx2,
    aom_paeth_predictor_64x32_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_64x64_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let t0: __m256i = get_top_vector_body(|_r0| _op0(0, _r0));
    let t1: __m256i = get_top_vector_body(|o| _op0(0, (16_isize) + o));
    let t2: __m256i = get_top_vector_body(|o| _op0(0, (32_isize) + o));
    let t3: __m256i = get_top_vector_body(|o| _op0(0, (48_isize) + o));
    let tl: __m256i = _mm256_set1_epi16(_op1(-1_isize) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 4 {
            let l: __m256i = get_left_vector_body(|o| _op0(1, ((j * 16) as isize) + o));
            let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    let l16: __m256i = _mm256_shuffle_epi8(l, rep);
                    let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
                    let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
                    let r2: __m128i = paeth_16x1_pred_core(l16, t2, tl);
                    let r3: __m128i = paeth_16x1_pred_core(l16, t3, tl);
                    _op3(dst, r0);
                    _op3(dst + 16_isize, r1);
                    _op3(dst + 32_isize, r2);
                    _op3(dst + 48_isize, r3);
                    dst = dst + (stride);
                    rep = _mm256_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

_w_intrapred_avx2_6!(
    aom_paeth_predictor_64x64_avx2,
    aom_paeth_predictor_64x64_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_64x16_avx2_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let t0: __m256i = get_top_vector_body(|_r0| _op0(0, _r0));
    let t1: __m256i = get_top_vector_body(|o| _op0(0, (16_isize) + o));
    let t2: __m256i = get_top_vector_body(|o| _op0(0, (32_isize) + o));
    let t3: __m256i = get_top_vector_body(|o| _op0(0, (48_isize) + o));
    let tl: __m256i = _mm256_set1_epi16(_op1(-1_isize) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let l: __m256i = get_left_vector_body(|_r0| _op0(1, _r0));
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
            let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
            let r2: __m128i = paeth_16x1_pred_core(l16, t2, tl);
            let r3: __m128i = paeth_16x1_pred_core(l16, t3, tl);
            _op3(dst, r0);
            _op3(dst + 16_isize, r1);
            _op3(dst + 32_isize, r2);
            _op3(dst + 48_isize, r3);
            dst = dst + (stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

_w_intrapred_avx2_6!(
    aom_paeth_predictor_64x16_avx2,
    aom_paeth_predictor_64x16_avx2_body
);

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// CONFIG_AV1_HIGHBITDEPTH
// Low bit depth functions
static BaseMask: Aligned32<[[u8; 32]; 33]> = Aligned32([
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0,
    ],
    [
        0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0,
    ],
    [
        0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0,
        0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0,
    ],
    [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff,
    ],
]);

// clang-format on
#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_HxW_internal_avx2_body(
    (H, W, upsample_above, dx): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> u8,
    mut _op1: impl FnMut(isize, __m128i),
    _op2: impl Fn(isize) -> __m128i,
) {
    let frac_bits: i32 = 6 - upsample_above;
    let max_base_x: i32 = (W + H - 1) << upsample_above;
    debug_assert!(dx > 0);
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m256i;
    let mut a1: __m256i;
    let mut a32: __m256i;
    let mut a16: __m256i;
    let mut diff: __m256i;
    let mut c3f: __m256i;
    let mut a_mbase_x: __m128i;
    a16 = _mm256_set1_epi16(16);
    a_mbase_x = _mm_set1_epi8(_op0(max_base_x as isize) as i8);
    c3f = _mm256_set1_epi16(0x3f);
    let mut x: i32 = dx;
    for r in 0..W {
        let mut b: __m256i;
        let mut res: __m256i;
        let mut shift: __m256i;
        let mut res1: __m128i;
        let mut a0_128: __m128i;
        let mut a1_128: __m128i;
        let mut base: i32 = x >> frac_bits;
        let mut base_max_diff: i32 = (max_base_x - base) >> upsample_above;
        if base_max_diff <= 0 {
            for i in r..W {
                _op1(i as isize, a_mbase_x);
            } // save 4 values
            return;
        }
        if base_max_diff > H {
            base_max_diff = H;
        }
        a0_128 = _op2(base as isize);
        a1_128 = _op2((base as isize) + 1_isize);
        if upsample_above != 0 {
            a0_128 = _mm_shuffle_epi8(a0_128, {
                let _a = &EvenOddMaskx.0[0];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            });
            a1_128 = _mm_srli_si128::<8>(a0_128);
            shift = _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(
                _mm256_sll_epi16(
                    _mm256_set1_epi16(x as i16),
                    _mm_cvtsi32_si128(upsample_above),
                ),
                c3f,
            ));
        } else {
            shift = _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        }
        a0 = _mm256_cvtepu8_epi16(a0_128);
        a1 = _mm256_cvtepu8_epi16(a1_128);
        diff = _mm256_sub_epi16(a1, a0); // a[x+1] - a[x]
        a32 = _mm256_slli_epi16::<{ 5 }>(a0); // a[x] * 32
        a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
        b = _mm256_mullo_epi16(diff, shift);
        res = _mm256_add_epi16(a32, b);
        res = _mm256_srli_epi16::<{ 5 }>(res);
        res = _mm256_packus_epi16(
            res,
            _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(res)),
        ); // goto 8 bit
        res1 = _mm256_castsi256_si128(res); // 16 8bit values
        _op1(
            r as isize,
            _mm_blendv_epi8(a_mbase_x, res1, {
                let _a = &BaseMask.0[base_max_diff as usize];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            }),
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_4xN_avx2_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i32),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2_body(
        (4, N, upsample_above, dx),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in 0..N {
        _op2(stride * i as isize, _mm_cvtsi128_si32(dstvec[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_8xN_avx2_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i64),
) {
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    dr_prediction_z1_HxW_internal_avx2_body(
        (8, N, upsample_above, dx),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in 0..N {
        _op2(stride * i as isize, _mm_cvtsi128_si64(dstvec[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_16xN_avx2_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m128i; 64] = [_mm_setzero_si128(); 64];
    dr_prediction_z1_HxW_internal_avx2_body(
        (16, N, upsample_above, dx),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in 0..N {
        _op2(stride * i as isize, dstvec[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_32xN_internal_avx2_body(
    (N, upsample_above, dx): (i32, i32, i32),
    _op0: impl Fn(isize) -> u8,
    mut _op1: impl FnMut(isize, __m256i),
    _op2: impl Fn(isize) -> __m128i,
) {
    // here upsample_above is 0 by design of av1_use_intra_edge_upsample
    let _ = upsample_above;
    let frac_bits: i32 = 6;
    let max_base_x: i32 = 32 + N - 1;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m256i;
    let mut a1: __m256i;
    let mut a32: __m256i;
    let mut a16: __m256i;
    let mut a_mbase_x: __m256i;
    let mut diff: __m256i;
    let mut c3f: __m256i;
    a16 = _mm256_set1_epi16(16);
    a_mbase_x = _mm256_set1_epi8(_op0(max_base_x as isize) as i8);
    c3f = _mm256_set1_epi16(0x3f);
    let mut x: i32 = dx;
    for r in 0..N {
        let mut b: __m256i;
        let mut res: __m256i;
        let mut res16: [__m256i; 2] = [_mm256_setzero_si256(); 2];
        let mut a0_128: __m128i;
        let mut a1_128: __m128i;
        let mut base: i32 = x >> frac_bits;
        let mut base_max_diff: i32 = max_base_x - base;
        if base_max_diff <= 0 {
            for i in r..N {
                _op1(i as isize, a_mbase_x);
            } // save 32 values
            return;
        }
        if base_max_diff > 32 {
            base_max_diff = 32;
        }
        let mut shift: __m256i =
            _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        {
            let mut j: i32 = 0;
            let mut jj: i32 = 0;
            while j < 32 {
                let mut mdiff: i32 = base_max_diff - j;
                if mdiff <= 0 {
                    res16[jj as usize] = a_mbase_x;
                } else {
                    a0_128 = _op2((base as isize) + (j as isize));
                    a1_128 = _op2((base as isize) + (j as isize) + 1_isize);
                    a0 = _mm256_cvtepu8_epi16(a0_128);
                    a1 = _mm256_cvtepu8_epi16(a1_128);
                    diff = _mm256_sub_epi16(a1, a0); // a[x+1] - a[x]
                    a32 = _mm256_slli_epi16::<{ 5 }>(a0); // a[x] * 32
                    a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
                    b = _mm256_mullo_epi16(diff, shift);
                    res = _mm256_add_epi16(a32, b);
                    res = _mm256_srli_epi16::<{ 5 }>(res);
                    res16[jj as usize] = _mm256_packus_epi16(
                        res,
                        _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(res)),
                    );
                }
                j += 16;
                jj += 1;
            }
        } // 16 8bit values
        res16[1] = _mm256_inserti128_si256::<1>(res16[0], _mm256_castsi256_si128(res16[1])); // 32 8bit values
        _op1(
            r as isize,
            _mm256_blendv_epi8(a_mbase_x, res16[1], {
                let _a = &BaseMask.0[base_max_diff as usize];
                _mm256_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                    _a[16] as i8,
                    _a[17] as i8,
                    _a[18] as i8,
                    _a[19] as i8,
                    _a[20] as i8,
                    _a[21] as i8,
                    _a[22] as i8,
                    _a[23] as i8,
                    _a[24] as i8,
                    _a[25] as i8,
                    _a[26] as i8,
                    _a[27] as i8,
                    _a[28] as i8,
                    _a[29] as i8,
                    _a[30] as i8,
                    _a[31] as i8,
                )
            }),
        ); // 32 8bit values
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_32xN_avx2_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, __m256i),
) {
    let mut dstvec: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    dr_prediction_z1_32xN_internal_avx2_body(
        (N, upsample_above, dx),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in 0..N {
        _op2(stride * i as isize, dstvec[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z1_32xN_avx2(
    N: i32,
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_32xN_avx2`.
    dr_prediction_z1_32xN_avx2_body(
        (N, stride, upsample_above, dx),
        _rd(above),
        _rdu(above),
        _wru(dst),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_64xN_avx2_body(
    (N, stride, upsample_above, dx): (i32, isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    mut _op1: impl FnMut(isize, __m256i),
    mut _op2: impl FnMut(isize, __m128i),
    _op3: impl Fn(isize) -> __m128i,
) {
    let mut dst: isize = 0;
    // here upsample_above is 0 by design of av1_use_intra_edge_upsample
    let _ = upsample_above;
    let frac_bits: i32 = 6;
    let max_base_x: i32 = 64 + N - 1;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m256i;
    let mut a1: __m256i;
    let mut a32: __m256i;
    let mut a16: __m256i;
    let mut a_mbase_x: __m256i;
    let mut diff: __m256i;
    let mut c3f: __m256i;
    let mut max_base_x128: __m128i;
    let mut base_inc128: __m128i;
    let mut mask128: __m128i;
    a16 = _mm256_set1_epi16(16);
    a_mbase_x = _mm256_set1_epi8(_op0(max_base_x as isize) as i8);
    max_base_x128 = _mm_set1_epi8(max_base_x as i8);
    c3f = _mm256_set1_epi16(0x3f);
    let mut x: i32 = dx;
    {
        let mut r: i32 = 0;
        while r < N {
            let mut b: __m256i;
            let mut res: __m256i;
            let mut base: i32 = x >> frac_bits;
            if base >= max_base_x {
                for i in r..N {
                    _op1(dst, a_mbase_x); // save 32 values
                    _op1(dst + 32_isize, a_mbase_x);
                    dst = dst + (stride);
                }
                return;
            }
            let mut shift: __m256i =
                _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
            let mut a0_128: __m128i;
            let mut a1_128: __m128i;
            let mut res128: __m128i;
            for j in (0..64).step_by(16) {
                let mut mdif: i32 = max_base_x - (base + j);
                if mdif <= 0 {
                    _op2(dst + (j as isize), _mm256_castsi256_si128(a_mbase_x));
                } else {
                    a0_128 = _op3((base as isize) + (j as isize));
                    a1_128 = _op3((base as isize) + 1_isize + (j as isize));
                    a0 = _mm256_cvtepu8_epi16(a0_128);
                    a1 = _mm256_cvtepu8_epi16(a1_128);
                    diff = _mm256_sub_epi16(a1, a0); // a[x+1] - a[x]
                    a32 = _mm256_slli_epi16::<{ 5 }>(a0); // a[x] * 32
                    a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
                    b = _mm256_mullo_epi16(diff, shift);
                    res = _mm256_add_epi16(a32, b);
                    res = _mm256_srli_epi16::<{ 5 }>(res);
                    res = _mm256_packus_epi16(
                        res,
                        _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(res)),
                    ); // 16 8bit values
                    base_inc128 = _mm_setr_epi8(
                        (base + j) as i8,
                        (base + j + 1) as i8,
                        (base + j + 2) as i8,
                        (base + j + 3) as i8,
                        (base + j + 4) as i8,
                        (base + j + 5) as i8,
                        (base + j + 6) as i8,
                        (base + j + 7) as i8,
                        (base + j + 8) as i8,
                        (base + j + 9) as i8,
                        (base + j + 10) as i8,
                        (base + j + 11) as i8,
                        (base + j + 12) as i8,
                        (base + j + 13) as i8,
                        (base + j + 14) as i8,
                        (base + j + 15) as i8,
                    );
                    mask128 = _mm_cmpgt_epi8(
                        _mm_subs_epu8(max_base_x128, base_inc128),
                        _mm_setzero_si128(),
                    );
                    res128 = _mm_blendv_epi8(
                        _mm256_castsi256_si128(a_mbase_x),
                        _mm256_castsi256_si128(res),
                        mask128,
                    );
                    _op2(dst + (j as isize), res128);
                }
            }
            x += dx;
            r += 1;
            dst = dst + (stride);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z1_64xN_avx2(
    N: i32,
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_64xN_avx2`.
    dr_prediction_z1_64xN_avx2_body(
        (N, stride, upsample_above, dx),
        _rd(above),
        _wru(dst),
        _wru(dst),
        _rdu(above),
    );
}

// Directional prediction, zone 1: 0 < angle < 90
#[inline]
#[target_feature(enable = "avx2")]
fn av1_dr_prediction_z1_avx2_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize, i32),
    _F3: Fn(isize, i64),
    _F4: Fn(isize, __m128i),
    _F5: Fn(isize, __m256i),
>(
    (upsample_above, _op1, _op0, _op2, bw): (i32, _F0, _F1, _F2, i32),
    (_op3, _op4, _op5, stride, bh, dx, dy): (_F3, _F4, _F5, isize, i32, i32, i32),
) {
    let _ = 0_isize;
    let _ = dy;
    match bw {
        4 => {
            dr_prediction_z1_4xN_avx2_body((bh, stride, upsample_above, dx), &_op0, &_op1, &_op2);
        }
        8 => {
            dr_prediction_z1_8xN_avx2_body((bh, stride, upsample_above, dx), &_op0, &_op1, &_op3);
        }
        16 => {
            dr_prediction_z1_16xN_avx2_body((bh, stride, upsample_above, dx), &_op0, &_op1, &_op4);
        }
        32 => {
            dr_prediction_z1_32xN_avx2_body((bh, stride, upsample_above, dx), &_op0, &_op1, &_op5);
        }
        64 => {
            dr_prediction_z1_64xN_avx2_body(
                (bh, stride, upsample_above, dx),
                &_op0,
                &_op5,
                &_op4,
                &_op1,
            );
        }
        _ => {}
    }
    return;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z1_avx2(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `av1_dr_prediction_z1_avx2`.
    av1_dr_prediction_z1_avx2_body(
        (upsample_above, _rdu(above), _rd(above), _wru(dst), bw),
        (_wru(dst), _wru(dst), _wru(dst), stride, bh, dx, dy),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx4_avx2_body<
    _F0: Fn(isize) -> i16,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize) -> u8,
    _F4: Fn(isize, i32),
>(
    (_op2, _op1, dx): (_F0, _F1, i32),
    (upsample_above, upsample_left, _op0, _op3): (i32, i32, _F2, _F3),
    (_op4, stride, dy, N): (_F4, isize, i32, i32),
) {
    let mut dst: isize = 0;
    let min_base_x: i32 = -(1 << upsample_above);
    let min_base_y: i32 = -(1 << upsample_left);
    let frac_bits_x: i32 = 6 - upsample_above;
    let frac_bits_y: i32 = 6 - upsample_left;
    debug_assert!(dx > 0);
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0_x: __m128i;
    let mut a1_x: __m128i;
    let mut a32: __m128i;
    let mut a16: __m128i;
    let mut diff: __m128i;
    let mut c3f: __m128i;
    let mut min_base_y128: __m128i;
    let mut c1234: __m128i;
    let mut dy128: __m128i;
    a16 = _mm_set1_epi16(16);
    c3f = _mm_set1_epi16(0x3f);
    min_base_y128 = _mm_set1_epi16(min_base_y as i16);
    c1234 = _mm_setr_epi16(0, 1, 2, 3, 4, 0, 0, 0);
    dy128 = _mm_set1_epi16(dy as i16);
    for r in 0..N {
        let mut b: __m128i;
        let mut res: __m128i;
        let mut shift: __m128i;
        let mut r6: __m128i;
        let mut ydx: __m128i;
        let mut resx: __m128i;
        let mut resy: __m128i;
        let mut resxy: __m128i;
        let mut a0_x128: __m128i;
        let mut a1_x128: __m128i;
        let mut y: i32 = r + 1;
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        let mut base_shift: i32 = 0;
        if base_x < min_base_x - 1 {
            base_shift = (min_base_x - base_x - 1) >> upsample_above;
        }
        let mut base_min_diff: i32 = (min_base_x - base_x + upsample_above) >> upsample_above;
        if base_min_diff > 4 {
            base_min_diff = 4;
        } else {
            if base_min_diff < 0 {
                base_min_diff = 0;
            }
        }
        if base_shift > 3 {
            a0_x = _mm_setzero_si128();
            a1_x = _mm_setzero_si128();
            shift = _mm_setzero_si128();
        } else {
            a0_x128 = _op0((base_x as isize) + (base_shift as isize));
            ydx = _mm_set1_epi16((y * dx) as i16);
            r6 = _mm_slli_epi16::<{ 6 }>(c1234);
            if upsample_above != 0 {
                a0_x128 = _mm_shuffle_epi8(a0_x128, {
                    let _a = &EvenOddMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_x128 = _mm_srli_si128::<8>(a0_x128);
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(_mm_sub_epi16(r6, ydx), _mm_cvtsi32_si128(upsample_above)),
                    c3f,
                ));
            } else {
                a0_x128 = _mm_shuffle_epi8(a0_x128, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_x128 = _mm_srli_si128::<1>(a0_x128);
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_sub_epi16(r6, ydx), c3f));
            }
            a0_x = _mm_cvtepu8_epi16(a0_x128);
            a1_x = _mm_cvtepu8_epi16(a1_x128);
        }
        // y calc
        let mut a0_y: __m128i;
        let mut a1_y: __m128i;
        let mut shifty: __m128i;
        if base_x < min_base_x {
            let mut y_c128: __m128i;
            let mut base_y_c128: __m128i;
            let mut mask128: __m128i;
            let mut c1234_: __m128i;
            c1234_ = _mm_srli_si128::<2>(c1234);
            r6 = _mm_set1_epi16((r << 6) as i16);
            y_c128 = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234_, dy128));
            base_y_c128 = _mm_sra_epi16(y_c128, _mm_cvtsi32_si128(frac_bits_y));
            mask128 = _mm_cmpgt_epi16(min_base_y128, base_y_c128);
            base_y_c128 = _mm_andnot_si128(mask128, base_y_c128);
            _op1(0_isize, base_y_c128);
            a0_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                0,
                0,
                0,
                0,
            );
            base_y_c128 = _mm_add_epi16(base_y_c128, _mm_srli_epi16::<{ 4 }>(a16));
            _op1(0_isize, base_y_c128);
            a1_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                0,
                0,
                0,
                0,
            );
            if upsample_left != 0 {
                shifty = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(y_c128, _mm_cvtsi32_si128(upsample_left)),
                    c3f,
                ));
            } else {
                shifty = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(y_c128, c3f));
            }
            a0_x = _mm_unpacklo_epi64(a0_x, a0_y);
            a1_x = _mm_unpacklo_epi64(a1_x, a1_y);
            shift = _mm_unpacklo_epi64(shift, shifty);
        }
        diff = _mm_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
        a32 = _mm_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
        a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
        b = _mm_mullo_epi16(diff, shift);
        res = _mm_add_epi16(a32, b);
        res = _mm_srli_epi16::<{ 5 }>(res);
        resx = _mm_packus_epi16(res, res);
        resy = _mm_srli_si128::<4>(resx);
        resxy = _mm_blendv_epi8(resx, resy, {
            let _a = &BaseMask.0[base_min_diff as usize];
            _mm_setr_epi8(
                _a[0] as i8,
                _a[1] as i8,
                _a[2] as i8,
                _a[3] as i8,
                _a[4] as i8,
                _a[5] as i8,
                _a[6] as i8,
                _a[7] as i8,
                _a[8] as i8,
                _a[9] as i8,
                _a[10] as i8,
                _a[11] as i8,
                _a[12] as i8,
                _a[13] as i8,
                _a[14] as i8,
                _a[15] as i8,
            )
        });
        _op4(dst, _mm_cvtsi128_si32(resxy));
        dst = dst + (stride);
    }
}

macro_rules! _w_intrapred_avx2_7 {
    ($name:ident, $a0:literal, $a1:ident) => {
        #[inline]
        #[target_feature(enable = "avx2")]
        unsafe fn $name(
            N: i32,
            mut dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
            upsample_above: i32,
            upsample_left: i32,
            dx: i32,
            dy: i32,
        ) {
            // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments are valid for the region and alignment accessed by `$name`.
            let mut base_y_c: Aligned32<[i16; $a0]> = Aligned32([0; $a0]);
            let _p_base_y_c = base_y_c.0.as_mut_ptr();
            $a1(
                (_rd(_p_base_y_c.cast_const()), _wra_b(_p_base_y_c), dx),
                (upsample_above, upsample_left, _rdu(above), _rd(left)),
                (_wru(dst), stride, dy, N),
            );
        }
    };
}
_w_intrapred_avx2_7!(dr_prediction_z2_Nx4_avx2, 8, dr_prediction_z2_Nx4_avx2_body);

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx8_avx2_body<
    _F0: Fn(isize) -> i16,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize) -> u8,
    _F4: Fn(isize, i64),
>(
    (_op2, _op1, dx): (_F0, _F1, i32),
    (upsample_above, upsample_left, _op0, _op3): (i32, i32, _F2, _F3),
    (_op4, stride, dy, N): (_F4, isize, i32, i32),
) {
    let mut dst: isize = 0;
    let min_base_x: i32 = -(1 << upsample_above);
    let min_base_y: i32 = -(1 << upsample_left);
    let frac_bits_x: i32 = 6 - upsample_above;
    let frac_bits_y: i32 = 6 - upsample_left;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut diff: __m256i;
    let mut a32: __m256i;
    let mut a16: __m256i;
    let mut a0_x: __m256i;
    let mut a1_x: __m256i;
    let mut a0_x128: __m128i;
    let mut a1_x128: __m128i;
    let mut min_base_y128: __m128i;
    let mut c3f: __m128i;
    let mut c1234: __m128i;
    let mut dy128: __m128i;
    a16 = _mm256_set1_epi16(16);
    c3f = _mm_set1_epi16(0x3f);
    min_base_y128 = _mm_set1_epi16(min_base_y as i16);
    dy128 = _mm_set1_epi16(dy as i16);
    c1234 = _mm_setr_epi16(1, 2, 3, 4, 5, 6, 7, 8);
    for r in 0..N {
        let mut b: __m256i;
        let mut res: __m256i;
        let mut shift: __m256i;
        let mut resx: __m128i;
        let mut resy: __m128i;
        let mut resxy: __m128i;
        let mut r6: __m128i;
        let mut ydx: __m128i;
        let mut y: i32 = r + 1;
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        let mut base_shift: i32 = 0;
        if base_x < min_base_x - 1 {
            base_shift = (min_base_x - base_x - 1) >> upsample_above;
        }
        let mut base_min_diff: i32 = (min_base_x - base_x + upsample_above) >> upsample_above;
        if base_min_diff > 8 {
            base_min_diff = 8;
        } else {
            if base_min_diff < 0 {
                base_min_diff = 0;
            }
        }
        if base_shift > 7 {
            a0_x = _mm256_setzero_si256();
            a1_x = _mm256_setzero_si256();
            shift = _mm256_setzero_si256();
        } else {
            a0_x128 = _op0((base_x as isize) + (base_shift as isize));
            ydx = _mm_set1_epi16((y * dx) as i16);
            r6 = _mm_slli_epi16::<{ 6 }>(_mm_srli_si128::<2>(c1234));
            if upsample_above != 0 {
                a0_x128 = _mm_shuffle_epi8(a0_x128, {
                    let _a = &EvenOddMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_x128 = _mm_srli_si128::<8>(a0_x128);
                shift = _mm256_castsi128_si256(_mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(_mm_sub_epi16(r6, ydx), _mm_cvtsi32_si128(upsample_above)),
                    c3f,
                )));
            } else {
                a1_x128 = _mm_srli_si128::<1>(a0_x128);
                a0_x128 = _mm_shuffle_epi8(a0_x128, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_x128 = _mm_shuffle_epi8(a1_x128, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                shift = _mm256_castsi128_si256(_mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sub_epi16(r6, ydx),
                    c3f,
                )));
            }
            a0_x = _mm256_castsi128_si256(_mm_cvtepu8_epi16(a0_x128));
            a1_x = _mm256_castsi128_si256(_mm_cvtepu8_epi16(a1_x128));
        }
        // y calc
        let mut a0_y: __m128i;
        let mut a1_y: __m128i;
        let mut shifty: __m128i;
        if base_x < min_base_x {
            let mut y_c128: __m128i;
            let mut base_y_c128: __m128i;
            let mut mask128: __m128i;
            r6 = _mm_set1_epi16((r << 6) as i16);
            y_c128 = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234, dy128));
            base_y_c128 = _mm_sra_epi16(y_c128, _mm_cvtsi32_si128(frac_bits_y));
            mask128 = _mm_cmpgt_epi16(min_base_y128, base_y_c128);
            base_y_c128 = _mm_andnot_si128(mask128, base_y_c128);
            _op1(0_isize, base_y_c128);
            a0_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                _op3(_op2(4_isize) as isize) as i16,
                _op3(_op2(5_isize) as isize) as i16,
                _op3(_op2(6_isize) as isize) as i16,
                _op3(_op2(7_isize) as isize) as i16,
            );
            base_y_c128 = _mm_add_epi16(
                base_y_c128,
                _mm_srli_epi16::<{ 4 }>(_mm256_castsi256_si128(a16)),
            );
            _op1(0_isize, base_y_c128);
            a1_y = _mm_setr_epi16(
                _op3(_op2(0_isize) as isize) as i16,
                _op3(_op2(1_isize) as isize) as i16,
                _op3(_op2(2_isize) as isize) as i16,
                _op3(_op2(3_isize) as isize) as i16,
                _op3(_op2(4_isize) as isize) as i16,
                _op3(_op2(5_isize) as isize) as i16,
                _op3(_op2(6_isize) as isize) as i16,
                _op3(_op2(7_isize) as isize) as i16,
            );
            if upsample_left != 0 {
                shifty = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(y_c128, _mm_cvtsi32_si128(upsample_left)),
                    c3f,
                ));
            } else {
                shifty = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(y_c128, c3f));
            }
            a0_x = _mm256_inserti128_si256::<1>(a0_x, a0_y);
            a1_x = _mm256_inserti128_si256::<1>(a1_x, a1_y);
            shift = _mm256_inserti128_si256::<1>(shift, shifty);
        }
        diff = _mm256_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
        a32 = _mm256_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
        a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
        b = _mm256_mullo_epi16(diff, shift);
        res = _mm256_add_epi16(a32, b);
        res = _mm256_srli_epi16::<{ 5 }>(res);
        resx = _mm_packus_epi16(_mm256_castsi256_si128(res), _mm256_castsi256_si128(res));
        resy = _mm256_extracti128_si256::<1>(res);
        resy = _mm_packus_epi16(resy, resy);
        resxy = _mm_blendv_epi8(resx, resy, {
            let _a = &BaseMask.0[base_min_diff as usize];
            _mm_setr_epi8(
                _a[0] as i8,
                _a[1] as i8,
                _a[2] as i8,
                _a[3] as i8,
                _a[4] as i8,
                _a[5] as i8,
                _a[6] as i8,
                _a[7] as i8,
                _a[8] as i8,
                _a[9] as i8,
                _a[10] as i8,
                _a[11] as i8,
                _a[12] as i8,
                _a[13] as i8,
                _a[14] as i8,
                _a[15] as i8,
            )
        });
        _op4(dst, _mm_cvtsi128_si64(resxy));
        dst = dst + (stride);
    }
}

_w_intrapred_avx2_7!(
    dr_prediction_z2_Nx8_avx2,
    16,
    dr_prediction_z2_Nx8_avx2_body
);

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_body<
    _F0: Fn(isize) -> i16,
    _F1: Fn(isize, __m256i),
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize) -> u8,
    _F4: Fn(isize, __m128i),
>(
    (_op3, _op2, dx): (_F0, _F1, i32),
    (upsample_above, upsample_left, _op0, _op4): (i32, i32, _F2, _F3),
    (_op5, stride, dy, H, W): (_F4, isize, i32, i32, i32),
    _op1: impl Fn(isize, __m128i) -> __m128i,
) {
    let mut dst: isize = 0;
    // here upsample_above and upsample_left are 0 by design of
    // av1_use_intra_edge_upsample
    let min_base_x: i32 = -1;
    let min_base_y: i32 = -1;
    let _ = upsample_above;
    let _ = upsample_left;
    let frac_bits_x: i32 = 6;
    let frac_bits_y: i32 = 6;
    let mut a0_x: __m256i;
    let mut a1_x: __m256i;
    let mut a0_y: __m256i;
    let mut a1_y: __m256i;
    let mut a32: __m256i;
    let mut a16: __m256i;
    let mut c1234: __m256i;
    let mut c0123: __m256i;
    let mut diff: __m256i;
    let mut min_base_y256: __m256i;
    let mut c3f: __m256i;
    let mut shifty: __m256i;
    let mut dy256: __m256i;
    let mut c1: __m256i;
    let mut a0_x128: __m128i;
    let mut a1_x128: __m128i;
    a16 = _mm256_set1_epi16(16);
    c1 = _mm256_srli_epi16::<{ 4 }>(a16);
    min_base_y256 = _mm256_set1_epi16(min_base_y as i16);
    c3f = _mm256_set1_epi16(0x3f);
    dy256 = _mm256_set1_epi16(dy as i16);
    c0123 = _mm256_setr_epi16(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    c1234 = _mm256_add_epi16(c0123, c1);
    for r in 0..H {
        let mut b: __m256i;
        let mut res: __m256i;
        let mut shift: __m256i;
        let mut j256: __m256i;
        let mut r6: __m256i;
        let mut ydx: __m256i;
        let mut resx: __m128i;
        let mut resy: __m128i;
        let mut resxy: __m128i;
        let mut y: i32 = r + 1;
        ydx = _mm256_set1_epi16((y * dx) as i16);
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        for j in (0..W).step_by(16) {
            j256 = _mm256_set1_epi16(j as i16);
            let mut base_shift: i32 = 0;
            if base_x + j < min_base_x - 1 {
                base_shift = min_base_x - (base_x + j) - 1;
            }
            let mut base_min_diff: i32 = min_base_x - base_x - j;
            if base_min_diff > 16 {
                base_min_diff = 16;
            } else {
                if base_min_diff < 0 {
                    base_min_diff = 0;
                }
            }
            if base_shift < 16 {
                a0_x128 = _op0((base_x as isize) + (base_shift as isize) + (j as isize));
                a1_x128 = _op0((base_x as isize) + (base_shift as isize) + 1_isize + (j as isize));
                a0_x128 = _mm_shuffle_epi8(a0_x128, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a1_x128 = _mm_shuffle_epi8(a1_x128, {
                    let _a = &LoadMaskx.0[base_shift as usize];
                    _mm_setr_epi8(
                        _a[0] as i8,
                        _a[1] as i8,
                        _a[2] as i8,
                        _a[3] as i8,
                        _a[4] as i8,
                        _a[5] as i8,
                        _a[6] as i8,
                        _a[7] as i8,
                        _a[8] as i8,
                        _a[9] as i8,
                        _a[10] as i8,
                        _a[11] as i8,
                        _a[12] as i8,
                        _a[13] as i8,
                        _a[14] as i8,
                        _a[15] as i8,
                    )
                });
                a0_x = _mm256_cvtepu8_epi16(a0_x128);
                a1_x = _mm256_cvtepu8_epi16(a1_x128);
                r6 = _mm256_slli_epi16::<{ 6 }>(_mm256_add_epi16(c0123, j256));
                shift =
                    _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(_mm256_sub_epi16(r6, ydx), c3f));
                diff = _mm256_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
                a32 = _mm256_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
                a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
                b = _mm256_mullo_epi16(diff, shift);
                res = _mm256_add_epi16(a32, b);
                res = _mm256_srli_epi16::<{ 5 }>(res); // 16 16-bit values
                resx = _mm256_castsi256_si128(_mm256_packus_epi16(
                    res,
                    _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(res)),
                ));
            } else {
                resx = _mm_setzero_si128();
            }
            // y calc
            if base_x < min_base_x {
                let mut c256: __m256i;
                let mut y_c256: __m256i;
                let mut base_y_c256: __m256i;
                let mut mask256: __m256i;
                let mut mul16: __m256i;
                r6 = _mm256_set1_epi16((r << 6) as i16);
                c256 = _mm256_add_epi16(j256, c1234);
                mul16 = _mm256_min_epu16(
                    _mm256_mullo_epi16(c256, dy256),
                    _mm256_srli_epi16::<{ 1 }>(min_base_y256),
                );
                y_c256 = _mm256_sub_epi16(r6, mul16);
                base_y_c256 = _mm256_sra_epi16(y_c256, _mm_cvtsi32_si128(frac_bits_y));
                mask256 = _mm256_cmpgt_epi16(min_base_y256, base_y_c256);
                base_y_c256 = _mm256_blendv_epi8(base_y_c256, min_base_y256, mask256);
                let mut min_y: i16 =
                    _mm_extract_epi16::<7>(_mm256_extracti128_si256::<1>(base_y_c256)) as i16;
                let mut max_y: i16 =
                    _mm_extract_epi16::<0>(_mm256_castsi256_si128(base_y_c256)) as i16;
                let mut offset_diff: i16 = (max_y as i32 - min_y as i32) as i16;
                if (offset_diff as i32) < 16 {
                    let mut min_y256: __m256i = _mm256_set1_epi16(min_y);
                    let mut base_y_offset: __m256i = _mm256_sub_epi16(base_y_c256, min_y256);
                    let mut base_y_offset128: __m128i = _mm_packs_epi16(
                        _mm256_extracti128_si256::<0>(base_y_offset),
                        _mm256_extracti128_si256::<1>(base_y_offset),
                    );
                    let mut a0_y128: __m128i = _op1(min_y as isize, {
                        let _a = &LoadMaskz2.0[(offset_diff as i32 / 4) as usize];
                        _mm_setr_epi32(_a[0], _a[1], _a[2], _a[3])
                    });
                    let mut a1_y128: __m128i = _op1((min_y as isize) + 1_isize, {
                        let _a = &LoadMaskz2.0[(offset_diff as i32 / 4) as usize];
                        _mm_setr_epi32(_a[0], _a[1], _a[2], _a[3])
                    });
                    a0_y128 = _mm_shuffle_epi8(a0_y128, base_y_offset128);
                    a1_y128 = _mm_shuffle_epi8(a1_y128, base_y_offset128);
                    a0_y = _mm256_cvtepu8_epi16(a0_y128);
                    a1_y = _mm256_cvtepu8_epi16(a1_y128);
                } else {
                    base_y_c256 = _mm256_andnot_si256(mask256, base_y_c256);
                    _op2(0_isize, base_y_c256);
                    a0_y = _mm256_setr_epi16(
                        _op4(_op3(0_isize) as isize) as i16,
                        _op4(_op3(1_isize) as isize) as i16,
                        _op4(_op3(2_isize) as isize) as i16,
                        _op4(_op3(3_isize) as isize) as i16,
                        _op4(_op3(4_isize) as isize) as i16,
                        _op4(_op3(5_isize) as isize) as i16,
                        _op4(_op3(6_isize) as isize) as i16,
                        _op4(_op3(7_isize) as isize) as i16,
                        _op4(_op3(8_isize) as isize) as i16,
                        _op4(_op3(9_isize) as isize) as i16,
                        _op4(_op3(10_isize) as isize) as i16,
                        _op4(_op3(11_isize) as isize) as i16,
                        _op4(_op3(12_isize) as isize) as i16,
                        _op4(_op3(13_isize) as isize) as i16,
                        _op4(_op3(14_isize) as isize) as i16,
                        _op4(_op3(15_isize) as isize) as i16,
                    );
                    base_y_c256 = _mm256_add_epi16(base_y_c256, c1);
                    _op2(0_isize, base_y_c256);
                    a1_y = _mm256_setr_epi16(
                        _op4(_op3(0_isize) as isize) as i16,
                        _op4(_op3(1_isize) as isize) as i16,
                        _op4(_op3(2_isize) as isize) as i16,
                        _op4(_op3(3_isize) as isize) as i16,
                        _op4(_op3(4_isize) as isize) as i16,
                        _op4(_op3(5_isize) as isize) as i16,
                        _op4(_op3(6_isize) as isize) as i16,
                        _op4(_op3(7_isize) as isize) as i16,
                        _op4(_op3(8_isize) as isize) as i16,
                        _op4(_op3(9_isize) as isize) as i16,
                        _op4(_op3(10_isize) as isize) as i16,
                        _op4(_op3(11_isize) as isize) as i16,
                        _op4(_op3(12_isize) as isize) as i16,
                        _op4(_op3(13_isize) as isize) as i16,
                        _op4(_op3(14_isize) as isize) as i16,
                        _op4(_op3(15_isize) as isize) as i16,
                    );
                }
                shifty = _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(y_c256, c3f));
                diff = _mm256_sub_epi16(a1_y, a0_y); // a[x+1] - a[x]
                a32 = _mm256_slli_epi16::<{ 5 }>(a0_y); // a[x] * 32
                a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
                b = _mm256_mullo_epi16(diff, shifty);
                res = _mm256_add_epi16(a32, b);
                res = _mm256_srli_epi16::<{ 5 }>(res); // 16 16-bit values
                resy = _mm256_castsi256_si128(_mm256_packus_epi16(
                    res,
                    _mm256_castsi128_si256(_mm256_extracti128_si256::<1>(res)),
                ));
            } else {
                resy = _mm_setzero_si128();
            }
            resxy = _mm_blendv_epi8(resx, resy, {
                let _a = &BaseMask.0[base_min_diff as usize];
                _mm_setr_epi8(
                    _a[0] as i8,
                    _a[1] as i8,
                    _a[2] as i8,
                    _a[3] as i8,
                    _a[4] as i8,
                    _a[5] as i8,
                    _a[6] as i8,
                    _a[7] as i8,
                    _a[8] as i8,
                    _a[9] as i8,
                    _a[10] as i8,
                    _a[11] as i8,
                    _a[12] as i8,
                    _a[13] as i8,
                    _a[14] as i8,
                    _a[15] as i8,
                )
            });
            _op5(dst + (j as isize), resxy);
        } // for j
        dst = dst + (stride);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z2_HxW_avx2(
    H: i32,
    W: i32,
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `dr_prediction_z2_HxW_avx2`.
    let mut base_y_c: Aligned32<[i16; 16]> = Aligned32([0; 16]);
    let _p_base_y_c = base_y_c.0.as_mut_ptr();
    dr_prediction_z2_HxW_avx2_body(
        (_rd(_p_base_y_c.cast_const()), _wra_b(_p_base_y_c), dx),
        (upsample_above, upsample_left, _rdu(above), _rd(left)),
        (_wru(dst), stride, dy, H, W),
        |o0, a1| unsafe { _mm_maskload_epi32(left.offset(o0) as *const _, a1) },
    );
}

// Directional prediction, zone 2: 90 < angle < 180
#[inline]
#[target_feature(enable = "avx2")]
fn av1_dr_prediction_z2_avx2_body(
    _op0: impl Fn(i32, isize, i32, i32, i32, i32),
    _op1: impl Fn(i32, isize, i32, i32, i32, i32),
    _op2: impl Fn(i32, i32, isize, i32, i32, i32, i32),
    (upsample_above, upsample_left, stride, bw, bh, dx, dy): (i32, i32, isize, i32, i32, i32, i32),
) {
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);
    match bw {
        4 => {
            _op0(bh, stride, upsample_above, upsample_left, dx, dy);
        }
        8 => {
            _op1(bh, stride, upsample_above, upsample_left, dx, dy);
        }
        _ => {
            _op2(bh, bw, stride, upsample_above, upsample_left, dx, dy);
        }
    }
    return;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z2_avx2(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `av1_dr_prediction_z2_avx2`.
    av1_dr_prediction_z2_avx2_body(
        _c_drz2a(dst, above, left, dr_prediction_z2_Nx4_avx2),
        _c_drz2a(dst, above, left, dr_prediction_z2_Nx8_avx2),
        _c_drz2b(dst, above, left, dr_prediction_z2_HxW_avx2),
        (upsample_above, upsample_left, stride, bw, bh, dx, dy),
    );
}

// z3 functions
#[inline]
#[target_feature(enable = "avx2")]
fn transpose16x32_avx2_body(_op0: impl Fn(isize) -> __m256i, mut _op1: impl FnMut(isize, __m256i)) {
    let mut w0: __m256i;
    let mut w1: __m256i;
    let mut w2: __m256i;
    let mut w3: __m256i;
    let mut w4: __m256i;
    let mut w5: __m256i;
    let mut w6: __m256i;
    let mut w7: __m256i;
    let mut w8: __m256i;
    let mut w9: __m256i;
    let mut w10: __m256i;
    let mut w11: __m256i;
    let mut w12: __m256i;
    let mut w13: __m256i;
    let mut w14: __m256i;
    let mut w15: __m256i;
    w0 = _mm256_unpacklo_epi8(_op0(0_isize), _op0(1_isize));
    w1 = _mm256_unpacklo_epi8(_op0(2_isize), _op0(3_isize));
    w2 = _mm256_unpacklo_epi8(_op0(4_isize), _op0(5_isize));
    w3 = _mm256_unpacklo_epi8(_op0(6_isize), _op0(7_isize));
    w8 = _mm256_unpacklo_epi8(_op0(8_isize), _op0(9_isize));
    w9 = _mm256_unpacklo_epi8(_op0(10_isize), _op0(11_isize));
    w10 = _mm256_unpacklo_epi8(_op0(12_isize), _op0(13_isize));
    w11 = _mm256_unpacklo_epi8(_op0(14_isize), _op0(15_isize));
    w4 = _mm256_unpacklo_epi16(w0, w1);
    w5 = _mm256_unpacklo_epi16(w2, w3);
    w12 = _mm256_unpacklo_epi16(w8, w9);
    w13 = _mm256_unpacklo_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    _op1(0_isize, _mm256_unpacklo_epi64(w6, w14));
    _op1(1_isize, _mm256_unpackhi_epi64(w6, w14));
    _op1(2_isize, _mm256_unpacklo_epi64(w7, w15));
    _op1(3_isize, _mm256_unpackhi_epi64(w7, w15));
    w4 = _mm256_unpackhi_epi16(w0, w1);
    w5 = _mm256_unpackhi_epi16(w2, w3);
    w12 = _mm256_unpackhi_epi16(w8, w9);
    w13 = _mm256_unpackhi_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    _op1(4_isize, _mm256_unpacklo_epi64(w6, w14));
    _op1(5_isize, _mm256_unpackhi_epi64(w6, w14));
    _op1(6_isize, _mm256_unpacklo_epi64(w7, w15));
    _op1(7_isize, _mm256_unpackhi_epi64(w7, w15));
    w0 = _mm256_unpackhi_epi8(_op0(0_isize), _op0(1_isize));
    w1 = _mm256_unpackhi_epi8(_op0(2_isize), _op0(3_isize));
    w2 = _mm256_unpackhi_epi8(_op0(4_isize), _op0(5_isize));
    w3 = _mm256_unpackhi_epi8(_op0(6_isize), _op0(7_isize));
    w8 = _mm256_unpackhi_epi8(_op0(8_isize), _op0(9_isize));
    w9 = _mm256_unpackhi_epi8(_op0(10_isize), _op0(11_isize));
    w10 = _mm256_unpackhi_epi8(_op0(12_isize), _op0(13_isize));
    w11 = _mm256_unpackhi_epi8(_op0(14_isize), _op0(15_isize));
    w4 = _mm256_unpacklo_epi16(w0, w1);
    w5 = _mm256_unpacklo_epi16(w2, w3);
    w12 = _mm256_unpacklo_epi16(w8, w9);
    w13 = _mm256_unpacklo_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    _op1(8_isize, _mm256_unpacklo_epi64(w6, w14));
    _op1(9_isize, _mm256_unpackhi_epi64(w6, w14));
    _op1(10_isize, _mm256_unpacklo_epi64(w7, w15));
    _op1(11_isize, _mm256_unpackhi_epi64(w7, w15));
    w4 = _mm256_unpackhi_epi16(w0, w1);
    w5 = _mm256_unpackhi_epi16(w2, w3);
    w12 = _mm256_unpackhi_epi16(w8, w9);
    w13 = _mm256_unpackhi_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    _op1(12_isize, _mm256_unpacklo_epi64(w6, w14));
    _op1(13_isize, _mm256_unpackhi_epi64(w6, w14));
    _op1(14_isize, _mm256_unpacklo_epi64(w7, w15));
    _op1(15_isize, _mm256_unpackhi_epi64(w7, w15));
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_4x4_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i32),
) {
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 4] = [_mm_setzero_si128(); 4];
    dr_prediction_z1_HxW_internal_avx2_body(
        (4, 4, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    {
        let mut _rw_4 = d[0];
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        transpose4x8_8x4_low_sse2_core(
            dstvec[0], dstvec[1], dstvec[2], dstvec[3], &mut _rw_4, &mut _rw_5, &mut _rw_6,
            &mut _rw_7,
        );
        d[0] = _rw_4;
        d[1] = _rw_5;
        d[2] = _rw_6;
        d[3] = _rw_7;
    }
    _op2(stride * 0, _mm_cvtsi128_si32(d[0]));
    _op2(stride * 1, _mm_cvtsi128_si32(d[1]));
    _op2(stride * 2, _mm_cvtsi128_si32(d[2]));
    _op2(stride * 3, _mm_cvtsi128_si32(d[3]));
    return;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_8x8_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i64),
) {
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2_body(
        (8, 8, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    {
        let mut _rw_8 = _mm_setzero_si128();
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = _mm_setzero_si128();
        let mut _rw_11 = _mm_setzero_si128();
        transpose8x8_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
        );
        d[0] = _rw_8;
        d[1] = _rw_9;
        d[2] = _rw_10;
        d[3] = _rw_11;
    }
    _op2(0 * stride, _mm_cvtsi128_si64(d[0]));
    _op2(1 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[0])));
    _op2(2 * stride, _mm_cvtsi128_si64(d[1]));
    _op2(3 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[1])));
    _op2(4 * stride, _mm_cvtsi128_si64(d[2]));
    _op2(5 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[2])));
    _op2(6 * stride, _mm_cvtsi128_si64(d[3]));
    _op2(7 * stride, _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[3])));
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_4x8_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i32),
) {
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2_body(
        (8, 4, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        let mut _rw_8 = _mm_setzero_si128();
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = _mm_setzero_si128();
        let mut _rw_11 = _mm_setzero_si128();
        transpose4x8_8x4_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
        );
        d[0] = _rw_4;
        d[1] = _rw_5;
        d[2] = _rw_6;
        d[3] = _rw_7;
        d[4] = _rw_8;
        d[5] = _rw_9;
        d[6] = _rw_10;
        d[7] = _rw_11;
    }
    for i in 0..8 {
        _op2(stride * i as isize, _mm_cvtsi128_si32(d[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_8x4_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i64),
) {
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 4] = [_mm_setzero_si128(); 4];
    dr_prediction_z1_HxW_internal_avx2_body(
        (4, 8, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    {
        let mut _rw_8 = d[0];
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = d[2];
        let mut _rw_11 = _mm_setzero_si128();
        transpose8x8_low_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
        );
        d[0] = _rw_8;
        d[1] = _rw_9;
        d[2] = _rw_10;
        d[3] = _rw_11;
    }
    _op2(0 * stride, _mm_cvtsi128_si64(d[0]));
    _op2(1 * stride, _mm_cvtsi128_si64(d[1]));
    _op2(2 * stride, _mm_cvtsi128_si64(d[2]));
    _op2(3 * stride, _mm_cvtsi128_si64(d[3]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_8x16_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i64),
) {
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2_body(
        (16, 8, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    {
        let mut _rw_8 = _mm_setzero_si128();
        let mut _rw_9 = _mm_setzero_si128();
        let mut _rw_10 = _mm_setzero_si128();
        let mut _rw_11 = _mm_setzero_si128();
        let mut _rw_12 = _mm_setzero_si128();
        let mut _rw_13 = _mm_setzero_si128();
        let mut _rw_14 = _mm_setzero_si128();
        let mut _rw_15 = _mm_setzero_si128();
        transpose8x16_16x8_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            &mut _rw_8,
            &mut _rw_9,
            &mut _rw_10,
            &mut _rw_11,
            &mut _rw_12,
            &mut _rw_13,
            &mut _rw_14,
            &mut _rw_15,
        );
        d[0] = _rw_8;
        d[1] = _rw_9;
        d[2] = _rw_10;
        d[3] = _rw_11;
        d[4] = _rw_12;
        d[5] = _rw_13;
        d[6] = _rw_14;
        d[7] = _rw_15;
    }
    for i in 0..8 {
        _op2(i as isize * stride, _mm_cvtsi128_si64(d[i as usize]));
        _op2(
            (i + 8) as isize * stride,
            _mm_cvtsi128_si64(_mm_srli_si128::<8>(d[i as usize])),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_16x8_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2_body(
        (8, 16, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            dstvec[8],
            dstvec[9],
            dstvec[10],
            dstvec[11],
            dstvec[12],
            dstvec[13],
            dstvec[14],
            dstvec[15],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[0] = _rw_16;
        d[1] = _rw_17;
        d[2] = _rw_18;
        d[3] = _rw_19;
        d[4] = _rw_20;
        d[5] = _rw_21;
        d[6] = _rw_22;
        d[7] = _rw_23;
    }
    for i in 0..8 {
        _op2(i as isize * stride, d[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_4x16_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    mut _op3: impl FnMut(isize, i32),
) {
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2_body(
        (16, 4, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    _op2(&mut dstvec[..], 0_isize, &mut d[..], 0_isize);
    for i in 0..16 {
        _op3(stride * i as isize, _mm_cvtsi128_si32(d[i as usize]));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_16x4_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2_body(
        (4, 16, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in 4..8 {
        d[i as usize] = _mm_setzero_si128();
    }
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            dstvec[8],
            dstvec[9],
            dstvec[10],
            dstvec[11],
            dstvec[12],
            dstvec[13],
            dstvec[14],
            dstvec[15],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[0] = _rw_16;
        d[1] = _rw_17;
        d[2] = _rw_18;
        d[3] = _rw_19;
        d[4] = _rw_20;
        d[5] = _rw_21;
        d[6] = _rw_22;
        d[7] = _rw_23;
    }
    for i in 0..4 {
        _op2(i as isize * stride, d[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_8x32_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, i64),
) {
    let mut dstvec: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    let mut d: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    dr_prediction_z1_32xN_internal_avx2_body(
        (8, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in 8..16 {
        dstvec[i as usize] = _mm256_setzero_si256();
    }
    transpose16x32_avx2_body(
        |o: isize| dstvec[o as usize],
        |o: isize, v| d[o as usize] = v,
    );
    for i in 0..16 {
        _op2(
            i as isize * stride,
            _mm_cvtsi128_si64(_mm256_castsi256_si128(d[i as usize])),
        );
    }
    for i in 0..16 {
        _op2(
            (i + 16) as isize * stride,
            _mm_cvtsi128_si64(_mm256_extracti128_si256::<1>(d[i as usize])),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_32x8_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2_body(
        (8, 32, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[0],
            dstvec[1],
            dstvec[2],
            dstvec[3],
            dstvec[4],
            dstvec[5],
            dstvec[6],
            dstvec[7],
            dstvec[8],
            dstvec[9],
            dstvec[10],
            dstvec[11],
            dstvec[12],
            dstvec[13],
            dstvec[14],
            dstvec[15],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[0] = _rw_16;
        d[1] = _rw_17;
        d[2] = _rw_18;
        d[3] = _rw_19;
        d[4] = _rw_20;
        d[5] = _rw_21;
        d[6] = _rw_22;
        d[7] = _rw_23;
    }
    {
        let mut _rw_16 = _mm_setzero_si128();
        let mut _rw_17 = _mm_setzero_si128();
        let mut _rw_18 = _mm_setzero_si128();
        let mut _rw_19 = _mm_setzero_si128();
        let mut _rw_20 = _mm_setzero_si128();
        let mut _rw_21 = _mm_setzero_si128();
        let mut _rw_22 = _mm_setzero_si128();
        let mut _rw_23 = _mm_setzero_si128();
        transpose16x8_8x16_sse2_core(
            dstvec[(0 + 16) as usize],
            dstvec[(1 + 16) as usize],
            dstvec[(2 + 16) as usize],
            dstvec[(3 + 16) as usize],
            dstvec[(4 + 16) as usize],
            dstvec[(5 + 16) as usize],
            dstvec[(6 + 16) as usize],
            dstvec[(7 + 16) as usize],
            dstvec[(8 + 16) as usize],
            dstvec[(9 + 16) as usize],
            dstvec[(10 + 16) as usize],
            dstvec[(11 + 16) as usize],
            dstvec[(12 + 16) as usize],
            dstvec[(13 + 16) as usize],
            dstvec[(14 + 16) as usize],
            dstvec[(15 + 16) as usize],
            &mut _rw_16,
            &mut _rw_17,
            &mut _rw_18,
            &mut _rw_19,
            &mut _rw_20,
            &mut _rw_21,
            &mut _rw_22,
            &mut _rw_23,
        );
        d[(0 + 8) as usize] = _rw_16;
        d[(1 + 8) as usize] = _rw_17;
        d[(2 + 8) as usize] = _rw_18;
        d[(3 + 8) as usize] = _rw_19;
        d[(4 + 8) as usize] = _rw_20;
        d[(5 + 8) as usize] = _rw_21;
        d[(6 + 8) as usize] = _rw_22;
        d[(7 + 8) as usize] = _rw_23;
    }
    for i in 0..8 {
        _op2(i as isize * stride, d[i as usize]);
        _op2((i as isize * stride) + 16_isize, d[(i + 8) as usize]);
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_16x16_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    mut _op3: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2_body(
        (16, 16, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    _op2(&mut dstvec[..], 0_isize, &mut d[..], 0_isize);
    for i in 0..16 {
        _op3(i as isize * stride, d[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_32x32_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    let mut d: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    dr_prediction_z1_32xN_internal_avx2_body(
        (32, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    transpose16x32_avx2_body(
        |o: isize| dstvec[o as usize],
        |o: isize, v| d[o as usize] = v,
    );
    transpose16x32_avx2_body(
        |o: isize| dstvec[((16) + o) as usize],
        |o: isize, v| d[((16) + o) as usize] = v,
    );
    for j in 0..16 {
        _op2(j as isize * stride, _mm256_castsi256_si128(d[j as usize]));
        _op2(
            (j as isize * stride) + 16_isize,
            _mm256_castsi256_si128(d[(j + 16) as usize]),
        );
    }
    for j in 0..16 {
        _op2(
            (j + 16) as isize * stride,
            _mm256_extracti128_si256::<1>(d[j as usize]),
        );
        _op2(
            ((j + 16) as isize * stride) + 16_isize,
            _mm256_extracti128_si256::<1>(d[(j + 16) as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_64x64_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: Aligned16<[u8; (64 * 64) as usize]> = Aligned16([0; (64 * 64) as usize]);
    _op0(64, &mut dstT.0[..], 0_isize, 64, upsample_left, dy);
    _op1(&dstT.0[..], 0_isize, 64, stride, 64, 64);
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_16x32_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    mut _op2: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    let mut d: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    dr_prediction_z1_32xN_internal_avx2_body(
        (16, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    transpose16x32_avx2_body(
        |o: isize| dstvec[o as usize],
        |o: isize, v| d[o as usize] = v,
    );
    // store
    for j in 0..16 {
        _op2(j as isize * stride, _mm256_castsi256_si128(d[j as usize]));
        _op2(
            (j + 16) as isize * stride,
            _mm256_extracti128_si256::<1>(d[j as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_32x16_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    mut _op3: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2_body(
        (16, 32, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in (0..32).step_by(16) {
        _op2(&mut dstvec[..], i as isize, &mut d[..], 0_isize);
        for j in 0..16 {
            _op3((j as isize * stride) + (i as isize), d[j as usize]);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_32x64_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: Aligned16<[u8; (64 * 32) as usize]> = Aligned16([0; (64 * 32) as usize]);
    _op0(32, &mut dstT.0[..], 0_isize, 64, upsample_left, dy);
    _op1(&dstT.0[..], 0_isize, 64, stride, 32, 64);
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_64x32_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: Aligned16<[u8; (32 * 64) as usize]> = Aligned16([0; (32 * 64) as usize]);
    _op0(64, &mut dstT.0[..], 0_isize, 32, upsample_left, dy);
    _op1(&dstT.0[..], 0_isize, 32, stride, 64, 32);
    return;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_16x64_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(i32, &mut [u8], isize, isize, i32, i32),
    _op1: impl Fn(&[u8], isize, isize, isize, i32, i32),
) {
    let mut dstT: Aligned16<[u8; (64 * 16) as usize]> = Aligned16([0; (64 * 16) as usize]);
    _op0(16, &mut dstT.0[..], 0_isize, 64, upsample_left, dy);
    _op1(&dstT.0[..], 0_isize, 64, stride, 16, 64);
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_64x16_avx2_body(
    (stride, upsample_left, dy): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    mut _op3: impl FnMut(isize, __m128i),
) {
    let mut dstvec: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2_body(
        (16, 64, upsample_left, dy),
        &_op0,
        |o: isize, v| dstvec[o as usize] = v,
        &_op1,
    );
    for i in (0..64).step_by(16) {
        _op2(&mut dstvec[..], i as isize, &mut d[..], 0_isize);
        for j in 0..16 {
            _op3((j as isize * stride) + (i as isize), d[j as usize]);
        }
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn av1_dr_prediction_z3_avx2_body<
    _F0: Fn(i32, &mut [u8], isize, isize, isize, i32, i32),
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(i32, &mut [u8], isize, isize, isize, i32, i32),
    _F3: Fn(isize) -> u8,
    _F4: Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _F5: Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _F6: Fn(&[u8], isize, isize, isize, isize, i32, i32),
    _F7: Fn(isize, i32),
    _F8: Fn(isize, i64),
    _F9: Fn(isize, __m128i),
>(
    (_op6, _op1): (_F0, _F1),
    (_op9, _op0): (_F2, _F3),
    (_op4, _op8): (_F4, _F5),
    (_op7, upsample_left, _op2, bw): (_F6, i32, _F7, i32),
    (_op3, _op5, stride, bh, dx, dy): (_F8, _F9, isize, i32, i32, i32),
) {
    let _ = 0_isize;
    let _ = dx;
    debug_assert!(dx == 1);
    debug_assert!(dy > 0);
    if bw == bh {
        match bw {
            4 => {
                dr_prediction_z3_4x4_avx2_body((stride, upsample_left, dy), &_op0, &_op1, &_op2);
            }
            8 => {
                dr_prediction_z3_8x8_avx2_body((stride, upsample_left, dy), &_op0, &_op1, &_op3);
            }
            16 => {
                dr_prediction_z3_16x16_avx2_body(
                    (stride, upsample_left, dy),
                    &_op0,
                    &_op1,
                    &_op4,
                    &_op5,
                );
            }
            32 => {
                dr_prediction_z3_32x32_avx2_body((stride, upsample_left, dy), &_op0, &_op1, &_op5);
            }
            64 => {
                dr_prediction_z3_64x64_avx2_body(
                    (stride, upsample_left, dy),
                    |a0, a1, o1, a2, a4, a5| _op6(a0, a1, o1, a2, 0_isize, a4, a5),
                    |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                );
            }
            _ => {}
        }
    } else {
        if bw < bh {
            if bw + bw == bh {
                match bw {
                    4 => {
                        dr_prediction_z3_4x8_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op2,
                        );
                    }
                    8 => {
                        dr_prediction_z3_8x16_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op3,
                        );
                    }
                    16 => {
                        dr_prediction_z3_16x32_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op5,
                        );
                    }
                    32 => {
                        dr_prediction_z3_32x64_avx2_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, a4, a5| _op6(a0, a1, o1, a2, 0_isize, a4, a5),
                            |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                        );
                    }
                    _ => {}
                }
            } else {
                match bw {
                    4 => {
                        dr_prediction_z3_4x16_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op8,
                            &_op2,
                        );
                    }
                    8 => {
                        dr_prediction_z3_8x32_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op3,
                        );
                    }
                    16 => {
                        dr_prediction_z3_16x64_avx2_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, a4, a5| _op6(a0, a1, o1, a2, 0_isize, a4, a5),
                            |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                        );
                    }
                    _ => {}
                }
            }
        } else {
            // !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
            if bh + bh == bw {
                match bh {
                    4 => {
                        dr_prediction_z3_8x4_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op3,
                        );
                    }
                    8 => {
                        dr_prediction_z3_16x8_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op5,
                        );
                    }
                    16 => {
                        dr_prediction_z3_32x16_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op4,
                            &_op5,
                        );
                    }
                    32 => {
                        dr_prediction_z3_64x32_avx2_body(
                            (stride, upsample_left, dy),
                            |a0, a1, o1, a2, a4, a5| _op9(a0, a1, o1, a2, 0_isize, a4, a5),
                            |a0, o0, a1, a3, a4, a5| _op7(a0, o0, a1, 0_isize, a3, a4, a5),
                        );
                    }
                    _ => {}
                }
            } else {
                match bh {
                    4 => {
                        dr_prediction_z3_16x4_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op5,
                        );
                    }
                    8 => {
                        dr_prediction_z3_32x8_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op5,
                        );
                    }
                    16 => {
                        dr_prediction_z3_64x16_avx2_body(
                            (stride, upsample_left, dy),
                            &_op0,
                            &_op1,
                            &_op4,
                            &_op5,
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_dr_prediction_z3_avx2(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `av1_dr_prediction_z3_avx2`.
    av1_dr_prediction_z3_avx2_body(
        (_c_drz1(left, dr_prediction_z1_64xN_avx2), _rdu(left)),
        (_c_drz1(left, dr_prediction_z1_32xN_avx2), _rd(left)),
        (_c_ss(transpose16x16_sse2), _c_ss(transpose4x16_sse2)),
        (_c_tr(dst, transpose), upsample_left, _wru(dst), bw),
        (_wru(dst), _wru(dst), stride, bh, dx, dy),
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
