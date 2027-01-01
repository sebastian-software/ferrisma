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

// Translated by hand from upstream/aom/av1/common/x86/cdef_block_sse4.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse4.1.
//
// The C file starts with
//
//   #include "aom_dsp/aom_simd.h"
//   #define SIMD_FUNC(name) name##_sse4_1
//   #include "av1/common/cdef_block_simd.h"
//
// and so instantiates the same cdef_block_simd.h template as
// cdef_block_avx2.c (see cdef_block_avx2.rs), with SIMD_FUNC(name) spelled out
// as name_sse4_1. Without __AVX2__, aom_dsp/simd/v256_intrinsics_x86.h takes
// its v256 from aom_dsp/simd/v256_intrinsics_v128.h (a pair of v128), so the
// template's v256 calls resolve to
// crate::simd::aom_dsp__simd__v256_intrinsics_v128 here; its v128 and v64
// calls resolve to the same translations as in the AVX2 instantiation (the
// headers test only __SSSE3__ and __SSE4_1__). The template half below is the
// one in cdef_block_avx2.rs with only those two things changed: the names and
// #[target_feature(enable = "sse4.1")]. The functions that cdef_block_sse4.c
// itself defines follow in the second half.
//
// The header's static helpers carry #[target_feature(enable = "sse4.1")]
// like the rest of the file. CDEF_INLINE and SIMD_INLINE (static
// AOM_FORCE_INLINE outside 32-bit MSVC) become `#[inline]`. C `static` /
// `static inline` functions are private. The scalar helpers get_msb()
// (aom_ports/bitops.h), AOMMAX (aom_dsp/aom_dsp_common.h) and cdef_dir()
// (cdef_block.h) come from the modules named after their headers; the
// cdef_block.h constants are defined below, as in cdef_block_avx2.rs.
//
// cdef_find_dir_dual_sse4_1 calls cdef_find_dir through its RTCD pointer, as
// the C does (config/av1_rtcd.h makes the bare name the pointer).
use core::ffi::c_void;

use crate::aom_dsp::aom_dsp_common::AOMMAX;
use crate::aom_ports::bitops::get_msb;
use crate::av1::common::av1_rtcd::cdef_find_dir;
use crate::av1::common::cdef_block::{cdef_dir, cdef_pri_taps, cdef_sec_taps};
use crate::simd::aom_dsp__simd__v128_intrinsics_x86::*;
use crate::simd::aom_dsp__simd__v256_intrinsics_v128::*;
use crate::simd::aom_dsp__simd__v64_intrinsics_x86::*;

// av1/common/cdef_block.h (MAX_SB_SIZE_LOG2 = 7 from av1/common/enums.h):
// CDEF_BSTRIDE = ALIGN_POWER_OF_TWO((1 << MAX_SB_SIZE_LOG2) + 2 * CDEF_HBORDER, 3)
const CDEF_BSTRIDE: i32 = 144;
// av1/common/cdef_block.h
const CDEF_VERY_LARGE: i32 = 0x4000;

// ---------------------------------------------------------------------------
// av1/common/cdef_block_simd.h, instantiated with SIMD_FUNC(name) name##_sse4_1
// ---------------------------------------------------------------------------

/* partial A is a 16-bit vector of the form:
   [x8 x7 x6 x5 x4 x3 x2 x1] and partial B has the form:
   [0  y1 y2 y3 y4 y5 y6 y7].
   This function computes (x1^2+y1^2)*C1 + (x2^2+y2^2)*C2 + ...
   (x7^2+y2^7)*C7 + (x8^2+0^2)*C8 where the C1..C8 constants are in const1
   and const2. */
