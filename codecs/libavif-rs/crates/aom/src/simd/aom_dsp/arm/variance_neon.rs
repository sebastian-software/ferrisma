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

// Translated by hand from upstream/aom/aom_dsp/arm/variance_neon.c (ADR 0056).
// The kernels the still-image encoder dispatches are translated: the block
// variances (aom_variance{W}x{H}_neon), aom_get_var_sse_sum_8x8_quad_neon,
// aom_get_var_sse_sum_16x16_dual_neon, the block MSEs (aom_mse{W}x{H}_neon),
// aom_mse_wxh_16bit_neon and aom_mse_16xh_16bit_neon, with the static helpers
// they call. The sub-pixel and averaging kernels of the same file serve
// motion search and are out of scope until open question O2 is decided.
// Intrinsic sequences, helper structure, and names follow the original; the
// function-generating C macros (VARIANCE_WXH_NEON, MSE_WXH_NEON) become
// macro_rules! that receive the generated function and helper names
// explicitly, invoked in the original order.
use core::arch::aarch64::*;

use crate::simd::aom_dsp__arm__mem_neon::{
    for_each_row_pair, for_each_row_pair_x2, ld_u16_4x2_at, ld_u16x8, ld_u8_4x2_at, ld_u8x16,
    ld_u8x4_x2, load_u8x8, plane_span,
};

#[inline]
#[target_feature(enable = "neon")]
fn variance_4xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, h: usize) -> (u32, i32) {
    let mut sum_s16: int16x8_t = vdupq_n_s16(0);
    let mut sse_s32: int32x4_t = vdupq_n_s32(0);

    // Number of rows we can process before 'sum_s16' overflows:
    // 32767 / 255 ~= 128, but we use an 8-wide accumulator; so 256 4-wide rows.
    debug_assert!(h <= 256);

    for_each_row_pair_x2::<u8, u8, 4>(src, ss, ref_, rs, h, |s0, s1, r0, r1| {
        let s = ld_u8x4_x2(s0, s1);
        let r = ld_u8x4_x2(r0, r1);
        let diff: int16x8_t = vreinterpretq_s16_u16(vsubl_u8(s, r));

        sum_s16 = vaddq_s16(sum_s16, diff);

        sse_s32 = vmlal_s16(sse_s32, vget_low_s16(diff), vget_low_s16(diff));
        sse_s32 = vmlal_s16(sse_s32, vget_high_s16(diff), vget_high_s16(diff));
    });

    (vaddvq_s32(sse_s32) as u32, vaddlvq_s16(sum_s16))
}

