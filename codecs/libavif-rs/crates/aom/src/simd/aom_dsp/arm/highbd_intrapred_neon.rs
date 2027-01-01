/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/aom_dsp/arm/highbd_intrapred_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained, and the
// `!CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER` branches are taken (the port
// builds the encoder and decoder with CONFIG_REALTIME_ONLY=0).
//
// Translation notes:
// - The function-generating C macros become macro_rules! that receive the
//   generated function and helper names explicitly.
// - `smooth_weights_u16` (aom_dsp/intrapred_common.h) is split into fixed-size
//   per-dimension arrays so all inner loops index with zero bounds checks.
// - Pure NEON computation and lookup-table helpers are safe `fn`s; only the
//   raw-pointer RTCD entry points and thin strided load/store boundaries use
//   `unsafe`.
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

use crate::simd::aom_dsp__arm__highbd_loopfilter_neon::{transpose_u16_4x4, transpose_u16_4x8};
use crate::simd::aom_dsp__arm__intrapred_neon::{load_u8x16_arr, load_u8x8_arr};
use crate::simd::aom_dsp__arm__mem_neon::{
    array_mut, array_ref, expect_dims_mut, ld1q_u16_x2_at, ld2_u16_at, ld2q_u16_at, ld_u16x4,
    ld_u16x4_at, ld_u16x8, ld_u16x8_at, row_mut_arr, row_mut_arr_at, st_u16x4_uninit, st_u16x8_uninit, Plane2DMut,
};

// Transcribed from upstream/aom/aom_dsp/intrapred_common.h.
const SMOOTH_WEIGHT_LOG2_SCALE: i32 = 8;

// Transcribed from upstream/aom/aom_dsp/intrapred_common.h (header-local
// `static const` table), partitioned by block dimension for fixed-size indexing.
#[rustfmt::skip]
const SMOOTH_WEIGHTS_4: [u16; 4] = [255, 149, 85, 64];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_8: [u16; 8] = [255, 197, 146, 105, 73, 50, 37, 32];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_16: [u16; 16] = [
    255, 225, 196, 170, 145, 123, 102, 84, 68, 54, 43, 33, 26, 20, 17, 16,
];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_32: [u16; 32] = [
    255, 240, 225, 210, 196, 182, 169, 157, 145, 133, 122, 111, 101, 92, 83, 74,
    66, 59, 52, 45, 39, 34, 29, 25, 21, 17, 14, 12, 10, 9, 8, 8,
];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_64: [u16; 64] = [
    255, 248, 240, 233, 225, 218, 210, 203, 196, 189, 182, 176, 169, 163, 156,
    150, 144, 138, 133, 127, 121, 116, 111, 106, 101, 96, 91, 86, 82, 77, 73, 69,
    65, 61, 57, 54, 50, 47, 44, 41, 38, 35, 32, 29, 27, 25, 22, 20, 18, 16, 15,
    13, 12, 10, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4,
];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_8_X4: [[u16; 4]; 2] = [
    [255, 197, 146, 105],
    [73, 50, 37, 32],
];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_16_X4: [[u16; 4]; 4] = [
    [255, 225, 196, 170],
    [145, 123, 102, 84],
    [68, 54, 43, 33],
    [26, 20, 17, 16],
];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_32_X4: [[u16; 4]; 8] = [
    [255, 240, 225, 210],
    [196, 182, 169, 157],
    [145, 133, 122, 111],
    [101, 92, 83, 74],
    [66, 59, 52, 45],
    [39, 34, 29, 25],
    [21, 17, 14, 12],
    [10, 9, 8, 8],
];

#[rustfmt::skip]
const SMOOTH_WEIGHTS_64_X4: [[u16; 4]; 16] = [
    [255, 248, 240, 233],
    [225, 218, 210, 203],
    [196, 189, 182, 176],
    [169, 163, 156, 150],
    [144, 138, 133, 127],
    [121, 116, 111, 106],
    [101, 96, 91, 86],
    [82, 77, 73, 69],
    [65, 61, 57, 54],
    [50, 47, 44, 41],
    [38, 35, 32, 29],
    [27, 25, 22, 20],
    [18, 16, 15, 13],
    [12, 10, 9, 8],
    [7, 6, 6, 5],
    [5, 4, 4, 4],
];

#[inline]
#[target_feature(enable = "neon")]
fn load_u16x4_arr(a: &[u16; 4]) -> uint16x4_t {
    ld_u16x4(a)
}

#[inline]
#[target_feature(enable = "neon")]
fn load_u16x8_arr(a: &[u16; 8]) -> uint16x8_t {
    crate::simd::aom_dsp__arm__mem_neon::ld_u16x8(a)
}

#[inline]
#[target_feature(enable = "neon")]
fn load_s16x4_arr(a: &[i16; 4]) -> int16x4_t {
    crate::simd::aom_dsp__arm__mem_neon::load_s16x4(a)
}

#[inline]
#[target_feature(enable = "neon")]
fn load_s16x8_arr(a: &[i16; 8]) -> int16x8_t {
    crate::simd::aom_dsp__arm__mem_neon::load_s16x8(a)
}

