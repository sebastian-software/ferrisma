/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/encoder/arm/highbd_fwd_txfm_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original. Function generating macros are expanded with explicit identifiers.
// Local arrays are zero-initialized; the C code never reads an element before
// writing it. CONFIG_REALTIME_ONLY is 0 in the translated configuration, so the
// `#if !CONFIG_REALTIME_ONLY` parts are included.
#![allow(clippy::all)]

use core::arch::aarch64::*;
use core::mem::MaybeUninit;

use crate::av1::common::av1_txfm::{flip_cfg, sinpi_slice};
use crate::av1::encoder::av1_fwd_txfm2d::{av1_fwd_cos_bit_col, av1_fwd_cos_bit_row};
use crate::simd::av1__common__av1_txfm::av1_cospi_arr_s32_data;
use crate::simd::av1__encoder__arm__shift_neon::*;
use crate::simd::av1__encoder__arm__txfm_neon::{
    array_mut, array_ref, load_s16x4, load_s16x8, load_s32x2, load_s32x4, store_s32x4,
    transpose_s32_4nx4n, transpose_s32_4x4, transpose_s32_4x4_in_place, Txfm1dKind,
    COL_TXFM_KIND, HIGHBD_TXFM32_KIND, ROW_TXFM_KIND,
};

// From aom_dsp/txfm_common.h.
pub type TX_TYPE = u8;
const DCT_DCT: TX_TYPE = 0;
const ADST_DCT: TX_TYPE = 1;
const DCT_ADST: TX_TYPE = 2;
const ADST_ADST: TX_TYPE = 3;
const FLIPADST_DCT: TX_TYPE = 4;
const DCT_FLIPADST: TX_TYPE = 5;
const FLIPADST_FLIPADST: TX_TYPE = 6;
const ADST_FLIPADST: TX_TYPE = 7;
const FLIPADST_ADST: TX_TYPE = 8;
const IDTX: TX_TYPE = 9;
const V_DCT: TX_TYPE = 10;
const H_DCT: TX_TYPE = 11;
const V_ADST: TX_TYPE = 12;
const H_ADST: TX_TYPE = 13;
const V_FLIPADST: TX_TYPE = 14;
const H_FLIPADST: TX_TYPE = 15;

// From av1/common/av1_txfm.h.
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;
const COS_BIT_MIN: i32 = 10;

#[inline]
#[target_feature(enable = "neon")]
fn cospi_s32_slice(n: i32) -> &'static [i32; 66] {
    &av1_cospi_arr_s32_data[(n - COS_BIT_MIN) as usize]
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_arrays_s32_64x64(in_: &[int32x4_t; 1024], out: &mut [int32x4_t; 512]) {
    // We only write the low 64x32 sub-matrix since the rest is unused by the
    // following row transform.
    for j in 0..8 {
        for i in 0..16 {
            let src_off = 64 * i + 4 * j;
            let dst_off = 64 * j + 4 * i;
            transpose_s32_4x4(array_ref(in_, src_off), array_mut(out, dst_off));
        }
    }
}

