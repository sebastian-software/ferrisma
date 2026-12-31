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
unsafe fn highbd_dr_prediction_z1_4xN_internal_avx2(
    N: i32,
    dst: *mut __m128i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 8`, and `dst` points to `N` writable `__m128i`s.
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((N + 4) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x128 = _mm_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dst.add(i as usize) = a_mbase_x;
            }
            return;
        }
        let a0_128 = _mm_loadu_si128(above.offset(base as isize) as *const __m128i);
        let a1_128 = _mm_loadu_si128(above.offset(base as isize + 1) as *const __m128i);
        *dst.add(r as usize) = z1_4_16bit_row(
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
unsafe fn highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
    N: i32,
    dst: *mut __m128i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 8`, and `dst` points to `N` writable `__m128i`s.
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((N + 4) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x128 = _mm_set1_epi32(max_base_x);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dst.add(i as usize) = a_mbase_x;
            }
            return;
        }
        let a0_raw = _mm_loadu_si128(above.offset(base as isize) as *const __m128i);
        let a1_raw = _mm_loadu_si128(above.offset(base as isize + 1) as *const __m128i);
        *dst.add(r as usize) = z1_4_32bit_row(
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z1_4xN_avx2(
    N: i32,
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 4 `u16`s at `stride`, and `above` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    }
    for i in 0..N {
        _mm_storel_epi64(
            dst.offset(stride * i as isize) as *mut __m128i,
            dstvec[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
    N: i32,
    dst: *mut __m128i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 16`, and `dst` points to `N` writable `__m128i`s.
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((8 + N) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi32(max_base_x);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dst.add(i as usize) = _mm256_castsi256_si128(a_mbase_x);
            }
            return;
        }
        let a0_raw = _mm_loadu_si128(above.offset(base as isize) as *const __m128i);
        let a1_raw = _mm_loadu_si128(above.offset(base as isize + 1) as *const __m128i);
        let a0_1_raw = if upsample_above != 0 {
            _mm_loadu_si128(above.offset(base as isize + 8) as *const __m128i)
        } else {
            _mm_setzero_si128()
        };
        *dst.add(r as usize) = z1_8_32bit_row(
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
unsafe fn highbd_dr_prediction_z1_8xN_internal_avx2(
    N: i32,
    dst: *mut __m128i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 16`, and `dst` points to `N` writable `__m128i`s.
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((8 + N) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dst.add(i as usize) = _mm256_castsi256_si128(a_mbase_x);
            }
            return;
        }
        let a0_x128 = _mm_loadu_si128(above.offset(base as isize) as *const __m128i);
        let a1_x128 = if upsample_above != 0 {
            _mm_loadu_si128(above.offset(base as isize + 8) as *const __m128i)
        } else {
            _mm_loadu_si128(above.offset(base as isize + 1) as *const __m128i)
        };
        *dst.add(r as usize) = z1_8_16bit_row(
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z1_8xN_avx2(
    N: i32,
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 8 `u16`s at `stride`, and `above` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    }
    for i in 0..N {
        _mm_storeu_si128(
            dst.offset(stride * i as isize) as *mut __m128i,
            dstvec[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
    N: i32,
    dstvec: *mut __m256i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 16`, and `dstvec` points to `N` writable `__m256i`s.
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (16 + N) - 1;
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dstvec.add(i as usize) = a_mbase_x;
            }
            return;
        }
        let shift = _mm256_srli_epi32::<1>(_mm256_and_si256(
            _mm256_set1_epi32(x),
            _mm256_set1_epi32(0x3f),
        ));
        let res0 = interp_8_32bit_to_16bit(
            _mm_loadu_si128(above.offset(base as isize) as *const __m128i),
            _mm_loadu_si128(above.offset(base as isize + 1) as *const __m128i),
            a16,
            shift,
        );
        let res1 = if max_base_x - base > 8 {
            interp_8_32bit_to_16bit(
                _mm_loadu_si128(above.offset(base as isize + 8) as *const __m128i),
                _mm_loadu_si128(above.offset(base as isize + 9) as *const __m128i),
                a16,
                shift,
            )
        } else {
            a_mbase_x
        };
        *dstvec.add(r as usize) = z1_blend_16(res0, res1, a_mbase_x, max_base_x256, base);
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z1_16xN_internal_avx2(
    N: i32,
    dstvec: *mut __m256i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 16`, and `dstvec` points to `N` writable `__m256i`s.
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (16 + N) - 1;
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dstvec.add(i as usize) = a_mbase_x;
            }
            return;
        }
        let shift = _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        let a0 = _mm256_loadu_si256(above.offset(base as isize) as *const __m256i);
        let a1 = _mm256_loadu_si256(above.offset(base as isize + 1) as *const __m256i);
        *dstvec.add(r as usize) =
            z1_16_16bit_chunk(a0, a1, a_mbase_x, max_base_x256, a16, shift, base);
        x += dx;
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z1_16xN_avx2(
    N: i32,
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 16 `u16`s at `stride`, and `above` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 64];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    }
    for i in 0..N {
        _mm256_storeu_si256(
            dst.offset(stride * i as isize) as *mut __m256i,
            dstvec[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
    N: i32,
    dstvec: *mut __m256i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 32`, and `dstvec` points to `2 * N` writable `__m256i`s.
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (32 + N) - 1;
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dstvec.add(i as usize) = a_mbase_x;
                *dstvec.add((i + N) as usize) = a_mbase_x;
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
                    _mm_loadu_si128(above.offset((base + j) as isize) as *const __m128i),
                    _mm_loadu_si128(above.offset((base + 1 + j) as isize) as *const __m128i),
                    a16,
                    shift,
                );
                let res_hi = if mdif > 8 {
                    interp_8_32bit_to_16bit(
                        _mm_loadu_si128(above.offset((base + 8 + j) as isize) as *const __m128i),
                        _mm_loadu_si128(above.offset((base + 9 + j) as isize) as *const __m128i),
                        a16,
                        shift,
                    )
                } else {
                    a_mbase_x
                };
                z1_blend_16(res0, res_hi, a_mbase_x, max_base_x256, base + j)
            };
            if j == 0 {
                *dstvec.add(r as usize) = res1;
            } else {
                *dstvec.add((r + N) as usize) = res1;
            }
        }
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z1_32xN_internal_avx2(
    N: i32,
    dstvec: *mut __m256i,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `above` covers indices up to `max_base_x + 32`, and `dstvec` points to `2 * N` writable `__m256i`s.
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (32 + N) - 1;
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..N {
                *dstvec.add(i as usize) = a_mbase_x;
                *dstvec.add((i + N) as usize) = a_mbase_x;
            }
            return;
        }
        let shift = _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        for j in (0..32).step_by(16) {
            let res = if max_base_x - (base + j) <= 0 {
                a_mbase_x
            } else {
                let a0 = _mm256_loadu_si256(above.offset((base + j) as isize) as *const __m256i);
                let a1 =
                    _mm256_loadu_si256(above.offset((base + 1 + j) as isize) as *const __m256i);
                z1_16_16bit_chunk(a0, a1, a_mbase_x, max_base_x256, a16, shift, base + j)
            };
            if j == 0 {
                *dstvec.add(r as usize) = res;
            } else {
                *dstvec.add((r + N) as usize) = res;
            }
        }
        x += dx;
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z1_32xN_avx2(
    N: i32,
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 32 `u16`s at `stride`, and `above` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 128];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            N,
            dstvec.as_mut_ptr(),
            above,
            upsample_above,
            dx,
        );
    }
    for i in 0..N {
        _mm256_storeu_si256(
            dst.offset(stride * i as isize) as *mut __m256i,
            dstvec[i as usize],
        );
        _mm256_storeu_si256(
            dst.offset(stride * i as isize + 16) as *mut __m256i,
            dstvec[(i + N) as usize],
        );
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_32bit_z1_64xN_avx2(
    N: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 64 `u16`s at `stride`, and `above` covers the directional reference extent.
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (64 + N) - 1;
    let a16 = _mm256_set1_epi32(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for _i in r..N {
                _mm256_storeu_si256(dst as *mut __m256i, a_mbase_x);
                _mm256_storeu_si256(dst.add(16) as *mut __m256i, a_mbase_x);
                _mm256_storeu_si256(dst.add(32) as *mut __m256i, a_mbase_x);
                _mm256_storeu_si256(dst.add(48) as *mut __m256i, a_mbase_x);
                dst = dst.offset(stride);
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
                    _mm_loadu_si128(above.offset((base + j) as isize) as *const __m128i),
                    _mm_loadu_si128(above.offset((base + 1 + j) as isize) as *const __m128i),
                    a16,
                    shift,
                );
                let res_hi = if mdif > 8 {
                    interp_8_32bit_to_16bit(
                        _mm_loadu_si128(above.offset((base + 8 + j) as isize) as *const __m128i),
                        _mm_loadu_si128(above.offset((base + 9 + j) as isize) as *const __m128i),
                        a16,
                        shift,
                    )
                } else {
                    a_mbase_x
                };
                z1_blend_16(res0, res_hi, a_mbase_x, max_base_x256, base + j)
            };
            _mm256_storeu_si256(dst.add(j as usize) as *mut __m256i, res1);
        }
        x += dx;
        dst = dst.offset(stride);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z1_64xN_avx2(
    N: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 64 `u16`s at `stride`, and `above` covers the directional reference extent.
    let _ = upsample_above;
    let frac_bits = 6;
    let max_base_x = (64 + N) - 1;
    let a16 = _mm256_set1_epi16(16);
    let a_mbase_x = _mm256_set1_epi16(*above.offset(max_base_x as isize) as i16);
    let max_base_x256 = _mm256_set1_epi16(max_base_x as i16);
    let c3f = _mm256_set1_epi16(0x3f);

    let mut x = dx;
    for r in 0..N {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for _i in r..N {
                _mm256_storeu_si256(dst as *mut __m256i, a_mbase_x);
                _mm256_storeu_si256(dst.add(16) as *mut __m256i, a_mbase_x);
                _mm256_storeu_si256(dst.add(32) as *mut __m256i, a_mbase_x);
                _mm256_storeu_si256(dst.add(48) as *mut __m256i, a_mbase_x);
                dst = dst.offset(stride);
            }
            return;
        }
        let shift = _mm256_srli_epi16::<1>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
        for j in (0..64).step_by(16) {
            let res = if max_base_x - (base + j) <= 0 {
                a_mbase_x
            } else {
                let a0 = _mm256_loadu_si256(above.offset((base + j) as isize) as *const __m256i);
                let a1 =
                    _mm256_loadu_si256(above.offset((base + 1 + j) as isize) as *const __m256i);
                z1_16_16bit_chunk(a0, a1, a_mbase_x, max_base_x256, a16, shift, base + j)
            };
            _mm256_storeu_si256(dst.add(j as usize) as *mut __m256i, res);
        }
        x += dx;
        dst = dst.offset(stride);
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
    left: *const u16,
    upsample_above: i32,
    dx: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `bh` writable rows of `bw` `u16`s at `stride`, and `above` covers the directional reference extent.
    let _ = left;
    let _ = dy;

    match bw {
        4 => highbd_dr_prediction_z1_4xN_avx2(bh, dst, stride, above, upsample_above, dx, bd),
        8 => highbd_dr_prediction_z1_8xN_avx2(bh, dst, stride, above, upsample_above, dx, bd),
        16 => highbd_dr_prediction_z1_16xN_avx2(bh, dst, stride, above, upsample_above, dx, bd),
        32 => highbd_dr_prediction_z1_32xN_avx2(bh, dst, stride, above, upsample_above, dx, bd),
        64 => {
            if bd < 12 {
                highbd_dr_prediction_z1_64xN_avx2(bh, dst, stride, above, upsample_above, dx);
            } else {
                highbd_dr_prediction_32bit_z1_64xN_avx2(bh, dst, stride, above, upsample_above, dx);
            }
        }
        _ => {}
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_transpose_TX_16X16(
    src: *const u16,
    pitchSrc: isize,
    dst: *mut u16,
    pitchDst: isize,
) {
    // SAFETY: Caller guarantees AVX2 is available, `src` has 16 readable rows of 16 `u16`s at `pitchSrc`, and `dst` has 16 writable rows of 16 `u16`s at `pitchDst`.
    let mut r = [_mm256_setzero_si256(); 16];
    for j in 0..16 {
        r[j] = _mm256_loadu_si256(src.offset(j as isize * pitchSrc) as *const __m256i);
    }
    let d = highbd_transpose16x16_avx2(&r);
    for j in 0..16 {
        _mm256_storeu_si256(dst.offset(j as isize * pitchDst) as *mut __m256i, d[j]);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_transpose(
    src: *const u16,
    pitchSrc: isize,
    dst: *mut u16,
    pitchDst: isize,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `width`/`height` are multiples of 16, and `src`/`dst` cover `width x height` transposed `u16` blocks at their strides.
    let mut j = 0;
    while j < height {
        let mut i = 0;
        while i < width {
            highbd_transpose_TX_16X16(
                src.offset(i as isize * pitchSrc + j as isize),
                pitchSrc,
                dst.offset(j as isize * pitchDst + i as isize),
                pitchDst,
            );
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_32bit_z2_Nx4_avx2(
    N: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 4 `u16`s at `stride`, and `above`/`left` cover the directional reference extents.
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi32(16);
    let c3f = _mm_set1_epi32(0x3f);
    let min_base_y128 = _mm_set1_epi32(min_base_y);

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
            let a0_x128 =
                _mm_loadu_si128(above.offset((base_x + base_shift) as isize) as *const __m128i);
            z2_nx4_32bit_x(a0_x128, base_shift, y, dx, upsample_above, c3f)
        };
        let (a0_y, a1_y, y_c128) = if base_x < min_base_x {
            let (yc, bc) = z2_nx4_32bit_y_idx(r, dy, frac_bits_y, min_base_y128);
            (
                _mm_setr_epi32(
                    *left.offset(bc[0] as isize) as i32,
                    *left.offset(bc[1] as isize) as i32,
                    *left.offset(bc[2] as isize) as i32,
                    *left.offset(bc[3] as isize) as i32,
                ),
                _mm_setr_epi32(
                    *left.offset(bc[0] as isize + 1) as i32,
                    *left.offset(bc[1] as isize + 1) as i32,
                    *left.offset(bc[2] as isize + 1) as i32,
                    *left.offset(bc[3] as isize + 1) as i32,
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
        _mm_storel_epi64(dst as *mut __m128i, resxy);
        dst = dst.offset(stride);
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z2_Nx4_avx2(
    N: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 4 `u16`s at `stride`, and `above`/`left` cover the directional reference extents.
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    debug_assert!(dx > 0);
    let a16 = _mm256_set1_epi16(16);
    let c3f = _mm_set1_epi16(0x3f);
    let min_base_y128 = _mm_set1_epi16(min_base_y as i16);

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
            let a0_x128 =
                _mm_loadu_si128(above.offset((base_x + base_shift) as isize) as *const __m128i);
            z2_nx4_16bit_x(a0_x128, base_shift, y, dx, upsample_above, c3f)
        };
        let (a0_y, a1_y, y_c128) = if base_x < min_base_x {
            let (yc, bc) = z2_nx4_16bit_y_idx(r, dy, frac_bits_y, min_base_y128);
            (
                _mm_setr_epi16(
                    *left.offset(bc[0] as isize) as i16,
                    *left.offset(bc[1] as isize) as i16,
                    *left.offset(bc[2] as isize) as i16,
                    *left.offset(bc[3] as isize) as i16,
                    0,
                    0,
                    0,
                    0,
                ),
                _mm_setr_epi16(
                    *left.offset(bc[0] as isize + 1) as i16,
                    *left.offset(bc[1] as isize + 1) as i16,
                    *left.offset(bc[2] as isize + 1) as i16,
                    *left.offset(bc[3] as isize + 1) as i16,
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
        _mm_storel_epi64(dst as *mut __m128i, resxy);
        dst = dst.offset(stride);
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_32bit_z2_Nx8_avx2(
    N: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 8 `u16`s at `stride`, and `above`/`left` cover the directional reference extents.
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let a16 = _mm256_set1_epi32(16);
    let c3f = _mm256_set1_epi32(0x3f);
    let min_base_y256 = _mm256_set1_epi32(min_base_y);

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
            let a0_raw =
                _mm_loadu_si128(above.offset((base_x + base_shift) as isize) as *const __m128i);
            let a1_raw = if upsample_above != 0 {
                _mm_loadu_si128(above.offset((base_x + 8 + base_shift) as isize) as *const __m128i)
            } else {
                _mm_loadu_si128(above.offset((base_x + 1 + base_shift) as isize) as *const __m128i)
            };
            z2_nx8_32bit_x(a0_raw, a1_raw, base_shift, y, dx, upsample_above, c3f, a16)
        };
        let resy = if base_x < min_base_x {
            let (y_c256, bc) = z2_nx8_32bit_y_idx(r, dy, frac_bits_y, min_base_y256);
            let a0_y_128 = _mm_setr_epi16(
                *left.offset(bc[0] as isize) as i16,
                *left.offset(bc[1] as isize) as i16,
                *left.offset(bc[2] as isize) as i16,
                *left.offset(bc[3] as isize) as i16,
                *left.offset(bc[4] as isize) as i16,
                *left.offset(bc[5] as isize) as i16,
                *left.offset(bc[6] as isize) as i16,
                *left.offset(bc[7] as isize) as i16,
            );
            let a1_y_128 = _mm_setr_epi16(
                *left.offset(bc[0] as isize + 1) as i16,
                *left.offset(bc[1] as isize + 1) as i16,
                *left.offset(bc[2] as isize + 1) as i16,
                *left.offset(bc[3] as isize + 1) as i16,
                *left.offset(bc[4] as isize + 1) as i16,
                *left.offset(bc[5] as isize + 1) as i16,
                *left.offset(bc[6] as isize + 1) as i16,
                *left.offset(bc[7] as isize + 1) as i16,
            );
            z2_nx8_32bit_y_interp(a0_y_128, a1_y_128, y_c256, upsample_left, c3f, a16)
        } else {
            resx
        };
        let resxy = _mm_blendv_epi8(resx, resy, base_mask128(base_min_diff));
        _mm_storeu_si128(dst as *mut __m128i, resxy);
        dst = dst.offset(stride);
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z2_Nx8_avx2(
    N: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `N` writable rows of 8 `u16`s at `stride`, and `above`/`left` cover the directional reference extents.
    let min_base_x = -(1 << upsample_above);
    let min_base_y = -(1 << upsample_left);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let a16 = _mm256_set1_epi16(16);
    let c3f = _mm_set1_epi16(0x3f);
    let min_base_y128 = _mm_set1_epi16(min_base_y as i16);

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
            let a0_raw =
                _mm_loadu_si128(above.offset((base_x + base_shift) as isize) as *const __m128i);
            let a1_raw = if upsample_above != 0 {
                _mm_loadu_si128(above.offset((base_x + 8 + base_shift) as isize) as *const __m128i)
            } else {
                _mm_loadu_si128(above.offset((base_x + 1 + base_shift) as isize) as *const __m128i)
            };
            z2_nx8_16bit_x(a0_raw, a1_raw, base_shift, y, dx, upsample_above, c3f)
        };
        let (a0_y, a1_y, y_c128) = if base_x < min_base_x {
            let (yc, bc) = z2_nx8_16bit_y_idx(r, dy, frac_bits_y, min_base_y128);
            (
                _mm_setr_epi16(
                    *left.offset(bc[0] as isize) as i16,
                    *left.offset(bc[1] as isize) as i16,
                    *left.offset(bc[2] as isize) as i16,
                    *left.offset(bc[3] as isize) as i16,
                    *left.offset(bc[4] as isize) as i16,
                    *left.offset(bc[5] as isize) as i16,
                    *left.offset(bc[6] as isize) as i16,
                    *left.offset(bc[7] as isize) as i16,
                ),
                _mm_setr_epi16(
                    *left.offset(bc[0] as isize + 1) as i16,
                    *left.offset(bc[1] as isize + 1) as i16,
                    *left.offset(bc[2] as isize + 1) as i16,
                    *left.offset(bc[3] as isize + 1) as i16,
                    *left.offset(bc[4] as isize + 1) as i16,
                    *left.offset(bc[5] as isize + 1) as i16,
                    *left.offset(bc[6] as isize + 1) as i16,
                    *left.offset(bc[7] as isize + 1) as i16,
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
        _mm_storeu_si128(dst as *mut __m128i, resxy);
        dst = dst.offset(stride);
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_32bit_z2_HxW_avx2(
    H: i32,
    W: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `H` writable rows of `W` `u16`s at `stride`, and `above`/`left` cover the directional reference extents.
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
                    _mm_loadu_si128(above.offset((base_x + base_shift) as isize) as *const __m128i),
                    _mm_loadu_si128(
                        above.offset((base_x + base_shift + 1) as isize) as *const __m128i
                    ),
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
                    _mm_loadu_si128(
                        above.offset((base_x + base_shift8 + 8) as isize) as *const __m128i
                    ),
                    _mm_loadu_si128(
                        above.offset((base_x + base_shift8 + 9) as isize) as *const __m128i
                    ),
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
                        *left.offset(bc[0] as isize) as i16,
                        *left.offset(bc[1] as isize) as i16,
                        *left.offset(bc[2] as isize) as i16,
                        *left.offset(bc[3] as isize) as i16,
                        *left.offset(bc[4] as isize) as i16,
                        *left.offset(bc[5] as isize) as i16,
                        *left.offset(bc[6] as isize) as i16,
                        *left.offset(bc[7] as isize) as i16,
                    ),
                    _mm_setr_epi16(
                        *left.offset(bc[0] as isize + 1) as i16,
                        *left.offset(bc[1] as isize + 1) as i16,
                        *left.offset(bc[2] as isize + 1) as i16,
                        *left.offset(bc[3] as isize + 1) as i16,
                        *left.offset(bc[4] as isize + 1) as i16,
                        *left.offset(bc[5] as isize + 1) as i16,
                        *left.offset(bc[6] as isize + 1) as i16,
                        *left.offset(bc[7] as isize + 1) as i16,
                    ),
                    a16,
                    _mm256_srli_epi32::<1>(_mm256_and_si256(y_c256, c3f)),
                );
                let resy1 = interp_8_32bit_to_16bit(
                    _mm_setr_epi16(
                        *left.offset(bc[8] as isize) as i16,
                        *left.offset(bc[9] as isize) as i16,
                        *left.offset(bc[10] as isize) as i16,
                        *left.offset(bc[11] as isize) as i16,
                        *left.offset(bc[12] as isize) as i16,
                        *left.offset(bc[13] as isize) as i16,
                        *left.offset(bc[14] as isize) as i16,
                        *left.offset(bc[15] as isize) as i16,
                    ),
                    _mm_setr_epi16(
                        *left.offset(bc[8] as isize + 1) as i16,
                        *left.offset(bc[9] as isize + 1) as i16,
                        *left.offset(bc[10] as isize + 1) as i16,
                        *left.offset(bc[11] as isize + 1) as i16,
                        *left.offset(bc[12] as isize + 1) as i16,
                        *left.offset(bc[13] as isize + 1) as i16,
                        *left.offset(bc[14] as isize + 1) as i16,
                        *left.offset(bc[15] as isize + 1) as i16,
                    ),
                    a16,
                    _mm256_srli_epi32::<1>(_mm256_and_si256(y_c_1_256, c3f)),
                );
                _mm256_inserti128_si256::<1>(resy0, _mm256_castsi256_si128(resy1))
            } else {
                _mm256_setzero_si256()
            };

            let resxy = _mm256_blendv_epi8(resx, resy, base_mask256(base_min_diff));
            _mm256_storeu_si256(dst.add(j as usize) as *mut __m256i, resxy);
            j += 16;
        }
        dst = dst.offset(stride);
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

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z2_HxW_avx2(
    H: i32,
    W: i32,
    mut dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `H` writable rows of `W` `u16`s at `stride`, and `above`/`left` cover the directional reference extents.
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
                    _mm_loadu_si128(above.offset((base_x + base_shift) as isize) as *const __m128i),
                    _mm_loadu_si128(
                        above.offset((base_x + base_shift + 1) as isize) as *const __m128i
                    ),
                )
            } else {
                (_mm_setzero_si128(), _mm_setzero_si128())
            };
            let base_shift1 = if base_shift > 8 { base_shift - 8 } else { 0 };
            let (a0_hi, a1_hi) = if base_shift1 < 8 {
                (
                    _mm_loadu_si128(
                        above.offset((base_x + base_shift1 + 8) as isize) as *const __m128i
                    ),
                    _mm_loadu_si128(
                        above.offset((base_x + base_shift1 + 9) as isize) as *const __m128i
                    ),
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
                    *left.offset(bc0[0] as isize) as i16,
                    *left.offset(bc0[1] as isize) as i16,
                    *left.offset(bc0[2] as isize) as i16,
                    *left.offset(bc0[3] as isize) as i16,
                    *left.offset(bc0[4] as isize) as i16,
                    *left.offset(bc0[5] as isize) as i16,
                    *left.offset(bc0[6] as isize) as i16,
                    *left.offset(bc0[7] as isize) as i16,
                    *left.offset(bc0[8] as isize) as i16,
                    *left.offset(bc0[9] as isize) as i16,
                    *left.offset(bc0[10] as isize) as i16,
                    *left.offset(bc0[11] as isize) as i16,
                    *left.offset(bc0[12] as isize) as i16,
                    *left.offset(bc0[13] as isize) as i16,
                    *left.offset(bc0[14] as isize) as i16,
                    *left.offset(bc0[15] as isize) as i16,
                );
                let a1_y = _mm256_setr_epi16(
                    *left.offset(bc1[0] as isize) as i16,
                    *left.offset(bc1[1] as isize) as i16,
                    *left.offset(bc1[2] as isize) as i16,
                    *left.offset(bc1[3] as isize) as i16,
                    *left.offset(bc1[4] as isize) as i16,
                    *left.offset(bc1[5] as isize) as i16,
                    *left.offset(bc1[6] as isize) as i16,
                    *left.offset(bc1[7] as isize) as i16,
                    *left.offset(bc1[8] as isize) as i16,
                    *left.offset(bc1[9] as isize) as i16,
                    *left.offset(bc1[10] as isize) as i16,
                    *left.offset(bc1[11] as isize) as i16,
                    *left.offset(bc1[12] as isize) as i16,
                    *left.offset(bc1[13] as isize) as i16,
                    *left.offset(bc1[14] as isize) as i16,
                    *left.offset(bc1[15] as isize) as i16,
                );
                z2_hxw_16bit_y_interp(a0_y, a1_y, y_c256, c3f, a16)
            } else {
                _mm256_setzero_si256()
            };
            let resxy = _mm256_blendv_epi8(resx, resy, base_mask256(base_min_diff));
            _mm256_storeu_si256(dst.add(j as usize) as *mut __m256i, resxy);
            j += 16;
        }
        dst = dst.offset(stride);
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
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `bh` writable rows of `bw` `u16`s at `stride`, and `above`/`left` cover the directional reference extents.
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);
    match bw {
        4 => {
            if bd < 12 {
                highbd_dr_prediction_z2_Nx4_avx2(
                    bh,
                    dst,
                    stride,
                    above,
                    left,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                );
            } else {
                highbd_dr_prediction_32bit_z2_Nx4_avx2(
                    bh,
                    dst,
                    stride,
                    above,
                    left,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                );
            }
        }
        8 => {
            if bd < 12 {
                highbd_dr_prediction_z2_Nx8_avx2(
                    bh,
                    dst,
                    stride,
                    above,
                    left,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                );
            } else {
                highbd_dr_prediction_32bit_z2_Nx8_avx2(
                    bh,
                    dst,
                    stride,
                    above,
                    left,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                );
            }
        }
        _ => {
            if bd < 12 {
                highbd_dr_prediction_z2_HxW_avx2(
                    bh,
                    bw,
                    dst,
                    stride,
                    above,
                    left,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                );
            } else {
                highbd_dr_prediction_32bit_z2_HxW_avx2(
                    bh,
                    bw,
                    dst,
                    stride,
                    above,
                    left,
                    upsample_above,
                    upsample_left,
                    dx,
                    dy,
                );
            }
        }
    }
}

// Directional prediction, zone 3 functions
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_4x4_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 4 writable rows of 4 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 4];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(4, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            4,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose4x8_8x4_low_sse2_val(dstvec[0], dstvec[1], dstvec[2], dstvec[3]);
    for i in 0..4 {
        _mm_storel_epi64(dst.offset(i as isize * stride) as *mut __m128i, d[i]);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_8x8_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 8 writable rows of 8 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 8];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            8,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose8x8_sse2_val(dstvec);
    for i in 0..8 {
        _mm_storeu_si128(dst.offset(i as isize * stride) as *mut __m128i, d[i]);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_4x8_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 8 writable rows of 4 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 4];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(4, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            4,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose4x8_8x4_sse2_val(dstvec);
    for i in 0..8 {
        _mm_storel_epi64(dst.offset(i as isize * stride) as *mut __m128i, d[i]);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_8x4_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 4 writable rows of 8 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 8];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            8,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose8x8_low_sse2_val(dstvec);
    for i in 0..4 {
        _mm_storeu_si128(dst.offset(i as isize * stride) as *mut __m128i, d[i]);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_8x16_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 16 writable rows of 8 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 8];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            8,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose8x16_16x8_avx2(&dstvec);
    for i in 0..8 {
        _mm_storeu_si128(
            dst.offset(i as isize * stride) as *mut __m128i,
            _mm256_castsi256_si128(d[i]),
        );
    }
    for i in 8..16 {
        _mm_storeu_si128(
            dst.offset(i as isize * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d[i - 8]),
        );
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_16x8_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 8 writable rows of 16 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(16, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            16,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d0 = highbd_transpose8x8_sse2_val(dstvec[0..8].try_into().unwrap());
    let d1 = highbd_transpose8x8_sse2_val(dstvec[8..16].try_into().unwrap());
    for i in 0..8 {
        _mm_storeu_si128(dst.offset(i as isize * stride) as *mut __m128i, d0[i]);
        _mm_storeu_si128(dst.offset(i as isize * stride + 8) as *mut __m128i, d1[i]);
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_4x16_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 16 writable rows of 4 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 4];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(4, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            4,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose4x16_avx2(&dstvec);
    for i in 0..4 {
        _mm_storel_epi64(
            dst.offset(i as isize * stride) as *mut __m128i,
            _mm256_castsi256_si128(d[i]),
        );
        let d1 = _mm256_bsrli_epi128::<8>(d[i]);
        _mm_storel_epi64(
            dst.offset((i as isize + 4) * stride) as *mut __m128i,
            _mm256_castsi256_si128(d1),
        );
        _mm_storel_epi64(
            dst.offset((i as isize + 8) * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d[i]),
        );
        _mm_storel_epi64(
            dst.offset((i as isize + 12) * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d1),
        );
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_16x4_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 4 writable rows of 16 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_4xN_internal_avx2(16, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_4xN_internal_avx2(
            16,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose16x4_8x8_sse2(&dstvec);
    for r in 0..4 {
        _mm_storeu_si128(dst.offset(r as isize * stride) as *mut __m128i, d[2 * r]);
        _mm_storeu_si128(
            dst.offset(r as isize * stride + 8) as *mut __m128i,
            d[2 * r + 1],
        );
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_8x32_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 32 writable rows of 8 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            8,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d0 = highbd_transpose8x16_16x8_avx2((&dstvec[0..8]).try_into().unwrap());
    let d1 = highbd_transpose8x16_16x8_avx2((&dstvec[8..16]).try_into().unwrap());
    for i in 0..8 {
        _mm_storeu_si128(
            dst.offset(i as isize * stride) as *mut __m128i,
            _mm256_castsi256_si128(d0[i]),
        );
        _mm_storeu_si128(
            dst.offset((i as isize + 8) * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d0[i]),
        );
        _mm_storeu_si128(
            dst.offset((i as isize + 16) * stride) as *mut __m128i,
            _mm256_castsi256_si128(d1[i]),
        );
        _mm_storeu_si128(
            dst.offset((i as isize + 24) * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d1[i]),
        );
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_32x8_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 8 writable rows of 32 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm_setzero_si128(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_8xN_internal_avx2(32, dstvec.as_mut_ptr(), left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_8xN_internal_avx2(
            32,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d0 = highbd_transpose8x8_sse2_val(dstvec[0..8].try_into().unwrap());
    let d1 = highbd_transpose8x8_sse2_val(dstvec[8..16].try_into().unwrap());
    let d2 = highbd_transpose8x8_sse2_val(dstvec[16..24].try_into().unwrap());
    let d3 = highbd_transpose8x8_sse2_val(dstvec[24..32].try_into().unwrap());
    for i in 0..8 {
        _mm_storeu_si128(dst.offset(i as isize * stride) as *mut __m128i, d0[i]);
        _mm_storeu_si128(dst.offset(i as isize * stride + 8) as *mut __m128i, d1[i]);
        _mm_storeu_si128(dst.offset(i as isize * stride + 16) as *mut __m128i, d2[i]);
        _mm_storeu_si128(dst.offset(i as isize * stride + 24) as *mut __m128i, d3[i]);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_16x16_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 16 writable rows of 16 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 16];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            16,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            16,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let d = highbd_transpose16x16_avx2(&dstvec);
    for i in 0..16 {
        _mm256_storeu_si256(dst.offset(i as isize * stride) as *mut __m256i, d[i]);
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_32x32_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 32 writable rows of 32 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 64];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(
            32,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            32,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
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
            _mm256_storeu_si256(
                dst.offset((j as isize + row_off) * stride + col_off) as *mut __m256i,
                d[j],
            );
        }
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_64x64_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 64 writable rows of 64 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstT: Aligned16<[u16; 64 * 64]> = Aligned16([0; 64 * 64]);
    if bd < 12 {
        highbd_dr_prediction_z1_64xN_avx2(64, dstT.0.as_mut_ptr(), 64, left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_64xN_avx2(
            64,
            dstT.0.as_mut_ptr(),
            64,
            left,
            upsample_left,
            dy,
        );
    }
    highbd_transpose(dstT.0.as_ptr(), 64, dst, stride, 64, 64);
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_16x32_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 32 writable rows of 16 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_32xN_internal_avx2(
            16,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    } else {
        highbd_dr_prediction_32bit_z1_32xN_internal_avx2(
            16,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    let mut d = [_mm256_setzero_si256(); 32];
    for base in (0..32).step_by(8) {
        let t = highbd_transpose8x16_16x8_avx2((&dstvec[base..base + 8]).try_into().unwrap());
        d[base..base + 8].copy_from_slice(&t);
    }
    for j in (0..32).step_by(16) {
        for i in 0..8 {
            _mm_storeu_si128(
                dst.offset((i + j) as isize * stride) as *mut __m128i,
                _mm256_castsi256_si128(d[i + j]),
            );
            _mm_storeu_si128(
                dst.offset((i + j) as isize * stride + 8) as *mut __m128i,
                _mm256_castsi256_si128(d[i + j + 8]),
            );
        }
        for i in 8..16 {
            _mm256_storeu_si256(
                dst.offset((i + j) as isize * stride) as *mut __m256i,
                _mm256_inserti128_si256::<0>(d[i + j], _mm256_extracti128_si256::<1>(d[i + j - 8])),
            );
        }
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_32x16_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 16 writable rows of 32 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 32];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            32,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            32,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    for i in (0..32).step_by(16) {
        let d = highbd_transpose16x16_avx2((&dstvec[i..i + 16]).try_into().unwrap());
        for j in 0..16 {
            _mm256_storeu_si256(
                dst.offset(j as isize * stride + i as isize) as *mut __m256i,
                d[j],
            );
        }
    }
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_32x64_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 64 writable rows of 32 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstT: [u16; 64 * 32] = [0; 64 * 32];
    if bd < 12 {
        highbd_dr_prediction_z1_64xN_avx2(32, dstT.as_mut_ptr(), 64, left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_64xN_avx2(32, dstT.as_mut_ptr(), 64, left, upsample_left, dy);
    }
    highbd_transpose(dstT.as_ptr(), 64, dst, stride, 32, 64);
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_64x32_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 32 writable rows of 64 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstT: Aligned16<[u16; 32 * 64]> = Aligned16([0; 32 * 64]);
    highbd_dr_prediction_z1_32xN_avx2(64, dstT.0.as_mut_ptr(), 32, left, upsample_left, dy, bd);
    highbd_transpose(dstT.0.as_ptr(), 32, dst, stride, 64, 32);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_16x64_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 64 writable rows of 16 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstT: Aligned16<[u16; 64 * 16]> = Aligned16([0; 64 * 16]);
    if bd < 12 {
        highbd_dr_prediction_z1_64xN_avx2(16, dstT.0.as_mut_ptr(), 64, left, upsample_left, dy);
    } else {
        highbd_dr_prediction_32bit_z1_64xN_avx2(
            16,
            dstT.0.as_mut_ptr(),
            64,
            left,
            upsample_left,
            dy,
        );
    }
    highbd_transpose(dstT.0.as_ptr(), 64, dst, stride, 16, 64);
}

#[target_feature(enable = "avx2")]
unsafe fn highbd_dr_prediction_z3_64x16_avx2(
    dst: *mut u16,
    stride: isize,
    left: *const u16,
    upsample_left: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has 16 writable rows of 64 `u16`s at `stride`, and `left` covers the directional reference extent.
    let mut dstvec = [_mm256_setzero_si256(); 64];
    if bd < 12 {
        highbd_dr_prediction_z1_16xN_internal_avx2(
            64,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    } else {
        highbd_dr_prediction_32bit_z1_16xN_internal_avx2(
            64,
            dstvec.as_mut_ptr(),
            left,
            upsample_left,
            dy,
        );
    }
    for i in (0..64).step_by(16) {
        let d = highbd_transpose16x16_avx2((&dstvec[i..i + 16]).try_into().unwrap());
        for j in 0..16 {
            _mm256_storeu_si256(
                dst.offset(j as isize * stride + i as isize) as *mut __m256i,
                d[j],
            );
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z3_avx2(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees AVX2 is available, `dst` has `bh` writable rows of `bw` `u16`s at `stride`, and `left` covers the directional reference extent.
    let _ = above;
    let _ = dx;

    debug_assert!(dx == 1);
    debug_assert!(dy > 0);
    if bw == bh {
        match bw {
            4 => highbd_dr_prediction_z3_4x4_avx2(dst, stride, left, upsample_left, dy, bd),
            8 => highbd_dr_prediction_z3_8x8_avx2(dst, stride, left, upsample_left, dy, bd),
            16 => highbd_dr_prediction_z3_16x16_avx2(dst, stride, left, upsample_left, dy, bd),
            32 => highbd_dr_prediction_z3_32x32_avx2(dst, stride, left, upsample_left, dy, bd),
            64 => highbd_dr_prediction_z3_64x64_avx2(dst, stride, left, upsample_left, dy, bd),
            _ => {}
        }
    } else if bw < bh {
        if bw + bw == bh {
            match bw {
                4 => highbd_dr_prediction_z3_4x8_avx2(dst, stride, left, upsample_left, dy, bd),
                8 => highbd_dr_prediction_z3_8x16_avx2(dst, stride, left, upsample_left, dy, bd),
                16 => highbd_dr_prediction_z3_16x32_avx2(dst, stride, left, upsample_left, dy, bd),
                32 => highbd_dr_prediction_z3_32x64_avx2(dst, stride, left, upsample_left, dy, bd),
                _ => {}
            }
        } else {
            match bw {
                4 => highbd_dr_prediction_z3_4x16_avx2(dst, stride, left, upsample_left, dy, bd),
                8 => highbd_dr_prediction_z3_8x32_avx2(dst, stride, left, upsample_left, dy, bd),
                16 => highbd_dr_prediction_z3_16x64_avx2(dst, stride, left, upsample_left, dy, bd),
                _ => {}
            }
        }
    } else if bh + bh == bw {
        match bh {
            4 => highbd_dr_prediction_z3_8x4_avx2(dst, stride, left, upsample_left, dy, bd),
            8 => highbd_dr_prediction_z3_16x8_avx2(dst, stride, left, upsample_left, dy, bd),
            16 => highbd_dr_prediction_z3_32x16_avx2(dst, stride, left, upsample_left, dy, bd),
            32 => highbd_dr_prediction_z3_64x32_avx2(dst, stride, left, upsample_left, dy, bd),
            _ => {}
        }
    } else {
        match bh {
            4 => highbd_dr_prediction_z3_16x4_avx2(dst, stride, left, upsample_left, dy, bd),
            8 => highbd_dr_prediction_z3_32x8_avx2(dst, stride, left, upsample_left, dy, bd),
            16 => highbd_dr_prediction_z3_64x16_avx2(dst, stride, left, upsample_left, dy, bd),
            _ => {}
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
fn dc_sum_64_simd_1(x0: __m256i, x1: __m256i, y0_out: &mut __m256i, u0_out: &mut __m256i) {
    let zero: __m256i = _mm256_setzero_si256();
    let mut y0: __m256i = _mm256_sad_epu8(x0, zero);
    let mut y1: __m256i = _mm256_sad_epu8(x1, zero);
    y0 = _mm256_add_epi64(y0, y1);
    let mut u0: __m256i = _mm256_permute2x128_si256::<1>(y0, y0);
    y0 = _mm256_add_epi64(u0, y0);
    u0 = _mm256_unpackhi_epi64(y0, y0);
    *y0_out = y0;
    *u0_out = u0;
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dc_sum_64(ref_: *const u8) -> __m256i {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`ref_`) are valid for the region and alignment accessed by `dc_sum_64`.
    let x0: __m256i = _mm256_loadu_si256(ref_ as *const __m256i);
    let x1: __m256i = _mm256_loadu_si256(ref_.offset(32) as *const __m256i);
    let mut y0: __m256i = _mm256_setzero_si256();
    let mut u0: __m256i = _mm256_setzero_si256();
    dc_sum_64_simd_1(x0, x1, &mut y0, &mut u0);
    return _mm256_add_epi16(y0, u0);
}

#[inline]
#[target_feature(enable = "avx2")]
fn dc_sum_32_simd_1(x: __m256i, y_out: &mut __m256i, u_out: &mut __m256i) {
    let zero: __m256i = _mm256_setzero_si256();
    let mut y: __m256i = _mm256_sad_epu8(x, zero);
    let mut u: __m256i = _mm256_permute2x128_si256::<1>(y, y);
    y = _mm256_add_epi64(u, y);
    u = _mm256_unpackhi_epi64(y, y);
    *y_out = y;
    *u_out = u;
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dc_sum_32(ref_: *const u8) -> __m256i {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`ref_`) are valid for the region and alignment accessed by `dc_sum_32`.
    let x: __m256i = _mm256_loadu_si256(ref_ as *const __m256i);
    let mut y: __m256i = _mm256_setzero_si256();
    let mut u: __m256i = _mm256_setzero_si256();
    dc_sum_32_simd_1(x, &mut y, &mut u);
    return _mm256_add_epi16(y, u);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn row_store_32xh(r: *const __m256i, height: i32, mut dst: *mut u8, stride: isize) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`r`, `dst`) are valid for the region and alignment accessed by `row_store_32xh`.
    for i in 0..height {
        _mm256_storeu_si256(dst as *mut __m256i, *r);
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn row_store_32x2xh(
    r0: *const __m256i,
    r1: *const __m256i,
    height: i32,
    mut dst: *mut u8,
    stride: isize,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`r0`, `r1`, `dst`) are valid for the region and alignment accessed by `row_store_32x2xh`.
    for i in 0..height {
        _mm256_storeu_si256(dst as *mut __m256i, *r0);
        _mm256_storeu_si256(dst.offset(32) as *mut __m256i, *r1);
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn row_store_64xh(r: *const __m256i, height: i32, mut dst: *mut u8, stride: isize) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`r`, `dst`) are valid for the region and alignment accessed by `row_store_64xh`.
    for i in 0..height {
        _mm256_storeu_si256(dst as *mut __m256i, *r);
        _mm256_storeu_si256(dst.offset(32) as *mut __m256i, *r);
        dst = dst.offset(stride);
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
fn aom_dc_predictor_32x32_avx2_simd_1(
    sum_above: __m256i,
    sum_left_out: &mut __m256i,
    row_out: &mut __m256i,
) {
    let mut sum_left: __m256i = *sum_left_out;
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum_left = _mm256_add_epi16(sum_left, thirtytwo);
    sum_left = _mm256_srai_epi16::<{ 6 }>(sum_left);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum_left, zero);
    *sum_left_out = sum_left;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_predictor_32x32_avx2`.
    let sum_above: __m256i = dc_sum_32(above);
    let mut sum_left: __m256i = dc_sum_32(left);
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_predictor_32x32_avx2_simd_1(sum_above, &mut sum_left, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 32, dst, stride);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_32x32_avx2_simd_1(sum_out: &mut __m256i, row_out: &mut __m256i) {
    let mut sum: __m256i = *sum_out;
    let sixteen: __m256i = _mm256_set1_epi16(16);
    sum = _mm256_add_epi16(sum, sixteen);
    sum = _mm256_srai_epi16::<{ 5 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    *sum_out = sum;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_top_predictor_32x32_avx2`.
    let mut sum: __m256i = dc_sum_32(above);
    let _ = left;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_32x32_avx2_simd_1(&mut sum, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 32, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_left_predictor_32x32_avx2`.
    let mut sum: __m256i = dc_sum_32(left);
    let _ = above;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_32x32_avx2_simd_1(&mut sum, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 32, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_128_predictor_32x32_avx2`.
    let _ = above;
    let _ = left;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_32xh(&raw const row, 32, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_v_predictor_32x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_v_predictor_32x32_avx2`.
    let row: __m256i = _mm256_loadu_si256(above as *const __m256i);
    let _ = left;
    row_store_32xh(&raw const row, 32, dst, stride);
}

// There are 32 rows togeter. This function does line:
// 0,1,2,3, and 16,17,18,19. The next call would do
// 4,5,6,7, and 20,21,22,23. So 4 times of calling
// would finish 32 rows.
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn h_predictor_32x8line(row: *const __m256i, mut dst: *mut u8, stride: isize) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`row`, `dst`) are valid for the region and alignment accessed by `h_predictor_32x8line`.
    let mut t: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let mut m: __m256i = _mm256_setzero_si256();
    let inc: __m256i = _mm256_set1_epi8(4);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 4 {
            t[i as usize] = _mm256_shuffle_epi8(*row, m);
            let mut r0: __m256i = _mm256_permute2x128_si256::<0>(t[i as usize], t[i as usize]);
            let mut r1: __m256i = _mm256_permute2x128_si256::<0x11>(t[i as usize], t[i as usize]);
            _mm256_storeu_si256(dst as *mut __m256i, r0);
            _mm256_storeu_si256(dst.offset(stride << 4) as *mut __m256i, r1);
            dst = dst.offset(stride);
            m = _mm256_add_epi8(m, inc);
            i += 1;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_h_predictor_32x32_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_h_predictor_32x32_avx2`.
    let _ = above;
    let left_col: __m256i = _mm256_loadu_si256(left as *const __m256i);
    let mut u: __m256i = _mm256_unpacklo_epi8(left_col, left_col);
    let mut v: __m256i = _mm256_unpacklo_epi8(u, u);
    h_predictor_32x8line(&raw mut v as *const __m256i, dst, stride);
    dst = dst.offset(stride << 2);
    v = _mm256_unpackhi_epi8(u, u);
    h_predictor_32x8line(&raw mut v as *const __m256i, dst, stride);
    dst = dst.offset(stride << 2);
    u = _mm256_unpackhi_epi8(left_col, left_col);
    v = _mm256_unpacklo_epi8(u, u);
    h_predictor_32x8line(&raw mut v as *const __m256i, dst, stride);
    dst = dst.offset(stride << 2);
    v = _mm256_unpackhi_epi8(u, u);
    h_predictor_32x8line(&raw mut v as *const __m256i, dst, stride);
}

// -----------------------------------------------------------------------------
// Rectangle
#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_32x16_avx2_simd_1(
    left_sum_out: &mut __m128i,
    top_sum: __m128i,
    row_out: &mut __m256i,
) {
    let mut left_sum: __m128i = *left_sum_out;
    left_sum = _mm_add_epi16(top_sum, left_sum);
    let mut sum: u16 = _mm_cvtsi128_si32(left_sum) as u16;
    sum += 24;
    sum /= 48;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    *left_sum_out = left_sum;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_predictor_32x16_avx2`.
    let top_sum: __m128i = dc_sum_32_sse2(above);
    let mut left_sum: __m128i = dc_sum_16_sse2(left);
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_predictor_32x16_avx2_simd_1(&mut left_sum, top_sum, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 16, dst, stride);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_32x64_avx2_simd_1(
    sum_above: __m256i,
    sum_left_out: &mut __m256i,
    row_out: &mut __m256i,
) {
    let mut sum_left: __m256i = *sum_left_out;
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let mut sum: u16 = _mm_cvtsi128_si32(_mm256_castsi256_si128(sum_left)) as u16;
    sum += 48;
    sum /= 96;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    *sum_left_out = sum_left;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_predictor_32x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_predictor_32x64_avx2`.
    let sum_above: __m256i = dc_sum_32(above);
    let mut sum_left: __m256i = dc_sum_64(left);
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_predictor_32x64_avx2_simd_1(sum_above, &mut sum_left, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 64, dst, stride);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_64x64_avx2_simd_1(
    sum_above: __m256i,
    sum_left_out: &mut __m256i,
    row_out: &mut __m256i,
) {
    let mut sum_left: __m256i = *sum_left_out;
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let mut sum: u16 = _mm_cvtsi128_si32(_mm256_castsi256_si128(sum_left)) as u16;
    sum += 64;
    sum /= 128;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    *sum_left_out = sum_left;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_predictor_64x64_avx2`.
    let sum_above: __m256i = dc_sum_64(above);
    let mut sum_left: __m256i = dc_sum_64(left);
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_predictor_64x64_avx2_simd_1(sum_above, &mut sum_left, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_predictor_64x32_avx2`.
    let sum_above: __m256i = dc_sum_64(above);
    let mut sum_left: __m256i = dc_sum_32(left);
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_predictor_32x64_avx2_simd_1(sum_above, &mut sum_left, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 32, dst, stride);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_predictor_64x16_avx2_simd_1(
    sum_above: __m256i,
    sum_left_out: &mut __m256i,
    row_out: &mut __m256i,
) {
    let mut sum_left: __m256i = *sum_left_out;
    sum_left = _mm256_add_epi16(sum_left, sum_above);
    let mut sum: u16 = _mm_cvtsi128_si32(_mm256_castsi256_si128(sum_left)) as u16;
    sum += 40;
    sum /= 80;
    let row: __m256i = _mm256_set1_epi8(sum as i8);
    *sum_left_out = sum_left;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_predictor_64x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_predictor_64x16_avx2`.
    let sum_above: __m256i = dc_sum_64(above);
    let mut sum_left: __m256i = _mm256_castsi128_si256(dc_sum_16_sse2(left));
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_predictor_64x16_avx2_simd_1(sum_above, &mut sum_left, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 16, dst, stride);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_top_predictor_32x16_avx2`.
    let mut sum: __m256i = dc_sum_32(above);
    let _ = left;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_32x32_avx2_simd_1(&mut sum, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 16, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_32x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_top_predictor_32x64_avx2`.
    let mut sum: __m256i = dc_sum_32(above);
    let _ = left;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_32x32_avx2_simd_1(&mut sum, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 64, dst, stride);
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_top_predictor_64x64_avx2_simd_1(sum_out: &mut __m256i, row_out: &mut __m256i) {
    let mut sum: __m256i = *sum_out;
    let thirtytwo: __m256i = _mm256_set1_epi16(32);
    sum = _mm256_add_epi16(sum, thirtytwo);
    sum = _mm256_srai_epi16::<{ 6 }>(sum);
    let zero: __m256i = _mm256_setzero_si256();
    let mut row: __m256i = _mm256_shuffle_epi8(sum, zero);
    *sum_out = sum;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_top_predictor_64x64_avx2`.
    let mut sum: __m256i = dc_sum_64(above);
    let _ = left;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_64x64_avx2_simd_1(&mut sum, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_top_predictor_64x32_avx2`.
    let mut sum: __m256i = dc_sum_64(above);
    let _ = left;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_64x64_avx2_simd_1(&mut sum, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 32, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_top_predictor_64x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_top_predictor_64x16_avx2`.
    let mut sum: __m256i = dc_sum_64(above);
    let _ = left;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_64x64_avx2_simd_1(&mut sum, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 16, dst, stride);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn aom_dc_left_predictor_32x16_avx2_simd_1(sum_out: &mut __m128i, row_out: &mut __m256i) {
    let mut sum: __m128i = *sum_out;
    let eight: __m128i = _mm_set1_epi16(8);
    sum = _mm_add_epi16(sum, eight);
    sum = _mm_srai_epi16::<{ 4 }>(sum);
    let zero: __m128i = _mm_setzero_si128();
    let r: __m128i = _mm_shuffle_epi8(sum, zero);
    let row: __m256i = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(r), r);
    *sum_out = sum;
    *row_out = row;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_left_predictor_32x16_avx2`.
    let mut sum: __m128i = dc_sum_16_sse2(left);
    let _ = above;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_left_predictor_32x16_avx2_simd_1(&mut sum, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 16, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_32x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_left_predictor_32x64_avx2`.
    let mut sum: __m256i = dc_sum_64(left);
    let _ = above;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_64x64_avx2_simd_1(&mut sum, &mut row);
    row_store_32xh(&raw mut row as *const __m256i, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_left_predictor_64x64_avx2`.
    let mut sum: __m256i = dc_sum_64(left);
    let _ = above;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_64x64_avx2_simd_1(&mut sum, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_left_predictor_64x32_avx2`.
    let mut sum: __m256i = dc_sum_32(left);
    let _ = above;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_top_predictor_32x32_avx2_simd_1(&mut sum, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 32, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_left_predictor_64x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_left_predictor_64x16_avx2`.
    let mut sum: __m128i = dc_sum_16_sse2(left);
    let _ = above;
    let mut row: __m256i = _mm256_setzero_si256();
    aom_dc_left_predictor_32x16_avx2_simd_1(&mut sum, &mut row);
    row_store_64xh(&raw mut row as *const __m256i, 16, dst, stride);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_128_predictor_32x16_avx2`.
    let _ = above;
    let _ = left;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_32xh(&raw const row, 16, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_32x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_128_predictor_32x64_avx2`.
    let _ = above;
    let _ = left;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_32xh(&raw const row, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_128_predictor_64x64_avx2`.
    let _ = above;
    let _ = left;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_64xh(&raw const row, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_128_predictor_64x32_avx2`.
    let _ = above;
    let _ = left;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_64xh(&raw const row, 32, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_dc_128_predictor_64x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_dc_128_predictor_64x16_avx2`.
    let _ = above;
    let _ = left;
    let row: __m256i = _mm256_set1_epi8(0x80_i32 as i8);
    row_store_64xh(&raw const row, 16, dst, stride);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_v_predictor_32x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_v_predictor_32x16_avx2`.
    let row: __m256i = _mm256_loadu_si256(above as *const __m256i);
    let _ = left;
    row_store_32xh(&raw const row, 16, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_v_predictor_32x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_v_predictor_32x64_avx2`.
    let row: __m256i = _mm256_loadu_si256(above as *const __m256i);
    let _ = left;
    row_store_32xh(&raw const row, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_v_predictor_64x64_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_v_predictor_64x64_avx2`.
    let row0: __m256i = _mm256_loadu_si256(above as *const __m256i);
    let row1: __m256i = _mm256_loadu_si256(above.offset(32) as *const __m256i);
    let _ = left;
    row_store_32x2xh(&raw const row0, &raw const row1, 64, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_v_predictor_64x32_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_v_predictor_64x32_avx2`.
    let row0: __m256i = _mm256_loadu_si256(above as *const __m256i);
    let row1: __m256i = _mm256_loadu_si256(above.offset(32) as *const __m256i);
    let _ = left;
    row_store_32x2xh(&raw const row0, &raw const row1, 32, dst, stride);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_v_predictor_64x16_avx2(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_v_predictor_64x16_avx2`.
    let row0: __m256i = _mm256_loadu_si256(above as *const __m256i);
    let row1: __m256i = _mm256_loadu_si256(above.offset(32) as *const __m256i);
    let _ = left;
    row_store_32x2xh(&raw const row0, &raw const row1, 16, dst, stride);
}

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
unsafe fn get_top_vector(above: *const u8) -> __m256i {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`above`) are valid for the region and alignment accessed by `get_top_vector`.
    let x: __m128i = _mm_load_si128(above as *const __m128i);
    let zero: __m128i = _mm_setzero_si128();
    let t0: __m128i = _mm_unpacklo_epi8(x, zero);
    let t1: __m128i = _mm_unpackhi_epi8(x, zero);
    return _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(t0), t1);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x8_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x8_avx2`.
    let mut x: __m128i = _mm_loadl_epi64(left as *const __m128i);
    let l: __m256i = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(x), x);
    let tl16: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector(above);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 8 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _mm_store_si128(dst as *mut __m128i, row);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn get_left_vector(left: *const u8) -> __m256i {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`left`) are valid for the region and alignment accessed by `get_left_vector`.
    let x: __m128i = _mm_load_si128(left as *const __m128i);
    return _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(x), x);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x16_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x16_avx2`.
    let l: __m256i = get_left_vector(left);
    let tl16: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector(above);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _mm_store_si128(dst as *mut __m128i, row);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x32_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x32_avx2`.
    let mut l: __m256i = get_left_vector(left);
    let tl16: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector(above);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _mm_store_si128(dst as *mut __m128i, row);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
    l = get_left_vector(left.offset(16));
    rep = _mm256_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _mm_store_si128(dst as *mut __m128i, row);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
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
    let tl16: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let top: __m256i = get_top_vector(above);
    for j in 0..4 {
        let l: __m256i = get_left_vector(left.offset((j * 16) as isize));
        let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
        for i in 0..16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top, tl16);
            _mm_store_si128(dst as *mut __m128i, row);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
        }
    }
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

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x16_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_32x16_avx2`.
    let l: __m256i = get_left_vector(left);
    let t0: __m256i = get_top_vector(above);
    let t1: __m256i = get_top_vector(above.offset(16));
    let tl: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let r: __m256i = paeth_32x1_pred_core(l16, t0, t1, tl);
            _mm256_storeu_si256(dst as *mut __m256i, r);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x32_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_32x32_avx2`.
    let mut l: __m256i = get_left_vector(left);
    let t0: __m256i = get_top_vector(above);
    let t1: __m256i = get_top_vector(above.offset(16));
    let tl: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
            let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
            _mm_store_si128(dst as *mut __m128i, r0);
            _mm_store_si128(dst.offset(16) as *mut __m128i, r1);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
    l = get_left_vector(left.offset(16));
    rep = _mm256_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            let l16: __m256i = _mm256_shuffle_epi8(l, rep);
            let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
            let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
            _mm_store_si128(dst as *mut __m128i, r0);
            _mm_store_si128(dst.offset(16) as *mut __m128i, r1);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x64_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_32x64_avx2`.
    let t0: __m256i = get_top_vector(above);
    let t1: __m256i = get_top_vector(above.offset(16));
    let tl: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 4 {
            let l: __m256i = get_left_vector(left.offset((j * 16) as isize));
            let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    let l16: __m256i = _mm256_shuffle_epi8(l, rep);
                    let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
                    let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
                    _mm_store_si128(dst as *mut __m128i, r0);
                    _mm_store_si128(dst.offset(16) as *mut __m128i, r1);
                    dst = dst.offset(stride);
                    rep = _mm256_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_paeth_predictor_64x32_avx2_simd_1(_in256: [__m256i; 7], _esc128: &mut [__m128i; 4]) {
    let [l, rep, t0, t1, t2, t3, tl] = _in256;
    let l16: __m256i = _mm256_shuffle_epi8(l, rep);
    let r0: __m128i = paeth_16x1_pred_core(l16, t0, tl);
    let r1: __m128i = paeth_16x1_pred_core(l16, t1, tl);
    let r2: __m128i = paeth_16x1_pred_core(l16, t2, tl);
    let r3: __m128i = paeth_16x1_pred_core(l16, t3, tl);
    *_esc128 = [r0, r1, r2, r3];
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x32_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_64x32_avx2`.
    let t0: __m256i = get_top_vector(above);
    let t1: __m256i = get_top_vector(above.offset(16));
    let t2: __m256i = get_top_vector(above.offset(32));
    let t3: __m256i = get_top_vector(above.offset(48));
    let tl: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 2 {
            let l: __m256i = get_left_vector(left.offset((j * 16) as isize));
            let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    let mut _esc128 = [_mm_setzero_si128(); 4];
                    aom_paeth_predictor_64x32_avx2_simd_1(
                        [l, rep, t0, t1, t2, t3, tl],
                        &mut _esc128,
                    );
                    let [mut r0, mut r1, mut r2, mut r3] = _esc128;
                    _mm_store_si128(dst as *mut __m128i, r0);
                    _mm_store_si128(dst.offset(16) as *mut __m128i, r1);
                    _mm_store_si128(dst.offset(32) as *mut __m128i, r2);
                    _mm_store_si128(dst.offset(48) as *mut __m128i, r3);
                    dst = dst.offset(stride);
                    rep = _mm256_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x64_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_64x64_avx2`.
    let t0: __m256i = get_top_vector(above);
    let t1: __m256i = get_top_vector(above.offset(16));
    let t2: __m256i = get_top_vector(above.offset(32));
    let t3: __m256i = get_top_vector(above.offset(48));
    let tl: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 4 {
            let l: __m256i = get_left_vector(left.offset((j * 16) as isize));
            let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    let mut _esc128 = [_mm_setzero_si128(); 4];
                    aom_paeth_predictor_64x32_avx2_simd_1(
                        [l, rep, t0, t1, t2, t3, tl],
                        &mut _esc128,
                    );
                    let [mut r0, mut r1, mut r2, mut r3] = _esc128;
                    _mm_store_si128(dst as *mut __m128i, r0);
                    _mm_store_si128(dst.offset(16) as *mut __m128i, r1);
                    _mm_store_si128(dst.offset(32) as *mut __m128i, r2);
                    _mm_store_si128(dst.offset(48) as *mut __m128i, r3);
                    dst = dst.offset(stride);
                    rep = _mm256_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x16_avx2(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_64x16_avx2`.
    let t0: __m256i = get_top_vector(above);
    let t1: __m256i = get_top_vector(above.offset(16));
    let t2: __m256i = get_top_vector(above.offset(32));
    let t3: __m256i = get_top_vector(above.offset(48));
    let tl: __m256i = _mm256_set1_epi16(*above.offset(-1) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let mut i: i32 = 0;
    let l: __m256i = get_left_vector(left);
    let mut rep: __m256i = _mm256_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            let mut _esc128 = [_mm_setzero_si128(); 4];
            aom_paeth_predictor_64x32_avx2_simd_1([l, rep, t0, t1, t2, t3, tl], &mut _esc128);
            let [mut r0, mut r1, mut r2, mut r3] = _esc128;
            _mm_store_si128(dst as *mut __m128i, r0);
            _mm_store_si128(dst.offset(16) as *mut __m128i, r1);
            _mm_store_si128(dst.offset(32) as *mut __m128i, r2);
            _mm_store_si128(dst.offset(48) as *mut __m128i, r3);
            dst = dst.offset(stride);
            rep = _mm256_add_epi16(rep, one);
            i += 1;
        }
    }
}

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
fn dr_prediction_z1_HxW_internal_avx2_simd_1(
    dx: i32,
    _esc256: &mut [__m256i; 6],
    a_mbase_x_out: &mut __m128i,
) {
    debug_assert!(dx > 0);
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m256i = _mm256_setzero_si256();
    let mut a1: __m256i = _mm256_setzero_si256();
    let mut a32: __m256i = _mm256_setzero_si256();
    let mut a16: __m256i = _mm256_setzero_si256();
    let mut diff: __m256i = _mm256_setzero_si256();
    let mut c3f: __m256i = _mm256_setzero_si256();
    let mut a_mbase_x: __m128i = _mm_setzero_si128();
    a16 = _mm256_set1_epi16(16);
    *_esc256 = [a0, a1, a32, a16, diff, c3f];
    *a_mbase_x_out = a_mbase_x;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_HxW_internal_avx2_simd_2(H: i32, base_max_diff_out: &mut i32) {
    let mut base_max_diff: i32 = *base_max_diff_out;
    if base_max_diff > H {
        base_max_diff = H;
    }
    *base_max_diff_out = base_max_diff;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_HxW_internal_avx2_simd_3(
    a1_128: __m128i,
    res1_out: &mut __m128i,
    _in256: [__m256i; 3],
    _rw256: &mut [__m256i; 5],
) {
    let mut res1: __m128i = *res1_out;
    let [a0, a16, shift] = _in256;
    let [mut a1, mut a32, mut b, mut diff, mut res] = *_rw256;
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
    res1 = _mm256_castsi256_si128(res);
    *res1_out = res1;
    *_rw256 = [a1, a32, b, diff, res];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z1_HxW_internal_avx2(
    H: i32,
    W: i32,
    dst: *mut __m128i,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_HxW_internal_avx2`.
    let frac_bits: i32 = 6 - upsample_above;
    let max_base_x: i32 = (W + H - 1) << upsample_above;
    let mut _esc256 = [_mm256_setzero_si256(); 6];
    let mut a_mbase_x: __m128i = _mm_setzero_si128();
    dr_prediction_z1_HxW_internal_avx2_simd_1(dx, &mut _esc256, &mut a_mbase_x);
    let [mut a0, mut a1, mut a32, mut a16, mut diff, mut c3f] = _esc256;
    a_mbase_x = _mm_set1_epi8(*above.offset(max_base_x as isize) as i8);
    c3f = _mm256_set1_epi16(0x3f);
    let mut x: i32 = dx;
    for r in 0..W {
        let mut b: __m256i = _mm256_setzero_si256();
        let mut res: __m256i = _mm256_setzero_si256();
        let mut shift: __m256i = _mm256_setzero_si256();
        let mut res1: __m128i = _mm_setzero_si128();
        let mut a0_128: __m128i = _mm_setzero_si128();
        let mut a1_128: __m128i = _mm_setzero_si128();
        let mut base: i32 = x >> frac_bits;
        let mut base_max_diff: i32 = (max_base_x - base) >> upsample_above;
        if base_max_diff <= 0 {
            for i in r..W {
                *dst.offset(i as isize) = a_mbase_x;
            } // save 4 values
            return;
        }
        dr_prediction_z1_HxW_internal_avx2_simd_2(H, &mut base_max_diff);
        a0_128 = _mm_loadu_si128(above.offset(base as isize) as *mut __m128i as *const __m128i);
        a1_128 = _mm_loadu_si128(
            above.offset(base as isize).offset(1) as *mut __m128i as *const __m128i
        );
        if upsample_above != 0 {
            a0_128 = _mm_shuffle_epi8(a0_128, *(EvenOddMaskx.0[0].as_ptr() as *mut __m128i));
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
        let mut _rw256 = [a1, a32, b, diff, res];
        dr_prediction_z1_HxW_internal_avx2_simd_3(a1_128, &mut res1, [a0, a16, shift], &mut _rw256);
        [a1, a32, b, diff, res] = _rw256; // 16 8bit values
        *dst.offset(r as isize) = _mm_blendv_epi8(
            a_mbase_x,
            res1,
            *(BaseMask.0[base_max_diff as usize].as_ptr() as *mut __m128i),
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z1_4xN_avx2(
    N: i32,
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_4xN_avx2`.
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2(4, N, dstvec.as_mut_ptr(), above, upsample_above, dx);
    for i in 0..N {
        core::ptr::write_unaligned(
            dst.offset(stride * i as isize) as *mut i32,
            _mm_cvtsi128_si32(dstvec[i as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z1_8xN_avx2(
    N: i32,
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_8xN_avx2`.
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    dr_prediction_z1_HxW_internal_avx2(8, N, dstvec.as_mut_ptr(), above, upsample_above, dx);
    for i in 0..N {
        _mm_storel_epi64(
            dst.offset(stride * i as isize) as *mut __m128i,
            dstvec[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z1_16xN_avx2(
    N: i32,
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_16xN_avx2`.
    let mut dstvec: [__m128i; 64] = [_mm_setzero_si128(); 64];
    dr_prediction_z1_HxW_internal_avx2(16, N, dstvec.as_mut_ptr(), above, upsample_above, dx);
    for i in 0..N {
        _mm_storeu_si128(
            dst.offset(stride * i as isize) as *mut __m128i,
            dstvec[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_32xN_internal_avx2_simd_1(
    N: i32,
    _esc256: &mut [__m256i; 7],
    max_base_x_out: &mut i32,
) {
    let max_base_x: i32 = 32 + N - 1;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m256i = _mm256_setzero_si256();
    let mut a1: __m256i = _mm256_setzero_si256();
    let mut a32: __m256i = _mm256_setzero_si256();
    let mut a16: __m256i = _mm256_setzero_si256();
    let mut a_mbase_x: __m256i = _mm256_setzero_si256();
    let mut diff: __m256i = _mm256_setzero_si256();
    let mut c3f: __m256i = _mm256_setzero_si256();
    a16 = _mm256_set1_epi16(16);
    *_esc256 = [a0, a1, a32, a16, a_mbase_x, diff, c3f];
    *max_base_x_out = max_base_x;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_32xN_internal_avx2_simd_2(base_max_diff_out: &mut i32) {
    let mut base_max_diff: i32 = *base_max_diff_out;
    if base_max_diff > 32 {
        base_max_diff = 32;
    }
    *base_max_diff_out = base_max_diff;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_32xN_internal_avx2_simd_3(_in256: [__m256i; 4], _rw256: &mut [__m256i; 4]) {
    let [a0, a1, a16, shift] = _in256;
    let [mut a32, mut b, mut diff, mut res] = *_rw256;
    diff = _mm256_sub_epi16(a1, a0); // a[x+1] - a[x]
    a32 = _mm256_slli_epi16::<{ 5 }>(a0); // a[x] * 32
    a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
    b = _mm256_mullo_epi16(diff, shift);
    res = _mm256_add_epi16(a32, b);
    res = _mm256_srli_epi16::<{ 5 }>(res);
    *_rw256 = [a32, b, diff, res];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z1_32xN_internal_avx2(
    N: i32,
    dstvec: *mut __m256i,
    above: *const u8,
    upsample_above: i32,
    dx: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dstvec`, `above`) are valid for the region and alignment accessed by `dr_prediction_z1_32xN_internal_avx2`.
    // here upsample_above is 0 by design of av1_use_intra_edge_upsample
    let _ = upsample_above;
    let frac_bits: i32 = 6;
    let mut _esc256 = [_mm256_setzero_si256(); 7];
    let mut max_base_x: i32 = 0;
    dr_prediction_z1_32xN_internal_avx2_simd_1(N, &mut _esc256, &mut max_base_x);
    let [mut a0, mut a1, mut a32, mut a16, mut a_mbase_x, mut diff, mut c3f] = _esc256;
    a_mbase_x = _mm256_set1_epi8(*above.offset(max_base_x as isize) as i8);
    c3f = _mm256_set1_epi16(0x3f);
    let mut x: i32 = dx;
    for r in 0..N {
        let mut b: __m256i = _mm256_setzero_si256();
        let mut res: __m256i = _mm256_setzero_si256();
        let mut res16: [__m256i; 2] = [_mm256_setzero_si256(); 2];
        let mut a0_128: __m128i = _mm_setzero_si128();
        let mut a1_128: __m128i = _mm_setzero_si128();
        let mut base: i32 = x >> frac_bits;
        let mut base_max_diff: i32 = max_base_x - base;
        if base_max_diff <= 0 {
            for i in r..N {
                *dstvec.offset(i as isize) = a_mbase_x;
            } // save 32 values
            return;
        }
        dr_prediction_z1_32xN_internal_avx2_simd_2(&mut base_max_diff);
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
                    a0_128 = _mm_loadu_si128(above.offset(base as isize).offset(j as isize)
                        as *mut __m128i
                        as *const __m128i);
                    a1_128 =
                        _mm_loadu_si128(above.offset(base as isize).offset(j as isize).offset(1)
                            as *mut __m128i
                            as *const __m128i);
                    a0 = _mm256_cvtepu8_epi16(a0_128);
                    a1 = _mm256_cvtepu8_epi16(a1_128);
                    let mut _rw256 = [a32, b, diff, res];
                    dr_prediction_z1_32xN_internal_avx2_simd_3([a0, a1, a16, shift], &mut _rw256);
                    [a32, b, diff, res] = _rw256;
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
        *dstvec.offset(r as isize) = _mm256_blendv_epi8(
            a_mbase_x,
            res16[1],
            *(BaseMask.0[base_max_diff as usize].as_ptr() as *mut __m256i),
        ); // 32 8bit values
        x += dx;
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
    let mut dstvec: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    dr_prediction_z1_32xN_internal_avx2(N, dstvec.as_mut_ptr(), above, upsample_above, dx);
    for i in 0..N {
        _mm256_storeu_si256(
            dst.offset(stride * i as isize) as *mut __m256i,
            dstvec[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_64xN_avx2_simd_1(
    N: i32,
    _esc256: &mut [__m256i; 7],
    frac_bits_out: &mut i32,
    max_base_x_out: &mut i32,
) {
    let frac_bits: i32 = 6;
    let max_base_x: i32 = 64 + N - 1;
    // pre-filter above pixels
    // store in temp buffers:
    //   above[x] * 32 + 16
    //   above[x+1] - above[x]
    // final pixels will be calculated as:
    //   (above[x] * 32 + 16 + (above[x+1] - above[x]) * shift) >> 5
    let mut a0: __m256i = _mm256_setzero_si256();
    let mut a1: __m256i = _mm256_setzero_si256();
    let mut a32: __m256i = _mm256_setzero_si256();
    let mut a16: __m256i = _mm256_setzero_si256();
    let mut a_mbase_x: __m256i = _mm256_setzero_si256();
    let mut diff: __m256i = _mm256_setzero_si256();
    let mut c3f: __m256i = _mm256_setzero_si256();
    *_esc256 = [a0, a1, a32, a16, a_mbase_x, diff, c3f];
    *frac_bits_out = frac_bits;
    *max_base_x_out = max_base_x;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z1_64xN_avx2_simd_2(
    base: i32,
    j: i32,
    _in128: [__m128i; 3],
    _in256: [__m256i; 3],
    _rw128: &mut [__m128i; 3],
    _rw256: &mut [__m256i; 6],
) {
    let [a0_128, a1_128, max_base_x128] = _in128;
    let [a16, a_mbase_x, shift] = _in256;
    let [mut base_inc128, mut mask128, mut res128] = *_rw128;
    let [mut a0, mut a1, mut a32, mut b, mut diff, mut res] = *_rw256;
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
    *_rw128 = [base_inc128, mask128, res128];
    *_rw256 = [a0, a1, a32, b, diff, res];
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
    // here upsample_above is 0 by design of av1_use_intra_edge_upsample
    let _ = upsample_above;
    let mut _esc256 = [_mm256_setzero_si256(); 7];
    let mut frac_bits: i32 = 0;
    let mut max_base_x: i32 = 0;
    dr_prediction_z1_64xN_avx2_simd_1(N, &mut _esc256, &mut frac_bits, &mut max_base_x);
    let [mut a0, mut a1, mut a32, mut a16, mut a_mbase_x, mut diff, mut c3f] = _esc256;
    let mut max_base_x128: __m128i = _mm_setzero_si128();
    let mut base_inc128: __m128i = _mm_setzero_si128();
    let mut mask128: __m128i = _mm_setzero_si128();
    a16 = _mm256_set1_epi16(16);
    a_mbase_x = _mm256_set1_epi8(*above.offset(max_base_x as isize) as i8);
    max_base_x128 = _mm_set1_epi8(max_base_x as i8);
    c3f = _mm256_set1_epi16(0x3f);
    let mut x: i32 = dx;
    {
        let mut r: i32 = 0;
        while r < N {
            let mut b: __m256i = _mm256_setzero_si256();
            let mut res: __m256i = _mm256_setzero_si256();
            let mut base: i32 = x >> frac_bits;
            if base >= max_base_x {
                for i in r..N {
                    _mm256_storeu_si256(dst as *mut __m256i, a_mbase_x); // save 32 values
                    _mm256_storeu_si256(dst.offset(32) as *mut __m256i, a_mbase_x);
                    dst = dst.offset(stride);
                }
                return;
            }
            let mut shift: __m256i =
                _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(_mm256_set1_epi16(x as i16), c3f));
            let mut a0_128: __m128i = _mm_setzero_si128();
            let mut a1_128: __m128i = _mm_setzero_si128();
            let mut res128: __m128i = _mm_setzero_si128();
            for j in (0..64).step_by(16) {
                let mut mdif: i32 = max_base_x - (base + j);
                if mdif <= 0 {
                    _mm_storeu_si128(
                        dst.offset(j as isize) as *mut __m128i,
                        _mm256_castsi256_si128(a_mbase_x),
                    );
                } else {
                    a0_128 = _mm_loadu_si128(above.offset(base as isize).offset(j as isize)
                        as *mut __m128i
                        as *const __m128i);
                    a1_128 =
                        _mm_loadu_si128(above.offset(base as isize).offset(1).offset(j as isize)
                            as *mut __m128i
                            as *const __m128i);
                    let mut _rw128 = [base_inc128, mask128, res128];
                    let mut _rw256 = [a0, a1, a32, b, diff, res];
                    dr_prediction_z1_64xN_avx2_simd_2(
                        base,
                        j,
                        [a0_128, a1_128, max_base_x128],
                        [a16, a_mbase_x, shift],
                        &mut _rw128,
                        &mut _rw256,
                    );
                    [base_inc128, mask128, res128] = _rw128;
                    [a0, a1, a32, b, diff, res] = _rw256;
                    _mm_storeu_si128(dst.offset(j as isize) as *mut __m128i, res128);
                }
            }
            x += dx;
            r += 1;
            dst = dst.offset(stride);
        }
    }
}

// Directional prediction, zone 1: 0 < angle < 90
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
    let _ = left;
    let _ = dy;
    match bw {
        4 => {
            dr_prediction_z1_4xN_avx2(bh, dst, stride, above, upsample_above, dx);
        }
        8 => {
            dr_prediction_z1_8xN_avx2(bh, dst, stride, above, upsample_above, dx);
        }
        16 => {
            dr_prediction_z1_16xN_avx2(bh, dst, stride, above, upsample_above, dx);
        }
        32 => {
            dr_prediction_z1_32xN_avx2(bh, dst, stride, above, upsample_above, dx);
        }
        64 => {
            dr_prediction_z1_64xN_avx2(bh, dst, stride, above, upsample_above, dx);
        }
        _ => {}
    }
    return;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx4_avx2_simd_1(
    dx: i32,
    dy: i32,
    upsample_above: i32,
    upsample_left: i32,
    _esc128: &mut [__m128i; 9],
    min_base_x_out: &mut i32,
    frac_bits_x_out: &mut i32,
    frac_bits_y_out: &mut i32,
) {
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
    let mut a0_x: __m128i = _mm_setzero_si128();
    let mut a1_x: __m128i = _mm_setzero_si128();
    let mut a32: __m128i = _mm_setzero_si128();
    let mut a16: __m128i = _mm_setzero_si128();
    let mut diff: __m128i = _mm_setzero_si128();
    let mut c3f: __m128i = _mm_setzero_si128();
    let mut min_base_y128: __m128i = _mm_setzero_si128();
    let mut c1234: __m128i = _mm_setzero_si128();
    let mut dy128: __m128i = _mm_setzero_si128();
    a16 = _mm_set1_epi16(16);
    c3f = _mm_set1_epi16(0x3f);
    min_base_y128 = _mm_set1_epi16(min_base_y as i16);
    c1234 = _mm_setr_epi16(0, 1, 2, 3, 4, 0, 0, 0);
    dy128 = _mm_set1_epi16(dy as i16);
    *_esc128 = [a0_x, a1_x, a32, a16, diff, c3f, min_base_y128, c1234, dy128];
    *min_base_x_out = min_base_x;
    *frac_bits_x_out = frac_bits_x;
    *frac_bits_y_out = frac_bits_y;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx4_avx2_simd_2(
    base_x: i32,
    min_base_x: i32,
    upsample_above: i32,
    base_shift_out: &mut i32,
    base_min_diff_out: &mut i32,
) {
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
    *base_shift_out = base_shift;
    *base_min_diff_out = base_min_diff;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx4_avx2_simd_3(
    upsample_left: i32,
    _in128: [__m128i; 4],
    _rw128: &mut [__m128i; 4],
) {
    let [a0_y, a1_y, c3f, y_c128] = _in128;
    let [mut a0_x, mut a1_x, mut shift, mut shifty] = *_rw128;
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
    *_rw128 = [a0_x, a1_x, shift, shifty];
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx4_avx2_simd_4(_in128: [__m128i; 4], _rw128: &mut [__m128i; 6]) {
    let [a0_x, a16, a1_x, shift] = _in128;
    let [mut a32, mut b, mut diff, mut res, mut resx, mut resy] = *_rw128;
    diff = _mm_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
    a32 = _mm_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
    a32 = _mm_add_epi16(a32, a16); // a[x] * 32 + 16
    b = _mm_mullo_epi16(diff, shift);
    res = _mm_add_epi16(a32, b);
    res = _mm_srli_epi16::<{ 5 }>(res);
    resx = _mm_packus_epi16(res, res);
    resy = _mm_srli_si128::<4>(resx);
    *_rw128 = [a32, b, diff, res, resx, resy];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z2_Nx4_avx2(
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
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `dr_prediction_z2_Nx4_avx2`.
    let mut _esc128 = [_mm_setzero_si128(); 9];
    let mut min_base_x: i32 = 0;
    let mut frac_bits_x: i32 = 0;
    let mut frac_bits_y: i32 = 0;
    dr_prediction_z2_Nx4_avx2_simd_1(
        dx,
        dy,
        upsample_above,
        upsample_left,
        &mut _esc128,
        &mut min_base_x,
        &mut frac_bits_x,
        &mut frac_bits_y,
    );
    let [mut a0_x, mut a1_x, mut a32, mut a16, mut diff, mut c3f, mut min_base_y128, mut c1234, mut dy128] =
        _esc128;
    for r in 0..N {
        let mut b: __m128i = _mm_setzero_si128();
        let mut res: __m128i = _mm_setzero_si128();
        let mut shift: __m128i = _mm_setzero_si128();
        let mut r6: __m128i = _mm_setzero_si128();
        let mut ydx: __m128i = _mm_setzero_si128();
        let mut resx: __m128i = _mm_setzero_si128();
        let mut resy: __m128i = _mm_setzero_si128();
        let mut resxy: __m128i = _mm_setzero_si128();
        let mut a0_x128: __m128i = _mm_setzero_si128();
        let mut a1_x128: __m128i = _mm_setzero_si128();
        let mut y: i32 = r + 1;
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        let mut base_shift: i32 = 0;
        let mut base_min_diff: i32 = 0;
        dr_prediction_z2_Nx4_avx2_simd_2(
            base_x,
            min_base_x,
            upsample_above,
            &mut base_shift,
            &mut base_min_diff,
        );
        if base_shift > 3 {
            a0_x = _mm_setzero_si128();
            a1_x = _mm_setzero_si128();
            shift = _mm_setzero_si128();
        } else {
            a0_x128 = _mm_loadu_si128(above.offset(base_x as isize).offset(base_shift as isize)
                as *mut __m128i as *const __m128i);
            ydx = _mm_set1_epi16((y * dx) as i16);
            r6 = _mm_slli_epi16::<{ 6 }>(c1234);
            if upsample_above != 0 {
                a0_x128 = _mm_shuffle_epi8(
                    a0_x128,
                    *(EvenOddMaskx.0[base_shift as usize].as_ptr() as *mut __m128i),
                );
                a1_x128 = _mm_srli_si128::<8>(a0_x128);
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(_mm_sub_epi16(r6, ydx), _mm_cvtsi32_si128(upsample_above)),
                    c3f,
                ));
            } else {
                a0_x128 = _mm_shuffle_epi8(
                    a0_x128,
                    *(LoadMaskx.0[base_shift as usize].as_ptr() as *mut __m128i),
                );
                a1_x128 = _mm_srli_si128::<1>(a0_x128);
                shift = _mm_srli_epi16::<{ 1 }>(_mm_and_si128(_mm_sub_epi16(r6, ydx), c3f));
            }
            a0_x = _mm_cvtepu8_epi16(a0_x128);
            a1_x = _mm_cvtepu8_epi16(a1_x128);
        }
        // y calc
        let mut a0_y: __m128i = _mm_setzero_si128();
        let mut a1_y: __m128i = _mm_setzero_si128();
        let mut shifty: __m128i = _mm_setzero_si128();
        if base_x < min_base_x {
            let mut base_y_c: Aligned32<[i16; 8]> = Aligned32([0; 8]);
            let mut y_c128: __m128i = _mm_setzero_si128();
            let mut base_y_c128: __m128i = _mm_setzero_si128();
            let mut mask128: __m128i = _mm_setzero_si128();
            let mut c1234_: __m128i = _mm_setzero_si128();
            c1234_ = _mm_srli_si128::<2>(c1234);
            r6 = _mm_set1_epi16((r << 6) as i16);
            y_c128 = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234_, dy128));
            base_y_c128 = _mm_sra_epi16(y_c128, _mm_cvtsi32_si128(frac_bits_y));
            mask128 = _mm_cmpgt_epi16(min_base_y128, base_y_c128);
            base_y_c128 = _mm_andnot_si128(mask128, base_y_c128);
            _mm_store_si128(base_y_c.0.as_mut_ptr() as *mut __m128i, base_y_c128);
            a0_y = _mm_setr_epi16(
                *left.offset(base_y_c.0[0] as isize) as i16,
                *left.offset(base_y_c.0[1] as isize) as i16,
                *left.offset(base_y_c.0[2] as isize) as i16,
                *left.offset(base_y_c.0[3] as isize) as i16,
                0,
                0,
                0,
                0,
            );
            base_y_c128 = _mm_add_epi16(base_y_c128, _mm_srli_epi16::<{ 4 }>(a16));
            _mm_store_si128(base_y_c.0.as_mut_ptr() as *mut __m128i, base_y_c128);
            a1_y = _mm_setr_epi16(
                *left.offset(base_y_c.0[0] as isize) as i16,
                *left.offset(base_y_c.0[1] as isize) as i16,
                *left.offset(base_y_c.0[2] as isize) as i16,
                *left.offset(base_y_c.0[3] as isize) as i16,
                0,
                0,
                0,
                0,
            );
            let mut _rw128 = [a0_x, a1_x, shift, shifty];
            dr_prediction_z2_Nx4_avx2_simd_3(upsample_left, [a0_y, a1_y, c3f, y_c128], &mut _rw128);
            [a0_x, a1_x, shift, shifty] = _rw128;
        }
        let mut _rw128 = [a32, b, diff, res, resx, resy];
        dr_prediction_z2_Nx4_avx2_simd_4([a0_x, a16, a1_x, shift], &mut _rw128);
        [a32, b, diff, res, resx, resy] = _rw128;
        resxy = _mm_blendv_epi8(
            resx,
            resy,
            *(BaseMask.0[base_min_diff as usize].as_ptr() as *mut __m128i),
        );
        core::ptr::write_unaligned(dst as *mut i32, _mm_cvtsi128_si32(resxy));
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx8_avx2_simd_1(
    dy: i32,
    upsample_above: i32,
    upsample_left: i32,
    _esc128: &mut [__m128i; 6],
    _esc256: &mut [__m256i; 5],
    min_base_x_out: &mut i32,
    frac_bits_x_out: &mut i32,
    frac_bits_y_out: &mut i32,
) {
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
    let mut diff: __m256i = _mm256_setzero_si256();
    let mut a32: __m256i = _mm256_setzero_si256();
    let mut a16: __m256i = _mm256_setzero_si256();
    let mut a0_x: __m256i = _mm256_setzero_si256();
    let mut a1_x: __m256i = _mm256_setzero_si256();
    let mut a0_x128: __m128i = _mm_setzero_si128();
    let mut a1_x128: __m128i = _mm_setzero_si128();
    let mut min_base_y128: __m128i = _mm_setzero_si128();
    let mut c3f: __m128i = _mm_setzero_si128();
    let mut c1234: __m128i = _mm_setzero_si128();
    let mut dy128: __m128i = _mm_setzero_si128();
    a16 = _mm256_set1_epi16(16);
    c3f = _mm_set1_epi16(0x3f);
    min_base_y128 = _mm_set1_epi16(min_base_y as i16);
    dy128 = _mm_set1_epi16(dy as i16);
    c1234 = _mm_setr_epi16(1, 2, 3, 4, 5, 6, 7, 8);
    *_esc128 = [a0_x128, a1_x128, min_base_y128, c3f, c1234, dy128];
    *_esc256 = [diff, a32, a16, a0_x, a1_x];
    *min_base_x_out = min_base_x;
    *frac_bits_x_out = frac_bits_x;
    *frac_bits_y_out = frac_bits_y;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx8_avx2_simd_2(
    base_x: i32,
    min_base_x: i32,
    upsample_above: i32,
    base_shift_out: &mut i32,
    base_min_diff_out: &mut i32,
) {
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
    *base_shift_out = base_shift;
    *base_min_diff_out = base_min_diff;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_Nx8_avx2_simd_3(
    resx_out: &mut __m128i,
    resy_out: &mut __m128i,
    _in256: [__m256i; 4],
    _rw256: &mut [__m256i; 4],
) {
    let mut resx: __m128i = *resx_out;
    let mut resy: __m128i = *resy_out;
    let [a0_x, a16, a1_x, shift] = _in256;
    let [mut a32, mut b, mut diff, mut res] = *_rw256;
    diff = _mm256_sub_epi16(a1_x, a0_x); // a[x+1] - a[x]
    a32 = _mm256_slli_epi16::<{ 5 }>(a0_x); // a[x] * 32
    a32 = _mm256_add_epi16(a32, a16); // a[x] * 32 + 16
    b = _mm256_mullo_epi16(diff, shift);
    res = _mm256_add_epi16(a32, b);
    res = _mm256_srli_epi16::<{ 5 }>(res);
    resx = _mm_packus_epi16(_mm256_castsi256_si128(res), _mm256_castsi256_si128(res));
    resy = _mm256_extracti128_si256::<1>(res);
    resy = _mm_packus_epi16(resy, resy);
    *resx_out = resx;
    *resy_out = resy;
    *_rw256 = [a32, b, diff, res];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z2_Nx8_avx2(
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
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `dr_prediction_z2_Nx8_avx2`.
    let mut _esc128 = [_mm_setzero_si128(); 6];
    let mut _esc256 = [_mm256_setzero_si256(); 5];
    let mut min_base_x: i32 = 0;
    let mut frac_bits_x: i32 = 0;
    let mut frac_bits_y: i32 = 0;
    dr_prediction_z2_Nx8_avx2_simd_1(
        dy,
        upsample_above,
        upsample_left,
        &mut _esc128,
        &mut _esc256,
        &mut min_base_x,
        &mut frac_bits_x,
        &mut frac_bits_y,
    );
    let [mut a0_x128, mut a1_x128, mut min_base_y128, mut c3f, mut c1234, mut dy128] = _esc128;
    let [mut diff, mut a32, mut a16, mut a0_x, mut a1_x] = _esc256;
    for r in 0..N {
        let mut b: __m256i = _mm256_setzero_si256();
        let mut res: __m256i = _mm256_setzero_si256();
        let mut shift: __m256i = _mm256_setzero_si256();
        let mut resx: __m128i = _mm_setzero_si128();
        let mut resy: __m128i = _mm_setzero_si128();
        let mut resxy: __m128i = _mm_setzero_si128();
        let mut r6: __m128i = _mm_setzero_si128();
        let mut ydx: __m128i = _mm_setzero_si128();
        let mut y: i32 = r + 1;
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        let mut base_shift: i32 = 0;
        let mut base_min_diff: i32 = 0;
        dr_prediction_z2_Nx8_avx2_simd_2(
            base_x,
            min_base_x,
            upsample_above,
            &mut base_shift,
            &mut base_min_diff,
        );
        if base_shift > 7 {
            a0_x = _mm256_setzero_si256();
            a1_x = _mm256_setzero_si256();
            shift = _mm256_setzero_si256();
        } else {
            a0_x128 = _mm_loadu_si128(above.offset(base_x as isize).offset(base_shift as isize)
                as *mut __m128i as *const __m128i);
            ydx = _mm_set1_epi16((y * dx) as i16);
            r6 = _mm_slli_epi16::<{ 6 }>(_mm_srli_si128::<2>(c1234));
            if upsample_above != 0 {
                a0_x128 = _mm_shuffle_epi8(
                    a0_x128,
                    *(EvenOddMaskx.0[base_shift as usize].as_ptr() as *mut __m128i),
                );
                a1_x128 = _mm_srli_si128::<8>(a0_x128);
                shift = _mm256_castsi128_si256(_mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sll_epi16(_mm_sub_epi16(r6, ydx), _mm_cvtsi32_si128(upsample_above)),
                    c3f,
                )));
            } else {
                a1_x128 = _mm_srli_si128::<1>(a0_x128);
                a0_x128 = _mm_shuffle_epi8(
                    a0_x128,
                    *(LoadMaskx.0[base_shift as usize].as_ptr() as *mut __m128i),
                );
                a1_x128 = _mm_shuffle_epi8(
                    a1_x128,
                    *(LoadMaskx.0[base_shift as usize].as_ptr() as *mut __m128i),
                );
                shift = _mm256_castsi128_si256(_mm_srli_epi16::<{ 1 }>(_mm_and_si128(
                    _mm_sub_epi16(r6, ydx),
                    c3f,
                )));
            }
            a0_x = _mm256_castsi128_si256(_mm_cvtepu8_epi16(a0_x128));
            a1_x = _mm256_castsi128_si256(_mm_cvtepu8_epi16(a1_x128));
        }
        // y calc
        let mut a0_y: __m128i = _mm_setzero_si128();
        let mut a1_y: __m128i = _mm_setzero_si128();
        let mut shifty: __m128i = _mm_setzero_si128();
        if base_x < min_base_x {
            let mut base_y_c: Aligned32<[i16; 16]> = Aligned32([0; 16]);
            let mut y_c128: __m128i = _mm_setzero_si128();
            let mut base_y_c128: __m128i = _mm_setzero_si128();
            let mut mask128: __m128i = _mm_setzero_si128();
            r6 = _mm_set1_epi16((r << 6) as i16);
            y_c128 = _mm_sub_epi16(r6, _mm_mullo_epi16(c1234, dy128));
            base_y_c128 = _mm_sra_epi16(y_c128, _mm_cvtsi32_si128(frac_bits_y));
            mask128 = _mm_cmpgt_epi16(min_base_y128, base_y_c128);
            base_y_c128 = _mm_andnot_si128(mask128, base_y_c128);
            _mm_store_si128(base_y_c.0.as_mut_ptr() as *mut __m128i, base_y_c128);
            a0_y = _mm_setr_epi16(
                *left.offset(base_y_c.0[0] as isize) as i16,
                *left.offset(base_y_c.0[1] as isize) as i16,
                *left.offset(base_y_c.0[2] as isize) as i16,
                *left.offset(base_y_c.0[3] as isize) as i16,
                *left.offset(base_y_c.0[4] as isize) as i16,
                *left.offset(base_y_c.0[5] as isize) as i16,
                *left.offset(base_y_c.0[6] as isize) as i16,
                *left.offset(base_y_c.0[7] as isize) as i16,
            );
            base_y_c128 = _mm_add_epi16(
                base_y_c128,
                _mm_srli_epi16::<{ 4 }>(_mm256_castsi256_si128(a16)),
            );
            _mm_store_si128(base_y_c.0.as_mut_ptr() as *mut __m128i, base_y_c128);
            a1_y = _mm_setr_epi16(
                *left.offset(base_y_c.0[0] as isize) as i16,
                *left.offset(base_y_c.0[1] as isize) as i16,
                *left.offset(base_y_c.0[2] as isize) as i16,
                *left.offset(base_y_c.0[3] as isize) as i16,
                *left.offset(base_y_c.0[4] as isize) as i16,
                *left.offset(base_y_c.0[5] as isize) as i16,
                *left.offset(base_y_c.0[6] as isize) as i16,
                *left.offset(base_y_c.0[7] as isize) as i16,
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
        let mut _rw256 = [a32, b, diff, res];
        dr_prediction_z2_Nx8_avx2_simd_3(
            &mut resx,
            &mut resy,
            [a0_x, a16, a1_x, shift],
            &mut _rw256,
        );
        [a32, b, diff, res] = _rw256;
        resxy = _mm_blendv_epi8(
            resx,
            resy,
            *(BaseMask.0[base_min_diff as usize].as_ptr() as *mut __m128i),
        );
        _mm_storel_epi64(dst as *mut __m128i, resxy);
        dst = dst.offset(stride);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_1(
    upsample_above: i32,
    upsample_left: i32,
    _esc256: &mut [__m256i; 14],
    min_base_x_out: &mut i32,
    min_base_y_out: &mut i32,
    frac_bits_x_out: &mut i32,
    frac_bits_y_out: &mut i32,
    a0_x128_out: &mut __m128i,
    a1_x128_out: &mut __m128i,
) {
    // here upsample_above and upsample_left are 0 by design of
    // av1_use_intra_edge_upsample
    let min_base_x: i32 = -1;
    let min_base_y: i32 = -1;
    let _ = upsample_above;
    let _ = upsample_left;
    let frac_bits_x: i32 = 6;
    let frac_bits_y: i32 = 6;
    let mut a0_x: __m256i = _mm256_setzero_si256();
    let mut a1_x: __m256i = _mm256_setzero_si256();
    let mut a0_y: __m256i = _mm256_setzero_si256();
    let mut a1_y: __m256i = _mm256_setzero_si256();
    let mut a32: __m256i = _mm256_setzero_si256();
    let mut a16: __m256i = _mm256_setzero_si256();
    let mut c1234: __m256i = _mm256_setzero_si256();
    let mut c0123: __m256i = _mm256_setzero_si256();
    let mut diff: __m256i = _mm256_setzero_si256();
    let mut min_base_y256: __m256i = _mm256_setzero_si256();
    let mut c3f: __m256i = _mm256_setzero_si256();
    let mut shifty: __m256i = _mm256_setzero_si256();
    let mut dy256: __m256i = _mm256_setzero_si256();
    let mut c1: __m256i = _mm256_setzero_si256();
    let mut a0_x128: __m128i = _mm_setzero_si128();
    let mut a1_x128: __m128i = _mm_setzero_si128();
    *_esc256 = [
        a0_x,
        a1_x,
        a0_y,
        a1_y,
        a32,
        a16,
        c1234,
        c0123,
        diff,
        min_base_y256,
        c3f,
        shifty,
        dy256,
        c1,
    ];
    *min_base_x_out = min_base_x;
    *min_base_y_out = min_base_y;
    *frac_bits_x_out = frac_bits_x;
    *frac_bits_y_out = frac_bits_y;
    *a0_x128_out = a0_x128;
    *a1_x128_out = a1_x128;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_2(dy: i32, min_base_y: i32, _rw256: &mut [__m256i; 7]) {
    let [mut a16, mut c0123, mut c1, mut c1234, mut c3f, mut dy256, mut min_base_y256] = *_rw256;
    a16 = _mm256_set1_epi16(16);
    c1 = _mm256_srli_epi16::<{ 4 }>(a16);
    min_base_y256 = _mm256_set1_epi16(min_base_y as i16);
    c3f = _mm256_set1_epi16(0x3f);
    dy256 = _mm256_set1_epi16(dy as i16);
    c0123 = _mm256_setr_epi16(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    c1234 = _mm256_add_epi16(c0123, c1);
    *_rw256 = [a16, c0123, c1, c1234, c3f, dy256, min_base_y256];
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_3(
    base_x: i32,
    j: i32,
    j256_out: &mut __m256i,
    min_base_x: i32,
    base_shift_out: &mut i32,
    base_min_diff_out: &mut i32,
) {
    let mut j256: __m256i = *j256_out;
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
    *j256_out = j256;
    *base_shift_out = base_shift;
    *base_min_diff_out = base_min_diff;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_4(
    a0_x128: __m128i,
    a1_x128: __m128i,
    resx_out: &mut __m128i,
    _in256: [__m256i; 5],
    _rw256: &mut [__m256i; 8],
) {
    let mut resx: __m128i = *resx_out;
    let [a16, c0123, c3f, j256, ydx] = _in256;
    let [mut a0_x, mut a1_x, mut a32, mut b, mut diff, mut r6, mut res, mut shift] = *_rw256;
    a0_x = _mm256_cvtepu8_epi16(a0_x128);
    a1_x = _mm256_cvtepu8_epi16(a1_x128);
    r6 = _mm256_slli_epi16::<{ 6 }>(_mm256_add_epi16(c0123, j256));
    shift = _mm256_srli_epi16::<{ 1 }>(_mm256_and_si256(_mm256_sub_epi16(r6, ydx), c3f));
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
    *resx_out = resx;
    *_rw256 = [a0_x, a1_x, a32, b, diff, r6, res, shift];
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_5(r: i32, _in256: [__m256i; 4], _rw256: &mut [__m256i; 4]) {
    let [c1234, dy256, j256, min_base_y256] = _in256;
    let [mut c256, mut mul16, mut r6, mut y_c256] = *_rw256;
    r6 = _mm256_set1_epi16((r << 6) as i16);
    c256 = _mm256_add_epi16(j256, c1234);
    mul16 = _mm256_min_epu16(
        _mm256_mullo_epi16(c256, dy256),
        _mm256_srli_epi16::<{ 1 }>(min_base_y256),
    );
    y_c256 = _mm256_sub_epi16(r6, mul16);
    *_rw256 = [c256, mul16, r6, y_c256];
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_6(
    base_y_c256: __m256i,
    min_y_out: &mut i16,
    offset_diff_out: &mut i16,
) {
    let mut min_y: i16 = _mm_extract_epi16::<7>(_mm256_extracti128_si256::<1>(base_y_c256)) as i16;
    let mut max_y: i16 = _mm_extract_epi16::<0>(_mm256_castsi256_si128(base_y_c256)) as i16;
    let mut offset_diff: i16 = (max_y as i32 - min_y as i32) as i16;
    *min_y_out = min_y;
    *offset_diff_out = offset_diff;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_7(
    base_y_c256: __m256i,
    min_y: i16,
    base_y_offset128_out: &mut __m128i,
) {
    let mut min_y256: __m256i = _mm256_set1_epi16(min_y);
    let mut base_y_offset: __m256i = _mm256_sub_epi16(base_y_c256, min_y256);
    let mut base_y_offset128: __m128i = _mm_packs_epi16(
        _mm256_extracti128_si256::<0>(base_y_offset),
        _mm256_extracti128_si256::<1>(base_y_offset),
    );
    *base_y_offset128_out = base_y_offset128;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z2_HxW_avx2_simd_8(
    resy_out: &mut __m128i,
    _in256: [__m256i; 5],
    _rw256: &mut [__m256i; 5],
) {
    let mut resy: __m128i = *resy_out;
    let [a0_y, a16, a1_y, c3f, y_c256] = _in256;
    let [mut a32, mut b, mut diff, mut res, mut shifty] = *_rw256;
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
    *resy_out = resy;
    *_rw256 = [a32, b, diff, res, shifty];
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
    let mut _esc256 = [_mm256_setzero_si256(); 14];
    let mut min_base_x: i32 = 0;
    let mut min_base_y: i32 = 0;
    let mut frac_bits_x: i32 = 0;
    let mut frac_bits_y: i32 = 0;
    let mut a0_x128: __m128i = _mm_setzero_si128();
    let mut a1_x128: __m128i = _mm_setzero_si128();
    dr_prediction_z2_HxW_avx2_simd_1(
        upsample_above,
        upsample_left,
        &mut _esc256,
        &mut min_base_x,
        &mut min_base_y,
        &mut frac_bits_x,
        &mut frac_bits_y,
        &mut a0_x128,
        &mut a1_x128,
    );
    let [mut a0_x, mut a1_x, mut a0_y, mut a1_y, mut a32, mut a16, mut c1234, mut c0123, mut diff, mut min_base_y256, mut c3f, mut shifty, mut dy256, mut c1] =
        _esc256;
    let mut base_y_c: Aligned32<[i16; 16]> = Aligned32([0; 16]);
    let mut _rw256 = [a16, c0123, c1, c1234, c3f, dy256, min_base_y256];
    dr_prediction_z2_HxW_avx2_simd_2(dy, min_base_y, &mut _rw256);
    [a16, c0123, c1, c1234, c3f, dy256, min_base_y256] = _rw256;
    for r in 0..H {
        let mut b: __m256i = _mm256_setzero_si256();
        let mut res: __m256i = _mm256_setzero_si256();
        let mut shift: __m256i = _mm256_setzero_si256();
        let mut j256: __m256i = _mm256_setzero_si256();
        let mut r6: __m256i = _mm256_setzero_si256();
        let mut ydx: __m256i = _mm256_setzero_si256();
        let mut resx: __m128i = _mm_setzero_si128();
        let mut resy: __m128i = _mm_setzero_si128();
        let mut resxy: __m128i = _mm_setzero_si128();
        let mut y: i32 = r + 1;
        ydx = _mm256_set1_epi16((y * dx) as i16);
        let mut base_x: i32 = (-y * dx) >> frac_bits_x;
        for j in (0..W).step_by(16) {
            let mut base_shift: i32 = 0;
            let mut base_min_diff: i32 = 0;
            dr_prediction_z2_HxW_avx2_simd_3(
                base_x,
                j,
                &mut j256,
                min_base_x,
                &mut base_shift,
                &mut base_min_diff,
            );
            if base_shift < 16 {
                a0_x128 = _mm_loadu_si128(
                    above
                        .offset(base_x as isize)
                        .offset(base_shift as isize)
                        .offset(j as isize) as *mut __m128i as *const __m128i,
                );
                a1_x128 = _mm_loadu_si128(
                    above
                        .offset(base_x as isize)
                        .offset(base_shift as isize)
                        .offset(1)
                        .offset(j as isize) as *mut __m128i as *const __m128i,
                );
                a0_x128 = _mm_shuffle_epi8(
                    a0_x128,
                    *(LoadMaskx.0[base_shift as usize].as_ptr() as *mut __m128i),
                );
                a1_x128 = _mm_shuffle_epi8(
                    a1_x128,
                    *(LoadMaskx.0[base_shift as usize].as_ptr() as *mut __m128i),
                );
                let mut _rw256 = [a0_x, a1_x, a32, b, diff, r6, res, shift];
                dr_prediction_z2_HxW_avx2_simd_4(
                    a0_x128,
                    a1_x128,
                    &mut resx,
                    [a16, c0123, c3f, j256, ydx],
                    &mut _rw256,
                );
                [a0_x, a1_x, a32, b, diff, r6, res, shift] = _rw256;
            } else {
                resx = _mm_setzero_si128();
            }
            // y calc
            if base_x < min_base_x {
                let mut c256: __m256i = _mm256_setzero_si256();
                let mut y_c256: __m256i = _mm256_setzero_si256();
                let mut base_y_c256: __m256i = _mm256_setzero_si256();
                let mut mask256: __m256i = _mm256_setzero_si256();
                let mut mul16: __m256i = _mm256_setzero_si256();
                let mut _rw256 = [c256, mul16, r6, y_c256];
                dr_prediction_z2_HxW_avx2_simd_5(
                    r,
                    [c1234, dy256, j256, min_base_y256],
                    &mut _rw256,
                );
                [c256, mul16, r6, y_c256] = _rw256;
                base_y_c256 = _mm256_sra_epi16(y_c256, _mm_cvtsi32_si128(frac_bits_y));
                mask256 = _mm256_cmpgt_epi16(min_base_y256, base_y_c256);
                base_y_c256 = _mm256_blendv_epi8(base_y_c256, min_base_y256, mask256);
                let mut min_y: i16 = 0;
                let mut offset_diff: i16 = 0;
                dr_prediction_z2_HxW_avx2_simd_6(base_y_c256, &mut min_y, &mut offset_diff);
                if (offset_diff as i32) < 16 {
                    let mut base_y_offset128: __m128i = _mm_setzero_si128();
                    dr_prediction_z2_HxW_avx2_simd_7(base_y_c256, min_y, &mut base_y_offset128);
                    let mut a0_y128: __m128i = _mm_maskload_epi32(
                        left.offset(min_y as isize) as *mut i32 as *const i32,
                        *(LoadMaskz2.0[(offset_diff as i32 / 4) as usize].as_ptr() as *mut __m128i),
                    );
                    let mut a1_y128: __m128i = _mm_maskload_epi32(
                        left.offset(min_y as isize).offset(1) as *mut i32 as *const i32,
                        *(LoadMaskz2.0[(offset_diff as i32 / 4) as usize].as_ptr() as *mut __m128i),
                    );
                    a0_y128 = _mm_shuffle_epi8(a0_y128, base_y_offset128);
                    a1_y128 = _mm_shuffle_epi8(a1_y128, base_y_offset128);
                    a0_y = _mm256_cvtepu8_epi16(a0_y128);
                    a1_y = _mm256_cvtepu8_epi16(a1_y128);
                } else {
                    base_y_c256 = _mm256_andnot_si256(mask256, base_y_c256);
                    _mm256_store_si256(base_y_c.0.as_mut_ptr() as *mut __m256i, base_y_c256);
                    a0_y = _mm256_setr_epi16(
                        *left.offset(base_y_c.0[0] as isize) as i16,
                        *left.offset(base_y_c.0[1] as isize) as i16,
                        *left.offset(base_y_c.0[2] as isize) as i16,
                        *left.offset(base_y_c.0[3] as isize) as i16,
                        *left.offset(base_y_c.0[4] as isize) as i16,
                        *left.offset(base_y_c.0[5] as isize) as i16,
                        *left.offset(base_y_c.0[6] as isize) as i16,
                        *left.offset(base_y_c.0[7] as isize) as i16,
                        *left.offset(base_y_c.0[8] as isize) as i16,
                        *left.offset(base_y_c.0[9] as isize) as i16,
                        *left.offset(base_y_c.0[10] as isize) as i16,
                        *left.offset(base_y_c.0[11] as isize) as i16,
                        *left.offset(base_y_c.0[12] as isize) as i16,
                        *left.offset(base_y_c.0[13] as isize) as i16,
                        *left.offset(base_y_c.0[14] as isize) as i16,
                        *left.offset(base_y_c.0[15] as isize) as i16,
                    );
                    base_y_c256 = _mm256_add_epi16(base_y_c256, c1);
                    _mm256_store_si256(base_y_c.0.as_mut_ptr() as *mut __m256i, base_y_c256);
                    a1_y = _mm256_setr_epi16(
                        *left.offset(base_y_c.0[0] as isize) as i16,
                        *left.offset(base_y_c.0[1] as isize) as i16,
                        *left.offset(base_y_c.0[2] as isize) as i16,
                        *left.offset(base_y_c.0[3] as isize) as i16,
                        *left.offset(base_y_c.0[4] as isize) as i16,
                        *left.offset(base_y_c.0[5] as isize) as i16,
                        *left.offset(base_y_c.0[6] as isize) as i16,
                        *left.offset(base_y_c.0[7] as isize) as i16,
                        *left.offset(base_y_c.0[8] as isize) as i16,
                        *left.offset(base_y_c.0[9] as isize) as i16,
                        *left.offset(base_y_c.0[10] as isize) as i16,
                        *left.offset(base_y_c.0[11] as isize) as i16,
                        *left.offset(base_y_c.0[12] as isize) as i16,
                        *left.offset(base_y_c.0[13] as isize) as i16,
                        *left.offset(base_y_c.0[14] as isize) as i16,
                        *left.offset(base_y_c.0[15] as isize) as i16,
                    );
                }
                let mut _rw256 = [a32, b, diff, res, shifty];
                dr_prediction_z2_HxW_avx2_simd_8(
                    &mut resy,
                    [a0_y, a16, a1_y, c3f, y_c256],
                    &mut _rw256,
                );
                [a32, b, diff, res, shifty] = _rw256;
            } else {
                resy = _mm_setzero_si128();
            }
            resxy = _mm_blendv_epi8(
                resx,
                resy,
                *(BaseMask.0[base_min_diff as usize].as_ptr() as *mut __m128i),
            );
            _mm_storeu_si128(dst.offset(j as isize) as *mut __m128i, resxy);
        } // for j
        dst = dst.offset(stride);
    }
}

// Directional prediction, zone 2: 90 < angle < 180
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
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);
    match bw {
        4 => {
            dr_prediction_z2_Nx4_avx2(
                bh,
                dst,
                stride,
                above,
                left,
                upsample_above,
                upsample_left,
                dx,
                dy,
            );
        }
        8 => {
            dr_prediction_z2_Nx8_avx2(
                bh,
                dst,
                stride,
                above,
                left,
                upsample_above,
                upsample_left,
                dx,
                dy,
            );
        }
        _ => {
            dr_prediction_z2_HxW_avx2(
                bh,
                bw,
                dst,
                stride,
                above,
                left,
                upsample_above,
                upsample_left,
                dx,
                dy,
            );
        }
    }
    return;
}

// z3 functions
#[inline]
#[target_feature(enable = "avx2")]
fn transpose16x32_avx2_core(x: &[__m256i; 16], d: &mut [__m256i; 16]) {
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
    w0 = _mm256_unpacklo_epi8(x[0], x[1]);
    w1 = _mm256_unpacklo_epi8(x[2], x[3]);
    w2 = _mm256_unpacklo_epi8(x[4], x[5]);
    w3 = _mm256_unpacklo_epi8(x[6], x[7]);
    w8 = _mm256_unpacklo_epi8(x[8], x[9]);
    w9 = _mm256_unpacklo_epi8(x[10], x[11]);
    w10 = _mm256_unpacklo_epi8(x[12], x[13]);
    w11 = _mm256_unpacklo_epi8(x[14], x[15]);
    w4 = _mm256_unpacklo_epi16(w0, w1);
    w5 = _mm256_unpacklo_epi16(w2, w3);
    w12 = _mm256_unpacklo_epi16(w8, w9);
    w13 = _mm256_unpacklo_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    // Store first 4-line result
    d[0] = _mm256_unpacklo_epi64(w6, w14);
    d[1] = _mm256_unpackhi_epi64(w6, w14);
    d[2] = _mm256_unpacklo_epi64(w7, w15);
    d[3] = _mm256_unpackhi_epi64(w7, w15);
    w4 = _mm256_unpackhi_epi16(w0, w1);
    w5 = _mm256_unpackhi_epi16(w2, w3);
    w12 = _mm256_unpackhi_epi16(w8, w9);
    w13 = _mm256_unpackhi_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    // Store second 4-line result
    d[4] = _mm256_unpacklo_epi64(w6, w14);
    d[5] = _mm256_unpackhi_epi64(w6, w14);
    d[6] = _mm256_unpacklo_epi64(w7, w15);
    d[7] = _mm256_unpackhi_epi64(w7, w15);
    // upper half
    w0 = _mm256_unpackhi_epi8(x[0], x[1]);
    w1 = _mm256_unpackhi_epi8(x[2], x[3]);
    w2 = _mm256_unpackhi_epi8(x[4], x[5]);
    w3 = _mm256_unpackhi_epi8(x[6], x[7]);
    w8 = _mm256_unpackhi_epi8(x[8], x[9]);
    w9 = _mm256_unpackhi_epi8(x[10], x[11]);
    w10 = _mm256_unpackhi_epi8(x[12], x[13]);
    w11 = _mm256_unpackhi_epi8(x[14], x[15]);
    w4 = _mm256_unpacklo_epi16(w0, w1);
    w5 = _mm256_unpacklo_epi16(w2, w3);
    w12 = _mm256_unpacklo_epi16(w8, w9);
    w13 = _mm256_unpacklo_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    // Store first 4-line result
    d[8] = _mm256_unpacklo_epi64(w6, w14);
    d[9] = _mm256_unpackhi_epi64(w6, w14);
    d[10] = _mm256_unpacklo_epi64(w7, w15);
    d[11] = _mm256_unpackhi_epi64(w7, w15);
    w4 = _mm256_unpackhi_epi16(w0, w1);
    w5 = _mm256_unpackhi_epi16(w2, w3);
    w12 = _mm256_unpackhi_epi16(w8, w9);
    w13 = _mm256_unpackhi_epi16(w10, w11);
    w6 = _mm256_unpacklo_epi32(w4, w5);
    w7 = _mm256_unpackhi_epi32(w4, w5);
    w14 = _mm256_unpacklo_epi32(w12, w13);
    w15 = _mm256_unpackhi_epi32(w12, w13);
    // Store second 4-line result
    d[12] = _mm256_unpacklo_epi64(w6, w14);
    d[13] = _mm256_unpackhi_epi64(w6, w14);
    d[14] = _mm256_unpacklo_epi64(w7, w15);
    d[15] = _mm256_unpackhi_epi64(w7, w15);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn transpose16x32_avx2(x: *mut __m256i, d: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `x` (>= 16 `__m256i`), `d` (>= 16 `__m256i`).
    let x_v: [__m256i; 16] = core::ptr::read(x as *const [__m256i; 16]);
    transpose16x32_avx2_core(&x_v, &mut *(d as *mut [__m256i; 16]));
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_4x4_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_4x4_avx2`.
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 4] = [_mm_setzero_si128(); 4];
    dr_prediction_z1_HxW_internal_avx2(4, 4, dstvec.as_mut_ptr(), left, upsample_left, dy);
    transpose4x8_8x4_low_sse2(
        dstvec.as_mut_ptr(),
        dstvec.as_mut_ptr().offset(1),
        dstvec.as_mut_ptr().offset(2),
        dstvec.as_mut_ptr().offset(3),
        d.as_mut_ptr(),
        d.as_mut_ptr().offset(1),
        d.as_mut_ptr().offset(2),
        d.as_mut_ptr().offset(3),
    );
    core::ptr::write_unaligned(dst.offset(stride * 0) as *mut i32, _mm_cvtsi128_si32(d[0]));
    core::ptr::write_unaligned(dst.offset(stride * 1) as *mut i32, _mm_cvtsi128_si32(d[1]));
    core::ptr::write_unaligned(dst.offset(stride * 2) as *mut i32, _mm_cvtsi128_si32(d[2]));
    core::ptr::write_unaligned(dst.offset(stride * 3) as *mut i32, _mm_cvtsi128_si32(d[3]));
    return;
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_8x8_avx2_simd_1(d: &mut [__m128i; 8], dstvec: &[__m128i; 8]) {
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
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_8x8_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_8x8_avx2`.
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2(8, 8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    dr_prediction_z3_8x8_avx2_simd_1(&mut d, &dstvec);
    _mm_storel_epi64(dst.offset(0 * stride) as *mut __m128i, d[0]);
    _mm_storel_epi64(
        dst.offset(1 * stride) as *mut __m128i,
        _mm_srli_si128::<8>(d[0]),
    );
    _mm_storel_epi64(dst.offset(2 * stride) as *mut __m128i, d[1]);
    _mm_storel_epi64(
        dst.offset(3 * stride) as *mut __m128i,
        _mm_srli_si128::<8>(d[1]),
    );
    _mm_storel_epi64(dst.offset(4 * stride) as *mut __m128i, d[2]);
    _mm_storel_epi64(
        dst.offset(5 * stride) as *mut __m128i,
        _mm_srli_si128::<8>(d[2]),
    );
    _mm_storel_epi64(dst.offset(6 * stride) as *mut __m128i, d[3]);
    _mm_storel_epi64(
        dst.offset(7 * stride) as *mut __m128i,
        _mm_srli_si128::<8>(d[3]),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_4x8_avx2_simd_1(d: &mut [__m128i; 8], dstvec: &[__m128i; 4]) {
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
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_4x8_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_4x8_avx2`.
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2(8, 4, dstvec.as_mut_ptr(), left, upsample_left, dy);
    dr_prediction_z3_4x8_avx2_simd_1(&mut d, &dstvec);
    for i in 0..8 {
        core::ptr::write_unaligned(
            dst.offset(stride * i as isize) as *mut i32,
            _mm_cvtsi128_si32(d[i as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_8x4_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_8x4_avx2`.
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 4] = [_mm_setzero_si128(); 4];
    dr_prediction_z1_HxW_internal_avx2(4, 8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    transpose8x8_low_sse2(
        dstvec.as_mut_ptr(),
        dstvec.as_mut_ptr().offset(1),
        dstvec.as_mut_ptr().offset(2),
        dstvec.as_mut_ptr().offset(3),
        dstvec.as_mut_ptr().offset(4),
        dstvec.as_mut_ptr().offset(5),
        dstvec.as_mut_ptr().offset(6),
        dstvec.as_mut_ptr().offset(7),
        d.as_mut_ptr(),
        d.as_mut_ptr().offset(1),
        d.as_mut_ptr().offset(2),
        d.as_mut_ptr().offset(3),
    );
    _mm_storel_epi64(dst.offset(0 * stride) as *mut __m128i, d[0]);
    _mm_storel_epi64(dst.offset(1 * stride) as *mut __m128i, d[1]);
    _mm_storel_epi64(dst.offset(2 * stride) as *mut __m128i, d[2]);
    _mm_storel_epi64(dst.offset(3 * stride) as *mut __m128i, d[3]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_8x16_avx2_simd_1(d: &mut [__m128i; 8], dstvec: &[__m128i; 8]) {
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
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_8x16_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_8x16_avx2`.
    let mut dstvec: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2(16, 8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    dr_prediction_z3_8x16_avx2_simd_1(&mut d, &dstvec);
    for i in 0..8 {
        _mm_storel_epi64(
            dst.offset(i as isize * stride) as *mut __m128i,
            d[i as usize],
        );
        _mm_storel_epi64(
            dst.offset((i + 8) as isize * stride) as *mut __m128i,
            _mm_srli_si128::<8>(d[i as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_16x8_avx2_simd_1(d: &mut [__m128i; 16], dstvec: &[__m128i; 16]) {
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
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_16x8_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_16x8_avx2`.
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2(8, 16, dstvec.as_mut_ptr(), left, upsample_left, dy);
    dr_prediction_z3_16x8_avx2_simd_1(&mut d, &dstvec);
    for i in 0..8 {
        _mm_storeu_si128(
            dst.offset(i as isize * stride) as *mut __m128i,
            d[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_4x16_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_4x16_avx2`.
    let mut dstvec: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2(16, 4, dstvec.as_mut_ptr(), left, upsample_left, dy);
    transpose4x16_sse2(dstvec.as_mut_ptr(), d.as_mut_ptr());
    for i in 0..16 {
        core::ptr::write_unaligned(
            dst.offset(stride * i as isize) as *mut i32,
            _mm_cvtsi128_si32(d[i as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_16x4_avx2_simd_1(d: &mut [__m128i; 8], dstvec: &[__m128i; 16]) {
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
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_16x4_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_16x4_avx2`.
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 8] = [_mm_setzero_si128(); 8];
    dr_prediction_z1_HxW_internal_avx2(4, 16, dstvec.as_mut_ptr(), left, upsample_left, dy);
    dr_prediction_z3_16x4_avx2_simd_1(&mut d, &dstvec);
    for i in 0..4 {
        _mm_storeu_si128(
            dst.offset(i as isize * stride) as *mut __m128i,
            d[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_8x32_avx2_simd_1(d: &mut [__m256i; 16], dstvec: &mut [__m256i; 16]) {
    for i in 8..16 {
        dstvec[i as usize] = _mm256_setzero_si256();
    }
    transpose16x32_avx2_core(&*dstvec, d);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_8x32_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_8x32_avx2`.
    let mut dstvec: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    let mut d: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    dr_prediction_z1_32xN_internal_avx2(8, dstvec.as_mut_ptr(), left, upsample_left, dy);
    dr_prediction_z3_8x32_avx2_simd_1(&mut d, &mut dstvec);
    for i in 0..16 {
        _mm_storel_epi64(
            dst.offset(i as isize * stride) as *mut __m128i,
            _mm256_castsi256_si128(d[i as usize]),
        );
    }
    for i in 0..16 {
        _mm_storel_epi64(
            dst.offset((i + 16) as isize * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d[i as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn dr_prediction_z3_32x8_avx2_simd_1(d: &mut [__m128i; 16], dstvec: &[__m128i; 32]) {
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
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_32x8_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_32x8_avx2`.
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2(8, 32, dstvec.as_mut_ptr(), left, upsample_left, dy);
    dr_prediction_z3_32x8_avx2_simd_1(&mut d, &dstvec);
    for i in 0..8 {
        _mm_storeu_si128(
            dst.offset(i as isize * stride) as *mut __m128i,
            d[i as usize],
        );
        _mm_storeu_si128(
            dst.offset(i as isize * stride).offset(16) as *mut __m128i,
            d[(i + 8) as usize],
        );
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_16x16_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_16x16_avx2`.
    let mut dstvec: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2(16, 16, dstvec.as_mut_ptr(), left, upsample_left, dy);
    transpose16x16_sse2(dstvec.as_mut_ptr(), d.as_mut_ptr());
    for i in 0..16 {
        _mm_storeu_si128(
            dst.offset(i as isize * stride) as *mut __m128i,
            d[i as usize],
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_32x32_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_32x32_avx2`.
    let mut dstvec: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    let mut d: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    dr_prediction_z1_32xN_internal_avx2(32, dstvec.as_mut_ptr(), left, upsample_left, dy);
    transpose16x32_avx2_core(
        (&dstvec[..16]).try_into().unwrap(),
        (&mut d[..16]).try_into().unwrap(),
    );
    transpose16x32_avx2(dstvec.as_mut_ptr().offset(16), d.as_mut_ptr().offset(16));
    for j in 0..16 {
        _mm_storeu_si128(
            dst.offset(j as isize * stride) as *mut __m128i,
            _mm256_castsi256_si128(d[j as usize]),
        );
        _mm_storeu_si128(
            dst.offset(j as isize * stride).offset(16) as *mut __m128i,
            _mm256_castsi256_si128(d[(j + 16) as usize]),
        );
    }
    for j in 0..16 {
        _mm_storeu_si128(
            dst.offset((j + 16) as isize * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d[j as usize]),
        );
        _mm_storeu_si128(
            dst.offset((j + 16) as isize * stride).offset(16) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d[(j + 16) as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_64x64_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_64x64_avx2`.
    let mut dstT: Aligned16<[u8; (64 * 64) as usize]> = Aligned16([0; (64 * 64) as usize]);
    dr_prediction_z1_64xN_avx2(64, dstT.0.as_mut_ptr(), 64, left, upsample_left, dy);
    transpose(dstT.0.as_mut_ptr() as *const u8, 64, dst, stride, 64, 64);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_16x32_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_16x32_avx2`.
    let mut dstvec: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    let mut d: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    dr_prediction_z1_32xN_internal_avx2(16, dstvec.as_mut_ptr(), left, upsample_left, dy);
    transpose16x32_avx2_core(&dstvec, &mut d);
    // store
    for j in 0..16 {
        _mm_storeu_si128(
            dst.offset(j as isize * stride) as *mut __m128i,
            _mm256_castsi256_si128(d[j as usize]),
        );
        _mm_storeu_si128(
            dst.offset((j + 16) as isize * stride) as *mut __m128i,
            _mm256_extracti128_si256::<1>(d[j as usize]),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_32x16_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_32x16_avx2`.
    let mut dstvec: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2(16, 32, dstvec.as_mut_ptr(), left, upsample_left, dy);
    for i in (0..32).step_by(16) {
        transpose16x16_sse2(dstvec.as_mut_ptr().offset(i as isize), d.as_mut_ptr());
        for j in 0..16 {
            _mm_storeu_si128(
                dst.offset(j as isize * stride).offset(i as isize) as *mut __m128i,
                d[j as usize],
            );
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_32x64_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_32x64_avx2`.
    let mut dstT: Aligned16<[u8; (64 * 32) as usize]> = Aligned16([0; (64 * 32) as usize]);
    dr_prediction_z1_64xN_avx2(32, dstT.0.as_mut_ptr(), 64, left, upsample_left, dy);
    transpose(dstT.0.as_mut_ptr() as *const u8, 64, dst, stride, 32, 64);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_64x32_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_64x32_avx2`.
    let mut dstT: Aligned16<[u8; (32 * 64) as usize]> = Aligned16([0; (32 * 64) as usize]);
    dr_prediction_z1_32xN_avx2(64, dstT.0.as_mut_ptr(), 32, left, upsample_left, dy);
    transpose(dstT.0.as_mut_ptr() as *const u8, 32, dst, stride, 64, 32);
    return;
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_16x64_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_16x64_avx2`.
    let mut dstT: Aligned16<[u8; (64 * 16) as usize]> = Aligned16([0; (64 * 16) as usize]);
    dr_prediction_z1_64xN_avx2(16, dstT.0.as_mut_ptr(), 64, left, upsample_left, dy);
    transpose(dstT.0.as_mut_ptr() as *const u8, 64, dst, stride, 16, 64);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn dr_prediction_z3_64x16_avx2(
    dst: *mut u8,
    stride: isize,
    left: *const u8,
    upsample_left: i32,
    dy: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dst`, `left`) are valid for the region and alignment accessed by `dr_prediction_z3_64x16_avx2`.
    let mut dstvec: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    dr_prediction_z1_HxW_internal_avx2(16, 64, dstvec.as_mut_ptr(), left, upsample_left, dy);
    for i in (0..64).step_by(16) {
        transpose16x16_sse2(dstvec.as_mut_ptr().offset(i as isize), d.as_mut_ptr());
        for j in 0..16 {
            _mm_storeu_si128(
                dst.offset(j as isize * stride).offset(i as isize) as *mut __m128i,
                d[j as usize],
            );
        }
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "avx2")]
fn av1_dr_prediction_z3_avx2_simd_1(dx: i32, dy: i32) {
    let _ = dx;
    debug_assert!(dx == 1);
    debug_assert!(dy > 0);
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
    let _ = above;
    av1_dr_prediction_z3_avx2_simd_1(dx, dy);
    if bw == bh {
        match bw {
            4 => {
                dr_prediction_z3_4x4_avx2(dst, stride, left, upsample_left, dy);
            }
            8 => {
                dr_prediction_z3_8x8_avx2(dst, stride, left, upsample_left, dy);
            }
            16 => {
                dr_prediction_z3_16x16_avx2(dst, stride, left, upsample_left, dy);
            }
            32 => {
                dr_prediction_z3_32x32_avx2(dst, stride, left, upsample_left, dy);
            }
            64 => {
                dr_prediction_z3_64x64_avx2(dst, stride, left, upsample_left, dy);
            }
            _ => {}
        }
    } else {
        if bw < bh {
            if bw + bw == bh {
                match bw {
                    4 => {
                        dr_prediction_z3_4x8_avx2(dst, stride, left, upsample_left, dy);
                    }
                    8 => {
                        dr_prediction_z3_8x16_avx2(dst, stride, left, upsample_left, dy);
                    }
                    16 => {
                        dr_prediction_z3_16x32_avx2(dst, stride, left, upsample_left, dy);
                    }
                    32 => {
                        dr_prediction_z3_32x64_avx2(dst, stride, left, upsample_left, dy);
                    }
                    _ => {}
                }
            } else {
                match bw {
                    4 => {
                        dr_prediction_z3_4x16_avx2(dst, stride, left, upsample_left, dy);
                    }
                    8 => {
                        dr_prediction_z3_8x32_avx2(dst, stride, left, upsample_left, dy);
                    }
                    16 => {
                        dr_prediction_z3_16x64_avx2(dst, stride, left, upsample_left, dy);
                    }
                    _ => {}
                }
            }
        } else {
            // !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
            if bh + bh == bw {
                match bh {
                    4 => {
                        dr_prediction_z3_8x4_avx2(dst, stride, left, upsample_left, dy);
                    }
                    8 => {
                        dr_prediction_z3_16x8_avx2(dst, stride, left, upsample_left, dy);
                    }
                    16 => {
                        dr_prediction_z3_32x16_avx2(dst, stride, left, upsample_left, dy);
                    }
                    32 => {
                        dr_prediction_z3_64x32_avx2(dst, stride, left, upsample_left, dy);
                    }
                    _ => {}
                }
            } else {
                match bh {
                    4 => {
                        dr_prediction_z3_16x4_avx2(dst, stride, left, upsample_left, dy);
                    }
                    8 => {
                        dr_prediction_z3_32x8_avx2(dst, stride, left, upsample_left, dy);
                    }
                    16 => {
                        dr_prediction_z3_64x16_avx2(dst, stride, left, upsample_left, dy);
                    }
                    _ => {}
                }
            }
        }
    }
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
