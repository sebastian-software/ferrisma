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
use core::mem::MaybeUninit;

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
    ld_u8x16(s)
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

// Safe slice load/store helpers for DC, V, and H predictors.
#[inline]
#[target_feature(enable = "neon")]
fn dc_load_partial_sum_slice(s: &[u8], n: i32) -> uint16x8_t {
    match n {
        4 => dc_sum_4_vec(ld_u8x4_at(s, 0)),
        8 => dc_sum_8_vec(ld_u8x8_at(s, 0)),
        16 => dc_partial_sum_16_vec(ld_u8x16_at(s, 0)),
        32 => dc_partial_sum_32_vec(ld_u8x16_at(s, 0), ld_u8x16_at(s, 16)),
        _ => dc_partial_sum_64_vec(
            ld_u8x16_at(s, 0),
            ld_u8x16_at(s, 16),
            ld_u8x16_at(s, 32),
            ld_u8x16_at(s, 48),
        ),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_load_full_sum_slice(s: &[u8], n: i32) -> uint16x8_t {
    let partial = dc_load_partial_sum_slice(s, n);
    if n >= 16 {
        horizontal_add_and_broadcast_u16x8(partial)
    } else {
        partial
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn fill_narrow_u8_plane(
    dst: &mut Plane2DMut<'_, MaybeUninit<u8>>,
    w: usize,
    h: usize,
    val: uint8x8_t,
) {
    if w == 4 {
        for y in 0..h {
            st_u8x4_uninit(row_mut_arr(dst, y), val);
        }
    } else {
        for y in 0..h {
            st_u8x8_uninit(row_mut_arr(dst, y), val);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn fill_wide_u8_plane(
    dst: &mut Plane2DMut<'_, MaybeUninit<u8>>,
    w: usize,
    h: usize,
    val: uint8x16_t,
) {
    match w {
        16 => {
            for y in 0..h {
                st_u8x16_uninit(row_mut_arr(dst, y), val);
            }
        }
        32 => {
            for y in 0..h {
                for c in row_mut_arr::<_, 32>(dst, y).as_chunks_mut::<16>().0 {
                    st_u8x16_uninit(c, val);
                }
            }
        }
        _ => {
            for y in 0..h {
                for c in row_mut_arr::<_, 64>(dst, y).as_chunks_mut::<16>().0 {
                    st_u8x16_uninit(c, val);
                }
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dc_square_plane<const N: usize, const SHIFT: i32>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    above: &[u8],
    left: &[u8],
) {
    match N {
        4 => fill_narrow_u8_plane(&mut dst, 4, 4, dc_square_4_vec(ld_u8x4_at(above, 0), ld_u8x4_at(left, 0))),
        8 => fill_narrow_u8_plane(&mut dst, 8, 8, dc_square_8_vec(ld_u8x8_at(above, 0), ld_u8x8_at(left, 0))),
        _ => {
            let dc = dc_square_wide_vec::<SHIFT>(
                dc_load_partial_sum_slice(above, N as i32),
                dc_load_partial_sum_slice(left, N as i32),
            );
            fill_wide_u8_plane(&mut dst, N, N, dc);
        }
    }
}

//------------------------------------------------------------------------------
// DC square & rectangular entry points

macro_rules! dc_square_predictor {
    ($name:ident, $n:literal, $shift:literal) => {
        // SAFETY: caller guarantees `dst` points to `$n` writable rows of `$n` `u8`
        // elements at `stride`, and `above`/`left` each point to `$n` readable `u8`s.
        pub unsafe extern "C-unwind" fn $name(
            dst: *mut u8,
            stride: isize,
            above: *const u8,
            left: *const u8,
        ) {
            let d = Plane2DMut::from_raw(dst.cast(), stride, $n, $n);
            dc_square_plane::<$n, $shift>(d, core::slice::from_raw_parts(above, $n), core::slice::from_raw_parts(left, $n));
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
fn dc_rect_plane<const W: usize, const H: usize, const SHIFT: i32, const MULT: i32>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    above: &[u8],
    left: &[u8],
) {
    let sum_al = match (W, H) {
        (4, 8) => vaddl_u8(ld_u8x4_at(above, 0), ld_u8x8_at(left, 0)),
        (8, 4) => vaddl_u8(ld_u8x8_at(above, 0), ld_u8x4_at(left, 0)),
        (4, 16) => vaddw_u8(dc_partial_sum_16_vec(ld_u8x16_at(left, 0)), ld_u8x4_at(above, 0)),
        (16, 4) => vaddw_u8(dc_partial_sum_16_vec(ld_u8x16_at(above, 0)), ld_u8x4_at(left, 0)),
        (8, 16) => vaddw_u8(dc_partial_sum_16_vec(ld_u8x16_at(left, 0)), ld_u8x8_at(above, 0)),
        (16, 8) => vaddw_u8(dc_partial_sum_16_vec(ld_u8x16_at(above, 0)), ld_u8x8_at(left, 0)),
        (8, 32) => vaddw_u8(dc_load_partial_sum_slice(left, 32), ld_u8x8_at(above, 0)),
        (32, 8) => vaddw_u8(dc_load_partial_sum_slice(above, 32), ld_u8x8_at(left, 0)),
        _ => vaddq_u16(dc_load_partial_sum_slice(above, W as i32), dc_load_partial_sum_slice(left, H as i32)),
    };
    let dc = dc_rect_value(W as i32, H as i32, sum_al, SHIFT, MULT);
    if W <= 8 {
        fill_narrow_u8_plane(&mut dst, W, H, vdup_n_u8(dc));
    } else {
        fill_wide_u8_plane(&mut dst, W, H, vdupq_n_u8(dc));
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
            let d = Plane2DMut::from_raw(dst.cast(), stride, $w, $h);
            dc_rect_plane::<$w, $h, $shift, $mult>(d, core::slice::from_raw_parts(above, $w), core::slice::from_raw_parts(left, $h));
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

#[inline]
#[target_feature(enable = "neon")]
fn dc_128_plane<const W: usize, const H: usize>(mut dst: Plane2DMut<'_, MaybeUninit<u8>>) {
    if W <= 8 {
        fill_narrow_u8_plane(&mut dst, W, H, vdup_n_u8(0x80));
    } else {
        fill_wide_u8_plane(&mut dst, W, H, vdupq_n_u8(0x80));
    }
}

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
            dc_128_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h));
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

#[inline]
#[target_feature(enable = "neon")]
fn dc_single_plane<const W: usize, const H: usize, const N: i32, const SHIFT: i32>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    edge: &[u8],
) {
    let sum = dc_load_full_sum_slice(edge, N);
    if W <= 8 {
        fill_narrow_u8_plane(&mut dst, W, H, dc_single_narrow_vec::<SHIFT>(sum));
    } else {
        fill_wide_u8_plane(&mut dst, W, H, dc_single_wide_vec::<SHIFT>(sum));
    }
}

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
            dc_single_plane::<$w, $h, $h, $shift>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(left, $h));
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
            dc_single_plane::<$w, $h, $w, $shift>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(above, $w));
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
fn v_predictor_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    above: &[u8],
) {
    match W {
        4 => fill_narrow_u8_plane(&mut dst, 4, H, ld_u8x4_at(above, 0)),
        8 => fill_narrow_u8_plane(&mut dst, 8, H, ld_u8x8_at(above, 0)),
        16 => {
            let d0 = ld_u8x16_at(above, 0);
            for y in 0..H {
                st_u8x16_uninit(row_mut_arr(&mut dst, y), d0);
            }
        }
        32 => {
            let (d0, d1) = (ld_u8x16_at(above, 0), ld_u8x16_at(above, 16));
            for y in 0..H {
                let (c, _) = row_mut_arr::<_, 32>(&mut dst, y).as_chunks_mut::<16>();
                st_u8x16_uninit(&mut c[0], d0);
                st_u8x16_uninit(&mut c[1], d1);
            }
        }
        _ => {
            let (d0, d1, d2, d3) = (
                ld_u8x16_at(above, 0),
                ld_u8x16_at(above, 16),
                ld_u8x16_at(above, 32),
                ld_u8x16_at(above, 48),
            );
            for y in 0..H {
                let (c, _) = row_mut_arr::<_, 64>(&mut dst, y).as_chunks_mut::<16>();
                st_u8x16_uninit(&mut c[0], d0);
                st_u8x16_uninit(&mut c[1], d1);
                st_u8x16_uninit(&mut c[2], d2);
                st_u8x16_uninit(&mut c[3], d3);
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
            v_predictor_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(above, $w));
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

#[inline]
#[target_feature(enable = "neon")]
fn h_predictor_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    left: &[u8],
) {
    let left_arr: &[u8; H] = left[..H].try_into().unwrap();
    if W == 4 {
        for r in 0..H {
            st_u8x4_uninit(row_mut_arr(&mut dst, r), vdup_n_u8(left_arr[r]));
        }
    } else if W == 8 {
        for r in 0..H {
            st_u8x8_uninit(row_mut_arr(&mut dst, r), vdup_n_u8(left_arr[r]));
        }
    } else {
        for r in 0..H {
            let v = vdupq_n_u8(left_arr[r]);
            for c in row_mut_arr::<_, W>(&mut dst, r).as_chunks_mut::<16>().0 {
                st_u8x16_uninit(c, v);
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
            h_predictor_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), core::slice::from_raw_parts(left, $h));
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
fn smooth_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    above: &[u8; W],
    left: &[u8; H],
) {
    let tr = above[W - 1];
    let weights_y = smooth_weights_y(H);
    let top_right_v = vdup_n_u8(tr);
    let bottom_left_v = vdup_n_u8(left[H - 1]);
    match W {
        4 => {
            let top_v = ld_u8x4_at(above, 0);
            let weights_x_v = load_u8x4_arr(&SMOOTH_WEIGHTS_4);
            let scaled_weights_x = negate_s8(weights_x_v);
            let weighted_tr = vmull_u8(scaled_weights_x, top_right_v);
            for y in 0..H {
                let left_v = vdup_n_u8(left[y]);
                let weights_y_v = vdup_n_u8(weights_y[y]);
                let scaled_weights_y = negate_s8(weights_y_v);
                let weighted_bl = vmull_u8(scaled_weights_y, bottom_left_v);
                let weighted_top_bl = vmlal_u8(weighted_bl, weights_y_v, top_v);
                let weighted_left_tr = vmlal_u8(weighted_tr, weights_x_v, left_v);
                let avg = vhaddq_u16(weighted_top_bl, weighted_left_tr);
                st_u8x4_uninit(row_mut_arr(&mut dst, y), vrshrn_n_u16::<SMOOTH_WEIGHT_LOG2_SCALE>(avg));
            }
        }
        8 => {
            let top_v = ld_u8x8_at(above, 0);
            let weights_x_v = load_u8x8_arr(&SMOOTH_WEIGHTS_8);
            let scaled_weights_x = negate_s8(weights_x_v);
            let weighted_tr = vmull_u8(scaled_weights_x, top_right_v);
            for y in 0..H {
                let left_v = vdup_n_u8(left[y]);
                let weights_y_v = vdup_n_u8(weights_y[y]);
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
                st_u8x8_uninit(row_mut_arr(&mut dst, y), result);
            }
        }
        _ => {
            let wx_slice: &[[u8; 16]] = match W {
                16 => core::slice::from_ref(&SMOOTH_WEIGHTS_16),
                32 => &SMOOTH_WEIGHTS_32,
                _ => &SMOOTH_WEIGHTS_64,
            };
            for y in 0..H {
                let left_v = vdup_n_u8(left[y]);
                let weights_y_v = vdup_n_u8(weights_y[y]);
                let scaled_weights_y = negate_s8(weights_y_v);
                let weighted_bl = vmull_u8(scaled_weights_y, bottom_left_v);
                let row = row_mut_arr::<_, W>(&mut dst, y);
                for ((ac, wx), dc) in above
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .zip(wx_slice.iter())
                    .zip(row.as_chunks_mut::<16>().0.iter_mut())
                {
                    let wx_v = load_u8x16_arr(wx);
                    let pred = calculate_weights_and_predq(
                        ld_u8x16(ac),
                        left_v,
                        top_right_v,
                        weights_y_v,
                        wx_v,
                        negate_s8q(wx_v),
                        weighted_bl,
                    );
                    st_u8x16_uninit(dc, pred);
                }
            }
        }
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
            smooth_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), y_stride, $w, $h), &*above.cast(), &*left.cast());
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
fn smooth_v_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    above: &[u8; W],
    bl: u8,
) {
    match W {
        4 => smooth_v_narrow_impl(ld_u8x4_at(above, 0), bl, H, |y, v| st_u8x4_uninit(row_mut_arr(&mut dst, y), v)),
        8 => smooth_v_narrow_impl(ld_u8x8_at(above, 0), bl, H, |y, v| st_u8x8_uninit(row_mut_arr(&mut dst, y), v)),
        16 => smooth_v_wide_impl([ld_u8x16_at(above, 0)], bl, H, |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v)),
        32 => smooth_v_wide_impl([ld_u8x16_at(above, 0), ld_u8x16_at(above, 16)], bl, H, |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v)),
        _ => smooth_v_wide_impl(
            [ld_u8x16_at(above, 0), ld_u8x16_at(above, 16), ld_u8x16_at(above, 32), ld_u8x16_at(above, 48)],
            bl,
            H,
            |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v),
        ),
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
            smooth_v_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), y_stride, $w, $h), &*above.cast(), *left.add($h - 1));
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
fn smooth_h_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    tr: u8,
    left: &[u8; H],
) {
    match W {
        4 => smooth_h_narrow_impl(tr, load_u8x4_arr(&SMOOTH_WEIGHTS_4), left, |y, v| st_u8x4_uninit(row_mut_arr(&mut dst, y), v)),
        8 => smooth_h_narrow_impl(tr, load_u8x8_arr(&SMOOTH_WEIGHTS_8), left, |y, v| st_u8x8_uninit(row_mut_arr(&mut dst, y), v)),
        16 => smooth_h_wide_impl(tr, &[SMOOTH_WEIGHTS_16], left, |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v)),
        32 => smooth_h_wide_impl(tr, &SMOOTH_WEIGHTS_32, left, |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v)),
        _ => smooth_h_wide_impl(tr, &SMOOTH_WEIGHTS_64, left, |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v)),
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
            smooth_h_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), y_stride, $w, $h), *above.add($w - 1), &*left.cast());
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
fn paeth_plane<const W: usize, const H: usize>(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    tl: u8,
    above: &[u8; W],
    left: &[u8; H],
) {
    match W {
        4 => paeth_4or8_x_h_impl(tl, ld_u8x4_at(above, 0), left, |y, v| st_u8x4_uninit(row_mut_arr(&mut dst, y), v)),
        8 => paeth_4or8_x_h_impl(tl, ld_u8x8_at(above, 0), left, |y, v| st_u8x8_uninit(row_mut_arr(&mut dst, y), v)),
        16 => paeth16_plus_x_h_impl(tl, [ld_u8x16_at(above, 0)], left, |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v)),
        32 => paeth16_plus_x_h_impl(tl, [ld_u8x16_at(above, 0), ld_u8x16_at(above, 16)], left, |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v)),
        _ => paeth16_plus_x_h_impl(
            tl,
            [ld_u8x16_at(above, 0), ld_u8x16_at(above, 16), ld_u8x16_at(above, 32), ld_u8x16_at(above, 48)],
            left,
            |y, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, y, c), v),
        ),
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
            paeth_plane::<$w, $h>(Plane2DMut::from_raw(dst.cast(), stride, $w, $h), *above.offset(-1), &*above.cast(), &*left.cast());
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

