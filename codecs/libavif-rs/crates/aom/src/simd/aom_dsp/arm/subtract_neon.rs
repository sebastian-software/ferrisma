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

// Translated by hand from upstream/aom/aom_dsp/arm/subtract_neon.c (ADR 0056).
use core::arch::aarch64::*;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_gt16(
    rows: i32,
    cols: i32,
    mut load_src: impl FnMut(isize, isize) -> (uint8x16_t, uint8x16_t),
    mut load_pred: impl FnMut(isize, isize) -> (uint8x16_t, uint8x16_t),
    mut store_diff: impl FnMut(isize, isize, [int16x8_t; 4]),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let mut c: isize = 0;
        loop {
            let (v_src_00, v_src_16) = load_src(row, c);
            let (v_pred_00, v_pred_16) = load_pred(row, c);
            let v_diff_lo_00 = vsubl_u8(vget_low_u8(v_src_00), vget_low_u8(v_pred_00));
            let v_diff_hi_00 = vsubl_u8(vget_high_u8(v_src_00), vget_high_u8(v_pred_00));
            let v_diff_lo_16 = vsubl_u8(vget_low_u8(v_src_16), vget_low_u8(v_pred_16));
            let v_diff_hi_16 = vsubl_u8(vget_high_u8(v_src_16), vget_high_u8(v_pred_16));
            store_diff(
                row,
                c,
                [
                    vreinterpretq_s16_u16(v_diff_lo_00),
                    vreinterpretq_s16_u16(v_diff_hi_00),
                    vreinterpretq_s16_u16(v_diff_lo_16),
                    vreinterpretq_s16_u16(v_diff_hi_16),
                ],
            );
            c += 32;
            if c >= cols as isize {
                break;
            }
        }
        row += 1;
        r -= 1;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_16(
    rows: i32,
    mut load_src: impl FnMut(isize) -> uint8x16_t,
    mut load_pred: impl FnMut(isize) -> uint8x16_t,
    mut store_diff: impl FnMut(isize, int16x8_t, int16x8_t),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let v_src = load_src(row);
        let v_pred = load_pred(row);
        let v_diff_lo = vsubl_u8(vget_low_u8(v_src), vget_low_u8(v_pred));
        let v_diff_hi = vsubl_u8(vget_high_u8(v_src), vget_high_u8(v_pred));
        store_diff(
            row,
            vreinterpretq_s16_u16(v_diff_lo),
            vreinterpretq_s16_u16(v_diff_hi),
        );
        row += 1;
        r -= 1;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_8(
    rows: i32,
    mut load_src: impl FnMut(isize) -> uint8x8_t,
    mut load_pred: impl FnMut(isize) -> uint8x8_t,
    mut store_diff: impl FnMut(isize, int16x8_t),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let v_src = load_src(row);
        let v_pred = load_pred(row);
        let v_diff = vsubl_u8(v_src, v_pred);
        store_diff(row, vreinterpretq_s16_u16(v_diff));
        row += 1;
        r -= 1;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subtract_block_small(
    rows: i32,
    cols: i32,
    mut load_pair: impl FnMut(isize, isize) -> (u8, u8),
    mut store_diff: impl FnMut(isize, isize, i16),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let mut c: isize = 0;
        loop {
            let (s, p) = load_pair(row, c);
            store_diff(row, c, (s as i32 - p as i32) as i16);
            c += 1;
            if c >= cols as isize {
                break;
            }
        }
        row += 1;
        r -= 1;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn subtract_block_dispatch(
    rows: i32,
    cols: i32,
    mut load_src16: impl FnMut(isize, isize) -> uint8x16_t,
    mut load_pred16: impl FnMut(isize, isize) -> uint8x16_t,
    load_src8: impl FnMut(isize) -> uint8x8_t,
    load_pred8: impl FnMut(isize) -> uint8x8_t,
    load_pair1: impl FnMut(isize, isize) -> (u8, u8),
    mut store_diff8: impl FnMut(isize, isize, int16x8_t),
    store_diff1: impl FnMut(isize, isize, i16),
) {
    if cols > 16 {
        subtract_block_gt16(
            rows,
            cols,
            |r, c| (load_src16(r, c), load_src16(r, c + 16)),
            |r, c| (load_pred16(r, c), load_pred16(r, c + 16)),
            |r, c, d| {
                store_diff8(r, c, d[0]);
                store_diff8(r, c + 8, d[1]);
                store_diff8(r, c + 16, d[2]);
                store_diff8(r, c + 24, d[3]);
            },
        );
    } else if cols > 8 {
        subtract_block_16(
            rows,
            |r| load_src16(r, 0),
            |r| load_pred16(r, 0),
            |r, d0, d1| {
                store_diff8(r, 0, d0);
                store_diff8(r, 8, d1);
            },
        );
    } else if cols > 4 {
        subtract_block_8(rows, load_src8, load_pred8, |r, d| store_diff8(r, 0, d));
    } else {
        subtract_block_small(rows, cols, load_pair1, store_diff1);
    }
}

// SAFETY: caller guarantees `rows > 0`, `cols > 0` (multiple of 32 when > 16,
// 16 when > 8, 8 when > 4), `src` and `pred` each point to `rows` readable
// rows of `cols` `u8` values at their strides, and `diff` points to `rows`
// writable rows of `cols` `i16` values at `diff_stride`.
pub unsafe extern "C-unwind" fn aom_subtract_block_neon(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src: *const u8,
    src_stride: isize,
    pred: *const u8,
    pred_stride: isize,
) {
    subtract_block_dispatch(
        rows,
        cols,
        |r, c| vld1q_u8(src.offset(r * src_stride + c)),
        |r, c| vld1q_u8(pred.offset(r * pred_stride + c)),
        |r| vld1_u8(src.offset(r * src_stride)),
        |r| vld1_u8(pred.offset(r * pred_stride)),
        |r, c| (*src.offset(r * src_stride + c), *pred.offset(r * pred_stride + c)),
        |r, c, v| vst1q_s16(diff.offset(r * diff_stride + c), v),
        |r, c, v| *diff.offset(r * diff_stride + c) = v,
    );
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_gt16(
    rows: i32,
    cols: i32,
    mut load_src: impl FnMut(isize, isize) -> (uint16x8_t, uint16x8_t),
    mut load_pred: impl FnMut(isize, isize) -> (uint16x8_t, uint16x8_t),
    mut store_diff: impl FnMut(isize, isize, int16x8_t, int16x8_t),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let mut c: isize = 0;
        loop {
            let (v_src_00, v_src_08) = load_src(row, c);
            let (v_pred_00, v_pred_08) = load_pred(row, c);
            let v_diff_00 = vsubq_u16(v_src_00, v_pred_00);
            let v_diff_08 = vsubq_u16(v_src_08, v_pred_08);
            store_diff(
                row,
                c,
                vreinterpretq_s16_u16(v_diff_00),
                vreinterpretq_s16_u16(v_diff_08),
            );
            c += 16;
            if c >= cols as isize {
                break;
            }
        }
        row += 1;
        r -= 1;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_16(
    rows: i32,
    mut load_src: impl FnMut(isize) -> (uint16x8_t, uint16x8_t),
    mut load_pred: impl FnMut(isize) -> (uint16x8_t, uint16x8_t),
    mut store_diff: impl FnMut(isize, int16x8_t, int16x8_t),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let (v_src_00, v_src_08) = load_src(row);
        let (v_pred_00, v_pred_08) = load_pred(row);
        let v_diff_00 = vsubq_u16(v_src_00, v_pred_00);
        let v_diff_08 = vsubq_u16(v_src_08, v_pred_08);
        store_diff(
            row,
            vreinterpretq_s16_u16(v_diff_00),
            vreinterpretq_s16_u16(v_diff_08),
        );
        row += 1;
        r -= 1;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_8(
    rows: i32,
    mut load_src: impl FnMut(isize) -> (uint16x8_t, uint16x8_t),
    mut load_pred: impl FnMut(isize) -> (uint16x8_t, uint16x8_t),
    mut store_diff: impl FnMut(isize, int16x8_t, int16x8_t),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let (v_src_r0, v_src_r1) = load_src(row);
        let (v_pred_r0, v_pred_r1) = load_pred(row);
        let v_diff_r0 = vsubq_u16(v_src_r0, v_pred_r0);
        let v_diff_r1 = vsubq_u16(v_src_r1, v_pred_r1);
        store_diff(
            row,
            vreinterpretq_s16_u16(v_diff_r0),
            vreinterpretq_s16_u16(v_diff_r1),
        );
        row += 2;
        r -= 2;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_subtract_block_4(
    rows: i32,
    mut load_src: impl FnMut(isize) -> (uint16x4_t, uint16x4_t),
    mut load_pred: impl FnMut(isize) -> (uint16x4_t, uint16x4_t),
    mut store_diff: impl FnMut(isize, int16x4_t, int16x4_t),
) {
    let mut row: isize = 0;
    let mut r = rows;
    loop {
        let (v_src_r0, v_src_r1) = load_src(row);
        let (v_pred_r0, v_pred_r1) = load_pred(row);
        let v_diff_r0 = vsub_u16(v_src_r0, v_pred_r0);
        let v_diff_r1 = vsub_u16(v_src_r1, v_pred_r1);
        store_diff(
            row,
            vreinterpret_s16_u16(v_diff_r0),
            vreinterpret_s16_u16(v_diff_r1),
        );
        row += 2;
        r -= 2;
        if r == 0 {
            break;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_subtract_block_dispatch(
    rows: i32,
    cols: i32,
    mut load_src8: impl FnMut(isize, isize) -> uint16x8_t,
    mut load_pred8: impl FnMut(isize, isize) -> uint16x8_t,
    mut load_src4: impl FnMut(isize) -> uint16x4_t,
    mut load_pred4: impl FnMut(isize) -> uint16x4_t,
    mut store_diff8: impl FnMut(isize, isize, int16x8_t),
    mut store_diff4: impl FnMut(isize, int16x4_t),
) {
    if cols > 16 {
        highbd_subtract_block_gt16(
            rows,
            cols,
            |r, c| (load_src8(r, c), load_src8(r, c + 8)),
            |r, c| (load_pred8(r, c), load_pred8(r, c + 8)),
            |r, c, d0, d1| {
                store_diff8(r, c, d0);
                store_diff8(r, c + 8, d1);
            },
        );
    } else if cols > 8 {
        highbd_subtract_block_16(
            rows,
            |r| (load_src8(r, 0), load_src8(r, 8)),
            |r| (load_pred8(r, 0), load_pred8(r, 8)),
            |r, d0, d1| {
                store_diff8(r, 0, d0);
                store_diff8(r, 8, d1);
            },
        );
    } else if cols > 4 {
        highbd_subtract_block_8(
            rows,
            |r| (load_src8(r, 0), load_src8(r + 1, 0)),
            |r| (load_pred8(r, 0), load_pred8(r + 1, 0)),
            |r, d0, d1| {
                store_diff8(r, 0, d0);
                store_diff8(r + 1, 0, d1);
            },
        );
    } else {
        highbd_subtract_block_4(
            rows,
            |r| (load_src4(r), load_src4(r + 1)),
            |r| (load_pred4(r), load_pred4(r + 1)),
            |r, d0, d1| {
                store_diff4(r, d0);
                store_diff4(r + 1, d1);
            },
        );
    }
}

// SAFETY: caller guarantees `rows > 0` (even when `cols <= 8`), `cols` is
// 4, 8, 16, or a positive multiple of 16, `src8` and `pred8` encode valid
// `u16` pointers (via `CONVERT_TO_SHORTPTR`) to `rows` readable rows of `cols`
// `u16` values at their strides, and `diff` points to `rows` writable rows of
// `cols` `i16` values at `diff_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_subtract_block_neon(
    rows: i32,
    cols: i32,
    diff: *mut i16,
    diff_stride: isize,
    src8: *const u8,
    src_stride: isize,
    pred8: *const u8,
    pred_stride: isize,
) {
    let src: *const u16 = CONVERT_TO_SHORTPTR(src8);
    let pred: *const u16 = CONVERT_TO_SHORTPTR(pred8);
    highbd_subtract_block_dispatch(
        rows,
        cols,
        |r, c| vld1q_u16(src.offset(r * src_stride + c)),
        |r, c| vld1q_u16(pred.offset(r * pred_stride + c)),
        |r| vld1_u16(src.offset(r * src_stride)),
        |r| vld1_u16(pred.offset(r * pred_stride)),
        |r, c, v| vst1q_s16(diff.offset(r * diff_stride + c), v),
        |r, v| vst1_s16(diff.offset(r * diff_stride), v),
    );
}
