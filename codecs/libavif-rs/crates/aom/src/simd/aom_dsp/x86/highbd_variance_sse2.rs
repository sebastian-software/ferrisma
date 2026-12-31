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
fn mse_4xh_16bit_highbd_sse2_simd_1(_esc128: &mut [__m128i; 13], sum_out: &mut u64) {
    let mut sum: u64 = 0;
    let mut reg0_4x16: __m128i = _mm_setzero_si128();
    let mut reg1_4x16: __m128i = _mm_setzero_si128();
    let mut src_8x16: __m128i = _mm_setzero_si128();
    let mut dst_8x16: __m128i = _mm_setzero_si128();
    let mut res0_4x32: __m128i = _mm_setzero_si128();
    let mut res1_4x32: __m128i = _mm_setzero_si128();
    let mut res0_4x64: __m128i = _mm_setzero_si128();
    let mut res1_4x64: __m128i = _mm_setzero_si128();
    let mut res2_4x64: __m128i = _mm_setzero_si128();
    let mut res3_4x64: __m128i = _mm_setzero_si128();
    let mut sub_result_8x16: __m128i = _mm_setzero_si128();
    let zeros: __m128i = _mm_setzero_si128();
    let mut square_result: __m128i = _mm_setzero_si128();
    *_esc128 = [
        reg0_4x16,
        reg1_4x16,
        src_8x16,
        dst_8x16,
        res0_4x32,
        res1_4x32,
        res0_4x64,
        res1_4x64,
        res2_4x64,
        res3_4x64,
        sub_result_8x16,
        zeros,
        square_result,
    ];
    *sum_out = sum;
}

#[inline]
#[target_feature(enable = "sse2")]
fn mse_4xh_16bit_highbd_sse2_simd_2(_in128: [__m128i; 4], _rw128: &mut [__m128i; 9]) {
    let [dst_8x16, reg0_4x16, reg1_4x16, zeros] = _in128;
    let [mut res0_4x32, mut res0_4x64, mut res1_4x32, mut res1_4x64, mut res2_4x64, mut res3_4x64, mut square_result, mut src_8x16, mut sub_result_8x16] =
        *_rw128;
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
    *_rw128 = [
        res0_4x32,
        res0_4x64,
        res1_4x32,
        res1_4x64,
        res2_4x64,
        res3_4x64,
        square_result,
        src_8x16,
        sub_result_8x16,
    ];
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn mse_4xh_16bit_highbd_sse2(
    dst: *mut u16,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    h: i32,
) -> u64 {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`dst`, `src`) are valid for the region and alignment accessed by `mse_4xh_16bit_highbd_sse2`.
    let mut _esc128 = [_mm_setzero_si128(); 13];
    let mut sum: u64 = 0;
    mse_4xh_16bit_highbd_sse2_simd_1(&mut _esc128, &mut sum);
    let [mut reg0_4x16, mut reg1_4x16, mut src_8x16, mut dst_8x16, mut res0_4x32, mut res1_4x32, mut res0_4x64, mut res1_4x64, mut res2_4x64, mut res3_4x64, mut sub_result_8x16, mut zeros, mut square_result] =
        _esc128;
    for i in (0..h).step_by(2) {
        reg0_4x16 = _mm_loadl_epi64(dst.offset(((i + 0) * dstride) as isize) as *const __m128i);
        reg1_4x16 = _mm_loadl_epi64(dst.offset(((i + 1) * dstride) as isize) as *const __m128i);
        dst_8x16 = _mm_unpacklo_epi64(reg0_4x16, reg1_4x16);
        reg0_4x16 = _mm_loadl_epi64(src.offset(((i + 0) * sstride) as isize) as *const __m128i);
        reg1_4x16 = _mm_loadl_epi64(src.offset(((i + 1) * sstride) as isize) as *const __m128i);
        let mut _rw128 = [
            res0_4x32,
            res0_4x64,
            res1_4x32,
            res1_4x64,
            res2_4x64,
            res3_4x64,
            square_result,
            src_8x16,
            sub_result_8x16,
        ];
        mse_4xh_16bit_highbd_sse2_simd_2([dst_8x16, reg0_4x16, reg1_4x16, zeros], &mut _rw128);
        [
            res0_4x32,
            res0_4x64,
            res1_4x32,
            res1_4x64,
            res2_4x64,
            res3_4x64,
            square_result,
            src_8x16,
            sub_result_8x16,
        ] = _rw128;
    }
    let sum_1x64: __m128i = _mm_add_epi64(square_result, _mm_srli_si128::<8>(square_result));
    xx_storel_64(&raw mut sum as *mut core::ffi::c_void, sum_1x64);
    return sum;
}

