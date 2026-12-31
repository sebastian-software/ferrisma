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

// Translated by hand from upstream/aom/aom_dsp/arm/intrapred_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained, and the
// `!CONFIG_REALTIME_ONLY || CONFIG_AV1_DECODER` branches are taken (the port
// builds the encoder and decoder with CONFIG_REALTIME_ONLY=0).
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut, unused_parens)]
#![allow(unused_variables, dead_code, clippy::all)]

use core::arch::aarch64::*;

use crate::simd::aom_dsp__arm__mem_neon::*;

//------------------------------------------------------------------------------
// Shared safe fixed-size NEON table-load helpers (zero bounds checks).

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u8x8_arr(s: &[u8; 8]) -> uint8x8_t {
    vreinterpret_u8_u64(vcreate_u64(u64::from_ne_bytes(*s)))
}

#[inline]
#[target_feature(enable = "neon")]
pub(crate) fn load_u8x16_arr(s: &[u8; 16]) -> uint8x16_t {
    let lo = u64::from_ne_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
    let hi = u64::from_ne_bytes([s[8], s[9], s[10], s[11], s[12], s[13], s[14], s[15]]);
    vreinterpretq_u8_u64(vcombine_u64(vcreate_u64(lo), vcreate_u64(hi)))
}

#[inline]
#[target_feature(enable = "neon")]
fn load_u8x4_arr(s: &[u8; 4]) -> uint8x8_t {
    let w = u32::from_ne_bytes(*s) as u64;
    vreinterpret_u8_u64(vcreate_u64(w))
}

//------------------------------------------------------------------------------
// Safe DC reduction helpers

#[inline]
#[target_feature(enable = "neon")]
fn dc_sum_4_vec(a: uint8x8_t) -> uint16x8_t {
    let p0 = vpaddl_u8(a);
    let p1 = vpadd_u16(p0, p0);
    vcombine_u16(p1, vdup_n_u16(0))
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_sum_8_vec(a: uint8x8_t) -> uint16x8_t {
    let p0 = vpaddl_u8(a);
    let p1 = vpadd_u16(p0, p0);
    let p2 = vpadd_u16(p1, p1);
    vcombine_u16(p2, vdup_n_u16(0))
}

#[inline]
#[target_feature(enable = "neon")]
fn horizontal_add_and_broadcast_u16x8(a: uint16x8_t) -> uint16x8_t {
    let b = vpaddq_u16(a, a);
    let c = vpaddq_u16(b, b);
    vpaddq_u16(c, c)
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_partial_sum_16_vec(a: uint8x16_t) -> uint16x8_t {
    vpaddlq_u8(a)
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_partial_sum_32_vec(a0: uint8x16_t, a1: uint8x16_t) -> uint16x8_t {
    vpadalq_u8(vpaddlq_u8(a0), a1)
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_partial_sum_64_vec(
    a0: uint8x16_t,
    a1: uint8x16_t,
    a2: uint8x16_t,
    a3: uint8x16_t,
) -> uint16x8_t {
    let p01 = vpadalq_u8(vpaddlq_u8(a0), a1);
    let p23 = vpadalq_u8(vpaddlq_u8(a2), a3);
    vaddq_u16(p01, p23)
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_square_4_vec(above: uint8x8_t, left: uint8x8_t) -> uint8x8_t {
    let sum = vaddq_u16(dc_sum_4_vec(left), dc_sum_4_vec(above));
    vdup_lane_u8::<0>(vrshrn_n_u16::<3>(sum))
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_square_8_vec(above: uint8x8_t, left: uint8x8_t) -> uint8x8_t {
    let sum = horizontal_add_and_broadcast_u16x8(vaddl_u8(left, above));
    vdup_lane_u8::<0>(vrshrn_n_u16::<4>(sum))
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_square_wide_vec<const SHIFT: i32>(sum_top: uint16x8_t, sum_left: uint16x8_t) -> uint8x16_t {
    let sum = horizontal_add_and_broadcast_u16x8(vaddq_u16(sum_left, sum_top));
    vdupq_lane_u8::<0>(vrshrn_n_u16::<SHIFT>(sum))
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_single_narrow_vec<const SHIFT: i32>(sum: uint16x8_t) -> uint8x8_t {
    vdup_lane_u8::<0>(vrshrn_n_u16::<SHIFT>(sum))
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_single_wide_vec<const SHIFT: i32>(sum: uint16x8_t) -> uint8x16_t {
    vdupq_lane_u8::<0>(vrshrn_n_u16::<SHIFT>(sum))
}

const DC_MULTIPLIER_1X2: i32 = 0x5556;
const DC_MULTIPLIER_1X4: i32 = 0x3334;
const DC_SHIFT2: i32 = 16;

#[inline(always)]
fn divide_using_multiply_shift(num: i32, shift1: i32, multiplier: i32, shift2: i32) -> i32 {
    let interm = num >> shift1;
    interm * multiplier >> shift2
}

#[inline(always)]
fn calculate_dc_from_sum(bw: i32, bh: i32, sum: u32, shift1: i32, multiplier: i32) -> u8 {
    let expected_dc = divide_using_multiply_shift(
        (sum as i32) + ((bw + bh) >> 1),
        shift1,
        multiplier,
        DC_SHIFT2,
    );
    debug_assert!(expected_dc < (1 << 8));
    expected_dc as u8
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_rect_value(bw: i32, bh: i32, sum_al: uint16x8_t, shift1: i32, multiplier: i32) -> u8 {
    calculate_dc_from_sum(bw, bh, vaddlvq_u16(sum_al), shift1, multiplier)
}

// Thin unsafe load/store boundary helpers for DC, V, and H predictors.
#[inline(always)]
unsafe fn dc_load_partial_sum(ptr: *const u8, n: i32) -> uint16x8_t {
    // SAFETY: caller guarantees `ptr` points to `n` readable `u8` elements.
    match n {
        4 => dc_sum_4_vec(load_u8_4x1(ptr)),
        8 => dc_sum_8_vec(vld1_u8(ptr)),
        16 => dc_partial_sum_16_vec(vld1q_u8(ptr)),
        32 => dc_partial_sum_32_vec(vld1q_u8(ptr), vld1q_u8(ptr.add(16))),
        _ => dc_partial_sum_64_vec(
            vld1q_u8(ptr),
            vld1q_u8(ptr.add(16)),
            vld1q_u8(ptr.add(32)),
            vld1q_u8(ptr.add(48)),
        ),
    }
}

#[inline(always)]
unsafe fn dc_load_full_sum(ptr: *const u8, n: i32) -> uint16x8_t {
    // SAFETY: caller guarantees `ptr` points to `n` readable `u8` elements.
    let partial = dc_load_partial_sum(ptr, n);
    if n >= 16 {
        horizontal_add_and_broadcast_u16x8(partial)
    } else {
        partial
    }
}

#[inline(always)]
unsafe fn fill_narrow_u8(dst: *mut u8, stride: isize, w: i32, h: i32, val: uint8x8_t) {
    // SAFETY: caller guarantees `dst` points to `h` writable rows of `w` (`4` or `8`) bytes.
    if w == 4 {
        for i in 0..h {
            store_u8_4x1(dst.offset(i as isize * stride), val);
        }
    } else {
        for i in 0..h {
            vst1_u8(dst.offset(i as isize * stride), val);
        }
    }
}

#[inline(always)]
unsafe fn fill_wide_u8(dst: *mut u8, stride: isize, w: i32, h: i32, val: uint8x16_t) {
    // SAFETY: caller guarantees `dst` points to `h` writable rows of `w` (`16`/`32`/`64`) bytes.
    for i in 0..h {
        let row = dst.offset(i as isize * stride);
        vst1q_u8(row, val);
        if w >= 32 {
            vst1q_u8(row.add(16), val);
        }
        if w == 64 {
            vst1q_u8(row.add(32), val);
            vst1q_u8(row.add(48), val);
        }
    }
}

//------------------------------------------------------------------------------
// DC square & rectangular entry points

// SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w` `u8`
// elements at `stride`, `above` points to `$w` readable `u8` elements, and
// `left` points to `$h` readable `u8` elements.
macro_rules! dc_square_predictor {
    ($name:ident, 4, $shift:literal) => {
        // SAFETY: caller guarantees `dst` points to 4 writable rows of 4 `u8`
        // elements at `stride`, and `above`/`left` each point to 4 readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            let dc = dc_square_4_vec(load_u8_4x1(above), load_u8_4x1(left));
            fill_narrow_u8(dst, stride, 4, 4, dc);
        }
    };
    ($name:ident, 8, $shift:literal) => {
        // SAFETY: caller guarantees `dst` points to 8 writable rows of 8 `u8`
        // elements at `stride`, and `above`/`left` each point to 8 readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            let dc = dc_square_8_vec(vld1_u8(above), vld1_u8(left));
            fill_narrow_u8(dst, stride, 8, 8, dc);
        }
    };
    ($name:ident, $n:literal, $shift:literal) => {
        // SAFETY: caller guarantees `dst` points to `$n` writable rows of `$n` `u8`
        // elements at `stride`, and `above`/`left` each point to `$n` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            let dc = dc_square_wide_vec::<$shift>(
                dc_load_partial_sum(above, $n),
                dc_load_partial_sum(left, $n),
            );
            fill_wide_u8(dst, stride, $n, $n, dc);
        }
    };
}

dc_square_predictor!(aom_dc_predictor_4x4_neon, 4, 3);
dc_square_predictor!(aom_dc_predictor_8x8_neon, 8, 4);
dc_square_predictor!(aom_dc_predictor_16x16_neon, 16, 5);
dc_square_predictor!(aom_dc_predictor_32x32_neon, 32, 6);
dc_square_predictor!(aom_dc_predictor_64x64_neon, 64, 7);

#[inline]
#[target_feature(enable = "neon")]
fn dc_rect_dispatch<const W: i32, const H: i32, const SHIFT: i32, const MULT: i32>(
    mut load_a4: impl FnMut() -> uint8x8_t,
    mut load_l4: impl FnMut() -> uint8x8_t,
    mut load_a8: impl FnMut() -> uint8x8_t,
    mut load_l8: impl FnMut() -> uint8x8_t,
    mut load_a16: impl FnMut() -> uint8x16_t,
    mut load_l16: impl FnMut() -> uint8x16_t,
    mut load_ap: impl FnMut(i32) -> uint16x8_t,
    mut load_lp: impl FnMut(i32) -> uint16x8_t,
    mut fill_narrow: impl FnMut(uint8x8_t),
    mut fill_wide: impl FnMut(uint8x16_t),
) {
    let sum_al = match (W, H) {
        (4, 8) => vaddl_u8(load_a4(), load_l8()),
        (8, 4) => vaddl_u8(load_a8(), load_l4()),
        (4, 16) => vaddw_u8(dc_partial_sum_16_vec(load_l16()), load_a4()),
        (16, 4) => vaddw_u8(dc_partial_sum_16_vec(load_a16()), load_l4()),
        (8, 16) => vaddw_u8(dc_partial_sum_16_vec(load_l16()), load_a8()),
        (16, 8) => vaddw_u8(dc_partial_sum_16_vec(load_a16()), load_l8()),
        (8, 32) => vaddw_u8(load_lp(32), load_a8()),
        (32, 8) => vaddw_u8(load_ap(32), load_l8()),
        _ => vaddq_u16(load_ap(W), load_lp(H)),
    };
    let dc = dc_rect_value(W, H, sum_al, SHIFT, MULT);
    if W <= 8 {
        fill_narrow(vdup_n_u8(dc));
    } else {
        fill_wide(vdupq_n_u8(dc));
    }
}

macro_rules! dc_rect_predictor {
    ($name:ident, $w:literal, $h:literal, $shift:literal, $mult:ident) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `stride`, `above` points to `$w` readable `u8`s, and
        // `left` points to `$h` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            dc_rect_dispatch::<$w, $h, $shift, $mult>(
                || load_u8_4x1(above), || load_u8_4x1(left),
                || vld1_u8(above), || vld1_u8(left),
                || vld1q_u8(above), || vld1q_u8(left),
                |n| dc_load_partial_sum(above, n), |n| dc_load_partial_sum(left, n),
                |v| fill_narrow_u8(dst, stride, $w, $h, v),
                |v| fill_wide_u8(dst, stride, $w, $h, v),
            );
        }
    };
}

dc_rect_predictor!(aom_dc_predictor_4x8_neon, 4, 8, 2, DC_MULTIPLIER_1X2);
dc_rect_predictor!(aom_dc_predictor_8x4_neon, 8, 4, 2, DC_MULTIPLIER_1X2);
dc_rect_predictor!(aom_dc_predictor_4x16_neon, 4, 16, 2, DC_MULTIPLIER_1X4);
dc_rect_predictor!(aom_dc_predictor_16x4_neon, 16, 4, 2, DC_MULTIPLIER_1X4);
dc_rect_predictor!(aom_dc_predictor_8x16_neon, 8, 16, 3, DC_MULTIPLIER_1X2);
dc_rect_predictor!(aom_dc_predictor_16x8_neon, 16, 8, 3, DC_MULTIPLIER_1X2);
dc_rect_predictor!(aom_dc_predictor_8x32_neon, 8, 32, 3, DC_MULTIPLIER_1X4);
dc_rect_predictor!(aom_dc_predictor_32x8_neon, 32, 8, 3, DC_MULTIPLIER_1X4);
dc_rect_predictor!(aom_dc_predictor_16x32_neon, 16, 32, 4, DC_MULTIPLIER_1X2);
dc_rect_predictor!(aom_dc_predictor_32x16_neon, 32, 16, 4, DC_MULTIPLIER_1X2);
dc_rect_predictor!(aom_dc_predictor_16x64_neon, 16, 64, 4, DC_MULTIPLIER_1X4);
dc_rect_predictor!(aom_dc_predictor_64x16_neon, 64, 16, 4, DC_MULTIPLIER_1X4);
dc_rect_predictor!(aom_dc_predictor_32x64_neon, 32, 64, 5, DC_MULTIPLIER_1X2);
dc_rect_predictor!(aom_dc_predictor_64x32_neon, 64, 32, 5, DC_MULTIPLIER_1X2);

macro_rules! dc_predictor_128 {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `stride`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            _above: *const u8,
            _left: *const u8,
        ) {
            if $w <= 8 {
                fill_narrow_u8(dst, stride, $w, $h, vdup_n_u8(0x80));
            } else {
                fill_wide_u8(dst, stride, $w, $h, vdupq_n_u8(0x80));
            }
        }
    };
}

dc_predictor_128!(aom_dc_128_predictor_4x4_neon, 4, 4);
dc_predictor_128!(aom_dc_128_predictor_8x8_neon, 8, 8);
dc_predictor_128!(aom_dc_128_predictor_16x16_neon, 16, 16);
dc_predictor_128!(aom_dc_128_predictor_32x32_neon, 32, 32);
dc_predictor_128!(aom_dc_128_predictor_64x64_neon, 64, 64);
dc_predictor_128!(aom_dc_128_predictor_4x16_neon, 4, 16);
dc_predictor_128!(aom_dc_128_predictor_8x32_neon, 8, 32);
dc_predictor_128!(aom_dc_128_predictor_16x4_neon, 16, 4);
dc_predictor_128!(aom_dc_128_predictor_16x64_neon, 16, 64);
dc_predictor_128!(aom_dc_128_predictor_32x8_neon, 32, 8);
dc_predictor_128!(aom_dc_128_predictor_64x16_neon, 64, 16);
dc_predictor_128!(aom_dc_128_predictor_4x8_neon, 4, 8);
dc_predictor_128!(aom_dc_128_predictor_8x4_neon, 8, 4);
dc_predictor_128!(aom_dc_128_predictor_8x16_neon, 8, 16);
dc_predictor_128!(aom_dc_128_predictor_16x8_neon, 16, 8);
dc_predictor_128!(aom_dc_128_predictor_16x32_neon, 16, 32);
dc_predictor_128!(aom_dc_128_predictor_32x16_neon, 32, 16);
dc_predictor_128!(aom_dc_128_predictor_32x64_neon, 32, 64);
dc_predictor_128!(aom_dc_128_predictor_64x32_neon, 64, 32);

macro_rules! dc_predictor_left {
    ($name:ident, $w:literal, $h:literal, $shift:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `stride` and `left` points to `$h` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            _above: *const u8,
            left: *const u8,
        ) {
            let sum = dc_load_full_sum(left, $h);
            if $w <= 8 {
                fill_narrow_u8(dst, stride, $w, $h, dc_single_narrow_vec::<$shift>(sum));
            } else {
                fill_wide_u8(dst, stride, $w, $h, dc_single_wide_vec::<$shift>(sum));
            }
        }
    };
}

