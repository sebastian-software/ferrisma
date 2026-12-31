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

// Translated from upstream/aom/aom_dsp/x86/sse_avx2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mavx2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
//
// Translation notes:
// - Every function carries `avx2`, the flag upstream compiles the file with.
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
use crate::simd::aom_dsp__x86__synonyms_avx2::*;
use core::arch::x86_64::*;

#[inline]
#[target_feature(enable = "avx2")]
fn sse_w32_avx2_ref_body(
    sum: &mut __m256i,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize) -> __m256i,
) {
    let v_a0: __m256i = _op0(0_isize);
    let v_b0: __m256i = _op1(0_isize);
    let zero: __m256i = _mm256_setzero_si256();
    let v_a00_w: __m256i = _mm256_unpacklo_epi8(v_a0, zero);
    let v_a01_w: __m256i = _mm256_unpackhi_epi8(v_a0, zero);
    let v_b00_w: __m256i = _mm256_unpacklo_epi8(v_b0, zero);
    let v_b01_w: __m256i = _mm256_unpackhi_epi8(v_b0, zero);
    let v_d00_w: __m256i = _mm256_sub_epi16(v_a00_w, v_b00_w);
    let v_d01_w: __m256i = _mm256_sub_epi16(v_a01_w, v_b01_w);
    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(v_d00_w, v_d00_w));
    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(v_d01_w, v_d01_w));
}

#[inline]
#[target_feature(enable = "avx2")]
fn summary_all_avx2_core(sum_all: __m256i) -> i64 {
    let mut sum: i64 = 0;
    let mut zero: __m256i = _mm256_setzero_si256();
    let sum0_4x64: __m256i = _mm256_unpacklo_epi32(sum_all, zero);
    let sum1_4x64: __m256i = _mm256_unpackhi_epi32(sum_all, zero);
    let sum_4x64: __m256i = _mm256_add_epi64(sum0_4x64, sum1_4x64);
    let sum_2x64: __m128i = _mm_add_epi64(
        _mm256_castsi256_si128(sum_4x64),
        _mm256_extracti128_si256::<1>(sum_4x64),
    );
    let sum_1x64: __m128i = _mm_add_epi64(sum_2x64, _mm_srli_si128::<8>(sum_2x64));
    {
        sum = _mm_cvtsi128_si64(sum_1x64);
    };
    return sum;
}

#[inline]
#[target_feature(enable = "avx2")]
fn summary_32_avx2_core(sum32: __m256i, sum: &mut __m256i) {
    let sum0_4x64: __m256i = _mm256_cvtepu32_epi64(_mm256_castsi256_si128(sum32));
    let sum1_4x64: __m256i = _mm256_cvtepu32_epi64(_mm256_extracti128_si256::<1>(sum32));
    let sum_4x64: __m256i = _mm256_add_epi64(sum0_4x64, sum1_4x64);
    *sum = _mm256_add_epi64(*sum, sum_4x64);
}

#[inline]
#[target_feature(enable = "avx2")]
fn summary_4x64_avx2(sum_4x64: __m256i) -> i64 {
    let mut sum: i64 = 0;
    let sum_2x64: __m128i = _mm_add_epi64(
        _mm256_castsi256_si128(sum_4x64),
        _mm256_extracti128_si256::<1>(sum_4x64),
    );
    let sum_1x64: __m128i = _mm_add_epi64(sum_2x64, _mm_srli_si128::<8>(sum_2x64));
    {
        sum = _mm_cvtsi128_si64(sum_1x64);
    };
    return sum;
}

