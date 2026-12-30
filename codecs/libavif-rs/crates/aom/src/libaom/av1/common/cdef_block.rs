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

// Ported from upstream/aom/av1/common/cdef_block.c.

use core::mem::MaybeUninit;

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_ports::bitops::get_msb;
use crate::av1::common::av1_rtcd::{
    cdef_filter_16_0, cdef_filter_16_1, cdef_filter_16_2, cdef_filter_16_3, cdef_filter_8_0,
    cdef_filter_8_1, cdef_filter_8_2, cdef_filter_8_3, cdef_find_dir, cdef_find_dir_dual,
};
use crate::types::*;

#[inline]
fn sign(i: i32) -> i32 {
    if i < 0 {
        -1
    } else {
        1
    }
}

#[inline]
fn constrain(diff: i32, threshold: i32, damping: i32) -> i32 {
    if threshold == 0 {
        return 0;
    }
    let shift = (damping - get_msb(threshold as u32)).max(0);
    let adiff = diff.abs();
    sign(diff) * clamp(threshold - (adiff >> shift), 0, adiff)
}

const CDEF_DIR_OFFSETS: [[(isize, isize); 2]; 12] = [
    [(1, 0), (2, 0)],
    [(1, 0), (2, -1)],
    [(-1, 1), (-2, 2)],
    [(0, 1), (-1, 2)],
    [(0, 1), (0, 2)],
    [(0, 1), (1, 2)],
    [(1, 1), (2, 2)],
    [(1, 0), (2, 1)],
    [(1, 0), (2, 0)],
    [(1, 0), (2, -1)],
    [(-1, 1), (-2, 2)],
    [(0, 1), (-1, 2)],
];

#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
static CDEF_DIRECTIONS_PADDED: crate::platform::Aligned16<[[i32; 2]; 12]> =
    crate::platform::Aligned16([
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 0],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE - 1],
        [-1 * CDEF_BSTRIDE + 1, -2 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, -1 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, 0 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, 1 * CDEF_BSTRIDE + 2],
        [1 * CDEF_BSTRIDE + 1, 2 * CDEF_BSTRIDE + 2],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 1],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE + 0],
        [1 * CDEF_BSTRIDE + 0, 2 * CDEF_BSTRIDE - 1],
        [-1 * CDEF_BSTRIDE + 1, -2 * CDEF_BSTRIDE + 2],
        [0 * CDEF_BSTRIDE + 1, -1 * CDEF_BSTRIDE + 2],
    ]);

/// `cdef_directions[i][j]`, for the SIMD kernels: `i` ranges over `-2..=9`,
/// corresponding to indices `0..12` in `CDEF_DIRECTIONS_PADDED`.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline(always)]
pub(crate) fn cdef_dir(i: i32, j: usize) -> i32 {
    CDEF_DIRECTIONS_PADDED.0[(i + 2) as usize][j]
}

pub static cdef_pri_taps: [[i32; 2]; 2] = [[4, 2], [3, 3]];
pub static cdef_sec_taps: [i32; 2] = [2, 1];

#[inline]
fn cdef_find_dir_rows(rows: [&[u16; 8]; 8], coeff_shift: i32) -> (i32, i32) {
    const DIV_TABLE: [i32; 9] = [0, 840, 420, 280, 210, 168, 140, 120, 105];
    let mut cost = [0i32; 8];
    let mut partial = [[0i32; 15]; 8];

    for (i, row) in rows.iter().enumerate() {
        for (j, &px) in row.iter().enumerate() {
            let x = (i32::from(px) >> coeff_shift) - 128;
            partial[0][i + j] += x;
            partial[1][i + j / 2] += x;
            partial[2][i] += x;
            partial[3][3 + i - j / 2] += x;
            partial[4][7 + i - j] += x;
            partial[5][3 - i / 2 + j] += x;
            partial[6][j] += x;
            partial[7][i / 2 + j] += x;
        }
    }

    for i in 0..8 {
        cost[2] += partial[2][i] * partial[2][i];
        cost[6] += partial[6][i] * partial[6][i];
    }
    cost[2] *= DIV_TABLE[8];
    cost[6] *= DIV_TABLE[8];

    for i in 0..7 {
        cost[0] += (partial[0][i] * partial[0][i] + partial[0][14 - i] * partial[0][14 - i])
            * DIV_TABLE[i + 1];
        cost[4] += (partial[4][i] * partial[4][i] + partial[4][14 - i] * partial[4][14 - i])
            * DIV_TABLE[i + 1];
    }
    cost[0] += partial[0][7] * partial[0][7] * DIV_TABLE[8];
    cost[4] += partial[4][7] * partial[4][7] * DIV_TABLE[8];

    for i in (1..8).step_by(2) {
        for j in 0..5 {
            cost[i] += partial[i][3 + j] * partial[i][3 + j];
        }
        cost[i] *= DIV_TABLE[8];
        for j in 0..3 {
            cost[i] += (partial[i][j] * partial[i][j] + partial[i][10 - j] * partial[i][10 - j])
                * DIV_TABLE[2 * j + 2];
        }
    }

    let mut best_cost = 0i32;
    let mut best_dir = 0i32;
    for (i, &c) in cost.iter().enumerate() {
        if c > best_cost {
            best_cost = c;
            best_dir = i as i32;
        }
    }
    let var = (best_cost - cost[((best_dir + 4) & 7) as usize]) >> 10;
    (best_dir, var)
}

