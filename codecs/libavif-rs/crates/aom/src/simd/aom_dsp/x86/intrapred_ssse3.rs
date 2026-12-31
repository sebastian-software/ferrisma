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

// Translated from upstream/aom/aom_dsp/x86/intrapred_ssse3.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mssse3. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `ssse3`, the flag upstream compiles the file with.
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
use crate::simd::aom_dsp__x86__intrapred_utils::*;
use crate::simd::aom_dsp__x86__intrapred_x86::*;
use crate::simd::aom_dsp__x86__lpf_common_sse2::*;
use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

// From aom_dsp/intrapred_common.h.
const SMOOTH_WEIGHT_LOG2_SCALE: i32 = 8;

// Weights are quadratic from '1' to '1 / block_size', scaled by
// 2^SMOOTH_WEIGHT_LOG2_SCALE.
// Note these arrays are aligned to ensure NEON loads using a cast to uint32_t*
// have sufficient alignment. Using 8 preserves the potential for an alignment
// hint in load_weight_w8(). For that case, this could be increased to 16 to
// allow an aligned load in x86.
static smooth_weights: Aligned8<[u8; 124]> = Aligned8([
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
static smooth_weights_u16: Aligned8<[u16; 124]> = Aligned8([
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

// -----------------------------------------------------------------------------
// PAETH_PRED
// Return 8 16-bit pixels in one row
#[inline]
#[target_feature(enable = "ssse3")]
fn paeth_8x1_pred_core(left: __m128i, top: __m128i, topleft: __m128i) -> __m128i {
    let base: __m128i = _mm_sub_epi16(_mm_add_epi16(top, left), topleft);
    let mut pl: __m128i = _mm_abs_epi16(_mm_sub_epi16(base, left));
    let mut pt: __m128i = _mm_abs_epi16(_mm_sub_epi16(base, top));
    let mut ptl: __m128i = _mm_abs_epi16(_mm_sub_epi16(base, topleft));
    let mut mask1: __m128i = _mm_cmpgt_epi16(pl, pt);
    mask1 = _mm_or_si128(mask1, _mm_cmpgt_epi16(pl, ptl));
    let mut mask2: __m128i = _mm_cmpgt_epi16(pt, ptl);
    pl = _mm_andnot_si128(mask1, left);
    ptl = _mm_and_si128(mask2, topleft);
    pt = _mm_andnot_si128(mask2, top);
    pt = _mm_or_si128(pt, ptl);
    pt = _mm_and_si128(mask1, pt);
    return _mm_or_si128(pl, pt);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_4x4_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> i64,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, i32),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _mm_cvtsi64_si128(_op0(0, 0_isize));
    let t: __m128i = _mm_cvtsi64_si128(_op0(1, 0_isize));
    let zero: __m128i = _mm_setzero_si128();
    let t16: __m128i = _mm_unpacklo_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 4 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_8x1_pred_core(l16, t16, tl16);
            _op3(dst, _mm_cvtsi128_si32(_mm_packus_epi16(row, row)));
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_4x4_ssse3`.
    aom_paeth_predictor_4x4_ssse3_body(stride, _rdu_n([left, above]), _rd(above), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_4x8_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> i64,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, i32),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _mm_cvtsi64_si128(_op0(0, 0_isize));
    let t: __m128i = _mm_cvtsi64_si128(_op0(1, 0_isize));
    let zero: __m128i = _mm_setzero_si128();
    let t16: __m128i = _mm_unpacklo_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 8 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_8x1_pred_core(l16, t16, tl16);
            _op3(dst, _mm_cvtsi128_si32(_mm_packus_epi16(row, row)));
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_4x8_ssse3`.
    aom_paeth_predictor_4x8_ssse3_body(stride, _rdu_n([left, above]), _rd(above), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_4x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> i32,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, i32),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _op0(0_isize);
    let t: __m128i = _mm_cvtsi32_si128(_op1(0_isize));
    let zero: __m128i = _mm_setzero_si128();
    let t16: __m128i = _mm_unpacklo_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    for i in 0..16 {
        let l16: __m128i = _mm_shuffle_epi8(l, rep);
        let row: __m128i = paeth_8x1_pred_core(l16, t16, tl16);
        _op3(dst, _mm_cvtsi128_si32(_mm_packus_epi16(row, row)));
        dst = dst + (stride);
        rep = _mm_add_epi16(rep, one);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_4x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_4x16_ssse3`.
    aom_paeth_predictor_4x16_ssse3_body(stride, _rda(left), _rdu(above), _rd(above), _wru(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_8x4_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> i64,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _mm_cvtsi64_si128(_op0(0, 0_isize));
    let t: __m128i = _mm_cvtsi64_si128(_op0(1, 0_isize));
    let zero: __m128i = _mm_setzero_si128();
    let t16: __m128i = _mm_unpacklo_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 4 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_8x1_pred_core(l16, t16, tl16);
            _op3(dst, _mm_cvtsi128_si64(_mm_packus_epi16(row, row)));
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_8x4_ssse3`.
    aom_paeth_predictor_8x4_ssse3_body(stride, _rdu_n([left, above]), _rd(above), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_8x8_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> i64,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _mm_cvtsi64_si128(_op0(0, 0_isize));
    let t: __m128i = _mm_cvtsi64_si128(_op0(1, 0_isize));
    let zero: __m128i = _mm_setzero_si128();
    let t16: __m128i = _mm_unpacklo_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 8 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_8x1_pred_core(l16, t16, tl16);
            _op3(dst, _mm_cvtsi128_si64(_mm_packus_epi16(row, row)));
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_8x8_ssse3`.
    aom_paeth_predictor_8x8_ssse3_body(stride, _rdu_n([left, above]), _rd(above), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_8x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _op0(0_isize);
    let t: __m128i = _mm_cvtsi64_si128(_op1(0_isize));
    let zero: __m128i = _mm_setzero_si128();
    let t16: __m128i = _mm_unpacklo_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_8x1_pred_core(l16, t16, tl16);
            _op3(dst, _mm_cvtsi128_si64(_mm_packus_epi16(row, row)));
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_8x16_ssse3`.
    aom_paeth_predictor_8x16_ssse3_body(stride, _rda(left), _rdu(above), _rd(above), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_8x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> u8,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let t: __m128i = _mm_cvtsi64_si128(_op0(0_isize));
    let zero: __m128i = _mm_setzero_si128();
    let t16: __m128i = _mm_unpacklo_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let one: __m128i = _mm_set1_epi16(1);
    for j in 0..2 {
        let l: __m128i = _op2((j * 16) as isize);
        let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
        for i in 0..16 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_8x1_pred_core(l16, t16, tl16);
            _op3(dst, _mm_cvtsi128_si64(_mm_packus_epi16(row, row)));
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_8x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_8x32_ssse3`.
    aom_paeth_predictor_8x32_ssse3_body(stride, _rdu(above), _rd(above), _rda(left), _wru(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// Return 16 8-bit pixels in one row
#[inline]
#[target_feature(enable = "ssse3")]
fn paeth_16x1_pred_core(left: __m128i, top0: __m128i, top1: __m128i, topleft: __m128i) -> __m128i {
    let p0: __m128i = paeth_8x1_pred_core(left, top0, topleft);
    let p1: __m128i = paeth_8x1_pred_core(left, top1, topleft);
    return _mm_packus_epi16(p0, p1);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_16x4_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _mm_cvtsi32_si128(_op0(0_isize));
    let t: __m128i = _op1(0_isize);
    let zero: __m128i = _mm_setzero_si128();
    let top0: __m128i = _mm_unpacklo_epi8(t, zero);
    let top1: __m128i = _mm_unpackhi_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    for i in 0..4 {
        let l16: __m128i = _mm_shuffle_epi8(l, rep);
        let row: __m128i = paeth_16x1_pred_core(l16, top0, top1, tl16);
        _op3(dst, row);
        dst = dst + (stride);
        rep = _mm_add_epi16(rep, one);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x4_ssse3`.
    aom_paeth_predictor_16x4_ssse3_body(stride, _rdu(left), _rda(above), _rd(above), _wra(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_16x8_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _mm_cvtsi64_si128(_op0(0_isize));
    let t: __m128i = _op1(0_isize);
    let zero: __m128i = _mm_setzero_si128();
    let top0: __m128i = _mm_unpacklo_epi8(t, zero);
    let top1: __m128i = _mm_unpackhi_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 8 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top0, top1, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x8_ssse3`.
    aom_paeth_predictor_16x8_ssse3_body(stride, _rdu(left), _rda(above), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_16x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _op0(0, 0_isize);
    let t: __m128i = _op0(1, 0_isize);
    let zero: __m128i = _mm_setzero_si128();
    let top0: __m128i = _mm_unpacklo_epi8(t, zero);
    let top1: __m128i = _mm_unpackhi_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top0, top1, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x16_ssse3`.
    aom_paeth_predictor_16x16_ssse3_body(stride, _rda_n([left, above]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_16x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let mut l: __m128i = _op0(0, 0_isize);
    let t: __m128i = _op0(1, 0_isize);
    let zero: __m128i = _mm_setzero_si128();
    let top0: __m128i = _mm_unpacklo_epi8(t, zero);
    let top1: __m128i = _mm_unpackhi_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op2(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut l16: __m128i = _mm_setzero_si128();
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            l16 = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top0, top1, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
    l = _op0(0, 16_isize);
    rep = _mm_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            l16 = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top0, top1, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x32_ssse3`.
    aom_paeth_predictor_16x32_ssse3_body(stride, _rda_n([left, above]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_16x64_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let t: __m128i = _op0(0, 0_isize);
    let zero: __m128i = _mm_setzero_si128();
    let top0: __m128i = _mm_unpacklo_epi8(t, zero);
    let top1: __m128i = _mm_unpackhi_epi8(t, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let one: __m128i = _mm_set1_epi16(1);
    for j in 0..4 {
        let l: __m128i = _op0(1, (j * 16) as isize);
        let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
        for i in 0..16 {
            let l16: __m128i = _mm_shuffle_epi8(l, rep);
            let row: __m128i = paeth_16x1_pred_core(l16, top0, top1, tl16);
            _op3(dst, row);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_16x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_16x64_ssse3`.
    aom_paeth_predictor_16x64_ssse3_body(stride, _rda_n([above, left]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_32x8_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op2: impl Fn(isize) -> i64,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let a: __m128i = _op0(0_isize);
    let b: __m128i = _op0(16_isize);
    let zero: __m128i = _mm_setzero_si128();
    let al: __m128i = _mm_unpacklo_epi8(a, zero);
    let ah: __m128i = _mm_unpackhi_epi8(a, zero);
    let bl: __m128i = _mm_unpacklo_epi8(b, zero);
    let bh: __m128i = _mm_unpackhi_epi8(b, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let l: __m128i = _mm_cvtsi64_si128(_op2(0_isize));
    let mut l16: __m128i = _mm_setzero_si128();
    for i in 0..8 {
        l16 = _mm_shuffle_epi8(l, rep);
        let r32l: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
        let r32h: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
        _op3(dst, r32l);
        _op3(dst + 16_isize, r32h);
        dst = dst + (stride);
        rep = _mm_add_epi16(rep, one);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_32x8_ssse3`.
    aom_paeth_predictor_32x8_ssse3_body(stride, _rda(above), _rd(above), _rdu(left), _wra(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_32x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let a: __m128i = _op0(0, 0_isize);
    let b: __m128i = _op0(0, 16_isize);
    let zero: __m128i = _mm_setzero_si128();
    let al: __m128i = _mm_unpacklo_epi8(a, zero);
    let ah: __m128i = _mm_unpackhi_epi8(a, zero);
    let bl: __m128i = _mm_unpacklo_epi8(b, zero);
    let bh: __m128i = _mm_unpackhi_epi8(b, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut l: __m128i = _op0(1, 0_isize);
    let mut l16: __m128i = _mm_setzero_si128();
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            l16 = _mm_shuffle_epi8(l, rep);
            let r32l: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
            let r32h: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
            _op3(dst, r32l);
            _op3(dst + 16_isize, r32h);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_32x16_ssse3`.
    aom_paeth_predictor_32x16_ssse3_body(stride, _rda_n([above, left]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_32x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let a: __m128i = _op0(0, 0_isize);
    let b: __m128i = _op0(0, 16_isize);
    let zero: __m128i = _mm_setzero_si128();
    let al: __m128i = _mm_unpacklo_epi8(a, zero);
    let ah: __m128i = _mm_unpackhi_epi8(a, zero);
    let bl: __m128i = _mm_unpacklo_epi8(b, zero);
    let bh: __m128i = _mm_unpackhi_epi8(b, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut l: __m128i = _op0(1, 0_isize);
    let mut l16: __m128i = _mm_setzero_si128();
    let mut i: i32 = 0;
    {
        i = 0;
        while i < 16 {
            l16 = _mm_shuffle_epi8(l, rep);
            let r32l: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
            let r32h: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
            _op3(dst, r32l);
            _op3(dst + 16_isize, r32h);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
    rep = _mm_set1_epi16(0x8000_i32 as i16);
    l = _op0(1, 16_isize);
    {
        i = 0;
        while i < 16 {
            l16 = _mm_shuffle_epi8(l, rep);
            let r32l: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
            let r32h: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
            _op3(dst, r32l);
            _op3(dst + 16_isize, r32h);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_32x32_ssse3`.
    aom_paeth_predictor_32x32_ssse3_body(stride, _rda_n([above, left]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_32x64_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let a: __m128i = _op0(0, 0_isize);
    let b: __m128i = _op0(0, 16_isize);
    let zero: __m128i = _mm_setzero_si128();
    let al: __m128i = _mm_unpacklo_epi8(a, zero);
    let ah: __m128i = _mm_unpackhi_epi8(a, zero);
    let bl: __m128i = _mm_unpacklo_epi8(b, zero);
    let bh: __m128i = _mm_unpackhi_epi8(b, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut l16: __m128i = _mm_setzero_si128();
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 4 {
            let l: __m128i = _op0(1, (j * 16) as isize);
            let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    l16 = _mm_shuffle_epi8(l, rep);
                    let r32l: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
                    let r32h: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
                    _op3(dst, r32l);
                    _op3(dst + 16_isize, r32h);
                    dst = dst + (stride);
                    rep = _mm_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_32x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_32x64_ssse3`.
    aom_paeth_predictor_32x64_ssse3_body(stride, _rda_n([above, left]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_64x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let a: __m128i = _op0(0, 0_isize);
    let b: __m128i = _op0(0, 16_isize);
    let c: __m128i = _op0(0, 32_isize);
    let d: __m128i = _op0(0, 48_isize);
    let zero: __m128i = _mm_setzero_si128();
    let al: __m128i = _mm_unpacklo_epi8(a, zero);
    let ah: __m128i = _mm_unpackhi_epi8(a, zero);
    let bl: __m128i = _mm_unpacklo_epi8(b, zero);
    let bh: __m128i = _mm_unpackhi_epi8(b, zero);
    let cl: __m128i = _mm_unpacklo_epi8(c, zero);
    let ch: __m128i = _mm_unpackhi_epi8(c, zero);
    let dl: __m128i = _mm_unpacklo_epi8(d, zero);
    let dh: __m128i = _mm_unpackhi_epi8(d, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut l16: __m128i = _mm_setzero_si128();
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 2 {
            let l: __m128i = _op0(1, (j * 16) as isize);
            let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    l16 = _mm_shuffle_epi8(l, rep);
                    let r0: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
                    let r1: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
                    let r2: __m128i = paeth_16x1_pred_core(l16, cl, ch, tl16);
                    let r3: __m128i = paeth_16x1_pred_core(l16, dl, dh, tl16);
                    _op3(dst, r0);
                    _op3(dst + 16_isize, r1);
                    _op3(dst + 32_isize, r2);
                    _op3(dst + 48_isize, r3);
                    dst = dst + (stride);
                    rep = _mm_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_64x32_ssse3`.
    aom_paeth_predictor_64x32_ssse3_body(stride, _rda_n([above, left]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_64x64_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let a: __m128i = _op0(0, 0_isize);
    let b: __m128i = _op0(0, 16_isize);
    let c: __m128i = _op0(0, 32_isize);
    let d: __m128i = _op0(0, 48_isize);
    let zero: __m128i = _mm_setzero_si128();
    let al: __m128i = _mm_unpacklo_epi8(a, zero);
    let ah: __m128i = _mm_unpackhi_epi8(a, zero);
    let bl: __m128i = _mm_unpacklo_epi8(b, zero);
    let bh: __m128i = _mm_unpackhi_epi8(b, zero);
    let cl: __m128i = _mm_unpacklo_epi8(c, zero);
    let ch: __m128i = _mm_unpackhi_epi8(c, zero);
    let dl: __m128i = _mm_unpacklo_epi8(d, zero);
    let dh: __m128i = _mm_unpackhi_epi8(d, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut l16: __m128i = _mm_setzero_si128();
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    {
        j = 0;
        while j < 4 {
            let l: __m128i = _op0(1, (j * 16) as isize);
            let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
            {
                i = 0;
                while i < 16 {
                    l16 = _mm_shuffle_epi8(l, rep);
                    let r0: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
                    let r1: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
                    let r2: __m128i = paeth_16x1_pred_core(l16, cl, ch, tl16);
                    let r3: __m128i = paeth_16x1_pred_core(l16, dl, dh, tl16);
                    _op3(dst, r0);
                    _op3(dst + 16_isize, r1);
                    _op3(dst + 32_isize, r2);
                    _op3(dst + 48_isize, r3);
                    dst = dst + (stride);
                    rep = _mm_add_epi16(rep, one);
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_64x64_ssse3`.
    aom_paeth_predictor_64x64_ssse3_body(stride, _rda_n([above, left]), _rd(above), _wra(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_paeth_predictor_64x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(usize, isize) -> __m128i,
    _op1: impl Fn(isize) -> u8,
    _op3: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let a: __m128i = _op0(0, 0_isize);
    let b: __m128i = _op0(0, 16_isize);
    let c: __m128i = _op0(0, 32_isize);
    let d: __m128i = _op0(0, 48_isize);
    let zero: __m128i = _mm_setzero_si128();
    let al: __m128i = _mm_unpacklo_epi8(a, zero);
    let ah: __m128i = _mm_unpackhi_epi8(a, zero);
    let bl: __m128i = _mm_unpacklo_epi8(b, zero);
    let bh: __m128i = _mm_unpackhi_epi8(b, zero);
    let cl: __m128i = _mm_unpacklo_epi8(c, zero);
    let ch: __m128i = _mm_unpackhi_epi8(c, zero);
    let dl: __m128i = _mm_unpacklo_epi8(d, zero);
    let dh: __m128i = _mm_unpackhi_epi8(d, zero);
    let tl16: __m128i = _mm_set1_epi16(_op1(-1_isize) as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let mut l16: __m128i = _mm_setzero_si128();
    let mut i: i32 = 0;
    let l: __m128i = _op0(1, 0_isize);
    let mut rep: __m128i = _mm_set1_epi16(0x8000_i32 as i16);
    {
        i = 0;
        while i < 16 {
            l16 = _mm_shuffle_epi8(l, rep);
            let r0: __m128i = paeth_16x1_pred_core(l16, al, ah, tl16);
            let r1: __m128i = paeth_16x1_pred_core(l16, bl, bh, tl16);
            let r2: __m128i = paeth_16x1_pred_core(l16, cl, ch, tl16);
            let r3: __m128i = paeth_16x1_pred_core(l16, dl, dh, tl16);
            _op3(dst, r0);
            _op3(dst + 16_isize, r1);
            _op3(dst + 32_isize, r2);
            _op3(dst + 48_isize, r3);
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            i += 1;
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_paeth_predictor_64x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_paeth_predictor_64x16_ssse3`.
    aom_paeth_predictor_64x16_ssse3_body(stride, _rda_n([above, left]), _rd(above), _wra(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// -----------------------------------------------------------------------------
// SMOOTH_PRED
// pixels[0]: above and below_pred interleave vector
// pixels[1]: left vector
// pixels[2]: right_pred vector
#[inline]
#[target_feature(enable = "ssse3")]
fn load_pixel_w4_ref_body(
    (height, pixels): (i32, &mut [__m128i; 3]),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> i32,
    _op2: impl Fn(isize) -> i64,
    _op3: impl Fn(isize) -> __m128i,
    _op4: impl Fn(isize) -> u8,
    _op5: impl Fn(isize) -> u8,
) {
    let mut d: __m128i = _mm_cvtsi32_si128(_op0(0_isize));
    if height == 4 {
        pixels[1] = _mm_cvtsi32_si128(_op1(0_isize));
    } else if height == 8 {
        pixels[1] = _mm_cvtsi64_si128(_op2(0_isize));
    } else {
        pixels[1] = _op3(0_isize);
    }
    pixels[2] = _mm_set1_epi16(_op4(3_isize) as i16);
    let bp: __m128i = _mm_set1_epi16(_op5((height - 1) as isize) as i16);
    let zero: __m128i = _mm_setzero_si128();
    d = _mm_unpacklo_epi8(d, zero);
    pixels[0] = _mm_unpacklo_epi16(d, bp);
}

// weight_h[0]: weight_h vector
// weight_h[1]: scale - weight_h vector
// weight_h[2]: same as [0], second half for height = 16 only
// weight_h[3]: same as [1], second half for height = 16 only
// weight_w[0]: weights_w and scale - weights_w interleave vector
#[inline]
#[target_feature(enable = "ssse3")]
fn load_weight_w4_ref_body(
    (height, weight_w): (i32, &mut [__m128i; 1]),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> i64,
) {
    let zero: __m128i = _mm_setzero_si128();
    let d: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let t: __m128i = _mm_cvtsi32_si128(_op0(0_isize));
    _op1(0_isize, _mm_unpacklo_epi8(t, zero));
    _op1(1_isize, _mm_sub_epi16(d, _op2(0_isize)));
    weight_w[0] = _mm_unpacklo_epi16(_op2(0_isize), _op2(1_isize));
    if height == 8 {
        let weight: __m128i = _mm_cvtsi64_si128(_op3(4_isize));
        _op1(0_isize, _mm_unpacklo_epi8(weight, zero));
        _op1(1_isize, _mm_sub_epi16(d, _op2(0_isize)));
    } else if height == 16 {
        let weight: __m128i = _mm_setr_epi8(
            smooth_weights.0[12] as i8,
            smooth_weights.0[13] as i8,
            smooth_weights.0[14] as i8,
            smooth_weights.0[15] as i8,
            smooth_weights.0[16] as i8,
            smooth_weights.0[17] as i8,
            smooth_weights.0[18] as i8,
            smooth_weights.0[19] as i8,
            smooth_weights.0[20] as i8,
            smooth_weights.0[21] as i8,
            smooth_weights.0[22] as i8,
            smooth_weights.0[23] as i8,
            smooth_weights.0[24] as i8,
            smooth_weights.0[25] as i8,
            smooth_weights.0[26] as i8,
            smooth_weights.0[27] as i8,
        );
        _op1(0_isize, _mm_unpacklo_epi8(weight, zero));
        _op1(1_isize, _mm_sub_epi16(d, _op2(0_isize)));
        _op1(2_isize, _mm_unpackhi_epi8(weight, zero));
        _op1(3_isize, _mm_sub_epi16(d, _op2(2_isize)));
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn smooth_pred_4xh_body(
    (h, stride, second_half): (i32, isize, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, i32),
) {
    let mut dst: isize = 0;
    let round: __m128i = _mm_set1_epi32(1 << SMOOTH_WEIGHT_LOG2_SCALE);
    let one: __m128i = _mm_set1_epi16(1);
    let inc: __m128i = _mm_set1_epi16(0x202);
    let gat: __m128i = _mm_set1_epi32(0xc080400);
    let mut rep: __m128i = if second_half != 0 {
        _mm_set1_epi16(0x8008_i32 as i16)
    } else {
        _mm_set1_epi16(0x8000_i32 as i16)
    };
    let mut d: __m128i = _mm_set1_epi16(0x100);
    for i in 0..h {
        let wg_wg: __m128i = _mm_shuffle_epi8(_op0(0_isize), d);
        let sc_sc: __m128i = _mm_shuffle_epi8(_op0(1_isize), d);
        let wh_sc: __m128i = _mm_unpacklo_epi16(wg_wg, sc_sc);
        let mut s: __m128i = _mm_madd_epi16(_op1(0_isize), wh_sc);
        let mut b: __m128i = _mm_shuffle_epi8(_op1(1_isize), rep);
        b = _mm_unpacklo_epi16(b, _op1(2_isize));
        let mut sum: __m128i = _mm_madd_epi16(b, _op2(0_isize));
        sum = _mm_add_epi32(s, sum);
        sum = _mm_add_epi32(sum, round);
        sum = _mm_srai_epi32::<{ 1 + SMOOTH_WEIGHT_LOG2_SCALE }>(sum);
        sum = _mm_shuffle_epi8(sum, gat);
        _op3(dst, _mm_cvtsi128_si32(sum));
        dst = dst + (stride);
        rep = _mm_add_epi16(rep, one);
        d = _mm_add_epi16(d, inc);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_predictor_4x4_ssse3_body<
    _F0: Fn(isize) -> i32,
    _F1: Fn(usize, isize) -> i32,
    _F2: Fn(isize) -> i64,
    _F3: Fn(usize, isize) -> u8,
    _F4: Fn(isize) -> __m128i,
    _F5: Fn(isize) -> i64,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, __m128i),
    _F8: Fn(isize, i32),
>(
    (_op6, _op0): (_F0, _F1),
    (_op9, _op4): (_F2, _F3),
    (_op8, _op2, _op3): (_F4, _F5, _F6),
    (_op7, _op10, stride): (_F7, _F8, isize),
) {
    let mut pixels: [__m128i; 3] = [_mm_setzero_si128(); 3];
    load_pixel_w4_ref_body(
        (4, &mut pixels),
        |_r0| _op0(0, _r0),
        |_r0| _op0(1, _r0),
        &_op2,
        &_op3,
        |_r0| _op4(0, _r0),
        |_r0| _op4(1, _r0),
    );
    let mut ww: [__m128i; 2] = [_mm_setzero_si128(); 2];
    load_weight_w4_ref_body(
        (4, (&mut ww[..1]).try_into().unwrap()),
        &_op6,
        &_op7,
        &_op8,
        &_op9,
    );
    smooth_pred_4xh_body(
        (4, stride, 0),
        &_op8,
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        &_op10,
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x4_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_4x4_ssse3`.
    let mut wh = [_mm_setzero_si128(); 4];
    let _p_wh = wh.as_mut_ptr();
    aom_smooth_predictor_4x4_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rdu_n([above, left])),
        (_rdu(smooth_weights.0.as_ptr()), _rd_n([above, left])),
        (_rd(_p_wh.cast_const()), _rdu(left), _rdu(left)),
        (_wr(_p_wh), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_predictor_4x8_ssse3_body<
    _F0: Fn(isize) -> i32,
    _F1: Fn(usize, isize) -> i32,
    _F2: Fn(isize) -> i64,
    _F3: Fn(usize, isize) -> u8,
    _F4: Fn(isize) -> __m128i,
    _F5: Fn(isize) -> i64,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, __m128i),
    _F8: Fn(isize, i32),
>(
    (_op6, _op0): (_F0, _F1),
    (_op9, _op4): (_F2, _F3),
    (_op8, _op2, _op3): (_F4, _F5, _F6),
    (_op7, _op10, stride): (_F7, _F8, isize),
) {
    let mut pixels: [__m128i; 3] = [_mm_setzero_si128(); 3];
    load_pixel_w4_ref_body(
        (8, &mut pixels),
        |_r0| _op0(0, _r0),
        |_r0| _op0(1, _r0),
        &_op2,
        &_op3,
        |_r0| _op4(0, _r0),
        |_r0| _op4(1, _r0),
    );
    let mut ww: [__m128i; 2] = [_mm_setzero_si128(); 2];
    load_weight_w4_ref_body(
        (8, (&mut ww[..1]).try_into().unwrap()),
        &_op6,
        &_op7,
        &_op8,
        &_op9,
    );
    smooth_pred_4xh_body(
        (8, stride, 0),
        &_op8,
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        &_op10,
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x8_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_4x8_ssse3`.
    let mut wh = [_mm_setzero_si128(); 4];
    let _p_wh = wh.as_mut_ptr();
    aom_smooth_predictor_4x8_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rdu_n([above, left])),
        (_rdu(smooth_weights.0.as_ptr()), _rd_n([above, left])),
        (_rd(_p_wh.cast_const()), _rdu(left), _rdu(left)),
        (_wr(_p_wh), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_predictor_4x16_ssse3_body<
    _F0: Fn(isize) -> i32,
    _F1: Fn(usize, isize) -> i32,
    _F2: Fn(isize) -> i64,
    _F3: Fn(usize, isize) -> u8,
    _F4: Fn(isize) -> __m128i,
    _F5: Fn(isize) -> i64,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, __m128i),
    _F8: Fn(isize, i32),
>(
    (_op6, _op0): (_F0, _F1),
    (_op9, _op4): (_F2, _F3),
    (_op8, _op2, _op3): (_F4, _F5, _F6),
    (_op7, _op10, stride): (_F7, _F8, isize),
) {
    let mut dst: isize = 0;
    let mut pixels: [__m128i; 3] = [_mm_setzero_si128(); 3];
    load_pixel_w4_ref_body(
        (16, &mut pixels),
        |_r0| _op0(0, _r0),
        |_r0| _op0(1, _r0),
        &_op2,
        &_op3,
        |_r0| _op4(0, _r0),
        |_r0| _op4(1, _r0),
    );
    let mut ww: [__m128i; 2] = [_mm_setzero_si128(); 2];
    load_weight_w4_ref_body(
        (16, (&mut ww[..1]).try_into().unwrap()),
        &_op6,
        &_op7,
        &_op8,
        &_op9,
    );
    smooth_pred_4xh_body(
        (8, stride, 0),
        &_op8,
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        |o, v| _op10((dst) + o, v),
    );
    dst = dst + (stride << 3);
    smooth_pred_4xh_body(
        (8, stride, 1),
        |o| _op8((2_isize) + o),
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        |o, v| _op10((dst) + o, v),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_4x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_4x16_ssse3`.
    let mut wh = [_mm_setzero_si128(); 4];
    let _p_wh = wh.as_mut_ptr();
    aom_smooth_predictor_4x16_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rdu_n([above, left])),
        (_rdu(smooth_weights.0.as_ptr()), _rd_n([above, left])),
        (_rd(_p_wh.cast_const()), _rdu(left), _rdu(left)),
        (_wr(_p_wh), _wru(dst), stride),
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// pixels[0]: above and below_pred interleave vector, first half
// pixels[1]: above and below_pred interleave vector, second half
// pixels[2]: left vector
// pixels[3]: right_pred vector
// pixels[4]: above and below_pred interleave vector, first half
// pixels[5]: above and below_pred interleave vector, second half
// pixels[6]: left vector + 16
// pixels[7]: right_pred vector
#[inline]
#[target_feature(enable = "ssse3")]
fn load_pixel_w8_body(
    height: i32,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
    _op3: impl Fn(isize) -> u8,
    _op4: impl Fn(isize) -> i32,
    _op5: impl Fn(isize) -> i64,
    _op6: impl Fn(isize) -> __m128i,
    _op7: impl Fn(isize) -> __m128i,
) {
    let zero: __m128i = _mm_setzero_si128();
    let bp: __m128i = _mm_set1_epi16(_op0((height - 1) as isize) as i16);
    let mut d: __m128i = _mm_cvtsi64_si128(_op1(0_isize));
    d = _mm_unpacklo_epi8(d, zero);
    _op2(0_isize, _mm_unpacklo_epi16(d, bp));
    _op2(1_isize, _mm_unpackhi_epi16(d, bp));
    _op2(3_isize, _mm_set1_epi16(_op3(7_isize) as i16));
    if height == 4 {
        _op2(2_isize, _mm_cvtsi32_si128(_op4(0_isize)));
    } else if height == 8 {
        _op2(2_isize, _mm_cvtsi64_si128(_op5(0_isize)));
    } else if height == 16 {
        _op2(2_isize, _op6(0_isize));
    } else {
        _op2(2_isize, _op6(0_isize));
        _op2(4_isize, _op7(0_isize));
        _op2(5_isize, _op7(1_isize));
        _op2(6_isize, _op6(16_isize));
        _op2(7_isize, _op7(3_isize));
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn load_pixel_w8(above: *const u8, left: *const u8, height: i32, pixels: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`above`, `left`, `pixels`) are valid for the region and alignment accessed by `load_pixel_w8`.
    load_pixel_w8_body(
        height,
        _rd(left),
        _rdu(above),
        _wr(pixels),
        _rd(above),
        _rdu(left),
        _rdu(left),
        _rda(left),
        _rd(pixels.cast_const()),
    );
}

// weight_h[0]: weight_h vector
// weight_h[1]: scale - weight_h vector
// weight_h[2]: same as [0], offset 8
// weight_h[3]: same as [1], offset 8
// weight_h[4]: same as [0], offset 16
// weight_h[5]: same as [1], offset 16
// weight_h[6]: same as [0], offset 24
// weight_h[7]: same as [1], offset 24
// weight_w[0]: weights_w and scale - weights_w interleave vector, first half
// weight_w[1]: weights_w and scale - weights_w interleave vector, second half
#[inline]
#[target_feature(enable = "ssse3")]
fn load_weight_w8_body(
    height: i32,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, __m128i),
) {
    let zero: __m128i = _mm_setzero_si128();
    let we_offset: i32 = if height < 8 { 0 } else { 4 };
    let mut we: __m128i = _op0(we_offset as isize);
    _op1(0_isize, _mm_unpacklo_epi8(we, zero));
    let d: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    _op1(1_isize, _mm_sub_epi16(d, _op2(0_isize)));
    if height == 4 {
        we = _mm_srli_si128::<4>(we);
        let mut tmp1: __m128i = _mm_unpacklo_epi8(we, zero);
        let mut tmp2: __m128i = _mm_sub_epi16(d, tmp1);
        _op3(0_isize, _mm_unpacklo_epi16(tmp1, tmp2));
        _op3(1_isize, _mm_unpackhi_epi16(tmp1, tmp2));
    } else {
        _op3(0_isize, _mm_unpacklo_epi16(_op2(0_isize), _op2(1_isize)));
        _op3(1_isize, _mm_unpackhi_epi16(_op2(0_isize), _op2(1_isize)));
    }
    if height == 16 {
        we = _mm_setr_epi8(
            smooth_weights.0[12] as i8,
            smooth_weights.0[13] as i8,
            smooth_weights.0[14] as i8,
            smooth_weights.0[15] as i8,
            smooth_weights.0[16] as i8,
            smooth_weights.0[17] as i8,
            smooth_weights.0[18] as i8,
            smooth_weights.0[19] as i8,
            smooth_weights.0[20] as i8,
            smooth_weights.0[21] as i8,
            smooth_weights.0[22] as i8,
            smooth_weights.0[23] as i8,
            smooth_weights.0[24] as i8,
            smooth_weights.0[25] as i8,
            smooth_weights.0[26] as i8,
            smooth_weights.0[27] as i8,
        );
        _op1(0_isize, _mm_unpacklo_epi8(we, zero));
        _op1(1_isize, _mm_sub_epi16(d, _op2(0_isize)));
        _op1(2_isize, _mm_unpackhi_epi8(we, zero));
        _op1(3_isize, _mm_sub_epi16(d, _op2(2_isize)));
    } else if height == 32 {
        let weight_lo: __m128i = _mm_setr_epi8(
            smooth_weights.0[28] as i8,
            smooth_weights.0[29] as i8,
            smooth_weights.0[30] as i8,
            smooth_weights.0[31] as i8,
            smooth_weights.0[32] as i8,
            smooth_weights.0[33] as i8,
            smooth_weights.0[34] as i8,
            smooth_weights.0[35] as i8,
            smooth_weights.0[36] as i8,
            smooth_weights.0[37] as i8,
            smooth_weights.0[38] as i8,
            smooth_weights.0[39] as i8,
            smooth_weights.0[40] as i8,
            smooth_weights.0[41] as i8,
            smooth_weights.0[42] as i8,
            smooth_weights.0[43] as i8,
        );
        _op1(0_isize, _mm_unpacklo_epi8(weight_lo, zero));
        _op1(1_isize, _mm_sub_epi16(d, _op2(0_isize)));
        _op1(2_isize, _mm_unpackhi_epi8(weight_lo, zero));
        _op1(3_isize, _mm_sub_epi16(d, _op2(2_isize)));
        let weight_hi: __m128i = _op0((28 + 16) as isize);
        _op1(4_isize, _mm_unpacklo_epi8(weight_hi, zero));
        _op1(5_isize, _mm_sub_epi16(d, _op2(4_isize)));
        _op1(6_isize, _mm_unpackhi_epi8(weight_hi, zero));
        _op1(7_isize, _mm_sub_epi16(d, _op2(6_isize)));
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn load_weight_w8(height: i32, weight_h: *mut __m128i, weight_w: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`weight_h`, `weight_w`) are valid for the region and alignment accessed by `load_weight_w8`.
    load_weight_w8_body(
        height,
        _rdu(smooth_weights.0.as_ptr()),
        _wr(weight_h),
        _rd(weight_h.cast_const()),
        _wr(weight_w),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn smooth_pred_8xh_body(
    (h, stride, second_half): (i32, isize, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let round: __m128i = _mm_set1_epi32(1 << SMOOTH_WEIGHT_LOG2_SCALE);
    let one: __m128i = _mm_set1_epi16(1);
    let inc: __m128i = _mm_set1_epi16(0x202);
    let gat: __m128i = _mm_set_epi32(0, 0, 0xe0c0a08, 0x6040200);
    let mut rep: __m128i = if second_half != 0 {
        _mm_set1_epi16(0x8008_i32 as i16)
    } else {
        _mm_set1_epi16(0x8000_i32 as i16)
    };
    let mut d: __m128i = _mm_set1_epi16(0x100);
    let mut i: i32 = 0;
    {
        i = 0;
        while i < h {
            let wg_wg: __m128i = _mm_shuffle_epi8(_op0(0_isize), d);
            let sc_sc: __m128i = _mm_shuffle_epi8(_op0(1_isize), d);
            let wh_sc: __m128i = _mm_unpacklo_epi16(wg_wg, sc_sc);
            let mut s0: __m128i = _mm_madd_epi16(_op1(0_isize), wh_sc);
            let mut s1: __m128i = _mm_madd_epi16(_op1(1_isize), wh_sc);
            let mut b: __m128i = _mm_shuffle_epi8(_op1(2_isize), rep);
            b = _mm_unpacklo_epi16(b, _op1(3_isize));
            let mut sum0: __m128i = _mm_madd_epi16(b, _op2(0_isize));
            let mut sum1: __m128i = _mm_madd_epi16(b, _op2(1_isize));
            s0 = _mm_add_epi32(s0, sum0);
            s0 = _mm_add_epi32(s0, round);
            s0 = _mm_srai_epi32::<{ 1 + SMOOTH_WEIGHT_LOG2_SCALE }>(s0);
            s1 = _mm_add_epi32(s1, sum1);
            s1 = _mm_add_epi32(s1, round);
            s1 = _mm_srai_epi32::<{ 1 + SMOOTH_WEIGHT_LOG2_SCALE }>(s1);
            sum0 = _mm_packus_epi16(s0, s1);
            sum0 = _mm_shuffle_epi8(sum0, gat);
            _op3(dst, _mm_cvtsi128_si64(sum0));
            dst = dst + (stride);
            rep = _mm_add_epi16(rep, one);
            d = _mm_add_epi16(d, inc);
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_predictor_8x4_ssse3_body<_F0: Fn(isize, i64)>(
    (_op2, stride): (_F0, isize),
    _op0: impl Fn(i32, &mut [__m128i], isize),
    _op1: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize),
) {
    let mut pixels: [__m128i; 4] = [_mm_setzero_si128(); 4];
    _op0(4, &mut pixels[..], 0_isize);
    let mut wh: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut ww: [__m128i; 2] = [_mm_setzero_si128(); 2];
    _op1(4, &mut wh[..], 0_isize, &mut ww[..], 0_isize);
    smooth_pred_8xh_body(
        (4, stride, 0),
        |o: isize| wh[o as usize],
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        &_op2,
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x4_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_8x4_ssse3`.
    aom_smooth_predictor_8x4_ssse3_body(
        (_wru(dst), stride),
        |a2, a3, o3| unsafe { load_pixel_w8(above, left, a2, a3.as_mut_ptr().offset(o3)) },
        |a0, a1, o1, a2, o2| unsafe {
            load_weight_w8(a0, a1.as_mut_ptr().offset(o1), a2.as_mut_ptr().offset(o2))
        },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_predictor_8x8_ssse3_body<_F0: Fn(isize, i64)>(
    (_op2, stride): (_F0, isize),
    _op0: impl Fn(i32, &mut [__m128i], isize),
    _op1: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize),
) {
    let mut pixels: [__m128i; 4] = [_mm_setzero_si128(); 4];
    _op0(8, &mut pixels[..], 0_isize);
    let mut wh: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut ww: [__m128i; 2] = [_mm_setzero_si128(); 2];
    _op1(8, &mut wh[..], 0_isize, &mut ww[..], 0_isize);
    smooth_pred_8xh_body(
        (8, stride, 0),
        |o: isize| wh[o as usize],
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        &_op2,
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x8_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_8x8_ssse3`.
    aom_smooth_predictor_8x8_ssse3_body(
        (_wru(dst), stride),
        |a2, a3, o3| unsafe { load_pixel_w8(above, left, a2, a3.as_mut_ptr().offset(o3)) },
        |a0, a1, o1, a2, o2| unsafe {
            load_weight_w8(a0, a1.as_mut_ptr().offset(o1), a2.as_mut_ptr().offset(o2))
        },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_predictor_8x16_ssse3_body<_F0: Fn(isize, i64)>(
    (_op2, stride): (_F0, isize),
    _op0: impl Fn(i32, &mut [__m128i], isize),
    _op1: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize),
) {
    let mut dst: isize = 0;
    let mut pixels: [__m128i; 4] = [_mm_setzero_si128(); 4];
    _op0(16, &mut pixels[..], 0_isize);
    let mut wh: [__m128i; 4] = [_mm_setzero_si128(); 4];
    let mut ww: [__m128i; 2] = [_mm_setzero_si128(); 2];
    _op1(16, &mut wh[..], 0_isize, &mut ww[..], 0_isize);
    smooth_pred_8xh_body(
        (8, stride, 0),
        |o: isize| wh[o as usize],
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride << 3);
    smooth_pred_8xh_body(
        (8, stride, 1),
        |o: isize| {
            debug_assert_eq!(o, 0);
            wh[2]
        },
        |o: isize| pixels[o as usize],
        |o: isize| ww[o as usize],
        |o, v| _op2((dst) + o, v),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_8x16_ssse3`.
    aom_smooth_predictor_8x16_ssse3_body(
        (_wru(dst), stride),
        |a2, a3, o3| unsafe { load_pixel_w8(above, left, a2, a3.as_mut_ptr().offset(o3)) },
        |a0, a1, o1, a2, o2| unsafe {
            load_weight_w8(a0, a1.as_mut_ptr().offset(o1), a2.as_mut_ptr().offset(o2))
        },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_predictor_8x32_ssse3_body<_F0: Fn(isize, i64)>(
    (_op2, stride): (_F0, isize),
    _op0: impl Fn(i32, &mut [__m128i], isize),
    _op1: impl Fn(i32, &mut [__m128i], isize, &mut [__m128i], isize),
) {
    let mut dst: isize = 0;
    let mut pixels: [__m128i; 8] = [_mm_setzero_si128(); 8];
    _op0(32, &mut pixels[..], 0_isize);
    let mut wh: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut ww: [__m128i; 2] = [_mm_setzero_si128(); 2];
    _op1(32, &mut wh[..], 0_isize, &mut ww[..], 0_isize);
    smooth_pred_8xh_body(
        (8, stride, 0),
        |o: isize| wh[o as usize],
        |o: isize| {
            debug_assert_eq!(o, 0);
            pixels[0]
        },
        |o: isize| ww[o as usize],
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride << 3);
    smooth_pred_8xh_body(
        (8, stride, 1),
        |o: isize| {
            debug_assert_eq!(o, 0);
            wh[2]
        },
        |o: isize| {
            debug_assert_eq!(o, 0);
            pixels[0]
        },
        |o: isize| ww[o as usize],
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride << 3);
    smooth_pred_8xh_body(
        (8, stride, 0),
        |o: isize| {
            debug_assert_eq!(o, 0);
            wh[4]
        },
        |o: isize| {
            debug_assert_eq!(o, 0);
            pixels[4]
        },
        |o: isize| ww[o as usize],
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride << 3);
    smooth_pred_8xh_body(
        (8, stride, 1),
        |o: isize| {
            debug_assert_eq!(o, 0);
            wh[6]
        },
        |o: isize| {
            debug_assert_eq!(o, 0);
            pixels[4]
        },
        |o: isize| ww[o as usize],
        |o, v| _op2((dst) + o, v),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_8x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_8x32_ssse3`.
    aom_smooth_predictor_8x32_ssse3_body(
        (_wru(dst), stride),
        |a2, a3, o3| unsafe { load_pixel_w8(above, left, a2, a3.as_mut_ptr().offset(o3)) },
        |a0, a1, o1, a2, o2| unsafe {
            load_weight_w8(a0, a1.as_mut_ptr().offset(o1), a2.as_mut_ptr().offset(o2))
        },
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// TODO(slavarnway): Visual Studio only supports restrict when /std:c11
// (available in 2019+) or greater is specified; __restrict can be used in that
// case. This should be moved to rtcd and used consistently between the
// function declarations and definitions to avoid warnings in Visual Studio
// when defining LIBAOM_RESTRICT to restrict or __restrict.
#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn Load4(src: *const core::ffi::c_void) -> __m128i {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`src`) are valid for the region and alignment accessed by `Load4`.
    // With new compilers such as clang 8.0.0 we can use the new _mm_loadu_si32
    // intrinsic. Both _mm_loadu_si32(src) and the code here are compiled into a
    // movss instruction.
    //
    // Until compiler support of _mm_loadu_si32 is widespread, use of
    // _mm_loadu_si32 is banned.
    let mut val: i32 = 0;
    core::ptr::copy_nonoverlapping(
        src as *const u8,
        &raw mut val as *mut u8,
        core::mem::size_of::<i32>(),
    );
    return _mm_cvtsi32_si128(val);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn LoadLo8_body(_op0: impl Fn(isize) -> i64) -> __m128i {
    return _mm_cvtsi64_si128(_op0(0_isize));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn LoadUnaligned16_body(_op0: impl Fn(isize) -> __m128i) -> __m128i {
    return _op0(0_isize);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn Store4(dst: *mut core::ffi::c_void, x: __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`) are valid for the region and alignment accessed by `Store4`.
    let val: i32 = _mm_cvtsi128_si32(x);
    core::ptr::copy_nonoverlapping(
        &raw const val as *const u8,
        dst as *mut u8,
        core::mem::size_of::<i32>(),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn StoreLo8_body(v: __m128i, _op0: impl Fn(isize, i64)) {
    _op0(0_isize, _mm_cvtsi128_si64(v));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn StoreUnaligned16_body(v: __m128i, _op0: impl Fn(isize, __m128i)) {
    _op0(0_isize, v);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cvtepu8_epi16(x: __m128i) -> __m128i {
    return _mm_unpacklo_epi8(x, _mm_setzero_si128());
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cvtepu8_epi32(x: __m128i) -> __m128i {
    let tmp: __m128i = _mm_unpacklo_epi8(x, _mm_setzero_si128());
    return _mm_unpacklo_epi16(tmp, _mm_setzero_si128());
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cvtepu16_epi32(x: __m128i) -> __m128i {
    return _mm_unpacklo_epi16(x, _mm_setzero_si128());
}

#[inline]
#[target_feature(enable = "ssse3")]
fn smooth_predictor_wxh_body(
    (stride, width, height): (isize, i32, i32),
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> u8,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize) -> i64,
    _op4: impl Fn(isize) -> i64,
    _op5: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let mut sm_weights_h: isize = (height as isize) - 4_isize;
    let mut sm_weights_w: isize = (width as isize) - 4_isize;
    let zero: __m128i = _mm_setzero_si128();
    let scale_value: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let bottom_left: __m128i = _mm_cvtsi32_si128(_op0((height - 1) as isize) as i32);
    let top_right: __m128i = _mm_set1_epi16(_op1((width - 1) as isize) as i16);
    let round: __m128i = _mm_set1_epi32(1 << SMOOTH_WEIGHT_LOG2_SCALE);
    for y in 0..height {
        let weights_y: __m128i = _mm_cvtsi32_si128(_op2(sm_weights_h + (y as isize)) as i32);
        let left_y: __m128i = _mm_cvtsi32_si128(_op0(y as isize) as i32);
        let scale_m_weights_y: __m128i = _mm_sub_epi16(scale_value, weights_y);
        let mut scaled_bottom_left: __m128i = _mm_mullo_epi16(scale_m_weights_y, bottom_left);
        let weight_left_y: __m128i = _mm_shuffle_epi32::<0>(_mm_unpacklo_epi16(weights_y, left_y));
        scaled_bottom_left = _mm_add_epi32(scaled_bottom_left, round);
        scaled_bottom_left = _mm_shuffle_epi32::<0>(scaled_bottom_left);
        for x in (0..width).step_by(8) {
            let top_x: __m128i = _mm_cvtsi64_si128(_op3(x as isize));
            let weights_x: __m128i = _mm_cvtsi64_si128(_op4(sm_weights_w + (x as isize)));
            let top_weights_x: __m128i = _mm_unpacklo_epi8(top_x, weights_x);
            let top_weights_x_lo: __m128i = cvtepu8_epi16(top_weights_x);
            let top_weights_x_hi: __m128i = _mm_unpackhi_epi8(top_weights_x, zero);
            // Here opposite weights and pixels are multiplied, where the order of
            // interleaving is indicated in the names.
            let mut pred_lo: __m128i = _mm_madd_epi16(top_weights_x_lo, weight_left_y);
            let mut pred_hi: __m128i = _mm_madd_epi16(top_weights_x_hi, weight_left_y);
            // |scaled_bottom_left| is always scaled by the same weight each row, so
            // we only derive |scaled_top_right| values here.
            let inverted_weights_x: __m128i = _mm_sub_epi16(scale_value, cvtepu8_epi16(weights_x));
            let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights_x, top_right);
            let scaled_top_right_lo: __m128i = cvtepu16_epi32(scaled_top_right);
            let scaled_top_right_hi: __m128i = _mm_unpackhi_epi16(scaled_top_right, zero);
            pred_lo = _mm_add_epi32(pred_lo, scaled_bottom_left);
            pred_hi = _mm_add_epi32(pred_hi, scaled_bottom_left);
            pred_lo = _mm_add_epi32(pred_lo, scaled_top_right_lo);
            pred_hi = _mm_add_epi32(pred_hi, scaled_top_right_hi);
            // The round value for RightShiftWithRounding was added with
            // |scaled_bottom_left|.
            pred_lo = _mm_srli_epi32::<{ 1 + SMOOTH_WEIGHT_LOG2_SCALE }>(pred_lo);
            pred_hi = _mm_srli_epi32::<{ 1 + SMOOTH_WEIGHT_LOG2_SCALE }>(pred_hi);
            let pred: __m128i = _mm_packus_epi16(pred_lo, pred_hi);
            StoreLo8_body(_mm_packus_epi16(pred, pred), |o, v| {
                _op5((dst + (x as isize)) + o, v)
            });
        }
        dst = dst + (stride);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn smooth_predictor_wxh(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `smooth_predictor_wxh`.
    smooth_predictor_wxh_body(
        (stride, width, height),
        _rd(left_column),
        _rd(top_row),
        _rd(smooth_weights.0.as_ptr()),
        _rdu(top_row),
        _rdu(smooth_weights.0.as_ptr()),
        _wru(dst),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x4_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_16x4_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 16, 4);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x8_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_16x8_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x16_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_16x16_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x32_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_16x32_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_16x64_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_16x64_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 16, 64);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x8_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_32x8_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 32, 8);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x16_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_32x16_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x32_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_32x32_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 32, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_32x64_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_32x64_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 32, 64);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x16_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_64x16_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 64, 16);
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x32_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_64x32_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 64, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_predictor_64x64_ssse3(
    dst: *mut u8,
    stride: isize,
    above: *const u8,
    left: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `above`, `left`) are valid for the region and alignment accessed by `aom_smooth_predictor_64x64_ssse3`.
    smooth_predictor_wxh(dst, stride, above, left, 64, 64);
}

// -----------------------------------------------------------------------------
// Smooth horizontal/vertical helper functions.
// For Horizontal, pixels1 and pixels2 are the same repeated value. For
// Vertical, weights1 and weights2 are the same, and scaled_corner1 and
// scaled_corner2 are the same.
#[inline]
#[target_feature(enable = "ssse3")]
fn write_smooth_directional_sum16_body(
    (pixels1, pixels2, weights1, weights2, scaled_corner1, scaled_corner2, round): (
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        __m128i,
        __m128i,
    ),
    _op0: impl Fn(isize, __m128i),
) {
    let weighted_px1: __m128i = _mm_mullo_epi16(pixels1, weights1);
    let weighted_px2: __m128i = _mm_mullo_epi16(pixels2, weights2);
    let pred_sum1: __m128i = _mm_add_epi16(scaled_corner1, weighted_px1);
    let pred_sum2: __m128i = _mm_add_epi16(scaled_corner2, weighted_px2);
    // Equivalent to RightShiftWithRounding(pred[x][y], 8).
    let pred1: __m128i = _mm_srli_epi16::<{ 8 }>(_mm_add_epi16(pred_sum1, round));
    let pred2: __m128i = _mm_srli_epi16::<{ 8 }>(_mm_add_epi16(pred_sum2, round));
    StoreUnaligned16_body(_mm_packus_epi16(pred1, pred2), &_op0);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn smooth_directional_sum8(pixels: __m128i, weights: __m128i, scaled_corner: __m128i) -> __m128i {
    let weighted_px: __m128i = _mm_mullo_epi16(pixels, weights);
    return _mm_add_epi16(scaled_corner, weighted_px);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn write_smooth_directional_sum8_ref_body(
    (pixels, weights, scaled_corner, round): (__m128i, __m128i, __m128i, __m128i),
    _op0: impl Fn(isize, i64),
) {
    let pred_sum: __m128i = smooth_directional_sum8(pixels, weights, scaled_corner);
    // Equivalent to RightShiftWithRounding(pred[x][y], 8).
    let pred: __m128i = _mm_srli_epi16::<{ 8 }>(_mm_add_epi16(pred_sum, round));
    StoreLo8_body(_mm_packus_epi16(pred, pred), &_op0);
}

// -----------------------------------------------------------------------------
// SMOOTH_V_PRED
#[inline]
#[target_feature(enable = "ssse3")]
fn load_smooth_vertical_pixels4_body(
    height: i32,
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> u8,
    _op2: impl Fn(isize, __m128i),
) {
    let mut top: __m128i = _mm_cvtsi32_si128(_op0(0_isize));
    let bottom_left: __m128i = _mm_set1_epi16(_op1((height - 1) as isize) as i16);
    top = cvtepu8_epi16(top);
    _op2(0_isize, _mm_unpacklo_epi16(top, bottom_left));
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn load_smooth_vertical_pixels4(
    above: *const u8,
    left: *const u8,
    height: i32,
    pixels: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`above`, `left`, `pixels`) are valid for the region and alignment accessed by `load_smooth_vertical_pixels4`.
    load_smooth_vertical_pixels4_body(height, _rdu(above), _rd(left), _wr(pixels));
}

// |weight_array| alternates weight vectors from the table with their inverted
// (256-w) counterparts. This is precomputed by the compiler when the weights
// table is visible to this module. Removing this visibility can cut speed by up
// to half in both 4xH and 8xH transforms.
#[inline]
#[target_feature(enable = "ssse3")]
fn load_smooth_vertical_weights4_body(
    height: i32,
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize) -> i64,
    _op4: impl Fn(isize) -> __m128i,
) {
    let inverter: __m128i = _mm_set1_epi16(256);
    if height == 4 {
        let weight: __m128i = _mm_cvtsi32_si128(_op0(0_isize));
        _op1(0_isize, cvtepu8_epi16(weight));
        _op1(1_isize, _mm_sub_epi16(inverter, _op2(0_isize)));
    } else if height == 8 {
        let weight: __m128i = _mm_cvtsi64_si128(_op3(4_isize));
        _op1(0_isize, cvtepu8_epi16(weight));
        _op1(1_isize, _mm_sub_epi16(inverter, _op2(0_isize)));
    } else {
        let weight: __m128i = _op4(12_isize);
        let zero: __m128i = _mm_setzero_si128();
        _op1(0_isize, cvtepu8_epi16(weight));
        _op1(1_isize, _mm_sub_epi16(inverter, _op2(0_isize)));
        _op1(2_isize, _mm_unpackhi_epi8(weight, zero));
        _op1(3_isize, _mm_sub_epi16(inverter, _op2(2_isize)));
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn load_smooth_vertical_weights4(
    weight_array: *const u8,
    height: i32,
    weights: *mut __m128i,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`weight_array`, `weights`) are valid for the region and alignment accessed by `load_smooth_vertical_weights4`.
    load_smooth_vertical_weights4_body(
        height,
        _rdu(weight_array),
        _wr(weights),
        _rd(weights.cast_const()),
        _rdu(weight_array),
        _rdu(weight_array),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn write_smooth_vertical4xh_body(
    (height, stride): (i32, isize),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, i32),
) {
    let mut dst: isize = 0;
    let pred_round: __m128i = _mm_set1_epi32(128);
    let mask_increment: __m128i = _mm_set1_epi16(0x0202);
    let cvtepu8_epi32: __m128i = _mm_set1_epi32(0xC080400);
    let mut y_select: __m128i = _mm_set1_epi16(0x0100);
    for y in 0..height {
        let weight_y: __m128i = _mm_shuffle_epi8(_op0(0_isize), y_select);
        let inverted_weight_y: __m128i = _mm_shuffle_epi8(_op0(1_isize), y_select);
        let alternate_weights: __m128i = _mm_unpacklo_epi16(weight_y, inverted_weight_y);
        // Here the pixel vector is top_row[0], corner, top_row[1], corner, ...
        // The madd instruction yields four results of the form:
        // (top_row[x] * weight[y] + corner * inverted_weight[y])
        let mut sum: __m128i = _mm_madd_epi16(_op1(0_isize), alternate_weights);
        sum = _mm_add_epi32(sum, pred_round);
        sum = _mm_srai_epi32::<{ 8 }>(sum);
        sum = _mm_shuffle_epi8(sum, cvtepu8_epi32);
        _op2(dst, _mm_cvtsi128_si32(sum));
        dst = dst + (stride);
        y_select = _mm_add_epi16(y_select, mask_increment);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn write_smooth_vertical4xh(
    pixel: *const __m128i,
    weight: *const __m128i,
    height: i32,
    mut dst: *mut u8,
    stride: isize,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pixel`, `weight`, `dst`) are valid for the region and alignment accessed by `write_smooth_vertical4xh`.
    write_smooth_vertical4xh_body((height, stride), _rd(weight), _rd(pixel), _wru(dst));
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x4_ssse3(
    dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_4x4_ssse3`.
    let mut pixels: __m128i = _mm_setzero_si128();
    load_smooth_vertical_pixels4(top_row, left_column, 4, &raw mut pixels);
    let mut weights: [__m128i; 2] = [_mm_setzero_si128(); 2];
    load_smooth_vertical_weights4(smooth_weights.0.as_ptr(), 4, weights.as_mut_ptr());
    write_smooth_vertical4xh(
        &raw mut pixels as *const __m128i,
        weights.as_mut_ptr() as *const __m128i,
        4,
        dst,
        stride,
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x8_ssse3(
    dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_4x8_ssse3`.
    let mut pixels: __m128i = _mm_setzero_si128();
    load_smooth_vertical_pixels4(top_row, left_column, 8, &raw mut pixels);
    let mut weights: [__m128i; 2] = [_mm_setzero_si128(); 2];
    load_smooth_vertical_weights4(smooth_weights.0.as_ptr(), 8, weights.as_mut_ptr());
    write_smooth_vertical4xh(
        &raw mut pixels as *const __m128i,
        weights.as_mut_ptr() as *const __m128i,
        8,
        dst,
        stride,
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_4x16_ssse3_body<_F0: Fn(isize, i32)>(
    (_op2, stride): (_F0, isize),
    _op0: impl Fn(i32, &mut __m128i),
    _op1: impl Fn(isize, i32, &mut [__m128i], isize),
) {
    let mut dst: isize = 0;
    let mut pixels: __m128i = _mm_setzero_si128();
    _op0(16, &mut pixels);
    let mut weights: [__m128i; 4] = [_mm_setzero_si128(); 4];
    _op1(0_isize, 16, &mut weights[..], 0_isize);
    write_smooth_vertical4xh_body(
        (8, stride),
        |o: isize| weights[o as usize],
        |o: isize| {
            debug_assert_eq!(o, 0);
            pixels
        },
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride << 3);
    write_smooth_vertical4xh_body(
        (8, stride),
        |o: isize| {
            debug_assert_eq!(o, 0);
            weights[2]
        },
        |o: isize| {
            debug_assert_eq!(o, 0);
            pixels
        },
        |o, v| _op2((dst) + o, v),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_4x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_4x16_ssse3`.
    aom_smooth_v_predictor_4x16_ssse3_body(
        (_wru(dst), stride),
        |a2, a3| unsafe { load_smooth_vertical_pixels4(top_row, left_column, a2, a3 as *mut _) },
        |o0, a1, a2, o2| unsafe {
            load_smooth_vertical_weights4(
                smooth_weights.0.as_ptr().offset(o0),
                a1,
                a2.as_mut_ptr().offset(o2),
            )
        },
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_8x4_ssse3_body<
    _F0: Fn(isize) -> i32,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize) -> i64,
    _F3: Fn(isize, i64),
>(
    (_op1, _op0): (_F0, _F1),
    (_op2, _op3, stride): (_F2, _F3, isize),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(3_isize) as i16);
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi32_si128(_op1(0_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_bottom_left: __m128i = _mm_mullo_epi16(inverted_weights, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut y_select: __m128i = _mm_set1_epi32(0x01000100);
    let top: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op2(0_isize)));
    let mut weights_y: __m128i = _mm_shuffle_epi8(weights, y_select);
    let mut scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum8_ref_body(
        (top, weights_y, scaled_bottom_left_y, round),
        |o, v| _op3((dst) + o, v),
    );
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x03020302);
    weights_y = _mm_shuffle_epi8(weights, y_select);
    scaled_bottom_left_y = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum8_ref_body(
        (top, weights_y, scaled_bottom_left_y, round),
        |o, v| _op3((dst) + o, v),
    );
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x05040504);
    weights_y = _mm_shuffle_epi8(weights, y_select);
    scaled_bottom_left_y = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum8_ref_body(
        (top, weights_y, scaled_bottom_left_y, round),
        |o, v| _op3((dst) + o, v),
    );
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x07060706);
    weights_y = _mm_shuffle_epi8(weights, y_select);
    scaled_bottom_left_y = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum8_ref_body(
        (top, weights_y, scaled_bottom_left_y, round),
        |o, v| _op3((dst) + o, v),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_8x4_ssse3`.
    aom_smooth_v_predictor_8x4_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rd(left_column)),
        (_rdu(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_8x8_ssse3_body<
    _F0: Fn(usize, isize) -> i64,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize, i64),
>(
    (_op1, stride): (_F0, isize),
    (_op0, _op3): (_F1, _F2),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(7_isize) as i16);
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0, 4_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_bottom_left: __m128i = _mm_mullo_epi16(inverted_weights, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let top: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left, y_select);
        write_smooth_directional_sum8_ref_body(
            (top, weights_y, scaled_bottom_left_y, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_8x8_ssse3`.
    aom_smooth_v_predictor_8x8_ssse3_body(
        (_rdu_n([smooth_weights.0.as_ptr(), top_row]), stride),
        (_rd(left_column), _wru(dst)),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_8x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let scaled_bottom_left1: __m128i = _mm_mullo_epi16(inverted_weights1, bottom_left);
    let scaled_bottom_left2: __m128i = _mm_mullo_epi16(inverted_weights2, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let top: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights1, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left1, y_select);
        write_smooth_directional_sum8_ref_body(
            (top, weights_y, scaled_bottom_left_y, round),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights2, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left2, y_select);
        write_smooth_directional_sum8_ref_body(
            (top, weights_y, scaled_bottom_left_y, round),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_8x16_ssse3`.
    aom_smooth_v_predictor_8x16_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_8x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, i64),
) {
    let mut dst: isize = 0;
    let zero: __m128i = _mm_setzero_si128();
    let bottom_left: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = _mm_unpackhi_epi8(weights_lo, zero);
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = _mm_unpackhi_epi8(weights_hi, zero);
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_bottom_left1: __m128i = _mm_mullo_epi16(inverted_weights1, bottom_left);
    let scaled_bottom_left2: __m128i = _mm_mullo_epi16(inverted_weights2, bottom_left);
    let scaled_bottom_left3: __m128i = _mm_mullo_epi16(inverted_weights3, bottom_left);
    let scaled_bottom_left4: __m128i = _mm_mullo_epi16(inverted_weights4, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let top: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights1, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left1, y_select);
        write_smooth_directional_sum8_ref_body(
            (top, weights_y, scaled_bottom_left_y, round),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights2, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left2, y_select);
        write_smooth_directional_sum8_ref_body(
            (top, weights_y, scaled_bottom_left_y, round),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights3, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left3, y_select);
        write_smooth_directional_sum8_ref_body(
            (top, weights_y, scaled_bottom_left_y, round),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights4, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left4, y_select);
        write_smooth_directional_sum8_ref_body(
            (top, weights_y, scaled_bottom_left_y, round),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_8x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_8x32_ssse3`.
    aom_smooth_v_predictor_8x32_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_16x4_ssse3_body<
    _F0: Fn(isize) -> i32,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize, __m128i),
>(
    (_op1, _op0): (_F0, _F1),
    (_op2, _op3, stride): (_F2, _F3, isize),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(3_isize) as i16);
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi32_si128(_op1(0_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_bottom_left: __m128i = _mm_mullo_epi16(inverted_weights, bottom_left);
    let round: __m128i = _mm_set1_epi16(128);
    let top: __m128i = _op2(0_isize);
    let top_lo: __m128i = cvtepu8_epi16(top);
    let top_hi: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(top));
    let mut y_select: __m128i = _mm_set1_epi32(0x01000100);
    let mut weights_y: __m128i = _mm_shuffle_epi8(weights, y_select);
    let mut scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum16_body(
        (
            top_lo,
            top_hi,
            weights_y,
            weights_y,
            scaled_bottom_left_y,
            scaled_bottom_left_y,
            round,
        ),
        |o, v| _op3((dst) + o, v),
    );
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x03020302);
    weights_y = _mm_shuffle_epi8(weights, y_select);
    scaled_bottom_left_y = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum16_body(
        (
            top_lo,
            top_hi,
            weights_y,
            weights_y,
            scaled_bottom_left_y,
            scaled_bottom_left_y,
            round,
        ),
        |o, v| _op3((dst) + o, v),
    );
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x05040504);
    weights_y = _mm_shuffle_epi8(weights, y_select);
    scaled_bottom_left_y = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum16_body(
        (
            top_lo,
            top_hi,
            weights_y,
            weights_y,
            scaled_bottom_left_y,
            scaled_bottom_left_y,
            round,
        ),
        |o, v| _op3((dst) + o, v),
    );
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x07060706);
    weights_y = _mm_shuffle_epi8(weights, y_select);
    scaled_bottom_left_y = _mm_shuffle_epi8(scaled_bottom_left, y_select);
    write_smooth_directional_sum16_body(
        (
            top_lo,
            top_hi,
            weights_y,
            weights_y,
            scaled_bottom_left_y,
            scaled_bottom_left_y,
            round,
        ),
        |o, v| _op3((dst) + o, v),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_16x4_ssse3`.
    aom_smooth_v_predictor_16x4_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rd(left_column)),
        (_rdu(top_row), _wru(dst), stride),
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_16x8_ssse3_body<
    _F0: Fn(isize) -> i64,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize, __m128i),
>(
    (_op1, _op0): (_F0, _F1),
    (_op2, _op3, stride): (_F2, _F3, isize),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(7_isize) as i16);
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(4_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_bottom_left: __m128i = _mm_mullo_epi16(inverted_weights, bottom_left);
    let round: __m128i = _mm_set1_epi16(128);
    let top: __m128i = _op2(0_isize);
    let top_lo: __m128i = cvtepu8_epi16(top);
    let top_hi: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(top));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left, y_select);
        write_smooth_directional_sum16_body(
            (
                top_lo,
                top_hi,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_16x8_ssse3`.
    aom_smooth_v_predictor_16x8_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rd(left_column)),
        (_rdu(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_16x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let zero: __m128i = _mm_setzero_si128();
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let weights_lo: __m128i = cvtepu8_epi16(weights);
    let weights_hi: __m128i = _mm_unpackhi_epi8(weights, zero);
    let inverted_weights_lo: __m128i = _mm_sub_epi16(scale, weights_lo);
    let inverted_weights_hi: __m128i = _mm_sub_epi16(scale, weights_hi);
    let scaled_bottom_left_lo: __m128i = _mm_mullo_epi16(inverted_weights_lo, bottom_left);
    let scaled_bottom_left_hi: __m128i = _mm_mullo_epi16(inverted_weights_hi, bottom_left);
    let round: __m128i = _mm_set1_epi16(128);
    let top: __m128i = _op1(0_isize);
    let top_lo: __m128i = cvtepu8_epi16(top);
    let top_hi: __m128i = _mm_unpackhi_epi8(top, zero);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights_lo, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_lo, y_select);
        write_smooth_directional_sum16_body(
            (
                top_lo,
                top_hi,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights_hi, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_hi, y_select);
        write_smooth_directional_sum16_body(
            (
                top_lo,
                top_hi,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_16x16_ssse3`.
    aom_smooth_v_predictor_16x16_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_16x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let zero: __m128i = _mm_setzero_si128();
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = _mm_unpackhi_epi8(weights_lo, zero);
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = _mm_unpackhi_epi8(weights_hi, zero);
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_bottom_left1: __m128i = _mm_mullo_epi16(inverted_weights1, bottom_left);
    let scaled_bottom_left2: __m128i = _mm_mullo_epi16(inverted_weights2, bottom_left);
    let scaled_bottom_left3: __m128i = _mm_mullo_epi16(inverted_weights3, bottom_left);
    let scaled_bottom_left4: __m128i = _mm_mullo_epi16(inverted_weights4, bottom_left);
    let round: __m128i = _mm_set1_epi16(128);
    let top: __m128i = _op1(0_isize);
    let top_lo: __m128i = cvtepu8_epi16(top);
    let top_hi: __m128i = _mm_unpackhi_epi8(top, zero);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights1, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left1, y_select);
        write_smooth_directional_sum16_body(
            (
                top_lo,
                top_hi,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights2, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left2, y_select);
        write_smooth_directional_sum16_body(
            (
                top_lo,
                top_hi,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights3, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left3, y_select);
        write_smooth_directional_sum16_body(
            (
                top_lo,
                top_hi,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights4, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left4, y_select);
        write_smooth_directional_sum16_body(
            (
                top_lo,
                top_hi,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_16x32_ssse3`.
    aom_smooth_v_predictor_16x32_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_16x64_ssse3_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize, __m128i),
>(
    (_op1, stride): (_F0, isize),
    (_op0, _op3): (_F1, _F2),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(63_isize) as i16);
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let round: __m128i = _mm_set1_epi16(128);
    let zero: __m128i = _mm_setzero_si128();
    let top: __m128i = _op1(0, 0_isize);
    let top_lo: __m128i = cvtepu8_epi16(top);
    let top_hi: __m128i = _mm_unpackhi_epi8(top, zero);
    let mut weights_base_ptr: isize = 60_isize;
    for left_offset in (0..64).step_by(16) {
        let weights: __m128i = _op1(1, weights_base_ptr + (left_offset as isize));
        let weights_lo: __m128i = cvtepu8_epi16(weights);
        let weights_hi: __m128i = _mm_unpackhi_epi8(weights, zero);
        let inverted_weights_lo: __m128i = _mm_sub_epi16(scale, weights_lo);
        let inverted_weights_hi: __m128i = _mm_sub_epi16(scale, weights_hi);
        let scaled_bottom_left_lo: __m128i = _mm_mullo_epi16(inverted_weights_lo, bottom_left);
        let scaled_bottom_left_hi: __m128i = _mm_mullo_epi16(inverted_weights_hi, bottom_left);
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let weights_y: __m128i = _mm_shuffle_epi8(weights_lo, y_select);
            let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_lo, y_select);
            write_smooth_directional_sum16_body(
                (
                    top_lo,
                    top_hi,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst) + o, v),
            );
            dst = dst + (stride);
        }
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let weights_y: __m128i = _mm_shuffle_epi8(weights_hi, y_select);
            let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_hi, y_select);
            write_smooth_directional_sum16_body(
                (
                    top_lo,
                    top_hi,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst) + o, v),
            );
            dst = dst + (stride);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_16x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_16x64_ssse3`.
    aom_smooth_v_predictor_16x64_ssse3_body(
        (_rdu_n([top_row, smooth_weights.0.as_ptr()]), stride),
        (_rd(left_column), _wru(dst)),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_32x8_ssse3_body<
    _F0: Fn(isize) -> i64,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(isize, __m128i),
>(
    (_op2, _op0): (_F0, _F1),
    (_op1, _op3, stride): (_F2, _F3, isize),
) {
    let mut dst: isize = 0;
    let zero: __m128i = _mm_setzero_si128();
    let bottom_left: __m128i = _mm_set1_epi16(_op0(7_isize) as i16);
    let top_lo: __m128i = _op1(0_isize);
    let top_hi: __m128i = _op1(16_isize);
    let top1: __m128i = cvtepu8_epi16(top_lo);
    let top2: __m128i = _mm_unpackhi_epi8(top_lo, zero);
    let top3: __m128i = cvtepu8_epi16(top_hi);
    let top4: __m128i = _mm_unpackhi_epi8(top_hi, zero);
    let mut scale: __m128i = _mm_set1_epi16(256);
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op2(4_isize)));
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_bottom_left: __m128i = _mm_mullo_epi16(inverted_weights, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op3((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op3((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_32x8_ssse3`.
    aom_smooth_v_predictor_32x8_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rd(left_column)),
        (_rdu(top_row), _wru(dst), stride),
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_32x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let zero: __m128i = _mm_setzero_si128();
    let bottom_left: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let top_lo: __m128i = _op1(0_isize);
    let top_hi: __m128i = _op1(16_isize);
    let top1: __m128i = cvtepu8_epi16(top_lo);
    let top2: __m128i = _mm_unpackhi_epi8(top_lo, zero);
    let top3: __m128i = cvtepu8_epi16(top_hi);
    let top4: __m128i = _mm_unpackhi_epi8(top_hi, zero);
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = _mm_unpackhi_epi8(weights, zero);
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let scaled_bottom_left1: __m128i = _mm_mullo_epi16(inverted_weights1, bottom_left);
    let scaled_bottom_left2: __m128i = _mm_mullo_epi16(inverted_weights2, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights1, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left1, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights2, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left2, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_32x16_ssse3`.
    aom_smooth_v_predictor_32x16_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_32x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let zero: __m128i = _mm_setzero_si128();
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let top_lo: __m128i = _op1(0_isize);
    let top_hi: __m128i = _op1(16_isize);
    let top1: __m128i = cvtepu8_epi16(top_lo);
    let top2: __m128i = _mm_unpackhi_epi8(top_lo, zero);
    let top3: __m128i = cvtepu8_epi16(top_hi);
    let top4: __m128i = _mm_unpackhi_epi8(top_hi, zero);
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = _mm_unpackhi_epi8(weights_lo, zero);
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = _mm_unpackhi_epi8(weights_hi, zero);
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_bottom_left1: __m128i = _mm_mullo_epi16(inverted_weights1, bottom_left);
    let scaled_bottom_left2: __m128i = _mm_mullo_epi16(inverted_weights2, bottom_left);
    let scaled_bottom_left3: __m128i = _mm_mullo_epi16(inverted_weights3, bottom_left);
    let scaled_bottom_left4: __m128i = _mm_mullo_epi16(inverted_weights4, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights1, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left1, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights2, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left2, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights3, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left3, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights4, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left4, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_32x32_ssse3`.
    aom_smooth_v_predictor_32x32_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_32x64_ssse3_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize, __m128i),
>(
    (_op1, stride): (_F0, isize),
    (_op0, _op3): (_F1, _F2),
) {
    let mut dst: isize = 0;
    let zero: __m128i = _mm_setzero_si128();
    let bottom_left: __m128i = _mm_set1_epi16(_op0(63_isize) as i16);
    let top_lo: __m128i = _op1(0, 0_isize);
    let top_hi: __m128i = _op1(0, 16_isize);
    let top1: __m128i = cvtepu8_epi16(top_lo);
    let top2: __m128i = _mm_unpackhi_epi8(top_lo, zero);
    let top3: __m128i = cvtepu8_epi16(top_hi);
    let top4: __m128i = _mm_unpackhi_epi8(top_hi, zero);
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut weights_base_ptr: isize = 60_isize;
    for left_offset in (0..64).step_by(16) {
        let weights: __m128i = _op1(1, weights_base_ptr + (left_offset as isize));
        let weights_lo: __m128i = cvtepu8_epi16(weights);
        let weights_hi: __m128i = _mm_unpackhi_epi8(weights, zero);
        let inverted_weights_lo: __m128i = _mm_sub_epi16(scale, weights_lo);
        let inverted_weights_hi: __m128i = _mm_sub_epi16(scale, weights_hi);
        let scaled_bottom_left_lo: __m128i = _mm_mullo_epi16(inverted_weights_lo, bottom_left);
        let scaled_bottom_left_hi: __m128i = _mm_mullo_epi16(inverted_weights_hi, bottom_left);
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let weights_y: __m128i = _mm_shuffle_epi8(weights_lo, y_select);
            let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_lo, y_select);
            write_smooth_directional_sum16_body(
                (
                    top1,
                    top2,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top3,
                    top4,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 16_isize) + o, v),
            );
            dst = dst + (stride);
        }
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let weights_y: __m128i = _mm_shuffle_epi8(weights_hi, y_select);
            let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_hi, y_select);
            write_smooth_directional_sum16_body(
                (
                    top1,
                    top2,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top3,
                    top4,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 16_isize) + o, v),
            );
            dst = dst + (stride);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_32x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_32x64_ssse3`.
    aom_smooth_v_predictor_32x64_ssse3_body(
        (_rdu_n([top_row, smooth_weights.0.as_ptr()]), stride),
        (_rd(left_column), _wru(dst)),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_64x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let bottom_left: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let zero: __m128i = _mm_setzero_si128();
    let top_lolo: __m128i = _op1(0_isize);
    let top_lohi: __m128i = _op1(16_isize);
    let top1: __m128i = cvtepu8_epi16(top_lolo);
    let top2: __m128i = _mm_unpackhi_epi8(top_lolo, zero);
    let top3: __m128i = cvtepu8_epi16(top_lohi);
    let top4: __m128i = _mm_unpackhi_epi8(top_lohi, zero);
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = _mm_unpackhi_epi8(weights, zero);
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let top_hilo: __m128i = _op1(32_isize);
    let top_hihi: __m128i = _op1(48_isize);
    let top5: __m128i = cvtepu8_epi16(top_hilo);
    let top6: __m128i = _mm_unpackhi_epi8(top_hilo, zero);
    let top7: __m128i = cvtepu8_epi16(top_hihi);
    let top8: __m128i = _mm_unpackhi_epi8(top_hihi, zero);
    let scaled_bottom_left1: __m128i = _mm_mullo_epi16(inverted_weights1, bottom_left);
    let scaled_bottom_left2: __m128i = _mm_mullo_epi16(inverted_weights2, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights1, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left1, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top5,
                top6,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top7,
                top8,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights2, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left2, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top5,
                top6,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top7,
                top8,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_64x16_ssse3`.
    aom_smooth_v_predictor_64x16_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_64x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let zero: __m128i = _mm_setzero_si128();
    let bottom_left: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let top_lolo: __m128i = _op1(0_isize);
    let top_lohi: __m128i = _op1(16_isize);
    let top1: __m128i = cvtepu8_epi16(top_lolo);
    let top2: __m128i = _mm_unpackhi_epi8(top_lolo, zero);
    let top3: __m128i = cvtepu8_epi16(top_lohi);
    let top4: __m128i = _mm_unpackhi_epi8(top_lohi, zero);
    let top_hilo: __m128i = _op1(32_isize);
    let top_hihi: __m128i = _op1(48_isize);
    let top5: __m128i = cvtepu8_epi16(top_hilo);
    let top6: __m128i = _mm_unpackhi_epi8(top_hilo, zero);
    let top7: __m128i = cvtepu8_epi16(top_hihi);
    let top8: __m128i = _mm_unpackhi_epi8(top_hihi, zero);
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = _mm_unpackhi_epi8(weights_lo, zero);
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = _mm_unpackhi_epi8(weights_hi, zero);
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_bottom_left1: __m128i = _mm_mullo_epi16(inverted_weights1, bottom_left);
    let scaled_bottom_left2: __m128i = _mm_mullo_epi16(inverted_weights2, bottom_left);
    let scaled_bottom_left3: __m128i = _mm_mullo_epi16(inverted_weights3, bottom_left);
    let scaled_bottom_left4: __m128i = _mm_mullo_epi16(inverted_weights4, bottom_left);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights1, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left1, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top5,
                top6,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top7,
                top8,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights2, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left2, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top5,
                top6,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top7,
                top8,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights3, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left3, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top5,
                top6,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top7,
                top8,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let weights_y: __m128i = _mm_shuffle_epi8(weights4, y_select);
        let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left4, y_select);
        write_smooth_directional_sum16_body(
            (
                top1,
                top2,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top3,
                top4,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top5,
                top6,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                top7,
                top8,
                weights_y,
                weights_y,
                scaled_bottom_left_y,
                scaled_bottom_left_y,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_64x32_ssse3`.
    aom_smooth_v_predictor_64x32_ssse3_body(stride, _rd(left_column), _rdu(top_row), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_v_predictor_64x64_ssse3_body<
    _F0: Fn(usize, isize) -> __m128i,
    _F1: Fn(isize) -> u8,
    _F2: Fn(isize, __m128i),
>(
    (_op1, stride): (_F0, isize),
    (_op0, _op3): (_F1, _F2),
) {
    let mut dst: isize = 0;
    let zero: __m128i = _mm_setzero_si128();
    let bottom_left: __m128i = _mm_set1_epi16(_op0(63_isize) as i16);
    let top_lolo: __m128i = _op1(0, 0_isize);
    let top_lohi: __m128i = _op1(0, 16_isize);
    let top1: __m128i = cvtepu8_epi16(top_lolo);
    let top2: __m128i = _mm_unpackhi_epi8(top_lolo, zero);
    let top3: __m128i = cvtepu8_epi16(top_lohi);
    let top4: __m128i = _mm_unpackhi_epi8(top_lohi, zero);
    let top_hilo: __m128i = _op1(0, 32_isize);
    let top_hihi: __m128i = _op1(0, 48_isize);
    let top5: __m128i = cvtepu8_epi16(top_hilo);
    let top6: __m128i = _mm_unpackhi_epi8(top_hilo, zero);
    let top7: __m128i = cvtepu8_epi16(top_hihi);
    let top8: __m128i = _mm_unpackhi_epi8(top_hihi, zero);
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let round: __m128i = _mm_set1_epi16(128);
    let mut weights_base_ptr: isize = 60_isize;
    for left_offset in (0..64).step_by(16) {
        let weights: __m128i = _op1(1, weights_base_ptr + (left_offset as isize));
        let weights_lo: __m128i = cvtepu8_epi16(weights);
        let weights_hi: __m128i = _mm_unpackhi_epi8(weights, zero);
        let inverted_weights_lo: __m128i = _mm_sub_epi16(scale, weights_lo);
        let inverted_weights_hi: __m128i = _mm_sub_epi16(scale, weights_hi);
        let scaled_bottom_left_lo: __m128i = _mm_mullo_epi16(inverted_weights_lo, bottom_left);
        let scaled_bottom_left_hi: __m128i = _mm_mullo_epi16(inverted_weights_hi, bottom_left);
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let weights_y: __m128i = _mm_shuffle_epi8(weights_lo, y_select);
            let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_lo, y_select);
            write_smooth_directional_sum16_body(
                (
                    top1,
                    top2,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top3,
                    top4,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 16_isize) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top5,
                    top6,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 32_isize) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top7,
                    top8,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 48_isize) + o, v),
            );
            dst = dst + (stride);
        }
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let weights_y: __m128i = _mm_shuffle_epi8(weights_hi, y_select);
            let scaled_bottom_left_y: __m128i = _mm_shuffle_epi8(scaled_bottom_left_hi, y_select);
            write_smooth_directional_sum16_body(
                (
                    top1,
                    top2,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top3,
                    top4,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 16_isize) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top5,
                    top6,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 32_isize) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    top7,
                    top8,
                    weights_y,
                    weights_y,
                    scaled_bottom_left_y,
                    scaled_bottom_left_y,
                    round,
                ),
                |o, v| _op3((dst + 48_isize) + o, v),
            );
            dst = dst + (stride);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_v_predictor_64x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_v_predictor_64x64_ssse3`.
    aom_smooth_v_predictor_64x64_ssse3_body(
        (_rdu_n([top_row, smooth_weights.0.as_ptr()]), stride),
        (_rd(left_column), _wru(dst)),
    );
}

// -----------------------------------------------------------------------------
// SMOOTH_H_PRED
#[inline]
#[target_feature(enable = "ssse3")]
fn write_smooth_horizontal_sum4_ref_body(
    (left_y, weights, scaled_top_right, round): (__m128i, __m128i, __m128i, __m128i),
    _op0: impl Fn(isize, i32),
) {
    let weighted_left_y: __m128i = _mm_mullo_epi16(left_y, weights);
    let pred_sum: __m128i = _mm_add_epi32(scaled_top_right, weighted_left_y);
    // Equivalent to RightShiftWithRounding(pred[x][y], 8).
    let pred: __m128i = _mm_srli_epi32::<{ 8 }>(_mm_add_epi32(pred_sum, round));
    let cvtepi32_epi8: __m128i = _mm_set1_epi32(0x0C080400);
    _op0(
        0_isize,
        _mm_cvtsi128_si32(_mm_shuffle_epi8(pred, cvtepi32_epi8)),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_4x4_ssse3_body<_F0: Fn(isize) -> u8, _F1: Fn(isize, i32)>(
    _op1: impl Fn(usize, isize) -> i32,
    (_op0, _op3, stride): (_F0, _F1, isize),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi32(_op0(3_isize) as i32);
    let left: __m128i = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(0, 0_isize)));
    let weights: __m128i = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(1, 0_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi32(scale, weights);
    let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left_y: __m128i = _mm_shuffle_epi32::<0>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0x55>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xaa>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xff>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_4x4_ssse3`.
    aom_smooth_h_predictor_4x4_ssse3_body(
        _rdu_n([left_column, smooth_weights.0.as_ptr()]),
        (_rd(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_4x8_ssse3_body<_F0: Fn(isize) -> u8, _F1: Fn(isize, i32)>(
    _op1: impl Fn(usize, isize) -> i32,
    (_op0, _op3, stride): (_F0, _F1, isize),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi32(_op0(3_isize) as i32);
    let weights: __m128i = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(0, 0_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi32(scale, weights);
    let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left: __m128i = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(1, 0_isize)));
    let mut left_y: __m128i = _mm_shuffle_epi32::<0>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0x55>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xaa>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xff>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(1, 4_isize)));
    left_y = _mm_shuffle_epi32::<0>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0x55>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xaa>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xff>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_4x8_ssse3`.
    aom_smooth_h_predictor_4x8_ssse3_body(
        _rdu_n([smooth_weights.0.as_ptr(), left_column]),
        (_rd(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_4x16_ssse3_body<_F0: Fn(isize) -> u8, _F1: Fn(isize, i32)>(
    _op1: impl Fn(usize, isize) -> i32,
    (_op0, _op3, stride): (_F0, _F1, isize),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi32(_op0(3_isize) as i32);
    let weights: __m128i = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(0, 0_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi32(scale, weights);
    let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left: __m128i = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(1, 0_isize)));
    let mut left_y: __m128i = _mm_shuffle_epi32::<0>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0x55>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xaa>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xff>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(1, 4_isize)));
    left_y = _mm_shuffle_epi32::<0>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0x55>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xaa>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xff>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(1, 8_isize)));
    left_y = _mm_shuffle_epi32::<0>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0x55>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xaa>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xff>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left = cvtepu8_epi32(_mm_cvtsi32_si128(_op1(1, 12_isize)));
    left_y = _mm_shuffle_epi32::<0>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0x55>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xaa>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    left_y = _mm_shuffle_epi32::<0xff>(left);
    write_smooth_horizontal_sum4_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_4x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_4x16_ssse3`.
    aom_smooth_h_predictor_4x16_ssse3_body(
        _rdu_n([smooth_weights.0.as_ptr(), left_column]),
        (_rd(top_row), _wru(dst), stride),
    );
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
// For SMOOTH_H, |pixels| is the repeated left value for the row. For SMOOTH_V,
// |pixels| is a segment of the top row or the whole top row, and |weights| is
// repeated.
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_8x4_ssse3_body<
    _F0: Fn(isize) -> i64,
    _F1: Fn(isize) -> i32,
    _F2: Fn(isize) -> u8,
    _F3: Fn(isize, i64),
>(
    (_op2, _op1): (_F0, _F1),
    (_op0, _op3, stride): (_F2, _F3, isize),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(7_isize) as i16);
    let left: __m128i = cvtepu8_epi16(_mm_cvtsi32_si128(_op1(0_isize)));
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op2(4_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut y_select: __m128i = _mm_set1_epi32(0x01000100);
    let mut left_y: __m128i = _mm_shuffle_epi8(left, y_select);
    write_smooth_directional_sum8_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x03020302);
    left_y = _mm_shuffle_epi8(left, y_select);
    write_smooth_directional_sum8_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x05040504);
    left_y = _mm_shuffle_epi8(left, y_select);
    write_smooth_directional_sum8_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
    dst = dst + (stride);
    y_select = _mm_set1_epi32(0x07060706);
    left_y = _mm_shuffle_epi8(left, y_select);
    write_smooth_directional_sum8_ref_body((left_y, weights, scaled_top_right, round), |o, v| {
        _op3((dst) + o, v)
    });
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_8x4_ssse3`.
    aom_smooth_h_predictor_8x4_ssse3_body(
        (_rdu(smooth_weights.0.as_ptr()), _rdu(left_column)),
        (_rd(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_8x8_ssse3_body<_F0: Fn(isize) -> u8, _F1: Fn(isize, i64)>(
    _op1: impl Fn(usize, isize) -> i64,
    (_op0, _op3, stride): (_F0, _F1, isize),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(7_isize) as i16);
    let left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0, 0_isize)));
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 4_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum8_ref_body(
            (left_y, weights, scaled_top_right, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_8x8_ssse3`.
    aom_smooth_h_predictor_8x8_ssse3_body(
        _rdu_n([left_column, smooth_weights.0.as_ptr()]),
        (_rd(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_8x16_ssse3_body<_F0: Fn(isize) -> u8, _F1: Fn(isize, i64)>(
    _op1: impl Fn(usize, isize) -> i64,
    (_op0, _op3, stride): (_F0, _F1, isize),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(7_isize) as i16);
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0, 4_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum8_ref_body(
            (left_y, weights, scaled_top_right, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum8_ref_body(
            (left_y, weights, scaled_top_right, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_8x16_ssse3`.
    aom_smooth_h_predictor_8x16_ssse3_body(
        _rdu_n([smooth_weights.0.as_ptr(), left_column]),
        (_rd(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_8x32_ssse3_body<_F0: Fn(isize) -> u8, _F1: Fn(isize, i64)>(
    _op1: impl Fn(usize, isize) -> i64,
    (_op0, _op3, stride): (_F0, _F1, isize),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(7_isize) as i16);
    let weights: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0, 4_isize)));
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let inverted_weights: __m128i = _mm_sub_epi16(scale, weights);
    let scaled_top_right: __m128i = _mm_mullo_epi16(inverted_weights, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum8_ref_body(
            (left_y, weights, scaled_top_right, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum8_ref_body(
            (left_y, weights, scaled_top_right, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 16_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum8_ref_body(
            (left_y, weights, scaled_top_right, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(1, 24_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum8_ref_body(
            (left_y, weights, scaled_top_right, round),
            |o, v| _op3((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_8x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_8x32_ssse3`.
    aom_smooth_h_predictor_8x32_ssse3_body(
        _rdu_n([smooth_weights.0.as_ptr(), left_column]),
        (_rd(top_row), _wru(dst), stride),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_16x4_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i32,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let left: __m128i = cvtepu8_epi16(_mm_cvtsi32_si128(_op1(0_isize)));
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut y_mask: __m128i = _mm_set1_epi32(0x01000100);
    let mut left_y: __m128i = _mm_shuffle_epi8(left, y_mask);
    write_smooth_directional_sum16_body(
        (
            left_y,
            left_y,
            weights1,
            weights2,
            scaled_top_right1,
            scaled_top_right2,
            round,
        ),
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride);
    y_mask = _mm_set1_epi32(0x03020302);
    left_y = _mm_shuffle_epi8(left, y_mask);
    write_smooth_directional_sum16_body(
        (
            left_y,
            left_y,
            weights1,
            weights2,
            scaled_top_right1,
            scaled_top_right2,
            round,
        ),
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride);
    y_mask = _mm_set1_epi32(0x05040504);
    left_y = _mm_shuffle_epi8(left, y_mask);
    write_smooth_directional_sum16_body(
        (
            left_y,
            left_y,
            weights1,
            weights2,
            scaled_top_right1,
            scaled_top_right2,
            round,
        ),
        |o, v| _op2((dst) + o, v),
    );
    dst = dst + (stride);
    y_mask = _mm_set1_epi32(0x07060706);
    left_y = _mm_shuffle_epi8(left, y_mask);
    write_smooth_directional_sum16_body(
        (
            left_y,
            left_y,
            weights1,
            weights2,
            scaled_top_right1,
            scaled_top_right2,
            round,
        ),
        |o, v| _op2((dst) + o, v),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x4_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_16x4_ssse3`.
    aom_smooth_h_predictor_16x4_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_16x8_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_16x8_ssse3`.
    aom_smooth_h_predictor_16x8_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_16x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_16x16_ssse3`.
    aom_smooth_h_predictor_16x16_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_16x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(16_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(24_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_16x32_ssse3`.
    aom_smooth_h_predictor_16x32_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_16x64_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(15_isize) as i16);
    let weights: __m128i = _mm_setr_epi8(
        smooth_weights.0[12] as i8,
        smooth_weights.0[13] as i8,
        smooth_weights.0[14] as i8,
        smooth_weights.0[15] as i8,
        smooth_weights.0[16] as i8,
        smooth_weights.0[17] as i8,
        smooth_weights.0[18] as i8,
        smooth_weights.0[19] as i8,
        smooth_weights.0[20] as i8,
        smooth_weights.0[21] as i8,
        smooth_weights.0[22] as i8,
        smooth_weights.0[23] as i8,
        smooth_weights.0[24] as i8,
        smooth_weights.0[25] as i8,
        smooth_weights.0[26] as i8,
        smooth_weights.0[27] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for left_offset in (0..64).step_by(8) {
        let left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(left_offset as isize)));
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
            write_smooth_directional_sum16_body(
                (
                    left_y,
                    left_y,
                    weights1,
                    weights2,
                    scaled_top_right1,
                    scaled_top_right2,
                    round,
                ),
                |o, v| _op2((dst) + o, v),
            );
            dst = dst + (stride);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_16x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_16x64_ssse3`.
    aom_smooth_h_predictor_16x64_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_32x8_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lo));
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hi));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let scaled_top_right3: __m128i = _mm_mullo_epi16(inverted_weights3, top_right);
    let scaled_top_right4: __m128i = _mm_mullo_epi16(inverted_weights4, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x8_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_32x8_ssse3`.
    aom_smooth_h_predictor_32x8_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_32x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let left1: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lo));
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hi));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let scaled_top_right3: __m128i = _mm_mullo_epi16(inverted_weights3, top_right);
    let scaled_top_right4: __m128i = _mm_mullo_epi16(inverted_weights4, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left1, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    let left2: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left2, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_32x16_ssse3`.
    aom_smooth_h_predictor_32x16_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_32x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lo));
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hi));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let scaled_top_right3: __m128i = _mm_mullo_epi16(inverted_weights3, top_right);
    let scaled_top_right4: __m128i = _mm_mullo_epi16(inverted_weights4, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    let mut left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(16_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
    left = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(24_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_32x32_ssse3`.
    aom_smooth_h_predictor_32x32_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_32x64_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(31_isize) as i16);
    let weights_lo: __m128i = _mm_setr_epi8(
        smooth_weights.0[28] as i8,
        smooth_weights.0[29] as i8,
        smooth_weights.0[30] as i8,
        smooth_weights.0[31] as i8,
        smooth_weights.0[32] as i8,
        smooth_weights.0[33] as i8,
        smooth_weights.0[34] as i8,
        smooth_weights.0[35] as i8,
        smooth_weights.0[36] as i8,
        smooth_weights.0[37] as i8,
        smooth_weights.0[38] as i8,
        smooth_weights.0[39] as i8,
        smooth_weights.0[40] as i8,
        smooth_weights.0[41] as i8,
        smooth_weights.0[42] as i8,
        smooth_weights.0[43] as i8,
    );
    let weights_hi: __m128i = _mm_setr_epi8(
        smooth_weights.0[44] as i8,
        smooth_weights.0[45] as i8,
        smooth_weights.0[46] as i8,
        smooth_weights.0[47] as i8,
        smooth_weights.0[48] as i8,
        smooth_weights.0[49] as i8,
        smooth_weights.0[50] as i8,
        smooth_weights.0[51] as i8,
        smooth_weights.0[52] as i8,
        smooth_weights.0[53] as i8,
        smooth_weights.0[54] as i8,
        smooth_weights.0[55] as i8,
        smooth_weights.0[56] as i8,
        smooth_weights.0[57] as i8,
        smooth_weights.0[58] as i8,
        smooth_weights.0[59] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights_lo);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lo));
    let weights3: __m128i = cvtepu8_epi16(weights_hi);
    let weights4: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hi));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let scaled_top_right3: __m128i = _mm_mullo_epi16(inverted_weights3, top_right);
    let scaled_top_right4: __m128i = _mm_mullo_epi16(inverted_weights4, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for left_offset in (0..64).step_by(8) {
        let left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(left_offset as isize)));
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
            write_smooth_directional_sum16_body(
                (
                    left_y,
                    left_y,
                    weights1,
                    weights2,
                    scaled_top_right1,
                    scaled_top_right2,
                    round,
                ),
                |o, v| _op2((dst) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    left_y,
                    left_y,
                    weights3,
                    weights4,
                    scaled_top_right3,
                    scaled_top_right4,
                    round,
                ),
                |o, v| _op2((dst + 16_isize) + o, v),
            );
            dst = dst + (stride);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_32x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_32x64_ssse3`.
    aom_smooth_h_predictor_32x64_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_64x16_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(63_isize) as i16);
    let left1: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    let weights_lolo: __m128i = _mm_setr_epi8(
        smooth_weights.0[60] as i8,
        smooth_weights.0[61] as i8,
        smooth_weights.0[62] as i8,
        smooth_weights.0[63] as i8,
        smooth_weights.0[64] as i8,
        smooth_weights.0[65] as i8,
        smooth_weights.0[66] as i8,
        smooth_weights.0[67] as i8,
        smooth_weights.0[68] as i8,
        smooth_weights.0[69] as i8,
        smooth_weights.0[70] as i8,
        smooth_weights.0[71] as i8,
        smooth_weights.0[72] as i8,
        smooth_weights.0[73] as i8,
        smooth_weights.0[74] as i8,
        smooth_weights.0[75] as i8,
    );
    let weights_lohi: __m128i = _mm_setr_epi8(
        smooth_weights.0[76] as i8,
        smooth_weights.0[77] as i8,
        smooth_weights.0[78] as i8,
        smooth_weights.0[79] as i8,
        smooth_weights.0[80] as i8,
        smooth_weights.0[81] as i8,
        smooth_weights.0[82] as i8,
        smooth_weights.0[83] as i8,
        smooth_weights.0[84] as i8,
        smooth_weights.0[85] as i8,
        smooth_weights.0[86] as i8,
        smooth_weights.0[87] as i8,
        smooth_weights.0[88] as i8,
        smooth_weights.0[89] as i8,
        smooth_weights.0[90] as i8,
        smooth_weights.0[91] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights_lolo);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lolo));
    let weights3: __m128i = cvtepu8_epi16(weights_lohi);
    let weights4: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lohi));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let scaled_top_right3: __m128i = _mm_mullo_epi16(inverted_weights3, top_right);
    let scaled_top_right4: __m128i = _mm_mullo_epi16(inverted_weights4, top_right);
    let weights_hilo: __m128i = _mm_setr_epi8(
        smooth_weights.0[92] as i8,
        smooth_weights.0[93] as i8,
        smooth_weights.0[94] as i8,
        smooth_weights.0[95] as i8,
        smooth_weights.0[96] as i8,
        smooth_weights.0[97] as i8,
        smooth_weights.0[98] as i8,
        smooth_weights.0[99] as i8,
        smooth_weights.0[100] as i8,
        smooth_weights.0[101] as i8,
        smooth_weights.0[102] as i8,
        smooth_weights.0[103] as i8,
        smooth_weights.0[104] as i8,
        smooth_weights.0[105] as i8,
        smooth_weights.0[106] as i8,
        smooth_weights.0[107] as i8,
    );
    let weights_hihi: __m128i = _mm_setr_epi8(
        smooth_weights.0[108] as i8,
        smooth_weights.0[109] as i8,
        smooth_weights.0[110] as i8,
        smooth_weights.0[111] as i8,
        smooth_weights.0[112] as i8,
        smooth_weights.0[113] as i8,
        smooth_weights.0[114] as i8,
        smooth_weights.0[115] as i8,
        smooth_weights.0[116] as i8,
        smooth_weights.0[117] as i8,
        smooth_weights.0[118] as i8,
        smooth_weights.0[119] as i8,
        smooth_weights.0[120] as i8,
        smooth_weights.0[121] as i8,
        smooth_weights.0[122] as i8,
        smooth_weights.0[123] as i8,
    );
    let weights5: __m128i = cvtepu8_epi16(weights_hilo);
    let weights6: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hilo));
    let weights7: __m128i = cvtepu8_epi16(weights_hihi);
    let weights8: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hihi));
    let inverted_weights5: __m128i = _mm_sub_epi16(scale, weights5);
    let inverted_weights6: __m128i = _mm_sub_epi16(scale, weights6);
    let inverted_weights7: __m128i = _mm_sub_epi16(scale, weights7);
    let inverted_weights8: __m128i = _mm_sub_epi16(scale, weights8);
    let scaled_top_right5: __m128i = _mm_mullo_epi16(inverted_weights5, top_right);
    let scaled_top_right6: __m128i = _mm_mullo_epi16(inverted_weights6, top_right);
    let scaled_top_right7: __m128i = _mm_mullo_epi16(inverted_weights7, top_right);
    let scaled_top_right8: __m128i = _mm_mullo_epi16(inverted_weights8, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left1, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights5,
                weights6,
                scaled_top_right5,
                scaled_top_right6,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights7,
                weights8,
                scaled_top_right7,
                scaled_top_right8,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    let left2: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let mut y_select: __m128i = _mm_set1_epi32(y_mask);
        let mut left_y: __m128i = _mm_shuffle_epi8(left2, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights5,
                weights6,
                scaled_top_right5,
                scaled_top_right6,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights7,
                weights8,
                scaled_top_right7,
                scaled_top_right8,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x16_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_64x16_ssse3`.
    aom_smooth_h_predictor_64x16_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

// !CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER
#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_64x32_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(63_isize) as i16);
    let left1: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(0_isize)));
    let weights_lolo: __m128i = _mm_setr_epi8(
        smooth_weights.0[60] as i8,
        smooth_weights.0[61] as i8,
        smooth_weights.0[62] as i8,
        smooth_weights.0[63] as i8,
        smooth_weights.0[64] as i8,
        smooth_weights.0[65] as i8,
        smooth_weights.0[66] as i8,
        smooth_weights.0[67] as i8,
        smooth_weights.0[68] as i8,
        smooth_weights.0[69] as i8,
        smooth_weights.0[70] as i8,
        smooth_weights.0[71] as i8,
        smooth_weights.0[72] as i8,
        smooth_weights.0[73] as i8,
        smooth_weights.0[74] as i8,
        smooth_weights.0[75] as i8,
    );
    let weights_lohi: __m128i = _mm_setr_epi8(
        smooth_weights.0[76] as i8,
        smooth_weights.0[77] as i8,
        smooth_weights.0[78] as i8,
        smooth_weights.0[79] as i8,
        smooth_weights.0[80] as i8,
        smooth_weights.0[81] as i8,
        smooth_weights.0[82] as i8,
        smooth_weights.0[83] as i8,
        smooth_weights.0[84] as i8,
        smooth_weights.0[85] as i8,
        smooth_weights.0[86] as i8,
        smooth_weights.0[87] as i8,
        smooth_weights.0[88] as i8,
        smooth_weights.0[89] as i8,
        smooth_weights.0[90] as i8,
        smooth_weights.0[91] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights_lolo);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lolo));
    let weights3: __m128i = cvtepu8_epi16(weights_lohi);
    let weights4: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lohi));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let scaled_top_right3: __m128i = _mm_mullo_epi16(inverted_weights3, top_right);
    let scaled_top_right4: __m128i = _mm_mullo_epi16(inverted_weights4, top_right);
    let weights_hilo: __m128i = _mm_setr_epi8(
        smooth_weights.0[92] as i8,
        smooth_weights.0[93] as i8,
        smooth_weights.0[94] as i8,
        smooth_weights.0[95] as i8,
        smooth_weights.0[96] as i8,
        smooth_weights.0[97] as i8,
        smooth_weights.0[98] as i8,
        smooth_weights.0[99] as i8,
        smooth_weights.0[100] as i8,
        smooth_weights.0[101] as i8,
        smooth_weights.0[102] as i8,
        smooth_weights.0[103] as i8,
        smooth_weights.0[104] as i8,
        smooth_weights.0[105] as i8,
        smooth_weights.0[106] as i8,
        smooth_weights.0[107] as i8,
    );
    let weights_hihi: __m128i = _mm_setr_epi8(
        smooth_weights.0[108] as i8,
        smooth_weights.0[109] as i8,
        smooth_weights.0[110] as i8,
        smooth_weights.0[111] as i8,
        smooth_weights.0[112] as i8,
        smooth_weights.0[113] as i8,
        smooth_weights.0[114] as i8,
        smooth_weights.0[115] as i8,
        smooth_weights.0[116] as i8,
        smooth_weights.0[117] as i8,
        smooth_weights.0[118] as i8,
        smooth_weights.0[119] as i8,
        smooth_weights.0[120] as i8,
        smooth_weights.0[121] as i8,
        smooth_weights.0[122] as i8,
        smooth_weights.0[123] as i8,
    );
    let weights5: __m128i = cvtepu8_epi16(weights_hilo);
    let weights6: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hilo));
    let weights7: __m128i = cvtepu8_epi16(weights_hihi);
    let weights8: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hihi));
    let inverted_weights5: __m128i = _mm_sub_epi16(scale, weights5);
    let inverted_weights6: __m128i = _mm_sub_epi16(scale, weights6);
    let inverted_weights7: __m128i = _mm_sub_epi16(scale, weights7);
    let inverted_weights8: __m128i = _mm_sub_epi16(scale, weights8);
    let scaled_top_right5: __m128i = _mm_mullo_epi16(inverted_weights5, top_right);
    let scaled_top_right6: __m128i = _mm_mullo_epi16(inverted_weights6, top_right);
    let scaled_top_right7: __m128i = _mm_mullo_epi16(inverted_weights7, top_right);
    let scaled_top_right8: __m128i = _mm_mullo_epi16(inverted_weights8, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left1, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights5,
                weights6,
                scaled_top_right5,
                scaled_top_right6,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights7,
                weights8,
                scaled_top_right7,
                scaled_top_right8,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    let left2: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(8_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left2, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights5,
                weights6,
                scaled_top_right5,
                scaled_top_right6,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights7,
                weights8,
                scaled_top_right7,
                scaled_top_right8,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    let left3: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(16_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left3, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights5,
                weights6,
                scaled_top_right5,
                scaled_top_right6,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights7,
                weights8,
                scaled_top_right7,
                scaled_top_right8,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
    let left4: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(24_isize)));
    for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
        let y_select: __m128i = _mm_set1_epi32(y_mask);
        let left_y: __m128i = _mm_shuffle_epi8(left4, y_select);
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights1,
                weights2,
                scaled_top_right1,
                scaled_top_right2,
                round,
            ),
            |o, v| _op2((dst) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights3,
                weights4,
                scaled_top_right3,
                scaled_top_right4,
                round,
            ),
            |o, v| _op2((dst + 16_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights5,
                weights6,
                scaled_top_right5,
                scaled_top_right6,
                round,
            ),
            |o, v| _op2((dst + 32_isize) + o, v),
        );
        write_smooth_directional_sum16_body(
            (
                left_y,
                left_y,
                weights7,
                weights8,
                scaled_top_right7,
                scaled_top_right8,
                round,
            ),
            |o, v| _op2((dst + 48_isize) + o, v),
        );
        dst = dst + (stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x32_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_64x32_ssse3`.
    aom_smooth_h_predictor_64x32_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn aom_smooth_h_predictor_64x64_ssse3_body(
    stride: isize,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, __m128i),
) {
    let mut dst: isize = 0;
    let top_right: __m128i = _mm_set1_epi16(_op0(63_isize) as i16);
    let weights_lolo: __m128i = _mm_setr_epi8(
        smooth_weights.0[60] as i8,
        smooth_weights.0[61] as i8,
        smooth_weights.0[62] as i8,
        smooth_weights.0[63] as i8,
        smooth_weights.0[64] as i8,
        smooth_weights.0[65] as i8,
        smooth_weights.0[66] as i8,
        smooth_weights.0[67] as i8,
        smooth_weights.0[68] as i8,
        smooth_weights.0[69] as i8,
        smooth_weights.0[70] as i8,
        smooth_weights.0[71] as i8,
        smooth_weights.0[72] as i8,
        smooth_weights.0[73] as i8,
        smooth_weights.0[74] as i8,
        smooth_weights.0[75] as i8,
    );
    let weights_lohi: __m128i = _mm_setr_epi8(
        smooth_weights.0[76] as i8,
        smooth_weights.0[77] as i8,
        smooth_weights.0[78] as i8,
        smooth_weights.0[79] as i8,
        smooth_weights.0[80] as i8,
        smooth_weights.0[81] as i8,
        smooth_weights.0[82] as i8,
        smooth_weights.0[83] as i8,
        smooth_weights.0[84] as i8,
        smooth_weights.0[85] as i8,
        smooth_weights.0[86] as i8,
        smooth_weights.0[87] as i8,
        smooth_weights.0[88] as i8,
        smooth_weights.0[89] as i8,
        smooth_weights.0[90] as i8,
        smooth_weights.0[91] as i8,
    );
    let scale: __m128i = _mm_set1_epi16((1 << SMOOTH_WEIGHT_LOG2_SCALE) as i16);
    let weights1: __m128i = cvtepu8_epi16(weights_lolo);
    let weights2: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lolo));
    let weights3: __m128i = cvtepu8_epi16(weights_lohi);
    let weights4: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_lohi));
    let inverted_weights1: __m128i = _mm_sub_epi16(scale, weights1);
    let inverted_weights2: __m128i = _mm_sub_epi16(scale, weights2);
    let inverted_weights3: __m128i = _mm_sub_epi16(scale, weights3);
    let inverted_weights4: __m128i = _mm_sub_epi16(scale, weights4);
    let scaled_top_right1: __m128i = _mm_mullo_epi16(inverted_weights1, top_right);
    let scaled_top_right2: __m128i = _mm_mullo_epi16(inverted_weights2, top_right);
    let scaled_top_right3: __m128i = _mm_mullo_epi16(inverted_weights3, top_right);
    let scaled_top_right4: __m128i = _mm_mullo_epi16(inverted_weights4, top_right);
    let weights_hilo: __m128i = _mm_setr_epi8(
        smooth_weights.0[92] as i8,
        smooth_weights.0[93] as i8,
        smooth_weights.0[94] as i8,
        smooth_weights.0[95] as i8,
        smooth_weights.0[96] as i8,
        smooth_weights.0[97] as i8,
        smooth_weights.0[98] as i8,
        smooth_weights.0[99] as i8,
        smooth_weights.0[100] as i8,
        smooth_weights.0[101] as i8,
        smooth_weights.0[102] as i8,
        smooth_weights.0[103] as i8,
        smooth_weights.0[104] as i8,
        smooth_weights.0[105] as i8,
        smooth_weights.0[106] as i8,
        smooth_weights.0[107] as i8,
    );
    let weights_hihi: __m128i = _mm_setr_epi8(
        smooth_weights.0[108] as i8,
        smooth_weights.0[109] as i8,
        smooth_weights.0[110] as i8,
        smooth_weights.0[111] as i8,
        smooth_weights.0[112] as i8,
        smooth_weights.0[113] as i8,
        smooth_weights.0[114] as i8,
        smooth_weights.0[115] as i8,
        smooth_weights.0[116] as i8,
        smooth_weights.0[117] as i8,
        smooth_weights.0[118] as i8,
        smooth_weights.0[119] as i8,
        smooth_weights.0[120] as i8,
        smooth_weights.0[121] as i8,
        smooth_weights.0[122] as i8,
        smooth_weights.0[123] as i8,
    );
    let weights5: __m128i = cvtepu8_epi16(weights_hilo);
    let weights6: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hilo));
    let weights7: __m128i = cvtepu8_epi16(weights_hihi);
    let weights8: __m128i = cvtepu8_epi16(_mm_srli_si128::<8>(weights_hihi));
    let inverted_weights5: __m128i = _mm_sub_epi16(scale, weights5);
    let inverted_weights6: __m128i = _mm_sub_epi16(scale, weights6);
    let inverted_weights7: __m128i = _mm_sub_epi16(scale, weights7);
    let inverted_weights8: __m128i = _mm_sub_epi16(scale, weights8);
    let scaled_top_right5: __m128i = _mm_mullo_epi16(inverted_weights5, top_right);
    let scaled_top_right6: __m128i = _mm_mullo_epi16(inverted_weights6, top_right);
    let scaled_top_right7: __m128i = _mm_mullo_epi16(inverted_weights7, top_right);
    let scaled_top_right8: __m128i = _mm_mullo_epi16(inverted_weights8, top_right);
    let round: __m128i = _mm_set1_epi16((1 << (SMOOTH_WEIGHT_LOG2_SCALE - 1)) as i16);
    for left_offset in (0..64).step_by(8) {
        let left: __m128i = cvtepu8_epi16(_mm_cvtsi64_si128(_op1(left_offset as isize)));
        for y_mask in (0x01000100..0x0F0E0F0F).step_by(0x02020202) {
            let y_select: __m128i = _mm_set1_epi32(y_mask);
            let left_y: __m128i = _mm_shuffle_epi8(left, y_select);
            write_smooth_directional_sum16_body(
                (
                    left_y,
                    left_y,
                    weights1,
                    weights2,
                    scaled_top_right1,
                    scaled_top_right2,
                    round,
                ),
                |o, v| _op2((dst) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    left_y,
                    left_y,
                    weights3,
                    weights4,
                    scaled_top_right3,
                    scaled_top_right4,
                    round,
                ),
                |o, v| _op2((dst + 16_isize) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    left_y,
                    left_y,
                    weights5,
                    weights6,
                    scaled_top_right5,
                    scaled_top_right6,
                    round,
                ),
                |o, v| _op2((dst + 32_isize) + o, v),
            );
            write_smooth_directional_sum16_body(
                (
                    left_y,
                    left_y,
                    weights7,
                    weights8,
                    scaled_top_right7,
                    scaled_top_right8,
                    round,
                ),
                |o, v| _op2((dst + 48_isize) + o, v),
            );
            dst = dst + (stride);
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn aom_smooth_h_predictor_64x64_ssse3(
    mut dst: *mut u8,
    stride: isize,
    top_row: *const u8,
    left_column: *const u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dst`, `top_row`, `left_column`) are valid for the region and alignment accessed by `aom_smooth_h_predictor_64x64_ssse3`.
    aom_smooth_h_predictor_64x64_ssse3_body(stride, _rd(top_row), _rdu(left_column), _wru(dst));
}
