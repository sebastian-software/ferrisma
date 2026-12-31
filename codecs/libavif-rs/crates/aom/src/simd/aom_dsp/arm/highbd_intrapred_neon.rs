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
    let v = (a[0] as u64) | ((a[1] as u64) << 16) | ((a[2] as u64) << 32) | ((a[3] as u64) << 48);
    vreinterpret_u16_u64(vcreate_u64(v))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_u16x8_arr(a: &[u16; 8]) -> uint16x8_t {
    let lo = (a[0] as u64) | ((a[1] as u64) << 16) | ((a[2] as u64) << 32) | ((a[3] as u64) << 48);
    let hi = (a[4] as u64) | ((a[5] as u64) << 16) | ((a[6] as u64) << 32) | ((a[7] as u64) << 48);
    vreinterpretq_u16_u64(vcombine_u64(vcreate_u64(lo), vcreate_u64(hi)))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_s16x4_arr(a: &[i16; 4]) -> int16x4_t {
    let v = ((a[0] as u16) as u64)
        | (((a[1] as u16) as u64) << 16)
        | (((a[2] as u16) as u64) << 32)
        | (((a[3] as u16) as u64) << 48);
    vreinterpret_s16_u64(vcreate_u64(v))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_s16x8_arr(a: &[i16; 8]) -> int16x8_t {
    let lo = ((a[0] as u16) as u64)
        | (((a[1] as u16) as u64) << 16)
        | (((a[2] as u16) as u64) << 32)
        | (((a[3] as u16) as u64) << 48);
    let hi = ((a[4] as u16) as u64)
        | (((a[5] as u16) as u64) << 16)
        | (((a[6] as u16) as u64) << 32)
        | (((a[7] as u16) as u64) << 48);
    vreinterpretq_s16_u64(vcombine_u64(vcreate_u64(lo), vcreate_u64(hi)))
}

// -----------------------------------------------------------------------------
// DC

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dc_fill_rows<const W: usize, const H: usize>(
    dc4: uint16x4_t,
    dc8: uint16x8_t,
    mut store_4: impl FnMut(usize, uint16x4_t),
    mut store_8: impl FnMut(usize, usize, uint16x8_t),
) {
    if W == 4 {
        for r in 0..H {
            store_4(r, dc4);
        }
    } else {
        for r in 0..H {
            let mut c = 0;
            while c < W {
                store_8(r, c, dc8);
                c += 8;
            }
        }
    }
}

// SAFETY: `dst` must be writable for `H` rows of `W` `u16`s separated by `stride`.
#[inline(always)]
unsafe fn highbd_dc_store_x4<const H: usize>(dst: *mut u16, stride: isize, dc: uint16x4_t) {
    highbd_dc_fill_rows::<4, H>(
        dc,
        vdupq_n_u16(0),
        |r, v| vst1_u16(dst.offset(r as isize * stride), v),
        |_, _, _| {},
    );
}

// SAFETY: `dst` must be writable for `H` rows of `W` (`8`/`16`/`32`/`64`) `u16`s separated by `stride`.
#[inline(always)]
unsafe fn highbd_dc_store_x8<const W: usize, const H: usize>(dst: *mut u16, stride: isize, dc: uint16x8_t) {
    highbd_dc_fill_rows::<W, H>(
        vdup_n_u16(0),
        dc,
        |_, _| {},
        |r, c, v| vst1q_u16(dst.offset(r as isize * stride).add(c), v),
    );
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

// SAFETY: `ptr` must be readable for `N` `u16`s.
#[inline(always)]
unsafe fn highbd_dc_load_partial_sum<const N: usize>(ptr: *const u16) -> uint16x8_t {
    highbd_dc_partial_sum_dispatch::<N>(|| vld1_u16(ptr), |i| vld1q_u16(ptr.add(i)))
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

// SAFETY: `ptr` must be readable for `N` `u16`s.
#[inline(always)]
unsafe fn highbd_dc_load_sum<const N: usize>(ptr: *const u16) -> uint32x4_t {
    highbd_dc_sum_dispatch::<N>(|| vld1_u16(ptr), |i| vld1q_u16(ptr.add(i)))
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
            let dc = highbd_dc_square::<$shift>(
                highbd_dc_load_partial_sum::<$n>(above),
                highbd_dc_load_partial_sum::<$n>(left),
            );
            highbd_dc_store_x8::<$n, $n>(dst, stride, dc);
        }
    };
}

// SAFETY: `above` and `left` must be readable for 4 `u16`s; `dst` must be
// writable for 4 rows of 4 `u16`s separated by `stride`.
pub unsafe extern "C-unwind" fn aom_highbd_dc_predictor_4x4_neon(
    dst: *mut u16,
    stride: isize,
    above: *const u16,
    left: *const u16,
    _bd: i32,
) {
    highbd_dc_store_x4::<4>(dst, stride, highbd_dc_4x4(vld1_u16(above), vld1_u16(left)));
}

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
macro_rules! highbd_dc_predictor_rect {
    ($name:ident, 4, $h:literal, $shift:literal, $mult:ident) => {
        // SAFETY: `above` must be readable for 4 `u16`s, `left` for `$h`
        // `u16`s, and `dst` writable for `$h` rows of 4 `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let dc = highbd_dc_rect_x4(
                highbd_dc_load_partial_sum::<4>(above),
                highbd_dc_load_partial_sum::<$h>(left),
                4, $h, $shift, $mult,
            );
            highbd_dc_store_x4::<$h>(dst, stride, dc);
        }
    };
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
            let dc = highbd_dc_rect_x8(
                highbd_dc_load_partial_sum::<$w>(above),
                highbd_dc_load_partial_sum::<$h>(left),
                $w, $h, $shift, $mult,
            );
            highbd_dc_store_x8::<$w, $h>(dst, stride, dc);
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

// #define HIGHBD_DC_PREDICTOR_128(w, h, q)
macro_rules! highbd_dc_predictor_128 {
    ($name:ident, 4, $h:literal) => {
        // SAFETY: `dst` must be writable for `$h` rows of 4 `u16`s separated by `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, _above: *const u16, _left: *const u16, bd: i32,
        ) {
            highbd_dc_store_x4::<$h>(dst, stride, vdup_n_u16((0x80 << (bd - 8)) as u16));
        }
    };
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: `dst` must be writable for `$h` rows of `$w` `u16`s separated by `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, _above: *const u16, _left: *const u16, bd: i32,
        ) {
            highbd_dc_store_x8::<$w, $h>(dst, stride, vdupq_n_u16((0x80 << (bd - 8)) as u16));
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

// #define DC_PREDICTOR_LEFT(w, h, shift, q)
macro_rules! dc_predictor_left {
    ($name:ident, 4, $h:literal, $shift:literal) => {
        // SAFETY: `left` must be readable for `$h` `u16`s, and `dst` writable
        // for `$h` rows of 4 `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, _above: *const u16, left: *const u16, _bd: i32,
        ) {
            highbd_dc_store_x4::<$h>(dst, stride, highbd_dc_from_sum_x4::<$shift>(highbd_dc_load_sum::<$h>(left)));
        }
    };
    ($name:ident, $w:literal, $h:literal, $shift:literal) => {
        // SAFETY: `left` must be readable for `$h` `u16`s, and `dst` writable
        // for `$h` rows of `$w` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, _above: *const u16, left: *const u16, _bd: i32,
        ) {
            highbd_dc_store_x8::<$w, $h>(dst, stride, highbd_dc_from_sum_x8::<$shift>(highbd_dc_load_sum::<$h>(left)));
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
    ($name:ident, 4, $h:literal, $shift:literal) => {
        // SAFETY: `above` must be readable for 4 `u16`s, and `dst` writable
        // for `$h` rows of 4 `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, above: *const u16, _left: *const u16, _bd: i32,
        ) {
            highbd_dc_store_x4::<$h>(dst, stride, highbd_dc_from_sum_x4::<$shift>(highbd_dc_load_sum::<4>(above)));
        }
    };
    ($name:ident, $w:literal, $h:literal, $shift:literal) => {
        // SAFETY: `above` must be readable for `$w` `u16`s, and `dst` writable
        // for `$h` rows of `$w` `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16, stride: isize, above: *const u16, _left: *const u16, _bd: i32,
        ) {
            highbd_dc_store_x8::<$w, $h>(dst, stride, highbd_dc_from_sum_x8::<$shift>(highbd_dc_load_sum::<$w>(above)));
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
fn highbd_v_dispatch<const W: usize, const N: usize, const H: usize>(
    mut load_4: impl FnMut() -> uint16x4_t,
    mut load_8: impl FnMut(usize) -> uint16x8_t,
    mut store_4: impl FnMut(usize, uint16x4_t),
    mut store_8: impl FnMut(usize, usize, uint16x8_t),
) {
    if W == 4 {
        let row = load_4();
        for r in (0..H).step_by(2) {
            store_4(r, row);
            store_4(r + 1, row);
        }
    } else {
        let row: [uint16x8_t; N] = core::array::from_fn(|i| load_8(i * 8));
        for r in (0..H).step_by(2) {
            for (i, &v) in row.iter().enumerate() {
                store_8(r, i * 8, v);
                store_8(r + 1, i * 8, v);
            }
        }
    }
}

macro_rules! highbd_v_nxm {
    ($name:ident, 4, $h:literal) => {
        // SAFETY: `above` must be readable for 4 `u16`s, and `dst`
        // writable for `$h` rows of 4 `u16`s at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            _left: *const u16,
            _bd: i32,
        ) {
            highbd_v_dispatch::<4, 1, $h>(
                || vld1_u16(above),
                |_| vdupq_n_u16(0),
                |r, v| vst1_u16(dst.offset(r as isize * stride), v),
                |_, _, _| {},
            );
        }
    };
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
            highbd_v_dispatch::<$w, { $w / 8 }, $h>(
                || vdup_n_u16(0),
                |c| vld1q_u16(above.add(c)),
                |_, _| {},
                |r, c, v| vst1q_u16(dst.offset(r as isize * stride).add(c), v),
            );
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
fn highbd_h_store_4rows<const W: usize>(
    row_base: usize,
    left: uint16x4_t,
    store_4: &mut impl FnMut(usize, uint16x4_t),
    store_8: &mut impl FnMut(usize, usize, uint16x8_t),
) {
    if W == 4 {
        store_4(row_base, vdup_lane_u16::<0>(left));
        store_4(row_base + 1, vdup_lane_u16::<1>(left));
        store_4(row_base + 2, vdup_lane_u16::<2>(left));
        store_4(row_base + 3, vdup_lane_u16::<3>(left));
    } else {
        let rows = [
            vdupq_lane_u16::<0>(left),
            vdupq_lane_u16::<1>(left),
            vdupq_lane_u16::<2>(left),
            vdupq_lane_u16::<3>(left),
        ];
        for (dr, &v) in rows.iter().enumerate() {
            let mut c = 0;
            while c < W {
                store_8(row_base + dr, c, v);
                c += 8;
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_h_dispatch<const W: usize, const H: usize>(
    mut load_4: impl FnMut() -> uint16x4_t,
    mut load_8: impl FnMut(usize) -> uint16x8_t,
    mut store_4: impl FnMut(usize, uint16x4_t),
    mut store_8: impl FnMut(usize, usize, uint16x8_t),
) {
    if H == 4 {
        highbd_h_store_4rows::<W>(0, load_4(), &mut store_4, &mut store_8);
    } else if H == 8 {
        let l = load_8(0);
        highbd_h_store_4rows::<W>(0, vget_low_u16(l), &mut store_4, &mut store_8);
        highbd_h_store_4rows::<W>(4, vget_high_u16(l), &mut store_4, &mut store_8);
    } else {
        for g in 0..(H / 16) {
            let l0 = load_8(g * 16);
            let l1 = load_8(g * 16 + 8);
            highbd_h_store_4rows::<W>(g * 16, vget_low_u16(l0), &mut store_4, &mut store_8);
            highbd_h_store_4rows::<W>(g * 16 + 4, vget_high_u16(l0), &mut store_4, &mut store_8);
            highbd_h_store_4rows::<W>(g * 16 + 8, vget_low_u16(l1), &mut store_4, &mut store_8);
            highbd_h_store_4rows::<W>(g * 16 + 12, vget_high_u16(l1), &mut store_4, &mut store_8);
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
            highbd_h_dispatch::<$w, $h>(
                || vld1_u16(left),
                |off| vld1q_u16(left.add(off)),
                |r, v| vst1_u16(dst.offset(r as isize * stride), v),
                |r, c, v| vst1q_u16(dst.offset(r as isize * stride).add(c), v),
            );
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
fn highbd_paeth_4or8_x_h_core<const H: usize>(
    top: uint16x8_t,
    top_left_val: u16,
    left_column: &[u16; H],
    mut store_row: impl FnMut(usize, uint16x8_t),
) {
    let top_left = vdupq_n_u16(top_left_val);
    let top_left_x2 = vdupq_n_u16((top_left_val as i32 + top_left_val as i32) as u16);

    for (y, &left_val) in left_column.iter().enumerate() {
        let left = vdupq_n_u16(left_val);
        let top_dist = vabdq_u16(left, top_left);
        let result = paeth_vec(top, left, top_left, top_left_x2, top_dist);
        store_row(y, result);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_paeth_wide_x_h_core<const N: usize, const H: usize>(
    top: [uint16x8_t; N],
    top_left_val: u16,
    left_column: &[u16; H],
    mut store_chunk: impl FnMut(usize, usize, uint16x8_t),
) {
    let top_left = vdupq_n_u16(top_left_val);
    let top_left_x2 = vdupq_n_u16((top_left_val as i32 + top_left_val as i32) as u16);

    for (y, &left_val) in left_column.iter().enumerate() {
        let left = vdupq_n_u16(left_val);
        let top_dist = vabdq_u16(left, top_left);
        for (i, &t) in top.iter().enumerate() {
            let result = paeth_vec(t, left, top_left, top_left_x2, top_dist);
            store_chunk(y, i * 8, result);
        }
    }
}

// SAFETY: `top_row` must be readable at `-1..W`, `left_column` readable for `H`
// `u16`s, `dst` writable for `H` rows of `W` `u16`s at `stride`, and `dst` must
// not overlap `left_column`.
#[inline(always)]
unsafe fn highbd_paeth_4_x_h_neon<const H: usize>(
    dst: *mut u16,
    stride: isize,
    top_row: *const u16,
    left_column: *const u16,
) {
    let top_left = *top_row.offset(-1);
    let top = vcombine_u16(vld1_u16(top_row), vdup_n_u16(0));
    let left = &*(left_column as *const [u16; H]);
    highbd_paeth_4or8_x_h_core(top, top_left, left, |y, res| {
        vst1_u16(dst.offset(y as isize * stride), vget_low_u16(res));
    });
}

// SAFETY: `top_row` must be readable at `-1..8`, `left_column` readable for `H`
// `u16`s, `dst` writable for `H` rows of 8 `u16`s at `stride`, and `dst` must
// not overlap `left_column`.
#[inline(always)]
unsafe fn highbd_paeth_8_x_h_neon<const H: usize>(
    dst: *mut u16,
    stride: isize,
    top_row: *const u16,
    left_column: *const u16,
) {
    let top_left = *top_row.offset(-1);
    let top = vld1q_u16(top_row);
    let left = &*(left_column as *const [u16; H]);
    highbd_paeth_4or8_x_h_core(top, top_left, left, |y, res| {
        vst1q_u16(dst.offset(y as isize * stride), res);
    });
}

// SAFETY: `top_row` must be readable at `-1..(N * 8)`, `left_column` readable
// for `H` `u16`s, `dst` writable for `H` rows of `N * 8` `u16`s at `stride`,
// and `dst` must not overlap `left_column`.
#[inline(always)]
unsafe fn highbd_paeth_wide_x_h_neon<const N: usize, const H: usize>(
    dst: *mut u16,
    stride: isize,
    top_row: *const u16,
    left_column: *const u16,
) {
    let top_left = *top_row.offset(-1);
    let top: [uint16x8_t; N] = core::array::from_fn(|i| vld1q_u16(top_row.add(i * 8)));
    let left = &*(left_column as *const [u16; H]);
    highbd_paeth_wide_x_h_core(top, top_left, left, |y, x, res| {
        vst1q_u16(dst.offset(y as isize * stride).add(x), res);
    });
}

macro_rules! highbd_paeth_4or8_nxm {
    ($name:ident, $helper:ident, $h:literal) => {
        // SAFETY: `above` must be readable at `-1..W`, `left` readable for `$h`
        // `u16`s, `dst` writable for `$h` rows of width `W` at `stride`, and
        // `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            $helper::<$h>(dst, stride, above, left);
        }
    };
}

macro_rules! highbd_paeth_wide_nxm {
    ($name:ident, $n:literal, $h:literal) => {
        // SAFETY: `above` must be readable at `-1..($n * 8)`, `left` readable
        // for `$h` `u16`s, `dst` writable for `$h` rows of `$n * 8` `u16`s at
        // `stride`, and `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            highbd_paeth_wide_x_h_neon::<$n, $h>(dst, stride, above, left);
        }
    };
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

macro_rules! highbd_smooth_4xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        // SAFETY: `above` must be readable for 4 `u16`s, `left` readable for
        // `$h` `u16`s, `dst` writable for `$h` rows of 4 `u16`s at `y_stride`,
        // and `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let top_v = vld1_u16(above);
            let top_right = *above.add(3);
            let left_arr = &*(left as *const [u16; $h]);
            highbd_smooth_4xh_core(top_v, top_right, left_arr, &$wy, |y, pred| {
                vst1_u16(dst.offset(y as isize * y_stride), pred);
            });
        }
    };
}

macro_rules! highbd_smooth_8xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        // SAFETY: `above` must be readable for 8 `u16`s, `left` readable for
        // `$h` `u16`s, `dst` writable for `$h` rows of 8 `u16`s at `y_stride`,
        // and `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let top_vals = uint16x4x2_t(vld1_u16(above), vld1_u16(above.add(4)));
            let top_right = *above.add(7);
            let left_arr = &*(left as *const [u16; $h]);
            highbd_smooth_8xh_core(top_vals, top_right, left_arr, &$wy, |y, lo, hi| {
                let row = dst.offset(y as isize * y_stride);
                vst1_u16(row, lo);
                vst1_u16(row.add(4), hi);
            });
        }
    };
}

macro_rules! highbd_smooth_wide_entry {
    ($name:ident, $n:literal, $w_quads:literal, $w:literal, $wx:ident, $h:literal, $wy:ident) => {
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
            let top_right = *above.add($w - 1);
            let left_arr = &*(left as *const [u16; $h]);
            highbd_smooth_wide_core::<$n, $w_quads, $h>(
                top_right,
                left_arr,
                &$wx,
                &$wy,
                |x| uint16x4x2_t(vld1_u16(above.add(x)), vld1_u16(above.add(x + 4))),
                |y, x, lo, hi| {
                    let p = dst.offset(y as isize * y_stride).add(x);
                    vst1_u16(p, lo);
                    vst1_u16(p.add(4), hi);
                },
            );
        }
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

macro_rules! highbd_smooth_v_4xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        // SAFETY: `above` must be readable for 4 `u16`s, `left` readable at
        // `$h - 1`, and `dst` writable for `$h` rows of 4 `u16`s at `y_stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let top_v = vld1_u16(above);
            let bottom_left = *left.add($h - 1);
            highbd_smooth_v_4xh_core(top_v, bottom_left, &$wy, |y, pred| {
                vst1_u16(dst.offset(y as isize * y_stride), pred);
            });
        }
    };
}

macro_rules! highbd_smooth_v_8xh_entry {
    ($name:ident, $h:literal, $wy:ident) => {
        // SAFETY: `above` must be readable for 8 `u16`s, `left` readable at
        // `$h - 1`, and `dst` writable for `$h` rows of 8 `u16`s at `y_stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let top_low = vld1_u16(above);
            let top_high = vld1_u16(above.add(4));
            let bottom_left = *left.add($h - 1);
            highbd_smooth_v_8xh_core(top_low, top_high, bottom_left, &$wy, |y, lo, hi| {
                let row = dst.offset(y as isize * y_stride);
                vst1_u16(row, lo);
                vst1_u16(row.add(4), hi);
            });
        }
    };
}