#[inline]
#[target_feature(enable = "avx2")]
fn sse_w4x4_avx2_ref_body(
    (a_stride, b_stride, sum): (i32, i32, &mut __m256i),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> i32,
) {
    let v_a0: __m128i = _mm_cvtsi32_si128(_op0(0_isize));
    let v_a1: __m128i = _mm_cvtsi32_si128(_op0(a_stride as isize));
    let v_a2: __m128i = _mm_cvtsi32_si128(_op0((a_stride * 2) as isize));
    let v_a3: __m128i = _mm_cvtsi32_si128(_op0((a_stride * 3) as isize));
    let v_b0: __m128i = _mm_cvtsi32_si128(_op1(0_isize));
    let v_b1: __m128i = _mm_cvtsi32_si128(_op1(b_stride as isize));
    let v_b2: __m128i = _mm_cvtsi32_si128(_op1((b_stride * 2) as isize));
    let v_b3: __m128i = _mm_cvtsi32_si128(_op1((b_stride * 3) as isize));
    let v_a0123: __m128i = _mm_unpacklo_epi64(
        _mm_unpacklo_epi32(v_a0, v_a1),
        _mm_unpacklo_epi32(v_a2, v_a3),
    );
    let v_b0123: __m128i = _mm_unpacklo_epi64(
        _mm_unpacklo_epi32(v_b0, v_b1),
        _mm_unpacklo_epi32(v_b2, v_b3),
    );
    let v_a_w: __m256i = _mm256_cvtepu8_epi16(v_a0123);
    let v_b_w: __m256i = _mm256_cvtepu8_epi16(v_b0123);
    let v_d_w: __m256i = _mm256_sub_epi16(v_a_w, v_b_w);
    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "avx2")]
