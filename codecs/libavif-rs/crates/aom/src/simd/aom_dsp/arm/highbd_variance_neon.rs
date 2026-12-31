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

// Translated by hand from upstream/aom/aom_dsp/arm/highbd_variance_neon.c
// (ADR 0056). The kernels the still-image encoder dispatches are translated:
// the block variances (aom_highbd_{8,10,12}_variance{W}x{H}_neon), the block
// MSEs (aom_highbd_{8,10,12}_mse{W}x{H}_neon) and
// aom_mse_wxh_16bit_highbd_neon, with the static helpers they call. The
// sub-pixel, averaging and OBMC kernels of the same file serve motion search
// and are out of scope until open question O2 is decided. Intrinsic
// sequences, helper structure, and names follow the original; the
// function-generating C macros become macro_rules! that receive the generated
// function and helper names explicitly, invoked in the original order.
// ROUND_POWER_OF_TWO (aom_ports/mem.h) is written out:
// `((value) + ((1 << (n)) >> 1)) >> (n)` in the operand's type.
use core::arch::aarch64::*;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::simd::aom_dsp__arm__mem_neon::{
    for_each_row_pair, for_each_row_pair_x2, ld_u16_4x2_at, ld_u16x4, ld_u16x8, plane_span,
};

// Process a block of width 4 two rows at a time.
#[inline]
#[target_feature(enable = "neon")]
fn highbd_variance_4xh_slice(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
    h: usize,
) -> (u64, i64) {
    let mut sum_s16: int16x8_t = vdupq_n_s16(0);
    let mut sse_s32: int32x4_t = vdupq_n_s32(0);

    for_each_row_pair_x2::<u16, u16, 4>(src, ss, ref_, rs, h, |s0, s1, r0, r1| {
        let s = vcombine_u16(ld_u16x4(s0), ld_u16x4(s1));
        let r = vcombine_u16(ld_u16x4(r0), ld_u16x4(r1));

        let diff: int16x8_t = vreinterpretq_s16_u16(vsubq_u16(s, r));
        sum_s16 = vaddq_s16(sum_s16, diff);

        sse_s32 = vmlal_s16(sse_s32, vget_low_s16(diff), vget_low_s16(diff));
        sse_s32 = vmlal_s16(sse_s32, vget_high_s16(diff), vget_high_s16(diff));
    });

    (vaddvq_s32(sse_s32) as u64, vaddlvq_s16(sum_s16) as i64)
}

// For 8-bit and 10-bit data, since we're using two int32x4 accumulators, all
// block sizes can be processed in 32-bit elements (1023*1023*128*32 =
// 4286582784 for a 128x128 block).
#[inline]
#[target_feature(enable = "neon")]
fn highbd_variance_large_slice<const W: usize>(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
    h: usize,
) -> (u64, i64) {
    let mut sum_s32: int32x4_t = vdupq_n_s32(0);
    let mut sse_s32: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];

    for_each_row_pair::<u16, u16, W>(src, ss, ref_, rs, h, |sr, rr| {
        for (sc, rc) in sr.as_chunks::<8>().0.iter().zip(rr.as_chunks::<8>().0.iter()) {
            let diff: int16x8_t = vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(sc), ld_u16x8(rc)));
            sum_s32 = vpadalq_s16(sum_s32, diff);

            sse_s32[0] = vmlal_s16(sse_s32[0], vget_low_s16(diff), vget_low_s16(diff));
            sse_s32[1] = vmlal_s16(sse_s32[1], vget_high_s16(diff), vget_high_s16(diff));
        }
    });

    (
        vaddlvq_u32(vaddq_u32(
            vreinterpretq_u32_s32(sse_s32[0]),
            vreinterpretq_u32_s32(sse_s32[1]),
        )),
        vaddvq_s32(sum_s32) as i64,
    )
}

// For 12-bit data, we can only accumulate up to 128 elements in the sum of
// squares (4095*4095*128 = 2146435200), and because we're using two int32x4
// accumulators, we can only process up to 32 32-element rows (32*32/8 = 128)
// or 16 64-element rows before we have to accumulate into 64-bit elements.
// Therefore blocks of size 32x64, 64x32, 64x64, 64x128, 128x64, 128x128 are
// processed in a different helper function.

