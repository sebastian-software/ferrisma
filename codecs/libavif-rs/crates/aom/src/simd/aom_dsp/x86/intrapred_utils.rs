/*
 * Copyright (c) 2021, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/aom_dsp/x86/intrapred_utils.h (ADR 0056, ADR 0058).
// The tables and inline functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `sse2`, the flag upstream compiles the file with.
//   The RTCD specializations are exported under their upstream names.
// - Pointer and array parameters stay raw pointers; local arrays are Rust
//   arrays and start zeroed. DECLARE_ALIGNED arrays keep their alignment
//   through `Aligned16`/`Aligned32`.
// - C integer conversions are explicit (`as`); `assert` becomes
//   `debug_assert!`. Immediate operands become const generics; shift counts
//   that are run-time `int` values use the count-register intrinsics, which is
//   what GCC and Clang emit for a non-constant count.
// - Scalar accesses through cast pointers (`*(int *)p`) are unaligned reads
//   and writes, as x86 compilers emit them.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

#[repr(C, align(8))]
pub struct Aligned8<T>(pub T);
#[repr(C, align(16))]
pub struct Aligned16<T>(pub T);
#[repr(C, align(32))]
pub struct Aligned32<T>(pub T);

// SSE2
pub static EvenOddMaskx: Aligned16<[[u8; 16]; 8]> = Aligned16([
    [0, 2, 4, 6, 8, 10, 12, 14, 1, 3, 5, 7, 9, 11, 13, 15],
    [0, 1, 3, 5, 7, 9, 11, 13, 0, 2, 4, 6, 8, 10, 12, 14],
    [0, 0, 2, 4, 6, 8, 10, 12, 0, 0, 3, 5, 7, 9, 11, 13],
    [0, 0, 0, 3, 5, 7, 9, 11, 0, 0, 0, 4, 6, 8, 10, 12],
    [0, 0, 0, 0, 4, 6, 8, 10, 0, 0, 0, 0, 5, 7, 9, 11],
    [0, 0, 0, 0, 0, 5, 7, 9, 0, 0, 0, 0, 0, 6, 8, 10],
    [0, 0, 0, 0, 0, 0, 6, 8, 0, 0, 0, 0, 0, 0, 7, 9],
    [0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 8],
]);

pub static LoadMaskx: Aligned16<[[u8; 16]; 16]> = Aligned16([
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
    [0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
    [0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
    [0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    [0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    [0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
]);

pub static LoadMaskz2: Aligned32<[[i32; 8]; 8]> = Aligned32([
    [-1, 0, 0, 0, 0, 0, 0, 0],
    [-1, -1, 0, 0, 0, 0, 0, 0],
    [-1, -1, -1, 0, 0, 0, 0, 0],
    [-1, -1, -1, -1, 0, 0, 0, 0],
    [-1, -1, -1, -1, -1, 0, 0, 0],
    [-1, -1, -1, -1, -1, -1, 0, 0],
    [-1, -1, -1, -1, -1, -1, -1, 0],
    [-1, -1, -1, -1, -1, -1, -1, -1],
]);

#[inline]
#[target_feature(enable = "sse2")]
fn transpose4x16_sse2_core(x: &[__m128i; 4], d: &mut [__m128i; 16]) {
    let mut w0: __m128i;
    let mut w1: __m128i;
    let mut w2: __m128i;
    let mut w3: __m128i;
    let mut ww0: __m128i;
    let mut ww1: __m128i;
    let mut ww2: __m128i;
    let mut ww3: __m128i;
    w0 = _mm_unpacklo_epi8(x[0], x[1]);
    w1 = _mm_unpacklo_epi8(x[2], x[3]);
    w2 = _mm_unpackhi_epi8(x[0], x[1]);
    w3 = _mm_unpackhi_epi8(x[2], x[3]);
    ww0 = _mm_unpacklo_epi16(w0, w1);
    ww1 = _mm_unpacklo_epi16(w2, w3);
    ww2 = _mm_unpackhi_epi16(w0, w1);
    ww3 = _mm_unpackhi_epi16(w2, w3);
    w0 = _mm_unpacklo_epi32(ww0, ww1);
    w2 = _mm_unpacklo_epi32(ww2, ww3);
    w1 = _mm_unpackhi_epi32(ww0, ww1);
    w3 = _mm_unpackhi_epi32(ww2, ww3);
    d[0] = _mm_unpacklo_epi64(w0, w2);
    d[1] = _mm_unpackhi_epi64(w0, w2);
    d[2] = _mm_unpacklo_epi64(w1, w3);
    d[3] = _mm_unpackhi_epi64(w1, w3);
    d[4] = _mm_srli_si128::<8>(d[0]);
    d[5] = _mm_srli_si128::<8>(d[1]);
    d[6] = _mm_srli_si128::<8>(d[2]);
    d[7] = _mm_srli_si128::<8>(d[3]);
    d[8] = _mm_srli_si128::<4>(d[0]);
    d[9] = _mm_srli_si128::<4>(d[1]);
    d[10] = _mm_srli_si128::<4>(d[2]);
    d[11] = _mm_srli_si128::<4>(d[3]);
    d[12] = _mm_srli_si128::<12>(d[0]);
    d[13] = _mm_srli_si128::<12>(d[1]);
    d[14] = _mm_srli_si128::<12>(d[2]);
    d[15] = _mm_srli_si128::<12>(d[3]);
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose4x16_sse2(x: *mut __m128i, d: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments point to valid, aligned buffers: `x` (>= 4 `__m128i`), `d` (>= 16 `__m128i`).
    let x_v: [__m128i; 4] = core::ptr::read(x as *const [__m128i; 4]);
    transpose4x16_sse2_core(&x_v, &mut *(d as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose16x16_sse2_body(_op0: impl Fn(isize) -> __m128i, _op1: impl Fn(isize, __m128i)) {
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
    w0 = _mm_unpacklo_epi8(_op0(0_isize), _op0(1_isize));
    w1 = _mm_unpacklo_epi8(_op0(2_isize), _op0(3_isize));
    w2 = _mm_unpacklo_epi8(_op0(4_isize), _op0(5_isize));
    w3 = _mm_unpacklo_epi8(_op0(6_isize), _op0(7_isize));
    w8 = _mm_unpacklo_epi8(_op0(8_isize), _op0(9_isize));
    w9 = _mm_unpacklo_epi8(_op0(10_isize), _op0(11_isize));
    w10 = _mm_unpacklo_epi8(_op0(12_isize), _op0(13_isize));
    w11 = _mm_unpacklo_epi8(_op0(14_isize), _op0(15_isize));
    w4 = _mm_unpacklo_epi16(w0, w1);
    w5 = _mm_unpacklo_epi16(w2, w3);
    w12 = _mm_unpacklo_epi16(w8, w9);
    w13 = _mm_unpacklo_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store first 4-line result
    _op1(0_isize, _mm_unpacklo_epi64(w6, w14));
    _op1(1_isize, _mm_unpackhi_epi64(w6, w14));
    _op1(2_isize, _mm_unpacklo_epi64(w7, w15));
    _op1(3_isize, _mm_unpackhi_epi64(w7, w15));
    w4 = _mm_unpackhi_epi16(w0, w1);
    w5 = _mm_unpackhi_epi16(w2, w3);
    w12 = _mm_unpackhi_epi16(w8, w9);
    w13 = _mm_unpackhi_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store second 4-line result
    _op1(4_isize, _mm_unpacklo_epi64(w6, w14));
    _op1(5_isize, _mm_unpackhi_epi64(w6, w14));
    _op1(6_isize, _mm_unpacklo_epi64(w7, w15));
    _op1(7_isize, _mm_unpackhi_epi64(w7, w15));
    // upper half
    w0 = _mm_unpackhi_epi8(_op0(0_isize), _op0(1_isize));
    w1 = _mm_unpackhi_epi8(_op0(2_isize), _op0(3_isize));
    w2 = _mm_unpackhi_epi8(_op0(4_isize), _op0(5_isize));
    w3 = _mm_unpackhi_epi8(_op0(6_isize), _op0(7_isize));
    w8 = _mm_unpackhi_epi8(_op0(8_isize), _op0(9_isize));
    w9 = _mm_unpackhi_epi8(_op0(10_isize), _op0(11_isize));
    w10 = _mm_unpackhi_epi8(_op0(12_isize), _op0(13_isize));
    w11 = _mm_unpackhi_epi8(_op0(14_isize), _op0(15_isize));
    w4 = _mm_unpacklo_epi16(w0, w1);
    w5 = _mm_unpacklo_epi16(w2, w3);
    w12 = _mm_unpacklo_epi16(w8, w9);
    w13 = _mm_unpacklo_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store first 4-line result
    _op1(8_isize, _mm_unpacklo_epi64(w6, w14));
    _op1(9_isize, _mm_unpackhi_epi64(w6, w14));
    _op1(10_isize, _mm_unpacklo_epi64(w7, w15));
    _op1(11_isize, _mm_unpackhi_epi64(w7, w15));
    w4 = _mm_unpackhi_epi16(w0, w1);
    w5 = _mm_unpackhi_epi16(w2, w3);
    w12 = _mm_unpackhi_epi16(w8, w9);
    w13 = _mm_unpackhi_epi16(w10, w11);
    w6 = _mm_unpacklo_epi32(w4, w5);
    w7 = _mm_unpackhi_epi32(w4, w5);
    w14 = _mm_unpacklo_epi32(w12, w13);
    w15 = _mm_unpackhi_epi32(w12, w13);
    // Store second 4-line result
    _op1(12_isize, _mm_unpacklo_epi64(w6, w14));
    _op1(13_isize, _mm_unpackhi_epi64(w6, w14));
    _op1(14_isize, _mm_unpacklo_epi64(w7, w15));
    _op1(15_isize, _mm_unpackhi_epi64(w7, w15));
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose16x16_sse2(x: *mut __m128i, d: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`x`, `d`) are valid for the region and alignment accessed by `transpose16x16_sse2`.
    transpose16x16_sse2_body(_rd(x.cast_const()), _wr(d));
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_TX_16X16_body(
    (pitchSrc, pitchDst): (isize, isize),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, __m128i),
) {
    let mut r: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut d: [__m128i; 16] = [_mm_setzero_si128(); 16];
    for j in 0..16 {
        r[j as usize] = _op0(j as isize * pitchSrc);
    }
    _op1(&mut r[..], 0_isize, &mut d[..], 0_isize);
    for j in 0..16 {
        _op2(j as isize * pitchDst, d[j as usize]);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose_TX_16X16(src: *const u8, pitchSrc: isize, dst: *mut u8, pitchDst: isize) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `dst`) are valid for the region and alignment accessed by `transpose_TX_16X16`.
    transpose_TX_16X16_body(
        (pitchSrc, pitchDst),
        _rdu(src),
        |a0, o0, a1, o1| unsafe {
            transpose16x16_sse2(a0.as_mut_ptr().offset(o0), a1.as_mut_ptr().offset(o1))
        },
        _wru(dst),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn transpose_body(
    (pitchSrc, pitchDst, width, height): (isize, isize, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(&mut [__m128i], isize, &mut [__m128i], isize),
    _op2: impl Fn(isize, __m128i),
) {
    for j in (0..height).step_by(16) {
        for i in (0..width).step_by(16) {
            transpose_TX_16X16_body(
                (pitchSrc, pitchDst),
                |o| _op0(((i as isize * pitchSrc) + (j as isize)) + o),
                &_op1,
                |o, v| _op2(((j as isize * pitchDst) + (i as isize)) + o, v),
            );
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn transpose(
    src: *const u8,
    pitchSrc: isize,
    dst: *mut u8,
    pitchDst: isize,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `dst`) are valid for the region and alignment accessed by `transpose`.
    transpose_body(
        (pitchSrc, pitchDst, width, height),
        _rdu(src),
        |a0, o0, a1, o1| unsafe {
            transpose16x16_sse2(a0.as_mut_ptr().offset(o0), a1.as_mut_ptr().offset(o1))
        },
        _wru(dst),
    );
}

// AOM_AOM_DSP_X86_INTRAPRED_UTILS_H_
