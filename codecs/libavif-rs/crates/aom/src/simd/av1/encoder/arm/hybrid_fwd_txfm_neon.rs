/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/encoder/arm/hybrid_fwd_txfm_neon.c
// (ADR 0056). Intrinsic sequence, helper structure, and names follow the
// original. C locals that the original leaves uninitialized start zeroed here.
use crate::simd::aom_dsp__arm__mem_neon::{
    ld_s16x4_at, st_s32x4_uninit_at, strided_row_off, strided_slice_bounds,
};
use crate::types::tran_low_t;
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

// aom_dsp/txfm_common.h
const UNIT_QUANT_SHIFT: i32 = 2;

#[inline]
#[target_feature(enable = "neon")]
fn transpose4x4(in_: &[int16x8_t; 2]) -> [int16x4_t; 4] {
    let b0: int32x4x2_t = vtrnq_s32(vreinterpretq_s32_s16(in_[0]), vreinterpretq_s32_s16(in_[1]));
    let c0: int16x4x2_t = vtrn_s16(
        vreinterpret_s16_s32(vget_low_s32(b0.0)),
        vreinterpret_s16_s32(vget_high_s32(b0.0)),
    );
    let c1: int16x4x2_t = vtrn_s16(
        vreinterpret_s16_s32(vget_low_s32(b0.1)),
        vreinterpret_s16_s32(vget_high_s32(b0.1)),
    );
    [c0.0, c0.1, c1.0, c1.1]
}

#[inline]
#[target_feature(enable = "neon")]
fn fwht4x4_core(rows: [int16x4_t; 4]) -> [int32x4_t; 4] {
    let [mut a1, mut b1, mut c1, mut d1] = rows;

    // Row transforms.
    a1 = vadd_s16(a1, b1);
    d1 = vsub_s16(d1, c1);
    let mut e = vhsub_s16(a1, d1);
    b1 = vsub_s16(e, b1);
    c1 = vsub_s16(e, c1);
    a1 = vsub_s16(a1, c1);
    d1 = vadd_s16(d1, b1);

    let x = [vcombine_s16(a1, c1), vcombine_s16(d1, b1)];
    let [mut a1, mut b1, mut c1, mut d1] = transpose4x4(&x);

    // Row transforms.
    a1 = vadd_s16(a1, b1);
    d1 = vsub_s16(d1, c1);
    e = vhsub_s16(a1, d1);
    b1 = vsub_s16(e, b1);
    c1 = vsub_s16(e, c1);
    a1 = vsub_s16(a1, c1);
    d1 = vadd_s16(d1, b1);

    [
        vshll_n_s16::<UNIT_QUANT_SHIFT>(a1),
        vshll_n_s16::<UNIT_QUANT_SHIFT>(c1),
        vshll_n_s16::<UNIT_QUANT_SHIFT>(d1),
        vshll_n_s16::<UNIT_QUANT_SHIFT>(b1),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn fwht4x4_slice(
    input: &[i16],
    first_row: usize,
    stride: isize,
    output: &mut [MaybeUninit<tran_low_t>; 16],
) {
    let rows = core::array::from_fn(|r| ld_s16x4_at(input, strided_row_off(first_row, r, stride)));
    let out = fwht4x4_core(rows);
    for (i, &v) in out.iter().enumerate() {
        st_s32x4_uninit_at(output, i * 4, v);
    }
}

// SAFETY: caller guarantees `input` points to 4 readable rows of 4 `i16`
// values separated by `stride`, and `output` points to 16 writable (possibly
// uninitialized) `tran_low_t` values not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwht4x4_neon(
    input: *const i16,
    output: *mut tran_low_t,
    stride: i32,
) {
    let (base, first, len) = strided_slice_bounds(4, stride as isize, 4);
    let src = core::slice::from_raw_parts(input.offset(base), len);
    let dst = &mut *output.cast::<[MaybeUninit<tran_low_t>; 16]>();
    fwht4x4_slice(src, first, stride as isize, dst);
}