// Process a block of any size where the width is divisible by 8, with
// accumulation into 64-bit elements.
#[inline]
#[target_feature(enable = "neon")]
fn highbd_variance_xlarge_slice<const W: usize>(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
    h: usize,
) -> (u64, i64) {
    let mut sum_s32: int32x4_t = vdupq_n_s32(0);
    let mut sse_s64: int64x2_t = vdupq_n_s64(0);
    let h_limit = 1024 / W;

    // 'h_limit' is the number of 'w'-width rows we can process before our 32-bit
    // accumulator overflows. After hitting this limit we accumulate into 64-bit
    // elements.
    let mut rem = h;
    let mut row_off = 0usize;
    while rem > 0 {
        let chunk_h = rem.min(h_limit);
        let mut sse_s32: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];
        for_each_row_pair::<u16, u16, W>(
            &src[row_off * ss..],
            ss,
            &ref_[row_off * rs..],
            rs,
            chunk_h,
            |sr, rr| {
                for (sc, rc) in sr.as_chunks::<8>().0.iter().zip(rr.as_chunks::<8>().0.iter()) {
                    let diff: int16x8_t =
                        vreinterpretq_s16_u16(vsubq_u16(ld_u16x8(sc), ld_u16x8(rc)));
                    sum_s32 = vpadalq_s16(sum_s32, diff);

                    sse_s32[0] = vmlal_s16(sse_s32[0], vget_low_s16(diff), vget_low_s16(diff));
                    sse_s32[1] = vmlal_s16(sse_s32[1], vget_high_s16(diff), vget_high_s16(diff));
                }
            },
        );

        sse_s64 = vpadalq_s32(sse_s64, sse_s32[0]);
        sse_s64 = vpadalq_s32(sse_s64, sse_s32[1]);
        row_off += chunk_h;
        rem -= chunk_h;
    }

    (vaddvq_s64(sse_s64) as u64, vaddvq_s32(sum_s32) as i64)
}

#[inline(always)]
fn highbd_variance_finish<const BD_SHIFT: i32, const W: usize, const H: usize>(
    sse_long: u64,
    sum_long: i64,
) -> (u32, u32) {
    if BD_SHIFT == 0 {
        let sse = sse_long as u32;
        let sum = sum_long as i32;
        (sse, sse - ((sum as i64 * sum as i64) / (W * H) as i64) as u32)
    } else {
        let sse = ((sse_long + ((1 << (BD_SHIFT * 2)) >> 1)) >> (BD_SHIFT * 2)) as u32;
        let sum = ((sum_long + ((1 << BD_SHIFT) >> 1)) >> BD_SHIFT) as i32;
        let var = sse as i64 - ((sum as i64 * sum as i64) / (W * H) as i64);
        (sse, if var >= 0 { var as u32 } else { 0 })
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_variance_slice<const XLARGE: bool, const BD_SHIFT: i32, const W: usize, const H: usize>(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
) -> (u32, u32) {
    let (sse_long, sum_long) = if W == 4 {
        highbd_variance_4xh_slice(src, ss, ref_, rs, H)
    } else if XLARGE {
        highbd_variance_xlarge_slice::<W>(src, ss, ref_, rs, H)
    } else {
        highbd_variance_large_slice::<W>(src, ss, ref_, rs, H)
    };
    highbd_variance_finish::<BD_SHIFT, W, H>(sse_long, sum_long)
}

// #define HBD_VARIANCE_WXH_8_NEON / 10 / 12
macro_rules! hbd_variance_wxh_neon {
    ($name:ident, $xlarge:literal, $bd_shift:literal, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `src_ptr` and `ref_ptr` encode valid `u16`
        // pointers (via `CONVERT_TO_SHORTPTR`) to `$h` readable rows of `$w`
        // `u16` values at `src_stride`/`ref_stride` and `sse` is valid for
        // writes.
        pub unsafe extern "C-unwind" fn $name(
            src_ptr: *const u8,
            src_stride: i32,
            ref_ptr: *const u8,
            ref_stride: i32,
            sse: *mut u32,
        ) -> u32 {
            let (ss, rs) = (src_stride as usize, ref_stride as usize);
            let (s_s, r_s) = (core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(src_ptr), plane_span($h, ss, $w)), core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(ref_ptr), plane_span($h, rs, $w)));
            let (sse_out, var) = highbd_variance_slice::<$xlarge, $bd_shift, $w, $h>(s_s, ss, r_s, rs);
            *sse = sse_out;
            var
        }
    };
}