macro_rules! butterfly_half_neon {
    ($wvec:expr, $lane0:literal, $lane1:literal, $in0:expr, $in1:expr, $v_bit:expr) => {{
        let wvecs = int32x2x2_t($wvec, vneg_s32($wvec));
        let mut x = vmulq_lane_s32::<{ $lane0 % 2 }>(
            $in0,
            if $lane0 / 2 == 0 { wvecs.0 } else { wvecs.1 },
        );
        x = vmlaq_lane_s32::<{ $lane1 % 2 }>(
            x,
            $in1,
            if $lane1 / 2 == 0 { wvecs.0 } else { wvecs.1 },
        );
        vrshlq_s32(x, $v_bit)
    }};
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_0112_neon(
    cospi: &[i32; 66],
    widx0: usize,
    n0: int32x4_t,
    n1: int32x4_t,
    v_bit: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w01 = load_s32x2(array_ref(cospi, 2 * widx0));
    (
        butterfly_half_neon!(w01, 0, 1, n0, n1, v_bit),
        butterfly_half_neon!(w01, 1, 2, n0, n1, v_bit),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_2312_neon(
    cospi: &[i32; 66],
    widx0: usize,
    n0: int32x4_t,
    n1: int32x4_t,
    v_bit: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w01 = load_s32x2(array_ref(cospi, 2 * widx0));
    (
        butterfly_half_neon!(w01, 2, 3, n0, n1, v_bit),
        butterfly_half_neon!(w01, 1, 2, n0, n1, v_bit),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_0332_neon(
    cospi: &[i32; 66],
    widx0: usize,
    n0: int32x4_t,
    n1: int32x4_t,
    v_bit: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w01 = load_s32x2(array_ref(cospi, 2 * widx0));
    (
        butterfly_half_neon!(w01, 0, 3, n0, n1, v_bit),
        butterfly_half_neon!(w01, 3, 2, n0, n1, v_bit),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_0130_neon(
    cospi: &[i32; 66],
    widx0: usize,
    n0: int32x4_t,
    n1: int32x4_t,
    v_bit: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w01 = load_s32x2(array_ref(cospi, 2 * widx0));
    (
        butterfly_half_neon!(w01, 0, 1, n0, n1, v_bit),
        butterfly_half_neon!(w01, 3, 0, n0, n1, v_bit),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_cospi32_0002_neon(
    cospi: &[i32; 66],
    n0: int32x4_t,
    n1: int32x4_t,
    v_bit: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w01 = load_s32x2(array_ref(cospi, 2 * 32));
    (
        butterfly_half_neon!(w01, 0, 0, n0, n1, v_bit),
        butterfly_half_neon!(w01, 0, 2, n0, n1, v_bit),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_cospi32_0222_neon(
    cospi: &[i32; 66],
    n0: int32x4_t,
    n1: int32x4_t,
    v_bit: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w01 = load_s32x2(array_ref(cospi, 2 * 32));
    (
        butterfly_half_neon!(w01, 0, 2, n0, n1, v_bit),
        butterfly_half_neon!(w01, 2, 2, n0, n1, v_bit),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn round_rect_array_s32_neon<const N: usize>(buf: &mut [int32x4_t; N]) {
    let sqrt2 = vdupq_n_s32(NewSqrt2);
    for i in 0..N {
        let r1 = vmulq_s32(buf[i], sqrt2);
        buf[i] = vrshrq_n_s32::<NewSqrt2Bits>(r1);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift2_rect_array_s32_neon<const N: usize>(buf: &mut [int32x4_t; N]) {
    let sqrt2 = vdupq_n_s32(NewSqrt2);
    for i in 0..N {
        let r0 = vrshrq_n_s32::<2>(buf[i]);
        let r1 = vmulq_s32(r0, sqrt2);
        buf[i] = vrshrq_n_s32::<NewSqrt2Bits>(r1);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_4xh_strided<const H: usize, const S: usize>(
    src: &[i16],
    in_: &mut [int32x4_t; H],
) {
    let (head, tail) = src.split_at((H - 1) * S);
    let (rows, _) = head.as_chunks::<S>();
    for i in 0..(H - 1) {
        in_[i] = vshll_n_s16::<2>(load_s16x4(array_ref(&rows[i], 0)));
    }
    in_[H - 1] = vshll_n_s16::<2>(load_s16x4(array_ref(tail, 0)));
}

macro_rules! LOAD_BUFFER_4XH {
    ($name:ident, $h:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $name(
            input: &[i16],
            col_offset: usize,
            in_: &mut [int32x4_t; $h],
            stride: usize,
            ud_flip: bool,
            fliplr: i32,
        ) {
            if fliplr == 0 && !ud_flip {
                let src = &input[col_offset..];
                if $h <= 4 {
                    for i in 0..($h) {
                        in_[i] = vshll_n_s16::<2>(load_s16x4(array_ref(src, i * stride)));
                    }
                    return;
                }
                match stride {
                    4 => load_buffer_4xh_strided::<$h, 4>(src, in_),
                    8 => load_buffer_4xh_strided::<$h, 8>(src, in_),
                    16 => load_buffer_4xh_strided::<$h, 16>(src, in_),
                    32 => load_buffer_4xh_strided::<$h, 32>(src, in_),
                    64 => load_buffer_4xh_strided::<$h, 64>(src, in_),
                    _ => {
                        for i in 0..($h) {
                            in_[i] = vshll_n_s16::<2>(load_s16x4(array_ref(src, i * stride)));
                        }
                    }
                }
            } else if fliplr != 0 {
                if ud_flip {
                    for i in 0..($h) {
                        let off = (($h) - 1 - i) * stride + col_offset;
                        let a = vrev64_s16(load_s16x4(array_ref(input, off)));
                        in_[i] = vshll_n_s16::<2>(a);
                    }
                } else {
                    for i in 0..($h) {
                        let off = i * stride + col_offset;
                        let a = vrev64_s16(load_s16x4(array_ref(input, off)));
                        in_[i] = vshll_n_s16::<2>(a);
                    }
                }
            } else {
                for i in 0..($h) {
                    let off = (($h) - 1 - i) * stride + col_offset;
                    in_[i] = vshll_n_s16::<2>(load_s16x4(array_ref(input, off)));
                }
            }
        }
    };
}

macro_rules! shift_left_long_s16 {
    ($a:expr, 0) => {
        vmovl_s16($a)
    };
    ($a:expr, $shift:literal) => {
        vshll_n_s16::<$shift>($a)
    };
}

macro_rules! load_buffer_wxh_strided {
    ($input:expr, $in_:expr, $w:literal, $h:literal, $shift:tt, $s:literal) => {{
        let (head, tail) = $input.split_at(($h - 1) * $s);
        let (rows, _) = head.as_chunks::<$s>();
        for i in 0..($h - 1) {
            let r = &rows[i];
            for j in 0..($w) / 8 {
                let a = load_s16x8(array_ref(r, j * 8));
                $in_[i + ($h) * (2 * j + 0)] = shift_left_long_s16!(vget_low_s16(a), $shift);
                $in_[i + ($h) * (2 * j + 1)] = shift_left_long_s16!(vget_high_s16(a), $shift);
            }
        }
        let last: &[i16; $w] = array_ref(tail, 0);
        for j in 0..($w) / 8 {
            let a = load_s16x8(array_ref(last, j * 8));
            $in_[($h - 1) + ($h) * (2 * j + 0)] = shift_left_long_s16!(vget_low_s16(a), $shift);
            $in_[($h - 1) + ($h) * (2 * j + 1)] = shift_left_long_s16!(vget_high_s16(a), $shift);
        }
    }};
}

macro_rules! LOAD_BUFFER_WXH {
    ($name:ident, $w:literal, $h:literal, $shift:tt) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $name(
            input: &[i16],
            in_: &mut [int32x4_t; ($w / 4) * $h],
            stride: usize,
            ud_flip: bool,
            fliplr: i32,
        ) {
            debug_assert!($w >= 8);
            if fliplr == 0 && !ud_flip {
                match stride {
                    8 if $w <= 8 => load_buffer_wxh_strided!(input, in_, $w, $h, $shift, 8),
                    16 if $w <= 16 => load_buffer_wxh_strided!(input, in_, $w, $h, $shift, 16),
                    32 if $w <= 32 => load_buffer_wxh_strided!(input, in_, $w, $h, $shift, 32),
                    64 => load_buffer_wxh_strided!(input, in_, $w, $h, $shift, 64),
                    _ => {
                        for i in 0..($h) {
                            let row_off = i * stride;
                            for j in 0..($w) / 8 {
                                let a = load_s16x8(array_ref(input, row_off + j * 8));
                                in_[i + ($h) * (2 * j + 0)] =
                                    shift_left_long_s16!(vget_low_s16(a), $shift);
                                in_[i + ($h) * (2 * j + 1)] =
                                    shift_left_long_s16!(vget_high_s16(a), $shift);
                            }
                        }
                    }
                }
            } else if fliplr != 0 {
                for i in 0..($h) {
                    let row = if ud_flip { ($h) - 1 - i } else { i };
                    let row_off = row * stride;
                    for j in 0..($w) / 8 {
                        let a = vrev64q_s16(load_s16x8(array_ref(input, row_off + j * 8)));
                        let j2 = ($w) / 8 - j - 1;
                        in_[i + ($h) * (2 * j2 + 0)] =
                            shift_left_long_s16!(vget_high_s16(a), $shift);
                        in_[i + ($h) * (2 * j2 + 1)] =
                            shift_left_long_s16!(vget_low_s16(a), $shift);
                    }
                }
            } else {
                for i in 0..($h) {
                    let row = ($h) - 1 - i;
                    let row_off = row * stride;
                    for j in 0..($w) / 8 {
                        let a = load_s16x8(array_ref(input, row_off + j * 8));
                        in_[i + ($h) * (2 * j + 0)] =
                            shift_left_long_s16!(vget_low_s16(a), $shift);
                        in_[i + ($h) * (2 * j + 1)] =
                            shift_left_long_s16!(vget_high_s16(a), $shift);
                    }
                }
            }
        }
    };
}

LOAD_BUFFER_4XH!(load_buffer_4x4, 4);
LOAD_BUFFER_4XH!(load_buffer_4x8, 8);
LOAD_BUFFER_4XH!(load_buffer_4x16, 16);
LOAD_BUFFER_4XH!(load_buffer_4x32, 32);
LOAD_BUFFER_WXH!(load_buffer_8x8, 8, 8, 2);
LOAD_BUFFER_WXH!(load_buffer_16x16, 16, 16, 2);
LOAD_BUFFER_WXH!(load_buffer_32x64, 32, 64, 0);
LOAD_BUFFER_WXH!(load_buffer_64x32, 64, 32, 2);
LOAD_BUFFER_WXH!(load_buffer_64x64, 64, 64, 0);
LOAD_BUFFER_WXH!(load_buffer_16x64, 16, 64, 0);
LOAD_BUFFER_WXH!(load_buffer_64x16, 64, 16, 2);

macro_rules! STORE_BUFFER_WXH {
    ($name:ident, $w:literal, $h:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $name<const STRIDE: usize>(
            in_: &[int32x4_t; $w * ($h / 4)],
            out: &mut [MaybeUninit<i32>],
            col_chunk: usize,
        ) {
            let (rows, _) = out.as_chunks_mut::<STRIDE>();
            for i in 0..($w) {
                let (cols, _) = rows[i].as_chunks_mut::<4>();
                for j in 0..($h) / 4 {
                    store_s32x4(&mut cols[col_chunk + j], in_[i + j * ($w)]);
                }
            }
        }
    };
}

STORE_BUFFER_WXH!(store_buffer_4x4, 4, 4);
STORE_BUFFER_WXH!(store_buffer_8x4, 8, 4);
STORE_BUFFER_WXH!(store_buffer_8x8, 8, 8);
STORE_BUFFER_WXH!(store_buffer_16x4, 16, 4);
STORE_BUFFER_WXH!(store_buffer_16x16, 16, 16);
STORE_BUFFER_WXH!(store_buffer_32x4, 32, 4);
STORE_BUFFER_WXH!(store_buffer_32x32, 32, 32);
STORE_BUFFER_WXH!(store_buffer_64x32, 64, 32);
STORE_BUFFER_WXH!(store_buffer_16x32, 16, 32);
STORE_BUFFER_WXH!(store_buffer_64x16, 64, 16);

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fdct4_x4_neon(buf: &mut [int32x4_t; 4], bit: i32) {
    let cospi = cospi_s32_slice(bit);
    let cospi32 = vdupq_n_s32(cospi[2 * 32]);
    let cospi16_48 = load_s32x2(array_ref(cospi, 2 * 16));

    let a0 = vaddq_s32(buf[0], buf[3]);
    let a1 = vsubq_s32(buf[0], buf[3]);
    let a2 = vaddq_s32(buf[1], buf[2]);
    let a3 = vsubq_s32(buf[1], buf[2]);

    let b0 = vmulq_s32(a0, cospi32);
    let b1 = vmulq_lane_s32::<1>(a1, cospi16_48);
    let b2 = vmulq_s32(a2, cospi32);
    let b3 = vmulq_lane_s32::<1>(a3, cospi16_48);

    let c0 = vaddq_s32(b0, b2);
    let c1 = vsubq_s32(b0, b2);
    let c2 = vmlaq_lane_s32::<0>(b3, a1, cospi16_48);
    let c3 = vmlsq_lane_s32::<0>(b1, a3, cospi16_48);

    let v_bit = vdupq_n_s32(-bit);
    let d0 = vrshlq_s32(c0, v_bit);
    let d1 = vrshlq_s32(c1, v_bit);
    let d2 = vrshlq_s32(c2, v_bit);
    let d3 = vrshlq_s32(c3, v_bit);

    buf[0] = d0;
    buf[1] = d2;
    buf[2] = d1;
    buf[3] = d3;
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fadst4_x4_neon(buf: &mut [int32x4_t; 4], bit: i32) {
    let sinpi = load_s32x4(array_ref(sinpi_slice(bit), 1));

    let a0 = vaddq_s32(buf[0], buf[1]);
    let a1 = vmulq_lane_s32::<0>(buf[0], vget_low_s32(sinpi));
    let a2 = vmulq_lane_s32::<1>(buf[0], vget_high_s32(sinpi));
    let a3 = vmulq_lane_s32::<0>(buf[2], vget_high_s32(sinpi));

    let b0 = vmlaq_lane_s32::<1>(a1, buf[1], vget_low_s32(sinpi));
    let b1 = vmlsq_lane_s32::<0>(a2, buf[1], vget_low_s32(sinpi));
    let b2 = vsubq_s32(a0, buf[3]);

    let c0 = vmlaq_lane_s32::<1>(b0, buf[3], vget_high_s32(sinpi));
    let c1 = vmlaq_lane_s32::<1>(b1, buf[3], vget_low_s32(sinpi));
    let c2 = vmulq_lane_s32::<0>(b2, vget_high_s32(sinpi));

    let d0 = vaddq_s32(c0, a3);
    let d1 = vsubq_s32(c1, a3);
    let d2 = vsubq_s32(c1, c0);

    let e0 = vaddq_s32(d2, a3);

    let v_bit = vdupq_n_s32(-bit);
    buf[0] = vrshlq_s32(d0, v_bit);
    buf[1] = vrshlq_s32(c2, v_bit);
    buf[2] = vrshlq_s32(d1, v_bit);
    buf[3] = vrshlq_s32(e0, v_bit);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fidentity4_x4_neon(buf: &mut [int32x4_t; 4], _bit: i32) {
    let fact = vdupq_n_s32(NewSqrt2);
    for slot in &mut buf[..4] {
        let a_low = vmulq_s32(*slot, fact);
        *slot = vrshrq_n_s32::<NewSqrt2Bits>(a_low);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn fwd_txfm2d_4x4_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    input_stride: usize,
    tx_type: TX_TYPE,
) {
    let (ud_flip, _lr_flip) = flip_cfg(tx_type);
    let ud = ud_flip != 0;
    let mut buf = [vdupq_n_s32(0); 4];

    match tx_type {
        DCT_DCT => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        ADST_DCT => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        DCT_ADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        ADST_ADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        FLIPADST_DCT => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        DCT_FLIPADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 1);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        FLIPADST_FLIPADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 1);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        ADST_FLIPADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 1);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        FLIPADST_ADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        IDTX => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        V_DCT => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        H_DCT => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fdct4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        V_ADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        H_ADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_col[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        V_FLIPADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 0);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        H_FLIPADST => {
            load_buffer_4x4(input, 0, &mut buf, input_stride, ud, 1);
            highbd_fidentity4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            transpose_s32_4x4_in_place(&mut buf);
            highbd_fadst4_x4_neon(&mut buf, av1_fwd_cos_bit_row[0][0] as i32);
            store_buffer_4x4::<4>(&buf, coeff, 0);
        }
        _ => debug_assert!(false),
    }
}

// SAFETY: caller guarantees `input_stride >= 4`, `input` points to 4 readable
// rows of 4 `i16` residuals at `input_stride`, and `coeff` points to 16
// writable (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x4_neon(
    input: *const i16,
    coeff: *mut i32,
    input_stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = input_stride as usize;
    let src = core::slice::from_raw_parts(input, 3 * s + 4);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 16);
    fwd_txfm2d_4x4_neon_impl(src, out, s, tx_type);
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_pre<const N: usize>(input: &[int32x4_t; N], output: &mut [int32x4_t; N]) {
    for i in 0..N / 2 {
        output[i] = vaddq_s32(input[i], input[N - i - 1]);
    }
    for i in 0..N / 2 {
        output[N / 2 + i] = vsubq_s32(input[N / 2 - i - 1], input[N / 2 + i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_post<const N: usize>(
    in0: &[int32x4_t; N],
    in1: &[int32x4_t; N],
    output: &mut [int32x4_t; N],
) {
    for i in 0..N / 4 {
        output[i] = vaddq_s32(in0[i], in1[N / 2 - i - 1]);
    }
    for i in 0..N / 4 {
        output[N / 4 + i] = vsubq_s32(in0[N / 4 - i - 1], in1[N / 4 + i]);
    }
    for i in 0..N / 4 {
        output[N / 2 + i] = vsubq_s32(in0[N - i - 1], in1[N / 2 + i]);
    }
    for i in 0..N / 4 {
        output[(3 * N) / 4 + i] = vaddq_s32(in0[(3 * N) / 4 + i], in1[(3 * N) / 4 - i - 1]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fdct8_x4_neon(buf: &mut [int32x4_t; 8], bit: i32) {
    let cospi = cospi_s32_slice(bit);
    let v_bit = vdupq_n_s32(-bit);

    // stage 1
    let mut a: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    butterfly_dct_pre::<8>(array_ref(buf, 0), array_mut(&mut a, 0));

    // stage 2
    let mut b: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    butterfly_dct_pre::<4>(array_ref(&a, 0), array_mut(&mut b, 0));
    let (_o0, _o1) = butterfly_0130_neon(cospi, 32, a[5], a[6], v_bit); b[6] = _o0; b[5] = _o1;

    // stage 3
    let mut c: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    let (_o0, _o1) = butterfly_0130_neon(cospi, 32, b[1], b[0], v_bit); c[0] = _o0; c[1] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, b[3], b[2], v_bit); c[2] = _o0; c[3] = _o1;
    butterfly_dct_post::<4>(array_ref(&a, 4), array_ref(&b, 4), array_mut(&mut c, 4));

    // stage 4-5
    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, c[7], c[4], v_bit); buf[1] = _o0; buf[7] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, c[5], c[6], v_bit); buf[5] = _o0; buf[3] = _o1;

    buf[0] = c[0];
    buf[2] = c[2];
    buf[4] = c[1];
    buf[6] = c[3];
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fadst8_x4_neon(buf: &mut [int32x4_t; 8], bit: i32) {
    let cospi = cospi_s32_slice(bit);
    let v_bit = vdupq_n_s32(-bit);

    let mut u0: int32x4_t = vdupq_n_s32(0);
    let mut u1: int32x4_t = vdupq_n_s32(0);
    let mut u2: int32x4_t = vdupq_n_s32(0);
    let mut u3: int32x4_t = vdupq_n_s32(0);
    let mut u4: int32x4_t = vdupq_n_s32(0);
    let mut u5: int32x4_t = vdupq_n_s32(0);
    let mut u6: int32x4_t = vdupq_n_s32(0);
    let mut u7: int32x4_t = vdupq_n_s32(0);
    let mut v0: int32x4_t = vdupq_n_s32(0);
    let mut v1: int32x4_t = vdupq_n_s32(0);
    let mut v2: int32x4_t = vdupq_n_s32(0);
    let mut v3: int32x4_t = vdupq_n_s32(0);
    let mut v4: int32x4_t = vdupq_n_s32(0);
    let mut v5: int32x4_t = vdupq_n_s32(0);
    let mut v6: int32x4_t = vdupq_n_s32(0);
    let mut v7: int32x4_t = vdupq_n_s32(0);

    // stage 0-1
    u0 = buf[0];
    u1 = buf[7];
    u2 = buf[3];
    u3 = buf[4];
    u4 = buf[1];
    u5 = buf[6];
    u6 = buf[2];
    u7 = buf[5];

    // stage 2
    v0 = u0;
    v1 = u1;
    let (_o0, _o1) = butterfly_cospi32_0222_neon(cospi, u3, u2, v_bit); v2 = _o0; v3 = _o1;
    v4 = u4;
    v5 = u5;
    let (_o0, _o1) = butterfly_cospi32_0002_neon(cospi, u6, u7, v_bit); v7 = _o0; v6 = _o1;

    // stage 3
    u0 = vaddq_s32(v0, v2);
    u1 = vsubq_s32(v3, v1);
    u2 = vsubq_s32(v0, v2);
    u3 = vaddq_s32(v1, v3);
    u4 = vsubq_s32(v6, v4);
    u5 = vaddq_s32(v5, v7);
    u6 = vaddq_s32(v4, v6);
    u7 = vsubq_s32(v5, v7);

    // stage 4
    v0 = u0;
    v1 = u1;
    v2 = u2;
    v3 = u3;

    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, u4, u5, v_bit); v4 = _o0; v5 = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, u7, u6, v_bit); v6 = _o0; v7 = _o1;

    // stage 5
    u0 = vaddq_s32(v0, v4);
    u1 = vaddq_s32(v1, v5);
    u2 = vaddq_s32(v2, v6);
    u3 = vsubq_s32(v7, v3);
    u4 = vsubq_s32(v0, v4);
    u5 = vsubq_s32(v1, v5);
    u6 = vsubq_s32(v2, v6);
    u7 = vaddq_s32(v3, v7);

    // stage 6
    let (_o0, _o1) = butterfly_0112_neon(cospi, 4, u0, u1, v_bit); v0 = _o0; v1 = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 20, u2, u3, v_bit); v2 = _o0; v3 = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 28, u5, u4, v_bit); v4 = _o0; v5 = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 12, u6, u7, v_bit); v7 = _o0; v6 = _o1;

    // stage 7
    buf[0] = v1;
    buf[1] = v6;
    buf[2] = v3;
    buf[3] = v4;
    buf[4] = v5;
    buf[5] = v2;
    buf[6] = v7;
    buf[7] = v0;
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fidentity8_x4_neon(buf: &mut [int32x4_t; 8], bit: i32) {
    let _ = bit;
    buf[0] = vshlq_n_s32::<1>(buf[0]);
    buf[1] = vshlq_n_s32::<1>(buf[1]);
    buf[2] = vshlq_n_s32::<1>(buf[2]);
    buf[3] = vshlq_n_s32::<1>(buf[3]);
    buf[4] = vshlq_n_s32::<1>(buf[4]);
    buf[5] = vshlq_n_s32::<1>(buf[5]);
    buf[6] = vshlq_n_s32::<1>(buf[6]);
    buf[7] = vshlq_n_s32::<1>(buf[7]);
}


#[inline]
#[target_feature(enable = "neon")]
fn highbd_fdct8_xn_neon<const N: usize>(buf: &mut [int32x4_t; N], bit: i32) {
    for chunk in buf.as_chunks_mut::<8>().0 {
        highbd_fdct8_x4_neon(chunk, bit);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fadst8_xn_neon<const N: usize>(buf: &mut [int32x4_t; N], bit: i32) {
    for chunk in buf.as_chunks_mut::<8>().0 {
        highbd_fadst8_x4_neon(chunk, bit);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fidentity8_xn_neon<const N: usize>(buf: &mut [int32x4_t; N], bit: i32) {
    for chunk in buf.as_chunks_mut::<8>().0 {
        highbd_fidentity8_x4_neon(chunk, bit);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn fwd_txfm2d_8x8_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let (ud_flip, _lr_flip) = flip_cfg(tx_type);
    let ud = ud_flip != 0;
    let mut buf0 = [vdupq_n_s32(0); 16];
    let mut buf1 = [vdupq_n_s32(0); 16];

    match tx_type {
        DCT_DCT => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fdct8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fdct8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        ADST_DCT => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fdct8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        DCT_ADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fdct8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        ADST_ADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        FLIPADST_DCT => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fdct8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        DCT_FLIPADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 1);
            highbd_fdct8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        FLIPADST_FLIPADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 1);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        ADST_FLIPADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 1);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        FLIPADST_ADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_row[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        IDTX => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fidentity8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fidentity8_xn_neon(&mut buf1, av1_fwd_cos_bit_col[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        V_DCT => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fdct8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fidentity8_xn_neon(&mut buf1, av1_fwd_cos_bit_col[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        H_DCT => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fidentity8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fdct8_xn_neon(&mut buf1, av1_fwd_cos_bit_col[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        V_ADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fidentity8_xn_neon(&mut buf1, av1_fwd_cos_bit_col[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        H_ADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fidentity8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_col[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        V_FLIPADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 0);
            highbd_fadst8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fidentity8_xn_neon(&mut buf1, av1_fwd_cos_bit_col[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        H_FLIPADST => {
            load_buffer_8x8(input, &mut buf0, stride, ud, 1);
            highbd_fidentity8_xn_neon(&mut buf0, av1_fwd_cos_bit_col[1][1] as i32);
            shift_right_1_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<8, 8, _>(&buf0, &mut buf1);
            highbd_fadst8_xn_neon(&mut buf1, av1_fwd_cos_bit_col[1][1] as i32);
            store_buffer_8x8::<8>(&buf1, coeff, 0);
        }
        _ => debug_assert!(false),
    }
}

// SAFETY: caller guarantees `stride >= 8`, `input` points to 8 readable rows
// of 8 `i16` residuals at `stride`, and `coeff` points to 64 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x8_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 7 * s + 8);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 64);
    fwd_txfm2d_8x8_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn highbd_fdct16_x4_neon(buf: &mut [int32x4_t; 16], bit: i32) {
    let cospi = cospi_s32_slice(bit);
    let v_bit = vdupq_n_s32(-bit);

    let mut u: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut v: [int32x4_t; 16] = [vdupq_n_s32(0); 16];

    // stage 1
    butterfly_dct_pre::<16>(array_ref(buf, 0), array_mut(&mut u, 0));

    // stage 2
    butterfly_dct_pre::<8>(array_ref(&u, 0), array_mut(&mut v, 0));
    v[8] = u[8];
    v[9] = u[9];
    let (_o0, _o1) = butterfly_cospi32_0002_neon(cospi, u[13], u[10], v_bit); v[13] = _o0; v[10] = _o1;
    let (_o0, _o1) = butterfly_cospi32_0002_neon(cospi, u[12], u[11], v_bit); v[12] = _o0; v[11] = _o1;
    v[14] = u[14];
    v[15] = u[15];

    // stage 3
    butterfly_dct_pre::<4>(array_ref(&v, 0), array_mut(&mut u, 0));
    u[4] = v[4];
    let (_o0, _o1) = butterfly_cospi32_0002_neon(cospi, v[6], v[5], v_bit); u[6] = _o0; u[5] = _o1;
    u[7] = v[7];
    butterfly_dct_post::<8>(array_ref(&v, 8), array_ref(&v, 8), array_mut(&mut u, 8));

    // stage 4
    let (_o0, _o1) = butterfly_cospi32_0002_neon(cospi, u[0], u[1], v_bit); v[0] = _o0; v[1] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, u[3], u[2], v_bit); v[2] = _o0; v[3] = _o1;
    butterfly_dct_post::<4>(array_ref(&u, 4), array_ref(&u, 4), array_mut(&mut v, 4));
    v[8] = u[8];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, u[14], u[9], v_bit); v[14] = _o0; v[9] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, u[13], u[10], v_bit); v[10] = _o0; v[13] = _o1;
    v[11] = u[11];
    v[12] = u[12];
    v[15] = u[15];

    // stage 5
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, v[7], v[4], v_bit); u[4] = _o0; u[7] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, v[5], v[6], v_bit); u[5] = _o0; u[6] = _o1;
    butterfly_dct_post::<4>(array_ref(&v, 8), array_ref(&v, 8), array_mut(&mut u, 8));
    butterfly_dct_post::<4>(array_ref(&v, 12), array_ref(&v, 12), array_mut(&mut u, 12));

    // stage 6
    v[0] = u[0];
    v[1] = u[1];
    v[2] = u[2];
    v[3] = u[3];
    v[4] = u[4];
    v[5] = u[5];
    v[6] = u[6];
    v[7] = u[7];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 4, u[15], u[8], v_bit); v[8] = _o0; v[15] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 28, u[9], u[14], v_bit); v[9] = _o0; v[14] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 20, u[13], u[10], v_bit); v[10] = _o0; v[13] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 12, u[11], u[12], v_bit); v[11] = _o0; v[12] = _o1;

    buf[0] = v[0];
    buf[1] = v[8];
    buf[2] = v[4];
    buf[3] = v[12];
    buf[4] = v[2];
    buf[5] = v[10];
    buf[6] = v[6];
    buf[7] = v[14];
    buf[8] = v[1];
    buf[9] = v[9];
    buf[10] = v[5];
    buf[11] = v[13];
    buf[12] = v[3];
    buf[13] = v[11];
    buf[14] = v[7];
    buf[15] = v[15];
}

#[target_feature(enable = "neon")]
fn highbd_fadst16_x4_neon(buf: &mut [int32x4_t; 16], bit: i32) {
    let cospi = cospi_s32_slice(bit);
    let v_bit = vdupq_n_s32(-bit);

    let mut u: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut v: [int32x4_t; 16] = [vdupq_n_s32(0); 16];

    // stage 0-1
    u[0] = buf[0];
    u[1] = buf[15];
    u[2] = buf[7];
    u[3] = buf[8];
    u[4] = buf[3];
    u[5] = buf[12];
    u[6] = buf[4];
    u[7] = buf[11];
    u[8] = buf[1];
    u[9] = buf[14];
    u[10] = buf[6];
    u[11] = buf[9];
    u[12] = buf[2];
    u[13] = buf[13];
    u[14] = buf[5];
    u[15] = buf[10];

    // stage 2
    v[0] = u[0];
    v[1] = u[1];
    let (_o0, _o1) = butterfly_cospi32_0222_neon(cospi, u[3], u[2], v_bit); v[2] = _o0; v[3] = _o1;
    v[4] = u[4];
    v[5] = u[5];
    let (_o0, _o1) = butterfly_cospi32_0002_neon(cospi, u[6], u[7], v_bit); v[7] = _o0; v[6] = _o1;
    v[8] = u[8];
    v[9] = u[9];
    let (_o0, _o1) = butterfly_cospi32_0002_neon(cospi, u[10], u[11], v_bit); v[11] = _o0; v[10] = _o1;
    v[12] = u[12];
    v[13] = u[13];
    let (_o0, _o1) = butterfly_cospi32_0222_neon(cospi, u[15], u[14], v_bit); v[14] = _o0; v[15] = _o1;

    // stage 3
    u[0] = vaddq_s32(v[0], v[2]);
    u[1] = vsubq_s32(v[3], v[1]);
    u[2] = vsubq_s32(v[0], v[2]);
    u[3] = vaddq_s32(v[1], v[3]);
    u[4] = vsubq_s32(v[6], v[4]);
    u[5] = vaddq_s32(v[5], v[7]);
    u[6] = vaddq_s32(v[4], v[6]);
    u[7] = vsubq_s32(v[5], v[7]);
    u[8] = vsubq_s32(v[10], v[8]);
    u[9] = vaddq_s32(v[9], v[11]);
    u[10] = vaddq_s32(v[8], v[10]);
    u[11] = vsubq_s32(v[9], v[11]);
    u[12] = vaddq_s32(v[12], v[14]);
    u[13] = vsubq_s32(v[15], v[13]);
    u[14] = vsubq_s32(v[12], v[14]);
    u[15] = vaddq_s32(v[13], v[15]);

    // stage 4
    v[0] = u[0];
    v[1] = u[1];
    v[2] = u[2];
    v[3] = u[3];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, u[4], u[5], v_bit); v[4] = _o0; v[5] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, u[7], u[6], v_bit); v[6] = _o0; v[7] = _o1;

    v[8] = u[8];
    v[9] = u[9];
    v[10] = u[10];
    v[11] = u[11];

    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, u[12], u[13], v_bit); v[12] = _o0; v[13] = _o1;
    let (_o0, _o1) = butterfly_0332_neon(cospi, 16, u[14], u[15], v_bit); v[15] = _o0; v[14] = _o1;

    // stage 5
    u[0] = vaddq_s32(v[0], v[4]);
    u[1] = vaddq_s32(v[1], v[5]);
    u[2] = vaddq_s32(v[2], v[6]);
    u[3] = vsubq_s32(v[7], v[3]);
    u[4] = vsubq_s32(v[0], v[4]);
    u[5] = vsubq_s32(v[1], v[5]);
    u[6] = vsubq_s32(v[2], v[6]);
    u[7] = vaddq_s32(v[3], v[7]);
    u[8] = vaddq_s32(v[8], v[12]);
    u[9] = vaddq_s32(v[9], v[13]);
    u[10] = vsubq_s32(v[14], v[10]);
    u[11] = vaddq_s32(v[11], v[15]);
    u[12] = vsubq_s32(v[8], v[12]);
    u[13] = vsubq_s32(v[9], v[13]);
    u[14] = vaddq_s32(v[10], v[14]);
    u[15] = vsubq_s32(v[11], v[15]);

    // stage 6
    v[0] = u[0];
    v[1] = u[1];
    v[2] = u[2];
    v[3] = u[3];
    v[4] = u[4];
    v[5] = u[5];
    v[6] = u[6];
    v[7] = u[7];

    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, u[8], u[9], v_bit); v[8] = _o0; v[9] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 8, u[12], u[13], v_bit); v[13] = _o0; v[12] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, u[11], u[10], v_bit); v[10] = _o0; v[11] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, u[14], u[15], v_bit); v[14] = _o0; v[15] = _o1;

    // stage 7
    u[0] = vaddq_s32(v[0], v[8]);
    u[1] = vaddq_s32(v[1], v[9]);
    u[2] = vaddq_s32(v[2], v[10]);
    u[3] = vaddq_s32(v[3], v[11]);
    u[4] = vaddq_s32(v[4], v[12]);
    u[5] = vaddq_s32(v[5], v[13]);
    u[6] = vaddq_s32(v[6], v[14]);
    u[7] = vsubq_s32(v[15], v[7]);
    u[8] = vsubq_s32(v[0], v[8]);
    u[9] = vsubq_s32(v[1], v[9]);
    u[10] = vsubq_s32(v[2], v[10]);
    u[11] = vsubq_s32(v[3], v[11]);
    u[12] = vsubq_s32(v[4], v[12]);
    u[13] = vsubq_s32(v[5], v[13]);
    u[14] = vsubq_s32(v[6], v[14]);
    u[15] = vaddq_s32(v[7], v[15]);

    // stage 8
    let (_o0, _o1) = butterfly_0112_neon(cospi, 2, u[0], u[1], v_bit); v[0] = _o0; v[1] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 10, u[2], u[3], v_bit); v[2] = _o0; v[3] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 18, u[4], u[5], v_bit); v[4] = _o0; v[5] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 26, u[6], u[7], v_bit); v[6] = _o0; v[7] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 30, u[9], u[8], v_bit); v[8] = _o0; v[9] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 22, u[11], u[10], v_bit); v[10] = _o0; v[11] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 14, u[13], u[12], v_bit); v[12] = _o0; v[13] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 6, u[14], u[15], v_bit); v[15] = _o0; v[14] = _o1;

    // stage 9
    buf[0] = v[1];
    buf[1] = v[14];
    buf[2] = v[3];
    buf[3] = v[12];
    buf[4] = v[5];
    buf[5] = v[10];
    buf[6] = v[7];
    buf[7] = v[8];
    buf[8] = v[9];
    buf[9] = v[6];
    buf[10] = v[11];
    buf[11] = v[4];
    buf[12] = v[13];
    buf[13] = v[2];
    buf[14] = v[15];
    buf[15] = v[0];
}

#[target_feature(enable = "neon")]
fn highbd_fidentity16_x4_neon(buf: &mut [int32x4_t; 16], bit: i32) {
    let _ = bit;
    let fact = vdupq_n_s32(2 * NewSqrt2);
    let offset = vdupq_n_s32(1 << (NewSqrt2Bits - 1));

    for i in 0..16 {
        let mut a = vmulq_s32(buf[i], fact);
        a = vaddq_s32(a, offset);
        buf[i] = vshrq_n_s32::<NewSqrt2Bits>(a);
    }
}


#[inline]
#[target_feature(enable = "neon")]
fn highbd_fdct16_xn_neon<const N: usize>(buf: &mut [int32x4_t; N], bit: i32) {
    for chunk in buf.as_chunks_mut::<16>().0 {
        highbd_fdct16_x4_neon(chunk, bit);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fadst16_xn_neon<const N: usize>(buf: &mut [int32x4_t; N], bit: i32) {
    for chunk in buf.as_chunks_mut::<16>().0 {
        highbd_fadst16_x4_neon(chunk, bit);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_fidentity16_xn_neon<const N: usize>(buf: &mut [int32x4_t; N], bit: i32) {
    for chunk in buf.as_chunks_mut::<16>().0 {
        highbd_fidentity16_x4_neon(chunk, bit);
    }
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_16x16_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let (ud_flip, _lr_flip) = flip_cfg(tx_type);
    let ud = ud_flip != 0;
    let mut buf0 = [vdupq_n_s32(0); 64];
    let mut buf1 = [vdupq_n_s32(0); 64];

    match tx_type {
        DCT_DCT => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fdct16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fdct16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        ADST_DCT => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fdct16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        DCT_ADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fdct16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        ADST_ADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        FLIPADST_DCT => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fdct16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        DCT_FLIPADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 1);
            highbd_fdct16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        FLIPADST_FLIPADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 1);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        ADST_FLIPADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 1);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        FLIPADST_ADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        IDTX => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fidentity16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fidentity16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        V_DCT => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fdct16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fidentity16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        H_DCT => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fidentity16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fdct16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        V_ADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fidentity16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        H_ADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fidentity16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        V_FLIPADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 0);
            highbd_fadst16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fidentity16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        H_FLIPADST => {
            load_buffer_16x16(input, &mut buf0, stride, ud, 1);
            highbd_fidentity16_xn_neon(&mut buf0, av1_fwd_cos_bit_col[2][2] as i32);
            shift_right_2_round_s32_x4_in_place(&mut buf0);
            transpose_s32_4nx4n::<16, 16, _>(&buf0, &mut buf1);
            highbd_fadst16_xn_neon(&mut buf1, av1_fwd_cos_bit_row[2][2] as i32);
            store_buffer_16x16::<16>(&buf1, coeff, 0);
        }
        _ => debug_assert!(false),
    }
}

// SAFETY: caller guarantees `stride >= 16`, `input` points to 16 readable rows
// of 16 `i16` residuals at `stride`, and `coeff` points to 256 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x16_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 15 * s + 16);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 256);
    fwd_txfm2d_16x16_neon_impl(src, out, s, tx_type);
}

macro_rules! TRANSFORM_COL_ONE {
    ($fn_name:ident, $txfm:ident, $load:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name(
            input: &[i16],
            output: &mut [int32x4_t; $n],
            stride: usize,
            cos_bit: i32,
            ud_flip: bool,
            lr_flip: i32,
        ) {
            $load(input, 0, output, stride, ud_flip, lr_flip);
            $txfm(output, cos_bit);
        }
    };
}

macro_rules! TRANSFORM_COL_MANY {
    ($fn_name:ident, $txfm:ident, $load:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name(
            input: &[i16],
            output: &mut [int32x4_t],
            stride: usize,
            cos_bit: i32,
            ud_flip: bool,
            lr_flip: i32,
            howmany: usize,
            hm_stride: usize,
        ) {
            for i in 0..howmany {
                let dst = if lr_flip != 0 {
                    (howmany - 1 - i) * hm_stride
                } else {
                    i * hm_stride
                };
                let dst_arr: &mut [int32x4_t; $n] = array_mut(output, dst);
                $load(input, 4 * i, dst_arr, stride, ud_flip, lr_flip);
                $txfm(dst_arr, cos_bit);
            }
        }
    };
}

macro_rules! TRANSFORM_ROW_ONE {
    ($fn_name:ident, $txfm:ident, $store:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name<const STRIDE: usize>(
            input: &mut [int32x4_t; $n],
            output: &mut [MaybeUninit<i32>],
            cos_bit: i32,
        ) {
            $txfm(input, cos_bit);
            $store::<STRIDE>(input, output, 0);
        }
    };
}

macro_rules! TRANSFORM_ROW_RECT_ONE {
    ($fn_name:ident, $txfm:ident, $store:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name<const STRIDE: usize>(
            input: &mut [int32x4_t; $n],
            output: &mut [MaybeUninit<i32>],
            cos_bit: i32,
        ) {
            $txfm(input, cos_bit);
            round_rect_array_s32_neon(input);
            $store::<STRIDE>(input, output, 0);
        }
    };
}

macro_rules! TRANSFORM_ROW_MANY {
    ($fn_name:ident, $txfm:ident, $store:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name<const STRIDE: usize>(
            input: &mut [int32x4_t],
            output: &mut [MaybeUninit<i32>],
            cos_bit: i32,
            howmany: usize,
            hm_stride: usize,
        ) {
            for i in 0..howmany {
                let buf0: &mut [int32x4_t; $n] = array_mut(input, hm_stride * i);
                $txfm(buf0, cos_bit);
                $store::<STRIDE>(buf0, output, i);
            }
        }
    };
}

macro_rules! TRANSFORM_ROW_RECT_MANY {
    ($fn_name:ident, $txfm:ident, $store:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name<const STRIDE: usize>(
            input: &mut [int32x4_t],
            output: &mut [MaybeUninit<i32>],
            cos_bit: i32,
            howmany: usize,
            hm_stride: usize,
        ) {
            for i in 0..howmany {
                let buf0: &mut [int32x4_t; $n] = array_mut(input, hm_stride * i);
                $txfm(buf0, cos_bit);
                round_rect_array_s32_neon(buf0);
                $store::<STRIDE>(buf0, output, i);
            }
        }
    };
}

TRANSFORM_COL_ONE!(highbd_fdct8_col_neon, highbd_fdct8_x4_neon, load_buffer_4x8, 8);
TRANSFORM_COL_ONE!(highbd_fadst8_col_neon, highbd_fadst8_x4_neon, load_buffer_4x8, 8);
TRANSFORM_COL_ONE!(highbd_fidentity8_col_neon, highbd_fidentity8_x4_neon, load_buffer_4x8, 8);

TRANSFORM_COL_MANY!(highbd_fdct4_col_many_neon, highbd_fdct4_x4_neon, load_buffer_4x4, 4);
TRANSFORM_COL_MANY!(highbd_fdct8_col_many_neon, highbd_fdct8_x4_neon, load_buffer_4x8, 8);
TRANSFORM_COL_MANY!(highbd_fdct16_col_many_neon, highbd_fdct16_x4_neon, load_buffer_4x16, 16);
TRANSFORM_COL_MANY!(highbd_fadst4_col_many_neon, highbd_fadst4_x4_neon, load_buffer_4x4, 4);
TRANSFORM_COL_MANY!(highbd_fadst8_col_many_neon, highbd_fadst8_x4_neon, load_buffer_4x8, 8);
TRANSFORM_COL_MANY!(highbd_fadst16_col_many_neon, highbd_fadst16_x4_neon, load_buffer_4x16, 16);
TRANSFORM_COL_MANY!(highbd_fidentity4_col_many_neon, highbd_fidentity4_x4_neon, load_buffer_4x4, 4);
TRANSFORM_COL_MANY!(highbd_fidentity8_col_many_neon, highbd_fidentity8_x4_neon, load_buffer_4x8, 8);
TRANSFORM_COL_MANY!(highbd_fidentity16_col_many_neon, highbd_fidentity16_x4_neon, load_buffer_4x16, 16);

TRANSFORM_ROW_ONE!(highbd_fdct16_row_neon, highbd_fdct16_x4_neon, store_buffer_16x4, 16);
TRANSFORM_ROW_ONE!(highbd_fadst16_row_neon, highbd_fadst16_x4_neon, store_buffer_16x4, 16);
TRANSFORM_ROW_ONE!(highbd_fidentity16_row_neon, highbd_fidentity16_x4_neon, store_buffer_16x4, 16);

TRANSFORM_ROW_RECT_ONE!(highbd_fdct8_row_rect_neon, highbd_fdct8_x4_neon, store_buffer_8x4, 8);
TRANSFORM_ROW_RECT_ONE!(highbd_fadst8_row_rect_neon, highbd_fadst8_x4_neon, store_buffer_8x4, 8);
TRANSFORM_ROW_RECT_ONE!(highbd_fidentity8_row_rect_neon, highbd_fidentity8_x4_neon, store_buffer_8x4, 8);

TRANSFORM_ROW_MANY!(highbd_fdct4_row_many_neon, highbd_fdct4_x4_neon, store_buffer_4x4, 4);
TRANSFORM_ROW_MANY!(highbd_fdct8_row_many_neon, highbd_fdct8_x4_neon, store_buffer_8x4, 8);
TRANSFORM_ROW_MANY!(highbd_fadst4_row_many_neon, highbd_fadst4_x4_neon, store_buffer_4x4, 4);
TRANSFORM_ROW_MANY!(highbd_fadst8_row_many_neon, highbd_fadst8_x4_neon, store_buffer_8x4, 8);
TRANSFORM_ROW_MANY!(highbd_fidentity4_row_many_neon, highbd_fidentity4_x4_neon, store_buffer_4x4, 4);
TRANSFORM_ROW_MANY!(highbd_fidentity8_row_many_neon, highbd_fidentity8_x4_neon, store_buffer_8x4, 8);

TRANSFORM_ROW_RECT_MANY!(highbd_fdct4_row_rect_many_neon, highbd_fdct4_x4_neon, store_buffer_4x4, 4);
TRANSFORM_ROW_RECT_MANY!(highbd_fdct8_row_rect_many_neon, highbd_fdct8_x4_neon, store_buffer_8x4, 8);
TRANSFORM_ROW_RECT_MANY!(highbd_fdct16_row_rect_many_neon, highbd_fdct16_x4_neon, store_buffer_16x4, 16);
TRANSFORM_ROW_RECT_MANY!(highbd_fadst4_row_rect_many_neon, highbd_fadst4_x4_neon, store_buffer_4x4, 4);
TRANSFORM_ROW_RECT_MANY!(highbd_fadst8_row_rect_many_neon, highbd_fadst8_x4_neon, store_buffer_8x4, 8);
TRANSFORM_ROW_RECT_MANY!(highbd_fadst16_row_rect_many_neon, highbd_fadst16_x4_neon, store_buffer_16x4, 16);
TRANSFORM_ROW_RECT_MANY!(highbd_fidentity4_row_rect_many_neon, highbd_fidentity4_x4_neon, store_buffer_4x4, 4);
TRANSFORM_ROW_RECT_MANY!(highbd_fidentity8_row_rect_many_neon, highbd_fidentity8_x4_neon, store_buffer_8x4, 8);
TRANSFORM_ROW_RECT_MANY!(highbd_fidentity16_row_rect_many_neon, highbd_fidentity16_x4_neon, store_buffer_16x4, 16);

// !CONFIG_REALTIME_ONLY
// !CONFIG_REALTIME_ONLY
#[target_feature(enable = "neon")]
fn highbd_fdct32_x4_neon(buf: &mut [int32x4_t; 32], cos_bit: i32) {
    let cospi = cospi_s32_slice(cos_bit);
    let v_cos_bit = vdupq_n_s32(-cos_bit);

    // Workspaces for intermediate transform steps.
    let mut buf0: [int32x4_t; 32] = [vdupq_n_s32(0); 32];
    let mut buf1: [int32x4_t; 32] = [vdupq_n_s32(0); 32];

    // stage 1
    butterfly_dct_pre::<32>(array_ref(buf, 0), array_mut(&mut buf1, 0));

    // stage 2
    butterfly_dct_pre::<16>(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    buf0[18] = buf1[18];
    buf0[19] = buf1[19];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf1[27], buf1[20], v_cos_bit); buf0[27] = _o0; buf0[20] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf1[26], buf1[21], v_cos_bit); buf0[26] = _o0; buf0[21] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf1[25], buf1[22], v_cos_bit); buf0[25] = _o0; buf0[22] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf1[24], buf1[23], v_cos_bit); buf0[24] = _o0; buf0[23] = _o1;
    buf0[28] = buf1[28];
    buf0[29] = buf1[29];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];

    // stage 3
    butterfly_dct_pre::<8>(array_ref(&buf0, 0), array_mut(&mut buf1, 0));
    buf1[8] = buf0[8];
    buf1[9] = buf0[9];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf0[13], buf0[10], v_cos_bit); buf1[13] = _o0; buf1[10] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf0[12], buf0[11], v_cos_bit); buf1[12] = _o0; buf1[11] = _o1;
    buf1[14] = buf0[14];
    buf1[15] = buf0[15];
    butterfly_dct_post::<16>(array_ref(&buf0, 16), array_ref(&buf0, 16), array_mut(&mut buf1, 16));

    // stage 4
    butterfly_dct_pre::<4>(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
    buf0[4] = buf1[4];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf1[6], buf1[5], v_cos_bit); buf0[6] = _o0; buf0[5] = _o1;
    buf0[7] = buf1[7];
    butterfly_dct_post::<8>(array_ref(&buf1, 8), array_ref(&buf1, 8), array_mut(&mut buf0, 8));
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, buf1[29], buf1[18], v_cos_bit); buf0[29] = _o0; buf0[18] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, buf1[28], buf1[19], v_cos_bit); buf0[28] = _o0; buf0[19] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, buf1[27], buf1[20], v_cos_bit); buf0[20] = _o0; buf0[27] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, buf1[26], buf1[21], v_cos_bit); buf0[21] = _o0; buf0[26] = _o1;
    buf0[22] = buf1[22];
    buf0[23] = buf1[23];
    buf0[24] = buf1[24];
    buf0[25] = buf1[25];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];

    // stage 5
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, buf0[0], buf0[1], v_cos_bit); buf1[0] = _o0; buf1[1] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, buf0[3], buf0[2], v_cos_bit); buf1[2] = _o0; buf1[3] = _o1;
    butterfly_dct_post::<4>(array_ref(&buf0, 4), array_ref(&buf0, 4), array_mut(&mut buf1, 4));
    buf1[8] = buf0[8];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, buf0[14], buf0[9], v_cos_bit); buf1[14] = _o0; buf1[9] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, buf0[13], buf0[10], v_cos_bit); buf1[10] = _o0; buf1[13] = _o1;
    buf1[11] = buf0[11];
    buf1[12] = buf0[12];
    buf1[15] = buf0[15];
    butterfly_dct_post::<8>(array_ref(&buf0, 16), array_ref(&buf0, 16), array_mut(&mut buf1, 16));
    butterfly_dct_post::<8>(array_ref(&buf0, 24), array_ref(&buf0, 24), array_mut(&mut buf1, 24));

    // stage 6
    buf0[0] = buf1[0];
    buf0[1] = buf1[1];
    buf0[2] = buf1[2];
    buf0[3] = buf1[3];

    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, buf1[7], buf1[4], v_cos_bit); buf0[4] = _o0; buf0[7] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, buf1[30], buf1[17], v_cos_bit); buf0[30] = _o0; buf0[17] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 8, buf1[29], buf1[18], v_cos_bit); buf0[18] = _o0; buf0[29] = _o1;
    butterfly_dct_post::<4>(array_ref(&buf1, 8), array_ref(&buf1, 8), array_mut(&mut buf0, 8));
    butterfly_dct_post::<4>(array_ref(&buf1, 12), array_ref(&buf1, 12), array_mut(&mut buf0, 12));
    buf0[16] = buf1[16];
    buf0[19] = buf1[19];
    buf0[20] = buf1[20];

    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, buf1[5], buf1[6], v_cos_bit); buf0[5] = _o0; buf0[6] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, buf1[21], buf1[26], v_cos_bit); buf0[26] = _o0; buf0[21] = _o1;
    let (_o0, _o1) = butterfly_0332_neon(cospi, 24, buf1[25], buf1[22], v_cos_bit); buf0[25] = _o0; buf0[22] = _o1;

    buf0[23] = buf1[23];
    buf0[24] = buf1[24];
    buf0[27] = buf1[27];
    buf0[28] = buf1[28];
    buf0[31] = buf1[31];

    // stage 7
    buf1[0] = buf0[0];
    buf1[1] = buf0[1];
    buf1[2] = buf0[2];
    buf1[3] = buf0[3];
    buf1[4] = buf0[4];
    buf1[5] = buf0[5];
    buf1[6] = buf0[6];
    buf1[7] = buf0[7];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 4, buf0[15], buf0[8], v_cos_bit); buf1[8] = _o0; buf1[15] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 28, buf0[9], buf0[14], v_cos_bit); buf1[9] = _o0; buf1[14] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 20, buf0[13], buf0[10], v_cos_bit); buf1[10] = _o0; buf1[13] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 12, buf0[11], buf0[12], v_cos_bit); buf1[11] = _o0; buf1[12] = _o1;
    butterfly_dct_post::<4>(array_ref(&buf0, 16), array_ref(&buf0, 16), array_mut(&mut buf1, 16));
    butterfly_dct_post::<4>(array_ref(&buf0, 20), array_ref(&buf0, 20), array_mut(&mut buf1, 20));
    butterfly_dct_post::<4>(array_ref(&buf0, 24), array_ref(&buf0, 24), array_mut(&mut buf1, 24));
    butterfly_dct_post::<4>(array_ref(&buf0, 28), array_ref(&buf0, 28), array_mut(&mut buf1, 28));

    // stage 8
    buf0[0] = buf1[0];
    buf0[1] = buf1[1];
    buf0[2] = buf1[2];
    buf0[3] = buf1[3];
    buf0[4] = buf1[4];
    buf0[5] = buf1[5];
    buf0[6] = buf1[6];
    buf0[7] = buf1[7];
    buf0[8] = buf1[8];
    buf0[9] = buf1[9];
    buf0[10] = buf1[10];
    buf0[11] = buf1[11];
    buf0[12] = buf1[12];
    buf0[13] = buf1[13];
    buf0[14] = buf1[14];
    buf0[15] = buf1[15];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 2, buf1[31], buf1[16], v_cos_bit); buf0[16] = _o0; buf0[31] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 30, buf1[17], buf1[30], v_cos_bit); buf0[17] = _o0; buf0[30] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 18, buf1[29], buf1[18], v_cos_bit); buf0[18] = _o0; buf0[29] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 14, buf1[19], buf1[28], v_cos_bit); buf0[19] = _o0; buf0[28] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 10, buf1[27], buf1[20], v_cos_bit); buf0[20] = _o0; buf0[27] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 22, buf1[21], buf1[26], v_cos_bit); buf0[21] = _o0; buf0[26] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 26, buf1[25], buf1[22], v_cos_bit); buf0[22] = _o0; buf0[25] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 6, buf1[23], buf1[24], v_cos_bit); buf0[23] = _o0; buf0[24] = _o1;

    // stage 9
    buf[0] = buf0[0];
    buf[1] = buf0[16];
    buf[2] = buf0[8];
    buf[3] = buf0[24];
    buf[4] = buf0[4];
    buf[5] = buf0[20];
    buf[6] = buf0[12];
    buf[7] = buf0[28];
    buf[8] = buf0[2];
    buf[9] = buf0[18];
    buf[10] = buf0[10];
    buf[11] = buf0[26];
    buf[12] = buf0[6];
    buf[13] = buf0[22];
    buf[14] = buf0[14];
    buf[15] = buf0[30];
    buf[16] = buf0[1];
    buf[17] = buf0[17];
    buf[18] = buf0[9];
    buf[19] = buf0[25];
    buf[20] = buf0[5];
    buf[21] = buf0[21];
    buf[22] = buf0[13];
    buf[23] = buf0[29];
    buf[24] = buf0[3];
    buf[25] = buf0[19];
    buf[26] = buf0[11];
    buf[27] = buf0[27];
    buf[28] = buf0[7];
    buf[29] = buf0[23];
    buf[30] = buf0[15];
    buf[31] = buf0[31];
}

