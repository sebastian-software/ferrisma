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

use core::mem::MaybeUninit;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[inline]
fn subtract_row<T: Copy + Into<i32>>(diff: &mut [MaybeUninit<i16>], src: &[T], pred: &[T]) {
    for ((d, &s), &p) in diff.iter_mut().zip(src).zip(pred) {
        let si: i32 = s.into();
        let pi: i32 = p.into();
        d.write((si - pi) as i16);
    }
}

// SAFETY: caller guarantees that when `rows > 0 && cols > 0`, `diff` points to
// `rows` writable (possibly uninitialized) rows of `cols` `i16` values at
// `diff_stride`, `src` and `pred` point to `rows` readable rows of `cols` `u8`
// values at `src_stride` and `pred_stride`, and `diff` does not alias `src` or
// `pred`.
pub unsafe extern "C-unwind" fn aom_subtract_block_c(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src: *const u8,
    src_stride: isize,
    pred: *const u8,
    pred_stride: isize,
) {
    if rows <= 0 || cols <= 0 {
        return;
    }
    let cols = cols as usize;
    for r in 0..rows as isize {
        let d = core::slice::from_raw_parts_mut(diff.offset(r * diff_stride).cast(), cols);
        let s = core::slice::from_raw_parts(src.offset(r * src_stride), cols);
        let p = core::slice::from_raw_parts(pred.offset(r * pred_stride), cols);
        subtract_row(d, s, p);
    }
}

// SAFETY: caller guarantees that when `rows > 0 && cols > 0`, `diff` points to
// `rows` writable (possibly uninitialized) rows of `cols` `i16` values at
// `diff_stride`, `src8` and `pred8` are `CONVERT_TO_BYTEPTR`-encoded pointers
// to `rows` readable rows of `cols` `u16` values at `src_stride` and
// `pred_stride`, and `diff` does not alias those source rows.
pub unsafe extern "C-unwind" fn aom_highbd_subtract_block_c(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
) {
    if rows <= 0 || cols <= 0 {
        return;
    }
    let cols = cols as usize;
    let src = CONVERT_TO_SHORTPTR(src8).cast_const();
    let pred = CONVERT_TO_SHORTPTR(pred8).cast_const();
    for r in 0..rows as isize {
        let d = core::slice::from_raw_parts_mut(diff.offset(r * diff_stride).cast(), cols);
        let s = core::slice::from_raw_parts(src.offset(r * src_stride), cols);
        let p = core::slice::from_raw_parts(pred.offset(r * pred_stride), cols);
        subtract_row(d, s, p);
    }
}