macro_rules! hbd_variance_wxh_8_neon { ($name:ident, $w:literal, $h:literal) => { hbd_variance_wxh_neon!($name, false, 0, $w, $h); }; }
macro_rules! hbd_variance_wxh_10_neon { ($name:ident, $w:literal, $h:literal) => { hbd_variance_wxh_neon!($name, false, 2, $w, $h); }; }
macro_rules! hbd_variance_wxh_12_neon { ($name:ident, $xlarge:literal, $w:literal, $h:literal) => { hbd_variance_wxh_neon!($name, $xlarge, 4, $w, $h); }; }

// 8-bit
hbd_variance_wxh_8_neon!(aom_highbd_8_variance4x4_neon, 4, 4);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance4x8_neon, 4, 8);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance8x4_neon, 8, 4);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance8x8_neon, 8, 8);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance8x16_neon, 8, 16);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance16x8_neon, 16, 8);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance16x16_neon, 16, 16);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance16x32_neon, 16, 32);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance32x16_neon, 32, 16);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance32x32_neon, 32, 32);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance32x64_neon, 32, 64);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance64x32_neon, 64, 32);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance64x64_neon, 64, 64);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance64x128_neon, 64, 128);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance128x64_neon, 128, 64);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance128x128_neon, 128, 128);

// 10-bit
hbd_variance_wxh_10_neon!(aom_highbd_10_variance4x4_neon, 4, 4);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance4x8_neon, 4, 8);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance8x4_neon, 8, 4);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance8x8_neon, 8, 8);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance8x16_neon, 8, 16);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance16x8_neon, 16, 8);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance16x16_neon, 16, 16);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance16x32_neon, 16, 32);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance32x16_neon, 32, 16);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance32x32_neon, 32, 32);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance32x64_neon, 32, 64);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance64x32_neon, 64, 32);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance64x64_neon, 64, 64);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance64x128_neon, 64, 128);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance128x64_neon, 128, 64);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance128x128_neon, 128, 128);

// 12-bit
hbd_variance_wxh_12_neon!(aom_highbd_12_variance4x4_neon, false, 4, 4);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance4x8_neon, false, 4, 8);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance8x4_neon, false, 8, 4);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance8x8_neon, false, 8, 8);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance8x16_neon, false, 8, 16);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance16x8_neon, false, 16, 8);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance16x16_neon, false, 16, 16);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance16x32_neon, false, 16, 32);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance32x16_neon, false, 32, 16);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance32x32_neon, false, 32, 32);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance32x64_neon, true, 32, 64);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance64x32_neon, true, 64, 32);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance64x64_neon, true, 64, 64);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance64x128_neon, true, 64, 128);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance128x64_neon, true, 128, 64);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance128x128_neon, true, 128, 128);

// #if !CONFIG_REALTIME_ONLY (both translated profiles)
// 8-bit
hbd_variance_wxh_8_neon!(aom_highbd_8_variance4x16_neon, 4, 16);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance8x32_neon, 8, 32);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance16x4_neon, 16, 4);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance16x64_neon, 16, 64);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance32x8_neon, 32, 8);
hbd_variance_wxh_8_neon!(aom_highbd_8_variance64x16_neon, 64, 16);

