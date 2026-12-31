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

// Translated by hand from upstream/aom/aom_dsp/arm/highbd_sse_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. C locals that the
// original leaves uninitialized start zeroed here.
#![allow(unused_mut, unused_parens, unused_variables, unused_braces, clippy::all)]

use core::arch::aarch64::*;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[inline]
#[target_feature(enable = "neon")]
fn hadd_long_u32x4_x2(a: &[[uint32x4_t; 2]; 1]) -> u64 {
    vaddlvq_u32(a[0][0]).wrapping_add(vaddlvq_u32(a[0][1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn hadd_long_u32x4_x4(a: &[[uint32x4_t; 2]; 2]) -> u64 {
    let mut sum = vpaddlq_u32(a[0][0]);
    sum = vpadalq_u32(sum, a[0][1]);
    sum = vpadalq_u32(sum, a[1][0]);
    sum = vpadalq_u32(sum, a[1][1]);
    vaddvq_u64(sum)
}

#[inline]
#[target_feature(enable = "neon")]
fn hadd_long_u32x4_x8(a: &[[uint32x4_t; 2]; 4]) -> u64 {
    let mut sum: [uint64x2_t; 2] = [vpaddlq_u32(a[0][0]), vpaddlq_u32(a[0][1])];
    sum[0] = vpadalq_u32(sum[0], a[1][0]);
    sum[1] = vpadalq_u32(sum[1], a[1][1]);
    sum[0] = vpadalq_u32(sum[0], a[2][0]);
    sum[1] = vpadalq_u32(sum[1], a[2][1]);
    sum[0] = vpadalq_u32(sum[0], a[3][0]);
    sum[1] = vpadalq_u32(sum[1], a[3][1]);
    vaddvq_u64(vaddq_u64(sum[0], sum[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn hadd_long_u32x4_x16(a: &[[uint32x4_t; 2]; 8]) -> u64 {
    let mut sum: [uint64x2_t; 2] = [vpaddlq_u32(a[0][0]), vpaddlq_u32(a[0][1])];
    sum[0] = vpadalq_u32(sum[0], a[1][0]);
    sum[1] = vpadalq_u32(sum[1], a[1][1]);
    sum[0] = vpadalq_u32(sum[0], a[2][0]);
    sum[1] = vpadalq_u32(sum[1], a[2][1]);
    sum[0] = vpadalq_u32(sum[0], a[3][0]);
    sum[1] = vpadalq_u32(sum[1], a[3][1]);
    sum[0] = vpadalq_u32(sum[0], a[4][0]);
    sum[1] = vpadalq_u32(sum[1], a[4][1]);
    sum[0] = vpadalq_u32(sum[0], a[5][0]);
    sum[1] = vpadalq_u32(sum[1], a[5][1]);
    sum[0] = vpadalq_u32(sum[0], a[6][0]);
    sum[1] = vpadalq_u32(sum[1], a[6][1]);
    sum[0] = vpadalq_u32(sum[0], a[7][0]);
    sum[1] = vpadalq_u32(sum[1], a[7][1]);
    vaddvq_u64(vaddq_u64(sum[0], sum[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_8x1_init_neon(s: uint16x8_t, r: uint16x8_t) -> [uint32x4_t; 2] {
    let abs_diff: uint16x8_t = vabdq_u16(s, r);
    let abs_diff_lo: uint16x4_t = vget_low_u16(abs_diff);
    let abs_diff_hi: uint16x4_t = vget_high_u16(abs_diff);
    [
        vmull_u16(abs_diff_lo, abs_diff_lo),
        vmull_u16(abs_diff_hi, abs_diff_hi),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_8x1_neon(s: uint16x8_t, r: uint16x8_t, sse_acc: &mut [uint32x4_t; 2]) {
    let abs_diff: uint16x8_t = vabdq_u16(s, r);
    let abs_diff_lo: uint16x4_t = vget_low_u16(abs_diff);
    let abs_diff_hi: uint16x4_t = vget_high_u16(abs_diff);
    sse_acc[0] = vmlal_u16(sse_acc[0], abs_diff_lo, abs_diff_lo);
    sse_acc[1] = vmlal_u16(sse_acc[1], abs_diff_hi, abs_diff_hi);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_128xh_neon(
    mut height: i32,
    mut load_8x1: impl FnMut(isize, isize) -> (uint16x8_t, uint16x8_t),
) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 8] = core::array::from_fn(|k| {
        let (a, b) = load_8x1(0, (k * 8) as isize);
        highbd_sse_8x1_init_neon(a, b)
    });
    for (k, acc) in sse.iter_mut().enumerate() {
        let (a, b) = load_8x1(0, ((k + 8) * 8) as isize);
        highbd_sse_8x1_neon(a, b, acc);
    }
    let mut row: isize = 1;
    while { height -= 1; height } != 0 {
        for half in 0..2usize {
            for (k, acc) in sse.iter_mut().enumerate() {
                let (a, b) = load_8x1(row, ((half * 8 + k) * 8) as isize);
                highbd_sse_8x1_neon(a, b, acc);
            }
        }
        row += 1;
    }
    hadd_long_u32x4_x16(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_64xh_neon(
    mut height: i32,
    mut load_8x1: impl FnMut(isize, isize) -> (uint16x8_t, uint16x8_t),
) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 4] = core::array::from_fn(|k| {
        let (a, b) = load_8x1(0, (k * 8) as isize);
        highbd_sse_8x1_init_neon(a, b)
    });
    for (k, acc) in sse.iter_mut().enumerate() {
        let (a, b) = load_8x1(0, ((k + 4) * 8) as isize);
        highbd_sse_8x1_neon(a, b, acc);
    }
    let mut row: isize = 1;
    while { height -= 1; height } != 0 {
        for half in 0..2usize {
            for (k, acc) in sse.iter_mut().enumerate() {
                let (a, b) = load_8x1(row, ((half * 4 + k) * 8) as isize);
                highbd_sse_8x1_neon(a, b, acc);
            }
        }
        row += 1;
    }
    hadd_long_u32x4_x8(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_32xh_neon(
    mut height: i32,
    mut load_8x1: impl FnMut(isize, isize) -> (uint16x8_t, uint16x8_t),
) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 4] = core::array::from_fn(|k| {
        let (a, b) = load_8x1(0, (k * 8) as isize);
        highbd_sse_8x1_init_neon(a, b)
    });
    let mut row: isize = 1;
    while { height -= 1; height } != 0 {
        for (k, acc) in sse.iter_mut().enumerate() {
            let (a, b) = load_8x1(row, (k * 8) as isize);
            highbd_sse_8x1_neon(a, b, acc);
        }
        row += 1;
    }
    hadd_long_u32x4_x8(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_16xh_neon(
    mut height: i32,
    mut load_8x1: impl FnMut(isize, isize) -> (uint16x8_t, uint16x8_t),
) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 2] = core::array::from_fn(|k| {
        let (a, b) = load_8x1(0, (k * 8) as isize);
        highbd_sse_8x1_init_neon(a, b)
    });
    let mut row: isize = 1;
    while { height -= 1; height } != 0 {
        for (k, acc) in sse.iter_mut().enumerate() {
            let (a, b) = load_8x1(row, (k * 8) as isize);
            highbd_sse_8x1_neon(a, b, acc);
        }
        row += 1;
    }
    hadd_long_u32x4_x4(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_8xh_neon(
    mut height: i32,
    mut load_8x1: impl FnMut(isize) -> (uint16x8_t, uint16x8_t),
) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 1] = [{
        let (a, b) = load_8x1(0);
        highbd_sse_8x1_init_neon(a, b)
    }];
    let mut row: isize = 1;
    while { height -= 1; height } != 0 {
        let (a, b) = load_8x1(row);
        highbd_sse_8x1_neon(a, b, &mut sse[0]);
        row += 1;
    }
    hadd_long_u32x4_x2(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_4xh_neon(
    mut height: i32,
    mut load_4x1: impl FnMut(isize) -> (uint16x4_t, uint16x4_t),
) -> i64 {
    // Peel the first loop iteration.
    let (mut s, mut r) = load_4x1(0);
    let mut abs_diff: uint16x4_t = vabd_u16(s, r);
    let mut sse: uint32x4_t = vmull_u16(abs_diff, abs_diff);
    let mut row: isize = 1;
    while { height -= 1; height } != 0 {
        (s, r) = load_4x1(row);
        abs_diff = vabd_u16(s, r);
        sse = vmlal_u16(sse, abs_diff, abs_diff);
        row += 1;
    }
    vaddlvq_u32(sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_wxh_neon(
    width: i32,
    mut height: i32,
    mut load_8x1: impl FnMut(isize, isize) -> (uint16x8_t, uint16x8_t),
) -> i64 {
    // { 0, 1, 2, 3, 4, 5, 6, 7 }
    let k01234567: uint16x8_t = vmovl_u8(vcreate_u8(0x0706050403020100));
    let remainder_mask: uint16x8_t = vcltq_u16(k01234567, vdupq_n_u16((width & 7) as u16));
    let mut sse: u64 = 0;
    let mut row: isize = 0;
    loop {
        let mut w: i32 = width;
        let mut offset: isize = 0;
        loop {
            let (mut s, mut r) = load_8x1(row, offset);
            if w < 8 {
                // Mask out-of-range elements.
                s = vandq_u16(s, remainder_mask);
                r = vandq_u16(r, remainder_mask);
            }
            let abs_diff: uint16x8_t = vabdq_u16(s, r);
            let abs_diff_lo: uint16x4_t = vget_low_u16(abs_diff);
            let abs_diff_hi: uint16x4_t = vget_high_u16(abs_diff);
            let mut sse_u32: uint32x4_t = vmull_u16(abs_diff_lo, abs_diff_lo);
            sse_u32 = vmlal_u16(sse_u32, abs_diff_hi, abs_diff_hi);
            sse += vaddlvq_u32(sse_u32);
            offset += 8;
            w -= 8;
            if w <= 0 {
                break;
            }
        }
        row += 1;
        height -= 1;
        if height == 0 {
            break;
        }
    }
    sse as i64
}

// SAFETY: caller guarantees `width > 0` and `height > 0`, and `src8`/`ref8`
// encode valid `u16` pointers (via `CONVERT_TO_SHORTPTR`) to `height` readable
// rows of `width` `u16` elements (padded to 8-element blocks for non-standard
// widths) at `src_stride`/`ref_stride`.
pub unsafe extern "C-unwind" fn aom_highbd_sse_neon(
    src8: *const u8,
    src_stride: i32,
    ref8: *const u8,
    ref_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let src: *const u16 = CONVERT_TO_SHORTPTR(src8);
    let ref_: *const u16 = CONVERT_TO_SHORTPTR(ref8);
    let ss = src_stride as isize;
    let rs = ref_stride as isize;
    let load_8 = |r: isize, c: isize| (vld1q_u16(src.offset(r * ss + c)), vld1q_u16(ref_.offset(r * rs + c)));
    let load_4 = |r: isize| (vld1_u16(src.offset(r * ss)), vld1_u16(ref_.offset(r * rs)));
    match width {
        4 => highbd_sse_4xh_neon(height, load_4),
        8 => highbd_sse_8xh_neon(height, |r| load_8(r, 0)),
        16 => highbd_sse_16xh_neon(height, load_8),
        32 => highbd_sse_32xh_neon(height, load_8),
        64 => highbd_sse_64xh_neon(height, load_8),
        128 => highbd_sse_128xh_neon(height, load_8),
        _ => highbd_sse_wxh_neon(width, height, load_8),
    }
}