#[inline]
#[target_feature(enable = "sse2")]
fn mse_8xh_16bit_highbd_sse2_simd_1(_esc128: &mut [__m128i; 11], sum_out: &mut u64) {
    let mut sum: u64 = 0;
    let mut src_8x16: __m128i = _mm_setzero_si128();
    let mut dst_8x16: __m128i = _mm_setzero_si128();
    let mut res0_4x32: __m128i = _mm_setzero_si128();
    let mut res1_4x32: __m128i = _mm_setzero_si128();
    let mut res0_4x64: __m128i = _mm_setzero_si128();
    let mut res1_4x64: __m128i = _mm_setzero_si128();
    let mut res2_4x64: __m128i = _mm_setzero_si128();
    let mut res3_4x64: __m128i = _mm_setzero_si128();
    let mut sub_result_8x16: __m128i = _mm_setzero_si128();
    let zeros: __m128i = _mm_setzero_si128();
    let mut square_result: __m128i = _mm_setzero_si128();
    *_esc128 = [
        src_8x16,
        dst_8x16,
        res0_4x32,
        res1_4x32,
        res0_4x64,
        res1_4x64,
        res2_4x64,
        res3_4x64,
        sub_result_8x16,
        zeros,
        square_result,
    ];
    *sum_out = sum;
}

#[inline]
#[target_feature(enable = "sse2")]
fn mse_8xh_16bit_highbd_sse2_simd_2(_in128: [__m128i; 3], _rw128: &mut [__m128i; 8]) {
    let [dst_8x16, src_8x16, zeros] = _in128;
    let [mut res0_4x32, mut res0_4x64, mut res1_4x32, mut res1_4x64, mut res2_4x64, mut res3_4x64, mut square_result, mut sub_result_8x16] =
        *_rw128;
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
    *_rw128 = [
        res0_4x32,
        res0_4x64,
        res1_4x32,
        res1_4x64,
        res2_4x64,
        res3_4x64,
        square_result,
        sub_result_8x16,
    ];
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn mse_8xh_16bit_highbd_sse2(
    dst: *mut u16,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    h: i32,
) -> u64 {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`dst`, `src`) are valid for the region and alignment accessed by `mse_8xh_16bit_highbd_sse2`.
    let mut _esc128 = [_mm_setzero_si128(); 11];
    let mut sum: u64 = 0;
    mse_8xh_16bit_highbd_sse2_simd_1(&mut _esc128, &mut sum);
    let [mut src_8x16, mut dst_8x16, mut res0_4x32, mut res1_4x32, mut res0_4x64, mut res1_4x64, mut res2_4x64, mut res3_4x64, mut sub_result_8x16, mut zeros, mut square_result] =
        _esc128;
    for i in 0..h {
        dst_8x16 =
            _mm_loadu_si128(dst.offset((i * dstride) as isize) as *mut __m128i as *const __m128i);
        src_8x16 =
            _mm_loadu_si128(src.offset((i * sstride) as isize) as *mut __m128i as *const __m128i);
        let mut _rw128 = [
            res0_4x32,
            res0_4x64,
            res1_4x32,
            res1_4x64,
            res2_4x64,
            res3_4x64,
            square_result,
            sub_result_8x16,
        ];
        mse_8xh_16bit_highbd_sse2_simd_2([dst_8x16, src_8x16, zeros], &mut _rw128);
        [
            res0_4x32,
            res0_4x64,
            res1_4x32,
            res1_4x64,
            res2_4x64,
            res3_4x64,
            square_result,
            sub_result_8x16,
        ] = _rw128;
    }
    let sum_1x64: __m128i = _mm_add_epi64(square_result, _mm_srli_si128::<8>(square_result));
    xx_storel_64(&raw mut sum as *mut core::ffi::c_void, sum_1x64);
    return sum;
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
    debug_assert!(
        (w == 8 || w == 4) && (h == 8 || h == 4),
        "w=8/4 and h=8/4 must satisfy"
    );
    match w {
        4 => {
            return mse_4xh_16bit_highbd_sse2(dst, dstride, src, sstride, h);
        }
        8 => {
            return mse_8xh_16bit_highbd_sse2(dst, dstride, src, sstride, h);
        }
        _ => {
            debug_assert!(0 != 0, "unsupported width");
            return (-1_i32) as u64;
        }
    }
}
