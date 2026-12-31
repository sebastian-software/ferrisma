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

// Translated by hand from upstream/aom/av1/encoder/arm/av1_fwd_txfm2d_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. C locals that the
// original leaves uninitialized start zeroed here. The function-generating
// macros (ROUND_SHIFT_SQRT_LOOP_HELPER, TRANSFORM_COL, TRANSFORM_ROW) become
// macro_rules! that emit the same named functions, and the function-pointer
// tables hold Option values so that their NULL entries keep the original's checks.
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, unused_assignments)]
#![allow(unused_mut, unused_parens, unused_variables, dead_code, clippy::all)]

use crate::av1::common::av1_txfm::flip_cfg;
use crate::av1::encoder::av1_fwd_txfm2d::{
    av1_fwd_txfm2d_16x32_c, av1_fwd_txfm2d_32x16_c, av1_fwd_txfm2d_32x32_c,
};
use crate::av1::encoder::hybrid_fwd_txfm::av1_lowbd_fwd_txfm_c;
use crate::simd::av1__common__av1_txfm::{av1_cospi_arr_q13_data, av1_sinpi_arr_q13_data};
use crate::simd::av1__encoder__arm__shift_neon::*;
use crate::simd::av1__encoder__arm__txfm_neon::{
    array_mut, array_ref, load_s16x4, load_s16x8, load_s16x8_u64, store_s16q_to_tran_low_uninit,
    store_s32x4, transpose_s16_4x4, transpose_s16_4x8, transpose_s16_8x4, transpose_s16_8x8,
    zero_s16x4, zero_s16x8, Txfm1dKind, COL_LBD_TXFM32_KIND, COL_TXFM_KIND, ROW_LBD_TXFM32_KIND,
    ROW_TXFM_KIND,
};
use crate::types::{tran_low_t, TxfmParam, TX_SIZE};
use core::arch::aarch64::*;
use core::mem::MaybeUninit;

// ---------------------------------------------------------------------------
// Header items used by the original translation unit.

// av1/common/enums.h
type TX_TYPE = u8;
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
const TX_TYPES: usize = 16;
const TX_4X4: u8 = 0;
const TX_SIZES_ALL: usize = 19;

// av1/common/av1_txfm.h
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;

// ---------------------------------------------------------------------------

const TXFM_COS_BIT_MAX: i32 = 13;
const COS_BIT_MIN: i32 = 10;

#[inline]
#[target_feature(enable = "neon")]
fn cospi_q13_slice(n: i32) -> &'static [i16; 128] {
    &av1_cospi_arr_q13_data[(n - COS_BIT_MIN) as usize]
}

#[inline]
#[target_feature(enable = "neon")]
fn sinpi_q13_slice(n: i32) -> &'static [i16; 4] {
    &av1_sinpi_arr_q13_data[(n - COS_BIT_MIN) as usize]
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s32_s32_x4_0112_neon(
    w0101_s16: int16x4_t,
    in0: int32x4_t,
    in1: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w0101: int32x4_t = vmovl_s16(w0101_s16);
    let mut o0: int32x4_t = vmulq_lane_s32::<0>(in0, vget_low_s32(w0101));
    o0 = vmlaq_lane_s32::<1>(o0, in1, vget_low_s32(w0101));
    let mut o1: int32x4_t = vmulq_lane_s32::<1>(in0, vget_low_s32(w0101));
    o1 = vmlaq_lane_s32::<0>(o1, in1, vget_high_s32(w0101));
    (
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o0),
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o1),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s32_s32_x4_0332_neon(
    w0101_s16: int16x4_t,
    in0: int32x4_t,
    in1: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w0101: int32x4_t = vmovl_s16(w0101_s16);
    let mut o0: int32x4_t = vmulq_lane_s32::<0>(in0, vget_low_s32(w0101));
    o0 = vmlaq_lane_s32::<1>(o0, in1, vget_high_s32(w0101));
    let mut o1: int32x4_t = vmulq_lane_s32::<1>(in0, vget_high_s32(w0101));
    o1 = vmlaq_lane_s32::<0>(o1, in1, vget_high_s32(w0101));
    (
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o0),
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o1),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s32_s32_x4_1003_neon(
    w0101_s16: int16x4_t,
    in0: int32x4_t,
    in1: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w0101: int32x4_t = vmovl_s16(w0101_s16);
    let mut o0: int32x4_t = vmulq_lane_s32::<1>(in0, vget_low_s32(w0101));
    o0 = vmlaq_lane_s32::<0>(o0, in1, vget_low_s32(w0101));
    let mut o1: int32x4_t = vmulq_lane_s32::<0>(in0, vget_low_s32(w0101));
    o1 = vmlaq_lane_s32::<1>(o1, in1, vget_high_s32(w0101));
    (
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o0),
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o1),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s32_s32_x4_1223_neon(
    w0101_s16: int16x4_t,
    in0: int32x4_t,
    in1: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let w0101: int32x4_t = vmovl_s16(w0101_s16);
    let mut o0: int32x4_t = vmulq_lane_s32::<1>(in0, vget_low_s32(w0101));
    o0 = vmlaq_lane_s32::<0>(o0, in1, vget_high_s32(w0101));
    let mut o1: int32x4_t = vmulq_lane_s32::<0>(in0, vget_high_s32(w0101));
    o1 = vmlaq_lane_s32::<1>(o1, in1, vget_high_s32(w0101));
    (
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o0),
        vrshrq_n_s32::<TXFM_COS_BIT_MAX>(o1),
    )
}

