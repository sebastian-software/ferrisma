/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/blk_sse_sum.c.

#[inline]
fn blk_sse_sum_row(row: &[i16]) -> (i32, i64) {
    let mut sum: i32 = 0;
    let mut sse: i64 = 0;
    for &v in row {
        let val = i32::from(v);
        sum = sum.wrapping_add(val);
        sse = sse.wrapping_add(i64::from(val.wrapping_mul(val)));
    }
    (sum, sse)
}

// SAFETY: caller guarantees `x_sum` and `x2_sum` are valid for writes (they may
// be uninitialized) and, when `bw > 0 && bh > 0`, `data` points to `bh`
// readable rows of `bw` `i16` values at `stride`.
pub unsafe extern "C-unwind" fn aom_get_blk_sse_sum_c(
    data: *const i16,
    stride: i32,
    bw: i32,
    bh: i32,
    x_sum: *mut i32,
    x2_sum: *mut i64,
) {
    let mut sum: i32 = 0;
    let mut sse: i64 = 0;
    if bw > 0 && bh > 0 {
        let bw = bw as usize;
        for i in 0..bh as isize {
            let row = core::slice::from_raw_parts(data.offset(i * stride as isize), bw);
            let (rs, r2) = blk_sse_sum_row(row);
            sum = sum.wrapping_add(rs);
            sse = sse.wrapping_add(r2);
        }
    }
    x_sum.write(sum);
    x2_sum.write(sse);
}