// SAFETY: caller guarantees `img` is aligned for `u16` and points to 8 readable
// initialized rows of 8 `u16` samples at element stride `stride`, and `var` is
// valid and aligned for writing an `i32` (possibly uninitialized).
pub unsafe extern "C-unwind" fn cdef_find_dir_c(
    img: *const u16,
    stride: i32,
    var: *mut i32,
    coeff_shift: i32,
) -> i32 {
    let stride = stride as isize;
    let rows: [&[u16; 8]; 8] =
        core::array::from_fn(|i| &*(img.offset(i as isize * stride) as *const [u16; 8]));
    let (best_dir, var_out) = cdef_find_dir_rows(rows, coeff_shift);
    var.write(var_out);
    best_dir
}

// SAFETY: caller guarantees `img1` and `img2` each point to 8 readable
// initialized rows of 8 `u16` samples at element stride `stride`, and `var1`,
// `var2`, `out1`, `out2` are valid aligned pointers for writing `i32`.
pub unsafe extern "C-unwind" fn cdef_find_dir_dual_c(
    img1: *const u16,
    img2: *const u16,
    stride: i32,
    var1: *mut i32,
    var2: *mut i32,
    coeff_shift: i32,
    out1: *mut i32,
    out2: *mut i32,
) {
    out1.write(cdef_find_dir_c(img1, stride, var1, coeff_shift));
    out2.write(cdef_find_dir_c(img2, stride, var2, coeff_shift));
}

trait CdefPixel: Copy {
    fn from_i16(v: i16) -> Self;
}

impl CdefPixel for u8 {
    #[inline(always)]
    fn from_i16(v: i16) -> Self {
        v as u8
    }
}