macro_rules! butterfly_s16_s32_x4_neon {
    ($wvec:expr, $lane0:literal, $lane1:literal, $lane2:literal, $lane3:literal, $in0:expr,
     $in1:expr) => {{
        let mut u0: int32x4_t = vmull_lane_s16::<$lane0>($in0, $wvec);
        u0 = vmlal_lane_s16::<$lane1>(u0, $in1, $wvec);
        let mut v0: int32x4_t = vmull_lane_s16::<$lane2>($in0, $wvec);
        v0 = vmlal_lane_s16::<$lane3>(v0, $in1, $wvec);
        (
            vqrshrn_n_s32::<TXFM_COS_BIT_MAX>(u0),
            vqrshrn_n_s32::<TXFM_COS_BIT_MAX>(v0),
        )
    }};
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x4_0112_neon(
    w0101: int16x4_t,
    in0: int16x4_t,
    in1: int16x4_t,
) -> (int16x4_t, int16x4_t) {
    butterfly_s16_s32_x4_neon!(w0101, 0, 1, 1, 2, in0, in1)
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x4_0332_neon(
    w0101: int16x4_t,
    in0: int16x4_t,
    in1: int16x4_t,
) -> (int16x4_t, int16x4_t) {
    butterfly_s16_s32_x4_neon!(w0101, 0, 3, 3, 2, in0, in1)
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x4_1003_neon(
    w0101: int16x4_t,
    in0: int16x4_t,
    in1: int16x4_t,
) -> (int16x4_t, int16x4_t) {
    butterfly_s16_s32_x4_neon!(w0101, 1, 0, 0, 3, in0, in1)
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x4_1223_neon(
    w0101: int16x4_t,
    in0: int16x4_t,
    in1: int16x4_t,
) -> (int16x4_t, int16x4_t) {
    butterfly_s16_s32_x4_neon!(w0101, 1, 2, 2, 3, in0, in1)
}

macro_rules! butterfly_s16_s32_x8_neon {
    ($wvec:expr, $lane0:literal, $lane1:literal, $lane2:literal, $lane3:literal, $in0:expr,
     $in1:expr) => {{
        let mut u0: int32x4_t = vmull_lane_s16::<$lane0>(vget_low_s16($in0), $wvec);
        u0 = vmlal_lane_s16::<$lane1>(u0, vget_low_s16($in1), $wvec);
        let mut u1: int32x4_t = vmull_lane_s16::<$lane0>(vget_high_s16($in0), $wvec);
        u1 = vmlal_lane_s16::<$lane1>(u1, vget_high_s16($in1), $wvec);
        let mut v0: int32x4_t = vmull_lane_s16::<$lane2>(vget_low_s16($in0), $wvec);
        v0 = vmlal_lane_s16::<$lane3>(v0, vget_low_s16($in1), $wvec);
        let mut v1: int32x4_t = vmull_lane_s16::<$lane2>(vget_high_s16($in0), $wvec);
        v1 = vmlal_lane_s16::<$lane3>(v1, vget_high_s16($in1), $wvec);
        let c0: int16x4_t = vrshrn_n_s32::<TXFM_COS_BIT_MAX>(u0);
        let c1: int16x4_t = vrshrn_n_s32::<TXFM_COS_BIT_MAX>(u1);
        let d0: int16x4_t = vrshrn_n_s32::<TXFM_COS_BIT_MAX>(v0);
        let d1: int16x4_t = vrshrn_n_s32::<TXFM_COS_BIT_MAX>(v1);
        (vcombine_s16(c0, c1), vcombine_s16(d0, d1))
    }};
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x8_0112_neon(
    w0101: int16x4_t,
    in0: int16x8_t,
    in1: int16x8_t,
) -> (int16x8_t, int16x8_t) {
    butterfly_s16_s32_x8_neon!(w0101, 0, 1, 1, 2, in0, in1)
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x8_0332_neon(
    w0101: int16x4_t,
    in0: int16x8_t,
    in1: int16x8_t,
) -> (int16x8_t, int16x8_t) {
    butterfly_s16_s32_x8_neon!(w0101, 0, 3, 3, 2, in0, in1)
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x8_1003_neon(
    w0101: int16x4_t,
    in0: int16x8_t,
    in1: int16x8_t,
) -> (int16x8_t, int16x8_t) {
    butterfly_s16_s32_x8_neon!(w0101, 1, 0, 0, 3, in0, in1)
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_s16_s32_x8_1223_neon(
    w0101: int16x4_t,
    in0: int16x8_t,
    in1: int16x8_t,
) -> (int16x8_t, int16x8_t) {
    butterfly_s16_s32_x8_neon!(w0101, 1, 2, 2, 3, in0, in1)
}

#[inline]
#[target_feature(enable = "neon")]
fn flip_buf_4_neon<const N: usize>(in_: &[int16x4_t; N], out: &mut [int16x4_t; N]) {
    for i in 0..N {
        out[N - i - 1] = in_[i];
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn flip_buf_8_neon<const N: usize>(in_: &[int16x8_t; N], out: &mut [int16x8_t; N]) {
    for i in 0..N {
        out[N - i - 1] = in_[i];
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn store_buffer_interleaved_s32_x8<const N: usize, const STRIDE: usize>(
    out: &mut [MaybeUninit<i32>],
    in1: &[int32x4_t; N],
    in2: &[int32x4_t; N],
    col_chunk: usize,
) {
    let (rows, _) = out.as_chunks_mut::<STRIDE>();
    for i in 0..N {
        let (cols, _) = rows[i].as_chunks_mut::<8>();
        let (lo, hi) = cols[col_chunk].split_first_chunk_mut::<4>().unwrap();
        let hi: &mut [MaybeUninit<i32>; 4] = hi.try_into().unwrap();
        store_s32x4(lo, in1[i]);
        store_s32x4(hi, in2[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_s16_x4_strided<const N: usize, const S: usize>(
    in_: &[i16],
    ud_flip: bool,
    out: &mut [int16x4_t; N],
) {
    let (head, tail) = in_.split_at((N - 1) * S);
    let (rows, _) = head.as_chunks::<S>();
    if ud_flip {
        for i in 0..(N - 1) {
            out[N - 1 - i] = load_s16x4(array_ref(&rows[i], 0));
        }
        out[0] = load_s16x4(array_ref(tail, 0));
    } else {
        for i in 0..(N - 1) {
            out[i] = load_s16x4(array_ref(&rows[i], 0));
        }
        out[N - 1] = load_s16x4(array_ref(tail, 0));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_s16_x4<const N: usize>(
    in_: &[i16],
    col_offset: usize,
    stride: usize,
    ud_flip: bool,
    out: &mut [int16x4_t; N],
) {
    let src = &in_[col_offset..];
    if N <= 4 {
        if ud_flip {
            for i in 0..N {
                out[i] = load_s16x4(array_ref(src, (N - 1 - i) * stride));
            }
        } else {
            for i in 0..N {
                out[i] = load_s16x4(array_ref(src, i * stride));
            }
        }
        return;
    }
    match stride {
        4 => load_buffer_s16_x4_strided::<N, 4>(src, ud_flip, out),
        8 => load_buffer_s16_x4_strided::<N, 8>(src, ud_flip, out),
        16 => load_buffer_s16_x4_strided::<N, 16>(src, ud_flip, out),
        32 => load_buffer_s16_x4_strided::<N, 32>(src, ud_flip, out),
        64 => load_buffer_s16_x4_strided::<N, 64>(src, ud_flip, out),
        _ => {
            if ud_flip {
                for i in 0..N {
                    out[i] = load_s16x4(array_ref(src, (N - 1 - i) * stride));
                }
            } else {
                for i in 0..N {
                    out[i] = load_s16x4(array_ref(src, i * stride));
                }
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_s16_x8_strided<const N: usize, const S: usize>(
    in_: &[i16],
    ud_flip: bool,
    out: &mut [int16x8_t; N],
) {
    let (head, tail) = in_.split_at((N - 1) * S);
    let (rows, _) = head.as_chunks::<S>();
    if ud_flip {
        for i in 0..(N - 1) {
            out[N - 1 - i] = load_s16x8(array_ref(&rows[i], 0));
        }
        out[0] = load_s16x8(array_ref(tail, 0));
    } else {
        for i in 0..(N - 1) {
            out[i] = load_s16x8(array_ref(&rows[i], 0));
        }
        out[N - 1] = load_s16x8(array_ref(tail, 0));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_s16_x8<const N: usize>(
    in_: &[i16],
    col_offset: usize,
    stride: usize,
    ud_flip: bool,
    out: &mut [int16x8_t; N],
) {
    let src = &in_[col_offset..];
    match stride {
        8 => load_buffer_s16_x8_strided::<N, 8>(src, ud_flip, out),
        16 => load_buffer_s16_x8_strided::<N, 16>(src, ud_flip, out),
        32 => load_buffer_s16_x8_strided::<N, 32>(src, ud_flip, out),
        64 => load_buffer_s16_x8_strided::<N, 64>(src, ud_flip, out),
        _ => {
            if ud_flip {
                for i in 0..N {
                    out[i] = load_s16x8(array_ref(src, (N - 1 - i) * stride));
                }
            } else {
                for i in 0..N {
                    out[i] = load_s16x8(array_ref(src, i * stride));
                }
            }
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn store_buffer_s16_x4<const N: usize, const STRIDE: usize>(
    in_: &[int16x4_t; N],
    out: &mut [MaybeUninit<i32>],
    col_chunk: usize,
) {
    let (rows, _) = out.as_chunks_mut::<STRIDE>();
    for i in 0..N {
        let (cols, _) = rows[i].as_chunks_mut::<4>();
        store_s32x4(&mut cols[col_chunk], vmovl_s16(in_[i]));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn store_buffer_s16_x8<const N: usize, const STRIDE: usize>(
    in_: &[int16x8_t; N],
    out: &mut [MaybeUninit<i32>],
    col_chunk: usize,
) {
    let (rows, _) = out.as_chunks_mut::<STRIDE>();
    for i in 0..N {
        let (cols, _) = rows[i].as_chunks_mut::<8>();
        store_s16q_to_tran_low_uninit(&mut cols[col_chunk], in_[i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_sqrt2_s16_s16_4x1_neon(a: int16x4_t) -> int16x4_t {
    vqrshrn_n_s32::<NewSqrt2Bits>(vmull_n_s16(a, NewSqrt2 as i16))
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_sqrt2_s16_s16_8x1_neon(a: int16x8_t) -> int16x8_t {
    vcombine_s16(
        round_shift_sqrt2_s16_s16_4x1_neon(vget_low_s16(a)),
        round_shift_sqrt2_s16_s16_4x1_neon(vget_high_s16(a)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_2sqrt2_s16_s16_4x1_neon(a: int16x4_t) -> int16x4_t {
    vqrshrn_n_s32::<NewSqrt2Bits>(vmull_n_s16(a, (2 * NewSqrt2) as i16))
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_2sqrt2_s16_s16_8x1_neon(a: int16x8_t) -> int16x8_t {
    vcombine_s16(
        round_shift_2sqrt2_s16_s16_4x1_neon(vget_low_s16(a)),
        round_shift_2sqrt2_s16_s16_4x1_neon(vget_high_s16(a)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_sqrt2_s16_s32_4x1_neon(a: int16x4_t) -> int32x4_t {
    vrshrq_n_s32::<NewSqrt2Bits>(vmull_n_s16(a, NewSqrt2 as i16))
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_sqrt2_s32_s32_4x1_neon(a: int32x4_t) -> int32x4_t {
    vrshrq_n_s32::<NewSqrt2Bits>(vmulq_n_s32(a, NewSqrt2))
}

macro_rules! ROUND_SHIFT_SQRT_LOOP_HELPER {
    ($name:ident, $type0:ty, $type1:ty, $fn_:ident) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $name<const N: usize>(in_: &[$type0; N], out: &mut [$type1; N]) {
            for i in 0..N {
                out[i] = $fn_(in_[i]);
            }
        }
    };
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_sqrt2_s32_s32_4xn_in_place_neon<const N: usize>(buf: &mut [int32x4_t; N]) {
    for i in 0..N {
        buf[i] = round_shift_sqrt2_s32_s32_4x1_neon(buf[i]);
    }
}

ROUND_SHIFT_SQRT_LOOP_HELPER!(
    round_shift_sqrt2_s16_s16_4xn_neon,
    int16x4_t,
    int16x4_t,
    round_shift_sqrt2_s16_s16_4x1_neon
);
ROUND_SHIFT_SQRT_LOOP_HELPER!(
    round_shift_sqrt2_s16_s16_8xn_neon,
    int16x8_t,
    int16x8_t,
    round_shift_sqrt2_s16_s16_8x1_neon
);
ROUND_SHIFT_SQRT_LOOP_HELPER!(
    round_shift_2sqrt2_s16_s16_4xn_neon,
    int16x4_t,
    int16x4_t,
    round_shift_2sqrt2_s16_s16_4x1_neon
);
ROUND_SHIFT_SQRT_LOOP_HELPER!(
    round_shift_2sqrt2_s16_s16_8xn_neon,
    int16x8_t,
    int16x8_t,
    round_shift_2sqrt2_s16_s16_8x1_neon
);

#[inline]
#[target_feature(enable = "neon")]
fn store_rect_buffer_s16_x4<const N: usize, const STRIDE: usize>(
    in_: &[int16x4_t; N],
    out: &mut [MaybeUninit<i32>],
    col_chunk: usize,
) {
    let (rows, _) = out.as_chunks_mut::<STRIDE>();
    for i in 0..N {
        let (cols, _) = rows[i].as_chunks_mut::<4>();
        store_s32x4(
            &mut cols[col_chunk],
            round_shift_sqrt2_s16_s32_4x1_neon(in_[i]),
        );
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn store_rect_buffer_s16_x8<const N: usize, const STRIDE: usize>(
    in_: &[int16x8_t; N],
    out: &mut [MaybeUninit<i32>],
    col_chunk: usize,
) {
    let (rows, _) = out.as_chunks_mut::<STRIDE>();
    for i in 0..N {
        let (cols, _) = rows[i].as_chunks_mut::<8>();
        let (lo, hi) = cols[col_chunk].split_first_chunk_mut::<4>().unwrap();
        let hi: &mut [MaybeUninit<i32>; 4] = hi.try_into().unwrap();
        store_s32x4(lo, round_shift_sqrt2_s16_s32_4x1_neon(vget_low_s16(in_[i])));
        store_s32x4(hi, round_shift_sqrt2_s16_s32_4x1_neon(vget_high_s16(in_[i])));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn fadst4x4_neon(input: &[int16x4_t; 4], output: &mut [int16x4_t; 4], cos_bit: i32) {
    let mut u: [int32x4_t; 6] = [vdupq_n_s32(0); 6];
    let mut v: [int32x4_t; 6] = [vdupq_n_s32(0); 6];
    let sinpi: int16x4_t = load_s16x4(sinpi_q13_slice(cos_bit));
    let mut u01: int16x4_t = vqadd_s16(input[0], input[1]);
    v[5] = vmull_lane_s16::<2>(input[2], sinpi);
    v[0] = vmull_lane_s16::<1>(input[1], sinpi);
    v[0] = vmlal_lane_s16::<0>(v[0], input[0], sinpi);
    v[1] = vmlal_lane_s16::<3>(v[5], input[3], sinpi);
    v[2] = vmull_lane_s16::<2>(u01, sinpi);
    v[3] = vmull_lane_s16::<3>(input[0], sinpi);
    v[3] = vmlsl_lane_s16::<0>(v[3], input[1], sinpi);
    v[4] = vmlsl_lane_s16::<1>(v[5], input[3], sinpi);
    u[0] = vaddq_s32(v[0], v[1]);
    u[1] = vmlsl_lane_s16::<2>(v[2], input[3], sinpi);
    u[2] = vsubq_s32(v[3], v[4]);
    u[3] = vsubq_s32(u[2], u[0]);
    u[3] = vmlaq_n_s32(u[3], v[5], 3);
    output[0] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[0]);
    output[1] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[1]);
    output[2] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[2]);
    output[3] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[3]);
}

#[inline]
#[target_feature(enable = "neon")]
fn fadst4x8_neon(input: &[int16x4_t; 8], output: &mut [int16x4_t; 8], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    // stage 1-2
    let mut x2: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    let (_o0, _o1) = butterfly_s16_s32_x4_0332_neon(cospi32, input[4], input[3]); x2[2] = _o0; x2[3] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, input[2], input[5]); x2[7] = _o0; x2[6] = _o1;
    // stage 3
    let mut x3: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    x3[0] = vqadd_s16(input[0], x2[2]);
    x3[1] = vqsub_s16(x2[3], input[7]);
    x3[2] = vqsub_s16(input[0], x2[2]);
    x3[3] = vqadd_s16(input[7], x2[3]);
    x3[4] = vqsub_s16(x2[6], input[1]);
    x3[5] = vqadd_s16(input[6], x2[7]);
    x3[6] = vqadd_s16(input[1], x2[6]);
    x3[7] = vqsub_s16(input[6], x2[7]);
    // stage 4
    let mut x4: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x3[4], x3[5]); x4[4] = _o0; x4[5] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x3[7], x3[6]); x4[6] = _o0; x4[7] = _o1;
    // stage 5
    let mut x5: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    x5[0] = vqadd_s16(x3[0], x4[4]);
    x5[1] = vqadd_s16(x3[1], x4[5]);
    x5[2] = vqadd_s16(x3[2], x4[6]);
    x5[3] = vqsub_s16(x4[7], x3[3]);
    x5[4] = vqsub_s16(x3[0], x4[4]);
    x5[5] = vqsub_s16(x3[1], x4[5]);
    x5[6] = vqsub_s16(x3[2], x4[6]);
    x5[7] = vqadd_s16(x3[3], x4[7]);
    // stage 6-7
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi4, x5[0], x5[1]); output[7] = _o0; output[0] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi20, x5[2], x5[3]); output[5] = _o0; output[2] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi28, x5[4], x5[5]); output[3] = _o0; output[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi12, x5[6], x5[7]); output[6] = _o0; output[1] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fadst8x4_neon(input: &[int16x8_t; 4], output: &mut [int16x8_t; 4], cos_bit: i32) {
    let mut u_lo: [int32x4_t; 4] = [vdupq_n_s32(0); 4];
    let mut u_hi: [int32x4_t; 4] = [vdupq_n_s32(0); 4];
    let sinpi: int16x4_t = load_s16x4(sinpi_q13_slice(cos_bit));
    let mut u01: int16x8_t = vqaddq_s16(input[0], input[1]);
    u_lo[0] = vmull_lane_s16::<1>(vget_low_s16(input[1]), sinpi);
    u_hi[0] = vmull_lane_s16::<1>(vget_high_s16(input[1]), sinpi);
    u_lo[0] = vmlal_lane_s16::<0>(u_lo[0], vget_low_s16(input[0]), sinpi);
    u_hi[0] = vmlal_lane_s16::<0>(u_hi[0], vget_high_s16(input[0]), sinpi);
    u_lo[0] = vmlal_lane_s16::<3>(u_lo[0], vget_low_s16(input[3]), sinpi);
    u_hi[0] = vmlal_lane_s16::<3>(u_hi[0], vget_high_s16(input[3]), sinpi);
    u_lo[0] = vmlal_lane_s16::<2>(u_lo[0], vget_low_s16(input[2]), sinpi);
    u_hi[0] = vmlal_lane_s16::<2>(u_hi[0], vget_high_s16(input[2]), sinpi);
    u_lo[1] = vmull_lane_s16::<2>(vget_low_s16(u01), sinpi);
    u_hi[1] = vmull_lane_s16::<2>(vget_high_s16(u01), sinpi);
    u_lo[2] = vmull_lane_s16::<3>(vget_low_s16(input[0]), sinpi);
    u_hi[2] = vmull_lane_s16::<3>(vget_high_s16(input[0]), sinpi);
    u_lo[2] = vmlsl_lane_s16::<0>(u_lo[2], vget_low_s16(input[1]), sinpi);
    u_hi[2] = vmlsl_lane_s16::<0>(u_hi[2], vget_high_s16(input[1]), sinpi);
    u_lo[2] = vmlal_lane_s16::<1>(u_lo[2], vget_low_s16(input[3]), sinpi);
    u_hi[2] = vmlal_lane_s16::<1>(u_hi[2], vget_high_s16(input[3]), sinpi);
    u_lo[2] = vmlsl_lane_s16::<2>(u_lo[2], vget_low_s16(input[2]), sinpi);
    u_hi[2] = vmlsl_lane_s16::<2>(u_hi[2], vget_high_s16(input[2]), sinpi);
    u_lo[1] = vmlsl_lane_s16::<2>(u_lo[1], vget_low_s16(input[3]), sinpi);
    u_hi[1] = vmlsl_lane_s16::<2>(u_hi[1], vget_high_s16(input[3]), sinpi);
    u_lo[3] = vsubq_s32(u_lo[2], u_lo[0]);
    u_hi[3] = vsubq_s32(u_hi[2], u_hi[0]);
    let mut sinpix3: int16x4_t = vmul_n_s16(sinpi, 3);
    u_lo[3] = vmlal_lane_s16::<2>(u_lo[3], vget_low_s16(input[2]), sinpix3);
    u_hi[3] = vmlal_lane_s16::<2>(u_hi[3], vget_high_s16(input[2]), sinpix3);
    output[0] = vcombine_s16(vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_lo[0]), vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_hi[0]));
    output[1] = vcombine_s16(vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_lo[1]), vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_hi[1]));
    output[2] = vcombine_s16(vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_lo[2]), vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_hi[2]));
    output[3] = vcombine_s16(vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_lo[3]), vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u_hi[3]));
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct4x4_neon(input: &[int16x4_t; 4], output: &mut [int16x4_t; 4], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi16: int16x4_t = load_s16x4(array_ref(cospi, 4));
    let mut in12a: int16x4_t = vadd_s16(input[1], input[2]);
    let mut in12s: int16x4_t = vsub_s16(input[1], input[2]);
    let mut in03a: int16x4_t = vadd_s16(input[0], input[3]);
    let mut in03s: int16x4_t = vsub_s16(input[0], input[3]);
    let mut u0ad1: int32x4_t = vmull_n_s16(in12a, cospi[0]);
    let mut u0ad2: int32x4_t = vmull_n_s16(in03a, cospi[0]);
    let mut u: [int32x4_t; 4] = [vdupq_n_s32(0); 4];
    u[0] = vaddq_s32(u0ad1, u0ad2);
    u[1] = vsubq_s32(u0ad2, u0ad1);
    u[2] = vmull_lane_s16::<1>(in12s, cospi16);
    u[2] = vmlal_lane_s16::<0>(u[2], in03s, cospi16);
    u[3] = vmull_lane_s16::<1>(in03s, cospi16);
    u[3] = vmlsl_lane_s16::<0>(u[3], in12s, cospi16);
    output[0] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[0]);
    output[1] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[2]);
    output[2] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[1]);
    output[3] = vrshrn_n_s32::<{ TXFM_COS_BIT_MAX }>(u[3]);
}

// Butterfly pre-processing:
// e.g. n=4:
//   out[0] = in[0] + in[3]
//   out[1] = in[1] + in[2]
//   out[2] = in[1] - in[2]
//   out[3] = in[0] - in[3]
#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_pre_s16_x4<const N: usize>(input: &[int16x4_t; N], output: &mut [int16x4_t; N]) {
    for i in 0..(N / 2) {
        output[i] = vqadd_s16(input[i], input[N - i - 1]);
    }
    for i in 0..(N / 2) {
        output[N / 2 + i] = vqsub_s16(input[N / 2 - i - 1], input[N / 2 + i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_pre_s16_x8<const N: usize>(input: &[int16x8_t; N], output: &mut [int16x8_t; N]) {
    for i in 0..(N / 2) {
        output[i] = vqaddq_s16(input[i], input[N - i - 1]);
    }
    for i in 0..(N / 2) {
        output[N / 2 + i] = vqsubq_s16(input[N / 2 - i - 1], input[N / 2 + i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_pre_s32_x4<const N: usize>(input: &[int32x4_t; N], output: &mut [int32x4_t; N]) {
    for i in 0..(N / 2) {
        output[i] = vqaddq_s32(input[i], input[N - i - 1]);
    }
    for i in 0..(N / 2) {
        output[N / 2 + i] = vqsubq_s32(input[N / 2 - i - 1], input[N / 2 + i]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_post_s16_x4<const N: usize>(
    in0: &[int16x4_t; N],
    in1: &[int16x4_t; N],
    output: &mut [int16x4_t; N],
) {
    for i in 0..(N / 4) {
        output[i] = vqadd_s16(in0[i], in1[N / 2 - i - 1]);
    }
    for i in 0..(N / 4) {
        output[N / 4 + i] = vqsub_s16(in0[N / 4 - i - 1], in1[N / 4 + i]);
    }
    for i in 0..(N / 4) {
        output[N / 2 + i] = vqsub_s16(in0[N - i - 1], in1[N / 2 + i]);
    }
    for i in 0..(N / 4) {
        output[(3 * N) / 4 + i] = vqadd_s16(in0[(3 * N) / 4 + i], in1[(3 * N) / 4 - i - 1]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_post_s16_x8<const N: usize>(
    in0: &[int16x8_t; N],
    in1: &[int16x8_t; N],
    output: &mut [int16x8_t; N],
) {
    for i in 0..(N / 4) {
        output[i] = vqaddq_s16(in0[i], in1[N / 2 - i - 1]);
    }
    for i in 0..(N / 4) {
        output[N / 4 + i] = vqsubq_s16(in0[N / 4 - i - 1], in1[N / 4 + i]);
    }
    for i in 0..(N / 4) {
        output[N / 2 + i] = vqsubq_s16(in0[N - i - 1], in1[N / 2 + i]);
    }
    for i in 0..(N / 4) {
        output[(3 * N) / 4 + i] = vqaddq_s16(in0[(3 * N) / 4 + i], in1[(3 * N) / 4 - i - 1]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn butterfly_dct_post_s32_x4<const N: usize>(
    in0: &[int32x4_t; N],
    in1: &[int32x4_t; N],
    output: &mut [int32x4_t; N],
) {
    for i in 0..(N / 4) {
        output[i] = vqaddq_s32(in0[i], in1[N / 2 - i - 1]);
    }
    for i in 0..(N / 4) {
        output[N / 4 + i] = vqsubq_s32(in0[N / 4 - i - 1], in1[N / 4 + i]);
    }
    for i in 0..(N / 4) {
        output[N / 2 + i] = vqsubq_s32(in0[N - i - 1], in1[N / 2 + i]);
    }
    for i in 0..(N / 4) {
        output[(3 * N) / 4 + i] = vqaddq_s32(in0[(3 * N) / 4 + i], in1[(3 * N) / 4 - i - 1]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct8x4_neon(input: &[int16x8_t; 4], output: &mut [int16x8_t; 4], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    // stage 1
    let mut x1: [int16x8_t; 4] = [vdupq_n_s16(0); 4];
    butterfly_dct_pre_s16_x8::<4>(array_ref(input, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int16x8_t; 4] = [vdupq_n_s16(0); 4];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[0], x1[1]); x2[0] = _o0; x2[1] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x1[3], x1[2]); x2[2] = _o0; x2[3] = _o1;
    // stage 3
    output[0] = x2[0];
    output[1] = x2[2];
    output[2] = x2[1];
    output[3] = x2[3];
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct4x8_neon(input: &[int16x4_t; 8], output: &mut [int16x4_t; 8], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    // stage 1
    let mut x1: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    butterfly_dct_pre_s16_x4::<8>(array_ref(input, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    butterfly_dct_pre_s16_x4::<4>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, x1[6], x1[5]); x2[6] = _o0; x2[5] = _o1;
    // stage 3
    let mut x3: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, x2[0], x2[1]); output[0] = _o0; output[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x2[3], x2[2]); output[2] = _o0; output[6] = _o1;
    butterfly_dct_post_s16_x4::<4>(array_ref(&x1, 4), array_ref(&x2, 4), array_mut(&mut x3, 4));
    // stage 4-5
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi8, x3[7], x3[4]); output[1] = _o0; output[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi24, x3[6], x3[5]); output[5] = _o0; output[3] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct8x8_neon(input: &[int16x8_t; 8], output: &mut [int16x8_t; 8], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    // stage 1
    let mut x1: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    butterfly_dct_pre_s16_x8::<8>(array_ref(input, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    butterfly_dct_pre_s16_x8::<4>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[6], x1[5]); x2[6] = _o0; x2[5] = _o1;
    // stage 3
    let mut x3: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[0], x2[1]); output[0] = _o0; output[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x2[3], x2[2]); output[2] = _o0; output[6] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x1, 4), array_ref(&x2, 4), array_mut(&mut x3, 4));
    // stage 4-5
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x3[7], x3[4]); output[1] = _o0; output[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x3[6], x3[5]); output[5] = _o0; output[3] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct4x16_neon(input: &[int16x4_t; 16], output: &mut [int16x4_t; 16], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    // stage 1
    let mut x1: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    butterfly_dct_pre_s16_x4::<16>(array_ref(input, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    butterfly_dct_pre_s16_x4::<8>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, x1[13], x1[10]); x2[13] = _o0; x2[10] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, x1[12], x1[11]); x2[12] = _o0; x2[11] = _o1;
    // stage 3
    let mut x3: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    butterfly_dct_pre_s16_x4::<4>(array_ref(&x2, 0), array_mut(&mut x3, 0));
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, x2[6], x2[5]); x3[6] = _o0; x3[5] = _o1;
    butterfly_dct_post_s16_x4::<8>(array_ref(&x1, 8), array_ref(&x2, 8), array_mut(&mut x3, 8));
    // stage 4
    let mut x4: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, x3[0], x3[1]); output[0] = _o0; output[8] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x3[3], x3[2]); output[4] = _o0; output[12] = _o1;
    butterfly_dct_post_s16_x4::<4>(array_ref(&x2, 4), array_ref(&x3, 4), array_mut(&mut x4, 4));
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x3[14], x3[9]); x4[14] = _o0; x4[9] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1223_neon(cospi16, x3[13], x3[10]); x4[13] = _o0; x4[10] = _o1;
    // stage 5
    let mut x5: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi8, x4[7], x4[4]); output[2] = _o0; output[14] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi24, x4[6], x4[5]); output[10] = _o0; output[6] = _o1;
    butterfly_dct_post_s16_x4::<4>(array_ref(&x3, 8), array_ref(&x4, 8), array_mut(&mut x5, 8));
    butterfly_dct_post_s16_x4::<4>(array_ref(&x3, 12), array_ref(&x4, 12), array_mut(&mut x5, 12));
    // stage 6-7
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi4, x5[15], x5[8]); output[1] = _o0; output[15] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi28, x5[14], x5[9]); output[9] = _o0; output[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi20, x5[13], x5[10]); output[5] = _o0; output[11] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi12, x5[12], x5[11]); output[13] = _o0; output[3] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct8x16_neon(input: &[int16x8_t; 16], output: &mut [int16x8_t; 16], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    // stage 1
    let mut x1: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    butterfly_dct_pre_s16_x8::<16>(array_ref(input, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    butterfly_dct_pre_s16_x8::<8>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[13], x1[10]); x2[13] = _o0; x2[10] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[12], x1[11]); x2[12] = _o0; x2[11] = _o1;
    // stage 3
    let mut x3: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    butterfly_dct_pre_s16_x8::<4>(array_ref(&x2, 0), array_mut(&mut x3, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[6], x2[5]); x3[6] = _o0; x3[5] = _o1;
    butterfly_dct_post_s16_x8::<8>(array_ref(&x1, 8), array_ref(&x2, 8), array_mut(&mut x3, 8));
    // stage 4
    let mut x4: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x3[0], x3[1]); output[0] = _o0; output[8] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[3], x3[2]); output[4] = _o0; output[12] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x2, 4), array_ref(&x3, 4), array_mut(&mut x4, 4));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[14], x3[9]); x4[14] = _o0; x4[9] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x3[13], x3[10]); x4[13] = _o0; x4[10] = _o1;
    // stage 5
    let mut x5: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x4[7], x4[4]); output[2] = _o0; output[14] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x4[6], x4[5]); output[10] = _o0; output[6] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x3, 8), array_ref(&x4, 8), array_mut(&mut x5, 8));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x3, 12), array_ref(&x4, 12), array_mut(&mut x5, 12));
    // stage 6-7
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi4, x5[15], x5[8]); output[1] = _o0; output[15] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi28, x5[14], x5[9]); output[9] = _o0; output[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi20, x5[13], x5[10]); output[5] = _o0; output[11] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi12, x5[12], x5[11]); output[13] = _o0; output[3] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct8x32_neon(input: &[int16x8_t; 32], output: &mut [int16x8_t; 32], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi2_6: int16x8_t = load_s16x8_u64(array_ref(cospi, 32));
    let mut cospi10_14: int16x8_t = load_s16x8_u64(array_ref(cospi, 40));
    let mut cospi18_22: int16x8_t = load_s16x8_u64(array_ref(cospi, 48));
    let mut cospi26_30: int16x8_t = load_s16x8_u64(array_ref(cospi, 56));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    let mut cospi2: int16x4_t = vget_low_s16(cospi2_6);
    let mut cospi6: int16x4_t = vget_high_s16(cospi2_6);
    let mut cospi10: int16x4_t = vget_low_s16(cospi10_14);
    let mut cospi14: int16x4_t = vget_high_s16(cospi10_14);
    let mut cospi18: int16x4_t = vget_low_s16(cospi18_22);
    let mut cospi22: int16x4_t = vget_high_s16(cospi18_22);
    let mut cospi26: int16x4_t = vget_low_s16(cospi26_30);
    let mut cospi30: int16x4_t = vget_high_s16(cospi26_30);
    // stage 1
    let mut x1: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    butterfly_dct_pre_s16_x8::<32>(array_ref(input, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    butterfly_dct_pre_s16_x8::<16>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[27], x1[20]); x2[27] = _o0; x2[20] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[26], x1[21]); x2[26] = _o0; x2[21] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[25], x1[22]); x2[25] = _o0; x2[22] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[24], x1[23]); x2[24] = _o0; x2[23] = _o1;
    // stage 3
    let mut x3: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    butterfly_dct_pre_s16_x8::<8>(array_ref(&x2, 0), array_mut(&mut x3, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[13], x2[10]); x3[13] = _o0; x3[10] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[12], x2[11]); x3[12] = _o0; x3[11] = _o1;
    butterfly_dct_post_s16_x8::<16>(array_ref(&x1, 16), array_ref(&x2, 16), array_mut(&mut x3, 16));
    // stage 4
    let mut x4: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    butterfly_dct_pre_s16_x8::<4>(array_ref(&x3, 0), array_mut(&mut x4, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x3[6], x3[5]); x4[6] = _o0; x4[5] = _o1;
    butterfly_dct_post_s16_x8::<8>(array_ref(&x2, 8), array_ref(&x3, 8), array_mut(&mut x4, 8));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[29], x3[18]); x4[29] = _o0; x4[18] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[28], x3[19]); x4[28] = _o0; x4[19] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x3[27], x3[20]); x4[27] = _o0; x4[20] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x3[26], x3[21]); x4[26] = _o0; x4[21] = _o1;
    // stage 5
    let mut x5: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x4[0], x4[1]); output[0] = _o0; output[16] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x4[3], x4[2]); output[8] = _o0; output[24] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x3, 4), array_ref(&x4, 4), array_mut(&mut x5, 4));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x4[14], x4[9]); x5[14] = _o0; x5[9] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x4[13], x4[10]); x5[13] = _o0; x5[10] = _o1;
    butterfly_dct_post_s16_x8::<8>(array_ref(&x3, 16), array_ref(&x4, 16), array_mut(&mut x5, 16));
    butterfly_dct_post_s16_x8::<8>(array_ref(&x3, 24), array_ref(&x4, 24), array_mut(&mut x5, 24));
    // stage 6
    let mut x6: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x5[7], x5[4]); output[4] = _o0; output[28] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x5[6], x5[5]); output[20] = _o0; output[12] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x4, 8), array_ref(&x5, 8), array_mut(&mut x6, 8));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x4, 12), array_ref(&x5, 12), array_mut(&mut x6, 12));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x5[30], x5[17]); x6[30] = _o0; x6[17] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi8, x5[29], x5[18]); x6[29] = _o0; x6[18] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x5[26], x5[21]); x6[26] = _o0; x6[21] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi24, x5[25], x5[22]); x6[25] = _o0; x6[22] = _o1;
    // stage 7
    let mut x7: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi4, x6[15], x6[8]); output[2] = _o0; output[30] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi28, x6[14], x6[9]); output[18] = _o0; output[14] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi20, x6[13], x6[10]); output[10] = _o0; output[22] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi12, x6[12], x6[11]); output[26] = _o0; output[6] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x5, 16), array_ref(&x6, 16), array_mut(&mut x7, 16));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x5, 20), array_ref(&x6, 20), array_mut(&mut x7, 20));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x5, 24), array_ref(&x6, 24), array_mut(&mut x7, 24));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x5, 28), array_ref(&x6, 28), array_mut(&mut x7, 28));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi2, x7[31], x7[16]); output[1] = _o0; output[31] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi30, x7[30], x7[17]); output[17] = _o0; output[15] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi18, x7[29], x7[18]); output[9] = _o0; output[23] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi14, x7[28], x7[19]); output[25] = _o0; output[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi10, x7[27], x7[20]); output[5] = _o0; output[27] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi22, x7[26], x7[21]); output[21] = _o0; output[11] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi26, x7[25], x7[22]); output[13] = _o0; output[19] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi6, x7[24], x7[23]); output[29] = _o0; output[3] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fdct8x64_neon(buf: &mut [int16x8_t; 64], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi2_6: int16x8_t = load_s16x8_u64(array_ref(cospi, 32));
    let mut cospi10_14: int16x8_t = load_s16x8_u64(array_ref(cospi, 40));
    let mut cospi18_22: int16x8_t = load_s16x8_u64(array_ref(cospi, 48));
    let mut cospi26_30: int16x8_t = load_s16x8_u64(array_ref(cospi, 56));
    let mut cospi1_3: int16x8_t = load_s16x8_u64(array_ref(cospi, 64));
    let mut cospi5_7: int16x8_t = load_s16x8_u64(array_ref(cospi, 72));
    let mut cospi9_11: int16x8_t = load_s16x8_u64(array_ref(cospi, 80));
    let mut cospi13_15: int16x8_t = load_s16x8_u64(array_ref(cospi, 88));
    let mut cospi17_19: int16x8_t = load_s16x8_u64(array_ref(cospi, 96));
    let mut cospi21_23: int16x8_t = load_s16x8_u64(array_ref(cospi, 104));
    let mut cospi25_27: int16x8_t = load_s16x8_u64(array_ref(cospi, 112));
    let mut cospi29_31: int16x8_t = load_s16x8_u64(array_ref(cospi, 120));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    let mut cospi2: int16x4_t = vget_low_s16(cospi2_6);
    let mut cospi6: int16x4_t = vget_high_s16(cospi2_6);
    let mut cospi10: int16x4_t = vget_low_s16(cospi10_14);
    let mut cospi14: int16x4_t = vget_high_s16(cospi10_14);
    let mut cospi18: int16x4_t = vget_low_s16(cospi18_22);
    let mut cospi22: int16x4_t = vget_high_s16(cospi18_22);
    let mut cospi26: int16x4_t = vget_low_s16(cospi26_30);
    let mut cospi30: int16x4_t = vget_high_s16(cospi26_30);
    let mut cospi1: int16x4_t = vget_low_s16(cospi1_3);
    let mut cospi3: int16x4_t = vget_high_s16(cospi1_3);
    let mut cospi5: int16x4_t = vget_low_s16(cospi5_7);
    let mut cospi7: int16x4_t = vget_high_s16(cospi5_7);
    let mut cospi9: int16x4_t = vget_low_s16(cospi9_11);
    let mut cospi11: int16x4_t = vget_high_s16(cospi9_11);
    let mut cospi13: int16x4_t = vget_low_s16(cospi13_15);
    let mut cospi15: int16x4_t = vget_high_s16(cospi13_15);
    let mut cospi17: int16x4_t = vget_low_s16(cospi17_19);
    let mut cospi19: int16x4_t = vget_high_s16(cospi17_19);
    let mut cospi21: int16x4_t = vget_low_s16(cospi21_23);
    let mut cospi23: int16x4_t = vget_high_s16(cospi21_23);
    let mut cospi25: int16x4_t = vget_low_s16(cospi25_27);
    let mut cospi27: int16x4_t = vget_high_s16(cospi25_27);
    let mut cospi29: int16x4_t = vget_low_s16(cospi29_31);
    let mut cospi31: int16x4_t = vget_high_s16(cospi29_31);
    // stage 1
    let mut x1: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    butterfly_dct_pre_s16_x8::<64>(array_ref(buf, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    butterfly_dct_pre_s16_x8::<32>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[55], x1[40]); x2[55] = _o0; x2[40] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[54], x1[41]); x2[54] = _o0; x2[41] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[53], x1[42]); x2[53] = _o0; x2[42] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[52], x1[43]); x2[52] = _o0; x2[43] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[51], x1[44]); x2[51] = _o0; x2[44] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[50], x1[45]); x2[50] = _o0; x2[45] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[49], x1[46]); x2[49] = _o0; x2[46] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x1[48], x1[47]); x2[48] = _o0; x2[47] = _o1;
    // stage 3
    let mut x3: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    butterfly_dct_pre_s16_x8::<16>(array_ref(&x2, 0), array_mut(&mut x3, 0));
    x3[16] = x2[16];
    x3[17] = x2[17];
    x3[18] = x2[18];
    x3[19] = x2[19];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[27], x2[20]); x3[27] = _o0; x3[20] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[26], x2[21]); x3[26] = _o0; x3[21] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[25], x2[22]); x3[25] = _o0; x3[22] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x2[24], x2[23]); x3[24] = _o0; x3[23] = _o1;
    x3[28] = x2[28];
    x3[29] = x2[29];
    x3[30] = x2[30];
    x3[31] = x2[31];
    butterfly_dct_post_s16_x8::<32>(array_ref(&x1, 32), array_ref(&x2, 32), array_mut(&mut x3, 32));
    // stage 4
    let mut x4: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    butterfly_dct_pre_s16_x8::<8>(array_ref(&x3, 0), array_mut(&mut x4, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x3[13], x3[10]); x4[13] = _o0; x4[10] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x3[12], x3[11]); x4[12] = _o0; x4[11] = _o1;
    butterfly_dct_post_s16_x8::<16>(array_ref(&x3, 16), array_ref(&x3, 16), array_mut(&mut x4, 16));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[59], x3[36]); x4[59] = _o0; x4[36] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[58], x3[37]); x4[58] = _o0; x4[37] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[57], x3[38]); x4[57] = _o0; x4[38] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[56], x3[39]); x4[56] = _o0; x4[39] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x3[55], x3[40]); x4[55] = _o0; x4[40] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x3[54], x3[41]); x4[54] = _o0; x4[41] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x3[53], x3[42]); x4[53] = _o0; x4[42] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x3[52], x3[43]); x4[52] = _o0; x4[43] = _o1;
    // stage 5
    let mut x5: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    butterfly_dct_pre_s16_x8::<4>(array_ref(&x4, 0), array_mut(&mut x5, 0));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x4[6], x4[5]); x5[6] = _o0; x5[5] = _o1;
    butterfly_dct_post_s16_x8::<8>(array_ref(&x3, 8), array_ref(&x4, 8), array_mut(&mut x5, 8));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x4[29], x4[18]); x5[29] = _o0; x5[18] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x4[28], x4[19]); x5[28] = _o0; x5[19] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x4[27], x4[20]); x5[27] = _o0; x5[20] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x4[26], x4[21]); x5[26] = _o0; x5[21] = _o1;
    butterfly_dct_post_s16_x8::<16>(array_ref(&x3, 32), array_ref(&x4, 32), array_mut(&mut x5, 32));
    butterfly_dct_post_s16_x8::<16>(array_ref(&x3, 48), array_ref(&x4, 48), array_mut(&mut x5, 48));
    // stage 6
    let mut x6: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, x5[1], x5[0]); x6[0] = _o0; x6[1] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x5[3], x5[2]); x6[2] = _o0; x6[3] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x4, 4), array_ref(&x5, 4), array_mut(&mut x6, 4));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x5[14], x5[9]); x6[14] = _o0; x6[9] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi16, x5[13], x5[10]); x6[13] = _o0; x6[10] = _o1;
    butterfly_dct_post_s16_x8::<8>(array_ref(&x4, 16), array_ref(&x5, 16), array_mut(&mut x6, 16));
    butterfly_dct_post_s16_x8::<8>(array_ref(&x4, 24), array_ref(&x5, 24), array_mut(&mut x6, 24));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x5[61], x5[34]); x6[61] = _o0; x6[34] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x5[60], x5[35]); x6[60] = _o0; x6[35] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi8, x5[59], x5[36]); x6[59] = _o0; x6[36] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi8, x5[58], x5[37]); x6[58] = _o0; x6[37] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x5[53], x5[42]); x6[53] = _o0; x6[42] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x5[52], x5[43]); x6[52] = _o0; x6[43] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi24, x5[51], x5[44]); x6[51] = _o0; x6[44] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi24, x5[50], x5[45]); x6[50] = _o0; x6[45] = _o1;
    // stage 7
    let mut x7: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x6[7], x6[4]); x7[4] = _o0; x7[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x6[6], x6[5]); x7[5] = _o0; x7[6] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x5, 8), array_ref(&x6, 8), array_mut(&mut x7, 8));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x5, 12), array_ref(&x6, 12), array_mut(&mut x7, 12));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x6[30], x6[17]); x7[30] = _o0; x7[17] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi8, x6[29], x6[18]); x7[29] = _o0; x7[18] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x6[26], x6[21]); x7[26] = _o0; x7[21] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi24, x6[25], x6[22]); x7[25] = _o0; x7[22] = _o1;
    butterfly_dct_post_s16_x8::<8>(array_ref(&x5, 32), array_ref(&x6, 32), array_mut(&mut x7, 32));
    butterfly_dct_post_s16_x8::<8>(array_ref(&x5, 40), array_ref(&x6, 40), array_mut(&mut x7, 40));
    butterfly_dct_post_s16_x8::<8>(array_ref(&x5, 48), array_ref(&x6, 48), array_mut(&mut x7, 48));
    butterfly_dct_post_s16_x8::<8>(array_ref(&x5, 56), array_ref(&x6, 56), array_mut(&mut x7, 56));
    // stage 8
    let mut x8: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi4, x7[15], x7[8]); x8[8] = _o0; x8[15] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi28, x7[14], x7[9]); x8[9] = _o0; x8[14] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi20, x7[13], x7[10]); x8[10] = _o0; x8[13] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi12, x7[12], x7[11]); x8[11] = _o0; x8[12] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x6, 16), array_ref(&x7, 16), array_mut(&mut x8, 16));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x6, 20), array_ref(&x7, 20), array_mut(&mut x8, 20));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x6, 24), array_ref(&x7, 24), array_mut(&mut x8, 24));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x6, 28), array_ref(&x7, 28), array_mut(&mut x8, 28));
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi4, x7[62], x7[33]); x8[62] = _o0; x8[33] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi4, x7[61], x7[34]); x8[61] = _o0; x8[34] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi28, x7[58], x7[37]); x8[58] = _o0; x8[37] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi28, x7[57], x7[38]); x8[57] = _o0; x8[38] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi20, x7[54], x7[41]); x8[54] = _o0; x8[41] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1223_neon(cospi20, x7[53], x7[42]); x8[53] = _o0; x8[42] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi12, x7[50], x7[45]); x8[50] = _o0; x8[45] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi12, x7[49], x7[46]); x8[49] = _o0; x8[46] = _o1;
    // stage 9
    let mut x9: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi2, x8[31], x8[16]); x9[16] = _o0; x9[31] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi30, x8[30], x8[17]); x9[17] = _o0; x9[30] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi18, x8[29], x8[18]); x9[18] = _o0; x9[29] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi14, x8[28], x8[19]); x9[19] = _o0; x9[28] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi10, x8[27], x8[20]); x9[20] = _o0; x9[27] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi22, x8[26], x8[21]); x9[21] = _o0; x9[26] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi26, x8[25], x8[22]); x9[22] = _o0; x9[25] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi6, x8[24], x8[23]); x9[23] = _o0; x9[24] = _o1;
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 32), array_ref(&x8, 32), array_mut(&mut x9, 32));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 36), array_ref(&x8, 36), array_mut(&mut x9, 36));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 40), array_ref(&x8, 40), array_mut(&mut x9, 40));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 44), array_ref(&x8, 44), array_mut(&mut x9, 44));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 48), array_ref(&x8, 48), array_mut(&mut x9, 48));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 52), array_ref(&x8, 52), array_mut(&mut x9, 52));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 56), array_ref(&x8, 56), array_mut(&mut x9, 56));
    butterfly_dct_post_s16_x8::<4>(array_ref(&x7, 60), array_ref(&x8, 60), array_mut(&mut x9, 60));
    // stage 10
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi1, x9[63], x9[32]); buf[1] = _o0; buf[63] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi31, x9[62], x9[33]); buf[33] = _o0; buf[31] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi17, x9[61], x9[34]); buf[17] = _o0; buf[47] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi15, x9[60], x9[35]); buf[49] = _o0; buf[15] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi9, x9[59], x9[36]); buf[9] = _o0; buf[55] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi23, x9[58], x9[37]); buf[41] = _o0; buf[23] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi25, x9[57], x9[38]); buf[25] = _o0; buf[39] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi7, x9[56], x9[39]); buf[57] = _o0; buf[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi5, x9[55], x9[40]); buf[5] = _o0; buf[59] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi27, x9[54], x9[41]); buf[37] = _o0; buf[27] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi21, x9[53], x9[42]); buf[21] = _o0; buf[43] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi11, x9[52], x9[43]); buf[53] = _o0; buf[11] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi13, x9[51], x9[44]); buf[13] = _o0; buf[51] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi19, x9[50], x9[45]); buf[45] = _o0; buf[19] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi29, x9[49], x9[46]); buf[29] = _o0; buf[35] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi3, x9[48], x9[47]); buf[61] = _o0; buf[3] = _o1;
    // stage 11
    buf[0] = x6[0];
    buf[2] = x9[16];
    buf[4] = x8[8];
    buf[6] = x9[24];
    buf[8] = x7[4];
    buf[10] = x9[20];
    buf[12] = x8[12];
    buf[14] = x9[28];
    buf[16] = x6[2];
    buf[18] = x9[18];
    buf[20] = x8[10];
    buf[22] = x9[26];
    buf[24] = x7[6];
    buf[26] = x9[22];
    buf[28] = x8[14];
    buf[30] = x9[30];
    buf[32] = x6[1];
    buf[34] = x9[17];
    buf[36] = x8[9];
    buf[38] = x9[25];
    buf[40] = x7[5];
    buf[42] = x9[21];
    buf[44] = x8[13];
    buf[46] = x9[29];
    buf[48] = x6[3];
    buf[52] = x8[11];
    buf[54] = x9[27];
    buf[56] = x7[7];
    buf[58] = x9[23];
    buf[60] = x8[15];
    buf[62] = x9[31];
}