// -----------------------------------------------------------------------------
// DC

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_store_x4_plane<const H: usize>(
    dst: &mut Plane2DMut<'_, MaybeUninit<u16>>,
    dc: uint16x4_t,
) {
    expect_dims_mut(dst, 4, H);
    for y in 0..H {
        st_u16x4_uninit(row_mut_arr(dst, y), dc);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_store_x8_plane<const W: usize, const H: usize>(
    dst: &mut Plane2DMut<'_, MaybeUninit<u16>>,
    dc: uint16x8_t,
) {
    expect_dims_mut(dst, W, H);
    for y in 0..H {
        for c in row_mut_arr::<_, W>(dst, y).as_chunks_mut::<8>().0 {
            st_u16x8_uninit(c, dc);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn horizontal_add_and_broadcast_long_u16x8(a: uint16x8_t) -> uint32x4_t {
    // Need to assume input is up to 16 bits wide from dc 64x64 partial sum, so
    // promote first.
    let b = vpaddlq_u16(a);
    let c = vpaddq_u32(b, b);
    vpaddq_u32(c, c)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_partial_sum_16(a: [uint16x8_t; 2]) -> uint16x8_t {
    vaddq_u16(a[0], a[1]) // up to 13 bits
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_partial_sum_32(a: [uint16x8_t; 4]) -> uint16x8_t {
    let b0 = vaddq_u16(a[0], a[1]); // up to 13 bits
    let b1 = vaddq_u16(a[2], a[3]);
    vaddq_u16(b0, b1) // up to 14 bits
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_partial_sum_64(a: [uint16x8_t; 8]) -> uint16x8_t {
    let b0 = vaddq_u16(a[0], a[1]); // up to 13 bits
    let b1 = vaddq_u16(a[2], a[3]);
    let b2 = vaddq_u16(a[4], a[5]);
    let b3 = vaddq_u16(a[6], a[7]);
    let c0 = vaddq_u16(b0, b1); // up to 14 bits
    let c1 = vaddq_u16(b2, b3);
    vaddq_u16(c0, c1) // up to 15 bits
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_4x4(a: uint16x4_t, l: uint16x4_t) -> uint16x4_t {
    let mut sum = vpadd_u16(a, l); // up to 13 bits
    sum = vpadd_u16(sum, sum); // up to 14 bits
    sum = vpadd_u16(sum, sum);
    vrshr_n_u16::<3>(sum)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_square<const SHIFT: i32>(a: uint16x8_t, l: uint16x8_t) -> uint16x8_t {
    let sum = horizontal_add_and_broadcast_long_u16x8(vaddq_u16(a, l));
    let dc0 = vrshrn_n_u32::<SHIFT>(sum);
    vdupq_lane_u16::<0>(dc0)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_from_sum_x4<const SHIFT: i32>(sum: uint32x4_t) -> uint16x4_t {
    vdup_lane_u16::<0>(vrshrn_n_u32::<SHIFT>(sum))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_from_sum_x8<const SHIFT: i32>(sum: uint32x4_t) -> uint16x8_t {
    vdupq_lane_u16::<0>(vrshrn_n_u32::<SHIFT>(sum))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_sum_4_vec(a: uint16x4_t) -> uint32x4_t {
    let b = vpadd_u16(a, a); // up to 13 bits
    vcombine_u32(vpaddl_u16(b), vdup_n_u32(0))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_partial_sum_dispatch<const N: usize>(
    mut load_4: impl FnMut() -> uint16x4_t,
    mut load_8: impl FnMut(usize) -> uint16x8_t,
) -> uint16x8_t {
    match N {
        4 => vcombine_u16(load_4(), vdup_n_u16(0)),
        8 => load_8(0),
        16 => highbd_dc_partial_sum_16([load_8(0), load_8(8)]),
        32 => highbd_dc_partial_sum_32([load_8(0), load_8(8), load_8(16), load_8(24)]),
        _ => highbd_dc_partial_sum_64(core::array::from_fn(|i| load_8(i * 8))),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_load_partial_sum_slice<const N: usize>(s: &[u16]) -> uint16x8_t {
    highbd_dc_partial_sum_dispatch::<N>(|| ld_u16x4_at(s, 0), |i| ld_u16x8_at(s, i))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_sum_dispatch<const N: usize>(
    mut load_4: impl FnMut() -> uint16x4_t,
    load_8: impl FnMut(usize) -> uint16x8_t,
) -> uint32x4_t {
    if N == 4 {
        highbd_dc_sum_4_vec(load_4())
    } else {
        horizontal_add_and_broadcast_long_u16x8(highbd_dc_partial_sum_dispatch::<N>(load_4, load_8))
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_load_sum_slice<const N: usize>(s: &[u16]) -> uint32x4_t {
    highbd_dc_sum_dispatch::<N>(|| ld_u16x4_at(s, 0), |i| ld_u16x8_at(s, i))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_square_plane<const N: usize, const SHIFT: i32>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16],
    left: &[u16],
) {
    if N == 4 {
        highbd_dc_store_x4_plane::<4>(&mut dst, highbd_dc_4x4(ld_u16x4_at(above, 0), ld_u16x4_at(left, 0)));
    } else {
        let dc = highbd_dc_square::<SHIFT>(
            highbd_dc_load_partial_sum_slice::<N>(above),
            highbd_dc_load_partial_sum_slice::<N>(left),
        );
        highbd_dc_store_x8_plane::<N, N>(&mut dst, dc);
    }
}

// #define HIGHBD_DC_PREDICTOR(w, h, shift)
macro_rules! highbd_dc_predictor {
    ($name:ident, $n:literal, $shift:literal) => {
        // SAFETY: `above` and `left` must be readable for `$n` `u16`s, and
        // `dst` must be writable for `$n` rows of `$n` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            highbd_dc_square_plane::<$n, $shift>(Plane2DMut::from_raw(dst.cast(), stride, $n, $n), core::slice::from_raw_parts(above, $n), core::slice::from_raw_parts(left, $n));
        }
    };
}

highbd_dc_predictor!(aom_highbd_dc_predictor_4x4_neon, 4, 3);

highbd_dc_predictor!(aom_highbd_dc_predictor_8x8_neon, 8, 4);
highbd_dc_predictor!(aom_highbd_dc_predictor_16x16_neon, 16, 5);
highbd_dc_predictor!(aom_highbd_dc_predictor_32x32_neon, 32, 6);
highbd_dc_predictor!(aom_highbd_dc_predictor_64x64_neon, 64, 7);

#[inline(always)]
fn divide_using_multiply_shift(num: i32, shift1: i32, multiplier: i32, shift2: i32) -> i32 {
    let interm = num >> shift1;
    interm.wrapping_mul(multiplier) >> shift2
}

const HIGHBD_DC_MULTIPLIER_1X2: u32 = 0xAAAB;
const HIGHBD_DC_MULTIPLIER_1X4: u32 = 0x6667;
const HIGHBD_DC_SHIFT2: i32 = 17;

#[inline(always)]
fn highbd_dc_predictor_rect(bw: i32, bh: i32, sum: i32, shift1: i32, multiplier: u32) -> i32 {
    divide_using_multiply_shift(sum + ((bw + bh) >> 1), shift1, multiplier as i32, HIGHBD_DC_SHIFT2)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_rect_x4(
    sum_above: uint16x8_t,
    sum_left: uint16x8_t,
    w: i32,
    h: i32,
    shift: i32,
    mult: u32,
) -> uint16x4_t {
    let sum = vaddlvq_u16(vaddq_u16(sum_left, sum_above)) as i32;
    vdup_n_u16(highbd_dc_predictor_rect(w, h, sum, shift, mult) as u16)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_rect_x8(
    sum_above: uint16x8_t,
    sum_left: uint16x8_t,
    w: i32,
    h: i32,
    shift: i32,
    mult: u32,
) -> uint16x8_t {
    let sum = vaddlvq_u16(vaddq_u16(sum_left, sum_above)) as i32;
    vdupq_n_u16(highbd_dc_predictor_rect(w, h, sum, shift, mult) as u16)
}

// #define HIGHBD_DC_PREDICTOR_RECT(w, h, q, shift, mult)
#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_rect_plane<const W: usize, const H: usize, const SHIFT: i32, const MULT: u32>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16],
    left: &[u16],
) {
    let a = highbd_dc_load_partial_sum_slice::<W>(above);
    let l = highbd_dc_load_partial_sum_slice::<H>(left);
    if W == 4 {
        highbd_dc_store_x4_plane::<H>(&mut dst, highbd_dc_rect_x4(a, l, 4, H as i32, SHIFT, MULT));
    } else {
        highbd_dc_store_x8_plane::<W, H>(&mut dst, highbd_dc_rect_x8(a, l, W as i32, H as i32, SHIFT, MULT));
    }
}

macro_rules! highbd_dc_predictor_rect {
    ($name:ident, $w:literal, $h:literal, $shift:literal, $mult:ident) => {
        // SAFETY: `above` must be readable for `$w` `u16`s, `left` for `$h`
        // `u16`s, and `dst` writable for `$h` rows of `$w` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            highbd_dc_rect_plane::<$w, $h, $shift, $mult>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(above, $w), core::slice::from_raw_parts(left, $h));
        }
    };
}

highbd_dc_predictor_rect!(aom_highbd_dc_predictor_4x8_neon, 4, 8, 2, HIGHBD_DC_MULTIPLIER_1X2);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_4x16_neon, 4, 16, 2, HIGHBD_DC_MULTIPLIER_1X4);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_8x4_neon, 8, 4, 2, HIGHBD_DC_MULTIPLIER_1X2);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_8x16_neon, 8, 16, 3, HIGHBD_DC_MULTIPLIER_1X2);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_8x32_neon, 8, 32, 3, HIGHBD_DC_MULTIPLIER_1X4);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_16x4_neon, 16, 4, 2, HIGHBD_DC_MULTIPLIER_1X4);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_16x8_neon, 16, 8, 3, HIGHBD_DC_MULTIPLIER_1X2);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_16x32_neon, 16, 32, 4, HIGHBD_DC_MULTIPLIER_1X2);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_16x64_neon, 16, 64, 4, HIGHBD_DC_MULTIPLIER_1X4);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_32x8_neon, 32, 8, 3, HIGHBD_DC_MULTIPLIER_1X4);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_32x16_neon, 32, 16, 4, HIGHBD_DC_MULTIPLIER_1X2);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_32x64_neon, 32, 64, 5, HIGHBD_DC_MULTIPLIER_1X2);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_64x16_neon, 64, 16, 4, HIGHBD_DC_MULTIPLIER_1X4);
highbd_dc_predictor_rect!(aom_highbd_dc_predictor_64x32_neon, 64, 32, 5, HIGHBD_DC_MULTIPLIER_1X2);

// -----------------------------------------------------------------------------
// DC_128

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_128_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    bd: i32,
) {
    let val = (0x80 << (bd - 8)) as u16;
    if W == 4 {
        highbd_dc_store_x4_plane::<H>(&mut dst, vdup_n_u16(val));
    } else {
        highbd_dc_store_x8_plane::<W, H>(&mut dst, vdupq_n_u16(val));
    }
}

// #define HIGHBD_DC_PREDICTOR_128(w, h, q)
macro_rules! highbd_dc_predictor_128 {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: `dst` must be writable for `$h` rows of `$w` `u16`s separated by `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, _above: *const u16, _left: *const u16, bd: i32,
        ) {
            highbd_dc_128_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), bd);
        }
    };
}

highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_4x4_neon, 4, 4);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_4x8_neon, 4, 8);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_4x16_neon, 4, 16);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_8x4_neon, 8, 4);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_8x8_neon, 8, 8);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_8x16_neon, 8, 16);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_8x32_neon, 8, 32);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_16x4_neon, 16, 4);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_16x8_neon, 16, 8);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_16x16_neon, 16, 16);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_16x32_neon, 16, 32);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_16x64_neon, 16, 64);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_32x8_neon, 32, 8);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_32x16_neon, 32, 16);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_32x32_neon, 32, 32);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_32x64_neon, 32, 64);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_64x16_neon, 64, 16);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_64x32_neon, 64, 32);
highbd_dc_predictor_128!(aom_highbd_dc_128_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// DC_LEFT

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_single_plane<const W: usize, const H: usize, const N: usize, const SHIFT: i32>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    edge: &[u16],
) {
    let sum = highbd_dc_load_sum_slice::<N>(edge);
    if W == 4 {
        highbd_dc_store_x4_plane::<H>(&mut dst, highbd_dc_from_sum_x4::<SHIFT>(sum));
    } else {
        highbd_dc_store_x8_plane::<W, H>(&mut dst, highbd_dc_from_sum_x8::<SHIFT>(sum));
    }
}

// #define DC_PREDICTOR_LEFT(w, h, shift, q)
macro_rules! dc_predictor_left {
    ($name:ident, $w:literal, $h:literal, $shift:literal) => {
        // SAFETY: `left` must be readable for `$h` `u16`s, and `dst` writable
        // for `$h` rows of `$w` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, _above: *const u16, left: *const u16, _bd: i32,
        ) {
            highbd_dc_single_plane::<$w, $h, $h, $shift>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(left, $h));
        }
    };
}

dc_predictor_left!(aom_highbd_dc_left_predictor_4x4_neon, 4, 4, 2);
dc_predictor_left!(aom_highbd_dc_left_predictor_4x8_neon, 4, 8, 3);
dc_predictor_left!(aom_highbd_dc_left_predictor_4x16_neon, 4, 16, 4);
dc_predictor_left!(aom_highbd_dc_left_predictor_8x4_neon, 8, 4, 2);
dc_predictor_left!(aom_highbd_dc_left_predictor_8x8_neon, 8, 8, 3);
dc_predictor_left!(aom_highbd_dc_left_predictor_8x16_neon, 8, 16, 4);
dc_predictor_left!(aom_highbd_dc_left_predictor_8x32_neon, 8, 32, 5);
dc_predictor_left!(aom_highbd_dc_left_predictor_16x4_neon, 16, 4, 2);
dc_predictor_left!(aom_highbd_dc_left_predictor_16x8_neon, 16, 8, 3);
dc_predictor_left!(aom_highbd_dc_left_predictor_16x16_neon, 16, 16, 4);
dc_predictor_left!(aom_highbd_dc_left_predictor_16x32_neon, 16, 32, 5);
dc_predictor_left!(aom_highbd_dc_left_predictor_16x64_neon, 16, 64, 6);
dc_predictor_left!(aom_highbd_dc_left_predictor_32x8_neon, 32, 8, 3);
dc_predictor_left!(aom_highbd_dc_left_predictor_32x16_neon, 32, 16, 4);
dc_predictor_left!(aom_highbd_dc_left_predictor_32x32_neon, 32, 32, 5);
dc_predictor_left!(aom_highbd_dc_left_predictor_32x64_neon, 32, 64, 6);
dc_predictor_left!(aom_highbd_dc_left_predictor_64x16_neon, 64, 16, 4);
dc_predictor_left!(aom_highbd_dc_left_predictor_64x32_neon, 64, 32, 5);
dc_predictor_left!(aom_highbd_dc_left_predictor_64x64_neon, 64, 64, 6);

// -----------------------------------------------------------------------------
// DC_TOP

// #define DC_PREDICTOR_TOP(w, h, shift, q)
macro_rules! dc_predictor_top {
    ($name:ident, $w:literal, $h:literal, $shift:literal) => {
        // SAFETY: `above` must be readable for `$w` `u16`s, and `dst` writable
        // for `$h` rows of `$w` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, above: *const u16, _left: *const u16, _bd: i32,
        ) {
            highbd_dc_single_plane::<$w, $h, $w, $shift>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(above, $w));
        }
    };
}

dc_predictor_top!(aom_highbd_dc_top_predictor_4x4_neon, 4, 4, 2);
dc_predictor_top!(aom_highbd_dc_top_predictor_4x8_neon, 4, 8, 2);
dc_predictor_top!(aom_highbd_dc_top_predictor_4x16_neon, 4, 16, 2);
dc_predictor_top!(aom_highbd_dc_top_predictor_8x4_neon, 8, 4, 3);
dc_predictor_top!(aom_highbd_dc_top_predictor_8x8_neon, 8, 8, 3);
dc_predictor_top!(aom_highbd_dc_top_predictor_8x16_neon, 8, 16, 3);
dc_predictor_top!(aom_highbd_dc_top_predictor_8x32_neon, 8, 32, 3);
dc_predictor_top!(aom_highbd_dc_top_predictor_16x4_neon, 16, 4, 4);
dc_predictor_top!(aom_highbd_dc_top_predictor_16x8_neon, 16, 8, 4);
dc_predictor_top!(aom_highbd_dc_top_predictor_16x16_neon, 16, 16, 4);
dc_predictor_top!(aom_highbd_dc_top_predictor_16x32_neon, 16, 32, 4);
dc_predictor_top!(aom_highbd_dc_top_predictor_16x64_neon, 16, 64, 4);
dc_predictor_top!(aom_highbd_dc_top_predictor_32x8_neon, 32, 8, 5);
dc_predictor_top!(aom_highbd_dc_top_predictor_32x16_neon, 32, 16, 5);
dc_predictor_top!(aom_highbd_dc_top_predictor_32x32_neon, 32, 32, 5);
dc_predictor_top!(aom_highbd_dc_top_predictor_32x64_neon, 32, 64, 5);
dc_predictor_top!(aom_highbd_dc_top_predictor_64x16_neon, 64, 16, 6);
dc_predictor_top!(aom_highbd_dc_top_predictor_64x32_neon, 64, 32, 6);
dc_predictor_top!(aom_highbd_dc_top_predictor_64x64_neon, 64, 64, 6);

// -----------------------------------------------------------------------------
// V_PRED

#[inline]
#[target_feature(enable = "neon")]
fn highbd_v_plane<const W: usize, const N: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16],
) {
    if W == 4 {
        let row = ld_u16x4_at(above, 0);
        for y in 0..H {
            st_u16x4_uninit(row_mut_arr(&mut dst, y), row);
        }
    } else {
        let row: [uint16x8_t; N] = core::array::from_fn(|i| ld_u16x8_at(above, i * 8));
        for y in 0..H {
            // Indexed, so that the unrolled loop keeps `row` in registers.
            let dst_row = row_mut_arr::<_, W>(&mut dst, y).as_chunks_mut::<8>().0;
            for i in 0..N {
                st_u16x8_uninit(&mut dst_row[i], row[i]);
            }
        }
    }
}

macro_rules! highbd_v_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: `above` must be readable for `$w` `u16`s, and `dst`
        // writable for `$h` rows of `$w` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            _left: *const u16,
            _bd: i32,
        ) {
            highbd_v_plane::<$w, { ($w + 7) / 8 }, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(above, $w));
        }
    };
}

highbd_v_nxm!(aom_highbd_v_predictor_4x4_neon, 4, 4);
highbd_v_nxm!(aom_highbd_v_predictor_4x8_neon, 4, 8);
highbd_v_nxm!(aom_highbd_v_predictor_4x16_neon, 4, 16);
highbd_v_nxm!(aom_highbd_v_predictor_8x4_neon, 8, 4);
highbd_v_nxm!(aom_highbd_v_predictor_8x8_neon, 8, 8);
highbd_v_nxm!(aom_highbd_v_predictor_8x16_neon, 8, 16);
highbd_v_nxm!(aom_highbd_v_predictor_8x32_neon, 8, 32);
highbd_v_nxm!(aom_highbd_v_predictor_16x4_neon, 16, 4);
highbd_v_nxm!(aom_highbd_v_predictor_16x8_neon, 16, 8);
highbd_v_nxm!(aom_highbd_v_predictor_16x16_neon, 16, 16);
highbd_v_nxm!(aom_highbd_v_predictor_16x32_neon, 16, 32);
highbd_v_nxm!(aom_highbd_v_predictor_16x64_neon, 16, 64);
highbd_v_nxm!(aom_highbd_v_predictor_32x8_neon, 32, 8);
highbd_v_nxm!(aom_highbd_v_predictor_32x16_neon, 32, 16);
highbd_v_nxm!(aom_highbd_v_predictor_32x32_neon, 32, 32);
highbd_v_nxm!(aom_highbd_v_predictor_32x64_neon, 32, 64);
highbd_v_nxm!(aom_highbd_v_predictor_64x16_neon, 64, 16);
highbd_v_nxm!(aom_highbd_v_predictor_64x32_neon, 64, 32);
highbd_v_nxm!(aom_highbd_v_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// H_PRED

#[inline]
#[target_feature(enable = "neon")]
fn highbd_h_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    left: &[u16],
) {
    let left_arr: &[u16; H] = array_ref(left, 0);
    // Four rows per step, as no AV1 block is less than four rows high.
    const { assert!(H % 4 == 0) };
    for (i, l) in left_arr.as_chunks::<4>().0.iter().enumerate() {
        let l = ld_u16x4(l);
        let rows = [
            vdupq_lane_u16::<0>(l),
            vdupq_lane_u16::<1>(l),
            vdupq_lane_u16::<2>(l),
            vdupq_lane_u16::<3>(l),
        ];
        for k in 0..4 {
            let row = row_mut_arr::<_, W>(&mut dst, 4 * i + k);
            if W == 4 {
                st_u16x4_uninit(array_mut(row, 0), vget_low_u16(rows[k]));
            } else {
                for c in row.as_chunks_mut::<8>().0 {
                    st_u16x8_uninit(c, rows[k]);
                }
            }
        }
    }
}

macro_rules! highbd_h_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: `left` must be readable for `$h` `u16`s, and `dst` writable
        // for `$h` rows of `$w` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            _above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            highbd_h_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(left, $h));
        }
    };
}

highbd_h_nxm!(aom_highbd_h_predictor_4x4_neon, 4, 4);
highbd_h_nxm!(aom_highbd_h_predictor_4x8_neon, 4, 8);
highbd_h_nxm!(aom_highbd_h_predictor_4x16_neon, 4, 16);
highbd_h_nxm!(aom_highbd_h_predictor_8x4_neon, 8, 4);
highbd_h_nxm!(aom_highbd_h_predictor_8x8_neon, 8, 8);
highbd_h_nxm!(aom_highbd_h_predictor_8x16_neon, 8, 16);
highbd_h_nxm!(aom_highbd_h_predictor_8x32_neon, 8, 32);
highbd_h_nxm!(aom_highbd_h_predictor_16x4_neon, 16, 4);
highbd_h_nxm!(aom_highbd_h_predictor_16x8_neon, 16, 8);
highbd_h_nxm!(aom_highbd_h_predictor_16x16_neon, 16, 16);
highbd_h_nxm!(aom_highbd_h_predictor_16x32_neon, 16, 32);
highbd_h_nxm!(aom_highbd_h_predictor_16x64_neon, 16, 64);
highbd_h_nxm!(aom_highbd_h_predictor_32x8_neon, 32, 8);
highbd_h_nxm!(aom_highbd_h_predictor_32x16_neon, 32, 16);
highbd_h_nxm!(aom_highbd_h_predictor_32x32_neon, 32, 32);
highbd_h_nxm!(aom_highbd_h_predictor_32x64_neon, 32, 64);
highbd_h_nxm!(aom_highbd_h_predictor_64x16_neon, 64, 16);
highbd_h_nxm!(aom_highbd_h_predictor_64x32_neon, 64, 32);
highbd_h_nxm!(aom_highbd_h_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// PAETH

// Select the closest values and collect them.
#[inline]
#[target_feature(enable = "neon")]
fn select_paeth(
    top: uint16x8_t,
    left: uint16x8_t,
    top_left: uint16x8_t,
    left_le_top: uint16x8_t,
    left_le_top_left: uint16x8_t,
    top_le_top_left: uint16x8_t,
) -> uint16x8_t {
    let left_mask = vandq_u16(left_le_top, left_le_top_left);
    let result = vbslq_u16(left_mask, left, top);
    let left_or_top_mask = vorrq_u16(left_mask, top_le_top_left);
    vbslq_u16(left_or_top_mask, result, top_left)
}

#[inline]
#[target_feature(enable = "neon")]
fn paeth_vec(
    top: uint16x8_t,
    left: uint16x8_t,
    top_left: uint16x8_t,
    top_left_x2: uint16x8_t,
    top_dist: uint16x8_t,
) -> uint16x8_t {
    let left_dist = vabdq_u16(top, top_left);
    let top_left_dist = vabdq_u16(vaddq_u16(top, left), top_left_x2);
    let left_le_top = vcleq_u16(left_dist, top_dist);
    let left_le_top_left = vcleq_u16(left_dist, top_left_dist);
    let top_le_top_left = vcleq_u16(top_dist, top_left_dist);
    select_paeth(top, left, top_left, left_le_top, left_le_top_left, top_le_top_left)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_paeth_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    top_left_val: u16,
    above: &[u16; W],
    left_column: &[u16; H],
) {
    let top_left = vdupq_n_u16(top_left_val);
    let top_left_x2 = vdupq_n_u16((top_left_val as i32 + top_left_val as i32) as u16);
    if W == 4 {
        let top = vcombine_u16(ld_u16x4_at(above, 0), vdup_n_u16(0));
        for y in 0..H {
            let left = vdupq_n_u16(left_column[y]);
            let top_dist = vabdq_u16(left, top_left);
            let result = paeth_vec(top, left, top_left, top_left_x2, top_dist);
            st_u16x4_uninit(row_mut_arr(&mut dst, y), vget_low_u16(result));
        }
    } else {
        for y in 0..H {
            let left = vdupq_n_u16(left_column[y]);
            let top_dist = vabdq_u16(left, top_left);
            let row = row_mut_arr::<_, W>(&mut dst, y);
            for (ac, dc) in above.as_chunks::<8>().0.iter().zip(row.as_chunks_mut::<8>().0.iter_mut()) {
                let result = paeth_vec(load_u16x8_arr(ac), left, top_left, top_left_x2, top_dist);
                st_u16x8_uninit(dc, result);
            }
        }
    }
}

macro_rules! highbd_paeth_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: `above` must be readable at `-1..$w`, `left` readable for `$h`
        // `u16`s, `dst` writable for `$h` rows of `$w` `u16`s at `stride`, and
        // `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            highbd_paeth_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), *above.offset(-1), &*above.cast(), &*left.cast());
        }
    };
}

