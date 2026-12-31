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
use crate::simd::aom_dsp__arm__mem_neon::{ld_s16x4_at, ld_s16x8_at, plane_span};
use core::arch::aarch64::*;

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_4xh_neon(
    bh: i32,
    mut load_pair: impl FnMut(isize) -> int16x8_t,
) -> (i32, i64) {
    let mut row: isize = 0;
    let mut i: i32 = bh;
    let mut sum: int32x4_t = vdupq_n_s32(0);
    let mut sse: int32x4_t = vdupq_n_s32(0);

    loop {
        let d: int16x8_t = load_pair(row);

        sum = vpadalq_s16(sum, d);

        sse = vmlal_s16(sse, vget_low_s16(d), vget_low_s16(d));
        sse = vmlal_s16(sse, vget_high_s16(d), vget_high_s16(d));

        row += 2;
        i -= 2;
        if i == 0 {
            break;
        }
    }

    (vaddvq_s32(sum), vaddlvq_s32(sse))
}

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_8xh_neon(
    bh: i32,
    mut load_row: impl FnMut(isize) -> int16x8_t,
) -> (i32, i64) {
    let mut row: isize = 0;
    let mut i: i32 = bh;
    let mut sum: int32x4_t = vdupq_n_s32(0);
    let mut sse: int32x4_t = vdupq_n_s32(0);

    // Input is 12-bit wide, so we can add up to 127 squared elements in a signed
    // 32-bits element. Since we're accumulating into an int32x4_t and the maximum
    // value for bh is 32, we don't have to worry about sse overflowing.
    loop {
        let d: int16x8_t = load_row(row);

        sum = vpadalq_s16(sum, d);

        sse = vmlal_s16(sse, vget_low_s16(d), vget_low_s16(d));
        sse = vmlal_s16(sse, vget_high_s16(d), vget_high_s16(d));

        row += 1;
        i -= 1;
        if i == 0 {
            break;
        }
    }

    (vaddvq_s32(sum), vaddlvq_s32(sse))
}

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_large_neon(
    bw: i32,
    bh: i32,
    mut load_chunk: impl FnMut(isize, isize) -> int16x8_t,
) -> (i32, i64) {
    let mut sum: int32x4_t = vdupq_n_s32(0);
    let mut sse: int64x2_t = vdupq_n_s64(0);

    // Input is 12-bit wide, so we can add up to 127 squared elements in a signed
    // 32-bits element. Since we're accumulating into an int32x4_t vector that
    // means we can process up to (127*4)/bw rows before we need to widen to
    // 64 bits.
    let i_limit: i32 = (127 * 4) / bw;
    let mut i_tmp: i32 = if bh > i_limit { i_limit } else { bh };

    let mut i: i32 = 0;
    loop {
        let mut sse_s32: int32x4_t = vdupq_n_s32(0);
        loop {
            let mut j: i32 = bw;
            let mut col: isize = 0;
            loop {
                let d: int16x8_t = load_chunk(i as isize, col);

                sum = vpadalq_s16(sum, d);

                sse_s32 = vmlal_s16(sse_s32, vget_low_s16(d), vget_low_s16(d));
                sse_s32 = vmlal_s16(sse_s32, vget_high_s16(d), vget_high_s16(d));

                col += 8;
                j -= 8;
                if j == 0 {
                    break;
                }
            }

            i += 1;
            if !(i < i_tmp && i < bh) {
                break;
            }
        }

        sse = vpadalq_s32(sse, sse_s32);
        i_tmp += i_limit;
        if !(i < bh) {
            break;
        }
    }

    (vaddvq_s32(sum), vaddvq_s64(sse))
}

#[inline]
#[target_feature(enable = "neon")]
fn get_blk_sse_sum_slice(data: &[i16], stride: usize, bw: i32, bh: i32) -> (i32, i64) {
    if bw == 4 {
        get_blk_sse_sum_4xh_neon(bh, |r| {
            let r = r as usize;
            vcombine_s16(
                ld_s16x4_at(data, r * stride),
                ld_s16x4_at(data, (r + 1) * stride),
            )
        })
    } else if bw == 8 {
        get_blk_sse_sum_8xh_neon(bh, |r| ld_s16x8_at(data, r as usize * stride))
    } else {
        debug_assert!(bw % 8 == 0);
        get_blk_sse_sum_large_neon(bw, bh, |r, c| {
            ld_s16x8_at(data, r as usize * stride + c as usize)
        })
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
    let s = stride as usize;
    let slice = core::slice::from_raw_parts(data, plane_span(bh as usize, s, bw as usize));
    (*x_sum, *x2_sum) = get_blk_sse_sum_slice(slice, s, bw, bh);
}