#[inline]
#[target_feature(enable = "neon")]
fn fadst8x8_neon(input: &[int16x8_t; 8], output: &mut [int16x8_t; 8], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    // stage 2
    let mut x2: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi32, input[4], input[3]); x2[2] = _o0; x2[3] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, input[2], input[5]); x2[7] = _o0; x2[6] = _o1;
    // stage 3
    let mut x3: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    x3[0] = vqaddq_s16(input[0], x2[2]);
    x3[1] = vqsubq_s16(x2[3], input[7]);
    x3[2] = vqsubq_s16(input[0], x2[2]);
    x3[3] = vqaddq_s16(input[7], x2[3]);
    x3[4] = vqsubq_s16(x2[6], input[1]);
    x3[5] = vqaddq_s16(input[6], x2[7]);
    x3[6] = vqaddq_s16(input[1], x2[6]);
    x3[7] = vqsubq_s16(input[6], x2[7]);
    // stage 4
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[4], x3[5]); x3[4] = _o0; x3[5] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[7], x3[6]); x3[6] = _o0; x3[7] = _o1;
    // stage 5
    let mut x5: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    x5[0] = vqaddq_s16(x3[0], x3[4]);
    x5[1] = vqaddq_s16(x3[1], x3[5]);
    x5[2] = vqaddq_s16(x3[2], x3[6]);
    x5[3] = vqsubq_s16(x3[7], x3[3]);
    x5[4] = vqsubq_s16(x3[0], x3[4]);
    x5[5] = vqsubq_s16(x3[1], x3[5]);
    x5[6] = vqsubq_s16(x3[2], x3[6]);
    x5[7] = vqaddq_s16(x3[3], x3[7]);
    // stage 6
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi4, x5[0], x5[1]); output[7] = _o0; output[0] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi20, x5[2], x5[3]); output[5] = _o0; output[2] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi28, x5[4], x5[5]); output[3] = _o0; output[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi12, x5[6], x5[7]); output[6] = _o0; output[1] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fadst4x16_neon(input: &[int16x4_t; 16], output: &mut [int16x4_t; 16], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi2_6: int16x8_t = load_s16x8_u64(array_ref(cospi, 32));
    let mut cospi10_14: int16x8_t = load_s16x8_u64(array_ref(cospi, 40));
    let mut cospi18_22: int16x8_t = load_s16x8_u64(array_ref(cospi, 48));
    let mut cospi26_30: int16x8_t = load_s16x8_u64(array_ref(cospi, 56));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi2: int16x4_t = vget_low_s16(cospi2_6);
    let mut cospi6: int16x4_t = vget_high_s16(cospi2_6);
    let mut cospi10: int16x4_t = vget_low_s16(cospi10_14);
    let mut cospi14: int16x4_t = vget_high_s16(cospi10_14);
    let mut cospi18: int16x4_t = vget_low_s16(cospi18_22);
    let mut cospi22: int16x4_t = vget_high_s16(cospi18_22);
    let mut cospi26: int16x4_t = vget_low_s16(cospi26_30);
    let mut cospi30: int16x4_t = vget_high_s16(cospi26_30);
    // stage 2
    let mut x2: [int16x4_t; 8] = [vdup_n_s16(0); 8];
    let (_o0, _o1) = butterfly_s16_s32_x4_0332_neon(cospi32, input[8], input[7]); x2[0] = _o0; x2[1] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, input[4], input[11]); x2[3] = _o0; x2[2] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi32, input[6], input[9]); x2[5] = _o0; x2[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0332_neon(cospi32, input[10], input[5]); x2[6] = _o0; x2[7] = _o1;
    // stage 3
    let mut x3: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    x3[0] = vqadd_s16(input[0], x2[0]);
    x3[1] = vqsub_s16(x2[1], input[15]);
    x3[2] = vqsub_s16(input[0], x2[0]);
    x3[3] = vqadd_s16(input[15], x2[1]);
    x3[4] = vqsub_s16(x2[2], input[3]);
    x3[5] = vqadd_s16(input[12], x2[3]);
    x3[6] = vqadd_s16(input[3], x2[2]);
    x3[7] = vqsub_s16(input[12], x2[3]);
    x3[8] = vqsub_s16(x2[4], input[1]);
    x3[9] = vqadd_s16(input[14], x2[5]);
    x3[10] = vqadd_s16(input[1], x2[4]);
    x3[11] = vqsub_s16(input[14], x2[5]);
    x3[12] = vqadd_s16(input[2], x2[6]);
    x3[13] = vqsub_s16(x2[7], input[13]);
    x3[14] = vqsub_s16(input[2], x2[6]);
    x3[15] = vqadd_s16(input[13], x2[7]);
    // stage 4
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x3[4], x3[5]); x3[4] = _o0; x3[5] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x3[7], x3[6]); x3[6] = _o0; x3[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi16, x3[12], x3[13]); x3[12] = _o0; x3[13] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0332_neon(cospi16, x3[14], x3[15]); x3[15] = _o0; x3[14] = _o1;
    // stage 5
    let mut x5: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    x5[0] = vqadd_s16(x3[0], x3[4]);
    x5[1] = vqadd_s16(x3[1], x3[5]);
    x5[2] = vqadd_s16(x3[2], x3[6]);
    x5[3] = vqsub_s16(x3[7], x3[3]);
    x5[4] = vqsub_s16(x3[0], x3[4]);
    x5[5] = vqsub_s16(x3[1], x3[5]);
    x5[6] = vqsub_s16(x3[2], x3[6]);
    x5[7] = vqadd_s16(x3[3], x3[7]);
    x5[8] = vqadd_s16(x3[8], x3[12]);
    x5[9] = vqadd_s16(x3[9], x3[13]);
    x5[10] = vqsub_s16(x3[14], x3[10]);
    x5[11] = vqadd_s16(x3[11], x3[15]);
    x5[12] = vqsub_s16(x3[8], x3[12]);
    x5[13] = vqsub_s16(x3[9], x3[13]);
    x5[14] = vqadd_s16(x3[10], x3[14]);
    x5[15] = vqsub_s16(x3[11], x3[15]);
    // stage 6
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi8, x5[8], x5[9]); x5[8] = _o0; x5[9] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi24, x5[10], x5[11]); x5[10] = _o0; x5[11] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi8, x5[13], x5[12]); x5[13] = _o0; x5[12] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi24, x5[15], x5[14]); x5[14] = _o0; x5[15] = _o1;
    // stage 7
    let mut x7: [int16x4_t; 16] = [vdup_n_s16(0); 16];
    x7[0] = vqadd_s16(x5[0], x5[8]);
    x7[1] = vqadd_s16(x5[1], x5[9]);
    x7[2] = vqadd_s16(x5[2], x5[10]);
    x7[3] = vqadd_s16(x5[3], x5[11]);
    x7[4] = vqadd_s16(x5[4], x5[12]);
    x7[5] = vqadd_s16(x5[5], x5[13]);
    x7[6] = vqadd_s16(x5[6], x5[14]);
    x7[7] = vqsub_s16(x5[15], x5[7]);
    x7[8] = vqsub_s16(x5[0], x5[8]);
    x7[9] = vqsub_s16(x5[1], x5[9]);
    x7[10] = vqsub_s16(x5[2], x5[10]);
    x7[11] = vqsub_s16(x5[3], x5[11]);
    x7[12] = vqsub_s16(x5[4], x5[12]);
    x7[13] = vqsub_s16(x5[5], x5[13]);
    x7[14] = vqsub_s16(x5[6], x5[14]);
    x7[15] = vqadd_s16(x5[7], x5[15]);
    // stage 8
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi2, x7[0], x7[1]); output[15] = _o0; output[0] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi10, x7[2], x7[3]); output[13] = _o0; output[2] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi18, x7[4], x7[5]); output[11] = _o0; output[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi26, x7[6], x7[7]); output[9] = _o0; output[6] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi30, x7[8], x7[9]); output[7] = _o0; output[8] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi22, x7[10], x7[11]); output[5] = _o0; output[10] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_1003_neon(cospi14, x7[12], x7[13]); output[3] = _o0; output[12] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x4_0112_neon(cospi6, x7[14], x7[15]); output[14] = _o0; output[1] = _o1;
}

