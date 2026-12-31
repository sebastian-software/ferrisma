/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated from upstream/aom/aom_dsp/x86/highbd_variance_sse2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// Only the functions of this file that call no NASM kernel are translated:
// aom_mse_wxh_16bit_highbd_sse2 and its helpers. The block variances and MSEs call
// aom_highbd_calc{8x8,16x16}var_sse2 of highbd_variance_impl_sse2.asm and stay on `_c`.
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
use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

// The 2 unused parameters are place holders for PIC enabled build.
// These definitions are for functions defined in
// highbd_subpel_variance_impl_sse2.asm
// !CONFIG_REALTIME_ONLY
// CONFIG_REALTIME_ONLY
// The 2 unused parameters are place holders for PIC enabled build.
// !CONFIG_REALTIME_ONLY
// CONFIG_REALTIME_ONLY
#[inline]
#[target_feature(enable = "sse2")]
fn mse_4xh_16bit_highbd_sse2_body(
    (dstride, sstride, h): (i32, i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> i64,
) -> u64 {
    let mut sum: u64 = 0;
    let mut reg0_4x16: __m128i;
    let mut reg1_4x16: __m128i;
    let mut src_8x16: __m128i;
    let mut dst_8x16: __m128i;
    let mut res0_4x32: __m128i;
    let mut res1_4x32: __m128i;
    let mut res0_4x64: __m128i;
    let mut res1_4x64: __m128i;
    let mut res2_4x64: __m128i;
    let mut res3_4x64: __m128i;
    let mut sub_result_8x16: __m128i;
    let zeros: __m128i = _mm_setzero_si128();
    let mut square_result: __m128i = _mm_setzero_si128();
    for i in (0..h).step_by(2) {
        reg0_4x16 = _mm_cvtsi64_si128(_op0((((i + 0) * dstride) as isize) * 2_isize));
        reg1_4x16 = _mm_cvtsi64_si128(_op0((((i + 1) * dstride) as isize) * 2_isize));
        dst_8x16 = _mm_unpacklo_epi64(reg0_4x16, reg1_4x16);
        reg0_4x16 = _mm_cvtsi64_si128(_op1((((i + 0) * sstride) as isize) * 2_isize));
        reg1_4x16 = _mm_cvtsi64_si128(_op1((((i + 1) * sstride) as isize) * 2_isize));
        src_8x16 = _mm_unpacklo_epi64(reg0_4x16, reg1_4x16);
        sub_result_8x16 = _mm_sub_epi16(src_8x16, dst_8x16);
        res0_4x32 = _mm_unpacklo_epi16(sub_result_8x16, zeros);
        res1_4x32 = _mm_unpackhi_epi16(sub_result_8x16, zeros);
        res0_4x32 = _mm_madd_epi16(res0_4x32, res0_4x32);
        res1_4x32 = _mm_madd_epi16(res1_4x32, res1_4x32);
        res0_4x64 = _mm_unpacklo_epi32(res0_4x32, zeros);
        res1_4x64 = _mm_unpackhi_epi32(res0_4x32, zeros);
        res2_4x64 = _mm_unpacklo_epi32(res1_4x32, zeros);
        res3_4x64 = _mm_unpackhi_epi32(res1_4x32, zeros);
        square_result = _mm_add_epi64(
            square_result,
            _mm_add_epi64(
                _mm_add_epi64(_mm_add_epi64(res0_4x64, res1_4x64), res2_4x64),
                res3_4x64,
            ),
        );
    }
    let sum_1x64: __m128i = _mm_add_epi64(square_result, _mm_srli_si128::<8>(square_result));
    {
        sum = _mm_cvtsi128_si64(sum_1x64) as u64;
    };
    return sum;
}

#[inline]
#[target_feature(enable = "sse2")]
fn mse_8xh_16bit_highbd_sse2_body(
    (dstride, sstride, h): (i32, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
) -> u64 {
    let mut sum: u64 = 0;
    let mut src_8x16: __m128i;
    let mut dst_8x16: __m128i;
    let mut res0_4x32: __m128i;
    let mut res1_4x32: __m128i;
    let mut res0_4x64: __m128i;
    let mut res1_4x64: __m128i;
    let mut res2_4x64: __m128i;
    let mut res3_4x64: __m128i;
    let mut sub_result_8x16: __m128i;
    let zeros: __m128i = _mm_setzero_si128();
    let mut square_result: __m128i = _mm_setzero_si128();
    for i in 0..h {
        dst_8x16 = _op0(((i * dstride) as isize) * 2_isize);
        src_8x16 = _op1(((i * sstride) as isize) * 2_isize);
        sub_result_8x16 = _mm_sub_epi16(src_8x16, dst_8x16);
        res0_4x32 = _mm_unpacklo_epi16(sub_result_8x16, zeros);
        res1_4x32 = _mm_unpackhi_epi16(sub_result_8x16, zeros);
        res0_4x32 = _mm_madd_epi16(res0_4x32, res0_4x32);
        res1_4x32 = _mm_madd_epi16(res1_4x32, res1_4x32);
        res0_4x64 = _mm_unpacklo_epi32(res0_4x32, zeros);
        res1_4x64 = _mm_unpackhi_epi32(res0_4x32, zeros);
        res2_4x64 = _mm_unpacklo_epi32(res1_4x32, zeros);
        res3_4x64 = _mm_unpackhi_epi32(res1_4x32, zeros);
        square_result = _mm_add_epi64(
            square_result,
            _mm_add_epi64(
                _mm_add_epi64(_mm_add_epi64(res0_4x64, res1_4x64), res2_4x64),
                res3_4x64,
            ),
        );
    }
    let sum_1x64: __m128i = _mm_add_epi64(square_result, _mm_srli_si128::<8>(square_result));
    {
        sum = _mm_cvtsi128_si64(sum_1x64) as u64;
    };
    return sum;
}

#[inline]
#[target_feature(enable = "sse2")]
fn aom_mse_wxh_16bit_highbd_sse2_body<
    _F0: Fn(usize, isize) -> i64,
    _F1: Fn(usize, isize) -> __m128i,
>(
    (_op0, dstride): (_F0, i32),
    (_op2, sstride): (_F1, i32),
    (w, h): (i32, i32),
) -> u64 {
    debug_assert!(
        (w == 8 || w == 4) && (h == 8 || h == 4),
        "w=8/4 and h=8/4 must satisfy"
    );
    match w {
        4 => {
            return mse_4xh_16bit_highbd_sse2_body(
                (dstride, sstride, h),
                |_r0| _op0(0, _r0),
                |_r0| _op0(1, _r0),
            );
        }
        8 => {
            return mse_8xh_16bit_highbd_sse2_body(
                (dstride, sstride, h),
                |_r0| _op2(0, _r0),
                |_r0| _op2(1, _r0),
            );
        }
        _ => {
            debug_assert!(0 != 0, "unsupported width");
            return (-1_i32) as u64;
        }
    }
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_highbd_sse2(
    dst: *mut u16,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    w: i32,
    h: i32,
) -> u64 {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`dst`, `src`) are valid for the region and alignment accessed by `aom_mse_wxh_16bit_highbd_sse2`.
    return aom_mse_wxh_16bit_highbd_sse2_body(
        (_rdu_bn([dst.cast_const(), src.cast_const()]), dstride),
        (_rdu_bn([dst.cast_const(), src.cast_const()]), sstride),
        (w, h),
    );
}
