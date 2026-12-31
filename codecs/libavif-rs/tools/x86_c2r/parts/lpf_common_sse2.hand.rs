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

// Translated by hand from upstream/aom/aom_dsp/x86/lpf_common_sse2.h (ADR 0056,
// ADR 0058). Only the high-bitdepth transposes that the directional
// predictors of aom_dsp/x86/intrapred_avx2.c call are translated
// (highbd_transpose4x8_8x4{,_low,_high}_sse2 and
// highbd_transpose8x8{,_low,_high}_sse2); the loop-filter transposes,
// mm_storelu/mm_storehu, and the low-bitdepth helpers are not. Names, order,
// comments, and intrinsic sequences follow the original; every helper carries
// the smallest target feature its own intrinsics need (SSE2). The `__m128i *`
// parameters stay raw pointers (inputs as `*const`, outputs as `*mut`), so the
// callers' `&dstvec[i]` arguments keep the C aliasing.

use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn highbd_transpose4x8_8x4_low_sse2_val(
    x0: __m128i,
    x1: __m128i,
    x2: __m128i,
    x3: __m128i,
) -> [__m128i; 4] {
    let zero = _mm_setzero_si128();
    let w0 = _mm_unpacklo_epi16(x0, x1); // 00 10 01 11 02 12 03 13
    let w1 = _mm_unpacklo_epi16(x2, x3); // 20 30 21 31 22 32 23 33
    let ww0 = _mm_unpacklo_epi32(w0, w1); // 00 10 20 30 01 11 21 31
    let ww1 = _mm_unpackhi_epi32(w0, w1); // 02 12 22 32 03 13 23 33
    [
        _mm_unpacklo_epi64(ww0, zero), // 00 10 20 30 xx xx xx xx
        _mm_unpackhi_epi64(ww0, zero), // 01 11 21 31 xx xx xx xx
        _mm_unpacklo_epi64(ww1, zero), // 02 12 22 32 xx xx xx xx
        _mm_unpackhi_epi64(ww1, zero), // 03 13 23 33 xx xx xx xx
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn highbd_transpose4x8_8x4_low_sse2(x0: *const __m128i, x1: *const __m128i,
                                               x2: *const __m128i, x3: *const __m128i,
                                               d0: *mut __m128i, d1: *mut __m128i,
                                               d2: *mut __m128i, d3: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    let [r0, r1, r2, r3] = highbd_transpose4x8_8x4_low_sse2_val(*x0, *x1, *x2, *x3);
    *d0 = r0;
    *d1 = r1;
    *d2 = r2;
    *d3 = r3;
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn highbd_transpose4x8_8x4_high_sse2_val(
    x0: __m128i,
    x1: __m128i,
    x2: __m128i,
    x3: __m128i,
) -> [__m128i; 4] {
    let zero = _mm_setzero_si128();
    let w0 = _mm_unpackhi_epi16(x0, x1); // 04 14 05 15 06 16 07 17
    let w1 = _mm_unpackhi_epi16(x2, x3); // 24 34 25 35 26 36 27 37
    let ww2 = _mm_unpacklo_epi32(w0, w1); // 04 14 24 34 05 15 25 35
    let ww3 = _mm_unpackhi_epi32(w0, w1); // 06 16 26 36 07 17 27 37
    [
        _mm_unpacklo_epi64(ww2, zero), // 04 14 24 34 xx xx xx xx
        _mm_unpackhi_epi64(ww2, zero), // 05 15 25 35 xx xx xx xx
        _mm_unpacklo_epi64(ww3, zero), // 06 16 26 36 xx xx xx xx
        _mm_unpackhi_epi64(ww3, zero), // 07 17 27 37 xx xx xx xx
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn highbd_transpose4x8_8x4_high_sse2(x0: *const __m128i, x1: *const __m128i,
                                                x2: *const __m128i, x3: *const __m128i,
                                                d4: *mut __m128i, d5: *mut __m128i,
                                                d6: *mut __m128i, d7: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    let [r4, r5, r6, r7] = highbd_transpose4x8_8x4_high_sse2_val(*x0, *x1, *x2, *x3);
    *d4 = r4;
    *d5 = r5;
    *d6 = r6;
    *d7 = r7;
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn highbd_transpose4x8_8x4_sse2_val(x: [__m128i; 4]) -> [__m128i; 8] {
    let [r0, r1, r2, r3] = highbd_transpose4x8_8x4_low_sse2_val(x[0], x[1], x[2], x[3]);
    let [r4, r5, r6, r7] = highbd_transpose4x8_8x4_high_sse2_val(x[0], x[1], x[2], x[3]);
    [r0, r1, r2, r3, r4, r5, r6, r7]
}

// here in and out pointers (x and d) should be different! we don't store their
// values inside
#[inline]
#[target_feature(enable = "sse2")]
#[allow(clippy::too_many_arguments)]
pub unsafe fn highbd_transpose4x8_8x4_sse2(x0: *const __m128i, x1: *const __m128i,
                                           x2: *const __m128i, x3: *const __m128i,
                                           d0: *mut __m128i, d1: *mut __m128i,
                                           d2: *mut __m128i, d3: *mut __m128i,
                                           d4: *mut __m128i, d5: *mut __m128i,
                                           d6: *mut __m128i, d7: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    highbd_transpose4x8_8x4_low_sse2(x0, x1, x2, x3, d0, d1, d2, d3);
    highbd_transpose4x8_8x4_high_sse2(x0, x1, x2, x3, d4, d5, d6, d7);
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn highbd_transpose8x8_low_sse2_val(x: [__m128i; 8]) -> [__m128i; 4] {
    let w0 = _mm_unpacklo_epi16(x[0], x[1]); // 00 10 01 11 02 12 03 13
    let w1 = _mm_unpacklo_epi16(x[2], x[3]); // 20 30 21 31 22 32 23 33
    let w2 = _mm_unpacklo_epi16(x[4], x[5]); // 40 50 41 51 42 52 43 53
    let w3 = _mm_unpacklo_epi16(x[6], x[7]); // 60 70 61 71 62 72 63 73
    let ww0 = _mm_unpacklo_epi32(w0, w1); // 00 10 20 30 01 11 21 31
    let ww1 = _mm_unpacklo_epi32(w2, w3); // 40 50 60 70 41 51 61 71
    let ww2 = _mm_unpackhi_epi32(w0, w1); // 02 12 22 32 03 13 23 33
    let ww3 = _mm_unpackhi_epi32(w2, w3); // 42 52 62 72 43 53 63 73
    [
        _mm_unpacklo_epi64(ww0, ww1), // 00 10 20 30 40 50 60 70
        _mm_unpackhi_epi64(ww0, ww1), // 01 11 21 31 41 51 61 71
        _mm_unpacklo_epi64(ww2, ww3), // 02 12 22 32 42 52 62 72
        _mm_unpackhi_epi64(ww2, ww3), // 03 13 23 33 43 53 63 73
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
#[allow(clippy::too_many_arguments)]
pub unsafe fn highbd_transpose8x8_low_sse2(x0: *const __m128i, x1: *const __m128i,
                                           x2: *const __m128i, x3: *const __m128i,
                                           x4: *const __m128i, x5: *const __m128i,
                                           x6: *const __m128i, x7: *const __m128i,
                                           d0: *mut __m128i, d1: *mut __m128i,
                                           d2: *mut __m128i, d3: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    let [r0, r1, r2, r3] = highbd_transpose8x8_low_sse2_val([*x0, *x1, *x2, *x3, *x4, *x5, *x6, *x7]);
    *d0 = r0;
    *d1 = r1;
    *d2 = r2;
    *d3 = r3;
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn highbd_transpose8x8_high_sse2_val(x: [__m128i; 8]) -> [__m128i; 4] {
    let w0 = _mm_unpackhi_epi16(x[0], x[1]); // 04 14 05 15 06 16 07 17
    let w1 = _mm_unpackhi_epi16(x[2], x[3]); // 24 34 25 35 26 36 27 37
    let w2 = _mm_unpackhi_epi16(x[4], x[5]); // 44 54 45 55 46 56 47 57
    let w3 = _mm_unpackhi_epi16(x[6], x[7]); // 64 74 65 75 66 76 67 77
    let ww0 = _mm_unpacklo_epi32(w0, w1); // 04 14 24 34 05 15 25 35
    let ww1 = _mm_unpacklo_epi32(w2, w3); // 44 54 64 74 45 55 65 75
    let ww2 = _mm_unpackhi_epi32(w0, w1); // 06 16 26 36 07 17 27 37
    let ww3 = _mm_unpackhi_epi32(w2, w3); // 46 56 66 76 47 57 67 77
    [
        _mm_unpacklo_epi64(ww0, ww1), // 04 14 24 34 44 54 64 74
        _mm_unpackhi_epi64(ww0, ww1), // 05 15 25 35 45 55 65 75
        _mm_unpacklo_epi64(ww2, ww3), // 06 16 26 36 46 56 66 76
        _mm_unpackhi_epi64(ww2, ww3), // 07 17 27 37 47 57 67 77
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
#[allow(clippy::too_many_arguments)]
pub unsafe fn highbd_transpose8x8_high_sse2(x0: *const __m128i, x1: *const __m128i,
                                            x2: *const __m128i, x3: *const __m128i,
                                            x4: *const __m128i, x5: *const __m128i,
                                            x6: *const __m128i, x7: *const __m128i,
                                            d4: *mut __m128i, d5: *mut __m128i,
                                            d6: *mut __m128i, d7: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    let [r4, r5, r6, r7] = highbd_transpose8x8_high_sse2_val([*x0, *x1, *x2, *x3, *x4, *x5, *x6, *x7]);
    *d4 = r4;
    *d5 = r5;
    *d6 = r6;
    *d7 = r7;
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn highbd_transpose8x8_sse2_val(x: [__m128i; 8]) -> [__m128i; 8] {
    let [r0, r1, r2, r3] = highbd_transpose8x8_low_sse2_val(x);
    let [r4, r5, r6, r7] = highbd_transpose8x8_high_sse2_val(x);
    [r0, r1, r2, r3, r4, r5, r6, r7]
}

// here in and out pointers (x and d) should be different! we don't store their
// values inside
#[inline]
#[target_feature(enable = "sse2")]
#[allow(clippy::too_many_arguments)]
pub unsafe fn highbd_transpose8x8_sse2(x0: *const __m128i, x1: *const __m128i,
                                       x2: *const __m128i, x3: *const __m128i,
                                       x4: *const __m128i, x5: *const __m128i,
                                       x6: *const __m128i, x7: *const __m128i,
                                       d0: *mut __m128i, d1: *mut __m128i, d2: *mut __m128i,
                                       d3: *mut __m128i, d4: *mut __m128i, d5: *mut __m128i,
                                       d6: *mut __m128i, d7: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    highbd_transpose8x8_low_sse2(x0, x1, x2, x3, x4, x5, x6, x7, d0, d1, d2, d3);
    highbd_transpose8x8_high_sse2(x0, x1, x2, x3, x4, x5, x6, x7, d4, d5, d6, d7);
}