macro_rules! highbd_paeth_4or8_nxm {
    ($name:ident, highbd_paeth_4_x_h_neon, $h:literal) => { highbd_paeth_nxm!($name, 4, $h); };
    ($name:ident, highbd_paeth_8_x_h_neon, $h:literal) => { highbd_paeth_nxm!($name, 8, $h); };
}

macro_rules! highbd_paeth_wide_nxm {
    ($name:ident, 2, $h:literal) => { highbd_paeth_nxm!($name, 16, $h); };
    ($name:ident, 4, $h:literal) => { highbd_paeth_nxm!($name, 32, $h); };
    ($name:ident, 8, $h:literal) => { highbd_paeth_nxm!($name, 64, $h); };
}

highbd_paeth_4or8_nxm!(aom_highbd_paeth_predictor_4x4_neon, highbd_paeth_4_x_h_neon, 4);
highbd_paeth_4or8_nxm!(aom_highbd_paeth_predictor_4x8_neon, highbd_paeth_4_x_h_neon, 8);
highbd_paeth_4or8_nxm!(aom_highbd_paeth_predictor_4x16_neon, highbd_paeth_4_x_h_neon, 16);
highbd_paeth_4or8_nxm!(aom_highbd_paeth_predictor_8x4_neon, highbd_paeth_8_x_h_neon, 4);
highbd_paeth_4or8_nxm!(aom_highbd_paeth_predictor_8x8_neon, highbd_paeth_8_x_h_neon, 8);
highbd_paeth_4or8_nxm!(aom_highbd_paeth_predictor_8x16_neon, highbd_paeth_8_x_h_neon, 16);
highbd_paeth_4or8_nxm!(aom_highbd_paeth_predictor_8x32_neon, highbd_paeth_8_x_h_neon, 32);

highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_16x4_neon, 2, 4);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_16x8_neon, 2, 8);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_16x16_neon, 2, 16);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_16x32_neon, 2, 32);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_16x64_neon, 2, 64);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_32x8_neon, 4, 8);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_32x16_neon, 4, 16);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_32x32_neon, 4, 32);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_32x64_neon, 4, 64);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_64x16_neon, 8, 16);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_64x32_neon, 8, 32);
highbd_paeth_wide_nxm!(aom_highbd_paeth_predictor_64x64_neon, 8, 64);

// -----------------------------------------------------------------------------
// SMOOTH

// 256 - v = vneg_s8(v)
#[inline]
#[target_feature(enable = "neon")]
fn negate_s8(v: uint16x4_t) -> uint16x4_t {
    vreinterpret_u16_s8(vneg_s8(vreinterpret_s8_u16(v)))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_calculate_pred8_vecs(
    weighted_corners_low: uint32x4_t,
    weighted_corners_high: uint32x4_t,
    top_vals: uint16x4x2_t,
    weights_x: uint16x4x2_t,
    left_y: u16,
    weight_y: u16,
) -> (uint16x4_t, uint16x4_t) {
    let weighted_top_low = vmlal_n_u16(weighted_corners_low, top_vals.0, weight_y);
    let weighted_edges_low = vmlal_n_u16(weighted_top_low, weights_x.0, left_y);
    let pred_low = vrshrn_n_u32::<{ SMOOTH_WEIGHT_LOG2_SCALE + 1 }>(weighted_edges_low);

    let weighted_top_high = vmlal_n_u16(weighted_corners_high, top_vals.1, weight_y);
    let weighted_edges_high = vmlal_n_u16(weighted_top_high, weights_x.1, left_y);
    let pred_high = vrshrn_n_u32::<{ SMOOTH_WEIGHT_LOG2_SCALE + 1 }>(weighted_edges_high);

    (pred_low, pred_high)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_4xh_core<const H: usize>(
    top_v: uint16x4_t,
    top_right: u16,
    left_column: &[u16; H],
    weights_y: &[u16; H],
    mut store_row: impl FnMut(usize, uint16x4_t),
) {
    let bottom_left_v = vdup_n_u16(left_column[H - 1]);
    let weights_x_v = load_u16x4_arr(&SMOOTH_WEIGHTS_4);
    let scaled_weights_x = negate_s8(weights_x_v);
    let weighted_tr = vmull_n_u16(scaled_weights_x, top_right);

    for y in 0..H {
        let wy = weights_y[y];
        let weighted_top = vmlal_n_u16(weighted_tr, top_v, wy);
        let weighted_left = vmlal_n_u16(weighted_top, weights_x_v, left_column[y]);
        let weighted_bl = vmlal_n_u16(weighted_left, bottom_left_v, (256 - wy as i32) as u16);

        let pred = vrshrn_n_u32::<{ SMOOTH_WEIGHT_LOG2_SCALE + 1 }>(weighted_bl);
        store_row(y, pred);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_8xh_core<const H: usize>(
    top_vals: uint16x4x2_t,
    top_right: u16,
    left_column: &[u16; H],
    weights_y: &[u16; H],
    mut store_row: impl FnMut(usize, uint16x4_t, uint16x4_t),
) {
    let bottom_left_v = vdup_n_u16(left_column[H - 1]);
    let weights_x = uint16x4x2_t(
        load_u16x4_arr(&SMOOTH_WEIGHTS_8_X4[0]),
        load_u16x4_arr(&SMOOTH_WEIGHTS_8_X4[1]),
    );
    let weighted_tr_low = vmull_n_u16(negate_s8(weights_x.0), top_right);
    let weighted_tr_high = vmull_n_u16(negate_s8(weights_x.1), top_right);

    for y in 0..H {
        let wy = weights_y[y];
        let weighted_bl = vmull_n_u16(bottom_left_v, (256 - wy as i32) as u16);
        let weighted_corners_low = vaddq_u32(weighted_bl, weighted_tr_low);
        let weighted_corners_high = vaddq_u32(weighted_bl, weighted_tr_high);
        let (pred_low, pred_high) = highbd_calculate_pred8_vecs(
            weighted_corners_low,
            weighted_corners_high,
            top_vals,
            weights_x,
            left_column[y],
            wy,
        );
        store_row(y, pred_low, pred_high);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_wide_core<const N: usize, const W_QUADS: usize, const H: usize>(
    top_right: u16,
    left_column: &[u16; H],
    weights_x_tbl: &[[u16; 4]; W_QUADS],
    weights_y: &[u16; H],
    mut load_top: impl FnMut(usize) -> uint16x4x2_t,
    mut store_chunk: impl FnMut(usize, usize, uint16x4_t, uint16x4_t),
) {
    let weighted_tr_low: [uint32x4_t; N] = core::array::from_fn(|i| {
        vmull_n_u16(negate_s8(load_u16x4_arr(&weights_x_tbl[i * 2])), top_right)
    });
    let weighted_tr_high: [uint32x4_t; N] = core::array::from_fn(|i| {
        vmull_n_u16(negate_s8(load_u16x4_arr(&weights_x_tbl[i * 2 + 1])), top_right)
    });

    let bottom_left_v = vdup_n_u16(left_column[H - 1]);
    for y in 0..H {
        let wy = weights_y[y];
        let ly = left_column[y];
        let weighted_bl = vmull_n_u16(bottom_left_v, (256 - wy as i32) as u16);
        for i in 0..N {
            let top_vals = load_top(i * 8);
            let weighted_corners_low = vaddq_u32(weighted_bl, weighted_tr_low[i]);
            let weighted_corners_high = vaddq_u32(weighted_bl, weighted_tr_high[i]);
            let weights_x = uint16x4x2_t(
                load_u16x4_arr(&weights_x_tbl[i * 2]),
                load_u16x4_arr(&weights_x_tbl[i * 2 + 1]),
            );
            let (pred_low, pred_high) = highbd_calculate_pred8_vecs(
                weighted_corners_low,
                weighted_corners_high,
                top_vals,
                weights_x,
                ly,
                wy,
            );
            store_chunk(y, i * 8, pred_low, pred_high);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_v_4xh_core<const H: usize>(
    top_v: uint16x4_t,
    bottom_left: u16,
    weights_y: &[u16; H],
    mut store_row: impl FnMut(usize, uint16x4_t),
) {
    let bottom_left_v = vdup_n_u16(bottom_left);
    for (y, &wy) in weights_y.iter().enumerate() {
        let weighted_bl = vmull_n_u16(bottom_left_v, (256 - wy as i32) as u16);
        let weighted_top = vmlal_n_u16(weighted_bl, top_v, wy);
        store_row(y, vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_top));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_v_8xh_core<const H: usize>(
    top_low: uint16x4_t,
    top_high: uint16x4_t,
    bottom_left: u16,
    weights_y: &[u16; H],
    mut store_row: impl FnMut(usize, uint16x4_t, uint16x4_t),
) {
    let bottom_left_v = vdup_n_u16(bottom_left);
    for (y, &wy) in weights_y.iter().enumerate() {
        let weighted_bl = vmull_n_u16(bottom_left_v, (256 - wy as i32) as u16);
        let weighted_top_low = vmlal_n_u16(weighted_bl, top_low, wy);
        let weighted_top_high = vmlal_n_u16(weighted_bl, top_high, wy);
        store_row(
            y,
            vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_top_low),
            vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_top_high),
        );
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_v_wide_core<const N: usize, const H: usize>(
    top_vals: [uint16x4x2_t; N],
    bottom_left: u16,
    weights_y: &[u16; H],
    mut store_chunk: impl FnMut(usize, usize, uint16x4_t, uint16x4_t),
) {
    let bottom_left_v = vdup_n_u16(bottom_left);
    for (y, &wy) in weights_y.iter().enumerate() {
        let weighted_bl = vmull_n_u16(bottom_left_v, (256 - wy as i32) as u16);
        for (i, &tv) in top_vals.iter().enumerate() {
            let weighted_top_low = vmlal_n_u16(weighted_bl, tv.0, wy);
            let weighted_top_high = vmlal_n_u16(weighted_bl, tv.1, wy);
            store_chunk(
                y,
                i * 8,
                vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_top_low),
                vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_top_high),
            );
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_h_4xh_core<const H: usize>(
    top_right: u16,
    left_column: &[u16; H],
    mut store_row: impl FnMut(usize, uint16x4_t),
) {
    let weights_x = load_u16x4_arr(&SMOOTH_WEIGHTS_4);
    let weighted_tr = vmull_n_u16(negate_s8(weights_x), top_right);
    for (y, &ly) in left_column.iter().enumerate() {
        let weighted_left = vmlal_n_u16(weighted_tr, weights_x, ly);
        store_row(y, vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_h_8xh_core<const H: usize>(
    top_right: u16,
    left_column: &[u16; H],
    mut store_row: impl FnMut(usize, uint16x4_t, uint16x4_t),
) {
    let weights_x = uint16x4x2_t(
        load_u16x4_arr(&SMOOTH_WEIGHTS_8_X4[0]),
        load_u16x4_arr(&SMOOTH_WEIGHTS_8_X4[1]),
    );
    let weighted_tr_low = vmull_n_u16(negate_s8(weights_x.0), top_right);
    let weighted_tr_high = vmull_n_u16(negate_s8(weights_x.1), top_right);
    for (y, &ly) in left_column.iter().enumerate() {
        let weighted_left_low = vmlal_n_u16(weighted_tr_low, weights_x.0, ly);
        let weighted_left_high = vmlal_n_u16(weighted_tr_high, weights_x.1, ly);
        store_row(
            y,
            vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left_low),
            vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left_high),
        );
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_h_wide_core<const N: usize, const W_QUADS: usize, const H: usize>(
    top_right: u16,
    left_column: &[u16; H],
    weights_x_tbl: &[[u16; 4]; W_QUADS],
    mut store_chunk: impl FnMut(usize, usize, uint16x4_t, uint16x4_t),
) {
    let weights_x_low: [uint16x4_t; N] =
        core::array::from_fn(|i| load_u16x4_arr(&weights_x_tbl[i * 2]));
    let weights_x_high: [uint16x4_t; N] =
        core::array::from_fn(|i| load_u16x4_arr(&weights_x_tbl[i * 2 + 1]));
    let weighted_tr_low: [uint32x4_t; N] =
        core::array::from_fn(|i| vmull_n_u16(negate_s8(weights_x_low[i]), top_right));
    let weighted_tr_high: [uint32x4_t; N] =
        core::array::from_fn(|i| vmull_n_u16(negate_s8(weights_x_high[i]), top_right));

    for (y, &ly) in left_column.iter().enumerate() {
        for i in 0..N {
            let weighted_left_low = vmlal_n_u16(weighted_tr_low[i], weights_x_low[i], ly);
            let weighted_left_high = vmlal_n_u16(weighted_tr_high[i], weights_x_high[i], ly);
            store_chunk(
                y,
                i * 8,
                vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left_low),
                vrshrn_n_u32::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left_high),
            );
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_4xh_plane<const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16; 4],
    left: &[u16; H],
    wy: &[u16; H],
) {
    highbd_smooth_4xh_core(ld_u16x4_at(above, 0), above[3], left, wy, |y, pred| {
        st_u16x4_uninit(row_mut_arr(&mut dst, y), pred);
    });
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_8xh_plane<const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16; 8],
    left: &[u16; H],
    wy: &[u16; H],
) {
    let top_vals = uint16x4x2_t(ld_u16x4_at(above, 0), ld_u16x4_at(above, 4));
    highbd_smooth_8xh_core(top_vals, above[7], left, wy, |y, lo, hi| {
        let (c, _) = row_mut_arr::<_, 8>(&mut dst, y).as_chunks_mut::<4>();
        st_u16x4_uninit(&mut c[0], lo);
        st_u16x4_uninit(&mut c[1], hi);
    });
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_wide_plane<const N: usize, const WQ: usize, const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16; W],
    left: &[u16; H],
    wx: &[[u16; 4]; WQ],
    wy: &[u16; H],
) {
    highbd_smooth_wide_core::<N, WQ, H>(
        above[W - 1],
        left,
        wx,
        wy,
        |x| uint16x4x2_t(ld_u16x4_at(above, x), ld_u16x4_at(above, x + 4)),
        |y, x, lo, hi| {
            let (c, _) = row_mut_arr_at::<_, 8>(&mut dst, y, x).as_chunks_mut::<4>();
            st_u16x4_uninit(&mut c[0], lo);
            st_u16x4_uninit(&mut c[1], hi);
        },
    );
}

macro_rules! highbd_smooth_entry {
    ($name:ident, $w:literal, $h:literal, $call:expr) => {
        // SAFETY: `above` must be readable for `$w` `u16`s, `left` readable for
        // `$h` `u16`s, `dst` writable for `$h` rows of `$w` `u16`s at `y_stride`,
        // and `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            $call(Plane2DMut::from_raw(dst.cast(), y_stride, $w, $h), &*above.cast(), &*left.cast());
        }
    };
}

macro_rules! highbd_smooth_4xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        highbd_smooth_entry!($name, 4, $h, |d, a, l| highbd_smooth_4xh_plane::<$h>(d, a, l, &$wy));
    };
}

macro_rules! highbd_smooth_8xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        highbd_smooth_entry!($name, 8, $h, |d, a, l| highbd_smooth_8xh_plane::<$h>(d, a, l, &$wy));
    };
}

macro_rules! highbd_smooth_wide_entry {
    ($name:ident, $n:literal, $w_quads:literal, $w:literal, $wx:ident, $h:literal, $wy:ident) => {
        highbd_smooth_entry!($name, $w, $h, |d, a, l| highbd_smooth_wide_plane::<$n, $w_quads, $w, $h>(d, a, l, &$wx, &$wy));
    };
}

highbd_smooth_4xh_entry!(aom_highbd_smooth_predictor_4x4_neon, 4, SMOOTH_WEIGHTS_4);
highbd_smooth_4xh_entry!(aom_highbd_smooth_predictor_4x8_neon, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_4xh_entry!(aom_highbd_smooth_predictor_4x16_neon, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_8xh_entry!(aom_highbd_smooth_predictor_8x4_neon, 4, SMOOTH_WEIGHTS_4);
highbd_smooth_8xh_entry!(aom_highbd_smooth_predictor_8x8_neon, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_8xh_entry!(aom_highbd_smooth_predictor_8x16_neon, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_8xh_entry!(aom_highbd_smooth_predictor_8x32_neon, 32, SMOOTH_WEIGHTS_32);

highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_16x4_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 4, SMOOTH_WEIGHTS_4);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_16x8_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_16x16_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_16x32_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 32, SMOOTH_WEIGHTS_32);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_16x64_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 64, SMOOTH_WEIGHTS_64);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_32x8_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_32x16_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_32x32_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 32, SMOOTH_WEIGHTS_32);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_32x64_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 64, SMOOTH_WEIGHTS_64);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_64x16_neon, 8, 16, 64, SMOOTH_WEIGHTS_64_X4, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_64x32_neon, 8, 16, 64, SMOOTH_WEIGHTS_64_X4, 32, SMOOTH_WEIGHTS_32);
highbd_smooth_wide_entry!(aom_highbd_smooth_predictor_64x64_neon, 8, 16, 64, SMOOTH_WEIGHTS_64_X4, 64, SMOOTH_WEIGHTS_64);

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_v_4xh_plane<const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16; 4],
    bl: u16,
    wy: &[u16; H],
) {
    highbd_smooth_v_4xh_core(ld_u16x4_at(above, 0), bl, wy, |y, pred| {
        st_u16x4_uninit(row_mut_arr(&mut dst, y), pred);
    });
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_v_8xh_plane<const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16; 8],
    bl: u16,
    wy: &[u16; H],
) {
    highbd_smooth_v_8xh_core(ld_u16x4_at(above, 0), ld_u16x4_at(above, 4), bl, wy, |y, lo, hi| {
        let (c, _) = row_mut_arr::<_, 8>(&mut dst, y).as_chunks_mut::<4>();
        st_u16x4_uninit(&mut c[0], lo);
        st_u16x4_uninit(&mut c[1], hi);
    });
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_v_wide_plane<const N: usize, const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16; W],
    bl: u16,
    wy: &[u16; H],
) {
    let top_vals: [uint16x4x2_t; N] =
        core::array::from_fn(|i| uint16x4x2_t(ld_u16x4_at(above, i * 8), ld_u16x4_at(above, i * 8 + 4)));
    highbd_smooth_v_wide_core::<N, H>(top_vals, bl, wy, |y, x, lo, hi| {
        let (c, _) = row_mut_arr_at::<_, 8>(&mut dst, y, x).as_chunks_mut::<4>();
        st_u16x4_uninit(&mut c[0], lo);
        st_u16x4_uninit(&mut c[1], hi);
    });
}

