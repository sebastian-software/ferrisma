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
use crate::simd::aom_dsp__arm__mem_neon::{
    for_each_row_pair, for_each_row_pair_dyn, ld_u16x4, ld_u16x8, plane_span,
};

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
fn highbd_sse_8x1_neon(s: uint16x8_t, r: uint16x8_t, sse_acc: &mut [uint32x4_t; 2]) {
    let abs_diff: uint16x8_t = vabdq_u16(s, r);
    let abs_diff_lo: uint16x4_t = vget_low_u16(abs_diff);
    let abs_diff_hi: uint16x4_t = vget_high_u16(abs_diff);
    sse_acc[0] = vmlal_u16(sse_acc[0], abs_diff_lo, abs_diff_lo);
    sse_acc[1] = vmlal_u16(sse_acc[1], abs_diff_hi, abs_diff_hi);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_128xh_slice(src: &[u16], ss: usize, ref_: &[u16], rs: usize, height: usize) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 8] = [[vdupq_n_u32(0); 2]; 8];
    for_each_row_pair::<u16, u16, 128>(src, ss, ref_, rs, height, |sr, rr| {
        let (sc, _) = sr.as_chunks::<8>();
        let (rc, _) = rr.as_chunks::<8>();
        for half in 0..2usize {
            for (k, acc) in sse.iter_mut().enumerate() {
                let idx = half * 8 + k;
                highbd_sse_8x1_neon(ld_u16x8(&sc[idx]), ld_u16x8(&rc[idx]), acc);
            }
        }
    });
    hadd_long_u32x4_x16(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_64xh_slice(src: &[u16], ss: usize, ref_: &[u16], rs: usize, height: usize) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 4] = [[vdupq_n_u32(0); 2]; 4];
    for_each_row_pair::<u16, u16, 64>(src, ss, ref_, rs, height, |sr, rr| {
        let (sc, _) = sr.as_chunks::<8>();
        let (rc, _) = rr.as_chunks::<8>();
        for half in 0..2usize {
            for (k, acc) in sse.iter_mut().enumerate() {
                let idx = half * 4 + k;
                highbd_sse_8x1_neon(ld_u16x8(&sc[idx]), ld_u16x8(&rc[idx]), acc);
            }
        }
    });
    hadd_long_u32x4_x8(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_32xh_slice(src: &[u16], ss: usize, ref_: &[u16], rs: usize, height: usize) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 4] = [[vdupq_n_u32(0); 2]; 4];
    for_each_row_pair::<u16, u16, 32>(src, ss, ref_, rs, height, |sr, rr| {
        let (sc, _) = sr.as_chunks::<8>();
        let (rc, _) = rr.as_chunks::<8>();
        for (k, acc) in sse.iter_mut().enumerate() {
            highbd_sse_8x1_neon(ld_u16x8(&sc[k]), ld_u16x8(&rc[k]), acc);
        }
    });
    hadd_long_u32x4_x8(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_16xh_slice(src: &[u16], ss: usize, ref_: &[u16], rs: usize, height: usize) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 2] = [[vdupq_n_u32(0); 2]; 2];
    for_each_row_pair::<u16, u16, 16>(src, ss, ref_, rs, height, |sr, rr| {
        let (sc, _) = sr.as_chunks::<8>();
        let (rc, _) = rr.as_chunks::<8>();
        for (k, acc) in sse.iter_mut().enumerate() {
            highbd_sse_8x1_neon(ld_u16x8(&sc[k]), ld_u16x8(&rc[k]), acc);
        }
    });
    hadd_long_u32x4_x4(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_8xh_slice(src: &[u16], ss: usize, ref_: &[u16], rs: usize, height: usize) -> i64 {
    let mut sse: [[uint32x4_t; 2]; 1] = [[vdupq_n_u32(0); 2]; 1];
    for_each_row_pair::<u16, u16, 8>(src, ss, ref_, rs, height, |sr, rr| {
        highbd_sse_8x1_neon(ld_u16x8(sr), ld_u16x8(rr), &mut sse[0]);
    });
    hadd_long_u32x4_x2(&sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_4xh_slice(src: &[u16], ss: usize, ref_: &[u16], rs: usize, height: usize) -> i64 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    for_each_row_pair::<u16, u16, 4>(src, ss, ref_, rs, height, |sr, rr| {
        let abs_diff = vabd_u16(ld_u16x4(sr), ld_u16x4(rr));
        sse = vmlal_u16(sse, abs_diff, abs_diff);
    });
    vaddlvq_u32(sse) as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_wxh_slice(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
    width: i32,
    height: usize,
) -> i64 {
    // { 0, 1, 2, 3, 4, 5, 6, 7 }
    let k01234567: uint16x8_t = vmovl_u8(vcreate_u8(0x0706050403020100));
    let remainder_mask: uint16x8_t = vcltq_u16(k01234567, vdupq_n_u16((width & 7) as u16));
    let rw = ((width + 7) & !7) as usize;
    let full_chunks = (width / 8) as usize;
    let has_rem = (width & 7) != 0;
    let mut sse: u64 = 0;
    for_each_row_pair_dyn(src, ss, ref_, rs, rw, height, |sr, rr| {
        let (sc, _) = sr.as_chunks::<8>();
        let (rc, _) = rr.as_chunks::<8>();
        for (a, b) in sc[..full_chunks].iter().zip(rc[..full_chunks].iter()) {
            let abs_diff: uint16x8_t = vabdq_u16(ld_u16x8(a), ld_u16x8(b));
            let abs_diff_lo: uint16x4_t = vget_low_u16(abs_diff);
            let abs_diff_hi: uint16x4_t = vget_high_u16(abs_diff);
            let mut sse_u32: uint32x4_t = vmull_u16(abs_diff_lo, abs_diff_lo);
            sse_u32 = vmlal_u16(sse_u32, abs_diff_hi, abs_diff_hi);
            sse += vaddlvq_u32(sse_u32);
        }
        if has_rem {
            let s = vandq_u16(ld_u16x8(&sc[full_chunks]), remainder_mask);
            let r = vandq_u16(ld_u16x8(&rc[full_chunks]), remainder_mask);
            let abs_diff: uint16x8_t = vabdq_u16(s, r);
            let abs_diff_lo: uint16x4_t = vget_low_u16(abs_diff);
            let abs_diff_hi: uint16x4_t = vget_high_u16(abs_diff);
            let mut sse_u32: uint32x4_t = vmull_u16(abs_diff_lo, abs_diff_lo);
            sse_u32 = vmlal_u16(sse_u32, abs_diff_hi, abs_diff_hi);
            sse += vaddlvq_u32(sse_u32);
        }
    });
    sse as i64
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_sse_slice(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
    width: i32,
    height: i32,
) -> i64 {
    let h = height as usize;
    match width {
        4 => highbd_sse_4xh_slice(src, ss, ref_, rs, h),
        8 => highbd_sse_8xh_slice(src, ss, ref_, rs, h),
        16 => highbd_sse_16xh_slice(src, ss, ref_, rs, h),
        32 => highbd_sse_32xh_slice(src, ss, ref_, rs, h),
        64 => highbd_sse_64xh_slice(src, ss, ref_, rs, h),
        128 => highbd_sse_128xh_slice(src, ss, ref_, rs, h),
        _ => highbd_sse_wxh_slice(src, ss, ref_, rs, width, h),
    }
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
    let (ss, rs, h, rw) = (src_stride as usize, ref_stride as usize, height as usize, if width == 4 { 4 } else { ((width + 7) & !7) as usize });
    let src_s = core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(src8), plane_span(h, ss, rw));
    let ref_s = core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(ref8), plane_span(h, rs, rw));
    highbd_sse_slice(src_s, ss, ref_s, rs, width, height)
}
