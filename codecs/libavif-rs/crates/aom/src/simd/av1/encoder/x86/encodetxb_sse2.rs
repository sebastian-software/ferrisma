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
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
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
fn load_levels_4x4x5_sse2_ref_body(
    (stride, level): (i32, &mut [__m128i; 5]),
    _op0: impl Fn(isize, i32) -> __m128i,
    _op1: impl Fn(isize) -> isize,
) {
    level[0] = _op0(1_isize, stride);
    level[1] = _op0(stride as isize, stride);
    level[2] = _op0(_op1(0_isize), stride);
    level[3] = _op0(_op1(1_isize), stride);
    level[4] = _op0(_op1(2_isize), stride);
}

#[inline]
#[target_feature(enable = "sse2")]
unsafe fn load_levels_4x4x5_sse2_ref(
    src: *const u8,
    stride: i32,
    offsets: *const isize,
    level: &mut [__m128i; 5],
) {
    // SAFETY: Caller guarantees x86-64 `sse2` is available and pointer arguments (`src`, `offsets`) are valid for the region and alignment accessed by `load_levels_4x4x5_sse2_ref`.
    load_levels_4x4x5_sse2_ref_body(
        (stride, level),
        |o0, a1| unsafe { load_8bit_4x4_to_1_reg_sse2(src.offset(o0) as *const _, a1) },
        _rd(offsets),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_levels_8x2x5_sse2_ref_body(
    (stride, level): (i32, &mut [__m128i; 5]),
    _op0: impl Fn(isize, i32) -> __m128i,
    _op1: impl Fn(isize) -> isize,
) {
    level[0] = _op0(1_isize, stride);
    level[1] = _op0(stride as isize, stride);
    level[2] = _op0(_op1(0_isize), stride);
    level[3] = _op0(_op1(1_isize), stride);
    level[4] = _op0(_op1(2_isize), stride);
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
    load_levels_8x2x5_sse2_ref_body(
        (stride, level),
        |o0, a1| unsafe { load_8bit_8x2_to_1_reg_sse2(src.offset(o0) as *const _, a1) },
        _rd(offsets),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn load_levels_16x1x5_sse2_ref_body(
    (stride, level): (i32, &mut [__m128i; 5]),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> isize,
) {
    level[0] = _op0(1_isize);
    level[1] = _op0(stride as isize);
    level[2] = _op0(_op1(0_isize));
    level[3] = _op0(_op1(1_isize));
    level[4] = _op0(_op1(2_isize));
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
    load_levels_16x1x5_sse2_ref_body((stride, level), _rdu(src), _rd(offsets));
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
fn get_4_nz_map_contexts_2d_body(
    width: i32,
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize, i8),
) {
    let mut levels: isize = 0;
    let stride: i32 = 4 + TX_PAD_HOR;
    let pos_to_offset_large: __m128i = _mm_set1_epi8(21);
    let mut pos_to_offset: __m128i = if width == 4 {
        _mm_setr_epi8(0, 1, 6, 6, 1, 6, 6, 21, 6, 6, 21, 21, 6, 21, 21, 21)
    } else {
        _mm_setr_epi8(0, 16, 16, 16, 16, 16, 16, 16, 6, 6, 21, 21, 6, 21, 21, 21)
    };
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut cc: isize = 0_isize;
    let mut col: i32 = width;
    debug_assert!(!(width % 4 != 0));
    loop {
        _op0(levels, stride, 0_isize, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _op1(cc, count);
        pos_to_offset = pos_to_offset_large;
        levels = levels + ((4 * stride) as isize);
        cc = cc + 16_isize;
        col -= 4;
        if !(col != 0) {
            break;
        }
    }
    _op2(0_isize, 0);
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
    get_4_nz_map_contexts_2d_body(
        width,
        |o0, a1, o2, a3| unsafe {
            load_levels_4x4x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
        _wr(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_4_nz_map_contexts_ver_body(
    width: i32,
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
) {
    let mut levels: isize = 0;
    let mut coeff_contexts: isize = 0;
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
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = width;
    debug_assert!(!(width % 4 != 0));
    loop {
        _op0(levels, stride, 0_isize, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _op1(coeff_contexts, count);
        levels = levels + ((4 * stride) as isize);
        coeff_contexts = coeff_contexts + 16_isize;
        col -= 4;
        if !(col != 0) {
            break;
        }
    }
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
    get_4_nz_map_contexts_ver_body(
        width,
        |o0, a1, o2, a3| unsafe {
            load_levels_4x4x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_4_nz_map_contexts_hor_body(
    width: i32,
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
) {
    let mut levels: isize = 0;
    let mut coeff_contexts: isize = 0;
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
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = width;
    debug_assert!(!(width % 4 != 0));
    loop {
        _op0(levels, stride, 0_isize, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _op1(coeff_contexts, count);
        pos_to_offset = pos_to_offset_large;
        levels = levels + ((4 * stride) as isize);
        coeff_contexts = coeff_contexts + 16_isize;
        col -= 4;
        if !(col != 0) {
            break;
        }
    }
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
    get_4_nz_map_contexts_hor_body(
        width,
        |o0, a1, o2, a3| unsafe {
            load_levels_4x4x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_8_coeff_contexts_2d_body(
    width: i32,
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize, i8),
) {
    let mut levels: isize = 0;
    let stride: i32 = 8 + TX_PAD_HOR;
    let mut cc: isize = 0_isize;
    let mut col: i32 = width;
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut pos_to_offset: [__m128i; 3] = [_mm_setzero_si128(); 3];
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
    loop {
        _op0(levels, stride, 0_isize, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset[0]);
        _op1(cc, count);
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        levels = levels + ((2 * stride) as isize);
        cc = cc + 16_isize;
        col -= 2;
        if !(col != 0) {
            break;
        }
    }
    _op2(0_isize, 0);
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
    get_8_coeff_contexts_2d_body(
        width,
        |o0, a1, o2, a3| unsafe {
            load_levels_8x2x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
        _wr(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_8_coeff_contexts_ver_body(
    width: i32,
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
) {
    let mut levels: isize = 0;
    let mut coeff_contexts: isize = 0;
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
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    debug_assert!(!(width % 2 != 0));
    loop {
        _op0(levels, stride, 0_isize, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _op1(coeff_contexts, count);
        levels = levels + ((2 * stride) as isize);
        coeff_contexts = coeff_contexts + 16_isize;
        col -= 2;
        if !(col != 0) {
            break;
        }
    }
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
    get_8_coeff_contexts_ver_body(
        width,
        |o0, a1, o2, a3| unsafe {
            load_levels_8x2x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_8_coeff_contexts_hor_body(
    width: i32,
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
) {
    let mut levels: isize = 0;
    let mut coeff_contexts: isize = 0;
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
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    debug_assert!(!(width % 2 != 0));
    loop {
        _op0(levels, stride, 0_isize, &mut level);
        count = get_coeff_contexts_kernel_sse2_core(&mut level);
        count = _mm_add_epi8(count, pos_to_offset);
        _op1(coeff_contexts, count);
        pos_to_offset = pos_to_offset_large;
        levels = levels + ((2 * stride) as isize);
        coeff_contexts = coeff_contexts + 16_isize;
        col -= 2;
        if !(col != 0) {
            break;
        }
    }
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
    get_8_coeff_contexts_hor_body(
        width,
        |o0, a1, o2, a3| unsafe {
            load_levels_8x2x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_2d_body(
    (real_width, real_height, width, height): (i32, i32, i32, i32),
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
    _op2: impl Fn(isize, i8),
) {
    let mut levels: isize = 0;
    let stride: i32 = height + TX_PAD_HOR;
    let mut cc: isize = 0_isize;
    let mut col: i32 = width;
    let mut pos_to_offset: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut pos_to_offset_large: [__m128i; 3] = [_mm_setzero_si128(); 3];
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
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
    loop {
        let mut h: i32 = height;
        loop {
            _op0(levels, stride, 0_isize, &mut level);
            count = get_coeff_contexts_kernel_sse2_core(&mut level);
            count = _mm_add_epi8(count, pos_to_offset[0]);
            _op1(cc, count);
            levels = levels + 16_isize;
            cc = cc + 16_isize;
            h -= 16;
            pos_to_offset[0] = pos_to_offset_large[0];
            if !(h != 0) {
                break;
            }
        }
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        pos_to_offset[2] = pos_to_offset[3];
        pos_to_offset[3] = pos_to_offset[4];
        pos_to_offset_large[0] = pos_to_offset_large[1];
        pos_to_offset_large[1] = pos_to_offset_large[2];
        levels = levels + (TX_PAD_HOR as isize);
        col -= 1;
        if !(col != 0) {
            break;
        }
    }
    _op2(0_isize, 0);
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
    get_16n_coeff_contexts_2d_body(
        (real_width, real_height, width, height),
        |o0, a1, o2, a3| unsafe {
            load_levels_16x1x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
        _wr(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_ver_body(
    (width, height): (i32, i32),
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
) {
    let mut levels: isize = 0;
    let mut coeff_contexts: isize = 0;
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
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = width;
    debug_assert!(!(height % 16 != 0));
    loop {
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
        loop {
            _op0(levels, stride, 0_isize, &mut level);
            count = get_coeff_contexts_kernel_sse2_core(&mut level);
            count = _mm_add_epi8(count, pos_to_offset);
            _op1(coeff_contexts, count);
            pos_to_offset = pos_to_offset_large;
            levels = levels + 16_isize;
            coeff_contexts = coeff_contexts + 16_isize;
            h -= 16;
            if !(h != 0) {
                break;
            }
        }
        levels = levels + (TX_PAD_HOR as isize);
        col -= 1;
        if !(col != 0) {
            break;
        }
    }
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
    get_16n_coeff_contexts_ver_body(
        (width, height),
        |o0, a1, o2, a3| unsafe {
            load_levels_16x1x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
    );
}

#[inline]
#[target_feature(enable = "sse2")]
fn get_16n_coeff_contexts_hor_body(
    (width, height): (i32, i32),
    _op0: impl Fn(isize, i32, isize, &mut [__m128i; 5]),
    _op1: impl Fn(isize, __m128i),
) {
    let mut levels: isize = 0;
    let mut coeff_contexts: isize = 0;
    let stride: i32 = height + TX_PAD_HOR;
    let mut pos_to_offset: [__m128i; 3] = [_mm_setzero_si128(); 3];
    let mut count: __m128i;
    let mut level: [__m128i; 5] = [_mm_setzero_si128(); 5];
    let mut col: i32 = width;
    debug_assert!(!(height % 16 != 0));
    pos_to_offset[0] = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 0) as i8);
    pos_to_offset[1] = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 5) as i8);
    pos_to_offset[2] = _mm_set1_epi8((SIG_COEF_CONTEXTS_2D + 10) as i8);
    loop {
        let mut h: i32 = height;
        loop {
            _op0(levels, stride, 0_isize, &mut level);
            count = get_coeff_contexts_kernel_sse2_core(&mut level);
            count = _mm_add_epi8(count, pos_to_offset[0]);
            _op1(coeff_contexts, count);
            levels = levels + 16_isize;
            coeff_contexts = coeff_contexts + 16_isize;
            h -= 16;
            if !(h != 0) {
                break;
            }
        }
        pos_to_offset[0] = pos_to_offset[1];
        pos_to_offset[1] = pos_to_offset[2];
        levels = levels + (TX_PAD_HOR as isize);
        col -= 1;
        if !(col != 0) {
            break;
        }
    }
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
    get_16n_coeff_contexts_hor_body(
        (width, height),
        |o0, a1, o2, a3| unsafe {
            load_levels_16x1x5_sse2_ref(levels.offset(o0), a1, offsets.offset(o2), a3)
        },
        _wra(coeff_contexts),
    );
}

// Note: levels[] must be in the range [0, 127], inclusive.
#[inline]
#[target_feature(enable = "sse2")]
fn av1_get_nz_map_contexts_sse2_body<_F0: Fn(isize, i8), _F1: Fn(isize) -> i16>(
    (_op0, _op10, tx_class, tx_size, eob): (_F0, _F1, u8, u8, i32),
    _op1: impl Fn(i32, &[isize], isize),
    _op2: impl Fn(i32, &[isize], isize),
    _op3: impl Fn(i32, i32, i32, i32, &[isize], isize),
    _op4: impl Fn(i32, &[isize], isize),
    _op5: impl Fn(i32, &[isize], isize),
    _op6: impl Fn(i32, i32, &[isize], isize),
    _op7: impl Fn(i32, &[isize], isize),
    _op8: impl Fn(i32, &[isize], isize),
    _op9: impl Fn(i32, i32, &[isize], isize),
) {
    let last_idx: i32 = eob - 1;
    if !(last_idx != 0) {
        _op0(0_isize, 0);
        return;
    }
    let real_width: i32 = tx_size_wide[tx_size as usize];
    let real_height: i32 = tx_size_high[tx_size as usize];
    let width: i32 = get_txb_wide(tx_size);
    let height: i32 = get_txb_high(tx_size);
    let stride: i32 = height + TX_PAD_HOR;
    let mut offsets: [isize; 3] = [0; 3];
    // coeff_contexts must be 16 byte aligned.
    debug_assert!(!(0_isize as isize & 0xf != 0));
    if (tx_class as i32) == TX_CLASS_2D as i32 {
        offsets[0] = (0 * stride + 2) as isize;
        offsets[1] = (1 * stride + 1) as isize;
        offsets[2] = (2 * stride + 0) as isize;
        if height == 4 {
            _op1(width, &offsets[..], 0_isize);
        } else if height == 8 {
            _op2(width, &offsets[..], 0_isize);
        } else if height == 16 {
            _op3(
                real_width,
                real_height,
                width,
                height,
                &offsets[..],
                0_isize,
            );
        } else {
            _op3(
                real_width,
                real_height,
                width,
                height,
                &offsets[..],
                0_isize,
            );
        }
    } else if (tx_class as i32) == TX_CLASS_HORIZ as i32 {
        offsets[0] = (2 * stride) as isize;
        offsets[1] = (3 * stride) as isize;
        offsets[2] = (4 * stride) as isize;
        if height == 4 {
            _op4(width, &offsets[..], 0_isize);
        } else if height == 8 {
            _op5(width, &offsets[..], 0_isize);
        } else {
            _op6(width, height, &offsets[..], 0_isize);
        }
    } else {
        // TX_CLASS_VERT
        offsets[0] = 2;
        offsets[1] = 3;
        offsets[2] = 4;
        if height == 4 {
            _op7(width, &offsets[..], 0_isize);
        } else if height == 8 {
            _op8(width, &offsets[..], 0_isize);
        } else {
            _op9(width, height, &offsets[..], 0_isize);
        }
    }
    let bhl: i32 = get_txb_bhl(tx_size);
    let pos: i32 = _op10(last_idx as isize) as i32;
    if last_idx <= (width << bhl) / 8 {
        _op0(pos as isize, 1);
    } else if last_idx <= (width << bhl) / 4 {
        _op0(pos as isize, 2);
    } else {
        _op0(pos as isize, 3);
    }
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
    av1_get_nz_map_contexts_sse2_body(
        (_wr(coeff_contexts), _rd(scan), tx_class, tx_size, eob),
        |a1, a2, o2| unsafe {
            get_4_nz_map_contexts_2d(levels, a1, a2.as_ptr().offset(o2), coeff_contexts)
        },
        |a1, a2, o2| unsafe {
            get_8_coeff_contexts_2d(levels, a1, a2.as_ptr().offset(o2), coeff_contexts)
        },
        |a1, a2, a3, a4, a5, o5| unsafe {
            get_16n_coeff_contexts_2d(
                levels,
                a1,
                a2,
                a3,
                a4,
                a5.as_ptr().offset(o5),
                coeff_contexts,
            )
        },
        |a1, a2, o2| unsafe {
            get_4_nz_map_contexts_hor(levels, a1, a2.as_ptr().offset(o2), coeff_contexts)
        },
        |a1, a2, o2| unsafe {
            get_8_coeff_contexts_hor(levels, a1, a2.as_ptr().offset(o2), coeff_contexts)
        },
        |a1, a2, a3, o3| unsafe {
            get_16n_coeff_contexts_hor(levels, a1, a2, a3.as_ptr().offset(o3), coeff_contexts)
        },
        |a1, a2, o2| unsafe {
            get_4_nz_map_contexts_ver(levels, a1, a2.as_ptr().offset(o2), coeff_contexts)
        },
        |a1, a2, o2| unsafe {
            get_8_coeff_contexts_ver(levels, a1, a2.as_ptr().offset(o2), coeff_contexts)
        },
        |a1, a2, a3, o3| unsafe {
            get_16n_coeff_contexts_ver(levels, a1, a2, a3.as_ptr().offset(o3), coeff_contexts)
        },
    );
}