#[inline]
#[target_feature(enable = "neon")]
fn variance_8xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, h: usize) -> (u32, i32) {
    let mut sum_s16: int16x8_t = vdupq_n_s16(0);
    let mut sse_s32: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];

    // Number of rows we can process before 'sum_s16' overflows:
    // 32767 / 255 ~= 128
    debug_assert!(h <= 128);

    for_each_row_pair::<u8, u8, 8>(src, ss, ref_, rs, h, |sr, rr| {
        let diff: int16x8_t = vreinterpretq_s16_u16(vsubl_u8(load_u8x8(sr), load_u8x8(rr)));

        sum_s16 = vaddq_s16(sum_s16, diff);

        sse_s32[0] = vmlal_s16(sse_s32[0], vget_low_s16(diff), vget_low_s16(diff));
        sse_s32[1] = vmlal_s16(sse_s32[1], vget_high_s16(diff), vget_high_s16(diff));
    });

    (
        vaddvq_s32(vaddq_s32(sse_s32[0], sse_s32[1])) as u32,
        vaddlvq_s16(sum_s16),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn variance_16xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, h: usize) -> (u32, i32) {
    let mut sum_s16: [int16x8_t; 2] = [vdupq_n_s16(0), vdupq_n_s16(0)];
    let mut sse_s32: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];

    // Number of rows we can process before 'sum_s16' accumulators overflow:
    // 32767 / 255 ~= 128, so 128 16-wide rows.
    debug_assert!(h <= 128);

    for_each_row_pair::<u8, u8, 16>(src, ss, ref_, rs, h, |sr, rr| {
        let (s, r) = (ld_u8x16(sr), ld_u8x16(rr));

        let diff_l: int16x8_t = vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(s), vget_low_u8(r)));
        let diff_h: int16x8_t = vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(s), vget_high_u8(r)));

        sum_s16[0] = vaddq_s16(sum_s16[0], diff_l);
        sum_s16[1] = vaddq_s16(sum_s16[1], diff_h);

        sse_s32[0] = vmlal_s16(sse_s32[0], vget_low_s16(diff_l), vget_low_s16(diff_l));
        sse_s32[1] = vmlal_s16(sse_s32[1], vget_high_s16(diff_l), vget_high_s16(diff_l));
        sse_s32[0] = vmlal_s16(sse_s32[0], vget_low_s16(diff_h), vget_low_s16(diff_h));
        sse_s32[1] = vmlal_s16(sse_s32[1], vget_high_s16(diff_h), vget_high_s16(diff_h));
    });

    (
        vaddvq_s32(vaddq_s32(sse_s32[0], sse_s32[1])) as u32,
        vaddlvq_s16(vaddq_s16(sum_s16[0], sum_s16[1])),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn variance_large_slice<const W: usize, const H_LIMIT: usize>(
    src: &[u8],
    ss: usize,
    ref_: &[u8],
    rs: usize,
    h: usize,
) -> (u32, i32) {
    let mut sum_s32: int32x4_t = vdupq_n_s32(0);
    let mut sse_s32: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];

    // 'H_LIMIT' is the number of 'W'-width rows we can process before our 16-bit
    // accumulator overflows. After hitting this limit we accumulate into 32-bit
    // elements.
    let mut rem = h;
    let mut row_off = 0usize;
    while rem > 0 {
        let chunk_h = rem.min(H_LIMIT);
        let mut sum_s16: [int16x8_t; 2] = [vdupq_n_s16(0), vdupq_n_s16(0)];
        for_each_row_pair::<u8, u8, W>(
            &src[row_off * ss..],
            ss,
            &ref_[row_off * rs..],
            rs,
            chunk_h,
            |sr, rr| {
                for (sc, rc) in sr.as_chunks::<16>().0.iter().zip(rr.as_chunks::<16>().0.iter()) {
                    let (s, r) = (ld_u8x16(sc), ld_u8x16(rc));

                    let diff_l: int16x8_t =
                        vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(s), vget_low_u8(r)));
                    let diff_h: int16x8_t =
                        vreinterpretq_s16_u16(vsubl_u8(vget_high_u8(s), vget_high_u8(r)));

                    sum_s16[0] = vaddq_s16(sum_s16[0], diff_l);
                    sum_s16[1] = vaddq_s16(sum_s16[1], diff_h);

                    sse_s32[0] = vmlal_s16(sse_s32[0], vget_low_s16(diff_l), vget_low_s16(diff_l));
                    sse_s32[1] =
                        vmlal_s16(sse_s32[1], vget_high_s16(diff_l), vget_high_s16(diff_l));
                    sse_s32[0] = vmlal_s16(sse_s32[0], vget_low_s16(diff_h), vget_low_s16(diff_h));
                    sse_s32[1] =
                        vmlal_s16(sse_s32[1], vget_high_s16(diff_h), vget_high_s16(diff_h));
                }
            },
        );

        sum_s32 = vpadalq_s16(sum_s32, sum_s16[0]);
        sum_s32 = vpadalq_s16(sum_s32, sum_s16[1]);

        row_off += chunk_h;
        rem -= chunk_h;
    }

    (
        vaddvq_s32(vaddq_s32(sse_s32[0], sse_s32[1])) as u32,
        vaddvq_s32(sum_s32),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn variance_eval_slice<const W: usize, const H: usize, const SHIFT: i32>(
    src: &[u8],
    ss: usize,
    ref_: &[u8],
    rs: usize,
) -> (u32, u32) {
    let (sse_val, sum) = match W {
        4 => variance_4xh_slice(src, ss, ref_, rs, H),
        8 => variance_8xh_slice(src, ss, ref_, rs, H),
        16 => variance_16xh_slice(src, ss, ref_, rs, H),
        32 => variance_large_slice::<32, 64>(src, ss, ref_, rs, H),
        64 => variance_large_slice::<64, 32>(src, ss, ref_, rs, H),
        _ => variance_large_slice::<128, 16>(src, ss, ref_, rs, H),
    };
    (sse_val, sse_val - ((sum as i64 * sum as i64) >> SHIFT) as u32)
}

// #define VARIANCE_WXH_NEON(w, h, shift)
macro_rules! variance_wxh_neon {
    ($name:ident, $w:literal, $h:literal, $shift:literal) => {
        // SAFETY: caller guarantees `src` and `ref_` each point to `$h`
        // readable rows of `$w` `u8` values at `src_stride`/`ref_stride` and
        // `sse` is valid for writes.
        pub unsafe extern "C-unwind" fn $name(
            src: *const u8,
            src_stride: i32,
            ref_: *const u8,
            ref_stride: i32,
            sse: *mut u32,
        ) -> u32 {
            let (ss, rs) = (src_stride as usize, ref_stride as usize);
            let (s_s, r_s) = (core::slice::from_raw_parts(src, plane_span($h, ss, $w)), core::slice::from_raw_parts(ref_, plane_span($h, rs, $w)));
            let (sse_val, var) = variance_eval_slice::<$w, $h, $shift>(s_s, ss, r_s, rs);
            *sse = sse_val;
            var
        }
    };
}

variance_wxh_neon!(aom_variance4x4_neon, 4, 4, 4);
variance_wxh_neon!(aom_variance4x8_neon, 4, 8, 5);

variance_wxh_neon!(aom_variance8x4_neon, 8, 4, 5);
variance_wxh_neon!(aom_variance8x8_neon, 8, 8, 6);
variance_wxh_neon!(aom_variance8x16_neon, 8, 16, 7);

variance_wxh_neon!(aom_variance16x8_neon, 16, 8, 7);
variance_wxh_neon!(aom_variance16x16_neon, 16, 16, 8);
variance_wxh_neon!(aom_variance16x32_neon, 16, 32, 9);

variance_wxh_neon!(aom_variance32x16_neon, 32, 16, 9);
variance_wxh_neon!(aom_variance32x32_neon, 32, 32, 10);
variance_wxh_neon!(aom_variance32x64_neon, 32, 64, 11);

variance_wxh_neon!(aom_variance64x32_neon, 64, 32, 11);
variance_wxh_neon!(aom_variance64x64_neon, 64, 64, 12);
variance_wxh_neon!(aom_variance64x128_neon, 64, 128, 13);

variance_wxh_neon!(aom_variance128x64_neon, 128, 64, 13);
variance_wxh_neon!(aom_variance128x128_neon, 128, 128, 14);

// #if !CONFIG_REALTIME_ONLY (both translated profiles)
variance_wxh_neon!(aom_variance4x16_neon, 4, 16, 6);
variance_wxh_neon!(aom_variance8x32_neon, 8, 32, 8);
variance_wxh_neon!(aom_variance16x4_neon, 16, 4, 6);
variance_wxh_neon!(aom_variance16x64_neon, 16, 64, 10);
variance_wxh_neon!(aom_variance32x8_neon, 32, 8, 8);
variance_wxh_neon!(aom_variance64x16_neon, 64, 16, 10);

#[inline]
#[target_feature(enable = "neon")]
fn get_var_sse_sum_8x8_quad_slice(
    src: &[u8],
    ss: usize,
    ref_: &[u8],
    rs: usize,
    sse8x8: &mut [u32; 4],
    sum8x8: &mut [i32; 4],
    tot_sse: &mut u32,
    tot_sum: &mut i32,
    var8x8: &mut [u32; 4],
) {
    for k in 0..4usize {
        let (s_val, sum_val) = variance_8xh_slice(&src[k * 8..], ss, &ref_[k * 8..], rs, 8);
        sse8x8[k] = s_val;
        sum8x8[k] = sum_val;
    }
    *tot_sse += sse8x8[0] + sse8x8[1] + sse8x8[2] + sse8x8[3];
    *tot_sum += sum8x8[0] + sum8x8[1] + sum8x8[2] + sum8x8[3];
    for i in 0..4usize {
        var8x8[i] = sse8x8[i] - ((sum8x8[i] as i64 * sum8x8[i] as i64) >> 6) as u32;
    }
}

// SAFETY: caller guarantees `src` and `ref_` each point to 8 readable rows of
// 32 `u8` values at `src_stride`/`ref_stride`, `sse8x8`, `sum8x8`, `var8x8`,
// `tot_sse`, and `tot_sum` are valid, properly aligned, initialized,
// non-overlapping writable outputs (disjoint from `src`/`ref_`), and `tot_sse`
// and `tot_sum` are already initialized because this kernel accumulates into
// them.
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_8x8_quad_neon(
    src: *const u8,
    src_stride: i32,
    ref_: *const u8,
    ref_stride: i32,
    sse8x8: *mut u32,
    sum8x8: *mut i32,
    tot_sse: *mut u32,
    tot_sum: *mut i32,
    var8x8: *mut u32,
) {
    let (ss, rs) = (src_stride as usize, ref_stride as usize);
    let (s_s, r_s) = (core::slice::from_raw_parts(src, plane_span(8, ss, 32)), core::slice::from_raw_parts(ref_, plane_span(8, rs, 32)));
    get_var_sse_sum_8x8_quad_slice(s_s, ss, r_s, rs, &mut *sse8x8.cast(), &mut *sum8x8.cast(), &mut *tot_sse, &mut *tot_sum, &mut *var8x8.cast());
}

#[inline]
#[target_feature(enable = "neon")]
fn get_var_sse_sum_16x16_dual_slice(
    src: &[u8],
    ss: usize,
    ref_: &[u8],
    rs: usize,
    sse16x16: &mut [u32; 2],
    tot_sse: &mut u32,
    tot_sum: &mut i32,
    var16x16: &mut [u32; 2],
) {
    let mut sum16x16 = [0i32; 2];
    for k in 0..2usize {
        let (s_val, sum_val) = variance_16xh_slice(&src[k * 16..], ss, &ref_[k * 16..], rs, 16);
        sse16x16[k] = s_val;
        sum16x16[k] = sum_val;
    }
    *tot_sse += sse16x16[0] + sse16x16[1];
    *tot_sum += sum16x16[0] + sum16x16[1];
    for i in 0..2usize {
        var16x16[i] = sse16x16[i] - ((sum16x16[i] as i64 * sum16x16[i] as i64) >> 8) as u32;
    }
}

// SAFETY: caller guarantees `src` and `ref_` each point to 16 readable rows of
// 32 `u8` values at `src_stride`/`ref_stride`, `sse16x16`, `var16x16`,
// `tot_sse`, and `tot_sum` are valid, properly aligned, initialized,
// non-overlapping writable outputs (disjoint from `src`/`ref_`), and `tot_sse`
// and `tot_sum` are already initialized because this kernel accumulates into
// them.
pub unsafe extern "C-unwind" fn aom_get_var_sse_sum_16x16_dual_neon(
    src: *const u8,
    src_stride: i32,
    ref_: *const u8,
    ref_stride: i32,
    sse16x16: *mut u32,
    tot_sse: *mut u32,
    tot_sum: *mut i32,
    var16x16: *mut u32,
) {
    let (ss, rs) = (src_stride as usize, ref_stride as usize);
    let (s_s, r_s) = (core::slice::from_raw_parts(src, plane_span(16, ss, 32)), core::slice::from_raw_parts(ref_, plane_span(16, rs, 32)));
    get_var_sse_sum_16x16_dual_slice(s_s, ss, r_s, rs, &mut *sse16x16.cast(), &mut *tot_sse, &mut *tot_sum, &mut *var16x16.cast());
}

#[inline]
#[target_feature(enable = "neon")]
fn mse8xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, h: usize) -> u32 {
    let mut sse_s32: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];

    for_each_row_pair_x2::<u8, u8, 8>(src, ss, ref_, rs, h, |s0, s1, r0, r1| {
        let diff0 = vsubl_u8(load_u8x8(s0), load_u8x8(r0));
        let diff1 = vsubl_u8(load_u8x8(s1), load_u8x8(r1));

        let diff_lo0 = vreinterpret_s16_u16(vget_low_u16(diff0));
        let diff_lo1 = vreinterpret_s16_u16(vget_low_u16(diff1));
        sse_s32[0] = vmlal_s16(sse_s32[0], diff_lo0, diff_lo0);
        sse_s32[1] = vmlal_s16(sse_s32[1], diff_lo1, diff_lo1);

        let diff_hi0 = vreinterpret_s16_u16(vget_high_u16(diff0));
        let diff_hi1 = vreinterpret_s16_u16(vget_high_u16(diff1));
        sse_s32[0] = vmlal_s16(sse_s32[0], diff_hi0, diff_hi0);
        sse_s32[1] = vmlal_s16(sse_s32[1], diff_hi1, diff_hi1);
    });

    sse_s32[0] = vaddq_s32(sse_s32[0], sse_s32[1]);
    vaddvq_u32(vreinterpretq_u32_s32(sse_s32[0]))
}

