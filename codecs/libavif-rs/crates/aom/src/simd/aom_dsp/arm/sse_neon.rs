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

use crate::simd::aom_dsp__arm__mem_neon::{
    for_each_row_pair, for_each_row_pair_dyn, for_each_row_pair_x2, ld_u8_4x2_at, ld_u8x16,
    ld_u8x4_x2, ld_u8x8_at, load_u8x8, plane_span,
};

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
fn sse_wxh_slice(
    src: &[u8],
    ss: usize,
    ref_: &[u8],
    rs: usize,
    width: i32,
    height: i32,
) -> u32 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    if (width & 0x07) != 0 && ((width & 0x07) < 5) {
        let mut row: usize = 0;
        let mut i: i32 = height;
        loop {
            let mut j: i32 = 0;
            loop {
                let (so, ro) = (row * ss + j as usize, row * rs + j as usize);
                sse_8x1_neon(ld_u8x8_at(src, so), ld_u8x8_at(ref_, ro), &mut sse);
                sse_8x1_neon(ld_u8x8_at(src, so + ss), ld_u8x8_at(ref_, ro + rs), &mut sse);
                j += 8;
                if !(j + 4 < width) {
                    break;
                }
            }
            let (so, ro) = (row * ss + j as usize, row * rs + j as usize);
            sse_4x2_neon(
                ld_u8_4x2_at(src, so, so + ss),
                ld_u8_4x2_at(ref_, ro, ro + rs),
                &mut sse,
            );
            row += 2;
            i -= 2;
            if i == 0 {
                break;
            }
        }
    } else {
        let rw = ((width + 7) & !7) as usize;
        for_each_row_pair_dyn(src, ss, ref_, rs, rw, height as usize, |sr, rr| {
            for (sc, rc) in sr.as_chunks::<8>().0.iter().zip(rr.as_chunks::<8>().0.iter()) {
                sse_8x1_neon(load_u8x8(sc), load_u8x8(rc), &mut sse);
            }
        });
    }
    vaddvq_u32(sse)
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_wide_slice<const W: usize>(src: &[u8], ss: usize, ref_: &[u8], rs: usize, height: usize) -> u32 {
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    for_each_row_pair::<u8, u8, W>(src, ss, ref_, rs, height, |sr, rr| {
        for (sc, rc) in sr.as_chunks::<32>().0.iter().zip(rr.as_chunks::<32>().0.iter()) {
            let (s0, s1) = sc.split_first_chunk::<16>().unwrap();
            let s1: &[u8; 16] = s1.try_into().unwrap();
            let (r0, r1) = rc.split_first_chunk::<16>().unwrap();
            let r1: &[u8; 16] = r1.try_into().unwrap();
            sse_16x1_neon(ld_u8x16(s0), ld_u8x16(r0), &mut sse[0]);
            sse_16x1_neon(ld_u8x16(s1), ld_u8x16(r1), &mut sse[1]);
        }
    });
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_16xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, height: usize) -> u32 {
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    for_each_row_pair_x2::<u8, u8, 16>(src, ss, ref_, rs, height, |s0, s1, r0, r1| {
        sse_16x1_neon(ld_u8x16(s0), ld_u8x16(r0), &mut sse[0]);
        sse_16x1_neon(ld_u8x16(s1), ld_u8x16(r1), &mut sse[1]);
    });
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_8xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, height: usize) -> u32 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    for_each_row_pair::<u8, u8, 8>(src, ss, ref_, rs, height, |sr, rr| {
        sse_8x1_neon(load_u8x8(sr), load_u8x8(rr), &mut sse);
    });
    vaddvq_u32(sse)
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_4xh_slice(src: &[u8], ss: usize, ref_: &[u8], rs: usize, height: usize) -> u32 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    for_each_row_pair_x2::<u8, u8, 4>(src, ss, ref_, rs, height, |s0, s1, r0, r1| {
        sse_4x2_neon(ld_u8x4_x2(s0, s1), ld_u8x4_x2(r0, r1), &mut sse);
    });
    vaddvq_u32(sse)
}

#[inline(always)]
fn sse_row_width(width: i32) -> usize {
    match width {
        4 | 8 | 16 | 32 | 64 | 128 => width as usize,
        w if w < 4 => 12,
        w if (w & 7) != 0 && (w & 7) < 5 => ((w + 3) & !3) as usize,
        w => ((w + 7) & !7) as usize,
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_slice(
    src: &[u8],
    ss: usize,
    ref_: &[u8],
    rs: usize,
    width: i32,
    height: i32,
) -> i64 {
    let h = height as usize;
    let res = match width {
        4 => sse_4xh_slice(src, ss, ref_, rs, h),
        8 => sse_8xh_slice(src, ss, ref_, rs, h),
        16 => sse_16xh_slice(src, ss, ref_, rs, h),
        32 => sse_wide_slice::<32>(src, ss, ref_, rs, h),
        64 => sse_wide_slice::<64>(src, ss, ref_, rs, h),
        128 => sse_wide_slice::<128>(src, ss, ref_, rs, h),
        _ => sse_wxh_slice(src, ss, ref_, rs, width, height),
    };
    res as i64
}

// SAFETY: caller guarantees `width > 0` and `height > 0` (even when `width == 4`,
// `width == 16`, or `(width & 7) in 1..=4`), and `src`/`ref_` each point to
// `height` readable rows at `src_stride`/`ref_stride` covering at least
// `sse_row_width(width)` bytes.
pub unsafe extern "C-unwind" fn aom_sse_neon(
    src: *const u8,
    src_stride: i32,
    ref_: *const u8,
    ref_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let (ss, rs, h, rw) = (src_stride as usize, ref_stride as usize, height as usize, sse_row_width(width));
    let src_s = core::slice::from_raw_parts(src, plane_span(h, ss, rw));
    let ref_s = core::slice::from_raw_parts(ref_, plane_span(h, rs, rw));
    sse_slice(src_s, ss, ref_s, rs, width, height)
}