macro_rules! highbd_smooth_v_wide_entry {
    ($name:ident, $n:literal, $h:literal, $wy:ident) => {
        // SAFETY: `above` must be readable for `$n * 8` `u16`s, `left` readable
        // at `$h - 1`, and `dst` writable for `$h` rows of `$n * 8` `u16`s at
        // `y_stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let top_vals: [uint16x4x2_t; $n] = core::array::from_fn(|i| {
                let x = i * 8;
                uint16x4x2_t(vld1_u16(above.add(x)), vld1_u16(above.add(x + 4)))
            });
            let bottom_left = *left.add($h - 1);
            highbd_smooth_v_wide_core::<$n, $h>(top_vals, bottom_left, &$wy, |y, x, lo, hi| {
                let p = dst.offset(y as isize * y_stride).add(x);
                vst1_u16(p, lo);
                vst1_u16(p.add(4), hi);
            });
        }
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

macro_rules! highbd_smooth_h_4xh_entry {
    ($name:ident, $h:literal) => {
        // SAFETY: `above` must be readable at index 3, `left` readable for `$h`
        // `u16`s, `dst` writable for `$h` rows of 4 `u16`s at `y_stride`, and
        // `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let top_right = *above.add(3);
            let left_arr = &*(left as *const [u16; $h]);
            highbd_smooth_h_4xh_core(top_right, left_arr, |y, pred| {
                vst1_u16(dst.offset(y as isize * y_stride), pred);
            });
        }
    };
}