#[inline]
#[target_feature(enable = "neon")]
fn fadst8x16_neon(input: &[int16x8_t; 16], output: &mut [int16x8_t; 16], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi2_6: int16x8_t = load_s16x8_u64(array_ref(cospi, 32));
    let mut cospi10_14: int16x8_t = load_s16x8_u64(array_ref(cospi, 40));
    let mut cospi18_22: int16x8_t = load_s16x8_u64(array_ref(cospi, 48));
    let mut cospi26_30: int16x8_t = load_s16x8_u64(array_ref(cospi, 56));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi2: int16x4_t = vget_low_s16(cospi2_6);
    let mut cospi6: int16x4_t = vget_high_s16(cospi2_6);
    let mut cospi10: int16x4_t = vget_low_s16(cospi10_14);
    let mut cospi14: int16x4_t = vget_high_s16(cospi10_14);
    let mut cospi18: int16x4_t = vget_low_s16(cospi18_22);
    let mut cospi22: int16x4_t = vget_high_s16(cospi18_22);
    let mut cospi26: int16x4_t = vget_low_s16(cospi26_30);
    let mut cospi30: int16x4_t = vget_high_s16(cospi26_30);
    // stage 2
    let mut x2: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi32, input[8], input[7]); x2[0] = _o0; x2[1] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, input[4], input[11]); x2[3] = _o0; x2[2] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi32, input[6], input[9]); x2[5] = _o0; x2[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi32, input[10], input[5]); x2[6] = _o0; x2[7] = _o1;
    // stage 3
    let mut x3: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    x3[0] = vqaddq_s16(input[0], x2[0]);
    x3[1] = vqsubq_s16(x2[1], input[15]);
    x3[2] = vqsubq_s16(input[0], x2[0]);
    x3[3] = vqaddq_s16(input[15], x2[1]);
    x3[4] = vqsubq_s16(x2[2], input[3]);
    x3[5] = vqaddq_s16(input[12], x2[3]);
    x3[6] = vqaddq_s16(input[3], x2[2]);
    x3[7] = vqsubq_s16(input[12], x2[3]);
    x3[8] = vqsubq_s16(x2[4], input[1]);
    x3[9] = vqaddq_s16(input[14], x2[5]);
    x3[10] = vqaddq_s16(input[1], x2[4]);
    x3[11] = vqsubq_s16(input[14], x2[5]);
    x3[12] = vqaddq_s16(input[2], x2[6]);
    x3[13] = vqsubq_s16(x2[7], input[13]);
    x3[14] = vqsubq_s16(input[2], x2[6]);
    x3[15] = vqaddq_s16(input[13], x2[7]);
    // stage 4
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[4], x3[5]); x3[4] = _o0; x3[5] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[7], x3[6]); x3[6] = _o0; x3[7] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi16, x3[12], x3[13]); x3[12] = _o0; x3[13] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0332_neon(cospi16, x3[14], x3[15]); x3[15] = _o0; x3[14] = _o1;
    // stage 5
    let mut x5: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    x5[0] = vqaddq_s16(x3[0], x3[4]);
    x5[1] = vqaddq_s16(x3[1], x3[5]);
    x5[2] = vqaddq_s16(x3[2], x3[6]);
    x5[3] = vqsubq_s16(x3[7], x3[3]);
    x5[4] = vqsubq_s16(x3[0], x3[4]);
    x5[5] = vqsubq_s16(x3[1], x3[5]);
    x5[6] = vqsubq_s16(x3[2], x3[6]);
    x5[7] = vqaddq_s16(x3[3], x3[7]);
    x5[8] = vqaddq_s16(x3[8], x3[12]);
    x5[9] = vqaddq_s16(x3[9], x3[13]);
    x5[10] = vqsubq_s16(x3[14], x3[10]);
    x5[11] = vqaddq_s16(x3[11], x3[15]);
    x5[12] = vqsubq_s16(x3[8], x3[12]);
    x5[13] = vqsubq_s16(x3[9], x3[13]);
    x5[14] = vqaddq_s16(x3[10], x3[14]);
    x5[15] = vqsubq_s16(x3[11], x3[15]);
    // stage 6
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi8, x5[8], x5[9]); x5[8] = _o0; x5[9] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x5[10], x5[11]); x5[10] = _o0; x5[11] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi8, x5[13], x5[12]); x5[13] = _o0; x5[12] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi24, x5[15], x5[14]); x5[14] = _o0; x5[15] = _o1;
    // stage 7
    let mut x7: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    x7[0] = vqaddq_s16(x5[0], x5[8]);
    x7[1] = vqaddq_s16(x5[1], x5[9]);
    x7[2] = vqaddq_s16(x5[2], x5[10]);
    x7[3] = vqaddq_s16(x5[3], x5[11]);
    x7[4] = vqaddq_s16(x5[4], x5[12]);
    x7[5] = vqaddq_s16(x5[5], x5[13]);
    x7[6] = vqaddq_s16(x5[6], x5[14]);
    x7[7] = vqsubq_s16(x5[15], x5[7]);
    x7[8] = vqsubq_s16(x5[0], x5[8]);
    x7[9] = vqsubq_s16(x5[1], x5[9]);
    x7[10] = vqsubq_s16(x5[2], x5[10]);
    x7[11] = vqsubq_s16(x5[3], x5[11]);
    x7[12] = vqsubq_s16(x5[4], x5[12]);
    x7[13] = vqsubq_s16(x5[5], x5[13]);
    x7[14] = vqsubq_s16(x5[6], x5[14]);
    x7[15] = vqaddq_s16(x5[7], x5[15]);
    // stage 8
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi2, x7[0], x7[1]); output[15] = _o0; output[0] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi10, x7[2], x7[3]); output[13] = _o0; output[2] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi18, x7[4], x7[5]); output[11] = _o0; output[4] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi26, x7[6], x7[7]); output[9] = _o0; output[6] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi30, x7[8], x7[9]); output[7] = _o0; output[8] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi22, x7[10], x7[11]); output[5] = _o0; output[10] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_1003_neon(cospi14, x7[12], x7[13]); output[3] = _o0; output[12] = _o1;
    let (_o0, _o1) = butterfly_s16_s32_x8_0112_neon(cospi6, x7[14], x7[15]); output[14] = _o0; output[1] = _o1;
}