impl CdefPixel for u16 {
    #[inline(always)]
    fn from_i16(v: i16) -> Self {
        v as u16
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn cdef_filter_row<T: CdefPixel, const ENABLE_PRI: bool, const ENABLE_SEC: bool>(
    dst_row: &mut [MaybeUninit<T>],
    src_rows: [&[u16]; 5],
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
) {
    let clipping_required = ENABLE_PRI && ENABLE_SEC;
    let pri_taps = cdef_pri_taps[((pri_strength >> coeff_shift) & 1) as usize];
    let sec_taps = cdef_sec_taps;
    let pri_off = CDEF_DIR_OFFSETS[(dir + 2) as usize];
    let sec1_off = CDEF_DIR_OFFSETS[(dir + 4) as usize];
    let sec2_off = CDEF_DIR_OFFSETS[dir as usize];

    let center_row = src_rows[2];
    let bw = dst_row.len();

    let p_plus = [
        (src_rows[(2 + pri_off[0].0) as usize], pri_off[0].1),
        (src_rows[(2 + pri_off[1].0) as usize], pri_off[1].1),
    ];
    let p_minus = [
        (src_rows[(2 - pri_off[0].0) as usize], -pri_off[0].1),
        (src_rows[(2 - pri_off[1].0) as usize], -pri_off[1].1),
    ];
    let s1_plus = [
        (src_rows[(2 + sec1_off[0].0) as usize], sec1_off[0].1),
        (src_rows[(2 + sec1_off[1].0) as usize], sec1_off[1].1),
    ];
    let s1_minus = [
        (src_rows[(2 - sec1_off[0].0) as usize], -sec1_off[0].1),
        (src_rows[(2 - sec1_off[1].0) as usize], -sec1_off[1].1),
    ];
    let s2_plus = [
        (src_rows[(2 + sec2_off[0].0) as usize], sec2_off[0].1),
        (src_rows[(2 + sec2_off[1].0) as usize], sec2_off[1].1),
    ];
    let s2_minus = [
        (src_rows[(2 - sec2_off[0].0) as usize], -sec2_off[0].1),
        (src_rows[(2 - sec2_off[1].0) as usize], -sec2_off[1].1),
    ];

    for (j, dst_px) in dst_row.iter_mut().enumerate().take(bw) {
        let cx = j as isize + 2;
        let x = center_row[cx as usize] as i16;
        let xi = i32::from(x);
        let mut sum: i16 = 0;
        let mut max = xi;
        let mut min = xi;

        for k in 0..2 {
            if ENABLE_PRI {
                let p0 = p_plus[k].0[(cx + p_plus[k].1) as usize] as i16;
                let p1 = p_minus[k].0[(cx + p_minus[k].1) as usize] as i16;
                let p0i = i32::from(p0);
                let p1i = i32::from(p1);
                sum = (i32::from(sum)
                    + pri_taps[k] * constrain(p0i - xi, pri_strength, pri_damping))
                    as i16;
                sum = (i32::from(sum)
                    + pri_taps[k] * constrain(p1i - xi, pri_strength, pri_damping))
                    as i16;
                if clipping_required {
                    if p0i != CDEF_VERY_LARGE {
                        max = max.max(p0i);
                    }
                    if p1i != CDEF_VERY_LARGE {
                        max = max.max(p1i);
                    }
                    min = min.min(p0i).min(p1i);
                }
            }
            if ENABLE_SEC {
                let s0 = s1_plus[k].0[(cx + s1_plus[k].1) as usize] as i16;
                let s1 = s1_minus[k].0[(cx + s1_minus[k].1) as usize] as i16;
                let s2 = s2_plus[k].0[(cx + s2_plus[k].1) as usize] as i16;
                let s3 = s2_minus[k].0[(cx + s2_minus[k].1) as usize] as i16;
                let s0i = i32::from(s0);
                let s1i = i32::from(s1);
                let s2i = i32::from(s2);
                let s3i = i32::from(s3);
                if clipping_required {
                    if s0i != CDEF_VERY_LARGE {
                        max = max.max(s0i);
                    }
                    if s1i != CDEF_VERY_LARGE {
                        max = max.max(s1i);
                    }
                    if s2i != CDEF_VERY_LARGE {
                        max = max.max(s2i);
                    }
                    if s3i != CDEF_VERY_LARGE {
                        max = max.max(s3i);
                    }
                    min = min.min(s0i).min(s1i).min(s2i).min(s3i);
                }
                sum = (i32::from(sum)
                    + sec_taps[k] * constrain(s0i - xi, sec_strength, sec_damping))
                    as i16;
                sum = (i32::from(sum)
                    + sec_taps[k] * constrain(s1i - xi, sec_strength, sec_damping))
                    as i16;
                sum = (i32::from(sum)
                    + sec_taps[k] * constrain(s2i - xi, sec_strength, sec_damping))
                    as i16;
                sum = (i32::from(sum)
                    + sec_taps[k] * constrain(s3i - xi, sec_strength, sec_damping))
                    as i16;
            }
        }

        let mut y = (xi + ((8 + i32::from(sum) - i32::from(sum < 0)) >> 4)) as i16;
        if clipping_required {
            y = clamp(i32::from(y), min, max) as i16;
        }
        dst_px.write(T::from_i16(y));
    }
}

#[inline]
fn cdef_copy_row<T: CdefPixel>(dst_row: &mut [MaybeUninit<T>], src_row: &[u16]) {
    for (dst_px, &src_px) in dst_row.iter_mut().zip(src_row) {
        dst_px.write(T::from_i16(src_px as i16));
    }
}

// SAFETY: caller guarantees `dst` is aligned for `T` and points to
// `block_height` writable (possibly uninitialized) rows of `block_width` `T`
// elements at element stride `dstride` (not aliasing `in_0`), `in_0` is aligned
// for `u16` and points to `block_height` readable initialized rows of
// `block_width` `u16` elements at stride `CDEF_BSTRIDE` (plus a 2-pixel
// readable border on all four sides whenever `ENABLE_PRI || ENABLE_SEC`), and
// `dir` is in `0..8` whenever `ENABLE_PRI || ENABLE_SEC`.
#[allow(clippy::too_many_arguments)]
unsafe fn cdef_filter_block_raw<T: CdefPixel, const ENABLE_PRI: bool, const ENABLE_SEC: bool>(
    dst: *mut T,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    if block_width <= 0 || block_height <= 0 {
        return;
    }
    let bw = block_width as usize;
    let bh = block_height as usize;
    let dstride = dstride as isize;
    let s = CDEF_BSTRIDE as isize;

    if !ENABLE_PRI && !ENABLE_SEC {
        for i in 0..bh {
            let src_row = core::slice::from_raw_parts(in_0.offset(i as isize * s), bw);
            let dst_row = core::slice::from_raw_parts_mut(
                dst.offset(i as isize * dstride).cast::<MaybeUninit<T>>(),
                bw,
            );
            cdef_copy_row(dst_row, src_row);
        }
        return;
    }

    let padded_w = bw + 4;
    for i in 0..bh {
        let row_i = i as isize;
        let src_rows: [&[u16]; 5] = core::array::from_fn(|r| {
            let dy = r as isize - 2;
            core::slice::from_raw_parts(in_0.offset((row_i + dy) * s - 2), padded_w)
        });
        let dst_row = core::slice::from_raw_parts_mut(
            dst.offset(row_i * dstride).cast::<MaybeUninit<T>>(),
            bw,
        );
        cdef_filter_row::<T, ENABLE_PRI, ENABLE_SEC>(
            dst_row,
            src_rows,
            pri_strength,
            sec_strength,
            dir,
            pri_damping,
            sec_damping,
            coeff_shift,
        );
    }
}

// SAFETY: caller guarantees `dst8` has `block_height` writable (possibly
// uninitialized) rows of `block_width` `u8` at `dstride`, `in_0` has a 2-pixel
// padded `u16` neighborhood around `block_width x block_height` at stride
// `CDEF_BSTRIDE` not aliasing `dst8`, and `dir` is in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_8_0_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u8, true, true>(
        dst8 as *mut u8,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

// SAFETY: caller guarantees `dst8` has `block_height` writable (possibly
// uninitialized) rows of `block_width` `u8` at `dstride`, `in_0` has a 2-pixel
// padded `u16` neighborhood around `block_width x block_height` at stride
// `CDEF_BSTRIDE` not aliasing `dst8`, and `dir` is in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_8_1_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u8, true, false>(
        dst8 as *mut u8,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

// SAFETY: caller guarantees `dst8` has `block_height` writable (possibly
// uninitialized) rows of `block_width` `u8` at `dstride`, `in_0` has a 2-pixel
// padded `u16` neighborhood around `block_width x block_height` at stride
// `CDEF_BSTRIDE` not aliasing `dst8`, and `dir` is in `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_8_2_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u8, false, true>(
        dst8 as *mut u8,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

// SAFETY: caller guarantees `dst8` has `block_height` writable (possibly
// uninitialized) rows of `block_width` `u8` at `dstride`, and `in_0` has
// `block_height` readable `u16` rows of `block_width` at stride `CDEF_BSTRIDE`
// not aliasing `dst8`.
pub unsafe extern "C-unwind" fn cdef_filter_8_3_c(
    dst8: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u8, false, false>(
        dst8 as *mut u8,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

// SAFETY: caller guarantees `dst16` is aligned for `u16` and has `block_height`
// writable (possibly uninitialized) rows of `block_width` `u16` at `dstride`,
// `in_0` has a 2-pixel padded `u16` neighborhood around `block_width x
// block_height` at stride `CDEF_BSTRIDE` not aliasing `dst16`, and `dir` is in
// `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_16_0_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u16, true, true>(
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

// SAFETY: caller guarantees `dst16` is aligned for `u16` and has `block_height`
// writable (possibly uninitialized) rows of `block_width` `u16` at `dstride`,
// `in_0` has a 2-pixel padded `u16` neighborhood around `block_width x
// block_height` at stride `CDEF_BSTRIDE` not aliasing `dst16`, and `dir` is in
// `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_16_1_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u16, true, false>(
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

// SAFETY: caller guarantees `dst16` is aligned for `u16` and has `block_height`
// writable (possibly uninitialized) rows of `block_width` `u16` at `dstride`,
// `in_0` has a 2-pixel padded `u16` neighborhood around `block_width x
// block_height` at stride `CDEF_BSTRIDE` not aliasing `dst16`, and `dir` is in
// `0..8`.
pub unsafe extern "C-unwind" fn cdef_filter_16_2_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u16, false, true>(
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

// SAFETY: caller guarantees `dst16` is aligned for `u16` and has `block_height`
// writable (possibly uninitialized) rows of `block_width` `u16` at `dstride`,
// and `in_0` has `block_height` readable `u16` rows of `block_width` at stride
// `CDEF_BSTRIDE` not aliasing `dst16`.
pub unsafe extern "C-unwind" fn cdef_filter_16_3_c(
    dst16: *mut core::ffi::c_void,
    dstride: i32,
    in_0: *const u16,
    pri_strength: i32,
    sec_strength: i32,
    dir: i32,
    pri_damping: i32,
    sec_damping: i32,
    coeff_shift: i32,
    block_width: i32,
    block_height: i32,
) {
    cdef_filter_block_raw::<u16, false, false>(
        dst16 as *mut u16,
        dstride,
        in_0,
        pri_strength,
        sec_strength,
        dir,
        pri_damping,
        sec_damping,
        coeff_shift,
        block_width,
        block_height,
    );
}

#[inline]
fn adjust_strength(strength: i32, var: i32) -> i32 {
    let i = if var >> 6 != 0 {
        get_msb((var >> 6) as u32).min(12)
    } else {
        0
    };
    if var != 0 {
        (strength * (4 + i) + 8) >> 4
    } else {
        0
    }
}

#[inline]
fn convert_chroma_directions(dlist: &[cdef_list], dir: &mut [[i32; 16]], xdec: i32) {
    const CONV422: [i32; 8] = [7, 0, 2, 4, 5, 6, 6, 6];
    const CONV440: [i32; 8] = [1, 2, 2, 2, 3, 4, 6, 0];
    let table = if xdec != 0 { &CONV422 } else { &CONV440 };
    for entry in dlist {
        let by = usize::from(entry.by);
        let bx = usize::from(entry.bx);
        dir[by][bx] = table[dir[by][bx] as usize];
    }
}

#[inline]
fn cdef_strength_index(pri_strength: i32, sec_strength: i32) -> usize {
    usize::from(sec_strength == 0) | (usize::from(pri_strength == 0) << 1)
}

#[inline]
fn copy_u16_to_uninit(src: &[u16], dst: &mut [MaybeUninit<u16>]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        d.write(s);
    }
}

#[inline]
fn fill_rect_row(dst: &mut [MaybeUninit<u16>], x: u16) {
    dst.fill(MaybeUninit::new(x));
}

// SAFETY: caller guarantees `dlist` points to `cdef_count` valid `cdef_list`
// entries with `by, bx < 16`, `dir` and `var` point to `[[i32; 16]; 16]`
// grids, `dirinit` is either null or valid for read/write, `in_0` is 16-byte
// aligned (for SIMD dispatch) and points to the padded CDEF input buffer with
// stride `CDEF_BSTRIDE`, exactly one of `dst8` or `dst16` is non-null and
// covers all listed blocks at stride `dstride` (or packed contiguous blocks
// when `dirinit` is non-null and `dst16` is used), and the CDEF RTCD pointers
// have been initialized.
pub unsafe extern "C-unwind" fn av1_cdef_filter_fb(
    dst8: *mut u8,
    dst16: *mut u16,
    dstride: i32,
    in_0: *const u16,
    xdec: i32,
    ydec: i32,
    dir: *mut [i32; 16],
    dirinit: *mut i32,
    var: *mut [i32; 16],
    pli: i32,
    dlist: *mut cdef_list,
    cdef_count: i32,
    level: i32,
    mut sec_strength: i32,
    mut damping: i32,
    coeff_shift: i32,
) {
    let pri_strength = level << coeff_shift;
    sec_strength <<= coeff_shift;
    damping += coeff_shift - i32::from(pli != AOM_PLANE_Y);
    let bw_log2 = 3 - xdec;
    let bh_log2 = 3 - ydec;
    let bw = 1usize << bw_log2;
    let bh = 1usize << bh_log2;
    let dlist_slice = if cdef_count > 0 {
        core::slice::from_raw_parts(dlist, cdef_count as usize)
    } else {
        &[]
    };

    if !dirinit.is_null() && pri_strength == 0 && sec_strength == 0 {
        for (bi, entry) in dlist_slice.iter().enumerate() {
            let by = i32::from(entry.by);
            let bx = i32::from(entry.bx);
            for iy in 0..bh {
                let dst_off = ((bi << (bw_log2 + bh_log2)) + (iy << bw_log2)) as isize;
                let src_off = ((by << bh_log2) + iy as i32) as isize * CDEF_BSTRIDE as isize
                    + (bx << bw_log2) as isize;
                let src_row = core::slice::from_raw_parts(in_0.offset(src_off), bw);
                let dst_row = core::slice::from_raw_parts_mut(
                    dst16.offset(dst_off).cast::<MaybeUninit<u16>>(),
                    bw,
                );
                copy_u16_to_uninit(src_row, dst_row);
            }
        }
        return;
    }

    if pli == 0 && (dirinit.is_null() || *dirinit == 0) {
        let mut bi = 0usize;
        while bi + 1 < dlist_slice.len() {
            let by1 = usize::from(dlist_slice[bi].by);
            let bx1 = usize::from(dlist_slice[bi].bx);
            let by2 = usize::from(dlist_slice[bi + 1].by);
            let bx2 = usize::from(dlist_slice[bi + 1].bx);
            let pos1 = (8 * by1 as isize) * CDEF_BSTRIDE as isize + 8 * bx1 as isize;
            let pos2 = (8 * by2 as isize) * CDEF_BSTRIDE as isize + 8 * bx2 as isize;
            cdef_find_dir_dual.expect("non-null function pointer")(
                in_0.offset(pos1),
                in_0.offset(pos2),
                CDEF_BSTRIDE,
                var.add(by1).cast::<i32>().add(bx1),
                var.add(by2).cast::<i32>().add(bx2),
                coeff_shift,
                dir.add(by1).cast::<i32>().add(bx1),
                dir.add(by2).cast::<i32>().add(bx2),
            );
            bi += 2;
        }
        if bi < dlist_slice.len() {
            let by = usize::from(dlist_slice[bi].by);
            let bx = usize::from(dlist_slice[bi].bx);
            let pos = (8 * by as isize) * CDEF_BSTRIDE as isize + 8 * bx as isize;
            let d = cdef_find_dir.expect("non-null function pointer")(
                in_0.offset(pos),
                CDEF_BSTRIDE,
                var.add(by).cast::<i32>().add(bx),
                coeff_shift,
            );
            dir.add(by).cast::<i32>().add(bx).write(d);
        }
        if !dirinit.is_null() {
            *dirinit = 1;
        }
    }

    if pli == 1 && xdec != ydec && !dlist_slice.is_empty() {
        let dir_rows = core::slice::from_raw_parts_mut(dir, 16);
        convert_chroma_directions(dlist_slice, dir_rows, xdec);
    }

    let block_width = 8 >> xdec;
    let block_height = 8 >> ydec;
    let dstride_isize = dstride as isize;
    if !dst8.is_null() {
        let cdef_filter_fn: [cdef_filter_block_func; 4] = [
            cdef_filter_8_0,
            cdef_filter_8_1,
            cdef_filter_8_2,
            cdef_filter_8_3,
        ];
        for entry in dlist_slice {
            let by = usize::from(entry.by);
            let bx = usize::from(entry.bx);
            let t = if pli != 0 {
                pri_strength
            } else {
                adjust_strength(pri_strength, var.add(by).cast::<i32>().add(bx).read())
            };
            let strength_index = cdef_strength_index(t, sec_strength);
            let dst_off = ((by << bh_log2) as isize) * dstride_isize + (bx << bw_log2) as isize;
            let in_off =
                ((by << bh_log2) as isize) * CDEF_BSTRIDE as isize + (bx << bw_log2) as isize;
            let block_dir = if pri_strength != 0 {
                dir.add(by).cast::<i32>().add(bx).read()
            } else {
                0
            };
            cdef_filter_fn[strength_index].expect("non-null function pointer")(
                dst8.offset(dst_off) as *mut core::ffi::c_void,
                dstride,
                in_0.offset(in_off),
                t,
                sec_strength,
                block_dir,
                damping,
                damping,
                coeff_shift,
                block_width,
                block_height,
            );
        }
    } else {
        let cdef_filter_fn: [cdef_filter_block_func; 4] = [
            cdef_filter_16_0,
            cdef_filter_16_1,
            cdef_filter_16_2,
            cdef_filter_16_3,
        ];
        let packed = !dirinit.is_null();
        let out_stride = if packed { 1 << bw_log2 } else { dstride };
        for (bi, entry) in dlist_slice.iter().enumerate() {
            let by = usize::from(entry.by);
            let bx = usize::from(entry.bx);
            let t = if pli != 0 {
                pri_strength
            } else {
                adjust_strength(pri_strength, var.add(by).cast::<i32>().add(bx).read())
            };
            let strength_index = cdef_strength_index(t, sec_strength);
            let dst_off = if packed {
                (bi << (bw_log2 + bh_log2)) as isize
            } else {
                ((by << bh_log2) as isize) * dstride_isize + (bx << bw_log2) as isize
            };
            let in_off =
                ((by << bh_log2) as isize) * CDEF_BSTRIDE as isize + (bx << bw_log2) as isize;
            let block_dir = if pri_strength != 0 {
                dir.add(by).cast::<i32>().add(bx).read()
            } else {
                0
            };
            cdef_filter_fn[strength_index].expect("non-null function pointer")(
                dst16.offset(dst_off) as *mut core::ffi::c_void,
                out_stride,
                in_0.offset(in_off),
                t,
                sec_strength,
                block_dir,
                damping,
                damping,
                coeff_shift,
                block_width,
                block_height,
            );
        }
    }
}

// SAFETY: caller guarantees `dst` is aligned for `u16` and, when `v > 0 && h >
// 0`, points to `v` writable (possibly uninitialized) rows of `h` `u16`
// elements at element stride `dstride`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn fill_rect(
    dst: *mut u16,
    dstride: i32,
    v: i32,
    h: i32,
    x: u16,
) {
    if v <= 0 || h <= 0 {
        return;
    }
    let dstride = dstride as isize;
    let h = h as usize;
    for i in 0..v as usize {
        let row = core::slice::from_raw_parts_mut(
            dst.offset(i as isize * dstride).cast::<MaybeUninit<u16>>(),
            h,
        );
        fill_rect_row(row, x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(miri))]
    use crate::av1::common::av1_rtcd::av1_rtcd;

    #[cfg(miri)]
    unsafe extern "C-unwind" fn miri_cdef_find_dir_dual(
        img1: *const u16,
        img2: *const u16,
        stride: i32,
        var1: *mut i32,
        var2: *mut i32,
        coeff_shift: i32,
        out_dir1: *mut i32,
        out_dir2: *mut i32,
    ) {
        out_dir1.write(cdef_find_dir_c(img1, stride, var1, coeff_shift));
        out_dir2.write(cdef_find_dir_c(img2, stride, var2, coeff_shift));
    }

    #[cfg(miri)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "C-unwind" fn miri_cdef_filter_8_0(
        dst: *mut core::ffi::c_void,
        dstride: i32,
        in_0: *const u16,
        pri: i32,
        sec: i32,
        dir: i32,
        pri_damp: i32,
        sec_damp: i32,
        coeff_shift: i32,
        bw: i32,
        bh: i32,
    ) {
        cdef_filter_block_raw::<u8, true, true>(
            dst.cast(),
            dstride,
            in_0,
            pri,
            sec,
            dir,
            pri_damp,
            sec_damp,
            coeff_shift,
            bw,
            bh,
        );
    }

    #[cfg(miri)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "C-unwind" fn miri_cdef_filter_8_1(
        dst: *mut core::ffi::c_void,
        dstride: i32,
        in_0: *const u16,
        pri: i32,
        sec: i32,
        dir: i32,
        pri_damp: i32,
        sec_damp: i32,
        coeff_shift: i32,
        bw: i32,
        bh: i32,
    ) {
        cdef_filter_block_raw::<u8, true, false>(
            dst.cast(),
            dstride,
            in_0,
            pri,
            sec,
            dir,
            pri_damp,
            sec_damp,
            coeff_shift,
            bw,
            bh,
        );
    }

    #[cfg(miri)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "C-unwind" fn miri_cdef_filter_8_2(
        dst: *mut core::ffi::c_void,
        dstride: i32,
        in_0: *const u16,
        pri: i32,
        sec: i32,
        dir: i32,
        pri_damp: i32,
        sec_damp: i32,
        coeff_shift: i32,
        bw: i32,
        bh: i32,
    ) {
        cdef_filter_block_raw::<u8, false, true>(
            dst.cast(),
            dstride,
            in_0,
            pri,
            sec,
            dir,
            pri_damp,
            sec_damp,
            coeff_shift,
            bw,
            bh,
        );
    }

