/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Translated by hand from upstream/aom/av1/common/arm/av1_inv_txfm_neon.c and
// the static items of av1_inv_txfm_neon.h (ADR 0056). Intrinsic sequences,
// helper structure, and names follow the original; only the AOM_ARCH_AARCH64
// branches are retained. Value-based NEON intrinsics and all 1D/2D transform
// cores run in safe Rust over fixed-size arrays; `unsafe` is confined to
// raw-pointer boundary loads/stores and calls into external `unsafe fn`s
// (`av1_inv_txfm_add_c`).
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut, unused_parens)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::aom_dsp::aom_dsp_common::AOMMIN;
use crate::av1::common::av1_inv_txfm1d::{
    iadst16, iadst4, iadst8, idct16, idct4, idct8, iidentity16, iidentity4, iidentity8,
};
use crate::av1::common::av1_inv_txfm2d::av1_inv_txfm_shift_ls;
use crate::av1::common::av1_txfm::{
    cospi_slice, flip_cfg, get_rect_tx_log_ratio, get_txh_idx, get_txw_idx,
};
use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::common::idct::av1_inv_txfm_add_c;
use crate::simd::aom_dsp__arm__mem_neon::{
    expect_dims_mut, ld_u8x16, load_u8x8, row_mut_arr, st_u8x16, st_u8x8, Plane2DMut,
};
use crate::simd::aom_dsp__arm__transpose_neon::transpose_arrays_s16_8x8;
use crate::simd::av1__common__arm__av1_txfm_neon::{load_s32x4, round_shift_array_slice};
use crate::simd::av1__common__inv_txfm_tables::{
    av1_eob_to_eobxy_default, eob_fill, hitx_1d_tab, lowbd_txfm_all_1d_zeros_idx,
    tx_size_wide_log2_eob, vitx_1d_tab,
};
use crate::types::{TxfmParam, tran_low_t};
use core::arch::aarch64::*;

// ---------------------------------------------------------------------------
// Header items used by the original translation unit: constants, types, and a
// few helpers that are written differently here. The tables and the other
// functions come from the modules imported above.

// av1/common/enums.h
type TX_TYPE = u8;
type TX_SIZE = u8;

const TX_4X4: i32 = 0;
const TX_8X8: i32 = 1;
const TX_16X16: i32 = 2;
const TX_32X32: i32 = 3;
const TX_64X64: i32 = 4;
const TX_4X8: i32 = 5;
const TX_8X4: i32 = 6;
const TX_8X16: i32 = 7;
const TX_16X8: i32 = 8;
const TX_16X32: i32 = 9;
const TX_32X16: i32 = 10;
const TX_32X64: i32 = 11;
const TX_64X32: i32 = 12;
const TX_4X16: i32 = 13;
const TX_16X4: i32 = 14;
const TX_8X32: i32 = 15;
const TX_32X8: i32 = 16;
const TX_16X64: i32 = 17;
const TX_64X16: i32 = 18;
const TX_SIZES: usize = 5;

const DCT_DCT: i32 = 0;
const ADST_DCT: i32 = 1;
const DCT_ADST: i32 = 2;
const ADST_ADST: i32 = 3;
const FLIPADST_DCT: i32 = 4;
const DCT_FLIPADST: i32 = 5;
const FLIPADST_FLIPADST: i32 = 6;
const ADST_FLIPADST: i32 = 7;
const FLIPADST_ADST: i32 = 8;
const IDTX: i32 = 9;
const V_DCT: i32 = 10;
const H_DCT: i32 = 11;
const V_ADST: i32 = 12;
const H_ADST: i32 = 13;
const V_FLIPADST: i32 = 14;
const H_FLIPADST: i32 = 15;
const TX_TYPES: usize = 16;

// av1/common/av1_inv_txfm1d_cfg.h
const INV_COS_BIT: i32 = 12;

// av1/common/av1_txfm.h
const NewSqrt2Bits: i32 = 12;
// 2^12 / sqrt(2)
const NewInvSqrt2: i32 = 2896;
const MAX_TXFM_STAGE_NUM: usize = 12;

#[inline(always)]
fn round_shift(value: i64, bit: i32) -> i32 {
    debug_assert!(bit >= 1);
    ((value + (1i64 << (bit - 1))) >> bit) as i32
}

// av1/common/av1_inv_txfm1d.h
#[inline(always)]
fn clamp_value(value: i32, bit: i8) -> i32 {
    if bit as i32 <= 0 {
        return value; // Do nothing for invalid clamp bit.
    }
    let max_value: i64 = (1i64 << (bit as i32 - 1)) - 1;
    let min_value: i64 = -(1i64 << (bit as i32 - 1));
    clamp64(value as i64, min_value, max_value) as i32
}

// aom_dsp/aom_dsp_common.h
#[inline(always)]
fn clamp64(value: i64, low: i64, high: i64) -> i64 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