#[target_feature(enable = "neon")]
fn highbd_fdct64_x4_neon(buf: &mut [int32x4_t; 64], cos_bit: i8) {
    let cospi = cospi_s32_slice(cos_bit as i32);
    let v_cos_bit = vdupq_n_s32(-(cos_bit as i32));

    // stage 1
    let mut x1: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre::<64>(array_ref(buf, 0), array_mut(&mut x1, 0));

    // stage 2
    let mut x2: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre::<32>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    x2[32] = x1[32];
    x2[33] = x1[33];
    x2[34] = x1[34];
    x2[35] = x1[35];
    x2[36] = x1[36];
    x2[37] = x1[37];
    x2[38] = x1[38];
    x2[39] = x1[39];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[55], x1[40], v_cos_bit); x2[55] = _o0; x2[40] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[54], x1[41], v_cos_bit); x2[54] = _o0; x2[41] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[53], x1[42], v_cos_bit); x2[53] = _o0; x2[42] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[52], x1[43], v_cos_bit); x2[52] = _o0; x2[43] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[51], x1[44], v_cos_bit); x2[51] = _o0; x2[44] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[50], x1[45], v_cos_bit); x2[50] = _o0; x2[45] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[49], x1[46], v_cos_bit); x2[49] = _o0; x2[46] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x1[48], x1[47], v_cos_bit); x2[48] = _o0; x2[47] = _o1;
    x2[56] = x1[56];
    x2[57] = x1[57];
    x2[58] = x1[58];
    x2[59] = x1[59];
    x2[60] = x1[60];
    x2[61] = x1[61];
    x2[62] = x1[62];
    x2[63] = x1[63];

    // stage 3
    let mut x3: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre::<16>(array_ref(&x2, 0), array_mut(&mut x3, 0));
    x3[16] = x2[16];
    x3[17] = x2[17];
    x3[18] = x2[18];
    x3[19] = x2[19];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x2[27], x2[20], v_cos_bit); x3[27] = _o0; x3[20] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x2[26], x2[21], v_cos_bit); x3[26] = _o0; x3[21] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x2[25], x2[22], v_cos_bit); x3[25] = _o0; x3[22] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x2[24], x2[23], v_cos_bit); x3[24] = _o0; x3[23] = _o1;
    x3[28] = x2[28];
    x3[29] = x2[29];
    x3[30] = x2[30];
    x3[31] = x2[31];
    butterfly_dct_post::<32>(array_ref(&x2, 32), array_ref(&x2, 32), array_mut(&mut x3, 32));

    // stage 4
    let mut x4: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre::<8>(array_ref(&x3, 0), array_mut(&mut x4, 0));
    x4[8] = x3[8];
    x4[9] = x3[9];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x3[13], x3[10], v_cos_bit); x4[13] = _o0; x4[10] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x3[12], x3[11], v_cos_bit); x4[12] = _o0; x4[11] = _o1;
    x4[14] = x3[14];
    x4[15] = x3[15];
    butterfly_dct_post::<16>(array_ref(&x3, 16), array_ref(&x3, 16), array_mut(&mut x4, 16));
    x4[32] = x3[32];
    x4[33] = x3[33];
    x4[34] = x3[34];
    x4[35] = x3[35];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x3[59], x3[36], v_cos_bit); x4[59] = _o0; x4[36] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x3[58], x3[37], v_cos_bit); x4[58] = _o0; x4[37] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x3[57], x3[38], v_cos_bit); x4[57] = _o0; x4[38] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x3[56], x3[39], v_cos_bit); x4[56] = _o0; x4[39] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, x3[55], x3[40], v_cos_bit); x4[40] = _o0; x4[55] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, x3[54], x3[41], v_cos_bit); x4[41] = _o0; x4[54] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, x3[53], x3[42], v_cos_bit); x4[42] = _o0; x4[53] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, x3[52], x3[43], v_cos_bit); x4[43] = _o0; x4[52] = _o1;
    x4[44] = x3[44];
    x4[45] = x3[45];
    x4[46] = x3[46];
    x4[47] = x3[47];
    x4[48] = x3[48];
    x4[49] = x3[49];
    x4[50] = x3[50];
    x4[51] = x3[51];
    x4[60] = x3[60];
    x4[61] = x3[61];
    x4[62] = x3[62];
    x4[63] = x3[63];

    // stage 5
    let mut x5: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre::<4>(array_ref(&x4, 0), array_mut(&mut x5, 0));
    x5[4] = x4[4];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x4[6], x4[5], v_cos_bit); x5[6] = _o0; x5[5] = _o1;
    x5[7] = x4[7];
    butterfly_dct_post::<8>(array_ref(&x4, 8), array_ref(&x4, 8), array_mut(&mut x5, 8));
    x5[16] = x4[16];
    x5[17] = x4[17];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x4[29], x4[18], v_cos_bit); x5[29] = _o0; x5[18] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x4[28], x4[19], v_cos_bit); x5[28] = _o0; x5[19] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, x4[27], x4[20], v_cos_bit); x5[20] = _o0; x5[27] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, x4[26], x4[21], v_cos_bit); x5[21] = _o0; x5[26] = _o1;
    x5[22] = x4[22];
    x5[23] = x4[23];
    x5[24] = x4[24];
    x5[25] = x4[25];
    x5[30] = x4[30];
    x5[31] = x4[31];
    butterfly_dct_post::<16>(array_ref(&x4, 32), array_ref(&x4, 32), array_mut(&mut x5, 32));
    butterfly_dct_post::<16>(array_ref(&x4, 48), array_ref(&x4, 48), array_mut(&mut x5, 48));

    // stage 6
    let mut x6: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 32, x5[0], x5[1], v_cos_bit); x6[0] = _o0; x6[1] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x5[3], x5[2], v_cos_bit); x6[2] = _o0; x6[3] = _o1;
    butterfly_dct_post::<4>(array_ref(&x5, 4), array_ref(&x5, 4), array_mut(&mut x6, 4));
    x6[8] = x5[8];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 16, x5[14], x5[9], v_cos_bit); x6[14] = _o0; x6[9] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 16, x5[13], x5[10], v_cos_bit); x6[10] = _o0; x6[13] = _o1;
    x6[11] = x5[11];
    x6[12] = x5[12];
    x6[15] = x5[15];
    butterfly_dct_post::<8>(array_ref(&x5, 16), array_ref(&x5, 16), array_mut(&mut x6, 16));
    butterfly_dct_post::<8>(array_ref(&x5, 24), array_ref(&x5, 24), array_mut(&mut x6, 24));
    x6[32] = x5[32];
    x6[33] = x5[33];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, x5[61], x5[34], v_cos_bit); x6[61] = _o0; x6[34] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, x5[60], x5[35], v_cos_bit); x6[60] = _o0; x6[35] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 8, x5[59], x5[36], v_cos_bit); x6[36] = _o0; x6[59] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 8, x5[58], x5[37], v_cos_bit); x6[37] = _o0; x6[58] = _o1;
    x6[38] = x5[38];
    x6[39] = x5[39];
    x6[40] = x5[40];
    x6[41] = x5[41];
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, x5[42], x5[53], v_cos_bit); x6[53] = _o0; x6[42] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, x5[43], x5[52], v_cos_bit); x6[52] = _o0; x6[43] = _o1;
    let (_o0, _o1) = butterfly_0332_neon(cospi, 24, x5[51], x5[44], v_cos_bit); x6[51] = _o0; x6[44] = _o1;
    let (_o0, _o1) = butterfly_0332_neon(cospi, 24, x5[50], x5[45], v_cos_bit); x6[50] = _o0; x6[45] = _o1;
    x6[46] = x5[46];
    x6[47] = x5[47];
    x6[48] = x5[48];
    x6[49] = x5[49];
    x6[54] = x5[54];
    x6[55] = x5[55];
    x6[56] = x5[56];
    x6[57] = x5[57];
    x6[62] = x5[62];
    x6[63] = x5[63];

    // stage 7
    let mut x7: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    x7[0] = x6[0];
    x7[1] = x6[1];
    x7[2] = x6[2];
    x7[3] = x6[3];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, x6[7], x6[4], v_cos_bit); x7[4] = _o0; x7[7] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, x6[5], x6[6], v_cos_bit); x7[5] = _o0; x7[6] = _o1;
    butterfly_dct_post::<4>(array_ref(&x6, 8), array_ref(&x6, 8), array_mut(&mut x7, 8));
    butterfly_dct_post::<4>(array_ref(&x6, 12), array_ref(&x6, 12), array_mut(&mut x7, 12));
    x7[16] = x6[16];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 8, x6[30], x6[17], v_cos_bit); x7[30] = _o0; x7[17] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 8, x6[29], x6[18], v_cos_bit); x7[18] = _o0; x7[29] = _o1;
    x7[19] = x6[19];
    x7[20] = x6[20];
    let (_o0, _o1) = butterfly_0130_neon(cospi, 24, x6[21], x6[26], v_cos_bit); x7[26] = _o0; x7[21] = _o1;
    let (_o0, _o1) = butterfly_0332_neon(cospi, 24, x6[25], x6[22], v_cos_bit); x7[25] = _o0; x7[22] = _o1;
    x7[23] = x6[23];
    x7[24] = x6[24];
    x7[27] = x6[27];
    x7[28] = x6[28];
    x7[31] = x6[31];
    butterfly_dct_post::<8>(array_ref(&x6, 32), array_ref(&x6, 32), array_mut(&mut x7, 32));
    butterfly_dct_post::<8>(array_ref(&x6, 40), array_ref(&x6, 40), array_mut(&mut x7, 40));
    butterfly_dct_post::<8>(array_ref(&x6, 48), array_ref(&x6, 48), array_mut(&mut x7, 48));
    butterfly_dct_post::<8>(array_ref(&x6, 56), array_ref(&x6, 56), array_mut(&mut x7, 56));

    // stage 8
    let mut x8: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    x8[0] = x7[0];
    x8[1] = x7[1];
    x8[2] = x7[2];
    x8[3] = x7[3];
    x8[4] = x7[4];
    x8[5] = x7[5];
    x8[6] = x7[6];
    x8[7] = x7[7];

    let (_o0, _o1) = butterfly_0112_neon(cospi, 4, x7[15], x7[8], v_cos_bit); x8[8] = _o0; x8[15] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 28, x7[9], x7[14], v_cos_bit); x8[9] = _o0; x8[14] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 20, x7[13], x7[10], v_cos_bit); x8[10] = _o0; x8[13] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 12, x7[11], x7[12], v_cos_bit); x8[11] = _o0; x8[12] = _o1;
    butterfly_dct_post::<4>(array_ref(&x7, 16), array_ref(&x7, 16), array_mut(&mut x8, 16));
    butterfly_dct_post::<4>(array_ref(&x7, 20), array_ref(&x7, 20), array_mut(&mut x8, 20));
    butterfly_dct_post::<4>(array_ref(&x7, 24), array_ref(&x7, 24), array_mut(&mut x8, 24));
    butterfly_dct_post::<4>(array_ref(&x7, 28), array_ref(&x7, 28), array_mut(&mut x8, 28));
    x8[32] = x7[32];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 4, x7[62], x7[33], v_cos_bit); x8[62] = _o0; x8[33] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 4, x7[61], x7[34], v_cos_bit); x8[34] = _o0; x8[61] = _o1;
    x8[35] = x7[35];
    x8[36] = x7[36];
    let (_o0, _o1) = butterfly_0130_neon(cospi, 28, x7[37], x7[58], v_cos_bit); x8[58] = _o0; x8[37] = _o1;
    let (_o0, _o1) = butterfly_0332_neon(cospi, 28, x7[57], x7[38], v_cos_bit); x8[57] = _o0; x8[38] = _o1;
    x8[39] = x7[39];
    x8[40] = x7[40];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 20, x7[54], x7[41], v_cos_bit); x8[54] = _o0; x8[41] = _o1;
    let (_o0, _o1) = butterfly_2312_neon(cospi, 20, x7[53], x7[42], v_cos_bit); x8[42] = _o0; x8[53] = _o1;
    x8[43] = x7[43];
    x8[44] = x7[44];
    let (_o0, _o1) = butterfly_0130_neon(cospi, 12, x7[45], x7[50], v_cos_bit); x8[50] = _o0; x8[45] = _o1;
    let (_o0, _o1) = butterfly_0332_neon(cospi, 12, x7[49], x7[46], v_cos_bit); x8[49] = _o0; x8[46] = _o1;
    x8[47] = x7[47];
    x8[48] = x7[48];
    x8[51] = x7[51];
    x8[52] = x7[52];
    x8[55] = x7[55];
    x8[56] = x7[56];
    x8[59] = x7[59];
    x8[60] = x7[60];
    x8[63] = x7[63];

    // stage 9
    let mut x9: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    x9[0] = x8[0];
    x9[1] = x8[1];
    x9[2] = x8[2];
    x9[3] = x8[3];
    x9[4] = x8[4];
    x9[5] = x8[5];
    x9[6] = x8[6];
    x9[7] = x8[7];
    x9[8] = x8[8];
    x9[9] = x8[9];
    x9[10] = x8[10];
    x9[11] = x8[11];
    x9[12] = x8[12];
    x9[13] = x8[13];
    x9[14] = x8[14];
    x9[15] = x8[15];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 2, x8[31], x8[16], v_cos_bit); x9[16] = _o0; x9[31] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 30, x8[17], x8[30], v_cos_bit); x9[17] = _o0; x9[30] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 18, x8[29], x8[18], v_cos_bit); x9[18] = _o0; x9[29] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 14, x8[19], x8[28], v_cos_bit); x9[19] = _o0; x9[28] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 10, x8[27], x8[20], v_cos_bit); x9[20] = _o0; x9[27] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 22, x8[21], x8[26], v_cos_bit); x9[21] = _o0; x9[26] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 26, x8[25], x8[22], v_cos_bit); x9[22] = _o0; x9[25] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 6, x8[23], x8[24], v_cos_bit); x9[23] = _o0; x9[24] = _o1;
    butterfly_dct_post::<4>(array_ref(&x8, 32), array_ref(&x8, 32), array_mut(&mut x9, 32));
    butterfly_dct_post::<4>(array_ref(&x8, 36), array_ref(&x8, 36), array_mut(&mut x9, 36));
    butterfly_dct_post::<4>(array_ref(&x8, 40), array_ref(&x8, 40), array_mut(&mut x9, 40));
    butterfly_dct_post::<4>(array_ref(&x8, 44), array_ref(&x8, 44), array_mut(&mut x9, 44));
    butterfly_dct_post::<4>(array_ref(&x8, 48), array_ref(&x8, 48), array_mut(&mut x9, 48));
    butterfly_dct_post::<4>(array_ref(&x8, 52), array_ref(&x8, 52), array_mut(&mut x9, 52));
    butterfly_dct_post::<4>(array_ref(&x8, 56), array_ref(&x8, 56), array_mut(&mut x9, 56));
    butterfly_dct_post::<4>(array_ref(&x8, 60), array_ref(&x8, 60), array_mut(&mut x9, 60));

    // stage 10
    let mut x10: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    x10[0] = x9[0];
    x10[1] = x9[1];
    x10[2] = x9[2];
    x10[3] = x9[3];
    x10[4] = x9[4];
    x10[5] = x9[5];
    x10[6] = x9[6];
    x10[7] = x9[7];
    x10[8] = x9[8];
    x10[9] = x9[9];
    x10[10] = x9[10];
    x10[11] = x9[11];
    x10[12] = x9[12];
    x10[13] = x9[13];
    x10[14] = x9[14];
    x10[15] = x9[15];
    x10[16] = x9[16];
    x10[17] = x9[17];
    x10[18] = x9[18];
    x10[19] = x9[19];
    x10[20] = x9[20];
    x10[21] = x9[21];
    x10[22] = x9[22];
    x10[23] = x9[23];
    x10[24] = x9[24];
    x10[25] = x9[25];
    x10[26] = x9[26];
    x10[27] = x9[27];
    x10[28] = x9[28];
    x10[29] = x9[29];
    x10[30] = x9[30];
    x10[31] = x9[31];
    let (_o0, _o1) = butterfly_0112_neon(cospi, 1, x9[63], x9[32], v_cos_bit); x10[32] = _o0; x10[63] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 31, x9[33], x9[62], v_cos_bit); x10[33] = _o0; x10[62] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 17, x9[61], x9[34], v_cos_bit); x10[34] = _o0; x10[61] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 15, x9[35], x9[60], v_cos_bit); x10[35] = _o0; x10[60] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 9, x9[59], x9[36], v_cos_bit); x10[36] = _o0; x10[59] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 23, x9[37], x9[58], v_cos_bit); x10[37] = _o0; x10[58] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 25, x9[57], x9[38], v_cos_bit); x10[38] = _o0; x10[57] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 7, x9[39], x9[56], v_cos_bit); x10[39] = _o0; x10[56] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 5, x9[55], x9[40], v_cos_bit); x10[40] = _o0; x10[55] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 27, x9[41], x9[54], v_cos_bit); x10[41] = _o0; x10[54] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 21, x9[53], x9[42], v_cos_bit); x10[42] = _o0; x10[53] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 11, x9[43], x9[52], v_cos_bit); x10[43] = _o0; x10[52] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 13, x9[51], x9[44], v_cos_bit); x10[44] = _o0; x10[51] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 19, x9[45], x9[50], v_cos_bit); x10[45] = _o0; x10[50] = _o1;
    let (_o0, _o1) = butterfly_0112_neon(cospi, 29, x9[49], x9[46], v_cos_bit); x10[46] = _o0; x10[49] = _o1;
    let (_o0, _o1) = butterfly_0130_neon(cospi, 3, x9[47], x9[48], v_cos_bit); x10[47] = _o0; x10[48] = _o1;

    // stage 11
    buf[0] = x10[0];
    buf[1] = x10[32];
    buf[2] = x10[16];
    buf[3] = x10[48];
    buf[4] = x10[8];
    buf[5] = x10[40];
    buf[6] = x10[24];
    buf[7] = x10[56];
    buf[8] = x10[4];
    buf[9] = x10[36];
    buf[10] = x10[20];
    buf[11] = x10[52];
    buf[12] = x10[12];
    buf[13] = x10[44];
    buf[14] = x10[28];
    buf[15] = x10[60];
    buf[16] = x10[2];
    buf[17] = x10[34];
    buf[18] = x10[18];
    buf[19] = x10[50];
    buf[20] = x10[10];
    buf[21] = x10[42];
    buf[22] = x10[26];
    buf[23] = x10[58];
    buf[24] = x10[6];
    buf[25] = x10[38];
    buf[26] = x10[22];
    buf[27] = x10[54];
    buf[28] = x10[14];
    buf[29] = x10[46];
    buf[30] = x10[30];
    buf[31] = x10[62];
    buf[32] = x10[1];
    buf[33] = x10[33];
    buf[34] = x10[17];
    buf[35] = x10[49];
    buf[36] = x10[9];
    buf[37] = x10[41];
    buf[38] = x10[25];
    buf[39] = x10[57];
    buf[40] = x10[5];
    buf[41] = x10[37];
    buf[42] = x10[21];
    buf[43] = x10[53];
    buf[44] = x10[13];
    buf[45] = x10[45];
    buf[46] = x10[29];
    buf[47] = x10[61];
    buf[48] = x10[3];
    buf[49] = x10[35];
    buf[50] = x10[19];
    buf[51] = x10[51];
    buf[52] = x10[11];
    buf[53] = x10[43];
    buf[54] = x10[27];
    buf[55] = x10[59];
    buf[56] = x10[7];
    buf[57] = x10[39];
    buf[58] = x10[23];
    buf[59] = x10[55];
    buf[60] = x10[15];
    buf[61] = x10[47];
    buf[62] = x10[31];
    buf[63] = x10[63];
}