#[inline(always)]
fn dr_z1_above_len(bw: i32, bh: i32, upsample_above: i32) -> usize {
    match bw {
        4 | 8 if upsample_above == 0 => (bw + bh + 7) as usize,
        4 | 8 => (2 * (bw + bh - 1) + 14) as usize,
        16 | 32 => (bw + bh + 15) as usize,
        64 => (64 + bh) as usize,
        _ => 0,
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z1_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    bw: i32,
    bh: i32,
    above: &[u8],
    upsample_above: i32,
    dx: i32,
) {
    let max_base_x = ((bw + bh) - 1) << upsample_above;
    match bw {
        4 => {
            let amax = above[max_base_x as usize];
            if upsample_above != 0 {
                dr_prediction_z1_small_impl::<true>(4, bh, amax, dx, |o| ld2_u8_at(above, o as usize), |r, v| st_u8x4_uninit(row_mut_arr(&mut dst, r), v));
            } else {
                dr_prediction_z1_small_impl::<false>(4, bh, amax, dx, |b| uint8x8x2_t(ld_u8x8_at(above, b as usize), ld_u8x8_at(above, (b + 1) as usize)), |r, v| st_u8x4_uninit(row_mut_arr(&mut dst, r), v));
            }
        }
        8 => {
            let amax = above[max_base_x as usize];
            if upsample_above != 0 {
                dr_prediction_z1_small_impl::<true>(8, bh, amax, dx, |o| ld2_u8_at(above, o as usize), |r, v| st_u8x8_uninit(row_mut_arr(&mut dst, r), v));
            } else {
                dr_prediction_z1_small_impl::<false>(8, bh, amax, dx, |b| uint8x8x2_t(ld_u8x8_at(above, b as usize), ld_u8x8_at(above, (b + 1) as usize)), |r, v| st_u8x8_uninit(row_mut_arr(&mut dst, r), v));
            }
        }
        16 => dr_prediction_z1_large_impl(16, bh, above[((16 + bh) - 1) as usize], dx, |b| (ld_u8x16_at(above, b as usize), ld_u8x16_at(above, (b + 1) as usize)), |r, v| st_u8x16_uninit(row_mut_arr(&mut dst, r), v)),
        32 => dr_prediction_z1_32xh_impl(bh, above[((32 + bh) - 1) as usize], dx, |b| (ld_u8x16_at(above, b as usize), ld_u8x16_at(above, (b + 1) as usize)), |r, v0, v1| {
            let (c, _) = row_mut_arr::<_, 32>(&mut dst, r).as_chunks_mut::<16>();
            st_u8x16_uninit(&mut c[0], v0);
            st_u8x16_uninit(&mut c[1], v1);
        }),
        64 => dr_prediction_z1_64xh_impl(bh, above[((64 + bh) - 1) as usize], dx, |o| ld_u8x16_at(above, o as usize), |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c * 16), v)),
        _ => {}
    }
}

