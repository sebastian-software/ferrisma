/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

/*
 * Sum the square of the difference between every corresponding element of the
 * buffers.
 */

// Ported from upstream/aom/aom_dsp/sse.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use libc::abs;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sse_c")]
pub unsafe extern "C-unwind" fn aom_sse_c(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sse: i64 = 0 as i64;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            let diff: i32 = abs(*a.offset(x as isize) as i32 - *b.offset(x as isize) as i32) as i32;
            sse += (diff * diff) as i64;
            x += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        y += 1;
    }
    return sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sse_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sse_c(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sse: i64 = 0 as i64;
    let mut a: *mut u16 = ((a8 as usize) << 1) as *mut u16;
    let mut b: *mut u16 = ((b8 as usize) << 1) as *mut u16;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            let diff: i32 = *a.offset(x as isize) as i32 - *b.offset(x as isize) as i32;
            sse += (diff * diff) as i64;
            x += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        y += 1;
    }
    return sse;
}
