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

// Translated from upstream/aom/av1/encoder/x86/encodetxb_sse2.c (ADR 0056, ADR 0058).
// Upstream compiles it with -msse2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// The TX_PAD_HOR, SIG_COEF_CONTEXTS_2D and TX_CLASS constants were transcribed by
// hand (tools/x86_c2r/parts/txb_common_sse2.hand.rs).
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

use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::common::txb_common::{get_txb_bhl, get_txb_high, get_txb_wide};
use crate::simd::aom_dsp__x86__mem_sse2::{
    load_8bit_4x4_to_1_reg_sse2, load_8bit_8x2_to_1_reg_sse2,
};
use core::arch::x86_64::*;

// From av1/common/enums.h and av1/common/entropy.h.
const TX_PAD_HOR: i32 = 4;
const SIG_COEF_CONTEXTS_2D: i32 = 26;
const TX_CLASS_2D: u8 = 0;
const TX_CLASS_HORIZ: u8 = 1;
const TX_CLASS_VERT: u8 = 2;

// SSE2
#[inline]
#[target_feature(enable = "sse2")]
unsafe fn load_levels_4x4x5_sse2_ref(
    src: *const u8,
    stride: i32,
    offsets: *const isize,
    level: &mut [__m128i; 5],
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `offsets`) are valid for the region and alignment accessed by `load_levels_4x4x5_sse2_ref`.
    level[0] = load_8bit_4x4_to_1_reg_sse2(src.offset(1) as *const core::ffi::c_void, stride);
    level[1] = load_8bit_4x4_to_1_reg_sse2(
        src.offset(stride as isize) as *const core::ffi::c_void,
        stride,
    );
    level[2] =
        load_8bit_4x4_to_1_reg_sse2(src.offset(*offsets) as *const core::ffi::c_void, stride);
    level[3] = load_8bit_4x4_to_1_reg_sse2(
        src.offset(*offsets.offset(1)) as *const core::ffi::c_void,
        stride,
    );
    level[4] = load_8bit_4x4_to_1_reg_sse2(
        src.offset(*offsets.offset(2)) as *const core::ffi::c_void,
        stride,
    );
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn load_levels_8x2x5_sse2_ref(
    src: *const u8,
    stride: i32,
    offsets: *const isize,
    level: &mut [__m128i; 5],
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `offsets`) are valid for the region and alignment accessed by `load_levels_8x2x5_sse2_ref`.
    level[0] = load_8bit_8x2_to_1_reg_sse2(src.offset(1) as *const core::ffi::c_void, stride);
    level[1] = load_8bit_8x2_to_1_reg_sse2(
        src.offset(stride as isize) as *const core::ffi::c_void,
        stride,
    );
    level[2] =
        load_8bit_8x2_to_1_reg_sse2(src.offset(*offsets) as *const core::ffi::c_void, stride);
    level[3] = load_8bit_8x2_to_1_reg_sse2(
        src.offset(*offsets.offset(1)) as *const core::ffi::c_void,
        stride,
    );
    level[4] = load_8bit_8x2_to_1_reg_sse2(
        src.offset(*offsets.offset(2)) as *const core::ffi::c_void,
        stride,
    );
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn load_levels_16x1x5_sse2_ref(
    src: *const u8,
    stride: i32,
    offsets: *const isize,
    level: &mut [__m128i; 5],
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `offsets`) are valid for the region and alignment accessed by `load_levels_16x1x5_sse2_ref`.
    level[0] = _mm_loadu_si128(src.offset(1) as *mut __m128i as *const __m128i);
    level[1] = _mm_loadu_si128(src.offset(stride as isize) as *mut __m128i as *const __m128i);
    level[2] = _mm_loadu_si128(src.offset(*offsets) as *mut __m128i as *const __m128i);
    level[3] = _mm_loadu_si128(src.offset(*offsets.offset(1)) as *mut __m128i as *const __m128i);
    level[4] = _mm_loadu_si128(src.offset(*offsets.offset(2)) as *mut __m128i as *const __m128i);
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_coeff_contexts_kernel_sse2_core(level: &mut [__m128i; 5]) -> __m128i {
    let const_3: __m128i = _mm_set1_epi8(3);
    let const_4: __m128i = _mm_set1_epi8(4);
    let mut count: __m128i;
    count = _mm_min_epu8(level[0], const_3);
    level[1] = _mm_min_epu8(level[1], const_3);
    level[2] = _mm_min_epu8(level[2], const_3);
    level[3] = _mm_min_epu8(level[3], const_3);
    level[4] = _mm_min_epu8(level[4], const_3);
    count = _mm_add_epi8(count, level[1]);
    count = _mm_add_epi8(count, level[2]);
    count = _mm_add_epi8(count, level[3]);
    count = _mm_add_epi8(count, level[4]);
    count = _mm_avg_epu8(count, _mm_setzero_si128());
    count = _mm_min_epu8(count, const_4);
    return count;
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_4_nz_map_contexts_2d_simd_1(width: i32, _esc128: &mut [__m128i; 3], stride_out: &mut i32) {
    let stride: i32 = 4 + TX_PAD_HOR;
    let pos_to_offset_large: __m128i = _mm_set1_epi8(21);
    let mut pos_to_offset: __m128i = if width == 4 {
        _mm_setr_epi8(0, 1, 6, 6, 1, 6, 6, 21, 6, 6, 21, 21, 6, 21, 21, 21)
    } else {
        _mm_setr_epi8(0, 16, 16, 16, 16, 16, 16, 16, 6, 6, 21, 21, 6, 21, 21, 21)
    };
    let mut count: __m128i = _mm_setzero_si128();
    *_esc128 = [pos_to_offset_large, pos_to_offset, count];
    *stride_out = stride;
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_4_nz_map_contexts_2d(
    mut levels: *const u8,
    width: i32,
    offsets: *const isize,
    coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_4_nz_map_contexts_2d`.
    let mut _esc128 = [_mm_setzero_si128(); 3];
    let mut stride: i32 = 0;
    get_4_nz_map_contexts_2d_simd_1(width, &mut _esc128, &mut stride);
    let [mut pos_to_offset_large, mut pos_to_offset, mut count] = _esc128;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut cc: *mut i8 = coeff_contexts;
    let mut col: i32 = width;
    debug_assert!(!(width % 4 != 0));
    loop {
        load_levels_4x4x5_sse2_ref(levels, stride, offsets, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _mm_store_si128(cc as *mut __m128i, count);
        pos_to_offset = pos_to_offset_large;
        levels = levels.offset((4 * stride) as isize);
        cc = cc.offset(16);
        col -= 4;
        if !(col != 0) {
            break;
        }
    }
    *coeff_contexts = 0;
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_4_nz_map_contexts_ver_simd_1(
    stride_out: &mut i32,
    pos_to_offset_out: &mut __m128i,
    count_out: &mut __m128i,
) {
    let stride: i32 = 4 + TX_PAD_HOR;
    let pos_to_offset: __m128i = _mm_setr_epi8(
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
    );
    let mut count: __m128i = _mm_setzero_si128();
    *stride_out = stride;
    *pos_to_offset_out = pos_to_offset;
    *count_out = count;
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_4_nz_map_contexts_ver(
    mut levels: *const u8,
    width: i32,
    offsets: *const isize,
    mut coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_4_nz_map_contexts_ver`.
    let mut stride: i32 = 0;
    let mut pos_to_offset: __m128i = _mm_setzero_si128();
    let mut count: __m128i = _mm_setzero_si128();
    get_4_nz_map_contexts_ver_simd_1(&mut stride, &mut pos_to_offset, &mut count);
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = width;
    debug_assert!(!(width % 4 != 0));
    loop {
        load_levels_4x4x5_sse2_ref(levels, stride, offsets, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _mm_store_si128(coeff_contexts as *mut __m128i, count);
        levels = levels.offset((4 * stride) as isize);
        coeff_contexts = coeff_contexts.offset(16);
        col -= 4;
        if !(col != 0) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_4_nz_map_contexts_hor_simd_1(_esc128: &mut [__m128i; 3], stride_out: &mut i32) {
    let stride: i32 = 4 + TX_PAD_HOR;
    let pos_to_offset_large: __m128i = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 10) as i8);
    let mut pos_to_offset: __m128i = _mm_setr_epi8(
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
    );
    let mut count: __m128i = _mm_setzero_si128();
    *_esc128 = [pos_to_offset_large, pos_to_offset, count];
    *stride_out = stride;
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_4_nz_map_contexts_hor(
    mut levels: *const u8,
    width: i32,
    offsets: *const isize,
    mut coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_4_nz_map_contexts_hor`.
    let mut _esc128 = [_mm_setzero_si128(); 3];
    let mut stride: i32 = 0;
    get_4_nz_map_contexts_hor_simd_1(&mut _esc128, &mut stride);
    let [mut pos_to_offset_large, mut pos_to_offset, mut count] = _esc128;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = width;
    debug_assert!(!(width % 4 != 0));
    loop {
        load_levels_4x4x5_sse2_ref(levels, stride, offsets, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _mm_store_si128(coeff_contexts as *mut __m128i, count);
        pos_to_offset = pos_to_offset_large;
        levels = levels.offset((4 * stride) as isize);
        coeff_contexts = coeff_contexts.offset(16);
        col -= 4;
        if !(col != 0) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_8_coeff_contexts_2d_simd_1(pos_to_offset: &mut [__m128i; 3], width: i32) {
    debug_assert!(!(width % 2 != 0));
    if width == 8 {
        pos_to_offset[0] = _mm_setr_epi8(0, 1, 6, 6, 21, 21, 21, 21, 1, 6, 6, 21, 21, 21, 21, 21);
        pos_to_offset[1] =
            _mm_setr_epi8(6, 6, 21, 21, 21, 21, 21, 21, 6, 21, 21, 21, 21, 21, 21, 21);
    } else if width < 8 {
        pos_to_offset[0] =
            _mm_setr_epi8(0, 11, 6, 6, 21, 21, 21, 21, 11, 11, 6, 21, 21, 21, 21, 21);
        pos_to_offset[1] = _mm_setr_epi8(
            11, 11, 21, 21, 21, 21, 21, 21, 11, 11, 21, 21, 21, 21, 21, 21,
        );
    } else {
        pos_to_offset[0] = _mm_setr_epi8(
            0, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
        );
        pos_to_offset[1] =
            _mm_setr_epi8(6, 6, 21, 21, 21, 21, 21, 21, 6, 21, 21, 21, 21, 21, 21, 21);
    }
    pos_to_offset[2] = _mm_set1_epi8(21);
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_8_coeff_contexts_2d(
    mut levels: *const u8,
    width: i32,
    offsets: *const isize,
    coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_8_coeff_contexts_2d`.
    let stride: i32 = 8 + TX_PAD_HOR;
    let mut cc: *mut i8 = coeff_contexts;
    let mut col: i32 = width;
    let mut count: __m128i = _mm_setzero_si128();
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut pos_to_offset: [__m128i; 3] = [_mm_setzero_si128(); 3];
    get_8_coeff_contexts_2d_simd_1(&mut pos_to_offset, width);
    loop {
        load_levels_8x2x5_sse2_ref(levels, stride, offsets, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset[0]);
        _mm_store_si128(cc as *mut __m128i, count);
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        levels = levels.offset((2 * stride) as isize);
        cc = cc.offset(16);
        col -= 2;
        if !(col != 0) {
            break;
        }
    }
    *coeff_contexts = 0;
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_8_coeff_contexts_ver_simd_1(
    width: i32,
    stride_out: &mut i32,
    pos_to_offset_out: &mut __m128i,
    col_out: &mut i32,
) {
    let stride: i32 = 8 + TX_PAD_HOR;
    let pos_to_offset: __m128i = _mm_setr_epi8(
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
    );
    let mut col: i32 = width;
    *stride_out = stride;
    *pos_to_offset_out = pos_to_offset;
    *col_out = col;
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_8_coeff_contexts_ver(
    mut levels: *const u8,
    width: i32,
    offsets: *const isize,
    mut coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_8_coeff_contexts_ver`.
    let mut stride: i32 = 0;
    let mut pos_to_offset: __m128i = _mm_setzero_si128();
    let mut col: i32 = 0;
    get_8_coeff_contexts_ver_simd_1(width, &mut stride, &mut pos_to_offset, &mut col);
    let mut count: __m128i = _mm_setzero_si128();
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    debug_assert!(!(width % 2 != 0));
    loop {
        load_levels_8x2x5_sse2_ref(levels, stride, offsets, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _mm_store_si128(coeff_contexts as *mut __m128i, count);
        levels = levels.offset((2 * stride) as isize);
        coeff_contexts = coeff_contexts.offset(16);
        col -= 2;
        if !(col != 0) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_8_coeff_contexts_hor_simd_1(
    width: i32,
    _esc128: &mut [__m128i; 3],
    stride_out: &mut i32,
    col_out: &mut i32,
) {
    let stride: i32 = 8 + TX_PAD_HOR;
    let pos_to_offset_large: __m128i = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 10) as i8);
    let mut pos_to_offset: __m128i = _mm_setr_epi8(
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
    );
    let mut col: i32 = width;
    let mut count: __m128i = _mm_setzero_si128();
    *_esc128 = [pos_to_offset_large, pos_to_offset, count];
    *stride_out = stride;
    *col_out = col;
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_8_coeff_contexts_hor(
    mut levels: *const u8,
    width: i32,
    offsets: *const isize,
    mut coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_8_coeff_contexts_hor`.
    let mut _esc128 = [_mm_setzero_si128(); 3];
    let mut stride: i32 = 0;
    let mut col: i32 = 0;
    get_8_coeff_contexts_hor_simd_1(width, &mut _esc128, &mut stride, &mut col);
    let [mut pos_to_offset_large, mut pos_to_offset, mut count] = _esc128;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    debug_assert!(!(width % 2 != 0));
    loop {
        load_levels_8x2x5_sse2_ref(levels, stride, offsets, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _mm_store_si128(coeff_contexts as *mut __m128i, count);
        pos_to_offset = pos_to_offset_large;
        levels = levels.offset((2 * stride) as isize);
        coeff_contexts = coeff_contexts.offset(16);
        col -= 2;
        if !(col != 0) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_2d_simd_1(
    height: i32,
    pos_to_offset: &mut [__m128i; 5],
    pos_to_offset_large: &mut [__m128i; 3],
    real_height: i32,
    real_width: i32,
) {
    debug_assert!(!(height % 16 != 0));
    pos_to_offset_large[2] = _mm_set1_epi8(21);
    if real_width == real_height {
        pos_to_offset[0] =
            _mm_setr_epi8(0, 1, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21);
        pos_to_offset[1] =
            _mm_setr_epi8(1, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21);
        pos_to_offset[2] =
            _mm_setr_epi8(6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21);
        pos_to_offset[3] = _mm_setr_epi8(
            6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
        );
        pos_to_offset_large[1] = pos_to_offset_large[2];
        pos_to_offset_large[0] = pos_to_offset_large[1];
        pos_to_offset[4] = pos_to_offset_large[0];
    } else if real_width < real_height {
        pos_to_offset[0] =
            _mm_setr_epi8(0, 11, 6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21);
        pos_to_offset[1] = _mm_setr_epi8(
            11, 11, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
        );
        pos_to_offset[4] = _mm_setr_epi8(
            11, 11, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
        );
        pos_to_offset[3] = pos_to_offset[4];
        pos_to_offset[2] = pos_to_offset[3];
        pos_to_offset_large[1] = pos_to_offset_large[2];
        pos_to_offset_large[0] = pos_to_offset_large[1];
    } else {
        // real_width > real_height
        pos_to_offset[1] = _mm_setr_epi8(
            16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
        );
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[2] =
            _mm_setr_epi8(6, 6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21);
        pos_to_offset[3] = _mm_setr_epi8(
            6, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21,
        );
        pos_to_offset[4] = pos_to_offset_large[2];
        pos_to_offset_large[1] = _mm_set1_epi8(16);
        pos_to_offset_large[0] = pos_to_offset_large[1];
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_2d_simd_2(
    pos_to_offset: &mut [__m128i; 5],
    pos_to_offset_large: &mut [__m128i; 3],
) {
    pos_to_offset[0] = pos_to_offset[1];
    pos_to_offset[1] = pos_to_offset[2];
    pos_to_offset[2] = pos_to_offset[3];
    pos_to_offset[3] = pos_to_offset[4];
    pos_to_offset_large[0] = pos_to_offset_large[1];
    pos_to_offset_large[1] = pos_to_offset_large[2];
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_16n_coeff_contexts_2d(
    mut levels: *const u8,
    real_width: i32,
    real_height: i32,
    width: i32,
    height: i32,
    offsets: *const isize,
    coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_16n_coeff_contexts_2d`.
    let stride: i32 = height + TX_PAD_HOR;
    let mut cc: *mut i8 = coeff_contexts;
    let mut col: i32 = width;
    let mut pos_to_offset: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut pos_to_offset_large: [__m128i; 3] = [_mm_setzero_si128(); 3];
    let mut count: __m128i = _mm_setzero_si128();
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    get_16n_coeff_contexts_2d_simd_1(
        height,
        &mut pos_to_offset,
        &mut pos_to_offset_large,
        real_height,
        real_width,
    );
    loop {
        let mut h: i32 = height;
        loop {
            load_levels_16x1x5_sse2_ref(levels, stride, offsets, &mut level);
            count = get_coeff_contexts_kernel_sse2_core(&mut level);
            count = _mm_add_epi8(count, pos_to_offset[0]);
            _mm_store_si128(cc as *mut __m128i, count);
            levels = levels.offset(16);
            cc = cc.offset(16);
            h -= 16;
            pos_to_offset[0] = pos_to_offset_large[0];
            if !(h != 0) {
                break;
            }
        }
        get_16n_coeff_contexts_2d_simd_2(&mut pos_to_offset, &mut pos_to_offset_large);
        levels = levels.offset(TX_PAD_HOR as isize);
        col -= 1;
        if !(col != 0) {
            break;
        }
    }
    *coeff_contexts = 0;
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_ver_simd_1(
    height: i32,
    stride_out: &mut i32,
    pos_to_offset_large_out: &mut __m128i,
    count_out: &mut __m128i,
) {
    let stride: i32 = height + TX_PAD_HOR;
    let pos_to_offset_large: __m128i = _mm_setr_epi8(
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
    );
    let mut count: __m128i = _mm_setzero_si128();
    *stride_out = stride;
    *pos_to_offset_large_out = pos_to_offset_large;
    *count_out = count;
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_ver_simd_2(
    height: i32,
    pos_to_offset_out: &mut __m128i,
    h_out: &mut i32,
) {
    let mut pos_to_offset: __m128i = _mm_setr_epi8(
        (SIG_COEF_CONTEXTS_2D + 0) as i8,
        (SIG_COEF_CONTEXTS_2D + 5) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
        (SIG_COEF_CONTEXTS_2D + 10) as i8,
    );
    let mut h: i32 = height;
    *pos_to_offset_out = pos_to_offset;
    *h_out = h;
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_16n_coeff_contexts_ver(
    mut levels: *const u8,
    width: i32,
    height: i32,
    offsets: *const isize,
    mut coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_16n_coeff_contexts_ver`.
    let mut stride: i32 = 0;
    let mut pos_to_offset_large: __m128i = _mm_setzero_si128();
    let mut count: __m128i = _mm_setzero_si128();
    get_16n_coeff_contexts_ver_simd_1(height, &mut stride, &mut pos_to_offset_large, &mut count);
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = width;
    debug_assert!(!(height % 16 != 0));
    loop {
        let mut pos_to_offset: __m128i = _mm_setzero_si128();
        let mut h: i32 = 0;
        get_16n_coeff_contexts_ver_simd_2(height, &mut pos_to_offset, &mut h);
        loop {
            load_levels_16x1x5_sse2_ref(levels, stride, offsets, &mut level);
            count = get_coeff_contexts_kernel_sse2_core(&mut level);
            count = _mm_add_epi8(count, pos_to_offset);
            _mm_store_si128(coeff_contexts as *mut __m128i, count);
            pos_to_offset = pos_to_offset_large;
            levels = levels.offset(16);
            coeff_contexts = coeff_contexts.offset(16);
            h -= 16;
            if !(h != 0) {
                break;
            }
        }
        levels = levels.offset(TX_PAD_HOR as isize);
        col -= 1;
        if !(col != 0) {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_hor_simd_1(
    height: i32,
    pos_to_offset: &mut [__m128i; 3],
    width: i32,
    col_out: &mut i32,
) {
    let mut col: i32 = width;
    debug_assert!(!(height % 16 != 0));
    pos_to_offset[0] = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 0) as i8);
    pos_to_offset[1] = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 5) as i8);
    pos_to_offset[2] = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 10) as i8);
    *col_out = col;
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn get_16n_coeff_contexts_hor(
    mut levels: *const u8,
    width: i32,
    height: i32,
    offsets: *const isize,
    mut coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `offsets`, `coeff_contexts`) are valid for the region and alignment accessed by `get_16n_coeff_contexts_hor`.
    let stride: i32 = height + TX_PAD_HOR;
    let mut pos_to_offset: [__m128i; 3] = [_mm_setzero_si128(); 3];
    let mut count: __m128i = _mm_setzero_si128();
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = 0;
    get_16n_coeff_contexts_hor_simd_1(height, &mut pos_to_offset, width, &mut col);
    loop {
        let mut h: i32 = height;
        loop {
            load_levels_16x1x5_sse2_ref(levels, stride, offsets, &mut level);
            count = get_coeff_contexts_kernel_sse2_core(&mut level);
            count = _mm_add_epi8(count, pos_to_offset[0]);
            _mm_store_si128(coeff_contexts as *mut __m128i, count);
            levels = levels.offset(16);
            coeff_contexts = coeff_contexts.offset(16);
            h -= 16;
            if !(h != 0) {
                break;
            }
        }
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        levels = levels.offset(TX_PAD_HOR as isize);
        col -= 1;
        if !(col != 0) {
            break;
        }
    }
}

// Note: levels[] must be in the range [0, 127], inclusive.
#[inline]
#[target_feature(enable = "sse2")]
fn av1_get_nz_map_contexts_sse2_simd_1(offsets: &mut [isize; 3], stride: i32) {
    offsets[0] = (0 * stride + 2) as isize;
    offsets[1] = (1 * stride + 1) as isize;
    offsets[2] = (2 * stride + 0) as isize;
}

#[inline]
#[target_feature(enable = "sse2")]
fn av1_get_nz_map_contexts_sse2_simd_2(offsets: &mut [isize; 3], stride: i32) {
    offsets[0] = (2 * stride) as isize;
    offsets[1] = (3 * stride) as isize;
    offsets[2] = (4 * stride) as isize;
}

#[inline]
#[target_feature(enable = "sse2")]
fn av1_get_nz_map_contexts_sse2_simd_3(offsets: &mut [isize; 3]) {
    // TX_CLASS_VERT
    offsets[0] = 2;
    offsets[1] = 3;
    offsets[2] = 4;
}

#[target_feature(enable = "sse2")]
pub unsafe extern "C-unwind" fn av1_get_nz_map_contexts_sse2(
    levels: *const u8,
    scan: *const i16,
    eob: i32,
    tx_size: u8,
    tx_class: u8,
    coeff_contexts: *mut i8,
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`levels`, `scan`, `coeff_contexts`) are valid for the region and alignment accessed by `av1_get_nz_map_contexts_sse2`.
    let last_idx: i32 = eob - 1;
    if !(last_idx != 0) {
        *coeff_contexts = 0;
        return;
    }
    let real_width: i32 = tx_size_wide[tx_size as usize];
    let real_height: i32 = tx_size_high[tx_size as usize];
    let width: i32 = get_txb_wide(tx_size);
    let height: i32 = get_txb_high(tx_size);
    let stride: i32 = height + TX_PAD_HOR;
    let mut offsets: [isize; 3] = [0; 3];
    // coeff_contexts must be 16 byte aligned.
    debug_assert!(!(coeff_contexts as isize & 0xf != 0));
    if (tx_class as i32) == TX_CLASS_2D as i32 {
        av1_get_nz_map_contexts_sse2_simd_1(&mut offsets, stride);
        if height == 4 {
            get_4_nz_map_contexts_2d(
                levels,
                width,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        } else if height == 8 {
            get_8_coeff_contexts_2d(
                levels,
                width,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        } else if height == 16 {
            get_16n_coeff_contexts_2d(
                levels,
                real_width,
                real_height,
                width,
                height,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        } else {
            get_16n_coeff_contexts_2d(
                levels,
                real_width,
                real_height,
                width,
                height,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        }
    } else if (tx_class as i32) == TX_CLASS_HORIZ as i32 {
        av1_get_nz_map_contexts_sse2_simd_2(&mut offsets, stride);
        if height == 4 {
            get_4_nz_map_contexts_hor(
                levels,
                width,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        } else if height == 8 {
            get_8_coeff_contexts_hor(
                levels,
                width,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        } else {
            get_16n_coeff_contexts_hor(
                levels,
                width,
                height,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        }
    } else {
        av1_get_nz_map_contexts_sse2_simd_3(&mut offsets);
        if height == 4 {
            get_4_nz_map_contexts_ver(
                levels,
                width,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        } else if height == 8 {
            get_8_coeff_contexts_ver(
                levels,
                width,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        } else {
            get_16n_coeff_contexts_ver(
                levels,
                width,
                height,
                offsets.as_mut_ptr() as *const isize,
                coeff_contexts,
            );
        }
    }
    let bhl: i32 = get_txb_bhl(tx_size);
    let pos: i32 = *scan.offset(last_idx as isize) as i32;
    if last_idx <= (width << bhl) / 8 {
        *coeff_contexts.offset(pos as isize) = 1;
    } else if last_idx <= (width << bhl) / 4 {
        *coeff_contexts.offset(pos as isize) = 2;
    } else {
        *coeff_contexts.offset(pos as isize) = 3;
    }
}