// Directional prediction, zone 1: 0 < angle < 90
// SAFETY: caller guarantees `bw` is in `{4, 8, 16, 32, 64}`, `bh > 0`, `dx > 0`,
// `upsample_above` is in `{0, 1}` (`0` for `bw >= 16`), `dst` points to `bh`
// writable rows of `bw` `u8`s at `stride`, and `above` is readable over
// `[0, dr_z1_above_len(bw, bh, upsample_above))`.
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
    let d = Plane2DMut::from_raw(dst.cast(), stride, bw as usize, bh as usize);
    let a = core::slice::from_raw_parts(above, dr_z1_above_len(bw, bh, upsample_above));
    dr_prediction_z1_plane(d, bw, bh, a, upsample_above, dx);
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

#[inline(always)]
fn dr_z2_spans(bw: i32, upsample_above: i32) -> (isize, usize, isize, usize) {
    match bw {
        4 if upsample_above == 0 => (-4, 8, -2, 18),
        4 => (-8, 15, -2, 18),
        8 if upsample_above == 0 => (-8, 16, -2, 34),
        8 => (-16, 31, -2, 34),
        _ => (-16, bw as usize + 16, -1, 65),
    }
}

#[inline]
#[target_feature(enable = "neon")]
#[allow(clippy::too_many_arguments)]
fn dr_prediction_z2_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    bw: i32,
    bh: i32,
    above: &[u8],
    above_bias: isize,
    left: &[u8],
    left_bias: isize,
    upsample_above: i32,
    upsample_left: i32,
    dx: i32,
    dy: i32,
) {
    debug_assert!(dx > 0);
    debug_assert!(dy > 0);
    let load_l16 = |o: isize| ld_u8x16_at(left, (o - left_bias) as usize);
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
                    (ld_u8x8_at(above, (bx - above_bias) as usize), vdup_n_u8(0), vdup_n_u8(0))
                } else {
                    (
                        vdup_n_u8(0),
                        ld_u8x4_at(above, (bx - above_bias) as usize),
                        ld_u8x4_at(above, (bx + 1 - above_bias) as usize),
                    )
                }
            },
            |r, v| st_u8x4_uninit(row_mut_arr(&mut dst, r), v),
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
                    let t = ld2_u8_at(above, (bx - above_bias) as usize);
                    (t.0, t.1)
                } else {
                    (
                        ld_u8x8_at(above, (bx - above_bias) as usize),
                        ld_u8x8_at(above, (bx + 1 - above_bias) as usize),
                    )
                }
            },
            |r, v| st_u8x8_uninit(row_mut_arr(&mut dst, r), v),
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
            |o| {
                (
                    ld_u8x16_at(above, (o - above_bias) as usize),
                    ld_u8x16_at(above, (o + 1 - above_bias) as usize),
                )
            },
            |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c as usize), v),
        ),
    }
}