dc_predictor_left!(aom_dc_left_predictor_4x4_neon, 4, 4, 2);
dc_predictor_left!(aom_dc_left_predictor_8x8_neon, 8, 8, 3);
dc_predictor_left!(aom_dc_left_predictor_16x16_neon, 16, 16, 4);
dc_predictor_left!(aom_dc_left_predictor_32x32_neon, 32, 32, 5);
dc_predictor_left!(aom_dc_left_predictor_64x64_neon, 64, 64, 6);
dc_predictor_left!(aom_dc_left_predictor_4x8_neon, 4, 8, 3);
dc_predictor_left!(aom_dc_left_predictor_8x4_neon, 8, 4, 2);
dc_predictor_left!(aom_dc_left_predictor_8x16_neon, 8, 16, 4);
dc_predictor_left!(aom_dc_left_predictor_16x8_neon, 16, 8, 3);
dc_predictor_left!(aom_dc_left_predictor_16x32_neon, 16, 32, 5);
dc_predictor_left!(aom_dc_left_predictor_32x16_neon, 32, 16, 4);
dc_predictor_left!(aom_dc_left_predictor_32x64_neon, 32, 64, 6);
dc_predictor_left!(aom_dc_left_predictor_64x32_neon, 64, 32, 5);
dc_predictor_left!(aom_dc_left_predictor_4x16_neon, 4, 16, 4);
dc_predictor_left!(aom_dc_left_predictor_16x4_neon, 16, 4, 2);
dc_predictor_left!(aom_dc_left_predictor_8x32_neon, 8, 32, 5);
dc_predictor_left!(aom_dc_left_predictor_32x8_neon, 32, 8, 3);
dc_predictor_left!(aom_dc_left_predictor_16x64_neon, 16, 64, 6);
dc_predictor_left!(aom_dc_left_predictor_64x16_neon, 64, 16, 4);

macro_rules! dc_predictor_top {
    ($name:ident, $w:literal, $h:literal, $shift:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `stride` and `above` points to `$w` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            _left: *const u8,
        ) {
            let sum = dc_load_full_sum(above, $w);
            if $w <= 8 {
                fill_narrow_u8(dst, stride, $w, $h, dc_single_narrow_vec::<$shift>(sum));
            } else {
                fill_wide_u8(dst, stride, $w, $h, dc_single_wide_vec::<$shift>(sum));
            }
        }
    };
}

dc_predictor_top!(aom_dc_top_predictor_4x4_neon, 4, 4, 2);
dc_predictor_top!(aom_dc_top_predictor_8x8_neon, 8, 8, 3);
dc_predictor_top!(aom_dc_top_predictor_16x16_neon, 16, 16, 4);
dc_predictor_top!(aom_dc_top_predictor_32x32_neon, 32, 32, 5);
dc_predictor_top!(aom_dc_top_predictor_64x64_neon, 64, 64, 6);
dc_predictor_top!(aom_dc_top_predictor_8x32_neon, 8, 32, 3);
dc_predictor_top!(aom_dc_top_predictor_4x16_neon, 4, 16, 2);
dc_predictor_top!(aom_dc_top_predictor_16x4_neon, 16, 4, 4);
dc_predictor_top!(aom_dc_top_predictor_16x64_neon, 16, 64, 4);
dc_predictor_top!(aom_dc_top_predictor_32x8_neon, 32, 8, 5);
dc_predictor_top!(aom_dc_top_predictor_64x16_neon, 64, 16, 6);
dc_predictor_top!(aom_dc_top_predictor_4x8_neon, 4, 8, 2);
dc_predictor_top!(aom_dc_top_predictor_8x4_neon, 8, 4, 3);
dc_predictor_top!(aom_dc_top_predictor_8x16_neon, 8, 16, 3);
dc_predictor_top!(aom_dc_top_predictor_16x8_neon, 16, 8, 4);
dc_predictor_top!(aom_dc_top_predictor_16x32_neon, 16, 32, 4);
dc_predictor_top!(aom_dc_top_predictor_32x16_neon, 32, 16, 5);
dc_predictor_top!(aom_dc_top_predictor_32x64_neon, 32, 64, 5);
dc_predictor_top!(aom_dc_top_predictor_64x32_neon, 64, 32, 6);

// -----------------------------------------------------------------------------
// V_PRED

#[inline]
#[target_feature(enable = "neon")]
fn v_predictor_dispatch<const W: i32, const H: i32>(
    mut load_4: impl FnMut() -> uint8x8_t,
    mut load_8: impl FnMut() -> uint8x8_t,
    mut load_16: impl FnMut(usize) -> uint8x16_t,
    mut store_narrow: impl FnMut(uint8x8_t),
    mut store_16: impl FnMut(i32, usize, uint8x16_t),
) {
    match W {
        4 => store_narrow(load_4()),
        8 => store_narrow(load_8()),
        16 => {
            let d0 = load_16(0);
            for r in 0..H { store_16(r, 0, d0); }
        }
        32 => {
            let (d0, d1) = (load_16(0), load_16(16));
            for r in 0..H { store_16(r, 0, d0); store_16(r, 16, d1); }
        }
        _ => {
            let (d0, d1, d2, d3) = (load_16(0), load_16(16), load_16(32), load_16(48));
            for r in 0..H {
                store_16(r, 0, d0); store_16(r, 16, d1);
                store_16(r, 32, d2); store_16(r, 48, d3);
            }
        }
    }
}

macro_rules! v_predictor_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `stride` and `above` points to `$w` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            _left: *const u8,
        ) {
            v_predictor_dispatch::<$w, $h>(
                || load_u8_4x1(above),
                || vld1_u8(above),
                |c| vld1q_u8(above.add(c)),
                |v| fill_narrow_u8(dst, stride, $w, $h, v),
                |r, c, v| vst1q_u8(dst.offset(r as isize * stride).add(c), v),
            );
        }
    };
}

