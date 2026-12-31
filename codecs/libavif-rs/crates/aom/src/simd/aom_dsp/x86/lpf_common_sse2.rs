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

// Translated from upstream/aom/aom_dsp/x86/lpf_common_sse2.h (ADR 0056, ADR
// 0058). The high-bitdepth transposes that the directional predictors of
// aom_dsp/x86/intrapred_avx2.c call (highbd_transpose4x8_8x4{,_low,_high}_sse2
// and highbd_transpose8x8{,_low,_high}_sse2) were translated by hand first;
// the other inline functions, which the loop filters use, were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058). mm_storelu and mm_storehu
// become macro_rules with the same `memcpy`. Every helper carries `sse2`. The
// `__m128i *` parameters stay raw pointers, so the callers' `&x[i]` arguments
// keep the C aliasing.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use core::arch::x86_64::*;

// From aom_dsp/x86/lpf_common_sse2.h: `memcpy` of the low or high 8 bytes of a
// vector.
macro_rules! mm_storelu {
    ($dst:expr, $v:expr) => {
        core::ptr::copy_nonoverlapping((&raw const $v).cast::<u8>(), ($dst).cast::<u8>(), 8)
    };
}
pub(crate) use mm_storelu;
macro_rules! mm_storehu {
    ($dst:expr, $v:expr) => {
        core::ptr::copy_nonoverlapping((&raw const $v).cast::<u8>().add(8), ($dst).cast::<u8>(), 8)
    };
}
pub(crate) use mm_storehu;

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
pub unsafe fn highbd_transpose4x8_8x4_low_sse2(
    x0: *const __m128i,
    x1: *const __m128i,
    x2: *const __m128i,
    x3: *const __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
) {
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
pub unsafe fn highbd_transpose4x8_8x4_high_sse2(
    x0: *const __m128i,
    x1: *const __m128i,
    x2: *const __m128i,
    x3: *const __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
    d6: *mut __m128i,
    d7: *mut __m128i,
) {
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
pub unsafe fn highbd_transpose4x8_8x4_sse2(
    x0: *const __m128i,
    x1: *const __m128i,
    x2: *const __m128i,
    x3: *const __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
    d6: *mut __m128i,
    d7: *mut __m128i,
) {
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
pub unsafe fn highbd_transpose8x8_low_sse2(
    x0: *const __m128i,
    x1: *const __m128i,
    x2: *const __m128i,
    x3: *const __m128i,
    x4: *const __m128i,
    x5: *const __m128i,
    x6: *const __m128i,
    x7: *const __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    let [r0, r1, r2, r3] =
        highbd_transpose8x8_low_sse2_val([*x0, *x1, *x2, *x3, *x4, *x5, *x6, *x7]);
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
pub unsafe fn highbd_transpose8x8_high_sse2(
    x0: *const __m128i,
    x1: *const __m128i,
    x2: *const __m128i,
    x3: *const __m128i,
    x4: *const __m128i,
    x5: *const __m128i,
    x6: *const __m128i,
    x7: *const __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
    d6: *mut __m128i,
    d7: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    let [r4, r5, r6, r7] =
        highbd_transpose8x8_high_sse2_val([*x0, *x1, *x2, *x3, *x4, *x5, *x6, *x7]);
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
pub unsafe fn highbd_transpose8x8_sse2(
    x0: *const __m128i,
    x1: *const __m128i,
    x2: *const __m128i,
    x3: *const __m128i,
    x4: *const __m128i,
    x5: *const __m128i,
    x6: *const __m128i,
    x7: *const __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
    d6: *mut __m128i,
    d7: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and input/output pointers
    // reference valid, aligned `__m128i` values.
    highbd_transpose8x8_low_sse2(x0, x1, x2, x3, x4, x5, x6, x7, d0, d1, d2, d3);
    highbd_transpose8x8_high_sse2(x0, x1, x2, x3, x4, x5, x6, x7, d4, d5, d6, d7);
}

// SSE2
#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn highbd_transpose6x6_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    x4: *mut __m128i,
    x5: *mut __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`x0`, `x1`, `x2`, `x3`, `x4`, `x5`, `d0`, `d1`, `d2`, `d3`, `d4`, `d5`) are valid for the region and alignment accessed by `highbd_transpose6x6_sse2`.
    let mut w0: __m128i = _mm_setzero_si128();
    let mut w1: __m128i = _mm_setzero_si128();
    let mut w2: __m128i = _mm_setzero_si128();
    let mut w3: __m128i = _mm_setzero_si128();
    let mut w4: __m128i = _mm_setzero_si128();
    let mut w5: __m128i = _mm_setzero_si128();
    let mut ww0: __m128i = _mm_setzero_si128();
    // 00 01 02 03 04 05 xx xx
    // 10 11 12 13 14 15 xx xx
    // 20 21 22 23 24 25 xx xx
    // 30 31 32 33 34 35 xx xx
    // 40 41 42 43 44 45 xx xx
    // 50 51 52 53 54 55 xx xx
    w0 = _mm_unpacklo_epi16(*x0, *x1); // 00 10 01 11 02 12 03 13
    w1 = _mm_unpacklo_epi16(*x2, *x3); // 20 30 21 31 22 32 23 33
    w2 = _mm_unpacklo_epi16(*x4, *x5); // 40 50 41 51 42 52 43 53
    ww0 = _mm_unpacklo_epi32(w0, w1); // 00 10 20 30 01 11 21 31
    *d0 = _mm_unpacklo_epi64(ww0, w2); // 00 10 20 30 40 50 41 51
    *d1 = _mm_unpackhi_epi64(ww0, _mm_srli_si128::<4>(w2)); // 01 11 21 31 41 51 xx xx
    ww0 = _mm_unpackhi_epi32(w0, w1); // 02 12 22 32 03 13 23 33
    *d2 = _mm_unpacklo_epi64(ww0, _mm_srli_si128::<8>(w2)); // 02 12 22 32 42 52 xx xx
    w3 = _mm_unpackhi_epi16(*x0, *x1); // 04 14 05 15 xx xx xx xx
    w4 = _mm_unpackhi_epi16(*x2, *x3); // 24 34 25 35 xx xx xx xx
    w5 = _mm_unpackhi_epi16(*x4, *x5); // 44 54 45 55 xx xx xx xx
    *d3 = _mm_unpackhi_epi64(ww0, _mm_srli_si128::<4>(w2)); // 03 13 23 33 43 53
    ww0 = _mm_unpacklo_epi32(w3, w4); //  04 14 24 34 05 15 25 35
    *d4 = _mm_unpacklo_epi64(ww0, w5); //  04 14 24 34 44 54 45 55
    *d5 = _mm_unpackhi_epi64(ww0, _mm_slli_si128::<4>(w5));
}

// here in and out pointers (x and d arrays) should be different! we don't store
// their values inside
#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn highbd_transpose8x16_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    x4: *mut __m128i,
    x5: *mut __m128i,
    x6: *mut __m128i,
    x7: *mut __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
    d6: *mut __m128i,
    d7: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`x0`, `x1`, `x2`, `x3`, `x4`, `x5`, `x6`, `x7`, `d0`, `d1`, `d2`, `d3`, `d4`, `d5`, `d6`, `d7`) are valid for the region and alignment accessed by `highbd_transpose8x16_sse2`.
    highbd_transpose8x8_sse2(
        x0, x1, x2, x3, x4, x5, x6, x7, d0, d1, d2, d3, d4, d5, d6, d7,
    );
    highbd_transpose8x8_sse2(
        x0.offset(1),
        x1.offset(1),
        x2.offset(1),
        x3.offset(1),
        x4.offset(1),
        x5.offset(1),
        x6.offset(1),
        x7.offset(1),
        d0.offset(1),
        d1.offset(1),
        d2.offset(1),
        d3.offset(1),
        d4.offset(1),
        d5.offset(1),
        d6.offset(1),
        d7.offset(1),
    );
}

// Low bit depth functions
#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose4x8_8x4_low_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`x0`, `x1`, `x2`, `x3`, `d0`, `d1`, `d2`, `d3`) are valid for the region and alignment accessed by `transpose4x8_8x4_low_sse2`.
    // input
    // x0   00 01 02 03 04 05 06 07 xx xx xx xx xx xx xx xx
    // x1   10 11 12 13 14 15 16 17 xx xx xx xx xx xx xx xx
    // x2   20 21 22 23 24 25 26 27 xx xx xx xx xx xx xx xx
    // x3   30 31 32 33 34 35 36 37 xx xx xx xx xx xx xx xx
    // output
    // 00 10 20 30 xx xx xx xx xx xx xx xx xx xx xx xx
    // 01 11 21 31 xx xx xx xx xx xx xx xx xx xx xx xx
    // 02 12 22 32 xx xx xx xx xx xx xx xx xx xx xx xx
    // 03 13 23 33 xx xx xx xx xx xx xx xx xx xx xx xx
    let mut w0: __m128i = _mm_setzero_si128();
    let mut w1: __m128i = _mm_setzero_si128();
    w0 = _mm_unpacklo_epi8(*x0, *x1); // 00 10 01 11 02 12 03 13 04 14 05 15 06 16 07 17
    w1 = _mm_unpacklo_epi8(*x2, *x3); // 20 30 21 31 22 32 23 33 24 34 25 35 26 36 27 37
    *d0 = _mm_unpacklo_epi16(w0, w1); // 00 10 20 30 01 11 21 31 02 12 22 32 03 13 23 33
    *d1 = _mm_srli_si128::<4>(*d0); // 01 11 21 31 xx xx xx xx xx xx xx xx xx xx xx xx
    *d2 = _mm_srli_si128::<8>(*d0); // 02 12 22 32 xx xx xx xx xx xx xx xx xx xx xx xx
    *d3 = _mm_srli_si128::<12>(*d0);
}