macro_rules! highbd_smooth_h_8xh_entry {
    ($name:ident, $h:literal) => {
        // SAFETY: `above` must be readable at index 7, `left` readable for `$h`
        // `u16`s, `dst` writable for `$h` rows of 8 `u16`s at `y_stride`, and
        // `dst` must not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u16,
            y_stride: isize,
            above: *const u16,
            left: *const u16,
            _bd: i32,
        ) {
            let top_right = *above.add(7);
            let left_arr = &*(left as *const [u16; $h]);
            highbd_smooth_h_8xh_core(top_right, left_arr, |y, lo, hi| {
                let row = dst.offset(y as isize * y_stride);
                vst1_u16(row, lo);
                vst1_u16(row.add(4), hi);
            });
        }
    };
}

macro_rules! highbd_smooth_h_wide_entry {
    ($name:ident, $n:literal, $w_quads:literal, $w:literal, $wx:ident, $h:literal) => {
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
            let top_right = *above.add($w - 1);
            let left_arr = &*(left as *const [u16; $h]);
            highbd_smooth_h_wide_core::<$n, $w_quads, $h>(top_right, left_arr, &$wx, |y, x, lo, hi| {
                let p = dst.offset(y as isize * y_stride).add(x);
                vst1_u16(p, lo);
                vst1_u16(p.add(4), hi);
            });
        }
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

#[rustfmt::skip]
const K_LOAD_MAX_SHUFFLES: [[u8; 16]; 8] = [
    [14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15],
    [12, 13, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15],
    [10, 11, 12, 13, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15],
    [ 8,  9, 10, 11, 12, 13, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15],
    [ 6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 14, 15, 14, 15, 14, 15],
    [ 4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 14, 15, 14, 15],
    [ 2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 14, 15],
    [ 0,  1,  2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15],
];

#[inline]
#[target_feature(enable = "neon")]
fn zn_shuffle_masked(src: uint16x8_t, shuffle_idx: i32) -> uint16x8_t {
    debug_assert!((0..8).contains(&shuffle_idx));
    let shuffle = load_u8x16_arr(&K_LOAD_MAX_SHUFFLES[(shuffle_idx as usize) & 7]);
    vreinterpretq_u16_u8(vqtbl1q_u8(vreinterpretq_u8_u16(src), shuffle))
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z1_upsample0_core(
    bw: i32,
    bh: i32,
    dx: i32,
    above_max: u16,
    mut load_x4: impl FnMut(isize) -> uint16x4_t,
    mut load_x8: impl FnMut(isize) -> uint16x8_t,
    mut store_x4: impl FnMut(i32, uint16x4_t),
    mut store_x8: impl FnMut(i32, i32, uint16x8_t),
    mut fill_row: impl FnMut(i32, u16),
) {
    debug_assert!(bw % 4 == 0);
    debug_assert!(bh % 4 == 0);
    debug_assert!(dx > 0);

    let max_base_x = (bw + bh) - 1;
    let iota1x4 = load_s16x4_arr(&IOTA1_S16_LO4);

    let mut x = dx;
    let mut r = 0;
    loop {
        let base = x >> 6;
        if base >= max_base_x {
            for rr in r..bh {
                fill_row(rr, above_max);
            }
            return;
        }

        // The C implementation of the z1 predictor when not upsampling uses:
        // ((x & 0x3f) >> 1)
        // The right shift is unnecessary here since we instead shift by +1 later,
        // so adjust the mask to 0x3e to ensure we don't consider the extra bit.
        let shift = x & 0x3e;

        if bw == 4 {
            let a0 = load_x4(base as isize);
            let a1 = load_x4(base as isize + 1);
            let val = highbd_dr_z1_apply_shift_x4(a0, a1, shift);
            let cmp = vcgt_s16(vdup_n_s16((max_base_x - base) as i16), iota1x4);
            let res = vbsl_u16(cmp, val, vdup_n_u16(above_max));
            store_x4(r, res);
        } else {
            let mut c = 0;
            loop {
                let a0: uint16x8_t;
                let a1: uint16x8_t;
                if base + c >= max_base_x {
                    a1 = vdupq_n_u16(above_max);
                    a0 = a1;
                } else {
                    if base + c + 7 >= max_base_x {
                        let shuffle_idx = max_base_x - base - c;
                        a0 = zn_shuffle_masked(load_x8((max_base_x - 7) as isize), shuffle_idx);
                    } else {
                        a0 = load_x8((base + c) as isize);
                    }
                    if base + c + 8 >= max_base_x {
                        let shuffle_idx = max_base_x - base - c - 1;
                        a1 = zn_shuffle_masked(load_x8((max_base_x - 7) as isize), shuffle_idx);
                    } else {
                        a1 = load_x8((base + c + 1) as isize);
                    }
                }

                store_x8(r, c, highbd_dr_z1_apply_shift_x8(a0, a1, shift));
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

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z1_upsample1_core(
    bw: i32,
    bh: i32,
    dx: i32,
    above_max: u16,
    mut load_x4x2: impl FnMut(isize) -> uint16x4x2_t,
    mut load_x8x2: impl FnMut(isize) -> uint16x8x2_t,
    mut store_x4: impl FnMut(i32, uint16x4_t),
    mut store_x8: impl FnMut(i32, i32, uint16x8_t),
    mut fill_row: impl FnMut(i32, u16),
) {
    debug_assert!(bw % 4 == 0);
    debug_assert!(bh % 4 == 0);
    debug_assert!(dx > 0);

    let max_base_x = ((bw + bh) - 1) << 1;
    let iota2x8 = load_s16x8_arr(&IOTA2_S16);
    let iota2x4 = vget_low_s16(iota2x8);

    let mut x = dx;
    let mut r = 0;
    loop {
        let base = x >> 5;
        if base >= max_base_x {
            for rr in r..bh {
                fill_row(rr, above_max);
            }
            return;
        }

        // The C implementation of the z1 predictor when upsampling uses:
        // (((x << 1) & 0x3f) >> 1)
        // The right shift is unnecessary here since we instead shift by +1 later,
        // so adjust the mask to 0x3e to ensure we don't consider the extra bit.
        let shift = (x << 1) & 0x3e;

        if bw == 4 {
            let a01 = load_x4x2(base as isize);
            let val = highbd_dr_z1_apply_shift_x4(a01.0, a01.1, shift);
            let cmp = vcgt_s16(vdup_n_s16((max_base_x - base) as i16), iota2x4);
            let res = vbsl_u16(cmp, val, vdup_n_u16(above_max));
            store_x4(r, res);
        } else {
            let mut c = 0;
            loop {
                let a01 = load_x8x2((base + 2 * c) as isize);
                let val = highbd_dr_z1_apply_shift_x8(a01.0, a01.1, shift);
                let cmp = vcgtq_s16(vdupq_n_s16((max_base_x - base - 2 * c) as i16), iota2x8);
                let res = vbslq_u16(cmp, val, vdupq_n_u16(above_max));
                store_x8(r, c, res);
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

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z1_dispatch(
    bw: i32,
    bh: i32,
    upsample_above: i32,
    dx: i32,
    mut load_a1: impl FnMut(isize) -> u16,
    load_a4: impl FnMut(isize) -> uint16x4_t,
    load_a8: impl FnMut(isize) -> uint16x8_t,
    load_a4x2: impl FnMut(isize) -> uint16x4x2_t,
    load_a8x2: impl FnMut(isize) -> uint16x8x2_t,
    store_x4: impl FnMut(i32, uint16x4_t),
    store_x8: impl FnMut(i32, i32, uint16x8_t),
    fill_row: impl FnMut(i32, u16),
) {
    if upsample_above != 0 {
        let max_base_x = ((bw + bh) - 1) << 1;
        let above_max = load_a1(max_base_x as isize);
        highbd_dr_prediction_z1_upsample1_core(bw, bh, dx, above_max, load_a4x2, load_a8x2, store_x4, store_x8, fill_row);
    } else {
        let max_base_x = (bw + bh) - 1;
        let above_max = load_a1(max_base_x as isize);
        highbd_dr_prediction_z1_upsample0_core(bw, bh, dx, above_max, load_a4, load_a8, store_x4, store_x8, fill_row);
    }
}

// Directional prediction, zone 1: 0 < angle < 90
// SAFETY: `dst` must be writable for `bh` rows of `bw` `u16`s separated by
// `stride` (`bw`, `bh` multiples of 4, `dx > 0`, `dy == 1`), and `above` must
// be readable over:
// - `[0, bw + bh + 3)` when `upsample_above == 0` and `bw == 4`,
// - `[0, bw + bh)` when `upsample_above == 0` and `bw >= 8`,
// - `[0, 2 * (bw + bh - 1) + 7)` when `upsample_above != 0` and `bw == 4`,
// - `[0, 2 * (bw + bh - 1) + 2 * bw - 1)` when `upsample_above != 0` and
//   `bw >= 8`.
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
    let _ = dy;
    highbd_dr_prediction_z1_dispatch(
        bw,
        bh,
        upsample_above,
        dx,
        |o| *above.offset(o),
        |o| vld1_u16(above.offset(o)),
        |o| vld1q_u16(above.offset(o)),
        |o| vld2_u16(above.offset(o)),
        |o| vld2q_u16(above.offset(o)),
        |r, v| vst1_u16(dst.offset(r as isize * stride), v),
        |r, c, v| vst1q_u16(dst.offset(r as isize * stride + c as isize), v),
        |r, val| {
            let row = dst.offset(r as isize * stride);
            for c in 0..bw as usize { *row.add(c) = val; }
        },
    );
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

#[inline]
#[target_feature(enable = "neon")]
fn highbd_dr_prediction_z2_gather_left_x4(
    indices: int16x4_t,
    n: i32,
    mut load_pair: impl FnMut(isize) -> u32,
) -> uint16x4x2_t {
    debug_assert!(n > 0);
    debug_assert!(n <= 4);
    let mut ret0_u32 = vdup_n_u32(0);
    let mut ret1_u32 = vdup_n_u32(0);

    let indices0123: u64 = vget_lane_u64::<0>(vreinterpret_u64_s16(indices));
    let idx0 = (indices0123 & 0xffff) as i16 as isize;
    let idx1 = ((indices0123 >> 16) & 0xffff) as i16 as isize;
    let idx2 = ((indices0123 >> 32) & 0xffff) as i16 as isize;
    let idx3 = ((indices0123 >> 48) & 0xffff) as i16 as isize;

    ret0_u32 = vset_lane_u32::<0>(load_pair(idx0), ret0_u32);
    if n > 1 {
        ret0_u32 = vset_lane_u32::<1>(load_pair(idx1), ret0_u32);
        if n > 2 {
            ret1_u32 = vset_lane_u32::<0>(load_pair(idx2), ret1_u32);
            if n > 3 {
                ret1_u32 = vset_lane_u32::<1>(load_pair(idx3), ret1_u32);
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
    mut load_pair: impl FnMut(isize) -> u32,
) -> uint16x8x2_t {
    debug_assert!(n > 0);
    debug_assert!(n <= 8);
    let mut ret0_u32 = vdupq_n_u32(0);
    let mut ret1_u32 = vdupq_n_u32(0);

    let indices0123: u64 = vgetq_lane_u64::<0>(vreinterpretq_u64_s16(indices));
    let indices4567: u64 = vgetq_lane_u64::<1>(vreinterpretq_u64_s16(indices));
    let idx0 = (indices0123 & 0xffff) as i16 as isize;
    let idx1 = ((indices0123 >> 16) & 0xffff) as i16 as isize;
    let idx2 = ((indices0123 >> 32) & 0xffff) as i16 as isize;
    let idx3 = ((indices0123 >> 48) & 0xffff) as i16 as isize;
    let idx4 = (indices4567 & 0xffff) as i16 as isize;
    let idx5 = ((indices4567 >> 16) & 0xffff) as i16 as isize;
    let idx6 = ((indices4567 >> 32) & 0xffff) as i16 as isize;
    let idx7 = ((indices4567 >> 48) & 0xffff) as i16 as isize;

    ret0_u32 = vsetq_lane_u32::<0>(load_pair(idx0), ret0_u32);
    if n > 1 {
        ret0_u32 = vsetq_lane_u32::<1>(load_pair(idx1), ret0_u32);
        if n > 2 {
            ret0_u32 = vsetq_lane_u32::<2>(load_pair(idx2), ret0_u32);
            if n > 3 {
                ret0_u32 = vsetq_lane_u32::<3>(load_pair(idx3), ret0_u32);
                if n > 4 {
                    ret1_u32 = vsetq_lane_u32::<0>(load_pair(idx4), ret1_u32);
                    if n > 5 {
                        ret1_u32 = vsetq_lane_u32::<1>(load_pair(idx5), ret1_u32);
                        if n > 6 {
                            ret1_u32 = vsetq_lane_u32::<2>(load_pair(idx6), ret1_u32);
                            if n > 7 {
                                ret1_u32 = vsetq_lane_u32::<3>(load_pair(idx7), ret1_u32);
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
    mut load_above_x4: impl FnMut(isize) -> uint16x4_t,
    load_left_pair: impl FnMut(isize) -> u32,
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
        let base_x = x0 >> 6;
        let a0 = load_above_x4(base_x as isize);
        let a1 = load_above_x4(base_x as isize + 1);
        highbd_dr_prediction_z2_apply_shift_x4(a0, a1, shift_x0123)
    } else if base_shift < 4 {
        let l01 = highbd_dr_prediction_z2_gather_left_x4(base_y0123, base_shift, load_left_pair);
        let out16_y = highbd_dr_prediction_z2_apply_shift_x4(l01.0, l01.1, shift_y0123);
        let out16_x = highbd_dr_prediction_z2_apply_shift_x4(above0, above1, shift_x0123);
        highbd_dr_prediction_z2_merge_x4(out16_x, out16_y, base_shift)
    } else {
        let l01 = highbd_dr_prediction_z2_gather_left_x4(base_y0123, 4, load_left_pair);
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
    mut load_above_x8: impl FnMut(isize) -> uint16x8_t,
    load_left_pair: impl FnMut(isize) -> u32,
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
        let base_x = x0 >> 6;
        let a0 = load_above_x8(base_x as isize);
        let a1 = load_above_x8(base_x as isize + 1);
        highbd_dr_prediction_z2_apply_shift_x8(a0, a1, shift_x01234567)
    } else if base_shift < 8 {
        let l01 = highbd_dr_prediction_z2_gather_left_x8(base_y01234567, base_shift, load_left_pair);
        let out16_y = highbd_dr_prediction_z2_apply_shift_x8(l01.0, l01.1, shift_y01234567);
        let out16_x = highbd_dr_prediction_z2_apply_shift_x8(above0, above1, shift_x01234567);
        highbd_dr_prediction_z2_merge_x8(out16_x, out16_y, base_shift)
    } else {
        let l01 = highbd_dr_prediction_z2_gather_left_x8(base_y01234567, 8, load_left_pair);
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
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    mut load_a4: impl FnMut(isize) -> uint16x4_t,
    mut load_a8: impl FnMut(isize) -> uint16x8_t,
    mut load_left_pair: impl FnMut(isize) -> u32,
    mut store_x4: impl FnMut(i32, uint16x4_t),
    mut store_x8: impl FnMut(i32, i32, uint16x8_t),
) {
    debug_assert!(upsample_above == 0 && upsample_left == 0);
    let _ = (upsample_above, upsample_left);
    debug_assert!(BW % 4 == 0 && BH % 4 == 0 && dx > 0 && dy > 0);

    if BW == 4 {
        let (a0, a1) = (load_a4(-1), load_a4(0));
        for r in 0..BH {
            let out = highbd_dr_prediction_z2_step_x4(a0, a1, dx, dy, r, 0, &mut load_a4, &mut load_left_pair);
            store_x4(r, out);
        }
    } else {
        let (a0, a1) = (load_a8(-1), load_a8(0));
        for r in 0..BH {
            let mut c = 0;
            while c < BW {
                let out = highbd_dr_prediction_z2_step_x8(a0, a1, dx, dy, r, c, &mut load_a8, &mut load_left_pair);
                store_x8(r, c, out);
                c += 8;
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_small_dispatch(
    bw: i32,
    bh: i32,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_a4: impl FnMut(isize) -> uint16x4_t,
    load_a8: impl FnMut(isize) -> uint16x8_t,
    load_a4x2: impl FnMut(isize) -> uint16x4x2_t,
    load_a8x2: impl FnMut(isize) -> uint16x8x2_t,
    mut load_l4: impl FnMut(isize) -> uint16x4_t,
    mut load_l8: impl FnMut(isize) -> uint16x8_t,
    mut load_l8x2: impl FnMut(isize) -> uint16x8x2_t,
    store_x4: impl FnMut(i32, uint16x4_t),
    mut store_x8: impl FnMut(i32, i32, uint16x8_t),
) {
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
                store_x4,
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
                store_x4,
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
                |r, v| store_x8(r, 0, v),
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
                |r, v| store_x8(r, 0, v),
            );
        }
        _ => unreachable!("unsupported small Z2 block dimensions ({bw}x{bh})"),
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z2_large_dispatch(
    bw: i32,
    bh: i32,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    load_a4: impl FnMut(isize) -> uint16x4_t,
    load_a8: impl FnMut(isize) -> uint16x8_t,
    load_pair: impl FnMut(isize) -> u32,
    store_x4: impl FnMut(i32, uint16x4_t),
    store_x8: impl FnMut(i32, i32, uint16x8_t),
) {
    match (bw, bh) {
        (4, 16) => highbd_dr_prediction_z2_wxh_core::<4, 16>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (8, 16) => highbd_dr_prediction_z2_wxh_core::<8, 16>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (8, 32) => highbd_dr_prediction_z2_wxh_core::<8, 32>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (16, 4) => highbd_dr_prediction_z2_wxh_core::<16, 4>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (16, 8) => highbd_dr_prediction_z2_wxh_core::<16, 8>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (16, 16) => highbd_dr_prediction_z2_wxh_core::<16, 16>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (16, 32) => highbd_dr_prediction_z2_wxh_core::<16, 32>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (16, 64) => highbd_dr_prediction_z2_wxh_core::<16, 64>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (32, 8) => highbd_dr_prediction_z2_wxh_core::<32, 8>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (32, 16) => highbd_dr_prediction_z2_wxh_core::<32, 16>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (32, 32) => highbd_dr_prediction_z2_wxh_core::<32, 32>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (32, 64) => highbd_dr_prediction_z2_wxh_core::<32, 64>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (64, 16) => highbd_dr_prediction_z2_wxh_core::<64, 16>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (64, 32) => highbd_dr_prediction_z2_wxh_core::<64, 32>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        (64, 64) => highbd_dr_prediction_z2_wxh_core::<64, 64>(upsample_above, upsample_left, dx, dy, load_a4, load_a8, load_pair, store_x4, store_x8),
        _ => unreachable!("unsupported Z2 block dimensions ({bw}x{bh})"),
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
    if bw <= 8 && bh <= 8 {
        highbd_dr_prediction_z2_small_dispatch(
            bw, bh, upsample_above, upsample_left, dx, dy,
            |o| vld1_u16(above.offset(o)),
            |o| vld1q_u16(above.offset(o)),
            |o| vld2_u16(above.offset(o)),
            |o| vld2q_u16(above.offset(o)),
            |o| vld1_u16(left.offset(o)),
            |o| vld1q_u16(left.offset(o)),
            |o| vld1q_u16_x2(left.offset(o)),
            |r, v| vst1_u16(dst.offset(r as isize * stride), v),
            |r, c, v| vst1q_u16(dst.offset(r as isize * stride + c as isize), v),
        );
    } else {
        let mut left_buf = [MaybeUninit::<u16>::uninit(); 65];
        debug_assert!((bh as usize) + 1 <= left_buf.len());
        core::ptr::copy_nonoverlapping(left.offset(-1), left_buf.as_mut_ptr().cast::<u16>(), bh as usize + 1);
        let left_ptr = left_buf.as_ptr().cast::<u16>().add(1);
        highbd_dr_prediction_z2_large_dispatch(
            bw, bh, upsample_above, upsample_left, dx, dy,
            |o| vld1_u16(above.offset(o)),
            |o| vld1q_u16(above.offset(o)),
            |idx| core::ptr::read_unaligned(left_ptr.offset(idx).cast::<u32>()),
            |r, v| vst1_u16(dst.offset(r as isize * stride), v),
            |r, c, v| vst1q_u16(dst.offset(r as isize * stride + c as isize), v),
        );
    }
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
fn z3_load_left_pair(
    ofs: i32,
    max_ofs: i32,
    load_x8: &mut impl FnMut(isize) -> uint16x8_t,
) -> uint16x8x2_t {
    let r0 = if ofs + 7 >= max_ofs {
        zn_shuffle_masked(load_x8((max_ofs - 7) as isize), max_ofs - ofs)
    } else {
        load_x8(ofs as isize)
    };
    let r1 = if ofs + 8 >= max_ofs {
        zn_shuffle_masked(load_x8((max_ofs - 7) as isize), max_ofs - ofs - 1)
    } else {
        load_x8(ofs as isize + 1)
    };
    uint16x8x2_t(r0, r1)
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn highbd_dr_prediction_z3_upsample0_core(
    bw: i32,
    bh: i32,
    dy: i32,
    left_max: u16,
    mut load_x4: impl FnMut(isize) -> uint16x4_t,
    mut load_x4_plus1: impl FnMut(isize) -> uint16x4_t,
    mut load_x8: impl FnMut(isize) -> uint16x8_t,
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
                let l00 = load_x4(base0 as isize);
                let l01 = load_x4_plus1(base0 as isize);
                highbd_dr_z3_step_x4::<0, 6>(iota1x4, base0, l00, l01, shifts0, shifts1, max_base_y, left_max)
            };
            let out1 = if base1 >= max_base_y {
                vdup_n_u16(left_max)
            } else {
                let l10 = load_x4(base1 as isize);
                let l11 = load_x4_plus1(base1 as isize);
                highbd_dr_z3_step_x4::<1, 6>(iota1x4, base1, l10, l11, shifts0, shifts1, max_base_y, left_max)
            };
            let out2 = if base2 >= max_base_y {
                vdup_n_u16(left_max)
            } else {
                let l20 = load_x4(base2 as isize);
                let l21 = load_x4_plus1(base2 as isize);
                highbd_dr_z3_step_x4::<2, 6>(iota1x4, base2, l20, l21, shifts0, shifts1, max_base_y, left_max)
            };
            let out3 = if base3 >= max_base_y {
                vdup_n_u16(left_max)
            } else {
                let l30 = load_x4(base3 as isize);
                let l31 = load_x4_plus1(base3 as isize);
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
                let out0 = if base0 >= max_base_y {
                    vdupq_n_u16(left_max)
                } else {
                    let l0 = z3_load_left_pair(base0, max_base_y, &mut load_x8);
                    highbd_dr_z3_step_x8::<0, 6>(l0.0, l0.1, shifts0, shifts1)
                };
                let out1 = if base1 >= max_base_y {
                    vdupq_n_u16(left_max)
                } else {
                    let l1 = z3_load_left_pair(base1, max_base_y, &mut load_x8);
                    highbd_dr_z3_step_x8::<1, 6>(l1.0, l1.1, shifts0, shifts1)
                };
                let out2 = if base2 >= max_base_y {
                    vdupq_n_u16(left_max)
                } else {
                    let l2 = z3_load_left_pair(base2, max_base_y, &mut load_x8);
                    highbd_dr_z3_step_x8::<2, 6>(l2.0, l2.1, shifts0, shifts1)
                };
                let out3 = if base3 >= max_base_y {
                    vdupq_n_u16(left_max)
                } else {
                    let l3 = z3_load_left_pair(base3, max_base_y, &mut load_x8);
                    highbd_dr_z3_step_x8::<3, 6>(l3.0, l3.1, shifts0, shifts1)
                };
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
    mut load_l1: impl FnMut(isize) -> u16,
    load_l4: impl FnMut(isize) -> uint16x4_t,
    load_l4_plus1: impl FnMut(isize) -> uint16x4_t,
    load_l8: impl FnMut(isize) -> uint16x8_t,
    load_l4x2: impl FnMut(isize) -> uint16x4x2_t,
    load_l8x2: impl FnMut(isize) -> uint16x8x2_t,
    store_x4: impl FnMut(i32, i32, uint16x4_t),
) {
    if upsample_left != 0 {
        let left_max = load_l1(((bw + bh - 1) << 1) as isize);
        highbd_dr_prediction_z3_upsample1_core(bw, bh, dy, left_max, load_l4x2, load_l8x2, store_x4);
    } else {
        let left_max = load_l1((bw + bh - 1) as isize);
        highbd_dr_prediction_z3_upsample0_core(bw, bh, dy, left_max, load_l4, load_l4_plus1, load_l8, store_x4);
    }
}

// Directional prediction, zone 3: 180 < angle < 270
// SAFETY: `dst` must be writable for `bh` rows of `bw` `u16`s separated by
// `stride` (`bw`, `bh` multiples of 4, `dx == 1`, `dy > 0`), and `left` must be
// readable over:
// - `[0, bw + bh + 3)` when `upsample_left == 0` and `bh == 4`,
// - `[0, bw + bh)` when `upsample_left == 0` and `bh >= 8`,
// - `[0, max(2 * (bw + bh - 1) + 1, ((bw * dy) >> 5) + 8))` when
//   `upsample_left != 0` and `bh == 4`,
// - `[0, max(2 * (bw + bh - 1) + 1, ((bw * dy) >> 5) + 2 * bh))` when
//   `upsample_left != 0` and `bh >= 8`.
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
    let _ = dx;
    let left1 = left.add(1);
    highbd_dr_prediction_z3_dispatch(
        bw,
        bh,
        upsample_left,
        dy,
        |o| *left.offset(o),
        |o| vld1_u16(left.offset(o)),
        |o| vld1_u16(left1.offset(o)),
        |o| vld1q_u16(left.offset(o)),
        |o| vld2_u16(left.offset(o)),
        |o| vld2q_u16(left.offset(o)),
        |r, c, v| vst1_u16(dst.offset(r as isize * stride + c as isize), v),
    );
}