#[inline(always)]
fn clip_pixel(val: i32) -> u8 {
    (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8
}

// av1/common/arm/av1_inv_txfm_neon.h
type transform_1d_neon = Option<fn(&[i32], &mut [i32], i8, &[i8])>;

#[inline(always)]
fn get_eobx_eoby_scan_default(tx_size: TX_SIZE, eob: i32) -> (i32, i32) {
    if eob == 1 {
        return (0, 0);
    }

    let tx_w_log2: i32 = tx_size_wide_log2_eob[tx_size as usize];
    let eob_row: i32 = (eob - 1) >> tx_w_log2;
    let eobxy: i32 = av1_eob_to_eobxy_default[tx_size as usize][eob_row as usize] as i32;
    (eobxy & 0xFF, eobxy >> 8)
}

#[inline(always)]
fn get_eobx_eoby_scan_v_identity(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let eoby_max: i32 = AOMMIN(32, txfm_size_row) - 1;
    let eobx = eob / (eoby_max + 1);
    let eoby = if eob >= eoby_max { eoby_max } else { eob_fill[eob as usize] };
    (eobx, eoby)
}

#[inline(always)]
fn get_eobx_eoby_scan_h_identity(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let eobx_max: i32 = AOMMIN(32, txfm_size_col) - 1;
    let eobx = if eob >= eobx_max { eobx_max } else { eob_fill[eob as usize] };
    let temp_eoby: i32 = eob / (eobx_max + 1);
    debug_assert!(temp_eoby < 32);
    let eoby = eob_fill[temp_eoby as usize];
    (eobx, eoby)
}

// ---------------------------------------------------------------------------

#[inline]
#[target_feature(enable = "neon")]
fn transpose_s16_8x8(src: &[int16x8_t; 8], dst: &mut [int16x8_t; 8]) {
    transpose_arrays_s16_8x8(src, dst);
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_get_recon_16x16_neon(
    pred: uint8x16_t,
    res0: int16x8_t,
    res1: int16x8_t,
) -> uint8x16_t {
    let mut temp_output0 = vreinterpretq_s16_u16(vmovl_u8(vget_low_u8(pred)));
    temp_output0 = vaddq_s16(temp_output0, res0);
    let mut temp_output1 = vreinterpretq_s16_u16(vmovl_u8(vget_high_u8(pred)));
    temp_output1 = vaddq_s16(temp_output1, res1);
    vcombine_u8(vqmovun_s16(temp_output0), vqmovun_s16(temp_output1))
}

#[inline]
#[target_feature(enable = "neon")]
fn btf_16_lane_0_1_neon(in0: int16x8_t, in1: int16x8_t, c: int16x4_t) -> (int16x8_t, int16x8_t) {
    let mut s0 = [
        vmull_lane_s16(vget_low_s16(in0), c, 0),
        vmull_lane_s16(vget_high_s16(in0), c, 0),
    ];
    let mut s1 = [
        vmull_lane_s16(vget_low_s16(in0), c, 1),
        vmull_lane_s16(vget_high_s16(in0), c, 1),
    ];

    s0[0] = vmlal_lane_s16(s0[0], vget_low_s16(in1), c, 1);
    s0[1] = vmlal_lane_s16(s0[1], vget_high_s16(in1), c, 1);
    s1[0] = vmlsl_lane_s16(s1[0], vget_low_s16(in1), c, 0);
    s1[1] = vmlsl_lane_s16(s1[1], vget_high_s16(in1), c, 0);

    let t0 = vcombine_s16(vrshrn_n_s32(s0[0], INV_COS_BIT), vrshrn_n_s32(s0[1], INV_COS_BIT));
    let t1 = vcombine_s16(vrshrn_n_s32(s1[0], INV_COS_BIT), vrshrn_n_s32(s1[1], INV_COS_BIT));
    (t0, t1)
}

#[inline]
#[target_feature(enable = "neon")]
fn btf_16_lane_1_0_neon(in0: int16x8_t, in1: int16x8_t, c: int16x4_t) -> (int16x8_t, int16x8_t) {
    let mut s0 = [
        vmull_lane_s16(vget_low_s16(in0), c, 1),
        vmull_lane_s16(vget_high_s16(in0), c, 1),
    ];
    let mut s1 = [
        vmull_lane_s16(vget_low_s16(in0), c, 0),
        vmull_lane_s16(vget_high_s16(in0), c, 0),
    ];

    s0[0] = vmlal_lane_s16(s0[0], vget_low_s16(in1), c, 0);
    s0[1] = vmlal_lane_s16(s0[1], vget_high_s16(in1), c, 0);
    s1[0] = vmlsl_lane_s16(s1[0], vget_low_s16(in1), c, 1);
    s1[1] = vmlsl_lane_s16(s1[1], vget_high_s16(in1), c, 1);

    let t0 = vcombine_s16(vrshrn_n_s32(s0[0], INV_COS_BIT), vrshrn_n_s32(s0[1], INV_COS_BIT));
    let t1 = vcombine_s16(vrshrn_n_s32(s1[0], INV_COS_BIT), vrshrn_n_s32(s1[1], INV_COS_BIT));
    (t0, t1)
}

#[inline]
#[target_feature(enable = "neon")]
fn btf_16_lane_2_3_neon(in0: int16x8_t, in1: int16x8_t, c: int16x4_t) -> (int16x8_t, int16x8_t) {
    let mut s0 = [
        vmull_lane_s16(vget_low_s16(in0), c, 2),
        vmull_lane_s16(vget_high_s16(in0), c, 2),
    ];
    let mut s1 = [
        vmull_lane_s16(vget_low_s16(in0), c, 3),
        vmull_lane_s16(vget_high_s16(in0), c, 3),
    ];

    s0[0] = vmlal_lane_s16(s0[0], vget_low_s16(in1), c, 3);
    s0[1] = vmlal_lane_s16(s0[1], vget_high_s16(in1), c, 3);
    s1[0] = vmlsl_lane_s16(s1[0], vget_low_s16(in1), c, 2);
    s1[1] = vmlsl_lane_s16(s1[1], vget_high_s16(in1), c, 2);

    let t0 = vcombine_s16(vrshrn_n_s32(s0[0], INV_COS_BIT), vrshrn_n_s32(s0[1], INV_COS_BIT));
    let t1 = vcombine_s16(vrshrn_n_s32(s1[0], INV_COS_BIT), vrshrn_n_s32(s1[1], INV_COS_BIT));
    (t0, t1)
}

#[inline]
#[target_feature(enable = "neon")]
fn btf_16_neon(in0: int16x8_t, coef1: i16, coef2: i16) -> (int16x8_t, int16x8_t) {
    let s0_l = vmull_n_s16(vget_low_s16(in0), coef1);
    let s0_h = vmull_n_s16(vget_high_s16(in0), coef1);
    let s1_l = vmull_n_s16(vget_low_s16(in0), coef2);
    let s1_h = vmull_n_s16(vget_high_s16(in0), coef2);

    let t0 = vcombine_s16(vrshrn_n_s32(s0_l, INV_COS_BIT), vrshrn_n_s32(s0_h, INV_COS_BIT));
    let t1 = vcombine_s16(vrshrn_n_s32(s1_l, INV_COS_BIT), vrshrn_n_s32(s1_h, INV_COS_BIT));
    (t0, t1)
}

#[inline]
#[target_feature(enable = "neon")]
fn btf_16_lane_3_2_neon(in0: int16x8_t, in1: int16x8_t, c: int16x4_t) -> (int16x8_t, int16x8_t) {
    let mut s0 = [
        vmull_lane_s16(vget_low_s16(in0), c, 3),
        vmull_lane_s16(vget_high_s16(in0), c, 3),
    ];
    let mut s1 = [
        vmull_lane_s16(vget_low_s16(in0), c, 2),
        vmull_lane_s16(vget_high_s16(in0), c, 2),
    ];

    s0[0] = vmlal_lane_s16(s0[0], vget_low_s16(in1), c, 2);
    s0[1] = vmlal_lane_s16(s0[1], vget_high_s16(in1), c, 2);
    s1[0] = vmlsl_lane_s16(s1[0], vget_low_s16(in1), c, 3);
    s1[1] = vmlsl_lane_s16(s1[1], vget_high_s16(in1), c, 3);

    let t0 = vcombine_s16(vrshrn_n_s32(s0[0], INV_COS_BIT), vrshrn_n_s32(s0[1], INV_COS_BIT));
    let t1 = vcombine_s16(vrshrn_n_s32(s1[0], INV_COS_BIT), vrshrn_n_s32(s1[1], INV_COS_BIT));
    (t0, t1)
}

#[inline]
#[target_feature(enable = "neon")]
fn btf_16_half_neon(x0: int16x8_t, x1: int16x8_t, c: int16x4_t) -> (int16x8_t, int16x8_t) {
    // Don't add/sub before multiply, which will overflow in iadst8.
    let x0_lo: int32x4_t = vmull_lane_s16(vget_low_s16(x0), c, 0);
    let x0_hi: int32x4_t = vmull_lane_s16(vget_high_s16(x0), c, 0);
    let x1_lo: int32x4_t = vmull_lane_s16(vget_low_s16(x1), c, 0);
    let x1_hi: int32x4_t = vmull_lane_s16(vget_high_s16(x1), c, 0);

    let t0_0 = vaddq_s32(x0_lo, x1_lo);
    let t0_1 = vaddq_s32(x0_hi, x1_hi);
    let t1_0 = vsubq_s32(x0_lo, x1_lo);
    let t1_1 = vsubq_s32(x0_hi, x1_hi);

    (
        vcombine_s16(vrshrn_n_s32(t0_0, INV_COS_BIT), vrshrn_n_s32(t0_1, INV_COS_BIT)),
        vcombine_s16(vrshrn_n_s32(t1_0, INV_COS_BIT), vrshrn_n_s32(t1_1, INV_COS_BIT)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn set_s16x4_neon(c0: i16, c1: i16, c2: i16, c3: i16) -> int16x4_t {
    let mut val: int16x4_t = vdup_n_s16(c0);
    val = vset_lane_s16(c1, val, 1);
    val = vset_lane_s16(c2, val, 2);
    val = vset_lane_s16(c3, val, 3);
    val
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst8_neon(buf: &mut [int16x8_t; 8], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);

    let c0: int16x4_t = set_s16x4_neon(((cospi[4] as i16) as i16), ((cospi[60] as i16) as i16), ((cospi[20] as i16) as i16), ((cospi[44] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[36] as i16) as i16), ((cospi[28] as i16) as i16), ((cospi[52] as i16) as i16), ((cospi[12] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    let mut x: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    let mut s0: int16x8_t = vdupq_n_s16(0);
    let mut s1: int16x8_t = vdupq_n_s16(0);
    let mut s2: int16x8_t = vdupq_n_s16(0);
    let mut s3: int16x8_t = vdupq_n_s16(0);
    let mut s4: int16x8_t = vdupq_n_s16(0);
    let mut s5: int16x8_t = vdupq_n_s16(0);
    let mut s6: int16x8_t = vdupq_n_s16(0);
    let mut s7: int16x8_t = vdupq_n_s16(0);

    // Stage 1
    x[0] = buf[7];
    x[1] = buf[0];
    x[2] = buf[5];
    x[3] = buf[2];
    x[4] = buf[3];
    x[5] = buf[4];
    x[6] = buf[1];
    x[7] = buf[6];

    // Stage 2
    (s0, s1) = btf_16_lane_0_1_neon(x[0], x[1], c0);
    (s2, s3) = btf_16_lane_2_3_neon(x[2], x[3], c0);
    (s4, s5) = btf_16_lane_0_1_neon(x[4], x[5], c1);
    (s6, s7) = btf_16_lane_2_3_neon(x[6], x[7], c1);

    // Stage 3
    x[0] = vqaddq_s16(s0, s4);
    x[1] = vqaddq_s16(s1, s5);
    x[2] = vqaddq_s16(s2, s6);
    x[3] = vqaddq_s16(s3, s7);
    x[4] = vqsubq_s16(s0, s4);
    x[5] = vqsubq_s16(s1, s5);
    x[6] = vqsubq_s16(s2, s6);
    x[7] = vqsubq_s16(s3, s7);

    // Stage 4
    s0 = x[0];
    s1 = x[1];
    s2 = x[2];
    s3 = x[3];
    (s4, s5) = btf_16_lane_2_3_neon(x[4], x[5], c2);
    (s7, s6) = btf_16_lane_3_2_neon(x[7], x[6], c2);

    // Stage 5
    x[0] = vqaddq_s16(s0, s2);
    x[1] = vqaddq_s16(s1, s3);
    x[2] = vqsubq_s16(s0, s2);
    x[3] = vqsubq_s16(s1, s3);
    x[4] = vqaddq_s16(s4, s6);
    x[5] = vqaddq_s16(s5, s7);
    x[6] = vqsubq_s16(s4, s6);
    x[7] = vqsubq_s16(s5, s7);

    // stage 6
    (x[2], x[3]) = btf_16_half_neon(x[2], x[3], c2);
    (x[6], x[7]) = btf_16_half_neon(x[6], x[7], c2);

    // Stage 7
    buf[0] = x[0];
    buf[1] = vqnegq_s16(x[4]);
    buf[2] = x[6];
    buf[3] = vqnegq_s16(x[2]);
    buf[4] = x[3];
    buf[5] = vqnegq_s16(x[7]);
    buf[6] = x[5];
    buf[7] = vqnegq_s16(x[1]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst8_low1_neon(buf: &mut [int16x8_t; 8], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let c2: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    let mut x: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    let mut s0: int16x8_t = vdupq_n_s16(0);
    let mut s1: int16x8_t = vdupq_n_s16(0);
    let mut s4: int16x8_t = vdupq_n_s16(0);
    let mut s5: int16x8_t = vdupq_n_s16(0);

    // Stage 1
    x[1] = buf[0];

    // Stage 2

    (s0, s1) = btf_16_neon(x[1], (cospi[60] as i16), -(cospi[4] as i16));

    // Stage 3
    x[0] = s0;
    x[1] = s1;
    x[4] = s0;
    x[5] = s1;

    // Stage 4
    s0 = x[0];
    s1 = x[1];
    (s4, s5) = btf_16_lane_2_3_neon(x[4], x[5], c2);

    // Stage 5
    x[0] = s0;
    x[1] = s1;
    x[2] = s0;
    x[3] = s1;
    x[4] = s4;
    x[5] = s5;
    x[6] = s4;
    x[7] = s5;

    // stage 6
    (x[2], x[3]) = btf_16_half_neon(x[2], x[3], c2);
    (x[6], x[7]) = btf_16_half_neon(x[6], x[7], c2);

    // Stage 7
    buf[0] = x[0];
    buf[1] = vqnegq_s16(x[4]);
    buf[2] = x[6];
    buf[3] = vqnegq_s16(x[2]);
    buf[4] = x[3];
    buf[5] = vqnegq_s16(x[7]);
    buf[6] = x[5];
    buf[7] = vqnegq_s16(x[1]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct8_neon(buf: &mut [int16x8_t; 8], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    let mut step2: [int16x8_t; 8] = [vdupq_n_s16(0); 8];
    let c0: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    // stage 2
    (step1[7], step1[4]) = btf_16_lane_0_1_neon(buf[1], buf[7], c0);
    (step1[6], step1[5]) = btf_16_lane_2_3_neon(buf[5], buf[3], c0);

    // stage 3
    (step2[0], step2[1]) = btf_16_lane_0_1_neon(buf[0], buf[4], c1);
    (step2[3], step2[2]) = btf_16_lane_2_3_neon(buf[2], buf[6], c1);
    step2[4] = vqaddq_s16(step1[4], step1[5]);
    step2[5] = vqsubq_s16(step1[4], step1[5]);
    step2[6] = vqsubq_s16(step1[7], step1[6]);
    step2[7] = vqaddq_s16(step1[7], step1[6]);

    // stage 4
    step1[0] = vqaddq_s16(step2[0], step2[3]);
    step1[1] = vqaddq_s16(step2[1], step2[2]);
    step1[2] = vqsubq_s16(step2[1], step2[2]);
    step1[3] = vqsubq_s16(step2[0], step2[3]);
    (step1[6], step1[5]) = btf_16_lane_0_1_neon(step2[6], step2[5], c1);

    // stage 5
    buf[0] = vqaddq_s16(step1[0], step2[7]);
    buf[1] = vqaddq_s16(step1[1], step1[6]);
    buf[2] = vqaddq_s16(step1[2], step1[5]);
    buf[3] = vqaddq_s16(step1[3], step2[4]);
    buf[4] = vqsubq_s16(step1[3], step2[4]);
    buf[5] = vqsubq_s16(step1[2], step1[5]);
    buf[6] = vqsubq_s16(step1[1], step1[6]);
    buf[7] = vqsubq_s16(step1[0], step2[7]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct8_low1_neon(buf: &mut [int16x8_t; 8], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: int16x8_t = vdupq_n_s16(0);
    let mut t32: [int32x4_t; 2] = [vdupq_n_s32(0); 2];

    // stage 1
    // stage 2
    // stage 3
    t32[0] = vmull_n_s16(vget_low_s16(buf[0]), ((cospi[32] as i16) as i16));
    t32[1] = vmull_n_s16(vget_high_s16(buf[0]), ((cospi[32] as i16) as i16));

    step1 = vcombine_s16(vrshrn_n_s32(t32[0], INV_COS_BIT), vrshrn_n_s32(t32[1], INV_COS_BIT));

    // stage 4
    // stage 5
    buf[0] = step1;
    buf[1] = step1;
    buf[2] = step1;
    buf[3] = step1;
    buf[4] = step1;
    buf[5] = step1;
    buf[6] = step1;
    buf[7] = step1;
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_array_16_neon(arr: &mut [int16x8_t], bit: i32) {
    debug_assert!(arr.len() % 4 == 0);
    if bit == 0 {
        return;
    }
    let dup_bits_n_16x8: int16x8_t = vdupq_n_s16((-bit) as i16);
    for elem in arr.iter_mut() {
        *elem = vrshlq_s16(*elem, dup_bits_n_16x8);
    }
}

#[inline(always)]
fn flip_buf_ud_8_neon(input: &mut [int16x8_t; 8]) {
    input.reverse();
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_32bit_to_16bit_neon<const STRIDE: usize>(
    input: &[i32],
    strip_idx: usize,
    a: &mut [int16x8_t],
) {
    let strip_idx = strip_idx.min(STRIDE / 8 - 1);
    for (dst, col) in a.iter_mut().zip(input.chunks_exact(STRIDE)) {
        let strip: &[i32; 8] = &col.as_chunks::<8>().0[strip_idx];
        let (lanes, _) = strip.as_chunks::<4>();
        *dst = vcombine_s16(
            vmovn_s32(load_s32x4(&lanes[0])),
            vmovn_s32(load_s32x4(&lanes[1])),
        );
    }
}

static sqrt_2_list: [i16; TX_SIZES] = [5793, 2 * 4096, 2 * 5793, 4 * 4096, 4 * 5793];

#[inline]
#[target_feature(enable = "neon")]
fn identity_txfm_round_neon(buf: &mut [int16x8_t], txw_idx: i32, bit: i32) {
    let dup_bits_n_32x4: int32x4_t = vdupq_n_s32(-bit);
    let scale: int16x4_t = vdup_n_s16(sqrt_2_list[txw_idx as usize]);
    for elem in buf.iter_mut() {
        let temp_out_low: int32x4_t = vmull_s16(vget_low_s16(*elem), scale);
        let temp_out_high: int32x4_t = vmull_s16(vget_high_s16(*elem), scale);
        let low_i32 = vrshlq_s32(vrshrq_n_s32(temp_out_low, 12), dup_bits_n_32x4);
        let high_i32 = vrshlq_s32(vrshrq_n_s32(temp_out_high, 12), dup_bits_n_32x4);
        let low_i16 = vqmovn_s32(low_i32);
        let high_i16 = vqmovn_s32(high_i32);
        *elem = vcombine_s16(low_i16, high_i16);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_for_rect(buf: &mut [int16x8_t]) {
    for elem in buf.iter_mut() {
        let out_low = vmull_n_s16(vget_low_s16(*elem), NewInvSqrt2 as i16);
        let out_high = vmull_n_s16(vget_high_s16(*elem), NewInvSqrt2 as i16);
        let low = vqrshrn_n_s32(out_low, NewSqrt2Bits);
        let high = vqrshrn_n_s32(out_high, NewSqrt2Bits);
        *elem = vcombine_s16(low, high);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct16_low1_neon(buf: &mut [int16x8_t; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: int16x8_t = vdupq_n_s16(0);
    let mut t32: [int32x4_t; 2] = [vdupq_n_s32(0); 2];

    // stage 4

    t32[0] = vmull_n_s16(vget_low_s16(buf[0]), (cospi[32] as i16));
    t32[1] = vmull_n_s16(vget_high_s16(buf[0]), (cospi[32] as i16));
    step1 = vcombine_s16(vrshrn_n_s32(t32[0], INV_COS_BIT), vrshrn_n_s32(t32[1], INV_COS_BIT));

    // stage 6
    // stage 7
    buf[0] = step1;
    buf[1] = step1;
    buf[2] = step1;
    buf[3] = step1;
    buf[4] = step1;
    buf[5] = step1;
    buf[6] = step1;
    buf[7] = step1;
    buf[8] = step1;
    buf[9] = step1;
    buf[10] = step1;
    buf[11] = step1;
    buf[12] = step1;
    buf[13] = step1;
    buf[14] = step1;
    buf[15] = step1;
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct16_neon(buf: &mut [int16x8_t; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let mut step2: [int16x8_t; 16] = [vdupq_n_s16(0); 16];

    let c0: int16x4_t = set_s16x4_neon(((cospi[4] as i16) as i16), ((cospi[60] as i16) as i16), ((cospi[36] as i16) as i16), ((cospi[28] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[20] as i16) as i16), ((cospi[44] as i16) as i16), ((cospi[52] as i16) as i16), ((cospi[12] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c3: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));
    let c4: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));
    // stage 2

    (step2[15], step2[8]) = btf_16_lane_0_1_neon(buf[1], buf[15], c0);
    (step2[14], step2[9]) = btf_16_lane_2_3_neon(buf[9], buf[7], c0);
    (step2[13], step2[10]) = btf_16_lane_0_1_neon(buf[5], buf[11], c1);
    (step2[12], step2[11]) = btf_16_lane_2_3_neon(buf[13], buf[3], c1);

    step2[0] = buf[0];
    step2[1] = buf[8];
    step2[2] = buf[4];
    step2[3] = buf[12];
    step2[4] = buf[2];
    step2[5] = buf[10];
    step2[6] = buf[6];
    step2[7] = buf[14];

    // stage 3

    (step1[7], step1[4]) = btf_16_lane_0_1_neon(step2[4], step2[7], c2);
    (step1[6], step1[5]) = btf_16_lane_2_3_neon(step2[5], step2[6], c2);

    step1[0] = step2[0];
    step1[1] = step2[1];
    step1[2] = step2[2];
    step1[3] = step2[3];
    step1[8] = vqaddq_s16(step2[8], step2[9]);
    step1[9] = vqsubq_s16(step2[8], step2[9]);
    step1[10] = vqsubq_s16(step2[11], step2[10]);
    step1[11] = vqaddq_s16(step2[11], step2[10]);
    step1[12] = vqaddq_s16(step2[12], step2[13]);
    step1[13] = vqsubq_s16(step2[12], step2[13]);
    step1[14] = vqsubq_s16(step2[15], step2[14]);
    step1[15] = vqaddq_s16(step2[15], step2[14]);

    // stage 4

    (step2[0], step2[1]) = btf_16_lane_0_1_neon(step1[0], step1[1], c3);
    (step2[3], step2[2]) = btf_16_lane_2_3_neon(step1[2], step1[3], c3);
    (step2[14], step2[9]) = btf_16_lane_2_3_neon(step1[14], step1[9], c3);
    (step2[10], step2[13]) = btf_16_lane_3_2_neon(step1[10], step1[13], c4);

    step2[4] = vqaddq_s16(step1[4], step1[5]);
    step2[5] = vqsubq_s16(step1[4], step1[5]);
    step2[6] = vqsubq_s16(step1[7], step1[6]);
    step2[7] = vqaddq_s16(step1[7], step1[6]);
    step2[8] = step1[8];
    step2[11] = step1[11];
    step2[12] = step1[12];
    step2[15] = step1[15];

    // stage 5

    (step1[6], step1[5]) = btf_16_lane_0_1_neon(step2[6], step2[5], c3);

    step1[0] = vqaddq_s16(step2[0], step2[3]);
    step1[1] = vqaddq_s16(step2[1], step2[2]);
    step1[2] = vqsubq_s16(step2[1], step2[2]);
    step1[3] = vqsubq_s16(step2[0], step2[3]);
    step1[4] = step2[4];
    step1[7] = step2[7];
    step1[8] = vqaddq_s16(step2[8], step2[11]);
    step1[9] = vqaddq_s16(step2[9], step2[10]);
    step1[10] = vqsubq_s16(step2[9], step2[10]);
    step1[11] = vqsubq_s16(step2[8], step2[11]);
    step1[12] = vqsubq_s16(step2[15], step2[12]);
    step1[13] = vqsubq_s16(step2[14], step2[13]);
    step1[14] = vqaddq_s16(step2[14], step2[13]);
    step1[15] = vqaddq_s16(step2[15], step2[12]);

    // stage 6

    (step2[13], step2[10]) = btf_16_lane_0_1_neon(step1[13], step1[10], c3);
    (step2[12], step2[11]) = btf_16_lane_0_1_neon(step1[12], step1[11], c3);

    step2[0] = vqaddq_s16(step1[0], step1[7]);
    step2[1] = vqaddq_s16(step1[1], step1[6]);
    step2[2] = vqaddq_s16(step1[2], step1[5]);
    step2[3] = vqaddq_s16(step1[3], step1[4]);
    step2[4] = vqsubq_s16(step1[3], step1[4]);
    step2[5] = vqsubq_s16(step1[2], step1[5]);
    step2[6] = vqsubq_s16(step1[1], step1[6]);
    step2[7] = vqsubq_s16(step1[0], step1[7]);
    step2[8] = step1[8];
    step2[9] = step1[9];
    step2[14] = step1[14];
    step2[15] = step1[15];

    // stage 7
    buf[0] = vqaddq_s16(step2[0], step2[15]);
    buf[1] = vqaddq_s16(step2[1], step2[14]);
    buf[2] = vqaddq_s16(step2[2], step2[13]);
    buf[3] = vqaddq_s16(step2[3], step2[12]);
    buf[4] = vqaddq_s16(step2[4], step2[11]);
    buf[5] = vqaddq_s16(step2[5], step2[10]);
    buf[6] = vqaddq_s16(step2[6], step2[9]);
    buf[7] = vqaddq_s16(step2[7], step2[8]);
    buf[8] = vqsubq_s16(step2[7], step2[8]);
    buf[9] = vqsubq_s16(step2[6], step2[9]);
    buf[10] = vqsubq_s16(step2[5], step2[10]);
    buf[11] = vqsubq_s16(step2[4], step2[11]);
    buf[12] = vqsubq_s16(step2[3], step2[12]);
    buf[13] = vqsubq_s16(step2[2], step2[13]);
    buf[14] = vqsubq_s16(step2[1], step2[14]);
    buf[15] = vqsubq_s16(step2[0], step2[15]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct16_low8_neon(buf: &mut [int16x8_t; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let mut step2: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let c0: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));

    // stage 1
    // stage 2

    step2[0] = buf[0];
    step2[2] = buf[4];
    step2[4] = buf[2];
    step2[6] = buf[6];

    (step2[8], step2[15]) = btf_16_neon(buf[1], (cospi[60] as i16), (cospi[4] as i16));
    (step2[9], step2[14]) = btf_16_neon(buf[7], -(cospi[36] as i16), (cospi[28] as i16));
    (step2[10], step2[13]) = btf_16_neon(buf[5], (cospi[44] as i16), (cospi[20] as i16));
    (step2[11], step2[12]) = btf_16_neon(buf[3], -(cospi[52] as i16), (cospi[12] as i16));

    // stage 3

    (step1[4], step1[7]) = btf_16_neon(step2[4], (cospi[56] as i16), (cospi[8] as i16));
    (step1[5], step1[6]) = btf_16_neon(step2[6], -(cospi[40] as i16), (cospi[24] as i16));

    step1[0] = step2[0];
    step1[2] = step2[2];
    step1[8] = vqaddq_s16(step2[8], step2[9]);
    step1[9] = vqsubq_s16(step2[8], step2[9]);
    step1[10] = vqsubq_s16(step2[11], step2[10]);
    step1[11] = vqaddq_s16(step2[11], step2[10]);
    step1[12] = vqaddq_s16(step2[12], step2[13]);
    step1[13] = vqsubq_s16(step2[12], step2[13]);
    step1[14] = vqsubq_s16(step2[15], step2[14]);
    step1[15] = vqaddq_s16(step2[15], step2[14]);

    // stage 4

    (step2[0], step2[1]) = btf_16_neon(step1[0], (cospi[32] as i16), (cospi[32] as i16));
    (step2[2], step2[3]) = btf_16_neon(step1[2], (cospi[48] as i16), (cospi[16] as i16));
    (step2[14], step2[9]) = btf_16_lane_2_3_neon(step1[14], step1[9], c0);
    (step2[10], step2[13]) = btf_16_lane_3_2_neon(step1[10], step1[13], c1);

    step2[4] = vqaddq_s16(step1[4], step1[5]);
    step2[5] = vqsubq_s16(step1[4], step1[5]);
    step2[6] = vqsubq_s16(step1[7], step1[6]);
    step2[7] = vqaddq_s16(step1[7], step1[6]);
    step2[8] = step1[8];
    step2[11] = step1[11];
    step2[12] = step1[12];
    step2[15] = step1[15];

    // stage 5

    (step1[6], step1[5]) = btf_16_lane_0_1_neon(step2[6], step2[5], c0);
    step1[0] = vqaddq_s16(step2[0], step2[3]);
    step1[1] = vqaddq_s16(step2[1], step2[2]);
    step1[2] = vqsubq_s16(step2[1], step2[2]);
    step1[3] = vqsubq_s16(step2[0], step2[3]);
    step1[4] = step2[4];
    step1[7] = step2[7];
    step1[8] = vqaddq_s16(step2[8], step2[11]);
    step1[9] = vqaddq_s16(step2[9], step2[10]);
    step1[10] = vqsubq_s16(step2[9], step2[10]);
    step1[11] = vqsubq_s16(step2[8], step2[11]);
    step1[12] = vqsubq_s16(step2[15], step2[12]);
    step1[13] = vqsubq_s16(step2[14], step2[13]);
    step1[14] = vqaddq_s16(step2[14], step2[13]);
    step1[15] = vqaddq_s16(step2[15], step2[12]);

    // stage 6
    (step2[13], step2[10]) = btf_16_lane_0_1_neon(step1[13], step1[10], c0);
    (step2[12], step2[11]) = btf_16_lane_0_1_neon(step1[12], step1[11], c0);

    step2[0] = vqaddq_s16(step1[0], step1[7]);
    step2[1] = vqaddq_s16(step1[1], step1[6]);
    step2[2] = vqaddq_s16(step1[2], step1[5]);
    step2[3] = vqaddq_s16(step1[3], step1[4]);
    step2[4] = vqsubq_s16(step1[3], step1[4]);
    step2[5] = vqsubq_s16(step1[2], step1[5]);
    step2[6] = vqsubq_s16(step1[1], step1[6]);
    step2[7] = vqsubq_s16(step1[0], step1[7]);
    step2[8] = step1[8];
    step2[9] = step1[9];
    step2[14] = step1[14];
    step2[15] = step1[15];

    // stage 7

    buf[0] = vqaddq_s16(step2[0], step2[15]);
    buf[1] = vqaddq_s16(step2[1], step2[14]);
    buf[2] = vqaddq_s16(step2[2], step2[13]);
    buf[3] = vqaddq_s16(step2[3], step2[12]);
    buf[4] = vqaddq_s16(step2[4], step2[11]);
    buf[5] = vqaddq_s16(step2[5], step2[10]);
    buf[6] = vqaddq_s16(step2[6], step2[9]);
    buf[7] = vqaddq_s16(step2[7], step2[8]);
    buf[8] = vqsubq_s16(step2[7], step2[8]);
    buf[9] = vqsubq_s16(step2[6], step2[9]);
    buf[10] = vqsubq_s16(step2[5], step2[10]);
    buf[11] = vqsubq_s16(step2[4], step2[11]);
    buf[12] = vqsubq_s16(step2[3], step2[12]);
    buf[13] = vqsubq_s16(step2[2], step2[13]);
    buf[14] = vqsubq_s16(step2[1], step2[14]);
    buf[15] = vqsubq_s16(step2[0], step2[15]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst16_neon(buf: &mut [int16x8_t; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);

    let c0: int16x4_t = set_s16x4_neon(((cospi[2] as i16) as i16), ((cospi[62] as i16) as i16), ((cospi[10] as i16) as i16), ((cospi[54] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[18] as i16) as i16), ((cospi[46] as i16) as i16), ((cospi[26] as i16) as i16), ((cospi[38] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((cospi[34] as i16) as i16), ((cospi[30] as i16) as i16), ((cospi[42] as i16) as i16), ((cospi[22] as i16) as i16));
    let c3: int16x4_t = set_s16x4_neon(((cospi[50] as i16) as i16), ((cospi[14] as i16) as i16), ((cospi[58] as i16) as i16), ((cospi[6] as i16) as i16));
    let c4: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c5: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    let mut x: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let mut t: [int16x8_t; 14] = [vdupq_n_s16(0); 14];
    let mut s0: int16x8_t = vdupq_n_s16(0);
    let mut s1: int16x8_t = vdupq_n_s16(0);
    let mut s2: int16x8_t = vdupq_n_s16(0);
    let mut s3: int16x8_t = vdupq_n_s16(0);
    let mut s4: int16x8_t = vdupq_n_s16(0);
    let mut s5: int16x8_t = vdupq_n_s16(0);
    let mut s6: int16x8_t = vdupq_n_s16(0);
    let mut s7: int16x8_t = vdupq_n_s16(0);
    let mut s8: int16x8_t = vdupq_n_s16(0);
    let mut s9: int16x8_t = vdupq_n_s16(0);
    let mut s10: int16x8_t = vdupq_n_s16(0);
    let mut s11: int16x8_t = vdupq_n_s16(0);
    let mut s12: int16x8_t = vdupq_n_s16(0);
    let mut s13: int16x8_t = vdupq_n_s16(0);
    let mut s14: int16x8_t = vdupq_n_s16(0);
    let mut s15: int16x8_t = vdupq_n_s16(0);

    // Stage 1
    x[0] = buf[15];
    x[1] = buf[0];
    x[2] = buf[13];
    x[3] = buf[2];
    x[4] = buf[11];
    x[5] = buf[4];
    x[6] = buf[9];
    x[7] = buf[6];
    x[8] = buf[7];
    x[9] = buf[8];
    x[10] = buf[5];
    x[11] = buf[10];
    x[12] = buf[3];
    x[13] = buf[12];
    x[14] = buf[1];
    x[15] = buf[14];

    // Stage 2
    (s0, s1) = btf_16_lane_0_1_neon(x[0], x[1], c0);
    (s2, s3) = btf_16_lane_2_3_neon(x[2], x[3], c0);
    (s4, s5) = btf_16_lane_0_1_neon(x[4], x[5], c1);
    (s6, s7) = btf_16_lane_2_3_neon(x[6], x[7], c1);
    (s8, s9) = btf_16_lane_0_1_neon(x[8], x[9], c2);
    (s10, s11) = btf_16_lane_2_3_neon(x[10], x[11], c2);
    (s12, s13) = btf_16_lane_0_1_neon(x[12], x[13], c3);
    (s14, s15) = btf_16_lane_2_3_neon(x[14], x[15], c3);

    // Stage 3
    x[0] = vqaddq_s16(s0, s8);
    x[1] = vqaddq_s16(s1, s9);
    x[2] = vqaddq_s16(s2, s10);
    x[3] = vqaddq_s16(s3, s11);
    x[4] = vqaddq_s16(s4, s12);
    x[5] = vqaddq_s16(s5, s13);
    x[6] = vqaddq_s16(s6, s14);
    x[7] = vqaddq_s16(s7, s15);
    x[8] = vqsubq_s16(s0, s8);
    x[9] = vqsubq_s16(s1, s9);
    x[10] = vqsubq_s16(s2, s10);
    x[11] = vqsubq_s16(s3, s11);
    x[12] = vqsubq_s16(s4, s12);
    x[13] = vqsubq_s16(s5, s13);
    x[14] = vqsubq_s16(s6, s14);
    x[15] = vqsubq_s16(s7, s15);

    // Stage 4
    t[0] = x[0];
    t[1] = x[1];
    t[2] = x[2];
    t[3] = x[3];
    t[4] = x[4];
    t[5] = x[5];
    t[6] = x[6];
    t[7] = x[7];
    (s8, s9) = btf_16_lane_0_1_neon(x[8], x[9], c4);
    (s10, s11) = btf_16_lane_2_3_neon(x[10], x[11], c4);
    (s13, s12) = btf_16_lane_1_0_neon(x[13], x[12], c4);
    (s15, s14) = btf_16_lane_3_2_neon(x[15], x[14], c4);

    // Stage 5
    x[0] = vqaddq_s16(t[0], t[4]);
    x[1] = vqaddq_s16(t[1], t[5]);
    x[2] = vqaddq_s16(t[2], t[6]);
    x[3] = vqaddq_s16(t[3], t[7]);
    x[4] = vqsubq_s16(t[0], t[4]);
    x[5] = vqsubq_s16(t[1], t[5]);
    x[6] = vqsubq_s16(t[2], t[6]);
    x[7] = vqsubq_s16(t[3], t[7]);
    x[8] = vqaddq_s16(s8, s12);
    x[9] = vqaddq_s16(s9, s13);
    x[10] = vqaddq_s16(s10, s14);
    x[11] = vqaddq_s16(s11, s15);
    x[12] = vqsubq_s16(s8, s12);
    x[13] = vqsubq_s16(s9, s13);
    x[14] = vqsubq_s16(s10, s14);
    x[15] = vqsubq_s16(s11, s15);

    // stage 6
    t[0] = x[0];
    t[1] = x[1];
    t[2] = x[2];
    t[3] = x[3];
    (s4, s5) = btf_16_lane_2_3_neon(x[4], x[5], c5);
    (s7, s6) = btf_16_lane_3_2_neon(x[7], x[6], c5);
    t[8] = x[8];
    t[9] = x[9];
    t[10] = x[10];
    t[11] = x[11];
    (s12, s13) = btf_16_lane_2_3_neon(x[12], x[13], c5);
    (s15, s14) = btf_16_lane_3_2_neon(x[15], x[14], c5);

    // Stage 7
    x[0] = vqaddq_s16(t[0], t[2]);
    x[1] = vqaddq_s16(t[1], t[3]);
    x[2] = vqsubq_s16(t[0], t[2]);
    x[3] = vqsubq_s16(t[1], t[3]);
    x[4] = vqaddq_s16(s4, s6);
    x[5] = vqaddq_s16(s5, s7);
    x[6] = vqsubq_s16(s4, s6);
    x[7] = vqsubq_s16(s5, s7);
    x[8] = vqaddq_s16(t[8], t[10]);
    x[9] = vqaddq_s16(t[9], t[11]);
    x[10] = vqsubq_s16(t[8], t[10]);
    x[11] = vqsubq_s16(t[9], t[11]);
    x[12] = vqaddq_s16(s12, s14);
    x[13] = vqaddq_s16(s13, s15);
    x[14] = vqsubq_s16(s12, s14);
    x[15] = vqsubq_s16(s13, s15);

    // Stage 8
    (x[2], x[3]) = btf_16_half_neon(x[2], x[3], c5);
    (x[6], x[7]) = btf_16_half_neon(x[6], x[7], c5);
    (x[10], x[11]) = btf_16_half_neon(x[10], x[11], c5);
    (x[14], x[15]) = btf_16_half_neon(x[14], x[15], c5);

    // Stage 9
    buf[0] = x[0];
    buf[1] = vqnegq_s16(x[8]);
    buf[2] = x[12];
    buf[3] = vqnegq_s16(x[4]);
    buf[4] = x[6];
    buf[5] = vqnegq_s16(x[14]);
    buf[6] = x[10];
    buf[7] = vqnegq_s16(x[2]);
    buf[8] = x[3];
    buf[9] = vqnegq_s16(x[11]);
    buf[10] = x[15];
    buf[11] = vqnegq_s16(x[7]);
    buf[12] = x[5];
    buf[13] = vqnegq_s16(x[13]);
    buf[14] = x[9];
    buf[15] = vqnegq_s16(x[1]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst16_low1_neon(buf: &mut [int16x8_t; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let c0: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    let mut x: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let mut t: [int16x8_t; 10] = [vdupq_n_s16(0); 10];
    let mut s0: int16x8_t = vdupq_n_s16(0);
    let mut s1: int16x8_t = vdupq_n_s16(0);
    let mut s4: int16x8_t = vdupq_n_s16(0);
    let mut s5: int16x8_t = vdupq_n_s16(0);
    let mut s8: int16x8_t = vdupq_n_s16(0);
    let mut s9: int16x8_t = vdupq_n_s16(0);
    let mut s12: int16x8_t = vdupq_n_s16(0);
    let mut s13: int16x8_t = vdupq_n_s16(0);

    // Stage 1
    x[1] = buf[0];

    // Stage 2
    (s0, s1) = btf_16_neon(x[1], (cospi[62] as i16), -(cospi[2] as i16));

    // Stage 3
    x[0] = s0;
    x[1] = s1;
    x[8] = s0;
    x[9] = s1;

    // Stage 4
    t[0] = x[0];
    t[1] = x[1];
    (s8, s9) = btf_16_lane_0_1_neon(x[8], x[9], c0);

    // Stage 5
    x[0] = t[0];
    x[1] = t[1];
    x[4] = t[0];
    x[5] = t[1];
    x[8] = s8;
    x[9] = s9;
    x[12] = s8;
    x[13] = s9;

    // stage 6
    t[0] = x[0];
    t[1] = x[1];
    (s4, s5) = btf_16_lane_2_3_neon(x[4], x[5], c1);
    t[8] = x[8];
    t[9] = x[9];
    (s12, s13) = btf_16_lane_2_3_neon(x[12], x[13], c1);

    // Stage 7
    x[0] = t[0];
    x[1] = t[1];
    x[2] = t[0];
    x[3] = t[1];
    x[4] = s4;
    x[5] = s5;
    x[6] = s4;
    x[7] = s5;
    x[8] = t[8];
    x[9] = t[9];
    x[10] = t[8];
    x[11] = t[9];
    x[12] = s12;
    x[13] = s13;
    x[14] = s12;
    x[15] = s13;

    // Stage 8
    (x[2], x[3]) = btf_16_half_neon(x[2], x[3], c1);
    (x[6], x[7]) = btf_16_half_neon(x[6], x[7], c1);
    (x[10], x[11]) = btf_16_half_neon(x[10], x[11], c1);
    (x[14], x[15]) = btf_16_half_neon(x[14], x[15], c1);

    // Stage 9
    buf[0] = x[0];
    buf[1] = vqnegq_s16(x[8]);
    buf[2] = x[12];
    buf[3] = vqnegq_s16(x[4]);
    buf[4] = x[6];
    buf[5] = vqnegq_s16(x[14]);
    buf[6] = x[10];
    buf[7] = vqnegq_s16(x[2]);
    buf[8] = x[3];
    buf[9] = vqnegq_s16(x[11]);
    buf[10] = x[15];
    buf[11] = vqnegq_s16(x[7]);
    buf[12] = x[5];
    buf[13] = vqnegq_s16(x[13]);
    buf[14] = x[9];
    buf[15] = vqnegq_s16(x[1]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst16_low8_neon(buf: &mut [int16x8_t; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);

    let c0: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    let mut x: [int16x8_t; 16] = [vdupq_n_s16(0); 16];
    let mut t: [int16x8_t; 14] = [vdupq_n_s16(0); 14];
    let mut s0: int16x8_t = vdupq_n_s16(0);
    let mut s1: int16x8_t = vdupq_n_s16(0);
    let mut s2: int16x8_t = vdupq_n_s16(0);
    let mut s3: int16x8_t = vdupq_n_s16(0);
    let mut s4: int16x8_t = vdupq_n_s16(0);
    let mut s5: int16x8_t = vdupq_n_s16(0);
    let mut s6: int16x8_t = vdupq_n_s16(0);
    let mut s7: int16x8_t = vdupq_n_s16(0);
    let mut s8: int16x8_t = vdupq_n_s16(0);
    let mut s9: int16x8_t = vdupq_n_s16(0);
    let mut s10: int16x8_t = vdupq_n_s16(0);
    let mut s11: int16x8_t = vdupq_n_s16(0);
    let mut s12: int16x8_t = vdupq_n_s16(0);
    let mut s13: int16x8_t = vdupq_n_s16(0);
    let mut s14: int16x8_t = vdupq_n_s16(0);
    let mut s15: int16x8_t = vdupq_n_s16(0);

    // Stage 1
    x[1] = buf[0];
    x[3] = buf[2];
    x[5] = buf[4];
    x[7] = buf[6];
    x[8] = buf[7];
    x[10] = buf[5];
    x[12] = buf[3];
    x[14] = buf[1];

    // Stage 2
    (s0, s1) = btf_16_neon(x[1], (cospi[62] as i16), -(cospi[2] as i16));
    (s2, s3) = btf_16_neon(x[3], (cospi[54] as i16), -(cospi[10] as i16));
    (s4, s5) = btf_16_neon(x[5], (cospi[46] as i16), -(cospi[18] as i16));
    (s6, s7) = btf_16_neon(x[7], (cospi[38] as i16), -(cospi[26] as i16));

    (s8, s9) = btf_16_neon(x[8], (cospi[34] as i16), (cospi[30] as i16));
    (s10, s11) = btf_16_neon(x[10], (cospi[42] as i16), (cospi[22] as i16));
    (s12, s13) = btf_16_neon(x[12], (cospi[50] as i16), (cospi[14] as i16));
    (s14, s15) = btf_16_neon(x[14], (cospi[58] as i16), (cospi[6] as i16));

    // Stage 3
    x[0] = vqaddq_s16(s0, s8);
    x[1] = vqaddq_s16(s1, s9);
    x[2] = vqaddq_s16(s2, s10);
    x[3] = vqaddq_s16(s3, s11);
    x[4] = vqaddq_s16(s4, s12);
    x[5] = vqaddq_s16(s5, s13);
    x[6] = vqaddq_s16(s6, s14);
    x[7] = vqaddq_s16(s7, s15);
    x[8] = vqsubq_s16(s0, s8);
    x[9] = vqsubq_s16(s1, s9);
    x[10] = vqsubq_s16(s2, s10);
    x[11] = vqsubq_s16(s3, s11);
    x[12] = vqsubq_s16(s4, s12);
    x[13] = vqsubq_s16(s5, s13);
    x[14] = vqsubq_s16(s6, s14);
    x[15] = vqsubq_s16(s7, s15);

    // Stage 4
    t[0] = x[0];
    t[1] = x[1];
    t[2] = x[2];
    t[3] = x[3];
    t[4] = x[4];
    t[5] = x[5];
    t[6] = x[6];
    t[7] = x[7];
    (s8, s9) = btf_16_lane_0_1_neon(x[8], x[9], c0);
    (s10, s11) = btf_16_lane_2_3_neon(x[10], x[11], c0);
    (s13, s12) = btf_16_lane_1_0_neon(x[13], x[12], c0);
    (s15, s14) = btf_16_lane_3_2_neon(x[15], x[14], c0);

    // Stage 5
    x[0] = vqaddq_s16(t[0], t[4]);
    x[1] = vqaddq_s16(t[1], t[5]);
    x[2] = vqaddq_s16(t[2], t[6]);
    x[3] = vqaddq_s16(t[3], t[7]);
    x[4] = vqsubq_s16(t[0], t[4]);
    x[5] = vqsubq_s16(t[1], t[5]);
    x[6] = vqsubq_s16(t[2], t[6]);
    x[7] = vqsubq_s16(t[3], t[7]);
    x[8] = vqaddq_s16(s8, s12);
    x[9] = vqaddq_s16(s9, s13);
    x[10] = vqaddq_s16(s10, s14);
    x[11] = vqaddq_s16(s11, s15);
    x[12] = vqsubq_s16(s8, s12);
    x[13] = vqsubq_s16(s9, s13);
    x[14] = vqsubq_s16(s10, s14);
    x[15] = vqsubq_s16(s11, s15);

    // stage 6
    t[0] = x[0];
    t[1] = x[1];
    t[2] = x[2];
    t[3] = x[3];
    (s4, s5) = btf_16_lane_2_3_neon(x[4], x[5], c1);
    (s7, s6) = btf_16_lane_3_2_neon(x[7], x[6], c1);
    t[8] = x[8];
    t[9] = x[9];
    t[10] = x[10];
    t[11] = x[11];
    (s12, s13) = btf_16_lane_2_3_neon(x[12], x[13], c1);
    (s15, s14) = btf_16_lane_3_2_neon(x[15], x[14], c1);

    // Stage 7
    x[0] = vqaddq_s16(t[0], t[2]);
    x[1] = vqaddq_s16(t[1], t[3]);
    x[2] = vqsubq_s16(t[0], t[2]);
    x[3] = vqsubq_s16(t[1], t[3]);
    x[4] = vqaddq_s16(s4, s6);
    x[5] = vqaddq_s16(s5, s7);
    x[6] = vqsubq_s16(s4, s6);
    x[7] = vqsubq_s16(s5, s7);
    x[8] = vqaddq_s16(t[8], t[10]);
    x[9] = vqaddq_s16(t[9], t[11]);
    x[10] = vqsubq_s16(t[8], t[10]);
    x[11] = vqsubq_s16(t[9], t[11]);
    x[12] = vqaddq_s16(s12, s14);
    x[13] = vqaddq_s16(s13, s15);
    x[14] = vqsubq_s16(s12, s14);
    x[15] = vqsubq_s16(s13, s15);

    // Stage 8
    (x[2], x[3]) = btf_16_half_neon(x[2], x[3], c1);
    (x[6], x[7]) = btf_16_half_neon(x[6], x[7], c1);
    (x[10], x[11]) = btf_16_half_neon(x[10], x[11], c1);
    (x[14], x[15]) = btf_16_half_neon(x[14], x[15], c1);

    // Stage 9
    buf[0] = x[0];
    buf[1] = vqnegq_s16(x[8]);
    buf[2] = x[12];
    buf[3] = vqnegq_s16(x[4]);
    buf[4] = x[6];
    buf[5] = vqnegq_s16(x[14]);
    buf[6] = x[10];
    buf[7] = vqnegq_s16(x[2]);
    buf[8] = x[3];
    buf[9] = vqnegq_s16(x[11]);
    buf[10] = x[15];
    buf[11] = vqnegq_s16(x[7]);
    buf[12] = x[5];
    buf[13] = vqnegq_s16(x[13]);
    buf[14] = x[9];
    buf[15] = vqnegq_s16(x[1]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32_neon(buf: &mut [int16x8_t; 32], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let mut step2: [int16x8_t; 32] = [vdupq_n_s16(0); 32];

    let c0: int16x4_t = set_s16x4_neon(((cospi[2] as i16) as i16), ((cospi[62] as i16) as i16), ((cospi[34] as i16) as i16), ((cospi[30] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[18] as i16) as i16), ((cospi[46] as i16) as i16), ((cospi[50] as i16) as i16), ((cospi[14] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((cospi[10] as i16) as i16), ((cospi[54] as i16) as i16), ((cospi[42] as i16) as i16), ((cospi[22] as i16) as i16));
    let c3: int16x4_t = set_s16x4_neon(((cospi[26] as i16) as i16), ((cospi[38] as i16) as i16), ((cospi[58] as i16) as i16), ((cospi[6] as i16) as i16));
    let c4: int16x4_t = set_s16x4_neon(((cospi[4] as i16) as i16), ((cospi[60] as i16) as i16), ((cospi[36] as i16) as i16), ((cospi[28] as i16) as i16));
    let c5: int16x4_t = set_s16x4_neon(((cospi[20] as i16) as i16), ((cospi[44] as i16) as i16), ((cospi[52] as i16) as i16), ((cospi[12] as i16) as i16));
    let c6: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c7: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));
    let c8: int16x4_t = set_s16x4_neon(((-(cospi[8] as i16)) as i16), ((-(cospi[56] as i16)) as i16), ((-(cospi[40] as i16)) as i16), ((-(cospi[24] as i16)) as i16));
    let c9: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));

    // stage 2

    (step2[31], step2[16]) = btf_16_lane_0_1_neon(buf[1], buf[31], c0);
    (step2[30], step2[17]) = btf_16_lane_2_3_neon(buf[17], buf[15], c0);
    (step2[29], step2[18]) = btf_16_lane_0_1_neon(buf[9], buf[23], c1);
    (step2[28], step2[19]) = btf_16_lane_2_3_neon(buf[25], buf[7], c1);
    (step2[27], step2[20]) = btf_16_lane_0_1_neon(buf[5], buf[27], c2);
    (step2[26], step2[21]) = btf_16_lane_2_3_neon(buf[21], buf[11], c2);
    (step2[25], step2[22]) = btf_16_lane_0_1_neon(buf[13], buf[19], c3);
    (step2[24], step2[23]) = btf_16_lane_2_3_neon(buf[29], buf[3], c3);

    step2[0] = buf[0];
    step2[1] = buf[16];
    step2[2] = buf[8];
    step2[3] = buf[24];
    step2[4] = buf[4];
    step2[5] = buf[20];
    step2[6] = buf[12];
    step2[7] = buf[28];
    step2[8] = buf[2];
    step2[9] = buf[18];
    step2[10] = buf[10];
    step2[11] = buf[26];
    step2[12] = buf[6];
    step2[13] = buf[22];
    step2[14] = buf[14];
    step2[15] = buf[30];

    // stage 3

    (step1[15], step1[8]) = btf_16_lane_0_1_neon(step2[8], step2[15], c4);
    (step1[14], step1[9]) = btf_16_lane_2_3_neon(step2[9], step2[14], c4);
    (step1[13], step1[10]) = btf_16_lane_0_1_neon(step2[10], step2[13], c5);
    (step1[12], step1[11]) = btf_16_lane_2_3_neon(step2[11], step2[12], c5);

    step1[0] = step2[0];
    step1[1] = step2[1];
    step1[2] = step2[2];
    step1[3] = step2[3];
    step1[4] = step2[4];
    step1[5] = step2[5];
    step1[6] = step2[6];
    step1[7] = step2[7];

    step1[16] = vqaddq_s16(step2[16], step2[17]);
    step1[17] = vqsubq_s16(step2[16], step2[17]);
    step1[18] = vqsubq_s16(step2[19], step2[18]);
    step1[19] = vqaddq_s16(step2[19], step2[18]);
    step1[20] = vqaddq_s16(step2[20], step2[21]);
    step1[21] = vqsubq_s16(step2[20], step2[21]);
    step1[22] = vqsubq_s16(step2[23], step2[22]);
    step1[23] = vqaddq_s16(step2[23], step2[22]);
    step1[24] = vqaddq_s16(step2[24], step2[25]);
    step1[25] = vqsubq_s16(step2[24], step2[25]);
    step1[26] = vqsubq_s16(step2[27], step2[26]);
    step1[27] = vqaddq_s16(step2[27], step2[26]);
    step1[28] = vqaddq_s16(step2[28], step2[29]);
    step1[29] = vqsubq_s16(step2[28], step2[29]);
    step1[30] = vqsubq_s16(step2[31], step2[30]);
    step1[31] = vqaddq_s16(step2[31], step2[30]);

    // stage 4

    (step2[7], step2[4]) = btf_16_lane_0_1_neon(step1[4], step1[7], c6);
    (step2[6], step2[5]) = btf_16_lane_2_3_neon(step1[5], step1[6], c6);
    (step2[30], step2[17]) = btf_16_lane_0_1_neon(step1[30], step1[17], c6);
    (step2[18], step2[29]) = btf_16_lane_1_0_neon(step1[18], step1[29], c8);
    (step2[26], step2[21]) = btf_16_lane_2_3_neon(step1[26], step1[21], c6);
    (step2[22], step2[25]) = btf_16_lane_3_2_neon(step1[22], step1[25], c8);

    step2[0] = step1[0];
    step2[1] = step1[1];
    step2[2] = step1[2];
    step2[3] = step1[3];
    step2[8] = vqaddq_s16(step1[8], step1[9]);
    step2[9] = vqsubq_s16(step1[8], step1[9]);
    step2[10] = vqsubq_s16(step1[11], step1[10]);
    step2[11] = vqaddq_s16(step1[11], step1[10]);
    step2[12] = vqaddq_s16(step1[12], step1[13]);
    step2[13] = vqsubq_s16(step1[12], step1[13]);
    step2[14] = vqsubq_s16(step1[15], step1[14]);
    step2[15] = vqaddq_s16(step1[15], step1[14]);
    step2[16] = step1[16];
    step2[19] = step1[19];
    step2[20] = step1[20];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[27] = step1[27];
    step2[28] = step1[28];
    step2[31] = step1[31];

    // stage 5

    (step1[0], step1[1]) = btf_16_lane_0_1_neon(step2[0], step2[1], c7);
    (step1[3], step1[2]) = btf_16_lane_2_3_neon(step2[2], step2[3], c7);
    (step1[14], step1[9]) = btf_16_lane_2_3_neon(step2[14], step2[9], c7);
    (step1[10], step1[13]) = btf_16_lane_3_2_neon(step2[10], step2[13], c9);

    step1[4] = vqaddq_s16(step2[4], step2[5]);
    step1[5] = vqsubq_s16(step2[4], step2[5]);
    step1[6] = vqsubq_s16(step2[7], step2[6]);
    step1[7] = vqaddq_s16(step2[7], step2[6]);
    step1[8] = step2[8];
    step1[11] = step2[11];
    step1[12] = step2[12];
    step1[15] = step2[15];
    step1[16] = vqaddq_s16(step2[16], step2[19]);
    step1[17] = vqaddq_s16(step2[17], step2[18]);
    step1[18] = vqsubq_s16(step2[17], step2[18]);
    step1[19] = vqsubq_s16(step2[16], step2[19]);
    step1[20] = vqsubq_s16(step2[23], step2[20]);
    step1[21] = vqsubq_s16(step2[22], step2[21]);
    step1[22] = vqaddq_s16(step2[22], step2[21]);
    step1[23] = vqaddq_s16(step2[23], step2[20]);
    step1[24] = vqaddq_s16(step2[24], step2[27]);
    step1[25] = vqaddq_s16(step2[25], step2[26]);
    step1[26] = vqsubq_s16(step2[25], step2[26]);
    step1[27] = vqsubq_s16(step2[24], step2[27]);
    step1[28] = vqsubq_s16(step2[31], step2[28]);
    step1[29] = vqsubq_s16(step2[30], step2[29]);
    step1[30] = vqaddq_s16(step2[30], step2[29]);
    step1[31] = vqaddq_s16(step2[31], step2[28]);

    // stage 6

    (step2[6], step2[5]) = btf_16_lane_0_1_neon(step1[6], step1[5], c7);
    (step2[29], step2[18]) = btf_16_lane_2_3_neon(step1[29], step1[18], c7);
    (step2[28], step2[19]) = btf_16_lane_2_3_neon(step1[28], step1[19], c7);
    (step2[20], step2[27]) = btf_16_lane_3_2_neon(step1[20], step1[27], c9);
    (step2[21], step2[26]) = btf_16_lane_3_2_neon(step1[21], step1[26], c9);

    step2[0] = vqaddq_s16(step1[0], step1[3]);
    step2[1] = vqaddq_s16(step1[1], step1[2]);
    step2[2] = vqsubq_s16(step1[1], step1[2]);
    step2[3] = vqsubq_s16(step1[0], step1[3]);
    step2[4] = step1[4];
    step2[7] = step1[7];
    step2[8] = vqaddq_s16(step1[8], step1[11]);
    step2[9] = vqaddq_s16(step1[9], step1[10]);
    step2[10] = vqsubq_s16(step1[9], step1[10]);
    step2[11] = vqsubq_s16(step1[8], step1[11]);
    step2[12] = vqsubq_s16(step1[15], step1[12]);
    step2[13] = vqsubq_s16(step1[14], step1[13]);
    step2[14] = vqaddq_s16(step1[14], step1[13]);
    step2[15] = vqaddq_s16(step1[15], step1[12]);
    step2[16] = step1[16];
    step2[17] = step1[17];
    step2[22] = step1[22];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[25] = step1[25];
    step2[30] = step1[30];
    step2[31] = step1[31];

    // stage 7

    (step1[13], step1[10]) = btf_16_lane_0_1_neon(step2[13], step2[10], c7);
    (step1[12], step1[11]) = btf_16_lane_0_1_neon(step2[12], step2[11], c7);

    step1[0] = vqaddq_s16(step2[0], step2[7]);
    step1[1] = vqaddq_s16(step2[1], step2[6]);
    step1[2] = vqaddq_s16(step2[2], step2[5]);
    step1[3] = vqaddq_s16(step2[3], step2[4]);
    step1[4] = vqsubq_s16(step2[3], step2[4]);
    step1[5] = vqsubq_s16(step2[2], step2[5]);
    step1[6] = vqsubq_s16(step2[1], step2[6]);
    step1[7] = vqsubq_s16(step2[0], step2[7]);
    step1[8] = step2[8];
    step1[9] = step2[9];
    step1[14] = step2[14];
    step1[15] = step2[15];
    step1[16] = vqaddq_s16(step2[16], step2[23]);
    step1[17] = vqaddq_s16(step2[17], step2[22]);
    step1[18] = vqaddq_s16(step2[18], step2[21]);
    step1[19] = vqaddq_s16(step2[19], step2[20]);
    step1[20] = vqsubq_s16(step2[19], step2[20]);
    step1[21] = vqsubq_s16(step2[18], step2[21]);
    step1[22] = vqsubq_s16(step2[17], step2[22]);
    step1[23] = vqsubq_s16(step2[16], step2[23]);
    step1[24] = vqsubq_s16(step2[31], step2[24]);
    step1[25] = vqsubq_s16(step2[30], step2[25]);
    step1[26] = vqsubq_s16(step2[29], step2[26]);
    step1[27] = vqsubq_s16(step2[28], step2[27]);
    step1[28] = vqaddq_s16(step2[27], step2[28]);
    step1[29] = vqaddq_s16(step2[26], step2[29]);
    step1[30] = vqaddq_s16(step2[25], step2[30]);
    step1[31] = vqaddq_s16(step2[24], step2[31]);

    // stage 8

    (step2[27], step2[20]) = btf_16_lane_0_1_neon(step1[27], step1[20], c7);
    (step2[26], step2[21]) = btf_16_lane_0_1_neon(step1[26], step1[21], c7);
    (step2[25], step2[22]) = btf_16_lane_0_1_neon(step1[25], step1[22], c7);
    (step2[24], step2[23]) = btf_16_lane_0_1_neon(step1[24], step1[23], c7);

    step2[0] = vqaddq_s16(step1[0], step1[15]);
    step2[1] = vqaddq_s16(step1[1], step1[14]);
    step2[2] = vqaddq_s16(step1[2], step1[13]);
    step2[3] = vqaddq_s16(step1[3], step1[12]);
    step2[4] = vqaddq_s16(step1[4], step1[11]);
    step2[5] = vqaddq_s16(step1[5], step1[10]);
    step2[6] = vqaddq_s16(step1[6], step1[9]);
    step2[7] = vqaddq_s16(step1[7], step1[8]);
    step2[8] = vqsubq_s16(step1[7], step1[8]);
    step2[9] = vqsubq_s16(step1[6], step1[9]);
    step2[10] = vqsubq_s16(step1[5], step1[10]);
    step2[11] = vqsubq_s16(step1[4], step1[11]);
    step2[12] = vqsubq_s16(step1[3], step1[12]);
    step2[13] = vqsubq_s16(step1[2], step1[13]);
    step2[14] = vqsubq_s16(step1[1], step1[14]);
    step2[15] = vqsubq_s16(step1[0], step1[15]);
    step2[16] = step1[16];
    step2[17] = step1[17];
    step2[18] = step1[18];
    step2[19] = step1[19];
    step2[28] = step1[28];
    step2[29] = step1[29];
    step2[30] = step1[30];
    step2[31] = step1[31];

    // stage 9

    buf[0] = vqaddq_s16(step2[0], step2[31]);
    buf[1] = vqaddq_s16(step2[1], step2[30]);
    buf[2] = vqaddq_s16(step2[2], step2[29]);
    buf[3] = vqaddq_s16(step2[3], step2[28]);
    buf[4] = vqaddq_s16(step2[4], step2[27]);
    buf[5] = vqaddq_s16(step2[5], step2[26]);
    buf[6] = vqaddq_s16(step2[6], step2[25]);
    buf[7] = vqaddq_s16(step2[7], step2[24]);
    buf[8] = vqaddq_s16(step2[8], step2[23]);
    buf[9] = vqaddq_s16(step2[9], step2[22]);
    buf[10] = vqaddq_s16(step2[10], step2[21]);
    buf[11] = vqaddq_s16(step2[11], step2[20]);
    buf[12] = vqaddq_s16(step2[12], step2[19]);
    buf[13] = vqaddq_s16(step2[13], step2[18]);
    buf[14] = vqaddq_s16(step2[14], step2[17]);
    buf[15] = vqaddq_s16(step2[15], step2[16]);
    buf[16] = vqsubq_s16(step2[15], step2[16]);
    buf[17] = vqsubq_s16(step2[14], step2[17]);
    buf[18] = vqsubq_s16(step2[13], step2[18]);
    buf[19] = vqsubq_s16(step2[12], step2[19]);
    buf[20] = vqsubq_s16(step2[11], step2[20]);
    buf[21] = vqsubq_s16(step2[10], step2[21]);
    buf[22] = vqsubq_s16(step2[9], step2[22]);
    buf[23] = vqsubq_s16(step2[8], step2[23]);
    buf[24] = vqsubq_s16(step2[7], step2[24]);
    buf[25] = vqsubq_s16(step2[6], step2[25]);
    buf[26] = vqsubq_s16(step2[5], step2[26]);
    buf[27] = vqsubq_s16(step2[4], step2[27]);
    buf[28] = vqsubq_s16(step2[3], step2[28]);
    buf[29] = vqsubq_s16(step2[2], step2[29]);
    buf[30] = vqsubq_s16(step2[1], step2[30]);
    buf[31] = vqsubq_s16(step2[0], step2[31]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32_low1_neon(buf: &mut [int16x8_t; 32], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: int16x8_t = vdupq_n_s16(0);
    let mut t32: [int32x4_t; 2] = [vdupq_n_s32(0); 2];

    // stage 1
    // stage 2
    // stage 3
    // stage 4
    // stage 5

    t32[0] = vmull_n_s16(vget_low_s16(buf[0]), (cospi[32] as i16));
    t32[1] = vmull_n_s16(vget_high_s16(buf[0]), (cospi[32] as i16));
    step1 = vcombine_s16(vrshrn_n_s32(t32[0], INV_COS_BIT), vrshrn_n_s32(t32[1], INV_COS_BIT));

    // stage 6
    // stage 7
    // stage 8
    // stage 9

    buf[0] = step1;
    buf[1] = step1;
    buf[2] = step1;
    buf[3] = step1;
    buf[4] = step1;
    buf[5] = step1;
    buf[6] = step1;
    buf[7] = step1;
    buf[8] = step1;
    buf[9] = step1;
    buf[10] = step1;
    buf[11] = step1;
    buf[12] = step1;
    buf[13] = step1;
    buf[14] = step1;
    buf[15] = step1;
    buf[16] = step1;
    buf[17] = step1;
    buf[18] = step1;
    buf[19] = step1;
    buf[20] = step1;
    buf[21] = step1;
    buf[22] = step1;
    buf[23] = step1;
    buf[24] = step1;
    buf[25] = step1;
    buf[26] = step1;
    buf[27] = step1;
    buf[28] = step1;
    buf[29] = step1;
    buf[30] = step1;
    buf[31] = step1;
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32_low8_neon(buf: &mut [int16x8_t; 32], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let mut step2: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let mut t32: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let c0: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), (cospi[48] as i16));
    let c2: int16x4_t = set_s16x4_neon(((-(cospi[8] as i16)) as i16), ((-(cospi[56] as i16)) as i16), ((-(cospi[40] as i16)) as i16), ((-(cospi[24] as i16)) as i16));
    let c3: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));
    // stage 1
    // stage 2

    step2[0] = buf[0];
    step2[4] = buf[4];
    step2[8] = buf[2];
    step2[12] = buf[6];

    (step2[16], step2[31]) = btf_16_neon(buf[1], (cospi[62] as i16), (cospi[2] as i16));
    (step2[19], step2[28]) = btf_16_neon(buf[7], -(cospi[50] as i16), (cospi[14] as i16));
    (step2[20], step2[27]) = btf_16_neon(buf[5], (cospi[54] as i16), (cospi[10] as i16));
    (step2[23], step2[24]) = btf_16_neon(buf[3], -(cospi[58] as i16), (cospi[6] as i16));

    // stage 3
    step1[0] = step2[0];
    step1[4] = step2[4];

    (step1[8], step1[15]) = btf_16_neon(step2[8], (cospi[60] as i16), (cospi[4] as i16));
    (step1[11], step1[12]) = btf_16_neon(step2[12], -(cospi[52] as i16), (cospi[12] as i16));

    step1[16] = step2[16];
    step1[17] = step2[16];
    step1[18] = step2[19];
    step1[19] = step2[19];
    step1[20] = step2[20];
    step1[21] = step2[20];
    step1[22] = step2[23];
    step1[23] = step2[23];
    step1[24] = step2[24];
    step1[25] = step2[24];
    step1[26] = step2[27];
    step1[27] = step2[27];
    step1[28] = step2[28];
    step1[29] = step2[28];
    step1[30] = step2[31];
    step1[31] = step2[31];

    // stage 4

    (step2[4], step2[7]) = btf_16_neon(step1[4], (cospi[56] as i16), (cospi[8] as i16));
    (step2[30], step2[17]) = btf_16_lane_0_1_neon(step1[30], step1[17], c0);
    (step2[18], step2[29]) = btf_16_lane_1_0_neon(step1[18], step1[29], c2);
    (step2[26], step2[21]) = btf_16_lane_2_3_neon(step1[26], step1[21], c0);
    (step2[22], step2[25]) = btf_16_lane_3_2_neon(step1[22], step1[25], c2);

    step2[0] = step1[0];
    step2[8] = step1[8];
    step2[9] = step1[8];
    step2[10] = step1[11];
    step2[11] = step1[11];
    step2[12] = step1[12];
    step2[13] = step1[12];
    step2[14] = step1[15];
    step2[15] = step1[15];
    step2[16] = step1[16];
    step2[19] = step1[19];
    step2[20] = step1[20];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[27] = step1[27];
    step2[28] = step1[28];
    step2[31] = step1[31];

    // stage 5

    t32[0] = vmull_n_s16(vget_low_s16(step2[0]), (cospi[32] as i16));
    t32[1] = vmull_n_s16(vget_high_s16(step2[0]), (cospi[32] as i16));
    step1[0] = vcombine_s16(vrshrn_n_s32(t32[0], INV_COS_BIT), vrshrn_n_s32(t32[1], INV_COS_BIT));

    (step1[14], step1[9]) = btf_16_lane_2_3_neon(step2[14], step2[9], c1);
    (step1[10], step1[13]) = btf_16_lane_3_2_neon(step2[10], step2[13], c3);

    step1[4] = step2[4];
    step1[5] = step2[4];
    step1[6] = step2[7];
    step1[7] = step2[7];
    step1[8] = step2[8];
    step1[11] = step2[11];
    step1[12] = step2[12];
    step1[15] = step2[15];
    step1[16] = vqaddq_s16(step2[16], step2[19]);
    step1[17] = vqaddq_s16(step2[17], step2[18]);
    step1[18] = vqsubq_s16(step2[17], step2[18]);
    step1[19] = vqsubq_s16(step2[16], step2[19]);
    step1[20] = vqsubq_s16(step2[23], step2[20]);
    step1[21] = vqsubq_s16(step2[22], step2[21]);
    step1[22] = vqaddq_s16(step2[22], step2[21]);
    step1[23] = vqaddq_s16(step2[23], step2[20]);
    step1[24] = vqaddq_s16(step2[24], step2[27]);
    step1[25] = vqaddq_s16(step2[25], step2[26]);
    step1[26] = vqsubq_s16(step2[25], step2[26]);
    step1[27] = vqsubq_s16(step2[24], step2[27]);
    step1[28] = vqsubq_s16(step2[31], step2[28]);
    step1[29] = vqsubq_s16(step2[30], step2[29]);
    step1[30] = vqaddq_s16(step2[30], step2[29]);
    step1[31] = vqaddq_s16(step2[31], step2[28]);

    // stage 6

    (step2[6], step2[5]) = btf_16_lane_0_1_neon(step1[6], step1[5], c1);
    (step2[29], step2[18]) = btf_16_lane_2_3_neon(step1[29], step1[18], c1);
    (step2[28], step2[19]) = btf_16_lane_2_3_neon(step1[28], step1[19], c1);
    (step2[20], step2[27]) = btf_16_lane_3_2_neon(step1[20], step1[27], c3);
    (step2[21], step2[26]) = btf_16_lane_3_2_neon(step1[21], step1[26], c3);

    step2[0] = step1[0];
    step2[1] = step1[0];
    step2[2] = step1[0];
    step2[3] = step1[0];
    step2[4] = step1[4];
    step2[7] = step1[7];
    step2[8] = vqaddq_s16(step1[8], step1[11]);
    step2[9] = vqaddq_s16(step1[9], step1[10]);
    step2[10] = vqsubq_s16(step1[9], step1[10]);
    step2[11] = vqsubq_s16(step1[8], step1[11]);
    step2[12] = vqsubq_s16(step1[15], step1[12]);
    step2[13] = vqsubq_s16(step1[14], step1[13]);
    step2[14] = vqaddq_s16(step1[14], step1[13]);
    step2[15] = vqaddq_s16(step1[15], step1[12]);
    step2[16] = step1[16];
    step2[17] = step1[17];
    step2[22] = step1[22];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[25] = step1[25];
    step2[30] = step1[30];
    step2[31] = step1[31];

    // stage 7

    (step1[13], step1[10]) = btf_16_lane_0_1_neon(step2[13], step2[10], c1);
    (step1[12], step1[11]) = btf_16_lane_0_1_neon(step2[12], step2[11], c1);

    step1[0] = vqaddq_s16(step2[0], step2[7]);
    step1[1] = vqaddq_s16(step2[1], step2[6]);
    step1[2] = vqaddq_s16(step2[2], step2[5]);
    step1[3] = vqaddq_s16(step2[3], step2[4]);
    step1[4] = vqsubq_s16(step2[3], step2[4]);
    step1[5] = vqsubq_s16(step2[2], step2[5]);
    step1[6] = vqsubq_s16(step2[1], step2[6]);
    step1[7] = vqsubq_s16(step2[0], step2[7]);
    step1[8] = step2[8];
    step1[9] = step2[9];
    step1[14] = step2[14];
    step1[15] = step2[15];
    step1[16] = vqaddq_s16(step2[16], step2[23]);
    step1[17] = vqaddq_s16(step2[17], step2[22]);
    step1[18] = vqaddq_s16(step2[18], step2[21]);
    step1[19] = vqaddq_s16(step2[19], step2[20]);
    step1[20] = vqsubq_s16(step2[19], step2[20]);
    step1[21] = vqsubq_s16(step2[18], step2[21]);
    step1[22] = vqsubq_s16(step2[17], step2[22]);
    step1[23] = vqsubq_s16(step2[16], step2[23]);
    step1[24] = vqsubq_s16(step2[31], step2[24]);
    step1[25] = vqsubq_s16(step2[30], step2[25]);
    step1[26] = vqsubq_s16(step2[29], step2[26]);
    step1[27] = vqsubq_s16(step2[28], step2[27]);
    step1[28] = vqaddq_s16(step2[27], step2[28]);
    step1[29] = vqaddq_s16(step2[26], step2[29]);
    step1[30] = vqaddq_s16(step2[25], step2[30]);
    step1[31] = vqaddq_s16(step2[24], step2[31]);

    // stage 8

    (step2[27], step2[20]) = btf_16_lane_0_1_neon(step1[27], step1[20], c1);
    (step2[26], step2[21]) = btf_16_lane_0_1_neon(step1[26], step1[21], c1);
    (step2[25], step2[22]) = btf_16_lane_0_1_neon(step1[25], step1[22], c1);
    (step2[24], step2[23]) = btf_16_lane_0_1_neon(step1[24], step1[23], c1);

    step2[0] = vqaddq_s16(step1[0], step1[15]);
    step2[1] = vqaddq_s16(step1[1], step1[14]);
    step2[2] = vqaddq_s16(step1[2], step1[13]);
    step2[3] = vqaddq_s16(step1[3], step1[12]);
    step2[4] = vqaddq_s16(step1[4], step1[11]);
    step2[5] = vqaddq_s16(step1[5], step1[10]);
    step2[6] = vqaddq_s16(step1[6], step1[9]);
    step2[7] = vqaddq_s16(step1[7], step1[8]);
    step2[8] = vqsubq_s16(step1[7], step1[8]);
    step2[9] = vqsubq_s16(step1[6], step1[9]);
    step2[10] = vqsubq_s16(step1[5], step1[10]);
    step2[11] = vqsubq_s16(step1[4], step1[11]);
    step2[12] = vqsubq_s16(step1[3], step1[12]);
    step2[13] = vqsubq_s16(step1[2], step1[13]);
    step2[14] = vqsubq_s16(step1[1], step1[14]);
    step2[15] = vqsubq_s16(step1[0], step1[15]);
    step2[16] = step1[16];
    step2[17] = step1[17];
    step2[18] = step1[18];
    step2[19] = step1[19];
    step2[28] = step1[28];
    step2[29] = step1[29];
    step2[30] = step1[30];
    step2[31] = step1[31];

    // stage 9

    buf[0] = vqaddq_s16(step2[0], step2[31]);
    buf[1] = vqaddq_s16(step2[1], step2[30]);
    buf[2] = vqaddq_s16(step2[2], step2[29]);
    buf[3] = vqaddq_s16(step2[3], step2[28]);
    buf[4] = vqaddq_s16(step2[4], step2[27]);
    buf[5] = vqaddq_s16(step2[5], step2[26]);
    buf[6] = vqaddq_s16(step2[6], step2[25]);
    buf[7] = vqaddq_s16(step2[7], step2[24]);
    buf[8] = vqaddq_s16(step2[8], step2[23]);
    buf[9] = vqaddq_s16(step2[9], step2[22]);
    buf[10] = vqaddq_s16(step2[10], step2[21]);
    buf[11] = vqaddq_s16(step2[11], step2[20]);
    buf[12] = vqaddq_s16(step2[12], step2[19]);
    buf[13] = vqaddq_s16(step2[13], step2[18]);
    buf[14] = vqaddq_s16(step2[14], step2[17]);
    buf[15] = vqaddq_s16(step2[15], step2[16]);
    buf[16] = vqsubq_s16(step2[15], step2[16]);
    buf[17] = vqsubq_s16(step2[14], step2[17]);
    buf[18] = vqsubq_s16(step2[13], step2[18]);
    buf[19] = vqsubq_s16(step2[12], step2[19]);
    buf[20] = vqsubq_s16(step2[11], step2[20]);
    buf[21] = vqsubq_s16(step2[10], step2[21]);
    buf[22] = vqsubq_s16(step2[9], step2[22]);
    buf[23] = vqsubq_s16(step2[8], step2[23]);
    buf[24] = vqsubq_s16(step2[7], step2[24]);
    buf[25] = vqsubq_s16(step2[6], step2[25]);
    buf[26] = vqsubq_s16(step2[5], step2[26]);
    buf[27] = vqsubq_s16(step2[4], step2[27]);
    buf[28] = vqsubq_s16(step2[3], step2[28]);
    buf[29] = vqsubq_s16(step2[2], step2[29]);
    buf[30] = vqsubq_s16(step2[1], step2[30]);
    buf[31] = vqsubq_s16(step2[0], step2[31]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32_low16_neon(buf: &mut [int16x8_t; 32], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let mut step2: [int16x8_t; 32] = [vdupq_n_s16(0); 32];
    let mut t32: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let c0: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((-(cospi[8] as i16)) as i16), ((-(cospi[56] as i16)) as i16), ((-(cospi[40] as i16)) as i16), ((-(cospi[24] as i16)) as i16));
    let c3: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));

    // stage 1
    // stage 2

    (step2[16], step2[31]) = btf_16_neon(buf[1], (cospi[62] as i16), (cospi[2] as i16));
    (step2[17], step2[30]) = btf_16_neon(buf[15], -(cospi[34] as i16), (cospi[30] as i16));
    (step2[18], step2[29]) = btf_16_neon(buf[9], (cospi[46] as i16), (cospi[18] as i16));
    (step2[19], step2[28]) = btf_16_neon(buf[7], -(cospi[50] as i16), (cospi[14] as i16));
    (step2[20], step2[27]) = btf_16_neon(buf[5], (cospi[54] as i16), (cospi[10] as i16));
    (step2[21], step2[26]) = btf_16_neon(buf[11], -(cospi[42] as i16), (cospi[22] as i16));
    (step2[22], step2[25]) = btf_16_neon(buf[13], (cospi[38] as i16), (cospi[26] as i16));
    (step2[23], step2[24]) = btf_16_neon(buf[3], -(cospi[58] as i16), (cospi[6] as i16));

    step2[0] = buf[0];
    step2[2] = buf[8];
    step2[4] = buf[4];
    step2[6] = buf[12];
    step2[8] = buf[2];
    step2[10] = buf[10];
    step2[12] = buf[6];
    step2[14] = buf[14];

    // stage 3

    (step1[8], step1[15]) = btf_16_neon(step2[8], (cospi[60] as i16), (cospi[4] as i16));
    (step1[9], step1[14]) = btf_16_neon(step2[14], -(cospi[36] as i16), (cospi[28] as i16));
    (step1[10], step1[13]) = btf_16_neon(step2[10], (cospi[44] as i16), (cospi[20] as i16));
    (step1[11], step1[12]) = btf_16_neon(step2[12], -(cospi[52] as i16), (cospi[12] as i16));

    step1[0] = step2[0];
    step1[2] = step2[2];
    step1[4] = step2[4];
    step1[6] = step2[6];
    step1[16] = vqaddq_s16(step2[16], step2[17]);
    step1[17] = vqsubq_s16(step2[16], step2[17]);
    step1[18] = vqsubq_s16(step2[19], step2[18]);
    step1[19] = vqaddq_s16(step2[19], step2[18]);
    step1[20] = vqaddq_s16(step2[20], step2[21]);
    step1[21] = vqsubq_s16(step2[20], step2[21]);
    step1[22] = vqsubq_s16(step2[23], step2[22]);
    step1[23] = vqaddq_s16(step2[23], step2[22]);
    step1[24] = vqaddq_s16(step2[24], step2[25]);
    step1[25] = vqsubq_s16(step2[24], step2[25]);
    step1[26] = vqsubq_s16(step2[27], step2[26]);
    step1[27] = vqaddq_s16(step2[27], step2[26]);
    step1[28] = vqaddq_s16(step2[28], step2[29]);
    step1[29] = vqsubq_s16(step2[28], step2[29]);
    step1[30] = vqsubq_s16(step2[31], step2[30]);
    step1[31] = vqaddq_s16(step2[31], step2[30]);

    // stage 4

    (step2[4], step2[7]) = btf_16_neon(step1[4], (cospi[56] as i16), (cospi[8] as i16));
    (step2[5], step2[6]) = btf_16_neon(step1[6], -(cospi[40] as i16), (cospi[24] as i16));
    (step2[30], step2[17]) = btf_16_lane_0_1_neon(step1[30], step1[17], c0);
    (step2[18], step2[29]) = btf_16_lane_1_0_neon(step1[18], step1[29], c2);
    (step2[26], step2[21]) = btf_16_lane_2_3_neon(step1[26], step1[21], c0);
    (step2[22], step2[25]) = btf_16_lane_3_2_neon(step1[22], step1[25], c2);

    step2[0] = step1[0];
    step2[2] = step1[2];
    step2[8] = vqaddq_s16(step1[8], step1[9]);
    step2[9] = vqsubq_s16(step1[8], step1[9]);
    step2[10] = vqsubq_s16(step1[11], step1[10]);
    step2[11] = vqaddq_s16(step1[11], step1[10]);
    step2[12] = vqaddq_s16(step1[12], step1[13]);
    step2[13] = vqsubq_s16(step1[12], step1[13]);
    step2[14] = vqsubq_s16(step1[15], step1[14]);
    step2[15] = vqaddq_s16(step1[15], step1[14]);
    step2[16] = step1[16];
    step2[19] = step1[19];
    step2[20] = step1[20];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[27] = step1[27];
    step2[28] = step1[28];
    step2[31] = step1[31];

    // stage 5

    t32[0] = vmull_n_s16(vget_low_s16(step2[0]), (cospi[32] as i16));
    t32[1] = vmull_n_s16(vget_high_s16(step2[0]), (cospi[32] as i16));

    step1[0] = vcombine_s16(vrshrn_n_s32(t32[0], INV_COS_BIT), vrshrn_n_s32(t32[1], INV_COS_BIT));

    (step1[2], step1[3]) = btf_16_neon(step2[2], (cospi[48] as i16), (cospi[16] as i16));
    (step1[14], step1[9]) = btf_16_lane_2_3_neon(step2[14], step2[9], c1);
    (step1[10], step1[13]) = btf_16_lane_3_2_neon(step2[10], step2[13], c3);

    step1[4] = vqaddq_s16(step2[4], step2[5]);
    step1[5] = vqsubq_s16(step2[4], step2[5]);
    step1[6] = vqsubq_s16(step2[7], step2[6]);
    step1[7] = vqaddq_s16(step2[7], step2[6]);
    step1[8] = step2[8];
    step1[11] = step2[11];
    step1[12] = step2[12];
    step1[15] = step2[15];
    step1[16] = vqaddq_s16(step2[16], step2[19]);
    step1[17] = vqaddq_s16(step2[17], step2[18]);
    step1[18] = vqsubq_s16(step2[17], step2[18]);
    step1[19] = vqsubq_s16(step2[16], step2[19]);
    step1[20] = vqsubq_s16(step2[23], step2[20]);
    step1[21] = vqsubq_s16(step2[22], step2[21]);
    step1[22] = vqaddq_s16(step2[22], step2[21]);
    step1[23] = vqaddq_s16(step2[23], step2[20]);
    step1[24] = vqaddq_s16(step2[24], step2[27]);
    step1[25] = vqaddq_s16(step2[25], step2[26]);
    step1[26] = vqsubq_s16(step2[25], step2[26]);
    step1[27] = vqsubq_s16(step2[24], step2[27]);
    step1[28] = vqsubq_s16(step2[31], step2[28]);
    step1[29] = vqsubq_s16(step2[30], step2[29]);
    step1[30] = vqaddq_s16(step2[30], step2[29]);
    step1[31] = vqaddq_s16(step2[31], step2[28]);

    // stage 6

    (step2[6], step2[5]) = btf_16_lane_0_1_neon(step1[6], step1[5], c1);
    (step2[29], step2[18]) = btf_16_lane_2_3_neon(step1[29], step1[18], c1);
    (step2[28], step2[19]) = btf_16_lane_2_3_neon(step1[28], step1[19], c1);
    (step2[20], step2[27]) = btf_16_lane_3_2_neon(step1[20], step1[27], c3);
    (step2[21], step2[26]) = btf_16_lane_3_2_neon(step1[21], step1[26], c3);

    step2[0] = vqaddq_s16(step1[0], step1[3]);
    step2[1] = vqaddq_s16(step1[0], step1[2]);
    step2[2] = vqsubq_s16(step1[0], step1[2]);
    step2[3] = vqsubq_s16(step1[0], step1[3]);
    step2[4] = step1[4];
    step2[7] = step1[7];
    step2[8] = vqaddq_s16(step1[8], step1[11]);
    step2[9] = vqaddq_s16(step1[9], step1[10]);
    step2[10] = vqsubq_s16(step1[9], step1[10]);
    step2[11] = vqsubq_s16(step1[8], step1[11]);
    step2[12] = vqsubq_s16(step1[15], step1[12]);
    step2[13] = vqsubq_s16(step1[14], step1[13]);
    step2[14] = vqaddq_s16(step1[14], step1[13]);
    step2[15] = vqaddq_s16(step1[15], step1[12]);
    step2[16] = step1[16];
    step2[17] = step1[17];
    step2[22] = step1[22];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[25] = step1[25];
    step2[30] = step1[30];
    step2[31] = step1[31];

    // stage 7

    (step1[13], step1[10]) = btf_16_lane_0_1_neon(step2[13], step2[10], c1);
    (step1[12], step1[11]) = btf_16_lane_0_1_neon(step2[12], step2[11], c1);

    step1[0] = vqaddq_s16(step2[0], step2[7]);
    step1[1] = vqaddq_s16(step2[1], step2[6]);
    step1[2] = vqaddq_s16(step2[2], step2[5]);
    step1[3] = vqaddq_s16(step2[3], step2[4]);
    step1[4] = vqsubq_s16(step2[3], step2[4]);
    step1[5] = vqsubq_s16(step2[2], step2[5]);
    step1[6] = vqsubq_s16(step2[1], step2[6]);
    step1[7] = vqsubq_s16(step2[0], step2[7]);
    step1[8] = step2[8];
    step1[9] = step2[9];
    step1[14] = step2[14];
    step1[15] = step2[15];
    step1[16] = vqaddq_s16(step2[16], step2[23]);
    step1[17] = vqaddq_s16(step2[17], step2[22]);
    step1[18] = vqaddq_s16(step2[18], step2[21]);
    step1[19] = vqaddq_s16(step2[19], step2[20]);
    step1[20] = vqsubq_s16(step2[19], step2[20]);
    step1[21] = vqsubq_s16(step2[18], step2[21]);
    step1[22] = vqsubq_s16(step2[17], step2[22]);
    step1[23] = vqsubq_s16(step2[16], step2[23]);
    step1[24] = vqsubq_s16(step2[31], step2[24]);
    step1[25] = vqsubq_s16(step2[30], step2[25]);
    step1[26] = vqsubq_s16(step2[29], step2[26]);
    step1[27] = vqsubq_s16(step2[28], step2[27]);
    step1[28] = vqaddq_s16(step2[27], step2[28]);
    step1[29] = vqaddq_s16(step2[26], step2[29]);
    step1[30] = vqaddq_s16(step2[25], step2[30]);
    step1[31] = vqaddq_s16(step2[24], step2[31]);

    // stage 8

    (step2[27], step2[20]) = btf_16_lane_0_1_neon(step1[27], step1[20], c1);
    (step2[26], step2[21]) = btf_16_lane_0_1_neon(step1[26], step1[21], c1);
    (step2[25], step2[22]) = btf_16_lane_0_1_neon(step1[25], step1[22], c1);
    (step2[24], step2[23]) = btf_16_lane_0_1_neon(step1[24], step1[23], c1);

    step2[0] = vqaddq_s16(step1[0], step1[15]);
    step2[1] = vqaddq_s16(step1[1], step1[14]);
    step2[2] = vqaddq_s16(step1[2], step1[13]);
    step2[3] = vqaddq_s16(step1[3], step1[12]);
    step2[4] = vqaddq_s16(step1[4], step1[11]);
    step2[5] = vqaddq_s16(step1[5], step1[10]);
    step2[6] = vqaddq_s16(step1[6], step1[9]);
    step2[7] = vqaddq_s16(step1[7], step1[8]);
    step2[8] = vqsubq_s16(step1[7], step1[8]);
    step2[9] = vqsubq_s16(step1[6], step1[9]);
    step2[10] = vqsubq_s16(step1[5], step1[10]);
    step2[11] = vqsubq_s16(step1[4], step1[11]);
    step2[12] = vqsubq_s16(step1[3], step1[12]);
    step2[13] = vqsubq_s16(step1[2], step1[13]);
    step2[14] = vqsubq_s16(step1[1], step1[14]);
    step2[15] = vqsubq_s16(step1[0], step1[15]);
    step2[16] = step1[16];
    step2[17] = step1[17];
    step2[18] = step1[18];
    step2[19] = step1[19];
    step2[28] = step1[28];
    step2[29] = step1[29];
    step2[30] = step1[30];
    step2[31] = step1[31];

    // stage 9

    buf[0] = vqaddq_s16(step2[0], step2[31]);
    buf[1] = vqaddq_s16(step2[1], step2[30]);
    buf[2] = vqaddq_s16(step2[2], step2[29]);
    buf[3] = vqaddq_s16(step2[3], step2[28]);
    buf[4] = vqaddq_s16(step2[4], step2[27]);
    buf[5] = vqaddq_s16(step2[5], step2[26]);
    buf[6] = vqaddq_s16(step2[6], step2[25]);
    buf[7] = vqaddq_s16(step2[7], step2[24]);
    buf[8] = vqaddq_s16(step2[8], step2[23]);
    buf[9] = vqaddq_s16(step2[9], step2[22]);
    buf[10] = vqaddq_s16(step2[10], step2[21]);
    buf[11] = vqaddq_s16(step2[11], step2[20]);
    buf[12] = vqaddq_s16(step2[12], step2[19]);
    buf[13] = vqaddq_s16(step2[13], step2[18]);
    buf[14] = vqaddq_s16(step2[14], step2[17]);
    buf[15] = vqaddq_s16(step2[15], step2[16]);
    buf[16] = vqsubq_s16(step2[15], step2[16]);
    buf[17] = vqsubq_s16(step2[14], step2[17]);
    buf[18] = vqsubq_s16(step2[13], step2[18]);
    buf[19] = vqsubq_s16(step2[12], step2[19]);
    buf[20] = vqsubq_s16(step2[11], step2[20]);
    buf[21] = vqsubq_s16(step2[10], step2[21]);
    buf[22] = vqsubq_s16(step2[9], step2[22]);
    buf[23] = vqsubq_s16(step2[8], step2[23]);
    buf[24] = vqsubq_s16(step2[7], step2[24]);
    buf[25] = vqsubq_s16(step2[6], step2[25]);
    buf[26] = vqsubq_s16(step2[5], step2[26]);
    buf[27] = vqsubq_s16(step2[4], step2[27]);
    buf[28] = vqsubq_s16(step2[3], step2[28]);
    buf[29] = vqsubq_s16(step2[2], step2[29]);
    buf[30] = vqsubq_s16(step2[1], step2[30]);
    buf[31] = vqsubq_s16(step2[0], step2[31]);
}

#[inline]
#[target_feature(enable = "neon")]
fn idct64_stage9_neon(step2: &[int16x8_t; 64], step1: &mut [int16x8_t; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let c3: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    (step1[27], step1[20]) = btf_16_lane_0_1_neon(step2[27], step2[20], c3);
    (step1[26], step1[21]) = btf_16_lane_0_1_neon(step2[26], step2[21], c3);
    (step1[25], step1[22]) = btf_16_lane_0_1_neon(step2[25], step2[22], c3);
    (step1[24], step1[23]) = btf_16_lane_0_1_neon(step2[24], step2[23], c3);

    step1[0] = vqaddq_s16(step2[0], step2[15]);
    step1[1] = vqaddq_s16(step2[1], step2[14]);
    step1[2] = vqaddq_s16(step2[2], step2[13]);
    step1[3] = vqaddq_s16(step2[3], step2[12]);
    step1[4] = vqaddq_s16(step2[4], step2[11]);
    step1[5] = vqaddq_s16(step2[5], step2[10]);
    step1[6] = vqaddq_s16(step2[6], step2[9]);
    step1[7] = vqaddq_s16(step2[7], step2[8]);
    step1[8] = vqsubq_s16(step2[7], step2[8]);
    step1[9] = vqsubq_s16(step2[6], step2[9]);
    step1[10] = vqsubq_s16(step2[5], step2[10]);
    step1[11] = vqsubq_s16(step2[4], step2[11]);
    step1[12] = vqsubq_s16(step2[3], step2[12]);
    step1[13] = vqsubq_s16(step2[2], step2[13]);
    step1[14] = vqsubq_s16(step2[1], step2[14]);
    step1[15] = vqsubq_s16(step2[0], step2[15]);
    step1[16] = step2[16];
    step1[17] = step2[17];
    step1[18] = step2[18];
    step1[19] = step2[19];
    step1[28] = step2[28];
    step1[29] = step2[29];
    step1[30] = step2[30];
    step1[31] = step2[31];
    step1[32] = vqaddq_s16(step2[32], step2[47]);
    step1[33] = vqaddq_s16(step2[33], step2[46]);
    step1[34] = vqaddq_s16(step2[34], step2[45]);
    step1[35] = vqaddq_s16(step2[35], step2[44]);
    step1[36] = vqaddq_s16(step2[36], step2[43]);
    step1[37] = vqaddq_s16(step2[37], step2[42]);
    step1[38] = vqaddq_s16(step2[38], step2[41]);
    step1[39] = vqaddq_s16(step2[39], step2[40]);
    step1[40] = vqsubq_s16(step2[39], step2[40]);
    step1[41] = vqsubq_s16(step2[38], step2[41]);
    step1[42] = vqsubq_s16(step2[37], step2[42]);
    step1[43] = vqsubq_s16(step2[36], step2[43]);
    step1[44] = vqsubq_s16(step2[35], step2[44]);
    step1[45] = vqsubq_s16(step2[34], step2[45]);
    step1[46] = vqsubq_s16(step2[33], step2[46]);
    step1[47] = vqsubq_s16(step2[32], step2[47]);
    step1[48] = vqsubq_s16(step2[63], step2[48]);
    step1[49] = vqsubq_s16(step2[62], step2[49]);
    step1[50] = vqsubq_s16(step2[61], step2[50]);
    step1[51] = vqsubq_s16(step2[60], step2[51]);
    step1[52] = vqsubq_s16(step2[59], step2[52]);
    step1[53] = vqsubq_s16(step2[58], step2[53]);
    step1[54] = vqsubq_s16(step2[57], step2[54]);
    step1[55] = vqsubq_s16(step2[56], step2[55]);
    step1[56] = vqaddq_s16(step2[56], step2[55]);
    step1[57] = vqaddq_s16(step2[57], step2[54]);
    step1[58] = vqaddq_s16(step2[58], step2[53]);
    step1[59] = vqaddq_s16(step2[59], step2[52]);
    step1[60] = vqaddq_s16(step2[60], step2[51]);
    step1[61] = vqaddq_s16(step2[61], step2[50]);
    step1[62] = vqaddq_s16(step2[62], step2[49]);
    step1[63] = vqaddq_s16(step2[63], step2[48]);
}

#[inline]
#[target_feature(enable = "neon")]
fn idct64_stage10_neon(step1: &[int16x8_t; 64], step2: &mut [int16x8_t; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let c3: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));

    (step2[55], step2[40]) = btf_16_lane_0_1_neon(step1[55], step1[40], c3);
    (step2[54], step2[41]) = btf_16_lane_0_1_neon(step1[54], step1[41], c3);
    (step2[53], step2[42]) = btf_16_lane_0_1_neon(step1[53], step1[42], c3);
    (step2[52], step2[43]) = btf_16_lane_0_1_neon(step1[52], step1[43], c3);
    (step2[51], step2[44]) = btf_16_lane_0_1_neon(step1[51], step1[44], c3);
    (step2[50], step2[45]) = btf_16_lane_0_1_neon(step1[50], step1[45], c3);
    (step2[49], step2[46]) = btf_16_lane_0_1_neon(step1[49], step1[46], c3);
    (step2[48], step2[47]) = btf_16_lane_0_1_neon(step1[48], step1[47], c3);

    step2[0] = vqaddq_s16(step1[0], step1[31]);
    step2[1] = vqaddq_s16(step1[1], step1[30]);
    step2[2] = vqaddq_s16(step1[2], step1[29]);
    step2[3] = vqaddq_s16(step1[3], step1[28]);
    step2[4] = vqaddq_s16(step1[4], step1[27]);
    step2[5] = vqaddq_s16(step1[5], step1[26]);
    step2[6] = vqaddq_s16(step1[6], step1[25]);
    step2[7] = vqaddq_s16(step1[7], step1[24]);
    step2[8] = vqaddq_s16(step1[8], step1[23]);
    step2[9] = vqaddq_s16(step1[9], step1[22]);
    step2[10] = vqaddq_s16(step1[10], step1[21]);
    step2[11] = vqaddq_s16(step1[11], step1[20]);
    step2[12] = vqaddq_s16(step1[12], step1[19]);
    step2[13] = vqaddq_s16(step1[13], step1[18]);
    step2[14] = vqaddq_s16(step1[14], step1[17]);
    step2[15] = vqaddq_s16(step1[15], step1[16]);
    step2[16] = vqsubq_s16(step1[15], step1[16]);
    step2[17] = vqsubq_s16(step1[14], step1[17]);
    step2[18] = vqsubq_s16(step1[13], step1[18]);
    step2[19] = vqsubq_s16(step1[12], step1[19]);
    step2[20] = vqsubq_s16(step1[11], step1[20]);
    step2[21] = vqsubq_s16(step1[10], step1[21]);
    step2[22] = vqsubq_s16(step1[9], step1[22]);
    step2[23] = vqsubq_s16(step1[8], step1[23]);
    step2[24] = vqsubq_s16(step1[7], step1[24]);
    step2[25] = vqsubq_s16(step1[6], step1[25]);
    step2[26] = vqsubq_s16(step1[5], step1[26]);
    step2[27] = vqsubq_s16(step1[4], step1[27]);
    step2[28] = vqsubq_s16(step1[3], step1[28]);
    step2[29] = vqsubq_s16(step1[2], step1[29]);
    step2[30] = vqsubq_s16(step1[1], step1[30]);
    step2[31] = vqsubq_s16(step1[0], step1[31]);
    step2[32] = step1[32];
    step2[33] = step1[33];
    step2[34] = step1[34];
    step2[35] = step1[35];
    step2[36] = step1[36];
    step2[37] = step1[37];
    step2[38] = step1[38];
    step2[39] = step1[39];
    step2[56] = step1[56];
    step2[57] = step1[57];
    step2[58] = step1[58];
    step2[59] = step1[59];
    step2[60] = step1[60];
    step2[61] = step1[61];
    step2[62] = step1[62];
    step2[63] = step1[63];
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64_low32_neon(buf: &mut [int16x8_t; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step2: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let mut step1: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let c0: int16x4_t = set_s16x4_neon(((cospi[4] as i16) as i16), ((cospi[60] as i16) as i16), ((cospi[36] as i16) as i16), ((cospi[28] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[20] as i16) as i16), ((cospi[44] as i16) as i16), ((cospi[52] as i16) as i16), ((cospi[12] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c3: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));
    let c4: int16x4_t = set_s16x4_neon(((-(cospi[4] as i16)) as i16), ((-(cospi[60] as i16)) as i16), ((-(cospi[36] as i16)) as i16), ((-(cospi[28] as i16)) as i16));
    let c5: int16x4_t = set_s16x4_neon(((-(cospi[20] as i16)) as i16), ((-(cospi[44] as i16)) as i16), ((-(cospi[52] as i16)) as i16), ((-(cospi[12] as i16)) as i16));
    let c6: int16x4_t = set_s16x4_neon(((-(cospi[8] as i16)) as i16), ((-(cospi[56] as i16)) as i16), ((-(cospi[40] as i16)) as i16), ((-(cospi[24] as i16)) as i16));
    let c7: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));

    // stage 1
    // stage 2

    step2[0] = buf[0];
    step2[2] = buf[16];
    step2[4] = buf[8];
    step2[6] = buf[24];
    step2[8] = buf[4];
    step2[10] = buf[20];
    step2[12] = buf[12];
    step2[14] = buf[28];
    step2[16] = buf[2];
    step2[18] = buf[18];
    step2[20] = buf[10];
    step2[22] = buf[26];
    step2[24] = buf[6];
    step2[26] = buf[22];
    step2[28] = buf[14];
    step2[30] = buf[30];

    (step2[32], step2[63]) = btf_16_neon(buf[1], (cospi[63] as i16), (cospi[1] as i16));
    (step2[33], step2[62]) = btf_16_neon(buf[31], -(cospi[33] as i16), (cospi[31] as i16));
    (step2[34], step2[61]) = btf_16_neon(buf[17], (cospi[47] as i16), (cospi[17] as i16));
    (step2[35], step2[60]) = btf_16_neon(buf[15], -(cospi[49] as i16), (cospi[15] as i16));
    (step2[36], step2[59]) = btf_16_neon(buf[9], (cospi[55] as i16), (cospi[9] as i16));
    (step2[37], step2[58]) = btf_16_neon(buf[23], -(cospi[41] as i16), (cospi[23] as i16));
    (step2[38], step2[57]) = btf_16_neon(buf[25], (cospi[39] as i16), (cospi[25] as i16));
    (step2[39], step2[56]) = btf_16_neon(buf[7], -(cospi[57] as i16), (cospi[7] as i16));
    (step2[40], step2[55]) = btf_16_neon(buf[5], (cospi[59] as i16), (cospi[5] as i16));
    (step2[41], step2[54]) = btf_16_neon(buf[27], -(cospi[37] as i16), (cospi[27] as i16));
    (step2[42], step2[53]) = btf_16_neon(buf[21], (cospi[43] as i16), (cospi[21] as i16));
    (step2[43], step2[52]) = btf_16_neon(buf[11], -(cospi[53] as i16), (cospi[11] as i16));
    (step2[44], step2[51]) = btf_16_neon(buf[13], (cospi[51] as i16), (cospi[13] as i16));
    (step2[45], step2[50]) = btf_16_neon(buf[19], -(cospi[45] as i16), (cospi[19] as i16));
    (step2[46], step2[49]) = btf_16_neon(buf[29], (cospi[35] as i16), (cospi[29] as i16));
    (step2[47], step2[48]) = btf_16_neon(buf[3], -(cospi[61] as i16), (cospi[3] as i16));

    // stage 3

    step1[0] = step2[0];
    step1[2] = step2[2];
    step1[4] = step2[4];
    step1[6] = step2[6];
    step1[8] = step2[8];
    step1[10] = step2[10];
    step1[12] = step2[12];
    step1[14] = step2[14];

    (step1[16], step1[31]) = btf_16_neon(step2[16], (cospi[62] as i16), (cospi[2] as i16));
    (step1[17], step1[30]) = btf_16_neon(step2[30], -(cospi[34] as i16), (cospi[30] as i16));
    (step1[18], step1[29]) = btf_16_neon(step2[18], (cospi[46] as i16), (cospi[18] as i16));
    (step1[19], step1[28]) = btf_16_neon(step2[28], -(cospi[50] as i16), (cospi[14] as i16));
    (step1[20], step1[27]) = btf_16_neon(step2[20], (cospi[54] as i16), (cospi[10] as i16));
    (step1[21], step1[26]) = btf_16_neon(step2[26], -(cospi[42] as i16), (cospi[22] as i16));
    (step1[22], step1[25]) = btf_16_neon(step2[22], (cospi[38] as i16), (cospi[26] as i16));
    (step1[23], step1[24]) = btf_16_neon(step2[24], -(cospi[58] as i16), (cospi[6] as i16));

    step1[32] = vqaddq_s16(step2[32], step2[33]);
    step1[33] = vqsubq_s16(step2[32], step2[33]);
    step1[34] = vqsubq_s16(step2[35], step2[34]);
    step1[35] = vqaddq_s16(step2[35], step2[34]);
    step1[36] = vqaddq_s16(step2[36], step2[37]);
    step1[37] = vqsubq_s16(step2[36], step2[37]);
    step1[38] = vqsubq_s16(step2[39], step2[38]);
    step1[39] = vqaddq_s16(step2[39], step2[38]);
    step1[40] = vqaddq_s16(step2[40], step2[41]);
    step1[41] = vqsubq_s16(step2[40], step2[41]);
    step1[42] = vqsubq_s16(step2[43], step2[42]);
    step1[43] = vqaddq_s16(step2[43], step2[42]);
    step1[44] = vqaddq_s16(step2[44], step2[45]);
    step1[45] = vqsubq_s16(step2[44], step2[45]);
    step1[46] = vqsubq_s16(step2[47], step2[46]);
    step1[47] = vqaddq_s16(step2[47], step2[46]);
    step1[48] = vqaddq_s16(step2[48], step2[49]);
    step1[49] = vqsubq_s16(step2[48], step2[49]);
    step1[50] = vqsubq_s16(step2[51], step2[50]);
    step1[51] = vqaddq_s16(step2[51], step2[50]);
    step1[52] = vqaddq_s16(step2[52], step2[53]);
    step1[53] = vqsubq_s16(step2[52], step2[53]);
    step1[54] = vqsubq_s16(step2[55], step2[54]);
    step1[55] = vqaddq_s16(step2[55], step2[54]);
    step1[56] = vqaddq_s16(step2[56], step2[57]);
    step1[57] = vqsubq_s16(step2[56], step2[57]);
    step1[58] = vqsubq_s16(step2[59], step2[58]);
    step1[59] = vqaddq_s16(step2[59], step2[58]);
    step1[60] = vqaddq_s16(step2[60], step2[61]);
    step1[61] = vqsubq_s16(step2[60], step2[61]);
    step1[62] = vqsubq_s16(step2[63], step2[62]);
    step1[63] = vqaddq_s16(step2[63], step2[62]);

    // stage 4

    step2[0] = step1[0];
    step2[2] = step1[2];
    step2[4] = step1[4];
    step2[6] = step1[6];

    (step2[8], step2[15]) = btf_16_neon(step1[8], (cospi[60] as i16), (cospi[4] as i16));
    (step2[9], step2[14]) = btf_16_neon(step1[14], -(cospi[36] as i16), (cospi[28] as i16));
    (step2[10], step2[13]) = btf_16_neon(step1[10], (cospi[44] as i16), (cospi[20] as i16));
    (step2[11], step2[12]) = btf_16_neon(step1[12], -(cospi[52] as i16), (cospi[12] as i16));
    (step2[62], step2[33]) = btf_16_lane_0_1_neon(step1[62], step1[33], c0);
    (step2[34], step2[61]) = btf_16_lane_1_0_neon(step1[34], step1[61], c4);
    (step2[58], step2[37]) = btf_16_lane_2_3_neon(step1[58], step1[37], c0);
    (step2[38], step2[57]) = btf_16_lane_3_2_neon(step1[38], step1[57], c4);
    (step2[54], step2[41]) = btf_16_lane_0_1_neon(step1[54], step1[41], c1);
    (step2[42], step2[53]) = btf_16_lane_1_0_neon(step1[42], step1[53], c5);
    (step2[50], step2[45]) = btf_16_lane_2_3_neon(step1[50], step1[45], c1);
    (step2[46], step2[49]) = btf_16_lane_3_2_neon(step1[46], step1[49], c5);

    step2[16] = vqaddq_s16(step1[16], step1[17]);
    step2[17] = vqsubq_s16(step1[16], step1[17]);
    step2[18] = vqsubq_s16(step1[19], step1[18]);
    step2[19] = vqaddq_s16(step1[19], step1[18]);
    step2[20] = vqaddq_s16(step1[20], step1[21]);
    step2[21] = vqsubq_s16(step1[20], step1[21]);
    step2[22] = vqsubq_s16(step1[23], step1[22]);
    step2[23] = vqaddq_s16(step1[23], step1[22]);
    step2[24] = vqaddq_s16(step1[24], step1[25]);
    step2[25] = vqsubq_s16(step1[24], step1[25]);
    step2[26] = vqsubq_s16(step1[27], step1[26]);
    step2[27] = vqaddq_s16(step1[27], step1[26]);
    step2[28] = vqaddq_s16(step1[28], step1[29]);
    step2[29] = vqsubq_s16(step1[28], step1[29]);
    step2[30] = vqsubq_s16(step1[31], step1[30]);
    step2[31] = vqaddq_s16(step1[31], step1[30]);
    step2[32] = step1[32];
    step2[35] = step1[35];
    step2[36] = step1[36];
    step2[39] = step1[39];
    step2[40] = step1[40];
    step2[43] = step1[43];
    step2[44] = step1[44];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[51] = step1[51];
    step2[52] = step1[52];
    step2[55] = step1[55];
    step2[56] = step1[56];
    step2[59] = step1[59];
    step2[60] = step1[60];
    step2[63] = step1[63];

    // stage 5

    step1[0] = step2[0];
    step1[2] = step2[2];

    (step1[4], step1[7]) = btf_16_neon(step2[4], (cospi[56] as i16), (cospi[8] as i16));
    (step1[5], step1[6]) = btf_16_neon(step2[6], -(cospi[40] as i16), (cospi[24] as i16));
    (step1[30], step1[17]) = btf_16_lane_0_1_neon(step2[30], step2[17], c2);
    (step1[18], step1[29]) = btf_16_lane_1_0_neon(step2[18], step2[29], c6);
    (step1[26], step1[21]) = btf_16_lane_2_3_neon(step2[26], step2[21], c2);
    (step1[22], step1[25]) = btf_16_lane_3_2_neon(step2[22], step2[25], c6);

    step1[8] = vqaddq_s16(step2[8], step2[9]);
    step1[9] = vqsubq_s16(step2[8], step2[9]);
    step1[10] = vqsubq_s16(step2[11], step2[10]);
    step1[11] = vqaddq_s16(step2[11], step2[10]);
    step1[12] = vqaddq_s16(step2[12], step2[13]);
    step1[13] = vqsubq_s16(step2[12], step2[13]);
    step1[14] = vqsubq_s16(step2[15], step2[14]);
    step1[15] = vqaddq_s16(step2[15], step2[14]);
    step1[16] = step2[16];
    step1[19] = step2[19];
    step1[20] = step2[20];
    step1[23] = step2[23];
    step1[24] = step2[24];
    step1[27] = step2[27];
    step1[28] = step2[28];
    step1[31] = step2[31];
    step1[32] = vqaddq_s16(step2[32], step2[35]);
    step1[33] = vqaddq_s16(step2[33], step2[34]);
    step1[34] = vqsubq_s16(step2[33], step2[34]);
    step1[35] = vqsubq_s16(step2[32], step2[35]);
    step1[36] = vqsubq_s16(step2[39], step2[36]);
    step1[37] = vqsubq_s16(step2[38], step2[37]);
    step1[38] = vqaddq_s16(step2[38], step2[37]);
    step1[39] = vqaddq_s16(step2[39], step2[36]);
    step1[40] = vqaddq_s16(step2[40], step2[43]);
    step1[41] = vqaddq_s16(step2[41], step2[42]);
    step1[42] = vqsubq_s16(step2[41], step2[42]);
    step1[43] = vqsubq_s16(step2[40], step2[43]);
    step1[44] = vqsubq_s16(step2[47], step2[44]);
    step1[45] = vqsubq_s16(step2[46], step2[45]);
    step1[46] = vqaddq_s16(step2[46], step2[45]);
    step1[47] = vqaddq_s16(step2[47], step2[44]);
    step1[48] = vqaddq_s16(step2[48], step2[51]);
    step1[49] = vqaddq_s16(step2[49], step2[50]);
    step1[50] = vqsubq_s16(step2[49], step2[50]);
    step1[51] = vqsubq_s16(step2[48], step2[51]);
    step1[52] = vqsubq_s16(step2[55], step2[52]);
    step1[53] = vqsubq_s16(step2[54], step2[53]);
    step1[54] = vqaddq_s16(step2[54], step2[53]);
    step1[55] = vqaddq_s16(step2[55], step2[52]);
    step1[56] = vqaddq_s16(step2[56], step2[59]);
    step1[57] = vqaddq_s16(step2[57], step2[58]);
    step1[58] = vqsubq_s16(step2[57], step2[58]);
    step1[59] = vqsubq_s16(step2[56], step2[59]);
    step1[60] = vqsubq_s16(step2[63], step2[60]);
    step1[61] = vqsubq_s16(step2[62], step2[61]);
    step1[62] = vqaddq_s16(step2[62], step2[61]);
    step1[63] = vqaddq_s16(step2[63], step2[60]);

    // stage 6

    (step2[0], step2[1]) = btf_16_neon(step1[0], (cospi[32] as i16), (cospi[32] as i16));
    (step2[2], step2[3]) = btf_16_neon(step1[2], (cospi[48] as i16), (cospi[16] as i16));
    (step2[14], step2[9]) = btf_16_lane_2_3_neon(step1[14], step1[9], c3);
    (step2[10], step2[13]) = btf_16_lane_3_2_neon(step1[10], step1[13], c7);
    (step2[61], step2[34]) = btf_16_lane_0_1_neon(step1[61], step1[34], c2);
    (step2[60], step2[35]) = btf_16_lane_0_1_neon(step1[60], step1[35], c2);
    (step2[36], step2[59]) = btf_16_lane_1_0_neon(step1[36], step1[59], c6);
    (step2[37], step2[58]) = btf_16_lane_1_0_neon(step1[37], step1[58], c6);
    (step2[53], step2[42]) = btf_16_lane_2_3_neon(step1[53], step1[42], c2);
    (step2[52], step2[43]) = btf_16_lane_2_3_neon(step1[52], step1[43], c2);
    (step2[44], step2[51]) = btf_16_lane_3_2_neon(step1[44], step1[51], c6);
    (step2[45], step2[50]) = btf_16_lane_3_2_neon(step1[45], step1[50], c6);

    step2[4] = vqaddq_s16(step1[4], step1[5]);
    step2[5] = vqsubq_s16(step1[4], step1[5]);
    step2[6] = vqsubq_s16(step1[7], step1[6]);
    step2[7] = vqaddq_s16(step1[7], step1[6]);
    step2[8] = step1[8];
    step2[11] = step1[11];
    step2[12] = step1[12];
    step2[15] = step1[15];
    step2[16] = vqaddq_s16(step1[16], step1[19]);
    step2[17] = vqaddq_s16(step1[17], step1[18]);
    step2[18] = vqsubq_s16(step1[17], step1[18]);
    step2[19] = vqsubq_s16(step1[16], step1[19]);
    step2[20] = vqsubq_s16(step1[23], step1[20]);
    step2[21] = vqsubq_s16(step1[22], step1[21]);
    step2[22] = vqaddq_s16(step1[22], step1[21]);
    step2[23] = vqaddq_s16(step1[23], step1[20]);
    step2[24] = vqaddq_s16(step1[24], step1[27]);
    step2[25] = vqaddq_s16(step1[25], step1[26]);
    step2[26] = vqsubq_s16(step1[25], step1[26]);
    step2[27] = vqsubq_s16(step1[24], step1[27]);
    step2[28] = vqsubq_s16(step1[31], step1[28]);
    step2[29] = vqsubq_s16(step1[30], step1[29]);
    step2[30] = vqaddq_s16(step1[30], step1[29]);
    step2[31] = vqaddq_s16(step1[31], step1[28]);
    step2[32] = step1[32];
    step2[33] = step1[33];
    step2[38] = step1[38];
    step2[39] = step1[39];
    step2[40] = step1[40];
    step2[41] = step1[41];
    step2[46] = step1[46];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[49] = step1[49];
    step2[54] = step1[54];
    step2[55] = step1[55];
    step2[56] = step1[56];
    step2[57] = step1[57];
    step2[62] = step1[62];
    step2[63] = step1[63];

    // stage 7

    (step1[6], step1[5]) = btf_16_lane_0_1_neon(step2[6], step2[5], c3);
    (step1[29], step1[18]) = btf_16_lane_2_3_neon(step2[29], step2[18], c3);
    (step1[28], step1[19]) = btf_16_lane_2_3_neon(step2[28], step2[19], c3);
    (step1[20], step1[27]) = btf_16_lane_3_2_neon(step2[20], step2[27], c7);
    (step1[21], step1[26]) = btf_16_lane_3_2_neon(step2[21], step2[26], c7);

    step1[0] = vqaddq_s16(step2[0], step2[3]);
    step1[1] = vqaddq_s16(step2[1], step2[2]);
    step1[2] = vqsubq_s16(step2[1], step2[2]);
    step1[3] = vqsubq_s16(step2[0], step2[3]);
    step1[4] = step2[4];
    step1[7] = step2[7];
    step1[8] = vqaddq_s16(step2[8], step2[11]);
    step1[9] = vqaddq_s16(step2[9], step2[10]);
    step1[10] = vqsubq_s16(step2[9], step2[10]);
    step1[11] = vqsubq_s16(step2[8], step2[11]);
    step1[12] = vqsubq_s16(step2[15], step2[12]);
    step1[13] = vqsubq_s16(step2[14], step2[13]);
    step1[14] = vqaddq_s16(step2[14], step2[13]);
    step1[15] = vqaddq_s16(step2[15], step2[12]);
    step1[16] = step2[16];
    step1[17] = step2[17];
    step1[22] = step2[22];
    step1[23] = step2[23];
    step1[24] = step2[24];
    step1[25] = step2[25];
    step1[30] = step2[30];
    step1[31] = step2[31];
    step1[32] = vqaddq_s16(step2[32], step2[39]);
    step1[33] = vqaddq_s16(step2[33], step2[38]);
    step1[34] = vqaddq_s16(step2[34], step2[37]);
    step1[35] = vqaddq_s16(step2[35], step2[36]);
    step1[36] = vqsubq_s16(step2[35], step2[36]);
    step1[37] = vqsubq_s16(step2[34], step2[37]);
    step1[38] = vqsubq_s16(step2[33], step2[38]);
    step1[39] = vqsubq_s16(step2[32], step2[39]);
    step1[40] = vqsubq_s16(step2[47], step2[40]);
    step1[41] = vqsubq_s16(step2[46], step2[41]);
    step1[42] = vqsubq_s16(step2[45], step2[42]);
    step1[43] = vqsubq_s16(step2[44], step2[43]);
    step1[44] = vqaddq_s16(step2[43], step2[44]);
    step1[45] = vqaddq_s16(step2[42], step2[45]);
    step1[46] = vqaddq_s16(step2[41], step2[46]);
    step1[47] = vqaddq_s16(step2[40], step2[47]);
    step1[48] = vqaddq_s16(step2[48], step2[55]);
    step1[49] = vqaddq_s16(step2[49], step2[54]);
    step1[50] = vqaddq_s16(step2[50], step2[53]);
    step1[51] = vqaddq_s16(step2[51], step2[52]);
    step1[52] = vqsubq_s16(step2[51], step2[52]);
    step1[53] = vqsubq_s16(step2[50], step2[53]);
    step1[54] = vqsubq_s16(step2[49], step2[54]);
    step1[55] = vqsubq_s16(step2[48], step2[55]);
    step1[56] = vqsubq_s16(step2[63], step2[56]);
    step1[57] = vqsubq_s16(step2[62], step2[57]);
    step1[58] = vqsubq_s16(step2[61], step2[58]);
    step1[59] = vqsubq_s16(step2[60], step2[59]);
    step1[60] = vqaddq_s16(step2[59], step2[60]);
    step1[61] = vqaddq_s16(step2[58], step2[61]);
    step1[62] = vqaddq_s16(step2[57], step2[62]);
    step1[63] = vqaddq_s16(step2[56], step2[63]);

    // stage 8

    (step2[13], step2[10]) = btf_16_lane_0_1_neon(step1[13], step1[10], c3);
    (step2[12], step2[11]) = btf_16_lane_0_1_neon(step1[12], step1[11], c3);
    (step2[59], step2[36]) = btf_16_lane_2_3_neon(step1[59], step1[36], c3);
    (step2[58], step2[37]) = btf_16_lane_2_3_neon(step1[58], step1[37], c3);
    (step2[57], step2[38]) = btf_16_lane_2_3_neon(step1[57], step1[38], c3);
    (step2[56], step2[39]) = btf_16_lane_2_3_neon(step1[56], step1[39], c3);
    (step2[40], step2[55]) = btf_16_lane_3_2_neon(step1[40], step1[55], c7);
    (step2[41], step2[54]) = btf_16_lane_3_2_neon(step1[41], step1[54], c7);
    (step2[42], step2[53]) = btf_16_lane_3_2_neon(step1[42], step1[53], c7);
    (step2[43], step2[52]) = btf_16_lane_3_2_neon(step1[43], step1[52], c7);

    step2[0] = vqaddq_s16(step1[0], step1[7]);
    step2[1] = vqaddq_s16(step1[1], step1[6]);
    step2[2] = vqaddq_s16(step1[2], step1[5]);
    step2[3] = vqaddq_s16(step1[3], step1[4]);
    step2[4] = vqsubq_s16(step1[3], step1[4]);
    step2[5] = vqsubq_s16(step1[2], step1[5]);
    step2[6] = vqsubq_s16(step1[1], step1[6]);
    step2[7] = vqsubq_s16(step1[0], step1[7]);
    step2[8] = step1[8];
    step2[9] = step1[9];
    step2[14] = step1[14];
    step2[15] = step1[15];
    step2[16] = vqaddq_s16(step1[16], step1[23]);
    step2[17] = vqaddq_s16(step1[17], step1[22]);
    step2[18] = vqaddq_s16(step1[18], step1[21]);
    step2[19] = vqaddq_s16(step1[19], step1[20]);
    step2[20] = vqsubq_s16(step1[19], step1[20]);
    step2[21] = vqsubq_s16(step1[18], step1[21]);
    step2[22] = vqsubq_s16(step1[17], step1[22]);
    step2[23] = vqsubq_s16(step1[16], step1[23]);
    step2[24] = vqsubq_s16(step1[31], step1[24]);
    step2[25] = vqsubq_s16(step1[30], step1[25]);
    step2[26] = vqsubq_s16(step1[29], step1[26]);
    step2[27] = vqsubq_s16(step1[28], step1[27]);
    step2[28] = vqaddq_s16(step1[28], step1[27]);
    step2[29] = vqaddq_s16(step1[29], step1[26]);
    step2[30] = vqaddq_s16(step1[30], step1[25]);
    step2[31] = vqaddq_s16(step1[31], step1[24]);
    step2[32] = step1[32];
    step2[33] = step1[33];
    step2[34] = step1[34];
    step2[35] = step1[35];
    step2[44] = step1[44];
    step2[45] = step1[45];
    step2[46] = step1[46];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[49] = step1[49];
    step2[50] = step1[50];
    step2[51] = step1[51];
    step2[60] = step1[60];
    step2[61] = step1[61];
    step2[62] = step1[62];
    step2[63] = step1[63];

    // stage 9
    idct64_stage9_neon(&step2, &mut step1, cos_bit);

    // stage 10
    idct64_stage10_neon(&step1, &mut step2, cos_bit);

    // stage 11

    buf[0] = vqaddq_s16(step2[0], step2[63]);
    buf[1] = vqaddq_s16(step2[1], step2[62]);
    buf[2] = vqaddq_s16(step2[2], step2[61]);
    buf[3] = vqaddq_s16(step2[3], step2[60]);
    buf[4] = vqaddq_s16(step2[4], step2[59]);
    buf[5] = vqaddq_s16(step2[5], step2[58]);
    buf[6] = vqaddq_s16(step2[6], step2[57]);
    buf[7] = vqaddq_s16(step2[7], step2[56]);
    buf[8] = vqaddq_s16(step2[8], step2[55]);
    buf[9] = vqaddq_s16(step2[9], step2[54]);
    buf[10] = vqaddq_s16(step2[10], step2[53]);
    buf[11] = vqaddq_s16(step2[11], step2[52]);
    buf[12] = vqaddq_s16(step2[12], step2[51]);
    buf[13] = vqaddq_s16(step2[13], step2[50]);
    buf[14] = vqaddq_s16(step2[14], step2[49]);
    buf[15] = vqaddq_s16(step2[15], step2[48]);
    buf[16] = vqaddq_s16(step2[16], step2[47]);
    buf[17] = vqaddq_s16(step2[17], step2[46]);
    buf[18] = vqaddq_s16(step2[18], step2[45]);
    buf[19] = vqaddq_s16(step2[19], step2[44]);
    buf[20] = vqaddq_s16(step2[20], step2[43]);
    buf[21] = vqaddq_s16(step2[21], step2[42]);
    buf[22] = vqaddq_s16(step2[22], step2[41]);
    buf[23] = vqaddq_s16(step2[23], step2[40]);
    buf[24] = vqaddq_s16(step2[24], step2[39]);
    buf[25] = vqaddq_s16(step2[25], step2[38]);
    buf[26] = vqaddq_s16(step2[26], step2[37]);
    buf[27] = vqaddq_s16(step2[27], step2[36]);
    buf[28] = vqaddq_s16(step2[28], step2[35]);
    buf[29] = vqaddq_s16(step2[29], step2[34]);
    buf[30] = vqaddq_s16(step2[30], step2[33]);
    buf[31] = vqaddq_s16(step2[31], step2[32]);
    buf[32] = vqsubq_s16(step2[31], step2[32]);
    buf[33] = vqsubq_s16(step2[30], step2[33]);
    buf[34] = vqsubq_s16(step2[29], step2[34]);
    buf[35] = vqsubq_s16(step2[28], step2[35]);
    buf[36] = vqsubq_s16(step2[27], step2[36]);
    buf[37] = vqsubq_s16(step2[26], step2[37]);
    buf[38] = vqsubq_s16(step2[25], step2[38]);
    buf[39] = vqsubq_s16(step2[24], step2[39]);
    buf[40] = vqsubq_s16(step2[23], step2[40]);
    buf[41] = vqsubq_s16(step2[22], step2[41]);
    buf[42] = vqsubq_s16(step2[21], step2[42]);
    buf[43] = vqsubq_s16(step2[20], step2[43]);
    buf[44] = vqsubq_s16(step2[19], step2[44]);
    buf[45] = vqsubq_s16(step2[18], step2[45]);
    buf[46] = vqsubq_s16(step2[17], step2[46]);
    buf[47] = vqsubq_s16(step2[16], step2[47]);
    buf[48] = vqsubq_s16(step2[15], step2[48]);
    buf[49] = vqsubq_s16(step2[14], step2[49]);
    buf[50] = vqsubq_s16(step2[13], step2[50]);
    buf[51] = vqsubq_s16(step2[12], step2[51]);
    buf[52] = vqsubq_s16(step2[11], step2[52]);
    buf[53] = vqsubq_s16(step2[10], step2[53]);
    buf[54] = vqsubq_s16(step2[9], step2[54]);
    buf[55] = vqsubq_s16(step2[8], step2[55]);
    buf[56] = vqsubq_s16(step2[7], step2[56]);
    buf[57] = vqsubq_s16(step2[6], step2[57]);
    buf[58] = vqsubq_s16(step2[5], step2[58]);
    buf[59] = vqsubq_s16(step2[4], step2[59]);
    buf[60] = vqsubq_s16(step2[3], step2[60]);
    buf[61] = vqsubq_s16(step2[2], step2[61]);
    buf[62] = vqsubq_s16(step2[1], step2[62]);
    buf[63] = vqsubq_s16(step2[0], step2[63]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64_low1_neon(buf: &mut [int16x8_t; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step1: int16x8_t = vdupq_n_s16(0);
    let mut t32: [int32x4_t; 2] = [vdupq_n_s32(0); 2];

    // stage 1
    // stage 2
    // stage 3
    // stage 4
    // stage 5
    // stage 6

    t32[0] = vmull_n_s16(vget_low_s16(buf[0]), (cospi[32] as i16));
    t32[1] = vmull_n_s16(vget_high_s16(buf[0]), (cospi[32] as i16));

    step1 = vcombine_s16(vrshrn_n_s32(t32[0], INV_COS_BIT), vrshrn_n_s32(t32[1], INV_COS_BIT));
    // stage 7
    // stage 8
    // stage 9
    // stage 10
    // stage 11
    buf[0] = step1;
    buf[1] = step1;
    buf[2] = step1;
    buf[3] = step1;
    buf[4] = step1;
    buf[5] = step1;
    buf[6] = step1;
    buf[7] = step1;
    buf[8] = step1;
    buf[9] = step1;
    buf[10] = step1;
    buf[11] = step1;
    buf[12] = step1;
    buf[13] = step1;
    buf[14] = step1;
    buf[15] = step1;
    buf[16] = step1;
    buf[17] = step1;
    buf[18] = step1;
    buf[19] = step1;
    buf[20] = step1;
    buf[21] = step1;
    buf[22] = step1;
    buf[23] = step1;
    buf[24] = step1;
    buf[25] = step1;
    buf[26] = step1;
    buf[27] = step1;
    buf[28] = step1;
    buf[29] = step1;
    buf[30] = step1;
    buf[31] = step1;
    buf[32] = step1;
    buf[33] = step1;
    buf[34] = step1;
    buf[35] = step1;
    buf[36] = step1;
    buf[37] = step1;
    buf[38] = step1;
    buf[39] = step1;
    buf[40] = step1;
    buf[41] = step1;
    buf[42] = step1;
    buf[43] = step1;
    buf[44] = step1;
    buf[45] = step1;
    buf[46] = step1;
    buf[47] = step1;
    buf[48] = step1;
    buf[49] = step1;
    buf[50] = step1;
    buf[51] = step1;
    buf[52] = step1;
    buf[53] = step1;
    buf[54] = step1;
    buf[55] = step1;
    buf[56] = step1;
    buf[57] = step1;
    buf[58] = step1;
    buf[59] = step1;
    buf[60] = step1;
    buf[61] = step1;
    buf[62] = step1;
    buf[63] = step1;
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64_low8_neon(buf: &mut [int16x8_t; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step2: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let mut step1: [int16x8_t; 64] = [vdupq_n_s16(0); 64];

    let c0: int16x4_t = set_s16x4_neon(((cospi[4] as i16) as i16), ((cospi[60] as i16) as i16), ((cospi[36] as i16) as i16), ((cospi[28] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[20] as i16) as i16), ((cospi[44] as i16) as i16), ((cospi[52] as i16) as i16), ((cospi[12] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c3: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));
    let c4: int16x4_t = set_s16x4_neon(((-(cospi[36] as i16)) as i16), ((-(cospi[28] as i16)) as i16), ((-(cospi[52] as i16)) as i16), ((-(cospi[12] as i16)) as i16));
    let c5: int16x4_t = set_s16x4_neon(((-(cospi[8] as i16)) as i16), ((-(cospi[56] as i16)) as i16), ((-(cospi[40] as i16)) as i16), ((-(cospi[24] as i16)) as i16));
    let c6: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));

    // stage 1
    // stage 2

    step2[0] = buf[0];
    step2[8] = buf[4];
    step2[16] = buf[2];
    step2[24] = buf[6];

    (step2[32], step2[63]) = btf_16_neon(buf[1], (cospi[63] as i16), (cospi[1] as i16));
    (step2[39], step2[56]) = btf_16_neon(buf[7], -(cospi[57] as i16), (cospi[7] as i16));
    (step2[40], step2[55]) = btf_16_neon(buf[5], (cospi[59] as i16), (cospi[5] as i16));
    (step2[47], step2[48]) = btf_16_neon(buf[3], -(cospi[61] as i16), (cospi[3] as i16));

    // stage 3

    step1[0] = step2[0];
    step1[8] = step2[8];

    (step1[16], step1[31]) = btf_16_neon(step2[16], (cospi[62] as i16), (cospi[2] as i16));
    (step1[23], step1[24]) = btf_16_neon(step2[24], -(cospi[58] as i16), (cospi[6] as i16));

    step1[32] = step2[32];
    step1[33] = step2[32];
    step1[38] = step2[39];
    step1[39] = step2[39];
    step1[40] = step2[40];
    step1[41] = step2[40];
    step1[46] = step2[47];
    step1[47] = step2[47];
    step1[48] = step2[48];
    step1[49] = step2[48];
    step1[54] = step2[55];
    step1[55] = step2[55];
    step1[56] = step2[56];
    step1[57] = step2[56];
    step1[62] = step2[63];
    step1[63] = step2[63];

    // stage 4

    step2[0] = step1[0];

    (step2[8], step2[15]) = btf_16_neon(step1[8], (cospi[60] as i16), (cospi[4] as i16));
    (step2[62], step2[33]) = btf_16_lane_0_1_neon(step1[62], step1[33], c0);
    (step2[38], step2[57]) = btf_16_lane_1_0_neon(step1[38], step1[57], c4);
    (step2[54], step2[41]) = btf_16_lane_0_1_neon(step1[54], step1[41], c1);
    (step2[46], step2[49]) = btf_16_lane_3_2_neon(step1[46], step1[49], c4);

    step2[16] = step1[16];
    step2[17] = step1[16];
    step2[22] = step1[23];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[25] = step1[24];
    step2[30] = step1[31];
    step2[31] = step1[31];
    step2[32] = step1[32];
    step2[39] = step1[39];
    step2[40] = step1[40];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[55] = step1[55];
    step2[56] = step1[56];
    step2[63] = step1[63];

    // stage 5

    step1[0] = step2[0];

    (step1[30], step1[17]) = btf_16_lane_0_1_neon(step2[30], step2[17], c2);
    (step1[22], step1[25]) = btf_16_lane_3_2_neon(step2[22], step2[25], c5);

    step1[8] = step2[8];
    step1[9] = step2[8];
    step1[14] = step2[15];
    step1[15] = step2[15];

    step1[16] = step2[16];
    step1[23] = step2[23];
    step1[24] = step2[24];
    step1[31] = step2[31];
    step1[32] = step2[32];
    step1[33] = step2[33];
    step1[34] = step2[33];
    step1[35] = step2[32];
    step1[36] = step2[39];
    step1[37] = step2[38];
    step1[38] = step2[38];
    step1[39] = step2[39];
    step1[40] = step2[40];
    step1[41] = step2[41];
    step1[42] = step2[41];
    step1[43] = step2[40];
    step1[44] = step2[47];
    step1[45] = step2[46];
    step1[46] = step2[46];
    step1[47] = step2[47];
    step1[48] = step2[48];
    step1[49] = step2[49];
    step1[50] = step2[49];
    step1[51] = step2[48];
    step1[52] = step2[55];
    step1[53] = step2[54];
    step1[54] = step2[54];
    step1[55] = step2[55];
    step1[56] = step2[56];
    step1[57] = step2[57];
    step1[58] = step2[57];
    step1[59] = step2[56];
    step1[60] = step2[63];
    step1[61] = step2[62];
    step1[62] = step2[62];
    step1[63] = step2[63];

    // stage 6

    (step2[0], step2[1]) = btf_16_neon(step1[0], (cospi[32] as i16), (cospi[32] as i16));
    (step2[14], step2[9]) = btf_16_lane_2_3_neon(step1[14], step1[9], c3);
    (step2[61], step2[34]) = btf_16_lane_0_1_neon(step1[61], step1[34], c2);
    (step2[60], step2[35]) = btf_16_lane_0_1_neon(step1[60], step1[35], c2);
    (step2[36], step2[59]) = btf_16_lane_1_0_neon(step1[36], step1[59], c5);
    (step2[37], step2[58]) = btf_16_lane_1_0_neon(step1[37], step1[58], c5);
    (step2[53], step2[42]) = btf_16_lane_2_3_neon(step1[53], step1[42], c2);
    (step2[52], step2[43]) = btf_16_lane_2_3_neon(step1[52], step1[43], c2);
    (step2[44], step2[51]) = btf_16_lane_3_2_neon(step1[44], step1[51], c5);
    (step2[45], step2[50]) = btf_16_lane_3_2_neon(step1[45], step1[50], c5);

    step2[8] = step1[8];
    step2[15] = step1[15];
    step2[16] = step1[16];
    step2[17] = step1[17];
    step2[18] = step1[17];
    step2[19] = step1[16];
    step2[20] = step1[23];
    step2[21] = step1[22];
    step2[22] = step1[22];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[25] = step1[25];
    step2[26] = step1[25];
    step2[27] = step1[24];
    step2[28] = step1[31];
    step2[29] = step1[30];
    step2[30] = step1[30];
    step2[31] = step1[31];
    step2[32] = step1[32];
    step2[33] = step1[33];
    step2[38] = step1[38];
    step2[39] = step1[39];
    step2[40] = step1[40];
    step2[41] = step1[41];
    step2[46] = step1[46];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[49] = step1[49];
    step2[54] = step1[54];
    step2[55] = step1[55];
    step2[56] = step1[56];
    step2[57] = step1[57];
    step2[62] = step1[62];
    step2[63] = step1[63];

    // stage 7

    (step1[29], step1[18]) = btf_16_lane_2_3_neon(step2[29], step2[18], c3);
    (step1[28], step1[19]) = btf_16_lane_2_3_neon(step2[28], step2[19], c3);
    (step1[20], step1[27]) = btf_16_lane_3_2_neon(step2[20], step2[27], c6);
    (step1[21], step1[26]) = btf_16_lane_3_2_neon(step2[21], step2[26], c6);

    step1[0] = step2[0];
    step1[1] = step2[1];
    step1[2] = step2[1];
    step1[3] = step2[0];
    step1[8] = step2[8];
    step1[9] = step2[9];
    step1[10] = step2[9];
    step1[11] = step2[8];
    step1[12] = step2[15];
    step1[13] = step2[14];
    step1[14] = step2[14];
    step1[15] = step2[15];
    step1[16] = step2[16];
    step1[17] = step2[17];
    step1[22] = step2[22];
    step1[23] = step2[23];
    step1[24] = step2[24];
    step1[25] = step2[25];
    step1[30] = step2[30];
    step1[31] = step2[31];
    step1[32] = vqaddq_s16(step2[32], step2[39]);
    step1[33] = vqaddq_s16(step2[33], step2[38]);
    step1[34] = vqaddq_s16(step2[34], step2[37]);
    step1[35] = vqaddq_s16(step2[35], step2[36]);
    step1[36] = vqsubq_s16(step2[35], step2[36]);
    step1[37] = vqsubq_s16(step2[34], step2[37]);
    step1[38] = vqsubq_s16(step2[33], step2[38]);
    step1[39] = vqsubq_s16(step2[32], step2[39]);
    step1[40] = vqsubq_s16(step2[47], step2[40]);
    step1[41] = vqsubq_s16(step2[46], step2[41]);
    step1[42] = vqsubq_s16(step2[45], step2[42]);
    step1[43] = vqsubq_s16(step2[44], step2[43]);
    step1[44] = vqaddq_s16(step2[43], step2[44]);
    step1[45] = vqaddq_s16(step2[42], step2[45]);
    step1[46] = vqaddq_s16(step2[41], step2[46]);
    step1[47] = vqaddq_s16(step2[40], step2[47]);
    step1[48] = vqaddq_s16(step2[48], step2[55]);
    step1[49] = vqaddq_s16(step2[49], step2[54]);
    step1[50] = vqaddq_s16(step2[50], step2[53]);
    step1[51] = vqaddq_s16(step2[51], step2[52]);
    step1[52] = vqsubq_s16(step2[51], step2[52]);
    step1[53] = vqsubq_s16(step2[50], step2[53]);
    step1[54] = vqsubq_s16(step2[49], step2[54]);
    step1[55] = vqsubq_s16(step2[48], step2[55]);
    step1[56] = vqsubq_s16(step2[63], step2[56]);
    step1[57] = vqsubq_s16(step2[62], step2[57]);
    step1[58] = vqsubq_s16(step2[61], step2[58]);
    step1[59] = vqsubq_s16(step2[60], step2[59]);
    step1[60] = vqaddq_s16(step2[59], step2[60]);
    step1[61] = vqaddq_s16(step2[58], step2[61]);
    step1[62] = vqaddq_s16(step2[57], step2[62]);
    step1[63] = vqaddq_s16(step2[56], step2[63]);

    // stage 8

    (step2[13], step2[10]) = btf_16_lane_0_1_neon(step1[13], step1[10], c3);
    (step2[12], step2[11]) = btf_16_lane_0_1_neon(step1[12], step1[11], c3);
    (step2[59], step2[36]) = btf_16_lane_2_3_neon(step1[59], step1[36], c3);
    (step2[58], step2[37]) = btf_16_lane_2_3_neon(step1[58], step1[37], c3);
    (step2[57], step2[38]) = btf_16_lane_2_3_neon(step1[57], step1[38], c3);
    (step2[56], step2[39]) = btf_16_lane_2_3_neon(step1[56], step1[39], c3);
    (step2[40], step2[55]) = btf_16_lane_3_2_neon(step1[40], step1[55], c6);
    (step2[41], step2[54]) = btf_16_lane_3_2_neon(step1[41], step1[54], c6);
    (step2[42], step2[53]) = btf_16_lane_3_2_neon(step1[42], step1[53], c6);
    (step2[43], step2[52]) = btf_16_lane_3_2_neon(step1[43], step1[52], c6);

    step2[0] = step1[0];
    step2[1] = step1[1];
    step2[2] = step1[2];
    step2[3] = step1[3];
    step2[4] = step1[3];
    step2[5] = step1[2];
    step2[6] = step1[1];
    step2[7] = step1[0];
    step2[8] = step1[8];
    step2[9] = step1[9];
    step2[14] = step1[14];
    step2[15] = step1[15];
    step2[16] = vqaddq_s16(step1[16], step1[23]);
    step2[17] = vqaddq_s16(step1[17], step1[22]);
    step2[18] = vqaddq_s16(step1[18], step1[21]);
    step2[19] = vqaddq_s16(step1[19], step1[20]);
    step2[20] = vqsubq_s16(step1[19], step1[20]);
    step2[21] = vqsubq_s16(step1[18], step1[21]);
    step2[22] = vqsubq_s16(step1[17], step1[22]);
    step2[23] = vqsubq_s16(step1[16], step1[23]);
    step2[24] = vqsubq_s16(step1[31], step1[24]);
    step2[25] = vqsubq_s16(step1[30], step1[25]);
    step2[26] = vqsubq_s16(step1[29], step1[26]);
    step2[27] = vqsubq_s16(step1[28], step1[27]);
    step2[28] = vqaddq_s16(step1[28], step1[27]);
    step2[29] = vqaddq_s16(step1[29], step1[26]);
    step2[30] = vqaddq_s16(step1[30], step1[25]);
    step2[31] = vqaddq_s16(step1[31], step1[24]);
    step2[32] = step1[32];
    step2[33] = step1[33];
    step2[34] = step1[34];
    step2[35] = step1[35];
    step2[44] = step1[44];
    step2[45] = step1[45];
    step2[46] = step1[46];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[49] = step1[49];
    step2[50] = step1[50];
    step2[51] = step1[51];
    step2[60] = step1[60];
    step2[61] = step1[61];
    step2[62] = step1[62];
    step2[63] = step1[63];

    // stage 9
    idct64_stage9_neon(&step2, &mut step1, cos_bit);

    // stage 10
    idct64_stage10_neon(&step1, &mut step2, cos_bit);

    // stage 11

    buf[0] = vqaddq_s16(step2[0], step2[63]);
    buf[1] = vqaddq_s16(step2[1], step2[62]);
    buf[2] = vqaddq_s16(step2[2], step2[61]);
    buf[3] = vqaddq_s16(step2[3], step2[60]);
    buf[4] = vqaddq_s16(step2[4], step2[59]);
    buf[5] = vqaddq_s16(step2[5], step2[58]);
    buf[6] = vqaddq_s16(step2[6], step2[57]);
    buf[7] = vqaddq_s16(step2[7], step2[56]);
    buf[8] = vqaddq_s16(step2[8], step2[55]);
    buf[9] = vqaddq_s16(step2[9], step2[54]);
    buf[10] = vqaddq_s16(step2[10], step2[53]);
    buf[11] = vqaddq_s16(step2[11], step2[52]);
    buf[12] = vqaddq_s16(step2[12], step2[51]);
    buf[13] = vqaddq_s16(step2[13], step2[50]);
    buf[14] = vqaddq_s16(step2[14], step2[49]);
    buf[15] = vqaddq_s16(step2[15], step2[48]);
    buf[16] = vqaddq_s16(step2[16], step2[47]);
    buf[17] = vqaddq_s16(step2[17], step2[46]);
    buf[18] = vqaddq_s16(step2[18], step2[45]);
    buf[19] = vqaddq_s16(step2[19], step2[44]);
    buf[20] = vqaddq_s16(step2[20], step2[43]);
    buf[21] = vqaddq_s16(step2[21], step2[42]);
    buf[22] = vqaddq_s16(step2[22], step2[41]);
    buf[23] = vqaddq_s16(step2[23], step2[40]);
    buf[24] = vqaddq_s16(step2[24], step2[39]);
    buf[25] = vqaddq_s16(step2[25], step2[38]);
    buf[26] = vqaddq_s16(step2[26], step2[37]);
    buf[27] = vqaddq_s16(step2[27], step2[36]);
    buf[28] = vqaddq_s16(step2[28], step2[35]);
    buf[29] = vqaddq_s16(step2[29], step2[34]);
    buf[30] = vqaddq_s16(step2[30], step2[33]);
    buf[31] = vqaddq_s16(step2[31], step2[32]);
    buf[32] = vqsubq_s16(step2[31], step2[32]);
    buf[33] = vqsubq_s16(step2[30], step2[33]);
    buf[34] = vqsubq_s16(step2[29], step2[34]);
    buf[35] = vqsubq_s16(step2[28], step2[35]);
    buf[36] = vqsubq_s16(step2[27], step2[36]);
    buf[37] = vqsubq_s16(step2[26], step2[37]);
    buf[38] = vqsubq_s16(step2[25], step2[38]);
    buf[39] = vqsubq_s16(step2[24], step2[39]);
    buf[40] = vqsubq_s16(step2[23], step2[40]);
    buf[41] = vqsubq_s16(step2[22], step2[41]);
    buf[42] = vqsubq_s16(step2[21], step2[42]);
    buf[43] = vqsubq_s16(step2[20], step2[43]);
    buf[44] = vqsubq_s16(step2[19], step2[44]);
    buf[45] = vqsubq_s16(step2[18], step2[45]);
    buf[46] = vqsubq_s16(step2[17], step2[46]);
    buf[47] = vqsubq_s16(step2[16], step2[47]);
    buf[48] = vqsubq_s16(step2[15], step2[48]);
    buf[49] = vqsubq_s16(step2[14], step2[49]);
    buf[50] = vqsubq_s16(step2[13], step2[50]);
    buf[51] = vqsubq_s16(step2[12], step2[51]);
    buf[52] = vqsubq_s16(step2[11], step2[52]);
    buf[53] = vqsubq_s16(step2[10], step2[53]);
    buf[54] = vqsubq_s16(step2[9], step2[54]);
    buf[55] = vqsubq_s16(step2[8], step2[55]);
    buf[56] = vqsubq_s16(step2[7], step2[56]);
    buf[57] = vqsubq_s16(step2[6], step2[57]);
    buf[58] = vqsubq_s16(step2[5], step2[58]);
    buf[59] = vqsubq_s16(step2[4], step2[59]);
    buf[60] = vqsubq_s16(step2[3], step2[60]);
    buf[61] = vqsubq_s16(step2[2], step2[61]);
    buf[62] = vqsubq_s16(step2[1], step2[62]);
    buf[63] = vqsubq_s16(step2[0], step2[63]);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64_low16_neon(buf: &mut [int16x8_t; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let mut step2: [int16x8_t; 64] = [vdupq_n_s16(0); 64];
    let mut step1: [int16x8_t; 64] = [vdupq_n_s16(0); 64];

    let c0: int16x4_t = set_s16x4_neon(((cospi[4] as i16) as i16), ((cospi[60] as i16) as i16), ((cospi[36] as i16) as i16), ((cospi[28] as i16) as i16));
    let c1: int16x4_t = set_s16x4_neon(((cospi[20] as i16) as i16), ((cospi[44] as i16) as i16), ((cospi[52] as i16) as i16), ((cospi[12] as i16) as i16));
    let c2: int16x4_t = set_s16x4_neon(((cospi[8] as i16) as i16), ((cospi[56] as i16) as i16), ((cospi[40] as i16) as i16), ((cospi[24] as i16) as i16));
    let c3: int16x4_t = set_s16x4_neon(((cospi[32] as i16) as i16), ((cospi[32] as i16) as i16), ((cospi[16] as i16) as i16), ((cospi[48] as i16) as i16));
    let c4: int16x4_t = set_s16x4_neon(((-(cospi[4] as i16)) as i16), ((-(cospi[60] as i16)) as i16), ((-(cospi[36] as i16)) as i16), ((-(cospi[28] as i16)) as i16));
    let c5: int16x4_t = set_s16x4_neon(((-(cospi[20] as i16)) as i16), ((-(cospi[44] as i16)) as i16), ((-(cospi[52] as i16)) as i16), ((-(cospi[12] as i16)) as i16));
    let c6: int16x4_t = set_s16x4_neon(((-(cospi[8] as i16)) as i16), ((-(cospi[56] as i16)) as i16), ((-(cospi[40] as i16)) as i16), ((-(cospi[24] as i16)) as i16));
    let c7: int16x4_t = set_s16x4_neon(((-(cospi[32] as i16)) as i16), ((-(cospi[32] as i16)) as i16), ((-(cospi[16] as i16)) as i16), ((-(cospi[48] as i16)) as i16));

    // stage 1
    // stage 2

    step2[0] = buf[0];
    step2[4] = buf[8];
    step2[8] = buf[4];
    step2[12] = buf[12];
    step2[16] = buf[2];
    step2[20] = buf[10];
    step2[24] = buf[6];
    step2[28] = buf[14];

    (step2[32], step2[63]) = btf_16_neon(buf[1], (cospi[63] as i16), (cospi[1] as i16));
    (step2[35], step2[60]) = btf_16_neon(buf[15], -(cospi[49] as i16), (cospi[15] as i16));
    (step2[36], step2[59]) = btf_16_neon(buf[9], (cospi[55] as i16), (cospi[9] as i16));
    (step2[39], step2[56]) = btf_16_neon(buf[7], -(cospi[57] as i16), (cospi[7] as i16));
    (step2[40], step2[55]) = btf_16_neon(buf[5], (cospi[59] as i16), (cospi[5] as i16));
    (step2[43], step2[52]) = btf_16_neon(buf[11], -(cospi[53] as i16), (cospi[11] as i16));
    (step2[44], step2[51]) = btf_16_neon(buf[13], (cospi[51] as i16), (cospi[13] as i16));
    (step2[47], step2[48]) = btf_16_neon(buf[3], -(cospi[61] as i16), (cospi[3] as i16));

    // stage 3

    step1[0] = step2[0];
    step1[4] = step2[4];
    step1[8] = step2[8];
    step1[12] = step2[12];

    (step1[16], step1[31]) = btf_16_neon(step2[16], (cospi[62] as i16), (cospi[2] as i16));
    (step1[20], step1[27]) = btf_16_neon(step2[20], (cospi[54] as i16), (cospi[10] as i16));
    (step1[23], step1[24]) = btf_16_neon(step2[24], -(cospi[58] as i16), (cospi[6] as i16));
    (step1[19], step1[28]) = btf_16_neon(step2[28], -(cospi[50] as i16), (cospi[14] as i16));

    step1[32] = step2[32];
    step1[33] = step2[32];
    step1[34] = step2[35];
    step1[35] = step2[35];
    step1[36] = step2[36];
    step1[37] = step2[36];
    step1[38] = step2[39];
    step1[39] = step2[39];
    step1[40] = step2[40];
    step1[41] = step2[40];
    step1[42] = step2[43];
    step1[43] = step2[43];
    step1[44] = step2[44];
    step1[45] = step2[44];
    step1[46] = step2[47];
    step1[47] = step2[47];
    step1[48] = step2[48];
    step1[49] = step2[48];
    step1[50] = step2[51];
    step1[51] = step2[51];
    step1[52] = step2[52];
    step1[53] = step2[52];
    step1[54] = step2[55];
    step1[55] = step2[55];
    step1[56] = step2[56];
    step1[57] = step2[56];
    step1[58] = step2[59];
    step1[59] = step2[59];
    step1[60] = step2[60];
    step1[61] = step2[60];
    step1[62] = step2[63];
    step1[63] = step2[63];

    // stage 4

    step2[0] = step1[0];
    step2[4] = step1[4];

    (step2[8], step2[15]) = btf_16_neon(step1[8], (cospi[60] as i16), (cospi[4] as i16));
    (step2[11], step2[12]) = btf_16_neon(step1[12], -(cospi[52] as i16), (cospi[12] as i16));
    (step2[62], step2[33]) = btf_16_lane_0_1_neon(step1[62], step1[33], c0);
    (step2[34], step2[61]) = btf_16_lane_1_0_neon(step1[34], step1[61], c4);
    (step2[58], step2[37]) = btf_16_lane_2_3_neon(step1[58], step1[37], c0);
    (step2[38], step2[57]) = btf_16_lane_3_2_neon(step1[38], step1[57], c4);
    (step2[54], step2[41]) = btf_16_lane_0_1_neon(step1[54], step1[41], c1);
    (step2[42], step2[53]) = btf_16_lane_1_0_neon(step1[42], step1[53], c5);
    (step2[50], step2[45]) = btf_16_lane_2_3_neon(step1[50], step1[45], c1);
    (step2[46], step2[49]) = btf_16_lane_3_2_neon(step1[46], step1[49], c5);

    step2[16] = step1[16];
    step2[17] = step1[16];
    step2[18] = step1[19];
    step2[19] = step1[19];
    step2[20] = step1[20];
    step2[21] = step1[20];
    step2[22] = step1[23];
    step2[23] = step1[23];
    step2[24] = step1[24];
    step2[25] = step1[24];
    step2[26] = step1[27];
    step2[27] = step1[27];
    step2[28] = step1[28];
    step2[29] = step1[28];
    step2[30] = step1[31];
    step2[31] = step1[31];
    step2[32] = step1[32];
    step2[35] = step1[35];
    step2[36] = step1[36];
    step2[39] = step1[39];
    step2[40] = step1[40];
    step2[43] = step1[43];
    step2[44] = step1[44];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[51] = step1[51];
    step2[52] = step1[52];
    step2[55] = step1[55];
    step2[56] = step1[56];
    step2[59] = step1[59];
    step2[60] = step1[60];
    step2[63] = step1[63];

    // stage 5

    step1[0] = step2[0];

    (step1[4], step1[7]) = btf_16_neon(step2[4], (cospi[56] as i16), (cospi[8] as i16));
    (step1[30], step1[17]) = btf_16_lane_0_1_neon(step2[30], step2[17], c2);
    (step1[18], step1[29]) = btf_16_lane_1_0_neon(step2[18], step2[29], c6);
    (step1[26], step1[21]) = btf_16_lane_2_3_neon(step2[26], step2[21], c2);
    (step1[22], step1[25]) = btf_16_lane_3_2_neon(step2[22], step2[25], c6);

    step1[8] = step2[8];
    step1[9] = step2[8];
    step1[10] = step2[11];
    step1[11] = step2[11];
    step1[12] = step2[12];
    step1[13] = step2[12];
    step1[14] = step2[15];
    step1[15] = step2[15];
    step1[16] = step2[16];
    step1[19] = step2[19];
    step1[20] = step2[20];
    step1[23] = step2[23];
    step1[24] = step2[24];
    step1[27] = step2[27];
    step1[28] = step2[28];
    step1[31] = step2[31];
    step1[32] = vqaddq_s16(step2[32], step2[35]);
    step1[33] = vqaddq_s16(step2[33], step2[34]);
    step1[34] = vqsubq_s16(step2[33], step2[34]);
    step1[35] = vqsubq_s16(step2[32], step2[35]);
    step1[36] = vqsubq_s16(step2[39], step2[36]);
    step1[37] = vqsubq_s16(step2[38], step2[37]);
    step1[38] = vqaddq_s16(step2[38], step2[37]);
    step1[39] = vqaddq_s16(step2[39], step2[36]);
    step1[40] = vqaddq_s16(step2[40], step2[43]);
    step1[41] = vqaddq_s16(step2[41], step2[42]);
    step1[42] = vqsubq_s16(step2[41], step2[42]);
    step1[43] = vqsubq_s16(step2[40], step2[43]);
    step1[44] = vqsubq_s16(step2[47], step2[44]);
    step1[45] = vqsubq_s16(step2[46], step2[45]);
    step1[46] = vqaddq_s16(step2[46], step2[45]);
    step1[47] = vqaddq_s16(step2[47], step2[44]);
    step1[48] = vqaddq_s16(step2[48], step2[51]);
    step1[49] = vqaddq_s16(step2[49], step2[50]);
    step1[50] = vqsubq_s16(step2[49], step2[50]);
    step1[51] = vqsubq_s16(step2[48], step2[51]);
    step1[52] = vqsubq_s16(step2[55], step2[52]);
    step1[53] = vqsubq_s16(step2[54], step2[53]);
    step1[54] = vqaddq_s16(step2[54], step2[53]);
    step1[55] = vqaddq_s16(step2[55], step2[52]);
    step1[56] = vqaddq_s16(step2[56], step2[59]);
    step1[57] = vqaddq_s16(step2[57], step2[58]);
    step1[58] = vqsubq_s16(step2[57], step2[58]);
    step1[59] = vqsubq_s16(step2[56], step2[59]);
    step1[60] = vqsubq_s16(step2[63], step2[60]);
    step1[61] = vqsubq_s16(step2[62], step2[61]);
    step1[62] = vqaddq_s16(step2[62], step2[61]);
    step1[63] = vqaddq_s16(step2[63], step2[60]);

    // stage 6

    (step2[0], step2[1]) = btf_16_neon(step1[0], (cospi[32] as i16), (cospi[32] as i16));
    (step2[14], step2[9]) = btf_16_lane_2_3_neon(step1[14], step1[9], c3);
    (step2[10], step2[13]) = btf_16_lane_3_2_neon(step1[10], step1[13], c7);
    (step2[61], step2[34]) = btf_16_lane_0_1_neon(step1[61], step1[34], c2);
    (step2[60], step2[35]) = btf_16_lane_0_1_neon(step1[60], step1[35], c2);
    (step2[36], step2[59]) = btf_16_lane_1_0_neon(step1[36], step1[59], c6);
    (step2[37], step2[58]) = btf_16_lane_1_0_neon(step1[37], step1[58], c6);
    (step2[53], step2[42]) = btf_16_lane_2_3_neon(step1[53], step1[42], c2);
    (step2[52], step2[43]) = btf_16_lane_2_3_neon(step1[52], step1[43], c2);
    (step2[44], step2[51]) = btf_16_lane_3_2_neon(step1[44], step1[51], c6);
    (step2[45], step2[50]) = btf_16_lane_3_2_neon(step1[45], step1[50], c6);

    step2[4] = step1[4];
    step2[5] = step1[4];
    step2[6] = step1[7];
    step2[7] = step1[7];
    step2[8] = step1[8];
    step2[11] = step1[11];
    step2[12] = step1[12];
    step2[15] = step1[15];
    step2[16] = vqaddq_s16(step1[16], step1[19]);
    step2[17] = vqaddq_s16(step1[17], step1[18]);
    step2[18] = vqsubq_s16(step1[17], step1[18]);
    step2[19] = vqsubq_s16(step1[16], step1[19]);
    step2[20] = vqsubq_s16(step1[23], step1[20]);
    step2[21] = vqsubq_s16(step1[22], step1[21]);
    step2[22] = vqaddq_s16(step1[22], step1[21]);
    step2[23] = vqaddq_s16(step1[23], step1[20]);
    step2[24] = vqaddq_s16(step1[24], step1[27]);
    step2[25] = vqaddq_s16(step1[25], step1[26]);
    step2[26] = vqsubq_s16(step1[25], step1[26]);
    step2[27] = vqsubq_s16(step1[24], step1[27]);
    step2[28] = vqsubq_s16(step1[31], step1[28]);
    step2[29] = vqsubq_s16(step1[30], step1[29]);
    step2[30] = vqaddq_s16(step1[30], step1[29]);
    step2[31] = vqaddq_s16(step1[31], step1[28]);
    step2[32] = step1[32];
    step2[33] = step1[33];
    step2[38] = step1[38];
    step2[39] = step1[39];
    step2[40] = step1[40];
    step2[41] = step1[41];
    step2[46] = step1[46];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[49] = step1[49];
    step2[54] = step1[54];
    step2[55] = step1[55];
    step2[56] = step1[56];
    step2[57] = step1[57];
    step2[62] = step1[62];
    step2[63] = step1[63];

    // stage 7

    (step1[6], step1[5]) = btf_16_lane_0_1_neon(step2[6], step2[5], c3);
    (step1[29], step1[18]) = btf_16_lane_2_3_neon(step2[29], step2[18], c3);
    (step1[28], step1[19]) = btf_16_lane_2_3_neon(step2[28], step2[19], c3);
    (step1[20], step1[27]) = btf_16_lane_3_2_neon(step2[20], step2[27], c7);
    (step1[21], step1[26]) = btf_16_lane_3_2_neon(step2[21], step2[26], c7);

    step1[0] = step2[0];
    step1[1] = step2[1];
    step1[2] = step2[1];
    step1[3] = step2[0];
    step1[4] = step2[4];
    step1[7] = step2[7];
    step1[8] = vqaddq_s16(step2[8], step2[11]);
    step1[9] = vqaddq_s16(step2[9], step2[10]);
    step1[10] = vqsubq_s16(step2[9], step2[10]);
    step1[11] = vqsubq_s16(step2[8], step2[11]);
    step1[12] = vqsubq_s16(step2[15], step2[12]);
    step1[13] = vqsubq_s16(step2[14], step2[13]);
    step1[14] = vqaddq_s16(step2[14], step2[13]);
    step1[15] = vqaddq_s16(step2[15], step2[12]);
    step1[16] = step2[16];
    step1[17] = step2[17];
    step1[22] = step2[22];
    step1[23] = step2[23];
    step1[24] = step2[24];
    step1[25] = step2[25];
    step1[30] = step2[30];
    step1[31] = step2[31];
    step1[32] = vqaddq_s16(step2[32], step2[39]);
    step1[33] = vqaddq_s16(step2[33], step2[38]);
    step1[34] = vqaddq_s16(step2[34], step2[37]);
    step1[35] = vqaddq_s16(step2[35], step2[36]);
    step1[36] = vqsubq_s16(step2[35], step2[36]);
    step1[37] = vqsubq_s16(step2[34], step2[37]);
    step1[38] = vqsubq_s16(step2[33], step2[38]);
    step1[39] = vqsubq_s16(step2[32], step2[39]);
    step1[40] = vqsubq_s16(step2[47], step2[40]);
    step1[41] = vqsubq_s16(step2[46], step2[41]);
    step1[42] = vqsubq_s16(step2[45], step2[42]);
    step1[43] = vqsubq_s16(step2[44], step2[43]);
    step1[44] = vqaddq_s16(step2[43], step2[44]);
    step1[45] = vqaddq_s16(step2[42], step2[45]);
    step1[46] = vqaddq_s16(step2[41], step2[46]);
    step1[47] = vqaddq_s16(step2[40], step2[47]);
    step1[48] = vqaddq_s16(step2[48], step2[55]);
    step1[49] = vqaddq_s16(step2[49], step2[54]);
    step1[50] = vqaddq_s16(step2[50], step2[53]);
    step1[51] = vqaddq_s16(step2[51], step2[52]);
    step1[52] = vqsubq_s16(step2[51], step2[52]);
    step1[53] = vqsubq_s16(step2[50], step2[53]);
    step1[54] = vqsubq_s16(step2[49], step2[54]);
    step1[55] = vqsubq_s16(step2[48], step2[55]);
    step1[56] = vqsubq_s16(step2[63], step2[56]);
    step1[57] = vqsubq_s16(step2[62], step2[57]);
    step1[58] = vqsubq_s16(step2[61], step2[58]);
    step1[59] = vqsubq_s16(step2[60], step2[59]);
    step1[60] = vqaddq_s16(step2[59], step2[60]);
    step1[61] = vqaddq_s16(step2[58], step2[61]);
    step1[62] = vqaddq_s16(step2[57], step2[62]);
    step1[63] = vqaddq_s16(step2[56], step2[63]);

    // stage 8

    (step2[13], step2[10]) = btf_16_lane_0_1_neon(step1[13], step1[10], c3);
    (step2[12], step2[11]) = btf_16_lane_0_1_neon(step1[12], step1[11], c3);
    (step2[59], step2[36]) = btf_16_lane_2_3_neon(step1[59], step1[36], c3);
    (step2[58], step2[37]) = btf_16_lane_2_3_neon(step1[58], step1[37], c3);
    (step2[57], step2[38]) = btf_16_lane_2_3_neon(step1[57], step1[38], c3);
    (step2[56], step2[39]) = btf_16_lane_2_3_neon(step1[56], step1[39], c3);
    (step2[40], step2[55]) = btf_16_lane_3_2_neon(step1[40], step1[55], c7);
    (step2[41], step2[54]) = btf_16_lane_3_2_neon(step1[41], step1[54], c7);
    (step2[42], step2[53]) = btf_16_lane_3_2_neon(step1[42], step1[53], c7);
    (step2[43], step2[52]) = btf_16_lane_3_2_neon(step1[43], step1[52], c7);

    step2[0] = vqaddq_s16(step1[0], step1[7]);
    step2[1] = vqaddq_s16(step1[1], step1[6]);
    step2[2] = vqaddq_s16(step1[2], step1[5]);
    step2[3] = vqaddq_s16(step1[3], step1[4]);
    step2[4] = vqsubq_s16(step1[3], step1[4]);
    step2[5] = vqsubq_s16(step1[2], step1[5]);
    step2[6] = vqsubq_s16(step1[1], step1[6]);
    step2[7] = vqsubq_s16(step1[0], step1[7]);
    step2[8] = step1[8];
    step2[9] = step1[9];
    step2[14] = step1[14];
    step2[15] = step1[15];
    step2[16] = vqaddq_s16(step1[16], step1[23]);
    step2[17] = vqaddq_s16(step1[17], step1[22]);
    step2[18] = vqaddq_s16(step1[18], step1[21]);
    step2[19] = vqaddq_s16(step1[19], step1[20]);
    step2[20] = vqsubq_s16(step1[19], step1[20]);
    step2[21] = vqsubq_s16(step1[18], step1[21]);
    step2[22] = vqsubq_s16(step1[17], step1[22]);
    step2[23] = vqsubq_s16(step1[16], step1[23]);
    step2[24] = vqsubq_s16(step1[31], step1[24]);
    step2[25] = vqsubq_s16(step1[30], step1[25]);
    step2[26] = vqsubq_s16(step1[29], step1[26]);
    step2[27] = vqsubq_s16(step1[28], step1[27]);
    step2[28] = vqaddq_s16(step1[28], step1[27]);
    step2[29] = vqaddq_s16(step1[29], step1[26]);
    step2[30] = vqaddq_s16(step1[30], step1[25]);
    step2[31] = vqaddq_s16(step1[31], step1[24]);
    step2[32] = step1[32];
    step2[33] = step1[33];
    step2[34] = step1[34];
    step2[35] = step1[35];
    step2[44] = step1[44];
    step2[45] = step1[45];
    step2[46] = step1[46];
    step2[47] = step1[47];
    step2[48] = step1[48];
    step2[49] = step1[49];
    step2[50] = step1[50];
    step2[51] = step1[51];
    step2[60] = step1[60];
    step2[61] = step1[61];
    step2[62] = step1[62];
    step2[63] = step1[63];

    // stage 9
    idct64_stage9_neon(&step2, &mut step1, cos_bit);

    // stage 10
    idct64_stage10_neon(&step1, &mut step2, cos_bit);

    // stage 11

    buf[0] = vqaddq_s16(step2[0], step2[63]);
    buf[1] = vqaddq_s16(step2[1], step2[62]);
    buf[2] = vqaddq_s16(step2[2], step2[61]);
    buf[3] = vqaddq_s16(step2[3], step2[60]);
    buf[4] = vqaddq_s16(step2[4], step2[59]);
    buf[5] = vqaddq_s16(step2[5], step2[58]);
    buf[6] = vqaddq_s16(step2[6], step2[57]);
    buf[7] = vqaddq_s16(step2[7], step2[56]);
    buf[8] = vqaddq_s16(step2[8], step2[55]);
    buf[9] = vqaddq_s16(step2[9], step2[54]);
    buf[10] = vqaddq_s16(step2[10], step2[53]);
    buf[11] = vqaddq_s16(step2[11], step2[52]);
    buf[12] = vqaddq_s16(step2[12], step2[51]);
    buf[13] = vqaddq_s16(step2[13], step2[50]);
    buf[14] = vqaddq_s16(step2[14], step2[49]);
    buf[15] = vqaddq_s16(step2[15], step2[48]);
    buf[16] = vqaddq_s16(step2[16], step2[47]);
    buf[17] = vqaddq_s16(step2[17], step2[46]);
    buf[18] = vqaddq_s16(step2[18], step2[45]);
    buf[19] = vqaddq_s16(step2[19], step2[44]);
    buf[20] = vqaddq_s16(step2[20], step2[43]);
    buf[21] = vqaddq_s16(step2[21], step2[42]);
    buf[22] = vqaddq_s16(step2[22], step2[41]);
    buf[23] = vqaddq_s16(step2[23], step2[40]);
    buf[24] = vqaddq_s16(step2[24], step2[39]);
    buf[25] = vqaddq_s16(step2[25], step2[38]);
    buf[26] = vqaddq_s16(step2[26], step2[37]);
    buf[27] = vqaddq_s16(step2[27], step2[36]);
    buf[28] = vqaddq_s16(step2[28], step2[35]);
    buf[29] = vqaddq_s16(step2[29], step2[34]);
    buf[30] = vqaddq_s16(step2[30], step2[33]);
    buf[31] = vqaddq_s16(step2[31], step2[32]);
    buf[32] = vqsubq_s16(step2[31], step2[32]);
    buf[33] = vqsubq_s16(step2[30], step2[33]);
    buf[34] = vqsubq_s16(step2[29], step2[34]);
    buf[35] = vqsubq_s16(step2[28], step2[35]);
    buf[36] = vqsubq_s16(step2[27], step2[36]);
    buf[37] = vqsubq_s16(step2[26], step2[37]);
    buf[38] = vqsubq_s16(step2[25], step2[38]);
    buf[39] = vqsubq_s16(step2[24], step2[39]);
    buf[40] = vqsubq_s16(step2[23], step2[40]);
    buf[41] = vqsubq_s16(step2[22], step2[41]);
    buf[42] = vqsubq_s16(step2[21], step2[42]);
    buf[43] = vqsubq_s16(step2[20], step2[43]);
    buf[44] = vqsubq_s16(step2[19], step2[44]);
    buf[45] = vqsubq_s16(step2[18], step2[45]);
    buf[46] = vqsubq_s16(step2[17], step2[46]);
    buf[47] = vqsubq_s16(step2[16], step2[47]);
    buf[48] = vqsubq_s16(step2[15], step2[48]);
    buf[49] = vqsubq_s16(step2[14], step2[49]);
    buf[50] = vqsubq_s16(step2[13], step2[50]);
    buf[51] = vqsubq_s16(step2[12], step2[51]);
    buf[52] = vqsubq_s16(step2[11], step2[52]);
    buf[53] = vqsubq_s16(step2[10], step2[53]);
    buf[54] = vqsubq_s16(step2[9], step2[54]);
    buf[55] = vqsubq_s16(step2[8], step2[55]);
    buf[56] = vqsubq_s16(step2[7], step2[56]);
    buf[57] = vqsubq_s16(step2[6], step2[57]);
    buf[58] = vqsubq_s16(step2[5], step2[58]);
    buf[59] = vqsubq_s16(step2[4], step2[59]);
    buf[60] = vqsubq_s16(step2[3], step2[60]);
    buf[61] = vqsubq_s16(step2[2], step2[61]);
    buf[62] = vqsubq_s16(step2[1], step2[62]);
    buf[63] = vqsubq_s16(step2[0], step2[63]);
}



// Functions for blocks with eob at DC and within
// topleft 8x8, 16x16, 32x32 corner
#[inline]
#[target_feature(enable = "neon")]
fn lowbd_txfm_1d_neon<const N: usize>(
    buf: &mut [int16x8_t; N],
    tx_type_1d: i32,
    fun_idx: i32,
    cos_bit: i8,
) {
    match N {
        8 => {
            let b: &mut [int16x8_t; 8] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct8_low1_neon(b, cos_bit),
                (0, 1) => idct8_neon(b, cos_bit),
                (1, 0) => iadst8_low1_neon(b, cos_bit),
                (1, 1) => iadst8_neon(b, cos_bit),
                _ => unreachable!("invalid 8-pt lowbd 1D NEON transform dispatch"),
            }
        }
        16 => {
            let b: &mut [int16x8_t; 16] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct16_low1_neon(b, cos_bit),
                (0, 1) => idct16_low8_neon(b, cos_bit),
                (0, 2) => idct16_neon(b, cos_bit),
                (1, 0) => iadst16_low1_neon(b, cos_bit),
                (1, 1) => iadst16_low8_neon(b, cos_bit),
                (1, 2) => iadst16_neon(b, cos_bit),
                _ => unreachable!("invalid 16-pt lowbd 1D NEON transform dispatch"),
            }
        }
        32 => {
            let b: &mut [int16x8_t; 32] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct32_low1_neon(b, cos_bit),
                (0, 1) => idct32_low8_neon(b, cos_bit),
                (0, 2) => idct32_low16_neon(b, cos_bit),
                (0, 3) => idct32_neon(b, cos_bit),
                _ => unreachable!("invalid 32-pt lowbd 1D NEON transform dispatch"),
            }
        }
        64 => {
            let b: &mut [int16x8_t; 64] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct64_low1_neon(b, cos_bit),
                (0, 1) => idct64_low8_neon(b, cos_bit),
                (0, 2) => idct64_low16_neon(b, cos_bit),
                (0, 3) => idct64_low32_neon(b, cos_bit),
                _ => unreachable!("invalid 64-pt lowbd 1D NEON transform dispatch"),
            }
        }
        _ => unreachable!("invalid lowbd 1D NEON size"),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_dc_only_core(dc: i32, rect_scale: bool, shift: [i8; 2]) -> int16x8_t {
    let cospi = cospi_slice(INV_COS_BIT);
    let c32 = cospi[32] as i16;
    let mut v = vdupq_n_s16(dc as i16);
    if rect_scale {
        let lo = vmull_n_s16(vget_low_s16(v), NewInvSqrt2 as i16);
        let lo_s = vqrshrn_n_s32(lo, NewSqrt2Bits);
        v = vcombine_s16(lo_s, lo_s);
    }
    let r0 = vrshrn_n_s32(vmull_n_s16(vget_low_s16(v), c32), INV_COS_BIT);
    v = vcombine_s16(r0, r0);
    if shift[0] != 0 {
        v = vrshlq_s16(v, vdupq_n_s16(shift[0] as i16));
    }
    let r1 = vrshrn_n_s32(vmull_n_s16(vget_low_s16(v), c32), INV_COS_BIT);
    v = vcombine_s16(r1, r1);
    if shift[1] != 0 {
        v = vrshlq_s16(v, vdupq_n_s16(shift[1] as i16));
    }
    v
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_idtx_core<const W: usize, const H: usize, const W_DIV8: usize, const STRIDE: usize>(
    input: &[i32],
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
    b: &mut [[int16x8_t; H]; W_DIV8],
) {
    let (eobx, eoby) = get_eobx_eoby_scan_default(tx_size, eob);
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let buf_size_nonzero_h_div8: usize = (((eoby + 8) >> 3) as usize).min(STRIDE / 8);
    let buf_size_nonzero_w: usize = ((((eobx + 8) >> 3) << 3) as usize).min(W);
    let mut cur_a = [vdupq_n_s16(0); W];

    for i in 0..buf_size_nonzero_h_div8 {
        load_buffer_32bit_to_16bit_neon::<STRIDE>(input, i, &mut cur_a[..buf_size_nonzero_w]);
        if rect_type.abs() == 1 {
            round_shift_for_rect(&mut cur_a[..buf_size_nonzero_w]);
        }
        identity_txfm_round_neon(&mut cur_a[..buf_size_nonzero_w], txw_idx, -(shift[0] as i32));
        let (a_blocks, _) = cur_a.as_chunks::<8>();
        for j in 0..W_DIV8 {
            let (b_blocks, _) = b[j].as_chunks_mut::<8>();
            transpose_s16_8x8(&a_blocks[j], &mut b_blocks[i]);
        }
    }
    for col in b.iter_mut() {
        identity_txfm_round_neon(col, txh_idx, -(shift[1] as i32));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_v_identity_core<
    const W: usize,
    const H: usize,
    const W_DIV8: usize,
    const STRIDE: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
    b: &mut [[int16x8_t; H]; W_DIV8],
) {
    let (eobx, eoby) = get_eobx_eoby_scan_v_identity(tx_size, eob);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let buf_size_nonzero_h_div8: usize = (((eoby + 8) >> 3) as usize).min(STRIDE / 8);
    let buf_size_nonzero_w: usize = ((((eobx + 8) >> 3) << 3) as usize).min(W);
    let fun_idx_x: i32 = lowbd_txfm_all_1d_zeros_idx[eobx as usize];
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let (_ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut cur_a = [vdupq_n_s16(0); W];

    for i in 0..buf_size_nonzero_h_div8 {
        load_buffer_32bit_to_16bit_neon::<STRIDE>(input, i, &mut cur_a[..buf_size_nonzero_w]);
        if rect_type.abs() == 1 {
            round_shift_for_rect(&mut cur_a[..buf_size_nonzero_w]);
        }
        lowbd_txfm_1d_neon(&mut cur_a, row_tx_type, fun_idx_x, INV_COS_BIT as i8);
        round_shift_array_16_neon(&mut cur_a, -(shift[0] as i32));
        if lr_flip == 1 {
            let (a_blocks, _) = cur_a.as_chunks_mut::<8>();
            for j in 0..W_DIV8 {
                flip_buf_ud_8_neon(&mut a_blocks[j]);
                let (b_blocks, _) = b[W_DIV8 - 1 - j].as_chunks_mut::<8>();
                transpose_s16_8x8(&a_blocks[j], &mut b_blocks[i]);
            }
        } else {
            let (a_blocks, _) = cur_a.as_chunks::<8>();
            for j in 0..W_DIV8 {
                let (b_blocks, _) = b[j].as_chunks_mut::<8>();
                transpose_s16_8x8(&a_blocks[j], &mut b_blocks[i]);
            }
        }
    }
    for col in b.iter_mut() {
        identity_txfm_round_neon(col, txh_idx, -(shift[1] as i32));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_h_identity_core<
    const W: usize,
    const H: usize,
    const W_DIV8: usize,
    const STRIDE: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
    b: &mut [[int16x8_t; H]; W_DIV8],
) -> i32 {
    let (eobx, eoby) = get_eobx_eoby_scan_h_identity(tx_size, eob);
    let txw_idx: i32 = get_txw_idx(tx_size);
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let buf_size_nonzero_h_div8: usize = (((eoby + 8) >> 3) as usize).min(STRIDE / 8);
    let buf_size_nonzero_w: usize = ((((eobx + 8) >> 3) << 3) as usize).min(W);
    let fun_idx_y: i32 = lowbd_txfm_all_1d_zeros_idx[eoby as usize];
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, _lr_flip) = flip_cfg(tx_type);
    let mut cur_a = [vdupq_n_s16(0); W];

    for i in 0..buf_size_nonzero_h_div8 {
        load_buffer_32bit_to_16bit_neon::<STRIDE>(input, i, &mut cur_a[..buf_size_nonzero_w]);
        if rect_type.abs() == 1 {
            round_shift_for_rect(&mut cur_a[..buf_size_nonzero_w]);
        }
        identity_txfm_round_neon(&mut cur_a[..buf_size_nonzero_w], txw_idx, -(shift[0] as i32));
        let (a_blocks, _) = cur_a.as_chunks::<8>();
        for j in 0..W_DIV8 {
            let (b_blocks, _) = b[j].as_chunks_mut::<8>();
            transpose_s16_8x8(&a_blocks[j], &mut b_blocks[i]);
        }
    }
    for col in b.iter_mut() {
        lowbd_txfm_1d_neon(col, col_tx_type, fun_idx_y, INV_COS_BIT as i8);
        round_shift_array_16_neon(col, -(shift[1] as i32));
    }
    ud_flip
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_no_identity_core<
    const W: usize,
    const H: usize,
    const W_DIV8: usize,
    const STRIDE: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
    b: &mut [[int16x8_t; H]; W_DIV8],
) -> i32 {
    let (eobx, eoby) = get_eobx_eoby_scan_default(tx_size, eob);
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let buf_size_nonzero_h_div8: usize = (((eoby + 8) >> 3) as usize).min(STRIDE / 8);
    let buf_size_nonzero_w: usize = ((((eobx + 8) >> 3) << 3) as usize).min(W);
    let fun_idx_x: i32 = lowbd_txfm_all_1d_zeros_idx[eobx as usize];
    let fun_idx_y: i32 = lowbd_txfm_all_1d_zeros_idx[eoby as usize];
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut cur_a = [vdupq_n_s16(0); W];

    for i in 0..buf_size_nonzero_h_div8 {
        load_buffer_32bit_to_16bit_neon::<STRIDE>(input, i, &mut cur_a[..buf_size_nonzero_w]);
        if rect_type.abs() == 1 {
            round_shift_for_rect(&mut cur_a[..buf_size_nonzero_w]);
        }
        lowbd_txfm_1d_neon(&mut cur_a, row_tx_type, fun_idx_x, INV_COS_BIT as i8);
        round_shift_array_16_neon(&mut cur_a, -(shift[0] as i32));
        if lr_flip == 1 {
            let (a_blocks, _) = cur_a.as_chunks_mut::<8>();
            for j in 0..W_DIV8 {
                flip_buf_ud_8_neon(&mut a_blocks[j]);
                let (b_blocks, _) = b[W_DIV8 - 1 - j].as_chunks_mut::<8>();
                transpose_s16_8x8(&a_blocks[j], &mut b_blocks[i]);
            }
        } else {
            let (a_blocks, _) = cur_a.as_chunks::<8>();
            for j in 0..W_DIV8 {
                let (b_blocks, _) = b[j].as_chunks_mut::<8>();
                transpose_s16_8x8(&a_blocks[j], &mut b_blocks[i]);
            }
        }
    }
    for col in b.iter_mut() {
        lowbd_txfm_1d_neon(col, col_tx_type, fun_idx_y, INV_COS_BIT as i8);
        round_shift_array_16_neon(col, -(shift[1] as i32));
    }
    ud_flip
}

#[inline(always)]
fn lowbd_small_1d<const M: usize>(
    tx_type_1d: i32,
    input: &[i32; M],
    output: &mut [i32; M],
    stage_range: &[i8; MAX_TXFM_STAGE_NUM],
) {
    match (M, tx_type_1d) {
        (4, 0) => idct4(input, output, INV_COS_BIT as i8, stage_range),
        (4, 1) => iadst4(input, output, INV_COS_BIT as i8, stage_range),
        (4, 2) => iidentity4(input, output, INV_COS_BIT as i8, stage_range),
        (8, 0) => idct8(input, output, INV_COS_BIT as i8, stage_range),
        (8, 1) => iadst8(input, output, INV_COS_BIT as i8, stage_range),
        (8, 2) => iidentity8(input, output, INV_COS_BIT as i8, stage_range),
        (16, 0) => idct16(input, output, INV_COS_BIT as i8, stage_range),
        (16, 1) => iadst16(input, output, INV_COS_BIT as i8, stage_range),
        (16, 2) => iidentity16(input, output, INV_COS_BIT as i8, stage_range),
        _ => unreachable!("invalid small lowbd 1D transform dispatch"),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_small_core<
    const W: usize,
    const H: usize,
    const N: usize,
    const RECT_SCALE: bool,
    const ROW_SHIFT: bool,
    const STAGE_COUNT: usize,
>(
    input: &[i32; N],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    out_res: &mut [[i32; H]; W],
) {
    let mut temp_in_row = [0i32; W];
    let mut temp_in_col = [0i32; H];
    let mut temp_out_col = [0i32; H];
    let mut buf = [[0i32; W]; H];

    let mut stage_range: [i8; MAX_TXFM_STAGE_NUM] = [0; MAX_TXFM_STAGE_NUM];
    for s in 0..STAGE_COUNT {
        stage_range[s] = 16;
    }

    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    for i in 0..H {
        for c in 0..W {
            let val = input[i + c * H];
            temp_in_row[c] = if RECT_SCALE {
                round_shift(val as i64 * NewInvSqrt2 as i64, NewSqrt2Bits)
            } else {
                val
            };
        }
        lowbd_small_1d::<W>(row_tx_type, &temp_in_row, &mut buf[i], &stage_range);
        if ROW_SHIFT {
            round_shift_array_slice(&mut buf[i], -(shift[0] as i32));
        }
    }

    for c in 0..W {
        let src_c = if lr_flip == 0 { c } else { W - c - 1 };
        for r in 0..H {
            temp_in_col[r] = clamp_value(buf[r][src_c], 16);
        }
        lowbd_small_1d::<H>(col_tx_type, &temp_in_col, &mut temp_out_col, &stage_range);
        round_shift_array_slice(&mut temp_out_col, -(shift[1] as i32));

        if ud_flip == 0 {
            out_res[c] = temp_out_col;
        } else {
            temp_out_col.reverse();
            out_res[c] = temp_out_col;
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_add_small<
    const W: usize,
    const H: usize,
    const N: usize,
    const RECT_SCALE: bool,
    const ROW_SHIFT: bool,
    const STAGE_COUNT: usize,
>(
    input: &[i32],
    mut output: Plane2DMut<'_, u8>,
    tx_type: TX_TYPE,
    shift: [i8; 2],
) {
    expect_dims_mut(&output, W, H);
    let input_arr: &[i32; N] = input[..N].try_into().unwrap();
    let mut out_res = [[0i32; H]; W];
    lowbd_inv_txfm2d_small_core::<W, H, N, RECT_SCALE, ROW_SHIFT, STAGE_COUNT>(
        input_arr,
        tx_type,
        shift,
        &mut out_res,
    );
    for r in 0..H {
        let row = row_mut_arr::<u8, W>(&mut output, r);
        for c in 0..W {
            row[c] = clip_pixel((row[c] as i32) + out_res[c][r]);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_sized_core<
    const W: usize,
    const H: usize,
    const W_DIV8: usize,
    const STRIDE: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
    b: &mut [[int16x8_t; H]; W_DIV8],
) -> i32 {
    match tx_type as i32 {
        IDTX => {
            lowbd_inv_txfm2d_idtx_core::<W, H, W_DIV8, STRIDE>(input, tx_size, eob, shift, b);
            0
        }
        H_DCT | H_ADST | H_FLIPADST => {
            lowbd_inv_txfm2d_v_identity_core::<W, H, W_DIV8, STRIDE>(
                input, tx_type, tx_size, eob, shift, b,
            );
            0
        }
        V_DCT | V_ADST | V_FLIPADST => lowbd_inv_txfm2d_h_identity_core::<W, H, W_DIV8, STRIDE>(
            input, tx_type, tx_size, eob, shift, b,
        ),
        _ => lowbd_inv_txfm2d_no_identity_core::<W, H, W_DIV8, STRIDE>(
            input, tx_type, tx_size, eob, shift, b,
        ),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_add_sized<
    const W: usize,
    const H: usize,
    const W_DIV8: usize,
    const STRIDE: usize,
>(
    input: &[i32],
    mut output: Plane2DMut<'_, u8>,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
) {
    expect_dims_mut(&output, W, H);
    if eob == 1 && (tx_type as i32) == DCT_DCT {
        let rect_scale = get_rect_tx_log_ratio(W as i32, H as i32).abs() == 1;
        let dc = lowbd_inv_txfm2d_dc_only_core(input[0], rect_scale, shift);
        if W >= 16 {
            for r in 0..H {
                for chunk in row_mut_arr::<u8, W>(&mut output, r).as_chunks_mut::<16>().0 {
                    st_u8x16(chunk, lowbd_get_recon_16x16_neon(ld_u8x16(chunk), dc, dc));
                }
            }
        } else if W == 8 {
            for r in 0..H {
                let row = row_mut_arr::<u8, 8>(&mut output, r);
                let pred = vreinterpretq_s16_u16(vmovl_u8(load_u8x8(row)));
                st_u8x8(row, vqmovun_s16(vaddq_s16(pred, dc)));
            }
        }
        return;
    }

    let mut b = [[vdupq_n_s16(0); H]; W_DIV8];
    let ud_flip =
        lowbd_inv_txfm2d_sized_core::<W, H, W_DIV8, STRIDE>(input, tx_type, tx_size, eob, shift, &mut b);
    if W >= 16 {
        for r in 0..H {
            let bi = if ud_flip != 0 { H - 1 - r } else { r };
            for (col, chunk) in row_mut_arr::<u8, W>(&mut output, r)
                .as_chunks_mut::<16>()
                .0
                .iter_mut()
                .enumerate()
            {
                st_u8x16(
                    chunk,
                    lowbd_get_recon_16x16_neon(ld_u8x16(chunk), b[2 * col][bi], b[2 * col + 1][bi]),
                );
            }
        }
    } else if W == 8 {
        let c0 = &b[0];
        for r in 0..H {
            let bi = if ud_flip != 0 { H - 1 - r } else { r };
            let row = row_mut_arr::<u8, 8>(&mut output, r);
            let pred = vreinterpretq_s16_u16(vmovl_u8(load_u8x8(row)));
            st_u8x8(row, vqmovun_s16(vaddq_s16(pred, c0[bi])));
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn lowbd_inv_txfm2d_add_plane(
    input_slice: &[i32],
    output: Plane2DMut<'_, u8>,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
) {
    match tx_size as i32 {
        TX_4X4 => lowbd_inv_txfm2d_add_small::<4, 4, 16, false, false, 7>(input_slice, output, tx_type, shift),
        TX_4X8 => lowbd_inv_txfm2d_add_small::<4, 8, 32, true, false, 8>(input_slice, output, tx_type, shift),
        TX_8X4 => lowbd_inv_txfm2d_add_small::<8, 4, 32, true, false, 8>(input_slice, output, tx_type, shift),
        TX_4X16 => lowbd_inv_txfm2d_add_small::<4, 16, 64, false, true, 10>(input_slice, output, tx_type, shift),
        TX_16X4 => lowbd_inv_txfm2d_add_small::<16, 4, 64, false, true, 10>(input_slice, output, tx_type, shift),
        TX_8X8 => lowbd_inv_txfm2d_add_sized::<8, 8, 1, 8>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_8X16 => lowbd_inv_txfm2d_add_sized::<8, 16, 1, 16>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_16X8 => lowbd_inv_txfm2d_add_sized::<16, 8, 2, 8>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_16X16 => lowbd_inv_txfm2d_add_sized::<16, 16, 2, 16>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_8X32 => lowbd_inv_txfm2d_add_sized::<8, 32, 1, 32>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_32X8 => lowbd_inv_txfm2d_add_sized::<32, 8, 4, 8>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_16X32 => lowbd_inv_txfm2d_add_sized::<16, 32, 2, 32>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_32X16 => lowbd_inv_txfm2d_add_sized::<32, 16, 4, 16>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_32X32 => lowbd_inv_txfm2d_add_sized::<32, 32, 4, 32>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_16X64 => lowbd_inv_txfm2d_add_sized::<16, 64, 2, 32>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_64X16 => lowbd_inv_txfm2d_add_sized::<64, 16, 8, 16>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_32X64 => lowbd_inv_txfm2d_add_sized::<32, 64, 4, 32>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_64X32 => lowbd_inv_txfm2d_add_sized::<64, 32, 8, 32>(input_slice, output, tx_type, tx_size, eob, shift),
        TX_64X64 => lowbd_inv_txfm2d_add_sized::<64, 64, 8, 32>(input_slice, output, tx_type, tx_size, eob, shift),
        _ => debug_assert!(false),
    }
}

// SAFETY: caller guarantees `input` points to at least the full initialized
// `min(32, tx_size_wide[tx_size]) * min(32, tx_size_high[tx_size])` block of
// `i32` coefficients, `output` covers `tx_size_high[tx_size]` rows of
// `tx_size_wide[tx_size]` initialized, writable `u8` pixels at row stride
// `stride`, and `tx_size`, `tx_type`, and `eob` are valid AV1 transform
// parameters.
pub unsafe extern "C-unwind" fn av1_lowbd_inv_txfm2d_add_neon(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
) {
    let (col, row) = (tx_size_wide[tx_size as usize], tx_size_high[tx_size as usize]);
    let in_s = core::slice::from_raw_parts(input, (AOMMIN(32, col) * AOMMIN(32, row)) as usize);
    let sp = av1_inv_txfm_shift_ls[tx_size as usize];
    lowbd_inv_txfm2d_add_plane(in_s, Plane2DMut::from_raw(output, stride as isize, col as usize, row as usize), tx_type, tx_size, eob, [*sp, *sp.add(1)]);
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam`,
// `dqcoeff` points to at least the full initialized
// `min(32, tx_size_wide[tx_size]) * min(32, tx_size_high[tx_size])` block of
// `tran_low_t` coefficients, and `dst` covers `tx_size_high[tx_size]` rows of
// `tx_size_wide[tx_size]` initialized, writable `u8` pixels at row stride
// `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm_add_neon(
    dqcoeff: *const tran_low_t,
    dst: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let p = &*txfm_param;
    if p.lossless == 0 {
        av1_lowbd_inv_txfm2d_add_neon(dqcoeff, dst, stride, p.tx_type, p.tx_size, p.eob);
    } else {
        av1_inv_txfm_add_c(dqcoeff, dst, stride, txfm_param);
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
    #[cfg(not(miri))] // Miri does not implement `llvm.aarch64.neon.srshl.v4i32` (`vrshlq_s32`).
    fn concurrent_neighbor_av1_lowbd_inv_txfm2d_add_4x4() {
        const STRIDE: usize = 16;
        const H: usize = 4;
        let mut frame = vec![100u8; STRIDE * H];
        let mut coeff0 = [0i32; 16];
        coeff0[0] = 64;
        let mut coeff1 = [0i32; 16];
        coeff1[0] = -64;
        let base = frame.as_mut_ptr();
        let p0 = SendMutPtr(base);
        // SAFETY: `4 < STRIDE`, disjoint neighbor columns `[4..8)`.
        let p1 = SendMutPtr(unsafe { base.add(4) });
        let barrier = Arc::new(Barrier::new(2));

        let b0 = barrier.clone();
        let t0 = std::thread::spawn(move || {
            let p = p0;
            b0.wait();
            // SAFETY: thread exclusively accesses columns `[0..4)` across `0..4`.
            unsafe {
                av1_lowbd_inv_txfm2d_add_neon(
                    coeff0.as_ptr(),
                    p.0,
                    STRIDE as i32,
                    DCT_DCT as TX_TYPE,
                    TX_4X4 as TX_SIZE,
                    1,
                );
            }
        });

        let b1 = barrier;
        let t1 = std::thread::spawn(move || {
            let p = p1;
            b1.wait();
            // SAFETY: thread exclusively accesses columns `[4..8)` across `0..4`.
            unsafe {
                av1_lowbd_inv_txfm2d_add_neon(
                    coeff1.as_ptr(),
                    p.0,
                    STRIDE as i32,
                    DCT_DCT as TX_TYPE,
                    TX_4X4 as TX_SIZE,
                    1,
                );
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();

        for y in 0..H {
            assert!(frame[y * STRIDE] > 100);
            assert!(frame[y * STRIDE + 4] < 100);
        }
    }

    /// Row views of a positive-stride and a negative-stride `Plane2DMut` on
    /// neighboring blocks do not conflict. This covers the views only: Miri has
    /// no `vrshlq_s32`, so `concurrent_neighbor_av1_lowbd_inv_txfm2d_add_4x4`
    /// runs the kernel.
    #[test]
    fn miri_concurrent_plane_row_views_with_negative_stride() {
        const STRIDE: usize = 16;
        const H: usize = 4;
        let mut frame = vec![100u8; STRIDE * H];
        let base = frame.as_mut_ptr();
        let p0 = SendMutPtr(base);
        // SAFETY: last row col `[4..8)` for negative-stride bottom-up `Plane2DMut`.
        let p1 = SendMutPtr(unsafe { base.add((H - 1) * STRIDE + 4) });
        let barrier = Arc::new(Barrier::new(2));

        let b0 = barrier.clone();
        let t0 = std::thread::spawn(move || {
            let p = p0;
            b0.wait();
            // SAFETY: same plane as `av1_lowbd_inv_txfm2d_add_neon` builds, over `[0..4)`.
            let mut plane = unsafe { Plane2DMut::from_raw(p.0, STRIDE as isize, 4, H) };
            for y in 0..H {
                for px in plane.row_mut(y) {
                    *px = px.saturating_add(10);
                }
            }
        });

        let b1 = barrier;
        let t1 = std::thread::spawn(move || {
            let p = p1;
            b1.wait();
            // SAFETY: the bottom-up plane covers disjoint columns `[4..8)`.
            let mut plane = unsafe { Plane2DMut::from_raw(p.0, -(STRIDE as isize), 4, H) };
            for y in 0..H {
                for px in plane.row_mut(y) {
                    *px = px.saturating_sub(10);
                }
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();

        for y in 0..H {
            assert_eq!(&frame[y * STRIDE..y * STRIDE + 4], &[110; 4]);
            assert_eq!(&frame[y * STRIDE + 4..y * STRIDE + 8], &[90; 4]);
        }
    }
}