// 03 13 23 33 xx xx xx xx xx xx xx xx xx xx xx xx
#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn transpose4x8_8x4_sse2_core(
    x0: __m128i,
    x1: __m128i,
    x2: __m128i,
    x3: __m128i,
    d0: &mut __m128i,
    d1: &mut __m128i,
    d2: &mut __m128i,
    d3: &mut __m128i,
    d4: &mut __m128i,
    d5: &mut __m128i,
    d6: &mut __m128i,
    d7: &mut __m128i,
) {
    // input
    // x0   00 01 02 03 04 05 06 07 xx xx xx xx xx xx xx xx
    // x1   10 11 12 13 14 15 16 17 xx xx xx xx xx xx xx xx
    // x2   20 21 22 23 24 25 26 27 xx xx xx xx xx xx xx xx
    // x3   30 31 32 33 34 35 36 37 xx xx xx xx xx xx xx xx
    // output
    // 00 10 20 30 xx xx xx xx xx xx xx xx xx xx xx xx
    // 01 11 21 31 xx xx xx xx xx xx xx xx xx xx xx xx
    // 02 12 22 32 xx xx xx xx xx xx xx xx xx xx xx xx
    // 03 13 23 33 xx xx xx xx xx xx xx xx xx xx xx xx
    // 04 14 24 34 xx xx xx xx xx xx xx xx xx xx xx xx
    // 05 15 25 35 xx xx xx xx xx xx xx xx xx xx xx xx
    // 06 16 26 36 xx xx xx xx xx xx xx xx xx xx xx xx
    // 07 17 27 37 xx xx xx xx xx xx xx xx xx xx xx xx
    let mut w0: __m128i;
    let mut w1: __m128i;
    let mut ww0: __m128i;
    let mut ww1: __m128i;
    w0 = _mm_unpacklo_epi8(x0, x1); // 00 10 01 11 02 12 03 13 04 14 05 15 06 16 07 17
    w1 = _mm_unpacklo_epi8(x2, x3); // 20 30 21 31 22 32 23 33 24 34 25 35 26 36 27 37
    ww0 = _mm_unpacklo_epi16(w0, w1); // 00 10 20 30 01 11 21 31 02 12 22 32 03 13 23 33
    ww1 = _mm_unpackhi_epi16(w0, w1); // 04 14 24 34 05 15 25 35 06 16 26 36 07 17 27 37
    *d0 = ww0; // 00 10 20 30 xx xx xx xx xx xx xx xx xx xx xx xx
    *d1 = _mm_srli_si128::<4>(ww0); // 01 11 21 31 xx xx xx xx xx xx xx xx xx xx xx xx
    *d2 = _mm_srli_si128::<8>(ww0); // 02 12 22 32 xx xx xx xx xx xx xx xx xx xx xx xx
    *d3 = _mm_srli_si128::<12>(ww0); // 03 13 23 33 xx xx xx xx xx xx xx xx xx xx xx xx
    *d4 = ww1; // 04 14 24 34 xx xx xx xx xx xx xx xx xx xx xx xx
    *d5 = _mm_srli_si128::<4>(ww1); // 05 15 25 35 xx xx xx xx xx xx xx xx xx xx xx xx
    *d6 = _mm_srli_si128::<8>(ww1); // 06 16 26 36 xx xx xx xx xx xx xx xx xx xx xx xx
    *d7 = _mm_srli_si128::<12>(ww1);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose4x8_8x4_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
    d6: *mut __m128i,
    d7: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `x0` (valid `__m128i`), `x1` (valid `__m128i`), `x2` (valid `__m128i`), `x3` (valid `__m128i`), `d0` (valid `__m128i`), `d1` (valid `__m128i`), `d2` (valid `__m128i`), `d3` (valid `__m128i`), `d4` (valid `__m128i`), `d5` (valid `__m128i`), `d6` (valid `__m128i`), `d7` (valid `__m128i`).
    let x0_v = *x0;
    let x1_v = *x1;
    let x2_v = *x2;
    let x3_v = *x3;
    let mut d0_v = _mm_setzero_si128();
    let mut d1_v = _mm_setzero_si128();
    let mut d2_v = _mm_setzero_si128();
    let mut d3_v = _mm_setzero_si128();
    let mut d4_v = _mm_setzero_si128();
    let mut d5_v = _mm_setzero_si128();
    let mut d6_v = _mm_setzero_si128();
    let mut d7_v = _mm_setzero_si128();
    transpose4x8_8x4_sse2_core(
        x0_v, x1_v, x2_v, x3_v, &mut d0_v, &mut d1_v, &mut d2_v, &mut d3_v, &mut d4_v, &mut d5_v,
        &mut d6_v, &mut d7_v,
    );
    *d0 = d0_v;
    *d1 = d1_v;
    *d2 = d2_v;
    *d3 = d3_v;
    *d4 = d4_v;
    *d5 = d5_v;
    *d6 = d6_v;
    *d7 = d7_v;
}