// 10-bit
hbd_variance_wxh_10_neon!(aom_highbd_10_variance4x16_neon, 4, 16);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance8x32_neon, 8, 32);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance16x4_neon, 16, 4);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance16x64_neon, 16, 64);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance32x8_neon, 32, 8);
hbd_variance_wxh_10_neon!(aom_highbd_10_variance64x16_neon, 64, 16);

// 12-bit
hbd_variance_wxh_12_neon!(aom_highbd_12_variance4x16_neon, false, 4, 16);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance8x32_neon, false, 8, 32);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance16x4_neon, false, 16, 4);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance16x64_neon, false, 16, 64);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance32x8_neon, false, 32, 8);
hbd_variance_wxh_12_neon!(aom_highbd_12_variance64x16_neon, false, 64, 16);

#[inline]
#[target_feature(enable = "neon")]
fn highbd_mse_wxh_slice<const W: usize>(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
    h: usize,
) -> u32 {
    let mut sse_u32: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];

    for_each_row_pair::<u16, u16, W>(src, ss, ref_, rs, h, |sr, rr| {
        for (sc, rc) in sr.as_chunks::<8>().0.iter().zip(rr.as_chunks::<8>().0.iter()) {
            let diff: uint16x8_t = vabdq_u16(ld_u16x8(sc), ld_u16x8(rc));
            sse_u32[0] = vmlal_u16(sse_u32[0], vget_low_u16(diff), vget_low_u16(diff));
            sse_u32[1] = vmlal_u16(sse_u32[1], vget_high_u16(diff), vget_high_u16(diff));
        }
    });

    vaddvq_u32(vaddq_u32(sse_u32[0], sse_u32[1]))
}

#[inline(always)]
fn highbd_mse_round<const SHIFT: i32>(val: u32) -> u32 {
    if SHIFT == 0 { val } else { (val + ((1 << SHIFT) >> 1)) >> SHIFT }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_mse_slice<const SHIFT: i32, const W: usize, const H: usize>(
    src: &[u16],
    ss: usize,
    ref_: &[u16],
    rs: usize,
) -> u32 {
    highbd_mse_round::<SHIFT>(highbd_mse_wxh_slice::<W>(src, ss, ref_, rs, H))
}

macro_rules! highbd_mse_entry {
    ($name:ident, $shift:literal, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `src_ptr` and `ref_ptr` encode valid `u16`
        // pointers (via `CONVERT_TO_SHORTPTR`) to `$h` readable rows of `$w`
        // `u16` values at `src_stride`/`ref_stride` and `sse` is valid for writes.
        pub unsafe extern "C-unwind" fn $name(
            src_ptr: *const u8,
            src_stride: i32,
            ref_ptr: *const u8,
            ref_stride: i32,
            sse: *mut u32,
        ) -> u32 {
            let (ss, rs) = (src_stride as usize, ref_stride as usize);
            let res = highbd_mse_slice::<$shift, $w, $h>(core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(src_ptr), plane_span($h, ss, $w)), ss, core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(ref_ptr), plane_span($h, rs, $w)), rs);
            *sse = res;
            res
        }
    };
}

macro_rules! highbd_mse_wxh_neon {
    ($name8:ident, $name10:ident, $name12:ident, $w:literal, $h:literal) => {
        highbd_mse_entry!($name8, 0, $w, $h);
        highbd_mse_entry!($name10, 4, $w, $h);
        highbd_mse_entry!($name12, 8, $w, $h);
    };
}

highbd_mse_wxh_neon!(
    aom_highbd_8_mse16x16_neon,
    aom_highbd_10_mse16x16_neon,
    aom_highbd_12_mse16x16_neon,
    16,
    16
);
highbd_mse_wxh_neon!(
    aom_highbd_8_mse16x8_neon,
    aom_highbd_10_mse16x8_neon,
    aom_highbd_12_mse16x8_neon,
    16,
    8
);
highbd_mse_wxh_neon!(
    aom_highbd_8_mse8x16_neon,
    aom_highbd_10_mse8x16_neon,
    aom_highbd_12_mse8x16_neon,
    8,
    16
);
highbd_mse_wxh_neon!(
    aom_highbd_8_mse8x8_neon,
    aom_highbd_10_mse8x8_neon,
    aom_highbd_12_mse8x8_neon,
    8,
    8
);