#[target_feature(enable = "neon")]
fn highbd_fidentity32_x4_neon(buf: &mut [int32x4_t; 32], _cos_bit: i32) {
    for slot in &mut buf[..32] {
        *slot = vshlq_n_s32::<2>(*slot);
    }
}

TRANSFORM_COL_MANY!(highbd_fdct32_col_many_neon, highbd_fdct32_x4_neon, load_buffer_4x32, 32);
TRANSFORM_COL_MANY!(highbd_fidentity32_col_many_neon, highbd_fidentity32_x4_neon, load_buffer_4x32, 32);


TRANSFORM_ROW_MANY!(highbd_fdct32_row_many_neon, highbd_fdct32_x4_neon, store_buffer_32x4, 32);
TRANSFORM_ROW_MANY!(highbd_fidentity32_row_many_neon, highbd_fidentity32_x4_neon, store_buffer_32x4, 32);


TRANSFORM_ROW_RECT_MANY!(highbd_fdct32_row_rect_many_neon, highbd_fdct32_x4_neon, store_buffer_32x4, 32);
TRANSFORM_ROW_RECT_MANY!(highbd_fidentity32_row_rect_many_neon, highbd_fidentity32_x4_neon, store_buffer_32x4, 32);

macro_rules! DISPATCH_HBD_COL_ONE {
    ($fn_name:ident, $n:literal, $dct:ident, $adst:ident, $idtx:ident) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name(
            kind: Txfm1dKind,
            input: &[i16],
            output: &mut [int32x4_t; $n],
            stride: usize,
            cos_bit: i32,
            ud_flip: bool,
            lr_flip: i32,
        ) {
            match kind {
                Txfm1dKind::Dct => $dct(input, output, stride, cos_bit, ud_flip, lr_flip),
                Txfm1dKind::Adst => $adst(input, output, stride, cos_bit, ud_flip, lr_flip),
                Txfm1dKind::Idtx => $idtx(input, output, stride, cos_bit, ud_flip, lr_flip),
            }
        }
    };
}