// 07 17 27 37 xx xx xx xx xx xx xx xx xx xx xx xx
#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose8x8_low_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    x4: *mut __m128i,
    x5: *mut __m128i,
    x6: *mut __m128i,
    x7: *mut __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`x0`, `x1`, `x2`, `x3`, `x4`, `x5`, `x6`, `x7`, `d0`, `d1`, `d2`, `d3`) are valid for the region and alignment accessed by `transpose8x8_low_sse2`.
    // input
    // x0 00 01 02 03 04 05 06 07
    // x1 10 11 12 13 14 15 16 17
    // x2 20 21 22 23 24 25 26 27
    // x3 30 31 32 33 34 35 36 37
    // x4 40 41 42 43 44 45 46 47
    // x5  50 51 52 53 54 55 56 57
    // x6  60 61 62 63 64 65 66 67
    // x7 70 71 72 73 74 75 76 77
    // output
    // d0 00 10 20 30 40 50 60 70 xx xx xx xx xx xx xx
    // d1 01 11 21 31 41 51 61 71 xx xx xx xx xx xx xx xx
    // d2 02 12 22 32 42 52 62 72 xx xx xx xx xx xx xx xx
    // d3 03 13 23 33 43 53 63 73 xx xx xx xx xx xx xx xx
    let mut w0: __m128i = _mm_setzero_si128();
    let mut w1: __m128i = _mm_setzero_si128();
    let mut w2: __m128i = _mm_setzero_si128();
    let mut w3: __m128i = _mm_setzero_si128();
    let mut w4: __m128i = _mm_setzero_si128();
    let mut w5: __m128i = _mm_setzero_si128();
    w0 = _mm_unpacklo_epi8(*x0, *x1); // 00 10 01 11 02 12 03 13 04 14 05 15 06 16 07 17
    w1 = _mm_unpacklo_epi8(*x2, *x3); // 20 30 21 31 22 32 23 33 24 34 25 35 26 36 27 37
    w2 = _mm_unpacklo_epi8(*x4, *x5); // 40 50 41 51 42 52 43 53 44 54 45 55 46 56 47 57
    w3 = _mm_unpacklo_epi8(*x6, *x7); // 60 70 61 71 62 72 63 73 64 74 65 75 66 76 67 77
    w4 = _mm_unpacklo_epi16(w0, w1); // 00 10 20 30 01 11 21 31 02 12 22 32 03 13 23 33
    w5 = _mm_unpacklo_epi16(w2, w3); // 40 50 60 70 41 51 61 71 42 52 62 72 43 53 63 73
    *d0 = _mm_unpacklo_epi32(w4, w5); // 00 10 20 30 40 50 60 70 01 11 21 31 41 51 61 71
    *d1 = _mm_srli_si128::<8>(*d0);
    *d2 = _mm_unpackhi_epi32(w4, w5); // 02 12 22 32 42 52 62 72 03 13 23 33 43 53 63 73
    *d3 = _mm_srli_si128::<8>(*d2);
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn transpose8x8_sse2_core(
    x0: __m128i,
    x1: __m128i,
    x2: __m128i,
    x3: __m128i,
    x4: __m128i,
    x5: __m128i,
    x6: __m128i,
    x7: __m128i,
    d0d1: &mut __m128i,
    d2d3: &mut __m128i,
    d4d5: &mut __m128i,
    d6d7: &mut __m128i,
) {
    let mut w0: __m128i;
    let mut w1: __m128i;
    let mut w2: __m128i;
    let mut w3: __m128i;
    let mut w4: __m128i;
    let mut w5: __m128i;
    let mut w6: __m128i;
    let mut w7: __m128i;
    // x0 00 01 02 03 04 05 06 07
    // x1 10 11 12 13 14 15 16 17
    w0 = _mm_unpacklo_epi8(x0, x1); // 00 10 01 11 02 12 03 13 04 14 05 15 06 16 07 17
                                    // x2 20 21 22 23 24 25 26 27
                                    // x3 30 31 32 33 34 35 36 37
    w1 = _mm_unpacklo_epi8(x2, x3); // 20 30 21 31 22 32 23 33 24 34 25 35 26 36 27 37
                                    // x4 40 41 42 43 44 45 46 47
                                    // x5  50 51 52 53 54 55 56 57
    w2 = _mm_unpacklo_epi8(x4, x5); // 40 50 41 51 42 52 43 53 44 54 45 55 46 56 47 57
                                    // x6  60 61 62 63 64 65 66 67
                                    // x7 70 71 72 73 74 75 76 77
    w3 = _mm_unpacklo_epi8(x6, x7); // 60 70 61 71 62 72 63 73 64 74 65 75 66 76 67 77
    w4 = _mm_unpacklo_epi16(w0, w1); // 00 10 20 30 01 11 21 31 02 12 22 32 03 13 23 33
    w5 = _mm_unpacklo_epi16(w2, w3); // 40 50 60 70 41 51 61 71 42 52 62 72 43 53 63 73
    *d0d1 = _mm_unpacklo_epi32(w4, w5); // 00 10 20 30 40 50 60 70 01 11 21 31 41 51 61 71
    *d2d3 = _mm_unpackhi_epi32(w4, w5); // 02 12 22 32 42 52 62 72 03 13 23 33 43 53 63 73
    w6 = _mm_unpackhi_epi16(w0, w1); // 04 14 24 34 05 15 25 35 06 16 26 36 07 17 27 37
    w7 = _mm_unpackhi_epi16(w2, w3); // 44 54 64 74 45 55 65 75 46 56 66 76 47 57 67 77
    *d4d5 = _mm_unpacklo_epi32(w6, w7); // 04 14 24 34 44 54 64 74 05 15 25 35 45 55 65 75
    *d6d7 = _mm_unpackhi_epi32(w6, w7);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose8x8_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    x4: *mut __m128i,
    x5: *mut __m128i,
    x6: *mut __m128i,
    x7: *mut __m128i,
    d0d1: *mut __m128i,
    d2d3: *mut __m128i,
    d4d5: *mut __m128i,
    d6d7: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `x0` (valid `__m128i`), `x1` (valid `__m128i`), `x2` (valid `__m128i`), `x3` (valid `__m128i`), `x4` (valid `__m128i`), `x5` (valid `__m128i`), `x6` (valid `__m128i`), `x7` (valid `__m128i`), `d0d1` (valid `__m128i`), `d2d3` (valid `__m128i`), `d4d5` (valid `__m128i`), `d6d7` (valid `__m128i`).
    let x0_v = *x0;
    let x1_v = *x1;
    let x2_v = *x2;
    let x3_v = *x3;
    let x4_v = *x4;
    let x5_v = *x5;
    let x6_v = *x6;
    let x7_v = *x7;
    let mut d0d1_v = _mm_setzero_si128();
    let mut d2d3_v = _mm_setzero_si128();
    let mut d4d5_v = _mm_setzero_si128();
    let mut d6d7_v = _mm_setzero_si128();
    transpose8x8_sse2_core(
        x0_v,
        x1_v,
        x2_v,
        x3_v,
        x4_v,
        x5_v,
        x6_v,
        x7_v,
        &mut d0d1_v,
        &mut d2d3_v,
        &mut d4d5_v,
        &mut d6d7_v,
    );
    *d0d1 = d0d1_v;
    *d2d3 = d2d3_v;
    *d4d5 = d4d5_v;
    *d6d7 = d6d7_v;
}

