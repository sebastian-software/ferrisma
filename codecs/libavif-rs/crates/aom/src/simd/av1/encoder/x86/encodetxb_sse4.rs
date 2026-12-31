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

// Translated from upstream/aom/av1/encoder/x86/encodetxb_sse4.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse41. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `sse4.1`, the flag upstream compiles the file with.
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
use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

// From av1/common/enums.h.
const TX_PAD_HOR: i32 = 4;
const TX_PAD_BOTTOM: i32 = 4;

// SSE2
// SSE4.1
#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_txb_init_levels_sse4_1_body<
    _F0: Fn(isize) -> u8,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize, __m128i),
    _F3: Fn(isize, i32),
    _F4: Fn(isize) -> __m128i,
>(
    (_op0, _op1, _op3): (_F0, _F1, _F2),
    (_op4, _op2, height, width): (_F3, _F4, i32, i32),
) {
    let stride: i32 = height + TX_PAD_HOR;
    let zeros: __m128i = _mm_setzero_si128();
    let bottom_len: i32 = (core::mem::size_of::<u8>() * (TX_PAD_BOTTOM * stride) as usize) as i32;
    let mut bottom_buf: isize = (stride * width) as isize;
    let mut bottom_buf_end: isize = bottom_buf + (bottom_len as isize);
    loop {
        _op1(bottom_buf, zeros);
        bottom_buf = bottom_buf + 16_isize;
        if !(bottom_buf < bottom_buf_end) {
            break;
        }
    }
    let mut i: i32 = 0;
    let mut ls: isize = 0_isize;
    let mut cf: isize = 0_isize;
    if height == 4 {
        loop {
            let coeffA: __m128i = _op2(cf);
            let coeffB: __m128i = _op2(cf + 4_isize);
            let coeffAB: __m128i = _mm_packs_epi32(coeffA, coeffB);
            let absAB: __m128i = _mm_abs_epi16(coeffAB);
            let absAB8: __m128i = _mm_packs_epi16(absAB, zeros);
            let lsAB: __m128i = _mm_unpacklo_epi32(absAB8, zeros);
            _op3(ls, lsAB);
            ls = ls + ((stride << 1) as isize);
            cf = cf + ((height << 1) as isize);
            i += 2;
            if !(i < width) {
                break;
            }
        }
    } else if height == 8 {
        loop {
            let coeffA: __m128i = _op2(cf);
            let coeffB: __m128i = _op2(cf + 4_isize);
            let coeffAB: __m128i = _mm_packs_epi32(coeffA, coeffB);
            let absAB: __m128i = _mm_abs_epi16(coeffAB);
            let absAB8: __m128i = _mm_packs_epi16(absAB, zeros);
            _op3(ls, absAB8);
            ls = ls + (stride as isize);
            cf = cf + (height as isize);
            i += 1;
            if !(i < width) {
                break;
            }
        }
    } else {
        loop {
            let mut j: i32 = 0;
            loop {
                let coeffA: __m128i = _op2(cf);
                let coeffB: __m128i = _op2(cf + 4_isize);
                let coeffC: __m128i = _op2(cf + 8_isize);
                let coeffD: __m128i = _op2(cf + 12_isize);
                let coeffAB: __m128i = _mm_packs_epi32(coeffA, coeffB);
                let coeffCD: __m128i = _mm_packs_epi32(coeffC, coeffD);
                let absAB: __m128i = _mm_abs_epi16(coeffAB);
                let absCD: __m128i = _mm_abs_epi16(coeffCD);
                let absABCD: __m128i = _mm_packs_epi16(absAB, absCD);
                _op3(ls + (j as isize), absABCD);
                j += 16;
                cf = cf + 16_isize;
                if !(j < height) {
                    break;
                }
            }
            _op4(ls + (height as isize), 0);
            ls = ls + (stride as isize);
            i += 1;
            if !(i < width) {
                break;
            }
        }
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_txb_init_levels_sse4_1(
    coeff: *const i32,
    width: i32,
    height: i32,
    levels: *mut u8,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`coeff`, `levels`) are valid for the region and alignment accessed by `av1_txb_init_levels_sse4_1`.
    av1_txb_init_levels_sse4_1_body(
        (_rd(levels.cast_const()), _wru(levels), _wru(levels)),
        (_wru(levels), _rdu(coeff), height, width),
    );
}
