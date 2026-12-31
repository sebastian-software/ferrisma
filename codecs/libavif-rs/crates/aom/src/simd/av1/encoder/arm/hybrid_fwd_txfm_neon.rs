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
use crate::types::tran_low_t;
use core::arch::aarch64::*;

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

// SAFETY: caller guarantees `input` points to 4 readable rows of 4 `i16`
// values separated by `stride`, and `output` points to 16 writable (possibly
// uninitialized) `tran_low_t` values not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwht4x4_neon(
    input: *const i16,
    output: *mut tran_low_t,
    stride: i32,
) {
    let rows = [
        vld1_s16(input),
        vld1_s16(input.offset(stride as isize)),
        vld1_s16(input.offset((2 * stride) as isize)),
        vld1_s16(input.offset((3 * stride) as isize)),
    ];
    let out = fwht4x4_core(rows);
    vst1q_s32(output, out[0]);
    vst1q_s32(output.add(4), out[1]);
    vst1q_s32(output.add(8), out[2]);
    vst1q_s32(output.add(12), out[3]);
}