macro_rules! DISPATCH_HBD_COL_MANY {
    ($fn_name:ident, $dct:ident, $adst:ident, $idtx:ident) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name(
            kind: Txfm1dKind,
            input: &[i16],
            output: &mut [int32x4_t],
            stride: usize,
            cos_bit: i32,
            ud_flip: bool,
            lr_flip: i32,
            howmany: usize,
            hm_stride: usize,
        ) {
            match kind {
                Txfm1dKind::Dct => {
                    $dct(input, output, stride, cos_bit, ud_flip, lr_flip, howmany, hm_stride)
                }
                Txfm1dKind::Adst => {
                    $adst(input, output, stride, cos_bit, ud_flip, lr_flip, howmany, hm_stride)
                }
                Txfm1dKind::Idtx => {
                    $idtx(input, output, stride, cos_bit, ud_flip, lr_flip, howmany, hm_stride)
                }
            }
        }
    };
}

macro_rules! DISPATCH_HBD_ROW_ONE {
    ($fn_name:ident, $n:literal, $dct:ident, $adst:ident, $idtx:ident) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name<const STRIDE: usize>(
            kind: Txfm1dKind,
            input: &mut [int32x4_t; $n],
            output: &mut [MaybeUninit<i32>],
            cos_bit: i32,
        ) {
            match kind {
                Txfm1dKind::Dct => $dct::<STRIDE>(input, output, cos_bit),
                Txfm1dKind::Adst => $adst::<STRIDE>(input, output, cos_bit),
                Txfm1dKind::Idtx => $idtx::<STRIDE>(input, output, cos_bit),
            }
        }
    };
}

