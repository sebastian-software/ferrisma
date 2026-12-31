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

// Translated from upstream/aom/aom_dsp/x86/sse_sse4.c (ADR 0056, ADR 0058).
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

#[inline]
#[target_feature(enable = "sse4.1")]
fn summary_all_sse4_core(sum_all: __m128i) -> i64 {
    let mut sum: i64 = 0;
    let sum0: __m128i = _mm_cvtepu32_epi64(sum_all);
    let sum1: __m128i = _mm_cvtepu32_epi64(_mm_srli_si128::<8>(sum_all));
    let sum_2x64: __m128i = _mm_add_epi64(sum0, sum1);
    let sum_1x64: __m128i = _mm_add_epi64(sum_2x64, _mm_srli_si128::<8>(sum_2x64));
    {
        sum = _mm_cvtsi128_si64(sum_1x64);
    };
    return sum;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn summary_32_sse4_core(sum32: __m128i, sum64: &mut __m128i) {
    let sum0: __m128i = _mm_cvtepu32_epi64(sum32);
    let sum1: __m128i = _mm_cvtepu32_epi64(_mm_srli_si128::<8>(sum32));
    *sum64 = _mm_add_epi64(sum0, *sum64);
    *sum64 = _mm_add_epi64(sum1, *sum64);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn sse_w16_sse4_1_ref_body(
    sum: &mut __m128i,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
) {
    let v_a0: __m128i = _op0(0_isize);
    let v_b0: __m128i = _op1(0_isize);
    let v_a00_w: __m128i = _mm_cvtepu8_epi16(v_a0);
    let v_a01_w: __m128i = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(v_a0));
    let v_b00_w: __m128i = _mm_cvtepu8_epi16(v_b0);
    let v_b01_w: __m128i = _mm_cvtepu8_epi16(_mm_srli_si128::<8>(v_b0));
    let v_d00_w: __m128i = _mm_sub_epi16(v_a00_w, v_b00_w);
    let v_d01_w: __m128i = _mm_sub_epi16(v_a01_w, v_b01_w);
    *sum = _mm_add_epi32(*sum, _mm_madd_epi16(v_d00_w, v_d00_w));
    *sum = _mm_add_epi32(*sum, _mm_madd_epi16(v_d01_w, v_d01_w));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn sse4x2_sse4_1_ref_body(
    (a_stride, b_stride, sum): (i32, i32, &mut __m128i),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> i32,
) {
    let v_a0: __m128i = _mm_cvtsi32_si128(_op0(0_isize));
    let v_a1: __m128i = _mm_cvtsi32_si128(_op0(a_stride as isize));
    let v_b0: __m128i = _mm_cvtsi32_si128(_op1(0_isize));
    let v_b1: __m128i = _mm_cvtsi32_si128(_op1(b_stride as isize));
    let v_a_w: __m128i = _mm_cvtepu8_epi16(_mm_unpacklo_epi32(v_a0, v_a1));
    let v_b_w: __m128i = _mm_cvtepu8_epi16(_mm_unpacklo_epi32(v_b0, v_b1));
    let v_d_w: __m128i = _mm_sub_epi16(v_a_w, v_b_w);
    *sum = _mm_add_epi32(*sum, _mm_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn sse8_sse4_1_ref_body(
    sum: &mut __m128i,
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> i64,
) {
    let v_a0: __m128i = _mm_cvtsi64_si128(_op0(0_isize));
    let v_b0: __m128i = _mm_cvtsi64_si128(_op1(0_isize));
    let v_a_w: __m128i = _mm_cvtepu8_epi16(v_a0);
    let v_b_w: __m128i = _mm_cvtepu8_epi16(v_b0);
    let v_d_w: __m128i = _mm_sub_epi16(v_a_w, v_b_w);
    *sum = _mm_add_epi32(*sum, _mm_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn aom_sse_sse4_1_body<
    _F0: Fn(usize, isize) -> i32,
    _F1: Fn(usize, isize) -> i64,
    _F2: Fn(usize, isize) -> __m128i,
>(
    (_op0, _op2, _op4, height): (_F0, _F1, _F2, i32),
    (a_stride, b_stride, width): (i32, i32, i32),
) -> i64 {
    let mut a: isize = 0;
    let mut b: isize = 0;
    let mut y: i32 = 0;
    let mut sse: i64 = 0;
    let mut sum: __m128i = _mm_setzero_si128();
    match width {
        4 => {
            loop {
                sse4x2_sse4_1_ref_body(
                    (a_stride, b_stride, &mut sum),
                    |o| _op0(0, (a) + o),
                    |o| _op0(1, (b) + o),
                );
                a = a + ((a_stride << 1) as isize);
                b = b + ((b_stride << 1) as isize);
                y += 2;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        8 => {
            loop {
                sse8_sse4_1_ref_body(&mut sum, |o| _op2(0, (a) + o), |o| _op2(1, (b) + o));
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        16 => {
            loop {
                sse_w16_sse4_1_ref_body(&mut sum, |o| _op4(0, (a) + o), |o| _op4(1, (b) + o));
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        32 => {
            loop {
                sse_w16_sse4_1_ref_body(&mut sum, |o| _op4(0, (a) + o), |o| _op4(1, (b) + o));
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + 16_isize) + o),
                    |o| _op4(1, (b + 16_isize) + o),
                );
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        64 => {
            loop {
                sse_w16_sse4_1_ref_body(&mut sum, |o| _op4(0, (a) + o), |o| _op4(1, (b) + o));
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 1) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 1) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 2) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 2) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 3) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 3) as isize)) + o),
                );
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        128 => {
            loop {
                sse_w16_sse4_1_ref_body(&mut sum, |o| _op4(0, (a) + o), |o| _op4(1, (b) + o));
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 1) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 1) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 2) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 2) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 3) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 3) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 4) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 4) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 5) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 5) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 6) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 6) as isize)) + o),
                );
                sse_w16_sse4_1_ref_body(
                    &mut sum,
                    |o| _op4(0, (a + ((16 * 7) as isize)) + o),
                    |o| _op4(1, (b + ((16 * 7) as isize)) + o),
                );
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        _ => {
            if width & 0x07 != 0 {
                loop {
                    let mut i: i32 = 0;
                    loop {
                        sse8_sse4_1_ref_body(
                            &mut sum,
                            |o| _op2(0, (a + (i as isize)) + o),
                            |o| _op2(1, (b + (i as isize)) + o),
                        );
                        sse8_sse4_1_ref_body(
                            &mut sum,
                            |o| _op2(0, (a + (i as isize) + (a_stride as isize)) + o),
                            |o| _op2(1, (b + (i as isize) + (b_stride as isize)) + o),
                        );
                        i += 8;
                        if !(i + 4 < width) {
                            break;
                        }
                    }
                    sse4x2_sse4_1_ref_body(
                        (a_stride, b_stride, &mut sum),
                        |o| _op0(0, (a + (i as isize)) + o),
                        |o| _op0(1, (b + (i as isize)) + o),
                    );
                    a = a + ((a_stride << 1) as isize);
                    b = b + ((b_stride << 1) as isize);
                    y += 2;
                    if !(y < height) {
                        break;
                    }
                }
            } else {
                loop {
                    let mut i: i32 = 0;
                    loop {
                        sse8_sse4_1_ref_body(
                            &mut sum,
                            |o| _op2(0, (a + (i as isize)) + o),
                            |o| _op2(1, (b + (i as isize)) + o),
                        );
                        i += 8;
                        if !(i < width) {
                            break;
                        }
                    }
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    y += 1;
                    if !(y < height) {
                        break;
                    }
                }
            }
            sse = summary_all_sse4_core(sum);
        }
    }
    return sse;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn aom_sse_sse4_1(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`a`, `b`) are valid for the region and alignment accessed by `aom_sse_sse4_1`.
    return aom_sse_sse4_1_body(
        (_rdu_n([a, b]), _rdu_n([a, b]), _rdu_n([a, b]), height),
        (a_stride, b_stride, width),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_sse_w4x2_sse4_1_ref_body(
    (sum, a_stride, b_stride): (&mut __m128i, i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> i64,
) {
    let v_a0: __m128i = _mm_cvtsi64_si128(_op0(0_isize));
    let v_a1: __m128i = _mm_cvtsi64_si128(_op0(a_stride as isize));
    let v_b0: __m128i = _mm_cvtsi64_si128(_op1(0_isize));
    let v_b1: __m128i = _mm_cvtsi64_si128(_op1(b_stride as isize));
    let v_a_w: __m128i = _mm_unpacklo_epi64(v_a0, v_a1);
    let v_b_w: __m128i = _mm_unpacklo_epi64(v_b0, v_b1);
    let v_d_w: __m128i = _mm_sub_epi16(v_a_w, v_b_w);
    *sum = _mm_add_epi32(*sum, _mm_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_sse_w8_sse4_1_ref_body(
    sum: &mut __m128i,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
) {
    let v_a_w: __m128i = _op0(0_isize);
    let v_b_w: __m128i = _op1(0_isize);
    let v_d_w: __m128i = _mm_sub_epi16(v_a_w, v_b_w);
    *sum = _mm_add_epi32(*sum, _mm_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn aom_highbd_sse_sse4_1_body<_F0: Fn(usize, isize) -> i64, _F1: Fn(usize, isize) -> __m128i>(
    (_op0, height): (_F0, i32),
    (_op2, width): (_F1, i32),
    (a_stride, b_stride): (i32, i32),
) -> i64 {
    let mut y: i32 = 0;
    let mut sse: i64 = 0;
    let mut a: isize = 0_isize;
    let mut b: isize = 0_isize;
    let mut sum: __m128i = _mm_setzero_si128();
    match width {
        4 => {
            loop {
                highbd_sse_w4x2_sse4_1_ref_body(
                    (&mut sum, a_stride, b_stride),
                    |o| _op0(0, (a) + o),
                    |o| _op0(1, (b) + o),
                );
                a = a + ((a_stride << 1) as isize);
                b = b + ((b_stride << 1) as isize);
                y += 2;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        8 => {
            loop {
                highbd_sse_w8_sse4_1_ref_body(&mut sum, |o| _op2(0, (a) + o), |o| _op2(1, (b) + o));
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_sse4_core(sum);
        }
        16 => {
            loop {
                let mut l: i32 = 0;
                let mut sum32: __m128i = _mm_setzero_si128();
                loop {
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a) + o),
                        |o| _op2(1, (b) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + 8_isize) + o),
                        |o| _op2(1, (b + 8_isize) + o),
                    );
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    l += 1;
                    if !(l < 64 && l < height - y) {
                        break;
                    }
                }
                summary_32_sse4_core(sum32, &mut sum);
                y += 64;
                if !(y < height) {
                    break;
                }
            }
            {
                sse = _mm_cvtsi128_si64(_mm_add_epi64(sum, _mm_srli_si128::<8>(sum)));
            };
        }
        32 => {
            loop {
                let mut l: i32 = 0;
                let mut sum32: __m128i = _mm_setzero_si128();
                loop {
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a) + o),
                        |o| _op2(1, (b) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 1) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 1) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 2) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 2) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 3) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 3) as isize)) + o),
                    );
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    l += 1;
                    if !(l < 32 && l < height - y) {
                        break;
                    }
                }
                summary_32_sse4_core(sum32, &mut sum);
                y += 32;
                if !(y < height) {
                    break;
                }
            }
            {
                sse = _mm_cvtsi128_si64(_mm_add_epi64(sum, _mm_srli_si128::<8>(sum)));
            };
        }
        64 => {
            loop {
                let mut l: i32 = 0;
                let mut sum32: __m128i = _mm_setzero_si128();
                loop {
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a) + o),
                        |o| _op2(1, (b) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 1) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 1) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 2) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 2) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 3) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 3) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 4) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 4) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 5) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 5) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 6) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 6) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 7) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 7) as isize)) + o),
                    );
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    l += 1;
                    if !(l < 16 && l < height - y) {
                        break;
                    }
                }
                summary_32_sse4_core(sum32, &mut sum);
                y += 16;
                if !(y < height) {
                    break;
                }
            }
            {
                sse = _mm_cvtsi128_si64(_mm_add_epi64(sum, _mm_srli_si128::<8>(sum)));
            };
        }
        128 => {
            loop {
                let mut l: i32 = 0;
                let mut sum32: __m128i = _mm_setzero_si128();
                loop {
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a) + o),
                        |o| _op2(1, (b) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 1) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 1) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 2) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 2) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 3) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 3) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 4) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 4) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 5) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 5) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 6) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 6) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 7) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 7) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 8) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 8) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 9) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 9) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 10) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 10) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 11) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 11) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 12) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 12) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 13) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 13) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 14) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 14) as isize)) + o),
                    );
                    highbd_sse_w8_sse4_1_ref_body(
                        &mut sum32,
                        |o| _op2(0, (a + ((8 * 15) as isize)) + o),
                        |o| _op2(1, (b + ((8 * 15) as isize)) + o),
                    );
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    l += 1;
                    if !(l < 8 && l < height - y) {
                        break;
                    }
                }
                summary_32_sse4_core(sum32, &mut sum);
                y += 8;
                if !(y < height) {
                    break;
                }
            }
            {
                sse = _mm_cvtsi128_si64(_mm_add_epi64(sum, _mm_srli_si128::<8>(sum)));
            };
        }
        _ => {
            if width & 0x7 != 0 {
                loop {
                    let mut sum32: __m128i = _mm_setzero_si128();
                    let mut i: i32 = 0;
                    loop {
                        highbd_sse_w8_sse4_1_ref_body(
                            &mut sum32,
                            |o| _op2(0, (a + (i as isize)) + o),
                            |o| _op2(1, (b + (i as isize)) + o),
                        );
                        highbd_sse_w8_sse4_1_ref_body(
                            &mut sum32,
                            |o| _op2(0, (a + (i as isize) + (a_stride as isize)) + o),
                            |o| _op2(1, (b + (i as isize) + (b_stride as isize)) + o),
                        );
                        i += 8;
                        if !(i + 4 < width) {
                            break;
                        }
                    }
                    highbd_sse_w4x2_sse4_1_ref_body(
                        (&mut sum32, a_stride, b_stride),
                        |o| _op0(0, (a + (i as isize)) + o),
                        |o| _op0(1, (b + (i as isize)) + o),
                    );
                    a = a + ((a_stride << 1) as isize);
                    b = b + ((b_stride << 1) as isize);
                    y += 2;
                    summary_32_sse4_core(sum32, &mut sum);
                    if !(y < height) {
                        break;
                    }
                }
            } else {
                loop {
                    let mut l: i32 = 0;
                    let mut sum32: __m128i = _mm_setzero_si128();
                    loop {
                        let mut i: i32 = 0;
                        loop {
                            highbd_sse_w8_sse4_1_ref_body(
                                &mut sum32,
                                |o| _op2(0, (a + (i as isize)) + o),
                                |o| _op2(1, (b + (i as isize)) + o),
                            );
                            i += 8;
                            if !(i < width) {
                                break;
                            }
                        }
                        a = a + (a_stride as isize);
                        b = b + (b_stride as isize);
                        l += 1;
                        if !(l < 8 && l < height - y) {
                            break;
                        }
                    }
                    summary_32_sse4_core(sum32, &mut sum);
                    y += 8;
                    if !(y < height) {
                        break;
                    }
                }
            }
            {
                sse = _mm_cvtsi128_si64(_mm_add_epi64(sum, _mm_srli_si128::<8>(sum)));
            };
        }
    }
    return sse;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn aom_highbd_sse_sse4_1(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`a8`, `b8`) are valid for the region and alignment accessed by `aom_highbd_sse_sse4_1`.
    let _b_2 = ((a8 as usize) << 1) as *mut u16;
    let _b_3 = ((b8 as usize) << 1) as *mut u16;
    return aom_highbd_sse_sse4_1_body(
        (_rdu_n([_b_2.cast_const(), _b_3.cast_const()]), height),
        (_rdu_n([_b_2.cast_const(), _b_3.cast_const()]), width),
        (a_stride, b_stride),
    );
}

// CONFIG_AV1_HIGHBITDEPTH