    #[cfg(miri)]
    #[allow(clippy::too_many_arguments)]
    unsafe extern "C-unwind" fn miri_cdef_filter_8_3(
        dst: *mut core::ffi::c_void,
        dstride: i32,
        in_0: *const u16,
        pri: i32,
        sec: i32,
        dir: i32,
        pri_damp: i32,
        sec_damp: i32,
        coeff_shift: i32,
        bw: i32,
        bh: i32,
    ) {
        cdef_filter_block_raw::<u8, false, false>(
            dst.cast(),
            dstride,
            in_0,
            pri,
            sec,
            dir,
            pri_damp,
            sec_damp,
            coeff_shift,
            bw,
            bh,
        );
    }

    fn init_cdef_rtcd_for_test() {
        #[cfg(not(miri))]
        // SAFETY: idempotent RTCD table initialization.
        unsafe {
            av1_rtcd();
        }
        #[cfg(miri)]
        {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                // SAFETY: initialized once under `Once` before any concurrent reads under Miri.
                unsafe {
                    crate::av1::common::av1_rtcd::cdef_find_dir = Some(cdef_find_dir_c);
                    crate::av1::common::av1_rtcd::cdef_find_dir_dual =
                        Some(miri_cdef_find_dir_dual);
                    crate::av1::common::av1_rtcd::cdef_filter_8_0 = Some(miri_cdef_filter_8_0);
                    crate::av1::common::av1_rtcd::cdef_filter_8_1 = Some(miri_cdef_filter_8_1);
                    crate::av1::common::av1_rtcd::cdef_filter_8_2 = Some(miri_cdef_filter_8_2);
                    crate::av1::common::av1_rtcd::cdef_filter_8_3 = Some(miri_cdef_filter_8_3);
                }
            });
        }
    }

    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    #[test]
    fn cdef_dir_matches_offsets_and_wraps() {
        for d in -2..=9 {
            for k in 0..2 {
                let (dy, dx) = CDEF_DIR_OFFSETS[(d + 2) as usize][k];
                assert_eq!(cdef_dir(d, k), (dy * CDEF_BSTRIDE as isize + dx) as i32);
            }
        }
        for d in -2..0 {
            for k in 0..2 {
                assert_eq!(cdef_dir(d, k), cdef_dir(d + 8, k));
            }
        }
        for d in 8..10 {
            for k in 0..2 {
                assert_eq!(cdef_dir(d, k), cdef_dir(d - 8, k));
            }
        }
    }

    #[test]
    fn cdef_find_dir_and_dual_detect_orientations_and_negative_stride() {
        init_cdef_rtcd_for_test();
        const STRIDE: usize = 16;
        let mut horiz = [0u16; 8 * STRIDE];
        let mut vert = [0u16; 8 * STRIDE];
        for r in 0..8 {
            for c in 0..8 {
                horiz[r * STRIDE + c] = if r % 2 == 0 { 200 } else { 40 };
                vert[r * STRIDE + c] = if c % 2 == 0 { 200 } else { 40 };
            }
        }
        let mut horiz_rev = [0u16; 8 * STRIDE];
        for r in 0..8 {
            horiz_rev[(7 - r) * STRIDE..(7 - r) * STRIDE + 8]
                .copy_from_slice(&horiz[r * STRIDE..r * STRIDE + 8]);
        }

        let mut var_h = 0;
        let mut var_h_neg = 0;
        let mut var_v = 0;
        let mut dual_var1 = 0;
        let mut dual_var2 = 0;
        let mut dual_dir1 = 0;
        let mut dual_dir2 = 0;
        // SAFETY: `horiz`, `vert`, and `horiz_rev` each contain 8 rows of 8 initialized `u16`
        // samples at stride `STRIDE`; negative stride starts at row 7.
        let (dir_h, dir_h_neg, dir_v) = unsafe {
            let dh = cdef_find_dir_c(horiz.as_ptr(), STRIDE as i32, &raw mut var_h, 0);
            let dh_neg = cdef_find_dir_c(
                horiz_rev.as_ptr().add(7 * STRIDE),
                -(STRIDE as i32),
                &raw mut var_h_neg,
                0,
            );
            let dv = cdef_find_dir_c(vert.as_ptr(), STRIDE as i32, &raw mut var_v, 0);
            cdef_find_dir_dual.expect("rtcd initialized")(
                horiz.as_ptr(),
                vert.as_ptr(),
                STRIDE as i32,
                &raw mut dual_var1,
                &raw mut dual_var2,
                0,
                &raw mut dual_dir1,
                &raw mut dual_dir2,
            );
            (dh, dh_neg, dv)
        };
        assert_eq!(dir_h, 2);
        assert_eq!(dir_h_neg, dir_h);
        assert_eq!(var_h_neg, var_h);
        assert_eq!(dir_v, 6);
        assert_eq!((dual_dir1, dual_var1), (dir_h, var_h));
        assert_eq!((dual_dir2, dual_var2), (dir_v, var_v));
    }

    #[test]
    fn cdef_filter_8_and_16_variants_handle_uninit_and_negative_stride() {
        let mut padded = [CDEF_VERY_LARGE as u16; (8 + 4) * CDEF_BSTRIDE as usize];
        for r in 0..8usize {
            for c in 0..8usize {
                let idx = (r + 2) * CDEF_BSTRIDE as usize + (c + 2);
                padded[idx] = ((r * 19 + c * 11 + 50) & 0xff) as u16;
            }
        }
        // SAFETY: `padded` has a 2-pixel border on all sides at stride `CDEF_BSTRIDE`.
        let in_ptr = unsafe { padded.as_ptr().add(2 * CDEF_BSTRIDE as usize + 2) };

        const DSTRIDE: usize = 16;
        let strengths = [(12, 4), (12, 0), (0, 4), (0, 0)];
        for (idx, &(pri, sec)) in strengths.iter().enumerate() {
            let mut pos_out = [MaybeUninit::<u8>::uninit(); 8 * DSTRIDE];
            let mut neg_out = [MaybeUninit::<u8>::uninit(); 8 * DSTRIDE];
            // SAFETY: both output arrays have 8 rows of 8 writable `u8` at stride `DSTRIDE`;
            // negative stride starts at row 7.
            unsafe {
                let run = |dst: *mut u8, stride: i32| match idx {
                    0 => cdef_filter_block_raw::<u8, true, true>(
                        dst, stride, in_ptr, pri, sec, idx as i32, 5, 5, 0, 8, 8,
                    ),
                    1 => cdef_filter_block_raw::<u8, true, false>(
                        dst, stride, in_ptr, pri, sec, idx as i32, 5, 5, 0, 8, 8,
                    ),
                    2 => cdef_filter_block_raw::<u8, false, true>(
                        dst, stride, in_ptr, pri, sec, idx as i32, 5, 5, 0, 8, 8,
                    ),
                    _ => cdef_filter_block_raw::<u8, false, false>(
                        dst, stride, in_ptr, pri, sec, idx as i32, 5, 5, 0, 8, 8,
                    ),
                };
                run(pos_out.as_mut_ptr().cast(), DSTRIDE as i32);
                run(
                    neg_out.as_mut_ptr().add(7 * DSTRIDE).cast(),
                    -(DSTRIDE as i32),
                );
            }
            for r in 0..8 {
                for c in 0..8 {
                    // SAFETY: `cdef_filter_block_raw` initializes every `(r, c)` in `0..8 x 0..8`.
                    let p = unsafe { pos_out[r * DSTRIDE + c].assume_init() };
                    let n = unsafe { neg_out[(7 - r) * DSTRIDE + c].assume_init() };
                    assert_eq!(p, n, "variant={idx} r={r} c={c}");
                    if idx == 3 {
                        assert_eq!(p, ((r * 19 + c * 11 + 50) & 0xff) as u8);
                    }
                }
            }
        }

        // High-bitdepth 10-bit and 12-bit variants.
        for coeff_shift in [2, 4] {
            for r in 0..8usize {
                for c in 0..8usize {
                    let idx = (r + 2) * CDEF_BSTRIDE as usize + (c + 2);
                    padded[idx] = (((r * 19 + c * 11 + 50) & 0xff) as u16) << coeff_shift;
                }
            }
            // SAFETY: re-derive `in_ptr` after mutating `padded` to preserve pointer provenance.
            let in_ptr = unsafe { padded.as_ptr().add(2 * CDEF_BSTRIDE as usize + 2) };
            for (idx, &(pri, sec)) in strengths.iter().enumerate() {
                let mut pos_out = [MaybeUninit::<u16>::uninit(); 8 * DSTRIDE];
                let mut neg_out = [MaybeUninit::<u16>::uninit(); 8 * DSTRIDE];
                let ps = pri << coeff_shift;
                let ss = sec << coeff_shift;
                let damp = 5 + coeff_shift;
                // SAFETY: both output arrays have 8 rows of 8 writable `u16` at stride `DSTRIDE`.
                unsafe {
                    let run = |dst: *mut u16, stride: i32| match idx {
                        0 => cdef_filter_block_raw::<u16, true, true>(
                            dst,
                            stride,
                            in_ptr,
                            ps,
                            ss,
                            idx as i32,
                            damp,
                            damp,
                            coeff_shift,
                            8,
                            8,
                        ),
                        1 => cdef_filter_block_raw::<u16, true, false>(
                            dst,
                            stride,
                            in_ptr,
                            ps,
                            ss,
                            idx as i32,
                            damp,
                            damp,
                            coeff_shift,
                            8,
                            8,
                        ),
                        2 => cdef_filter_block_raw::<u16, false, true>(
                            dst,
                            stride,
                            in_ptr,
                            ps,
                            ss,
                            idx as i32,
                            damp,
                            damp,
                            coeff_shift,
                            8,
                            8,
                        ),
                        _ => cdef_filter_block_raw::<u16, false, false>(
                            dst,
                            stride,
                            in_ptr,
                            ps,
                            ss,
                            idx as i32,
                            damp,
                            damp,
                            coeff_shift,
                            8,
                            8,
                        ),
                    };
                    run(pos_out.as_mut_ptr().cast(), DSTRIDE as i32);
                    run(
                        neg_out.as_mut_ptr().add(7 * DSTRIDE).cast(),
                        -(DSTRIDE as i32),
                    );
                }
                for r in 0..8 {
                    for c in 0..8 {
                        // SAFETY: `cdef_filter_block_raw` initializes every `(r, c)` in `0..8 x 0..8`.
                        let p = unsafe { pos_out[r * DSTRIDE + c].assume_init() };
                        let n = unsafe { neg_out[(7 - r) * DSTRIDE + c].assume_init() };
                        assert_eq!(p, n, "shift={coeff_shift} variant={idx} r={r} c={c}");
                    }
                }
            }
        }
    }

    #[test]
    fn fill_rect_handles_positive_and_negative_stride() {
        let mut pos = [MaybeUninit::<u16>::uninit(); 4 * 8];
        let mut neg = [MaybeUninit::<u16>::uninit(); 4 * 8];
        // SAFETY: `pos` and `neg` cover 4 rows of 6 `u16` at stride +/-8.
        unsafe {
            fill_rect(pos.as_mut_ptr().cast(), 8, 4, 6, CDEF_VERY_LARGE as u16);
            fill_rect(
                neg.as_mut_ptr().add(3 * 8).cast(),
                -8,
                4,
                6,
                CDEF_VERY_LARGE as u16,
            );
        }
        for r in 0..4 {
            for c in 0..6 {
                // SAFETY: initialized by `fill_rect`.
                assert_eq!(
                    unsafe { pos[r * 8 + c].assume_init() },
                    CDEF_VERY_LARGE as u16
                );
                assert_eq!(
                    unsafe { neg[r * 8 + c].assume_init() },
                    CDEF_VERY_LARGE as u16
                );
            }
        }
    }

    #[test]
    fn cdef_filter_fb_same_row_dual_blocks_no_aliasing() {
        init_cdef_rtcd_for_test();
        let mut padded =
            crate::platform::Aligned32([CDEF_VERY_LARGE as u16; (8 + 4) * CDEF_BSTRIDE as usize]);
        let hborder = CDEF_HBORDER as usize;
        let vborder = CDEF_VBORDER as usize;
        for r in 0..8usize {
            for c in 0..16usize {
                let idx = (r + vborder) * CDEF_BSTRIDE as usize + (c + hborder);
                padded.0[idx] = if c < 8 {
                    if r % 2 == 0 {
                        200
                    } else {
                        40
                    }
                } else if c % 2 == 0 {
                    200
                } else {
                    40
                };
            }
        }
        let mut dir = [[0i32; 16]; 16];
        let mut var = [[0i32; 16]; 16];
        let mut dlist = [cdef_list { by: 0, bx: 0 }, cdef_list { by: 0, bx: 1 }];
        const DSTRIDE: usize = 32;
        let mut dst8 = crate::platform::Aligned32([MaybeUninit::<u8>::uninit(); 8 * DSTRIDE]);
        // SAFETY: `padded.0` is 32-byte aligned and offset by `CDEF_VBORDER * CDEF_BSTRIDE +
        // CDEF_HBORDER` (16-byte aligned for AVX2 `_mm_load_si128`) around the 8x16 region at
        // stride `CDEF_BSTRIDE`, `dst8.0` covers 8x16 writable `u8` at `DSTRIDE`, `dir`/`var` are
        // 16x16 grids, and CDEF RTCD pointers are initialized.
        unsafe {
            av1_cdef_filter_fb(
                dst8.0.as_mut_ptr().cast(),
                core::ptr::null_mut(),
                DSTRIDE as i32,
                padded
                    .0
                    .as_ptr()
                    .add(vborder * CDEF_BSTRIDE as usize + hborder),
                0,
                0,
                dir.as_mut_ptr(),
                core::ptr::null_mut(),
                var.as_mut_ptr(),
                AOM_PLANE_Y,
                dlist.as_mut_ptr(),
                2,
                8,
                2,
                5,
                0,
            );
        }
        assert_eq!(dir[0][0], 2);
        assert_eq!(dir[0][1], 6);
        assert!(var[0][0] > 0);
        assert!(var[0][1] > 0);
        for r in 0..8 {
            for c in 0..16 {
                // SAFETY: both `(0, 0)` and `(0, 1)` 8x8 blocks were written by `av1_cdef_filter_fb`.
                let _ = unsafe { dst8.0[r * DSTRIDE + c].assume_init() };
            }
        }
    }
}