// Directional prediction, zone 2: 90 < angle < 180
// SAFETY: caller guarantees `dx > 0`, `dy > 0`, `upsample_above` and
// `upsample_left` are in `{0, 1}` (both `0` for `bw >= 16`), `dst` points to
// `bh` writable rows of `bw` `u8`s at `stride`, and `above`/`left` are readable
// over the exact spans in `dr_z2_spans`.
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
    let (ab, alen, lb, llen) = dr_z2_spans(bw, upsample_above);
    let d = Plane2DMut::from_raw(dst.cast(), stride, bw as usize, bh as usize);
    let (a, l) = (core::slice::from_raw_parts(above.offset(ab), alen), core::slice::from_raw_parts(left.offset(lb), llen));
    dr_prediction_z2_plane(d, bw, bh, a, ab, l, lb, upsample_above, upsample_left, dx, dy);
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

#[inline(always)]
fn dr_z3_left_len(bw: i32, bh: i32, upsample_left: i32) -> usize {
    match bh {
        4 | 8 if upsample_left == 0 => (bw + bh + 7) as usize,
        4 | 8 => (2 * (bw + bh - 1) + 14) as usize,
        16 | 32 => (bw + bh + 15) as usize,
        64 => (bw + 64) as usize,
        _ => 0,
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn dr_prediction_z3_plane(
    mut dst: Plane2DMut<'_, MaybeUninit<u8>>,
    bw: i32,
    bh: i32,
    left: &[u8],
    upsample_left: i32,
    dy: i32,
) {
    let max_base_y_up = (((bw + bh) - 1) << upsample_left) as usize;
    let max_base_y = ((bw + bh) - 1) as usize;
    let load_u0 = |b: isize| uint8x8x2_t(ld_u8x8_at(left, b as usize), ld_u8x8_at(left, (b + 1) as usize));
    let load_u1 = |b: isize| ld2_u8_at(left, b as usize);
    let load_pair = |b: isize| (ld_u8x16_at(left, b as usize), ld_u8x16_at(left, (b + 1) as usize));
    let load_16 = |b: isize| ld_u8x16_at(left, b as usize);

    match (bw, bh) {
        (4, 4) => {
            let lmax = left[max_base_y_up];
            let store = |r: usize, v| st_u8x4_x2_uninit_plane(&mut dst, r, v);
            if upsample_left != 0 { dr_prediction_z3_4x4_impl::<true>(lmax, dy, load_u1, store); }
            else { dr_prediction_z3_4x4_impl::<false>(lmax, dy, load_u0, store); }
        }
        (4, 8) => {
            let lmax = left[max_base_y_up];
            let store = |r: usize, v| st_u8x4_x2_uninit_plane(&mut dst, r, v);
            if upsample_left != 0 { dr_prediction_z3_4x8_impl::<true>(lmax, dy, load_u1, store); }
            else { dr_prediction_z3_4x8_impl::<false>(lmax, dy, load_u0, store); }
        }
        (4, 16) => dr_prediction_z3_4x16_impl(left[max_base_y], dy, load_pair, |r, v| st_u8x4_x4_uninit_plane(&mut dst, r, v)),
        (8, 4) => {
            let lmax = left[max_base_y_up];
            let store = |r: usize, v| st_u8x8_uninit(row_mut_arr(&mut dst, r), v);
            if upsample_left != 0 { dr_prediction_z3_8x4_impl::<true>(lmax, dy, load_u1, store); }
            else { dr_prediction_z3_8x4_impl::<false>(lmax, dy, load_u0, store); }
        }
        (8, 8) => {
            let lmax = left[max_base_y_up];
            let store = |r: usize, v| st_u8x8_uninit(row_mut_arr(&mut dst, r), v);
            if upsample_left != 0 { dr_prediction_z3_8x8_impl::<true>(lmax, dy, load_u1, store); }
            else { dr_prediction_z3_8x8_impl::<false>(lmax, dy, load_u0, store); }
        }
        (8, 16) => dr_prediction_z3_8x16_impl(left[max_base_y], dy, load_pair, |r, v| st_u8x8_uninit(row_mut_arr(&mut dst, r), v)),
        (8, 32) => dr_prediction_z3_8x32_impl(left[max_base_y], dy, load_pair, |r, v| st_u8x8_uninit(row_mut_arr(&mut dst, r), v)),
        (16, 4) => {
            let lmax = left[max_base_y_up];
            let store = |r: usize, c: usize, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v);
            if upsample_left != 0 { dr_prediction_z3_16x4_impl::<true>(lmax, dy, load_u1, store); }
            else { dr_prediction_z3_16x4_impl::<false>(lmax, dy, load_u0, store); }
        }
        (16, 8) => {
            let lmax = left[max_base_y_up];
            let store = |r: usize, c: usize, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v);
            if upsample_left != 0 { dr_prediction_z3_16x8_impl::<true>(lmax, dy, load_u1, store); }
            else { dr_prediction_z3_16x8_impl::<false>(lmax, dy, load_u0, store); }
        }
        (16, 16) => dr_prediction_z3_16x16_impl(left[max_base_y], dy, load_pair, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (16, 32) => dr_prediction_z3_16x32_impl(left[max_base_y], dy, load_pair, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (16, 64) => dr_prediction_z3_64_height_impl::<1>(left[max_base_y], dy, load_16, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (32, 8) => {
            let lmax = left[max_base_y_up];
            let store = |r: usize, c: usize, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v);
            if upsample_left != 0 { dr_prediction_z3_32x8_impl::<true>(lmax, dy, load_u1, store); }
            else { dr_prediction_z3_32x8_impl::<false>(lmax, dy, load_u0, store); }
        }
        (32, 16) => dr_prediction_z3_32x16_impl(left[max_base_y], dy, load_pair, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (32, 32) => dr_prediction_z3_32x32_impl(left[max_base_y], dy, load_pair, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (32, 64) => dr_prediction_z3_64_height_impl::<2>(left[max_base_y], dy, load_16, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (64, 16) => dr_prediction_z3_64x16_impl(left[max_base_y], dy, load_pair, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (64, 32) => dr_prediction_z3_64x32_impl(left[max_base_y], dy, load_pair, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        (64, 64) => dr_prediction_z3_64_height_impl::<4>(left[max_base_y], dy, load_16, |r, c, v| st_u8x16_uninit(row_mut_arr_at(&mut dst, r, c), v)),
        _ => debug_assert!(false),
    }
}

// Directional prediction, zone 3: 180 < angle < 270
// SAFETY: caller guarantees `dx == 1`, `dy > 0`, `upsample_left` is in `{0, 1}`
// (`0` for `bh >= 16`), `(bw, bh)` is a valid AV1 block size, `dst` points to
// `bh` writable rows of `bw` `u8`s at `stride`, and `left` is readable over
// `[0, dr_z3_left_len(bw, bh, upsample_left))`.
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
    let d = Plane2DMut::from_raw(dst.cast(), stride, bw as usize, bh as usize);
    let l = core::slice::from_raw_parts(left, dr_z3_left_len(bw, bh, upsample_left));
    dr_prediction_z3_plane(d, bw, bh, l, upsample_left, dy);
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
    fn miri_concurrent_neighbor_dc_128_and_v_predictor() {
        const STRIDE: usize = 16;
        const H: usize = 4;
        let mut frame = vec![0u8; STRIDE * H];
        let above = [10u8, 20, 30, 40];
        let base = frame.as_mut_ptr();
        let p0 = SendMutPtr(base);
        // SAFETY: `4 < STRIDE`, disjoint neighbor columns `[4..8)`.
        let p1 = SendMutPtr(unsafe { base.add(4) });
        let barrier = Arc::new(Barrier::new(2));

        let b0 = barrier.clone();
        let t0 = std::thread::spawn(move || {
            let p = p0;
            b0.wait();
            // SAFETY: thread exclusively writes columns `[0..4)` across `0..4`.
            unsafe {
                aom_dc_128_predictor_4x4_neon(
                    p.0,
                    STRIDE as isize,
                    core::ptr::null(),
                    core::ptr::null(),
                );
            }
        });

        let b1 = barrier;
        let t1 = std::thread::spawn(move || {
            let p = p1;
            b1.wait();
            // SAFETY: thread exclusively writes columns `[4..8)` across `0..4`.
            unsafe {
                aom_v_predictor_4x4_neon(p.0, STRIDE as isize, above.as_ptr(), core::ptr::null());
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();

        for y in 0..H {
            assert_eq!(&frame[y * STRIDE..y * STRIDE + 4], &[0x80; 4]);
            assert_eq!(&frame[y * STRIDE + 4..y * STRIDE + 8], &above);
        }
    }
}