fn sse_w8x2_avx2_ref_body(
    (a_stride, b_stride, sum): (i32, i32, &mut __m256i),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> i64,
) {
    let v_a0: __m128i = _mm_cvtsi64_si128(_op0(0_isize));
    let v_a1: __m128i = _mm_cvtsi64_si128(_op0(a_stride as isize));
    let v_b0: __m128i = _mm_cvtsi64_si128(_op1(0_isize));
    let v_b1: __m128i = _mm_cvtsi64_si128(_op1(b_stride as isize));
    let v_a_w: __m256i = _mm256_cvtepu8_epi16(_mm_unpacklo_epi64(v_a0, v_a1));
    let v_b_w: __m256i = _mm256_cvtepu8_epi16(_mm_unpacklo_epi64(v_b0, v_b1));
    let v_d_w: __m256i = _mm256_sub_epi16(v_a_w, v_b_w);
    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_sse_avx2_body<
    _F0: Fn(usize, isize) -> i32,
    _F1: Fn(usize, isize) -> i64,
    _F2: Fn(usize, isize) -> __m128i,
    _F3: Fn(usize, isize) -> __m256i,
>(
    (_op0, _op2, _op4, height): (_F0, _F1, _F2, i32),
    (_op6, a_stride, b_stride, width): (_F3, i32, i32, i32),
) -> i64 {
    let mut a: isize = 0;
    let mut b: isize = 0;
    let mut y: i32 = 0;
    let mut sse: i64 = 0;
    let mut sum: __m256i = _mm256_setzero_si256();
    let mut zero: __m256i = _mm256_setzero_si256();
    match width {
        4 => {
            loop {
                sse_w4x4_avx2_ref_body(
                    (a_stride, b_stride, &mut sum),
                    |o| _op0(0, (a) + o),
                    |o| _op0(1, (b) + o),
                );
                a = a + ((a_stride << 2) as isize);
                b = b + ((b_stride << 2) as isize);
                y += 4;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        8 => {
            loop {
                sse_w8x2_avx2_ref_body(
                    (a_stride, b_stride, &mut sum),
                    |o| _op2(0, (a) + o),
                    |o| _op2(1, (b) + o),
                );
                a = a + ((a_stride << 1) as isize);
                b = b + ((b_stride << 1) as isize);
                y += 2;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        16 => {
            loop {
                let v_a0: __m128i = _op4(0, a);
                let v_a1: __m128i = _op4(0, a + (a_stride as isize));
                let v_b0: __m128i = _op4(1, b);
                let v_b1: __m128i = _op4(1, b + (b_stride as isize));
                let v_a: __m256i =
                    _mm256_insertf128_si256::<0x01>(_mm256_castsi128_si256(v_a0), v_a1);
                let v_b: __m256i =
                    _mm256_insertf128_si256::<0x01>(_mm256_castsi128_si256(v_b0), v_b1);
                let v_al: __m256i = _mm256_unpacklo_epi8(v_a, zero);
                let v_au: __m256i = _mm256_unpackhi_epi8(v_a, zero);
                let v_bl: __m256i = _mm256_unpacklo_epi8(v_b, zero);
                let v_bu: __m256i = _mm256_unpackhi_epi8(v_b, zero);
                let v_asub: __m256i = _mm256_sub_epi16(v_al, v_bl);
                let v_bsub: __m256i = _mm256_sub_epi16(v_au, v_bu);
                let temp: __m256i = _mm256_add_epi32(
                    _mm256_madd_epi16(v_asub, v_asub),
                    _mm256_madd_epi16(v_bsub, v_bsub),
                );
                sum = _mm256_add_epi32(sum, temp);
                a = a + ((a_stride << 1) as isize);
                b = b + ((b_stride << 1) as isize);
                y += 2;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        32 => {
            loop {
                sse_w32_avx2_ref_body(&mut sum, |o| _op6(0, (a) + o), |o| _op6(1, (b) + o));
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        64 => {
            loop {
                sse_w32_avx2_ref_body(&mut sum, |o| _op6(0, (a) + o), |o| _op6(1, (b) + o));
                sse_w32_avx2_ref_body(
                    &mut sum,
                    |o| _op6(0, (a + 32_isize) + o),
                    |o| _op6(1, (b + 32_isize) + o),
                );
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        128 => {
            loop {
                sse_w32_avx2_ref_body(&mut sum, |o| _op6(0, (a) + o), |o| _op6(1, (b) + o));
                sse_w32_avx2_ref_body(
                    &mut sum,
                    |o| _op6(0, (a + 32_isize) + o),
                    |o| _op6(1, (b + 32_isize) + o),
                );
                sse_w32_avx2_ref_body(
                    &mut sum,
                    |o| _op6(0, (a + 64_isize) + o),
                    |o| _op6(1, (b + 64_isize) + o),
                );
                sse_w32_avx2_ref_body(
                    &mut sum,
                    |o| _op6(0, (a + 96_isize) + o),
                    |o| _op6(1, (b + 96_isize) + o),
                );
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        _ => {
            if width & 0x07 == 0 {
                loop {
                    let mut i: i32 = 0;
                    loop {
                        sse_w8x2_avx2_ref_body(
                            (a_stride, b_stride, &mut sum),
                            |o| _op2(0, (a + (i as isize)) + o),
                            |o| _op2(1, (b + (i as isize)) + o),
                        );
                        i += 8;
                        if !(i < width) {
                            break;
                        }
                    }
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
                        sse_w8x2_avx2_ref_body(
                            (a_stride, b_stride, &mut sum),
                            |o| _op2(0, (a + (i as isize)) + o),
                            |o| _op2(1, (b + (i as isize)) + o),
                        );
                        let mut a2: isize = a + (i as isize) + ((a_stride << 1) as isize);
                        let mut b2: isize = b + (i as isize) + ((b_stride << 1) as isize);
                        sse_w8x2_avx2_ref_body(
                            (a_stride, b_stride, &mut sum),
                            |o| _op2(0, (a2) + o),
                            |o| _op2(1, (b2) + o),
                        );
                        i += 8;
                        if !(i + 4 < width) {
                            break;
                        }
                    }
                    sse_w4x4_avx2_ref_body(
                        (a_stride, b_stride, &mut sum),
                        |o| _op0(0, (a + (i as isize)) + o),
                        |o| _op0(1, (b + (i as isize)) + o),
                    );
                    a = a + ((a_stride << 2) as isize);
                    b = b + ((b_stride << 2) as isize);
                    y += 4;
                    if !(y < height) {
                        break;
                    }
                }
            }
            sse = summary_all_avx2_core(sum);
        }
    }
    return sse;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_sse_avx2(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`a`, `b`) are valid for the region and alignment accessed by `aom_sse_avx2`.
    return aom_sse_avx2_body(
        (_rdu_n([a, b]), _rdu_n([a, b]), _rdu_n([a, b]), height),
        (_rdu_n([a, b]), a_stride, b_stride, width),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_sse_w16_avx2_ref_body(
    sum: &mut __m256i,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize) -> __m256i,
) {
    let v_a_w: __m256i = _op0(0_isize);
    let v_b_w: __m256i = _op1(0_isize);
    let v_d_w: __m256i = _mm256_sub_epi16(v_a_w, v_b_w);
    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_sse_w4x4_avx2_ref_body(
    (sum, a_stride, b_stride): (&mut __m256i, i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> i64,
) {
    let v_a0: __m128i = _mm_cvtsi64_si128(_op0(0_isize));
    let v_a1: __m128i = _mm_cvtsi64_si128(_op0(a_stride as isize));
    let v_a2: __m128i = _mm_cvtsi64_si128(_op0((a_stride * 2) as isize));
    let v_a3: __m128i = _mm_cvtsi64_si128(_op0((a_stride * 3) as isize));
    let v_b0: __m128i = _mm_cvtsi64_si128(_op1(0_isize));
    let v_b1: __m128i = _mm_cvtsi64_si128(_op1(b_stride as isize));
    let v_b2: __m128i = _mm_cvtsi64_si128(_op1((b_stride * 2) as isize));
    let v_b3: __m128i = _mm_cvtsi64_si128(_op1((b_stride * 3) as isize));
    let v_a_w: __m256i = yy_set_m128i(
        _mm_unpacklo_epi64(v_a0, v_a1),
        _mm_unpacklo_epi64(v_a2, v_a3),
    );
    let v_b_w: __m256i = yy_set_m128i(
        _mm_unpacklo_epi64(v_b0, v_b1),
        _mm_unpacklo_epi64(v_b2, v_b3),
    );
    let v_d_w: __m256i = _mm256_sub_epi16(v_a_w, v_b_w);
    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "avx2")]
fn highbd_sse_w8x2_avx2_ref_body(
    (sum, a_stride, b_stride): (&mut __m256i, i32, i32),
    _op0: impl Fn(isize, isize) -> __m256i,
    _op1: impl Fn(isize, isize) -> __m256i,
) {
    let v_a_w: __m256i = _op0(a_stride as isize, 0_isize);
    let v_b_w: __m256i = _op1(b_stride as isize, 0_isize);
    let v_d_w: __m256i = _mm256_sub_epi16(v_a_w, v_b_w);
    *sum = _mm256_add_epi32(*sum, _mm256_madd_epi16(v_d_w, v_d_w));
}

#[inline]
#[target_feature(enable = "avx2")]
fn aom_highbd_sse_avx2_body<_F0: Fn(usize, isize) -> i64, _F1: Fn(usize, isize) -> __m256i>(
    (_op0, height): (_F0, i32),
    (_op4, width): (_F1, i32),
    (a_stride, b_stride): (i32, i32),
    _op2: impl Fn(usize, isize, isize) -> __m256i,
) -> i64 {
    let mut y: i32 = 0;
    let mut sse: i64 = 0;
    let mut a: isize = 0_isize;
    let mut b: isize = 0_isize;
    let mut sum: __m256i = _mm256_setzero_si256();
    match width {
        4 => {
            loop {
                highbd_sse_w4x4_avx2_ref_body(
                    (&mut sum, a_stride, b_stride),
                    |o| _op0(0, (a) + o),
                    |o| _op0(1, (b) + o),
                );
                a = a + ((a_stride << 2) as isize);
                b = b + ((b_stride << 2) as isize);
                y += 4;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        8 => {
            loop {
                highbd_sse_w8x2_avx2_ref_body(
                    (&mut sum, a_stride, b_stride),
                    |o0, o1| _op2(0, (a) + o0, (a) + o1),
                    |o0, o1| _op2(1, (b) + o0, (b) + o1),
                );
                a = a + ((a_stride << 1) as isize);
                b = b + ((b_stride << 1) as isize);
                y += 2;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        16 => {
            loop {
                highbd_sse_w16_avx2_ref_body(&mut sum, |o| _op4(0, (a) + o), |o| _op4(1, (b) + o));
                a = a + (a_stride as isize);
                b = b + (b_stride as isize);
                y += 1;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_all_avx2_core(sum);
        }
        32 => {
            loop {
                let mut l: i32 = 0;
                let mut sum32: __m256i = _mm256_setzero_si256();
                loop {
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a) + o),
                        |o| _op4(1, (b) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + 16_isize) + o),
                        |o| _op4(1, (b + 16_isize) + o),
                    );
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    l += 1;
                    if !(l < 64 && l < height - y) {
                        break;
                    }
                }
                summary_32_avx2_core(sum32, &mut sum);
                y += 64;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_4x64_avx2(sum);
        }
        64 => {
            loop {
                let mut l: i32 = 0;
                let mut sum32: __m256i = _mm256_setzero_si256();
                loop {
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a) + o),
                        |o| _op4(1, (b) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 1) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 1) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 2) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 2) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 3) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 3) as isize)) + o),
                    );
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    l += 1;
                    if !(l < 32 && l < height - y) {
                        break;
                    }
                }
                summary_32_avx2_core(sum32, &mut sum);
                y += 32;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_4x64_avx2(sum);
        }
        128 => {
            loop {
                let mut l: i32 = 0;
                let mut sum32: __m256i = _mm256_setzero_si256();
                loop {
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a) + o),
                        |o| _op4(1, (b) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 1) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 1) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 2) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 2) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 3) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 3) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 4) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 4) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 5) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 5) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 6) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 6) as isize)) + o),
                    );
                    highbd_sse_w16_avx2_ref_body(
                        &mut sum32,
                        |o| _op4(0, (a + ((16 * 7) as isize)) + o),
                        |o| _op4(1, (b + ((16 * 7) as isize)) + o),
                    );
                    a = a + (a_stride as isize);
                    b = b + (b_stride as isize);
                    l += 1;
                    if !(l < 16 && l < height - y) {
                        break;
                    }
                }
                summary_32_avx2_core(sum32, &mut sum);
                y += 16;
                if !(y < height) {
                    break;
                }
            }
            sse = summary_4x64_avx2(sum);
        }
        _ => {
            if width & 0x7 != 0 {
                loop {
                    let mut i: i32 = 0;
                    let mut sum32: __m256i = _mm256_setzero_si256();
                    loop {
                        highbd_sse_w8x2_avx2_ref_body(
                            (&mut sum32, a_stride, b_stride),
                            |o0, o1| _op2(0, (a + (i as isize)) + o0, (a + (i as isize)) + o1),
                            |o0, o1| _op2(1, (b + (i as isize)) + o0, (b + (i as isize)) + o1),
                        );
                        let mut a2: isize = a + (i as isize) + ((a_stride << 1) as isize);
                        let mut b2: isize = b + (i as isize) + ((b_stride << 1) as isize);
                        highbd_sse_w8x2_avx2_ref_body(
                            (&mut sum32, a_stride, b_stride),
                            |o0, o1| _op2(0, (a2) + o0, (a2) + o1),
                            |o0, o1| _op2(1, (b2) + o0, (b2) + o1),
                        );
                        i += 8;
                        if !(i + 4 < width) {
                            break;
                        }
                    }
                    highbd_sse_w4x4_avx2_ref_body(
                        (&mut sum32, a_stride, b_stride),
                        |o| _op0(0, (a + (i as isize)) + o),
                        |o| _op0(1, (b + (i as isize)) + o),
                    );
                    summary_32_avx2_core(sum32, &mut sum);
                    a = a + ((a_stride << 2) as isize);
                    b = b + ((b_stride << 2) as isize);
                    y += 4;
                    if !(y < height) {
                        break;
                    }
                }
            } else {
                loop {
                    let mut l: i32 = 0;
                    let mut sum32: __m256i = _mm256_setzero_si256();
                    loop {
                        let mut i: i32 = 0;
                        loop {
                            highbd_sse_w8x2_avx2_ref_body(
                                (&mut sum32, a_stride, b_stride),
                                |o0, o1| _op2(0, (a + (i as isize)) + o0, (a + (i as isize)) + o1),
                                |o0, o1| _op2(1, (b + (i as isize)) + o0, (b + (i as isize)) + o1),
                            );
                            i += 8;
                            if !(i < width) {
                                break;
                            }
                        }
                        a = a + ((a_stride << 1) as isize);
                        b = b + ((b_stride << 1) as isize);
                        l += 2;
                        if !(l < 8 && l < height - y) {
                            break;
                        }
                    }
                    summary_32_avx2_core(sum32, &mut sum);
                    y += 8;
                    if !(y < height) {
                        break;
                    }
                }
            }
            sse = summary_4x64_avx2(sum);
        }
    }
    return sse;
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn aom_highbd_sse_avx2(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`a8`, `b8`) are valid for the region and alignment accessed by `aom_highbd_sse_avx2`.
    let _b_2 = ((a8 as usize) << 1) as *mut u16;
    let _b_3 = ((b8 as usize) << 1) as *mut u16;
    return aom_highbd_sse_avx2_body(
        (_rdu_n([_b_2.cast_const(), _b_3.cast_const()]), height),
        (_rdu_n([_b_2.cast_const(), _b_3.cast_const()]), width),
        (a_stride, b_stride),
        |i: usize, o0, o1| unsafe {
            yy_loadu2_128(
                [_b_2, _b_3][i].offset(o0) as *const _,
                [_b_2, _b_3][i].offset(o1) as *const _,
            )
        },
    );
}

// CONFIG_AV1_HIGHBITDEPTH