// 06 16 26 36 46 56 66 76 07 17 27 37 47 57 67 77
#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn transpose16x8_8x16_sse2_core(
    x0: __m128i,
    x1: __m128i,
    x2: __m128i,
    x3: __m128i,
    x4: __m128i,
    x5: __m128i,
    x6: __m128i,
    x7: __m128i,
    x8: __m128i,
    x9: __m128i,
    x10: __m128i,
    x11: __m128i,
    x12: __m128i,
    x13: __m128i,
    x14: __m128i,
    x15: __m128i,
    d0: &mut __m128i,
    d1: &mut __m128i,
    d2: &mut __m128i,
    d3: &mut __m128i,
    d4: &mut __m128i,
    d5: &mut __m128i,
    d6: &mut __m128i,
    d7: &mut __m128i,
) {
    let mut w0: __m128i;
    let mut w1: __m128i;
    let mut w2: __m128i;
    let mut w3: __m128i;
    let mut w4: __m128i;
    let mut w5: __m128i;
    let mut w6: __m128i;
    let mut w7: __m128i;
    let mut w8: __m128i;
    let mut w9: __m128i;
    let mut w10: __m128i;
    let mut w11: __m128i;
    let mut w12: __m128i;
    let mut w13: __m128i;
    let mut w14: __m128i;
    let mut w15: __m128i;
    w0 = _mm_unpacklo_epi8(x0, x1);
    w1 = _mm_unpacklo_epi8(x2, x3);
    w2 = _mm_unpacklo_epi8(x4, x5);
    w3 = _mm_unpacklo_epi8(x6, x7);
    w8 = _mm_unpacklo_epi8(x8, x9);
    w9 = _mm_unpacklo_epi8(x10, x11);
    w10 = _mm_unpacklo_epi8(x12, x13);
    w11 = _mm_unpacklo_epi8(x14, x15);
    w4 = _mm_unpacklo_epi16(w0, w1);
    w5 = _mm_unpacklo_epi16(w2, w3);
    w12 = _mm_unpacklo_epi16(w8, w9);
    w13 = _mm_unpacklo_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store first 4-line result
    *d0 = _mm_unpacklo_epi64(w6, w14);
    *d1 = _mm_unpackhi_epi64(w6, w14);
    *d2 = _mm_unpacklo_epi64(w7, w15);
    *d3 = _mm_unpackhi_epi64(w7, w15);
    w4 = _mm_unpackhi_epi16(w0, w1);
    w5 = _mm_unpackhi_epi16(w2, w3);
    w12 = _mm_unpackhi_epi16(w8, w9);
    w13 = _mm_unpackhi_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store second 4-line result
    *d4 = _mm_unpacklo_epi64(w6, w14);
    *d5 = _mm_unpackhi_epi64(w6, w14);
    *d6 = _mm_unpacklo_epi64(w7, w15);
    *d7 = _mm_unpackhi_epi64(w7, w15);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose16x8_8x16_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    x4: *mut __m128i,
    x5: *mut __m128i,
    x6: *mut __m128i,
    x7: *mut __m128i,
    x8: *mut __m128i,
    x9: *mut __m128i,
    x10: *mut __m128i,
    x11: *mut __m128i,
    x12: *mut __m128i,
    x13: *mut __m128i,
    x14: *mut __m128i,
    x15: *mut __m128i,
    d0: *mut __m128i,
    d1: *mut __m128i,
    d2: *mut __m128i,
    d3: *mut __m128i,
    d4: *mut __m128i,
    d5: *mut __m128i,
    d6: *mut __m128i,
    d7: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `x0` (valid `__m128i`), `x1` (valid `__m128i`), `x2` (valid `__m128i`), `x3` (valid `__m128i`), `x4` (valid `__m128i`), `x5` (valid `__m128i`), `x6` (valid `__m128i`), `x7` (valid `__m128i`), `x8` (valid `__m128i`), `x9` (valid `__m128i`), `x10` (valid `__m128i`), `x11` (valid `__m128i`), `x12` (valid `__m128i`), `x13` (valid `__m128i`), `x14` (valid `__m128i`), `x15` (valid `__m128i`), `d0` (valid `__m128i`), `d1` (valid `__m128i`), `d2` (valid `__m128i`), `d3` (valid `__m128i`), `d4` (valid `__m128i`), `d5` (valid `__m128i`), `d6` (valid `__m128i`), `d7` (valid `__m128i`).
    let x0_v = *x0;
    let x1_v = *x1;
    let x2_v = *x2;
    let x3_v = *x3;
    let x4_v = *x4;
    let x5_v = *x5;
    let x6_v = *x6;
    let x7_v = *x7;
    let x8_v = *x8;
    let x9_v = *x9;
    let x10_v = *x10;
    let x11_v = *x11;
    let x12_v = *x12;
    let x13_v = *x13;
    let x14_v = *x14;
    let x15_v = *x15;
    let mut d0_v = _mm_setzero_si128();
    let mut d1_v = _mm_setzero_si128();
    let mut d2_v = _mm_setzero_si128();
    let mut d3_v = _mm_setzero_si128();
    let mut d4_v = _mm_setzero_si128();
    let mut d5_v = _mm_setzero_si128();
    let mut d6_v = _mm_setzero_si128();
    let mut d7_v = _mm_setzero_si128();
    transpose16x8_8x16_sse2_core(
        x0_v, x1_v, x2_v, x3_v, x4_v, x5_v, x6_v, x7_v, x8_v, x9_v, x10_v, x11_v, x12_v, x13_v,
        x14_v, x15_v, &mut d0_v, &mut d1_v, &mut d2_v, &mut d3_v, &mut d4_v, &mut d5_v, &mut d6_v,
        &mut d7_v,
    );
    *d0 = d0_v;
    *d1 = d1_v;
    *d2 = d2_v;
    *d3 = d3_v;
    *d4 = d4_v;
    *d5 = d5_v;
    *d6 = d6_v;
    *d7 = d7_v;
}

