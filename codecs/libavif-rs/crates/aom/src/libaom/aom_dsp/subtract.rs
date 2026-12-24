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

// Ported from upstream/aom/aom_dsp/subtract.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_subtract_block_c")]
pub unsafe extern "C-unwind" fn aom_subtract_block_c(
    rows: i32,
    cols: i32,
    mut diff: *mut i16,
    diff_stride: isize,
    mut src: *const u8,
    src_stride: isize,
    mut pred: *const u8,
    pred_stride: isize,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    r = 0;
    while r < rows {
        c = 0;
        while c < cols {
            *diff.offset(c as isize) =
                (*src.offset(c as isize) as i32 - *pred.offset(c as isize) as i32) as i16;
            c += 1;
        }
        diff = diff.offset(diff_stride as isize);
        pred = pred.offset(pred_stride as isize);
        src = src.offset(src_stride as isize);
        r += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_subtract_block_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_subtract_block_c(
    rows: i32,
    cols: i32,
    mut diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
) {
    let mut r: i32 = 0;
    let mut c: i32 = 0;
    let mut src: *mut u16 = ((src8 as usize) << 1) as *mut u16;
    let mut pred: *mut u16 = ((pred8 as usize) << 1) as *mut u16;
    r = 0;
    while r < rows {
        c = 0;
        while c < cols {
            *diff.offset(c as isize) =
                (*src.offset(c as isize) as i32 - *pred.offset(c as isize) as i32) as i16;
            c += 1;
        }
        diff = diff.offset(diff_stride as isize);
        pred = pred.offset(pred_stride as isize);
        src = src.offset(src_stride as isize);
        r += 1;
    }
}