macro_rules! highbd_smooth_v_entry {
    ($name:ident, $w:literal, $h:literal, $call:expr) => {
        // SAFETY: `above` must be readable for `$w` `u16`s, `left` readable at
        // `$h - 1`, and `dst` writable for `$h` rows of `$w` `u16`s at `y_stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            $call(Plane2DMut::from_raw(dst.cast(), y_stride, $w, $h), &*above.cast(), *left.add($h - 1));
        }
    };
}

macro_rules! highbd_smooth_v_4xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        highbd_smooth_v_entry!($name, 4, $h, |d, a, bl| highbd_smooth_v_4xh_plane::<$h>(d, a, bl, &$wy));
    };
}

macro_rules! highbd_smooth_v_8xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        highbd_smooth_v_entry!($name, 8, $h, |d, a, bl| highbd_smooth_v_8xh_plane::<$h>(d, a, bl, &$wy));
    };
}

macro_rules! highbd_smooth_v_wide_entry {
    ($name:ident, 2, $h:literal, $wy:ident) => {
        highbd_smooth_v_entry!($name, 16, $h, |d, a, bl| highbd_smooth_v_wide_plane::<2, 16, $h>(d, a, bl, &$wy));
    };
    ($name:ident, 4, $h:literal, $wy:ident) => {
        highbd_smooth_v_entry!($name, 32, $h, |d, a, bl| highbd_smooth_v_wide_plane::<4, 32, $h>(d, a, bl, &$wy));
    };
    ($name:ident, 8, $h:literal, $wy:ident) => {
        highbd_smooth_v_entry!($name, 64, $h, |d, a, bl| highbd_smooth_v_wide_plane::<8, 64, $h>(d, a, bl, &$wy));
    };
}

highbd_smooth_v_4xh_entry!(aom_highbd_smooth_v_predictor_4x4_neon, 4, SMOOTH_WEIGHTS_4);
highbd_smooth_v_4xh_entry!(aom_highbd_smooth_v_predictor_4x8_neon, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_v_4xh_entry!(aom_highbd_smooth_v_predictor_4x16_neon, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_v_8xh_entry!(aom_highbd_smooth_v_predictor_8x4_neon, 4, SMOOTH_WEIGHTS_4);
highbd_smooth_v_8xh_entry!(aom_highbd_smooth_v_predictor_8x8_neon, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_v_8xh_entry!(aom_highbd_smooth_v_predictor_8x16_neon, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_v_8xh_entry!(aom_highbd_smooth_v_predictor_8x32_neon, 32, SMOOTH_WEIGHTS_32);

highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_16x4_neon, 2, 4, SMOOTH_WEIGHTS_4);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_16x8_neon, 2, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_16x16_neon, 2, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_16x32_neon, 2, 32, SMOOTH_WEIGHTS_32);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_16x64_neon, 2, 64, SMOOTH_WEIGHTS_64);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_32x8_neon, 4, 8, SMOOTH_WEIGHTS_8);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_32x16_neon, 4, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_32x32_neon, 4, 32, SMOOTH_WEIGHTS_32);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_32x64_neon, 4, 64, SMOOTH_WEIGHTS_64);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_64x16_neon, 8, 16, SMOOTH_WEIGHTS_16);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_64x32_neon, 8, 32, SMOOTH_WEIGHTS_32);
highbd_smooth_v_wide_entry!(aom_highbd_smooth_v_predictor_64x64_neon, 8, 64, SMOOTH_WEIGHTS_64);

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_h_4xh_plane<const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    tr: u16,
    left: &[u16; H],
) {
    highbd_smooth_h_4xh_core(tr, left, |y, pred| {
        st_u16x4_uninit(row_mut_arr(&mut dst, y), pred);
    });
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_h_8xh_plane<const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    tr: u16,
    left: &[u16; H],
) {
    highbd_smooth_h_8xh_core(tr, left, |y, lo, hi| {
        let (c, _) = row_mut_arr::<_, 8>(&mut dst, y).as_chunks_mut::<4>();
        st_u16x4_uninit(&mut c[0], lo);
        st_u16x4_uninit(&mut c[1], hi);
    });
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_smooth_h_wide_plane<const N: usize, const WQ: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    tr: u16,
    left: &[u16; H],
    wx: &[[u16; 4]; WQ],
) {
    highbd_smooth_h_wide_core::<N, WQ, H>(tr, left, wx, |y, x, lo, hi| {
        let (c, _) = row_mut_arr_at::<_, 8>(&mut dst, y, x).as_chunks_mut::<4>();
        st_u16x4_uninit(&mut c[0], lo);
        st_u16x4_uninit(&mut c[1], hi);
    });
}

macro_rules! highbd_smooth_h_entry {
    ($name:ident, $w:literal, $h:literal, $call:expr) => {
        // SAFETY: `above` must be readable at `$w - 1`, `left` readable for `$h`
        // `u16`s, `dst` writable for `$h` rows of `$w` `u16`s at `y_stride`, and
        // `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            $call(Plane2DMut::from_raw(dst.cast(), y_stride, $w, $h), *above.add($w - 1), &*left.cast());
        }
    };
}

macro_rules! highbd_smooth_h_4xh_entry {
    ($name:ident, $h:literal) => {
        highbd_smooth_h_entry!($name, 4, $h, |d, tr, l| highbd_smooth_h_4xh_plane::<$h>(d, tr, l));
    };
}

macro_rules! highbd_smooth_h_8xh_entry {
    ($name:ident, $h:literal) => {
        highbd_smooth_h_entry!($name, 8, $h, |d, tr, l| highbd_smooth_h_8xh_plane::<$h>(d, tr, l));
    };
}

macro_rules! highbd_smooth_h_wide_entry {
    ($name:ident, $n:literal, $w_quads:literal, $w:literal, $wx:ident, $h:literal) => {
        highbd_smooth_h_entry!($name, $w, $h, |d, tr, l| highbd_smooth_h_wide_plane::<$n, $w_quads, $h>(d, tr, l, &$wx));
    };
}

highbd_smooth_h_4xh_entry!(aom_highbd_smooth_h_predictor_4x4_neon, 4);
highbd_smooth_h_4xh_entry!(aom_highbd_smooth_h_predictor_4x8_neon, 8);
highbd_smooth_h_4xh_entry!(aom_highbd_smooth_h_predictor_4x16_neon, 16);
highbd_smooth_h_8xh_entry!(aom_highbd_smooth_h_predictor_8x4_neon, 4);
highbd_smooth_h_8xh_entry!(aom_highbd_smooth_h_predictor_8x8_neon, 8);
highbd_smooth_h_8xh_entry!(aom_highbd_smooth_h_predictor_8x16_neon, 16);
highbd_smooth_h_8xh_entry!(aom_highbd_smooth_h_predictor_8x32_neon, 32);

highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_16x4_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 4);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_16x8_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 8);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_16x16_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 16);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_16x32_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 32);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_16x64_neon, 2, 4, 16, SMOOTH_WEIGHTS_16_X4, 64);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_32x8_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 8);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_32x16_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 16);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_32x32_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 32);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_32x64_neon, 4, 8, 32, SMOOTH_WEIGHTS_32_X4, 64);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_64x16_neon, 8, 16, 64, SMOOTH_WEIGHTS_64_X4, 16);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_64x32_neon, 8, 16, 64, SMOOTH_WEIGHTS_64_X4, 32);
highbd_smooth_h_wide_entry!(aom_highbd_smooth_h_predictor_64x64_neon, 8, 16, 64, SMOOTH_WEIGHTS_64_X4, 64);

// -----------------------------------------------------------------------------
// Z1

