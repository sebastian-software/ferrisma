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
    array_ref, expect_dims, ld_u8_4x2_plane, ld_u8x16, ld_u8x4_x2, load_u8x8, row_arr, row_arr_at, Plane2D,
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
fn sse_wxh_plane(src: Plane2D<'_, u8>, ref_: Plane2D<'_, u8>, width: i32, height: i32) -> u32 {
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    let h = height as usize;
    if (width & 0x07) != 0 && ((width & 0x07) < 5) {
        for row in (0..h).step_by(2) {
            let mut j: i32 = 0;
            loop {
                let c = j as usize;
                sse_8x1_neon(
                    load_u8x8(row_arr_at(&src, row, c)),
                    load_u8x8(row_arr_at(&ref_, row, c)),
                    &mut sse,
                );
                sse_8x1_neon(
                    load_u8x8(row_arr_at(&src, row + 1, c)),
                    load_u8x8(row_arr_at(&ref_, row + 1, c)),
                    &mut sse,
                );
                j += 8;
                if !(j + 4 < width) {
                    break;
                }
            }
            let c = j as usize;
            sse_4x2_neon(
                ld_u8_4x2_plane(&src, row, row + 1, c),
                ld_u8_4x2_plane(&ref_, row, row + 1, c),
                &mut sse,
            );
        }
    } else {
        for y in 0..h {
            let (sr, rr) = (src.row(y), ref_.row(y));
            for (sc, rc) in sr.as_chunks::<8>().0.iter().zip(rr.as_chunks::<8>().0.iter()) {
                sse_8x1_neon(load_u8x8(sc), load_u8x8(rc), &mut sse);
            }
        }
    }
    vaddvq_u32(sse)
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_wide_plane<const W: usize>(src: Plane2D<'_, u8>, ref_: Plane2D<'_, u8>, height: usize) -> u32 {
    expect_dims(&src, W, height);
    expect_dims(&ref_, W, height);
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    for y in 0..height {
        let (sr, rr) = (row_arr::<u8, W>(&src, y), row_arr::<u8, W>(&ref_, y));
        for (sc, rc) in sr.as_chunks::<32>().0.iter().zip(rr.as_chunks::<32>().0.iter()) {
            sse_16x1_neon(ld_u8x16(array_ref(sc, 0)), ld_u8x16(array_ref(rc, 0)), &mut sse[0]);
            sse_16x1_neon(ld_u8x16(array_ref(sc, 16)), ld_u8x16(array_ref(rc, 16)), &mut sse[1]);
        }
    }
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_16xh_plane(src: Plane2D<'_, u8>, ref_: Plane2D<'_, u8>, height: usize) -> u32 {
    expect_dims(&src, 16, height);
    expect_dims(&ref_, 16, height);
    assert!(height % 2 == 0);
    let mut sse: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    for y in (0..height / 2).map(|pair| 2 * pair) {
        sse_16x1_neon(ld_u8x16(row_arr(&src, y)), ld_u8x16(row_arr(&ref_, y)), &mut sse[0]);
        sse_16x1_neon(
            ld_u8x16(row_arr(&src, y + 1)),
            ld_u8x16(row_arr(&ref_, y + 1)),
            &mut sse[1],
        );
    }
    vaddvq_u32(vaddq_u32(sse[0], sse[1]))
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_8xh_plane(src: Plane2D<'_, u8>, ref_: Plane2D<'_, u8>, height: usize) -> u32 {
    expect_dims(&src, 8, height);
    expect_dims(&ref_, 8, height);
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    for y in 0..height {
        sse_8x1_neon(load_u8x8(row_arr(&src, y)), load_u8x8(row_arr(&ref_, y)), &mut sse);
    }
    vaddvq_u32(sse)
}

#[inline]
#[target_feature(enable = "neon")]
fn sse_4xh_plane(src: Plane2D<'_, u8>, ref_: Plane2D<'_, u8>, height: usize) -> u32 {
    expect_dims(&src, 4, height);
    expect_dims(&ref_, 4, height);
    assert!(height % 2 == 0);
    let mut sse: uint32x4_t = vdupq_n_u32(0);
    for y in (0..height / 2).map(|pair| 2 * pair) {
        sse_4x2_neon(
            ld_u8x4_x2(row_arr(&src, y), row_arr(&src, y + 1)),
            ld_u8x4_x2(row_arr(&ref_, y), row_arr(&ref_, y + 1)),
            &mut sse,
        );
    }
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
fn sse_plane(src: Plane2D<'_, u8>, ref_: Plane2D<'_, u8>, width: i32, height: i32) -> i64 {
    let h = height as usize;
    let res = match width {
        4 => sse_4xh_plane(src, ref_, h),
        8 => sse_8xh_plane(src, ref_, h),
        16 => sse_16xh_plane(src, ref_, h),
        32 => sse_wide_plane::<32>(src, ref_, h),
        64 => sse_wide_plane::<64>(src, ref_, h),
        128 => sse_wide_plane::<128>(src, ref_, h),
        _ => sse_wxh_plane(src, ref_, width, height),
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
    let (h, rw) = (height as usize, sse_row_width(width));
    let src_p = Plane2D::from_raw(src, src_stride as isize, rw, h);
    let ref_p = Plane2D::from_raw(ref_, ref_stride as isize, rw, h);
    sse_plane(src_p, ref_p, width, height)
}