#[inline]
#[target_feature(enable = "neon")]
fn mse16xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, h: usize) -> u32 {
    let mut sse_s32: [int32x4_t; 4] = [
        vdupq_n_s32(0),
        vdupq_n_s32(0),
        vdupq_n_s32(0),
        vdupq_n_s32(0),
    ];

    for_each_row_pair_x2::<u8, u8, 16>(src, ss, ref_, rs, h, |s0, s1, r0, r1| {
        let (s0, s1, r0, r1) = (ld_u8x16(s0), ld_u8x16(s1), ld_u8x16(r0), ld_u8x16(r1));
        let diff0 = vsubl_u8(vget_low_u8(s0), vget_low_u8(r0));
        let diff1 = vsubl_u8(vget_high_u8(s0), vget_high_u8(r0));
        let diff2 = vsubl_u8(vget_low_u8(s1), vget_low_u8(r1));
        let diff3 = vsubl_u8(vget_high_u8(s1), vget_high_u8(r1));

        let diff_lo0 = vreinterpret_s16_u16(vget_low_u16(diff0));
        let diff_lo1 = vreinterpret_s16_u16(vget_low_u16(diff1));
        sse_s32[0] = vmlal_s16(sse_s32[0], diff_lo0, diff_lo0);
        sse_s32[1] = vmlal_s16(sse_s32[1], diff_lo1, diff_lo1);

        let diff_lo2 = vreinterpret_s16_u16(vget_low_u16(diff2));
        let diff_lo3 = vreinterpret_s16_u16(vget_low_u16(diff3));
        sse_s32[2] = vmlal_s16(sse_s32[2], diff_lo2, diff_lo2);
        sse_s32[3] = vmlal_s16(sse_s32[3], diff_lo3, diff_lo3);

        let diff_hi0 = vreinterpret_s16_u16(vget_high_u16(diff0));
        let diff_hi1 = vreinterpret_s16_u16(vget_high_u16(diff1));
        sse_s32[0] = vmlal_s16(sse_s32[0], diff_hi0, diff_hi0);
        sse_s32[1] = vmlal_s16(sse_s32[1], diff_hi1, diff_hi1);

        let diff_hi2 = vreinterpret_s16_u16(vget_high_u16(diff2));
        let diff_hi3 = vreinterpret_s16_u16(vget_high_u16(diff3));
        sse_s32[2] = vmlal_s16(sse_s32[2], diff_hi2, diff_hi2);
        sse_s32[3] = vmlal_s16(sse_s32[3], diff_hi3, diff_hi3);
    });

    sse_s32[0] = vaddq_s32(sse_s32[0], sse_s32[1]);
    sse_s32[2] = vaddq_s32(sse_s32[2], sse_s32[3]);
    sse_s32[0] = vaddq_s32(sse_s32[0], sse_s32[2]);

    vaddvq_u32(vreinterpretq_u32_s32(sse_s32[0]))
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_wxh_slice<const W: usize, const H: usize>(
    src: &[u8],
    ss: usize,
    ref_: &[u8],
    rs: usize,
) -> u32 {
    if W == 8 {
        mse8xh_slice(src, ss, ref_, rs, H)
    } else {
        mse16xh_slice(src, ss, ref_, rs, H)
    }
}

// #define MSE_WXH_NEON(w, h)
macro_rules! mse_wxh_neon {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `src` and `ref_` each point to `$h`
        // readable rows of `$w` `u8` values at `src_stride`/`ref_stride` and
        // `sse` is valid for writes.
        pub unsafe extern "C-unwind" fn $name(
            src: *const u8,
            src_stride: i32,
            ref_: *const u8,
            ref_stride: i32,
            sse: *mut u32,
        ) -> u32 {
            let (ss, rs) = (src_stride as usize, ref_stride as usize);
            let res = mse_wxh_slice::<$w, $h>(core::slice::from_raw_parts(src, plane_span($h, ss, $w)), ss, core::slice::from_raw_parts(ref_, plane_span($h, rs, $w)), rs);
            *sse = res;
            res
        }
    };
}