#[inline]
#[target_feature(enable = "neon")]
fn fidentity4x4_neon(input: &[int16x4_t; 4], output: &mut [int16x4_t; 4], _cos_bit: i32) {
    round_shift_sqrt2_s16_s16_4xn_neon(input, output);
}

#[inline]
#[target_feature(enable = "neon")]
fn fidentity8x4_neon(input: &[int16x8_t; 4], output: &mut [int16x8_t; 4], _cos_bit: i32) {
    round_shift_sqrt2_s16_s16_8xn_neon(input, output);
}

#[inline]
#[target_feature(enable = "neon")]
fn fidentity4x8_neon(input: &[int16x4_t; 8], output: &mut [int16x4_t; 8], _cos_bit: i32) {
    shift_left_1_s16_x4(input, output);
}

#[inline]
#[target_feature(enable = "neon")]
fn fidentity8x8_neon(input: &[int16x8_t; 8], output: &mut [int16x8_t; 8], _cos_bit: i32) {
    shift_left_1_s16_x8(input, output);
}

#[inline]
#[target_feature(enable = "neon")]
fn fidentity4x16_neon(input: &[int16x4_t; 16], output: &mut [int16x4_t; 16], _cos_bit: i32) {
    round_shift_2sqrt2_s16_s16_4xn_neon(input, output);
}

#[inline]
#[target_feature(enable = "neon")]
fn fidentity8x16_neon(input: &[int16x8_t; 16], output: &mut [int16x8_t; 16], _cos_bit: i32) {
    round_shift_2sqrt2_s16_s16_8xn_neon(input, output);
}

#[inline]
#[target_feature(enable = "neon")]
fn fidentity8x32_neon(input: &[int16x8_t; 32], output: &mut [int16x8_t; 32], _cos_bit: i32) {
    shift_left_2_s16_x8(input, output);
}

macro_rules! TRANSFORM_COL {
    ($col:ident, $name:ident, $tw:ident, $zero:expr, $load:ident, $shift:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $col(
            input: &[i16],
            col_offset: usize,
            output: &mut [$tw; $n],
            stride: usize,
            ud_flip: bool,
            cos_bit: i32,
        ) {
            let mut buf0: [$tw; $n] = [$zero; $n];
            $load::<$n>(input, col_offset, stride, ud_flip, &mut buf0);
            $shift(&mut buf0);
            $name(&buf0, output, cos_bit);
        }
    };
}

TRANSFORM_COL!(fadst4x4_col_neon, fadst4x4_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 4);
TRANSFORM_COL!(fadst4x8_col_neon, fadst4x8_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 8);
TRANSFORM_COL!(fadst4x16_col_neon, fadst4x16_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 16);
TRANSFORM_COL!(fadst8x4_col_neon, fadst8x4_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 4);
TRANSFORM_COL!(fadst8x8_col_neon, fadst8x8_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 8);
TRANSFORM_COL!(fadst8x16_col_neon, fadst8x16_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 16);
TRANSFORM_COL!(fdct4x4_col_neon, fdct4x4_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 4);
TRANSFORM_COL!(fdct4x8_col_neon, fdct4x8_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 8);
TRANSFORM_COL!(fdct4x16_col_neon, fdct4x16_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 16);
TRANSFORM_COL!(fdct8x4_col_neon, fdct8x4_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 4);
TRANSFORM_COL!(fdct8x8_col_neon, fdct8x8_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 8);
TRANSFORM_COL!(fdct8x16_col_neon, fdct8x16_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 16);
TRANSFORM_COL!(fdct8x32_col_neon, fdct8x32_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 32);
TRANSFORM_COL!(fidentity4x4_col_neon, fidentity4x4_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 4);
TRANSFORM_COL!(fidentity4x8_col_neon, fidentity4x8_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 8);
TRANSFORM_COL!(fidentity4x16_col_neon, fidentity4x16_neon, int16x4_t, zero_s16x4(), load_buffer_s16_x4, shift_left_2_s16_x4_in_place, 16);
TRANSFORM_COL!(fidentity8x4_col_neon, fidentity8x4_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 4);
TRANSFORM_COL!(fidentity8x8_col_neon, fidentity8x8_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 8);
TRANSFORM_COL!(fidentity8x16_col_neon, fidentity8x16_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 16);
TRANSFORM_COL!(fidentity8x32_col_neon, fidentity8x32_neon, int16x8_t, zero_s16x8(), load_buffer_s16_x8, shift_left_2_s16_x8_in_place, 32);

macro_rules! TRANSFORM_ROW {
    ($row:ident, $name:ident, $tw:ident, $zero:expr, $store:ident, $n:literal) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $row<const STRIDE: usize>(
            input: &[$tw; $n],
            output: &mut [MaybeUninit<i32>],
            col_chunk: usize,
            cos_bit: i32,
        ) {
            let mut buf0: [$tw; $n] = [$zero; $n];
            $name(input, &mut buf0, cos_bit);
            $store::<$n, STRIDE>(&buf0, output, col_chunk);
        }
    };
}

TRANSFORM_ROW!(fadst4x4_row_neon, fadst4x4_neon, int16x4_t, zero_s16x4(), store_buffer_s16_x4, 4);
TRANSFORM_ROW!(fadst4x16_row_neon, fadst4x16_neon, int16x4_t, zero_s16x4(), store_buffer_s16_x4, 16);
TRANSFORM_ROW!(fadst8x4_row_neon, fadst8x4_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 4);
TRANSFORM_ROW!(fadst8x8_row_neon, fadst8x8_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 8);
TRANSFORM_ROW!(fadst8x16_row_neon, fadst8x16_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 16);
TRANSFORM_ROW!(fdct4x4_row_neon, fdct4x4_neon, int16x4_t, zero_s16x4(), store_buffer_s16_x4, 4);
TRANSFORM_ROW!(fdct4x16_row_neon, fdct4x16_neon, int16x4_t, zero_s16x4(), store_buffer_s16_x4, 16);
TRANSFORM_ROW!(fdct8x4_row_neon, fdct8x4_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 4);
TRANSFORM_ROW!(fdct8x8_row_neon, fdct8x8_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 8);
TRANSFORM_ROW!(fdct8x16_row_neon, fdct8x16_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 16);
TRANSFORM_ROW!(fdct8x32_row_neon, fdct8x32_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 32);
TRANSFORM_ROW!(fidentity4x4_row_neon, fidentity4x4_neon, int16x4_t, zero_s16x4(), store_buffer_s16_x4, 4);
TRANSFORM_ROW!(fidentity4x16_row_neon, fidentity4x16_neon, int16x4_t, zero_s16x4(), store_buffer_s16_x4, 16);
TRANSFORM_ROW!(fidentity8x4_row_neon, fidentity8x4_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 4);
TRANSFORM_ROW!(fidentity8x8_row_neon, fidentity8x8_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 8);
TRANSFORM_ROW!(fidentity8x16_row_neon, fidentity8x16_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 16);
TRANSFORM_ROW!(fidentity8x32_row_neon, fidentity8x32_neon, int16x8_t, zero_s16x8(), store_buffer_s16_x8, 32);

TRANSFORM_ROW!(fadst4x8_row_rect_neon, fadst4x8_neon, int16x4_t, zero_s16x4(), store_rect_buffer_s16_x4, 8);
TRANSFORM_ROW!(fadst8x4_row_rect_neon, fadst8x4_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 4);
TRANSFORM_ROW!(fadst8x8_row_rect_neon, fadst8x8_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 8);
TRANSFORM_ROW!(fadst8x16_row_rect_neon, fadst8x16_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 16);
TRANSFORM_ROW!(fdct4x8_row_rect_neon, fdct4x8_neon, int16x4_t, zero_s16x4(), store_rect_buffer_s16_x4, 8);
TRANSFORM_ROW!(fdct8x4_row_rect_neon, fdct8x4_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 4);
TRANSFORM_ROW!(fdct8x8_row_rect_neon, fdct8x8_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 8);
TRANSFORM_ROW!(fdct8x16_row_rect_neon, fdct8x16_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 16);
TRANSFORM_ROW!(fdct8x32_row_rect_neon, fdct8x32_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 32);
TRANSFORM_ROW!(fidentity4x8_row_rect_neon, fidentity4x8_neon, int16x4_t, zero_s16x4(), store_rect_buffer_s16_x4, 8);
TRANSFORM_ROW!(fidentity8x4_row_rect_neon, fidentity8x4_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 4);
TRANSFORM_ROW!(fidentity8x8_row_rect_neon, fidentity8x8_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 8);
TRANSFORM_ROW!(fidentity8x16_row_rect_neon, fidentity8x16_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 16);
TRANSFORM_ROW!(fidentity8x32_row_rect_neon, fidentity8x32_neon, int16x8_t, zero_s16x8(), store_rect_buffer_s16_x8, 32);

macro_rules! DISPATCH_COL_LBD {
    ($fn_name:ident, $tw:ident, $n:literal, $dct:ident, $adst:ident, $idtx:ident) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name(
            kind: Txfm1dKind,
            input: &[i16],
            col_offset: usize,
            output: &mut [$tw; $n],
            stride: usize,
            ud_flip: bool,
            cos_bit: i32,
        ) {
            match kind {
                Txfm1dKind::Dct => $dct(input, col_offset, output, stride, ud_flip, cos_bit),
                Txfm1dKind::Adst => $adst(input, col_offset, output, stride, ud_flip, cos_bit),
                Txfm1dKind::Idtx => $idtx(input, col_offset, output, stride, ud_flip, cos_bit),
            }
        }
    };
}

macro_rules! DISPATCH_ROW_LBD {
    ($fn_name:ident, $tw:ident, $n:literal, $dct:ident, $adst:ident, $idtx:ident) => {
        #[inline]
        #[target_feature(enable = "neon")]
        fn $fn_name<const STRIDE: usize>(
            kind: Txfm1dKind,
            input: &[$tw; $n],
            output: &mut [MaybeUninit<i32>],
            col_chunk: usize,
            cos_bit: i32,
        ) {
            match kind {
                Txfm1dKind::Dct => $dct::<STRIDE>(input, output, col_chunk, cos_bit),
                Txfm1dKind::Adst => $adst::<STRIDE>(input, output, col_chunk, cos_bit),
                Txfm1dKind::Idtx => $idtx::<STRIDE>(input, output, col_chunk, cos_bit),
            }
        }
    };
}

DISPATCH_COL_LBD!(call_col_txfm4x8, int16x4_t, 8, fdct4x8_col_neon, fadst4x8_col_neon, fidentity4x8_col_neon);
DISPATCH_COL_LBD!(call_col_txfm8x4, int16x8_t, 4, fdct8x4_col_neon, fadst8x4_col_neon, fidentity8x4_col_neon);
DISPATCH_COL_LBD!(call_col_txfm8x8, int16x8_t, 8, fdct8x8_col_neon, fadst8x8_col_neon, fidentity8x8_col_neon);
DISPATCH_COL_LBD!(call_col_txfm4x16, int16x4_t, 16, fdct4x16_col_neon, fadst4x16_col_neon, fidentity4x16_col_neon);
DISPATCH_COL_LBD!(call_col_txfm8x16, int16x8_t, 16, fdct8x16_col_neon, fadst8x16_col_neon, fidentity8x16_col_neon);

#[inline]
#[target_feature(enable = "neon")]
fn call_col_txfm8x32(
    kind: Txfm1dKind,
    input: &[i16],
    col_offset: usize,
    output: &mut [int16x8_t; 32],
    stride: usize,
    ud_flip: bool,
    cos_bit: i32,
) {
    match kind {
        Txfm1dKind::Dct => fdct8x32_col_neon(input, col_offset, output, stride, ud_flip, cos_bit),
        Txfm1dKind::Idtx => fidentity8x32_col_neon(input, col_offset, output, stride, ud_flip, cos_bit),
        Txfm1dKind::Adst => unreachable!(),
    }
}

DISPATCH_ROW_LBD!(call_row_txfm8x4, int16x8_t, 4, fdct8x4_row_neon, fadst8x4_row_neon, fidentity8x4_row_neon);
DISPATCH_ROW_LBD!(call_row_rect_txfm8x4, int16x8_t, 4, fdct8x4_row_rect_neon, fadst8x4_row_rect_neon, fidentity8x4_row_rect_neon);
DISPATCH_ROW_LBD!(call_row_rect_txfm4x8, int16x4_t, 8, fdct4x8_row_rect_neon, fadst4x8_row_rect_neon, fidentity4x8_row_rect_neon);
DISPATCH_ROW_LBD!(call_row_txfm8x8, int16x8_t, 8, fdct8x8_row_neon, fadst8x8_row_neon, fidentity8x8_row_neon);
DISPATCH_ROW_LBD!(call_row_rect_txfm8x8, int16x8_t, 8, fdct8x8_row_rect_neon, fadst8x8_row_rect_neon, fidentity8x8_row_rect_neon);
DISPATCH_ROW_LBD!(call_row_txfm4x16, int16x4_t, 16, fdct4x16_row_neon, fadst4x16_row_neon, fidentity4x16_row_neon);
DISPATCH_ROW_LBD!(call_row_txfm8x16, int16x8_t, 16, fdct8x16_row_neon, fadst8x16_row_neon, fidentity8x16_row_neon);
DISPATCH_ROW_LBD!(call_row_rect_txfm8x16, int16x8_t, 16, fdct8x16_row_rect_neon, fadst8x16_row_rect_neon, fidentity8x16_row_rect_neon);