#[inline]
#[target_feature(enable = "sse4.1")]
fn fold_mul_and_sum(mut partiala: v128, mut partialb: v128, const1: v128,
                           const2: v128) -> v128 {
    let tmp: v128;
    /* Reverse partial B. */
    partialb = v128_shuffle_8(partialb,
                              v128_from_32(0x0f0e0100, 0x03020504, 0x07060908, 0x0b0a0d0c));
    /* Interleave the x and y values of identical indices and pair x8 with 0. */
    tmp = partiala;
    partiala = v128_ziplo_16(partialb, partiala);
    partialb = v128_ziphi_16(partialb, tmp);
    /* Square and add the corresponding x and y values. */
    partiala = v128_madd_s16(partiala, partiala);
    partialb = v128_madd_s16(partialb, partialb);
    /* Multiply by constant. */
    partiala = v128_mullo_s32(partiala, const1);
    partialb = v128_mullo_s32(partialb, const2);
    /* Sum all results. */
    partiala = v128_add_32(partiala, partialb);
    partiala
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn hsum4(mut x0: v128, mut x1: v128, mut x2: v128, mut x3: v128) -> v128 {
    let t0 = v128_ziplo_32(x1, x0);
    let t1 = v128_ziplo_32(x3, x2);
    let t2 = v128_ziphi_32(x1, x0);
    let t3 = v128_ziphi_32(x3, x2);
    x0 = v128_ziplo_64(t1, t0);
    x1 = v128_ziphi_64(t1, t0);
    x2 = v128_ziplo_64(t3, t2);
    x3 = v128_ziphi_64(t3, t2);
    v128_add_32(v128_add_32(x0, x1), v128_add_32(x2, x3))
}

/* Computes cost for directions 0, 5, 6 and 7. We can call this function again
   to compute the remaining directions. */
#[inline]
#[target_feature(enable = "sse4.1")]
fn compute_directions_sse4(lines: &[v128; 8]) -> (v128, [i32; 4]) {
    let mut partial4a = v128_shl_n_byte::<14>(lines[0]);
    let mut partial4b = v128_shr_n_byte::<2>(lines[0]);
    partial4a = v128_add_16(partial4a, v128_shl_n_byte::<12>(lines[1]));
    partial4b = v128_add_16(partial4b, v128_shr_n_byte::<4>(lines[1]));
    let mut tmp = v128_add_16(lines[0], lines[1]);
    let mut partial5a = v128_shl_n_byte::<10>(tmp);
    let mut partial5b = v128_shr_n_byte::<6>(tmp);
    let mut partial7a = v128_shl_n_byte::<4>(tmp);
    let mut partial7b = v128_shr_n_byte::<12>(tmp);
    let mut partial6 = tmp;

    /* Partial sums for lines 2 and 3. */
    partial4a = v128_add_16(partial4a, v128_shl_n_byte::<10>(lines[2]));
    partial4b = v128_add_16(partial4b, v128_shr_n_byte::<6>(lines[2]));
    partial4a = v128_add_16(partial4a, v128_shl_n_byte::<8>(lines[3]));
    partial4b = v128_add_16(partial4b, v128_shr_n_byte::<8>(lines[3]));
    tmp = v128_add_16(lines[2], lines[3]);
    partial5a = v128_add_16(partial5a, v128_shl_n_byte::<8>(tmp));
    partial5b = v128_add_16(partial5b, v128_shr_n_byte::<8>(tmp));
    partial7a = v128_add_16(partial7a, v128_shl_n_byte::<6>(tmp));
    partial7b = v128_add_16(partial7b, v128_shr_n_byte::<10>(tmp));
    partial6 = v128_add_16(partial6, tmp);

    /* Partial sums for lines 4 and 5. */
    partial4a = v128_add_16(partial4a, v128_shl_n_byte::<6>(lines[4]));
    partial4b = v128_add_16(partial4b, v128_shr_n_byte::<10>(lines[4]));
    partial4a = v128_add_16(partial4a, v128_shl_n_byte::<4>(lines[5]));
    partial4b = v128_add_16(partial4b, v128_shr_n_byte::<12>(lines[5]));
    tmp = v128_add_16(lines[4], lines[5]);
    partial5a = v128_add_16(partial5a, v128_shl_n_byte::<6>(tmp));
    partial5b = v128_add_16(partial5b, v128_shr_n_byte::<10>(tmp));
    partial7a = v128_add_16(partial7a, v128_shl_n_byte::<8>(tmp));
    partial7b = v128_add_16(partial7b, v128_shr_n_byte::<8>(tmp));
    partial6 = v128_add_16(partial6, tmp);

    /* Partial sums for lines 6 and 7. */
    partial4a = v128_add_16(partial4a, v128_shl_n_byte::<2>(lines[6]));
    partial4b = v128_add_16(partial4b, v128_shr_n_byte::<14>(lines[6]));
    partial4a = v128_add_16(partial4a, lines[7]);
    tmp = v128_add_16(lines[6], lines[7]);
    partial5a = v128_add_16(partial5a, v128_shl_n_byte::<4>(tmp));
    partial5b = v128_add_16(partial5b, v128_shr_n_byte::<12>(tmp));
    partial7a = v128_add_16(partial7a, v128_shl_n_byte::<10>(tmp));
    partial7b = v128_add_16(partial7b, v128_shr_n_byte::<6>(tmp));
    partial6 = v128_add_16(partial6, tmp);

    /* Compute costs in terms of partial sums. */
    partial4a = fold_mul_and_sum(
        partial4a,
        partial4b,
        v128_from_32(210, 280, 420, 840),
        v128_from_32(105, 120, 140, 168),
    );
    partial7a = fold_mul_and_sum(
        partial7a,
        partial7b,
        v128_from_32(210, 420, 0, 0),
        v128_from_32(105, 105, 105, 140),
    );
    partial5a = fold_mul_and_sum(
        partial5a,
        partial5b,
        v128_from_32(210, 420, 0, 0),
        v128_from_32(105, 105, 105, 140),
    );
    partial6 = v128_madd_s16(partial6, partial6);
    partial6 = v128_mullo_s32(partial6, v128_dup_32(105));

    let res = hsum4(partial4a, partial5a, partial6, partial7a);
    let costs = [
        v128_low_u32(res) as i32,
        v128_low_u32(v128_shr_n_byte::<4>(res)) as i32,
        v128_low_u32(v128_shr_n_byte::<8>(res)) as i32,
        v128_low_u32(v128_shr_n_byte::<12>(res)) as i32,
    ];
    (res, costs)
}

/* transpose and reverse the order of the lines -- equivalent to a 90-degree
   counter-clockwise rotation of the pixels. */
#[inline]
#[target_feature(enable = "sse4.1")]
fn array_reverse_transpose_8x8_sse4(in_: &[v128; 8]) -> [v128; 8] {
    let tr0_0 = v128_ziplo_16(in_[1], in_[0]);
    let tr0_1 = v128_ziplo_16(in_[3], in_[2]);
    let tr0_2 = v128_ziphi_16(in_[1], in_[0]);
    let tr0_3 = v128_ziphi_16(in_[3], in_[2]);
    let tr0_4 = v128_ziplo_16(in_[5], in_[4]);
    let tr0_5 = v128_ziplo_16(in_[7], in_[6]);
    let tr0_6 = v128_ziphi_16(in_[5], in_[4]);
    let tr0_7 = v128_ziphi_16(in_[7], in_[6]);

    let tr1_0 = v128_ziplo_32(tr0_1, tr0_0);
    let tr1_1 = v128_ziplo_32(tr0_5, tr0_4);
    let tr1_2 = v128_ziphi_32(tr0_1, tr0_0);
    let tr1_3 = v128_ziphi_32(tr0_5, tr0_4);
    let tr1_4 = v128_ziplo_32(tr0_3, tr0_2);
    let tr1_5 = v128_ziplo_32(tr0_7, tr0_6);
    let tr1_6 = v128_ziphi_32(tr0_3, tr0_2);
    let tr1_7 = v128_ziphi_32(tr0_7, tr0_6);

    [
        v128_ziphi_64(tr1_7, tr1_6),
        v128_ziplo_64(tr1_7, tr1_6),
        v128_ziphi_64(tr1_5, tr1_4),
        v128_ziplo_64(tr1_5, tr1_4),
        v128_ziphi_64(tr1_3, tr1_2),
        v128_ziplo_64(tr1_3, tr1_2),
        v128_ziphi_64(tr1_1, tr1_0),
        v128_ziplo_64(tr1_1, tr1_0),
    ]
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn cdef_find_dir_lines_sse4(mut lines: [v128; 8], coeff_shift: i32) -> (i32, i32) {
    let bias = v128_dup_16(128);
    for line in &mut lines {
        *line = v128_sub_16(v128_shr_s16(*line, coeff_shift as u32), bias);
    }

    let (dir47, cost47) = compute_directions_sse4(&lines);
    let rot = array_reverse_transpose_8x8_sse4(&lines);
    let (dir03, cost03) = compute_directions_sse4(&rot);
    let cost = [
        cost03[0], cost03[1], cost03[2], cost03[3], cost47[0], cost47[1], cost47[2], cost47[3],
    ];

    let mut max = v128_max_s32(dir03, dir47);
    max = v128_max_s32(max, v128_align::<8>(max, max));
    max = v128_max_s32(max, v128_align::<4>(max, max));
    let best_cost = v128_low_u32(max) as i32;
    let t = v128_pack_s32_s16(v128_cmpeq_32(max, dir47), v128_cmpeq_32(max, dir03));
    let mask = v128_movemask_8(v128_pack_s16_s8(t, t)) as i32;
    let best_dir = get_msb((mask ^ (mask - 1)) as u32);
    let var = best_cost.wrapping_sub(cost[((best_dir + 4) & 7) as usize]) >> 10;
    (best_dir, var)
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn cdef_find_dir_sse4_1(
    img: *const u16,
    stride: i32,
    var: *mut i32,
    coeff_shift: i32,
) -> i32 {
    // SAFETY: caller guarantees `img` points to 8 readable, initialized rows of 8 `u16` samples
    // spaced by `stride`, and `var` is valid for a write.
    let lines = core::array::from_fn(|i| {
        v128_load_unaligned(img.offset(i as isize * stride as isize).cast())
    });
    let (best_dir, out_var) = cdef_find_dir_lines_sse4(lines, coeff_shift);
    *var = out_var;
    best_dir
}

// sign(a-b) * min(abs(a-b), max(0, threshold - (abs(a-b) >> adjdamp)))
#[inline]
#[target_feature(enable = "sse4.1")]
fn constrain16(a: v256, b: v256, threshold: u32, adjdamp: u32) -> v256 {
    let mut diff = v256_sub_16(a, b);
    let sign = v256_shr_n_s16::<15>(diff);
    diff = v256_abs_s16(diff);
    let s = v256_ssub_u16(v256_dup_16(threshold as u16), v256_shr_u16(diff, adjdamp));
    v256_xor(v256_add_16(sign, v256_min_s16(diff, s)), sign)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn get_max_4taps_sse4<const IS_LOWBD: bool>(
    t0: v256,
    t1: v256,
    t2: v256,
    t3: v256,
    mut max: v256,
    cdef_large_value_mask: v256,
) -> v256 {
    if IS_LOWBD {
        let mut max_u8 = v256_max_u8(t0, t1);
        max_u8 = v256_max_u8(max_u8, t2);
        max_u8 = v256_max_u8(max_u8, t3);
        max = v256_max_s16(max, v256_and(max_u8, cdef_large_value_mask));
    } else {
        max = v256_max_s16(max, v256_and(t0, cdef_large_value_mask));
        max = v256_max_s16(max, v256_and(t1, cdef_large_value_mask));
        max = v256_max_s16(max, v256_and(t2, cdef_large_value_mask));
        max = v256_max_s16(max, v256_and(t3, cdef_large_value_mask));
    }
    max
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
fn accum_pri_4taps_sse4<const IS_LOWBD: bool, const CLIP: bool>(
    row: v256,
    t0: v256,
    t1: v256,
    t2: v256,
    t3: v256,
    pri_strength: u32,
    pri_damping: u32,
    pri_weights: [i32; 2],
    cdef_large_value_mask: v256,
    sum: &mut v256,
    min: &mut v256,
    max: &mut v256,
) {
    let p0 = constrain16(t0, row, pri_strength, pri_damping);
    let p1 = constrain16(t1, row, pri_strength, pri_damping);
    *sum = v256_add_16(
        *sum,
        v256_mullo_s16(v256_dup_16(pri_weights[0] as u16), v256_add_16(p0, p1)),
    );
    let p2 = constrain16(t2, row, pri_strength, pri_damping);
    let p3 = constrain16(t3, row, pri_strength, pri_damping);
    *sum = v256_add_16(
        *sum,
        v256_mullo_s16(v256_dup_16(pri_weights[1] as u16), v256_add_16(p2, p3)),
    );
    if CLIP {
        *max = get_max_4taps_sse4::<IS_LOWBD>(t0, t1, t2, t3, *max, cdef_large_value_mask);
        *min = v256_min_s16(*min, t0);
        *min = v256_min_s16(*min, t1);
        *min = v256_min_s16(*min, t2);
        *min = v256_min_s16(*min, t3);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
fn accum_sec_4taps_sse4<const IS_LOWBD: bool, const CLIP: bool>(
    row: v256,
    t0: v256,
    t1: v256,
    t2: v256,
    t3: v256,
    sec_strength: u32,
    sec_damping: u32,
    weight: i32,
    cdef_large_value_mask: v256,
    sum: &mut v256,
    min: &mut v256,
    max: &mut v256,
) {
    let p0 = constrain16(t0, row, sec_strength, sec_damping);
    let p1 = constrain16(t1, row, sec_strength, sec_damping);
    let p2 = constrain16(t2, row, sec_strength, sec_damping);
    let p3 = constrain16(t3, row, sec_strength, sec_damping);
    *sum = v256_add_16(
        *sum,
        v256_mullo_s16(
            v256_dup_16(weight as u16),
            v256_add_16(v256_add_16(p0, p1), v256_add_16(p2, p3)),
        ),
    );
    if CLIP {
        *max = get_max_4taps_sse4::<IS_LOWBD>(t0, t1, t2, t3, *max, cdef_large_value_mask);
        *min = v256_min_s16(*min, t0);
        *min = v256_min_s16(*min, t1);
        *min = v256_min_s16(*min, t2);
        *min = v256_min_s16(*min, t3);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn finalize_filter_sse4<const APPLY_PRI: bool, const APPLY_SEC: bool>(
    row: v256,
    mut sum: v256,
    min: v256,
    max: v256,
) -> v256 {
    sum = v256_add_16(sum, v256_cmplt_s16(sum, v256_zero()));
    let mut res = v256_add_16(row, v256_shr_n_s16::<4>(v256_add_16(sum, v256_dup_16(8))));
    if APPLY_PRI && APPLY_SEC {
        res = v256_min_s16(v256_max_s16(res, min), max);
    }
    res
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
fn filter_block_4x4_core_sse4<const IS_LOWBD: bool, const APPLY_PRI: bool, const APPLY_SEC: bool>(
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    mut pri_damping: i32,
    mut sec_damping: i32,
    coeff_shift: i32,
    height: i32,
    mut load_aligned_v64: impl FnMut(i32) -> v64,
    mut load_unaligned_v64: impl FnMut(i32, i32) -> v64,
    mut store_u32: impl FnMut(i32, u32),
    mut store_v64: impl FnMut(i32, v64),
) {
    let po1 = cdef_dir(dir, 0);
    let po2 = cdef_dir(dir, 1);
    let s1o1 = cdef_dir(dir + 2, 0);
    let s1o2 = cdef_dir(dir + 2, 1);
    let s2o1 = cdef_dir(dir - 2, 0);
    let s2o2 = cdef_dir(dir - 2, 1);
    let pri_weights = cdef_pri_taps[((pri_strength >> coeff_shift) & 1) as usize];
    let sec_weights = cdef_sec_taps;
    let cdef_large_value_mask = v256_dup_16((!CDEF_VERY_LARGE) as u16);
    if APPLY_PRI && pri_strength != 0 {
        pri_damping = AOMMAX(0, pri_damping - get_msb(pri_strength as u32));
    }
    if APPLY_SEC && sec_strength != 0 {
        sec_damping = AOMMAX(0, sec_damping - get_msb(sec_strength as u32));
    }
    let mut load_tap = |base_row: i32, off: i32| -> v256 {
        v256_from_v64(
            load_unaligned_v64(base_row + 0, off),
            load_unaligned_v64(base_row + 1, off),
            load_unaligned_v64(base_row + 2, off),
            load_unaligned_v64(base_row + 3, off),
        )
    };
    let mut i: i32 = 0;
    while i < height {
        let row = v256_from_v64(
            load_aligned_v64(i + 0),
            load_aligned_v64(i + 1),
            load_aligned_v64(i + 2),
            load_aligned_v64(i + 3),
        );
        let mut sum = v256_zero();
        let mut min = row;
        let mut max = row;
        if APPLY_PRI {
            let t0 = load_tap(i, po1);
            let t1 = load_tap(i, -po1);
            let t2 = load_tap(i, po2);
            let t3 = load_tap(i, -po2);
            accum_pri_4taps_sse4::<IS_LOWBD, APPLY_SEC>(
                row,
                t0,
                t1,
                t2,
                t3,
                pri_strength as u32,
                pri_damping as u32,
                pri_weights,
                cdef_large_value_mask,
                &mut sum,
                &mut min,
                &mut max,
            );
        }
        if APPLY_SEC {
            let t0 = load_tap(i, s1o1);
            let t1 = load_tap(i, -s1o1);
            let t2 = load_tap(i, s2o1);
            let t3 = load_tap(i, -s2o1);
            accum_sec_4taps_sse4::<IS_LOWBD, APPLY_PRI>(
                row,
                t0,
                t1,
                t2,
                t3,
                sec_strength as u32,
                sec_damping as u32,
                sec_weights[0],
                cdef_large_value_mask,
                &mut sum,
                &mut min,
                &mut max,
            );
            let t4 = load_tap(i, s1o2);
            let t5 = load_tap(i, -s1o2);
            let t6 = load_tap(i, s2o2);
            let t7 = load_tap(i, -s2o2);
            accum_sec_4taps_sse4::<IS_LOWBD, APPLY_PRI>(
                row,
                t4,
                t5,
                t6,
                t7,
                sec_strength as u32,
                sec_damping as u32,
                sec_weights[1],
                cdef_large_value_mask,
                &mut sum,
                &mut min,
                &mut max,
            );
        }
        let res = finalize_filter_sse4::<APPLY_PRI, APPLY_SEC>(row, sum, min, max);
        if IS_LOWBD {
            let res_128 = v256_low_v128(v256_pack_s16_u8(res, res));
            store_u32(i + 0, v64_high_u32(v128_high_v64(res_128)));
            store_u32(i + 1, v64_low_u32(v128_high_v64(res_128)));
            store_u32(i + 2, v64_high_u32(v128_low_v64(res_128)));
            store_u32(i + 3, v64_low_u32(v128_low_v64(res_128)));
        } else {
            store_v64(i + 0, v128_high_v64(v256_high_v128(res)));
            store_v64(i + 1, v128_low_v64(v256_high_v128(res)));
            store_v64(i + 2, v128_high_v64(v256_low_v128(res)));
            store_v64(i + 3, v128_low_v64(v256_low_v128(res)));
        }
        i += 4;
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
fn filter_block_8x8_core_sse4<const IS_LOWBD: bool, const APPLY_PRI: bool, const APPLY_SEC: bool>(
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    mut pri_damping: i32,
    mut sec_damping: i32,
    coeff_shift: i32,
    height: i32,
    mut load_aligned_v128: impl FnMut(i32) -> v128,
    mut load_unaligned_v128: impl FnMut(i32, i32) -> v128,
    mut store_v64: impl FnMut(i32, v64),
    mut store_v128: impl FnMut(i32, v128),
) {
    let po1 = cdef_dir(dir, 0);
    let po2 = cdef_dir(dir, 1);
    let s1o1 = cdef_dir(dir + 2, 0);
    let s1o2 = cdef_dir(dir + 2, 1);
    let s2o1 = cdef_dir(dir - 2, 0);
    let s2o2 = cdef_dir(dir - 2, 1);
    let pri_weights = cdef_pri_taps[((pri_strength >> coeff_shift) & 1) as usize];
    let sec_weights = cdef_sec_taps;
    let cdef_large_value_mask = v256_dup_16((!CDEF_VERY_LARGE) as u16);
    if APPLY_PRI && pri_strength != 0 {
        pri_damping = AOMMAX(0, pri_damping - get_msb(pri_strength as u32));
    }
    if APPLY_SEC && sec_strength != 0 {
        sec_damping = AOMMAX(0, sec_damping - get_msb(sec_strength as u32));
    }
    let mut load_tap = |base_row: i32, off: i32| -> v256 {
        v256_from_v128(
            load_unaligned_v128(base_row + 0, off),
            load_unaligned_v128(base_row + 1, off),
        )
    };
    let mut i: i32 = 0;
    while i < height {
        let row = v256_from_v128(load_aligned_v128(i), load_aligned_v128(i + 1));
        let mut sum = v256_zero();
        let mut min = row;
        let mut max = row;
        if APPLY_PRI {
            let t0 = load_tap(i, po1);
            let t1 = load_tap(i, -po1);
            let t2 = load_tap(i, po2);
            let t3 = load_tap(i, -po2);
            accum_pri_4taps_sse4::<IS_LOWBD, APPLY_SEC>(
                row,
                t0,
                t1,
                t2,
                t3,
                pri_strength as u32,
                pri_damping as u32,
                pri_weights,
                cdef_large_value_mask,
                &mut sum,
                &mut min,
                &mut max,
            );
        }
        if APPLY_SEC {
            let t0 = load_tap(i, s1o1);
            let t1 = load_tap(i, -s1o1);
            let t2 = load_tap(i, s2o1);
            let t3 = load_tap(i, -s2o1);
            accum_sec_4taps_sse4::<IS_LOWBD, APPLY_PRI>(
                row,
                t0,
                t1,
                t2,
                t3,
                sec_strength as u32,
                sec_damping as u32,
                sec_weights[0],
                cdef_large_value_mask,
                &mut sum,
                &mut min,
                &mut max,
            );
            let t4 = load_tap(i, s1o2);
            let t5 = load_tap(i, -s1o2);
            let t6 = load_tap(i, s2o2);
            let t7 = load_tap(i, -s2o2);
            accum_sec_4taps_sse4::<IS_LOWBD, APPLY_PRI>(
                row,
                t4,
                t5,
                t6,
                t7,
                sec_strength as u32,
                sec_damping as u32,
                sec_weights[1],
                cdef_large_value_mask,
                &mut sum,
                &mut min,
                &mut max,
            );
        }
        let res = finalize_filter_sse4::<APPLY_PRI, APPLY_SEC>(row, sum, min, max);
        if IS_LOWBD {
            let res_128 = v256_low_v128(v256_pack_s16_u8(res, res));
            store_v64(i, v128_high_v64(res_128));
            store_v64(i + 1, v128_low_v64(res_128));
        } else {
            store_v128(i, v256_high_v128(res));
            store_v128(i + 1, v256_low_v128(res));
        }
        i += 2;
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn copy_block_4xh_core_sse4<const IS_LOWBD: bool>(
    height: i32,
    mut load_aligned_v64: impl FnMut(i32) -> v64,
    mut store_u32: impl FnMut(i32, u32),
    mut store_v64: impl FnMut(i32, v64),
) {
    let mut i: i32 = 0;
    while i < height {
        let row0 = v128_from_v64(load_aligned_v64(i + 0), load_aligned_v64(i + 1));
        let row1 = v128_from_v64(load_aligned_v64(i + 2), load_aligned_v64(i + 3));
        if IS_LOWBD {
            let res_128 = v128_pack_s16_u8(row1, row0);
            store_u32(i + 0, v64_high_u32(v128_low_v64(res_128)));
            store_u32(i + 1, v64_low_u32(v128_low_v64(res_128)));
            store_u32(i + 2, v64_high_u32(v128_high_v64(res_128)));
            store_u32(i + 3, v64_low_u32(v128_high_v64(res_128)));
        } else {
            store_v64(i + 0, v128_high_v64(row0));
            store_v64(i + 1, v128_low_v64(row0));
            store_v64(i + 2, v128_high_v64(row1));
            store_v64(i + 3, v128_low_v64(row1));
        }
        i += 4;
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn copy_block_8xh_core_sse4<const IS_LOWBD: bool>(
    height: i32,
    mut load_aligned_v128: impl FnMut(i32) -> v128,
    mut store_v64: impl FnMut(i32, v64),
    mut store_v128: impl FnMut(i32, v128),
) {
    let mut i: i32 = 0;
    while i < height {
        let row0 = load_aligned_v128(i);
        let row1 = load_aligned_v128(i + 1);
        if IS_LOWBD {
            let res_128 = v128_pack_s16_u8(row1, row0);
            store_v64(i, v128_low_v64(res_128));
            store_v64(i + 1, v128_high_v64(res_128));
        } else {
            store_v128(i, row0);
            store_v128(i + 1, row1);
        }
        i += 2;
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
fn cdef_filter_dispatch_sse4<const IS_LOWBD: bool, const APPLY_PRI: bool, const APPLY_SEC: bool>(
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
    load_aligned_v64: impl FnMut(i32) -> v64,
    load_unaligned_v64: impl FnMut(i32, i32) -> v64,
    load_aligned_v128: impl FnMut(i32) -> v128,
    load_unaligned_v128: impl FnMut(i32, i32) -> v128,
    store_u32: impl FnMut(i32, u32),
    store_v64_dst8: impl FnMut(i32, v64),
    store_v64_dst16: impl FnMut(i32, v64),
    store_v128_dst16: impl FnMut(i32, v128),
) {
    if block_width == 8 {
        if APPLY_PRI || APPLY_SEC {
            filter_block_8x8_core_sse4::<IS_LOWBD, APPLY_PRI, APPLY_SEC>(
                pri_strength,
                sec_strength,
                dir,
                pri_damping,
                sec_damping,
                coeff_shift,
                block_height,
                load_aligned_v128,
                load_unaligned_v128,
                store_v64_dst8,
                store_v128_dst16,
            );
        } else {
            copy_block_8xh_core_sse4::<IS_LOWBD>(
                block_height,
                load_aligned_v128,
                store_v64_dst8,
                store_v128_dst16,
            );
        }
    } else if APPLY_PRI || APPLY_SEC {
        filter_block_4x4_core_sse4::<IS_LOWBD, APPLY_PRI, APPLY_SEC>(
            pri_strength,
            sec_strength,
            dir,
            pri_damping,
            sec_damping,
            coeff_shift,
            block_height,
            load_aligned_v64,
            load_unaligned_v64,
            store_u32,
            store_v64_dst16,
        );
    } else {
        copy_block_4xh_core_sse4::<IS_LOWBD>(
            block_height,
            load_aligned_v64,
            store_u32,
            store_v64_dst16,
        );
    }
}

macro_rules! cdef_filter_entry_sse4 {
    ($name:ident, $is_lowbd:literal, $apply_pri:literal, $apply_sec:literal) => {
        #[target_feature(enable = "sse4.1")]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $name(
            dest: *mut c_void,
            dstride: i32,
            in_: *const u16,
            pri_strength: i32,
            sec_strength: i32,
            dir: i32,
            pri_damping: i32,
            sec_damping: i32,
            coeff_shift: i32,
            block_width: i32,
            block_height: i32,
        ) {
            // SAFETY: caller guarantees `in_` sits inside a CDEF-padded buffer with
            // `CDEF_BSTRIDE` row stride (8-byte aligned for width 4, 16-byte aligned for
            // width 8) covering `block_height` rows of `block_width` `u16` samples plus
            // 2-pixel border on all sides whenever filtering, and `dest` has `block_height`
            // writable rows of `block_width` `u8` (when `$is_lowbd`) or `u16` samples at
            // `dstride` (4-byte/8-byte aligned for `u32_store_aligned`/`v64_store_aligned`)
            // not overlapping `in_`.
            let (dst8, dst16) = (dest as *mut u8, dest as *mut u16);
            cdef_filter_dispatch_sse4::<$is_lowbd, $apply_pri, $apply_sec>(
                pri_strength,
                sec_strength,
                dir,
                pri_damping,
                sec_damping,
                coeff_shift,
                block_width,
                block_height,
                |r| v64_load_aligned(in_.offset((r * CDEF_BSTRIDE) as isize).cast()),
                |r, off| v64_load_unaligned(in_.offset((r * CDEF_BSTRIDE + off) as isize).cast()),
                |r| v128_load_aligned(in_.offset((r * CDEF_BSTRIDE) as isize).cast()),
                |r, off| v128_load_unaligned(in_.offset((r * CDEF_BSTRIDE + off) as isize).cast()),
                |r, v| u32_store_aligned(dst8.offset((r * dstride) as isize).cast(), v),
                |r, v| v64_store_aligned(dst8.offset((r * dstride) as isize).cast(), v),
                |r, v| v64_store_aligned(dst16.offset((r * dstride) as isize).cast(), v),
                |r, v| v128_store_unaligned(dst16.offset((r * dstride) as isize).cast(), v),
            );
        }
    };
}

cdef_filter_entry_sse4!(cdef_filter_8_0_sse4_1, true, true, true);
cdef_filter_entry_sse4!(cdef_filter_8_1_sse4_1, true, true, false);
cdef_filter_entry_sse4!(cdef_filter_8_2_sse4_1, true, false, true);
cdef_filter_entry_sse4!(cdef_filter_8_3_sse4_1, true, false, false);
cdef_filter_entry_sse4!(cdef_filter_16_0_sse4_1, false, true, true);
cdef_filter_entry_sse4!(cdef_filter_16_1_sse4_1, false, true, false);
cdef_filter_entry_sse4!(cdef_filter_16_2_sse4_1, false, false, true);
cdef_filter_entry_sse4!(cdef_filter_16_3_sse4_1, false, false, false);

#[inline]
#[target_feature(enable = "sse4.1")]
fn cdef_copy_rect8_16bit_to_16bit_core_sse4(
    width: i32,
    height: i32,
    mut load128: impl FnMut(i32, i32) -> v128,
    mut store128: impl FnMut(i32, i32, v128),
    mut copy1: impl FnMut(i32, i32),
) {
    let mut i: i32 = 0;
    while i < height {
        let mut j: i32 = 0;
        while j < (width & !0x7) {
            let row = load128(i, j);
            store128(i, j, row);
            j += 8;
        }
        while j < width {
            copy1(i, j);
            j += 1;
        }
        i += 1;
    }
}

// #if CONFIG_AV1_HIGHBITDEPTH (enabled in both translated profiles)
#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn cdef_copy_rect8_16bit_to_16bit_sse4_1(
    dst: *mut u16,
    dstride: i32,
    src: *const u16,
    sstride: i32,
    width: i32,
    height: i32,
) {
    // SAFETY: caller guarantees `src` has `height` readable, initialized rows of `width` `u16`
    // samples at `sstride`, and `dst` has `height` writable rows of `width` `u16` slots at
    // `dstride` not overlapping `src`.
    cdef_copy_rect8_16bit_to_16bit_core_sse4(
        width,
        height,
        |i, j| v128_load_unaligned(src.offset((i * sstride + j) as isize).cast()),
        |i, j, v| v128_store_unaligned(dst.offset((i * dstride + j) as isize).cast(), v),
        |i, j| *dst.offset((i * dstride + j) as isize) = *src.offset((i * sstride + j) as isize),
    );
}

// ---------------------------------------------------------------------------
// av1/common/x86/cdef_block_sse4.c
// ---------------------------------------------------------------------------

#[target_feature(enable = "sse4.1")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn cdef_find_dir_dual_sse4_1(
    img1: *const u16,
    img2: *const u16,
    stride: i32,
    var_out_1st: *mut i32,
    var_out_2nd: *mut i32,
    coeff_shift: i32,
    out_dir_1st_8x8: *mut i32,
    out_dir_2nd_8x8: *mut i32,
) {
    // SAFETY: caller guarantees `img1` and `img2` each point to 8 readable, initialized rows of
    // 8 `u16` samples at `stride`, and `var_out_1st`, `var_out_2nd`, `out_dir_1st_8x8`, and
    // `out_dir_2nd_8x8` are each valid for writes.
    let find_dir = cdef_find_dir.expect("non-null function pointer");
    *out_dir_1st_8x8 = find_dir(img1, stride, var_out_1st, coeff_shift);
    *out_dir_2nd_8x8 = find_dir(img2, stride, var_out_2nd, coeff_shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn cdef_copy_rect8_8bit_to_16bit_core_sse4(
    width: i32,
    height: i32,
    mut load64: impl FnMut(i32, i32) -> v64,
    mut store128: impl FnMut(i32, i32, v128),
    mut copy1: impl FnMut(i32, i32),
) {
    for i in 0..height {
        let mut j = 0;
        while j < (width & !0x7) {
            let row = load64(i, j);
            store128(i, j, v128_unpack_u8_s16(row));
            j += 8;
        }
        while j < width {
            copy1(i, j);
            j += 1;
        }
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn cdef_copy_rect8_8bit_to_16bit_sse4_1(
    dst: *mut u16,
    dstride: i32,
    src: *const u8,
    sstride: i32,
    width: i32,
    height: i32,
) {
    // SAFETY: caller guarantees `src` has `height` readable, initialized rows of `width` `u8`
    // samples at `sstride`, and `dst` has `height` writable rows of `width` `u16` slots at
    // `dstride` not overlapping `src`.
    cdef_copy_rect8_8bit_to_16bit_core_sse4(
        width,
        height,
        |i, j| v64_load_unaligned(src.offset((i * sstride + j) as isize).cast()),
        |i, j, v| v128_store_unaligned(dst.offset((i * dstride + j) as isize).cast(), v),
        |i, j| *dst.offset((i * dstride + j) as isize) = *src.offset((i * sstride + j) as isize) as u16,
    );
}