mse_wxh_neon!(aom_mse8x8_neon, 8, 8);
mse_wxh_neon!(aom_mse8x16_neon, 8, 16);

mse_wxh_neon!(aom_mse16x8_neon, 16, 8);
mse_wxh_neon!(aom_mse16x16_neon, 16, 16);

#[inline]
#[target_feature(enable = "neon")]
fn mse_accumulate_u16_u8_8x2(
    sum: uint64x2_t,
    s0: uint16x8_t,
    s1: uint16x8_t,
    d0: uint8x8_t,
    d1: uint8x8_t,
) -> uint64x2_t {
    let e0: int16x8_t = vreinterpretq_s16_u16(vsubw_u8(s0, d0));
    let e1: int16x8_t = vreinterpretq_s16_u16(vsubw_u8(s1, d1));

    let mut mse: int32x4_t = vmull_s16(vget_low_s16(e0), vget_low_s16(e0));
    mse = vmlal_s16(mse, vget_high_s16(e0), vget_high_s16(e0));
    mse = vmlal_s16(mse, vget_low_s16(e1), vget_low_s16(e1));
    mse = vmlal_s16(mse, vget_high_s16(e1), vget_high_s16(e1));

    vpadalq_u32(sum, vreinterpretq_u32_s32(mse))
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_wxh_16bit_impl(
    w: i32,
    mut h: i32,
    mut load_8x2: impl FnMut(isize) -> (uint16x8_t, uint16x8_t, uint8x8_t, uint8x8_t),
    mut load_4x4: impl FnMut(isize) -> (uint16x8_t, uint16x8_t, uint8x8_t, uint8x8_t),
) -> uint64x2_t {
    debug_assert!((w == 8 || w == 4) && (h == 8 || h == 4));

    let mut sum: uint64x2_t = vdupq_n_u64(0);
    let mut row: isize = 0;

    if w == 8 {
        loop {
            let (s0, s1, d0, d1) = load_8x2(row);
            sum = mse_accumulate_u16_u8_8x2(sum, s0, s1, d0, d1);
            row += 2;
            h -= 2;
            if h == 0 {
                break;
            }
        }
    } else {
        loop {
            let (s0, s1, d0, d1) = load_4x4(row);
            sum = mse_accumulate_u16_u8_8x2(sum, s0, s1, d0, d1);
            row += 4;
            h -= 4;
            if h == 0 {
                break;
            }
        }
    }

    sum
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_16xh_16bit_core(w: i32, mut block_mse: impl FnMut(i32) -> uint64x2_t) -> u64 {
    let mut sum: uint64x2_t = vdupq_n_u64(0);
    for blk in 0..(16 / w) {
        sum = vaddq_u64(sum, block_mse(blk));
    }
    vaddvq_u64(sum)
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_wxh_16bit_slice(
    dst: &[u8],
    ds: usize,
    src: &[u16],
    ss: usize,
    w: i32,
    h: i32,
) -> uint64x2_t {
    let hu = h as usize;
    if w == 8 {
        let mut sum: uint64x2_t = vdupq_n_u64(0);
        for_each_row_pair_x2::<u16, u8, 8>(src, ss, dst, ds, hu, |s0, s1, d0, d1| {
            sum = mse_accumulate_u16_u8_8x2(
                sum,
                ld_u16x8(s0),
                ld_u16x8(s1),
                load_u8x8(d0),
                load_u8x8(d1),
            );
        });
        sum
    } else {
        mse_wxh_16bit_impl(
            w,
            h,
            |_| unreachable!(),
            |r| {
                let r = r as usize;
                (
                    ld_u16_4x2_at(src, r * ss, ss),
                    ld_u16_4x2_at(src, (r + 2) * ss, ss),
                    ld_u8_4x2_at(dst, r * ds, (r + 1) * ds),
                    ld_u8_4x2_at(dst, (r + 2) * ds, (r + 3) * ds),
                )
            },
        )
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_wxh_16bit_entry_slice(
    dst: &[u8],
    ds: usize,
    src: &[u16],
    ss: usize,
    w: i32,
    h: i32,
) -> u64 {
    vaddvq_u64(mse_wxh_16bit_slice(dst, ds, src, ss, w, h))
}

#[inline]
#[target_feature(enable = "neon")]
fn mse_16xh_16bit_slice(dst: &[u8], ds: usize, src: &[u16], w: i32, h: i32) -> u64 {
    let (wu, hu) = (w as usize, h as usize);
    mse_16xh_16bit_core(w, |blk| {
        let b = blk as usize;
        mse_wxh_16bit_slice(&dst[b * wu..], ds, &src[b * wu * hu..], wu, w, h)
    })
}

// Computes mse for a given block size. This function gets called for specific
// block sizes, which are 8x8, 8x4, 4x8 and 4x4.
// SAFETY: caller guarantees `(w, h)` is in `{4, 8} x {4, 8}` and `dst`/`src`
// point to `h` readable rows of `w` elements at `dstride`/`sstride`.
pub unsafe extern "C-unwind" fn aom_mse_wxh_16bit_neon(
    dst: *mut u8,
    dstride: i32,
    src: *mut u16,
    sstride: i32,
    w: i32,
    h: i32,
) -> u64 {
    let (ds, ss, wu, hu) = (dstride as usize, sstride as usize, w as usize, h as usize);
    let (d_s, s_s) = (core::slice::from_raw_parts(dst, plane_span(hu, ds, wu)), core::slice::from_raw_parts(src, plane_span(hu, ss, wu)));
    mse_wxh_16bit_entry_slice(d_s, ds, s_s, ss, w, h)
}

// SAFETY: caller guarantees `(w, h)` is in `{4, 8} x {4, 8}`, `dst` points to
// `h` readable rows of 16 `u8` elements at `dstride`, and `src` points to
// `16 * h` readable `u16` elements packed as `16 / w` contiguous `w x h` blocks.
pub unsafe extern "C-unwind" fn aom_mse_16xh_16bit_neon(
    dst: *mut u8,
    dstride: i32,
    src: *mut u16,
    w: i32,
    h: i32,
) -> u64 {
    let (ds, hu) = (dstride as usize, h as usize);
    let (d_s, s_s) = (core::slice::from_raw_parts(dst, plane_span(hu, ds, 16)), core::slice::from_raw_parts(src, 16 * hu));
    mse_16xh_16bit_slice(d_s, ds, s_s, w, h)
}