#[inline]
#[target_feature(enable = "sse2")]
pub(crate) fn transpose8x16_16x8_sse2_core(
    x0: __m128i,
    x1: __m128i,
    x2: __m128i,
    x3: __m128i,
    x4: __m128i,
    x5: __m128i,
    x6: __m128i,
    x7: __m128i,
    d0d1: &mut __m128i,
    d2d3: &mut __m128i,
    d4d5: &mut __m128i,
    d6d7: &mut __m128i,
    d8d9: &mut __m128i,
    d10d11: &mut __m128i,
    d12d13: &mut __m128i,
    d14d15: &mut __m128i,
) {
    let mut w0: __m128i;
    let mut w1: __m128i;
    let mut w2: __m128i;
    let mut w3: __m128i;
    let mut w4: __m128i;
    let mut w5: __m128i;
    let mut w6: __m128i;
    let mut w7: __m128i;
    let mut w8: __m128i;
    let mut w9: __m128i;
    let mut w10: __m128i;
    let mut w11: __m128i;
    let mut w12: __m128i;
    let mut w13: __m128i;
    let mut w14: __m128i;
    let mut w15: __m128i;
    w0 = _mm_unpacklo_epi8(x0, x1);
    w1 = _mm_unpacklo_epi8(x2, x3);
    w2 = _mm_unpacklo_epi8(x4, x5);
    w3 = _mm_unpacklo_epi8(x6, x7);
    w8 = _mm_unpackhi_epi8(x0, x1);
    w9 = _mm_unpackhi_epi8(x2, x3);
    w10 = _mm_unpackhi_epi8(x4, x5);
    w11 = _mm_unpackhi_epi8(x6, x7);
    w4 = _mm_unpacklo_epi16(w0, w1);
    w5 = _mm_unpacklo_epi16(w2, w3);
    w12 = _mm_unpacklo_epi16(w8, w9);
    w13 = _mm_unpacklo_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store first 4-line result
    *d0d1 = _mm_unpacklo_epi64(w6, w14);
    *d2d3 = _mm_unpackhi_epi64(w6, w14);
    *d4d5 = _mm_unpacklo_epi64(w7, w15);
    *d6d7 = _mm_unpackhi_epi64(w7, w15);
    w4 = _mm_unpackhi_epi16(w0, w1);
    w5 = _mm_unpackhi_epi16(w2, w3);
    w12 = _mm_unpackhi_epi16(w8, w9);
    w13 = _mm_unpackhi_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store second 4-line result
    *d8d9 = _mm_unpacklo_epi64(w6, w14);
    *d10d11 = _mm_unpackhi_epi64(w6, w14);
    *d12d13 = _mm_unpacklo_epi64(w7, w15);
    *d14d15 = _mm_unpackhi_epi64(w7, w15);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose8x16_16x8_sse2(
    x0: *mut __m128i,
    x1: *mut __m128i,
    x2: *mut __m128i,
    x3: *mut __m128i,
    x4: *mut __m128i,
    x5: *mut __m128i,
    x6: *mut __m128i,
    x7: *mut __m128i,
    d0d1: *mut __m128i,
    d2d3: *mut __m128i,
    d4d5: *mut __m128i,
    d6d7: *mut __m128i,
    d8d9: *mut __m128i,
    d10d11: *mut __m128i,
    d12d13: *mut __m128i,
    d14d15: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `x0` (valid `__m128i`), `x1` (valid `__m128i`), `x2` (valid `__m128i`), `x3` (valid `__m128i`), `x4` (valid `__m128i`), `x5` (valid `__m128i`), `x6` (valid `__m128i`), `x7` (valid `__m128i`), `d0d1` (valid `__m128i`), `d2d3` (valid `__m128i`), `d4d5` (valid `__m128i`), `d6d7` (valid `__m128i`), `d8d9` (valid `__m128i`), `d10d11` (valid `__m128i`), `d12d13` (valid `__m128i`), `d14d15` (valid `__m128i`).
    let x0_v = *x0;
    let x1_v = *x1;
    let x2_v = *x2;
    let x3_v = *x3;
    let x4_v = *x4;
    let x5_v = *x5;
    let x6_v = *x6;
    let x7_v = *x7;
    let mut d0d1_v = _mm_setzero_si128();
    let mut d2d3_v = _mm_setzero_si128();
    let mut d4d5_v = _mm_setzero_si128();
    let mut d6d7_v = _mm_setzero_si128();
    let mut d8d9_v = _mm_setzero_si128();
    let mut d10d11_v = _mm_setzero_si128();
    let mut d12d13_v = _mm_setzero_si128();
    let mut d14d15_v = _mm_setzero_si128();
    transpose8x16_16x8_sse2_core(
        x0_v,
        x1_v,
        x2_v,
        x3_v,
        x4_v,
        x5_v,
        x6_v,
        x7_v,
        &mut d0d1_v,
        &mut d2d3_v,
        &mut d4d5_v,
        &mut d6d7_v,
        &mut d8d9_v,
        &mut d10d11_v,
        &mut d12d13_v,
        &mut d14d15_v,
    );
    *d0d1 = d0d1_v;
    *d2d3 = d2d3_v;
    *d4d5 = d4d5_v;
    *d6d7 = d6d7_v;
    *d8d9 = d8d9_v;
    *d10d11 = d10d11_v;
    *d12d13 = d12d13_v;
    *d14d15 = d14d15_v;
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16x8_simd_1(_in128: [__m128i; 4], _rw128: &mut [__m128i; 6]) {
    let [x10, x12, x4, x5] = _in128;
    let [mut x11, mut x13, mut x14, mut x15, mut x6, mut x7] = *_rw128;
    x11 = _mm_unpacklo_epi8(x14, x15);
    x13 = _mm_unpacklo_epi16(x10, x11);
    x6 = _mm_unpacklo_epi32(x4, x5);
    x7 = _mm_unpackhi_epi32(x4, x5);
    x14 = _mm_unpacklo_epi32(x12, x13);
    x15 = _mm_unpackhi_epi32(x12, x13);
    *_rw128 = [x11, x13, x14, x15, x6, x7];
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16x8_simd_2(_in128: [__m128i; 8], _rw128: &mut [__m128i; 8]) {
    let [x0, x1, x10, x11, x2, x3, x8, x9] = _in128;
    let [mut x12, mut x13, mut x14, mut x15, mut x4, mut x5, mut x6, mut x7] = *_rw128;
    x4 = _mm_unpackhi_epi16(x0, x1);
    x5 = _mm_unpackhi_epi16(x2, x3);
    x12 = _mm_unpackhi_epi16(x8, x9);
    x13 = _mm_unpackhi_epi16(x10, x11);
    x6 = _mm_unpacklo_epi32(x4, x5);
    x7 = _mm_unpackhi_epi32(x4, x5);
    x14 = _mm_unpacklo_epi32(x12, x13);
    x15 = _mm_unpackhi_epi32(x12, x13);
    *_rw128 = [x12, x13, x14, x15, x4, x5, x6, x7];
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16x8(in0: *mut u8, in1: *mut u8, in_p: i32, out: *mut u8, out_p: i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`in0`, `in1`, `out`) are valid for the region and alignment accessed by `transpose_16x8`.
    let mut x0: __m128i = _mm_setzero_si128();
    let mut x1: __m128i = _mm_setzero_si128();
    let mut x2: __m128i = _mm_setzero_si128();
    let mut x3: __m128i = _mm_setzero_si128();
    let mut x4: __m128i = _mm_setzero_si128();
    let mut x5: __m128i = _mm_setzero_si128();
    let mut x6: __m128i = _mm_setzero_si128();
    let mut x7: __m128i = _mm_setzero_si128();
    let mut x8: __m128i = _mm_setzero_si128();
    let mut x9: __m128i = _mm_setzero_si128();
    let mut x10: __m128i = _mm_setzero_si128();
    let mut x11: __m128i = _mm_setzero_si128();
    let mut x12: __m128i = _mm_setzero_si128();
    let mut x13: __m128i = _mm_setzero_si128();
    let mut x14: __m128i = _mm_setzero_si128();
    let mut x15: __m128i = _mm_setzero_si128();
    x0 = _mm_loadl_epi64(in0 as *mut __m128i as *const __m128i);
    x1 = _mm_loadl_epi64(in0.offset(in_p as isize) as *mut __m128i as *const __m128i);
    x0 = _mm_unpacklo_epi8(x0, x1);
    x2 = _mm_loadl_epi64(in0.offset((2 * in_p) as isize) as *mut __m128i as *const __m128i);
    x3 = _mm_loadl_epi64(in0.offset((3 * in_p) as isize) as *mut __m128i as *const __m128i);
    x1 = _mm_unpacklo_epi8(x2, x3);
    x4 = _mm_loadl_epi64(in0.offset((4 * in_p) as isize) as *mut __m128i as *const __m128i);
    x5 = _mm_loadl_epi64(in0.offset((5 * in_p) as isize) as *mut __m128i as *const __m128i);
    x2 = _mm_unpacklo_epi8(x4, x5);
    x6 = _mm_loadl_epi64(in0.offset((6 * in_p) as isize) as *mut __m128i as *const __m128i);
    x7 = _mm_loadl_epi64(in0.offset((7 * in_p) as isize) as *mut __m128i as *const __m128i);
    x3 = _mm_unpacklo_epi8(x6, x7);
    x4 = _mm_unpacklo_epi16(x0, x1);
    x8 = _mm_loadl_epi64(in1 as *mut __m128i as *const __m128i);
    x9 = _mm_loadl_epi64(in1.offset(in_p as isize) as *mut __m128i as *const __m128i);
    x8 = _mm_unpacklo_epi8(x8, x9);
    x5 = _mm_unpacklo_epi16(x2, x3);
    x10 = _mm_loadl_epi64(in1.offset((2 * in_p) as isize) as *mut __m128i as *const __m128i);
    x11 = _mm_loadl_epi64(in1.offset((3 * in_p) as isize) as *mut __m128i as *const __m128i);
    x9 = _mm_unpacklo_epi8(x10, x11);
    x12 = _mm_loadl_epi64(in1.offset((4 * in_p) as isize) as *mut __m128i as *const __m128i);
    x13 = _mm_loadl_epi64(in1.offset((5 * in_p) as isize) as *mut __m128i as *const __m128i);
    x10 = _mm_unpacklo_epi8(x12, x13);
    x12 = _mm_unpacklo_epi16(x8, x9);
    x14 = _mm_loadl_epi64(in1.offset((6 * in_p) as isize) as *mut __m128i as *const __m128i);
    x15 = _mm_loadl_epi64(in1.offset((7 * in_p) as isize) as *mut __m128i as *const __m128i);
    let mut _rw128 = [x11, x13, x14, x15, x6, x7];
    transpose_16x8_simd_1([x10, x12, x4, x5], &mut _rw128);
    [x11, x13, x14, x15, x6, x7] = _rw128;
    // Store first 4-line result
    _mm_storeu_si128(out as *mut __m128i, _mm_unpacklo_epi64(x6, x14));
    _mm_storeu_si128(
        out.offset(out_p as isize) as *mut __m128i,
        _mm_unpackhi_epi64(x6, x14),
    );
    _mm_storeu_si128(
        out.offset((2 * out_p) as isize) as *mut __m128i,
        _mm_unpacklo_epi64(x7, x15),
    );
    _mm_storeu_si128(
        out.offset((3 * out_p) as isize) as *mut __m128i,
        _mm_unpackhi_epi64(x7, x15),
    );
    let mut _rw128 = [x12, x13, x14, x15, x4, x5, x6, x7];
    transpose_16x8_simd_2([x0, x1, x10, x11, x2, x3, x8, x9], &mut _rw128);
    [x12, x13, x14, x15, x4, x5, x6, x7] = _rw128;
    // Store second 4-line result
    _mm_storeu_si128(
        out.offset((4 * out_p) as isize) as *mut __m128i,
        _mm_unpacklo_epi64(x6, x14),
    );
    _mm_storeu_si128(
        out.offset((5 * out_p) as isize) as *mut __m128i,
        _mm_unpackhi_epi64(x6, x14),
    );
    _mm_storeu_si128(
        out.offset((6 * out_p) as isize) as *mut __m128i,
        _mm_unpacklo_epi64(x7, x15),
    );
    _mm_storeu_si128(
        out.offset((7 * out_p) as isize) as *mut __m128i,
        _mm_unpackhi_epi64(x7, x15),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16x8_to_8x16_simd_1(_in128: [__m128i; 8], _esc128: &mut [__m128i; 8]) {
    let [x0, x1, x2, x3, x4, x5, x6, x7] = _in128;
    // a0 a1 b0 b1 c0 c1 d0 d1 A0 A1 B0 B1 C0 C1 D0 D1
    // e0 e1 f0 f1 g0 g1 h0 h1 E0 E1 F0 F1 G0 G1 H0 H1
    // a2 a3 b2 b3 c2 c3 d2 d3 A2 A3 B2 B3 C2 C3 D2 D3
    // e2 e3 f2 f3 g2 g3 h2 h3 E2 E3 F2 F3 G2 G3 H2 H3
    // a4 a5 b4 b5 c4 c5 d4 d5 A4 A5 B4 B5 C4 C5 D4 D5
    // e4 e5 f4 f5 g4 g5 h4 h5 E4 E5 F4 F5 G4 G5 H4 H5
    // a6 a7 b6 b7 c6 c7 d6 d7 A6 A7 B6 B7 C6 C7 D6 D7
    // e6 e7 f6 f7 g6 g7 h6 h7 E6 E7 F6 F7 G6 G7 H6 H7
    let x_s10: __m128i = _mm_unpacklo_epi8(x0, x1);
    let x_s11: __m128i = _mm_unpackhi_epi8(x0, x1);
    let x_s12: __m128i = _mm_unpacklo_epi8(x2, x3);
    let x_s13: __m128i = _mm_unpackhi_epi8(x2, x3);
    let x_s14: __m128i = _mm_unpacklo_epi8(x4, x5);
    let x_s15: __m128i = _mm_unpackhi_epi8(x4, x5);
    let x_s16: __m128i = _mm_unpacklo_epi8(x6, x7);
    let x_s17: __m128i = _mm_unpackhi_epi8(x6, x7);
    // a0 a1 a2 a3 b0 b1 b2 b3 | A0 A1 A2 A3 B0 B1 B2 B3
    // c0 c1 c2 c3 d0 d1 d2 d3 | C0 C1 C2 C3 D0 D1 D2 D3
    // e0 e1 e2 e3 f0 f1 f2 f3 | E0 E1 E2 E3 F0 F1 F2 F3
    // g0 g1 g2 g3 h0 h1 h2 h3 | G0 G1 G2 G3 H0 H1 H2 H3
    // a4 a5 a6 a7 b4 b5 b6 b7 | A4 A5 A6 A7 B4 B5 B6 B7
    // c4 c5 c6 c7 d4 d5 d6 d7 | C4 C5 C6 C7 D4 D5 D6 D7
    // e4 e5 e6 e7 f4 f5 f6 f7 | E4 E5 E6 E7 F4 F5 F6 F7
    // g4 g5 g6 g7 h4 h5 h6 h7 | G4 G5 G6 G7 H4 H5 H6 H7
    let x_s20: __m128i = _mm_unpacklo_epi16(x_s10, x_s12);
    let x_s21: __m128i = _mm_unpackhi_epi16(x_s10, x_s12);
    let x_s22: __m128i = _mm_unpacklo_epi16(x_s11, x_s13);
    let x_s23: __m128i = _mm_unpackhi_epi16(x_s11, x_s13);
    let x_s24: __m128i = _mm_unpacklo_epi16(x_s14, x_s16);
    let x_s25: __m128i = _mm_unpackhi_epi16(x_s14, x_s16);
    let x_s26: __m128i = _mm_unpacklo_epi16(x_s15, x_s17);
    let x_s27: __m128i = _mm_unpackhi_epi16(x_s15, x_s17);
    // a0 a1 a2 a3 a4 a5 a6 a7 | A0 A1 A2 A3 A4 A5 A6 A7
    // b0 b1 b2 b3 b4 b5 b6 b7 | B0 B1 B2 B3 B4 B5 B6 B7
    // c0 c1 c2 c3 c4 c5 c6 c7 | C0 C1 C2 C3 C4 C5 C6 C7
    // d0 d1 d2 d3 d4 d5 d6 d7 | D0 D1 D2 D3 D4 D5 D6 D7
    // e0 e1 e2 e3 e4 e5 e6 e7 | E0 E1 E2 E3 E4 E5 E6 E7
    // f0 f1 f2 f3 f4 f5 f6 f7 | F0 F1 F2 F3 F4 F5 F6 F7
    // g0 g1 g2 g3 g4 g5 g6 g7 | G0 G1 G2 G3 G4 G5 G6 G7
    // h0 h1 h2 h3 h4 h5 h6 h7 | H0 H1 H2 H3 H4 H5 H6 H7
    let x_s30: __m128i = _mm_unpacklo_epi32(x_s20, x_s24);
    let x_s31: __m128i = _mm_unpackhi_epi32(x_s20, x_s24);
    let x_s32: __m128i = _mm_unpacklo_epi32(x_s21, x_s25);
    let x_s33: __m128i = _mm_unpackhi_epi32(x_s21, x_s25);
    let x_s34: __m128i = _mm_unpacklo_epi32(x_s22, x_s26);
    let x_s35: __m128i = _mm_unpackhi_epi32(x_s22, x_s26);
    let x_s36: __m128i = _mm_unpacklo_epi32(x_s23, x_s27);
    let x_s37: __m128i = _mm_unpackhi_epi32(x_s23, x_s27);
    *_esc128 = [x_s30, x_s31, x_s32, x_s33, x_s34, x_s35, x_s36, x_s37];
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16x8_to_8x16(src: *mut u8, in_p: i32, dst: *mut u8, out_p: i32) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `dst`) are valid for the region and alignment accessed by `transpose_16x8_to_8x16`.
    // a0 b0 c0 d0 e0 f0 g0 h0 A0 B0 C0 D0 E0 F0 G0 H0
    // a1 b1 c1 d1 e1 f1 g1 h1 A1 B1 C1 D1 E1 F1 G1 H1
    // a2 b2 c2 d2 e2 f2 g2 h2 A2 B2 C2 D2 E2 F2 G2 H2
    // a3 b3 c3 d3 e3 f3 g3 h3 A3 B3 C3 D3 E3 F3 G3 H3
    // a4 b4 c4 d4 e4 f4 g4 h4 A4 B4 C4 D4 E4 F4 G4 H4
    // a5 b5 c5 d5 e5 f5 g5 h5 A5 B5 C5 D5 E5 F5 G5 H5
    // a6 b6 c6 d6 e6 f6 g6 h6 A6 B6 C6 D6 E6 F6 G6 H6
    // a7 b7 c7 d7 e7 f7 g7 h7 A7 B7 C7 D7 E7 F7 G7 H7
    let x0: __m128i = _mm_loadu_si128(src as *mut __m128i as *const __m128i);
    let x1: __m128i =
        _mm_loadu_si128(src.offset((1 * in_p) as isize) as *mut __m128i as *const __m128i);
    let x2: __m128i =
        _mm_loadu_si128(src.offset((2 * in_p) as isize) as *mut __m128i as *const __m128i);
    let x3: __m128i =
        _mm_loadu_si128(src.offset((3 * in_p) as isize) as *mut __m128i as *const __m128i);
    let x4: __m128i =
        _mm_loadu_si128(src.offset((4 * in_p) as isize) as *mut __m128i as *const __m128i);
    let x5: __m128i =
        _mm_loadu_si128(src.offset((5 * in_p) as isize) as *mut __m128i as *const __m128i);
    let x6: __m128i =
        _mm_loadu_si128(src.offset((6 * in_p) as isize) as *mut __m128i as *const __m128i);
    let x7: __m128i =
        _mm_loadu_si128(src.offset((7 * in_p) as isize) as *mut __m128i as *const __m128i);
    let mut _esc128 = [_mm_setzero_si128(); 8];
    transpose_16x8_to_8x16_simd_1([x0, x1, x2, x3, x4, x5, x6, x7], &mut _esc128);
    let [mut x_s30, mut x_s31, mut x_s32, mut x_s33, mut x_s34, mut x_s35, mut x_s36, mut x_s37] =
        _esc128;
    mm_storelu!(dst, x_s30);
    mm_storehu!(dst.offset((1 * out_p) as isize), x_s30);
    mm_storelu!(dst.offset((2 * out_p) as isize), x_s31);
    mm_storehu!(dst.offset((3 * out_p) as isize), x_s31);
    mm_storelu!(dst.offset((4 * out_p) as isize), x_s32);
    mm_storehu!(dst.offset((5 * out_p) as isize), x_s32);
    mm_storelu!(dst.offset((6 * out_p) as isize), x_s33);
    mm_storehu!(dst.offset((7 * out_p) as isize), x_s33);
    mm_storelu!(dst.offset((8 * out_p) as isize), x_s34);
    mm_storehu!(dst.offset((9 * out_p) as isize), x_s34);
    mm_storelu!(dst.offset((10 * out_p) as isize), x_s35);
    mm_storehu!(dst.offset((11 * out_p) as isize), x_s35);
    mm_storelu!(dst.offset((12 * out_p) as isize), x_s36);
    mm_storehu!(dst.offset((13 * out_p) as isize), x_s36);
    mm_storelu!(dst.offset((14 * out_p) as isize), x_s37);
    mm_storehu!(dst.offset((15 * out_p) as isize), x_s37);
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_8xn_simd_1(_esc128: &mut [__m128i; 8], idx8x8_out: &mut i32) {
    let mut idx8x8: i32 = 0;
    let mut x0: __m128i = _mm_setzero_si128();
    let mut x1: __m128i = _mm_setzero_si128();
    let mut x2: __m128i = _mm_setzero_si128();
    let mut x3: __m128i = _mm_setzero_si128();
    let mut x4: __m128i = _mm_setzero_si128();
    let mut x5: __m128i = _mm_setzero_si128();
    let mut x6: __m128i = _mm_setzero_si128();
    let mut x7: __m128i = _mm_setzero_si128();
    *_esc128 = [x0, x1, x2, x3, x4, x5, x6, x7];
    *idx8x8_out = idx8x8;
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_8xn(
    src: *mut *mut u8,
    in_p: i32,
    dst: *mut *mut u8,
    out_p: i32,
    num_8x8_to_transpose: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `dst`) are valid for the region and alignment accessed by `transpose_8xn`.
    let mut _esc128 = [_mm_setzero_si128(); 8];
    let mut idx8x8: i32 = 0;
    transpose_8xn_simd_1(&mut _esc128, &mut idx8x8);
    let [mut x0, mut x1, mut x2, mut x3, mut x4, mut x5, mut x6, mut x7] = _esc128;
    loop {
        let mut in_: *mut u8 = *src.offset(idx8x8 as isize);
        let mut out: *mut u8 = *dst.offset(idx8x8 as isize);
        x0 = _mm_loadl_epi64(in_.offset((0 * in_p) as isize) as *mut __m128i as *const __m128i); // 00 01 02 03 04 05 06 07
        x1 = _mm_loadl_epi64(in_.offset((1 * in_p) as isize) as *mut __m128i as *const __m128i); // 10 11 12 13 14 15 16 17
                                                                                                 // 00 10 01 11 02 12 03 13 04 14 05 15 06 16 07 17
        x0 = _mm_unpacklo_epi8(x0, x1);
        x2 = _mm_loadl_epi64(in_.offset((2 * in_p) as isize) as *mut __m128i as *const __m128i); // 20 21 22 23 24 25 26 27
        x3 = _mm_loadl_epi64(in_.offset((3 * in_p) as isize) as *mut __m128i as *const __m128i); // 30 31 32 33 34 35 36 37
                                                                                                 // 20 30 21 31 22 32 23 33 24 34 25 35 26 36 27 37
        x1 = _mm_unpacklo_epi8(x2, x3);
        x4 = _mm_loadl_epi64(in_.offset((4 * in_p) as isize) as *mut __m128i as *const __m128i); // 40 41 42 43 44 45 46 47
        x5 = _mm_loadl_epi64(in_.offset((5 * in_p) as isize) as *mut __m128i as *const __m128i); // 50 51 52 53 54 55 56 57
                                                                                                 // 40 50 41 51 42 52 43 53 44 54 45 55 46 56 47 57
        x2 = _mm_unpacklo_epi8(x4, x5);
        x6 = _mm_loadl_epi64(in_.offset((6 * in_p) as isize) as *mut __m128i as *const __m128i); // 60 61 62 63 64 65 66 67
        x7 = _mm_loadl_epi64(in_.offset((7 * in_p) as isize) as *mut __m128i as *const __m128i); // 70 71 72 73 74 75 76 77
                                                                                                 // 60 70 61 71 62 72 63 73 64 74 65 75 66 76 67 77
        x3 = _mm_unpacklo_epi8(x6, x7);
        // 00 10 20 30 01 11 21 31 02 12 22 32 03 13 23 33
        x4 = _mm_unpacklo_epi16(x0, x1);
        // 40 50 60 70 41 51 61 71 42 52 62 72 43 53 63 73
        x5 = _mm_unpacklo_epi16(x2, x3);
        // 00 10 20 30 40 50 60 70 01 11 21 31 41 51 61 71
        x6 = _mm_unpacklo_epi32(x4, x5);
        mm_storelu!(out.offset((0 * out_p) as isize), x6); // 00 10 20 30 40 50 60 70
        mm_storehu!(out.offset((1 * out_p) as isize), x6); // 01 11 21 31 41 51 61 71
                                                           // 02 12 22 32 42 52 62 72 03 13 23 33 43 53 63 73
        x7 = _mm_unpackhi_epi32(x4, x5);
        mm_storelu!(out.offset((2 * out_p) as isize), x7); // 02 12 22 32 42 52 62 72
        mm_storehu!(out.offset((3 * out_p) as isize), x7); // 03 13 23 33 43 53 63 73
                                                           // 04 14 24 34 05 15 25 35 06 16 26 36 07 17 27 37
        x4 = _mm_unpackhi_epi16(x0, x1);
        // 44 54 64 74 45 55 65 75 46 56 66 76 47 57 67 77
        x5 = _mm_unpackhi_epi16(x2, x3);
        // 04 14 24 34 44 54 64 74 05 15 25 35 45 55 65 75
        x6 = _mm_unpacklo_epi32(x4, x5);
        mm_storelu!(out.offset((4 * out_p) as isize), x6); // 04 14 24 34 44 54 64 74
        mm_storehu!(out.offset((5 * out_p) as isize), x6); // 05 15 25 35 45 55 65 75
                                                           // 06 16 26 36 46 56 66 76 07 17 27 37 47 57 67 77
        x7 = _mm_unpackhi_epi32(x4, x5);
        mm_storelu!(out.offset((6 * out_p) as isize), x7); // 06 16 26 36 46 56 66 76
        mm_storehu!(out.offset((7 * out_p) as isize), x7);
        idx8x8 += 1;
        if !(idx8x8 < num_8x8_to_transpose) {
            break;
        }
    }
}

// 07 17 27 37 47 57 67 77
// AOM_AOM_DSP_X86_LPF_COMMON_SSE2_H_