#[inline]
#[target_feature(enable = "neon")]
fn call_row_txfm8x32<const STRIDE: usize>(
    kind: Txfm1dKind,
    input: &[int16x8_t; 32],
    output: &mut [MaybeUninit<i32>],
    col_chunk: usize,
    cos_bit: i32,
) {
    match kind {
        Txfm1dKind::Dct => fdct8x32_row_neon::<STRIDE>(input, output, col_chunk, cos_bit),
        Txfm1dKind::Idtx => fidentity8x32_row_neon::<STRIDE>(input, output, col_chunk, cos_bit),
        Txfm1dKind::Adst => unreachable!(),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn call_row_rect_txfm8x32<const STRIDE: usize>(
    kind: Txfm1dKind,
    input: &[int16x8_t; 32],
    output: &mut [MaybeUninit<i32>],
    col_chunk: usize,
    cos_bit: i32,
) {
    match kind {
        Txfm1dKind::Dct => fdct8x32_row_rect_neon::<STRIDE>(input, output, col_chunk, cos_bit),
        Txfm1dKind::Idtx => fidentity8x32_row_rect_neon::<STRIDE>(input, output, col_chunk, cos_bit),
        Txfm1dKind::Adst => unreachable!(),
    }
}

#[derive(Clone, Copy)]
enum Fallback {
    Done,
    C16x32,
    C32x16,
    C32x32,
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_4x4_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let (ud_flip, _lr_flip) = flip_cfg(tx_type);
    let ud = ud_flip != 0;
    let mut buf0 = [vdup_n_s16(0); 4];
    let mut buf1 = [vdup_n_s16(0); 4];
    match tx_type {
        DCT_DCT => {
            fdct4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fdct4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        ADST_DCT => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fdct4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        DCT_ADST => {
            fdct4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fadst4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        ADST_ADST => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fadst4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        FLIPADST_DCT => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fdct4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        DCT_FLIPADST => {
            fdct4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            flip_buf_4_neon::< 4 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst4x4_row_neon::<4>(&buf0, output, 0, 13);
        }
        FLIPADST_FLIPADST => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            flip_buf_4_neon::< 4 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst4x4_row_neon::<4>(&buf0, output, 0, 13);
        }
        ADST_FLIPADST => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            flip_buf_4_neon::< 4 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst4x4_row_neon::<4>(&buf0, output, 0, 13);
        }
        FLIPADST_ADST => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fadst4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        IDTX => {
            fidentity4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fidentity4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        V_DCT => {
            fdct4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fidentity4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        H_DCT => {
            fidentity4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fdct4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        V_ADST => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fidentity4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        H_ADST => {
            fidentity4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fadst4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        V_FLIPADST => {
            fadst4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            fidentity4x4_row_neon::<4>(&buf1, output, 0, 13);
        }
        H_FLIPADST => {
            fidentity4x4_col_neon(input, 0, &mut buf0, stride, ud, 13);
            transpose_s16_4x4(&buf0, &mut buf1);
            flip_buf_4_neon::< 4 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst4x4_row_neon::<4>(&buf0, output, 0, 13);
        }
        _ => {}
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_4x8_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdup_n_s16(0); 8];
    let mut buf1 = [vdupq_n_s16(0); 4];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    call_col_txfm4x8(col_txfm.unwrap(), input, 0, &mut buf0, stride, ud_flip != 0, 13);
    shift_right_1_round_s16_x4_in_place(&mut buf0);
    transpose_s16_4x8(&buf0, &mut buf1);
    if lr_flip != 0 {
        let mut buf2 = [vdupq_n_s16(0); 4];
        flip_buf_8_neon::<4>(&buf1, &mut buf2);
        call_row_rect_txfm8x4::<8>(row_txfm.unwrap(), &buf2, output, 0, 13);
    } else {
        call_row_rect_txfm8x4::<8>(row_txfm.unwrap(), &buf1, output, 0, 13);
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_4x16_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdup_n_s16(0); 16];
    let mut buf1 = [vdupq_n_s16(0); 16];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    call_col_txfm4x16(col_txfm.unwrap(), input, 0, &mut buf0, stride, ud_flip != 0, 13);
    shift_right_1_round_s16_x4_in_place(array_mut::<_, 16>(&mut buf0, 0));
    transpose_s16_4x8(array_ref(&buf0, 0), array_mut(&mut buf1, 0));
    transpose_s16_4x8(array_ref(&buf0, 8), array_mut(&mut buf1, 8));
    for i in 0..2 {
        if lr_flip != 0 {
            let mut buf2 = [vdupq_n_s16(0); 4];
            flip_buf_8_neon::<4>(array_ref(&buf1, 8 * i), &mut buf2);
            call_row_txfm8x4::<16>(row_txfm.unwrap(), &buf2, output, i, 12);
        } else {
            call_row_txfm8x4::<16>(row_txfm.unwrap(), array_ref(&buf1, 8 * i), output, i, 12);
        }
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_8x4_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 4];
    let mut buf1 = [vdup_n_s16(0); 8];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    call_col_txfm8x4(col_txfm.unwrap(), input, 0, &mut buf0, stride, ud_flip != 0, 13);
    shift_right_1_round_s16_x8_in_place(&mut buf0);
    transpose_s16_8x4(&buf0, &mut buf1);
    if lr_flip != 0 {
        let mut buf2 = [vdup_n_s16(0); 8];
        flip_buf_4_neon::< 8 >(array_ref(&buf1, 0), array_mut(&mut buf2, 0));
        call_row_rect_txfm4x8::<4>(row_txfm.unwrap(), &buf2, output, 0, 13);
    } else {
        call_row_rect_txfm4x8::<4>(row_txfm.unwrap(), &buf1, output, 0, 13);
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_8x8_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let (ud_flip, _lr_flip) = flip_cfg(tx_type);
    let ud = ud_flip != 0;
    let mut buf0 = [vdupq_n_s16(0); 8];
    let mut buf1 = [vdupq_n_s16(0); 8];
    match tx_type {
        DCT_DCT => {
            fdct8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fdct8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        ADST_DCT => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fdct8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        DCT_ADST => {
            fdct8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fadst8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        ADST_ADST => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fadst8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        FLIPADST_DCT => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fdct8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        DCT_FLIPADST => {
            fdct8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            flip_buf_8_neon::< 8 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst8x8_row_neon::<8>(&buf0, output, 0, 13);
        }
        FLIPADST_FLIPADST => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            flip_buf_8_neon::< 8 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst8x8_row_neon::<8>(&buf0, output, 0, 13);
        }
        ADST_FLIPADST => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            flip_buf_8_neon::< 8 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst8x8_row_neon::<8>(&buf0, output, 0, 13);
        }
        FLIPADST_ADST => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fadst8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        IDTX => {
            fidentity8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fidentity8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        V_DCT => {
            fdct8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fidentity8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        H_DCT => {
            fidentity8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fdct8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        V_ADST => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fidentity8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        H_ADST => {
            fidentity8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fadst8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        V_FLIPADST => {
            fadst8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            fidentity8x8_row_neon::<8>(&buf1, output, 0, 13);
        }
        H_FLIPADST => {
            fidentity8x8_col_neon(input, 0, &mut buf0, stride, ud, 13);
            shift_right_1_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
            transpose_s16_8x8(&buf0, &mut buf1);
            flip_buf_8_neon::< 8 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
            fadst8x8_row_neon::<8>(&buf0, output, 0, 13);
        }
        _ => {}
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_8x16_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 16];
    let mut buf1 = [vdupq_n_s16(0); 16];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    call_col_txfm8x16(col_txfm.unwrap(), input, 0, &mut buf0, stride, ud_flip != 0, 13);
    shift_right_2_round_s16_x8_in_place(array_mut::<_, 16>(&mut buf0, 0));
    transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 0));
    transpose_s16_8x8(array_ref(&buf0, 8), array_mut(&mut buf1, 8));
    for i in 0..2 {
        if lr_flip != 0 {
            flip_buf_8_neon::<8>(array_ref(&buf1, 8 * i), array_mut(&mut buf0, 0));
            call_row_rect_txfm8x8::<16>(row_txfm.unwrap(), array_ref(&buf0, 0), output, i, 13);
        } else {
            call_row_rect_txfm8x8::<16>(row_txfm.unwrap(), array_ref(&buf1, 8 * i), output, i, 13);
        }
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_8x32_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 32];
    let mut buf1 = [vdupq_n_s16(0); 32];
    let col_txfm = COL_LBD_TXFM32_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    call_col_txfm8x32(col_txfm.unwrap(), input, 0, &mut buf0, stride, ud_flip != 0, 12);
    shift_right_2_round_s16_x8_in_place(array_mut::<_, 32>(&mut buf0, 0));
    transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 0));
    transpose_s16_8x8(array_ref(&buf0, 8), array_mut(&mut buf1, 8));
    transpose_s16_8x8(array_ref(&buf0, 16), array_mut(&mut buf1, 16));
    transpose_s16_8x8(array_ref(&buf0, 24), array_mut(&mut buf1, 24));
    for i in 0..4 {
        if lr_flip != 0 {
            flip_buf_8_neon::<8>(array_ref(&buf1, 8 * i), array_mut(&mut buf0, 0));
            call_row_txfm8x8::<32>(row_txfm.unwrap(), array_ref(&buf0, 0), output, i, 12);
        } else {
            call_row_txfm8x8::<32>(row_txfm.unwrap(), array_ref(&buf1, 8 * i), output, i, 12);
        }
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_16x4_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 4];
    let mut buf1 = [vdup_n_s16(0); 16];
    let mut buf2 = [vdup_n_s16(0); 16];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    for i in 0..2 {
        call_col_txfm8x4(col_txfm.unwrap(), input, 8 * i, &mut buf0, stride, ud_flip != 0, 13);
        shift_right_1_round_s16_x8_in_place(&mut buf0);
        transpose_s16_8x4(&buf0, array_mut(&mut buf1, 8 * i));
    }
    if lr_flip != 0 {
        flip_buf_4_neon::< 16 >(array_ref(&buf1, 0), array_mut(&mut buf2, 0));
        call_row_txfm4x16::<4>(row_txfm.unwrap(), &buf2, output, 0, 13);
    } else {
        call_row_txfm4x16::<4>(row_txfm.unwrap(), &buf1, output, 0, 13);
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_16x8_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 16];
    let mut buf1 = [vdupq_n_s16(0); 16];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    for i in 0..2 {
        call_col_txfm8x8(
            col_txfm.unwrap(),
            input,
            8 * i,
            array_mut(&mut buf0, 0),
            stride,
            ud_flip != 0,
            13,
        );
        shift_right_2_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
        transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 8 * i));
    }
    if lr_flip != 0 {
        flip_buf_8_neon::< 16 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
        call_row_rect_txfm8x16::<8>(row_txfm.unwrap(), &buf0, output, 0, 13);
    } else {
        call_row_rect_txfm8x16::<8>(row_txfm.unwrap(), &buf1, output, 0, 13);
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_16x16_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 16];
    let mut buf1 = [vdupq_n_s16(0); 32];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    for i in 0..2 {
        call_col_txfm8x16(col_txfm.unwrap(), input, 8 * i, &mut buf0, stride, ud_flip != 0, 13);
        shift_right_2_round_s16_x8_in_place(array_mut::<_, 16>(&mut buf0, 0));
        transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 8), array_mut(&mut buf1, 16 + 8 * i));
    }
    for i in 0..2 {
        if lr_flip != 0 {
            flip_buf_8_neon::<16>(array_ref(&buf1, 16 * i), &mut buf0);
            call_row_txfm8x16::<16>(row_txfm.unwrap(), &buf0, output, i, 12);
        } else {
            call_row_txfm8x16::<16>(row_txfm.unwrap(), array_ref(&buf1, 16 * i), output, i, 12);
        }
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_16x32_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 32];
    let mut buf1 = [vdupq_n_s16(0); 64];
    let col_txfm = COL_LBD_TXFM32_KIND[tx_type as usize];
    let row_txfm = ROW_TXFM_KIND[tx_type as usize];
    if col_txfm.is_none() || row_txfm.is_none() {
        return Fallback::C16x32;
    }
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    for i in 0..2 {
        call_col_txfm8x32(col_txfm.unwrap(), input, 8 * i, &mut buf0, stride, ud_flip != 0, 12);
        shift_right_4_round_s16_x8_in_place(array_mut::<_, 32>(&mut buf0, 0));
        transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 8), array_mut(&mut buf1, 16 + 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 16), array_mut(&mut buf1, 32 + 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 24), array_mut(&mut buf1, 48 + 8 * i));
    }
    for i in 0..4 {
        if lr_flip != 0 {
            flip_buf_8_neon::<16>(array_ref(&buf1, 16 * i), array_mut(&mut buf0, 0));
            call_row_rect_txfm8x16::<32>(row_txfm.unwrap(), array_ref(&buf0, 0), output, i, 13);
        } else {
            call_row_rect_txfm8x16::<32>(row_txfm.unwrap(), array_ref(&buf1, 16 * i), output, i, 13);
        }
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_32x8_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 32];
    let mut buf1 = [vdupq_n_s16(0); 32];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_LBD_TXFM32_KIND[tx_type as usize];
    if col_txfm.is_none() || row_txfm.is_none() {
        return Fallback::C32x16;
    }
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    for i in 0..4 {
        call_col_txfm8x8(
            col_txfm.unwrap(),
            input,
            8 * i,
            array_mut(&mut buf0, 0),
            stride,
            ud_flip != 0,
            13,
        );
        shift_right_2_round_s16_x8_in_place(array_mut::<_, 8>(&mut buf0, 0));
        transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 8 * i));
    }
    if lr_flip != 0 {
        flip_buf_8_neon::< 32 >(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
        call_row_txfm8x32::<8>(row_txfm.unwrap(), &buf0, output, 0, 12);
    } else {
        call_row_txfm8x32::<8>(row_txfm.unwrap(), &buf1, output, 0, 12);
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_32x16_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 32];
    let mut buf1 = [vdupq_n_s16(0); 64];
    let col_txfm = COL_TXFM_KIND[tx_type as usize];
    let row_txfm = ROW_LBD_TXFM32_KIND[tx_type as usize];
    if col_txfm.is_none() || row_txfm.is_none() {
        return Fallback::C32x16;
    }
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    for i in 0..4 {
        call_col_txfm8x16(
            col_txfm.unwrap(),
            input,
            8 * i,
            array_mut(&mut buf0, 0),
            stride,
            ud_flip != 0,
            13,
        );
        shift_right_4_round_s16_x8_in_place(array_mut::<_, 16>(&mut buf0, 0));
        transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 8), array_mut(&mut buf1, 32 + 8 * i));
    }
    for i in 0..2 {
        if lr_flip != 0 {
            flip_buf_8_neon::<32>(array_ref(&buf1, 32 * i), &mut buf0);
            call_row_rect_txfm8x32::<16>(row_txfm.unwrap(), &buf0, output, i, 13);
        } else {
            call_row_rect_txfm8x32::<16>(row_txfm.unwrap(), array_ref(&buf1, 32 * i), output, i, 13);
        }
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_32x32_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 32];
    let mut buf1 = [vdupq_n_s16(0); 128];
    let col_txfm = COL_LBD_TXFM32_KIND[tx_type as usize];
    let row_txfm = ROW_LBD_TXFM32_KIND[tx_type as usize];
    if col_txfm.is_none() || row_txfm.is_none() {
        return Fallback::C32x32;
    }
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    for i in 0..4 {
        call_col_txfm8x32(col_txfm.unwrap(), input, 8 * i, &mut buf0, stride, ud_flip != 0, 12);
        shift_right_4_round_s16_x8_in_place(array_mut::<_, 32>(&mut buf0, 0));
        transpose_s16_8x8(array_ref(&buf0, 0), array_mut(&mut buf1, 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 8), array_mut(&mut buf1, 32 + 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 16), array_mut(&mut buf1, 64 + 8 * i));
        transpose_s16_8x8(array_ref(&buf0, 24), array_mut(&mut buf1, 96 + 8 * i));
    }
    for i in 0..4 {
        if lr_flip != 0 {
            flip_buf_8_neon::<32>(array_ref(&buf1, 32 * i), &mut buf0);
            call_row_txfm8x32::<32>(row_txfm.unwrap(), &buf0, output, i, 12);
        } else {
            call_row_txfm8x32::<32>(row_txfm.unwrap(), array_ref(&buf1, 32 * i), output, i, 12);
        }
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_64x16_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    debug_assert!(tx_type == DCT_DCT);
    let mut buf0 = [vdupq_n_s16(0); 16];
    let mut tmp = [vdupq_n_s16(0); 16];
    let mut buf1 = [vdupq_n_s16(0); 128];
    for i in 0..8 {
        load_buffer_s16_x8::<16>(input, 8 * i, stride, false, &mut tmp);
        shift_left_2_s16_x8_in_place(&mut tmp);
        fdct8x16_neon(&tmp, &mut buf0, 13);
        shift_right_4_round_s16_x8_in_place(&mut buf0);
        for j in 0..2 {
            transpose_s16_8x8(array_ref(&buf0, j * 8), array_mut(&mut buf1, j * 64 + 8 * i));
        }
    }
    for i in 0..2 {
        let buf: &mut [int16x8_t; 64] = array_mut(&mut buf1, 64 * i);
        fdct8x64_neon(buf, 12);
        store_buffer_s16_x8::<32, 16>(array_ref(buf, 0), output, i);
    }
    // Zero out the bottom 16x32 area.
    output[16 * 32..32 * 32].fill(MaybeUninit::new(0));
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_16x64_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    debug_assert!(tx_type == DCT_DCT);
    let mut buf0 = [vdupq_n_s16(0); 64];
    let mut tmp = [vdupq_n_s16(0); 16];
    let mut buf1 = [vdupq_n_s16(0); 128];
    for i in 0..2 {
        load_buffer_s16_x8::<64>(input, 8 * i, stride, false, &mut buf0);
        fdct8x64_neon(&mut buf0, 13);
        shift_right_2_round_s16_x8_in_place(&mut buf0);
        for j in 0..8 {
            transpose_s16_8x8(array_ref(&buf0, j * 8), array_mut(&mut buf1, j * 16 + 8 * i));
        }
    }
    for i in 0..4 {
        fdct8x16_neon(array_ref(&buf1, 16 * i), &mut tmp, 12);
        store_buffer_s16_x8::<16, 32>(&tmp, output, i);
    }
    Fallback::Done
}
#[target_feature(enable = "neon")]
fn fdct32_neon(buf: &mut [int32x4_t; 32], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi2_6: int16x8_t = load_s16x8_u64(array_ref(cospi, 32));
    let mut cospi10_14: int16x8_t = load_s16x8_u64(array_ref(cospi, 40));
    let mut cospi18_22: int16x8_t = load_s16x8_u64(array_ref(cospi, 48));
    let mut cospi26_30: int16x8_t = load_s16x8_u64(array_ref(cospi, 56));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    let mut cospi2: int16x4_t = vget_low_s16(cospi2_6);
    let mut cospi6: int16x4_t = vget_high_s16(cospi2_6);
    let mut cospi10: int16x4_t = vget_low_s16(cospi10_14);
    let mut cospi14: int16x4_t = vget_high_s16(cospi10_14);
    let mut cospi18: int16x4_t = vget_low_s16(cospi18_22);
    let mut cospi22: int16x4_t = vget_high_s16(cospi18_22);
    let mut cospi26: int16x4_t = vget_low_s16(cospi26_30);
    let mut cospi30: int16x4_t = vget_high_s16(cospi26_30);
    let mut buf0: [int32x4_t; 32] = [vdupq_n_s32(0); 32];
    let mut buf1: [int32x4_t; 32] = [vdupq_n_s32(0); 32];
    // stage 1
    butterfly_dct_pre_s32_x4::<32>(array_ref(buf, 0), array_mut(&mut buf1, 0));
    // stage 2
    butterfly_dct_pre_s32_x4::<16>(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    buf0[18] = buf1[18];
    buf0[19] = buf1[19];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf1[27], buf1[20]); buf0[27] = _o0; buf0[20] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf1[26], buf1[21]); buf0[26] = _o0; buf0[21] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf1[25], buf1[22]); buf0[25] = _o0; buf0[22] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf1[24], buf1[23]); buf0[24] = _o0; buf0[23] = _o1;
    buf0[28] = buf1[28];
    buf0[29] = buf1[29];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];
    // stage 3
    butterfly_dct_pre_s32_x4::<8>(array_ref(&buf0, 0), array_mut(&mut buf1, 0));
    buf1[8] = buf0[8];
    buf1[9] = buf0[9];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf0[13], buf0[10]); buf1[13] = _o0; buf1[10] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf0[12], buf0[11]); buf1[12] = _o0; buf1[11] = _o1;
    buf1[14] = buf0[14];
    buf1[15] = buf0[15];
    butterfly_dct_post_s32_x4::<16>(array_ref(&buf0, 16), array_ref(&buf0, 16), array_mut(&mut buf1, 16));
    // stage 4
    butterfly_dct_pre_s32_x4::<4>(array_ref(&buf1, 0), array_mut(&mut buf0, 0));
    buf0[4] = buf1[4];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf1[6], buf1[5]); buf0[6] = _o0; buf0[5] = _o1;
    buf0[7] = buf1[7];
    butterfly_dct_post_s32_x4::<8>(array_ref(&buf1, 8), array_ref(&buf1, 8), array_mut(&mut buf0, 8));
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, buf1[29], buf1[18]); buf0[29] = _o0; buf0[18] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, buf1[28], buf1[19]); buf0[28] = _o0; buf0[19] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, buf1[27], buf1[20]); buf0[27] = _o0; buf0[20] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, buf1[26], buf1[21]); buf0[26] = _o0; buf0[21] = _o1;
    buf0[22] = buf1[22];
    buf0[23] = buf1[23];
    buf0[24] = buf1[24];
    buf0[25] = buf1[25];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];
    // stage 5
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, buf0[0], buf0[1]); buf1[0] = _o0; buf1[1] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, buf0[3], buf0[2]); buf1[2] = _o0; buf1[3] = _o1;
    butterfly_dct_post_s32_x4::<4>(array_ref(&buf0, 4), array_ref(&buf0, 4), array_mut(&mut buf1, 4));
    buf1[8] = buf0[8];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, buf0[14], buf0[9]); buf1[14] = _o0; buf1[9] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, buf0[13], buf0[10]); buf1[13] = _o0; buf1[10] = _o1;
    buf1[11] = buf0[11];
    buf1[12] = buf0[12];
    buf1[15] = buf0[15];
    butterfly_dct_post_s32_x4::<8>(array_ref(&buf0, 16), array_ref(&buf0, 16), array_mut(&mut buf1, 16));
    butterfly_dct_post_s32_x4::<8>(array_ref(&buf0, 24), array_ref(&buf0, 24), array_mut(&mut buf1, 24));
    // stage 6
    buf0[0] = buf1[0];
    buf0[1] = buf1[1];
    buf0[2] = buf1[2];
    buf0[3] = buf1[3];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi8, buf1[7], buf1[4]); buf0[4] = _o0; buf0[7] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi24, buf1[6], buf1[5]); buf0[5] = _o0; buf0[6] = _o1;
    butterfly_dct_post_s32_x4::<4>(array_ref(&buf1, 8), array_ref(&buf1, 8), array_mut(&mut buf0, 8));
    butterfly_dct_post_s32_x4::<4>(array_ref(&buf1, 12), array_ref(&buf1, 12), array_mut(&mut buf0, 12));
    buf0[16] = buf1[16];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi8, buf1[30], buf1[17]); buf0[30] = _o0; buf0[17] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi8, buf1[29], buf1[18]); buf0[29] = _o0; buf0[18] = _o1;
    buf0[19] = buf1[19];
    buf0[20] = buf1[20];
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi24, buf1[26], buf1[21]); buf0[26] = _o0; buf0[21] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0332_neon(cospi24, buf1[25], buf1[22]); buf0[25] = _o0; buf0[22] = _o1;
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
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi4, buf0[15], buf0[8]); buf1[8] = _o0; buf1[15] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi28, buf0[14], buf0[9]); buf1[9] = _o0; buf1[14] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi20, buf0[13], buf0[10]); buf1[10] = _o0; buf1[13] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi12, buf0[12], buf0[11]); buf1[11] = _o0; buf1[12] = _o1;
    butterfly_dct_post_s32_x4::<4>(array_ref(&buf0, 16), array_ref(&buf0, 16), array_mut(&mut buf1, 16));
    butterfly_dct_post_s32_x4::<4>(array_ref(&buf0, 20), array_ref(&buf0, 20), array_mut(&mut buf1, 20));
    butterfly_dct_post_s32_x4::<4>(array_ref(&buf0, 24), array_ref(&buf0, 24), array_mut(&mut buf1, 24));
    butterfly_dct_post_s32_x4::<4>(array_ref(&buf0, 28), array_ref(&buf0, 28), array_mut(&mut buf1, 28));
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
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi2, buf1[31], buf1[16]); buf0[16] = _o0; buf0[31] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi30, buf1[30], buf1[17]); buf0[17] = _o0; buf0[30] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi18, buf1[29], buf1[18]); buf0[18] = _o0; buf0[29] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi14, buf1[28], buf1[19]); buf0[19] = _o0; buf0[28] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi10, buf1[27], buf1[20]); buf0[20] = _o0; buf0[27] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi22, buf1[26], buf1[21]); buf0[21] = _o0; buf0[26] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi26, buf1[25], buf1[22]); buf0[22] = _o0; buf0[25] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi6, buf1[24], buf1[23]); buf0[23] = _o0; buf0[24] = _o1;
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
fn fdct64_neon(buf: &mut [int32x4_t; 64], cos_bit: i32) {
    let cospi: &[i16; 128] = cospi_q13_slice(cos_bit);
    let mut cospi32_16: int16x8_t = load_s16x8_u64(array_ref(cospi, 0));
    let mut cospi8_24: int16x8_t = load_s16x8_u64(array_ref(cospi, 8));
    let mut cospi4_12: int16x8_t = load_s16x8_u64(array_ref(cospi, 16));
    let mut cospi20_28: int16x8_t = load_s16x8_u64(array_ref(cospi, 24));
    let mut cospi2_6: int16x8_t = load_s16x8_u64(array_ref(cospi, 32));
    let mut cospi10_14: int16x8_t = load_s16x8_u64(array_ref(cospi, 40));
    let mut cospi18_22: int16x8_t = load_s16x8_u64(array_ref(cospi, 48));
    let mut cospi26_30: int16x8_t = load_s16x8_u64(array_ref(cospi, 56));
    let mut cospi1_3: int16x8_t = load_s16x8_u64(array_ref(cospi, 64));
    let mut cospi5_7: int16x8_t = load_s16x8_u64(array_ref(cospi, 72));
    let mut cospi9_11: int16x8_t = load_s16x8_u64(array_ref(cospi, 80));
    let mut cospi13_15: int16x8_t = load_s16x8_u64(array_ref(cospi, 88));
    let mut cospi17_19: int16x8_t = load_s16x8_u64(array_ref(cospi, 96));
    let mut cospi21_23: int16x8_t = load_s16x8_u64(array_ref(cospi, 104));
    let mut cospi25_27: int16x8_t = load_s16x8_u64(array_ref(cospi, 112));
    let mut cospi29_31: int16x8_t = load_s16x8_u64(array_ref(cospi, 120));
    let mut cospi32: int16x4_t = vget_low_s16(cospi32_16);
    let mut cospi16: int16x4_t = vget_high_s16(cospi32_16);
    let mut cospi8: int16x4_t = vget_low_s16(cospi8_24);
    let mut cospi24: int16x4_t = vget_high_s16(cospi8_24);
    let mut cospi4: int16x4_t = vget_low_s16(cospi4_12);
    let mut cospi12: int16x4_t = vget_high_s16(cospi4_12);
    let mut cospi20: int16x4_t = vget_low_s16(cospi20_28);
    let mut cospi28: int16x4_t = vget_high_s16(cospi20_28);
    let mut cospi2: int16x4_t = vget_low_s16(cospi2_6);
    let mut cospi6: int16x4_t = vget_high_s16(cospi2_6);
    let mut cospi10: int16x4_t = vget_low_s16(cospi10_14);
    let mut cospi14: int16x4_t = vget_high_s16(cospi10_14);
    let mut cospi18: int16x4_t = vget_low_s16(cospi18_22);
    let mut cospi22: int16x4_t = vget_high_s16(cospi18_22);
    let mut cospi26: int16x4_t = vget_low_s16(cospi26_30);
    let mut cospi30: int16x4_t = vget_high_s16(cospi26_30);
    let mut cospi1: int16x4_t = vget_low_s16(cospi1_3);
    let mut cospi3: int16x4_t = vget_high_s16(cospi1_3);
    let mut cospi5: int16x4_t = vget_low_s16(cospi5_7);
    let mut cospi7: int16x4_t = vget_high_s16(cospi5_7);
    let mut cospi9: int16x4_t = vget_low_s16(cospi9_11);
    let mut cospi11: int16x4_t = vget_high_s16(cospi9_11);
    let mut cospi13: int16x4_t = vget_low_s16(cospi13_15);
    let mut cospi15: int16x4_t = vget_high_s16(cospi13_15);
    let mut cospi17: int16x4_t = vget_low_s16(cospi17_19);
    let mut cospi19: int16x4_t = vget_high_s16(cospi17_19);
    let mut cospi21: int16x4_t = vget_low_s16(cospi21_23);
    let mut cospi23: int16x4_t = vget_high_s16(cospi21_23);
    let mut cospi25: int16x4_t = vget_low_s16(cospi25_27);
    let mut cospi27: int16x4_t = vget_high_s16(cospi25_27);
    let mut cospi29: int16x4_t = vget_low_s16(cospi29_31);
    let mut cospi31: int16x4_t = vget_high_s16(cospi29_31);
    // stage 1
    let mut x1: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre_s32_x4::<64>(array_ref(buf, 0), array_mut(&mut x1, 0));
    // stage 2
    let mut x2: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre_s32_x4::<32>(array_ref(&x1, 0), array_mut(&mut x2, 0));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[55], x1[40]); x2[55] = _o0; x2[40] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[54], x1[41]); x2[54] = _o0; x2[41] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[53], x1[42]); x2[53] = _o0; x2[42] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[52], x1[43]); x2[52] = _o0; x2[43] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[51], x1[44]); x2[51] = _o0; x2[44] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[50], x1[45]); x2[50] = _o0; x2[45] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[49], x1[46]); x2[49] = _o0; x2[46] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x1[48], x1[47]); x2[48] = _o0; x2[47] = _o1;
    // stage 3
    let mut x3: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre_s32_x4::<16>(array_ref(&x2, 0), array_mut(&mut x3, 0));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x2[27], x2[20]); x3[27] = _o0; x3[20] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x2[26], x2[21]); x3[26] = _o0; x3[21] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x2[25], x2[22]); x3[25] = _o0; x3[22] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x2[24], x2[23]); x3[24] = _o0; x3[23] = _o1;
    butterfly_dct_post_s32_x4::<32>(array_ref(&x1, 32), array_ref(&x2, 32), array_mut(&mut x3, 32));
    // stage 4
    let mut x4: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre_s32_x4::<8>(array_ref(&x3, 0), array_mut(&mut x4, 0));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x3[13], x3[10]); x4[13] = _o0; x4[10] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x3[12], x3[11]); x4[12] = _o0; x4[11] = _o1;
    butterfly_dct_post_s32_x4::<16>(array_ref(&x2, 16), array_ref(&x3, 16), array_mut(&mut x4, 16));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x3[59], x3[36]); x4[59] = _o0; x4[36] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x3[58], x3[37]); x4[58] = _o0; x4[37] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x3[57], x3[38]); x4[57] = _o0; x4[38] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x3[56], x3[39]); x4[56] = _o0; x4[39] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, x3[55], x3[40]); x4[55] = _o0; x4[40] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, x3[54], x3[41]); x4[54] = _o0; x4[41] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, x3[53], x3[42]); x4[53] = _o0; x4[42] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, x3[52], x3[43]); x4[52] = _o0; x4[43] = _o1;
    // stage 5
    let mut x5: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    butterfly_dct_pre_s32_x4::<4>(array_ref(&x4, 0), array_mut(&mut x5, 0));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x4[6], x4[5]); x5[6] = _o0; x5[5] = _o1;
    butterfly_dct_post_s32_x4::<8>(array_ref(&x3, 8), array_ref(&x4, 8), array_mut(&mut x5, 8));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x4[29], x4[18]); x5[29] = _o0; x5[18] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x4[28], x4[19]); x5[28] = _o0; x5[19] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, x4[27], x4[20]); x5[27] = _o0; x5[20] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, x4[26], x4[21]); x5[26] = _o0; x5[21] = _o1;
    butterfly_dct_post_s32_x4::<16>(array_ref(&x3, 32), array_ref(&x4, 32), array_mut(&mut x5, 32));
    butterfly_dct_post_s32_x4::<16>(array_ref(&x3, 48), array_ref(&x4, 48), array_mut(&mut x5, 48));
    // stage 6
    let mut x6: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi32, x5[0], x5[1]); x6[0] = _o0; x6[1] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x5[3], x5[2]); x6[2] = _o0; x6[3] = _o1;
    butterfly_dct_post_s32_x4::<4>(array_ref(&x4, 4), array_ref(&x5, 4), array_mut(&mut x6, 4));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi16, x5[14], x5[9]); x6[14] = _o0; x6[9] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi16, x5[13], x5[10]); x6[13] = _o0; x6[10] = _o1;
    butterfly_dct_post_s32_x4::<8>(array_ref(&x4, 16), array_ref(&x5, 16), array_mut(&mut x6, 16));
    butterfly_dct_post_s32_x4::<8>(array_ref(&x4, 24), array_ref(&x5, 24), array_mut(&mut x6, 24));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi8, x5[61], x5[34]); x6[61] = _o0; x6[34] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi8, x5[60], x5[35]); x6[60] = _o0; x6[35] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi8, x5[59], x5[36]); x6[59] = _o0; x6[36] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi8, x5[58], x5[37]); x6[58] = _o0; x6[37] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi24, x5[53], x5[42]); x6[53] = _o0; x6[42] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi24, x5[52], x5[43]); x6[52] = _o0; x6[43] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0332_neon(cospi24, x5[51], x5[44]); x6[51] = _o0; x6[44] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0332_neon(cospi24, x5[50], x5[45]); x6[50] = _o0; x6[45] = _o1;
    // stage 7
    let mut x7: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi8, x6[7], x6[4]); x7[4] = _o0; x7[7] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi24, x6[6], x6[5]); x7[5] = _o0; x7[6] = _o1;
    butterfly_dct_post_s32_x4::<4>(array_ref(&x5, 8), array_ref(&x6, 8), array_mut(&mut x7, 8));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x5, 12), array_ref(&x6, 12), array_mut(&mut x7, 12));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi8, x6[30], x6[17]); x7[30] = _o0; x7[17] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi8, x6[29], x6[18]); x7[29] = _o0; x7[18] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi24, x6[26], x6[21]); x7[26] = _o0; x7[21] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0332_neon(cospi24, x6[25], x6[22]); x7[25] = _o0; x7[22] = _o1;
    butterfly_dct_post_s32_x4::<8>(array_ref(&x5, 32), array_ref(&x6, 32), array_mut(&mut x7, 32));
    butterfly_dct_post_s32_x4::<8>(array_ref(&x5, 40), array_ref(&x6, 40), array_mut(&mut x7, 40));
    butterfly_dct_post_s32_x4::<8>(array_ref(&x5, 48), array_ref(&x6, 48), array_mut(&mut x7, 48));
    butterfly_dct_post_s32_x4::<8>(array_ref(&x5, 56), array_ref(&x6, 56), array_mut(&mut x7, 56));
    // stage 8
    let mut x8: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi4, x7[15], x7[8]); x8[8] = _o0; x8[15] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi28, x7[14], x7[9]); x8[9] = _o0; x8[14] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi20, x7[13], x7[10]); x8[10] = _o0; x8[13] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi12, x7[12], x7[11]); x8[11] = _o0; x8[12] = _o1;
    butterfly_dct_post_s32_x4::<4>(array_ref(&x6, 16), array_ref(&x7, 16), array_mut(&mut x8, 16));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x6, 20), array_ref(&x7, 20), array_mut(&mut x8, 20));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x6, 24), array_ref(&x7, 24), array_mut(&mut x8, 24));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x6, 28), array_ref(&x7, 28), array_mut(&mut x8, 28));
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi4, x7[62], x7[33]); x8[62] = _o0; x8[33] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi4, x7[61], x7[34]); x8[61] = _o0; x8[34] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi28, x7[58], x7[37]); x8[58] = _o0; x8[37] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0332_neon(cospi28, x7[57], x7[38]); x8[57] = _o0; x8[38] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi20, x7[54], x7[41]); x8[54] = _o0; x8[41] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1223_neon(cospi20, x7[53], x7[42]); x8[53] = _o0; x8[42] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi12, x7[50], x7[45]); x8[50] = _o0; x8[45] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0332_neon(cospi12, x7[49], x7[46]); x8[49] = _o0; x8[46] = _o1;
    // stage 9
    let mut x9: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi2, x8[31], x8[16]); x9[16] = _o0; x9[31] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi30, x8[30], x8[17]); x9[17] = _o0; x9[30] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi18, x8[29], x8[18]); x9[18] = _o0; x9[29] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi14, x8[28], x8[19]); x9[19] = _o0; x9[28] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi10, x8[27], x8[20]); x9[20] = _o0; x9[27] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi22, x8[26], x8[21]); x9[21] = _o0; x9[26] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi26, x8[25], x8[22]); x9[22] = _o0; x9[25] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi6, x8[24], x8[23]); x9[23] = _o0; x9[24] = _o1;
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 32), array_ref(&x8, 32), array_mut(&mut x9, 32));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 36), array_ref(&x8, 36), array_mut(&mut x9, 36));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 40), array_ref(&x8, 40), array_mut(&mut x9, 40));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 44), array_ref(&x8, 44), array_mut(&mut x9, 44));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 48), array_ref(&x8, 48), array_mut(&mut x9, 48));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 52), array_ref(&x8, 52), array_mut(&mut x9, 52));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 56), array_ref(&x8, 56), array_mut(&mut x9, 56));
    butterfly_dct_post_s32_x4::<4>(array_ref(&x7, 60), array_ref(&x8, 60), array_mut(&mut x9, 60));
    // stage 10
    let mut x10: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi1, x9[63], x9[32]); x10[32] = _o0; x10[63] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi31, x9[62], x9[33]); x10[33] = _o0; x10[62] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi17, x9[61], x9[34]); x10[34] = _o0; x10[61] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi15, x9[60], x9[35]); x10[35] = _o0; x10[60] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi9, x9[59], x9[36]); x10[36] = _o0; x10[59] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi23, x9[58], x9[37]); x10[37] = _o0; x10[58] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi25, x9[57], x9[38]); x10[38] = _o0; x10[57] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi7, x9[56], x9[39]); x10[39] = _o0; x10[56] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi5, x9[55], x9[40]); x10[40] = _o0; x10[55] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi27, x9[54], x9[41]); x10[41] = _o0; x10[54] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi21, x9[53], x9[42]); x10[42] = _o0; x10[53] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi11, x9[52], x9[43]); x10[43] = _o0; x10[52] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi13, x9[51], x9[44]); x10[44] = _o0; x10[51] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi19, x9[50], x9[45]); x10[45] = _o0; x10[50] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_0112_neon(cospi29, x9[49], x9[46]); x10[46] = _o0; x10[49] = _o1;
    let (_o0, _o1) = butterfly_s32_s32_x4_1003_neon(cospi3, x9[48], x9[47]); x10[47] = _o0; x10[48] = _o1;
    // stage 11, only store into the low 32 output indices.
    buf[0] = x6[0];
    buf[1] = x10[32];
    buf[2] = x9[16];
    buf[3] = x10[48];
    buf[4] = x8[8];
    buf[5] = x10[40];
    buf[6] = x9[24];
    buf[7] = x10[56];
    buf[8] = x7[4];
    buf[9] = x10[36];
    buf[10] = x9[20];
    buf[11] = x10[52];
    buf[12] = x8[12];
    buf[13] = x10[44];
    buf[14] = x9[28];
    buf[15] = x10[60];
    buf[16] = x6[2];
    buf[17] = x10[34];
    buf[18] = x9[18];
    buf[19] = x10[50];
    buf[20] = x8[10];
    buf[21] = x10[42];
    buf[22] = x9[26];
    buf[23] = x10[58];
    buf[24] = x7[6];
    buf[25] = x10[38];
    buf[26] = x9[22];
    buf[27] = x10[54];
    buf[28] = x8[14];
    buf[29] = x10[46];
    buf[30] = x9[30];
    buf[31] = x10[62];
}