macro_rules! DISPATCH_HBD_ROW_MANY {
    ($fn_name:ident, $dct:ident, $adst:ident, $idtx:ident) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name<const STRIDE: usize>(
            kind: Txfm1dKind,
            input: &mut [int32x4_t],
            output: &mut [MaybeUninit<i32>],
            cos_bit: i32,
            howmany: usize,
            hm_stride: usize,
        ) {
            match kind {
                Txfm1dKind::Dct => $dct::<STRIDE>(input, output, cos_bit, howmany, hm_stride),
                Txfm1dKind::Adst => $adst::<STRIDE>(input, output, cos_bit, howmany, hm_stride),
                Txfm1dKind::Idtx => $idtx::<STRIDE>(input, output, cos_bit, howmany, hm_stride),
            }
        }
    };
}

DISPATCH_HBD_COL_MANY!(call_col_highbd_txfm8_xn, highbd_fdct8_col_many_neon, highbd_fadst8_col_many_neon, highbd_fidentity8_col_many_neon);
DISPATCH_HBD_COL_ONE!(call_col_highbd_txfm8_x4, 8, highbd_fdct8_col_neon, highbd_fadst8_col_neon, highbd_fidentity8_col_neon);
DISPATCH_HBD_COL_MANY!(call_col_highbd_txfm16_xn, highbd_fdct16_col_many_neon, highbd_fadst16_col_many_neon, highbd_fidentity16_col_many_neon);
DISPATCH_HBD_COL_MANY!(call_col_highbd_txfm4_xn, highbd_fdct4_col_many_neon, highbd_fadst4_col_many_neon, highbd_fidentity4_col_many_neon);
DISPATCH_HBD_ROW_ONE!(call_row_highbd_txfm16_xn, 16, highbd_fdct16_row_neon, highbd_fadst16_row_neon, highbd_fidentity16_row_neon);
DISPATCH_HBD_ROW_MANY!(call_row_rect_highbd_txfm16_xn, highbd_fdct16_row_rect_many_neon, highbd_fadst16_row_rect_many_neon, highbd_fidentity16_row_rect_many_neon);
DISPATCH_HBD_ROW_MANY!(call_row_highbd_txfm8_xn, highbd_fdct8_row_many_neon, highbd_fadst8_row_many_neon, highbd_fidentity8_row_many_neon);
DISPATCH_HBD_ROW_MANY!(call_row_rect_highbd_txfm8_xn, highbd_fdct8_row_rect_many_neon, highbd_fadst8_row_rect_many_neon, highbd_fidentity8_row_rect_many_neon);
DISPATCH_HBD_ROW_ONE!(call_row_highbd_txfm8_x4, 8, highbd_fdct8_row_rect_neon, highbd_fadst8_row_rect_neon, highbd_fidentity8_row_rect_neon);
DISPATCH_HBD_ROW_MANY!(call_row_highbd_txfm4_xn, highbd_fdct4_row_many_neon, highbd_fadst4_row_many_neon, highbd_fidentity4_row_many_neon);
DISPATCH_HBD_ROW_MANY!(call_row_rect_highbd_txfm4_xn, highbd_fdct4_row_rect_many_neon, highbd_fadst4_row_rect_many_neon, highbd_fidentity4_row_rect_many_neon);

