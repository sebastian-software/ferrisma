/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/common/arm/cfl_neon.c (ADR 0056).
// Function names, helper structure, and intrinsic sequences follow the
// original; only the AOM_ARCH_AARCH64 branches and the CONFIG_AV1_HIGHBITDEPTH
// configuration are retained. The size-specific wrappers and `cfl_get_*_neon`
// getters that the original generates with the CFL_GET_SUBSAMPLE_FUNCTION,
// CFL_SUB_AVG_FN, and CFL_PREDICT_FN macros of av1/common/cfl.h are generated
// by the `macro_rules!` below with the same names, sizes, and table layout.
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut)]
#![allow(clippy::all)]

use crate::simd::av1__common__arm__highbd_reconintra_neon::{load_u16x8, store_u16x8_to_array};
use crate::simd::av1__common__arm__reconintra_neon::{
    load_u8x4_dup, load_u8x8, store_u8x8_uninit,
};
use crate::types::{
    cfl_predict_hbd_fn, cfl_predict_lbd_fn, cfl_subsample_hbd_fn, cfl_subsample_lbd_fn,
    cfl_subtract_average_fn,
};
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

type TX_SIZE = u8;

// av1/common/enums.h
const TX_SIZES_ALL: usize = 19;

// av1/common/blockd.h (CFL_BUF_LINE)
const CFL_BUF_LINE: usize = 32;

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u8x16(a: &[u8; 16]) -> uint8x16_t {
    let lo = u64::from_ne_bytes([a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]]);
    let hi = u64::from_ne_bytes([a[8], a[9], a[10], a[11], a[12], a[13], a[14], a[15]]);
    vreinterpretq_u8_u64(vsetq_lane_u64::<1>(hi, vdupq_n_u64(lo)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u16x4(a: &[u16; 4]) -> uint16x4_t {
    let packed = (a[0] as u64)
        | ((a[1] as u64) << 16)
        | ((a[2] as u64) << 32)
        | ((a[3] as u64) << 48);
    vreinterpret_u16_u64(vdup_n_u64(packed))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_s16x4(a: &[i16; 4]) -> int16x4_t {
    let packed = (a[0] as u16 as u64)
        | ((a[1] as u16 as u64) << 16)
        | ((a[2] as u16 as u64) << 32)
        | ((a[3] as u16 as u64) << 48);
    vreinterpret_s16_u64(vdup_n_u64(packed))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_s16x8(a: &[i16; 8]) -> int16x8_t {
    let lo = (a[0] as u16 as u64)
        | ((a[1] as u16 as u64) << 16)
        | ((a[2] as u16 as u64) << 32)
        | ((a[3] as u16 as u64) << 48);
    let hi = (a[4] as u16 as u64)
        | ((a[5] as u16 as u64) << 16)
        | ((a[6] as u16 as u64) << 32)
        | ((a[7] as u16 as u64) << 48);
    vreinterpretq_s16_u64(vsetq_lane_u64::<1>(hi, vdupq_n_u64(lo)))
}

#[inline]
#[target_feature(enable = "neon")]
fn store_u16x2_uninit(dst: &mut [MaybeUninit<u16>; 2], v: uint16x4_t) {
    let w = vget_lane_u32::<0>(vreinterpret_u32_u16(v));
    dst.write_copy_of_slice(&[w as u16, (w >> 16) as u16]);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_u16x4_uninit(dst: &mut [MaybeUninit<u16>; 4], v: uint16x4_t) {
    let w = vget_lane_u64::<0>(vreinterpret_u64_u16(v));
    dst.write_copy_of_slice(&[w as u16, (w >> 16) as u16, (w >> 32) as u16, (w >> 48) as u16]);
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn store_u16x8_uninit(dst: &mut [MaybeUninit<u16>; 8], v: uint16x8_t) {
    dst.write_copy_of_slice(&store_u16x8_to_array(v));
}

#[inline]
#[target_feature(enable = "neon")]
fn store_s16x4_uninit(dst: &mut [MaybeUninit<i16>; 4], v: int16x4_t) {
    let w = vget_lane_u64::<0>(vreinterpret_u64_s16(v));
    dst.write_copy_of_slice(&[w as i16, (w >> 16) as i16, (w >> 32) as i16, (w >> 48) as i16]);
}

#[inline]
#[target_feature(enable = "neon")]
fn store_s16x8_uninit(dst: &mut [MaybeUninit<i16>; 8], v: int16x8_t) {
    let u = vreinterpretq_u64_s16(v);
    let lo = vgetq_lane_u64::<0>(u);
    let hi = vgetq_lane_u64::<1>(u);
    dst.write_copy_of_slice(&[
        lo as i16,
        (lo >> 16) as i16,
        (lo >> 32) as i16,
        (lo >> 48) as i16,
        hi as i16,
        (hi >> 16) as i16,
        (hi >> 32) as i16,
        (hi >> 48) as i16,
    ]);
}

#[inline]
#[target_feature(enable = "neon")]
fn store_u8x4_uninit(dst: &mut [MaybeUninit<u8>; 4], v: uint8x8_t) {
    let bytes = vget_lane_u32::<0>(vreinterpret_u32_u8(v)).to_ne_bytes();
    dst.write_copy_of_slice(&bytes);
}

#[inline]
#[target_feature(enable = "neon")]
fn subsample_420_lbd_row<const W: usize>(
    top: &[u8; W],
    bot: &[u8; W],
    out: &mut [MaybeUninit<u16>],
) {
    if W == 4 {
        for ((t, b), o) in top
            .as_chunks::<4>()
            .0
            .iter()
            .zip(bot.as_chunks::<4>().0)
            .zip(out.as_chunks_mut::<2>().0)
        {
            let sum = vpadal_u8(vpaddl_u8(load_u8x4_dup(t)), load_u8x4_dup(b));
            store_u16x2_uninit(o, vshl_n_u16::<1>(sum));
        }
    } else if W == 8 {
        for ((t, b), o) in top
            .as_chunks::<8>()
            .0
            .iter()
            .zip(bot.as_chunks::<8>().0)
            .zip(out.as_chunks_mut::<4>().0)
        {
            let sum = vpadal_u8(vpaddl_u8(load_u8x8(t)), load_u8x8(b));
            store_u16x4_uninit(o, vshl_n_u16::<1>(sum));
        }
    } else {
        for ((t, b), o) in top
            .as_chunks::<16>()
            .0
            .iter()
            .zip(bot.as_chunks::<16>().0)
            .zip(out.as_chunks_mut::<8>().0)
        {
            let sum = vpadalq_u8(vpaddlq_u8(load_u8x16(t)), load_u8x16(b));
            store_u16x8_uninit(o, vshlq_n_u16::<1>(sum));
        }
    }
}

// SAFETY: caller guarantees `W` and `H` are valid CfL dimensions (`4..=32`,
// even), `input` has `H` initialized readable rows of `W` `u8` pixels at
// stride `input_stride`, `pred_buf_q3` is aligned for `u16` and has `H / 2`
// writable (possibly uninitialized) rows of `W / 2` `u16` elements at stride
// `CFL_BUF_LINE`, and `input` does not alias `pred_buf_q3`.
#[inline(always)]
unsafe fn cfl_luma_subsampling_420_lbd_neon<const W: usize, const H: usize>(
    input: *const u8,
    input_stride: i32,
    pred_buf_q3: *mut u16,
) {
    let s = input_stride as isize;
    for r in 0..(H >> 1) {
        let top = &*(input.offset((2 * r) as isize * s) as *const [u8; W]);
        let bot = &*(input.offset((2 * r + 1) as isize * s) as *const [u8; W]);
        let out = core::slice::from_raw_parts_mut(pred_buf_q3.add(r * CFL_BUF_LINE).cast(), W >> 1);
        subsample_420_lbd_row::<W>(top, bot, out);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subsample_422_lbd_row<const W: usize>(top: &[u8; W], out: &mut [MaybeUninit<u16>]) {
    if W == 4 {
        for (t, o) in top.as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<2>().0) {
            store_u16x2_uninit(o, vshl_n_u16::<2>(vpaddl_u8(load_u8x4_dup(t))));
        }
    } else if W == 8 {
        for (t, o) in top.as_chunks::<8>().0.iter().zip(out.as_chunks_mut::<4>().0) {
            store_u16x4_uninit(o, vshl_n_u16::<2>(vpaddl_u8(load_u8x8(t))));
        }
    } else {
        for (t, o) in top.as_chunks::<16>().0.iter().zip(out.as_chunks_mut::<8>().0) {
            store_u16x8_uninit(o, vshlq_n_u16::<2>(vpaddlq_u8(load_u8x16(t))));
        }
    }
}

// SAFETY: caller guarantees `W` and `H` are valid CfL dimensions (`4..=32`),
// `input` has `H` initialized readable rows of `W` `u8` pixels at stride
// `input_stride`, `pred_buf_q3` is aligned for `u16` and has `H` writable
// (possibly uninitialized) rows of `W / 2` `u16` elements at stride
// `CFL_BUF_LINE`, and `input` does not alias `pred_buf_q3`.
#[inline(always)]
unsafe fn cfl_luma_subsampling_422_lbd_neon<const W: usize, const H: usize>(
    input: *const u8,
    input_stride: i32,
    pred_buf_q3: *mut u16,
) {
    let s = input_stride as isize;
    for r in 0..H {
        let top = &*(input.offset(r as isize * s) as *const [u8; W]);
        let out = core::slice::from_raw_parts_mut(pred_buf_q3.add(r * CFL_BUF_LINE).cast(), W >> 1);
        subsample_422_lbd_row::<W>(top, out);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subsample_444_lbd_row<const W: usize>(top: &[u8; W], out: &mut [MaybeUninit<u16>; W]) {
    if W == 4 {
        for (t, o) in top.as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<4>().0) {
            store_u16x4_uninit(o, vget_low_u16(vshll_n_u8::<3>(load_u8x4_dup(t))));
        }
    } else if W == 8 {
        for (t, o) in top.as_chunks::<8>().0.iter().zip(out.as_chunks_mut::<8>().0) {
            store_u16x8_uninit(o, vshll_n_u8::<3>(load_u8x8(t)));
        }
    } else {
        for (t, [o0, o1]) in top
            .as_chunks::<16>()
            .0
            .iter()
            .zip(out.as_chunks_mut::<8>().0.as_chunks_mut::<2>().0)
        {
            let v = load_u8x16(t);
            store_u16x8_uninit(o0, vshll_n_u8::<3>(vget_low_u8(v)));
            store_u16x8_uninit(o1, vshll_n_u8::<3>(vget_high_u8(v)));
        }
    }
}

// SAFETY: caller guarantees `W` and `H` are valid CfL dimensions (`4..=32`),
// `input` has `H` initialized readable rows of `W` `u8` pixels at stride
// `input_stride`, `pred_buf_q3` is aligned for `u16` and has `H` writable
// (possibly uninitialized) rows of `W` `u16` elements at stride
// `CFL_BUF_LINE`, and `input` does not alias `pred_buf_q3`.
#[inline(always)]
unsafe fn cfl_luma_subsampling_444_lbd_neon<const W: usize, const H: usize>(
    input: *const u8,
    input_stride: i32,
    pred_buf_q3: *mut u16,
) {
    let s = input_stride as isize;
    for r in 0..H {
        let top = &*(input.offset(r as isize * s) as *const [u8; W]);
        let out = &mut *(pred_buf_q3.add(r * CFL_BUF_LINE) as *mut [MaybeUninit<u16>; W]);
        subsample_444_lbd_row::<W>(top, out);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subsample_420_hbd_row<const W: usize>(
    top: &[u16; W],
    bot: &[u16; W],
    out: &mut [MaybeUninit<u16>],
) {
    if W == 4 {
        for ((t, b), o) in top
            .as_chunks::<4>()
            .0
            .iter()
            .zip(bot.as_chunks::<4>().0)
            .zip(out.as_chunks_mut::<2>().0)
        {
            let sum = vadd_u16(load_u16x4(t), load_u16x4(b));
            store_u16x2_uninit(o, vshl_n_u16::<1>(vpadd_u16(sum, sum)));
        }
    } else if W == 8 {
        for ((t, b), o) in top
            .as_chunks::<8>()
            .0
            .iter()
            .zip(bot.as_chunks::<8>().0)
            .zip(out.as_chunks_mut::<4>().0)
        {
            let sum = vaddq_u16(load_u16x8(t), load_u16x8(b));
            store_u16x4_uninit(o, vshl_n_u16::<1>(vget_low_u16(vpaddq_u16(sum, sum))));
        }
    } else {
        for (([t0, t1], [b0, b1]), o) in top
            .as_chunks::<8>()
            .0
            .as_chunks::<2>()
            .0
            .iter()
            .zip(bot.as_chunks::<8>().0.as_chunks::<2>().0)
            .zip(out.as_chunks_mut::<8>().0)
        {
            let sum0 = vaddq_u16(load_u16x8(t0), load_u16x8(b0));
            let sum1 = vaddq_u16(load_u16x8(t1), load_u16x8(b1));
            store_u16x8_uninit(o, vshlq_n_u16::<1>(vpaddq_u16(sum0, sum1)));
        }
    }
}

// SAFETY: caller guarantees `W` and `H` are valid CfL dimensions (`4..=32`,
// even), `input` is aligned for `u16` and has `H` initialized readable rows of
// `W` `u16` pixels at stride `input_stride`, `pred_buf_q3` is aligned for
// `u16` and has `H / 2` writable (possibly uninitialized) rows of `W / 2` `u16`
// elements at stride `CFL_BUF_LINE`, and `input` does not alias `pred_buf_q3`.
#[inline(always)]
unsafe fn cfl_luma_subsampling_420_hbd_neon<const W: usize, const H: usize>(
    input: *const u16,
    input_stride: i32,
    pred_buf_q3: *mut u16,
) {
    let s = input_stride as isize;
    for r in 0..(H >> 1) {
        let top = &*(input.offset((2 * r) as isize * s) as *const [u16; W]);
        let bot = &*(input.offset((2 * r + 1) as isize * s) as *const [u16; W]);
        let out = core::slice::from_raw_parts_mut(pred_buf_q3.add(r * CFL_BUF_LINE).cast(), W >> 1);
        subsample_420_hbd_row::<W>(top, bot, out);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subsample_422_hbd_row<const W: usize>(top: &[u16; W], out: &mut [MaybeUninit<u16>]) {
    if W == 4 {
        for (t, o) in top.as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<2>().0) {
            let v = load_u16x4(t);
            store_u16x2_uninit(o, vshl_n_u16::<2>(vpadd_u16(v, v)));
        }
    } else if W == 8 {
        for (t, o) in top.as_chunks::<8>().0.iter().zip(out.as_chunks_mut::<4>().0) {
            let v = load_u16x8(t);
            store_u16x4_uninit(o, vshl_n_u16::<2>(vget_low_u16(vpaddq_u16(v, v))));
        }
    } else {
        for ([t0, t1], o) in top
            .as_chunks::<8>()
            .0
            .as_chunks::<2>()
            .0
            .iter()
            .zip(out.as_chunks_mut::<8>().0)
        {
            store_u16x8_uninit(o, vshlq_n_u16::<2>(vpaddq_u16(load_u16x8(t0), load_u16x8(t1))));
        }
    }
}

// SAFETY: caller guarantees `W` and `H` are valid CfL dimensions (`4..=32`),
// `input` is aligned for `u16` and has `H` initialized readable rows of `W`
// `u16` pixels at stride `input_stride`, `pred_buf_q3` is aligned for `u16`
// and has `H` writable (possibly uninitialized) rows of `W / 2` `u16` elements
// at stride `CFL_BUF_LINE`, and `input` does not alias `pred_buf_q3`.
#[inline(always)]
unsafe fn cfl_luma_subsampling_422_hbd_neon<const W: usize, const H: usize>(
    input: *const u16,
    input_stride: i32,
    pred_buf_q3: *mut u16,
) {
    let s = input_stride as isize;
    for r in 0..H {
        let top = &*(input.offset(r as isize * s) as *const [u16; W]);
        let out = core::slice::from_raw_parts_mut(pred_buf_q3.add(r * CFL_BUF_LINE).cast(), W >> 1);
        subsample_422_hbd_row::<W>(top, out);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subsample_444_hbd_row<const W: usize>(top: &[u16; W], out: &mut [MaybeUninit<u16>; W]) {
    if W == 4 {
        for (t, o) in top.as_chunks::<4>().0.iter().zip(out.as_chunks_mut::<4>().0) {
            store_u16x4_uninit(o, vshl_n_u16::<3>(load_u16x4(t)));
        }
    } else {
        for (t, o) in top.as_chunks::<8>().0.iter().zip(out.as_chunks_mut::<8>().0) {
            store_u16x8_uninit(o, vshlq_n_u16::<3>(load_u16x8(t)));
        }
    }
}

// SAFETY: caller guarantees `W` and `H` are valid CfL dimensions (`4..=32`),
// `input` is aligned for `u16` and has `H` initialized readable rows of `W`
// `u16` pixels at stride `input_stride`, `pred_buf_q3` is aligned for `u16`
// and has `H` writable (possibly uninitialized) rows of `W` `u16` elements at
// stride `CFL_BUF_LINE`, and `input` does not alias `pred_buf_q3`.
#[inline(always)]
unsafe fn cfl_luma_subsampling_444_hbd_neon<const W: usize, const H: usize>(
    input: *const u16,
    input_stride: i32,
    pred_buf_q3: *mut u16,
) {
    let s = input_stride as isize;
    for r in 0..H {
        let top = &*(input.offset(r as isize * s) as *const [u16; W]);
        let out = &mut *(pred_buf_q3.add(r * CFL_BUF_LINE) as *mut [MaybeUninit<u16>; W]);
        subsample_444_hbd_row::<W>(top, out);
    }
}

// CFL_SUBSAMPLE / CFL_SUBSAMPLE_FUNCTIONS / CFL_SUBSAMPLE_FUNCTION_ARRAY
// (av1/common/cfl.h), instantiated by CFL_GET_SUBSAMPLE_FUNCTION(neon).
macro_rules! cfl_subsample {
    ($name:ident, $inner:ident, $ty:ty, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `cfl_type` and `output_q3` satisfy the
        // non-overlapping CfL subsample contract for `$w x $h` at
        // `input_stride` / `CFL_BUF_LINE`.
        pub unsafe extern "C-unwind" fn $name(
            cfl_type: *const $ty,
            input_stride: i32,
            output_q3: *mut u16,
        ) {
            $inner::<$w, $h>(cfl_type, input_stride, output_q3);
        }
    };
}

macro_rules! cfl_subsample_functions {
    ($getter:ident, $fn_ty:ty, $inner:ident, $ty:ty,
     [$n4x4:ident, $n8x8:ident, $n16x16:ident, $n32x32:ident, $n4x8:ident, $n8x4:ident,
      $n8x16:ident, $n16x8:ident, $n16x32:ident, $n32x16:ident, $n4x16:ident, $n16x4:ident,
      $n8x32:ident, $n32x8:ident]) => {
        cfl_subsample!($n4x4, $inner, $ty, 4, 4);
        cfl_subsample!($n8x8, $inner, $ty, 8, 8);
        cfl_subsample!($n16x16, $inner, $ty, 16, 16);
        cfl_subsample!($n32x32, $inner, $ty, 32, 32);
        cfl_subsample!($n4x8, $inner, $ty, 4, 8);
        cfl_subsample!($n8x4, $inner, $ty, 8, 4);
        cfl_subsample!($n8x16, $inner, $ty, 8, 16);
        cfl_subsample!($n16x8, $inner, $ty, 16, 8);
        cfl_subsample!($n16x32, $inner, $ty, 16, 32);
        cfl_subsample!($n32x16, $inner, $ty, 32, 16);
        cfl_subsample!($n4x16, $inner, $ty, 4, 16);
        cfl_subsample!($n16x4, $inner, $ty, 16, 4);
        cfl_subsample!($n8x32, $inner, $ty, 8, 32);
        cfl_subsample!($n32x8, $inner, $ty, 32, 8);

        // SAFETY: pure static table lookup; RTCD signature requires `unsafe`.
        pub unsafe extern "C-unwind" fn $getter(tx_size: TX_SIZE) -> $fn_ty {
            static subfn: [$fn_ty; TX_SIZES_ALL] = [
                Some($n4x4),   // 4x4
                Some($n8x8),   // 8x8
                Some($n16x16), // 16x16
                Some($n32x32), // 32x32
                None,          // 64x64 (invalid CFL size)
                Some($n4x8),   // 4x8
                Some($n8x4),   // 8x4
                Some($n8x16),  // 8x16
                Some($n16x8),  // 16x8
                Some($n16x32), // 16x32
                Some($n32x16), // 32x16
                None,          // 32x64 (invalid CFL size)
                None,          // 64x32 (invalid CFL size)
                Some($n4x16),  // 4x16
                Some($n16x4),  // 16x4
                Some($n8x32),  // 8x32
                Some($n32x8),  // 32x8
                None,          // 16x64 (invalid CFL size)
                None,          // 64x16 (invalid CFL size)
            ];
            subfn[tx_size as usize]
        }
    };
}

// CFL_GET_SUBSAMPLE_FUNCTION(neon), CONFIG_AV1_HIGHBITDEPTH
cfl_subsample_functions!(
    cfl_get_luma_subsampling_420_lbd_neon, cfl_subsample_lbd_fn,
    cfl_luma_subsampling_420_lbd_neon, u8,
    [cfl_subsample_lbd_420_4x4_neon, cfl_subsample_lbd_420_8x8_neon,
     cfl_subsample_lbd_420_16x16_neon, cfl_subsample_lbd_420_32x32_neon,
     cfl_subsample_lbd_420_4x8_neon, cfl_subsample_lbd_420_8x4_neon,
     cfl_subsample_lbd_420_8x16_neon, cfl_subsample_lbd_420_16x8_neon,
     cfl_subsample_lbd_420_16x32_neon, cfl_subsample_lbd_420_32x16_neon,
     cfl_subsample_lbd_420_4x16_neon, cfl_subsample_lbd_420_16x4_neon,
     cfl_subsample_lbd_420_8x32_neon, cfl_subsample_lbd_420_32x8_neon]
);
cfl_subsample_functions!(
    cfl_get_luma_subsampling_422_lbd_neon, cfl_subsample_lbd_fn,
    cfl_luma_subsampling_422_lbd_neon, u8,
    [cfl_subsample_lbd_422_4x4_neon, cfl_subsample_lbd_422_8x8_neon,
     cfl_subsample_lbd_422_16x16_neon, cfl_subsample_lbd_422_32x32_neon,
     cfl_subsample_lbd_422_4x8_neon, cfl_subsample_lbd_422_8x4_neon,
     cfl_subsample_lbd_422_8x16_neon, cfl_subsample_lbd_422_16x8_neon,
     cfl_subsample_lbd_422_16x32_neon, cfl_subsample_lbd_422_32x16_neon,
     cfl_subsample_lbd_422_4x16_neon, cfl_subsample_lbd_422_16x4_neon,
     cfl_subsample_lbd_422_8x32_neon, cfl_subsample_lbd_422_32x8_neon]
);
cfl_subsample_functions!(
    cfl_get_luma_subsampling_444_lbd_neon, cfl_subsample_lbd_fn,
    cfl_luma_subsampling_444_lbd_neon, u8,
    [cfl_subsample_lbd_444_4x4_neon, cfl_subsample_lbd_444_8x8_neon,
     cfl_subsample_lbd_444_16x16_neon, cfl_subsample_lbd_444_32x32_neon,
     cfl_subsample_lbd_444_4x8_neon, cfl_subsample_lbd_444_8x4_neon,
     cfl_subsample_lbd_444_8x16_neon, cfl_subsample_lbd_444_16x8_neon,
     cfl_subsample_lbd_444_16x32_neon, cfl_subsample_lbd_444_32x16_neon,
     cfl_subsample_lbd_444_4x16_neon, cfl_subsample_lbd_444_16x4_neon,
     cfl_subsample_lbd_444_8x32_neon, cfl_subsample_lbd_444_32x8_neon]
);
cfl_subsample_functions!(
    cfl_get_luma_subsampling_420_hbd_neon, cfl_subsample_hbd_fn,
    cfl_luma_subsampling_420_hbd_neon, u16,
    [cfl_subsample_hbd_420_4x4_neon, cfl_subsample_hbd_420_8x8_neon,
     cfl_subsample_hbd_420_16x16_neon, cfl_subsample_hbd_420_32x32_neon,
     cfl_subsample_hbd_420_4x8_neon, cfl_subsample_hbd_420_8x4_neon,
     cfl_subsample_hbd_420_8x16_neon, cfl_subsample_hbd_420_16x8_neon,
     cfl_subsample_hbd_420_16x32_neon, cfl_subsample_hbd_420_32x16_neon,
     cfl_subsample_hbd_420_4x16_neon, cfl_subsample_hbd_420_16x4_neon,
     cfl_subsample_hbd_420_8x32_neon, cfl_subsample_hbd_420_32x8_neon]
);
cfl_subsample_functions!(
    cfl_get_luma_subsampling_422_hbd_neon, cfl_subsample_hbd_fn,
    cfl_luma_subsampling_422_hbd_neon, u16,
    [cfl_subsample_hbd_422_4x4_neon, cfl_subsample_hbd_422_8x8_neon,
     cfl_subsample_hbd_422_16x16_neon, cfl_subsample_hbd_422_32x32_neon,
     cfl_subsample_hbd_422_4x8_neon, cfl_subsample_hbd_422_8x4_neon,
     cfl_subsample_hbd_422_8x16_neon, cfl_subsample_hbd_422_16x8_neon,
     cfl_subsample_hbd_422_16x32_neon, cfl_subsample_hbd_422_32x16_neon,
     cfl_subsample_hbd_422_4x16_neon, cfl_subsample_hbd_422_16x4_neon,
     cfl_subsample_hbd_422_8x32_neon, cfl_subsample_hbd_422_32x8_neon]
);
cfl_subsample_functions!(
    cfl_get_luma_subsampling_444_hbd_neon, cfl_subsample_hbd_fn,
    cfl_luma_subsampling_444_hbd_neon, u16,
    [cfl_subsample_hbd_444_4x4_neon, cfl_subsample_hbd_444_8x8_neon,
     cfl_subsample_hbd_444_16x16_neon, cfl_subsample_hbd_444_32x32_neon,
     cfl_subsample_hbd_444_4x8_neon, cfl_subsample_hbd_444_8x4_neon,
     cfl_subsample_hbd_444_8x16_neon, cfl_subsample_hbd_444_16x8_neon,
     cfl_subsample_hbd_444_16x32_neon, cfl_subsample_hbd_444_32x16_neon,
     cfl_subsample_hbd_444_4x16_neon, cfl_subsample_hbd_444_16x4_neon,
     cfl_subsample_hbd_444_8x32_neon, cfl_subsample_hbd_444_32x8_neon]
);

#[inline]
#[target_feature(enable = "neon")]
fn subtract_average_sum_4rows<const W: usize>(
    mut sum_32x4: uint32x4_t,
    r0: &[u16; W],
    r1: &[u16; W],
    r2: &[u16; W],
    r3: &[u16; W],
) -> uint32x4_t {
    if W == 4 {
        for (((a, b), c), d) in r0
            .as_chunks::<4>()
            .0
            .iter()
            .zip(r1.as_chunks::<4>().0)
            .zip(r2.as_chunks::<4>().0)
            .zip(r3.as_chunks::<4>().0)
        {
            let a0 = vadd_u16(load_u16x4(a), load_u16x4(b));
            let a1 = vadd_u16(load_u16x4(c), load_u16x4(d));
            sum_32x4 = vaddq_u32(sum_32x4, vaddl_u16(a0, a1));
        }
    } else if W == 8 {
        for (((a, b), c), d) in r0
            .as_chunks::<8>()
            .0
            .iter()
            .zip(r1.as_chunks::<8>().0)
            .zip(r2.as_chunks::<8>().0)
            .zip(r3.as_chunks::<8>().0)
        {
            let a0 = vaddq_u16(load_u16x8(a), load_u16x8(b));
            let a1 = vaddq_u16(load_u16x8(c), load_u16x8(d));
            sum_32x4 = vpadalq_u16(sum_32x4, a0);
            sum_32x4 = vpadalq_u16(sum_32x4, a1);
        }
    } else {
        for ((([a0, a1], [b0, b1]), [c0, c1]), [d0, d1]) in r0
            .as_chunks::<8>()
            .0
            .as_chunks::<2>()
            .0
            .iter()
            .zip(r1.as_chunks::<8>().0.as_chunks::<2>().0)
            .zip(r2.as_chunks::<8>().0.as_chunks::<2>().0)
            .zip(r3.as_chunks::<8>().0.as_chunks::<2>().0)
        {
            sum_32x4 = vpadalq_u16(sum_32x4, vaddq_u16(load_u16x8(a0), load_u16x8(a1)));
            sum_32x4 = vpadalq_u16(sum_32x4, vaddq_u16(load_u16x8(b0), load_u16x8(b1)));
            sum_32x4 = vpadalq_u16(sum_32x4, vaddq_u16(load_u16x8(c0), load_u16x8(c1)));
            sum_32x4 = vpadalq_u16(sum_32x4, vaddq_u16(load_u16x8(d0), load_u16x8(d1)));
        }
    }
    sum_32x4
}

#[inline]
#[target_feature(enable = "neon")]
fn subtract_average_finish<const NUM_PEL_LOG2: i32>(mut sum_32x4: uint32x4_t) -> int16x4_t {
    // Permute and add in such a way that each lane contains the block sum.
    // [A+C+B+D, B+D+A+C, C+A+D+B, D+B+C+A]
    sum_32x4 = vpaddq_u32(sum_32x4, sum_32x4);
    sum_32x4 = vpaddq_u32(sum_32x4, sum_32x4);

    // Computing the average could be done using scalars, but getting off the NEON
    // engine introduces latency, so we use vqrshrn.
    match NUM_PEL_LOG2 {
        4 => vreinterpret_s16_u16(vqrshrn_n_u32::<4>(sum_32x4)),
        5 => vreinterpret_s16_u16(vqrshrn_n_u32::<5>(sum_32x4)),
        6 => vreinterpret_s16_u16(vqrshrn_n_u32::<6>(sum_32x4)),
        7 => vreinterpret_s16_u16(vqrshrn_n_u32::<7>(sum_32x4)),
        8 => vreinterpret_s16_u16(vqrshrn_n_u32::<8>(sum_32x4)),
        9 => vreinterpret_s16_u16(vqrshrn_n_u32::<9>(sum_32x4)),
        10 => vreinterpret_s16_u16(vqrshrn_n_u32::<10>(sum_32x4)),
        _ => {
            debug_assert!(false);
            vdup_n_s16(0)
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn subtract_average_slice<const W: usize, const H: usize, const NUM_PEL_LOG2: i32>(
    src: &[u16],
    dst: &mut [MaybeUninit<i16>],
) {
    let min_len = (H - 1) * CFL_BUF_LINE + W;
    assert!(src.len() >= min_len && dst.len() >= min_len);

    let mut sum_32x4 = vdupq_n_u32(0);
    let mut strip = 0usize;
    while strip < (H >> 2) {
        let base = (strip << 2) * CFL_BUF_LINE;
        let r0: &[u16; W] = src[base..base + W].try_into().unwrap();
        let r1: &[u16; W] = src[base + CFL_BUF_LINE..base + CFL_BUF_LINE + W].try_into().unwrap();
        let r2: &[u16; W] =
            src[base + 2 * CFL_BUF_LINE..base + 2 * CFL_BUF_LINE + W].try_into().unwrap();
        let r3: &[u16; W] =
            src[base + 3 * CFL_BUF_LINE..base + 3 * CFL_BUF_LINE + W].try_into().unwrap();
        sum_32x4 = subtract_average_sum_4rows::<W>(sum_32x4, r0, r1, r2, r3);
        strip += 1;
    }

    let avg_16x4 = subtract_average_finish::<NUM_PEL_LOG2>(sum_32x4);
    if W == 4 {
        let mut r = 0usize;
        while r < H {
            let base = r * CFL_BUF_LINE;
            let sr: &[u16; 4] = src[base..base + 4].try_into().unwrap();
            let dr: &mut [MaybeUninit<i16>; 4] =
                (&mut dst[base..base + 4]).try_into().unwrap();
            store_s16x4_uninit(dr, vsub_s16(vreinterpret_s16_u16(load_u16x4(sr)), avg_16x4));
            r += 1;
        }
    } else {
        let avg_16x8 = vcombine_s16(avg_16x4, avg_16x4);
        let mut r = 0usize;
        while r < H {
            let base = r * CFL_BUF_LINE;
            let s_chunks = src[base..base + W].as_chunks::<8>().0;
            let d_chunks = dst[base..base + W].as_chunks_mut::<8>().0;
            for (s, d) in s_chunks.iter().zip(d_chunks.iter_mut()) {
                store_s16x8_uninit(d, vsubq_s16(vreinterpretq_s16_u16(load_u16x8(s)), avg_16x8));
            }
            r += 1;
        }
    }
}

// SAFETY: caller guarantees `src` is aligned for `u16` and initialized for `H`
// rows of `W` elements at stride `CFL_BUF_LINE`, `dst` is aligned for `i16`
// and writable (possibly uninitialized) for the same shape, and `src` does not
// overlap `dst`.
#[inline(always)]
unsafe fn subtract_average_neon<const W: usize, const H: usize, const NUM_PEL_LOG2: i32>(
    src: *const u16,
    dst: *mut i16,
) {
    let len = (H - 1) * CFL_BUF_LINE + W;
    subtract_average_slice::<W, H, NUM_PEL_LOG2>(
        core::slice::from_raw_parts(src, len),
        core::slice::from_raw_parts_mut(dst.cast(), len),
    );
}

// CFL_SUB_AVG_X / CFL_SUB_AVG_FN (av1/common/cfl.h)
macro_rules! cfl_sub_avg_x {
    ($name:ident, $w:literal, $h:literal, $_round_offset:literal, $num_pel_log2:literal) => {
        // SAFETY: caller guarantees `src` and `dst` are non-overlapping
        // `CFL_BUF_LINE`-strided buffers covering `$w x $h`.
        pub unsafe extern "C-unwind" fn $name(src: *const u16, dst: *mut i16) {
            subtract_average_neon::<$w, $h, $num_pel_log2>(src, dst);
        }
    };
}

cfl_sub_avg_x!(cfl_subtract_average_4x4_neon, 4, 4, 8, 4);
cfl_sub_avg_x!(cfl_subtract_average_4x8_neon, 4, 8, 16, 5);
cfl_sub_avg_x!(cfl_subtract_average_4x16_neon, 4, 16, 32, 6);
cfl_sub_avg_x!(cfl_subtract_average_8x4_neon, 8, 4, 16, 5);
cfl_sub_avg_x!(cfl_subtract_average_8x8_neon, 8, 8, 32, 6);
cfl_sub_avg_x!(cfl_subtract_average_8x16_neon, 8, 16, 64, 7);
cfl_sub_avg_x!(cfl_subtract_average_8x32_neon, 8, 32, 128, 8);
cfl_sub_avg_x!(cfl_subtract_average_16x4_neon, 16, 4, 32, 6);
cfl_sub_avg_x!(cfl_subtract_average_16x8_neon, 16, 8, 64, 7);
cfl_sub_avg_x!(cfl_subtract_average_16x16_neon, 16, 16, 128, 8);
cfl_sub_avg_x!(cfl_subtract_average_16x32_neon, 16, 32, 256, 9);
cfl_sub_avg_x!(cfl_subtract_average_32x8_neon, 32, 8, 128, 8);
cfl_sub_avg_x!(cfl_subtract_average_32x16_neon, 32, 16, 256, 9);
cfl_sub_avg_x!(cfl_subtract_average_32x32_neon, 32, 32, 512, 10);

// SAFETY: pure static table lookup; RTCD signature requires `unsafe`.
pub unsafe extern "C-unwind" fn cfl_get_subtract_average_fn_neon(
    tx_size: TX_SIZE,
) -> cfl_subtract_average_fn {
    static sub_avg: [cfl_subtract_average_fn; TX_SIZES_ALL] = [
        Some(cfl_subtract_average_4x4_neon),   // 4x4
        Some(cfl_subtract_average_8x8_neon),   // 8x8
        Some(cfl_subtract_average_16x16_neon), // 16x16
        Some(cfl_subtract_average_32x32_neon), // 32x32
        None,                                  // 64x64 (invalid CFL size)
        Some(cfl_subtract_average_4x8_neon),   // 4x8
        Some(cfl_subtract_average_8x4_neon),   // 8x4
        Some(cfl_subtract_average_8x16_neon),  // 8x16
        Some(cfl_subtract_average_16x8_neon),  // 16x8
        Some(cfl_subtract_average_16x32_neon), // 16x32
        Some(cfl_subtract_average_32x16_neon), // 32x16
        None,                                  // 32x64 (invalid CFL size)
        None,                                  // 64x32 (invalid CFL size)
        Some(cfl_subtract_average_4x16_neon),  // 4x16 (invalid CFL size)
        Some(cfl_subtract_average_16x4_neon),  // 16x4 (invalid CFL size)
        Some(cfl_subtract_average_8x32_neon),  // 8x32 (invalid CFL size)
        Some(cfl_subtract_average_32x8_neon),  // 32x8 (invalid CFL size)
        None,                                  // 16x64 (invalid CFL size)
        None,                                  // 64x16 (invalid CFL size)
    ];
    // Modulo TX_SIZES_ALL to ensure that an attacker won't be able to
    // index the function pointer array out of bounds.
    sub_avg[tx_size as usize % TX_SIZES_ALL]
}

// Saturating negate 16-bit integers in a when the corresponding signed 16-bit
// integer in b is negative.
#[inline]
#[target_feature(enable = "neon")]
fn vsign_s16(a: int16x4_t, b: int16x4_t) -> int16x4_t {
    let mask: int16x4_t = vshr_n_s16::<15>(b);
    veor_s16(vadd_s16(a, mask), mask)
}

#[inline]
#[target_feature(enable = "neon")]
fn vsignq_s16(a: int16x8_t, b: int16x8_t) -> int16x8_t {
    let mask: int16x8_t = vshrq_n_s16::<15>(b);
    veorq_s16(vaddq_s16(a, mask), mask)
}

#[inline]
#[target_feature(enable = "neon")]
fn predict_w4(
    ac_row: &[i16; 4],
    alpha_sign: int16x4_t,
    abs_alpha_q12: i32,
    dc: int16x4_t,
) -> int16x4_t {
    let ac_q3: int16x4_t = load_s16x4(ac_row);
    let ac_sign: int16x4_t = veor_s16(alpha_sign, ac_q3);
    let scaled_luma: int16x4_t = vqrdmulh_n_s16(vabs_s16(ac_q3), abs_alpha_q12 as i16);
    vadd_s16(vsign_s16(scaled_luma, ac_sign), dc)
}

#[inline]
#[target_feature(enable = "neon")]
fn predict_w8(
    ac_row: &[i16; 8],
    alpha_sign: int16x8_t,
    abs_alpha_q12: i32,
    dc: int16x8_t,
) -> int16x8_t {
    let ac_q3: int16x8_t = load_s16x8(ac_row);
    let ac_sign: int16x8_t = veorq_s16(alpha_sign, ac_q3);
    let scaled_luma: int16x8_t = vqrdmulhq_n_s16(vabsq_s16(ac_q3), abs_alpha_q12 as i16);
    vaddq_s16(vsignq_s16(scaled_luma, ac_sign), dc)
}

#[inline]
#[target_feature(enable = "neon")]
fn predict_lbd_row<const W: usize>(
    ac_row: &[i16; W],
    dst_row: &mut [MaybeUninit<u8>; W],
    alpha_sign: int16x8_t,
    abs_alpha_q12: i32,
    dc: int16x8_t,
) {
    if W == 4 {
        let a_sign = vget_low_s16(alpha_sign);
        let dc4 = vget_low_s16(dc);
        for (a, d) in ac_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<4>().0) {
            let pred = predict_w4(a, a_sign, abs_alpha_q12, dc4);
            store_u8x4_uninit(d, vqmovun_s16(vcombine_s16(pred, pred)));
        }
    } else {
        for (a, d) in ac_row.as_chunks::<8>().0.iter().zip(dst_row.as_chunks_mut::<8>().0) {
            store_u8x8_uninit(d, vqmovun_s16(predict_w8(a, alpha_sign, abs_alpha_q12, dc)));
        }
    }
}

// SAFETY: caller guarantees `pred_buf_q3` is aligned for `i16` and initialized
// for `H` rows of `W` elements at stride `CFL_BUF_LINE`, `dst` has an
// initialized DC sample at `*dst` and `H` writable rows of `W` `u8` pixels at
// stride `dst_stride`, and `pred_buf_q3` does not overlap `dst`.
#[inline(always)]
unsafe fn cfl_predict_lbd_neon<const W: usize, const H: usize>(
    pred_buf_q3: *const i16,
    dst: *mut u8,
    dst_stride: i32,
    alpha_q3: i32,
) {
    let (dc_val, s) = (*dst, dst_stride as isize);
    let abs_alpha_q12: i32 = ((alpha_q3.wrapping_abs() << 9) as i16) as i32;
    let alpha_sign = vdupq_n_s16(alpha_q3 as i16);
    let dc = vdupq_n_s16(dc_val as i16);
    for j in 0..H {
        let ac_row = &*(pred_buf_q3.add(j * CFL_BUF_LINE) as *const [i16; W]);
        let dst_row = &mut *(dst.offset(j as isize * s) as *mut [MaybeUninit<u8>; W]);
        predict_lbd_row::<W>(ac_row, dst_row, alpha_sign, abs_alpha_q12, dc);
    }
}

// CFL_PREDICT_lbd / CFL_PREDICT_FN(neon, lbd) (av1/common/cfl.h)
macro_rules! cfl_predict_lbd {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `pred_buf_q3` and `dst` satisfy the
        // non-overlapping CfL LBD predict contract for `$w x $h`.
        pub unsafe extern "C-unwind" fn $name(
            pred_buf_q3: *const i16,
            dst: *mut u8,
            dst_stride: i32,
            alpha_q3: i32,
        ) {
            cfl_predict_lbd_neon::<$w, $h>(pred_buf_q3, dst, dst_stride, alpha_q3);
        }
    };
}

cfl_predict_lbd!(cfl_predict_lbd_4x4_neon, 4, 4);
cfl_predict_lbd!(cfl_predict_lbd_4x8_neon, 4, 8);
cfl_predict_lbd!(cfl_predict_lbd_4x16_neon, 4, 16);
cfl_predict_lbd!(cfl_predict_lbd_8x4_neon, 8, 4);
cfl_predict_lbd!(cfl_predict_lbd_8x8_neon, 8, 8);
cfl_predict_lbd!(cfl_predict_lbd_8x16_neon, 8, 16);
cfl_predict_lbd!(cfl_predict_lbd_8x32_neon, 8, 32);
cfl_predict_lbd!(cfl_predict_lbd_16x4_neon, 16, 4);
cfl_predict_lbd!(cfl_predict_lbd_16x8_neon, 16, 8);
cfl_predict_lbd!(cfl_predict_lbd_16x16_neon, 16, 16);
cfl_predict_lbd!(cfl_predict_lbd_16x32_neon, 16, 32);
cfl_predict_lbd!(cfl_predict_lbd_32x8_neon, 32, 8);
cfl_predict_lbd!(cfl_predict_lbd_32x16_neon, 32, 16);
cfl_predict_lbd!(cfl_predict_lbd_32x32_neon, 32, 32);

// SAFETY: pure static table lookup; RTCD signature requires `unsafe`.
pub unsafe extern "C-unwind" fn cfl_get_predict_lbd_fn_neon(tx_size: TX_SIZE) -> cfl_predict_lbd_fn {
    static pred: [cfl_predict_lbd_fn; TX_SIZES_ALL] = [
        Some(cfl_predict_lbd_4x4_neon),   // 4x4
        Some(cfl_predict_lbd_8x8_neon),   // 8x8
        Some(cfl_predict_lbd_16x16_neon), // 16x16
        Some(cfl_predict_lbd_32x32_neon), // 32x32
        None,                             // 64x64 (invalid CFL size)
        Some(cfl_predict_lbd_4x8_neon),   // 4x8
        Some(cfl_predict_lbd_8x4_neon),   // 8x4
        Some(cfl_predict_lbd_8x16_neon),  // 8x16
        Some(cfl_predict_lbd_16x8_neon),  // 16x8
        Some(cfl_predict_lbd_16x32_neon), // 16x32
        Some(cfl_predict_lbd_32x16_neon), // 32x16
        None,                             // 32x64 (invalid CFL size)
        None,                             // 64x32 (invalid CFL size)
        Some(cfl_predict_lbd_4x16_neon),  // 4x16
        Some(cfl_predict_lbd_16x4_neon),  // 16x4
        Some(cfl_predict_lbd_8x32_neon),  // 8x32
        Some(cfl_predict_lbd_32x8_neon),  // 32x8
        None,                             // 16x64 (invalid CFL size)
        None,                             // 64x16 (invalid CFL size)
    ];
    // Modulo TX_SIZES_ALL to ensure that an attacker won't be able to
    // index the function pointer array out of bounds.
    pred[tx_size as usize % TX_SIZES_ALL]
}

#[inline]
#[target_feature(enable = "neon")]
fn clamp_s16(a: int16x4_t, max: int16x4_t) -> uint16x4_t {
    vreinterpret_u16_s16(vmax_s16(vmin_s16(a, max), vdup_n_s16(0)))
}

#[inline]
#[target_feature(enable = "neon")]
fn clampq_s16(a: int16x8_t, max: int16x8_t) -> uint16x8_t {
    vreinterpretq_u16_s16(vmaxq_s16(vminq_s16(a, max), vdupq_n_s16(0)))
}

#[inline]
#[target_feature(enable = "neon")]
fn predict_hbd_row<const W: usize>(
    ac_row: &[i16; W],
    dst_row: &mut [MaybeUninit<u16>; W],
    alpha_sign: int16x8_t,
    abs_alpha_q12: i32,
    dc: int16x8_t,
    max_16x8: int16x8_t,
) {
    if W == 4 {
        let a_sign = vget_low_s16(alpha_sign);
        let dc4 = vget_low_s16(dc);
        let max_16x4 = vget_low_s16(max_16x8);
        for (a, d) in ac_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<4>().0) {
            store_u16x4_uninit(d, clamp_s16(predict_w4(a, a_sign, abs_alpha_q12, dc4), max_16x4));
        }
    } else {
        for (a, d) in ac_row.as_chunks::<8>().0.iter().zip(dst_row.as_chunks_mut::<8>().0) {
            store_u16x8_uninit(d, clampq_s16(predict_w8(a, alpha_sign, abs_alpha_q12, dc), max_16x8));
        }
    }
}

// SAFETY: caller guarantees `pred_buf_q3` is aligned for `i16` and initialized
// for `H` rows of `W` elements at stride `CFL_BUF_LINE`, `dst` is aligned for
// `u16` with an initialized DC sample at `*dst` and `H` writable rows of `W`
// `u16` pixels at stride `dst_stride`, and `pred_buf_q3` does not overlap
// `dst`.
#[inline(always)]
unsafe fn cfl_predict_hbd_neon<const W: usize, const H: usize>(
    pred_buf_q3: *const i16,
    dst: *mut u16,
    dst_stride: i32,
    alpha_q3: i32,
    bd: i32,
) {
    let (dc_val, s) = (*dst, dst_stride as isize);
    let max: i32 = (1 << bd) - 1;
    let abs_alpha_q12: i32 = ((alpha_q3.wrapping_abs() << 9) as i16) as i32;
    let alpha_sign = vdupq_n_s16(alpha_q3 as i16);
    let dc = vdupq_n_s16(dc_val as i16);
    let max_16x8 = vdupq_n_s16(max as i16);
    for j in 0..H {
        let ac_row = &*(pred_buf_q3.add(j * CFL_BUF_LINE) as *const [i16; W]);
        let dst_row = &mut *(dst.offset(j as isize * s) as *mut [MaybeUninit<u16>; W]);
        predict_hbd_row::<W>(ac_row, dst_row, alpha_sign, abs_alpha_q12, dc, max_16x8);
    }
}

// CFL_PREDICT_hbd / CFL_PREDICT_FN(neon, hbd) (av1/common/cfl.h)
macro_rules! cfl_predict_hbd {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `pred_buf_q3` and `dst` satisfy the
        // non-overlapping CfL HBD predict contract for `$w x $h`.
        pub unsafe extern "C-unwind" fn $name(
            pred_buf_q3: *const i16,
            dst: *mut u16,
            dst_stride: i32,
            alpha_q3: i32,
            bd: i32,
        ) {
            cfl_predict_hbd_neon::<$w, $h>(pred_buf_q3, dst, dst_stride, alpha_q3, bd);
        }
    };
}

cfl_predict_hbd!(cfl_predict_hbd_4x4_neon, 4, 4);
cfl_predict_hbd!(cfl_predict_hbd_4x8_neon, 4, 8);
cfl_predict_hbd!(cfl_predict_hbd_4x16_neon, 4, 16);
cfl_predict_hbd!(cfl_predict_hbd_8x4_neon, 8, 4);
cfl_predict_hbd!(cfl_predict_hbd_8x8_neon, 8, 8);
cfl_predict_hbd!(cfl_predict_hbd_8x16_neon, 8, 16);
cfl_predict_hbd!(cfl_predict_hbd_8x32_neon, 8, 32);
cfl_predict_hbd!(cfl_predict_hbd_16x4_neon, 16, 4);
cfl_predict_hbd!(cfl_predict_hbd_16x8_neon, 16, 8);
cfl_predict_hbd!(cfl_predict_hbd_16x16_neon, 16, 16);
cfl_predict_hbd!(cfl_predict_hbd_16x32_neon, 16, 32);
cfl_predict_hbd!(cfl_predict_hbd_32x8_neon, 32, 8);
cfl_predict_hbd!(cfl_predict_hbd_32x16_neon, 32, 16);
cfl_predict_hbd!(cfl_predict_hbd_32x32_neon, 32, 32);

// SAFETY: pure static table lookup; RTCD signature requires `unsafe`.
pub unsafe extern "C-unwind" fn cfl_get_predict_hbd_fn_neon(tx_size: TX_SIZE) -> cfl_predict_hbd_fn {
    static pred: [cfl_predict_hbd_fn; TX_SIZES_ALL] = [
        Some(cfl_predict_hbd_4x4_neon),   // 4x4
        Some(cfl_predict_hbd_8x8_neon),   // 8x8
        Some(cfl_predict_hbd_16x16_neon), // 16x16
        Some(cfl_predict_hbd_32x32_neon), // 32x32
        None,                             // 64x64 (invalid CFL size)
        Some(cfl_predict_hbd_4x8_neon),   // 4x8
        Some(cfl_predict_hbd_8x4_neon),   // 8x4
        Some(cfl_predict_hbd_8x16_neon),  // 8x16
        Some(cfl_predict_hbd_16x8_neon),  // 16x8
        Some(cfl_predict_hbd_16x32_neon), // 16x32
        Some(cfl_predict_hbd_32x16_neon), // 32x16
        None,                             // 32x64 (invalid CFL size)
        None,                             // 64x32 (invalid CFL size)
        Some(cfl_predict_hbd_4x16_neon),  // 4x16
        Some(cfl_predict_hbd_16x4_neon),  // 16x4
        Some(cfl_predict_hbd_8x32_neon),  // 8x32
        Some(cfl_predict_hbd_32x8_neon),  // 32x8
        None,                             // 16x64 (invalid CFL size)
        None,                             // 64x16 (invalid CFL size)
    ];
    // Modulo TX_SIZES_ALL to ensure that an attacker won't be able to
    // index the function pointer array out of bounds.
    pred[tx_size as usize % TX_SIZES_ALL]
}