#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_64x64_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    debug_assert!(tx_type == DCT_DCT);
    let mut buf0 = [vdupq_n_s16(0); 64];
    let mut buf1 = [vdupq_n_s16(0); 512];
    for i in 0..8 {
        load_buffer_s16_x8::<64>(input, 8 * i, stride, false, &mut buf0);
        fdct8x64_neon(&mut buf0, 13);
        shift_right_2_round_s16_x8_in_place(&mut buf0);
        for j in 0..4 {
            transpose_s16_8x8(array_ref(&buf0, j * 8), array_mut(&mut buf1, j * 64 + 8 * i));
        }
    }
    for i in 0..4 {
        let mut bufA = [vdupq_n_s32(0); 64];
        let mut bufB = [vdupq_n_s32(0); 64];
        let buf: &[int16x8_t; 64] = array_ref(&buf1, 64 * i);
        for j in 0..64 {
            bufA[j] = vmovl_s16(vget_low_s16(buf[j]));
            bufB[j] = vmovl_s16(vget_high_s16(buf[j]));
        }
        fdct64_neon(&mut bufA, 10);
        fdct64_neon(&mut bufB, 10);
        shift_right_2_round_s32_x4_in_place(array_mut::<_, 32>(&mut bufA, 0));
        shift_right_2_round_s32_x4_in_place(array_mut::<_, 32>(&mut bufB, 0));
        store_buffer_interleaved_s32_x8::<32, 32>(
            output,
            array_ref(&bufA, 0),
            array_ref(&bufB, 0),
            i,
        );
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_64x32_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    let mut buf0 = [vdupq_n_s16(0); 32];
    let mut buf1 = [vdupq_n_s16(0); 256];
    let col_txfm = COL_LBD_TXFM32_KIND[tx_type as usize];
    for i in 0..8 {
        call_col_txfm8x32(col_txfm.unwrap(), input, 8 * i, &mut buf0, stride, false, 12);
        shift_right_4_round_s16_x8_in_place(&mut buf0);
        for j in 0..4 {
            transpose_s16_8x8(array_ref(&buf0, j * 8), array_mut(&mut buf1, j * 64 + 8 * i));
        }
    }
    debug_assert!(tx_type == DCT_DCT);
    for i in 0..4 {
        let mut bufA = [vdupq_n_s32(0); 64];
        let mut bufB = [vdupq_n_s32(0); 64];
        let buf: &[int16x8_t; 64] = array_ref(&buf1, 64 * i);
        for j in 0..64 {
            bufA[j] = vmovl_s16(vget_low_s16(buf[j]));
            bufB[j] = vmovl_s16(vget_high_s16(buf[j]));
        }
        fdct64_neon(&mut bufA, 11);
        fdct64_neon(&mut bufB, 11);
        shift_right_2_round_s32_x4_in_place(array_mut::<_, 32>(&mut bufA, 0));
        shift_right_2_round_s32_x4_in_place(array_mut::<_, 32>(&mut bufB, 0));
        round_shift_sqrt2_s32_s32_4xn_in_place_neon(array_mut::<_, 32>(&mut bufA, 0));
        round_shift_sqrt2_s32_s32_4xn_in_place_neon(array_mut::<_, 32>(&mut bufB, 0));
        store_buffer_interleaved_s32_x8::<32, 32>(
            output,
            array_ref(&bufA, 0),
            array_ref(&bufB, 0),
            i,
        );
    }
    Fallback::Done
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm2d_32x64_neon(
    input: &[i16],
    output: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    debug_assert!(tx_type == DCT_DCT);
    let mut buf0 = [vdupq_n_s16(0); 64];
    let mut buf1 = [vdupq_n_s16(0); 256];
    for i in 0..4 {
        load_buffer_s16_x8::<64>(input, 8 * i, stride, false, &mut buf0);
        fdct8x64_neon(&mut buf0, 13);
        shift_right_2_round_s16_x8_in_place(&mut buf0);
        for j in 0..4 {
            transpose_s16_8x8(array_ref(&buf0, j * 8), array_mut(&mut buf1, j * 32 + 8 * i));
        }
    }
    for i in 0..4 {
        let mut bufA = [vdupq_n_s32(0); 32];
        let mut bufB = [vdupq_n_s32(0); 32];
        let buf: &[int16x8_t; 32] = array_ref(&buf1, 32 * i);
        for j in 0..32 {
            bufA[j] = vmovl_s16(vget_low_s16(buf[j]));
            bufB[j] = vmovl_s16(vget_high_s16(buf[j]));
        }
        fdct32_neon(&mut bufA, 11);
        fdct32_neon(&mut bufB, 11);
        shift_right_2_round_s32_x4_in_place(array_mut::<_, 32>(&mut bufA, 0));
        shift_right_2_round_s32_x4_in_place(array_mut::<_, 32>(&mut bufB, 0));
        round_shift_sqrt2_s32_s32_4xn_in_place_neon(&mut bufA);
        round_shift_sqrt2_s32_s32_4xn_in_place_neon(&mut bufB);
        store_buffer_interleaved_s32_x8::<32, 32>(output, &bufA, &bufB, i);
    }
    Fallback::Done
}

fn lowbd_fwd_txfm_dims(tx_size: TX_SIZE) -> (usize, usize, usize) {
    match tx_size {
        0 => (4, 4, 16),     // TX_4X4
        1 => (8, 8, 64),     // TX_8X8
        2 => (16, 16, 256),  // TX_16X16
        3 => (32, 32, 1024), // TX_32X32
        4 => (64, 64, 1024), // TX_64X64
        5 => (4, 8, 32),     // TX_4X8
        6 => (8, 4, 32),     // TX_8X4
        7 => (8, 16, 128),   // TX_8X16
        8 => (16, 8, 128),   // TX_16X8
        9 => (16, 32, 512),  // TX_16X32
        10 => (32, 16, 512), // TX_32X16
        11 => (32, 64, 1024), // TX_32X64
        12 => (64, 32, 1024), // TX_64X32
        13 => (4, 16, 64),   // TX_4X16
        14 => (16, 4, 64),   // TX_16X4
        15 => (8, 32, 256),  // TX_8X32
        16 => (32, 8, 256),  // TX_32X8
        17 => (16, 64, 512), // TX_16X64
        18 => (64, 16, 1024), // TX_64X16
        _ => unreachable!(),
    }
}

#[target_feature(enable = "neon")]
fn lowbd_fwd_txfm_dispatch(
    tx_size: TX_SIZE,
    src_slice: &[i16],
    out_slice: &mut [MaybeUninit<i32>],
    stride: usize,
    tx_type: TX_TYPE,
) -> Fallback {
    match tx_size {
        0 => lowbd_fwd_txfm2d_4x4_neon(src_slice, out_slice, stride, tx_type),
        1 => lowbd_fwd_txfm2d_8x8_neon(src_slice, out_slice, stride, tx_type),
        2 => lowbd_fwd_txfm2d_16x16_neon(src_slice, out_slice, stride, tx_type),
        3 => lowbd_fwd_txfm2d_32x32_neon(src_slice, out_slice, stride, tx_type),
        4 => lowbd_fwd_txfm2d_64x64_neon(src_slice, out_slice, stride, tx_type),
        5 => lowbd_fwd_txfm2d_4x8_neon(src_slice, out_slice, stride, tx_type),
        6 => lowbd_fwd_txfm2d_8x4_neon(src_slice, out_slice, stride, tx_type),
        7 => lowbd_fwd_txfm2d_8x16_neon(src_slice, out_slice, stride, tx_type),
        8 => lowbd_fwd_txfm2d_16x8_neon(src_slice, out_slice, stride, tx_type),
        9 => lowbd_fwd_txfm2d_16x32_neon(src_slice, out_slice, stride, tx_type),
        10 => lowbd_fwd_txfm2d_32x16_neon(src_slice, out_slice, stride, tx_type),
        11 => lowbd_fwd_txfm2d_32x64_neon(src_slice, out_slice, stride, tx_type),
        12 => lowbd_fwd_txfm2d_64x32_neon(src_slice, out_slice, stride, tx_type),
        13 => lowbd_fwd_txfm2d_4x16_neon(src_slice, out_slice, stride, tx_type),
        14 => lowbd_fwd_txfm2d_16x4_neon(src_slice, out_slice, stride, tx_type),
        15 => lowbd_fwd_txfm2d_8x32_neon(src_slice, out_slice, stride, tx_type),
        16 => lowbd_fwd_txfm2d_32x8_neon(src_slice, out_slice, stride, tx_type),
        17 => lowbd_fwd_txfm2d_16x64_neon(src_slice, out_slice, stride, tx_type),
        18 => lowbd_fwd_txfm2d_64x16_neon(src_slice, out_slice, stride, tx_type),
        _ => unreachable!(),
    }
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam` with
// `tx_size < TX_SIZES_ALL`, `diff_stride >= w`, `src_diff` points to `h`
// readable rows of `w` `i16` residuals at `diff_stride`, and `coeff` points to
// the transform's writable (possibly uninitialized) `tran_low_t` output buffer
// (1024 elements for 64x16, `w.min(32) * h.min(32)` for all other sizes) not
// aliasing `src_diff`.
pub unsafe extern "C-unwind" fn av1_lowbd_fwd_txfm_neon(
    src_diff: *const i16,
    coeff: *mut tran_low_t,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    let param = &*txfm_param;
    if param.lossless != 0 && param.tx_size == TX_4X4 {
        av1_lowbd_fwd_txfm_c(src_diff, coeff, diff_stride, txfm_param);
        return;
    }
    let (w, h, out_len) = lowbd_fwd_txfm_dims(param.tx_size);
    let stride = diff_stride as usize;
    let src_slice = core::slice::from_raw_parts(src_diff, (h - 1) * stride + w);
    let out_slice = core::slice::from_raw_parts_mut(coeff.cast::<MaybeUninit<i32>>(), out_len);
    match lowbd_fwd_txfm_dispatch(param.tx_size, src_slice, out_slice, stride, param.tx_type) {
        Fallback::Done => {}
        Fallback::C16x32 => {
            av1_fwd_txfm2d_16x32_c(src_diff, coeff, diff_stride, param.tx_type, param.bd);
        }
        Fallback::C32x16 => {
            av1_fwd_txfm2d_32x16_c(src_diff, coeff, diff_stride, param.tx_type, param.bd);
        }
        Fallback::C32x32 => {
            av1_fwd_txfm2d_32x32_c(src_diff, coeff, diff_stride, param.tx_type, param.bd);
        }
    }
}