#[inline]
#[target_feature(enable = "neon")]
fn call_col_highbd_txfm32_x4(
    kind: Txfm1dKind,
    input: &[i16],
    output: &mut [int32x4_t],
    stride: usize,
    cos_bit: i32,
    ud_flip: bool,
    lr_flip: i32,
    howmany: usize,
    hm_stride: usize,
) {
    match kind {
        Txfm1dKind::Dct => {
            highbd_fdct32_col_many_neon(input, output, stride, cos_bit, ud_flip, lr_flip, howmany, hm_stride)
        }
        Txfm1dKind::Idtx => {
            highbd_fidentity32_col_many_neon(input, output, stride, cos_bit, ud_flip, lr_flip, howmany, hm_stride)
        }
        Txfm1dKind::Adst => unreachable!(),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn call_row_highbd_txfm32_x4<const STRIDE: usize>(
    kind: Txfm1dKind,
    input: &mut [int32x4_t],
    output: &mut [MaybeUninit<i32>],
    cos_bit: i32,
    howmany: usize,
    hm_stride: usize,
) {
    match kind {
        Txfm1dKind::Dct => highbd_fdct32_row_many_neon::<STRIDE>(input, output, cos_bit, howmany, hm_stride),
        Txfm1dKind::Idtx => highbd_fidentity32_row_many_neon::<STRIDE>(input, output, cos_bit, howmany, hm_stride),
        Txfm1dKind::Adst => unreachable!(),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn call_row_rect_highbd_txfm32_x4<const STRIDE: usize>(
    kind: Txfm1dKind,
    input: &mut [int32x4_t],
    output: &mut [MaybeUninit<i32>],
    cos_bit: i32,
    howmany: usize,
    hm_stride: usize,
) {
    match kind {
        Txfm1dKind::Dct => highbd_fdct32_row_rect_many_neon::<STRIDE>(input, output, cos_bit, howmany, hm_stride),
        Txfm1dKind::Idtx => highbd_fidentity32_row_rect_many_neon::<STRIDE>(input, output, cos_bit, howmany, hm_stride),
        Txfm1dKind::Adst => unreachable!(),
    }
}

// The C code calls the table entries unconditionally; a NULL entry (a
// transform type the size does not support) would crash there and panics here.


#[target_feature(enable = "neon")]
fn fwd_txfm2d_16x8_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let bit = av1_fwd_cos_bit_col[2][1] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 32];
    call_col_highbd_txfm8_xn(col_txfm, input, &mut buf0, stride, bit, ud_flip != 0, lr_flip, 4, 8);
    shift_right_2_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 32];
    transpose_s32_4nx4n::<16, 8, _>(&buf0, &mut buf1);

    call_row_rect_highbd_txfm16_xn::<8>(row_txfm, &mut buf1, coeff, bit, 2, 16);
}

// SAFETY: caller guarantees `stride >= 16`, `input` points to 8 readable rows
// of 16 `i16` residuals at `stride`, and `coeff` points to 128 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x8_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 7 * s + 16);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 128);
    fwd_txfm2d_16x8_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_8x16_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let bit = av1_fwd_cos_bit_col[1][2] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 32];
    call_col_highbd_txfm16_xn(col_txfm, input, &mut buf0, stride, bit, ud_flip != 0, lr_flip, 2, 16);
    shift_right_2_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 32];
    transpose_s32_4nx4n::<8, 16, _>(&buf0, &mut buf1);

    call_row_rect_highbd_txfm8_xn::<16>(row_txfm, &mut buf1, coeff, bit, 4, 8);
}

// SAFETY: caller guarantees `stride >= 8`, `input` points to 16 readable rows
// of 8 `i16` residuals at `stride`, and `coeff` points to 128 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x16_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 15 * s + 8);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 128);
    fwd_txfm2d_8x16_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_4x16_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let bitcol = av1_fwd_cos_bit_col[0][2] as i32;
    let bitrow = av1_fwd_cos_bit_row[0][2] as i32;
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 16];
    call_col_highbd_txfm16_xn(col_txfm, input, &mut buf0, stride, bitcol, ud_flip != 0, lr_flip, 1, 0);
    shift_right_1_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 16];
    transpose_s32_4nx4n::<4, 16, _>(&buf0, &mut buf1);

    call_row_highbd_txfm4_xn::<16>(row_txfm, &mut buf1, coeff, bitrow, 4, 4);
}

