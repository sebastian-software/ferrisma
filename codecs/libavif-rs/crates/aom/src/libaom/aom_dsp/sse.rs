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

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[inline]
pub(crate) fn sse_row<T: Copy + Into<i32>>(a: &[T], b: &[T]) -> i64 {
    let mut sse: i64 = 0;
    for (&av, &bv) in a.iter().zip(b) {
        let ai: i32 = av.into();
        let bi: i32 = bv.into();
        let diff = ai - bi;
        sse = sse.wrapping_add(i64::from(diff.wrapping_mul(diff)));
    }
    sse
}

// SAFETY: caller guarantees that when `width > 0 && height > 0`, `a` and `b`
// point to `height` readable rows of `width` `u8` samples at `a_stride` and
// `b_stride`.
pub unsafe extern "C-unwind" fn aom_sse_c(
    a: *const u8,
    a_stride: i32,
    b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let width = width as usize;
    let mut sse: i64 = 0;
    for y in 0..height as isize {
        let a_row = core::slice::from_raw_parts(a.offset(y * a_stride as isize), width);
        let b_row = core::slice::from_raw_parts(b.offset(y * b_stride as isize), width);
        sse = sse.wrapping_add(sse_row(a_row, b_row));
    }
    sse
}

// SAFETY: caller guarantees that when `width > 0 && height > 0`, `a8` and `b8`
// are `CONVERT_TO_BYTEPTR`-encoded pointers to `height` readable rows of
// `width` `u16` samples at `a_stride` and `b_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_sse_c(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let width = width as usize;
    let a = CONVERT_TO_SHORTPTR(a8).cast_const();
    let b = CONVERT_TO_SHORTPTR(b8).cast_const();
    let mut sse: i64 = 0;
    for y in 0..height as isize {
        let a_row = core::slice::from_raw_parts(a.offset(y * a_stride as isize), width);
        let b_row = core::slice::from_raw_parts(b.offset(y * b_stride as isize), width);
        sse = sse.wrapping_add(sse_row(a_row, b_row));
    }
    sse
}