#[inline]
#[target_feature(enable = "neon")]
fn mse_accumulate_u16_8x2(
    sum: uint64x2_t,
    s0: uint16x8_t,
    s1: uint16x8_t,
    d0: uint16x8_t,
    d1: uint16x8_t,
) -> uint64x2_t {
    let e0: uint16x8_t = vabdq_u16(s0, d0);
    let e1: uint16x8_t = vabdq_u16(s1, d1);

    let mut mse: uint32x4_t = vmull_u16(vget_low_u16(e0), vget_low_u16(e0));
    mse = vmlal_u16(mse, vget_high_u16(e0), vget_high_u16(e0));
    mse = vmlal_u16(mse, vget_low_u16(e1), vget_low_u16(e1));
    mse = vmlal_u16(mse, vget_high_u16(e1), vget_high_u16(e1));

    vpadalq_u32(sum, mse)
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_wxh_16bit_highbd_impl(
    w: i32,
    mut h: i32,
    mut load_8x2: impl FnMut(isize) -> (uint16x8_t, uint16x8_t, uint16x8_t, uint16x8_t),
    mut load_4x4: impl FnMut(isize) -> (uint16x8_t, uint16x8_t, uint16x8_t, uint16x8_t),
) -> u64 {
    debug_assert!((w == 8 || w == 4) && (h == 8 || h == 4));

    let mut sum: uint64x2_t = vdupq_n_u64(0);
    let mut row: isize = 0;

    if w == 8 {
        loop {
            let (s0, s1, d0, d1) = load_8x2(row);
            sum = mse_accumulate_u16_8x2(sum, s0, s1, d0, d1);
            row += 2;
            h -= 2;
            if h == 0 {
                break;
            }
        }
    } else {
        // w == 4
        loop {
            let (s0, s1, d0, d1) = load_4x4(row);
            sum = mse_accumulate_u16_8x2(sum, s0, s1, d0, d1);
            row += 4;
            h -= 4;
            if h == 0 {
                break;
            }
        }
    }

    vaddvq_u64(sum)
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_wxh_16bit_highbd_slice(
    dst: &[u16],
    ds: usize,
    src: &[u16],
    ss: usize,
    w: i32,
    h: i32,
) -> u64 {
    let hu = h as usize;
    if w == 8 {
        let mut sum: uint64x2_t = vdupq_n_u64(0);
        for_each_row_pair_x2::<u16, u16, 8>(src, ss, dst, ds, hu, |s0, s1, d0, d1| {
            sum = mse_accumulate_u16_8x2(
                sum,
                ld_u16x8(s0),
                ld_u16x8(s1),
                ld_u16x8(d0),
                ld_u16x8(d1),
            );
        });
        vaddvq_u64(sum)
    } else {
        mse_wxh_16bit_highbd_impl(
            w,
            h,
            |_| unreachable!(),
            |r| {
                let r = r as usize;
                (
                    ld_u16_4x2_at(src, r * ss, ss),
                    ld_u16_4x2_at(src, (r + 2) * ss, ss),
                    ld_u16_4x2_at(dst, r * ds, ds),
                    ld_u16_4x2_at(dst, (r + 2) * ds, ds),
                )
            },
        )
    }
}

// SAFETY: caller guarantees `(w, h)` is in `{4, 8} x {4, 8}` and `dst`/`src`
// point to `h` readable rows of `w` `u16` values at `dstride`/`sstride`.
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_highbd_neon(
    dst: *mut u16,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    w: i32,
    h: i32,
) -> u64 {
    let (ds, ss, wu, hu) = (dstride as usize, sstride as usize, w as usize, h as usize);
    let (d_s, s_s) = (core::slice::from_raw_parts(dst, plane_span(hu, ds, wu)), core::slice::from_raw_parts(src, plane_span(hu, ss, wu)));
    mse_wxh_16bit_highbd_slice(d_s, ds, s_s, ss, w, h)
}
