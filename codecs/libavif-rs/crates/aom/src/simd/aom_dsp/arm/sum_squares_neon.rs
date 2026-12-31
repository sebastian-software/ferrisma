/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/arm/sum_squares_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained (the selected
// configuration has CONFIG_AV1_HIGHBITDEPTH set). C locals that the original
// leaves uninitialized start zeroed here; LIKELY() is a branch hint only.
// Unsigned C arithmetic wraps, so the variance results use wrapping
// operations.
#![allow(unused_mut, unused_parens, unused_variables, unused_braces, clippy::all)]

use core::arch::aarch64::*;

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::simd::aom_dsp__arm__mem_neon::{
    ld_s16x4_at, ld_s16x8_at, ld_u16x4_at, ld_u16x8_at, ld_u8_4x2_at, ld_u8x16_at, ld_u8x8_at,
    load_s16x8, plane_span,
};

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_2d_i16_4x4_neon(mut load_row: impl FnMut(isize) -> int16x4_t) -> u64 {
    let s0: int16x4_t = load_row(0);
    let s1: int16x4_t = load_row(1);
    let s2: int16x4_t = load_row(2);
    let s3: int16x4_t = load_row(3);
    let mut sum_squares: int32x4_t = vmull_s16(s0, s0);
    sum_squares = vmlal_s16(sum_squares, s1, s1);
    sum_squares = vmlal_s16(sum_squares, s2, s2);
    sum_squares = vmlal_s16(sum_squares, s3, s3);
    vaddlvq_u32(vreinterpretq_u32_s32(sum_squares))
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_2d_i16_4xn_neon(
    height: i32,
    mut load_row: impl FnMut(isize) -> int16x4_t,
) -> u64 {
    let mut sum_squares: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];
    let mut row: isize = 0;
    let mut h: i32 = height;
    loop {
        let s0: int16x4_t = load_row(row);
        let s1: int16x4_t = load_row(row + 1);
        let s2: int16x4_t = load_row(row + 2);
        let s3: int16x4_t = load_row(row + 3);
        sum_squares[0] = vmlal_s16(sum_squares[0], s0, s0);
        sum_squares[0] = vmlal_s16(sum_squares[0], s1, s1);
        sum_squares[1] = vmlal_s16(sum_squares[1], s2, s2);
        sum_squares[1] = vmlal_s16(sum_squares[1], s3, s3);
        row += 4;
        h -= 4;
        if h == 0 {
            break;
        }
    }
    vaddlvq_u32(vreinterpretq_u32_s32(vaddq_s32(
        sum_squares[0],
        sum_squares[1],
    )))
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_2d_i16_nxn_neon(
    width: i32,
    height: i32,
    mut load_chunk: impl FnMut(isize, isize) -> int16x8_t,
) -> u64 {
    let mut sum_squares: uint64x2_t = vdupq_n_u64(0);
    let mut row: isize = 0;
    let mut h: i32 = height;
    loop {
        let mut ss_row: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];
        let mut w: i32 = 0;
        loop {
            let c = w as isize;
            let s0: int16x8_t = load_chunk(row, c);
            let s1: int16x8_t = load_chunk(row + 1, c);
            let s2: int16x8_t = load_chunk(row + 2, c);
            let s3: int16x8_t = load_chunk(row + 3, c);
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s0), vget_low_s16(s0));
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s1), vget_low_s16(s1));
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s2), vget_low_s16(s2));
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s3), vget_low_s16(s3));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s0), vget_high_s16(s0));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s1), vget_high_s16(s1));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s2), vget_high_s16(s2));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s3), vget_high_s16(s3));
            w += 8;
            if w >= width {
                break;
            }
        }
        sum_squares = vpadalq_u32(
            sum_squares,
            vreinterpretq_u32_s32(vaddq_s32(ss_row[0], ss_row[1])),
        );
        row += 4;
        h -= 4;
        if h == 0 {
            break;
        }
    }
    vaddvq_u64(sum_squares)
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_2d_i16_dispatch(
    width: i32,
    height: i32,
    load_4: impl FnMut(isize) -> int16x4_t,
    load_8: impl FnMut(isize, isize) -> int16x8_t,
    fallback: impl FnOnce() -> u64,
) -> u64 {
    if width == 4 && height == 4 {
        sum_squares_2d_i16_4x4_neon(load_4)
    } else if width == 4 && (height & 3) == 0 {
        sum_squares_2d_i16_4xn_neon(height, load_4)
    } else if (width & 7) == 0 && (height & 3) == 0 {
        sum_squares_2d_i16_nxn_neon(width, height, load_8)
    } else {
        fallback()
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_2d_i16_nxn_strided(src: &[i16], s: usize, width: usize, height: usize) -> u64 {
    let mut sum_squares: uint64x2_t = vdupq_n_u64(0);
    let strips = height / 4;
    let strip_s = 4 * s;
    let mut acc_strip = |strip: &[i16]| {
        let (r0, rest) = strip.split_at(s);
        let (r1, rest) = rest.split_at(s);
        let (r2, r3) = rest.split_at(s);
        let mut ss_row: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];
        for (((c0, c1), c2), c3) in r0[..width]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(r1[..width].as_chunks::<8>().0.iter())
            .zip(r2[..width].as_chunks::<8>().0.iter())
            .zip(r3[..width].as_chunks::<8>().0.iter())
        {
            let (s0, s1, s2, s3) = (load_s16x8(c0), load_s16x8(c1), load_s16x8(c2), load_s16x8(c3));
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s0), vget_low_s16(s0));
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s1), vget_low_s16(s1));
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s2), vget_low_s16(s2));
            ss_row[0] = vmlal_s16(ss_row[0], vget_low_s16(s3), vget_low_s16(s3));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s0), vget_high_s16(s0));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s1), vget_high_s16(s1));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s2), vget_high_s16(s2));
            ss_row[1] = vmlal_s16(ss_row[1], vget_high_s16(s3), vget_high_s16(s3));
        }
        sum_squares = vpadalq_u32(
            sum_squares,
            vreinterpretq_u32_s32(vaddq_s32(ss_row[0], ss_row[1])),
        );
    };
    let (head, tail) = src.split_at((strips - 1) * strip_s);
    for strip in head.chunks_exact(strip_s) {
        acc_strip(strip);
    }
    acc_strip(tail);
    vaddvq_u64(sum_squares)
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_2d_i16_slice(src: &[i16], s: usize, width: i32, height: i32) -> u64 {
    if (width & 7) == 0 && (height & 3) == 0 && height > 0 && s >= width as usize {
        return sum_squares_2d_i16_nxn_strided(src, s, width as usize, height as usize);
    }
    sum_squares_2d_i16_dispatch(
        width,
        height,
        |r| ld_s16x4_at(src, r as usize * s),
        |r, c| ld_s16x8_at(src, r as usize * s + c as usize),
        || {
            let mut ss = 0u64;
            for r in 0..height as usize {
                for c in 0..width as usize {
                    let v = src[r * s + c] as i32;
                    ss += (v * v) as u64;
                }
            }
            ss
        },
    )
}

