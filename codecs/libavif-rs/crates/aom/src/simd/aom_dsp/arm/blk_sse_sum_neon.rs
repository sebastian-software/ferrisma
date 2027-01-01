/*
 * Copyright (c) 2023, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/arm/blk_sse_sum_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original.
use crate::simd::aom_dsp__arm__mem_neon::{
    load_s16x4, load_s16x8, row_arr, Plane2D,
};
use core::arch::aarch64::*;

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_4xh_neon(data: Plane2D<'_, i16>) -> (i32, i64) {
    let mut sum: int32x4_t = vdupq_n_s32(0);
    let mut sse: int32x4_t = vdupq_n_s32(0);

    for r in (0..data.height()).step_by(2) {
        let d: int16x8_t = vcombine_s16(
            load_s16x4(row_arr(&data, r)),
            load_s16x4(row_arr(&data, r + 1)),
        );

        sum = vpadalq_s16(sum, d);

        sse = vmlal_s16(sse, vget_low_s16(d), vget_low_s16(d));
        sse = vmlal_s16(sse, vget_high_s16(d), vget_high_s16(d));
    }

    (vaddvq_s32(sum), vaddlvq_s32(sse))
}

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_8xh_neon(data: Plane2D<'_, i16>) -> (i32, i64) {
    let mut sum: int32x4_t = vdupq_n_s32(0);
    let mut sse: int32x4_t = vdupq_n_s32(0);

    // Input is 12-bit wide, so we can add up to 127 squared elements in a signed
    // 32-bits element. Since we're accumulating into an int32x4_t and the maximum
    // value for bh is 32, we don't have to worry about sse overflowing.
    for r in 0..data.height() {
        let d: int16x8_t = load_s16x8(row_arr(&data, r));

        sum = vpadalq_s16(sum, d);

        sse = vmlal_s16(sse, vget_low_s16(d), vget_low_s16(d));
        sse = vmlal_s16(sse, vget_high_s16(d), vget_high_s16(d));
    }

    (vaddvq_s32(sum), vaddlvq_s32(sse))
}

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_large_neon(data: Plane2D<'_, i16>) -> (i32, i64) {
    let mut sum: int32x4_t = vdupq_n_s32(0);
    let mut sse: int64x2_t = vdupq_n_s64(0);

    // Input is 12-bit wide, so we can add up to 127 squared elements in a signed
    // 32-bits element. Since we're accumulating into an int32x4_t vector that
    // means we can process up to (127*4)/bw rows before we need to widen to
    // 64 bits.
    let (bw, bh) = (data.width(), data.height());
    let i_limit = ((127 * 4) / bw).max(1);

    let mut i = 0;
    while i < bh {
        let end = bh.min(i + i_limit);
        let mut sse_s32: int32x4_t = vdupq_n_s32(0);
        for r in i..end {
            for c in data.row(r).as_chunks::<8>().0 {
                let d: int16x8_t = load_s16x8(c);

                sum = vpadalq_s16(sum, d);

                sse_s32 = vmlal_s16(sse_s32, vget_low_s16(d), vget_low_s16(d));
                sse_s32 = vmlal_s16(sse_s32, vget_high_s16(d), vget_high_s16(d));
            }
        }

        sse = vpadalq_s32(sse, sse_s32);
        i = end;
    }

    (vaddvq_s32(sum), vaddvq_s64(sse))
}

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_plane(data: Plane2D<'_, i16>) -> (i32, i64) {
    match data.width() {
        4 => get_blk_sse_sum_4xh_neon(data),
        8 => get_blk_sse_sum_8xh_neon(data),
        bw => {
            debug_assert!(bw % 8 == 0);
            get_blk_sse_sum_large_neon(data)
        }
    }
}

// SAFETY: caller guarantees `x_sum` and `x2_sum` are valid for writes,
// `bh > 0` (and even when `bw == 4`), `bw` is 4 or a positive multiple of 8,
// and `data` points to `bh` readable rows of `bw` `i16` values at `stride`.
pub unsafe extern "C-unwind" fn aom_get_blk_sse_sum_neon(
    data: *const i16,
    stride: i32,
    bw: i32,
    bh: i32,
    x_sum: *mut i32,
    x2_sum: *mut i64,
) {
    let plane = Plane2D::from_raw(data, stride as isize, bw as usize, bh as usize);
    (*x_sum, *x2_sum) = get_blk_sse_sum_plane(plane);
}