const IOTA1_S16_LO4: [i16; 4] = [0, 1, 2, 3];
const IOTA1_S16_HI4: [i16; 4] = [1, 2, 3, 4];
const IOTA1_S16_0_7: [i16; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const IOTA1_S16_1_8: [i16; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
const IOTA2_S16: [i16; 8] = [0, 2, 4, 6, 8, 10, 12, 14];

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_z1_apply_shift_x4(a0: uint16x4_t, a1: uint16x4_t, shift: i32) -> uint16x4_t {
    // The C implementation of the z1 predictor uses (32 - shift) and a right
    // shift by 5, however we instead double shift to avoid an unnecessary right
    // shift by 1.
    let mut res = vmull_n_u16(a1, shift as u16);
    res = vmlal_n_u16(res, a0, (64 - shift) as u16);
    vrshrn_n_u32::<6>(res)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_z1_apply_shift_x8(a0: uint16x8_t, a1: uint16x8_t, shift: i32) -> uint16x8_t {
    vcombine_u16(
        highbd_dr_z1_apply_shift_x4(vget_low_u16(a0), vget_low_u16(a1), shift),
        highbd_dr_z1_apply_shift_x4(vget_high_u16(a0), vget_high_u16(a1), shift),
    )
}

/// Longest non-upsampled z1/z3 edge index: `bw + bh - 1` with 64x64 blocks.
const DR_EDGE_MAX_BASE: usize = 127;

/// Edge pixels `[0, max_base]` followed by copies of the last one, so that a
/// 9-pixel load at any base clamped to `max_base` is in bounds and yields the
/// replicated tail the original builds with byte shuffles.
struct DrPaddedEdge {
    px: [u16; DR_EDGE_MAX_BASE + 9],
    max_base: usize,
}

impl DrPaddedEdge {
    #[inline(always)]
    fn new(edge: &[u16], max_base: usize) -> Self {
        assert!(max_base <= DR_EDGE_MAX_BASE);
        let mut px = [0u16; DR_EDGE_MAX_BASE + 9];
        px[..max_base].copy_from_slice(&edge[..max_base]);
        *array_mut::<u16, 9>(&mut px, max_base) = [edge[max_base]; 9];
        Self { px, max_base }
    }

    /// Loads the 8 pixels at `base` and the 8 pixels at `base + 1`.
    #[inline]
    #[target_feature(enable = "neon")]
    fn load_pair(&self, base: usize) -> (uint16x8_t, uint16x8_t) {
        let w: &[u16; 9] = array_ref(&self.px, base.min(self.max_base).min(DR_EDGE_MAX_BASE));
        (ld_u16x8(array_ref(w, 0)), ld_u16x8(array_ref(w, 1)))
    }
}

/// Loads the 4 pixels at `base` and the 4 pixels at `base + 1`.
#[inline]
#[target_feature(enable = "neon")]
fn dr_load_pair_x4(edge: &[u16], base: usize) -> (uint16x4_t, uint16x4_t) {
    let w: &[u16; 5] = array_ref(edge, base);
    (ld_u16x4(array_ref(w, 0)), ld_u16x4(array_ref(w, 1)))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z1_upsample0_core(
    dst: &mut Plane2DMut<'_, MaybeUninit<u16>>,
    bw: i32,
    bh: i32,
    dx: i32,
    above: &[u16],
) {
    debug_assert!(bw % 4 == 0);
    debug_assert!(bh % 4 == 0);
    debug_assert!(dx > 0);

    let max_base_x = (bw + bh) - 1;
    let above_max = above[max_base_x as usize];
    let iota1x4 = load_s16x4_arr(&IOTA1_S16_LO4);
    let rows = dst.height();

    // The C implementation of the z1 predictor when not upsampling uses:
    // ((x & 0x3f) >> 1)
    // The right shift is unnecessary here since we instead shift by +1 later,
    // so adjust the mask to 0x3e to ensure we don't consider the extra bit.
    let mut x = dx;
    if bw == 4 {
        for r in 0..rows {
            let base = x >> 6;
            let row = row_mut_arr::<_, 4>(dst, r);
            if base >= max_base_x {
                *row = [MaybeUninit::new(above_max); 4];
            } else {
                let (a0, a1) = dr_load_pair_x4(above, base as usize);
                let val = highbd_dr_z1_apply_shift_x4(a0, a1, x & 0x3e);
                let cmp = vcgt_s16(vdup_n_s16((max_base_x - base) as i16), iota1x4);
                st_u16x4_uninit(row, vbsl_u16(cmp, val, vdup_n_u16(above_max)));
            }
            x += dx;
        }
        return;
    }

    let edge = DrPaddedEdge::new(above, max_base_x as usize);
    for r in 0..rows {
        let base = x >> 6;
        let row = dst.row_mut(r);
        if base >= max_base_x {
            row.fill(MaybeUninit::new(above_max));
        } else {
            let mut b = base as usize;
            for d in row.as_chunks_mut::<8>().0 {
                let (a0, a1) = edge.load_pair(b);
                st_u16x8_uninit(d, highbd_dr_z1_apply_shift_x8(a0, a1, x & 0x3e));
                b += 8;
            }
        }
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z1_upsample1_core(
    dst: &mut Plane2DMut<'_, MaybeUninit<u16>>,
    bw: i32,
    bh: i32,
    dx: i32,
    above: &[u16],
) {
    debug_assert!(bw % 4 == 0);
    debug_assert!(bh % 4 == 0);
    debug_assert!(dx > 0);

    let max_base_x = ((bw + bh) - 1) << 1;
    let above_max = above[max_base_x as usize];
    let iota2x8 = load_s16x8_arr(&IOTA2_S16);
    let iota2x4 = vget_low_s16(iota2x8);

    let mut x = dx;
    let mut r = 0;
    loop {
        let base = x >> 5;
        if base >= max_base_x {
            for rr in r..bh {
                dst.row_mut(rr as usize).fill(MaybeUninit::new(above_max));
            }
            return;
        }

        // The C implementation of the z1 predictor when upsampling uses:
        // (((x << 1) & 0x3f) >> 1)
        // The right shift is unnecessary here since we instead shift by +1 later,
        // so adjust the mask to 0x3e to ensure we don't consider the extra bit.
        let shift = (x << 1) & 0x3e;

        if bw == 4 {
            let a01 = ld2_u16_at(above, base as usize);
            let val = highbd_dr_z1_apply_shift_x4(a01.0, a01.1, shift);
            let cmp = vcgt_s16(vdup_n_s16((max_base_x - base) as i16), iota2x4);
            let res = vbsl_u16(cmp, val, vdup_n_u16(above_max));
            st_u16x4_uninit(row_mut_arr(dst, r as usize), res);
        } else {
            let mut c = 0;
            loop {
                let a01 = ld2q_u16_at(above, (base + 2 * c) as usize);
                let val = highbd_dr_z1_apply_shift_x8(a01.0, a01.1, shift);
                let cmp = vcgtq_s16(vdupq_n_s16((max_base_x - base - 2 * c) as i16), iota2x8);
                let res = vbslq_u16(cmp, val, vdupq_n_u16(above_max));
                st_u16x8_uninit(row_mut_arr_at(dst, r as usize, c as usize), res);
                c += 8;
                if c >= bw {
                    break;
                }
            }
        }

        x += dx;
        r += 1;
        if r >= bh {
            break;
        }
    }
}

#[inline(always)]
fn highbd_dr_z1_above_len(bw: i32, bh: i32, upsample_above: i32) -> usize {
    if upsample_above == 0 {
        if bw == 4 { (bw + bh + 3) as usize } else { (bw + bh) as usize }
    } else if bw == 4 {
        (2 * (bw + bh - 1) + 7) as usize
    } else {
        (2 * (bw + bh - 1) + 2 * bw - 1) as usize
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z1_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    bw: i32,
    bh: i32,
    above: &[u16],
    upsample_above: i32,
    dx: i32,
) {
    if upsample_above != 0 {
        highbd_dr_prediction_z1_upsample1_core(&mut dst, bw, bh, dx, above);
    } else {
        highbd_dr_prediction_z1_upsample0_core(&mut dst, bw, bh, dx, above);
    }
}

// Directional prediction, zone 1: 0 < angle < 90
// SAFETY: `dst` must be writable for `bh` rows of `bw` `u16`s separated by
// `stride` (`bw`, `bh` multiples of 4, `dx > 0`, `dy == 1`), and `above` must
// be readable over `[0, highbd_dr_z1_above_len(bw, bh, upsample_above))`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z1_neon(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    _left: *const u16,
    upsample_above: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    debug_assert!(dy == 1);
    let d = Plane2DMut::from_raw(dst.cast(), stride, bw as usize, bh as usize);
    let a = core::slice::from_raw_parts(above, highbd_dr_z1_above_len(bw, bh, upsample_above));
    highbd_dr_prediction_z1_plane(d, bw, bh, a, upsample_above, dx);
}

// -----------------------------------------------------------------------------
// Z2

// Incrementally shift more elements from `above` into the result, merging with
// existing `left` elements.
#[rustfmt::skip]
const Z2_MERGE_SHUFFLES_U16X4: [[u8; 8]; 5] = [
    [  8,  9, 10, 11, 12, 13, 14, 15 ],
    [  0,  1,  8,  9, 10, 11, 12, 13 ],
    [  0,  1,  2,  3,  8,  9, 10, 11 ],
    [  0,  1,  2,  3,  4,  5,  8,  9 ],
    [  0,  1,  2,  3,  4,  5,  6,  7 ],
];

#[rustfmt::skip]
const Z2_MERGE_SHUFFLES_U16X8: [[u8; 16]; 9] = [
    [ 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31 ],
    [  0,  1, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29 ],
    [  0,  1,  2,  3, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27 ],
    [  0,  1,  2,  3,  4,  5, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25 ],
    [  0,  1,  2,  3,  4,  5,  6,  7, 16, 17, 18, 19, 20, 21, 22, 23 ],
    [  0,  1,  2,  3,  4,  5,  6,  7,  8,  9, 16, 17, 18, 19, 20, 21 ],
    [  0,  1,  2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 16, 17, 18, 19 ],
    [  0,  1,  2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 16, 17 ],
    [  0,  1,  2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15 ],
];

#[rustfmt::skip]
const Z2_Y_ITER_MASKS_U16X4: [[u16; 4]; 5] = [
    [      0,      0,      0,      0 ],
    [ 0xffff,      0,      0,      0 ],
    [ 0xffff, 0xffff,      0,      0 ],
    [ 0xffff, 0xffff, 0xffff,      0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff ],
];

#[rustfmt::skip]
const Z2_Y_ITER_MASKS_U16X8: [[u16; 8]; 9] = [
    [      0,      0,      0,      0,      0,      0,      0,      0 ],
    [ 0xffff,      0,      0,      0,      0,      0,      0,      0 ],
    [ 0xffff, 0xffff,      0,      0,      0,      0,      0,      0 ],
    [ 0xffff, 0xffff, 0xffff,      0,      0,      0,      0,      0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff,      0,      0,      0,      0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff,      0,      0,      0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff,      0,      0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff,      0 ],
    [ 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff ],
];

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_tbl_left_x4_from_x8(
    left_data: uint16x8_t,
    indices: int16x4_t,
    base: i32,
    n: i32,
) -> uint16x4_t {
    debug_assert!((0..=4).contains(&n));
    let mut left_indices = vreinterpret_u8_s16(vsub_s16(indices, vdup_n_s16(base as i16)));
    left_indices = vtrn1_u8(left_indices, left_indices);
    left_indices = vadd_u8(left_indices, left_indices);
    left_indices = vadd_u8(left_indices, vreinterpret_u8_u16(vdup_n_u16(0x0100)));
    let ret = vreinterpret_u16_u8(vqtbl1_u8(vreinterpretq_u8_u16(left_data), left_indices));
    vand_u16(ret, load_u16x4_arr(&Z2_Y_ITER_MASKS_U16X4[(n as usize).min(4)]))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_tbl_left_x4_from_x16(
    left_data: uint16x8x2_t,
    indices: int16x4_t,
    base: i32,
    n: i32,
) -> uint16x4_t {
    debug_assert!((0..=4).contains(&n));
    let mut left_indices = vreinterpret_u8_s16(vsub_s16(indices, vdup_n_s16(base as i16)));
    left_indices = vtrn1_u8(left_indices, left_indices);
    left_indices = vadd_u8(left_indices, left_indices);
    left_indices = vadd_u8(left_indices, vreinterpret_u8_u16(vdup_n_u16(0x0100)));
    let data_u8 = uint8x16x2_t(vreinterpretq_u8_u16(left_data.0), vreinterpretq_u8_u16(left_data.1));
    let ret = vreinterpret_u16_u8(vqtbl2_u8(data_u8, left_indices));
    vand_u16(ret, load_u16x4_arr(&Z2_Y_ITER_MASKS_U16X4[(n as usize).min(4)]))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_tbl_left_x8_from_x8(
    left_data: uint16x8_t,
    indices: int16x8_t,
    base: i32,
    n: i32,
) -> uint16x8_t {
    debug_assert!((0..=8).contains(&n));
    let mut left_indices = vreinterpretq_u8_s16(vsubq_s16(indices, vdupq_n_s16(base as i16)));
    left_indices = vtrn1q_u8(left_indices, left_indices);
    left_indices = vaddq_u8(left_indices, left_indices);
    left_indices = vaddq_u8(left_indices, vreinterpretq_u8_u16(vdupq_n_u16(0x0100)));
    let ret = vreinterpretq_u16_u8(vqtbl1q_u8(vreinterpretq_u8_u16(left_data), left_indices));
    vandq_u16(ret, load_u16x8_arr(&Z2_Y_ITER_MASKS_U16X8[(n as usize).min(8)]))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_tbl_left_x8_from_x16(
    left_data: uint16x8x2_t,
    indices: int16x8_t,
    base: i32,
    n: i32,
) -> uint16x8_t {
    debug_assert!((0..=8).contains(&n));
    let mut left_indices = vreinterpretq_u8_s16(vsubq_s16(indices, vdupq_n_s16(base as i16)));
    left_indices = vtrn1q_u8(left_indices, left_indices);
    left_indices = vaddq_u8(left_indices, left_indices);
    left_indices = vaddq_u8(left_indices, vreinterpretq_u8_u16(vdupq_n_u16(0x0100)));
    let data_u8 = uint8x16x2_t(vreinterpretq_u8_u16(left_data.0), vreinterpretq_u8_u16(left_data.1));
    let ret = vreinterpretq_u16_u8(vqtbl2q_u8(data_u8, left_indices));
    vandq_u16(ret, load_u16x8_arr(&Z2_Y_ITER_MASKS_U16X8[(n as usize).min(8)]))
}

/// Number of `(left[base_y], left[base_y + 1])` pairs a z2 block can gather.
///
/// For row `r < bh` and column `c >= 0`,
/// `base_y = ((r << 6) - (c + 1) * dy) >> 6` with `dy > 0` is at most `r - 1`.
/// Only pixels left of the above/left boundary are gathered, so
/// `(c + 1) * 64 < (r + 1) * dx`. With `dx * dy <= 4096`, which
/// `DstRows::dispatch_dir` checks, that gives `base_y >= -1`. So `base_y` spans
/// `-1..=bh - 2`: `bh` pairs, and no AV1 block is taller than 64.
/// `z2_gather_slots_fit_every_block_size` checks every block size and angle.
const Z2_MAX_LEFT_PAIRS: usize = 64;

/// `left[base_y] | left[base_y + 1] << 16`, indexed by `base_y + 1`.
struct Z2LeftPairs {
    pairs: [u32; Z2_MAX_LEFT_PAIRS],
    len: usize,
}

impl Z2LeftPairs {
    /// `left` starts at `base_y == -1` and holds `bh + 1` pixels.
    #[inline(always)]
    fn new<const BH: i32>(left: &[u16]) -> Self {
        const { assert!(BH > 0 && BH as usize <= Z2_MAX_LEFT_PAIRS) };
        let len = BH as usize;
        let mut pairs = [0u32; Z2_MAX_LEFT_PAIRS];
        let (lo, hi) = (&left[..len], &left[1..1 + len]);
        for ((p, &a), &b) in pairs[..len].iter_mut().zip(lo).zip(hi) {
            *p = u32::from(a) | (u32::from(b) << 16);
        }
        Self { pairs, len }
    }

    #[inline(always)]
    fn get(&self, slot: u16) -> u32 {
        debug_assert!(usize::from(slot) < self.len);
        self.pairs[usize::from(slot) % Z2_MAX_LEFT_PAIRS]
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_gather_left_x4(
    indices: int16x4_t,
    n: i32,
    pairs: &Z2LeftPairs,
) -> uint16x4x2_t {
    debug_assert!(n > 0);
    debug_assert!(n <= 4);
    let mut ret0_u32 = vdup_n_u32(0);
    let mut ret1_u32 = vdup_n_u32(0);

    // Table slot 0 holds the pair at `base_y == -1`.
    let slots = vadd_s16(indices, vdup_n_s16(1));
    let slots0123: u64 = vget_lane_u64::<0>(vreinterpret_u64_s16(slots));

    ret0_u32 = vset_lane_u32::<0>(pairs.get(slots0123 as u16), ret0_u32);
    if n > 1 {
        ret0_u32 = vset_lane_u32::<1>(pairs.get((slots0123 >> 16) as u16), ret0_u32);
        if n > 2 {
            ret1_u32 = vset_lane_u32::<0>(pairs.get((slots0123 >> 32) as u16), ret1_u32);
            if n > 3 {
                ret1_u32 = vset_lane_u32::<1>(pairs.get((slots0123 >> 48) as u16), ret1_u32);
            }
        }
    }
    vuzp_u16(vreinterpret_u16_u32(ret0_u32), vreinterpret_u16_u32(ret1_u32))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_gather_left_x8(
    indices: int16x8_t,
    n: i32,
    pairs: &Z2LeftPairs,
) -> uint16x8x2_t {
    debug_assert!(n > 0);
    debug_assert!(n <= 8);
    let mut ret0_u32 = vdupq_n_u32(0);
    let mut ret1_u32 = vdupq_n_u32(0);

    // Table slot 0 holds the pair at `base_y == -1`.
    let slots = vreinterpretq_u64_s16(vaddq_s16(indices, vdupq_n_s16(1)));
    let slots0123: u64 = vgetq_lane_u64::<0>(slots);
    let slots4567: u64 = vgetq_lane_u64::<1>(slots);

    ret0_u32 = vsetq_lane_u32::<0>(pairs.get(slots0123 as u16), ret0_u32);
    if n > 1 {
        ret0_u32 = vsetq_lane_u32::<1>(pairs.get((slots0123 >> 16) as u16), ret0_u32);
        if n > 2 {
            ret0_u32 = vsetq_lane_u32::<2>(pairs.get((slots0123 >> 32) as u16), ret0_u32);
            if n > 3 {
                ret0_u32 = vsetq_lane_u32::<3>(pairs.get((slots0123 >> 48) as u16), ret0_u32);
                if n > 4 {
                    ret1_u32 = vsetq_lane_u32::<0>(pairs.get(slots4567 as u16), ret1_u32);
                    if n > 5 {
                        ret1_u32 = vsetq_lane_u32::<1>(pairs.get((slots4567 >> 16) as u16), ret1_u32);
                        if n > 6 {
                            ret1_u32 = vsetq_lane_u32::<2>(pairs.get((slots4567 >> 32) as u16), ret1_u32);
                            if n > 7 {
                                ret1_u32 = vsetq_lane_u32::<3>(pairs.get((slots4567 >> 48) as u16), ret1_u32);
                            }
                        }
                    }
                }
            }
        }
    }
    vuzpq_u16(vreinterpretq_u16_u32(ret0_u32), vreinterpretq_u16_u32(ret1_u32))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_merge_x4(out_x: uint16x4_t, out_y: uint16x4_t, base_shift: i32) -> uint16x4_t {
    debug_assert!((0..=4).contains(&base_shift));
    let out_yx = uint8x8x2_t(vreinterpret_u8_u16(out_y), vreinterpret_u8_u16(out_x));
    let shuf = load_u8x8_arr(&Z2_MERGE_SHUFFLES_U16X4[(base_shift as usize).min(4)]);
    vreinterpret_u16_u8(vtbl2_u8(out_yx, shuf))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_merge_x8(out_x: uint16x8_t, out_y: uint16x8_t, base_shift: i32) -> uint16x8_t {
    debug_assert!((0..=8).contains(&base_shift));
    let out_yx = uint8x16x2_t(vreinterpretq_u8_u16(out_y), vreinterpretq_u8_u16(out_x));
    let shuf = load_u8x16_arr(&Z2_MERGE_SHUFFLES_U16X8[(base_shift as usize).min(8)]);
    vreinterpretq_u16_u8(vqtbl2q_u8(out_yx, shuf))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_apply_shift_x4(a0: uint16x4_t, a1: uint16x4_t, shift: int16x4_t) -> uint16x4_t {
    let mut res = vmull_u16(a1, vreinterpret_u16_s16(shift));
    res = vmlal_u16(res, a0, vsub_u16(vdup_n_u16(32), vreinterpret_u16_s16(shift)));
    vrshrn_n_u32::<5>(res)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_apply_shift_x8(a0: uint16x8_t, a1: uint16x8_t, shift: int16x8_t) -> uint16x8_t {
    vcombine_u16(
        highbd_dr_prediction_z2_apply_shift_x4(vget_low_u16(a0), vget_low_u16(a1), vget_low_s16(shift)),
        highbd_dr_prediction_z2_apply_shift_x4(vget_high_u16(a0), vget_high_u16(a1), vget_high_s16(shift)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_step_x4(
    above0: uint16x4_t,
    above1: uint16x4_t,
    dx: i32,
    dy: i32,
    r: i32,
    c: i32,
    above: &[u16],
    pairs: &Z2LeftPairs,
) -> uint16x4_t {
    let iota = load_s16x4_arr(&IOTA1_S16_LO4);

    let x0 = (c << 6) - (r + 1) * dx;
    let y0 = (r << 6) - (c + 1) * dy;

    let x0123 = vadd_s16(vdup_n_s16(x0 as i16), vshl_n_s16::<6>(iota));
    let y0123 = vsub_s16(vdup_n_s16(y0 as i16), vmul_n_s16(iota, dy as i16));
    let shift_x0123 = vshr_n_s16::<1>(vand_s16(x0123, vdup_n_s16(0x3F)));
    let shift_y0123 = vshr_n_s16::<1>(vand_s16(y0123, vdup_n_s16(0x3F)));
    let base_y0123 = vshr_n_s16::<6>(y0123);

    let base_shift = ((((r + 1) * dx) - 1) >> 6) - c;

    if base_shift <= 0 {
        // `above` starts at `base_x == -1`.
        let base_x = x0 >> 6;
        let w: &[u16; 5] = array_ref(above, (base_x + 1) as usize);
        let (a0, a1) = (ld_u16x4(array_ref(w, 0)), ld_u16x4(array_ref(w, 1)));
        highbd_dr_prediction_z2_apply_shift_x4(a0, a1, shift_x0123)
    } else if base_shift < 4 {
        let l01 = highbd_dr_prediction_z2_gather_left_x4(base_y0123, base_shift, pairs);
        let out16_y = highbd_dr_prediction_z2_apply_shift_x4(l01.0, l01.1, shift_y0123);
        let out16_x = highbd_dr_prediction_z2_apply_shift_x4(above0, above1, shift_x0123);
        highbd_dr_prediction_z2_merge_x4(out16_x, out16_y, base_shift)
    } else {
        let l01 = highbd_dr_prediction_z2_gather_left_x4(base_y0123, 4, pairs);
        highbd_dr_prediction_z2_apply_shift_x4(l01.0, l01.1, shift_y0123)
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_step_x8(
    above0: uint16x8_t,
    above1: uint16x8_t,
    dx: i32,
    dy: i32,
    r: i32,
    c: i32,
    above: &[u16],
    pairs: &Z2LeftPairs,
) -> uint16x8_t {
    let iota = load_s16x8_arr(&IOTA1_S16_0_7);

    let x0 = (c << 6) - (r + 1) * dx;
    let y0 = (r << 6) - (c + 1) * dy;

    let x01234567 = vaddq_s16(vdupq_n_s16(x0 as i16), vshlq_n_s16::<6>(iota));
    let y01234567 = vsubq_s16(vdupq_n_s16(y0 as i16), vmulq_n_s16(iota, dy as i16));
    let shift_x01234567 = vshrq_n_s16::<1>(vandq_s16(x01234567, vdupq_n_s16(0x3F)));
    let shift_y01234567 = vshrq_n_s16::<1>(vandq_s16(y01234567, vdupq_n_s16(0x3F)));
    let base_y01234567 = vshrq_n_s16::<6>(y01234567);

    let base_shift = ((((r + 1) * dx) - 1) >> 6) - c;

    if base_shift <= 0 {
        // `above` starts at `base_x == -1`.
        let base_x = x0 >> 6;
        let w: &[u16; 9] = array_ref(above, (base_x + 1) as usize);
        let (a0, a1) = (ld_u16x8(array_ref(w, 0)), ld_u16x8(array_ref(w, 1)));
        highbd_dr_prediction_z2_apply_shift_x8(a0, a1, shift_x01234567)
    } else if base_shift < 8 {
        let l01 = highbd_dr_prediction_z2_gather_left_x8(base_y01234567, base_shift, pairs);
        let out16_y = highbd_dr_prediction_z2_apply_shift_x8(l01.0, l01.1, shift_y01234567);
        let out16_x = highbd_dr_prediction_z2_apply_shift_x8(above0, above1, shift_x01234567);
        highbd_dr_prediction_z2_merge_x8(out16_x, out16_y, base_shift)
    } else {
        let l01 = highbd_dr_prediction_z2_gather_left_x8(base_y01234567, 8, pairs);
        highbd_dr_prediction_z2_apply_shift_x8(l01.0, l01.1, shift_y01234567)
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_small_x4_core<const BH: i32>(
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    mut load_above_x4: impl FnMut(isize) -> uint16x4_t,
    mut load_above_x4x2: impl FnMut(isize) -> uint16x4x2_t,
    mut tbl_left: impl FnMut(int16x4_t, i32, i32) -> (uint16x4_t, uint16x4_t),
    mut store_row: impl FnMut(i32, uint16x4_t),
) {
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);

    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let min_base_x = -(1 << (upsample_above + frac_bits_x));
    let left_data_base = if upsample_left != 0 { -2 } else { -1 };

    let iota0123 = load_s16x4_arr(&IOTA1_S16_LO4);
    let iota1234 = load_s16x4_arr(&IOTA1_S16_HI4);

    for r in 0..BH {
        let base_shift = (min_base_x + (r + 1) * dx + 63) >> 6;
        let x0 = (r + 1) * dx;
        let x0123 = vsub_s16(vshl_n_s16::<6>(iota0123), vdup_n_s16(x0 as i16));
        let base_x0 = (-x0) >> frac_bits_x;
        if base_shift <= 0 {
            let (a0, a1, shift_x0123) = if upsample_above != 0 {
                let a01 = load_above_x4x2(base_x0 as isize);
                (a01.0, a01.1, vand_s16(x0123, vdup_n_s16(0x1F)))
            } else {
                (
                    load_above_x4(base_x0 as isize),
                    load_above_x4(base_x0 as isize + 1),
                    vand_s16(vshr_n_s16::<1>(x0123), vdup_n_s16(0x1F)),
                )
            };
            store_row(r, highbd_dr_prediction_z2_apply_shift_x4(a0, a1, shift_x0123));
        } else if base_shift < 4 {
            let y_iters = base_shift;
            let y0123 = vsub_s16(vdup_n_s16((r << 6) as i16), vmul_n_s16(iota1234, dy as i16));
            let base_y0123 = vshl_s16(y0123, vdup_n_s16(-frac_bits_y as i16));
            let shift_y0123 =
                vshr_n_s16::<1>(vand_s16(vmul_n_s16(y0123, (1 << upsample_left) as i16), vdup_n_s16(0x3F)));
            let (l0, l1) = tbl_left(base_y0123, left_data_base, y_iters);
            let out_y = highbd_dr_prediction_z2_apply_shift_x4(l0, l1, shift_y0123);

            let (a0, a1, shift_x0123) = if upsample_above != 0 {
                let a01 = load_above_x4x2(if base_x0 % 2 == 0 { -2 } else { -1 });
                (a01.0, a01.1, vand_s16(x0123, vdup_n_s16(0x1F)))
            } else {
                (
                    load_above_x4(-1),
                    load_above_x4(0),
                    vand_s16(vshr_n_s16::<1>(x0123), vdup_n_s16(0x1F)),
                )
            };
            let out_x = highbd_dr_prediction_z2_apply_shift_x4(a0, a1, shift_x0123);
            store_row(r, highbd_dr_prediction_z2_merge_x4(out_x, out_y, base_shift));
        } else {
            let y0123 = vsub_s16(vdup_n_s16((r << 6) as i16), vmul_n_s16(iota1234, dy as i16));
            let base_y0123 = vshl_s16(y0123, vdup_n_s16(-frac_bits_y as i16));
            let shift_y0123 =
                vshr_n_s16::<1>(vand_s16(vmul_n_s16(y0123, (1 << upsample_left) as i16), vdup_n_s16(0x3F)));
            let (l0, l1) = tbl_left(base_y0123, left_data_base, 4);
            store_row(r, highbd_dr_prediction_z2_apply_shift_x4(l0, l1, shift_y0123));
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_small_x8_core<const BH: i32>(
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    mut load_above_x8: impl FnMut(isize) -> uint16x8_t,
    mut load_above_x8x2: impl FnMut(isize) -> uint16x8x2_t,
    mut tbl_left: impl FnMut(int16x8_t, i32, i32) -> (uint16x8_t, uint16x8_t),
    mut store_row: impl FnMut(i32, uint16x8_t),
) {
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);

    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let min_base_x = -(1 << (upsample_above + frac_bits_x));
    let left_data_base = if upsample_left != 0 { -2 } else { -1 };

    let iota01234567 = load_s16x8_arr(&IOTA1_S16_0_7);
    let iota12345678 = load_s16x8_arr(&IOTA1_S16_1_8);

    for r in 0..BH {
        let base_shift = (min_base_x + (r + 1) * dx + 63) >> 6;
        let x0 = (r + 1) * dx;
        let x01234567 = vsubq_s16(vshlq_n_s16::<6>(iota01234567), vdupq_n_s16(x0 as i16));
        let base_x0 = (-x0) >> frac_bits_x;
        if base_shift <= 0 {
            let (a0, a1, shift_x01234567) = if upsample_above != 0 {
                let a01 = load_above_x8x2(base_x0 as isize);
                (a01.0, a01.1, vandq_s16(x01234567, vdupq_n_s16(0x1F)))
            } else {
                (
                    load_above_x8(base_x0 as isize),
                    load_above_x8(base_x0 as isize + 1),
                    vandq_s16(vshrq_n_s16::<1>(x01234567), vdupq_n_s16(0x1F)),
                )
            };
            store_row(r, highbd_dr_prediction_z2_apply_shift_x8(a0, a1, shift_x01234567));
        } else if base_shift < 8 {
            let y_iters = base_shift;
            let y01234567 = vsubq_s16(vdupq_n_s16((r << 6) as i16), vmulq_n_s16(iota12345678, dy as i16));
            let base_y01234567 = vshlq_s16(y01234567, vdupq_n_s16(-frac_bits_y as i16));
            let shift_y01234567 = vshrq_n_s16::<1>(vandq_s16(
                vmulq_n_s16(y01234567, (1 << upsample_left) as i16),
                vdupq_n_s16(0x3F),
            ));
            let (l0, l1) = tbl_left(base_y01234567, left_data_base, y_iters);
            let out_y = highbd_dr_prediction_z2_apply_shift_x8(l0, l1, shift_y01234567);

            let (a0, a1, shift_x01234567) = if upsample_above != 0 {
                let a01 = load_above_x8x2(if base_x0 % 2 == 0 { -2 } else { -1 });
                (a01.0, a01.1, vandq_s16(x01234567, vdupq_n_s16(0x1F)))
            } else {
                (
                    load_above_x8(-1),
                    load_above_x8(0),
                    vandq_s16(vshrq_n_s16::<1>(x01234567), vdupq_n_s16(0x1F)),
                )
            };
            let out_x = highbd_dr_prediction_z2_apply_shift_x8(a0, a1, shift_x01234567);
            store_row(r, highbd_dr_prediction_z2_merge_x8(out_x, out_y, base_shift));
        } else {
            let y01234567 = vsubq_s16(vdupq_n_s16((r << 6) as i16), vmulq_n_s16(iota12345678, dy as i16));
            let base_y01234567 = vshlq_s16(y01234567, vdupq_n_s16(-frac_bits_y as i16));
            let shift_y01234567 = vshrq_n_s16::<1>(vandq_s16(
                vmulq_n_s16(y01234567, (1 << upsample_left) as i16),
                vdupq_n_s16(0x3F),
            ));
            let (l0, l1) = tbl_left(base_y01234567, left_data_base, 8);
            store_row(r, highbd_dr_prediction_z2_apply_shift_x8(l0, l1, shift_y01234567));
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_wxh_core<const BW: i32, const BH: i32>(
    dst: &mut Plane2DMut<'_, MaybeUninit<u16>>,
    above: &[u16],
    ab: isize,
    left: &[u16],
    lb: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    debug_assert!(upsample_above == 0 && upsample_left == 0 && ab == -1 && lb == -1);
    let _ = (upsample_above, upsample_left, ab, lb);
    debug_assert!(BW % 4 == 0 && BH % 4 == 0 && dx > 0 && dy > 0);
    expect_dims_mut(dst, BW as usize, BH as usize);
    let above = &above[..BW as usize + 1];
    let pairs = Z2LeftPairs::new::<BH>(left);

    if BW == 4 {
        let (a0, a1) = (ld_u16x4_at(above, 0), ld_u16x4_at(above, 1));
        for r in 0..BH {
            let out = highbd_dr_prediction_z2_step_x4(a0, a1, dx, dy, r, 0, above, &pairs);
            st_u16x4_uninit(row_mut_arr(dst, r as usize), out);
        }
    } else {
        let (a0, a1) = (ld_u16x8_at(above, 0), ld_u16x8_at(above, 1));
        for r in 0..BH {
            let row = dst.row_mut(r as usize).as_chunks_mut::<8>().0;
            for (c, d) in row.iter_mut().enumerate() {
                let out = highbd_dr_prediction_z2_step_x8(a0, a1, dx, dy, r, 8 * c as i32, above, &pairs);
                st_u16x8_uninit(d, out);
            }
        }
    }
}

#[inline(always)]
fn highbd_dr_z2_spans(
    bw: i32,
    bh: i32,
    upsample_above: i32,
    upsample_left: i32,
) -> (isize, usize, isize, usize) {
    if bw <= 8 && bh <= 8 {
        let (ab, alen) = if upsample_above != 0 { (-2, (2 * bw + 1) as usize) } else { (-1, (bw + 1) as usize) };
        let (lb, llen) = if upsample_left != 0 { (-2, (2 * bh + 1) as usize) } else { (-1, (bh + 1) as usize) };
        (ab, alen, lb, llen)
    } else {
        (-1, (bw + 1) as usize, -1, (bh + 1) as usize)
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    bw: i32,
    bh: i32,
    above: &[u16],
    ab: isize,
    left: &[u16],
    lb: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    if bw <= 8 && bh <= 8 {
        let load_a4 = |o: isize| ld_u16x4_at(above, (o - ab) as usize);
        let load_a8 = |o: isize| ld_u16x8_at(above, (o - ab) as usize);
        let load_a4x2 = |o: isize| ld2_u16_at(above, (o - ab) as usize);
        let load_a8x2 = |o: isize| ld2q_u16_at(above, (o - ab) as usize);
        let load_l4 = |o: isize| ld_u16x4_at(left, (o - lb) as usize);
        let load_l8 = |o: isize| ld_u16x8_at(left, (o - lb) as usize);
        let load_l8x2 = |o: isize| ld1q_u16_x2_at(left, (o - lb) as usize);
        match (bw, bh) {
            (4, 4) => {
                let (ld0, ld1) = if upsample_left != 0 {
                    (load_l8(-2), load_l8(-1))
                } else {
                    (vcombine_u16(load_l4(-1), vdup_n_u16(0)), vcombine_u16(load_l4(0), vdup_n_u16(0)))
                };
                highbd_dr_prediction_z2_small_x4_core::<4>(
                    upsample_above, upsample_left, dx, dy, load_a4, load_a4x2,
                    |idx, base, n| (
                        highbd_dr_prediction_z2_tbl_left_x4_from_x8(ld0, idx, base, n),
                        highbd_dr_prediction_z2_tbl_left_x4_from_x8(ld1, idx, base, n),
                    ),
                    |r, v| st_u16x4_uninit(row_mut_arr(&mut dst, r as usize), v),
                );
            }
            (4, 8) => {
                let (ld0, ld1) = if upsample_left != 0 {
                    (load_l8x2(-2), load_l8x2(-1))
                } else {
                    (uint16x8x2_t(load_l8(-1), vdupq_n_u16(0)), uint16x8x2_t(load_l8(0), vdupq_n_u16(0)))
                };
                highbd_dr_prediction_z2_small_x4_core::<8>(
                    upsample_above, upsample_left, dx, dy, load_a4, load_a4x2,
                    |idx, base, n| (
                        highbd_dr_prediction_z2_tbl_left_x4_from_x16(ld0, idx, base, n),
                        highbd_dr_prediction_z2_tbl_left_x4_from_x16(ld1, idx, base, n),
                    ),
                    |r, v| st_u16x4_uninit(row_mut_arr(&mut dst, r as usize), v),
                );
            }
            (8, 4) => {
                let (ld0, ld1) = if upsample_left != 0 {
                    (load_l8(-2), load_l8(-1))
                } else {
                    (vcombine_u16(load_l4(-1), vdup_n_u16(0)), vcombine_u16(load_l4(0), vdup_n_u16(0)))
                };
                highbd_dr_prediction_z2_small_x8_core::<4>(
                    upsample_above, upsample_left, dx, dy, load_a8, load_a8x2,
                    |idx, base, n| (
                        highbd_dr_prediction_z2_tbl_left_x8_from_x8(ld0, idx, base, n),
                        highbd_dr_prediction_z2_tbl_left_x8_from_x8(ld1, idx, base, n),
                    ),
                    |r, v| st_u16x8_uninit(row_mut_arr(&mut dst, r as usize), v),
                );
            }
            (8, 8) => {
                let (ld0, ld1) = if upsample_left != 0 {
                    (load_l8x2(-2), load_l8x2(-1))
                } else {
                    (uint16x8x2_t(load_l8(-1), vdupq_n_u16(0)), uint16x8x2_t(load_l8(0), vdupq_n_u16(0)))
                };
                highbd_dr_prediction_z2_small_x8_core::<8>(
                    upsample_above, upsample_left, dx, dy, load_a8, load_a8x2,
                    |idx, base, n| (
                        highbd_dr_prediction_z2_tbl_left_x8_from_x16(ld0, idx, base, n),
                        highbd_dr_prediction_z2_tbl_left_x8_from_x16(ld1, idx, base, n),
                    ),
                    |r, v| st_u16x8_uninit(row_mut_arr(&mut dst, r as usize), v),
                );
            }
            _ => unreachable!("unsupported small Z2 block dimensions ({bw}x{bh})"),
        }
    } else {
        match (bw, bh) {
            (4, 16) => highbd_dr_prediction_z2_wxh_core::<4, 16>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (8, 16) => highbd_dr_prediction_z2_wxh_core::<8, 16>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (8, 32) => highbd_dr_prediction_z2_wxh_core::<8, 32>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (16, 4) => highbd_dr_prediction_z2_wxh_core::<16, 4>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (16, 8) => highbd_dr_prediction_z2_wxh_core::<16, 8>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (16, 16) => highbd_dr_prediction_z2_wxh_core::<16, 16>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (16, 32) => highbd_dr_prediction_z2_wxh_core::<16, 32>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (16, 64) => highbd_dr_prediction_z2_wxh_core::<16, 64>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (32, 8) => highbd_dr_prediction_z2_wxh_core::<32, 8>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (32, 16) => highbd_dr_prediction_z2_wxh_core::<32, 16>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (32, 32) => highbd_dr_prediction_z2_wxh_core::<32, 32>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (32, 64) => highbd_dr_prediction_z2_wxh_core::<32, 64>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (64, 16) => highbd_dr_prediction_z2_wxh_core::<64, 16>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (64, 32) => highbd_dr_prediction_z2_wxh_core::<64, 32>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            (64, 64) => highbd_dr_prediction_z2_wxh_core::<64, 64>(&mut dst, above, ab, left, lb, upsample_above, upsample_left, dx, dy),
            _ => unreachable!("unsupported Z2 block dimensions ({bw}x{bh})"),
        }
    }
}

// Directional prediction, zone 2: 90 < angle < 180
// SAFETY: `dst` must be writable for `bh` rows of `bw` `u16`s separated by
// `stride` (valid AV1 `(bw, bh)` with `bh <= 64`, `dx > 0`, `dy > 0`), and
// `above`/`left` must be readable over:
// - when `bw <= 8 && bh <= 8`: `above` over `[-1, bw)` (`upsample_above == 0`)
//   or `[-2, 2 * bw - 1)` (`upsample_above != 0`), and `left` over `[-1, bh)`
//   (`upsample_left == 0`) or `[-2, 2 * bh - 1)` (`upsample_left != 0`);
// - when `bw > 8 || bh > 8` (`upsample_above == 0 && upsample_left == 0`):
//   `above` over `[-1, bw)` and `left` over `[-1, bh)` (with all gathered
//   `base_y` indices in `-1..bh - 1`).
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z2_neon(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u16,
    left: *const u16,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    let (ab, alen, lb, llen) = highbd_dr_z2_spans(bw, bh, upsample_above, upsample_left);
    let d = Plane2DMut::from_raw(dst.cast(), stride, bw as usize, bh as usize);
    let (a, l) = (core::slice::from_raw_parts(above.offset(ab), alen), core::slice::from_raw_parts(left.offset(lb), llen));
    highbd_dr_prediction_z2_plane(d, bw, bh, a, ab, l, lb, upsample_above, upsample_left, dx, dy);
}

// -----------------------------------------------------------------------------
// Z3

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_z3_step_x4<const LANE: i32, const SHIFT: i32>(
    iota: uint16x4_t,
    base: i32,
    in0: uint16x4_t,
    in1: uint16x4_t,
    s0: uint16x4_t,
    s1: uint16x4_t,
    max_base_y: i32,
    left_max: u16,
) -> uint16x4_t {
    let mut val = vmull_lane_u16::<LANE>(in0, s0);
    val = vmlal_lane_u16::<LANE>(val, in1, s1);
    let cmp = vadd_u16(iota, vdup_n_u16(base as u16));
    let res = vrshrn_n_u32::<SHIFT>(val);
    vbsl_u16(vclt_u16(cmp, vdup_n_u16(max_base_y as u16)), res, vdup_n_u16(left_max))
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_z3_step_x8<const LANE: i32, const SHIFT: i32>(
    in0: uint16x8_t,
    in1: uint16x8_t,
    s0: uint16x4_t,
    s1: uint16x4_t,
) -> uint16x8_t {
    let mut val_lo = vmull_lane_u16::<LANE>(vget_low_u16(in0), s0);
    val_lo = vmlal_lane_u16::<LANE>(val_lo, vget_low_u16(in1), s1);
    let mut val_hi = vmull_lane_u16::<LANE>(vget_high_u16(in0), s0);
    val_hi = vmlal_lane_u16::<LANE>(val_hi, vget_high_u16(in1), s1);
    vcombine_u16(vrshrn_n_u32::<SHIFT>(val_lo), vrshrn_n_u32::<SHIFT>(val_hi))
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z3_upsample0_core(
    bw: i32,
    bh: i32,
    dy: i32,
    left_max: u16,
    left: &[u16],
    mut store_x4: impl FnMut(i32, i32, uint16x4_t),
) {
    debug_assert!(bw % 4 == 0);
    debug_assert!(bh % 4 == 0);
    debug_assert!(dy > 0);

    let max_base_y = bw + bh - 1;
    let frac_bits = 6;
    let iota1x4 = vreinterpret_u16_s16(load_s16x4_arr(&IOTA1_S16_LO4));
    let shift_mask = vdup_n_u16(0x3e);

    if bh == 4 {
        let mut y = dy;
        let mut c = 0;
        loop {
            let shifts1 = vand_u16(vmla_n_u16(vdup_n_u16(y as u16), iota1x4, dy as u16), shift_mask);
            let shifts0 = vsub_u16(vdup_n_u16(64), shifts1);
            let base0 = y >> frac_bits;
            let base1 = (y + dy) >> frac_bits;
            let base2 = (y + 2 * dy) >> frac_bits;
            let base3 = (y + 3 * dy) >> frac_bits;
            let out0 = if base0 >= max_base_y {
                vdup_n_u16(left_max)
            } else {
                let (l00, l01) = dr_load_pair_x4(left, base0 as usize);
                highbd_dr_z3_step_x4::<0, 6>(iota1x4, base0, l00, l01, shifts0, shifts1, max_base_y, left_max)
            };
            let out1 = if base1 >= max_base_y {
                vdup_n_u16(left_max)
            } else {
                let (l10, l11) = dr_load_pair_x4(left, base1 as usize);
                highbd_dr_z3_step_x4::<1, 6>(iota1x4, base1, l10, l11, shifts0, shifts1, max_base_y, left_max)
            };
            let out2 = if base2 >= max_base_y {
                vdup_n_u16(left_max)
            } else {
                let (l20, l21) = dr_load_pair_x4(left, base2 as usize);
                highbd_dr_z3_step_x4::<2, 6>(iota1x4, base2, l20, l21, shifts0, shifts1, max_base_y, left_max)
            };
            let out3 = if base3 >= max_base_y {
                vdup_n_u16(left_max)
            } else {
                let (l30, l31) = dr_load_pair_x4(left, base3 as usize);
                highbd_dr_z3_step_x4::<3, 6>(iota1x4, base3, l30, l31, shifts0, shifts1, max_base_y, left_max)
            };
            let mut out = [out0, out1, out2, out3];
            transpose_u16_4x4(&mut out);
            store_x4(0, c, out[0]);
            store_x4(1, c, out[1]);
            store_x4(2, c, out[2]);
            store_x4(3, c, out[3]);
            y += 4 * dy;
            c += 4;
            if c >= bw {
                break;
            }
        }
    } else {
        // Bases past the edge clamp to the replicated last pixel, which the
        // weights (summing to 64) reproduce exactly.
        let edge = DrPaddedEdge::new(left, max_base_y as usize);
        let mut y = dy;
        let mut c = 0;
        loop {
            let mut r = 0;
            loop {
                let shifts1 = vand_u16(vmla_n_u16(vdup_n_u16(y as u16), iota1x4, dy as u16), shift_mask);
                let shifts0 = vsub_u16(vdup_n_u16(64), shifts1);
                let base0 = (y >> frac_bits) + r;
                let base1 = ((y + dy) >> frac_bits) + r;
                let base2 = ((y + 2 * dy) >> frac_bits) + r;
                let base3 = ((y + 3 * dy) >> frac_bits) + r;
                let l0 = edge.load_pair(base0 as usize);
                let out0 = highbd_dr_z3_step_x8::<0, 6>(l0.0, l0.1, shifts0, shifts1);
                let l1 = edge.load_pair(base1 as usize);
                let out1 = highbd_dr_z3_step_x8::<1, 6>(l1.0, l1.1, shifts0, shifts1);
                let l2 = edge.load_pair(base2 as usize);
                let out2 = highbd_dr_z3_step_x8::<2, 6>(l2.0, l2.1, shifts0, shifts1);
                let l3 = edge.load_pair(base3 as usize);
                let out3 = highbd_dr_z3_step_x8::<3, 6>(l3.0, l3.1, shifts0, shifts1);
                let mut out = [out0, out1, out2, out3];
                transpose_u16_4x8(&mut out);
                store_x4(r, c, vget_low_u16(out[0]));
                store_x4(r + 1, c, vget_low_u16(out[1]));
                store_x4(r + 2, c, vget_low_u16(out[2]));
                store_x4(r + 3, c, vget_low_u16(out[3]));
                store_x4(r + 4, c, vget_high_u16(out[0]));
                store_x4(r + 5, c, vget_high_u16(out[1]));
                store_x4(r + 6, c, vget_high_u16(out[2]));
                store_x4(r + 7, c, vget_high_u16(out[3]));
                r += 8;
                if r >= bh {
                    break;
                }
            }
            y += 4 * dy;
            c += 4;
            if c >= bw {
                break;
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z3_upsample1_core(
    bw: i32,
    bh: i32,
    dy: i32,
    left_max: u16,
    mut load_x4x2: impl FnMut(isize) -> uint16x4x2_t,
    mut load_x8x2: impl FnMut(isize) -> uint16x8x2_t,
    mut store_x4: impl FnMut(i32, i32, uint16x4_t),
) {
    debug_assert!(bw % 4 == 0);
    debug_assert!(bh % 4 == 0);
    debug_assert!(dy > 0);

    let max_base_y = (bw + bh - 1) << 1;
    let frac_bits = 5;
    let iota1x4 = vreinterpret_u16_s16(load_s16x4_arr(&IOTA1_S16_LO4));
    let iota2x4 = vget_low_u16(vreinterpretq_u16_s16(load_s16x8_arr(&IOTA2_S16)));
    let shift_mask = vdup_n_u16(0x1F);

    if bh == 4 {
        let mut y = dy;
        let mut c = 0;
        loop {
            let shifts1 = vand_u16(vmla_n_u16(vdup_n_u16(y as u16), iota1x4, dy as u16), shift_mask);
            let shifts0 = vsub_u16(vdup_n_u16(32), shifts1);
            let base0 = y >> frac_bits;
            let base1 = (y + dy) >> frac_bits;
            let base2 = (y + 2 * dy) >> frac_bits;
            let base3 = (y + 3 * dy) >> frac_bits;
            let l0 = load_x4x2(base0 as isize);
            let l1 = load_x4x2(base1 as isize);
            let l2 = load_x4x2(base2 as isize);
            let l3 = load_x4x2(base3 as isize);
            let out0 = highbd_dr_z3_step_x4::<0, 5>(iota2x4, base0, l0.0, l0.1, shifts0, shifts1, max_base_y, left_max);
            let out1 = highbd_dr_z3_step_x4::<1, 5>(iota2x4, base1, l1.0, l1.1, shifts0, shifts1, max_base_y, left_max);
            let out2 = highbd_dr_z3_step_x4::<2, 5>(iota2x4, base2, l2.0, l2.1, shifts0, shifts1, max_base_y, left_max);
            let out3 = highbd_dr_z3_step_x4::<3, 5>(iota2x4, base3, l3.0, l3.1, shifts0, shifts1, max_base_y, left_max);
            let mut out = [out0, out1, out2, out3];
            transpose_u16_4x4(&mut out);
            store_x4(0, c, out[0]);
            store_x4(1, c, out[1]);
            store_x4(2, c, out[2]);
            store_x4(3, c, out[3]);
            y += 4 * dy;
            c += 4;
            if c >= bw {
                break;
            }
        }
    } else {
        debug_assert!(bh % 8 == 0);
        let mut y = dy;
        let mut c = 0;
        loop {
            let mut r = 0;
            loop {
                let shifts1 = vand_u16(vmla_n_u16(vdup_n_u16(y as u16), iota1x4, dy as u16), shift_mask);
                let shifts0 = vsub_u16(vdup_n_u16(32), shifts1);
                let base0 = (y >> frac_bits) + (r * 2);
                let base1 = ((y + dy) >> frac_bits) + (r * 2);
                let base2 = ((y + 2 * dy) >> frac_bits) + (r * 2);
                let base3 = ((y + 3 * dy) >> frac_bits) + (r * 2);
                let l0 = load_x8x2(base0 as isize);
                let l1 = load_x8x2(base1 as isize);
                let l2 = load_x8x2(base2 as isize);
                let l3 = load_x8x2(base3 as isize);
                let out0 = highbd_dr_z3_step_x8::<0, 5>(l0.0, l0.1, shifts0, shifts1);
                let out1 = highbd_dr_z3_step_x8::<1, 5>(l1.0, l1.1, shifts0, shifts1);
                let out2 = highbd_dr_z3_step_x8::<2, 5>(l2.0, l2.1, shifts0, shifts1);
                let out3 = highbd_dr_z3_step_x8::<3, 5>(l3.0, l3.1, shifts0, shifts1);
                let mut out = [out0, out1, out2, out3];
                transpose_u16_4x8(&mut out);
                store_x4(r, c, vget_low_u16(out[0]));
                store_x4(r + 1, c, vget_low_u16(out[1]));
                store_x4(r + 2, c, vget_low_u16(out[2]));
                store_x4(r + 3, c, vget_low_u16(out[3]));
                store_x4(r + 4, c, vget_high_u16(out[0]));
                store_x4(r + 5, c, vget_high_u16(out[1]));
                store_x4(r + 6, c, vget_high_u16(out[2]));
                store_x4(r + 7, c, vget_high_u16(out[3]));
                r += 8;
                if r >= bh {
                    break;
                }
            }
            y += 4 * dy;
            c += 4;
            if c >= bw {
                break;
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z3_dispatch(
    bw: i32,
    bh: i32,
    upsample_left: i32,
    dy: i32,
    left: &[u16],
    load_l4x2: impl FnMut(isize) -> uint16x4x2_t,
    load_l8x2: impl FnMut(isize) -> uint16x8x2_t,
    store_x4: impl FnMut(i32, i32, uint16x4_t),
) {
    if upsample_left != 0 {
        let left_max = left[((bw + bh - 1) << 1) as usize];
        highbd_dr_prediction_z3_upsample1_core(bw, bh, dy, left_max, load_l4x2, load_l8x2, store_x4);
    } else {
        let left_max = left[(bw + bh - 1) as usize];
        highbd_dr_prediction_z3_upsample0_core(bw, bh, dy, left_max, left, store_x4);
    }
}

#[inline(always)]
fn highbd_dr_z3_left_len(bw: i32, bh: i32, upsample_left: i32, dy: i32) -> usize {
    if upsample_left == 0 {
        if bh == 4 { (bw + bh + 3) as usize } else { (bw + bh) as usize }
    } else {
        let a = 2 * (bw + bh - 1) + 1;
        let b = ((bw * dy) >> 5) + if bh == 4 { 8 } else { 2 * bh };
        a.max(b) as usize
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z3_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u16>>,
    bw: i32,
    bh: i32,
    left: &[u16],
    upsample_left: i32,
    dy: i32,
) {
    highbd_dr_prediction_z3_dispatch(
        bw,
        bh,
        upsample_left,
        dy,
        left,
        |o| ld2_u16_at(left, o as usize),
        |o| ld2q_u16_at(left, o as usize),
        |r, c, v| st_u16x4_uninit(row_mut_arr_at(&mut dst, r as usize, c as usize), v),
    );
}

// Directional prediction, zone 3: 180 < angle < 270
// SAFETY: `dst` must be writable for `bh` rows of `bw` `u16`s separated by
// `stride` (`bw`, `bh` multiples of 4, `dx == 1`, `dy > 0`), and `left` must be
// readable over `[0, highbd_dr_z3_left_len(bw, bh, upsample_left, dy))`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_highbd_dr_prediction_z3_neon(
    dst: *mut u16,
    stride: isize,
    bw: i32,
    bh: i32,
    _above: *const u16,
    left: *const u16,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    _bd: i32,
) {
    debug_assert!(bw % 4 == 0 && bh % 4 == 0 && dx == 1 && dy > 0);
    let d = Plane2DMut::from_raw(dst.cast(), stride, bw as usize, bh as usize);
    let l = core::slice::from_raw_parts(left, highbd_dr_z3_left_len(bw, bh, upsample_left, dy));
    highbd_dr_prediction_z3_plane(d, bw, bh, l, upsample_left, dy);
}

#[cfg(test)]
mod z2_tests {
    use super::*;

    /// The non-zero entries `(angle, derivative)` of `DR_INTRA_DERIVATIVE`.
    const DERIVATIVES: [(i32, i32); 27] = [
        (3, 1023), (6, 547), (9, 372), (14, 273), (17, 215), (20, 178), (23, 151), (26, 132),
        (29, 116), (32, 102), (36, 90), (39, 80), (42, 71), (45, 64), (48, 57), (51, 51), (54,
        45), (58, 40), (61, 35), (64, 31), (67, 27), (70, 23), (73, 19), (76, 15), (81, 11),
        (84, 7), (87, 3),
    ];

    /// One z2 pixel as the scalar predictor computes it without upsampling.
    /// `above` and `left` start at the corner pixel.
    fn z2_pixel(above: &[u16], left: &[u16], r: usize, c: usize, dx: i32, dy: i32) -> u16 {
        let (r, c) = (r as i32, c as i32);
        let x = (c << 6) - (r + 1) * dx;
        let (edge, pos) = if x >> 6 >= -1 {
            (above, x)
        } else {
            let y = (r << 6) - (c + 1) * dy;
            assert!(((y >> 6) + 1) < (left.len() - 1).min(Z2_MAX_LEFT_PAIRS) as i32);
            (left, y)
        };
        let slot = ((pos >> 6) + 1) as usize;
        let shift = ((pos & 0x3f) >> 1) as u32;
        ((u32::from(edge[slot]) * (32 - shift) + u32::from(edge[slot + 1]) * shift + 16) >> 5) as u16
    }

    /// Every z2 angle on every block size gathers only slots that
    /// `Z2LeftPairs` holds, and the output equals the scalar formula.
    #[test]
    fn z2_gather_slots_fit_every_block_size() {
        const SIZES: [(usize, usize); 19] = [
            (4, 4), (4, 8), (4, 16), (8, 4), (8, 8), (8, 16), (8, 32), (16, 4), (16, 8), (16, 16),
            (16, 32), (16, 64), (32, 8), (32, 16), (32, 32), (32, 64), (64, 16), (64, 32), (64, 64),
        ];
        let derivative = |angle| DERIVATIVES.iter().find(|d| d.0 == angle).map(|d| d.1);
        let mut angles = 0;
        for angle in 91..180 {
            let (Some(dx), Some(dy)) = (derivative(180 - angle), derivative(angle - 90)) else {
                continue;
            };
            angles += 1;
            for (w, h) in SIZES {
                // Exactly the readable spans, edge corner first.
                let above: Vec<u16> = (0..=w).map(|i| (i * 397 % 1024) as u16).collect();
                let left: Vec<u16> = (0..=h).map(|i| (1023 - i * 211 % 1024) as u16).collect();
                let mut simd = vec![0u16; w * h];
                // SAFETY: the output holds `h` rows of `w` pixels, and the
                // edges cover `[-1, w)` and `[-1, h)` around the passed pointers.
                unsafe {
                    av1_highbd_dr_prediction_z2_neon(
                        simd.as_mut_ptr(), w as isize, w as i32, h as i32,
                        above.as_ptr().add(1), left.as_ptr().add(1), 0, 0, dx, dy, 10,
                    );
                }
                let scalar: Vec<u16> = (0..w * h)
                    .map(|i| z2_pixel(&above, &left, i / w, i % w, dx, dy))
                    .collect();
                assert_eq!(simd, scalar, "{w}x{h} angle {angle}");
            }
        }
        assert_eq!(angles, 27);
    }
}

#[cfg(test)]
mod concurrent_plane_tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[derive(Clone, Copy)]
    struct SendMutPtr<T>(*mut T);
    // SAFETY: test threads access strictly disjoint column ranges of the shared buffer.
    unsafe impl<T> Send for SendMutPtr<T> {}

    #[test]
    fn miri_concurrent_neighbor_highbd_v_and_h_predictor() {
        const STRIDE: usize = 16;
        const H: usize = 4;
        let mut plane = vec![0u16; STRIDE * H];
        let above = [101u16, 202, 303, 404];
        let left = [505u16, 606, 707, 808];
        let base = plane.as_mut_ptr();
        let p0 = SendMutPtr(base);
        // SAFETY: `4 < STRIDE`, so `[4..8)` is in-bounds and disjoint from `[0..4)`.
        let p1 = SendMutPtr(unsafe { base.add(4) });
        let barrier = Arc::new(Barrier::new(2));

        let b0 = barrier.clone();
        let t0 = std::thread::spawn(move || {
            let p = p0;
            b0.wait();
            // SAFETY: thread exclusively writes columns `[0..4)` across `0..4`.
            unsafe {
                aom_highbd_v_predictor_4x4_neon(
                    p.0,
                    STRIDE as isize,
                    above.as_ptr(),
                    core::ptr::null(),
                    10,
                );
            }
        });

        let b1 = barrier;
        let t1 = std::thread::spawn(move || {
            let p = p1;
            b1.wait();
            // SAFETY: thread exclusively writes columns `[4..8)` across `0..4`.
            unsafe {
                aom_highbd_h_predictor_4x4_neon(
                    p.0,
                    STRIDE as isize,
                    core::ptr::null(),
                    left.as_ptr(),
                    10,
                );
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();

        for y in 0..H {
            assert_eq!(&plane[y * STRIDE..y * STRIDE + 4], &above);
            assert_eq!(&plane[y * STRIDE + 4..y * STRIDE + 8], &[left[y]; 4]);
        }
    }
}