// SAFETY: caller guarantees `src` points to `height` readable rows of `width`
// `i16` values separated by `stride` elements.
pub unsafe extern "C-unwind" fn aom_sum_squares_2d_i16_neon(
    src: *const i16,
    stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let s = stride as usize;
    let slice = core::slice::from_raw_parts(src, plane_span(height as usize, s, width as usize));
    sum_squares_2d_i16_slice(slice, s, width, height)
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_sse_2d_i16_4x4_neon(mut load_row: impl FnMut(isize) -> int16x4_t) -> (i32, u64) {
    let s0: int16x4_t = load_row(0);
    let s1: int16x4_t = load_row(1);
    let s2: int16x4_t = load_row(2);
    let s3: int16x4_t = load_row(3);
    let mut sse: int32x4_t = vmull_s16(s0, s0);
    sse = vmlal_s16(sse, s1, s1);
    sse = vmlal_s16(sse, s2, s2);
    sse = vmlal_s16(sse, s3, s3);
    let sum_01: int32x4_t = vaddl_s16(s0, s1);
    let sum_23: int32x4_t = vaddl_s16(s2, s3);
    (
        vaddvq_s32(vaddq_s32(sum_01, sum_23)),
        vaddlvq_u32(vreinterpretq_u32_s32(sse)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_sse_2d_i16_4xn_neon(
    height: i32,
    mut load_row: impl FnMut(isize) -> int16x4_t,
) -> (i32, u64) {
    let mut sse: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];
    let mut sum_acc: [int32x2_t; 2] = [vdup_n_s32(0), vdup_n_s32(0)];
    let mut row: isize = 0;
    let mut h: i32 = height;
    loop {
        let s0: int16x4_t = load_row(row);
        let s1: int16x4_t = load_row(row + 1);
        let s2: int16x4_t = load_row(row + 2);
        let s3: int16x4_t = load_row(row + 3);
        sse[0] = vmlal_s16(sse[0], s0, s0);
        sse[0] = vmlal_s16(sse[0], s1, s1);
        sse[1] = vmlal_s16(sse[1], s2, s2);
        sse[1] = vmlal_s16(sse[1], s3, s3);
        sum_acc[0] = vpadal_s16(sum_acc[0], s0);
        sum_acc[0] = vpadal_s16(sum_acc[0], s1);
        sum_acc[1] = vpadal_s16(sum_acc[1], s2);
        sum_acc[1] = vpadal_s16(sum_acc[1], s3);
        row += 4;
        h -= 4;
        if h == 0 {
            break;
        }
    }
    (
        vaddvq_s32(vcombine_s32(sum_acc[0], sum_acc[1])),
        vaddlvq_u32(vreinterpretq_u32_s32(vaddq_s32(sse[0], sse[1]))),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_sse_2d_i16_nxn_neon(
    width: i32,
    height: i32,
    mut load_chunk: impl FnMut(isize, isize) -> int16x8_t,
) -> (i32, u64) {
    let mut sse: uint64x2_t = vdupq_n_u64(0);
    let mut sum_acc: int32x4_t = vdupq_n_s32(0);
    let mut row: isize = 0;
    let mut h: i32 = height;
    loop {
        let mut sse_row: [int32x4_t; 2] = [vdupq_n_s32(0), vdupq_n_s32(0)];
        let mut w: i32 = 0;
        loop {
            let c = w as isize;
            let s0: int16x8_t = load_chunk(row, c);
            let s1: int16x8_t = load_chunk(row + 1, c);
            let s2: int16x8_t = load_chunk(row + 2, c);
            let s3: int16x8_t = load_chunk(row + 3, c);
            sse_row[0] = vmlal_s16(sse_row[0], vget_low_s16(s0), vget_low_s16(s0));
            sse_row[0] = vmlal_s16(sse_row[0], vget_low_s16(s1), vget_low_s16(s1));
            sse_row[0] = vmlal_s16(sse_row[0], vget_low_s16(s2), vget_low_s16(s2));
            sse_row[0] = vmlal_s16(sse_row[0], vget_low_s16(s3), vget_low_s16(s3));
            sse_row[1] = vmlal_s16(sse_row[1], vget_high_s16(s0), vget_high_s16(s0));
            sse_row[1] = vmlal_s16(sse_row[1], vget_high_s16(s1), vget_high_s16(s1));
            sse_row[1] = vmlal_s16(sse_row[1], vget_high_s16(s2), vget_high_s16(s2));
            sse_row[1] = vmlal_s16(sse_row[1], vget_high_s16(s3), vget_high_s16(s3));
            sum_acc = vpadalq_s16(sum_acc, s0);
            sum_acc = vpadalq_s16(sum_acc, s1);
            sum_acc = vpadalq_s16(sum_acc, s2);
            sum_acc = vpadalq_s16(sum_acc, s3);
            w += 8;
            if w >= width {
                break;
            }
        }
        sse = vpadalq_u32(sse, vreinterpretq_u32_s32(vaddq_s32(sse_row[0], sse_row[1])));
        row += 4;
        h -= 4;
        if h == 0 {
            break;
        }
    }
    (vaddvq_s32(sum_acc), vaddvq_u64(sse))
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_sse_2d_i16_dispatch(
    width: i32,
    height: i32,
    sum: &mut i32,
    load_4: impl FnMut(isize) -> int16x4_t,
    load_8: impl FnMut(isize, isize) -> int16x8_t,
    fallback: impl FnOnce(&mut i32) -> u64,
) -> u64 {
    if width == 4 && height == 4 {
        let (delta, sse) = sum_sse_2d_i16_4x4_neon(load_4);
        *sum += delta;
        sse
    } else if width == 4 && (height & 3) == 0 {
        let (delta, sse) = sum_sse_2d_i16_4xn_neon(height, load_4);
        *sum += delta;
        sse
    } else if (width & 7) == 0 && (height & 3) == 0 {
        let (delta, sse) = sum_sse_2d_i16_nxn_neon(width, height, load_8);
        *sum += delta;
        sse
    } else {
        fallback(sum)
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_sse_2d_i16_slice(src: &[i16], s: usize, width: i32, height: i32, sum: &mut i32) -> u64 {
    sum_sse_2d_i16_dispatch(
        width,
        height,
        sum,
        |r| ld_s16x4_at(src, r as usize * s),
        |r, c| ld_s16x8_at(src, r as usize * s + c as usize),
        |sum_ref| {
            let mut ss = 0u64;
            for r in 0..height as usize {
                for c in 0..width as usize {
                    let v = src[r * s + c] as i32;
                    *sum_ref += v;
                    ss += (v * v) as u64;
                }
            }
            ss
        },
    )
}

// SAFETY: caller guarantees `src` points to `height` readable rows of `width`
// `i16` values separated by `stride` elements, and `sum` is valid, aligned,
// and non-overlapping with `src` for reads and writes.
pub unsafe extern "C-unwind" fn aom_sum_sse_2d_i16_neon(
    src: *const i16,
    stride: i32,
    width: i32,
    height: i32,
    sum: *mut i32,
) -> u64 {
    let s = stride as usize;
    let slice = core::slice::from_raw_parts(src, plane_span(height as usize, s, width as usize));
    sum_sse_2d_i16_slice(slice, s, width, height, &mut *sum)
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_i16_4xn_neon(
    n: u32,
    mut load_4: impl FnMut(isize) -> int16x4_t,
    mut load_1: impl FnMut(isize) -> i16,
) -> u64 {
    let mut sum_u64: uint64x2_t = vdupq_n_u64(0);
    let mut off: isize = 0;
    let mut i: i32 = n as i32;
    loop {
        let s0: int16x4_t = load_4(off);
        let sum: uint32x4_t = vreinterpretq_u32_s32(vmull_s16(s0, s0));
        sum_u64 = vpadalq_u32(sum_u64, sum);
        off += 4;
        i -= 4;
        if i < 4 {
            break;
        }
    }
    let mut total = vaddvq_u64(sum_u64);
    for k in 0..i as isize {
        let v = load_1(off + k) as i32;
        total += (v * v) as u64;
    }
    total
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_i16_8xn_neon(
    n: u32,
    mut load_8: impl FnMut(isize) -> int16x8_t,
    mut load_1: impl FnMut(isize) -> i16,
) -> u64 {
    let mut sum_u64: [uint64x2_t; 2] = [vdupq_n_u64(0), vdupq_n_u64(0)];
    let mut off: isize = 0;
    let mut i: i32 = n as i32;
    loop {
        let s0: int16x8_t = load_8(off);
        let sum0: uint32x4_t = vreinterpretq_u32_s32(vmull_s16(vget_low_s16(s0), vget_low_s16(s0)));
        let sum1: uint32x4_t =
            vreinterpretq_u32_s32(vmull_s16(vget_high_s16(s0), vget_high_s16(s0)));
        sum_u64[0] = vpadalq_u32(sum_u64[0], sum0);
        sum_u64[1] = vpadalq_u32(sum_u64[1], sum1);
        off += 8;
        i -= 8;
        if i < 8 {
            break;
        }
    }
    let mut total = vaddvq_u64(vaddq_u64(sum_u64[0], sum_u64[1]));
    for k in 0..i as isize {
        let v = load_1(off + k) as i32;
        total += (v * v) as u64;
    }
    total
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_i16_dispatch(
    n: u32,
    load_8: impl FnMut(isize) -> int16x8_t,
    load_4: impl FnMut(isize) -> int16x4_t,
    load_1: impl FnMut(isize) -> i16,
    fallback: impl FnOnce() -> u64,
) -> u64 {
    if n >= 8 {
        sum_squares_i16_8xn_neon(n, load_8, load_1)
    } else if n >= 4 {
        sum_squares_i16_4xn_neon(n, load_4, load_1)
    } else {
        fallback()
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn sum_squares_i16_slice(src: &[i16], n: u32) -> u64 {
    sum_squares_i16_dispatch(
        n,
        |off| ld_s16x8_at(src, off as usize),
        |off| ld_s16x4_at(src, off as usize),
        |off| src[off as usize],
        || src.iter().map(|&x| (x as i32 * x as i32) as u64).sum(),
    )
}

// SAFETY: caller guarantees `src` points to `n` readable `i16` values.
pub unsafe extern "C-unwind" fn aom_sum_squares_i16_neon(src: *const i16, n: u32) -> u64 {
    if n == 0 { return 0; }
    sum_squares_i16_slice(core::slice::from_raw_parts(src, n as usize), n)
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u8_4xh_neon(
    width: i32,
    height: i32,
    mut load_4x2: impl FnMut(isize, isize) -> uint8x8_t,
    mut load_1: impl FnMut(isize, isize) -> u8,
) -> u64 {
    let mut sum: u64 = 0;
    let mut sse: u64 = 0;
    let mut sum_u32: uint32x2_t = vdup_n_u32(0);
    let mut sse_u32: uint32x4_t = vdupq_n_u32(0);
    // 255*256 = 65280, so we can accumulate up to 256 8-bit elements in a 16-bit
    // element before we need to accumulate to 32-bit elements. Since we're
    // accumulating in uint16x4_t vectors, this means we can accumulate up to 4
    // rows of 256 elements. Therefore the limit can be computed as: h_limit = (4
    // * 256) / width.
    let h_limit: i32 = (4 * 256) / width;
    let mut h_tmp: i32 = if height > h_limit { h_limit } else { height };
    let mut h: i32 = 0;
    loop {
        let mut sum_u16: uint16x4_t = vdup_n_u16(0);
        loop {
            let mut col: isize = 0;
            let mut w: i32 = width;
            loop {
                let s0: uint8x8_t = load_4x2(h as isize, col);
                sum_u16 = vpadal_u8(sum_u16, s0);
                let sse_u16: uint16x8_t = vmull_u8(s0, s0);
                sse_u32 = vpadalq_u16(sse_u32, sse_u16);
                col += 8;
                w -= 8;
                if w < 8 {
                    break;
                }
            }
            // Process remaining columns in the row using C.
            while w > 0 {
                let idx: isize = (width - w) as isize;
                let v: u8 = load_1(h as isize, idx);
                sum += v as u64;
                sse += (v as i32 * v as i32) as u64;
                w -= 1;
            }
            h += 2;
            if !(h < h_tmp && h < height) {
                break;
            }
        }
        sum_u32 = vpadal_u16(sum_u32, sum_u16);
        h_tmp += h_limit;
        if !(h < height) {
            break;
        }
    }
    sum += vaddlv_u32(sum_u32);
    sse += vaddlvq_u32(sse_u32);
    sse.wrapping_sub(sum.wrapping_mul(sum) / (width * height) as u64)
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u8_8xh_neon(
    width: i32,
    height: i32,
    mut load_8: impl FnMut(isize, isize) -> uint8x8_t,
    mut load_1: impl FnMut(isize, isize) -> u8,
) -> u64 {
    let mut sum: u64 = 0;
    let mut sse: u64 = 0;
    let mut sum_u32: uint32x2_t = vdup_n_u32(0);
    let mut sse_u32: uint32x4_t = vdupq_n_u32(0);
    // 255*256 = 65280, so we can accumulate up to 256 8-bit elements in a 16-bit
    // element before we need to accumulate to 32-bit elements. Since we're
    // accumulating in uint16x4_t vectors, this means we can accumulate up to 4
    // rows of 256 elements. Therefore the limit can be computed as: h_limit = (4
    // * 256) / width.
    let h_limit: i32 = (4 * 256) / width;
    let mut h_tmp: i32 = if height > h_limit { h_limit } else { height };
    let mut h: i32 = 0;
    loop {
        let mut sum_u16: uint16x4_t = vdup_n_u16(0);
        loop {
            let mut col: isize = 0;
            let mut w: i32 = width;
            loop {
                let s0: uint8x8_t = load_8(h as isize, col);
                sum_u16 = vpadal_u8(sum_u16, s0);
                let sse_u16: uint16x8_t = vmull_u8(s0, s0);
                sse_u32 = vpadalq_u16(sse_u32, sse_u16);
                col += 8;
                w -= 8;
                if w < 8 {
                    break;
                }
            }
            // Process remaining columns in the row using C.
            while w > 0 {
                let idx: isize = (width - w) as isize;
                let v: u8 = load_1(h as isize, idx);
                sum += v as u64;
                sse += (v as i32 * v as i32) as u64;
                w -= 1;
            }
            h += 1;
            if !(h < h_tmp && h < height) {
                break;
            }
        }
        sum_u32 = vpadal_u16(sum_u32, sum_u16);
        h_tmp += h_limit;
        if !(h < height) {
            break;
        }
    }
    sum += vaddlv_u32(sum_u32);
    sse += vaddlvq_u32(sse_u32);
    sse.wrapping_sub(sum.wrapping_mul(sum) / (width * height) as u64)
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u8_16xh_neon(
    width: i32,
    height: i32,
    mut load_16: impl FnMut(isize, isize) -> uint8x16_t,
    mut load_1: impl FnMut(isize, isize) -> u8,
) -> u64 {
    let mut sum: u64 = 0;
    let mut sse: u64 = 0;
    let mut sum_u32: uint32x4_t = vdupq_n_u32(0);
    let mut sse_u32: [uint32x4_t; 2] = [vdupq_n_u32(0), vdupq_n_u32(0)];
    // 255*256 = 65280, so we can accumulate up to 256 8-bit elements in a 16-bit
    // element before we need to accumulate to 32-bit elements. Since we're
    // accumulating in uint16x8_t vectors, this means we can accumulate up to 8
    // rows of 256 elements. Therefore the limit can be computed as: h_limit = (8
    // * 256) / width.
    let h_limit: i32 = (8 * 256) / width;
    let mut h_tmp: i32 = if height > h_limit { h_limit } else { height };
    let mut h: i32 = 0;
    loop {
        let mut sum_u16: uint16x8_t = vdupq_n_u16(0);
        loop {
            let mut w: i32 = width;
            let mut col: isize = 0;
            loop {
                let s0: uint8x16_t = load_16(h as isize, col);
                sum_u16 = vpadalq_u8(sum_u16, s0);
                let sse_u16_lo: uint16x8_t = vmull_u8(vget_low_u8(s0), vget_low_u8(s0));
                let sse_u16_hi: uint16x8_t = vmull_u8(vget_high_u8(s0), vget_high_u8(s0));
                sse_u32[0] = vpadalq_u16(sse_u32[0], sse_u16_lo);
                sse_u32[1] = vpadalq_u16(sse_u32[1], sse_u16_hi);
                col += 16;
                w -= 16;
                if w < 16 {
                    break;
                }
            }
            // Process remaining columns in the row using C.
            while w > 0 {
                let idx: isize = (width - w) as isize;
                let v: u8 = load_1(h as isize, idx);
                sum += v as u64;
                sse += (v as i32 * v as i32) as u64;
                w -= 1;
            }
            h += 1;
            if !(h < h_tmp && h < height) {
                break;
            }
        }
        sum_u32 = vpadalq_u16(sum_u32, sum_u16);
        h_tmp += h_limit;
        if !(h < height) {
            break;
        }
    }
    sum += vaddlvq_u32(sum_u32);
    sse += vaddlvq_u32(vaddq_u32(sse_u32[0], sse_u32[1]));
    sse.wrapping_sub(sum.wrapping_mul(sum) / (width * height) as u64)
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u8_dispatch(
    width: i32,
    height: i32,
    load_16: impl FnMut(isize, isize) -> uint8x16_t,
    load_8: impl FnMut(isize, isize) -> uint8x8_t,
    load_4x2: impl FnMut(isize, isize) -> uint8x8_t,
    load_1: impl FnMut(isize, isize) -> u8,
    fallback: impl FnOnce() -> u64,
) -> u64 {
    if width >= 16 {
        var_2d_u8_16xh_neon(width, height, load_16, load_1)
    } else if width >= 8 {
        var_2d_u8_8xh_neon(width, height, load_8, load_1)
    } else if width >= 4 && height % 2 == 0 {
        var_2d_u8_4xh_neon(width, height, load_4x2, load_1)
    } else {
        fallback()
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u8_slice(src: &[u8], ss: usize, width: i32, height: i32) -> u64 {
    var_2d_u8_dispatch(
        width,
        height,
        |r, c| ld_u8x16_at(src, r as usize * ss + c as usize),
        |r, c| ld_u8x8_at(src, r as usize * ss + c as usize),
        |r, c| {
            let off = r as usize * ss + c as usize;
            ld_u8_4x2_at(src, off, off + ss)
        },
        |r, c| src[r as usize * ss + c as usize],
        || {
            let (mut sum, mut sse) = (0u64, 0u64);
            for r in 0..height as usize {
                for c in 0..width as usize {
                    let v = src[r * ss + c] as u64;
                    sum += v;
                    sse += v * v;
                }
            }
            sse.wrapping_sub(sum.wrapping_mul(sum) / (width * height) as u64)
        },
    )
}

// SAFETY: caller guarantees `width > 0`, `height > 0`, and `src` points to
// `height` readable rows of `width` `u8` values separated by `src_stride`.
pub unsafe extern "C-unwind" fn aom_var_2d_u8_neon(
    src: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let ss = src_stride as usize;
    let slice = core::slice::from_raw_parts(src, plane_span(height as usize, ss, width as usize));
    var_2d_u8_slice(slice, ss, width, height)
}

// #if CONFIG_AV1_HIGHBITDEPTH
#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u16_4xh_neon(
    width: i32,
    height: i32,
    mut load_4: impl FnMut(isize, isize) -> uint16x4_t,
    mut load_1: impl FnMut(isize, isize) -> u16,
) -> u64 {
    let mut sum: u64 = 0;
    let mut sse: u64 = 0;
    let mut sum_u32: uint32x2_t = vdup_n_u32(0);
    let mut sse_u64: uint64x2_t = vdupq_n_u64(0);
    let mut row: isize = 0;
    let mut h: i32 = height;
    loop {
        let mut w: i32 = width;
        let mut col: isize = 0;
        loop {
            let s0: uint16x4_t = load_4(row, col);
            sum_u32 = vpadal_u16(sum_u32, s0);
            let sse_u32: uint32x4_t = vmull_u16(s0, s0);
            sse_u64 = vpadalq_u32(sse_u64, sse_u32);
            col += 4;
            w -= 4;
            if w < 4 {
                break;
            }
        }
        // Process remaining columns in the row using C.
        while w > 0 {
            let idx: isize = (width - w) as isize;
            let v: u16 = load_1(row, idx);
            sum += v as u64;
            sse += (v as i32 * v as i32) as u64;
            w -= 1;
        }
        row += 1;
        h -= 1;
        if h == 0 {
            break;
        }
    }
    sum += vaddlv_u32(sum_u32);
    sse += vaddvq_u64(sse_u64);
    sse.wrapping_sub(sum.wrapping_mul(sum) / (width * height) as u64)
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u16_8xh_neon(
    width: i32,
    height: i32,
    mut load_8: impl FnMut(isize, isize) -> uint16x8_t,
    mut load_1: impl FnMut(isize, isize) -> u16,
) -> u64 {
    let mut sum: u64 = 0;
    let mut sse: u64 = 0;
    let mut sum_u32: uint32x4_t = vdupq_n_u32(0);
    let mut sse_u64: [uint64x2_t; 2] = [vdupq_n_u64(0), vdupq_n_u64(0)];
    let mut row: isize = 0;
    let mut h: i32 = height;
    loop {
        let mut w: i32 = width;
        let mut col: isize = 0;
        loop {
            let s0: uint16x8_t = load_8(row, col);
            sum_u32 = vpadalq_u16(sum_u32, s0);
            let sse_u32_lo: uint32x4_t = vmull_u16(vget_low_u16(s0), vget_low_u16(s0));
            let sse_u32_hi: uint32x4_t = vmull_u16(vget_high_u16(s0), vget_high_u16(s0));
            sse_u64[0] = vpadalq_u32(sse_u64[0], sse_u32_lo);
            sse_u64[1] = vpadalq_u32(sse_u64[1], sse_u32_hi);
            col += 8;
            w -= 8;
            if w < 8 {
                break;
            }
        }
        // Process remaining columns in the row using C.
        while w > 0 {
            let idx: isize = (width - w) as isize;
            let v: u16 = load_1(row, idx);
            sum += v as u64;
            sse += (v as i32 * v as i32) as u64;
            w -= 1;
        }
        row += 1;
        h -= 1;
        if h == 0 {
            break;
        }
    }
    sum += vaddlvq_u32(sum_u32);
    sse += vaddvq_u64(vaddq_u64(sse_u64[0], sse_u64[1]));
    sse.wrapping_sub(sum.wrapping_mul(sum) / (width * height) as u64)
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u16_dispatch(
    width: i32,
    height: i32,
    load_8: impl FnMut(isize, isize) -> uint16x8_t,
    load_4: impl FnMut(isize, isize) -> uint16x4_t,
    load_1: impl FnMut(isize, isize) -> u16,
    fallback: impl FnOnce() -> u64,
) -> u64 {
    if width >= 8 {
        var_2d_u16_8xh_neon(width, height, load_8, load_1)
    } else if width >= 4 {
        var_2d_u16_4xh_neon(width, height, load_4, load_1)
    } else {
        fallback()
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn var_2d_u16_slice(src: &[u16], ss: usize, width: i32, height: i32) -> u64 {
    var_2d_u16_dispatch(
        width,
        height,
        |r, c| ld_u16x8_at(src, r as usize * ss + c as usize),
        |r, c| ld_u16x4_at(src, r as usize * ss + c as usize),
        |r, c| src[r as usize * ss + c as usize],
        || {
            let (mut sum, mut sse) = (0u64, 0u64);
            for r in 0..height as usize {
                for c in 0..width as usize {
                    let v = src[r * ss + c] as u64;
                    sum += v;
                    sse += v * v;
                }
            }
            sse.wrapping_sub(sum.wrapping_mul(sum) / (width * height) as u64)
        },
    )
}

// SAFETY: caller guarantees `width > 0`, `height > 0`, and `src` encodes a
// valid `u16` pointer (via `CONVERT_TO_SHORTPTR`) to `height` readable rows of
// `width` `u16` values separated by `src_stride`.
pub unsafe extern "C-unwind" fn aom_var_2d_u16_neon(
    src: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let ss = src_stride as usize;
    let slice = core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(src), plane_span(height as usize, ss, width as usize));
    var_2d_u16_slice(slice, ss, width, height)
}
