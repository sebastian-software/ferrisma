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

// Translated by hand from upstream/aom/aom_dsp/arm/sse_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. C locals that the
// original leaves uninitialized start zeroed here.
#![allow(unused_mut, unused_parens, unused_variables, unused_braces, clippy::all)]

use core::arch::aarch64::*;

use crate::simd::aom_dsp__arm__mem_neon::load_unaligned_u8;

#[inline]
#[target_feature(enable = "neon")]
fn sse_16x1_neon(s: uint8x16_t, r: uint8x16_t, sse: &mut uint32x4_t) {
    let abs_diff: uint8x16_t = vabdq_u8(s, r);
    let abs_diff_lo: uint8x8_t = vget_low_u8(abs_diff);
    let abs_diff_hi: uint8x8_t = vget_high_u8(abs_diff);
    *sse = vpadalq_u16(*sse, vmull_u8(abs_diff_lo, abs_diff_lo));
    *sse = vpadalq_u16(*sse, vmull_u8(abs_diff_hi, abs_diff_hi));
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_8x1_neon(s: uint8x8_t, r: uint8x8_t, sse: &mut uint32x4_t) {
    let abs_diff: uint8x8_t = vabd_u8(s, r);
    *sse = vpadalq_u16(*sse, vmull_u8(abs_diff, abs_diff));
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_4x2_neon(s: uint8x8_t, r: uint8x8_t, sse: &mut uint32x4_t) {
    let abs_diff: uint8x8_t = vabd_u8(s, r);
    *sse = vpadalq_u16(*sse, vmull_u8(abs_diff, abs_diff));
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_wxh_neon(
    width: i32,
    height: i32,
    mut load_8x1: impl FnMut(isize, isize) -> (uint8x8_t, uint8x8_t),
    mut load_4x2: impl FnMut(isize, isize) -> (uint8x8_t, uint8x8_t),
) -> u32 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    if (width & 0x07) != 0 && ((width & 0x07) < 5) {
        let mut row: isize = 0;
        let mut i: i32 = height;
        loop {
            let mut j: i32 = 0;
            loop {
                let (s0, r0) = load_8x1(row, j as isize);
                sse_8x1_neon(s0, r0, &mut sse);
                let (s1, r1) = load_8x1(row + 1, j as isize);
                sse_8x1_neon(s1, r1, &mut sse);
                j += 8;
                if !(j + 4 < width) {
                    break;
                }
            }
            let (s, r) = load_4x2(row, j as isize);
            sse_4x2_neon(s, r, &mut sse);
            row += 2;
            i -= 2;
            if i == 0 {
                break;
            }
        }
    } else {
        let mut row: isize = 0;
        let mut i: i32 = height;
        loop {
            let mut j: i32 = 0;
            loop {
                let (s, r) = load_8x1(row, j as isize);
                sse_8x1_neon(s, r, &mut sse);
                j += 8;
                if !(j < width) {
                    break;
                }
            }
            row += 1;
            i -= 1;
            if i == 0 {
                break;
            }
        }
    }
    vaddvq_u32(sse)
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_128xh_neon(
    height: i32,
    mut load_16x1: impl FnMut(isize, isize) -> (uint8x16_t, uint8x16_t),
) -> u32 {
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    let mut row: isize = 0;
    let mut i: i32 = height;
    loop {
        for k in 0..4isize {
            let (s0, r0) = load_16x1(row, k * 32);
            sse_16x1_neon(s0, r0, &mut sse[0]);
            let (s1, r1) = load_16x1(row, k * 32 + 16);
            sse_16x1_neon(s1, r1, &mut sse[1]);
        }
        row += 1;
        i -= 1;
        if i == 0 {
            break;
        }
    }
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_64xh_neon(
    height: i32,
    mut load_16x1: impl FnMut(isize, isize) -> (uint8x16_t, uint8x16_t),
) -> u32 {
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    let mut row: isize = 0;
    let mut i: i32 = height;
    loop {
        for k in 0..2isize {
            let (s0, r0) = load_16x1(row, k * 32);
            sse_16x1_neon(s0, r0, &mut sse[0]);
            let (s1, r1) = load_16x1(row, k * 32 + 16);
            sse_16x1_neon(s1, r1, &mut sse[1]);
        }
        row += 1;
        i -= 1;
        if i == 0 {
            break;
        }
    }
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_32xh_neon(
    height: i32,
    mut load_16x1: impl FnMut(isize, isize) -> (uint8x16_t, uint8x16_t),
) -> u32 {
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    let mut row: isize = 0;
    let mut i: i32 = height;
    loop {
        let (s0, r0) = load_16x1(row, 0);
        sse_16x1_neon(s0, r0, &mut sse[0]);
        let (s1, r1) = load_16x1(row, 16);
        sse_16x1_neon(s1, r1, &mut sse[1]);
        row += 1;
        i -= 1;
        if i == 0 {
            break;
        }
    }
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_16xh_neon(
    height: i32,
    mut load_16x1: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
) -> u32 {
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    let mut row: isize = 0;
    let mut i: i32 = height;
    loop {
        let (s0, r0) = load_16x1(row);
        sse_16x1_neon(s0, r0, &mut sse[0]);
        let (s1, r1) = load_16x1(row + 1);
        sse_16x1_neon(s1, r1, &mut sse[1]);
        row += 2;
        i -= 2;
        if i == 0 {
            break;
        }
    }
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_8xh_neon(
    height: i32,
    mut load_8x1: impl FnMut(isize) -> (uint8x8_t, uint8x8_t),
) -> u32 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    let mut row: isize = 0;
    let mut i: i32 = height;
    loop {
        let (s, r) = load_8x1(row);
        sse_8x1_neon(s, r, &mut sse);
        row += 1;
        i -= 1;
        if i == 0 {
            break;
        }
    }
    vaddvq_u32(sse)
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_4xh_neon(
    height: i32,
    mut load_4x2: impl FnMut(isize) -> (uint8x8_t, uint8x8_t),
) -> u32 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    let mut row: isize = 0;
    let mut i: i32 = height;
    loop {
        let (s, r) = load_4x2(row);
        sse_4x2_neon(s, r, &mut sse);
        row += 2;
        i -= 2;
        if i == 0 {
            break;
        }
    }
    vaddvq_u32(sse)
}

// SAFETY: caller guarantees `width > 0` and `height > 0` (even when `width == 4`,
// `width == 16`, or `(width & 7) in 1..=4`), and `src`/`ref_` each point to
// `height` readable rows at `src_stride`/`ref_stride` covering at least:
// - `width` bytes when `width` is in `{4, 8, 16, 32, 64, 128}` or `(width & 7) == 0`
//   or `4`,
// - `width` rounded up to a 4-byte block when `width > 4` and `(width & 7)` is
//   `1..=3` (the trailing `load_4x2` reads a 4-byte block past `width`),
// - `width` rounded up to an 8-byte block when `(width & 7) >= 5`,
// - `12` bytes per row if `width < 4`.
pub unsafe extern "C-unwind" fn aom_sse_neon(
    src: *const u8,
    src_stride: i32,
    ref_: *const u8,
    ref_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let ss = src_stride as isize;
    let rs = ref_stride as isize;
    let load_16 = |r: isize, c: isize| (vld1q_u8(src.offset(r * ss + c)), vld1q_u8(ref_.offset(r * rs + c)));
    let load_8 = |r: isize, c: isize| (vld1_u8(src.offset(r * ss + c)), vld1_u8(ref_.offset(r * rs + c)));
    let load_4x2 = |r: isize, c: isize| {
        (
            load_unaligned_u8(src.offset(r * ss + c), ss),
            load_unaligned_u8(ref_.offset(r * rs + c), rs),
        )
    };
    let res = match width {
        4 => sse_4xh_neon(height, |r| load_4x2(r, 0)),
        8 => sse_8xh_neon(height, |r| load_8(r, 0)),
        16 => sse_16xh_neon(height, |r| load_16(r, 0)),
        32 => sse_32xh_neon(height, load_16),
        64 => sse_64xh_neon(height, load_16),
        128 => sse_128xh_neon(height, load_16),
        _ => sse_wxh_neon(width, height, load_8, load_4x2),
    };
    res as i64
}