// SAFETY: caller guarantees `stride >= 4`, `input` points to 16 readable rows
// of 4 `i16` residuals at `stride`, and `coeff` points to 64 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x16_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 15 * s + 4);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 64);
    fwd_txfm2d_4x16_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_16x4_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let bitcol = av1_fwd_cos_bit_col[2][0] as i32;
    let bitrow = av1_fwd_cos_bit_row[2][0] as i32;
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 16];
    call_col_highbd_txfm4_xn(col_txfm, input, &mut buf0, stride, bitcol, ud_flip != 0, lr_flip, 4, 4);
    shift_right_1_round_s32_x4_in_place(&mut buf0);
    for i in 0..4 {
        transpose_s32_4x4_in_place(array_mut(&mut buf0, 4 * i));
    }

    call_row_highbd_txfm16_xn::<4>(row_txfm, &mut buf0, coeff, bitrow);
}

// SAFETY: caller guarantees `stride >= 16`, `input` points to 4 readable rows
// of 16 `i16` residuals at `stride`, and `coeff` points to 64 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x4_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 3 * s + 16);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 64);
    fwd_txfm2d_16x4_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_16x32_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let col_txfm = HIGHBD_TXFM32_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let bitcol = av1_fwd_cos_bit_col[2][3] as i32;
    let bitrow = av1_fwd_cos_bit_row[2][3] as i32;

    let mut buf0 = [vdupq_n_s32(0); 128];
    call_col_highbd_txfm32_x4(col_txfm, input, &mut buf0, stride, bitcol, false, 0, 4, 32);
    shift_right_4_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 128];
    transpose_s32_4nx4n::<16, 32, _>(&buf0, &mut buf1);

    call_row_rect_highbd_txfm16_xn::<32>(row_txfm, &mut buf1, coeff, bitrow, 8, 16);
}

// SAFETY: caller guarantees `stride >= 16`, `input` points to 32 readable rows
// of 16 `i16` residuals at `stride`, and `coeff` points to 512 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x32_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 31 * s + 16);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 512);
    fwd_txfm2d_16x32_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_32x64_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
) {
    let bitcol = av1_fwd_cos_bit_col[3][4] as i32;
    let bitrow = av1_fwd_cos_bit_row[3][4] as i32;

    let mut buf0 = [vdupq_n_s32(0); 512];
    load_buffer_32x64(input, &mut buf0, stride, false, 0);
    for i in 0..8 {
        highbd_fdct64_x4_neon(array_mut(&mut buf0, i * 64), bitcol as i8);
    }
    shift_right_2_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 512];
    transpose_s32_4nx4n::<32, 64, _>(&buf0, &mut buf1);

    for i in 0..16 {
        highbd_fdct32_x4_neon(array_mut(&mut buf1, i * 32), bitrow);
    }
    round_shift2_rect_array_s32_neon(&mut buf1);
    store_buffer_32x32::<32>(array_ref(&buf1, 0), coeff, 0);
}

// SAFETY: caller guarantees `stride >= 32`, `input` points to 64 readable rows
// of 32 `i16` residuals at `stride`, and `coeff` points to 1024 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x64_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    _tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 63 * s + 32);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 1024);
    fwd_txfm2d_32x64_neon_impl(src, out, s);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_64x32_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
) {
    let bitcol = av1_fwd_cos_bit_col[4][3] as i32;
    let bitrow = av1_fwd_cos_bit_row[4][3] as i32;

    let mut buf0 = [vdupq_n_s32(0); 512];
    load_buffer_64x32(input, &mut buf0, stride, false, 0);
    for i in 0..16 {
        highbd_fdct32_x4_neon(array_mut(&mut buf0, i * 32), bitcol);
    }
    shift_right_4_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 512];
    transpose_s32_4nx4n::<64, 32, _>(&buf0, &mut buf1);

    for i in 0..8 {
        highbd_fdct64_x4_neon(array_mut(&mut buf1, i * 64), bitrow as i8);
    }
    round_shift2_rect_array_s32_neon(&mut buf1);
    store_buffer_64x32::<32>(&buf1, coeff, 0);
}

// SAFETY: caller guarantees `stride >= 64`, `input` points to 32 readable rows
// of 64 `i16` residuals at `stride`, and `coeff` points to 2048 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x32_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    _tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 31 * s + 64);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 2048);
    fwd_txfm2d_64x32_neon_impl(src, out, s);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_32x16_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = HIGHBD_TXFM32_KIND[tx_type as usize].unwrap();
    let bitcol = av1_fwd_cos_bit_col[3][2] as i32;
    let bitrow = av1_fwd_cos_bit_row[3][2] as i32;

    let mut buf0 = [vdupq_n_s32(0); 128];
    call_col_highbd_txfm16_xn(col_txfm, input, &mut buf0, stride, bitcol, false, 0, 8, 16);
    shift_right_4_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 128];
    transpose_s32_4nx4n::<32, 16, _>(&buf0, &mut buf1);

    call_row_rect_highbd_txfm32_x4::<16>(row_txfm, &mut buf1, coeff, bitrow, 4, 32);
}

// SAFETY: caller guarantees `stride >= 32`, `input` points to 16 readable rows
// of 32 `i16` residuals at `stride`, and `coeff` points to 512 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x16_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 15 * s + 32);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 512);
    fwd_txfm2d_32x16_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_8x32_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let col_txfm = HIGHBD_TXFM32_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let bitcol = av1_fwd_cos_bit_col[1][3] as i32;
    let bitrow = av1_fwd_cos_bit_row[1][3] as i32;

    let mut buf0 = [vdupq_n_s32(0); 64];
    call_col_highbd_txfm32_x4(col_txfm, input, &mut buf0, stride, bitcol, false, 0, 2, 32);
    shift_right_2_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 64];
    transpose_s32_4nx4n::<8, 32, _>(&buf0, &mut buf1);

    call_row_highbd_txfm8_xn::<32>(row_txfm, &mut buf1, coeff, bitrow, 8, 8);
}

// SAFETY: caller guarantees `stride >= 8`, `input` points to 32 readable rows
// of 8 `i16` residuals at `stride`, and `coeff` points to 256 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x32_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 31 * s + 8);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 256);
    fwd_txfm2d_8x32_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_32x8_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = HIGHBD_TXFM32_KIND[tx_type as usize].unwrap();
    let bitcol = av1_fwd_cos_bit_col[3][1] as i32;
    let bitrow = av1_fwd_cos_bit_row[3][1] as i32;

    let mut buf0 = [vdupq_n_s32(0); 64];
    call_col_highbd_txfm8_xn(col_txfm, input, &mut buf0, stride, bitcol, false, 0, 8, 8);
    shift_right_2_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 64];
    transpose_s32_4nx4n::<32, 8, _>(&buf0, &mut buf1);

    call_row_highbd_txfm32_x4::<8>(row_txfm, &mut buf1, coeff, bitrow, 2, 32);
}

// SAFETY: caller guarantees `stride >= 32`, `input` points to 8 readable rows
// of 32 `i16` residuals at `stride`, and `coeff` points to 256 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x8_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 7 * s + 32);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 256);
    fwd_txfm2d_32x8_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_4x8_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let bitcol = av1_fwd_cos_bit_col[0][1] as i32;
    let bitrow = av1_fwd_cos_bit_row[0][1] as i32;
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 8];
    call_col_highbd_txfm8_x4(col_txfm, input, &mut buf0, stride, bitcol, ud_flip != 0, lr_flip);
    shift_right_1_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 8];
    transpose_s32_4nx4n::<4, 8, _>(&buf0, &mut buf1);

    call_row_rect_highbd_txfm4_xn::<8>(row_txfm, &mut buf1, coeff, bitrow, 2, 4);
}

// SAFETY: caller guarantees `stride >= 4`, `input` points to 8 readable rows
// of 4 `i16` residuals at `stride`, and `coeff` points to 32 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x8_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 7 * s + 4);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 32);
    fwd_txfm2d_4x8_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_8x4_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let bitcol = av1_fwd_cos_bit_col[1][0] as i32;
    let bitrow = av1_fwd_cos_bit_row[1][0] as i32;
    let col_txfm = COL_TXFM_KIND[tx_type as usize].unwrap();
    let row_txfm = ROW_TXFM_KIND[tx_type as usize].unwrap();
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 8];
    call_col_highbd_txfm4_xn(col_txfm, input, &mut buf0, stride, bitcol, ud_flip != 0, lr_flip, 2, 4);
    shift_right_1_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 8];
    transpose_s32_4nx4n::<8, 4, _>(&buf0, &mut buf1);

    call_row_highbd_txfm8_x4::<4>(row_txfm, &mut buf1, coeff, bitrow);
}

// SAFETY: caller guarantees `stride >= 8`, `input` points to 4 readable rows
// of 8 `i16` residuals at `stride`, and `coeff` points to 32 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x4_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 3 * s + 8);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 32);
    fwd_txfm2d_8x4_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_16x64_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let bitcol = av1_fwd_cos_bit_col[2][4] as i32;
    let bitrow = av1_fwd_cos_bit_row[2][4] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 256];
    load_buffer_16x64(input, &mut buf0, stride, ud_flip != 0, lr_flip);
    for i in 0..4 {
        highbd_fdct64_x4_neon(array_mut(&mut buf0, i * 64), bitcol as i8);
    }
    shift_right_2_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 256];
    transpose_s32_4nx4n::<16, 64, _>(&buf0, &mut buf1);

    highbd_fdct16_xn_neon(array_mut::<_, 128>(&mut buf1, 0), bitrow);
    store_buffer_16x32::<32>(array_ref(&buf1, 0), coeff, 0);
}

// SAFETY: caller guarantees `stride >= 16`, `input` points to 64 readable rows
// of 16 `i16` residuals at `stride`, and `coeff` points to 512 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x64_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 63 * s + 16);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 512);
    fwd_txfm2d_16x64_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_64x16_neon_impl(
    input: &[i16],
    coeff: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let bitcol = av1_fwd_cos_bit_col[4][2] as i32;
    let bitrow = av1_fwd_cos_bit_row[4][2] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 256];
    load_buffer_64x16(input, &mut buf0, stride, ud_flip != 0, lr_flip);
    highbd_fdct16_xn_neon(&mut buf0, bitcol);
    shift_right_4_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 256];
    transpose_s32_4nx4n::<64, 16, _>(&buf0, &mut buf1);

    for i in 0..4 {
        highbd_fdct64_x4_neon(array_mut(&mut buf1, i * 64), bitrow as i8);
    }
    store_buffer_64x16::<16>(&buf1, coeff, 0);
    coeff[16 * 32..32 * 32].fill(MaybeUninit::new(0));
}

// SAFETY: caller guarantees `stride >= 64`, `input` points to 16 readable rows
// of 64 `i16` residuals at `stride`, and `coeff` points to 1024 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x16_neon(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 15 * s + 64);
    let out = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), 1024);
    fwd_txfm2d_64x16_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_32x32_neon_impl(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) {
    let col_txfm = HIGHBD_TXFM32_KIND[tx_type as usize].unwrap();
    let row_txfm = HIGHBD_TXFM32_KIND[tx_type as usize].unwrap();

    let mut buf0 = [vdupq_n_s32(0); 256];
    call_col_highbd_txfm32_x4(col_txfm, input, &mut buf0, stride, 12, false, 0, 8, 32);
    shift_right_4_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 256];
    transpose_s32_4nx4n::<32, 32, _>(&buf0, &mut buf1);

    call_row_highbd_txfm32_x4::<32>(row_txfm, &mut buf1, output, 12, 8, 32);
}

// SAFETY: caller guarantees `stride >= 32`, `input` points to 32 readable rows
// of 32 `i16` residuals at `stride`, and `output` points to 1024 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x32_neon(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 31 * s + 32);
    let out = core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<i32>>(), 1024);
    fwd_txfm2d_32x32_neon_impl(src, out, s, tx_type);
}

#[target_feature(enable = "neon")]
fn fwd_txfm2d_64x64_neon_impl(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
) {
    let mut buf0 = [vdupq_n_s32(0); 1024];
    load_buffer_64x64(input, &mut buf0, stride, false, 0);
    for col in 0..16 {
        highbd_fdct64_x4_neon(array_mut(&mut buf0, col * 64), 13);
    }
    shift_right_2_round_s32_x4_in_place(&mut buf0);

    let mut buf1 = [vdupq_n_s32(0); 512];
    transpose_arrays_s32_64x64(&buf0, &mut buf1);

    for col in 0..8 {
        highbd_fdct64_x4_neon(array_mut(&mut buf1, col * 64), 10);
    }
    shift_right_2_round_s32_x4_in_place(&mut buf1);
    store_buffer_64x32::<32>(&buf1, output, 0);
}

// SAFETY: caller guarantees `stride >= 64`, `input` points to 64 readable rows
// of 64 `i16` residuals at `stride`, and `output` points to 2048 writable
// (possibly uninitialized) `i32` coefficients not overlapping `input`.
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x64_neon(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    _tx_type: TX_TYPE,
    _bd: i32,
) {
    let s = stride as usize;
    let src = core::slice::from_raw_parts(input, 63 * s + 64);
    let out = core::slice::from_raw_parts_mut(output.cast::<MaybeUninit<i32>>(), 2048);
    fwd_txfm2d_64x64_neon_impl(src, out, s);
}
