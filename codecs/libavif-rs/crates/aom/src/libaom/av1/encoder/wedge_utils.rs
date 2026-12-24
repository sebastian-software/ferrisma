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

// Ported from upstream/aom/av1/encoder/wedge_utils.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
pub const MAX_MASK_VALUE: i32 = 1 << WEDGE_WEIGHT_BITS;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_wedge_sse_from_residuals_c"
)]
pub unsafe extern "C-unwind" fn av1_wedge_sse_from_residuals_c(
    r1: *const i16,
    d: *const i16,
    m: *const u8,
    N: i32,
) -> u64 {
    let mut csse: u64 = 0 as u64;
    let mut i: i32 = 0;
    i = 0;
    while i < N {
        let mut t: i32 = MAX_MASK_VALUE as i32 * *r1.offset(i as isize) as i32
            + *m.offset(i as isize) as i32 * *d.offset(i as isize) as i32;
        t = clamp(t as i32, i16::MIN as i32, i16::MAX as i32) as i32;
        csse = csse.wrapping_add((t * t) as u64);
        i += 1;
    }
    return csse.wrapping_add((1 << 2 * 6 >> 1) as u64) >> 2 * 6;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_wedge_sign_from_residuals_c"
)]
pub unsafe extern "C-unwind" fn av1_wedge_sign_from_residuals_c(
    mut ds: *const i16,
    mut m: *const u8,
    mut N: i32,
    limit: i64,
) -> i8 {
    let mut acc: i64 = 0 as i64;
    loop {
        let fresh0 = ds;
        ds = ds.offset(1);
        let fresh1 = m;
        m = m.offset(1);
        acc += (*fresh0 as i32 * *fresh1 as i32) as i64;
        N -= 1;
        if !(N != 0) {
            break;
        }
    }
    return (acc > limit) as i32 as i8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_wedge_compute_delta_squares_c"
)]
pub unsafe extern "C-unwind" fn av1_wedge_compute_delta_squares_c(
    d: *mut i16,
    a: *const i16,
    b: *const i16,
    N: i32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < N {
        *d.offset(i as isize) = clamp(
            *a.offset(i as isize) as i32 * *a.offset(i as isize) as i32
                - *b.offset(i as isize) as i32 * *b.offset(i as isize) as i32,
            i16::MIN as i32,
            i16::MAX as i32,
        ) as i16;
        i += 1;
    }
}
