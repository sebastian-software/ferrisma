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

// Translated from upstream/aom/av1/common/x86/cfl_ssse3.c (ADR 0056, ADR 0058).
// Upstream compiles it with -mssse3. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// The size wrappers and RTCD getters that the CFL_* macros of av1/common/cfl.h generate are
// expanded with the C preprocessor before printing (tools/x86_c2r/c2r.py `cpp`); the
// wrappers keep the C ABI because the getters return them as C function pointers.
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
use crate::simd::aom_dsp__x86__synonyms::*;
use core::arch::x86_64::*;

// av1/common/blockd.h
const CFL_BUF_LINE: i32 = 32;
const CFL_BUF_LINE_I128: i32 = CFL_BUF_LINE >> 3;
const CFL_BUF_LINE_I256: i32 = CFL_BUF_LINE >> 4;
// av1/common/enums.h
const TX_SIZES_ALL: i32 = 19;

// av1/common/cfl.h and config/av1_rtcd.h: the function types the RTCD getters return.
type cfl_subsample_lbd_fn = Option<unsafe extern "C-unwind" fn(*const u8, i32, *mut u16)>;
type cfl_subsample_hbd_fn = Option<unsafe extern "C-unwind" fn(*const u16, i32, *mut u16)>;
type cfl_subtract_average_fn = Option<unsafe extern "C-unwind" fn(*const u16, *mut i16)>;
type cfl_predict_lbd_fn = Option<unsafe extern "C-unwind" fn(*const i16, *mut u8, i32, i32)>;
type cfl_predict_hbd_fn = Option<unsafe extern "C-unwind" fn(*const i16, *mut u16, i32, i32, i32)>;

// Load 32-bit integer from memory into the first element of dst.
#[inline]
#[target_feature(enable = "ssse3")]
fn _mm_loadh_epi32_body(_op0: impl Fn(isize) -> i32) -> __m128i {
    return _mm_cvtsi32_si128(_op0(0_isize));
}

// Store 32-bit integer from the first element of a into memory.
#[inline]
#[target_feature(enable = "ssse3")]
fn _mm_storeh_epi32_body(a: __m128i, _op0: impl Fn(isize, i32)) {
    _op0(0_isize, _mm_cvtsi128_si32(a));
}

