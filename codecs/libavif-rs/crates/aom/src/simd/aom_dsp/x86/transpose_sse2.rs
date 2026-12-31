/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/x86/transpose_sse2.h (ADR 0056,
// ADR 0058). Names, order, comments, and intrinsic sequences follow the
// original; every helper carries the smallest target feature its own
// intrinsics need (SSE2). Array parameters stay raw pointers (`in[i]` ->
// `*in_.add(i)`, `in + i` -> `in_.add(i)`), so the in-place calls of
// transpose_16bit_16x16 keep the C aliasing: each 8x8 transpose reads all of
// its input rows before it writes any output row.

use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_8bit_4x4_arr(in_: &[__m128i; 4]) -> __m128i {
    // Unpack 8 bit elements. Goes from:
    // in[0]: 00 01 02 03
    // in[1]: 10 11 12 13
    // in[2]: 20 21 22 23
    // in[3]: 30 31 32 33
    // to:
    // a0:    00 10 01 11  02 12 03 13
    // a1:    20 30 21 31  22 32 23 33
    let a0 = _mm_unpacklo_epi8(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi8(in_[2], in_[3]);

    // Unpack 16 bit elements resulting in:
    // 00 10 20 30  01 11 21 31  02 12 22 32  03 13 23 33
    _mm_unpacklo_epi16(a0, a1)
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_8bit_4x4(in_: *const __m128i) -> __m128i {
    // SAFETY: caller guarantees `in_` points to 4 initialized, 16-byte-aligned `__m128i` values.
    let src = (in_ as *const [__m128i; 4]).read();
    transpose_8bit_4x4_arr(&src)
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_8bit_8x8_arr(in_: &[__m128i; 8]) -> [__m128i; 8] {
    let a0 = _mm_unpacklo_epi8(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi8(in_[2], in_[3]);
    let a2 = _mm_unpacklo_epi8(in_[4], in_[5]);
    let a3 = _mm_unpacklo_epi8(in_[6], in_[7]);

    let b0 = _mm_unpacklo_epi16(a0, a1);
    let b1 = _mm_unpackhi_epi16(a0, a1);
    let b2 = _mm_unpacklo_epi16(a2, a3);
    let b3 = _mm_unpackhi_epi16(a2, a3);

    let c0 = _mm_unpacklo_epi32(b0, b2);
    let c1 = _mm_unpackhi_epi32(b0, b2);
    let c2 = _mm_unpacklo_epi32(b1, b3);
    let c3 = _mm_unpackhi_epi32(b1, b3);

    [
        _mm_unpacklo_epi64(c0, c0),
        _mm_unpackhi_epi64(c0, c0),
        _mm_unpacklo_epi64(c1, c1),
        _mm_unpackhi_epi64(c1, c1),
        _mm_unpacklo_epi64(c2, c2),
        _mm_unpackhi_epi64(c2, c2),
        _mm_unpacklo_epi64(c3, c3),
        _mm_unpackhi_epi64(c3, c3),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_8bit_8x8(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m128i` values and `out`
    // points to 8 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 8]).read();
    (out as *mut [__m128i; 8]).write(transpose_8bit_8x8_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16bit_4x4_arr(in_: &[__m128i; 4]) -> [__m128i; 4] {
    let a0 = _mm_unpacklo_epi16(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi16(in_[2], in_[3]);

    let out0 = _mm_unpacklo_epi32(a0, a1);
    let out1 = _mm_srli_si128::<8>(out0);
    let out2 = _mm_unpackhi_epi32(a0, a1);
    let out3 = _mm_srli_si128::<8>(out2);
    [out0, out1, out2, out3]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16bit_4x4(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 4 initialized `__m128i` values and `out`
    // points to 4 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 4]).read();
    (out as *mut [__m128i; 4]).write(transpose_16bit_4x4_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16bit_4x8_arr(in_: &[__m128i; 8]) -> [__m128i; 4] {
    let a0 = _mm_unpacklo_epi16(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi16(in_[2], in_[3]);
    let a2 = _mm_unpacklo_epi16(in_[4], in_[5]);
    let a3 = _mm_unpacklo_epi16(in_[6], in_[7]);

    let b0 = _mm_unpacklo_epi32(a0, a1);
    let b1 = _mm_unpacklo_epi32(a2, a3);
    let b2 = _mm_unpackhi_epi32(a0, a1);
    let b3 = _mm_unpackhi_epi32(a2, a3);

    [
        _mm_unpacklo_epi64(b0, b1),
        _mm_unpackhi_epi64(b0, b1),
        _mm_unpacklo_epi64(b2, b3),
        _mm_unpackhi_epi64(b2, b3),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16bit_4x8(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m128i` values and `out`
    // points to 4 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 8]).read();
    (out as *mut [__m128i; 4]).write(transpose_16bit_4x8_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16bit_8x4_arr(in_: &[__m128i; 4]) -> [__m128i; 8] {
    let a0 = _mm_unpacklo_epi16(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi16(in_[2], in_[3]);
    let a4 = _mm_unpackhi_epi16(in_[0], in_[1]);
    let a5 = _mm_unpackhi_epi16(in_[2], in_[3]);

    let b0 = _mm_unpacklo_epi32(a0, a1);
    let b2 = _mm_unpacklo_epi32(a4, a5);
    let b4 = _mm_unpackhi_epi32(a0, a1);
    let b6 = _mm_unpackhi_epi32(a4, a5);

    let zeros = _mm_setzero_si128();
    [
        _mm_unpacklo_epi64(b0, zeros),
        _mm_unpackhi_epi64(b0, zeros),
        _mm_unpacklo_epi64(b4, zeros),
        _mm_unpackhi_epi64(b4, zeros),
        _mm_unpacklo_epi64(b2, zeros),
        _mm_unpackhi_epi64(b2, zeros),
        _mm_unpacklo_epi64(b6, zeros),
        _mm_unpackhi_epi64(b6, zeros),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16bit_8x4(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 4 initialized `__m128i` values and `out`
    // points to 8 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 4]).read();
    (out as *mut [__m128i; 8]).write(transpose_16bit_8x4_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16bit_8x8_arr(in_: &[__m128i; 8]) -> [__m128i; 8] {
    let a0 = _mm_unpacklo_epi16(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi16(in_[2], in_[3]);
    let a2 = _mm_unpacklo_epi16(in_[4], in_[5]);
    let a3 = _mm_unpacklo_epi16(in_[6], in_[7]);
    let a4 = _mm_unpackhi_epi16(in_[0], in_[1]);
    let a5 = _mm_unpackhi_epi16(in_[2], in_[3]);
    let a6 = _mm_unpackhi_epi16(in_[4], in_[5]);
    let a7 = _mm_unpackhi_epi16(in_[6], in_[7]);

    let b0 = _mm_unpacklo_epi32(a0, a1);
    let b1 = _mm_unpacklo_epi32(a2, a3);
    let b2 = _mm_unpacklo_epi32(a4, a5);
    let b3 = _mm_unpacklo_epi32(a6, a7);
    let b4 = _mm_unpackhi_epi32(a0, a1);
    let b5 = _mm_unpackhi_epi32(a2, a3);
    let b6 = _mm_unpackhi_epi32(a4, a5);
    let b7 = _mm_unpackhi_epi32(a6, a7);

    [
        _mm_unpacklo_epi64(b0, b1),
        _mm_unpackhi_epi64(b0, b1),
        _mm_unpacklo_epi64(b4, b5),
        _mm_unpackhi_epi64(b4, b5),
        _mm_unpacklo_epi64(b2, b3),
        _mm_unpackhi_epi64(b2, b3),
        _mm_unpacklo_epi64(b6, b7),
        _mm_unpackhi_epi64(b6, b7),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16bit_8x8(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m128i` values and `out`
    // points to 8 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 8]).read();
    (out as *mut [__m128i; 8]).write(transpose_16bit_8x8_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_16bit_16x16_arr(left: &mut [__m128i; 16], right: &mut [__m128i; 16]) {
    let l0: [__m128i; 8] = left[0..8].try_into().unwrap();
    let l1: [__m128i; 8] = left[8..16].try_into().unwrap();
    let r0: [__m128i; 8] = right[0..8].try_into().unwrap();
    let r1: [__m128i; 8] = right[8..16].try_into().unwrap();

    left[0..8].copy_from_slice(&transpose_16bit_8x8_arr(&l0));
    left[8..16].copy_from_slice(&transpose_16bit_8x8_arr(&r0));
    right[0..8].copy_from_slice(&transpose_16bit_8x8_arr(&l1));
    right[8..16].copy_from_slice(&transpose_16bit_8x8_arr(&r1));
}

// Transpose in-place
#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_16bit_16x16(left: *mut __m128i, right: *mut __m128i) {
    // SAFETY: caller guarantees `left` and `right` each point to 16 initialized, writable
    // `__m128i` values.
    let mut l = (left as *const [__m128i; 16]).read();
    let mut r = (right as *const [__m128i; 16]).read();
    transpose_16bit_16x16_arr(&mut l, &mut r);
    (left as *mut [__m128i; 16]).write(l);
    (right as *mut [__m128i; 16]).write(r);
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_32bit_4x4_arr(in_: &[__m128i; 4]) -> [__m128i; 4] {
    let a0 = _mm_unpacklo_epi32(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi32(in_[2], in_[3]);
    let a2 = _mm_unpackhi_epi32(in_[0], in_[1]);
    let a3 = _mm_unpackhi_epi32(in_[2], in_[3]);

    [
        _mm_unpacklo_epi64(a0, a1),
        _mm_unpackhi_epi64(a0, a1),
        _mm_unpacklo_epi64(a2, a3),
        _mm_unpackhi_epi64(a2, a3),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_32bit_4x4(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 4 initialized `__m128i` values and `out`
    // points to 4 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 4]).read();
    (out as *mut [__m128i; 4]).write(transpose_32bit_4x4_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_32bit_4x4x2_arr(in_: &[__m128i; 8]) -> [__m128i; 8] {
    let a0 = _mm_unpacklo_epi32(in_[0], in_[1]);
    let a1 = _mm_unpacklo_epi32(in_[2], in_[3]);
    let a2 = _mm_unpackhi_epi32(in_[0], in_[1]);
    let a3 = _mm_unpackhi_epi32(in_[2], in_[3]);
    let a4 = _mm_unpacklo_epi32(in_[4], in_[5]);
    let a5 = _mm_unpacklo_epi32(in_[6], in_[7]);
    let a6 = _mm_unpackhi_epi32(in_[4], in_[5]);
    let a7 = _mm_unpackhi_epi32(in_[6], in_[7]);

    [
        _mm_unpacklo_epi64(a0, a1),
        _mm_unpackhi_epi64(a0, a1),
        _mm_unpacklo_epi64(a2, a3),
        _mm_unpackhi_epi64(a2, a3),
        _mm_unpacklo_epi64(a4, a5),
        _mm_unpackhi_epi64(a4, a5),
        _mm_unpacklo_epi64(a6, a7),
        _mm_unpackhi_epi64(a6, a7),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_32bit_4x4x2(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m128i` values and `out`
    // points to 8 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 8]).read();
    (out as *mut [__m128i; 8]).write(transpose_32bit_4x4x2_arr(&src));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_32bit_8x4_arr(in_: &[__m128i; 8]) -> [__m128i; 8] {
    let a0 = _mm_unpacklo_epi32(in_[0], in_[2]);
    let a1 = _mm_unpacklo_epi32(in_[4], in_[6]);
    let a2 = _mm_unpackhi_epi32(in_[0], in_[2]);
    let a3 = _mm_unpackhi_epi32(in_[4], in_[6]);
    let a4 = _mm_unpacklo_epi32(in_[1], in_[3]);
    let a5 = _mm_unpacklo_epi32(in_[5], in_[7]);
    let a6 = _mm_unpackhi_epi32(in_[1], in_[3]);
    let a7 = _mm_unpackhi_epi32(in_[5], in_[7]);

    [
        _mm_unpacklo_epi64(a0, a1),
        _mm_unpackhi_epi64(a0, a1),
        _mm_unpacklo_epi64(a2, a3),
        _mm_unpackhi_epi64(a2, a3),
        _mm_unpacklo_epi64(a4, a5),
        _mm_unpackhi_epi64(a4, a5),
        _mm_unpacklo_epi64(a6, a7),
        _mm_unpackhi_epi64(a6, a7),
    ]
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_32bit_8x4(in_: *const __m128i, out: *mut __m128i) {
    // SAFETY: caller guarantees `in_` points to 8 initialized `__m128i` values and `out`
    // points to 8 writable `__m128i` slots (may alias `in_`).
    let src = (in_ as *const [__m128i; 8]).read();
    (out as *mut [__m128i; 8]).write(transpose_32bit_8x4_arr(&src));
}
