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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_blk_sse_sum_c")]
pub unsafe extern "C-unwind" fn aom_get_blk_sse_sum_c(
    mut data: *const i16,
    stride: i32,
    bw: i32,
    bh: i32,
    x_sum: *mut i32,
    x2_sum: *mut i64,
) {
    *x_sum = 0;
    *x2_sum = 0 as i64;
    let mut i: i32 = 0;
    while i < bh {
        let mut j: i32 = 0;
        while j < bw {
            let val: i32 = *data.offset(j as isize) as i32;
            *x_sum += val;
            *x2_sum += (val * val) as i64;
            j += 1;
        }
        data = data.offset(stride as isize);
        i += 1;
    }
}