v_predictor_nxm!(aom_v_predictor_4x4_neon, 4, 4);
v_predictor_nxm!(aom_v_predictor_8x8_neon, 8, 8);
v_predictor_nxm!(aom_v_predictor_16x16_neon, 16, 16);
v_predictor_nxm!(aom_v_predictor_32x32_neon, 32, 32);
v_predictor_nxm!(aom_v_predictor_4x8_neon, 4, 8);
v_predictor_nxm!(aom_v_predictor_4x16_neon, 4, 16);
v_predictor_nxm!(aom_v_predictor_8x4_neon, 8, 4);
v_predictor_nxm!(aom_v_predictor_8x16_neon, 8, 16);
v_predictor_nxm!(aom_v_predictor_8x32_neon, 8, 32);
v_predictor_nxm!(aom_v_predictor_16x4_neon, 16, 4);
v_predictor_nxm!(aom_v_predictor_16x8_neon, 16, 8);
v_predictor_nxm!(aom_v_predictor_16x32_neon, 16, 32);
v_predictor_nxm!(aom_v_predictor_16x64_neon, 16, 64);
v_predictor_nxm!(aom_v_predictor_32x8_neon, 32, 8);
v_predictor_nxm!(aom_v_predictor_32x16_neon, 32, 16);
v_predictor_nxm!(aom_v_predictor_32x64_neon, 32, 64);
v_predictor_nxm!(aom_v_predictor_64x16_neon, 64, 16);
v_predictor_nxm!(aom_v_predictor_64x32_neon, 64, 32);
v_predictor_nxm!(aom_v_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// H_PRED

#[inline]
#[target_feature(enable = "neon")]
fn h_broadcast_4_narrow(d0: uint8x8_t) -> [uint8x8_t; 4] {
    [
        vdup_lane_u8::<0>(d0),
        vdup_lane_u8::<1>(d0),
        vdup_lane_u8::<2>(d0),
        vdup_lane_u8::<3>(d0),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn h_broadcast_8_narrow(d0: uint8x8_t) -> [uint8x8_t; 8] {
    [
        vdup_lane_u8::<0>(d0),
        vdup_lane_u8::<1>(d0),
        vdup_lane_u8::<2>(d0),
        vdup_lane_u8::<3>(d0),
        vdup_lane_u8::<4>(d0),
        vdup_lane_u8::<5>(d0),
        vdup_lane_u8::<6>(d0),
        vdup_lane_u8::<7>(d0),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn h_broadcast_4_wide(d0: uint8x8_t) -> [uint8x16_t; 4] {
    [
        vdupq_lane_u8::<0>(d0),
        vdupq_lane_u8::<1>(d0),
        vdupq_lane_u8::<2>(d0),
        vdupq_lane_u8::<3>(d0),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn h_broadcast_8_wide(d0: uint8x8_t) -> [uint8x16_t; 8] {
    [
        vdupq_lane_u8::<0>(d0),
        vdupq_lane_u8::<1>(d0),
        vdupq_lane_u8::<2>(d0),
        vdupq_lane_u8::<3>(d0),
        vdupq_lane_u8::<4>(d0),
        vdupq_lane_u8::<5>(d0),
        vdupq_lane_u8::<6>(d0),
        vdupq_lane_u8::<7>(d0),
    ]
}

#[inline(always)]
unsafe fn h_store_narrow_chunk<const N: usize>(
    dst: *mut u8,
    stride: isize,
    w: i32,
    rows: [uint8x8_t; N],
) {
    // SAFETY: caller guarantees `dst` points to `N` writable rows of `w` (`4` or `8`) bytes.
    if w == 4 {
        for r in 0..N {
            store_u8_4x1(dst.offset(r as isize * stride), rows[r]);
        }
    } else {
        for r in 0..N {
            vst1_u8(dst.offset(r as isize * stride), rows[r]);
        }
    }
}

#[inline(always)]
unsafe fn h_store_wide_chunk<const N: usize>(
    dst: *mut u8,
    stride: isize,
    w: i32,
    rows: [uint8x16_t; N],
) {
    // SAFETY: caller guarantees `dst` points to `N` writable rows of `w` (`16`/`32`/`64`) bytes.
    for r in 0..N {
        let row = dst.offset(r as isize * stride);
        let v = rows[r];
        vst1q_u8(row, v);
        if w >= 32 {
            vst1q_u8(row.add(16), v);
        }
        if w == 64 {
            vst1q_u8(row.add(32), v);
            vst1q_u8(row.add(48), v);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn h_predictor_dispatch<const W: i32, const H: usize>(
    mut load_4: impl FnMut() -> uint8x8_t,
    mut load_8: impl FnMut() -> uint8x8_t,
    mut load_16: impl FnMut(usize) -> uint8x16_t,
    mut store_n4: impl FnMut(usize, [uint8x8_t; 4]),
    mut store_n8: impl FnMut(usize, [uint8x8_t; 8]),
    mut store_w4: impl FnMut(usize, [uint8x16_t; 4]),
    mut store_w8: impl FnMut(usize, [uint8x16_t; 8]),
) {
    if H == 4 {
        let d0 = load_4();
        if W <= 8 { store_n4(0, h_broadcast_4_narrow(d0)); } else { store_w4(0, h_broadcast_4_wide(d0)); }
    } else if H == 8 {
        let d0 = load_8();
        if W <= 8 { store_n8(0, h_broadcast_8_narrow(d0)); } else { store_w8(0, h_broadcast_8_wide(d0)); }
    } else {
        for g in 0..(H / 16) {
            let d0 = load_16(g * 16);
            if W <= 8 {
                store_n8(g * 16, h_broadcast_8_narrow(vget_low_u8(d0)));
                store_n8(g * 16 + 8, h_broadcast_8_narrow(vget_high_u8(d0)));
            } else {
                store_w8(g * 16, h_broadcast_8_wide(vget_low_u8(d0)));
                store_w8(g * 16 + 8, h_broadcast_8_wide(vget_high_u8(d0)));
            }
        }
    }
}

macro_rules! h_predictor_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `stride` and `left` points to `$h` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            _above: *const u8,
            left: *const u8,
        ) {
            h_predictor_dispatch::<$w, $h>(
                || load_u8_4x1(left),
                || vld1_u8(left),
                |off| vld1q_u8(left.add(off)),
                |r, v| h_store_narrow_chunk(dst.offset(r as isize * stride), stride, $w, v),
                |r, v| h_store_narrow_chunk(dst.offset(r as isize * stride), stride, $w, v),
                |r, v| h_store_wide_chunk(dst.offset(r as isize * stride), stride, $w, v),
                |r, v| h_store_wide_chunk(dst.offset(r as isize * stride), stride, $w, v),
            );
        }
    };
}

h_predictor_nxm!(aom_h_predictor_4x4_neon, 4, 4);
h_predictor_nxm!(aom_h_predictor_8x8_neon, 8, 8);
h_predictor_nxm!(aom_h_predictor_16x16_neon, 16, 16);
h_predictor_nxm!(aom_h_predictor_32x32_neon, 32, 32);
h_predictor_nxm!(aom_h_predictor_4x8_neon, 4, 8);
h_predictor_nxm!(aom_h_predictor_4x16_neon, 4, 16);
h_predictor_nxm!(aom_h_predictor_8x4_neon, 8, 4);
h_predictor_nxm!(aom_h_predictor_8x16_neon, 8, 16);
h_predictor_nxm!(aom_h_predictor_8x32_neon, 8, 32);
h_predictor_nxm!(aom_h_predictor_16x4_neon, 16, 4);
h_predictor_nxm!(aom_h_predictor_16x8_neon, 16, 8);
h_predictor_nxm!(aom_h_predictor_16x32_neon, 16, 32);
h_predictor_nxm!(aom_h_predictor_16x64_neon, 16, 64);
h_predictor_nxm!(aom_h_predictor_32x8_neon, 32, 8);
h_predictor_nxm!(aom_h_predictor_32x16_neon, 32, 16);
h_predictor_nxm!(aom_h_predictor_32x64_neon, 32, 64);
h_predictor_nxm!(aom_h_predictor_64x16_neon, 64, 16);
h_predictor_nxm!(aom_h_predictor_64x32_neon, 64, 32);
h_predictor_nxm!(aom_h_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// SMOOTH_PRED

const SMOOTH_WEIGHT_LOG2_SCALE: i32 = 8;

#[rustfmt::skip]
static SMOOTH_WEIGHTS_4: [u8; 4] = [255, 149, 85, 64];
#[rustfmt::skip]
static SMOOTH_WEIGHTS_8: [u8; 8] = [255, 197, 146, 105, 73, 50, 37, 32];
#[rustfmt::skip]
static SMOOTH_WEIGHTS_16: [u8; 16] = [
    255, 225, 196, 170, 145, 123, 102, 84, 68, 54, 43, 33, 26, 20, 17, 16,
];
#[rustfmt::skip]
static SMOOTH_WEIGHTS_32: [[u8; 16]; 2] = [
    [255, 240, 225, 210, 196, 182, 169, 157, 145, 133, 122, 111, 101, 92, 83, 74],
    [66, 59, 52, 45, 39, 34, 29, 25, 21, 17, 14, 12, 10, 9, 8, 8],
];
#[rustfmt::skip]
static SMOOTH_WEIGHTS_64: [[u8; 16]; 4] = [
    [255, 248, 240, 233, 225, 218, 210, 203, 196, 189, 182, 176, 169, 163, 156, 150],
    [144, 138, 133, 127, 121, 116, 111, 106, 101, 96, 91, 86, 82, 77, 73, 69],
    [65, 61, 57, 54, 50, 47, 44, 41, 38, 35, 32, 29, 27, 25, 22, 20],
    [18, 16, 15, 13, 12, 10, 9, 8, 7, 6, 6, 5, 5, 4, 4, 4],
];

#[inline(always)]
fn smooth_weights_y(h: usize) -> &'static [u8] {
    match h {
        4 => &SMOOTH_WEIGHTS_4,
        8 => &SMOOTH_WEIGHTS_8,
        16 => &SMOOTH_WEIGHTS_16,
        32 => SMOOTH_WEIGHTS_32.as_flattened(),
        _ => SMOOTH_WEIGHTS_64.as_flattened(),
    }
}

// 256 - v = vneg_s8(v)
#[inline]
#[target_feature(enable = "neon")]
fn negate_s8(v: uint8x8_t) -> uint8x8_t {
    vreinterpret_u8_s8(vneg_s8(vreinterpret_s8_u8(v)))
}

#[inline]
#[target_feature(enable = "neon")]
fn negate_s8q(v: uint8x16_t) -> uint8x16_t {
    vreinterpretq_u8_s8(vnegq_s8(vreinterpretq_s8_u8(v)))
}

#[inline]
#[target_feature(enable = "neon")]
fn calculate_pred(weighted_top_bl: uint16x8_t, weighted_left_tr: uint16x8_t) -> uint8x8_t {
    let avg = vhaddq_u16(weighted_top_bl, weighted_left_tr);
    vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(avg)
}

#[inline]
#[target_feature(enable = "neon")]
fn calculate_weights_and_pred(
    top: uint8x8_t,
    left: uint8x8_t,
    weighted_tr: uint16x8_t,
    bottom_left: uint8x8_t,
    weights_x: uint8x8_t,
    scaled_weights_y: uint8x8_t,
    weights_y: uint8x8_t,
) -> uint8x8_t {
    let weighted_top = vmull_u8(weights_y, top);
    let weighted_top_bl = vmlal_u8(weighted_top, scaled_weights_y, bottom_left);
    let weighted_left_tr = vmlal_u8(weighted_tr, weights_x, left);
    calculate_pred(weighted_top_bl, weighted_left_tr)
}

#[inline]
#[target_feature(enable = "neon")]
fn calculate_weights_and_predq(
    top: uint8x16_t,
    left: uint8x8_t,
    top_right: uint8x8_t,
    weights_y: uint8x8_t,
    weights_x: uint8x16_t,
    scaled_weights_x: uint8x16_t,
    weighted_bl: uint16x8_t,
) -> uint8x16_t {
    let weighted_top_bl_low = vmlal_u8(weighted_bl, weights_y, vget_low_u8(top));
    let weighted_left_low = vmull_u8(vget_low_u8(weights_x), left);
    let weighted_left_tr_low =
        vmlal_u8(weighted_left_low, vget_low_u8(scaled_weights_x), top_right);
    let result_low = calculate_pred(weighted_top_bl_low, weighted_left_tr_low);

    let weighted_top_bl_high = vmlal_u8(weighted_bl, weights_y, vget_high_u8(top));
    let weighted_left_high = vmull_u8(vget_high_u8(weights_x), left);
    let weighted_left_tr_high =
        vmlal_u8(weighted_left_high, vget_high_u8(scaled_weights_x), top_right);
    let result_high = calculate_pred(weighted_top_bl_high, weighted_left_tr_high);

    vcombine_u8(result_low, result_high)
}

#[inline]
#[target_feature(enable = "neon")]
fn smooth_4xh_impl(
    top_v: uint8x8_t,
    top_right: u8,
    left: &[u8],
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let h = left.len();
    let weights_y = smooth_weights_y(h);
    let top_right_v = vdup_n_u8(top_right);
    let bottom_left_v = vdup_n_u8(left[h - 1]);
    let weights_x_v = load_u8x4_arr(&SMOOTH_WEIGHTS_4);
    let scaled_weights_x = negate_s8(weights_x_v);
    let weighted_tr = vmull_u8(scaled_weights_x, top_right_v);

    for (y, (&lv, &wy)) in left.iter().zip(weights_y.iter()).enumerate() {
        let left_v = vdup_n_u8(lv);
        let weights_y_v = vdup_n_u8(wy);
        let scaled_weights_y = negate_s8(weights_y_v);
        let weighted_bl = vmull_u8(scaled_weights_y, bottom_left_v);
        let weighted_top_bl = vmlal_u8(weighted_bl, weights_y_v, top_v);
        let weighted_left_tr = vmlal_u8(weighted_tr, weights_x_v, left_v);
        let avg = vhaddq_u16(weighted_top_bl, weighted_left_tr);
        let result = vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(avg);
        store_row(y, result);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn smooth_8xh_impl(
    top_v: uint8x8_t,
    top_right: u8,
    left: &[u8],
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let h = left.len();
    let weights_y = smooth_weights_y(h);
    let top_right_v = vdup_n_u8(top_right);
    let bottom_left_v = vdup_n_u8(left[h - 1]);
    let weights_x_v = load_u8x8_arr(&SMOOTH_WEIGHTS_8);
    let scaled_weights_x = negate_s8(weights_x_v);
    let weighted_tr = vmull_u8(scaled_weights_x, top_right_v);

    for (y, (&lv, &wy)) in left.iter().zip(weights_y.iter()).enumerate() {
        let left_v = vdup_n_u8(lv);
        let weights_y_v = vdup_n_u8(wy);
        let scaled_weights_y = negate_s8(weights_y_v);
        let result = calculate_weights_and_pred(
            top_v,
            left_v,
            weighted_tr,
            bottom_left_v,
            weights_x_v,
            scaled_weights_y,
            weights_y_v,
        );
        store_row(y, result);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn smooth_wide_impl<const N: usize>(
    top_v: [uint8x16_t; N],
    top_right: u8,
    weights_x_arr: &[[u8; 16]; N],
    left: &[u8],
    mut store_chunk: impl FnMut(usize, usize, uint8x16_t),
) {
    let h = left.len();
    let weights_y = smooth_weights_y(h);
    let top_right_v = vdup_n_u8(top_right);
    let bottom_left_v = vdup_n_u8(left[h - 1]);
    let weights_x_v: [uint8x16_t; N] = core::array::from_fn(|k| load_u8x16_arr(&weights_x_arr[k]));
    let scaled_weights_x: [uint8x16_t; N] = core::array::from_fn(|k| negate_s8q(weights_x_v[k]));

    for (y, (&lv, &wy)) in left.iter().zip(weights_y.iter()).enumerate() {
        let left_v = vdup_n_u8(lv);
        let weights_y_v = vdup_n_u8(wy);
        let scaled_weights_y = negate_s8(weights_y_v);
        let weighted_bl = vmull_u8(scaled_weights_y, bottom_left_v);

        for k in 0..N {
            let pred = calculate_weights_and_predq(
                top_v[k],
                left_v,
                top_right_v,
                weights_y_v,
                weights_x_v[k],
                scaled_weights_x[k],
                weighted_bl,
            );
            store_chunk(y, k * 16, pred);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn smooth_dispatch<const W: usize, const H: usize>(
    tr: u8,
    left: &[u8; H],
    mut load_a4: impl FnMut() -> uint8x8_t,
    mut load_a8: impl FnMut() -> uint8x8_t,
    mut load_a16: impl FnMut(usize) -> uint8x16_t,
    store_4: impl FnMut(usize, uint8x8_t),
    store_8: impl FnMut(usize, uint8x8_t),
    store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    match W {
        4 => smooth_4xh_impl(load_a4(), tr, left, store_4),
        8 => smooth_8xh_impl(load_a8(), tr, left, store_8),
        16 => smooth_wide_impl([load_a16(0)], tr, &[SMOOTH_WEIGHTS_16], left, store_16),
        32 => smooth_wide_impl([load_a16(0), load_a16(16)], tr, &SMOOTH_WEIGHTS_32, left, store_16),
        _ => smooth_wide_impl(
            [load_a16(0), load_a16(16), load_a16(32), load_a16(48)],
            tr,
            &SMOOTH_WEIGHTS_64,
            left,
            store_16,
        ),
    }
}

macro_rules! smooth_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `y_stride`, `above` points to `$w` readable `u8`s,
        // `left` points to `$h` readable `u8`s, and `dst` does not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            y_stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            smooth_dispatch::<$w, $h>(
                *above.add($w - 1),
                &*(left as *const [u8; $h]),
                || load_u8_4x1(above),
                || vld1_u8(above),
                |c| vld1q_u8(above.add(c)),
                |y, v| store_u8_4x1(dst.offset(y as isize * y_stride), v),
                |y, v| vst1_u8(dst.offset(y as isize * y_stride), v),
                |y, c, v| vst1q_u8(dst.offset(y as isize * y_stride + c as isize), v),
            );
        }
    };
}

smooth_nxm!(aom_smooth_predictor_4x4_neon, 4, 4);
smooth_nxm!(aom_smooth_predictor_4x8_neon, 4, 8);
smooth_nxm!(aom_smooth_predictor_8x4_neon, 8, 4);
smooth_nxm!(aom_smooth_predictor_8x8_neon, 8, 8);
smooth_nxm!(aom_smooth_predictor_8x16_neon, 8, 16);
smooth_nxm!(aom_smooth_predictor_4x16_neon, 4, 16);
smooth_nxm!(aom_smooth_predictor_8x32_neon, 8, 32);
smooth_nxm!(aom_smooth_predictor_16x4_neon, 16, 4);
smooth_nxm!(aom_smooth_predictor_16x64_neon, 16, 64);
smooth_nxm!(aom_smooth_predictor_32x8_neon, 32, 8);
smooth_nxm!(aom_smooth_predictor_64x16_neon, 64, 16);
smooth_nxm!(aom_smooth_predictor_16x8_neon, 16, 8);
smooth_nxm!(aom_smooth_predictor_16x16_neon, 16, 16);
smooth_nxm!(aom_smooth_predictor_16x32_neon, 16, 32);
smooth_nxm!(aom_smooth_predictor_32x16_neon, 32, 16);
smooth_nxm!(aom_smooth_predictor_32x32_neon, 32, 32);
smooth_nxm!(aom_smooth_predictor_32x64_neon, 32, 64);
smooth_nxm!(aom_smooth_predictor_64x32_neon, 64, 32);
smooth_nxm!(aom_smooth_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// SMOOTH_V_PRED

#[inline]
#[target_feature(enable = "neon")]
fn smooth_v_narrow_impl(
    top_v: uint8x8_t,
    bottom_left: u8,
    height: usize,
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let weights_y = smooth_weights_y(height);
    let bottom_left_v = vdup_n_u8(bottom_left);
    for (y, &wy) in weights_y.iter().enumerate() {
        let weights_y_v = vdup_n_u8(wy);
        let scaled_weights_y = negate_s8(weights_y_v);
        let weighted_top = vmull_u8(weights_y_v, top_v);
        let weighted_top_bl = vmlal_u8(weighted_top, scaled_weights_y, bottom_left_v);
        let pred = vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_top_bl);
        store_row(y, pred);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn calculate_vertical_weights_and_pred(
    top: uint8x16_t,
    weights_y: uint8x8_t,
    weighted_bl: uint16x8_t,
) -> uint8x16_t {
    let pred_low = vmlal_u8(weighted_bl, weights_y, vget_low_u8(top));
    let pred_high = vmlal_u8(weighted_bl, weights_y, vget_high_u8(top));
    let pred_scaled_low = vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(pred_low);
    let pred_scaled_high = vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(pred_high);
    vcombine_u8(pred_scaled_low, pred_scaled_high)
}

#[inline]
#[target_feature(enable = "neon")]
fn smooth_v_wide_impl<const N: usize>(
    top_v: [uint8x16_t; N],
    bottom_left: u8,
    height: usize,
    mut store_chunk: impl FnMut(usize, usize, uint8x16_t),
) {
    let weights_y = smooth_weights_y(height);
    let bottom_left_v = vdup_n_u8(bottom_left);
    for (y, &wy) in weights_y.iter().enumerate() {
        let weights_y_v = vdup_n_u8(wy);
        let scaled_weights_y = negate_s8(weights_y_v);
        let weighted_bl = vmull_u8(scaled_weights_y, bottom_left_v);
        for k in 0..N {
            let pred = calculate_vertical_weights_and_pred(top_v[k], weights_y_v, weighted_bl);
            store_chunk(y, k * 16, pred);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn smooth_v_dispatch<const W: usize, const H: usize>(
    bl: u8,
    mut load_a4: impl FnMut() -> uint8x8_t,
    mut load_a8: impl FnMut() -> uint8x8_t,
    mut load_a16: impl FnMut(usize) -> uint8x16_t,
    store_4: impl FnMut(usize, uint8x8_t),
    store_8: impl FnMut(usize, uint8x8_t),
    store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    match W {
        4 => smooth_v_narrow_impl(load_a4(), bl, H, store_4),
        8 => smooth_v_narrow_impl(load_a8(), bl, H, store_8),
        16 => smooth_v_wide_impl([load_a16(0)], bl, H, store_16),
        32 => smooth_v_wide_impl([load_a16(0), load_a16(16)], bl, H, store_16),
        _ => smooth_v_wide_impl([load_a16(0), load_a16(16), load_a16(32), load_a16(48)], bl, H, store_16),
    }
}

macro_rules! smooth_v_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `y_stride`, `above` points to `$w` readable `u8`s,
        // and `left` points to `$h` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            y_stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            smooth_v_dispatch::<$w, $h>(
                *left.add($h - 1),
                || load_u8_4x1(above),
                || vld1_u8(above),
                |c| vld1q_u8(above.add(c)),
                |y, v| store_u8_4x1(dst.offset(y as isize * y_stride), v),
                |y, v| vst1_u8(dst.offset(y as isize * y_stride), v),
                |y, c, v| vst1q_u8(dst.offset(y as isize * y_stride + c as isize), v),
            );
        }
    };
}

smooth_v_nxm!(aom_smooth_v_predictor_4x16_neon, 4, 16);
smooth_v_nxm!(aom_smooth_v_predictor_8x32_neon, 8, 32);
smooth_v_nxm!(aom_smooth_v_predictor_4x4_neon, 4, 4);
smooth_v_nxm!(aom_smooth_v_predictor_4x8_neon, 4, 8);
smooth_v_nxm!(aom_smooth_v_predictor_8x4_neon, 8, 4);
smooth_v_nxm!(aom_smooth_v_predictor_8x8_neon, 8, 8);
smooth_v_nxm!(aom_smooth_v_predictor_8x16_neon, 8, 16);
smooth_v_nxm!(aom_smooth_v_predictor_16x4_neon, 16, 4);
smooth_v_nxm!(aom_smooth_v_predictor_32x8_neon, 32, 8);
smooth_v_nxm!(aom_smooth_v_predictor_64x16_neon, 64, 16);
smooth_v_nxm!(aom_smooth_v_predictor_16x64_neon, 16, 64);
smooth_v_nxm!(aom_smooth_v_predictor_16x8_neon, 16, 8);
smooth_v_nxm!(aom_smooth_v_predictor_16x16_neon, 16, 16);
smooth_v_nxm!(aom_smooth_v_predictor_16x32_neon, 16, 32);
smooth_v_nxm!(aom_smooth_v_predictor_32x16_neon, 32, 16);
smooth_v_nxm!(aom_smooth_v_predictor_32x32_neon, 32, 32);
smooth_v_nxm!(aom_smooth_v_predictor_32x64_neon, 32, 64);
smooth_v_nxm!(aom_smooth_v_predictor_64x32_neon, 64, 32);
smooth_v_nxm!(aom_smooth_v_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// SMOOTH_H_PRED

#[inline]
#[target_feature(enable = "neon")]
fn smooth_h_narrow_impl(
    top_right: u8,
    weights_x: uint8x8_t,
    left: &[u8],
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let top_right_v = vdup_n_u8(top_right);
    let scaled_weights_x = negate_s8(weights_x);
    let weighted_tr = vmull_u8(scaled_weights_x, top_right_v);
    for (y, &lv) in left.iter().enumerate() {
        let left_v = vdup_n_u8(lv);
        let weighted_left_tr = vmlal_u8(weighted_tr, weights_x, left_v);
        let pred = vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left_tr);
        store_row(y, pred);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn calculate_horizontal_weights_and_pred(
    left: uint8x8_t,
    top_right: uint8x8_t,
    weights_x: uint8x16_t,
    scaled_weights_x: uint8x16_t,
) -> uint8x16_t {
    let weighted_left_low = vmull_u8(vget_low_u8(weights_x), left);
    let weighted_left_tr_low =
        vmlal_u8(weighted_left_low, vget_low_u8(scaled_weights_x), top_right);
    let pred_scaled_low = vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left_tr_low);

    let weighted_left_high = vmull_u8(vget_high_u8(weights_x), left);
    let weighted_left_tr_high =
        vmlal_u8(weighted_left_high, vget_high_u8(scaled_weights_x), top_right);
    let pred_scaled_high = vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(weighted_left_tr_high);

    vcombine_u8(pred_scaled_low, pred_scaled_high)
}

#[inline]
#[target_feature(enable = "neon")]
fn smooth_h_wide_impl<const N: usize>(
    top_right: u8,
    weights_x_arr: &[[u8; 16]; N],
    left: &[u8],
    mut store_chunk: impl FnMut(usize, usize, uint8x16_t),
) {
    let top_right_v = vdup_n_u8(top_right);
    let weights_x: [uint8x16_t; N] = core::array::from_fn(|k| load_u8x16_arr(&weights_x_arr[k]));
    let scaled_weights_x: [uint8x16_t; N] = core::array::from_fn(|k| negate_s8q(weights_x[k]));
    for (y, &lv) in left.iter().enumerate() {
        let left_v = vdup_n_u8(lv);
        for k in 0..N {
            let pred = calculate_horizontal_weights_and_pred(
                left_v,
                top_right_v,
                weights_x[k],
                scaled_weights_x[k],
            );
            store_chunk(y, k * 16, pred);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn smooth_h_dispatch<const W: usize, const H: usize>(
    tr: u8,
    left: &[u8; H],
    store_4: impl FnMut(usize, uint8x8_t),
    store_8: impl FnMut(usize, uint8x8_t),
    store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    match W {
        4 => smooth_h_narrow_impl(tr, load_u8x4_arr(&SMOOTH_WEIGHTS_4), left, store_4),
        8 => smooth_h_narrow_impl(tr, load_u8x8_arr(&SMOOTH_WEIGHTS_8), left, store_8),
        16 => smooth_h_wide_impl(tr, &[SMOOTH_WEIGHTS_16], left, store_16),
        32 => smooth_h_wide_impl(tr, &SMOOTH_WEIGHTS_32, left, store_16),
        _ => smooth_h_wide_impl(tr, &SMOOTH_WEIGHTS_64, left, store_16),
    }
}

macro_rules! smooth_h_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `y_stride`, `above` points to `$w` readable `u8`s,
        // `left` points to `$h` readable `u8`s, and `dst` does not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            y_stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            smooth_h_dispatch::<$w, $h>(
                *above.add($w - 1),
                &*(left as *const [u8; $h]),
                |y, v| store_u8_4x1(dst.offset(y as isize * y_stride), v),
                |y, v| vst1_u8(dst.offset(y as isize * y_stride), v),
                |y, c, v| vst1q_u8(dst.offset(y as isize * y_stride + c as isize), v),
            );
        }
    };
}

smooth_h_nxm!(aom_smooth_h_predictor_4x16_neon, 4, 16);
smooth_h_nxm!(aom_smooth_h_predictor_8x32_neon, 8, 32);
smooth_h_nxm!(aom_smooth_h_predictor_4x4_neon, 4, 4);
smooth_h_nxm!(aom_smooth_h_predictor_4x8_neon, 4, 8);
smooth_h_nxm!(aom_smooth_h_predictor_8x4_neon, 8, 4);
smooth_h_nxm!(aom_smooth_h_predictor_8x8_neon, 8, 8);
smooth_h_nxm!(aom_smooth_h_predictor_8x16_neon, 8, 16);
smooth_h_nxm!(aom_smooth_h_predictor_16x4_neon, 16, 4);
smooth_h_nxm!(aom_smooth_h_predictor_16x64_neon, 16, 64);
smooth_h_nxm!(aom_smooth_h_predictor_32x8_neon, 32, 8);
smooth_h_nxm!(aom_smooth_h_predictor_64x16_neon, 64, 16);
smooth_h_nxm!(aom_smooth_h_predictor_16x8_neon, 16, 8);
smooth_h_nxm!(aom_smooth_h_predictor_16x16_neon, 16, 16);
smooth_h_nxm!(aom_smooth_h_predictor_16x32_neon, 16, 32);
smooth_h_nxm!(aom_smooth_h_predictor_32x16_neon, 32, 16);
smooth_h_nxm!(aom_smooth_h_predictor_32x32_neon, 32, 32);
smooth_h_nxm!(aom_smooth_h_predictor_32x64_neon, 32, 64);
smooth_h_nxm!(aom_smooth_h_predictor_64x32_neon, 64, 32);
smooth_h_nxm!(aom_smooth_h_predictor_64x64_neon, 64, 64);

// -----------------------------------------------------------------------------
// PAETH

#[inline]
#[target_feature(enable = "neon")]
fn paeth_4or8_x_h_impl(
    top_left_scalar: u8,
    top: uint8x8_t,
    left_col: &[u8],
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let top_left = vdup_n_u8(top_left_scalar);
    let top_left_x2 = vdupq_n_u16((top_left_scalar as i32 + top_left_scalar as i32) as u16);

    for (y, &lv) in left_col.iter().enumerate() {
        let left = vdup_n_u8(lv);

        let left_dist = vabd_u8(top, top_left);
        let top_dist = vabd_u8(left, top_left);
        let top_left_dist = vabdq_u16(vaddl_u8(top, left), top_left_x2);

        let left_le_top = vcle_u8(left_dist, top_dist);
        let left_le_top_left = vmovn_u16(vcleq_u16(vmovl_u8(left_dist), top_left_dist));
        let top_le_top_left = vmovn_u16(vcleq_u16(vmovl_u8(top_dist), top_left_dist));

        let left_mask = vand_u8(left_le_top, left_le_top_left);
        let mut result = vbsl_u8(left_mask, left, top);
        let left_or_top_mask = vorr_u8(left_mask, top_le_top_left);
        result = vbsl_u8(left_or_top_mask, result, top_left);

        store_row(y, result);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn x_le_top_left(
    x_dist: uint8x16_t,
    top_left_dist_low: uint16x8_t,
    top_left_dist_high: uint16x8_t,
) -> uint8x16_t {
    let top_left_dist = vcombine_u8(
        vqmovn_u16(top_left_dist_low),
        vqmovn_u16(top_left_dist_high),
    );
    vcleq_u8(x_dist, top_left_dist)
}

#[inline]
#[target_feature(enable = "neon")]
fn select_paeth(
    top: uint8x16_t,
    left: uint8x16_t,
    top_left: uint8x16_t,
    left_le_top: uint8x16_t,
    left_le_top_left: uint8x16_t,
    top_le_top_left: uint8x16_t,
) -> uint8x16_t {
    let left_mask = vandq_u8(left_le_top, left_le_top_left);
    let result = vbslq_u8(left_mask, left, top);
    let left_or_top_mask = vorrq_u8(left_mask, top_le_top_left);
    vbslq_u8(left_or_top_mask, result, top_left)
}

#[inline]
#[target_feature(enable = "neon")]
fn paeth16_column(
    top: uint8x16_t,
    left: uint8x16_t,
    top_left: uint8x16_t,
    top_left_x2: uint16x8_t,
    top_dist: uint8x16_t,
) -> uint8x16_t {
    let left_n_dist = vabdq_u8(top, top_left);
    let top_left_n_dist_low =
        vabdq_u16(vaddl_u8(vget_low_u8(top), vget_low_u8(left)), top_left_x2);
    let top_left_n_dist_high =
        vabdq_u16(vaddl_u8(vget_high_u8(top), vget_low_u8(left)), top_left_x2);
    let left_n_le_top = vcleq_u8(left_n_dist, top_dist);
    let left_le_top_left_n = x_le_top_left(left_n_dist, top_left_n_dist_low, top_left_n_dist_high);
    let top_le_top_left_n = x_le_top_left(top_dist, top_left_n_dist_low, top_left_n_dist_high);

    select_paeth(
        top,
        left,
        top_left,
        left_n_le_top,
        left_le_top_left_n,
        top_le_top_left_n,
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn paeth16_plus_x_h_impl<const N: usize>(
    top_left_scalar: u8,
    top: [uint8x16_t; N],
    left_col: &[u8],
    mut store_chunk: impl FnMut(usize, usize, uint8x16_t),
) {
    let top_left = vdupq_n_u8(top_left_scalar);
    let top_left_x2 = vdupq_n_u16((top_left_scalar as i32 + top_left_scalar as i32) as u16);

    for (y, &lv) in left_col.iter().enumerate() {
        let left = vdupq_n_u8(lv);
        let top_dist = vabdq_u8(left, top_left);
        for k in 0..N {
            let res = paeth16_column(top[k], left, top_left, top_left_x2, top_dist);
            store_chunk(y, k * 16, res);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn paeth_dispatch<const W: usize, const H: usize>(
    tl: u8,
    left: &[u8; H],
    mut load_a4: impl FnMut() -> uint8x8_t,
    mut load_a8: impl FnMut() -> uint8x8_t,
    mut load_a16: impl FnMut(usize) -> uint8x16_t,
    store_4: impl FnMut(usize, uint8x8_t),
    store_8: impl FnMut(usize, uint8x8_t),
    store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    match W {
        4 => paeth_4or8_x_h_impl(tl, load_a4(), left, store_4),
        8 => paeth_4or8_x_h_impl(tl, load_a8(), left, store_8),
        16 => paeth16_plus_x_h_impl(tl, [load_a16(0)], left, store_16),
        32 => paeth16_plus_x_h_impl(tl, [load_a16(0), load_a16(16)], left, store_16),
        _ => paeth16_plus_x_h_impl(tl, [load_a16(0), load_a16(16), load_a16(32), load_a16(48)], left, store_16),
    }
}

macro_rules! paeth_nxm {
    ($name:ident, $w:literal, $h:literal) => {
        // SAFETY: caller guarantees `dst` points to `$h` writable rows of `$w`
        // `u8` elements at `stride`, `above` is readable at `[-1, $w)` (including
        // the top-left pixel at `above.offset(-1)`), `left` points to `$h`
        // readable `u8`s, and `dst` does not overlap `left`.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            paeth_dispatch::<$w, $h>(
                *above.offset(-1),
                &*(left as *const [u8; $h]),
                || load_u8_4x1(above),
                || vld1_u8(above),
                |c| vld1q_u8(above.add(c)),
                |y, v| store_u8_4x1(dst.offset(y as isize * stride), v),
                |y, v| vst1_u8(dst.offset(y as isize * stride), v),
                |y, c, v| vst1q_u8(dst.offset(y as isize * stride + c as isize), v),
            );
        }
    };
}

paeth_nxm!(aom_paeth_predictor_4x16_neon, 4, 16);
paeth_nxm!(aom_paeth_predictor_8x32_neon, 8, 32);
paeth_nxm!(aom_paeth_predictor_4x4_neon, 4, 4);
paeth_nxm!(aom_paeth_predictor_4x8_neon, 4, 8);
paeth_nxm!(aom_paeth_predictor_8x4_neon, 8, 4);
paeth_nxm!(aom_paeth_predictor_8x8_neon, 8, 8);
paeth_nxm!(aom_paeth_predictor_8x16_neon, 8, 16);
paeth_nxm!(aom_paeth_predictor_16x4_neon, 16, 4);
paeth_nxm!(aom_paeth_predictor_16x64_neon, 16, 64);
paeth_nxm!(aom_paeth_predictor_32x8_neon, 32, 8);
paeth_nxm!(aom_paeth_predictor_64x16_neon, 64, 16);
paeth_nxm!(aom_paeth_predictor_16x8_neon, 16, 8);
paeth_nxm!(aom_paeth_predictor_16x16_neon, 16, 16);
paeth_nxm!(aom_paeth_predictor_16x32_neon, 16, 32);
paeth_nxm!(aom_paeth_predictor_32x16_neon, 32, 16);
paeth_nxm!(aom_paeth_predictor_32x32_neon, 32, 32);
paeth_nxm!(aom_paeth_predictor_32x64_neon, 32, 64);
paeth_nxm!(aom_paeth_predictor_64x32_neon, 64, 32);
paeth_nxm!(aom_paeth_predictor_64x64_neon, 64, 64);

/* ---------------------P R E D I C T I O N   Z 1--------------------------- */

const fn base_mask_lo_table() -> [[u8; 16]; 33] {
    let mut t = [[0u8; 16]; 33];
    let mut i = 0;
    while i < 33 {
        let mut j = 0;
        while j < 16 {
            if j < i {
                t[i][j] = 0xff;
            }
            j += 1;
        }
        i += 1;
    }
    t
}

const fn base_mask_hi_table() -> [[u8; 16]; 33] {
    let mut t = [[0u8; 16]; 33];
    let mut i = 0;
    while i < 33 {
        let mut j = 0;
        while j < 16 {
            if j + 16 < i {
                t[i][j] = 0xff;
            }
            j += 1;
        }
        i += 1;
    }
    t
}

static BASE_MASK_LO: [[u8; 16]; 33] = base_mask_lo_table();
static BASE_MASK_HI: [[u8; 16]; 33] = base_mask_hi_table();

#[inline]
#[target_feature(enable = "neon")]
fn load_base_mask_u8x8(n: i32) -> uint8x8_t {
    debug_assert!((0..=32).contains(&n));
    let m = &BASE_MASK_LO[(n as usize).min(32)];
    load_u8x8_arr(&[m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7]])
}

#[inline]
#[target_feature(enable = "neon")]
fn load_base_mask_u8x16_lo(n: i32) -> uint8x16_t {
    debug_assert!((0..=32).contains(&n));
    load_u8x16_arr(&BASE_MASK_LO[(n as usize).min(32)])
}

#[inline]
#[target_feature(enable = "neon")]
fn load_base_mask_u8x16_hi(n: i32) -> uint8x16_t {
    debug_assert!((0..=32).contains(&n));
    load_u8x16_arr(&BASE_MASK_HI[(n as usize).min(32)])
}

#[rustfmt::skip]
static K_LOAD_MAX_SHUFFLES: [[u8; 16]; 16] = [
  [15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [14, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [13, 14, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [12, 13, 14, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [11, 12, 13, 14, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [10, 11, 12, 13, 14, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [ 9, 10, 11, 12, 13, 14, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [ 8,  9, 10, 11, 12, 13, 14, 15, 15, 15, 15, 15, 15, 15, 15, 15],
  [ 7,  8,  9, 10, 11, 12, 13, 14, 15, 15, 15, 15, 15, 15, 15, 15],
  [ 6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 15, 15, 15, 15, 15, 15],
  [ 5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 15, 15, 15, 15, 15],
  [ 4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 15, 15, 15, 15],
  [ 3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 15, 15, 15],
  [ 2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 15, 15],
  [ 1,  2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15, 15],
  [ 0,  1,  2,  3,  4,  5,  6,  7,  8,  9, 10, 11, 12, 13, 14, 15],
];

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z1_small_impl<const UPSAMPLE: bool>(
    W: i32,
    H: i32,
    above_max: u8,
    dx: i32,
    mut load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let upsample_above = UPSAMPLE as i32;
    let frac_bits = 6 - upsample_above;
    let max_base_x = ((W + H) - 1) << upsample_above;
    debug_assert!(dx > 0);
    let a_mbase_x = vdup_n_u8(above_max);

    let mut x = dx;
    for r in 0..H as usize {
        let base = x >> frac_bits;
        let mut base_max_diff = (max_base_x - base) >> upsample_above;
        if base_max_diff <= 0 {
            for i in r..H as usize {
                store_row(i, a_mbase_x);
            }
            return;
        }
        if base_max_diff > W {
            base_max_diff = W;
        }

        let a01_128 = load_pair(base as isize);
        let shift = if UPSAMPLE {
            vdupq_n_u16((x & 0x1f) as u16)
        } else {
            vdupq_n_u16(((x & 0x3f) >> 1) as u16)
        };
        let diff = vsubl_u8(a01_128.1, a01_128.0);
        let a32 = vshll_n_u8::<5>(a01_128.0);
        let res = vmlaq_u16(a32, diff, shift);

        let mask = load_base_mask_u8x8(base_max_diff);
        store_row(r, vbsl_u8(mask, vrshrn_n_u16::<5>(res), a_mbase_x));
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn z1_interp_16(a0_128: uint8x16_t, a1_128: uint8x16_t, shift: uint16x8_t) -> uint8x16_t {
    let diff_lo = vsubl_u8(vget_low_u8(a1_128), vget_low_u8(a0_128));
    let diff_hi = vsubl_u8(vget_high_u8(a1_128), vget_high_u8(a0_128));
    let a32_lo = vshll_n_u8::<5>(vget_low_u8(a0_128));
    let a32_hi = vshll_n_u8::<5>(vget_high_u8(a0_128));
    let res_lo = vmlaq_u16(a32_lo, diff_lo, shift);
    let res_hi = vmlaq_u16(a32_hi, diff_hi, shift);
    vcombine_u8(vrshrn_n_u16::<5>(res_lo), vrshrn_n_u16::<5>(res_hi))
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z1_large_impl(
    W: i32,
    H: i32,
    above_max: u8,
    dx: i32,
    mut load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_row: impl FnMut(usize, uint8x16_t),
) {
    let frac_bits = 6;
    let max_base_x = (W + H) - 1;
    debug_assert!(dx > 0);
    let a_mbase_x = vdupq_n_u8(above_max);

    let mut x = dx;
    for r in 0..H as usize {
        let base = x >> frac_bits;
        let mut base_max_diff = max_base_x - base;
        if base_max_diff <= 0 {
            for i in r..H as usize {
                store_row(i, a_mbase_x);
            }
            return;
        }
        if base_max_diff > W {
            base_max_diff = W;
        }

        let (a0_128, a1_128) = load_pair(base as isize);
        let shift = vdupq_n_u16(((x & 0x3f) >> 1) as u16);
        let v_temp = z1_interp_16(a0_128, a1_128, shift);

        let mask = load_base_mask_u8x16_lo(base_max_diff);
        store_row(r, vbslq_u8(mask, v_temp, a_mbase_x));
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z1_32xh_impl(
    H: i32,
    above_max: u8,
    dx: i32,
    mut load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_row: impl FnMut(usize, uint8x16_t, uint8x16_t),
) {
    let frac_bits = 6;
    let max_base_x = (32 + H) - 1;
    let a_mbase_x = vdupq_n_u8(above_max);

    let mut x = dx;
    for r in 0..H as usize {
        let base = x >> frac_bits;
        let mut base_max_diff = max_base_x - base;
        if base_max_diff <= 0 {
            for i in r..H as usize {
                store_row(i, a_mbase_x, a_mbase_x);
            }
            return;
        }
        if base_max_diff > 32 {
            base_max_diff = 32;
        }

        let shift = vdupq_n_u16(((x & 0x3f) >> 1) as u16);
        let res0 = if base_max_diff <= 0 {
            a_mbase_x
        } else {
            let (a0, a1) = load_pair(base as isize);
            z1_interp_16(a0, a1, shift)
        };
        let res1 = if base_max_diff - 16 <= 0 {
            a_mbase_x
        } else {
            let (a0, a1) = load_pair((base + 16) as isize);
            z1_interp_16(a0, a1, shift)
        };

        let mask_lo = load_base_mask_u8x16_lo(base_max_diff);
        let mask_hi = load_base_mask_u8x16_hi(base_max_diff);
        store_row(
            r,
            vbslq_u8(mask_lo, res0, a_mbase_x),
            vbslq_u8(mask_hi, res1, a_mbase_x),
        );
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn z1_shuffle_masked(src: uint8x16_t, shuffle_idx: i32) -> uint8x16_t {
    debug_assert!((0..16).contains(&shuffle_idx));
    let shuffle = load_u8x16_arr(&K_LOAD_MAX_SHUFFLES[(shuffle_idx as usize) & 15]);
    vqtbl1q_u8(src, shuffle)
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z1_64xh_impl(
    H: i32,
    above_max: u8,
    dx: i32,
    mut load_16: impl FnMut(isize) -> uint8x16_t,
    mut store_chunk: impl FnMut(usize, usize, uint8x16_t),
) {
    let frac_bits = 6;
    let max_base_x = (64 + H) - 1;
    let a_mbase_x = vdupq_n_u8(above_max);

    let mut x = dx;
    for r in 0..H as usize {
        let base = x >> frac_bits;
        if base >= max_base_x {
            for i in r..H as usize {
                for c in 0..4usize {
                    store_chunk(i, c, a_mbase_x);
                }
            }
            return;
        }

        let shift = vdupq_n_u16(((x & 0x3f) >> 1) as u16);

        for c in 0..4usize {
            let j = (c * 16) as i32;
            if base + j >= max_base_x {
                store_chunk(r, c, a_mbase_x);
            } else {
                let a0_128 = if base + j + 15 >= max_base_x {
                    z1_shuffle_masked(load_16((max_base_x - 15) as isize), max_base_x - base - j)
                } else {
                    load_16((base + j) as isize)
                };
                let a1_128 = if base + j + 16 >= max_base_x {
                    z1_shuffle_masked(
                        load_16((max_base_x - 15) as isize),
                        max_base_x - base - j - 1,
                    )
                } else {
                    load_16((base + j + 1) as isize)
                };
                store_chunk(r, c, z1_interp_16(a0_128, a1_128, shift));
            }
        }
        x += dx;
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn dr_prediction_z1_dispatch(
    bw: i32,
    bh: i32,
    upsample_above: i32,
    dx: i32,
    load_a1: impl Fn(isize) -> u8 + Copy,
    load_a8: impl Fn(isize) -> uint8x8_t + Copy,
    load_a8x2: impl Fn(isize) -> uint8x8x2_t + Copy,
    load_a16: impl Fn(isize) -> uint8x16_t + Copy,
    store_4: impl Fn(usize, uint8x8_t) + Copy,
    store_8: impl Fn(usize, uint8x8_t) + Copy,
    store_16: impl Fn(usize, usize, uint8x16_t) + Copy,
) {
    let max_base_x = ((bw + bh) - 1) << upsample_above;
    let load_large_pair = |base: isize| (load_a16(base), load_a16(base + 1));

    match bw {
        4 => {
            let amax = load_a1(max_base_x as isize);
            if upsample_above != 0 {
                dr_prediction_z1_small_impl::<true>(4, bh, amax, dx, load_a8x2, store_4);
            } else {
                dr_prediction_z1_small_impl::<false>(4, bh, amax, dx, |b| uint8x8x2_t(load_a8(b), load_a8(b + 1)), store_4);
            }
        }
        8 => {
            let amax = load_a1(max_base_x as isize);
            if upsample_above != 0 {
                dr_prediction_z1_small_impl::<true>(8, bh, amax, dx, load_a8x2, store_8);
            } else {
                dr_prediction_z1_small_impl::<false>(8, bh, amax, dx, |b| uint8x8x2_t(load_a8(b), load_a8(b + 1)), store_8);
            }
        }
        16 => dr_prediction_z1_large_impl(16, bh, load_a1(((16 + bh) - 1) as isize), dx, load_large_pair, |r, v| store_16(r, 0, v)),
        32 => dr_prediction_z1_32xh_impl(bh, load_a1(((32 + bh) - 1) as isize), dx, load_large_pair, |r, v0, v1| {
            store_16(r, 0, v0);
            store_16(r, 1, v1);
        }),
        64 => dr_prediction_z1_64xh_impl(bh, load_a1(((64 + bh) - 1) as isize), dx, load_a16, store_16),
        _ => {}
    }
}

// Directional prediction, zone 1: 0 < angle < 90
// SAFETY: caller guarantees `bw` is in `{4, 8, 16, 32, 64}`, `bh > 0`, `dx > 0`,
// `upsample_above` is in `{0, 1}` (`0` for `bw >= 16`), `dst` points to `bh`
// writable rows of `bw` `u8`s at `stride`, and `above` is readable over:
// - `[0, bw + bh + 7)` when `bw in {4, 8}` and `upsample_above == 0`,
// - `[0, 2 * (bw + bh - 1) + 14)` when `bw in {4, 8}` and `upsample_above == 1`,
// - `[0, bw + bh + 15)` when `bw in {16, 32}`,
// - `[0, 64 + bh)` when `bw == 64`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z1_neon(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    _left: *const u8,
    upsample_above: i32,
    dx: i32,
    _dy: i32,
) {
    dr_prediction_z1_dispatch(
        bw,
        bh,
        upsample_above,
        dx,
        |o| *above.offset(o),
        |o| vld1_u8(above.offset(o)),
        |o| vld2_u8(above.offset(o)),
        |o| vld1q_u8(above.offset(o)),
        |r, v| store_u8_4x1(dst.offset(stride * r as isize), v),
        |r, v| vst1_u8(dst.offset(stride * r as isize), v),
        |r, c, v| vst1q_u8(dst.offset(stride * r as isize + (c * 16) as isize), v),
    );
}

/* ---------------------P R E D I C T I O N   Z 2--------------------------- */

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_4xH_above_vec(
    upsample_above: i32,
    dx: i32,
    y: i32,
    raw_up: uint8x8_t,
    a0_raw: uint8x8_t,
    a1_raw: uint8x8_t,
) -> (uint8x8_t, uint8x8_t, uint16x4_t) {
    let x = -y * dx;
    if upsample_above != 0 {
        let u = vuzp_u8(raw_up, vdup_n_u8(0));
        (u.0, u.1, vdup_n_u16((x & 0x1f) as u16))
    } else {
        (a0_raw, a1_raw, vdup_n_u16(((x & 0x3f) >> 1) as u16))
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_4xH_left_neon(
    left_vals: uint8x16x2_t,
    upsample_left: i32,
    dy: i32,
    r: i32,
    frac_bits_y: i32,
) -> (uint16x4_t, uint16x4_t, uint16x4_t) {
    let dy64 = vdup_n_s16(dy as i16);
    let v_1234 = vcreate_s16(0x0004000300020001);
    let v_frac_bits_y = vdup_n_s16((-frac_bits_y) as i16);
    let v_r6 = vdup_n_s16((r << 6) as i16);
    let y_c64 = vmls_s16(v_r6, v_1234, dy64);
    let base_y_c64 = vshl_s16(y_c64, v_frac_bits_y);

    let left_idx0 = vreinterpret_u8_s16(vadd_s16(base_y_c64, vdup_n_s16(2)));
    let left_idx1 = vreinterpret_u8_s16(vadd_s16(base_y_c64, vdup_n_s16(3)));

    let a0_y = vreinterpret_u16_u8(vqtbl2_u8(left_vals, left_idx0));
    let a1_y = vreinterpret_u16_u8(vqtbl2_u8(left_vals, left_idx1));

    let shift1 = if upsample_left != 0 {
        vand_u16(vreinterpret_u16_s16(y_c64), vdup_n_u16(0x1f))
    } else {
        vand_u16(vshr_n_u16::<1>(vreinterpret_u16_s16(y_c64)), vdup_n_u16(0x1f))
    };
    (a0_y, a1_y, shift1)
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_8xH_above_vec(
    upsample_above: i32,
    dx: i32,
    y: i32,
    a0_x0: uint8x8_t,
    a1_x0: uint8x8_t,
) -> uint8x8_t {
    let x = -y * dx;
    let shift0 = if upsample_above != 0 {
        vdupq_n_u16((x & 0x1f) as u16)
    } else {
        vdupq_n_u16(((x & 0x3f) >> 1) as u16)
    };
    let diff0 = vsubl_u8(a1_x0, a0_x0);
    let a32 = vshll_n_u8::<5>(a0_x0);
    let res = vmlaq_u16(a32, diff0, shift0);
    vrshrn_n_u16::<5>(res)
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_8xH_left_neon(
    left_vals: uint8x16x3_t,
    upsample_left: i32,
    dy: i32,
    r: i32,
    frac_bits_y: i32,
) -> uint8x8_t {
    let v_r6 = vdupq_n_s16((r << 6) as i16);
    let dy128 = vdupq_n_s16(dy as i16);
    let v_frac_bits_y = vdupq_n_s16((-frac_bits_y) as i16);

    let c1234 = vcombine_u16(vcreate_u16(0x0004000300020001), vcreate_u16(0x0008000700060005));
    let y_c128 = vmlsq_s16(v_r6, vreinterpretq_s16_u16(c1234), dy128);
    let base_y_c128 = vshlq_s16(y_c128, v_frac_bits_y);

    let left_idx0 = vreinterpretq_u8_s16(vaddq_s16(base_y_c128, vdupq_n_s16(2)));
    let left_idx1 = vreinterpretq_u8_s16(vaddq_s16(base_y_c128, vdupq_n_s16(3)));
    let left_idx01 = vuzp1q_u8(left_idx0, left_idx1);

    let a01_x = vqtbl3q_u8(left_vals, left_idx01);
    let a0_x1 = vget_low_u8(a01_x);
    let a1_x1 = vget_high_u8(a01_x);

    let shift1 = if upsample_left != 0 {
        vandq_u16(vreinterpretq_u16_s16(y_c128), vdupq_n_u16(0x1f))
    } else {
        vshrq_n_u16::<1>(vandq_u16(vreinterpretq_u16_s16(y_c128), vdupq_n_u16(0x3f)))
    };

    let diff1 = vsubl_u8(a1_x1, a0_x1);
    let a32 = vshll_n_u8::<5>(a0_x1);
    let res = vmlaq_u16(a32, diff1, shift1);
    vrshrn_n_u16::<5>(res)
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_WxH_above_vec(
    dx: i32,
    y: i32,
    a0_x128: uint8x16_t,
    a1_x128: uint8x16_t,
) -> uint8x16_t {
    let x = -y * dx;
    let shift = vdupq_n_u16(((x & 0x3f) >> 1) as u16);
    z1_interp_16(a0_x128, a1_x128, shift)
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_WxH_left_neon(
    left_vals0: uint8x16x4_t,
    left_vals1: uint8x16x4_t,
    dy: i32,
    r: i32,
    j: i32,
) -> uint8x16_t {
    let dy256 = vdupq_n_s16(dy as i16);
    let j256 = vdupq_n_u16(j as u16);

    let c1234 = uint16x8x2_t(
        vcombine_u16(vcreate_u16(0x0004000300020001), vcreate_u16(0x0008000700060005)),
        vcombine_u16(vcreate_u16(0x000C000B000A0009), vcreate_u16(0x0010000F000E000D)),
    );

    let v_r6 = vdupq_n_s16((r << 6) as i16);

    let c256_0 = vreinterpretq_s16_u16(vaddq_u16(j256, c1234.0));
    let c256_1 = vreinterpretq_s16_u16(vaddq_u16(j256, c1234.1));

    let y_c256_lo = vmlsq_s16(v_r6, c256_0, dy256);
    let y_c256_hi = vmlsq_s16(v_r6, c256_1, dy256);

    let base_y_c256_lo = vshrq_n_s16::<6>(y_c256_lo);
    let base_y_c256_hi = vshrq_n_s16::<6>(y_c256_hi);

    let left_idx0 = vreinterpretq_u8_s16(vaddq_s16(base_y_c256_lo, vdupq_n_s16(1)));
    let left_idx1 = vreinterpretq_u8_s16(vaddq_s16(base_y_c256_hi, vdupq_n_s16(1)));
    let left_idx01 = vuzp1q_u8(left_idx0, left_idx1);

    let a0_y01 = vqtbl4q_u8(left_vals0, left_idx01);
    let a1_y01 = vqtbl4q_u8(left_vals1, left_idx01);

    let a0_y0 = vget_low_u8(a0_y01);
    let a0_y1 = vget_high_u8(a0_y01);
    let a1_y0 = vget_low_u8(a1_y01);
    let a1_y1 = vget_high_u8(a1_y01);

    let shifty_lo = vshrq_n_u16::<1>(vandq_u16(vreinterpretq_u16_s16(y_c256_lo), vdupq_n_u16(0x3f)));
    let shifty_hi = vshrq_n_u16::<1>(vandq_u16(vreinterpretq_u16_s16(y_c256_hi), vdupq_n_u16(0x3f)));

    let diff_lo = vsubl_u8(a1_y0, a0_y0);
    let diff_hi = vsubl_u8(a1_y1, a0_y1);
    let a32_lo = vshll_n_u8::<5>(a0_y0);
    let a32_hi = vshll_n_u8::<5>(a0_y1);

    let res0 = vmlaq_u16(a32_lo, diff_lo, shifty_lo);
    let res1 = vmlaq_u16(a32_hi, diff_hi, shifty_hi);

    vcombine_u8(vrshrn_n_u16::<5>(res0), vrshrn_n_u16::<5>(res1))
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_4xH_impl(
    H: i32,
    left_m2: uint8x16_t,
    left_0: uint8x16_t,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    mut load_above: impl FnMut(isize) -> (uint8x8_t, uint8x8_t, uint8x8_t),
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let min_base_x = -(1 << upsample_above);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let left_14 = vextq_u8::<14>(left_0, left_0);
    let left_vals = uint8x16x2_t(left_m2, left_14);

    for r in 0..H {
        let y = r + 1;
        let base_x = (-y * dx) >> frac_bits_x;
        let base_min_diff = (min_base_x - base_x + upsample_above) >> upsample_above;

        let out = if base_min_diff <= 0 {
            let (raw_up, a0_r, a1_r) = load_above(base_x as isize);
            let (a0_x, a1_x, shift0) =
                dr_prediction_z2_4xH_above_vec(upsample_above, dx, y, raw_up, a0_r, a1_r);
            let diff = vsubl_u8(a1_x, a0_x);
            let a32 = vshll_n_u8::<5>(a0_x);
            let res = vmlaq_u16(a32, diff, vcombine_u16(shift0, vdup_n_u16(0)));
            vrshrn_n_u16::<5>(res)
        } else if base_min_diff < 4 {
            let (raw_up, a0_r, a1_r) = load_above(base_x as isize);
            let (a0_x_u8, a1_x_u8, shift0) =
                dr_prediction_z2_4xH_above_vec(upsample_above, dx, y, raw_up, a0_r, a1_r);
            let (a0_y, a1_y, shift1) =
                dr_prediction_z2_4xH_left_neon(left_vals, upsample_left, dy, r, frac_bits_y);
            let a0_x = vcombine_u16(vget_low_u16(vmovl_u8(a0_x_u8)), a0_y);
            let a1_x = vcombine_u16(vget_low_u16(vmovl_u8(a1_x_u8)), a1_y);
            let shift = vcombine_u16(shift0, shift1);
            let diff = vsubq_u16(a1_x, a0_x);
            let a32 = vshlq_n_u16::<5>(a0_x);
            let res = vmlaq_u16(a32, diff, shift);
            let resx = vrshrn_n_u16::<5>(res);
            let resy = vext_u8::<4>(resx, vdup_n_u8(0));
            let mask = load_base_mask_u8x8(base_min_diff);
            vbsl_u8(mask, resy, resx)
        } else {
            let (a0_y, a1_y, shift1) =
                dr_prediction_z2_4xH_left_neon(left_vals, upsample_left, dy, r, frac_bits_y);
            let diff = vsub_u16(a1_y, a0_y);
            let a32 = vshl_n_u16::<5>(a0_y);
            let res = vmla_u16(a32, diff, shift1);
            vrshrn_n_u16::<5>(vcombine_u16(res, vdup_n_u16(0)))
        };
        store_row(r as usize, out);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_8xH_impl(
    H: i32,
    left_m2: uint8x16_t,
    left_0: uint8x16_t,
    left_16: uint8x16_t,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    mut load_above: impl FnMut(isize) -> (uint8x8_t, uint8x8_t),
    mut store_row: impl FnMut(usize, uint8x8_t),
) {
    let min_base_x = -(1 << upsample_above);
    let frac_bits_x = 6 - upsample_above;
    let frac_bits_y = 6 - upsample_left;
    let left_14 = vextq_u8::<14>(left_0, left_16);
    let left_30 = vextq_u8::<14>(left_16, left_16);
    let left_vals = uint8x16x3_t(left_m2, left_14, left_30);

    for r in 0..H {
        let y = r + 1;
        let base_x = (-y * dx) >> frac_bits_x;
        let base_min_diff = (min_base_x - base_x + upsample_above) >> upsample_above;

        let out = if base_min_diff <= 0 {
            let (a0, a1) = load_above(base_x as isize);
            dr_prediction_z2_8xH_above_vec(upsample_above, dx, y, a0, a1)
        } else if base_min_diff < 8 {
            let (a0, a1) = load_above(base_x as isize);
            let resx = dr_prediction_z2_8xH_above_vec(upsample_above, dx, y, a0, a1);
            let resy = dr_prediction_z2_8xH_left_neon(left_vals, upsample_left, dy, r, frac_bits_y);
            let mask = load_base_mask_u8x8(base_min_diff);
            vbsl_u8(mask, resy, resx)
        } else {
            dr_prediction_z2_8xH_left_neon(left_vals, upsample_left, dy, r, frac_bits_y)
        };
        store_row(r as usize, out);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z2_WxH_impl(
    W: i32,
    H: i32,
    left_m1: uint8x16_t,
    left_0: uint8x16_t,
    left_16: uint8x16_t,
    left_32: uint8x16_t,
    left_48: uint8x16_t,
    dx: i32,
    dy: i32,
    mut load_above: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_chunk: impl FnMut(usize, isize, uint8x16_t),
) {
    let min_base_x = -1;
    let left_15 = vextq_u8::<15>(left_0, left_16);
    let left_31 = vextq_u8::<15>(left_16, left_32);
    let left_47 = vextq_u8::<15>(left_32, left_48);
    let left_vals0 = uint8x16x4_t(left_m1, left_15, left_31, left_47);
    let left_vals1 = uint8x16x4_t(left_0, left_16, left_32, left_48);

    for r in 0..H {
        let y = r + 1;
        let base_x = (-y * dx) >> 6;
        let mut j = 0;
        while j < W {
            let base_min_diff = min_base_x - base_x - j;
            let out = if base_min_diff <= 0 {
                let (a0, a1) = load_above((base_x + j) as isize);
                dr_prediction_z2_WxH_above_vec(dx, y, a0, a1)
            } else if base_min_diff < 16 {
                let (a0, a1) = load_above((base_x + j) as isize);
                let resx = dr_prediction_z2_WxH_above_vec(dx, y, a0, a1);
                let resy = dr_prediction_z2_WxH_left_neon(left_vals0, left_vals1, dy, r, j);
                let mask = load_base_mask_u8x16_lo(base_min_diff);
                vbslq_u8(mask, resy, resx)
            } else {
                dr_prediction_z2_WxH_left_neon(left_vals0, left_vals1, dy, r, j)
            };
            store_chunk(r as usize, j as isize, out);
            j += 16;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn dr_prediction_z2_dispatch(
    bw: i32,
    bh: i32,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
    mut load_a4: impl FnMut(isize) -> uint8x8_t,
    mut load_a8: impl FnMut(isize) -> uint8x8_t,
    mut load_a8x2: impl FnMut(isize) -> uint8x8x2_t,
    mut load_a16: impl FnMut(isize) -> uint8x16_t,
    mut load_l16: impl FnMut(isize) -> uint8x16_t,
    store_4: impl FnMut(usize, uint8x8_t),
    store_8: impl FnMut(usize, uint8x8_t),
    store_16: impl FnMut(usize, isize, uint8x16_t),
) {
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);

    match bw {
        4 => dr_prediction_z2_4xH_impl(
            bh,
            load_l16(-2),
            load_l16(0),
            upsample_above,
            upsample_left,
            dx,
            dy,
            |bx| {
                if upsample_above != 0 {
                    (load_a8(bx), vdup_n_u8(0), vdup_n_u8(0))
                } else {
                    (vdup_n_u8(0), load_a4(bx), load_a4(bx + 1))
                }
            },
            store_4,
        ),
        8 => dr_prediction_z2_8xH_impl(
            bh,
            load_l16(-2),
            load_l16(0),
            load_l16(16),
            upsample_above,
            upsample_left,
            dx,
            dy,
            |bx| {
                if upsample_above != 0 {
                    let t = load_a8x2(bx);
                    (t.0, t.1)
                } else {
                    (load_a8(bx), load_a8(bx + 1))
                }
            },
            store_8,
        ),
        _ => dr_prediction_z2_WxH_impl(
            bw,
            bh,
            load_l16(-1),
            load_l16(0),
            load_l16(16),
            load_l16(32),
            load_l16(48),
            dx,
            dy,
            |o| (load_a16(o), load_a16(o + 1)),
            store_16,
        ),
    }
}

// Directional prediction, zone 2: 90 < angle < 180
// SAFETY: caller guarantees `dx > 0`, `dy > 0`, `upsample_above` and
// `upsample_left` are in `{0, 1}` (both `0` for `bw >= 16`), `dst` points to
// `bh` writable rows of `bw` `u8`s at `stride`, and `above`/`left` are readable
// over the exact spans below (note `left` is independent of `bh` and
// `upsample_left`):
// - `bw == 4`: `left` `[-2, 16)`; `above` `[-4, 4)` (`upsample_above == 0`) or
//   `[-8, 7)` (`upsample_above == 1`),
// - `bw == 8`: `left` `[-2, 32)`; `above` `[-8, 8)` (`upsample_above == 0`) or
//   `[-16, 15)` (`upsample_above == 1`),
// - `bw >= 16`: `left` `[-1, 64)`; `above` `[-16, bw)`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z2_neon(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    above: *const u8,
    left: *const u8,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    dr_prediction_z2_dispatch(
        bw,
        bh,
        upsample_above,
        upsample_left,
        dx,
        dy,
        |o| load_unaligned_u8_4x1(above.offset(o)),
        |o| vld1_u8(above.offset(o)),
        |o| vld2_u8(above.offset(o)),
        |o| vld1q_u8(above.offset(o)),
        |o| vld1q_u8(left.offset(o)),
        |r, v| store_u8_4x1(dst.offset(r as isize * stride), v),
        |r, v| vst1_u8(dst.offset(r as isize * stride), v),
        |r, c, v| vst1q_u8(dst.offset(r as isize * stride + c), v),
    );
}

/* ---------------------P R E D I C T I O N   Z 3--------------------------- */

#[inline]
#[target_feature(enable = "neon")]
fn aom_reinterpret_u8_u16_x2(src: uint16x4x2_t) -> uint8x8x2_t {
    uint8x8x2_t(vreinterpret_u8_u16(src.0), vreinterpret_u8_u16(src.1))
}

#[inline]
#[target_feature(enable = "neon")]
fn aom_reinterpretq_u8_u16_x2(src: uint16x8x2_t) -> uint8x16x2_t {
    uint8x16x2_t(vreinterpretq_u8_u16(src.0), vreinterpretq_u8_u16(src.1))
}

#[inline]
#[target_feature(enable = "neon")]
fn vtrnq_u64_to_u8(a0: uint32x4_t, a1: uint32x4_t) -> (uint8x16_t, uint8x16_t) {
    (
        vreinterpretq_u8_u64(vtrn1q_u64(vreinterpretq_u64_u32(a0), vreinterpretq_u64_u32(a1))),
        vreinterpretq_u8_u64(vtrn2q_u64(vreinterpretq_u64_u32(a0), vreinterpretq_u64_u32(a1))),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn z3_transpose_u8_4x4(x: &[uint8x8_t; 4]) -> uint8x8x2_t {
    let w0 = vzip_u8(x[0], x[1]);
    let w1 = vzip_u8(x[2], x[3]);
    aom_reinterpret_u8_u16_x2(vzip_u16(vreinterpret_u16_u8(w0.0), vreinterpret_u16_u8(w1.0)))
}

#[inline]
#[target_feature(enable = "neon")]
fn z3_transpose_u8_8x4(x: &[uint8x8_t; 4]) -> [uint8x8x2_t; 2] {
    let w0 = vzip_u8(x[0], x[1]);
    let w1 = vzip_u8(x[2], x[3]);
    [
        aom_reinterpret_u8_u16_x2(vzip_u16(vreinterpret_u16_u8(w0.0), vreinterpret_u16_u8(w1.0))),
        aom_reinterpret_u8_u16_x2(vzip_u16(vreinterpret_u16_u8(w0.1), vreinterpret_u16_u8(w1.1))),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn z3_transpose_u8_16x4(x: &[uint8x16_t; 4]) -> [uint8x16x2_t; 2] {
    let w0 = vzipq_u8(x[0], x[1]);
    let w1 = vzipq_u8(x[2], x[3]);
    [
        aom_reinterpretq_u8_u16_x2(vzipq_u16(
            vreinterpretq_u16_u8(w0.0),
            vreinterpretq_u16_u8(w1.0),
        )),
        aom_reinterpretq_u8_u16_x2(vzipq_u16(
            vreinterpretq_u16_u8(w0.1),
            vreinterpretq_u16_u8(w1.1),
        )),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_u8_8x8(a: &[uint8x8_t; 8]) -> [uint8x8_t; 8] {
    let b0 = vtrnq_u8(vcombine_u8(a[0], a[4]), vcombine_u8(a[1], a[5]));
    let b1 = vtrnq_u8(vcombine_u8(a[2], a[6]), vcombine_u8(a[3], a[7]));
    let c0 = vtrnq_u16(vreinterpretq_u16_u8(b0.0), vreinterpretq_u16_u8(b1.0));
    let c1 = vtrnq_u16(vreinterpretq_u16_u8(b0.1), vreinterpretq_u16_u8(b1.1));
    let d0 = vuzpq_u32(vreinterpretq_u32_u16(c0.0), vreinterpretq_u32_u16(c1.0));
    let d1 = vuzpq_u32(vreinterpretq_u32_u16(c0.1), vreinterpretq_u32_u16(c1.1));
    [
        vreinterpret_u8_u32(vget_low_u32(d0.0)),
        vreinterpret_u8_u32(vget_high_u32(d0.0)),
        vreinterpret_u8_u32(vget_low_u32(d1.0)),
        vreinterpret_u8_u32(vget_high_u32(d1.0)),
        vreinterpret_u8_u32(vget_low_u32(d0.1)),
        vreinterpret_u8_u32(vget_high_u32(d0.1)),
        vreinterpret_u8_u32(vget_low_u32(d1.1)),
        vreinterpret_u8_u32(vget_high_u32(d1.1)),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_u8_8x16(x: &[uint8x8_t; 16]) -> [uint8x16_t; 8] {
    let w0 = vzip_u8(x[0], x[1]);
    let w1 = vzip_u8(x[2], x[3]);
    let w2 = vzip_u8(x[4], x[5]);
    let w3 = vzip_u8(x[6], x[7]);
    let w8 = vzip_u8(x[8], x[9]);
    let w9 = vzip_u8(x[10], x[11]);
    let w10 = vzip_u8(x[12], x[13]);
    let w11 = vzip_u8(x[14], x[15]);

    let w4 = vzip_u16(vreinterpret_u16_u8(w0.0), vreinterpret_u16_u8(w1.0));
    let w5 = vzip_u16(vreinterpret_u16_u8(w2.0), vreinterpret_u16_u8(w3.0));
    let w12 = vzip_u16(vreinterpret_u16_u8(w8.0), vreinterpret_u16_u8(w9.0));
    let w13 = vzip_u16(vreinterpret_u16_u8(w10.0), vreinterpret_u16_u8(w11.0));

    let w6 = vzip_u32(vreinterpret_u32_u16(w4.0), vreinterpret_u32_u16(w5.0));
    let w7 = vzip_u32(vreinterpret_u32_u16(w4.1), vreinterpret_u32_u16(w5.1));
    let w14 = vzip_u32(vreinterpret_u32_u16(w12.0), vreinterpret_u32_u16(w13.0));
    let w15 = vzip_u32(vreinterpret_u32_u16(w12.1), vreinterpret_u32_u16(w13.1));

    let w4b = vzip_u16(vreinterpret_u16_u8(w0.1), vreinterpret_u16_u8(w1.1));
    let w5b = vzip_u16(vreinterpret_u16_u8(w2.1), vreinterpret_u16_u8(w3.1));
    let w12b = vzip_u16(vreinterpret_u16_u8(w8.1), vreinterpret_u16_u8(w9.1));
    let w13b = vzip_u16(vreinterpret_u16_u8(w10.1), vreinterpret_u16_u8(w11.1));

    let w6b = vzip_u32(vreinterpret_u32_u16(w4b.0), vreinterpret_u32_u16(w5b.0));
    let w7b = vzip_u32(vreinterpret_u32_u16(w4b.1), vreinterpret_u32_u16(w5b.1));
    let w14b = vzip_u32(vreinterpret_u32_u16(w12b.0), vreinterpret_u32_u16(w13b.0));
    let w15b = vzip_u32(vreinterpret_u32_u16(w12b.1), vreinterpret_u32_u16(w13b.1));

    [
        vreinterpretq_u8_u32(vcombine_u32(w6.0, w14.0)),
        vreinterpretq_u8_u32(vcombine_u32(w6.1, w14.1)),
        vreinterpretq_u8_u32(vcombine_u32(w7.0, w15.0)),
        vreinterpretq_u8_u32(vcombine_u32(w7.1, w15.1)),
        vreinterpretq_u8_u32(vcombine_u32(w6b.0, w14b.0)),
        vreinterpretq_u8_u32(vcombine_u32(w6b.1, w14b.1)),
        vreinterpretq_u8_u32(vcombine_u32(w7b.0, w15b.0)),
        vreinterpretq_u8_u32(vcombine_u32(w7b.1, w15b.1)),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_u8_16x8(x: &[uint8x16_t; 8]) -> [uint8x8_t; 16] {
    let w0 = vzipq_u8(x[0], x[1]);
    let w1 = vzipq_u8(x[2], x[3]);
    let w2 = vzipq_u8(x[4], x[5]);
    let w3 = vzipq_u8(x[6], x[7]);

    let w4 = vzipq_u16(vreinterpretq_u16_u8(w0.0), vreinterpretq_u16_u8(w1.0));
    let w5 = vzipq_u16(vreinterpretq_u16_u8(w2.0), vreinterpretq_u16_u8(w3.0));
    let w6 = vzipq_u16(vreinterpretq_u16_u8(w0.1), vreinterpretq_u16_u8(w1.1));
    let w7 = vzipq_u16(vreinterpretq_u16_u8(w2.1), vreinterpretq_u16_u8(w3.1));

    let w8 = vzipq_u32(vreinterpretq_u32_u16(w4.0), vreinterpretq_u32_u16(w5.0));
    let w9 = vzipq_u32(vreinterpretq_u32_u16(w6.0), vreinterpretq_u32_u16(w7.0));
    let w10 = vzipq_u32(vreinterpretq_u32_u16(w4.1), vreinterpretq_u32_u16(w5.1));
    let w11 = vzipq_u32(vreinterpretq_u32_u16(w6.1), vreinterpretq_u32_u16(w7.1));

    [
        vreinterpret_u8_u32(vget_low_u32(w8.0)),
        vreinterpret_u8_u32(vget_high_u32(w8.0)),
        vreinterpret_u8_u32(vget_low_u32(w8.1)),
        vreinterpret_u8_u32(vget_high_u32(w8.1)),
        vreinterpret_u8_u32(vget_low_u32(w10.0)),
        vreinterpret_u8_u32(vget_high_u32(w10.0)),
        vreinterpret_u8_u32(vget_low_u32(w10.1)),
        vreinterpret_u8_u32(vget_high_u32(w10.1)),
        vreinterpret_u8_u32(vget_low_u32(w9.0)),
        vreinterpret_u8_u32(vget_high_u32(w9.0)),
        vreinterpret_u8_u32(vget_low_u32(w9.1)),
        vreinterpret_u8_u32(vget_high_u32(w9.1)),
        vreinterpret_u8_u32(vget_low_u32(w11.0)),
        vreinterpret_u8_u32(vget_high_u32(w11.0)),
        vreinterpret_u8_u32(vget_low_u32(w11.1)),
        vreinterpret_u8_u32(vget_high_u32(w11.1)),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_u8_16x16(x: &[uint8x16_t; 16]) -> [uint8x16_t; 16] {
    let w0 = vzipq_u8(x[0], x[1]);
    let w1 = vzipq_u8(x[2], x[3]);
    let w2 = vzipq_u8(x[4], x[5]);
    let w3 = vzipq_u8(x[6], x[7]);
    let w4 = vzipq_u8(x[8], x[9]);
    let w5 = vzipq_u8(x[10], x[11]);
    let w6 = vzipq_u8(x[12], x[13]);
    let w7 = vzipq_u8(x[14], x[15]);

    let w8 = vzipq_u16(vreinterpretq_u16_u8(w0.0), vreinterpretq_u16_u8(w1.0));
    let w9 = vzipq_u16(vreinterpretq_u16_u8(w2.0), vreinterpretq_u16_u8(w3.0));
    let w10 = vzipq_u16(vreinterpretq_u16_u8(w4.0), vreinterpretq_u16_u8(w5.0));
    let w11 = vzipq_u16(vreinterpretq_u16_u8(w6.0), vreinterpretq_u16_u8(w7.0));

    let w12 = vzipq_u32(vreinterpretq_u32_u16(w8.0), vreinterpretq_u32_u16(w9.0));
    let w13 = vzipq_u32(vreinterpretq_u32_u16(w10.0), vreinterpretq_u32_u16(w11.0));
    let w14 = vzipq_u32(vreinterpretq_u32_u16(w8.1), vreinterpretq_u32_u16(w9.1));
    let w15 = vzipq_u32(vreinterpretq_u32_u16(w10.1), vreinterpretq_u32_u16(w11.1));

    let (d0, d1) = vtrnq_u64_to_u8(w12.0, w13.0);
    let (d2, d3) = vtrnq_u64_to_u8(w12.1, w13.1);
    let (d4, d5) = vtrnq_u64_to_u8(w14.0, w15.0);
    let (d6, d7) = vtrnq_u64_to_u8(w14.1, w15.1);

    let w8b = vzipq_u16(vreinterpretq_u16_u8(w0.1), vreinterpretq_u16_u8(w1.1));
    let w9b = vzipq_u16(vreinterpretq_u16_u8(w2.1), vreinterpretq_u16_u8(w3.1));
    let w10b = vzipq_u16(vreinterpretq_u16_u8(w4.1), vreinterpretq_u16_u8(w5.1));
    let w11b = vzipq_u16(vreinterpretq_u16_u8(w6.1), vreinterpretq_u16_u8(w7.1));

    let w12b = vzipq_u32(vreinterpretq_u32_u16(w8b.0), vreinterpretq_u32_u16(w9b.0));
    let w13b = vzipq_u32(vreinterpretq_u32_u16(w10b.0), vreinterpretq_u32_u16(w11b.0));
    let w14b = vzipq_u32(vreinterpretq_u32_u16(w8b.1), vreinterpretq_u32_u16(w9b.1));
    let w15b = vzipq_u32(vreinterpretq_u32_u16(w10b.1), vreinterpretq_u32_u16(w11b.1));

    let (d8, d9) = vtrnq_u64_to_u8(w12b.0, w13b.0);
    let (d10, d11) = vtrnq_u64_to_u8(w12b.1, w13b.1);
    let (d12, d13) = vtrnq_u64_to_u8(w14b.0, w15b.0);
    let (d14, d15) = vtrnq_u64_to_u8(w14b.1, w15b.1);

    [
        d0, d1, d2, d3, d4, d5, d6, d7, d8, d9, d10, d11, d12, d13, d14, d15,
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_u8_32x16(lo: &[uint8x16_t; 16], hi: &[uint8x16_t; 16]) -> ([uint8x16_t; 16], [uint8x16_t; 16]) {
    (transpose_u8_16x16(lo), transpose_u8_16x16(hi))
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_4x4_impl<const UPSAMPLE: bool>(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_4x2: impl FnMut(usize, uint8x8_t),
) {
    let mut dstvec = [vdup_n_u8(0); 4];
    dr_prediction_z1_small_impl::<UPSAMPLE>(4, 4, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let dest = z3_transpose_u8_4x4(&dstvec);
    store_4x2(0, dest.0);
    store_4x2(2, dest.1);
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_8x8_impl<const UPSAMPLE: bool>(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_8: impl FnMut(usize, uint8x8_t),
) {
    let mut dstvec = [vdup_n_u8(0); 8];
    dr_prediction_z1_small_impl::<UPSAMPLE>(8, 8, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = transpose_u8_8x8(&dstvec);
    for i in 0..8 {
        store_8(i, d[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_4x8_impl<const UPSAMPLE: bool>(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_4x2: impl FnMut(usize, uint8x8_t),
) {
    let mut dstvec = [vdup_n_u8(0); 4];
    dr_prediction_z1_small_impl::<UPSAMPLE>(8, 4, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = z3_transpose_u8_8x4(&dstvec);
    store_4x2(0, d[0].0);
    store_4x2(2, d[0].1);
    store_4x2(4, d[1].0);
    store_4x2(6, d[1].1);
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_8x4_impl<const UPSAMPLE: bool>(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_8: impl FnMut(usize, uint8x8_t),
) {
    let mut dstvec = [vdup_n_u8(0); 8];
    dr_prediction_z1_small_impl::<UPSAMPLE>(4, 8, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = transpose_u8_8x8(&dstvec);
    for i in 0..4 {
        store_8(i, d[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_8x16_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_8: impl FnMut(usize, uint8x8_t),
) {
    let mut dstvec = [vdupq_n_u8(0); 8];
    dr_prediction_z1_large_impl(16, 8, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = transpose_u8_16x8(&dstvec);
    for i in 0..16 {
        store_8(i, d[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_16x8_impl<const UPSAMPLE: bool>(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut dstvec = [vdup_n_u8(0); 16];
    dr_prediction_z1_small_impl::<UPSAMPLE>(8, 16, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = transpose_u8_8x16(&dstvec);
    for i in 0..8 {
        store_16(i, 0, d[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_4x16_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_4x4: impl FnMut(usize, uint8x16_t),
) {
    let mut dstvec = [vdupq_n_u8(0); 4];
    dr_prediction_z1_large_impl(16, 4, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = z3_transpose_u8_16x4(&dstvec);
    store_4x4(0, d[0].0);
    store_4x4(4, d[0].1);
    store_4x4(8, d[1].0);
    store_4x4(12, d[1].1);
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_16x4_impl<const UPSAMPLE: bool>(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut dstvec = [vdup_n_u8(0); 16];
    dr_prediction_z1_small_impl::<UPSAMPLE>(4, 16, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = transpose_u8_8x16(&dstvec);
    for i in 0..4 {
        store_16(i, 0, d[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_8x32_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_8: impl FnMut(usize, uint8x8_t),
) {
    let mut lo = [vdupq_n_u8(0); 16];
    let mut hi = [vdupq_n_u8(0); 16];
    dr_prediction_z1_32xh_impl(8, left_max, dy, load_pair, |r, v0, v1| {
        lo[r] = v0;
        hi[r] = v1;
    });
    let (d0, d1) = transpose_u8_32x16(&lo, &hi);
    for i in 0..16 {
        store_8(i, vget_low_u8(d0[i]));
        store_8(i + 16, vget_low_u8(d1[i]));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_32x8_impl<const UPSAMPLE: bool>(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> uint8x8x2_t,
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut lo = [vdup_n_u8(0); 16];
    let mut hi = [vdup_n_u8(0); 16];
    dr_prediction_z1_small_impl::<UPSAMPLE>(8, 32, left_max, dy, load_pair, |r, v| {
        if r < 16 {
            lo[r] = v;
        } else {
            hi[r - 16] = v;
        }
    });
    let d0 = transpose_u8_8x16(&lo);
    let d1 = transpose_u8_8x16(&hi);
    for i in 0..8 {
        store_16(i, 0, d0[i]);
        store_16(i, 16, d1[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_16x16_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut dstvec = [vdupq_n_u8(0); 16];
    dr_prediction_z1_large_impl(16, 16, left_max, dy, load_pair, |r, v| {
        dstvec[r] = v;
    });
    let d = transpose_u8_16x16(&dstvec);
    for i in 0..16 {
        store_16(i, 0, d[i]);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_32x32_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut lo0 = [vdupq_n_u8(0); 16];
    let mut hi0 = [vdupq_n_u8(0); 16];
    let mut lo1 = [vdupq_n_u8(0); 16];
    let mut hi1 = [vdupq_n_u8(0); 16];
    dr_prediction_z1_32xh_impl(32, left_max, dy, load_pair, |r, v0, v1| {
        if r < 16 {
            lo0[r] = v0;
            hi0[r] = v1;
        } else {
            lo1[r - 16] = v0;
            hi1[r - 16] = v1;
        }
    });
    let (a0, a1) = transpose_u8_32x16(&lo0, &hi0);
    let (b0, b1) = transpose_u8_32x16(&lo1, &hi1);
    for i in 0..16 {
        store_16(i, 0, a0[i]);
        store_16(i, 16, b0[i]);
        store_16(i + 16, 0, a1[i]);
        store_16(i + 16, 16, b1[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_16x32_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut lo = [vdupq_n_u8(0); 16];
    let mut hi = [vdupq_n_u8(0); 16];
    dr_prediction_z1_32xh_impl(16, left_max, dy, load_pair, |r, v0, v1| {
        lo[r] = v0;
        hi[r] = v1;
    });
    let (d0, d1) = transpose_u8_32x16(&lo, &hi);
    for i in 0..16 {
        store_16(i, 0, d0[i]);
        store_16(i + 16, 0, d1[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_32x16_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut blk0 = [vdupq_n_u8(0); 16];
    let mut blk1 = [vdupq_n_u8(0); 16];
    dr_prediction_z1_large_impl(16, 32, left_max, dy, load_pair, |r, v| {
        if r < 16 {
            blk0[r] = v;
        } else {
            blk1[r - 16] = v;
        }
    });
    let d0 = transpose_u8_16x16(&blk0);
    let d1 = transpose_u8_16x16(&blk1);
    for j in 0..16 {
        store_16(j, 0, d0[j]);
        store_16(j, 16, d1[j]);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_64x16_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut blks = [[vdupq_n_u8(0); 16]; 4];
    dr_prediction_z1_large_impl(16, 64, left_max, dy, load_pair, |r, v| {
        blks[r >> 4][r & 15] = v;
    });
    for b in 0..4usize {
        let d = transpose_u8_16x16(&blks[b]);
        for j in 0..16 {
            store_16(j, b * 16, d[j]);
        }
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_64x32_impl(
    left_max: u8,
    dy: i32,
    load_pair: impl FnMut(isize) -> (uint8x16_t, uint8x16_t),
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut lo = [[vdupq_n_u8(0); 16]; 4];
    let mut hi = [[vdupq_n_u8(0); 16]; 4];
    dr_prediction_z1_32xh_impl(64, left_max, dy, load_pair, |r, v0, v1| {
        lo[r >> 4][r & 15] = v0;
        hi[r >> 4][r & 15] = v1;
    });
    for b in 0..4usize {
        let (d0, d1) = transpose_u8_32x16(&lo[b], &hi[b]);
        for j in 0..16 {
            store_16(j, b * 16, d0[j]);
            store_16(j + 16, b * 16, d1[j]);
        }
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_64_height_impl<const W_BLKS: usize>(
    left_max: u8,
    dy: i32,
    load_16: impl FnMut(isize) -> uint8x16_t,
    mut store_16: impl FnMut(usize, usize, uint8x16_t),
) {
    let mut tiles = [[[vdupq_n_u8(0); 16]; 4]; W_BLKS];
    dr_prediction_z1_64xh_impl((W_BLKS * 16) as i32, left_max, dy, load_16, |r, c, v| {
        tiles[r >> 4][c][r & 15] = v;
    });
    for c in 0..4usize {
        for b in 0..W_BLKS {
            let d = transpose_u8_16x16(&tiles[b][c]);
            for j in 0..16 {
                store_16(c * 16 + j, b * 16, d[j]);
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn dr_prediction_z3_dispatch(
    bw: i32,
    bh: i32,
    upsample_left: i32,
    dy: i32,
    load_l1: impl Fn(isize) -> u8 + Copy,
    load_l8: impl Fn(isize) -> uint8x8_t + Copy,
    load_l8x2: impl Fn(isize) -> uint8x8x2_t + Copy,
    load_l16: impl Fn(isize) -> uint8x16_t + Copy,
    store_4x2: impl Fn(usize, uint8x8_t) + Copy,
    store_4x4: impl Fn(usize, uint8x16_t) + Copy,
    store_8: impl Fn(usize, uint8x8_t) + Copy,
    store_16: impl Fn(usize, usize, uint8x16_t) + Copy,
) {
    let max_base_y_up = ((bw + bh) - 1) << upsample_left;
    let max_base_y = (bw + bh) - 1;
    let load_small_u0 = move |base: isize| uint8x8x2_t(load_l8(base), load_l8(base + 1));
    let load_large_pair = move |base: isize| (load_l16(base), load_l16(base + 1));

    match (bw, bh) {
        (4, 4) => {
            let lmax = load_l1(max_base_y_up as isize);
            if upsample_left != 0 { dr_prediction_z3_4x4_impl::<true>(lmax, dy, load_l8x2, store_4x2); }
            else { dr_prediction_z3_4x4_impl::<false>(lmax, dy, load_small_u0, store_4x2); }
        }
        (4, 8) => {
            let lmax = load_l1(max_base_y_up as isize);
            if upsample_left != 0 { dr_prediction_z3_4x8_impl::<true>(lmax, dy, load_l8x2, store_4x2); }
            else { dr_prediction_z3_4x8_impl::<false>(lmax, dy, load_small_u0, store_4x2); }
        }
        (4, 16) => dr_prediction_z3_4x16_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_4x4),
        (8, 4) => {
            let lmax = load_l1(max_base_y_up as isize);
            if upsample_left != 0 { dr_prediction_z3_8x4_impl::<true>(lmax, dy, load_l8x2, store_8); }
            else { dr_prediction_z3_8x4_impl::<false>(lmax, dy, load_small_u0, store_8); }
        }
        (8, 8) => {
            let lmax = load_l1(max_base_y_up as isize);
            if upsample_left != 0 { dr_prediction_z3_8x8_impl::<true>(lmax, dy, load_l8x2, store_8); }
            else { dr_prediction_z3_8x8_impl::<false>(lmax, dy, load_small_u0, store_8); }
        }
        (8, 16) => dr_prediction_z3_8x16_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_8),
        (8, 32) => dr_prediction_z3_8x32_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_8),
        (16, 4) => {
            let lmax = load_l1(max_base_y_up as isize);
            if upsample_left != 0 { dr_prediction_z3_16x4_impl::<true>(lmax, dy, load_l8x2, store_16); }
            else { dr_prediction_z3_16x4_impl::<false>(lmax, dy, load_small_u0, store_16); }
        }
        (16, 8) => {
            let lmax = load_l1(max_base_y_up as isize);
            if upsample_left != 0 { dr_prediction_z3_16x8_impl::<true>(lmax, dy, load_l8x2, store_16); }
            else { dr_prediction_z3_16x8_impl::<false>(lmax, dy, load_small_u0, store_16); }
        }
        (16, 16) => dr_prediction_z3_16x16_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_16),
        (16, 32) => dr_prediction_z3_16x32_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_16),
        (16, 64) => dr_prediction_z3_64_height_impl::<1>(load_l1(max_base_y as isize), dy, load_l16, store_16),
        (32, 8) => {
            let lmax = load_l1(max_base_y_up as isize);
            if upsample_left != 0 { dr_prediction_z3_32x8_impl::<true>(lmax, dy, load_l8x2, store_16); }
            else { dr_prediction_z3_32x8_impl::<false>(lmax, dy, load_small_u0, store_16); }
        }
        (32, 16) => dr_prediction_z3_32x16_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_16),
        (32, 32) => dr_prediction_z3_32x32_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_16),
        (32, 64) => dr_prediction_z3_64_height_impl::<2>(load_l1(max_base_y as isize), dy, load_l16, store_16),
        (64, 16) => dr_prediction_z3_64x16_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_16),
        (64, 32) => dr_prediction_z3_64x32_impl(load_l1(max_base_y as isize), dy, load_large_pair, store_16),
        (64, 64) => dr_prediction_z3_64_height_impl::<4>(load_l1(max_base_y as isize), dy, load_l16, store_16),
        _ => debug_assert!(false),
    }
}

// Directional prediction, zone 3: 180 < angle < 270
// SAFETY: caller guarantees `dx == 1`, `dy > 0`, `upsample_left` is in `{0, 1}`
// (`0` for `bh >= 16`), `(bw, bh)` is a valid AV1 block size, `dst` points to
// `bh` writable rows of `bw` `u8`s at `stride`, and `left` is readable over:
// - `[0, bw + bh + 7)` when `bh in {4, 8}` and `upsample_left == 0`,
// - `[0, 2 * (bw + bh - 1) + 14)` when `bh in {4, 8}` and `upsample_left == 1`,
// - `[0, bw + bh + 15)` when `bh in {16, 32}`,
// - `[0, bw + 64)` when `bh == 64`.
pub unsafe extern "C-unwind" fn av1_dr_prediction_z3_neon(
    dst: *mut u8,
    stride: isize,
    bw: i32,
    bh: i32,
    _above: *const u8,
    left: *const u8,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    debug_assert!(dx == 1 && dy > 0);
    dr_prediction_z3_dispatch(
        bw,
        bh,
        upsample_left,
        dy,
        move |o| *left.offset(o),
        move |o| vld1_u8(left.offset(o)),
        move |o| vld2_u8(left.offset(o)),
        move |o| vld1q_u8(left.offset(o)),
        move |r, v| store_u8x4_strided_x2(dst.offset(stride * r as isize), stride, v),
        move |r, v| store_u8x4_strided_x4(dst.offset(stride * r as isize), stride, v),
        move |r, v| vst1_u8(dst.offset(stride * r as isize), v),
        move |r, c, v| vst1q_u8(dst.offset(stride * r as isize + c as isize), v),
    );
}
