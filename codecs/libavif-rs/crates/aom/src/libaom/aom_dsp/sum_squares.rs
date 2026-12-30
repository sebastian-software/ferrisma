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

// Ported from upstream/aom/aom_dsp/sum_squares.c.

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;

#[inline]
fn sum_squares_i16_slice(src: &[i16]) -> u64 {
    let mut ss: u64 = 0;
    for &v in src {
        let vi = i32::from(v);
        ss = ss.wrapping_add(vi.wrapping_mul(vi) as u64);
    }
    ss
}

#[inline]
fn sum_and_squares_i16_row(src: &[i16]) -> (i32, i64) {
    let mut sum: i32 = 0;
    let mut ss: i64 = 0;
    for &v in src {
        let vi = i32::from(v);
        ss = ss.wrapping_add(i64::from(vi.wrapping_mul(vi)));
        sum = sum.wrapping_add(vi);
    }
    (sum, ss)
}

#[inline]
fn sum_and_squares_pixel_row<T: Copy + Into<i32> + Into<u64>>(src: &[T]) -> (u64, u64) {
    let mut sum: u64 = 0;
    let mut ss: u64 = 0;
    for &v in src {
        let vi: i32 = v.into();
        let vu: u64 = v.into();
        ss = ss.wrapping_add(vi.wrapping_mul(vi) as u64);
        sum = sum.wrapping_add(vu);
    }
    (sum, ss)
}

#[inline]
fn var_from_sums(sum: u64, sq_sum: u64, width: i32, height: i32) -> u64 {
    sq_sum.wrapping_sub(
        sum.wrapping_mul(sum)
            .wrapping_div(width.wrapping_mul(height) as u64),
    )
}

// SAFETY: caller guarantees that when `width > 0 && height > 0`, `src` points
// to `height` readable rows of `width` `i16` values at `src_stride`.
pub unsafe extern "C-unwind" fn aom_sum_squares_2d_i16_c(
    src: *const i16,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let width = width as usize;
    let mut ss: u64 = 0;
    for r in 0..height as isize {
        let row = core::slice::from_raw_parts(src.offset(r * src_stride as isize), width);
        ss = ss.wrapping_add(sum_squares_i16_slice(row));
    }
    ss
}

// SAFETY: caller guarantees that when `n > 0`, `src` points to `n` readable
// `i16` values.
pub unsafe extern "C-unwind" fn aom_sum_squares_i16_c(src: *const i16, n: u32) -> u64 {
    if n == 0 {
        return 0;
    }
    sum_squares_i16_slice(core::slice::from_raw_parts(src, n as usize))
}

// SAFETY: caller guarantees `width > 0 && height > 0` and `src` points to
// `height` readable rows of `width` `u8` samples at `src_stride`.
pub unsafe extern "C-unwind" fn aom_var_2d_u8_c(
    src: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let mut sum: u64 = 0;
    let mut ss: u64 = 0;
    if width > 0 && height > 0 {
        let width = width as usize;
        for r in 0..height as isize {
            let row = core::slice::from_raw_parts(src.offset(r * src_stride as isize), width);
            let (rs, r2) = sum_and_squares_pixel_row(row);
            sum = sum.wrapping_add(rs);
            ss = ss.wrapping_add(r2);
        }
    }
    var_from_sums(sum, ss, width, height)
}

// SAFETY: caller guarantees `width > 0 && height > 0` and `src` is a
// `CONVERT_TO_BYTEPTR`-encoded pointer to `height` readable rows of `width`
// `u16` samples at `src_stride`.
pub unsafe extern "C-unwind" fn aom_var_2d_u16_c(
    src: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
) -> u64 {
    let mut sum: u64 = 0;
    let mut ss: u64 = 0;
    if width > 0 && height > 0 {
        let width = width as usize;
        let srcp = CONVERT_TO_SHORTPTR(src).cast_const();
        for r in 0..height as isize {
            let row = core::slice::from_raw_parts(srcp.offset(r * src_stride as isize), width);
            let (rs, r2) = sum_and_squares_pixel_row(row);
            sum = sum.wrapping_add(rs);
            ss = ss.wrapping_add(r2);
        }
    }
    var_from_sums(sum, ss, width, height)
}

// SAFETY: caller guarantees `sum` points to an initialized writable `i32`
// accumulator (not aliasing `src`), and when `width > 0 && height > 0`, `src`
// points to `height` readable rows of `width` `i16` values at `src_stride`.
pub unsafe extern "C-unwind" fn aom_sum_sse_2d_i16_c(
    src: *const i16,
    src_stride: i32,
    width: i32,
    height: i32,
    sum: *mut i32,
) -> u64 {
    if width <= 0 || height <= 0 {
        return 0;
    }
    let width = width as usize;
    let mut acc_sum: i32 = 0;
    let mut ss: i64 = 0;
    for r in 0..height as isize {
        let row = core::slice::from_raw_parts(src.offset(r * src_stride as isize), width);
        let (rs, r2) = sum_and_squares_i16_row(row);
        acc_sum = acc_sum.wrapping_add(rs);
        ss = ss.wrapping_add(r2);
    }
    *sum = (*sum).wrapping_add(acc_sum);
    ss as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sum_and_squares_helpers_match_expected() {
        let data = [1i16, -2, 3, -4, 5, -6];
        assert_eq!(sum_squares_i16_slice(&data), 1 + 4 + 9 + 16 + 25 + 36);
        assert_eq!(sum_squares_i16_slice(&[]), 0);
        let (sum, ss) = sum_and_squares_i16_row(&data);
        assert_eq!(sum, 1 - 2 + 3 - 4 + 5 - 6);
        assert_eq!(ss, 91);
        let (ps, pss) = sum_and_squares_pixel_row(&[10u8, 20, 30, 40]);
        assert_eq!(ps, 100);
        assert_eq!(pss, 100 + 400 + 900 + 1600);
        assert_eq!(var_from_sums(ps, pss, 2, 2), 3000 - (10000 / 4));
    }
}