// Adds 4 pixels (in a 2x2 grid) and multiplies them by 2. Resulting in a more
// precise version of a box filter 4:2:0 pixel subsampling in Q3.
//
// The CfL prediction buffer is always of size CFL_BUF_SQUARE. However, the
// active area is specified using width and height.
//
// Note: We don't need to worry about going over the active area, as long as we
// stay inside the CfL prediction buffer.
#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_luma_subsampling_420_lbd_ssse3_body(
    (input_stride, width, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, i32),
    _op2: impl Fn(isize) -> i64,
    _op3: impl Fn(isize, i64),
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize, __m128i),
) {
    let mut input: isize = 0;
    let twos: __m128i = _mm_set1_epi8(2);
    let mut pred_buf_m128i: isize = 0_isize;
    let mut end: isize =
        pred_buf_m128i + ((((height >> 1) * CFL_BUF_LINE_I128) as isize) * 16_isize);
    let luma_stride: i32 = input_stride << 1;
    loop {
        if width == 4 {
            let mut top: __m128i = _mm_loadh_epi32_body(|o| _op0((input) + o));
            top = _mm_maddubs_epi16(top, twos);
            let mut bot: __m128i =
                _mm_loadh_epi32_body(|o| _op0((input + (input_stride as isize)) + o));
            bot = _mm_maddubs_epi16(bot, twos);
            let sum: __m128i = _mm_add_epi16(top, bot);
            _mm_storeh_epi32_body(sum, |o, v| _op1((pred_buf_m128i) + o, v));
        } else if width == 8 {
            let mut top: __m128i = _mm_cvtsi64_si128(_op2(input));
            top = _mm_maddubs_epi16(top, twos);
            let mut bot: __m128i = _mm_cvtsi64_si128(_op2(input + (input_stride as isize)));
            bot = _mm_maddubs_epi16(bot, twos);
            let sum: __m128i = _mm_add_epi16(top, bot);
            _op3(pred_buf_m128i, _mm_cvtsi128_si64(sum));
        } else {
            let mut top: __m128i = _op4(input);
            top = _mm_maddubs_epi16(top, twos);
            let mut bot: __m128i = _op4(input + (input_stride as isize));
            bot = _mm_maddubs_epi16(bot, twos);
            let sum: __m128i = _mm_add_epi16(top, bot);
            _op5(pred_buf_m128i, sum);
            if width == 32 {
                let mut top_1: __m128i = _op4(input + 16_isize);
                let mut bot_1: __m128i = _op4((input + (input_stride as isize)) + 16_isize);
                top_1 = _mm_maddubs_epi16(top_1, twos);
                bot_1 = _mm_maddubs_epi16(bot_1, twos);
                let mut sum_1: __m128i = _mm_add_epi16(top_1, bot_1);
                _op5(pred_buf_m128i + 16_isize, sum_1);
            }
        }
        input = input + (luma_stride as isize);
        pred_buf_m128i = pred_buf_m128i + ((CFL_BUF_LINE_I128 as isize) * 16_isize);
        if !(pred_buf_m128i < end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn cfl_luma_subsampling_420_lbd_ssse3(
    mut input: *const u8,
    input_stride: i32,
    pred_buf_q3: *mut u16,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `pred_buf_q3`) are valid for the region and alignment accessed by `cfl_luma_subsampling_420_lbd_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3_body(
        (input_stride, width, height),
        _rdu(input),
        _wru_b(pred_buf_q3),
        _rdu(input),
        _wru_b(pred_buf_q3),
        _rdu(input),
        _wru_b(pred_buf_q3),
    );
}

// Adds 2 pixels (in a 2x1 grid) and multiplies them by 4. Resulting in a more
// precise version of a box filter 4:2:2 pixel subsampling in Q3.
//
// The CfL prediction buffer is always of size CFL_BUF_SQUARE. However, the
// active area is specified using width and height.
//
// Note: We don't need to worry about going over the active area, as long as we
// stay inside the CfL prediction buffer.
#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_luma_subsampling_422_lbd_ssse3_body(
    (input_stride, width, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, i32),
    _op2: impl Fn(isize) -> i64,
    _op3: impl Fn(isize, i64),
    _op4: impl Fn(isize) -> __m128i,
    _op5: impl Fn(isize, __m128i),
) {
    let mut input: isize = 0;
    let fours: __m128i = _mm_set1_epi8(4);
    let mut pred_buf_m128i: isize = 0_isize;
    let mut end: isize = pred_buf_m128i + (((height * CFL_BUF_LINE_I128) as isize) * 16_isize);
    loop {
        if width == 4 {
            let mut top: __m128i = _mm_loadh_epi32_body(|o| _op0((input) + o));
            top = _mm_maddubs_epi16(top, fours);
            _mm_storeh_epi32_body(top, |o, v| _op1((pred_buf_m128i) + o, v));
        } else if width == 8 {
            let mut top: __m128i = _mm_cvtsi64_si128(_op2(input));
            top = _mm_maddubs_epi16(top, fours);
            _op3(pred_buf_m128i, _mm_cvtsi128_si64(top));
        } else {
            let mut top: __m128i = _op4(input);
            top = _mm_maddubs_epi16(top, fours);
            _op5(pred_buf_m128i, top);
            if width == 32 {
                let mut top_1: __m128i = _op4(input + 16_isize);
                top_1 = _mm_maddubs_epi16(top_1, fours);
                _op5(pred_buf_m128i + 16_isize, top_1);
            }
        }
        input = input + (input_stride as isize);
        pred_buf_m128i = pred_buf_m128i + ((CFL_BUF_LINE_I128 as isize) * 16_isize);
        if !(pred_buf_m128i < end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn cfl_luma_subsampling_422_lbd_ssse3(
    mut input: *const u8,
    input_stride: i32,
    pred_buf_q3: *mut u16,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `pred_buf_q3`) are valid for the region and alignment accessed by `cfl_luma_subsampling_422_lbd_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3_body(
        (input_stride, width, height),
        _rdu(input),
        _wru_b(pred_buf_q3),
        _rdu(input),
        _wru_b(pred_buf_q3),
        _rdu(input),
        _wru_b(pred_buf_q3),
    );
}

// Multiplies the pixels by 8 (scaling in Q3).
//
// The CfL prediction buffer is always of size CFL_BUF_SQUARE. However, the
// active area is specified using width and height.
//
// Note: We don't need to worry about going over the active area, as long as we
// stay inside the CfL prediction buffer.
#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_luma_subsampling_444_lbd_ssse3_body(
    (input_stride, width, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize, i64),
    _op2: impl Fn(isize) -> i64,
    _op3: impl Fn(isize, __m128i),
    _op4: impl Fn(isize) -> __m128i,
) {
    let mut input: isize = 0;
    let zeros: __m128i = _mm_setzero_si128();
    let luma_stride: i32 = input_stride;
    let mut pred_buf_m128i: isize = 0_isize;
    let mut end: isize = pred_buf_m128i + (((height * CFL_BUF_LINE_I128) as isize) * 16_isize);
    loop {
        if width == 4 {
            let mut row: __m128i = _mm_loadh_epi32_body(|o| _op0((input) + o));
            row = _mm_unpacklo_epi8(row, zeros);
            _op1(
                pred_buf_m128i,
                _mm_cvtsi128_si64(_mm_slli_epi16::<{ 3 }>(row)),
            );
        } else if width == 8 {
            let mut row: __m128i = _mm_cvtsi64_si128(_op2(input));
            row = _mm_unpacklo_epi8(row, zeros);
            _op3(pred_buf_m128i, _mm_slli_epi16::<{ 3 }>(row));
        } else {
            let mut row: __m128i = _op4(input);
            let row_lo: __m128i = _mm_unpacklo_epi8(row, zeros);
            let row_hi: __m128i = _mm_unpackhi_epi8(row, zeros);
            _op3(pred_buf_m128i, _mm_slli_epi16::<{ 3 }>(row_lo));
            _op3(pred_buf_m128i + 16_isize, _mm_slli_epi16::<{ 3 }>(row_hi));
            if width == 32 {
                let mut row_1: __m128i = _op4(input + 16_isize);
                let row_1_lo: __m128i = _mm_unpacklo_epi8(row_1, zeros);
                let row_1_hi: __m128i = _mm_unpackhi_epi8(row_1, zeros);
                _op3(pred_buf_m128i + 32_isize, _mm_slli_epi16::<{ 3 }>(row_1_lo));
                _op3(pred_buf_m128i + 48_isize, _mm_slli_epi16::<{ 3 }>(row_1_hi));
            }
        }
        input = input + (luma_stride as isize);
        pred_buf_m128i = pred_buf_m128i + ((CFL_BUF_LINE_I128 as isize) * 16_isize);
        if !(pred_buf_m128i < end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn cfl_luma_subsampling_444_lbd_ssse3(
    mut input: *const u8,
    input_stride: i32,
    pred_buf_q3: *mut u16,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `pred_buf_q3`) are valid for the region and alignment accessed by `cfl_luma_subsampling_444_lbd_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3_body(
        (input_stride, width, height),
        _rdu(input),
        _wru_b(pred_buf_q3),
        _rdu(input),
        _wru_b(pred_buf_q3),
        _rdu(input),
    );
}

// Adds 4 pixels (in a 2x2 grid) and multiplies them by 2. Resulting in a more
// precise version of a box filter 4:2:0 pixel subsampling in Q3.
//
// The CfL prediction buffer is always of size CFL_BUF_SQUARE. However, the
// active area is specified using width and height.
//
// Note: We don't need to worry about going over the active area, as long as we
// stay inside the CfL prediction buffer.
#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_luma_subsampling_420_hbd_ssse3_body(
    (input_stride, width, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize, i32),
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, i64),
    _op4: impl Fn(isize, __m128i),
) {
    let mut input: isize = 0;
    let mut pred_buf_q3: isize = 0;
    let mut end: isize = pred_buf_q3 + (((height >> 1) * CFL_BUF_LINE) as isize);
    let luma_stride: i32 = input_stride << 1;
    loop {
        if width == 4 {
            let top: __m128i = _mm_cvtsi64_si128(_op0(input * 2_isize));
            let bot: __m128i = _mm_cvtsi64_si128(_op0((input + (input_stride as isize)) * 2_isize));
            let mut sum: __m128i = _mm_add_epi16(top, bot);
            sum = _mm_hadd_epi16(sum, sum);
            _op1(
                pred_buf_q3 * 2_isize,
                _mm_cvtsi128_si32(_mm_add_epi16(sum, sum)),
            );
        } else {
            let top: __m128i = _op2(input * 2_isize);
            let bot: __m128i = _op2((input + (input_stride as isize)) * 2_isize);
            let mut sum: __m128i = _mm_add_epi16(top, bot);
            if width == 8 {
                sum = _mm_hadd_epi16(sum, sum);
                _op3(
                    pred_buf_q3 * 2_isize,
                    _mm_cvtsi128_si64(_mm_add_epi16(sum, sum)),
                );
            } else {
                let top_1: __m128i = _op2(input * 2_isize + 16_isize);
                let bot_1: __m128i = _op2((input + (input_stride as isize)) * 2_isize + 16_isize);
                sum = _mm_hadd_epi16(sum, _mm_add_epi16(top_1, bot_1));
                _op4(pred_buf_q3 * 2_isize, _mm_add_epi16(sum, sum));
                if width == 32 {
                    let top_2: __m128i = _op2(input * 2_isize + 32_isize);
                    let bot_2: __m128i =
                        _op2((input + (input_stride as isize)) * 2_isize + 32_isize);
                    let top_3: __m128i = _op2(input * 2_isize + 48_isize);
                    let bot_3: __m128i =
                        _op2((input + (input_stride as isize)) * 2_isize + 48_isize);
                    let sum_2: __m128i = _mm_add_epi16(top_2, bot_2);
                    let sum_3: __m128i = _mm_add_epi16(top_3, bot_3);
                    let mut next_sum: __m128i = _mm_hadd_epi16(sum_2, sum_3);
                    _op4(
                        pred_buf_q3 * 2_isize + 16_isize,
                        _mm_add_epi16(next_sum, next_sum),
                    );
                }
            }
        }
        input = input + (luma_stride as isize);
        pred_buf_q3 = pred_buf_q3 + (CFL_BUF_LINE as isize);
        if !(pred_buf_q3 < end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn cfl_luma_subsampling_420_hbd_ssse3(
    mut input: *const u16,
    input_stride: i32,
    mut pred_buf_q3: *mut u16,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `pred_buf_q3`) are valid for the region and alignment accessed by `cfl_luma_subsampling_420_hbd_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3_body(
        (input_stride, width, height),
        _rdu_b(input),
        _wru_b(pred_buf_q3),
        _rdu_b(input),
        _wru_b(pred_buf_q3),
        _wru_b(pred_buf_q3),
    );
}

// Adds 2 pixels (in a 2x1 grid) and multiplies them by 4. Resulting in a more
// precise version of a box filter 4:2:2 pixel subsampling in Q3.
//
// The CfL prediction buffer is always of size CFL_BUF_SQUARE. However, the
// active area is specified using width and height.
//
// Note: We don't need to worry about going over the active area, as long as we
// stay inside the CfL prediction buffer.
#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_luma_subsampling_422_hbd_ssse3_body(
    (input_stride, width, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize, i32),
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, i64),
    _op4: impl Fn(isize, __m128i),
) {
    let mut input: isize = 0;
    let mut pred_buf_m128i: isize = 0_isize;
    let mut end: isize = pred_buf_m128i + (((height * CFL_BUF_LINE_I128) as isize) * 16_isize);
    loop {
        if width == 4 {
            let top: __m128i = _mm_cvtsi64_si128(_op0(input * 2_isize));
            let sum: __m128i = _mm_slli_epi16::<{ 2 }>(_mm_hadd_epi16(top, top));
            _mm_storeh_epi32_body(sum, |o, v| _op1((pred_buf_m128i) + o, v));
        } else {
            let top: __m128i = _op2(input * 2_isize);
            if width == 8 {
                let sum: __m128i = _mm_slli_epi16::<{ 2 }>(_mm_hadd_epi16(top, top));
                _op3(pred_buf_m128i, _mm_cvtsi128_si64(sum));
            } else {
                let top_1: __m128i = _op2(input * 2_isize + 16_isize);
                let sum: __m128i = _mm_slli_epi16::<{ 2 }>(_mm_hadd_epi16(top, top_1));
                _op4(pred_buf_m128i, sum);
                if width == 32 {
                    let top_2: __m128i = _op2(input * 2_isize + 32_isize);
                    let top_3: __m128i = _op2(input * 2_isize + 48_isize);
                    let sum_1: __m128i = _mm_slli_epi16::<{ 2 }>(_mm_hadd_epi16(top_2, top_3));
                    _op4(pred_buf_m128i + 16_isize, sum_1);
                }
            }
        }
        pred_buf_m128i = pred_buf_m128i + ((CFL_BUF_LINE_I128 as isize) * 16_isize);
        input = input + (input_stride as isize);
        if !(pred_buf_m128i < end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn cfl_luma_subsampling_422_hbd_ssse3(
    mut input: *const u16,
    input_stride: i32,
    pred_buf_q3: *mut u16,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `pred_buf_q3`) are valid for the region and alignment accessed by `cfl_luma_subsampling_422_hbd_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3_body(
        (input_stride, width, height),
        _rdu_b(input),
        _wru_b(pred_buf_q3),
        _rdu_b(input),
        _wru_b(pred_buf_q3),
        _wru_b(pred_buf_q3),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_luma_subsampling_444_hbd_ssse3_body(
    (input_stride, width, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize, i64),
    _op2: impl Fn(isize) -> __m128i,
    _op3: impl Fn(isize, __m128i),
) {
    let mut input: isize = 0;
    let mut pred_buf_q3: isize = 0;
    let mut end: isize = pred_buf_q3 + ((height * CFL_BUF_LINE) as isize);
    loop {
        if width == 4 {
            let row: __m128i = _mm_slli_epi16::<{ 3 }>(_mm_cvtsi64_si128(_op0(input * 2_isize)));
            _op1(pred_buf_q3 * 2_isize, _mm_cvtsi128_si64(row));
        } else {
            let row: __m128i = _mm_slli_epi16::<{ 3 }>(_op2(input * 2_isize));
            _op3(pred_buf_q3 * 2_isize, row);
            if width >= 16 {
                let mut row_1: __m128i = _op2(input * 2_isize + 16_isize);
                row_1 = _mm_slli_epi16::<{ 3 }>(row_1);
                _op3(pred_buf_q3 * 2_isize + 16_isize, row_1);
                if width == 32 {
                    let mut row_2: __m128i = _op2(input * 2_isize + 32_isize);
                    row_2 = _mm_slli_epi16::<{ 3 }>(row_2);
                    _op3(pred_buf_q3 * 2_isize + 32_isize, row_2);
                    let mut row_3: __m128i = _op2(input * 2_isize + 48_isize);
                    row_3 = _mm_slli_epi16::<{ 3 }>(row_3);
                    _op3(pred_buf_q3 * 2_isize + 48_isize, row_3);
                }
            }
        }
        input = input + (input_stride as isize);
        pred_buf_q3 = pred_buf_q3 + (CFL_BUF_LINE as isize);
        if !(pred_buf_q3 < end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn cfl_luma_subsampling_444_hbd_ssse3(
    mut input: *const u16,
    input_stride: i32,
    mut pred_buf_q3: *mut u16,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `pred_buf_q3`) are valid for the region and alignment accessed by `cfl_luma_subsampling_444_hbd_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3_body(
        (input_stride, width, height),
        _rdu_b(input),
        _wru_b(pred_buf_q3),
        _rdu_b(input),
        _wru_b(pred_buf_q3),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_4x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_4x4_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_8x8_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_16x16_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_32x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_32x32_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_4x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_4x8_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_8x4_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_8x16_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_16x8_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_16x32_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_32x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_32x16_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_4x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_4x16_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_16x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_16x4_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_8x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_8x32_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_420_32x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_420_32x8_ssse3`.
    cfl_luma_subsampling_420_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 8);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_luma_subsampling_420_lbd_ssse3_body(tx_size: u8) -> cfl_subsample_lbd_fn {
    let mut subfn_420: [cfl_subsample_lbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_subsample_lbd_420_4x4_ssse3),
        Some(cfl_subsample_lbd_420_8x8_ssse3),
        Some(cfl_subsample_lbd_420_16x16_ssse3),
        Some(cfl_subsample_lbd_420_32x32_ssse3),
        None,
        Some(cfl_subsample_lbd_420_4x8_ssse3),
        Some(cfl_subsample_lbd_420_8x4_ssse3),
        Some(cfl_subsample_lbd_420_8x16_ssse3),
        Some(cfl_subsample_lbd_420_16x8_ssse3),
        Some(cfl_subsample_lbd_420_16x32_ssse3),
        Some(cfl_subsample_lbd_420_32x16_ssse3),
        None,
        None,
        Some(cfl_subsample_lbd_420_4x16_ssse3),
        Some(cfl_subsample_lbd_420_16x4_ssse3),
        Some(cfl_subsample_lbd_420_8x32_ssse3),
        Some(cfl_subsample_lbd_420_32x8_ssse3),
        None,
        None,
    ];
    return subfn_420[tx_size as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_luma_subsampling_420_lbd_ssse3(
    tx_size: u8,
) -> cfl_subsample_lbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_luma_subsampling_420_lbd_ssse3` hold.
    return cfl_get_luma_subsampling_420_lbd_ssse3_body(tx_size);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_4x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_4x4_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_8x8_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_16x16_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_32x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_32x32_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_4x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_4x8_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_8x4_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_8x16_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_16x8_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_16x32_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_32x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_32x16_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_4x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_4x16_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_16x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_16x4_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_8x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_8x32_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_422_32x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_422_32x8_ssse3`.
    cfl_luma_subsampling_422_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 8);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_luma_subsampling_422_lbd_ssse3_body(tx_size: u8) -> cfl_subsample_lbd_fn {
    let mut subfn_422: [cfl_subsample_lbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_subsample_lbd_422_4x4_ssse3),
        Some(cfl_subsample_lbd_422_8x8_ssse3),
        Some(cfl_subsample_lbd_422_16x16_ssse3),
        Some(cfl_subsample_lbd_422_32x32_ssse3),
        None,
        Some(cfl_subsample_lbd_422_4x8_ssse3),
        Some(cfl_subsample_lbd_422_8x4_ssse3),
        Some(cfl_subsample_lbd_422_8x16_ssse3),
        Some(cfl_subsample_lbd_422_16x8_ssse3),
        Some(cfl_subsample_lbd_422_16x32_ssse3),
        Some(cfl_subsample_lbd_422_32x16_ssse3),
        None,
        None,
        Some(cfl_subsample_lbd_422_4x16_ssse3),
        Some(cfl_subsample_lbd_422_16x4_ssse3),
        Some(cfl_subsample_lbd_422_8x32_ssse3),
        Some(cfl_subsample_lbd_422_32x8_ssse3),
        None,
        None,
    ];
    return subfn_422[tx_size as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_luma_subsampling_422_lbd_ssse3(
    tx_size: u8,
) -> cfl_subsample_lbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_luma_subsampling_422_lbd_ssse3` hold.
    return cfl_get_luma_subsampling_422_lbd_ssse3_body(tx_size);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_4x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_4x4_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_8x8_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_16x16_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_32x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_32x32_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_4x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_4x8_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_8x4_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_8x16_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_16x8_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_16x32_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_32x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_32x16_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_4x16_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_4x16_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_16x4_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_16x4_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_8x32_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_8x32_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_lbd_444_32x8_ssse3(
    cfl_type: *const u8,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_lbd_444_32x8_ssse3`.
    cfl_luma_subsampling_444_lbd_ssse3(cfl_type, input_stride, output_q3, 32, 8);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_luma_subsampling_444_lbd_ssse3_body(tx_size: u8) -> cfl_subsample_lbd_fn {
    let mut subfn_444: [cfl_subsample_lbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_subsample_lbd_444_4x4_ssse3),
        Some(cfl_subsample_lbd_444_8x8_ssse3),
        Some(cfl_subsample_lbd_444_16x16_ssse3),
        Some(cfl_subsample_lbd_444_32x32_ssse3),
        None,
        Some(cfl_subsample_lbd_444_4x8_ssse3),
        Some(cfl_subsample_lbd_444_8x4_ssse3),
        Some(cfl_subsample_lbd_444_8x16_ssse3),
        Some(cfl_subsample_lbd_444_16x8_ssse3),
        Some(cfl_subsample_lbd_444_16x32_ssse3),
        Some(cfl_subsample_lbd_444_32x16_ssse3),
        None,
        None,
        Some(cfl_subsample_lbd_444_4x16_ssse3),
        Some(cfl_subsample_lbd_444_16x4_ssse3),
        Some(cfl_subsample_lbd_444_8x32_ssse3),
        Some(cfl_subsample_lbd_444_32x8_ssse3),
        None,
        None,
    ];
    return subfn_444[tx_size as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_luma_subsampling_444_lbd_ssse3(
    tx_size: u8,
) -> cfl_subsample_lbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_luma_subsampling_444_lbd_ssse3` hold.
    return cfl_get_luma_subsampling_444_lbd_ssse3_body(tx_size);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_4x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_4x4_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_8x8_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_16x16_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_32x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_32x32_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_4x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_4x8_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_8x4_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_8x16_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_16x8_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_16x32_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_32x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_32x16_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_4x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_4x16_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_16x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_16x4_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_8x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_8x32_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_420_32x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_420_32x8_ssse3`.
    cfl_luma_subsampling_420_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 8);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_luma_subsampling_420_hbd_ssse3_body(tx_size: u8) -> cfl_subsample_hbd_fn {
    let mut subfn_420: [cfl_subsample_hbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_subsample_hbd_420_4x4_ssse3),
        Some(cfl_subsample_hbd_420_8x8_ssse3),
        Some(cfl_subsample_hbd_420_16x16_ssse3),
        Some(cfl_subsample_hbd_420_32x32_ssse3),
        None,
        Some(cfl_subsample_hbd_420_4x8_ssse3),
        Some(cfl_subsample_hbd_420_8x4_ssse3),
        Some(cfl_subsample_hbd_420_8x16_ssse3),
        Some(cfl_subsample_hbd_420_16x8_ssse3),
        Some(cfl_subsample_hbd_420_16x32_ssse3),
        Some(cfl_subsample_hbd_420_32x16_ssse3),
        None,
        None,
        Some(cfl_subsample_hbd_420_4x16_ssse3),
        Some(cfl_subsample_hbd_420_16x4_ssse3),
        Some(cfl_subsample_hbd_420_8x32_ssse3),
        Some(cfl_subsample_hbd_420_32x8_ssse3),
        None,
        None,
    ];
    return subfn_420[tx_size as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_luma_subsampling_420_hbd_ssse3(
    tx_size: u8,
) -> cfl_subsample_hbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_luma_subsampling_420_hbd_ssse3` hold.
    return cfl_get_luma_subsampling_420_hbd_ssse3_body(tx_size);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_4x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_4x4_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_8x8_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_16x16_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_32x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_32x32_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_4x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_4x8_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_8x4_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_8x16_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_16x8_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_16x32_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_32x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_32x16_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_4x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_4x16_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_16x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_16x4_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_8x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_8x32_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_422_32x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_422_32x8_ssse3`.
    cfl_luma_subsampling_422_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 8);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_luma_subsampling_422_hbd_ssse3_body(tx_size: u8) -> cfl_subsample_hbd_fn {
    let mut subfn_422: [cfl_subsample_hbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_subsample_hbd_422_4x4_ssse3),
        Some(cfl_subsample_hbd_422_8x8_ssse3),
        Some(cfl_subsample_hbd_422_16x16_ssse3),
        Some(cfl_subsample_hbd_422_32x32_ssse3),
        None,
        Some(cfl_subsample_hbd_422_4x8_ssse3),
        Some(cfl_subsample_hbd_422_8x4_ssse3),
        Some(cfl_subsample_hbd_422_8x16_ssse3),
        Some(cfl_subsample_hbd_422_16x8_ssse3),
        Some(cfl_subsample_hbd_422_16x32_ssse3),
        Some(cfl_subsample_hbd_422_32x16_ssse3),
        None,
        None,
        Some(cfl_subsample_hbd_422_4x16_ssse3),
        Some(cfl_subsample_hbd_422_16x4_ssse3),
        Some(cfl_subsample_hbd_422_8x32_ssse3),
        Some(cfl_subsample_hbd_422_32x8_ssse3),
        None,
        None,
    ];
    return subfn_422[tx_size as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_luma_subsampling_422_hbd_ssse3(
    tx_size: u8,
) -> cfl_subsample_hbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_luma_subsampling_422_hbd_ssse3` hold.
    return cfl_get_luma_subsampling_422_hbd_ssse3_body(tx_size);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_4x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_4x4_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_8x8_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_16x16_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_32x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_32x32_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_4x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_4x8_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_8x4_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_8x16_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_16x8_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_16x32_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_32x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_32x16_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_4x16_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_4x16_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_16x4_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_16x4_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_8x32_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_8x32_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_subsample_hbd_444_32x8_ssse3(
    cfl_type: *const u16,
    input_stride: i32,
    output_q3: *mut u16,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`cfl_type`, `output_q3`) are valid for the region and alignment accessed by `cfl_subsample_hbd_444_32x8_ssse3`.
    cfl_luma_subsampling_444_hbd_ssse3(cfl_type, input_stride, output_q3, 32, 8);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_luma_subsampling_444_hbd_ssse3_body(tx_size: u8) -> cfl_subsample_hbd_fn {
    let mut subfn_444: [cfl_subsample_hbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_subsample_hbd_444_4x4_ssse3),
        Some(cfl_subsample_hbd_444_8x8_ssse3),
        Some(cfl_subsample_hbd_444_16x16_ssse3),
        Some(cfl_subsample_hbd_444_32x32_ssse3),
        None,
        Some(cfl_subsample_hbd_444_4x8_ssse3),
        Some(cfl_subsample_hbd_444_8x4_ssse3),
        Some(cfl_subsample_hbd_444_8x16_ssse3),
        Some(cfl_subsample_hbd_444_16x8_ssse3),
        Some(cfl_subsample_hbd_444_16x32_ssse3),
        Some(cfl_subsample_hbd_444_32x16_ssse3),
        None,
        None,
        Some(cfl_subsample_hbd_444_4x16_ssse3),
        Some(cfl_subsample_hbd_444_16x4_ssse3),
        Some(cfl_subsample_hbd_444_8x32_ssse3),
        Some(cfl_subsample_hbd_444_32x8_ssse3),
        None,
        None,
    ];
    return subfn_444[tx_size as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_luma_subsampling_444_hbd_ssse3(
    tx_size: u8,
) -> cfl_subsample_hbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_luma_subsampling_444_hbd_ssse3` hold.
    return cfl_get_luma_subsampling_444_hbd_ssse3_body(tx_size);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn predict_unclipped_body(
    (alpha_q12, alpha_sign, dc_q0): (__m128i, __m128i, __m128i),
    _op0: impl Fn(isize) -> __m128i,
) -> __m128i {
    let mut ac_q3: __m128i = _op0(0_isize);
    let mut ac_sign: __m128i = _mm_sign_epi16(alpha_sign, ac_q3);
    let mut scaled_luma_q0: __m128i = _mm_mulhrs_epi16(_mm_abs_epi16(ac_q3), alpha_q12);
    scaled_luma_q0 = _mm_sign_epi16(scaled_luma_q0, ac_sign);
    return _mm_add_epi16(scaled_luma_q0, dc_q0);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_predict_lbd_ssse3_body<
    _F0: Fn(isize) -> u8,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(isize, i32),
    _F3: Fn(isize, i64),
    _F4: Fn(isize, __m128i),
>(
    (_op0, _op1, dst_stride): (_F0, _F1, i32),
    (_op2, _op3, _op4, alpha_q3, height): (_F2, _F3, _F4, i32, i32),
    width: i32,
) {
    let mut dst: isize = 0;
    let alpha_sign: __m128i = _mm_set1_epi16(alpha_q3 as i16);
    let alpha_q12: __m128i = _mm_slli_epi16::<{ 9 }>(_mm_abs_epi16(alpha_sign));
    let dc_q0: __m128i = _mm_set1_epi16(_op0(dst) as i16);
    let mut row: isize = 0_isize;
    let mut row_end: isize = row + (((height * CFL_BUF_LINE_I128) as isize) * 16_isize);
    loop {
        let mut res: __m128i = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
            _op1((row) + (o) * 16_isize)
        });
        if width < 16 {
            res = _mm_packus_epi16(res, res);
            if width == 4 {
                _mm_storeh_epi32_body(res, |o, v| _op2((dst) + o, v));
            } else {
                _op3(dst, _mm_cvtsi128_si64(res));
            }
        } else {
            let mut next: __m128i = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
                _op1((row + 16_isize) + (o) * 16_isize)
            });
            res = _mm_packus_epi16(res, next);
            _op4(dst, res);
            if width == 32 {
                res = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
                    _op1((row + 32_isize) + (o) * 16_isize)
                });
                next = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
                    _op1((row + 48_isize) + (o) * 16_isize)
                });
                res = _mm_packus_epi16(res, next);
                _op4(dst + 16_isize, res);
            }
        }
        dst = dst + (dst_stride as isize);
        row = row + ((CFL_BUF_LINE_I128 as isize) * 16_isize);
        if !(row < row_end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_ssse3(
    pred_buf_q3: *const i16,
    mut dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_ssse3`.
    cfl_predict_lbd_ssse3_body(
        (_rd(dst.cast_const()), _rdu_b(pred_buf_q3), dst_stride),
        (_wru(dst), _wru(dst), _wru(dst), alpha_q3, height),
        width,
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_4x4_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_4x4_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_4x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_4x8_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_4x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_4x16_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x4_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_8x4_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_8x8_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_8x16_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_8x32_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_8x32_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x4_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_16x4_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_16x8_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_16x16_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_16x32_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_16x32_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_32x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_32x8_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 32, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_32x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_32x16_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_lbd_32x32_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_lbd_32x32_ssse3`.
    cfl_predict_lbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, 32, 32);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_predict_lbd_fn_ssse3_body(tx_size: u8) -> cfl_predict_lbd_fn {
    let mut pred: [cfl_predict_lbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_predict_lbd_4x4_ssse3),
        Some(cfl_predict_lbd_8x8_ssse3),
        Some(cfl_predict_lbd_16x16_ssse3),
        Some(cfl_predict_lbd_32x32_ssse3),
        None,
        Some(cfl_predict_lbd_4x8_ssse3),
        Some(cfl_predict_lbd_8x4_ssse3),
        Some(cfl_predict_lbd_8x16_ssse3),
        Some(cfl_predict_lbd_16x8_ssse3),
        Some(cfl_predict_lbd_16x32_ssse3),
        Some(cfl_predict_lbd_32x16_ssse3),
        None,
        None,
        Some(cfl_predict_lbd_4x16_ssse3),
        Some(cfl_predict_lbd_16x4_ssse3),
        Some(cfl_predict_lbd_8x32_ssse3),
        Some(cfl_predict_lbd_32x8_ssse3),
        None,
        None,
    ];
    return pred[(tx_size as i32 % TX_SIZES_ALL) as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_predict_lbd_fn_ssse3(tx_size: u8) -> cfl_predict_lbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_predict_lbd_fn_ssse3` hold.
    return cfl_get_predict_lbd_fn_ssse3_body(tx_size);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn highbd_max_epi16(bd: i32) -> __m128i {
    let neg_one: __m128i = _mm_set1_epi16(-1);
    // (1 << bd) - 1 => -(-1 << bd) -1 => -1 - (-1 << bd) => -1 ^ (-1 << bd)
    return _mm_xor_si128(_mm_sll_epi16(neg_one, _mm_cvtsi32_si128(bd)), neg_one);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn highbd_clamp_epi16(u: __m128i, zero: __m128i, max: __m128i) -> __m128i {
    return _mm_max_epi16(_mm_min_epi16(u, max), zero);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_predict_hbd_ssse3_body<
    _F0: Fn(isize) -> u16,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(isize, i64),
    _F3: Fn(isize, __m128i),
>(
    (_op0, _op1, dst_stride): (_F0, _F1, i32),
    (_op2, _op3, alpha_q3, height, width, bd): (_F2, _F3, i32, i32, i32, i32),
) {
    let mut dst: isize = 0;
    let alpha_sign: __m128i = _mm_set1_epi16(alpha_q3 as i16);
    let alpha_q12: __m128i = _mm_slli_epi16::<{ 9 }>(_mm_abs_epi16(alpha_sign));
    let dc_q0: __m128i = _mm_set1_epi16(_op0(dst) as i16);
    let max: __m128i = highbd_max_epi16(bd);
    let zeros: __m128i = _mm_setzero_si128();
    let mut row: isize = 0_isize;
    let mut row_end: isize = row + (((height * CFL_BUF_LINE_I128) as isize) * 16_isize);
    loop {
        let mut res: __m128i = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
            _op1((row) + (o) * 16_isize)
        });
        res = highbd_clamp_epi16(res, zeros, max);
        if width == 4 {
            _op2(dst * 2_isize, _mm_cvtsi128_si64(res));
        } else {
            _op3(dst * 2_isize, res);
        }
        if width >= 16 {
            let res_1: __m128i = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
                _op1((row + 16_isize) + (o) * 16_isize)
            });
            _op3(
                dst * 2_isize + 16_isize,
                highbd_clamp_epi16(res_1, zeros, max),
            );
        }
        if width == 32 {
            let res_2: __m128i = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
                _op1((row + 32_isize) + (o) * 16_isize)
            });
            _op3(
                (dst + 16_isize) * 2_isize,
                highbd_clamp_epi16(res_2, zeros, max),
            );
            let res_3: __m128i = predict_unclipped_body((alpha_q12, alpha_sign, dc_q0), |o| {
                _op1((row + 48_isize) + (o) * 16_isize)
            });
            _op3(
                (dst + 24_isize) * 2_isize,
                highbd_clamp_epi16(res_3, zeros, max),
            );
        }
        dst = dst + (dst_stride as isize);
        row = row + ((CFL_BUF_LINE_I128 as isize) * 16_isize);
        if !(row < row_end) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_ssse3(
    pred_buf_q3: *const i16,
    mut dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
    width: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_ssse3`.
    cfl_predict_hbd_ssse3_body(
        (_rd(dst.cast_const()), _rdu_b(pred_buf_q3), dst_stride),
        (_wru_b(dst), _wru_b(dst), alpha_q3, height, width, bd),
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_4x4_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_4x4_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 4, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_4x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_4x8_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 4, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_4x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_4x16_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 4, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x4_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_8x4_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_8x8_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_8x16_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_8x32_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_8x32_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 8, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x4_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_16x4_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 4);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_16x8_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_16x16_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_16x32_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_16x32_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 16, 32);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_32x8_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_32x8_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 32, 8);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_32x16_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_32x16_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 32, 16);
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_predict_hbd_32x32_ssse3(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`pred_buf_q3`, `dst`) are valid for the region and alignment accessed by `cfl_predict_hbd_32x32_ssse3`.
    cfl_predict_hbd_ssse3(pred_buf_q3, dst, dst_stride, alpha_q3, bd, 32, 32);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn cfl_get_predict_hbd_fn_ssse3_body(tx_size: u8) -> cfl_predict_hbd_fn {
    let mut pred: [cfl_predict_hbd_fn; (TX_SIZES_ALL) as usize] = [
        Some(cfl_predict_hbd_4x4_ssse3),
        Some(cfl_predict_hbd_8x8_ssse3),
        Some(cfl_predict_hbd_16x16_ssse3),
        Some(cfl_predict_hbd_32x32_ssse3),
        None,
        Some(cfl_predict_hbd_4x8_ssse3),
        Some(cfl_predict_hbd_8x4_ssse3),
        Some(cfl_predict_hbd_8x16_ssse3),
        Some(cfl_predict_hbd_16x8_ssse3),
        Some(cfl_predict_hbd_16x32_ssse3),
        Some(cfl_predict_hbd_32x16_ssse3),
        None,
        None,
        Some(cfl_predict_hbd_4x16_ssse3),
        Some(cfl_predict_hbd_16x4_ssse3),
        Some(cfl_predict_hbd_8x32_ssse3),
        Some(cfl_predict_hbd_32x8_ssse3),
        None,
        None,
    ];
    return pred[(tx_size as i32 % TX_SIZES_ALL) as usize];
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn cfl_get_predict_hbd_fn_ssse3(tx_size: u8) -> cfl_predict_hbd_fn {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and all invariants of `cfl_get_predict_hbd_fn_ssse3` hold.
    return cfl_get_predict_hbd_fn_ssse3_body(tx_size);
}
