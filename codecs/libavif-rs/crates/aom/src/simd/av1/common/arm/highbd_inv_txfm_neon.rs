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

// Translated by hand from upstream/aom/av1/common/arm/highbd_inv_txfm_neon.c
// (ADR 0056). Intrinsic sequences, helper structure, and names follow the
// original; only the AOM_ARCH_AARCH64 branches are retained. Value-based NEON
// intrinsics and all 1D/2D transform cores run in safe Rust over fixed-size
// arrays; `unsafe` is confined to the raw-pointer boundary loads/stores and
// RTCD entry points.
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut, unused_parens)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_inv_txfm2d::av1_inv_txfm_shift_ls;
use crate::av1::common::av1_txfm::{
    cospi_slice, flip_cfg, get_log_range, get_log_range_out, get_rect_tx_log_ratio, sinpi_slice,
};
use crate::av1::common::blockd::av1_ext_tx_used;
use crate::av1::common::idct::{av1_highbd_iwht4x4_add, cast_to_int32};
use crate::simd::av1__common__arm__av1_txfm_neon::load_s32x4;
use crate::simd::av1__common__inv_txfm_tables::{
    av1_eob_to_eobxy_default, hitx_1d_tab, lowbd_txfm_all_1d_zeros_idx, tx_size_wide_log2_eob,
    vitx_1d_tab,
};
use crate::types::{TxfmParam, tran_low_t};
use core::arch::aarch64::*;

// ---------------------------------------------------------------------------
// Header items used by the original translation unit: the constants and types.
// Tables and functions come from the modules imported above.

// aom_dsp/txfm_common.h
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
const TX_SIZES_ALL: i32 = 19;
const TX_SIZES: i32 = TX_4X8;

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
const TX_TYPES: i32 = 16;

// av1/common/av1_inv_txfm1d_cfg.h
const INV_COS_BIT: i32 = 12;

// av1/common/av1_txfm.h
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;
// 2^12 / sqrt(2)
const NewInvSqrt2: i32 = 2896;

// ---------------------------------------------------------------------------

macro_rules! TRANSPOSE_4X4 {
    ($x0:expr, $x1:expr, $x2:expr, $x3:expr, $y0:expr, $y1:expr, $y2:expr, $y3:expr) => {{
        let swap_low: int32x4x2_t = vtrnq_s32($x0, $x1);
        let swap_high: int32x4x2_t = vtrnq_s32($x2, $x3);
        $y0 = vreinterpretq_s32_s64(vzip1q_s64(
            vreinterpretq_s64_s32(swap_low.0),
            vreinterpretq_s64_s32(swap_high.0),
        ));
        $y1 = vreinterpretq_s32_s64(vzip1q_s64(
            vreinterpretq_s64_s32(swap_low.1),
            vreinterpretq_s64_s32(swap_high.1),
        ));
        $y2 = vreinterpretq_s32_s64(vzip2q_s64(
            vreinterpretq_s64_s32(swap_low.0),
            vreinterpretq_s64_s32(swap_high.0),
        ));
        $y3 = vreinterpretq_s32_s64(vzip2q_s64(
            vreinterpretq_s64_s32(swap_low.1),
            vreinterpretq_s64_s32(swap_high.1),
        ));
    }};
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_4x4(buf: &mut [int32x4_t; 4]) {
    TRANSPOSE_4X4!(buf[0], buf[1], buf[2], buf[3], buf[0], buf[1], buf[2], buf[3]);
}

#[inline]
#[target_feature(enable = "neon")]
fn transpose_8x8(in_: &[int32x4_t; 16], out: &mut [int32x4_t; 16]) {
    TRANSPOSE_4X4!(in_[0], in_[2], in_[4], in_[6], out[0], out[2], out[4], out[6]);
    TRANSPOSE_4X4!(in_[1], in_[3], in_[5], in_[7], out[8], out[10], out[12], out[14]);
    TRANSPOSE_4X4!(in_[8], in_[10], in_[12], in_[14], out[1], out[3], out[5], out[7]);
    TRANSPOSE_4X4!(in_[9], in_[11], in_[13], in_[15], out[9], out[11], out[13], out[15]);
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_array_32_neon(buf: &mut [int32x4_t], bit: i32) {
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    for elem in buf.iter_mut() {
        *elem = vrshlq_s32(*elem, v_bit);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_buf_32(buf: &mut [int32x4_t], shift: i32) {
    if shift != 0 {
        let v_shift: int32x4_t = vdupq_n_s32(-shift);
        for elem in buf.iter_mut() {
            *elem = vrshlq_s32(*elem, v_shift);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn round_shift_rect_array_32_neon(buf: &mut [int32x4_t]) {
    for elem in buf.iter_mut() {
        let r0: int32x4_t = vmulq_n_s32(*elem, NewInvSqrt2);
        *elem = vrshrq_n_s32::<NewSqrt2Bits>(r0);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn half_btf_neon_r(
    n0: i32,
    w0: int32x4_t,
    n1: i32,
    w1: int32x4_t,
    v_bit: int32x4_t,
    rnding: int32x4_t,
) -> int32x4_t {
    let mut x = vmlaq_n_s32(rnding, w0, n0);
    x = vmlaq_n_s32(x, w1, n1);
    vshlq_s32(x, v_bit)
}

#[inline]
#[target_feature(enable = "neon")]
fn half_btf_neon_mode11_r(
    n0: i32,
    w0: int32x4_t,
    n1: i32,
    w1: int32x4_t,
    v_bit: int32x4_t,
    rnding: int32x4_t,
) -> int32x4_t {
    let mut x = vmlaq_n_s32(rnding, w0, -n0);
    x = vmlaq_n_s32(x, w1, -n1);
    vshlq_s32(x, v_bit)
}

#[inline]
#[target_feature(enable = "neon")]
fn half_btf_neon_mode01_r(
    n0: i32,
    w0: int32x4_t,
    n1: i32,
    w1: int32x4_t,
    v_bit: int32x4_t,
    rnding: int32x4_t,
) -> int32x4_t {
    let mut x = vmlaq_n_s32(rnding, w0, n0);
    x = vmlsq_n_s32(x, w1, n1);
    vshlq_s32(x, v_bit)
}

#[inline]
#[target_feature(enable = "neon")]
fn half_btf_neon_mode10_r(
    n0: i32,
    w0: int32x4_t,
    n1: i32,
    w1: int32x4_t,
    v_bit: int32x4_t,
    rnding: int32x4_t,
) -> int32x4_t {
    let mut x = vmlaq_n_s32(rnding, w1, n1);
    x = vmlsq_n_s32(x, w0, n0);
    vshlq_s32(x, v_bit)
}

#[inline]
#[target_feature(enable = "neon")]
fn half_btf_0_neon_r(
    n0: i32,
    w0: int32x4_t,
    v_bit: int32x4_t,
    rnding: int32x4_t,
) -> int32x4_t {
    let x = vmlaq_n_s32(rnding, w0, n0);
    vshlq_s32(x, v_bit)
}

#[inline]
#[target_feature(enable = "neon")]
fn half_btf_0_m_neon_r(
    n0: i32,
    w0: int32x4_t,
    v_bit: int32x4_t,
    rnding: int32x4_t,
) -> int32x4_t {
    let x = vmlaq_n_s32(rnding, w0, -n0);
    vshlq_s32(x, v_bit)
}

#[inline(always)]
fn flip_buf_neon<const N: usize>(buf: &mut [int32x4_t; N]) {
    buf.reverse();
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_clamp_u16(u: uint16x8_t, min: uint16x8_t, max: uint16x8_t) -> uint16x8_t {
    let mut clamped = vminq_s16(vreinterpretq_s16_u16(u), vreinterpretq_s16_u16(max));
    clamped = vmaxq_s16(clamped, vreinterpretq_s16_u16(min));
    vreinterpretq_u16_s16(clamped)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_clamp_s32_neon(buf: &mut [int32x4_t], clamp_lo: int32x4_t, clamp_hi: int32x4_t) {
    for elem in buf.iter_mut() {
        *elem = vminq_s32(vmaxq_s32(*elem, clamp_lo), clamp_hi);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_get_recon_8x8_neon(
    pred: uint16x8_t,
    res0: int32x4_t,
    res1: int32x4_t,
    bd: i32,
) -> uint16x8_t {
    let v_zero: uint16x8_t = vdupq_n_u16(0);
    let min_clip_val: int32x4_t = vreinterpretq_s32_u16(v_zero);
    let max_clip_val: int32x4_t = vdupq_n_s32((1 << bd) - 1);
    let mut x0 = vreinterpretq_u16_s32(vaddw_s16(res0, vreinterpret_s16_u16(vget_low_u16(pred))));
    let mut x1 = vreinterpretq_u16_s32(vaddw_s16(res1, vreinterpret_s16_u16(vget_high_u16(pred))));
    x0 = vreinterpretq_u16_s32(vmaxq_s32(vreinterpretq_s32_u16(x0), min_clip_val));
    x0 = vreinterpretq_u16_s32(vminq_s32(vreinterpretq_s32_u16(x0), max_clip_val));
    x1 = vreinterpretq_u16_s32(vmaxq_s32(vreinterpretq_s32_u16(x1), min_clip_val));
    x1 = vreinterpretq_u16_s32(vminq_s32(vreinterpretq_s32_u16(x1), max_clip_val));
    vcombine_u16(
        vqmovn_u32(vreinterpretq_u32_u16(x0)),
        vqmovn_u32(vreinterpretq_u32_u16(x1)),
    )
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_get_recon_4xn_neon(pred: uint16x4_t, res0: int32x4_t, bd: i32) -> uint16x4_t {
    let x0_: uint16x4_t =
        vreinterpret_u16_s16(vmovn_s32(vaddw_s16(res0, vreinterpret_s16_u16(pred))));
    let mut x0: uint16x8_t = vcombine_u16(x0_, x0_);
    let vmin: uint16x8_t = vdupq_n_u16(0);
    let vmax: uint16x8_t = vdupq_n_u16(((1 << bd) - 1) as u16);
    x0 = highbd_clamp_u16(x0, vmin, vmax);
    vget_low_u16(x0)
}

#[inline]
#[target_feature(enable = "neon")]
fn get_recon_8x8(
    pred: uint16x8_t,
    res_lo: int32x4_t,
    res_hi: int32x4_t,
    bd: i32,
) -> uint16x8_t {
    let x0 = vreinterpretq_u16_s32(vaddw_s16(res_lo, vreinterpret_s16_u16(vget_low_u16(pred))));
    let x1 = vreinterpretq_u16_s32(vaddw_s16(res_hi, vreinterpret_s16_u16(vget_high_u16(pred))));
    let x2: uint16x8_t = vcombine_u16(
        vqmovn_u32(vreinterpretq_u32_u16(x0)),
        vqmovn_u32(vreinterpretq_u32_u16(x1)),
    );
    let vmin: uint16x8_t = vdupq_n_u16(0);
    let vmax: uint16x8_t = vdupq_n_u16(((1 << bd) - 1) as u16);
    highbd_clamp_u16(x2, vmin, vmax)
}

#[inline]
#[target_feature(enable = "neon")]
fn flip_lr_4x4(in_: &mut [int32x4_t; 4]) {
    for v in in_.iter_mut() {
        let u0 = vrev64q_u32(vreinterpretq_u32_s32(*v));
        *v = vreinterpretq_s32_u32(vextq_u32::<2>(u0, u0));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn flip_lr_8x8(in_: &mut [int32x4_t; 16]) {
    for r in 0..8 {
        let lo = vrev64q_s32(in_[2 * r]);
        let lo = vextq_s32::<2>(lo, lo);
        let hi = vrev64q_s32(in_[2 * r + 1]);
        let hi = vextq_s32::<2>(hi, hi);
        in_[2 * r] = hi;
        in_[2 * r + 1] = lo;
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn flip_ud_8x8(in_: &mut [int32x4_t; 16]) {
    for r in 0..4 {
        let r2 = 7 - r;
        in_.swap(2 * r, 2 * r2);
        in_.swap(2 * r + 1, 2 * r2 + 1);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn recon_buffer_4x4(
    in_: &mut [int32x4_t; 4],
    pred: [uint16x4_t; 4],
    shift: i32,
    bd: i32,
) -> [uint16x4_t; 4] {
    round_shift_buf_32(in_, shift);

    let u0 = vaddw_u16(vreinterpretq_u32_s32(in_[0]), pred[0]);
    let u1 = vaddw_u16(vreinterpretq_u32_s32(in_[1]), pred[1]);
    let u2 = vaddw_u16(vreinterpretq_u32_s32(in_[2]), pred[2]);
    let u3 = vaddw_u16(vreinterpretq_u32_s32(in_[3]), pred[3]);

    let mut u4: uint16x8_t = vcombine_u16(vqmovn_u32(u0), vqmovn_u32(u1));
    let mut u5: uint16x8_t = vcombine_u16(vqmovn_u32(u2), vqmovn_u32(u3));
    let vmin: uint16x8_t = vdupq_n_u16(0);
    let vmax: uint16x8_t = vdupq_n_u16(((1 << bd) - 1) as u16);
    u4 = highbd_clamp_u16(u4, vmin, vmax);
    u5 = highbd_clamp_u16(u5, vmin, vmax);

    [
        vget_low_u16(u4),
        vget_high_u16(u4),
        vget_low_u16(u5),
        vget_high_u16(u5),
    ]
}

#[inline]
#[target_feature(enable = "neon")]
fn recon_buffer_8x8(
    in_: &mut [int32x4_t; 16],
    pred: [uint16x8_t; 8],
    shift: i32,
    bd: i32,
) -> [uint16x8_t; 8] {
    round_shift_buf_32(in_, shift);
    [
        get_recon_8x8(pred[0], in_[0], in_[1], bd),
        get_recon_8x8(pred[1], in_[2], in_[3], bd),
        get_recon_8x8(pred[2], in_[4], in_[5], bd),
        get_recon_8x8(pred[3], in_[6], in_[7], bd),
        get_recon_8x8(pred[4], in_[8], in_[9], bd),
        get_recon_8x8(pred[5], in_[10], in_[11], bd),
        get_recon_8x8(pred[6], in_[12], in_[13], bd),
        get_recon_8x8(pred[7], in_[14], in_[15], bd),
    ]
}

// SAFETY: caller guarantees `output` covers `H` rows of 4 initialized, writable
// `u16` pixels at row stride `stride`.
#[inline]
unsafe fn highbd_write_buffer_4xn_neon<const H: usize>(
    col0: &[int32x4_t; H],
    output: *mut u16,
    stride: i32,
    flipud: i32,
    bd: i32,
) {
    let s = stride as isize;
    let (base, step) = if flipud != 0 {
        (output.offset(((H - 1) as isize) * s), -s)
    } else {
        (output, s)
    };
    for i in 0..H {
        let row_ptr = base.offset((i as isize) * step);
        let v = vld1_u16(row_ptr);
        vst1_u16(row_ptr, highbd_get_recon_4xn_neon(v, col0[i], bd));
    }
}

// SAFETY: caller guarantees `output` covers `H` rows of 8 initialized, writable
// `u16` pixels at row stride `stride`.
#[inline]
unsafe fn highbd_write_buffer_8xn_neon<const H: usize>(
    col0: &[int32x4_t; H],
    col1: &[int32x4_t; H],
    output: *mut u16,
    stride: i32,
    flipud: i32,
    bd: i32,
) {
    let s = stride as isize;
    let (base, step) = if flipud != 0 {
        (output.offset(((H - 1) as isize) * s), -s)
    } else {
        (output, s)
    };
    for i in 0..H {
        let row_ptr = base.offset((i as isize) * step);
        let v = vld1q_u16(row_ptr);
        vst1q_u16(row_ptr, highbd_get_recon_8x8_neon(v, col0[i], col1[i], bd));
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_32bit_input<const STRIDE: usize>(
    in_: &[i32],
    strip_idx: usize,
    out: &mut [int32x4_t],
) {
    let strip_idx = strip_idx.min(STRIDE / 4 - 1);
    for (dst, col) in out.iter_mut().zip(in_.chunks_exact(STRIDE)) {
        *dst = load_s32x4(&col.as_chunks::<4>().0[strip_idx]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_4x4_tile<const STRIDE: usize>(
    in_rows: &[i32],
    col_strip: usize,
    out: &mut [int32x4_t; 4],
) {
    let col_strip = col_strip.min(STRIDE / 4 - 1);
    for (dst, row) in out.iter_mut().zip(in_rows.chunks_exact(STRIDE)) {
        *dst = load_s32x4(&row.as_chunks::<4>().0[col_strip]);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_4x4(coeff: &[i32; 16], in_: &mut [int32x4_t; 4]) {
    let (chunks, _) = coeff.as_chunks::<4>();
    in_[0] = load_s32x4(&chunks[0]);
    in_[1] = load_s32x4(&chunks[1]);
    in_[2] = load_s32x4(&chunks[2]);
    in_[3] = load_s32x4(&chunks[3]);
}

#[inline]
#[target_feature(enable = "neon")]
fn load_buffer_8x8(coeff: &[i32; 64], in_: &mut [int32x4_t; 16]) {
    let (chunks, _) = coeff.as_chunks::<4>();
    for (dst, chunk) in in_.iter_mut().zip(chunks.iter()) {
        *dst = load_s32x4(chunk);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn addsub_neon(
    in0: int32x4_t,
    in1: int32x4_t,
    clamp_lo: int32x4_t,
    clamp_hi: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let mut a0: int32x4_t = vaddq_s32(in0, in1);
    let mut a1: int32x4_t = vsubq_s32(in0, in1);

    a0 = vmaxq_s32(a0, clamp_lo);
    a0 = vminq_s32(a0, clamp_hi);
    a1 = vmaxq_s32(a1, clamp_lo);
    a1 = vminq_s32(a1, clamp_hi);

    (a0, a1)
}

#[inline]
#[target_feature(enable = "neon")]
fn shift_and_clamp_neon(
    in0: int32x4_t,
    in1: int32x4_t,
    clamp_lo: int32x4_t,
    clamp_hi: int32x4_t,
    v_shift: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let mut in0_w_offset: int32x4_t = vrshlq_s32(in0, v_shift);
    let mut in1_w_offset: int32x4_t = vrshlq_s32(in1, v_shift);

    in0_w_offset = vmaxq_s32(in0_w_offset, clamp_lo);
    in0_w_offset = vminq_s32(in0_w_offset, clamp_hi);
    in1_w_offset = vmaxq_s32(in1_w_offset, clamp_lo);
    in1_w_offset = vminq_s32(in1_w_offset, clamp_hi);

    (in0_w_offset, in1_w_offset)
}

#[inline]
#[target_feature(enable = "neon")]
fn neg_shift_neon(
    in0: int32x4_t,
    in1: int32x4_t,
    clamp_lo: int32x4_t,
    clamp_hi: int32x4_t,
    v_shift: int32x4_t,
    offset: int32x4_t,
) -> (int32x4_t, int32x4_t) {
    let mut a0: int32x4_t = vaddq_s32(offset, in0);
    let mut a1: int32x4_t = vsubq_s32(offset, in1);

    a0 = vshlq_s32(a0, v_shift);
    a1 = vshlq_s32(a1, v_shift);

    a0 = vmaxq_s32(a0, clamp_lo);
    a0 = vminq_s32(a0, clamp_hi);
    a1 = vmaxq_s32(a1, clamp_lo);
    a1 = vminq_s32(a1, clamp_hi);

    (a0, a1)
}

#[inline]
#[target_feature(enable = "neon")]
fn idct32_stage4_neon(bf1: &mut [int32x4_t; 32], cospi: &[i32; 64], v_bit: int32x4_t, rnding: int32x4_t) {
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    temp1 = half_btf_neon_mode10_r(cospi[8], bf1[17], cospi[56], bf1[30], v_bit, rnding);
    bf1[30] =
        half_btf_neon_r(cospi[56], bf1[17], cospi[8], bf1[30], v_bit, rnding);
    bf1[17] = temp1;

    temp2 = half_btf_neon_mode11_r(cospi[56], bf1[18], cospi[8], bf1[29], v_bit, rnding);
    bf1[29] = half_btf_neon_mode10_r(cospi[8], bf1[18], cospi[56], bf1[29], v_bit, rnding);
    bf1[18] = temp2;

    temp1 = half_btf_neon_mode10_r(cospi[40], bf1[21], cospi[24], bf1[26], v_bit, rnding);
    bf1[26] =
        half_btf_neon_r(cospi[24], bf1[21], cospi[40], bf1[26], v_bit, rnding);
    bf1[21] = temp1;

    temp2 = half_btf_neon_mode11_r(cospi[24], bf1[22], cospi[40], bf1[25], v_bit, rnding);
    bf1[25] = half_btf_neon_mode10_r(cospi[40], bf1[22], cospi[24], bf1[25], v_bit, rnding);
    bf1[22] = temp2;
}

#[inline]
#[target_feature(enable = "neon")]
fn idct32_stage5_neon(bf1: &mut [int32x4_t; 32], cospi: &[i32; 64], clamp_lo: int32x4_t, clamp_hi: int32x4_t, v_bit: int32x4_t, rnding: int32x4_t) {
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    temp1 = half_btf_neon_mode10_r(cospi[16], bf1[9], cospi[48], bf1[14], v_bit, rnding);
    bf1[14] =
        half_btf_neon_r(cospi[48], bf1[9], cospi[16], bf1[14], v_bit, rnding);
    bf1[9] = temp1;

    temp2 = half_btf_neon_mode11_r(cospi[48], bf1[10], cospi[16], bf1[13], v_bit, rnding);
    bf1[13] = half_btf_neon_mode10_r(cospi[16], bf1[10], cospi[48], bf1[13], v_bit, rnding);
    bf1[10] = temp2;

    (bf1[16], bf1[19]) = addsub_neon(bf1[16], bf1[19], clamp_lo, clamp_hi);
    (bf1[17], bf1[18]) = addsub_neon(bf1[17], bf1[18], clamp_lo, clamp_hi);
    (bf1[23], bf1[20]) = addsub_neon(bf1[23], bf1[20], clamp_lo, clamp_hi);
    (bf1[22], bf1[21]) = addsub_neon(bf1[22], bf1[21], clamp_lo, clamp_hi);
    (bf1[24], bf1[27]) = addsub_neon(bf1[24], bf1[27], clamp_lo, clamp_hi);
    (bf1[25], bf1[26]) = addsub_neon(bf1[25], bf1[26], clamp_lo, clamp_hi);
    (bf1[31], bf1[28]) = addsub_neon(bf1[31], bf1[28], clamp_lo, clamp_hi);
    (bf1[30], bf1[29]) = addsub_neon(bf1[30], bf1[29], clamp_lo, clamp_hi);
}

#[inline]
#[target_feature(enable = "neon")]
fn idct32_stage6_neon(bf1: &mut [int32x4_t; 32], cospi: &[i32; 64], clamp_lo: int32x4_t, clamp_hi: int32x4_t, v_bit: int32x4_t, rnding: int32x4_t) {
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    temp1 =
        half_btf_neon_mode10_r(cospi[32], bf1[5], cospi[32], bf1[6], v_bit, rnding);
    bf1[6] =
        half_btf_neon_r(cospi[32], bf1[5], cospi[32], bf1[6], v_bit, rnding);
    bf1[5] = temp1;

    (bf1[8], bf1[11]) = addsub_neon(bf1[8], bf1[11], clamp_lo, clamp_hi);
    (bf1[9], bf1[10]) = addsub_neon(bf1[9], bf1[10], clamp_lo, clamp_hi);
    (bf1[15], bf1[12]) = addsub_neon(bf1[15], bf1[12], clamp_lo, clamp_hi);
    (bf1[14], bf1[13]) = addsub_neon(bf1[14], bf1[13], clamp_lo, clamp_hi);

    temp1 = half_btf_neon_mode10_r(cospi[16], bf1[18], cospi[48], bf1[29], v_bit, rnding);
    bf1[29] =
        half_btf_neon_r(cospi[48], bf1[18], cospi[16], bf1[29], v_bit, rnding);
    bf1[18] = temp1;
    temp2 = half_btf_neon_mode10_r(cospi[16], bf1[19], cospi[48], bf1[28], v_bit, rnding);
    bf1[28] =
        half_btf_neon_r(cospi[48], bf1[19], cospi[16], bf1[28], v_bit, rnding);
    bf1[19] = temp2;
    temp1 = half_btf_neon_mode11_r(cospi[48], bf1[20], cospi[16], bf1[27], v_bit, rnding);
    bf1[27] = half_btf_neon_mode10_r(cospi[16], bf1[20], cospi[48], bf1[27], v_bit, rnding);
    bf1[20] = temp1;
    temp2 = half_btf_neon_mode11_r(cospi[48], bf1[21], cospi[16], bf1[26], v_bit, rnding);
    bf1[26] = half_btf_neon_mode10_r(cospi[16], bf1[21], cospi[48], bf1[26], v_bit, rnding);
    bf1[21] = temp2;
}

#[inline]
#[target_feature(enable = "neon")]
fn idct32_stage7_neon(bf1: &mut [int32x4_t; 32], cospi: &[i32; 64], clamp_lo: int32x4_t, clamp_hi: int32x4_t, v_bit: int32x4_t, rnding: int32x4_t) {
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    (bf1[0], bf1[7]) = addsub_neon(bf1[0], bf1[7], clamp_lo, clamp_hi);
    (bf1[1], bf1[6]) = addsub_neon(bf1[1], bf1[6], clamp_lo, clamp_hi);
    (bf1[2], bf1[5]) = addsub_neon(bf1[2], bf1[5], clamp_lo, clamp_hi);
    (bf1[3], bf1[4]) = addsub_neon(bf1[3], bf1[4], clamp_lo, clamp_hi);
    temp1 = half_btf_neon_mode10_r(cospi[32], bf1[10], cospi[32], bf1[13], v_bit, rnding);
    bf1[13] =
        half_btf_neon_r(cospi[32], bf1[10], cospi[32], bf1[13], v_bit, rnding);
    bf1[10] = temp1;
    temp2 = half_btf_neon_mode10_r(cospi[32], bf1[11], cospi[32], bf1[12], v_bit, rnding);
    bf1[12] =
        half_btf_neon_r(cospi[32], bf1[11], cospi[32], bf1[12], v_bit, rnding);
    bf1[11] = temp2;

    (bf1[16], bf1[23]) = addsub_neon(bf1[16], bf1[23], clamp_lo, clamp_hi);
    (bf1[17], bf1[22]) = addsub_neon(bf1[17], bf1[22], clamp_lo, clamp_hi);
    (bf1[18], bf1[21]) = addsub_neon(bf1[18], bf1[21], clamp_lo, clamp_hi);
    (bf1[19], bf1[20]) = addsub_neon(bf1[19], bf1[20], clamp_lo, clamp_hi);
    (bf1[31], bf1[24]) = addsub_neon(bf1[31], bf1[24], clamp_lo, clamp_hi);
    (bf1[30], bf1[25]) = addsub_neon(bf1[30], bf1[25], clamp_lo, clamp_hi);
    (bf1[29], bf1[26]) = addsub_neon(bf1[29], bf1[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[27]) = addsub_neon(bf1[28], bf1[27], clamp_lo, clamp_hi);
}

#[inline]
#[target_feature(enable = "neon")]
fn idct32_stage8_neon(bf1: &mut [int32x4_t; 32], cospi: &[i32; 64], clamp_lo: int32x4_t, clamp_hi: int32x4_t, v_bit: int32x4_t, rnding: int32x4_t) {
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    (bf1[0], bf1[15]) = addsub_neon(bf1[0], bf1[15], clamp_lo, clamp_hi);
    (bf1[1], bf1[14]) = addsub_neon(bf1[1], bf1[14], clamp_lo, clamp_hi);
    (bf1[2], bf1[13]) = addsub_neon(bf1[2], bf1[13], clamp_lo, clamp_hi);
    (bf1[3], bf1[12]) = addsub_neon(bf1[3], bf1[12], clamp_lo, clamp_hi);
    (bf1[4], bf1[11]) = addsub_neon(bf1[4], bf1[11], clamp_lo, clamp_hi);
    (bf1[5], bf1[10]) = addsub_neon(bf1[5], bf1[10], clamp_lo, clamp_hi);
    (bf1[6], bf1[9]) = addsub_neon(bf1[6], bf1[9], clamp_lo, clamp_hi);
    (bf1[7], bf1[8]) = addsub_neon(bf1[7], bf1[8], clamp_lo, clamp_hi);
    temp1 = half_btf_neon_mode10_r(cospi[32], bf1[20], cospi[32], bf1[27], v_bit, rnding);
    bf1[27] =
        half_btf_neon_r(cospi[32], bf1[20], cospi[32], bf1[27], v_bit, rnding);
    bf1[20] = temp1;
    temp2 = half_btf_neon_mode10_r(cospi[32], bf1[21], cospi[32], bf1[26], v_bit, rnding);
    bf1[26] =
        half_btf_neon_r(cospi[32], bf1[21], cospi[32], bf1[26], v_bit, rnding);
    bf1[21] = temp2;
    temp1 = half_btf_neon_mode10_r(cospi[32], bf1[22], cospi[32], bf1[25], v_bit, rnding);
    bf1[25] =
        half_btf_neon_r(cospi[32], bf1[22], cospi[32], bf1[25], v_bit, rnding);
    bf1[22] = temp1;
    temp2 = half_btf_neon_mode10_r(cospi[32], bf1[23], cospi[32], bf1[24], v_bit, rnding);
    bf1[24] =
        half_btf_neon_r(cospi[32], bf1[23], cospi[32], bf1[24], v_bit, rnding);
    bf1[23] = temp2;
}

#[inline]
#[target_feature(enable = "neon")]
fn idct32_stage9_neon(bf1: &[int32x4_t; 32], out: &mut [int32x4_t; 32], do_cols: i32, bd: i32, out_shift: i32, clamp_lo: int32x4_t, clamp_hi: int32x4_t) {
    (out[0], out[31]) = addsub_neon(bf1[0], bf1[31], clamp_lo, clamp_hi);
    (out[1], out[30]) = addsub_neon(bf1[1], bf1[30], clamp_lo, clamp_hi);
    (out[2], out[29]) = addsub_neon(bf1[2], bf1[29], clamp_lo, clamp_hi);
    (out[3], out[28]) = addsub_neon(bf1[3], bf1[28], clamp_lo, clamp_hi);
    (out[4], out[27]) = addsub_neon(bf1[4], bf1[27], clamp_lo, clamp_hi);
    (out[5], out[26]) = addsub_neon(bf1[5], bf1[26], clamp_lo, clamp_hi);
    (out[6], out[25]) = addsub_neon(bf1[6], bf1[25], clamp_lo, clamp_hi);
    (out[7], out[24]) = addsub_neon(bf1[7], bf1[24], clamp_lo, clamp_hi);
    (out[8], out[23]) = addsub_neon(bf1[8], bf1[23], clamp_lo, clamp_hi);
    (out[9], out[22]) = addsub_neon(bf1[9], bf1[22], clamp_lo, clamp_hi);
    (out[10], out[21]) = addsub_neon(bf1[10], bf1[21], clamp_lo, clamp_hi);
    (out[11], out[20]) = addsub_neon(bf1[11], bf1[20], clamp_lo, clamp_hi);
    (out[12], out[19]) = addsub_neon(bf1[12], bf1[19], clamp_lo, clamp_hi);
    (out[13], out[18]) = addsub_neon(bf1[13], bf1[18], clamp_lo, clamp_hi);
    (out[14], out[17]) = addsub_neon(bf1[14], bf1[17], clamp_lo, clamp_hi);
    (out[15], out[16]) = addsub_neon(bf1[15], bf1[16], clamp_lo, clamp_hi);

    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        round_shift_buf_32(out, out_shift);
        highbd_clamp_s32_neon(out, clamp_lo_out, clamp_hi_out);
    }
}

#[target_feature(enable = "neon")]
fn idct4x4_neon(buf: &mut [int32x4_t; 4], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let mut clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    let mut u0: int32x4_t = vdupq_n_s32(0);
    let mut u1: int32x4_t = vdupq_n_s32(0);
    let mut u2: int32x4_t = vdupq_n_s32(0);
    let mut u3: int32x4_t = vdupq_n_s32(0);
    let mut v0: int32x4_t = vdupq_n_s32(0);
    let mut v1: int32x4_t = vdupq_n_s32(0);
    let mut v2: int32x4_t = vdupq_n_s32(0);
    let mut v3: int32x4_t = vdupq_n_s32(0);
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);

    // Stage 0-1-2
    u0 = buf[0];
    u1 = buf[1];
    u2 = buf[2];
    u3 = buf[3];

    let v_bit: int32x4_t = vdupq_n_s32(-bit);

    x = vmlaq_n_s32(rnding, u0, cospi[32]);
    y = vmulq_n_s32(u2, cospi[32]);
    v0 = vaddq_s32(x, y);
    v0 = vshlq_s32(v0, v_bit);

    v1 = vsubq_s32(x, y);
    v1 = vshlq_s32(v1, v_bit);

    x = vmlaq_n_s32(rnding, u1, cospi[48]);
    v2 = vmlsq_n_s32(x, u3, cospi[16]);
    v2 = vshlq_s32(v2, v_bit);

    x = vmlaq_n_s32(rnding, u1, cospi[16]);
    v3 = vmlaq_n_s32(x, u3, cospi[48]);
    v3 = vshlq_s32(v3, v_bit);
    // Stage 3
    (buf[0], buf[3]) = addsub_neon(v0, v3, clamp_lo, clamp_hi);
    (buf[1], buf[2]) = addsub_neon(v1, v2, clamp_lo, clamp_hi);

    if !(do_cols != 0) {
        log_range = get_log_range_out(bd);
        clamp_lo = vdupq_n_s32(-(1 << (log_range - 1)));
        clamp_hi = vdupq_n_s32((1 << (log_range - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        (buf[0], buf[3]) = shift_and_clamp_neon(buf[0], buf[3], clamp_lo, clamp_hi, v_shift);
        (buf[1], buf[2]) = shift_and_clamp_neon(buf[1], buf[2], clamp_lo, clamp_hi, v_shift);
    }
}

#[target_feature(enable = "neon")]
fn iadst4x4_neon(buf: &mut [int32x4_t; 4], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let sinpi: &[i32; 5] = sinpi_slice(bit);
    let zero: int32x4_t = vdupq_n_s32(0);
    let mut rnding: int64x2_t = vdupq_n_s64(1i64 << (bit + 4 - 1));
    let mul: int32x2_t = vdup_n_s32(1 << 4);
    let mut t: int32x4_t = vdupq_n_s32(0);
    let mut s0: int32x4_t = vdupq_n_s32(0);
    let mut s1: int32x4_t = vdupq_n_s32(0);
    let mut s2: int32x4_t = vdupq_n_s32(0);
    let mut s3: int32x4_t = vdupq_n_s32(0);
    let mut s4: int32x4_t = vdupq_n_s32(0);
    let mut s5: int32x4_t = vdupq_n_s32(0);
    let mut s6: int32x4_t = vdupq_n_s32(0);
    let mut s7: int32x4_t = vdupq_n_s32(0);
    let mut x0: int32x4_t = vdupq_n_s32(0);
    let mut x1: int32x4_t = vdupq_n_s32(0);
    let mut x2: int32x4_t = vdupq_n_s32(0);
    let mut x3: int32x4_t = vdupq_n_s32(0);
    let mut u0: int32x4_t = vdupq_n_s32(0);
    let mut u1: int32x4_t = vdupq_n_s32(0);
    let mut u2: int32x4_t = vdupq_n_s32(0);
    let mut u3: int32x4_t = vdupq_n_s32(0);

    x0 = buf[0];
    x1 = buf[1];
    x2 = buf[2];
    x3 = buf[3];

    s0 = vmulq_n_s32(x0, sinpi[1]);
    s1 = vmulq_n_s32(x0, sinpi[2]);
    s2 = vmulq_n_s32(x1, sinpi[3]);
    s3 = vmulq_n_s32(x2, sinpi[4]);
    s4 = vmulq_n_s32(x2, sinpi[1]);
    s5 = vmulq_n_s32(x3, sinpi[2]);
    s6 = vmulq_n_s32(x3, sinpi[4]);
    t = vsubq_s32(x0, x2);
    s7 = vaddq_s32(t, x3);

    t = vaddq_s32(s0, s3);
    s0 = vaddq_s32(t, s5);
    t = vsubq_s32(s1, s4);
    s1 = vsubq_s32(t, s6);
    s3 = s2;
    s2 = vmulq_n_s32(s7, sinpi[3]);

    u0 = vaddq_s32(s0, s3);
    u1 = vaddq_s32(s1, s3);
    u2 = s2;
    t = vaddq_s32(s0, s1);
    u3 = vsubq_s32(t, s3);

    // u0
    let mut u0x: int32x4x2_t = int32x4x2_t(vdupq_n_s32(0), vdupq_n_s32(0));
    u0x.0 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u0)), mul));
    u0x.0 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u0x.0), rnding));

    u0 = vextq_s32::<1>(u0, zero);
    u0x.1 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u0)), mul));
    u0x.1 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u0x.1), rnding));

    u0x.0 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u0x.0),
        vreinterpretq_s16_s32(zero),
    ));
    u0x.1 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u0x.1),
        vreinterpretq_s16_s32(zero),
    ));

    u0x = vzipq_s32(u0x.0, u0x.1);
    u0 = vreinterpretq_s32_s64(vzip1q_s64(
        vreinterpretq_s64_s32(u0x.0),
        vreinterpretq_s64_s32(u0x.1),
    ));
    // u1
    let mut u1x: int32x4x2_t = int32x4x2_t(vdupq_n_s32(0), vdupq_n_s32(0));
    u1x.0 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u1)), mul));
    u1x.0 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u1x.0), rnding));

    u1 = vextq_s32::<1>(u1, zero);
    u1x.1 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u1)), mul));
    u1x.1 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u1x.1), rnding));

    u1x.0 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u1x.0),
        vreinterpretq_s16_s32(zero),
    ));
    u1x.1 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u1x.1),
        vreinterpretq_s16_s32(zero),
    ));

    u1x = vzipq_s32(u1x.0, u1x.1);
    u1 = vreinterpretq_s32_s64(vzip1q_s64(
        vreinterpretq_s64_s32(u1x.0),
        vreinterpretq_s64_s32(u1x.1),
    ));

    // u2
    let mut u2x: int32x4x2_t = int32x4x2_t(vdupq_n_s32(0), vdupq_n_s32(0));
    u2x.0 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u2)), mul));
    u2x.0 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u2x.0), rnding));

    u2 = vextq_s32::<1>(u2, zero);
    u2x.1 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u2)), mul));
    u2x.1 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u2x.1), rnding));

    u2x.0 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u2x.0),
        vreinterpretq_s16_s32(zero),
    ));
    u2x.1 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u2x.1),
        vreinterpretq_s16_s32(zero),
    ));

    u2x = vzipq_s32(u2x.0, u2x.1);
    u2 = vreinterpretq_s32_s64(vzip1q_s64(
        vreinterpretq_s64_s32(u2x.0),
        vreinterpretq_s64_s32(u2x.1),
    ));

    // u3
    let mut u3x: int32x4x2_t = int32x4x2_t(vdupq_n_s32(0), vdupq_n_s32(0));
    u3x.0 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u3)), mul));
    u3x.0 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u3x.0), rnding));

    u3 = vextq_s32::<1>(u3, zero);
    u3x.1 = vreinterpretq_s32_s64(vmull_s32(vmovn_s64(vreinterpretq_s64_s32(u3)), mul));
    u3x.1 = vreinterpretq_s32_s64(vaddq_s64(vreinterpretq_s64_s32(u3x.1), rnding));

    u3x.0 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u3x.0),
        vreinterpretq_s16_s32(zero),
    ));
    u3x.1 = vreinterpretq_s32_s16(vextq_s16::<1>(
        vreinterpretq_s16_s32(u3x.1),
        vreinterpretq_s16_s32(zero),
    ));

    u3x = vzipq_s32(u3x.0, u3x.1);
    u3 = vreinterpretq_s32_s64(vzip1q_s64(
        vreinterpretq_s64_s32(u3x.0),
        vreinterpretq_s64_s32(u3x.1),
    ));

    buf[0] = u0;
    buf[1] = u1;
    buf[2] = u2;
    buf[3] = u3;

    if !(do_cols != 0) {
        let log_range: i32 = get_log_range_out(bd);
        let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
        let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "neon")]
fn iidentity4_neon(buf: &mut [int32x4_t; 4], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let _ = bit;
    let mut zero: int32x4_t = vdupq_n_s32(0);
    let mut fact: int32x2_t = vdup_n_s32(NewSqrt2);
    let mut a0: int32x4x2_t = int32x4x2_t(vdupq_n_s32(0), vdupq_n_s32(0));
    let rnding: int64x2_t = vdupq_n_s64((1 << (NewSqrt2Bits - 1)) as i64);

    for i in 0..4 {
        a0.0 = vreinterpretq_s32_s64(vmlal_s32(
            rnding,
            vmovn_s64(vreinterpretq_s64_s32(buf[(i) as usize])),
            fact,
        ));
        a0.0 = vreinterpretq_s32_s64(vshrq_n_s64::<NewSqrt2Bits>(vreinterpretq_s64_s32(a0.0)));
        a0.1 = vextq_s32::<1>(buf[(i) as usize], zero);
        a0.1 =
            vreinterpretq_s32_s64(vmlal_s32(rnding, vmovn_s64(vreinterpretq_s64_s32(a0.1)), fact));
        a0.1 = vreinterpretq_s32_s64(vshrq_n_s64::<NewSqrt2Bits>(vreinterpretq_s64_s32(a0.1)));

        a0 = vzipq_s32(a0.0, a0.1);
        buf[(i) as usize] = vreinterpretq_s32_s64(vzip1q_s64(
            vreinterpretq_s64_s32(a0.0),
            vreinterpretq_s64_s32(a0.1),
        ));
    }
    if !(do_cols != 0) {
        let log_range: i32 = get_log_range_out(bd);
        let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
        let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "neon")]
fn idct8x8_neon(in_: &[int32x4_t; 16], out: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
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
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);
    let mut col: i32 = 0;
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    // Note:
    //  Even column: 0, 2, ..., 14
    //  Odd column: 1, 3, ..., 15
    //  one even column plus one odd column constructs one row (8 coeffs)
    //  total we have 8 rows (8x8).
    col = 0;
    while col < 2 {
        // stage 0
        // stage 1
        // stage 2
        u0 = in_[((0 * 2 + col)) as usize];
        u1 = in_[((4 * 2 + col)) as usize];
        u2 = in_[((2 * 2 + col)) as usize];
        u3 = in_[((6 * 2 + col)) as usize];

        x = vmulq_n_s32(in_[((1 * 2 + col)) as usize], cospi[56]);
        u4 = vmlaq_n_s32(x, in_[((7 * 2 + col)) as usize], -cospi[8]);
        u4 = vaddq_s32(u4, rnding);
        u4 = vshlq_s32(u4, v_bit);

        x = vmulq_n_s32(in_[((1 * 2 + col)) as usize], cospi[8]);
        u7 = vmlaq_n_s32(x, in_[((7 * 2 + col)) as usize], cospi[56]);
        u7 = vaddq_s32(u7, rnding);
        u7 = vshlq_s32(u7, v_bit);

        x = vmulq_n_s32(in_[((5 * 2 + col)) as usize], cospi[24]);
        u5 = vmlaq_n_s32(x, in_[((3 * 2 + col)) as usize], -cospi[40]);
        u5 = vaddq_s32(u5, rnding);
        u5 = vshlq_s32(u5, v_bit);

        x = vmulq_n_s32(in_[((5 * 2 + col)) as usize], cospi[40]);
        u6 = vmlaq_n_s32(x, in_[((3 * 2 + col)) as usize], cospi[24]);
        u6 = vaddq_s32(u6, rnding);
        u6 = vshlq_s32(u6, v_bit);

        // stage 3
        x = vmulq_n_s32(u0, cospi[32]);
        y = vmulq_n_s32(u1, cospi[32]);
        v0 = vaddq_s32(x, y);
        v0 = vaddq_s32(v0, rnding);
        v0 = vshlq_s32(v0, v_bit);

        v1 = vsubq_s32(x, y);
        v1 = vaddq_s32(v1, rnding);
        v1 = vshlq_s32(v1, v_bit);

        x = vmulq_n_s32(u2, cospi[48]);
        v2 = vmlaq_n_s32(x, u3, -cospi[16]);
        v2 = vaddq_s32(v2, rnding);
        v2 = vshlq_s32(v2, v_bit);

        x = vmulq_n_s32(u2, cospi[16]);
        v3 = vmlaq_n_s32(x, u3, cospi[48]);
        v3 = vaddq_s32(v3, rnding);
        v3 = vshlq_s32(v3, v_bit);

        (v4, v5) = addsub_neon(u4, u5, clamp_lo, clamp_hi);
        (v7, v6) = addsub_neon(u7, u6, clamp_lo, clamp_hi);

        // stage 4
        (u0, u3) = addsub_neon(v0, v3, clamp_lo, clamp_hi);
        (u1, u2) = addsub_neon(v1, v2, clamp_lo, clamp_hi);
        u4 = v4;
        u7 = v7;

        x = vmulq_n_s32(v5, cospi[32]);
        y = vmulq_n_s32(v6, cospi[32]);
        u6 = vaddq_s32(y, x);
        u6 = vaddq_s32(u6, rnding);
        u6 = vshlq_s32(u6, v_bit);

        u5 = vsubq_s32(y, x);
        u5 = vaddq_s32(u5, rnding);
        u5 = vshlq_s32(u5, v_bit);

        // stage 5
        (out[(0 * 2 + col) as usize], out[(7 * 2 + col) as usize]) = addsub_neon(u0, u7, clamp_lo, clamp_hi);
        (out[(1 * 2 + col) as usize], out[(6 * 2 + col) as usize]) = addsub_neon(u1, u6, clamp_lo, clamp_hi);
        (out[(2 * 2 + col) as usize], out[(5 * 2 + col) as usize]) = addsub_neon(u2, u5, clamp_lo, clamp_hi);
        (out[(3 * 2 + col) as usize], out[(4 * 2 + col) as usize]) = addsub_neon(u3, u4, clamp_lo, clamp_hi);
        col += 1;
    }

    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        round_shift_buf_32(out, out_shift);
        highbd_clamp_s32_neon(out, clamp_lo_out, clamp_hi_out);
    }
}

#[target_feature(enable = "neon")]
fn iadst8x8_neon(in_: &[int32x4_t; 16], out: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let kZero: int32x4_t = vdupq_n_s32(0);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut u: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    let mut v: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    // stage 0-1-2
    // (1)
    u[0] = vmlaq_n_s32(rnding, in_[14], cospi[4]);
    u[0] = vmlaq_n_s32(u[0], in_[0], cospi[60]);
    u[0] = vshlq_s32(u[0], v_bit);

    u[1] = vmlaq_n_s32(rnding, in_[14], cospi[60]);
    u[1] = vmlsq_n_s32(u[1], in_[0], cospi[4]);
    u[1] = vshlq_s32(u[1], v_bit);

    // (2)
    u[2] = vmlaq_n_s32(rnding, in_[10], cospi[20]);
    u[2] = vmlaq_n_s32(u[2], in_[4], cospi[44]);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vmlaq_n_s32(rnding, in_[10], cospi[44]);
    u[3] = vmlsq_n_s32(u[3], in_[4], cospi[20]);
    u[3] = vshlq_s32(u[3], v_bit);

    // (3)
    u[4] = vmlaq_n_s32(rnding, in_[6], cospi[36]);
    u[4] = vmlaq_n_s32(u[4], in_[8], cospi[28]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlaq_n_s32(rnding, in_[6], cospi[28]);
    u[5] = vmlsq_n_s32(u[5], in_[8], cospi[36]);
    u[5] = vshlq_s32(u[5], v_bit);

    // (4)
    u[6] = vmlaq_n_s32(rnding, in_[2], cospi[52]);
    u[6] = vmlaq_n_s32(u[6], in_[12], cospi[12]);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmlaq_n_s32(rnding, in_[2], cospi[12]);
    u[7] = vmlsq_n_s32(u[7], in_[12], cospi[52]);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 3
    (v[0], v[4]) = addsub_neon(u[0], u[4], clamp_lo, clamp_hi);
    (v[1], v[5]) = addsub_neon(u[1], u[5], clamp_lo, clamp_hi);
    (v[2], v[6]) = addsub_neon(u[2], u[6], clamp_lo, clamp_hi);
    (v[3], v[7]) = addsub_neon(u[3], u[7], clamp_lo, clamp_hi);

    // stage 4
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];

    u[4] = vmlaq_n_s32(rnding, v[4], cospi[16]);
    u[4] = vmlaq_n_s32(u[4], v[5], cospi[48]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlaq_n_s32(rnding, v[4], cospi[48]);
    u[5] = vmlsq_n_s32(u[5], v[5], cospi[16]);
    u[5] = vshlq_s32(u[5], v_bit);

    u[6] = vmlaq_n_s32(rnding, v[7], cospi[16]);
    u[6] = vmlsq_n_s32(u[6], v[6], cospi[48]);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmlaq_n_s32(rnding, v[7], cospi[48]);
    u[7] = vmlaq_n_s32(u[7], v[6], cospi[16]);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 5
    (v[0], v[2]) = addsub_neon(u[0], u[2], clamp_lo, clamp_hi);
    (v[1], v[3]) = addsub_neon(u[1], u[3], clamp_lo, clamp_hi);
    (v[4], v[6]) = addsub_neon(u[4], u[6], clamp_lo, clamp_hi);
    (v[5], v[7]) = addsub_neon(u[5], u[7], clamp_lo, clamp_hi);

    // stage 6
    u[0] = v[0];
    u[1] = v[1];
    u[4] = v[4];
    u[5] = v[5];

    v[0] = vmlaq_n_s32(rnding, v[2], cospi[32]);
    x = vmulq_n_s32(v[3], cospi[32]);
    u[2] = vaddq_s32(v[0], x);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vsubq_s32(v[0], x);
    u[3] = vshlq_s32(u[3], v_bit);

    v[0] = vmlaq_n_s32(rnding, v[6], cospi[32]);
    x = vmulq_n_s32(v[7], cospi[32]);
    u[6] = vaddq_s32(v[0], x);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vsubq_s32(v[0], x);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 7
    if do_cols != 0 {
        out[0] = u[0];
        out[2] = vsubq_s32(kZero, u[4]);
        out[4] = u[6];
        out[6] = vsubq_s32(kZero, u[2]);
        out[8] = u[3];
        out[10] = vsubq_s32(kZero, u[7]);
        out[12] = u[5];
        out[14] = vsubq_s32(kZero, u[1]);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        (out[0], out[2]) = neg_shift_neon(u[0], u[4], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (out[4], out[6]) = neg_shift_neon(u[6], u[2], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (out[8], out[10]) = neg_shift_neon(u[3], u[7], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (out[12], out[14]) = neg_shift_neon(u[5], u[1], clamp_lo_out, clamp_hi_out, v_shift, offset);
    }

    // Odd 8 points: 1, 3, ..., 15
    // stage 0
    // stage 1
    // stage 2
    // (1)
    u[0] = vmlaq_n_s32(rnding, in_[15], cospi[4]);
    u[0] = vmlaq_n_s32(u[0], in_[1], cospi[60]);
    u[0] = vshlq_s32(u[0], v_bit);

    u[1] = vmlaq_n_s32(rnding, in_[15], cospi[60]);
    u[1] = vmlsq_n_s32(u[1], in_[1], cospi[4]);
    u[1] = vshlq_s32(u[1], v_bit);

    // (2)
    u[2] = vmlaq_n_s32(rnding, in_[11], cospi[20]);
    u[2] = vmlaq_n_s32(u[2], in_[5], cospi[44]);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vmlaq_n_s32(rnding, in_[11], cospi[44]);
    u[3] = vmlsq_n_s32(u[3], in_[5], cospi[20]);
    u[3] = vshlq_s32(u[3], v_bit);

    // (3)
    u[4] = vmlaq_n_s32(rnding, in_[7], cospi[36]);
    u[4] = vmlaq_n_s32(u[4], in_[9], cospi[28]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlaq_n_s32(rnding, in_[7], cospi[28]);
    u[5] = vmlsq_n_s32(u[5], in_[9], cospi[36]);
    u[5] = vshlq_s32(u[5], v_bit);

    // (4)
    u[6] = vmlaq_n_s32(rnding, in_[3], cospi[52]);
    u[6] = vmlaq_n_s32(u[6], in_[13], cospi[12]);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmlaq_n_s32(rnding, in_[3], cospi[12]);
    u[7] = vmlsq_n_s32(u[7], in_[13], cospi[52]);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 3
    (v[0], v[4]) = addsub_neon(u[0], u[4], clamp_lo, clamp_hi);
    (v[1], v[5]) = addsub_neon(u[1], u[5], clamp_lo, clamp_hi);
    (v[2], v[6]) = addsub_neon(u[2], u[6], clamp_lo, clamp_hi);
    (v[3], v[7]) = addsub_neon(u[3], u[7], clamp_lo, clamp_hi);

    // stage 4
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];

    u[4] = vmlaq_n_s32(rnding, v[4], cospi[16]);
    u[4] = vmlaq_n_s32(u[4], v[5], cospi[48]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlaq_n_s32(rnding, v[4], cospi[48]);
    u[5] = vmlsq_n_s32(u[5], v[5], cospi[16]);
    u[5] = vshlq_s32(u[5], v_bit);

    u[6] = vmlaq_n_s32(rnding, v[7], cospi[16]);
    u[6] = vmlsq_n_s32(u[6], v[6], cospi[48]);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmlaq_n_s32(rnding, v[6], cospi[16]);
    u[7] = vmlaq_n_s32(u[7], v[7], cospi[48]);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 5
    (v[0], v[2]) = addsub_neon(u[0], u[2], clamp_lo, clamp_hi);
    (v[1], v[3]) = addsub_neon(u[1], u[3], clamp_lo, clamp_hi);
    (v[4], v[6]) = addsub_neon(u[4], u[6], clamp_lo, clamp_hi);
    (v[5], v[7]) = addsub_neon(u[5], u[7], clamp_lo, clamp_hi);

    // stage 6
    u[0] = v[0];
    u[1] = v[1];
    u[4] = v[4];
    u[5] = v[5];

    v[0] = vmlaq_n_s32(rnding, v[2], cospi[32]);
    x = vmulq_n_s32(v[3], cospi[32]);
    u[2] = vaddq_s32(v[0], x);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vsubq_s32(v[0], x);
    u[3] = vshlq_s32(u[3], v_bit);

    v[0] = vmlaq_n_s32(rnding, v[6], cospi[32]);
    x = vmulq_n_s32(v[7], cospi[32]);
    u[6] = vaddq_s32(v[0], x);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vsubq_s32(v[0], x);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 7
    if do_cols != 0 {
        out[1] = u[0];
        out[3] = vsubq_s32(kZero, u[4]);
        out[5] = u[6];
        out[7] = vsubq_s32(kZero, u[2]);
        out[9] = u[3];
        out[11] = vsubq_s32(kZero, u[7]);
        out[13] = u[5];
        out[15] = vsubq_s32(kZero, u[1]);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        (out[1], out[3]) = neg_shift_neon(u[0], u[4], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (out[5], out[7]) = neg_shift_neon(u[6], u[2], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (out[9], out[11]) = neg_shift_neon(u[3], u[7], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (out[13], out[15]) = neg_shift_neon(u[5], u[1], clamp_lo_out, clamp_hi_out, v_shift, offset);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iidentity8_neon(buf: &mut [int32x4_t; 8], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let _ = bit;
    buf[0] = vaddq_s32(buf[0], buf[0]);
    buf[1] = vaddq_s32(buf[1], buf[1]);
    buf[2] = vaddq_s32(buf[2], buf[2]);
    buf[3] = vaddq_s32(buf[3], buf[3]);
    buf[4] = vaddq_s32(buf[4], buf[4]);
    buf[5] = vaddq_s32(buf[5], buf[5]);
    buf[6] = vaddq_s32(buf[6], buf[6]);
    buf[7] = vaddq_s32(buf[7], buf[7]);

    if !(do_cols != 0) {
        let log_range: i32 = get_log_range_out(bd);
        let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
        let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo, clamp_hi);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct8x8_low1_neon(buf: &mut [int32x4_t; 8], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let mut clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut x: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    // stage 0-1-2-3
    x = vmulq_n_s32(buf[0], cospi[32]);
    x = vaddq_s32(vshlq_s32(x, v_bit), rnding);

    // stage 4-5
    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        clamp_lo = vdupq_n_s32(-(1 << (log_range_out - 1)));
        clamp_hi = vdupq_n_s32((1 << (log_range_out - 1)) - 1);

        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        x = vaddq_s32(x, offset);
        x = vshlq_s32(x, vdupq_n_s32(-out_shift));
    }

    x = vmaxq_s32(x, clamp_lo);
    x = vminq_s32(x, clamp_hi);
    buf[0] = x;
    buf[1] = x;
    buf[2] = x;
    buf[3] = x;
    buf[4] = x;
    buf[5] = x;
    buf[6] = x;
    buf[7] = x;
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct8x8_new_neon(buf: &mut [int32x4_t; 8], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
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
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    // stage 0
    // stage 1
    // stage 2
    u0 = buf[0];
    u1 = buf[4];
    u2 = buf[2];
    u3 = buf[6];

    x = vmlaq_n_s32(rnding, buf[1], cospi[56]);
    u4 = vmlaq_n_s32(x, buf[7], -cospi[8]);
    u4 = vshlq_s32(u4, v_bit);

    x = vmlaq_n_s32(rnding, buf[1], cospi[8]);
    u7 = vmlaq_n_s32(x, buf[7], cospi[56]);
    u7 = vshlq_s32(u7, v_bit);

    x = vmlaq_n_s32(rnding, buf[5], cospi[24]);
    u5 = vmlaq_n_s32(x, buf[3], -cospi[40]);
    u5 = vshlq_s32(u5, v_bit);

    x = vmlaq_n_s32(rnding, buf[5], cospi[40]);
    u6 = vmlaq_n_s32(x, buf[3], cospi[24]);
    u6 = vshlq_s32(u6, v_bit);

    // stage 3
    x = vmlaq_n_s32(rnding, u0, cospi[32]);
    y = vmulq_n_s32(u1, cospi[32]);
    v0 = vaddq_s32(x, y);
    v0 = vshlq_s32(v0, v_bit);

    v1 = vsubq_s32(x, y);
    v1 = vshlq_s32(v1, v_bit);

    x = vmlaq_n_s32(rnding, u2, cospi[48]);
    v2 = vmlaq_n_s32(x, u3, -cospi[16]);
    v2 = vshlq_s32(v2, v_bit);

    x = vmlaq_n_s32(rnding, u2, cospi[16]);
    v3 = vmlaq_n_s32(x, u3, cospi[48]);
    v3 = vshlq_s32(v3, v_bit);

    (v4, v5) = addsub_neon(u4, u5, clamp_lo, clamp_hi);
    (v7, v6) = addsub_neon(u7, u6, clamp_lo, clamp_hi);

    // stage 4
    (u0, u3) = addsub_neon(v0, v3, clamp_lo, clamp_hi);
    (u1, u2) = addsub_neon(v1, v2, clamp_lo, clamp_hi);
    u4 = v4;
    u7 = v7;

    x = vmulq_n_s32(v5, cospi[32]);
    y = vmlaq_n_s32(rnding, v6, cospi[32]);
    u6 = vaddq_s32(y, x);
    u6 = vshlq_s32(u6, v_bit);

    u5 = vsubq_s32(y, x);
    u5 = vshlq_s32(u5, v_bit);

    // stage 5
    (buf[0], buf[7]) = addsub_neon(u0, u7, clamp_lo, clamp_hi);
    (buf[1], buf[6]) = addsub_neon(u1, u6, clamp_lo, clamp_hi);
    (buf[2], buf[5]) = addsub_neon(u2, u5, clamp_lo, clamp_hi);
    (buf[3], buf[4]) = addsub_neon(u3, u4, clamp_lo, clamp_hi);

    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo_out, clamp_hi_out);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst8x8_low1_neon(buf: &mut [int32x4_t; 8], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut u: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    // stage 0-2
    u[0] = vmlaq_n_s32(rnding, buf[0], cospi[60]);
    u[0] = vshlq_s32(u[0], v_bit);

    u[1] = vmlaq_n_s32(rnding, buf[0], cospi[4]);
    u[1] = vshlq_s32(vnegq_s32(u[1]), v_bit);

    // stage 3-4
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    temp1 = vmlaq_n_s32(rnding, u[0], cospi[16]);
    temp1 = vmlaq_n_s32(temp1, u[1], cospi[48]);
    temp1 = vshlq_s32(temp1, v_bit);
    u[4] = temp1;

    temp2 = vmlaq_n_s32(rnding, u[0], cospi[48]);
    u[5] = vmlsq_n_s32(temp2, u[1], cospi[16]);
    u[5] = vshlq_s32(u[5], v_bit);

    // stage 5-6
    temp1 = vmlaq_n_s32(rnding, u[0], cospi[32]);
    x = vmulq_n_s32(u[1], cospi[32]);
    u[2] = vaddq_s32(temp1, x);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vsubq_s32(temp1, x);
    u[3] = vshlq_s32(u[3], v_bit);

    temp1 = vmlaq_n_s32(rnding, u[4], cospi[32]);
    x = vmulq_n_s32(u[5], cospi[32]);
    u[6] = vaddq_s32(temp1, x);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vsubq_s32(temp1, x);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 7
    if do_cols != 0 {
        buf[0] = u[0];
        buf[1] = vnegq_s32(u[4]);
        buf[2] = u[6];
        buf[3] = vnegq_s32(u[2]);
        buf[4] = u[3];
        buf[5] = vnegq_s32(u[7]);
        buf[6] = u[5];
        buf[7] = vnegq_s32(u[1]);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        (buf[0], buf[1]) = neg_shift_neon(u[0], u[4], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[2], buf[3]) = neg_shift_neon(u[6], u[2], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[4], buf[5]) = neg_shift_neon(u[3], u[7], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[6], buf[7]) = neg_shift_neon(u[5], u[1], clamp_lo_out, clamp_hi_out, v_shift, offset);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst8x8_new_neon(buf: &mut [int32x4_t; 8], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    // const int32x4_t rnding = vdupq_n_s32(1 << (bit - 1));
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut u: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    let mut v: [int32x4_t; 8] = [vdupq_n_s32(0); 8];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    // stage 0-2
    u[0] = vmlaq_n_s32(rnding, buf[7], cospi[4]);
    u[0] = vmlaq_n_s32(u[0], buf[0], cospi[60]);
    u[0] = vshlq_s32(u[0], v_bit);

    u[1] = vmlaq_n_s32(rnding, buf[7], cospi[60]);
    u[1] = vmlsq_n_s32(u[1], buf[0], cospi[4]);
    u[1] = vshlq_s32(u[1], v_bit);

    // (2)
    u[2] = vmlaq_n_s32(rnding, buf[5], cospi[20]);
    u[2] = vmlaq_n_s32(u[2], buf[2], cospi[44]);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vmlaq_n_s32(rnding, buf[5], cospi[44]);
    u[3] = vmlsq_n_s32(u[3], buf[2], cospi[20]);
    u[3] = vshlq_s32(u[3], v_bit);

    // (3)
    u[4] = vmlaq_n_s32(rnding, buf[3], cospi[36]);
    u[4] = vmlaq_n_s32(u[4], buf[4], cospi[28]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlaq_n_s32(rnding, buf[3], cospi[28]);
    u[5] = vmlsq_n_s32(u[5], buf[4], cospi[36]);
    u[5] = vshlq_s32(u[5], v_bit);

    // (4)
    u[6] = vmulq_n_s32(buf[1], cospi[52]);
    u[6] = vmlaq_n_s32(u[6], buf[6], cospi[12]);
    u[6] = vaddq_s32(u[6], rnding);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmulq_n_s32(buf[1], cospi[12]);
    u[7] = vmlsq_n_s32(u[7], buf[6], cospi[52]);
    u[7] = vaddq_s32(u[7], rnding);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 3
    (v[0], v[4]) = addsub_neon(u[0], u[4], clamp_lo, clamp_hi);
    (v[1], v[5]) = addsub_neon(u[1], u[5], clamp_lo, clamp_hi);
    (v[2], v[6]) = addsub_neon(u[2], u[6], clamp_lo, clamp_hi);
    (v[3], v[7]) = addsub_neon(u[3], u[7], clamp_lo, clamp_hi);

    // stage 4
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];

    u[4] = vmlaq_n_s32(rnding, v[4], cospi[16]);
    u[4] = vmlaq_n_s32(u[4], v[5], cospi[48]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlaq_n_s32(rnding, v[4], cospi[48]);
    u[5] = vmlsq_n_s32(u[5], v[5], cospi[16]);
    u[5] = vshlq_s32(u[5], v_bit);

    u[6] = vmlsq_n_s32(rnding, v[6], cospi[48]);
    u[6] = vmlaq_n_s32(u[6], v[7], cospi[16]);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmlaq_n_s32(rnding, v[6], cospi[16]);
    u[7] = vmlaq_n_s32(u[7], v[7], cospi[48]);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 5
    (v[0], v[2]) = addsub_neon(u[0], u[2], clamp_lo, clamp_hi);
    (v[1], v[3]) = addsub_neon(u[1], u[3], clamp_lo, clamp_hi);
    (v[4], v[6]) = addsub_neon(u[4], u[6], clamp_lo, clamp_hi);
    (v[5], v[7]) = addsub_neon(u[5], u[7], clamp_lo, clamp_hi);

    // stage 6
    u[0] = v[0];
    u[1] = v[1];
    u[4] = v[4];
    u[5] = v[5];

    v[0] = vmlaq_n_s32(rnding, v[2], cospi[32]);
    x = vmulq_n_s32(v[3], cospi[32]);
    u[2] = vaddq_s32(v[0], x);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vsubq_s32(v[0], x);
    u[3] = vshlq_s32(u[3], v_bit);

    v[0] = vmlaq_n_s32(rnding, v[6], cospi[32]);
    x = vmulq_n_s32(v[7], cospi[32]);
    u[6] = vaddq_s32(v[0], x);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vsubq_s32(v[0], x);
    u[7] = vshlq_s32(u[7], v_bit);

    // stage 7
    if do_cols != 0 {
        buf[0] = u[0];
        buf[1] = vnegq_s32(u[4]);
        buf[2] = u[6];
        buf[3] = vnegq_s32(u[2]);
        buf[4] = u[3];
        buf[5] = vnegq_s32(u[7]);
        buf[6] = u[5];
        buf[7] = vnegq_s32(u[1]);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        (buf[0], buf[1]) = neg_shift_neon(u[0], u[4], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[2], buf[3]) = neg_shift_neon(u[6], u[2], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[4], buf[5]) = neg_shift_neon(u[3], u[7], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[6], buf[7]) = neg_shift_neon(u[5], u[1], clamp_lo_out, clamp_hi_out, v_shift, offset);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct16x16_low1_neon(buf: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let mut clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    // stage 0-4
    buf[0] = vmlaq_n_s32(rnding, buf[0], cospi[32]);
    buf[0] = vshlq_s32(buf[0], v_bit);

    // stage 5-7
    if !(do_cols != 0) {
        log_range = get_log_range_out(bd);
        clamp_lo = vdupq_n_s32(-(1 << (log_range - 1)));
        clamp_hi = vdupq_n_s32((1 << (log_range - 1)) - 1);
        if out_shift != 0 {
            let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
            buf[0] = vaddq_s32(buf[0], offset);
            buf[0] = vshlq_s32(buf[0], vdupq_n_s32(-out_shift));
        }
    }

    buf[0] = vmaxq_s32(buf[0], clamp_lo);
    buf[0] = vminq_s32(buf[0], clamp_hi);
    buf[0] = buf[0];
    buf[1] = buf[0];
    buf[2] = buf[0];
    buf[3] = buf[0];
    buf[4] = buf[0];
    buf[5] = buf[0];
    buf[6] = buf[0];
    buf[7] = buf[0];
    buf[8] = buf[0];
    buf[9] = buf[0];
    buf[10] = buf[0];
    buf[11] = buf[0];
    buf[12] = buf[0];
    buf[13] = buf[0];
    buf[14] = buf[0];
    buf[15] = buf[0];
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct16x16_low8_neon(buf: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    let mut u: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);
    // stage 0-1
    u[0] = buf[0];
    u[2] = buf[4];
    u[4] = buf[2];
    u[6] = buf[6];
    u[8] = buf[1];
    u[10] = buf[5];
    u[12] = buf[3];
    u[14] = buf[7];

    // stage 2
    u[15] =
        half_btf_0_neon_r(cospi[4], u[8], v_bit, rnding);
    u[8] = half_btf_0_neon_r(cospi[60], u[8], v_bit, rnding);

    u[9] = half_btf_0_m_neon_r(cospi[36], u[14], v_bit, rnding);
    u[14] = half_btf_0_neon_r(cospi[28], u[14], v_bit, rnding);

    u[13] = half_btf_0_neon_r(cospi[20], u[10], v_bit, rnding);
    u[10] = half_btf_0_neon_r(cospi[44], u[10], v_bit, rnding);

    u[11] = half_btf_0_m_neon_r(cospi[52], u[12], v_bit, rnding);
    u[12] = half_btf_0_neon_r(cospi[12], u[12], v_bit, rnding);

    // stage 3
    u[7] =
        half_btf_0_neon_r(cospi[8], u[4], v_bit, rnding);
    u[4] = half_btf_0_neon_r(cospi[56], u[4], v_bit, rnding);
    u[5] = half_btf_0_m_neon_r(cospi[40], u[6], v_bit, rnding);
    u[6] = half_btf_0_neon_r(cospi[24], u[6], v_bit, rnding);

    (u[8], u[9]) = addsub_neon(u[8], u[9], clamp_lo, clamp_hi);
    (u[11], u[10]) = addsub_neon(u[11], u[10], clamp_lo, clamp_hi);
    (u[12], u[13]) = addsub_neon(u[12], u[13], clamp_lo, clamp_hi);
    (u[15], u[14]) = addsub_neon(u[15], u[14], clamp_lo, clamp_hi);

    // stage 4
    x = vmlaq_n_s32(rnding, u[0], cospi[32]);
    u[0] = vshlq_s32(x, v_bit);
    u[1] = u[0];

    u[3] = half_btf_0_neon_r(cospi[16], u[2], v_bit, rnding);
    u[2] = half_btf_0_neon_r(cospi[48], u[2], v_bit, rnding);

    (u[4], u[5]) = addsub_neon(u[4], u[5], clamp_lo, clamp_hi);
    (u[7], u[6]) = addsub_neon(u[7], u[6], clamp_lo, clamp_hi);

    x = half_btf_neon_mode10_r(cospi[16], u[9], cospi[48], u[14], v_bit, rnding);
    u[14] = half_btf_neon_r(cospi[48], u[9], cospi[16], u[14], v_bit, rnding);
    u[9] = x;
    y = half_btf_neon_mode11_r(cospi[48], u[10], cospi[16], u[13], v_bit, rnding);
    u[13] = half_btf_neon_mode10_r(cospi[16], u[10], cospi[48], u[13], v_bit, rnding);
    u[10] = y;

    // stage 5
    (u[0], u[3]) = addsub_neon(u[0], u[3], clamp_lo, clamp_hi);
    (u[1], u[2]) = addsub_neon(u[1], u[2], clamp_lo, clamp_hi);

    x = vmulq_n_s32(u[5], cospi[32]);
    y = vmlaq_n_s32(rnding, u[6], cospi[32]);
    u[5] = vsubq_s32(y, x);
    u[5] = vshlq_s32(u[5], v_bit);

    u[6] = vaddq_s32(y, x);
    u[6] = vshlq_s32(u[6], v_bit);

    (u[8], u[11]) = addsub_neon(u[8], u[11], clamp_lo, clamp_hi);
    (u[9], u[10]) = addsub_neon(u[9], u[10], clamp_lo, clamp_hi);
    (u[15], u[12]) = addsub_neon(u[15], u[12], clamp_lo, clamp_hi);
    (u[14], u[13]) = addsub_neon(u[14], u[13], clamp_lo, clamp_hi);

    // stage 6
    (u[0], u[7]) = addsub_neon(u[0], u[7], clamp_lo, clamp_hi);
    (u[1], u[6]) = addsub_neon(u[1], u[6], clamp_lo, clamp_hi);
    (u[2], u[5]) = addsub_neon(u[2], u[5], clamp_lo, clamp_hi);
    (u[3], u[4]) = addsub_neon(u[3], u[4], clamp_lo, clamp_hi);

    x = vmulq_n_s32(u[10], cospi[32]);
    y = vmlaq_n_s32(rnding, u[13], cospi[32]);
    u[10] = vsubq_s32(y, x);
    u[10] = vshlq_s32(u[10], v_bit);

    u[13] = vaddq_s32(x, y);
    u[13] = vshlq_s32(u[13], v_bit);

    x = vmulq_n_s32(u[11], cospi[32]);
    y = vmlaq_n_s32(rnding, u[12], cospi[32]);
    u[11] = vsubq_s32(y, x);
    u[11] = vshlq_s32(u[11], v_bit);

    u[12] = vaddq_s32(x, y);
    u[12] = vshlq_s32(u[12], v_bit);
    // stage 7
    (buf[0], buf[15]) = addsub_neon(u[0], u[15], clamp_lo, clamp_hi);
    (buf[1], buf[14]) = addsub_neon(u[1], u[14], clamp_lo, clamp_hi);
    (buf[2], buf[13]) = addsub_neon(u[2], u[13], clamp_lo, clamp_hi);
    (buf[3], buf[12]) = addsub_neon(u[3], u[12], clamp_lo, clamp_hi);
    (buf[4], buf[11]) = addsub_neon(u[4], u[11], clamp_lo, clamp_hi);
    (buf[5], buf[10]) = addsub_neon(u[5], u[10], clamp_lo, clamp_hi);
    (buf[6], buf[9]) = addsub_neon(u[6], u[9], clamp_lo, clamp_hi);
    (buf[7], buf[8]) = addsub_neon(u[7], u[8], clamp_lo, clamp_hi);

    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo_out, clamp_hi_out);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst16x16_low1_neon(buf: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut v: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    // stage 0
    // stage 1
    // stage 2
    v[0] = vmlaq_n_s32(rnding, buf[0], cospi[62]);
    v[0] = vshlq_s32(v[0], v_bit);

    v[1] = vmlsq_n_s32(rnding, buf[0], cospi[2]);
    v[1] = vshlq_s32(v[1], v_bit);

    // stage 3
    v[8] = v[0];
    v[9] = v[1];

    // stage 4
    temp1 = vmlaq_n_s32(rnding, v[8], cospi[8]);
    temp1 = vmlaq_n_s32(temp1, v[9], cospi[56]);
    temp1 = vshlq_s32(temp1, v_bit);

    temp2 = vmlaq_n_s32(rnding, v[8], cospi[56]);
    temp2 = vmlsq_n_s32(temp2, v[9], cospi[8]);
    temp2 = vshlq_s32(temp2, v_bit);
    v[8] = temp1;
    v[9] = temp2;

    // stage 5
    v[4] = v[0];
    v[5] = v[1];
    v[12] = v[8];
    v[13] = v[9];

    // stage 6
    temp1 = vmlaq_n_s32(rnding, v[4], cospi[16]);
    temp1 = vmlaq_n_s32(temp1, v[5], cospi[48]);
    temp1 = vshlq_s32(temp1, v_bit);

    temp2 = vmlaq_n_s32(rnding, v[4], cospi[48]);
    temp2 = vmlsq_n_s32(temp2, v[5], cospi[16]);
    temp2 = vshlq_s32(temp2, v_bit);
    v[4] = temp1;
    v[5] = temp2;

    temp1 = vmlaq_n_s32(rnding, v[12], cospi[16]);
    temp1 = vmlaq_n_s32(temp1, v[13], cospi[48]);
    temp1 = vshlq_s32(temp1, v_bit);

    temp2 = vmlaq_n_s32(rnding, v[12], cospi[48]);
    temp2 = vmlsq_n_s32(temp2, v[13], cospi[16]);
    temp2 = vshlq_s32(temp2, v_bit);
    v[12] = temp1;
    v[13] = temp2;

    // stage 7
    v[2] = v[0];
    v[3] = v[1];
    v[6] = v[4];
    v[7] = v[5];
    v[10] = v[8];
    v[11] = v[9];
    v[14] = v[12];
    v[15] = v[13];

    // stage 8
    y = vmlaq_n_s32(rnding, v[2], cospi[32]);
    x = vmulq_n_s32(v[3], cospi[32]);
    v[2] = vaddq_s32(y, x);
    v[2] = vshlq_s32(v[2], v_bit);

    v[3] = vsubq_s32(y, x);
    v[3] = vshlq_s32(v[3], v_bit);

    y = vmlaq_n_s32(rnding, v[6], cospi[32]);
    x = vmulq_n_s32(v[7], cospi[32]);
    v[6] = vaddq_s32(y, x);
    v[6] = vshlq_s32(v[6], v_bit);

    v[7] = vsubq_s32(y, x);
    v[7] = vshlq_s32(v[7], v_bit);

    y = vmlaq_n_s32(rnding, v[10], cospi[32]);
    x = vmulq_n_s32(v[11], cospi[32]);
    v[10] = vaddq_s32(y, x);
    v[10] = vshlq_s32(v[10], v_bit);

    v[11] = vsubq_s32(y, x);
    v[11] = vshlq_s32(v[11], v_bit);

    y = vmlaq_n_s32(rnding, v[14], cospi[32]);
    x = vmulq_n_s32(v[15], cospi[32]);
    v[14] = vaddq_s32(y, x);
    v[14] = vshlq_s32(v[14], v_bit);

    v[15] = vsubq_s32(y, x);
    v[15] = vshlq_s32(v[15], v_bit);

    // stage 9
    if do_cols != 0 {
        buf[0] = v[0];
        buf[1] = vnegq_s32(v[8]);
        buf[2] = v[12];
        buf[3] = vnegq_s32(v[4]);
        buf[4] = v[6];
        buf[5] = vnegq_s32(v[14]);
        buf[6] = v[10];
        buf[7] = vnegq_s32(v[2]);
        buf[8] = v[3];
        buf[9] = vnegq_s32(v[11]);
        buf[10] = v[15];
        buf[11] = vnegq_s32(v[7]);
        buf[12] = v[5];
        buf[13] = vnegq_s32(v[13]);
        buf[14] = v[9];
        buf[15] = vnegq_s32(v[1]);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        (buf[0], buf[1]) = neg_shift_neon(v[0], v[8], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[2], buf[3]) = neg_shift_neon(v[12], v[4], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[4], buf[5]) = neg_shift_neon(v[6], v[14], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[6], buf[7]) = neg_shift_neon(v[10], v[2], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[8], buf[9]) = neg_shift_neon(v[3], v[11], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[10], buf[11]) = neg_shift_neon(v[15], v[7], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[12], buf[13]) = neg_shift_neon(v[5], v[13], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[14], buf[15]) = neg_shift_neon(v[9], v[1], clamp_lo_out, clamp_hi_out, v_shift, offset);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst16x16_low8_neon(buf: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut zero: int32x4_t = vdupq_n_s32(0);
    let mut u: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    // stage 0-2
    u[0] = vmlaq_n_s32(rnding, buf[0], cospi[62]);
    u[0] = vshlq_s32(u[0], v_bit);

    u[1] = vmlsq_n_s32(rnding, buf[0], cospi[2]);
    u[1] = vshlq_s32(u[1], v_bit);

    u[2] = vmlaq_n_s32(rnding, buf[2], cospi[54]);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vmlsq_n_s32(rnding, buf[2], cospi[10]);
    u[3] = vshlq_s32(u[3], v_bit);

    u[4] = vmlaq_n_s32(rnding, buf[4], cospi[46]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlsq_n_s32(rnding, buf[4], cospi[18]);
    u[5] = vshlq_s32(u[5], v_bit);

    u[6] = vmlaq_n_s32(rnding, buf[6], cospi[38]);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmlsq_n_s32(rnding, buf[6], cospi[26]);
    u[7] = vshlq_s32(u[7], v_bit);

    u[8] = vmlaq_n_s32(rnding, buf[7], cospi[34]);
    u[8] = vshlq_s32(u[8], v_bit);

    u[9] = vmlaq_n_s32(rnding, buf[7], cospi[30]);
    u[9] = vshlq_s32(u[9], v_bit);

    u[10] = vmlaq_n_s32(rnding, buf[5], cospi[42]);
    u[10] = vshlq_s32(u[10], v_bit);

    u[11] = vmlaq_n_s32(rnding, buf[5], cospi[22]);
    u[11] = vshlq_s32(u[11], v_bit);

    u[12] = vmlaq_n_s32(rnding, buf[3], cospi[50]);
    u[12] = vshlq_s32(u[12], v_bit);

    u[13] = vmlaq_n_s32(rnding, buf[3], cospi[14]);
    u[13] = vshlq_s32(u[13], v_bit);

    u[14] = vmlaq_n_s32(rnding, buf[1], cospi[58]);
    u[14] = vshlq_s32(u[14], v_bit);

    u[15] = vmlaq_n_s32(rnding, buf[1], cospi[6]);
    u[15] = vshlq_s32(u[15], v_bit);

    // stage 3
    (u[0], u[8]) = addsub_neon(u[0], u[8], clamp_lo, clamp_hi);
    (u[1], u[9]) = addsub_neon(u[1], u[9], clamp_lo, clamp_hi);
    (u[2], u[10]) = addsub_neon(u[2], u[10], clamp_lo, clamp_hi);
    (u[3], u[11]) = addsub_neon(u[3], u[11], clamp_lo, clamp_hi);
    (u[4], u[12]) = addsub_neon(u[4], u[12], clamp_lo, clamp_hi);
    (u[5], u[13]) = addsub_neon(u[5], u[13], clamp_lo, clamp_hi);
    (u[6], u[14]) = addsub_neon(u[6], u[14], clamp_lo, clamp_hi);
    (u[7], u[15]) = addsub_neon(u[7], u[15], clamp_lo, clamp_hi);

    // stage 4
    y = vmlaq_n_s32(rnding, u[8], cospi[56]);
    u[8] = vmlaq_n_s32(rnding, u[8], cospi[8]);
    u[8] = vmlaq_n_s32(u[8], u[9], cospi[56]);
    u[8] = vshlq_s32(u[8], v_bit);

    u[9] = vmlsq_n_s32(y, u[9], cospi[8]);
    u[9] = vshlq_s32(u[9], v_bit);

    y = vmlaq_n_s32(rnding, u[10], cospi[24]);
    u[10] = vmlaq_n_s32(rnding, u[10], cospi[40]);
    u[10] = vmlaq_n_s32(u[10], u[11], cospi[24]);
    u[10] = vshlq_s32(u[10], v_bit);

    u[11] = vmlsq_n_s32(y, u[11], cospi[40]);
    u[11] = vshlq_s32(u[11], v_bit);

    y = vmlaq_n_s32(rnding, u[12], cospi[8]);
    u[12] = vmlsq_n_s32(rnding, u[12], cospi[56]);
    u[12] = vmlaq_n_s32(u[12], u[13], cospi[8]);
    u[12] = vshlq_s32(u[12], v_bit);

    u[13] = vmlaq_n_s32(y, u[13], cospi[56]);
    u[13] = vshlq_s32(u[13], v_bit);

    y = vmlaq_n_s32(rnding, u[14], cospi[40]);
    u[14] = vmlsq_n_s32(rnding, u[14], cospi[24]);
    u[14] = vmlaq_n_s32(u[14], u[15], cospi[40]);
    u[14] = vshlq_s32(u[14], v_bit);

    u[15] = vmlaq_n_s32(y, u[15], cospi[24]);
    u[15] = vshlq_s32(u[15], v_bit);

    // stage 5
    (u[0], u[4]) = addsub_neon(u[0], u[4], clamp_lo, clamp_hi);
    (u[1], u[5]) = addsub_neon(u[1], u[5], clamp_lo, clamp_hi);
    (u[2], u[6]) = addsub_neon(u[2], u[6], clamp_lo, clamp_hi);
    (u[3], u[7]) = addsub_neon(u[3], u[7], clamp_lo, clamp_hi);
    (u[8], u[12]) = addsub_neon(u[8], u[12], clamp_lo, clamp_hi);
    (u[9], u[13]) = addsub_neon(u[9], u[13], clamp_lo, clamp_hi);
    (u[10], u[14]) = addsub_neon(u[10], u[14], clamp_lo, clamp_hi);
    (u[11], u[15]) = addsub_neon(u[11], u[15], clamp_lo, clamp_hi);

    // stage 6
    y = vmlaq_n_s32(rnding, u[4], cospi[48]);
    u[4] = vmlaq_n_s32(rnding, u[4], cospi[16]);
    u[4] = vmlaq_n_s32(u[4], u[5], cospi[48]);
    u[4] = vshlq_s32(u[4], v_bit);

    u[5] = vmlsq_n_s32(y, u[5], cospi[16]);
    u[5] = vshlq_s32(u[5], v_bit);

    y = vmlaq_n_s32(rnding, u[6], cospi[16]);
    u[6] = vmlsq_n_s32(rnding, u[6], cospi[48]);
    u[6] = vmlaq_n_s32(u[6], u[7], cospi[16]);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vmlaq_n_s32(y, u[7], cospi[48]);
    u[7] = vshlq_s32(u[7], v_bit);

    y = vmlaq_n_s32(rnding, u[12], cospi[48]);
    u[12] = vmulq_n_s32(u[12], cospi[16]);
    u[12] = vmlaq_n_s32(u[12], u[13], cospi[48]);
    u[12] = vshlq_s32(u[12], v_bit);

    u[13] = vmlsq_n_s32(y, u[13], cospi[16]);
    u[13] = vshlq_s32(u[13], v_bit);

    y = vmlaq_n_s32(rnding, u[14], cospi[16]);
    u[14] = vmlsq_n_s32(rnding, u[14], cospi[48]);
    u[14] = vmlaq_n_s32(u[14], u[15], cospi[16]);
    u[14] = vshlq_s32(u[14], v_bit);

    u[15] = vmlaq_n_s32(y, u[15], cospi[48]);
    u[15] = vshlq_s32(u[15], v_bit);

    // stage 7
    (u[0], u[2]) = addsub_neon(u[0], u[2], clamp_lo, clamp_hi);
    (u[1], u[3]) = addsub_neon(u[1], u[3], clamp_lo, clamp_hi);
    (u[4], u[6]) = addsub_neon(u[4], u[6], clamp_lo, clamp_hi);
    (u[5], u[7]) = addsub_neon(u[5], u[7], clamp_lo, clamp_hi);
    (u[8], u[10]) = addsub_neon(u[8], u[10], clamp_lo, clamp_hi);
    (u[9], u[11]) = addsub_neon(u[9], u[11], clamp_lo, clamp_hi);
    (u[12], u[14]) = addsub_neon(u[12], u[14], clamp_lo, clamp_hi);
    (u[13], u[15]) = addsub_neon(u[13], u[15], clamp_lo, clamp_hi);

    // stage 8
    y = vmlaq_n_s32(rnding, u[2], cospi[32]);
    x = vmulq_n_s32(u[3], cospi[32]);
    u[2] = vaddq_s32(y, x);
    u[2] = vshlq_s32(u[2], v_bit);

    u[3] = vsubq_s32(y, x);
    u[3] = vshlq_s32(u[3], v_bit);
    y = vmlaq_n_s32(rnding, u[6], cospi[32]);
    x = vmulq_n_s32(u[7], cospi[32]);
    u[6] = vaddq_s32(y, x);
    u[6] = vshlq_s32(u[6], v_bit);

    u[7] = vsubq_s32(y, x);
    u[7] = vshlq_s32(u[7], v_bit);

    y = vmlaq_n_s32(rnding, u[10], cospi[32]);
    x = vmulq_n_s32(u[11], cospi[32]);
    u[10] = vaddq_s32(y, x);
    u[10] = vshlq_s32(u[10], v_bit);

    u[11] = vsubq_s32(y, x);
    u[11] = vshlq_s32(u[11], v_bit);

    y = vmlaq_n_s32(rnding, u[14], cospi[32]);
    x = vmulq_n_s32(u[15], cospi[32]);
    u[14] = vaddq_s32(y, x);
    u[14] = vshlq_s32(u[14], v_bit);

    u[15] = vsubq_s32(y, x);
    u[15] = vshlq_s32(u[15], v_bit);

    // stage 9
    if do_cols != 0 {
        buf[0] = u[0];
        buf[1] = vsubq_s32(zero, u[8]);
        buf[2] = u[12];
        buf[3] = vsubq_s32(zero, u[4]);
        buf[4] = u[6];
        buf[5] = vsubq_s32(zero, u[14]);
        buf[6] = u[10];
        buf[7] = vsubq_s32(zero, u[2]);
        buf[8] = u[3];
        buf[9] = vsubq_s32(zero, u[11]);
        buf[10] = u[15];
        buf[11] = vsubq_s32(zero, u[7]);
        buf[12] = u[5];
        buf[13] = vsubq_s32(zero, u[13]);
        buf[14] = u[9];
        buf[15] = vsubq_s32(zero, u[1]);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        (buf[0], buf[1]) = neg_shift_neon(u[0], u[8], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[2], buf[3]) = neg_shift_neon(u[12], u[4], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[4], buf[5]) = neg_shift_neon(u[6], u[14], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[6], buf[7]) = neg_shift_neon(u[10], u[2], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[8], buf[9]) = neg_shift_neon(u[3], u[11], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[10], buf[11]) = neg_shift_neon(u[15], u[7], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[12], buf[13]) = neg_shift_neon(u[5], u[13], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[14], buf[15]) = neg_shift_neon(u[9], u[1], clamp_lo_out, clamp_hi_out, v_shift, offset);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct16x16_neon(buf: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut u: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut v: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    {
        // stage 0-1
        u[0] = buf[0];
        u[1] = buf[8];
        u[2] = buf[4];
        u[3] = buf[12];
        u[4] = buf[2];
        u[5] = buf[10];
        u[6] = buf[6];
        u[7] = buf[14];
        u[8] = buf[1];
        u[9] = buf[9];
        u[10] = buf[5];
        u[11] = buf[13];
        u[12] = buf[3];
        u[13] = buf[11];
        u[14] = buf[7];
        u[15] = buf[15];

        // stage 2
        v[0] = u[0];
        v[1] = u[1];
        v[2] = u[2];
        v[3] = u[3];
        v[4] = u[4];
        v[5] = u[5];
        v[6] = u[6];
        v[7] = u[7];

        v[8] = half_btf_neon_mode01_r(cospi[60], u[8], cospi[4], u[15], v_bit, rnding);
        v[9] = half_btf_neon_mode01_r(cospi[28], u[9], cospi[36], u[14], v_bit, rnding);
        v[10] = half_btf_neon_mode01_r(cospi[44], u[10], cospi[20], u[13], v_bit, rnding);
        v[11] = half_btf_neon_mode01_r(cospi[12], u[11], cospi[52], u[12], v_bit, rnding);
        v[12] = half_btf_neon_r(cospi[52], u[11], cospi[12], u[12], v_bit, rnding);
        v[13] = half_btf_neon_r(cospi[20], u[10], cospi[44], u[13], v_bit, rnding);
        v[14] = half_btf_neon_r(cospi[36], u[9], cospi[28], u[14], v_bit, rnding);
        v[15] = half_btf_neon_r(cospi[4], u[8], cospi[60], u[15], v_bit, rnding);

        // stage 3
        u[0] = v[0];
        u[1] = v[1];
        u[2] = v[2];
        u[3] = v[3];
        u[4] = half_btf_neon_mode01_r(cospi[56], v[4], cospi[8], v[7], v_bit, rnding);
        u[5] = half_btf_neon_mode01_r(cospi[24], v[5], cospi[40], v[6], v_bit, rnding);
        u[6] = half_btf_neon_r(cospi[40], v[5], cospi[24], v[6], v_bit, rnding);
        u[7] = half_btf_neon_r(cospi[8], v[4], cospi[56], v[7], v_bit, rnding);
        (u[8], u[9]) = addsub_neon(v[8], v[9], clamp_lo, clamp_hi);
        (u[11], u[10]) = addsub_neon(v[11], v[10], clamp_lo, clamp_hi);
        (u[12], u[13]) = addsub_neon(v[12], v[13], clamp_lo, clamp_hi);
        (u[15], u[14]) = addsub_neon(v[15], v[14], clamp_lo, clamp_hi);

        // stage 4
        x = vmlaq_n_s32(rnding, u[0], cospi[32]);
        y = vmulq_n_s32(u[1], cospi[32]);
        v[0] = vaddq_s32(x, y);
        v[0] = vshlq_s32(v[0], v_bit);

        v[1] = vsubq_s32(x, y);
        v[1] = vshlq_s32(v[1], v_bit);

        v[2] = half_btf_neon_mode01_r(cospi[48], u[2], cospi[16], u[3], v_bit, rnding);
        v[3] = half_btf_neon_r(cospi[16], u[2], cospi[48], u[3], v_bit, rnding);
        (v[4], v[5]) = addsub_neon(u[4], u[5], clamp_lo, clamp_hi);
        (v[7], v[6]) = addsub_neon(u[7], u[6], clamp_lo, clamp_hi);
        v[8] = u[8];
        v[9] = half_btf_neon_mode10_r(cospi[16], u[9], cospi[48], u[14], v_bit, rnding);
        v[10] = half_btf_neon_mode11_r(cospi[48], u[10], cospi[16], u[13], v_bit, rnding);
        v[11] = u[11];
        v[12] = u[12];
        v[13] = half_btf_neon_mode10_r(cospi[16], u[10], cospi[48], u[13], v_bit, rnding);
        v[14] = half_btf_neon_r(cospi[48], u[9], cospi[16], u[14], v_bit, rnding);
        v[15] = u[15];

        // stage 5
        (u[0], u[3]) = addsub_neon(v[0], v[3], clamp_lo, clamp_hi);
        (u[1], u[2]) = addsub_neon(v[1], v[2], clamp_lo, clamp_hi);
        u[4] = v[4];

        x = vmulq_n_s32(v[5], cospi[32]);
        y = vmlaq_n_s32(rnding, v[6], cospi[32]);
        u[5] = vsubq_s32(y, x);
        u[5] = vshlq_s32(u[5], v_bit);

        u[6] = vaddq_s32(y, x);
        u[6] = vshlq_s32(u[6], v_bit);

        u[7] = v[7];
        (u[8], u[11]) = addsub_neon(v[8], v[11], clamp_lo, clamp_hi);
        (u[9], u[10]) = addsub_neon(v[9], v[10], clamp_lo, clamp_hi);
        (u[15], u[12]) = addsub_neon(v[15], v[12], clamp_lo, clamp_hi);
        (u[14], u[13]) = addsub_neon(v[14], v[13], clamp_lo, clamp_hi);

        // stage 6
        (v[0], v[7]) = addsub_neon(u[0], u[7], clamp_lo, clamp_hi);
        (v[1], v[6]) = addsub_neon(u[1], u[6], clamp_lo, clamp_hi);
        (v[2], v[5]) = addsub_neon(u[2], u[5], clamp_lo, clamp_hi);
        (v[3], v[4]) = addsub_neon(u[3], u[4], clamp_lo, clamp_hi);
        v[8] = u[8];
        v[9] = u[9];

        x = vmulq_n_s32(u[10], cospi[32]);
        y = vmlaq_n_s32(rnding, u[13], cospi[32]);
        v[10] = vsubq_s32(y, x);
        v[10] = vshlq_s32(v[10], v_bit);

        v[13] = vaddq_s32(x, y);
        v[13] = vshlq_s32(v[13], v_bit);

        x = vmulq_n_s32(u[11], cospi[32]);
        y = vmlaq_n_s32(rnding, u[12], cospi[32]);
        v[11] = vsubq_s32(y, x);
        v[11] = vshlq_s32(v[11], v_bit);

        v[12] = vaddq_s32(x, y);
        v[12] = vshlq_s32(v[12], v_bit);

        v[14] = u[14];
        v[15] = u[15];

        // stage 7
        (buf[0], buf[15]) = addsub_neon(v[0], v[15], clamp_lo, clamp_hi);
        (buf[1], buf[14]) = addsub_neon(v[1], v[14], clamp_lo, clamp_hi);
        (buf[2], buf[13]) = addsub_neon(v[2], v[13], clamp_lo, clamp_hi);
        (buf[3], buf[12]) = addsub_neon(v[3], v[12], clamp_lo, clamp_hi);
        (buf[4], buf[11]) = addsub_neon(v[4], v[11], clamp_lo, clamp_hi);
        (buf[5], buf[10]) = addsub_neon(v[5], v[10], clamp_lo, clamp_hi);
        (buf[6], buf[9]) = addsub_neon(v[6], v[9], clamp_lo, clamp_hi);
        (buf[7], buf[8]) = addsub_neon(v[7], v[8], clamp_lo, clamp_hi);

        if !(do_cols != 0) {
            let log_range_out: i32 = get_log_range_out(bd);
            let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
            let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
            round_shift_buf_32(buf, out_shift);
            highbd_clamp_s32_neon(buf, clamp_lo_out, clamp_hi_out);
        }
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst16x16_neon(buf: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let zero: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    let mut u: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut v: [int32x4_t; 16] = [vdupq_n_s32(0); 16];
    let mut x: int32x4_t = vdupq_n_s32(0);
    let mut y: int32x4_t = vdupq_n_s32(0);
    // Calculate the column 0, 1, 2, 3
    // stage 0
    // stage 1
    // stage 2
    v[0] = vmlaq_n_s32(rnding, buf[15], cospi[2]);
    v[0] = vmlaq_n_s32(v[0], buf[0], cospi[62]);
    v[0] = vshlq_s32(v[0], v_bit);

    v[1] = vmlaq_n_s32(rnding, buf[15], cospi[62]);
    v[1] = vmlsq_n_s32(v[1], buf[0], cospi[2]);
    v[1] = vshlq_s32(v[1], v_bit);

    v[2] = vmlaq_n_s32(rnding, buf[13], cospi[10]);
    v[2] = vmlaq_n_s32(v[2], buf[2], cospi[54]);
    v[2] = vshlq_s32(v[2], v_bit);

    v[3] = vmlaq_n_s32(rnding, buf[13], cospi[54]);
    v[3] = vmlsq_n_s32(v[3], buf[2], cospi[10]);
    v[3] = vshlq_s32(v[3], v_bit);

    v[4] = vmlaq_n_s32(rnding, buf[11], cospi[18]);
    v[4] = vmlaq_n_s32(v[4], buf[4], cospi[46]);
    v[4] = vshlq_s32(v[4], v_bit);

    v[5] = vmlaq_n_s32(rnding, buf[11], cospi[46]);
    v[5] = vmlsq_n_s32(v[5], buf[4], cospi[18]);
    v[5] = vshlq_s32(v[5], v_bit);

    v[6] = vmlaq_n_s32(rnding, buf[9], cospi[26]);
    v[6] = vmlaq_n_s32(v[6], buf[6], cospi[38]);
    v[6] = vshlq_s32(v[6], v_bit);

    v[7] = vmlaq_n_s32(rnding, buf[9], cospi[38]);
    v[7] = vmlsq_n_s32(v[7], buf[6], cospi[26]);
    v[7] = vshlq_s32(v[7], v_bit);

    v[8] = vmlaq_n_s32(rnding, buf[7], cospi[34]);
    v[8] = vmlaq_n_s32(v[8], buf[8], cospi[30]);
    v[8] = vshlq_s32(v[8], v_bit);

    v[9] = vmlaq_n_s32(rnding, buf[7], cospi[30]);
    v[9] = vmlsq_n_s32(v[9], buf[8], cospi[34]);
    v[9] = vshlq_s32(v[9], v_bit);

    v[10] = vmlaq_n_s32(rnding, buf[5], cospi[42]);
    v[10] = vmlaq_n_s32(v[10], buf[10], cospi[22]);
    v[10] = vshlq_s32(v[10], v_bit);

    v[11] = vmlaq_n_s32(rnding, buf[5], cospi[22]);
    v[11] = vmlsq_n_s32(v[11], buf[10], cospi[42]);
    v[11] = vshlq_s32(v[11], v_bit);

    v[12] = vmlaq_n_s32(rnding, buf[3], cospi[50]);
    v[12] = vmlaq_n_s32(v[12], buf[12], cospi[14]);
    v[12] = vshlq_s32(v[12], v_bit);

    v[13] = vmlaq_n_s32(rnding, buf[3], cospi[14]);
    v[13] = vmlsq_n_s32(v[13], buf[12], cospi[50]);
    v[13] = vshlq_s32(v[13], v_bit);

    v[14] = vmlaq_n_s32(rnding, buf[1], cospi[58]);
    v[14] = vmlaq_n_s32(v[14], buf[14], cospi[6]);
    v[14] = vshlq_s32(v[14], v_bit);

    v[15] = vmlaq_n_s32(rnding, buf[1], cospi[6]);
    v[15] = vmlsq_n_s32(v[15], buf[14], cospi[58]);
    v[15] = vshlq_s32(v[15], v_bit);

    // stage 3
    (u[0], u[8]) = addsub_neon(v[0], v[8], clamp_lo, clamp_hi);
    (u[1], u[9]) = addsub_neon(v[1], v[9], clamp_lo, clamp_hi);
    (u[2], u[10]) = addsub_neon(v[2], v[10], clamp_lo, clamp_hi);
    (u[3], u[11]) = addsub_neon(v[3], v[11], clamp_lo, clamp_hi);
    (u[4], u[12]) = addsub_neon(v[4], v[12], clamp_lo, clamp_hi);
    (u[5], u[13]) = addsub_neon(v[5], v[13], clamp_lo, clamp_hi);
    (u[6], u[14]) = addsub_neon(v[6], v[14], clamp_lo, clamp_hi);
    (u[7], u[15]) = addsub_neon(v[7], v[15], clamp_lo, clamp_hi);

    // stage 4
    v[0] = u[0];
    v[1] = u[1];
    v[2] = u[2];
    v[3] = u[3];
    v[4] = u[4];
    v[5] = u[5];
    v[6] = u[6];
    v[7] = u[7];

    v[8] = vmlaq_n_s32(rnding, u[8], cospi[8]);
    v[8] = vmlaq_n_s32(v[8], u[9], cospi[56]);
    v[8] = vshlq_s32(v[8], v_bit);

    v[9] = vmlaq_n_s32(rnding, u[8], cospi[56]);
    v[9] = vmlsq_n_s32(v[9], u[9], cospi[8]);
    v[9] = vshlq_s32(v[9], v_bit);

    v[10] = vmlaq_n_s32(rnding, u[10], cospi[40]);
    v[10] = vmlaq_n_s32(v[10], u[11], cospi[24]);
    v[10] = vshlq_s32(v[10], v_bit);

    v[11] = vmlaq_n_s32(rnding, u[10], cospi[24]);
    v[11] = vmlsq_n_s32(v[11], u[11], cospi[40]);
    v[11] = vshlq_s32(v[11], v_bit);

    v[12] = vmlaq_n_s32(rnding, u[12], -cospi[56]);
    v[12] = vmlaq_n_s32(v[12], u[13], cospi[8]);
    v[12] = vshlq_s32(v[12], v_bit);

    v[13] = vmlaq_n_s32(rnding, u[12], cospi[8]);
    v[13] = vmlsq_n_s32(v[13], u[13], -cospi[56]);
    v[13] = vshlq_s32(v[13], v_bit);

    v[14] = vmlaq_n_s32(rnding, u[14], -cospi[24]);
    v[14] = vmlaq_n_s32(v[14], u[15], cospi[40]);
    v[14] = vshlq_s32(v[14], v_bit);

    v[15] = vmlaq_n_s32(rnding, u[14], cospi[40]);
    v[15] = vmlsq_n_s32(v[15], u[15], -cospi[24]);
    v[15] = vshlq_s32(v[15], v_bit);

    // stage 5
    (u[0], u[4]) = addsub_neon(v[0], v[4], clamp_lo, clamp_hi);
    (u[1], u[5]) = addsub_neon(v[1], v[5], clamp_lo, clamp_hi);
    (u[2], u[6]) = addsub_neon(v[2], v[6], clamp_lo, clamp_hi);
    (u[3], u[7]) = addsub_neon(v[3], v[7], clamp_lo, clamp_hi);
    (u[8], u[12]) = addsub_neon(v[8], v[12], clamp_lo, clamp_hi);
    (u[9], u[13]) = addsub_neon(v[9], v[13], clamp_lo, clamp_hi);
    (u[10], u[14]) = addsub_neon(v[10], v[14], clamp_lo, clamp_hi);
    (u[11], u[15]) = addsub_neon(v[11], v[15], clamp_lo, clamp_hi);

    // stage 6
    v[0] = u[0];
    v[1] = u[1];
    v[2] = u[2];
    v[3] = u[3];

    v[4] = vmlaq_n_s32(rnding, u[4], cospi[16]);
    v[4] = vmlaq_n_s32(v[4], u[5], cospi[48]);
    v[4] = vshlq_s32(v[4], v_bit);

    v[5] = vmlaq_n_s32(rnding, u[4], cospi[48]);
    v[5] = vmlsq_n_s32(v[5], u[5], cospi[16]);
    v[5] = vshlq_s32(v[5], v_bit);

    v[6] = vmlaq_n_s32(rnding, u[6], -cospi[48]);
    v[6] = vmlaq_n_s32(v[6], u[7], cospi[16]);
    v[6] = vshlq_s32(v[6], v_bit);

    v[7] = vmlaq_n_s32(rnding, u[6], cospi[16]);
    v[7] = vmlsq_n_s32(v[7], u[7], -cospi[48]);
    v[7] = vshlq_s32(v[7], v_bit);

    v[8] = u[8];
    v[9] = u[9];
    v[10] = u[10];
    v[11] = u[11];

    v[12] = vmlaq_n_s32(rnding, u[12], cospi[16]);
    v[12] = vmlaq_n_s32(v[12], u[13], cospi[48]);
    v[12] = vshlq_s32(v[12], v_bit);

    v[13] = vmlaq_n_s32(rnding, u[12], cospi[48]);
    v[13] = vmlsq_n_s32(v[13], u[13], cospi[16]);
    v[13] = vshlq_s32(v[13], v_bit);

    v[14] = vmlaq_n_s32(rnding, u[14], -cospi[48]);
    v[14] = vmlaq_n_s32(v[14], u[15], cospi[16]);
    v[14] = vshlq_s32(v[14], v_bit);

    v[15] = vmlaq_n_s32(rnding, u[14], cospi[16]);
    v[15] = vmlsq_n_s32(v[15], u[15], -cospi[48]);
    v[15] = vshlq_s32(v[15], v_bit);

    // stage 7
    (u[0], u[2]) = addsub_neon(v[0], v[2], clamp_lo, clamp_hi);
    (u[1], u[3]) = addsub_neon(v[1], v[3], clamp_lo, clamp_hi);
    (u[4], u[6]) = addsub_neon(v[4], v[6], clamp_lo, clamp_hi);
    (u[5], u[7]) = addsub_neon(v[5], v[7], clamp_lo, clamp_hi);
    (u[8], u[10]) = addsub_neon(v[8], v[10], clamp_lo, clamp_hi);
    (u[9], u[11]) = addsub_neon(v[9], v[11], clamp_lo, clamp_hi);
    (u[12], u[14]) = addsub_neon(v[12], v[14], clamp_lo, clamp_hi);
    (u[13], u[15]) = addsub_neon(v[13], v[15], clamp_lo, clamp_hi);

    // stage 8
    v[0] = u[0];
    v[1] = u[1];

    y = vmlaq_n_s32(rnding, u[2], cospi[32]);
    x = vmulq_n_s32(u[3], cospi[32]);
    v[2] = vaddq_s32(y, x);
    v[2] = vshlq_s32(v[2], v_bit);

    v[3] = vsubq_s32(y, x);
    v[3] = vshlq_s32(v[3], v_bit);

    v[4] = u[4];
    v[5] = u[5];

    y = vmlaq_n_s32(rnding, u[6], cospi[32]);
    x = vmulq_n_s32(u[7], cospi[32]);
    v[6] = vaddq_s32(y, x);
    v[6] = vshlq_s32(v[6], v_bit);

    v[7] = vsubq_s32(y, x);
    v[7] = vshlq_s32(v[7], v_bit);

    v[8] = u[8];
    v[9] = u[9];

    y = vmlaq_n_s32(rnding, u[10], cospi[32]);
    x = vmulq_n_s32(u[11], cospi[32]);
    v[10] = vaddq_s32(y, x);
    v[10] = vshlq_s32(v[10], v_bit);

    v[11] = vsubq_s32(y, x);
    v[11] = vshlq_s32(v[11], v_bit);

    v[12] = u[12];
    v[13] = u[13];

    y = vmlaq_n_s32(rnding, u[14], cospi[32]);
    x = vmulq_n_s32(u[15], cospi[32]);
    v[14] = vaddq_s32(y, x);
    v[14] = vshlq_s32(v[14], v_bit);

    v[15] = vsubq_s32(y, x);
    v[15] = vshlq_s32(v[15], v_bit);

    // stage 9
    if do_cols != 0 {
        buf[0] = v[0];
        buf[1] = vsubq_s32(zero, v[8]);
        buf[2] = v[12];
        buf[3] = vsubq_s32(zero, v[4]);
        buf[4] = v[6];
        buf[5] = vsubq_s32(zero, v[14]);
        buf[6] = v[10];
        buf[7] = vsubq_s32(zero, v[2]);
        buf[8] = v[3];
        buf[9] = vsubq_s32(zero, v[11]);
        buf[10] = v[15];
        buf[11] = vsubq_s32(zero, v[7]);
        buf[12] = v[5];
        buf[13] = vsubq_s32(zero, v[13]);
        buf[14] = v[9];
        buf[15] = vsubq_s32(zero, v[1]);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        let v_shift: int32x4_t = vdupq_n_s32(-out_shift);
        let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
        (buf[0], buf[1]) = neg_shift_neon(v[0], v[8], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[2], buf[3]) = neg_shift_neon(v[12], v[4], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[4], buf[5]) = neg_shift_neon(v[6], v[14], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[6], buf[7]) = neg_shift_neon(v[10], v[2], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[8], buf[9]) = neg_shift_neon(v[3], v[11], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[10], buf[11]) = neg_shift_neon(v[15], v[7], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[12], buf[13]) = neg_shift_neon(v[5], v[13], clamp_lo_out, clamp_hi_out, v_shift, offset);
        (buf[14], buf[15]) = neg_shift_neon(v[9], v[1], clamp_lo_out, clamp_hi_out, v_shift, offset);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iidentity16_neon(buf: &mut [int32x4_t; 16], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let _ = bit;
    let mut fact: int32x2_t = vdup_n_s32(2 * NewSqrt2);
    let mut a0: int32x4x2_t = int32x4x2_t(vdupq_n_s32(0), vdupq_n_s32(0));
    let mut zero: int32x4_t = vdupq_n_s32(0);
    let rnding: int64x2_t = vdupq_n_s64((1 << (NewSqrt2Bits - 1)) as i64);
    for i in 0..16 {
        a0.0 = vreinterpretq_s32_s64(vmlal_s32(
            rnding,
            vmovn_s64(vreinterpretq_s64_s32(buf[(i) as usize])),
            fact,
        ));
        a0.0 = vreinterpretq_s32_s64(vshrq_n_s64::<NewSqrt2Bits>(vreinterpretq_s64_s32(a0.0)));
        a0.1 = vextq_s32::<1>(buf[(i) as usize], zero);
        a0.1 =
            vreinterpretq_s32_s64(vmlal_s32(rnding, vmovn_s64(vreinterpretq_s64_s32(a0.1)), fact));
        a0.1 = vreinterpretq_s32_s64(vshrq_n_s64::<NewSqrt2Bits>(vreinterpretq_s64_s32(a0.1)));
        a0 = vzipq_s32(a0.0, a0.1);
        buf[(i) as usize] = vreinterpretq_s32_s64(vzip1q_s64(
            vreinterpretq_s64_s32(a0.0),
            vreinterpretq_s64_s32(a0.1),
        ));
    }

    if !(do_cols != 0) {
        let log_range: i32 = get_log_range_out(bd);
        let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
        let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo, clamp_hi);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn idct64_stage8_neon(u: &mut [int32x4_t; 64], cospi: &[i32; 64], clamp_lo: int32x4_t, clamp_hi: int32x4_t, v_bit: int32x4_t, rnding: int32x4_t) {
    let mut i: i32 = 0;
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    let mut temp3: int32x4_t = vdupq_n_s32(0);
    let mut temp4: int32x4_t = vdupq_n_s32(0);
    temp1 =
        half_btf_neon_mode10_r(cospi[32], u[10], cospi[32], u[13], v_bit, rnding);
    u[13] = half_btf_neon_r(cospi[32], u[10], cospi[32], u[13], v_bit, rnding);
    u[10] = temp1;
    temp2 =
        half_btf_neon_mode10_r(cospi[32], u[11], cospi[32], u[12], v_bit, rnding);
    u[12] = half_btf_neon_r(cospi[32], u[11], cospi[32], u[12], v_bit, rnding);
    u[11] = temp2;

    for i in 16usize..20 {
        (u[(i) as usize], u[(i ^ 7) as usize]) = addsub_neon(u[(i) as usize], u[((i ^ 7)) as usize], clamp_lo, clamp_hi);
        (u[(i ^ 15) as usize], u[(i ^ 8) as usize]) = addsub_neon(u[((i ^ 15)) as usize], u[((i ^ 8)) as usize], clamp_lo, clamp_hi);
    }

    temp1 =
        half_btf_neon_mode10_r(cospi[16], u[36], cospi[48], u[59], v_bit, rnding);
    temp2 =
        half_btf_neon_mode10_r(cospi[16], u[37], cospi[48], u[58], v_bit, rnding);
    temp3 =
        half_btf_neon_mode10_r(cospi[16], u[38], cospi[48], u[57], v_bit, rnding);
    temp4 =
        half_btf_neon_mode10_r(cospi[16], u[39], cospi[48], u[56], v_bit, rnding);
    u[56] = half_btf_neon_r(cospi[48], u[39], cospi[16], u[56], v_bit, rnding);
    u[57] = half_btf_neon_r(cospi[48], u[38], cospi[16], u[57], v_bit, rnding);
    u[58] = half_btf_neon_r(cospi[48], u[37], cospi[16], u[58], v_bit, rnding);
    u[59] = half_btf_neon_r(cospi[48], u[36], cospi[16], u[59], v_bit, rnding);
    u[36] = temp1;
    u[37] = temp2;
    u[38] = temp3;
    u[39] = temp4;

    temp1 =
        half_btf_neon_mode11_r(cospi[48], u[40], cospi[16], u[55], v_bit, rnding);
    temp2 =
        half_btf_neon_mode11_r(cospi[48], u[41], cospi[16], u[54], v_bit, rnding);
    temp3 =
        half_btf_neon_mode11_r(cospi[48], u[42], cospi[16], u[53], v_bit, rnding);
    temp4 =
        half_btf_neon_mode11_r(cospi[48], u[43], cospi[16], u[52], v_bit, rnding);
    u[52] =
        half_btf_neon_mode10_r(cospi[16], u[43], cospi[48], u[52], v_bit, rnding);
    u[53] =
        half_btf_neon_mode10_r(cospi[16], u[42], cospi[48], u[53], v_bit, rnding);
    u[54] =
        half_btf_neon_mode10_r(cospi[16], u[41], cospi[48], u[54], v_bit, rnding);
    u[55] =
        half_btf_neon_mode10_r(cospi[16], u[40], cospi[48], u[55], v_bit, rnding);
    u[40] = temp1;
    u[41] = temp2;
    u[42] = temp3;
    u[43] = temp4;
}

#[inline]
#[target_feature(enable = "neon")]
fn idct64_stage9_neon(u: &mut [int32x4_t; 64], cospi: &[i32; 64], clamp_lo: int32x4_t, clamp_hi: int32x4_t, v_bit: int32x4_t, rnding: int32x4_t) {
    let mut i: i32 = 0;
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    let mut temp3: int32x4_t = vdupq_n_s32(0);
    let mut temp4: int32x4_t = vdupq_n_s32(0);
    for i in 0usize..8 {
        (u[(i) as usize], u[(15 - i) as usize]) = addsub_neon(u[(i) as usize], u[((15 - i)) as usize], clamp_lo, clamp_hi);
    }
    temp1 =
        half_btf_neon_mode10_r(cospi[32], u[20], cospi[32], u[27], v_bit, rnding);
    temp2 =
        half_btf_neon_mode10_r(cospi[32], u[21], cospi[32], u[26], v_bit, rnding);
    temp3 =
        half_btf_neon_mode10_r(cospi[32], u[22], cospi[32], u[25], v_bit, rnding);
    temp4 =
        half_btf_neon_mode10_r(cospi[32], u[23], cospi[32], u[24], v_bit, rnding);
    u[24] = half_btf_neon_r(cospi[32], u[23], cospi[32], u[24], v_bit, rnding);
    u[25] = half_btf_neon_r(cospi[32], u[22], cospi[32], u[25], v_bit, rnding);
    u[26] = half_btf_neon_r(cospi[32], u[21], cospi[32], u[26], v_bit, rnding);
    u[27] = half_btf_neon_r(cospi[32], u[20], cospi[32], u[27], v_bit, rnding);
    u[20] = temp1;
    u[21] = temp2;
    u[22] = temp3;
    u[23] = temp4;
    for i in 32usize..40 {
        (u[(i) as usize], u[(i ^ 15) as usize]) = addsub_neon(u[(i) as usize], u[((i ^ 15)) as usize], clamp_lo, clamp_hi);
    }

    for i in 48usize..56 {
        (u[(i ^ 15) as usize], u[(i) as usize]) = addsub_neon(u[((i ^ 15)) as usize], u[(i) as usize], clamp_lo, clamp_hi);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn idct64_stage10_neon(u: &mut [int32x4_t; 64], cospi: &[i32; 64], clamp_lo: int32x4_t, clamp_hi: int32x4_t, v_bit: int32x4_t, rnding: int32x4_t) {
    let mut temp1: int32x4_t = vdupq_n_s32(0);
    let mut temp2: int32x4_t = vdupq_n_s32(0);
    let mut temp3: int32x4_t = vdupq_n_s32(0);
    let mut temp4: int32x4_t = vdupq_n_s32(0);
    for i in 0..16 {
        (u[(i) as usize], u[(31 - i) as usize]) = addsub_neon(u[(i) as usize], u[((31 - i)) as usize], clamp_lo, clamp_hi);
    }
    temp1 =
        half_btf_neon_mode10_r(cospi[32], u[40], cospi[32], u[55], v_bit, rnding);
    temp2 =
        half_btf_neon_mode10_r(cospi[32], u[41], cospi[32], u[54], v_bit, rnding);
    temp3 =
        half_btf_neon_mode10_r(cospi[32], u[42], cospi[32], u[53], v_bit, rnding);
    temp4 =
        half_btf_neon_mode10_r(cospi[32], u[43], cospi[32], u[52], v_bit, rnding);
    u[52] = half_btf_neon_r(cospi[32], u[43], cospi[32], u[52], v_bit, rnding);
    u[53] = half_btf_neon_r(cospi[32], u[42], cospi[32], u[53], v_bit, rnding);
    u[54] = half_btf_neon_r(cospi[32], u[41], cospi[32], u[54], v_bit, rnding);
    u[55] = half_btf_neon_r(cospi[32], u[40], cospi[32], u[55], v_bit, rnding);
    u[40] = temp1;
    u[41] = temp2;
    u[42] = temp3;
    u[43] = temp4;

    temp1 =
        half_btf_neon_mode10_r(cospi[32], u[44], cospi[32], u[51], v_bit, rnding);
    temp2 =
        half_btf_neon_mode10_r(cospi[32], u[45], cospi[32], u[50], v_bit, rnding);
    temp3 =
        half_btf_neon_mode10_r(cospi[32], u[46], cospi[32], u[49], v_bit, rnding);
    temp4 =
        half_btf_neon_mode10_r(cospi[32], u[47], cospi[32], u[48], v_bit, rnding);
    u[48] = half_btf_neon_r(cospi[32], u[47], cospi[32], u[48], v_bit, rnding);
    u[49] = half_btf_neon_r(cospi[32], u[46], cospi[32], u[49], v_bit, rnding);
    u[50] = half_btf_neon_r(cospi[32], u[45], cospi[32], u[50], v_bit, rnding);
    u[51] = half_btf_neon_r(cospi[32], u[44], cospi[32], u[51], v_bit, rnding);
    u[44] = temp1;
    u[45] = temp2;
    u[46] = temp3;
    u[47] = temp4;
}

#[inline]
#[target_feature(enable = "neon")]
fn idct64_stage11_neon(u: &[int32x4_t; 64], out: &mut [int32x4_t; 64], do_cols: i32, bd: i32, out_shift: i32, clamp_lo: int32x4_t, clamp_hi: int32x4_t) {
    for i in 0..32 {
        (out[(i) as usize], out[(63 - i) as usize]) = addsub_neon(u[(i) as usize], u[((63 - i)) as usize], clamp_lo, clamp_hi);
    }

    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        round_shift_buf_32(out, out_shift);
        highbd_clamp_s32_neon(out, clamp_lo_out, clamp_hi_out);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64x64_low1_neon(buf: &mut [int32x4_t; 64], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let mut clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);

    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    {
        let mut x: int32x4_t = vdupq_n_s32(0);

        // stage 1
        // stage 2
        // stage 3
        // stage 4
        // stage 5
        // stage 6
        x = half_btf_0_neon_r(cospi[32], buf[0], v_bit, rnding);

        // stage 8
        // stage 9
        // stage 10
        // stage 11
        if !(do_cols != 0) {
            let log_range_out: i32 = get_log_range_out(bd);
            clamp_lo = vdupq_n_s32(-(1 << (log_range_out - 1)));
            clamp_hi = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
            if out_shift != 0 {
                let mut offset: int32x4_t = vdupq_n_s32((1 << out_shift) >> 1);
                x = vaddq_s32(x, offset);
                x = vshlq_s32(x, vdupq_n_s32(-out_shift));
            }
        }
        x = vmaxq_s32(x, clamp_lo);
        x = vminq_s32(x, clamp_hi);
        buf[0] = x;
        buf[1] = x;
        buf[2] = x;
        buf[3] = x;
        buf[4] = x;
        buf[5] = x;
        buf[6] = x;
        buf[7] = x;
        buf[8] = x;
        buf[9] = x;
        buf[10] = x;
        buf[11] = x;
        buf[12] = x;
        buf[13] = x;
        buf[14] = x;
        buf[15] = x;
        buf[16] = x;
        buf[17] = x;
        buf[18] = x;
        buf[19] = x;
        buf[20] = x;
        buf[21] = x;
        buf[22] = x;
        buf[23] = x;
        buf[24] = x;
        buf[25] = x;
        buf[26] = x;
        buf[27] = x;
        buf[28] = x;
        buf[29] = x;
        buf[30] = x;
        buf[31] = x;
        buf[32] = x;
        buf[33] = x;
        buf[34] = x;
        buf[35] = x;
        buf[36] = x;
        buf[37] = x;
        buf[38] = x;
        buf[39] = x;
        buf[40] = x;
        buf[41] = x;
        buf[42] = x;
        buf[43] = x;
        buf[44] = x;
        buf[45] = x;
        buf[46] = x;
        buf[47] = x;
        buf[48] = x;
        buf[49] = x;
        buf[50] = x;
        buf[51] = x;
        buf[52] = x;
        buf[53] = x;
        buf[54] = x;
        buf[55] = x;
        buf[56] = x;
        buf[57] = x;
        buf[58] = x;
        buf[59] = x;
        buf[60] = x;
        buf[61] = x;
        buf[62] = x;
        buf[63] = x;
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64x64_low8_neon(buf: &mut [int32x4_t; 64], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    {
        let mut u: [int32x4_t; 64] = [vdupq_n_s32(0); 64];

        // stage 1
        u[0] = buf[0];
        u[8] = buf[4];
        u[16] = buf[2];
        u[24] = buf[6];
        u[32] = buf[1];
        u[40] = buf[5];
        u[48] = buf[3];
        u[56] = buf[7];

        // stage 2
        u[63] = half_btf_0_neon_r(cospi[1], u[32], v_bit, rnding);
        u[32] = half_btf_0_neon_r(cospi[63], u[32], v_bit, rnding);
        u[39] = half_btf_0_m_neon_r(cospi[57], u[56], v_bit, rnding);
        u[56] = half_btf_0_neon_r(cospi[7], u[56], v_bit, rnding);
        u[55] = half_btf_0_neon_r(cospi[5], u[40], v_bit, rnding);
        u[40] = half_btf_0_neon_r(cospi[59], u[40], v_bit, rnding);
        u[47] = half_btf_0_m_neon_r(cospi[61], u[48], v_bit, rnding);
        u[48] = half_btf_0_neon_r(cospi[3], u[48], v_bit, rnding);

        // stage 3
        u[31] = half_btf_0_neon_r(cospi[2], u[16], v_bit, rnding);
        u[16] = half_btf_0_neon_r(cospi[62], u[16], v_bit, rnding);
        u[23] = half_btf_0_m_neon_r(cospi[58], u[24], v_bit, rnding);
        u[24] = half_btf_0_neon_r(cospi[6], u[24], v_bit, rnding);
        u[33] = u[32];
        u[38] = u[39];
        u[41] = u[40];
        u[46] = u[47];
        u[49] = u[48];
        u[54] = u[55];
        u[57] = u[56];
        u[62] = u[63];

        // stage 4
        let mut temp1: int32x4_t = vdupq_n_s32(0);
        let mut temp2: int32x4_t = vdupq_n_s32(0);
        u[15] = half_btf_0_neon_r(cospi[4], u[8], v_bit, rnding);
        u[8] = half_btf_0_neon_r(cospi[60], u[8], v_bit, rnding);
        u[17] = u[16];
        u[22] = u[23];
        u[25] = u[24];
        u[30] = u[31];

        temp1 = half_btf_neon_mode10_r(cospi[4], u[33], cospi[60], u[62], v_bit, rnding);
        u[62] = half_btf_neon_r(cospi[60], u[33], cospi[4], u[62], v_bit, rnding);
        u[33] = temp1;

        temp2 = half_btf_neon_mode10_r(cospi[36], u[38], cospi[28], u[57], v_bit, rnding);
        u[38] = half_btf_neon_mode11_r(cospi[28], u[38], cospi[36], u[57], v_bit, rnding);
        u[57] = temp2;

        temp1 = half_btf_neon_mode10_r(cospi[20], u[41], cospi[44], u[54], v_bit, rnding);
        u[54] = half_btf_neon_r(cospi[44], u[41], cospi[20], u[54], v_bit, rnding);
        u[41] = temp1;

        temp2 = half_btf_neon_mode11_r(cospi[12], u[46], cospi[52], u[49], v_bit, rnding);
        u[49] = half_btf_neon_mode10_r(cospi[52], u[46], cospi[12], u[49], v_bit, rnding);
        u[46] = temp2;

        // stage 5
        u[9] = u[8];
        u[14] = u[15];

        temp1 = half_btf_neon_mode10_r(cospi[8], u[17], cospi[56], u[30], v_bit, rnding);
        u[30] = half_btf_neon_r(cospi[56], u[17], cospi[8], u[30], v_bit, rnding);
        u[17] = temp1;

        temp2 = half_btf_neon_mode11_r(cospi[24], u[22], cospi[40], u[25], v_bit, rnding);
        u[25] = half_btf_neon_mode10_r(cospi[40], u[22], cospi[24], u[25], v_bit, rnding);
        u[22] = temp2;

        u[35] = u[32];
        u[34] = u[33];
        u[36] = u[39];
        u[37] = u[38];
        u[43] = u[40];
        u[42] = u[41];
        u[44] = u[47];
        u[45] = u[46];
        u[51] = u[48];
        u[50] = u[49];
        u[52] = u[55];
        u[53] = u[54];
        u[59] = u[56];
        u[58] = u[57];
        u[60] = u[63];
        u[61] = u[62];

        // stage 6
        temp1 =
            half_btf_0_neon_r(cospi[32], u[0], v_bit, rnding);
        u[1] =
            half_btf_0_neon_r(cospi[32], u[0], v_bit, rnding);
        u[0] = temp1;

        temp2 = half_btf_neon_mode10_r(cospi[16], u[9], cospi[48], u[14], v_bit, rnding);
        u[14] = half_btf_neon_r(cospi[48], u[9], cospi[16], u[14], v_bit, rnding);
        u[9] = temp2;
        u[19] = u[16];
        u[18] = u[17];
        u[20] = u[23];
        u[21] = u[22];
        u[27] = u[24];
        u[26] = u[25];
        u[28] = u[31];
        u[29] = u[30];

        temp1 = half_btf_neon_mode10_r(cospi[8], u[34], cospi[56], u[61], v_bit, rnding);
        u[61] = half_btf_neon_r(cospi[56], u[34], cospi[8], u[61], v_bit, rnding);
        u[34] = temp1;
        temp2 = half_btf_neon_mode10_r(cospi[8], u[35], cospi[56], u[60], v_bit, rnding);
        u[60] = half_btf_neon_r(cospi[56], u[35], cospi[8], u[60], v_bit, rnding);
        u[35] = temp2;
        temp1 = half_btf_neon_mode11_r(cospi[56], u[36], cospi[8], u[59], v_bit, rnding);
        u[59] = half_btf_neon_mode10_r(cospi[8], u[36], cospi[56], u[59], v_bit, rnding);
        u[36] = temp1;
        temp2 = half_btf_neon_mode11_r(cospi[56], u[37], cospi[8], u[58], v_bit, rnding);
        u[58] = half_btf_neon_mode10_r(cospi[8], u[37], cospi[56], u[58], v_bit, rnding);
        u[37] = temp2;
        temp1 = half_btf_neon_mode10_r(cospi[40], u[42], cospi[24], u[53], v_bit, rnding);
        u[53] = half_btf_neon_r(cospi[24], u[42], cospi[40], u[53], v_bit, rnding);
        u[42] = temp1;
        temp2 = half_btf_neon_mode10_r(cospi[40], u[43], cospi[24], u[52], v_bit, rnding);
        u[52] = half_btf_neon_r(cospi[24], u[43], cospi[40], u[52], v_bit, rnding);
        u[43] = temp2;
        temp1 = half_btf_neon_mode11_r(cospi[24], u[44], cospi[40], u[51], v_bit, rnding);
        u[51] = half_btf_neon_mode10_r(cospi[40], u[44], cospi[24], u[51], v_bit, rnding);
        u[44] = temp1;
        temp2 = half_btf_neon_mode11_r(cospi[24], u[45], cospi[40], u[50], v_bit, rnding);
        u[50] = half_btf_neon_mode10_r(cospi[40], u[45], cospi[24], u[50], v_bit, rnding);
        u[45] = temp2;

        // stage 7
        u[3] = u[0];
        u[2] = u[1];
        u[11] = u[8];
        u[10] = u[9];
        u[12] = u[15];
        u[13] = u[14];

        temp1 = half_btf_neon_mode10_r(cospi[16], u[18], cospi[48], u[29], v_bit, rnding);
        u[29] = half_btf_neon_r(cospi[48], u[18], cospi[16], u[29], v_bit, rnding);
        u[18] = temp1;
        temp2 = half_btf_neon_mode10_r(cospi[16], u[19], cospi[48], u[28], v_bit, rnding);
        u[28] = half_btf_neon_r(cospi[48], u[19], cospi[16], u[28], v_bit, rnding);
        u[19] = temp2;
        temp1 = half_btf_neon_mode11_r(cospi[48], u[20], cospi[16], u[27], v_bit, rnding);
        u[27] = half_btf_neon_mode10_r(cospi[16], u[20], cospi[48], u[27], v_bit, rnding);
        u[20] = temp1;
        temp2 = half_btf_neon_mode11_r(cospi[48], u[21], cospi[16], u[26], v_bit, rnding);
        u[26] = half_btf_neon_mode10_r(cospi[16], u[21], cospi[48], u[26], v_bit, rnding);
        u[21] = temp2;
        i = 32;
        while i < 64 {
            j = i;
            while j < i + 4 {
                (u[(j) as usize], u[((j ^ 7)) as usize]) = addsub_neon(u[j as usize], u[(j ^ 7) as usize], clamp_lo, clamp_hi);
                (u[((j ^ 15)) as usize], u[((j ^ 8)) as usize]) = addsub_neon(u[(j ^ 15) as usize], u[(j ^ 8) as usize], clamp_lo, clamp_hi);
                j += 1;
            }
            i += 16;
        }

        // stage 8
        u[7] = u[0];
        u[6] = u[1];
        u[5] = u[2];
        u[4] = u[3];
        u[9] = u[9];

        idct64_stage8_neon(&mut u, cospi, clamp_lo, clamp_hi, v_bit, rnding);

        // stage 9
        idct64_stage9_neon(&mut u, cospi, clamp_lo, clamp_hi, v_bit, rnding);

        // stage 10
        idct64_stage10_neon(&mut u, cospi, clamp_lo, clamp_hi, v_bit, rnding);

        // stage 11
        idct64_stage11_neon(&u, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64x64_low16_neon(buf: &mut [int32x4_t; 64], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    {
        let mut u: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
        let mut tmp1: int32x4_t = vdupq_n_s32(0);
        let mut tmp2: int32x4_t = vdupq_n_s32(0);
        let mut tmp3: int32x4_t = vdupq_n_s32(0);
        let mut tmp4: int32x4_t = vdupq_n_s32(0);
        // stage 1
        u[0] = buf[0];
        u[32] = buf[1];
        u[36] = buf[9];
        u[40] = buf[5];
        u[44] = buf[13];
        u[48] = buf[3];
        u[52] = buf[11];
        u[56] = buf[7];
        u[60] = buf[15];
        u[16] = buf[2];
        u[20] = buf[10];
        u[24] = buf[6];
        u[28] = buf[14];
        u[4] = buf[8];
        u[8] = buf[4];
        u[12] = buf[12];

        // stage 2
        u[63] = half_btf_0_neon_r(cospi[1], u[32], v_bit, rnding);
        u[32] = half_btf_0_neon_r(cospi[63], u[32], v_bit, rnding);
        u[35] = half_btf_0_m_neon_r(cospi[49], u[60], v_bit, rnding);
        u[60] = half_btf_0_neon_r(cospi[15], u[60], v_bit, rnding);
        u[59] = half_btf_0_neon_r(cospi[9], u[36], v_bit, rnding);
        u[36] = half_btf_0_neon_r(cospi[55], u[36], v_bit, rnding);
        u[39] = half_btf_0_m_neon_r(cospi[57], u[56], v_bit, rnding);
        u[56] = half_btf_0_neon_r(cospi[7], u[56], v_bit, rnding);
        u[55] = half_btf_0_neon_r(cospi[5], u[40], v_bit, rnding);
        u[40] = half_btf_0_neon_r(cospi[59], u[40], v_bit, rnding);
        u[43] = half_btf_0_m_neon_r(cospi[53], u[52], v_bit, rnding);
        u[52] = half_btf_0_neon_r(cospi[11], u[52], v_bit, rnding);
        u[47] = half_btf_0_m_neon_r(cospi[61], u[48], v_bit, rnding);
        u[48] = half_btf_0_neon_r(cospi[3], u[48], v_bit, rnding);
        u[51] = half_btf_0_neon_r(cospi[13], u[44], v_bit, rnding);
        u[44] = half_btf_0_neon_r(cospi[51], u[44], v_bit, rnding);

        // stage 3
        u[31] = half_btf_0_neon_r(cospi[2], u[16], v_bit, rnding);
        u[16] = half_btf_0_neon_r(cospi[62], u[16], v_bit, rnding);
        u[19] = half_btf_0_m_neon_r(cospi[50], u[28], v_bit, rnding);
        u[28] = half_btf_0_neon_r(cospi[14], u[28], v_bit, rnding);
        u[27] = half_btf_0_neon_r(cospi[10], u[20], v_bit, rnding);
        u[20] = half_btf_0_neon_r(cospi[54], u[20], v_bit, rnding);
        u[23] = half_btf_0_m_neon_r(cospi[58], u[24], v_bit, rnding);
        u[24] = half_btf_0_neon_r(cospi[6], u[24], v_bit, rnding);
        u[33] = u[32];
        u[34] = u[35];
        u[37] = u[36];
        u[38] = u[39];
        u[41] = u[40];
        u[42] = u[43];
        u[45] = u[44];
        u[46] = u[47];
        u[49] = u[48];
        u[50] = u[51];
        u[53] = u[52];
        u[54] = u[55];
        u[57] = u[56];
        u[58] = u[59];
        u[61] = u[60];
        u[62] = u[63];

        // stage 4
        u[15] = half_btf_0_neon_r(cospi[4], u[8], v_bit, rnding);
        u[8] = half_btf_0_neon_r(cospi[60], u[8], v_bit, rnding);
        u[11] = half_btf_0_m_neon_r(cospi[52], u[12], v_bit, rnding);
        u[12] = half_btf_0_neon_r(cospi[12], u[12], v_bit, rnding);

        u[17] = u[16];
        u[18] = u[19];
        u[21] = u[20];
        u[22] = u[23];
        u[25] = u[24];
        u[26] = u[27];
        u[29] = u[28];
        u[30] = u[31];

        tmp1 = half_btf_neon_mode10_r(cospi[4], u[33], cospi[60], u[62], v_bit, rnding);
        tmp2 = half_btf_neon_mode11_r(cospi[60], u[34], cospi[4], u[61], v_bit, rnding);
        tmp3 = half_btf_neon_mode10_r(cospi[36], u[37], cospi[28], u[58], v_bit, rnding);
        tmp4 = half_btf_neon_mode11_r(cospi[28], u[38], cospi[36], u[57], v_bit, rnding);
        u[57] = half_btf_neon_mode10_r(cospi[36], u[38], cospi[28], u[57], v_bit, rnding);
        u[58] = half_btf_neon_r(cospi[28], u[37], cospi[36], u[58], v_bit, rnding);
        u[61] = half_btf_neon_mode10_r(cospi[4], u[34], cospi[60], u[61], v_bit, rnding);
        u[62] = half_btf_neon_r(cospi[60], u[33], cospi[4], u[62], v_bit, rnding);
        u[33] = tmp1;
        u[34] = tmp2;
        u[37] = tmp3;
        u[38] = tmp4;

        tmp1 = half_btf_neon_mode10_r(cospi[20], u[41], cospi[44], u[54], v_bit, rnding);
        tmp2 = half_btf_neon_mode11_r(cospi[44], u[42], cospi[20], u[53], v_bit, rnding);
        tmp3 = half_btf_neon_r(cospi[52], u[45], cospi[12], u[50], v_bit, rnding);
        tmp4 = half_btf_neon_mode11_r(cospi[12], u[46], cospi[52], u[49], v_bit, rnding);
        u[49] = half_btf_neon_mode10_r(cospi[52], u[46], cospi[12], u[49], v_bit, rnding);
        u[50] = half_btf_neon_r(cospi[12], u[45], cospi[52], u[50], v_bit, rnding);
        u[53] = half_btf_neon_mode10_r(cospi[20], u[42], cospi[44], u[53], v_bit, rnding);
        u[54] = half_btf_neon_r(cospi[44], u[41], cospi[20], u[54], v_bit, rnding);
        u[41] = tmp1;
        u[42] = tmp2;
        u[45] = tmp3;
        u[46] = tmp4;

        // stage 5
        u[7] = half_btf_0_neon_r(cospi[8], u[4], v_bit, rnding);
        u[4] = half_btf_0_neon_r(cospi[56], u[4], v_bit, rnding);

        u[9] = u[8];
        u[10] = u[11];
        u[13] = u[12];
        u[14] = u[15];

        tmp1 = half_btf_neon_mode10_r(cospi[8], u[17], cospi[56], u[30], v_bit, rnding);
        tmp2 = half_btf_neon_mode11_r(cospi[56], u[18], cospi[8], u[29], v_bit, rnding);
        tmp3 = half_btf_neon_mode10_r(cospi[40], u[21], cospi[24], u[26], v_bit, rnding);
        tmp4 = half_btf_neon_mode11_r(cospi[24], u[22], cospi[40], u[25], v_bit, rnding);
        u[25] = half_btf_neon_mode10_r(cospi[40], u[22], cospi[24], u[25], v_bit, rnding);
        u[26] = half_btf_neon_r(cospi[24], u[21], cospi[40], u[26], v_bit, rnding);
        u[29] = half_btf_neon_mode10_r(cospi[8], u[18], cospi[56], u[29], v_bit, rnding);
        u[30] = half_btf_neon_r(cospi[56], u[17], cospi[8], u[30], v_bit, rnding);
        u[17] = tmp1;
        u[18] = tmp2;
        u[21] = tmp3;
        u[22] = tmp4;

        i = 32;
        while i < 64 {
            (u[((i + 0)) as usize], u[((i + 3)) as usize]) = addsub_neon(u[(i + 0) as usize], u[(i + 3) as usize], clamp_lo, clamp_hi);
            (u[((i + 1)) as usize], u[((i + 2)) as usize]) = addsub_neon(u[(i + 1) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);

            (u[((i + 7)) as usize], u[((i + 4)) as usize]) = addsub_neon(u[(i + 7) as usize], u[(i + 4) as usize], clamp_lo, clamp_hi);
            (u[((i + 6)) as usize], u[((i + 5)) as usize]) = addsub_neon(u[(i + 6) as usize], u[(i + 5) as usize], clamp_lo, clamp_hi);
            i += 8;
        }

        // stage 6
        tmp1 =
            half_btf_0_neon_r(cospi[32], u[0], v_bit, rnding);
        u[1] =
            half_btf_0_neon_r(cospi[32], u[0], v_bit, rnding);
        u[0] = tmp1;
        u[5] = u[4];
        u[6] = u[7];

        tmp1 = half_btf_neon_mode10_r(cospi[16], u[9], cospi[48], u[14], v_bit, rnding);
        u[14] = half_btf_neon_r(cospi[48], u[9], cospi[16], u[14], v_bit, rnding);
        u[9] = tmp1;
        tmp2 = half_btf_neon_mode01_r(cospi[48], u[10], cospi[16], u[13], v_bit, rnding);
        u[13] = half_btf_neon_mode10_r(cospi[16], u[10], cospi[48], u[13], v_bit, rnding);
        u[10] = tmp2;

        i = 16;
        while i < 32 {
            (u[((i + 0)) as usize], u[((i + 3)) as usize]) = addsub_neon(u[(i + 0) as usize], u[(i + 3) as usize], clamp_lo, clamp_hi);
            (u[((i + 1)) as usize], u[((i + 2)) as usize]) = addsub_neon(u[(i + 1) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);

            (u[((i + 7)) as usize], u[((i + 4)) as usize]) = addsub_neon(u[(i + 7) as usize], u[(i + 4) as usize], clamp_lo, clamp_hi);
            (u[((i + 6)) as usize], u[((i + 5)) as usize]) = addsub_neon(u[(i + 6) as usize], u[(i + 5) as usize], clamp_lo, clamp_hi);
            i += 8;
        }

        tmp1 = half_btf_neon_mode10_r(cospi[8], u[34], cospi[56], u[61], v_bit, rnding);
        tmp2 = half_btf_neon_mode10_r(cospi[8], u[35], cospi[56], u[60], v_bit, rnding);
        tmp3 = half_btf_neon_mode11_r(cospi[56], u[36], cospi[8], u[59], v_bit, rnding);
        tmp4 = half_btf_neon_mode11_r(cospi[56], u[37], cospi[8], u[58], v_bit, rnding);
        u[58] = half_btf_neon_mode10_r(cospi[8], u[37], cospi[56], u[58], v_bit, rnding);
        u[59] = half_btf_neon_mode10_r(cospi[8], u[36], cospi[56], u[59], v_bit, rnding);
        u[60] = half_btf_neon_r(cospi[56], u[35], cospi[8], u[60], v_bit, rnding);
        u[61] = half_btf_neon_r(cospi[56], u[34], cospi[8], u[61], v_bit, rnding);
        u[34] = tmp1;
        u[35] = tmp2;
        u[36] = tmp3;
        u[37] = tmp4;

        tmp1 = half_btf_neon_mode10_r(cospi[40], u[42], cospi[24], u[53], v_bit, rnding);
        tmp2 = half_btf_neon_mode10_r(cospi[40], u[43], cospi[24], u[52], v_bit, rnding);
        tmp3 = half_btf_neon_mode11_r(cospi[24], u[44], cospi[40], u[51], v_bit, rnding);
        tmp4 = half_btf_neon_mode11_r(cospi[24], u[45], cospi[40], u[50], v_bit, rnding);
        u[50] = half_btf_neon_mode10_r(cospi[40], u[45], cospi[24], u[50], v_bit, rnding);
        u[51] = half_btf_neon_mode10_r(cospi[40], u[44], cospi[24], u[51], v_bit, rnding);
        u[52] = half_btf_neon_r(cospi[24], u[43], cospi[40], u[52], v_bit, rnding);
        u[53] = half_btf_neon_r(cospi[24], u[42], cospi[40], u[53], v_bit, rnding);
        u[42] = tmp1;
        u[43] = tmp2;
        u[44] = tmp3;
        u[45] = tmp4;

        // stage 7
        u[3] = u[0];
        u[2] = u[1];
        tmp1 = half_btf_neon_mode10_r(cospi[32], u[5], cospi[32], u[6], v_bit, rnding);
        u[6] = half_btf_neon_r(cospi[32], u[5], cospi[32], u[6], v_bit, rnding);
        u[5] = tmp1;
        (u[8], u[11]) = addsub_neon(u[8], u[11], clamp_lo, clamp_hi);
        (u[9], u[10]) = addsub_neon(u[9], u[10], clamp_lo, clamp_hi);
        (u[15], u[12]) = addsub_neon(u[15], u[12], clamp_lo, clamp_hi);
        (u[14], u[13]) = addsub_neon(u[14], u[13], clamp_lo, clamp_hi);

        tmp1 = half_btf_neon_mode10_r(cospi[16], u[18], cospi[48], u[29], v_bit, rnding);
        tmp2 = half_btf_neon_mode10_r(cospi[16], u[19], cospi[48], u[28], v_bit, rnding);
        tmp3 = half_btf_neon_mode11_r(cospi[48], u[20], cospi[16], u[27], v_bit, rnding);
        tmp4 = half_btf_neon_mode11_r(cospi[48], u[21], cospi[16], u[26], v_bit, rnding);
        u[26] = half_btf_neon_mode10_r(cospi[16], u[21], cospi[48], u[26], v_bit, rnding);
        u[27] = half_btf_neon_mode10_r(cospi[16], u[20], cospi[48], u[27], v_bit, rnding);
        u[28] = half_btf_neon_r(cospi[48], u[19], cospi[16], u[28], v_bit, rnding);
        u[29] = half_btf_neon_r(cospi[48], u[18], cospi[16], u[29], v_bit, rnding);
        u[18] = tmp1;
        u[19] = tmp2;
        u[20] = tmp3;
        u[21] = tmp4;

        i = 32;
        while i < 64 {
            j = i;
            while j < i + 4 {
                (u[(j) as usize], u[((j ^ 7)) as usize]) = addsub_neon(u[j as usize], u[(j ^ 7) as usize], clamp_lo, clamp_hi);
                (u[((j ^ 15)) as usize], u[((j ^ 8)) as usize]) = addsub_neon(u[(j ^ 15) as usize], u[(j ^ 8) as usize], clamp_lo, clamp_hi);
                j += 1;
            }
            i += 16;
        }

        // stage 8
        i = 0;
        while i < 4 {
            (u[(i) as usize], u[((7 - i)) as usize]) = addsub_neon(u[i as usize], u[(7 - i) as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        idct64_stage8_neon(&mut u, cospi, clamp_lo, clamp_hi, v_bit, rnding);

        // stage 9
        idct64_stage9_neon(&mut u, cospi, clamp_lo, clamp_hi, v_bit, rnding);

        // stage 10
        idct64_stage10_neon(&mut u, cospi, clamp_lo, clamp_hi, v_bit, rnding);

        // stage 11
        idct64_stage11_neon(&u, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct64x64_neon(buf: &mut [int32x4_t; 64], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let cospi: &[i32; 64] = cospi_slice(bit);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);

    {
        let mut u: [int32x4_t; 64] = [vdupq_n_s32(0); 64];
        let mut v: [int32x4_t; 64] = [vdupq_n_s32(0); 64];

        // stage 1
        u[32] = buf[1];
        u[34] = buf[17];
        u[36] = buf[9];
        u[38] = buf[25];
        u[40] = buf[5];
        u[42] = buf[21];
        u[44] = buf[13];
        u[46] = buf[29];
        u[48] = buf[3];
        u[50] = buf[19];
        u[52] = buf[11];
        u[54] = buf[27];
        u[56] = buf[7];
        u[58] = buf[23];
        u[60] = buf[15];
        u[62] = buf[31];

        v[16] = buf[2];
        v[18] = buf[18];
        v[20] = buf[10];
        v[22] = buf[26];
        v[24] = buf[6];
        v[26] = buf[22];
        v[28] = buf[14];
        v[30] = buf[30];

        u[8] = buf[4];
        u[10] = buf[20];
        u[12] = buf[12];
        u[14] = buf[28];

        v[4] = buf[8];
        v[6] = buf[24];

        u[0] = buf[0];
        u[2] = buf[16];

        // stage 2
        v[32] = half_btf_0_neon_r(cospi[63], u[32], v_bit, rnding);
        v[33] = half_btf_0_m_neon_r(cospi[33], u[62], v_bit, rnding);
        v[34] = half_btf_0_neon_r(cospi[47], u[34], v_bit, rnding);
        v[35] = half_btf_0_m_neon_r(cospi[49], u[60], v_bit, rnding);
        v[36] = half_btf_0_neon_r(cospi[55], u[36], v_bit, rnding);
        v[37] = half_btf_0_m_neon_r(cospi[41], u[58], v_bit, rnding);
        v[38] = half_btf_0_neon_r(cospi[39], u[38], v_bit, rnding);
        v[39] = half_btf_0_m_neon_r(cospi[57], u[56], v_bit, rnding);
        v[40] = half_btf_0_neon_r(cospi[59], u[40], v_bit, rnding);
        v[41] = half_btf_0_m_neon_r(cospi[37], u[54], v_bit, rnding);
        v[42] = half_btf_0_neon_r(cospi[43], u[42], v_bit, rnding);
        v[43] = half_btf_0_m_neon_r(cospi[53], u[52], v_bit, rnding);
        v[44] = half_btf_0_neon_r(cospi[51], u[44], v_bit, rnding);
        v[45] = half_btf_0_m_neon_r(cospi[45], u[50], v_bit, rnding);
        v[46] = half_btf_0_neon_r(cospi[35], u[46], v_bit, rnding);
        v[47] = half_btf_0_m_neon_r(cospi[61], u[48], v_bit, rnding);
        v[48] = half_btf_0_neon_r(cospi[3], u[48], v_bit, rnding);
        v[49] = half_btf_0_neon_r(cospi[29], u[46], v_bit, rnding);
        v[50] = half_btf_0_neon_r(cospi[19], u[50], v_bit, rnding);
        v[51] = half_btf_0_neon_r(cospi[13], u[44], v_bit, rnding);
        v[52] = half_btf_0_neon_r(cospi[11], u[52], v_bit, rnding);
        v[53] = half_btf_0_neon_r(cospi[21], u[42], v_bit, rnding);
        v[54] = half_btf_0_neon_r(cospi[27], u[54], v_bit, rnding);
        v[55] = half_btf_0_neon_r(cospi[5], u[40], v_bit, rnding);
        v[56] = half_btf_0_neon_r(cospi[7], u[56], v_bit, rnding);
        v[57] = half_btf_0_neon_r(cospi[25], u[38], v_bit, rnding);
        v[58] = half_btf_0_neon_r(cospi[23], u[58], v_bit, rnding);
        v[59] = half_btf_0_neon_r(cospi[9], u[36], v_bit, rnding);
        v[60] = half_btf_0_neon_r(cospi[15], u[60], v_bit, rnding);
        v[61] = half_btf_0_neon_r(cospi[17], u[34], v_bit, rnding);
        v[62] = half_btf_0_neon_r(cospi[31], u[62], v_bit, rnding);
        v[63] = half_btf_0_neon_r(cospi[1], u[32], v_bit, rnding);

        // stage 3
        u[16] = half_btf_0_neon_r(cospi[62], v[16], v_bit, rnding);
        u[17] = half_btf_0_m_neon_r(cospi[34], v[30], v_bit, rnding);
        u[18] = half_btf_0_neon_r(cospi[46], v[18], v_bit, rnding);
        u[19] = half_btf_0_m_neon_r(cospi[50], v[28], v_bit, rnding);
        u[20] = half_btf_0_neon_r(cospi[54], v[20], v_bit, rnding);
        u[21] = half_btf_0_m_neon_r(cospi[42], v[26], v_bit, rnding);
        u[22] = half_btf_0_neon_r(cospi[38], v[22], v_bit, rnding);
        u[23] = half_btf_0_m_neon_r(cospi[58], v[24], v_bit, rnding);
        u[24] = half_btf_0_neon_r(cospi[6], v[24], v_bit, rnding);
        u[25] = half_btf_0_neon_r(cospi[26], v[22], v_bit, rnding);
        u[26] = half_btf_0_neon_r(cospi[22], v[26], v_bit, rnding);
        u[27] = half_btf_0_neon_r(cospi[10], v[20], v_bit, rnding);
        u[28] = half_btf_0_neon_r(cospi[14], v[28], v_bit, rnding);
        u[29] = half_btf_0_neon_r(cospi[18], v[18], v_bit, rnding);
        u[30] = half_btf_0_neon_r(cospi[30], v[30], v_bit, rnding);
        u[31] = half_btf_0_neon_r(cospi[2], v[16], v_bit, rnding);

        i = 32;
        while i < 64 {
            (u[((i + 0)) as usize], u[((i + 1)) as usize]) = addsub_neon(v[(i + 0) as usize], v[(i + 1) as usize], clamp_lo, clamp_hi);
            (u[((i + 3)) as usize], u[((i + 2)) as usize]) = addsub_neon(v[(i + 3) as usize], v[(i + 2) as usize], clamp_lo, clamp_hi);
            i += 4;
        }

        // stage 4
        v[8] = half_btf_0_neon_r(cospi[60], u[8], v_bit, rnding);
        v[9] = half_btf_0_m_neon_r(cospi[36], u[14], v_bit, rnding);
        v[10] = half_btf_0_neon_r(cospi[44], u[10], v_bit, rnding);
        v[11] = half_btf_0_m_neon_r(cospi[52], u[12], v_bit, rnding);
        v[12] = half_btf_0_neon_r(cospi[12], u[12], v_bit, rnding);
        v[13] = half_btf_0_neon_r(cospi[20], u[10], v_bit, rnding);
        v[14] = half_btf_0_neon_r(cospi[28], u[14], v_bit, rnding);
        v[15] = half_btf_0_neon_r(cospi[4], u[8], v_bit, rnding);

        i = 16;
        while i < 32 {
            (v[((i + 0)) as usize], v[((i + 1)) as usize]) = addsub_neon(u[(i + 0) as usize], u[(i + 1) as usize], clamp_lo, clamp_hi);
            (v[((i + 3)) as usize], v[((i + 2)) as usize]) = addsub_neon(u[(i + 3) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);
            i += 4;
        }

        i = 32;
        while i < 64 {
            v[(i + 0) as usize] = u[(i + 0) as usize];
            v[(i + 3) as usize] = u[(i + 3) as usize];
            i += 4;
        }

        v[33] = half_btf_neon_mode10_r(cospi[4], u[33], cospi[60], u[62], v_bit, rnding);
        v[34] = half_btf_neon_mode11_r(cospi[60], u[34], cospi[4], u[61], v_bit, rnding);
        v[37] = half_btf_neon_mode10_r(cospi[36], u[37], cospi[28], u[58], v_bit, rnding);
        v[38] = half_btf_neon_mode11_r(cospi[28], u[38], cospi[36], u[57], v_bit, rnding);
        v[41] = half_btf_neon_mode10_r(cospi[20], u[41], cospi[44], u[54], v_bit, rnding);
        v[42] = half_btf_neon_mode11_r(cospi[44], u[42], cospi[20], u[53], v_bit, rnding);
        v[45] = half_btf_neon_mode10_r(cospi[52], u[45], cospi[12], u[50], v_bit, rnding);
        v[46] = half_btf_neon_mode11_r(cospi[12], u[46], cospi[52], u[49], v_bit, rnding);
        v[49] = half_btf_neon_mode10_r(cospi[52], u[46], cospi[12], u[49], v_bit, rnding);
        v[50] = half_btf_neon_r(cospi[12], u[45], cospi[52], u[50], v_bit, rnding);
        v[53] = half_btf_neon_mode10_r(cospi[20], u[42], cospi[44], u[53], v_bit, rnding);
        v[54] = half_btf_neon_r(cospi[44], u[41], cospi[20], u[54], v_bit, rnding);
        v[57] = half_btf_neon_mode10_r(cospi[36], u[38], cospi[28], u[57], v_bit, rnding);
        v[58] = half_btf_neon_r(cospi[28], u[37], cospi[36], u[58], v_bit, rnding);
        v[61] = half_btf_neon_mode10_r(cospi[4], u[34], cospi[60], u[61], v_bit, rnding);
        v[62] = half_btf_neon_r(cospi[60], u[33], cospi[4], u[62], v_bit, rnding);

        // stage 5
        u[4] = half_btf_0_neon_r(cospi[56], v[4], v_bit, rnding);
        u[5] = half_btf_0_m_neon_r(cospi[40], v[6], v_bit, rnding);
        u[6] = half_btf_0_neon_r(cospi[24], v[6], v_bit, rnding);
        u[7] = half_btf_0_neon_r(cospi[8], v[4], v_bit, rnding);

        i = 8;
        while i < 16 {
            (u[((i + 0)) as usize], u[((i + 1)) as usize]) = addsub_neon(v[(i + 0) as usize], v[(i + 1) as usize], clamp_lo, clamp_hi);
            (u[((i + 3)) as usize], u[((i + 2)) as usize]) = addsub_neon(v[(i + 3) as usize], v[(i + 2) as usize], clamp_lo, clamp_hi);
            i += 4;
        }

        i = 16;
        while i < 32 {
            u[(i + 0) as usize] = v[(i + 0) as usize];
            u[(i + 3) as usize] = v[(i + 3) as usize];
            i += 4;
        }

        u[17] = half_btf_neon_mode10_r(cospi[8], v[17], cospi[56], v[30], v_bit, rnding);
        u[18] = half_btf_neon_mode11_r(cospi[56], v[18], cospi[8], v[29], v_bit, rnding);
        u[21] = half_btf_neon_mode10_r(cospi[40], v[21], cospi[24], v[26], v_bit, rnding);
        u[22] = half_btf_neon_mode11_r(cospi[24], v[22], cospi[40], v[25], v_bit, rnding);
        u[25] = half_btf_neon_mode10_r(cospi[40], v[22], cospi[24], v[25], v_bit, rnding);
        u[26] = half_btf_neon_r(cospi[24], v[21], cospi[40], v[26], v_bit, rnding);
        u[29] = half_btf_neon_mode10_r(cospi[8], v[18], cospi[56], v[29], v_bit, rnding);
        u[30] = half_btf_neon_r(cospi[56], v[17], cospi[8], v[30], v_bit, rnding);

        i = 32;
        while i < 64 {
            (u[((i + 0)) as usize], u[((i + 3)) as usize]) = addsub_neon(v[(i + 0) as usize], v[(i + 3) as usize], clamp_lo, clamp_hi);
            (u[((i + 1)) as usize], u[((i + 2)) as usize]) = addsub_neon(v[(i + 1) as usize], v[(i + 2) as usize], clamp_lo, clamp_hi);

            (u[((i + 7)) as usize], u[((i + 4)) as usize]) = addsub_neon(v[(i + 7) as usize], v[(i + 4) as usize], clamp_lo, clamp_hi);
            (u[((i + 6)) as usize], u[((i + 5)) as usize]) = addsub_neon(v[(i + 6) as usize], v[(i + 5) as usize], clamp_lo, clamp_hi);
            i += 8;
        }

        // stage 6
        v[0] =
            half_btf_0_neon_r(cospi[32], u[0], v_bit, rnding);
        v[1] =
            half_btf_0_neon_r(cospi[32], u[0], v_bit, rnding);
        v[2] = half_btf_0_neon_r(cospi[48], u[2], v_bit, rnding);
        v[3] = half_btf_0_neon_r(cospi[16], u[2], v_bit, rnding);

        (v[4], v[5]) = addsub_neon(u[4], u[5], clamp_lo, clamp_hi);
        (v[7], v[6]) = addsub_neon(u[7], u[6], clamp_lo, clamp_hi);

        i = 8;
        while i < 16 {
            v[(i + 0) as usize] = u[(i + 0) as usize];
            v[(i + 3) as usize] = u[(i + 3) as usize];
            i += 4;
        }

        v[9] = half_btf_neon_mode10_r(cospi[16], u[9], cospi[48], u[14], v_bit, rnding);
        v[10] = half_btf_neon_mode11_r(cospi[48], u[10], cospi[16], u[13], v_bit, rnding);
        v[13] = half_btf_neon_mode10_r(cospi[16], u[10], cospi[48], u[13], v_bit, rnding);
        v[14] = half_btf_neon_r(cospi[48], u[9], cospi[16], u[14], v_bit, rnding);

        i = 16;
        while i < 32 {
            (v[((i + 0)) as usize], v[((i + 3)) as usize]) = addsub_neon(u[(i + 0) as usize], u[(i + 3) as usize], clamp_lo, clamp_hi);
            (v[((i + 1)) as usize], v[((i + 2)) as usize]) = addsub_neon(u[(i + 1) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);

            (v[((i + 7)) as usize], v[((i + 4)) as usize]) = addsub_neon(u[(i + 7) as usize], u[(i + 4) as usize], clamp_lo, clamp_hi);
            (v[((i + 6)) as usize], v[((i + 5)) as usize]) = addsub_neon(u[(i + 6) as usize], u[(i + 5) as usize], clamp_lo, clamp_hi);
            i += 8;
        }

        i = 32;
        while i < 64 {
            v[(i + 0) as usize] = u[(i + 0) as usize];
            v[(i + 1) as usize] = u[(i + 1) as usize];
            v[(i + 6) as usize] = u[(i + 6) as usize];
            v[(i + 7) as usize] = u[(i + 7) as usize];
            i += 8;
        }

        v[34] = half_btf_neon_mode10_r(cospi[8], u[34], cospi[56], u[61], v_bit, rnding);
        v[35] = half_btf_neon_mode10_r(cospi[8], u[35], cospi[56], u[60], v_bit, rnding);
        v[36] = half_btf_neon_mode11_r(cospi[56], u[36], cospi[8], u[59], v_bit, rnding);
        v[37] = half_btf_neon_mode11_r(cospi[56], u[37], cospi[8], u[58], v_bit, rnding);
        v[42] = half_btf_neon_mode10_r(cospi[40], u[42], cospi[24], u[53], v_bit, rnding);
        v[43] = half_btf_neon_mode10_r(cospi[40], u[43], cospi[24], u[52], v_bit, rnding);
        v[44] = half_btf_neon_mode11_r(cospi[24], u[44], cospi[40], u[51], v_bit, rnding);
        v[45] = half_btf_neon_mode11_r(cospi[24], u[45], cospi[40], u[50], v_bit, rnding);
        v[50] = half_btf_neon_mode10_r(cospi[40], u[45], cospi[24], u[50], v_bit, rnding);
        v[51] = half_btf_neon_mode10_r(cospi[40], u[44], cospi[24], u[51], v_bit, rnding);
        v[52] = half_btf_neon_r(cospi[24], u[43], cospi[40], u[52], v_bit, rnding);
        v[53] = half_btf_neon_r(cospi[24], u[42], cospi[40], u[53], v_bit, rnding);
        v[58] = half_btf_neon_mode10_r(cospi[8], u[37], cospi[56], u[58], v_bit, rnding);
        v[59] = half_btf_neon_mode10_r(cospi[8], u[36], cospi[56], u[59], v_bit, rnding);
        v[60] = half_btf_neon_r(cospi[56], u[35], cospi[8], u[60], v_bit, rnding);
        v[61] = half_btf_neon_r(cospi[56], u[34], cospi[8], u[61], v_bit, rnding);

        // stage 7
        (u[0], u[3]) = addsub_neon(v[0], v[3], clamp_lo, clamp_hi);
        (u[1], u[2]) = addsub_neon(v[1], v[2], clamp_lo, clamp_hi);

        u[4] = v[4];
        u[7] = v[7];
        u[5] = half_btf_neon_mode10_r(cospi[32], v[5], cospi[32], v[6], v_bit, rnding);
        u[6] = half_btf_neon_r(cospi[32], v[5], cospi[32], v[6], v_bit, rnding);

        (u[8], u[11]) = addsub_neon(v[8], v[11], clamp_lo, clamp_hi);
        (u[9], u[10]) = addsub_neon(v[9], v[10], clamp_lo, clamp_hi);
        (u[15], u[12]) = addsub_neon(v[15], v[12], clamp_lo, clamp_hi);
        (u[14], u[13]) = addsub_neon(v[14], v[13], clamp_lo, clamp_hi);

        i = 16;
        while i < 32 {
            u[(i + 0) as usize] = v[(i + 0) as usize];
            u[(i + 1) as usize] = v[(i + 1) as usize];
            u[(i + 6) as usize] = v[(i + 6) as usize];
            u[(i + 7) as usize] = v[(i + 7) as usize];
            i += 8;
        }

        u[18] = half_btf_neon_mode10_r(cospi[16], v[18], cospi[48], v[29], v_bit, rnding);
        u[19] = half_btf_neon_mode10_r(cospi[16], v[19], cospi[48], v[28], v_bit, rnding);
        u[20] = half_btf_neon_mode11_r(cospi[48], v[20], cospi[16], v[27], v_bit, rnding);
        u[21] = half_btf_neon_mode11_r(cospi[48], v[21], cospi[16], v[26], v_bit, rnding);
        u[26] = half_btf_neon_mode10_r(cospi[16], v[21], cospi[48], v[26], v_bit, rnding);
        u[27] = half_btf_neon_mode10_r(cospi[16], v[20], cospi[48], v[27], v_bit, rnding);
        u[28] = half_btf_neon_r(cospi[48], v[19], cospi[16], v[28], v_bit, rnding);
        u[29] = half_btf_neon_r(cospi[48], v[18], cospi[16], v[29], v_bit, rnding);

        i = 32;
        while i < 64 {
            j = i;
            while j < i + 4 {
                (u[(j) as usize], u[((j ^ 7)) as usize]) = addsub_neon(v[j as usize], v[(j ^ 7) as usize], clamp_lo, clamp_hi);
                (u[((j ^ 15)) as usize], u[((j ^ 8)) as usize]) = addsub_neon(v[(j ^ 15) as usize], v[(j ^ 8) as usize], clamp_lo, clamp_hi);
                j += 1;
            }
            i += 16;
        }

        // stage 8
        i = 0;
        while i < 4 {
            (v[(i) as usize], v[((7 - i)) as usize]) = addsub_neon(u[i as usize], u[(7 - i) as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        v[8] = u[8];
        v[9] = u[9];
        v[14] = u[14];
        v[15] = u[15];

        v[10] = half_btf_neon_mode10_r(cospi[32], u[10], cospi[32], u[13], v_bit, rnding);
        v[11] = half_btf_neon_mode10_r(cospi[32], u[11], cospi[32], u[12], v_bit, rnding);
        v[12] = half_btf_neon_r(cospi[32], u[11], cospi[32], u[12], v_bit, rnding);
        v[13] = half_btf_neon_r(cospi[32], u[10], cospi[32], u[13], v_bit, rnding);

        i = 16;
        while i < 20 {
            (v[(i) as usize], v[((i ^ 7)) as usize]) = addsub_neon(u[i as usize], u[(i ^ 7) as usize], clamp_lo, clamp_hi);
            (v[((i ^ 15)) as usize], v[((i ^ 8)) as usize]) = addsub_neon(u[(i ^ 15) as usize], u[(i ^ 8) as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        i = 32;
        while i < 36 {
            v[i as usize] = u[i as usize];
            v[(i + 12) as usize] = u[(i + 12) as usize];
            v[(i + 16) as usize] = u[(i + 16) as usize];
            v[(i + 28) as usize] = u[(i + 28) as usize];
            i += 1;
        }

        v[36] = half_btf_neon_mode10_r(cospi[16], u[36], cospi[48], u[59], v_bit, rnding);
        v[37] = half_btf_neon_mode10_r(cospi[16], u[37], cospi[48], u[58], v_bit, rnding);
        v[38] = half_btf_neon_mode10_r(cospi[16], u[38], cospi[48], u[57], v_bit, rnding);
        v[39] = half_btf_neon_mode10_r(cospi[16], u[39], cospi[48], u[56], v_bit, rnding);
        v[40] = half_btf_neon_mode11_r(cospi[48], u[40], cospi[16], u[55], v_bit, rnding);
        v[41] = half_btf_neon_mode11_r(cospi[48], u[41], cospi[16], u[54], v_bit, rnding);
        v[42] = half_btf_neon_mode11_r(cospi[48], u[42], cospi[16], u[53], v_bit, rnding);
        v[43] = half_btf_neon_mode11_r(cospi[48], u[43], cospi[16], u[52], v_bit, rnding);
        v[52] = half_btf_neon_mode10_r(cospi[16], u[43], cospi[48], u[52], v_bit, rnding);
        v[53] = half_btf_neon_mode10_r(cospi[16], u[42], cospi[48], u[53], v_bit, rnding);
        v[54] = half_btf_neon_mode10_r(cospi[16], u[41], cospi[48], u[54], v_bit, rnding);
        v[55] = half_btf_neon_mode10_r(cospi[16], u[40], cospi[48], u[55], v_bit, rnding);
        v[56] = half_btf_neon_r(cospi[48], u[39], cospi[16], u[56], v_bit, rnding);
        v[57] = half_btf_neon_r(cospi[48], u[38], cospi[16], u[57], v_bit, rnding);
        v[58] = half_btf_neon_r(cospi[48], u[37], cospi[16], u[58], v_bit, rnding);
        v[59] = half_btf_neon_r(cospi[48], u[36], cospi[16], u[59], v_bit, rnding);

        // stage 9
        i = 0;
        while i < 8 {
            (u[(i) as usize], u[((15 - i)) as usize]) = addsub_neon(v[i as usize], v[(15 - i) as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        i = 16;
        while i < 20 {
            u[i as usize] = v[i as usize];
            u[(i + 12) as usize] = v[(i + 12) as usize];
            i += 1;
        }

        u[20] = half_btf_neon_mode10_r(cospi[32], v[20], cospi[32], v[27], v_bit, rnding);
        u[21] = half_btf_neon_mode10_r(cospi[32], v[21], cospi[32], v[26], v_bit, rnding);
        u[22] = half_btf_neon_mode10_r(cospi[32], v[22], cospi[32], v[25], v_bit, rnding);
        u[23] = half_btf_neon_mode10_r(cospi[32], v[23], cospi[32], v[24], v_bit, rnding);
        u[24] = half_btf_neon_r(cospi[32], v[23], cospi[32], v[24], v_bit, rnding);
        u[25] = half_btf_neon_r(cospi[32], v[22], cospi[32], v[25], v_bit, rnding);
        u[26] = half_btf_neon_r(cospi[32], v[21], cospi[32], v[26], v_bit, rnding);
        u[27] = half_btf_neon_r(cospi[32], v[20], cospi[32], v[27], v_bit, rnding);

        i = 32;
        while i < 40 {
            (u[(i) as usize], u[((i ^ 15)) as usize]) = addsub_neon(v[i as usize], v[(i ^ 15) as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        i = 48;
        while i < 56 {
            (u[((i ^ 15)) as usize], u[(i) as usize]) = addsub_neon(v[(i ^ 15) as usize], v[i as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        // stage 10
        i = 0;
        while i < 16 {
            (v[(i) as usize], v[((31 - i)) as usize]) = addsub_neon(u[i as usize], u[(31 - i) as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        i = 32;
        while i < 40 {
            v[i as usize] = u[i as usize];
            i += 1;
        }

        v[40] = half_btf_neon_mode10_r(cospi[32], u[40], cospi[32], u[55], v_bit, rnding);
        v[41] = half_btf_neon_mode10_r(cospi[32], u[41], cospi[32], u[54], v_bit, rnding);
        v[42] = half_btf_neon_mode10_r(cospi[32], u[42], cospi[32], u[53], v_bit, rnding);
        v[43] = half_btf_neon_mode10_r(cospi[32], u[43], cospi[32], u[52], v_bit, rnding);
        v[44] = half_btf_neon_mode10_r(cospi[32], u[44], cospi[32], u[51], v_bit, rnding);
        v[45] = half_btf_neon_mode10_r(cospi[32], u[45], cospi[32], u[50], v_bit, rnding);
        v[46] = half_btf_neon_mode10_r(cospi[32], u[46], cospi[32], u[49], v_bit, rnding);
        v[47] = half_btf_neon_mode10_r(cospi[32], u[47], cospi[32], u[48], v_bit, rnding);
        v[48] = half_btf_neon_r(cospi[32], u[47], cospi[32], u[48], v_bit, rnding);
        v[49] = half_btf_neon_r(cospi[32], u[46], cospi[32], u[49], v_bit, rnding);
        v[50] = half_btf_neon_r(cospi[32], u[45], cospi[32], u[50], v_bit, rnding);
        v[51] = half_btf_neon_r(cospi[32], u[44], cospi[32], u[51], v_bit, rnding);
        v[52] = half_btf_neon_r(cospi[32], u[43], cospi[32], u[52], v_bit, rnding);
        v[53] = half_btf_neon_r(cospi[32], u[42], cospi[32], u[53], v_bit, rnding);
        v[54] = half_btf_neon_r(cospi[32], u[41], cospi[32], u[54], v_bit, rnding);
        v[55] = half_btf_neon_r(cospi[32], u[40], cospi[32], u[55], v_bit, rnding);

        i = 56;
        while i < 64 {
            v[i as usize] = u[i as usize];
            i += 1;
        }

        // stage 11
        i = 0;
        while i < 32 {
            (buf[(i) as usize], buf[(63 - i) as usize]) = addsub_neon(v[i as usize], v[(63 - i) as usize], clamp_lo, clamp_hi);
            i += 1;
        }

        if !(do_cols != 0) {
            let log_range_out: i32 = get_log_range_out(bd);
            let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
            let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
            round_shift_buf_32(buf, out_shift);
            highbd_clamp_s32_neon(buf, clamp_lo_out, clamp_hi_out);
        }
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32x32_low1_neon(buf: &mut [int32x4_t; 32], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let mut clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut bf1: int32x4_t = vdupq_n_s32(0);
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    // stage 0-1
    bf1 = buf[0];

    // stage 2-5
    bf1 = half_btf_0_neon_r(cospi[32], bf1, v_bit, rnding);

    // stage 6-9
    if do_cols != 0 {
        bf1 = vmaxq_s32(bf1, clamp_lo);
        bf1 = vminq_s32(bf1, clamp_hi);
    } else {
        let log_range_out: i32 = get_log_range_out(bd);
        clamp_lo = vdupq_n_s32(-(1 << (log_range_out - 1)));
        clamp_hi = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        if out_shift != 0 {
            bf1 = vrshlq_s32(bf1, vdupq_n_s32(-out_shift));
        }
    }

    bf1 = vmaxq_s32(bf1, clamp_lo);
    bf1 = vminq_s32(bf1, clamp_hi);

    for i in 0..32 {
        buf[(i) as usize] = bf1;
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32x32_low8_neon(buf: &mut [int32x4_t; 32], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut bf1: [int32x4_t; 32] = [vdupq_n_s32(0); 32];
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    // stage 0-1
    bf1[0] = buf[0];
    bf1[4] = buf[4];
    bf1[8] = buf[2];
    bf1[12] = buf[6];
    bf1[16] = buf[1];
    bf1[20] = buf[5];
    bf1[24] = buf[3];
    bf1[28] = buf[7];

    // stage 2
    bf1[31] = half_btf_0_neon_r(cospi[2], bf1[16], v_bit, rnding);
    bf1[16] = half_btf_0_neon_r(cospi[62], bf1[16], v_bit, rnding);
    bf1[19] = half_btf_0_m_neon_r(cospi[50], bf1[28], v_bit, rnding);
    bf1[28] = half_btf_0_neon_r(cospi[14], bf1[28], v_bit, rnding);
    bf1[27] = half_btf_0_neon_r(cospi[10], bf1[20], v_bit, rnding);
    bf1[20] = half_btf_0_neon_r(cospi[54], bf1[20], v_bit, rnding);
    bf1[23] = half_btf_0_m_neon_r(cospi[58], bf1[24], v_bit, rnding);
    bf1[24] = half_btf_0_neon_r(cospi[6], bf1[24], v_bit, rnding);

    // stage 3
    bf1[15] = half_btf_0_neon_r(cospi[4], bf1[8], v_bit, rnding);
    bf1[8] = half_btf_0_neon_r(cospi[60], bf1[8], v_bit, rnding);

    bf1[11] = half_btf_0_m_neon_r(cospi[52], bf1[12], v_bit, rnding);
    bf1[12] = half_btf_0_neon_r(cospi[12], bf1[12], v_bit, rnding);
    bf1[17] = bf1[16];
    bf1[18] = bf1[19];
    bf1[21] = bf1[20];
    bf1[22] = bf1[23];
    bf1[25] = bf1[24];
    bf1[26] = bf1[27];
    bf1[29] = bf1[28];
    bf1[30] = bf1[31];

    // stage 4 :
    bf1[7] = half_btf_0_neon_r(cospi[8], bf1[4], v_bit, rnding);
    bf1[4] = half_btf_0_neon_r(cospi[56], bf1[4], v_bit, rnding);

    bf1[9] = bf1[8];
    bf1[10] = bf1[11];
    bf1[13] = bf1[12];
    bf1[14] = bf1[15];

    idct32_stage4_neon(&mut bf1, cospi, v_bit, rnding);

    // stage 5
    bf1[0] =
        half_btf_0_neon_r(cospi[32], bf1[0], v_bit, rnding);
    bf1[1] = bf1[0];
    bf1[5] = bf1[4];
    bf1[6] = bf1[7];

    idct32_stage5_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);

    // stage 6
    bf1[3] = bf1[0];
    bf1[2] = bf1[1];

    idct32_stage6_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);

    // stage 7
    idct32_stage7_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);

    // stage 8
    idct32_stage8_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);

    // stage 9
    idct32_stage9_neon(&bf1, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32x32_low16_neon(buf: &mut [int32x4_t; 32], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut bf1: [int32x4_t; 32] = [vdupq_n_s32(0); 32];
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));

    // stage 0-1
    bf1[0] = buf[0];
    bf1[2] = buf[8];
    bf1[4] = buf[4];
    bf1[6] = buf[12];
    bf1[8] = buf[2];
    bf1[10] = buf[10];
    bf1[12] = buf[6];
    bf1[14] = buf[14];
    bf1[16] = buf[1];
    bf1[18] = buf[9];
    bf1[20] = buf[5];
    bf1[22] = buf[13];
    bf1[24] = buf[3];
    bf1[26] = buf[11];
    bf1[28] = buf[7];
    bf1[30] = buf[15];

    // stage 2
    bf1[31] = half_btf_0_neon_r(cospi[2], bf1[16], v_bit, rnding);
    bf1[16] = half_btf_0_neon_r(cospi[62], bf1[16], v_bit, rnding);
    bf1[17] = half_btf_0_m_neon_r(cospi[34], bf1[30], v_bit, rnding);
    bf1[30] = half_btf_0_neon_r(cospi[30], bf1[30], v_bit, rnding);
    bf1[29] = half_btf_0_neon_r(cospi[18], bf1[18], v_bit, rnding);
    bf1[18] = half_btf_0_neon_r(cospi[46], bf1[18], v_bit, rnding);
    bf1[19] = half_btf_0_m_neon_r(cospi[50], bf1[28], v_bit, rnding);
    bf1[28] = half_btf_0_neon_r(cospi[14], bf1[28], v_bit, rnding);
    bf1[27] = half_btf_0_neon_r(cospi[10], bf1[20], v_bit, rnding);
    bf1[20] = half_btf_0_neon_r(cospi[54], bf1[20], v_bit, rnding);
    bf1[21] = half_btf_0_m_neon_r(cospi[42], bf1[26], v_bit, rnding);
    bf1[26] = half_btf_0_neon_r(cospi[22], bf1[26], v_bit, rnding);
    bf1[25] = half_btf_0_neon_r(cospi[26], bf1[22], v_bit, rnding);
    bf1[22] = half_btf_0_neon_r(cospi[38], bf1[22], v_bit, rnding);
    bf1[23] = half_btf_0_m_neon_r(cospi[58], bf1[24], v_bit, rnding);
    bf1[24] = half_btf_0_neon_r(cospi[6], bf1[24], v_bit, rnding);

    // stage 3
    bf1[15] = half_btf_0_neon_r(cospi[4], bf1[8], v_bit, rnding);
    bf1[8] = half_btf_0_neon_r(cospi[60], bf1[8], v_bit, rnding);
    bf1[9] = half_btf_0_m_neon_r(cospi[36], bf1[14], v_bit, rnding);
    bf1[14] = half_btf_0_neon_r(cospi[28], bf1[14], v_bit, rnding);
    bf1[13] = half_btf_0_neon_r(cospi[20], bf1[10], v_bit, rnding);
    bf1[10] = half_btf_0_neon_r(cospi[44], bf1[10], v_bit, rnding);
    bf1[11] = half_btf_0_m_neon_r(cospi[52], bf1[12], v_bit, rnding);
    bf1[12] = half_btf_0_neon_r(cospi[12], bf1[12], v_bit, rnding);

    (bf1[16], bf1[17]) = addsub_neon(bf1[16], bf1[17], clamp_lo, clamp_hi);
    (bf1[19], bf1[18]) = addsub_neon(bf1[19], bf1[18], clamp_lo, clamp_hi);
    (bf1[20], bf1[21]) = addsub_neon(bf1[20], bf1[21], clamp_lo, clamp_hi);
    (bf1[23], bf1[22]) = addsub_neon(bf1[23], bf1[22], clamp_lo, clamp_hi);
    (bf1[24], bf1[25]) = addsub_neon(bf1[24], bf1[25], clamp_lo, clamp_hi);
    (bf1[27], bf1[26]) = addsub_neon(bf1[27], bf1[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[29]) = addsub_neon(bf1[28], bf1[29], clamp_lo, clamp_hi);
    (bf1[31], bf1[30]) = addsub_neon(bf1[31], bf1[30], clamp_lo, clamp_hi);
    // stage 4
    bf1[7] = half_btf_0_neon_r(cospi[8], bf1[4], v_bit, rnding);
    bf1[4] = half_btf_0_neon_r(cospi[56], bf1[4], v_bit, rnding);
    bf1[5] = half_btf_0_m_neon_r(cospi[40], bf1[6], v_bit, rnding);
    bf1[6] = half_btf_0_neon_r(cospi[24], bf1[6], v_bit, rnding);

    (bf1[8], bf1[9]) = addsub_neon(bf1[8], bf1[9], clamp_lo, clamp_hi);
    (bf1[11], bf1[10]) = addsub_neon(bf1[11], bf1[10], clamp_lo, clamp_hi);
    (bf1[12], bf1[13]) = addsub_neon(bf1[12], bf1[13], clamp_lo, clamp_hi);
    (bf1[15], bf1[14]) = addsub_neon(bf1[15], bf1[14], clamp_lo, clamp_hi);

    idct32_stage4_neon(&mut bf1, cospi, v_bit, rnding);

    // stage 5
    bf1[0] =
        half_btf_0_neon_r(cospi[32], bf1[0], v_bit, rnding);
    bf1[1] = bf1[0];
    bf1[3] = half_btf_0_neon_r(cospi[16], bf1[2], v_bit, rnding);
    bf1[2] = half_btf_0_neon_r(cospi[48], bf1[2], v_bit, rnding);

    (bf1[4], bf1[5]) = addsub_neon(bf1[4], bf1[5], clamp_lo, clamp_hi);
    (bf1[7], bf1[6]) = addsub_neon(bf1[7], bf1[6], clamp_lo, clamp_hi);

    idct32_stage5_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);

    // stage 6
    (bf1[0], bf1[3]) = addsub_neon(bf1[0], bf1[3], clamp_lo, clamp_hi);
    (bf1[1], bf1[2]) = addsub_neon(bf1[1], bf1[2], clamp_lo, clamp_hi);

    idct32_stage6_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);

    // stage 7
    idct32_stage7_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);

    // stage 8
    idct32_stage8_neon(&mut bf1, cospi, clamp_lo, clamp_hi, v_bit, rnding);
    // stage 9
    idct32_stage9_neon(&bf1, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct32x32_neon(buf: &mut [int32x4_t; 32], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let log_range: i32 = get_log_range(bd, do_cols);
    let clamp_lo: int32x4_t = vdupq_n_s32(-(1 << (log_range - 1)));
    let clamp_hi: int32x4_t = vdupq_n_s32((1 << (log_range - 1)) - 1);
    let mut bf1: [int32x4_t; 32] = [vdupq_n_s32(0); 32];
    let mut bf0: [int32x4_t; 32] = [vdupq_n_s32(0); 32];
    let v_bit: int32x4_t = vdupq_n_s32(-bit);
    let rnding: int32x4_t = vdupq_n_s32(1 << (bit - 1));
    // stage 0
    // stage 1
    bf1[0] = buf[0];
    bf1[1] = buf[16];
    bf1[2] = buf[8];
    bf1[3] = buf[24];
    bf1[4] = buf[4];
    bf1[5] = buf[20];
    bf1[6] = buf[12];
    bf1[7] = buf[28];
    bf1[8] = buf[2];
    bf1[9] = buf[18];
    bf1[10] = buf[10];
    bf1[11] = buf[26];
    bf1[12] = buf[6];
    bf1[13] = buf[22];
    bf1[14] = buf[14];
    bf1[15] = buf[30];
    bf1[16] = buf[1];
    bf1[17] = buf[17];
    bf1[18] = buf[9];
    bf1[19] = buf[25];
    bf1[20] = buf[5];
    bf1[21] = buf[21];
    bf1[22] = buf[13];
    bf1[23] = buf[29];
    bf1[24] = buf[3];
    bf1[25] = buf[19];
    bf1[26] = buf[11];
    bf1[27] = buf[27];
    bf1[28] = buf[7];
    bf1[29] = buf[23];
    bf1[30] = buf[15];
    bf1[31] = buf[31];

    // stage 2
    for i in 0..16 {
        bf0[i as usize] = bf1[i as usize];
    }

    bf0[16] = half_btf_neon_mode01_r(cospi[62], bf1[16], cospi[2], bf1[31], v_bit, rnding);
    bf0[17] = half_btf_neon_mode01_r(cospi[30], bf1[17], cospi[34], bf1[30], v_bit, rnding);
    bf0[18] = half_btf_neon_mode01_r(cospi[46], bf1[18], cospi[18], bf1[29], v_bit, rnding);
    bf0[19] = half_btf_neon_mode01_r(cospi[14], bf1[19], cospi[50], bf1[28], v_bit, rnding);
    bf0[20] = half_btf_neon_mode01_r(cospi[54], bf1[20], cospi[10], bf1[27], v_bit, rnding);
    bf0[21] = half_btf_neon_mode01_r(cospi[22], bf1[21], cospi[42], bf1[26], v_bit, rnding);
    bf0[22] = half_btf_neon_mode01_r(cospi[38], bf1[22], cospi[26], bf1[25], v_bit, rnding);
    bf0[23] = half_btf_neon_mode01_r(cospi[6], bf1[23], cospi[58], bf1[24], v_bit, rnding);
    bf0[24] = half_btf_neon_r(cospi[58], bf1[23], cospi[6], bf1[24], v_bit, rnding);
    bf0[25] = half_btf_neon_r(cospi[26], bf1[22], cospi[38], bf1[25], v_bit, rnding);
    bf0[26] = half_btf_neon_r(cospi[42], bf1[21], cospi[22], bf1[26], v_bit, rnding);
    bf0[27] = half_btf_neon_r(cospi[10], bf1[20], cospi[54], bf1[27], v_bit, rnding);
    bf0[28] = half_btf_neon_r(cospi[50], bf1[19], cospi[14], bf1[28], v_bit, rnding);
    bf0[29] = half_btf_neon_r(cospi[18], bf1[18], cospi[46], bf1[29], v_bit, rnding);
    bf0[30] = half_btf_neon_r(cospi[34], bf1[17], cospi[30], bf1[30], v_bit, rnding);
    bf0[31] = half_btf_neon_r(cospi[2], bf1[16], cospi[62], bf1[31], v_bit, rnding);

    // stage 3
    for i in 0usize..8 {
        bf1[i as usize] = bf0[i as usize];
    }

    bf1[8] = half_btf_neon_mode01_r(cospi[60], bf0[8], cospi[4], bf0[15], v_bit, rnding);
    bf1[9] = half_btf_neon_mode01_r(cospi[28], bf0[9], cospi[36], bf0[14], v_bit, rnding);
    bf1[10] = half_btf_neon_mode01_r(cospi[44], bf0[10], cospi[20], bf0[13], v_bit, rnding);
    bf1[11] = half_btf_neon_mode01_r(cospi[12], bf0[11], cospi[52], bf0[12], v_bit, rnding);
    bf1[12] = half_btf_neon_r(cospi[52], bf0[11], cospi[12], bf0[12], v_bit, rnding);
    bf1[13] = half_btf_neon_r(cospi[20], bf0[10], cospi[44], bf0[13], v_bit, rnding);
    bf1[14] = half_btf_neon_r(cospi[36], bf0[9], cospi[28], bf0[14], v_bit, rnding);
    bf1[15] = half_btf_neon_r(cospi[4], bf0[8], cospi[60], bf0[15], v_bit, rnding);

    (bf1[16], bf1[17]) = addsub_neon(bf0[16], bf0[17], clamp_lo, clamp_hi);
    (bf1[19], bf1[18]) = addsub_neon(bf0[19], bf0[18], clamp_lo, clamp_hi);
    (bf1[20], bf1[21]) = addsub_neon(bf0[20], bf0[21], clamp_lo, clamp_hi);
    (bf1[23], bf1[22]) = addsub_neon(bf0[23], bf0[22], clamp_lo, clamp_hi);
    (bf1[24], bf1[25]) = addsub_neon(bf0[24], bf0[25], clamp_lo, clamp_hi);
    (bf1[27], bf1[26]) = addsub_neon(bf0[27], bf0[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[29]) = addsub_neon(bf0[28], bf0[29], clamp_lo, clamp_hi);
    (bf1[31], bf1[30]) = addsub_neon(bf0[31], bf0[30], clamp_lo, clamp_hi);

    // stage 4
    bf0[0] = bf1[0];
    bf0[1] = bf1[1];
    bf0[2] = bf1[2];
    bf0[3] = bf1[3];
    bf0[4] = half_btf_neon_mode01_r(cospi[56], bf1[4], cospi[8], bf1[7], v_bit, rnding);
    bf0[5] = half_btf_neon_mode01_r(cospi[24], bf1[5], cospi[40], bf1[6], v_bit, rnding);
    bf0[6] = half_btf_neon_r(cospi[40], bf1[5], cospi[24], bf1[6], v_bit, rnding);
    bf0[7] = half_btf_neon_r(cospi[8], bf1[4], cospi[56], bf1[7], v_bit, rnding);

    (bf0[8], bf0[9]) = addsub_neon(bf1[8], bf1[9], clamp_lo, clamp_hi);
    (bf0[11], bf0[10]) = addsub_neon(bf1[11], bf1[10], clamp_lo, clamp_hi);
    (bf0[12], bf0[13]) = addsub_neon(bf1[12], bf1[13], clamp_lo, clamp_hi);
    (bf0[15], bf0[14]) = addsub_neon(bf1[15], bf1[14], clamp_lo, clamp_hi);

    bf0[16] = bf1[16];
    bf0[17] = half_btf_neon_mode10_r(cospi[8], bf1[17], cospi[56], bf1[30], v_bit, rnding);
    bf0[18] = half_btf_neon_mode11_r(cospi[56], bf1[18], cospi[8], bf1[29], v_bit, rnding);
    bf0[19] = bf1[19];
    bf0[20] = bf1[20];
    bf0[21] = half_btf_neon_mode10_r(cospi[40], bf1[21], cospi[24], bf1[26], v_bit, rnding);
    bf0[22] = half_btf_neon_mode11_r(cospi[24], bf1[22], cospi[40], bf1[25], v_bit, rnding);
    bf0[23] = bf1[23];
    bf0[24] = bf1[24];
    bf0[25] = half_btf_neon_mode10_r(cospi[40], bf1[22], cospi[24], bf1[25], v_bit, rnding);
    bf0[26] = half_btf_neon_r(cospi[24], bf1[21], cospi[40], bf1[26], v_bit, rnding);
    bf0[27] = bf1[27];
    bf0[28] = bf1[28];
    bf0[29] = half_btf_neon_mode10_r(cospi[8], bf1[18], cospi[56], bf1[29], v_bit, rnding);
    bf0[30] = half_btf_neon_r(cospi[56], bf1[17], cospi[8], bf1[30], v_bit, rnding);
    bf0[31] = bf1[31];

    // stage 5
    bf1[0] = half_btf_neon_r(cospi[32], bf0[0], cospi[32], bf0[1], v_bit, rnding);
    bf1[1] = half_btf_neon_mode01_r(cospi[32], bf0[0], cospi[32], bf0[1], v_bit, rnding);
    bf1[2] = half_btf_neon_mode01_r(cospi[48], bf0[2], cospi[16], bf0[3], v_bit, rnding);
    bf1[3] = half_btf_neon_r(cospi[16], bf0[2], cospi[48], bf0[3], v_bit, rnding);
    (bf1[4], bf1[5]) = addsub_neon(bf0[4], bf0[5], clamp_lo, clamp_hi);
    (bf1[7], bf1[6]) = addsub_neon(bf0[7], bf0[6], clamp_lo, clamp_hi);
    bf1[8] = bf0[8];
    bf1[9] = half_btf_neon_mode10_r(cospi[16], bf0[9], cospi[48], bf0[14], v_bit, rnding);
    bf1[10] = half_btf_neon_mode11_r(cospi[48], bf0[10], cospi[16], bf0[13], v_bit, rnding);
    bf1[11] = bf0[11];
    bf1[12] = bf0[12];
    bf1[13] = half_btf_neon_mode10_r(cospi[16], bf0[10], cospi[48], bf0[13], v_bit, rnding);
    bf1[14] = half_btf_neon_r(cospi[48], bf0[9], cospi[16], bf0[14], v_bit, rnding);
    bf1[15] = bf0[15];
    (bf1[16], bf1[19]) = addsub_neon(bf0[16], bf0[19], clamp_lo, clamp_hi);
    (bf1[17], bf1[18]) = addsub_neon(bf0[17], bf0[18], clamp_lo, clamp_hi);
    (bf1[23], bf1[20]) = addsub_neon(bf0[23], bf0[20], clamp_lo, clamp_hi);
    (bf1[22], bf1[21]) = addsub_neon(bf0[22], bf0[21], clamp_lo, clamp_hi);
    (bf1[24], bf1[27]) = addsub_neon(bf0[24], bf0[27], clamp_lo, clamp_hi);
    (bf1[25], bf1[26]) = addsub_neon(bf0[25], bf0[26], clamp_lo, clamp_hi);
    (bf1[31], bf1[28]) = addsub_neon(bf0[31], bf0[28], clamp_lo, clamp_hi);
    (bf1[30], bf1[29]) = addsub_neon(bf0[30], bf0[29], clamp_lo, clamp_hi);

    // stage 6
    (bf0[0], bf0[3]) = addsub_neon(bf1[0], bf1[3], clamp_lo, clamp_hi);
    (bf0[1], bf0[2]) = addsub_neon(bf1[1], bf1[2], clamp_lo, clamp_hi);
    bf0[4] = bf1[4];
    bf0[5] = half_btf_neon_mode10_r(cospi[32], bf1[5], cospi[32], bf1[6], v_bit, rnding);
    bf0[6] = half_btf_neon_r(cospi[32], bf1[5], cospi[32], bf1[6], v_bit, rnding);
    bf0[7] = bf1[7];
    (bf0[8], bf0[11]) = addsub_neon(bf1[8], bf1[11], clamp_lo, clamp_hi);
    (bf0[9], bf0[10]) = addsub_neon(bf1[9], bf1[10], clamp_lo, clamp_hi);
    (bf0[15], bf0[12]) = addsub_neon(bf1[15], bf1[12], clamp_lo, clamp_hi);
    (bf0[14], bf0[13]) = addsub_neon(bf1[14], bf1[13], clamp_lo, clamp_hi);
    bf0[16] = bf1[16];
    bf0[17] = bf1[17];
    bf0[18] = half_btf_neon_mode10_r(cospi[16], bf1[18], cospi[48], bf1[29], v_bit, rnding);
    bf0[19] = half_btf_neon_mode10_r(cospi[16], bf1[19], cospi[48], bf1[28], v_bit, rnding);
    bf0[20] = half_btf_neon_mode11_r(cospi[48], bf1[20], cospi[16], bf1[27], v_bit, rnding);
    bf0[21] = half_btf_neon_mode11_r(cospi[48], bf1[21], cospi[16], bf1[26], v_bit, rnding);
    bf0[22] = bf1[22];
    bf0[23] = bf1[23];
    bf0[24] = bf1[24];
    bf0[25] = bf1[25];
    bf0[26] = half_btf_neon_mode10_r(cospi[16], bf1[21], cospi[48], bf1[26], v_bit, rnding);
    bf0[27] = half_btf_neon_mode10_r(cospi[16], bf1[20], cospi[48], bf1[27], v_bit, rnding);
    bf0[28] = half_btf_neon_r(cospi[48], bf1[19], cospi[16], bf1[28], v_bit, rnding);
    bf0[29] = half_btf_neon_r(cospi[48], bf1[18], cospi[16], bf1[29], v_bit, rnding);
    bf0[30] = bf1[30];
    bf0[31] = bf1[31];

    // stage 7
    (bf1[0], bf1[7]) = addsub_neon(bf0[0], bf0[7], clamp_lo, clamp_hi);
    (bf1[1], bf1[6]) = addsub_neon(bf0[1], bf0[6], clamp_lo, clamp_hi);
    (bf1[2], bf1[5]) = addsub_neon(bf0[2], bf0[5], clamp_lo, clamp_hi);
    (bf1[3], bf1[4]) = addsub_neon(bf0[3], bf0[4], clamp_lo, clamp_hi);
    bf1[8] = bf0[8];
    bf1[9] = bf0[9];
    bf1[10] = half_btf_neon_mode10_r(cospi[32], bf0[10], cospi[32], bf0[13], v_bit, rnding);
    bf1[11] = half_btf_neon_mode10_r(cospi[32], bf0[11], cospi[32], bf0[12], v_bit, rnding);
    bf1[12] = half_btf_neon_r(cospi[32], bf0[11], cospi[32], bf0[12], v_bit, rnding);
    bf1[13] = half_btf_neon_r(cospi[32], bf0[10], cospi[32], bf0[13], v_bit, rnding);
    bf1[14] = bf0[14];
    bf1[15] = bf0[15];
    (bf1[16], bf1[23]) = addsub_neon(bf0[16], bf0[23], clamp_lo, clamp_hi);
    (bf1[17], bf1[22]) = addsub_neon(bf0[17], bf0[22], clamp_lo, clamp_hi);
    (bf1[18], bf1[21]) = addsub_neon(bf0[18], bf0[21], clamp_lo, clamp_hi);
    (bf1[19], bf1[20]) = addsub_neon(bf0[19], bf0[20], clamp_lo, clamp_hi);
    (bf1[31], bf1[24]) = addsub_neon(bf0[31], bf0[24], clamp_lo, clamp_hi);
    (bf1[30], bf1[25]) = addsub_neon(bf0[30], bf0[25], clamp_lo, clamp_hi);
    (bf1[29], bf1[26]) = addsub_neon(bf0[29], bf0[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[27]) = addsub_neon(bf0[28], bf0[27], clamp_lo, clamp_hi);

    // stage 8
    (bf0[0], bf0[15]) = addsub_neon(bf1[0], bf1[15], clamp_lo, clamp_hi);
    (bf0[1], bf0[14]) = addsub_neon(bf1[1], bf1[14], clamp_lo, clamp_hi);
    (bf0[2], bf0[13]) = addsub_neon(bf1[2], bf1[13], clamp_lo, clamp_hi);
    (bf0[3], bf0[12]) = addsub_neon(bf1[3], bf1[12], clamp_lo, clamp_hi);
    (bf0[4], bf0[11]) = addsub_neon(bf1[4], bf1[11], clamp_lo, clamp_hi);
    (bf0[5], bf0[10]) = addsub_neon(bf1[5], bf1[10], clamp_lo, clamp_hi);
    (bf0[6], bf0[9]) = addsub_neon(bf1[6], bf1[9], clamp_lo, clamp_hi);
    (bf0[7], bf0[8]) = addsub_neon(bf1[7], bf1[8], clamp_lo, clamp_hi);
    bf0[16] = bf1[16];
    bf0[17] = bf1[17];
    bf0[18] = bf1[18];
    bf0[19] = bf1[19];
    bf0[20] = half_btf_neon_mode10_r(cospi[32], bf1[20], cospi[32], bf1[27], v_bit, rnding);
    bf0[21] = half_btf_neon_mode10_r(cospi[32], bf1[21], cospi[32], bf1[26], v_bit, rnding);
    bf0[22] = half_btf_neon_mode10_r(cospi[32], bf1[22], cospi[32], bf1[25], v_bit, rnding);
    bf0[23] = half_btf_neon_mode10_r(cospi[32], bf1[23], cospi[32], bf1[24], v_bit, rnding);
    bf0[24] = half_btf_neon_r(cospi[32], bf1[23], cospi[32], bf1[24], v_bit, rnding);
    bf0[25] = half_btf_neon_r(cospi[32], bf1[22], cospi[32], bf1[25], v_bit, rnding);
    bf0[26] = half_btf_neon_r(cospi[32], bf1[21], cospi[32], bf1[26], v_bit, rnding);
    bf0[27] = half_btf_neon_r(cospi[32], bf1[20], cospi[32], bf1[27], v_bit, rnding);
    bf0[28] = bf1[28];
    bf0[29] = bf1[29];
    bf0[30] = bf1[30];
    bf0[31] = bf1[31];

    // stage 9
    (buf[0], buf[31]) = addsub_neon(bf0[0], bf0[31], clamp_lo, clamp_hi);
    (buf[1], buf[30]) = addsub_neon(bf0[1], bf0[30], clamp_lo, clamp_hi);
    (buf[2], buf[29]) = addsub_neon(bf0[2], bf0[29], clamp_lo, clamp_hi);
    (buf[3], buf[28]) = addsub_neon(bf0[3], bf0[28], clamp_lo, clamp_hi);
    (buf[4], buf[27]) = addsub_neon(bf0[4], bf0[27], clamp_lo, clamp_hi);
    (buf[5], buf[26]) = addsub_neon(bf0[5], bf0[26], clamp_lo, clamp_hi);
    (buf[6], buf[25]) = addsub_neon(bf0[6], bf0[25], clamp_lo, clamp_hi);
    (buf[7], buf[24]) = addsub_neon(bf0[7], bf0[24], clamp_lo, clamp_hi);
    (buf[8], buf[23]) = addsub_neon(bf0[8], bf0[23], clamp_lo, clamp_hi);
    (buf[9], buf[22]) = addsub_neon(bf0[9], bf0[22], clamp_lo, clamp_hi);
    (buf[10], buf[21]) = addsub_neon(bf0[10], bf0[21], clamp_lo, clamp_hi);
    (buf[11], buf[20]) = addsub_neon(bf0[11], bf0[20], clamp_lo, clamp_hi);
    (buf[12], buf[19]) = addsub_neon(bf0[12], bf0[19], clamp_lo, clamp_hi);
    (buf[13], buf[18]) = addsub_neon(bf0[13], bf0[18], clamp_lo, clamp_hi);
    (buf[14], buf[17]) = addsub_neon(bf0[14], bf0[17], clamp_lo, clamp_hi);
    (buf[15], buf[16]) = addsub_neon(bf0[15], bf0[16], clamp_lo, clamp_hi);

    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo_out, clamp_hi_out);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iidentity32_neon(buf: &mut [int32x4_t; 32], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    let _ = bit;
    for elem in buf.iter_mut() {
        *elem = vshlq_n_s32::<2>(*elem);
    }

    if !(do_cols != 0) {
        let log_range_out: i32 = get_log_range_out(bd);
        let clamp_lo_out: int32x4_t = vdupq_n_s32(-(1 << (log_range_out - 1)));
        let clamp_hi_out: int32x4_t = vdupq_n_s32((1 << (log_range_out - 1)) - 1);
        round_shift_buf_32(buf, out_shift);
        highbd_clamp_s32_neon(buf, clamp_lo_out, clamp_hi_out);
    }
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn idct4x4_1d_neon(buf: &mut [int32x4_t; 4], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    idct4x4_neon(buf, bit, do_cols, bd, out_shift);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iadst4x4_1d_neon(buf: &mut [int32x4_t; 4], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    iadst4x4_neon(buf, bit, do_cols, bd, out_shift);
}

#[inline(never)]
#[target_feature(enable = "neon")]
fn iidentity4_1d_neon(buf: &mut [int32x4_t; 4], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
    iidentity4_neon(buf, bit, do_cols, bd, out_shift);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_txfm_1d_neon<const N: usize>(
    buf: &mut [int32x4_t; N],
    tx_type_1d: i32,
    fun_idx: i32,
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    match N {
        4 => {
            let b: &mut [int32x4_t; 4] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct4x4_1d_neon(b, bit, do_cols, bd, out_shift),
                (1, 0) => iadst4x4_1d_neon(b, bit, do_cols, bd, out_shift),
                (2, 0 | 1 | 2) => iidentity4_1d_neon(b, bit, do_cols, bd, out_shift),
                _ => unreachable!("invalid 4-pt highbd 1D NEON transform dispatch"),
            }
        }
        8 => {
            let b: &mut [int32x4_t; 8] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct8x8_low1_neon(b, bit, do_cols, bd, out_shift),
                (0, 1) => idct8x8_new_neon(b, bit, do_cols, bd, out_shift),
                (1, 0) => iadst8x8_low1_neon(b, bit, do_cols, bd, out_shift),
                (1, 1) => iadst8x8_new_neon(b, bit, do_cols, bd, out_shift),
                (2, 0 | 1) => iidentity8_neon(b, bit, do_cols, bd, out_shift),
                _ => unreachable!("invalid 8-pt highbd 1D NEON transform dispatch"),
            }
        }
        16 => {
            let b: &mut [int32x4_t; 16] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct16x16_low1_neon(b, bit, do_cols, bd, out_shift),
                (0, 1) => idct16x16_low8_neon(b, bit, do_cols, bd, out_shift),
                (0, 2) => idct16x16_neon(b, bit, do_cols, bd, out_shift),
                (1, 0) => iadst16x16_low1_neon(b, bit, do_cols, bd, out_shift),
                (1, 1) => iadst16x16_low8_neon(b, bit, do_cols, bd, out_shift),
                (1, 2) => iadst16x16_neon(b, bit, do_cols, bd, out_shift),
                (2, 0 | 2) => iidentity16_neon(b, bit, do_cols, bd, out_shift),
                _ => unreachable!("invalid 16-pt highbd 1D NEON transform dispatch"),
            }
        }
        32 => {
            let b: &mut [int32x4_t; 32] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct32x32_low1_neon(b, bit, do_cols, bd, out_shift),
                (0, 1) => idct32x32_low8_neon(b, bit, do_cols, bd, out_shift),
                (0, 2) => idct32x32_low16_neon(b, bit, do_cols, bd, out_shift),
                (0, 3) => idct32x32_neon(b, bit, do_cols, bd, out_shift),
                (2, 0) => iidentity32_neon(b, bit, do_cols, bd, out_shift),
                _ => unreachable!("invalid 32-pt highbd 1D NEON transform dispatch"),
            }
        }
        64 => {
            let b: &mut [int32x4_t; 64] = buf.as_mut_slice().try_into().unwrap();
            match (tx_type_1d, fun_idx) {
                (0, 0) => idct64x64_low1_neon(b, bit, do_cols, bd, out_shift),
                (0, 1) => idct64x64_low8_neon(b, bit, do_cols, bd, out_shift),
                (0, 2) => idct64x64_low16_neon(b, bit, do_cols, bd, out_shift),
                (0, 3) => idct64x64_neon(b, bit, do_cols, bd, out_shift),
                _ => unreachable!("invalid 64-pt highbd 1D NEON transform dispatch"),
            }
        }
        _ => unreachable!("invalid highbd 1D NEON size"),
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_4x4_core(input: &[i32; 16], tx_type: TX_TYPE, bd: i32, in_: &mut [int32x4_t; 4]) -> bool {
    match tx_type as i32 {
        DCT_DCT => {
            load_buffer_4x4(input, in_);
            idct4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            idct4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        ADST_DCT => {
            load_buffer_4x4(input, in_);
            idct4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        DCT_ADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            idct4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        ADST_ADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        FLIPADST_DCT => {
            load_buffer_4x4(input, in_);
            idct4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
            in_.reverse();
        }
        DCT_FLIPADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            idct4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
            flip_lr_4x4(in_);
        }
        FLIPADST_FLIPADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
            flip_lr_4x4(in_);
            in_.reverse();
        }
        ADST_FLIPADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
            flip_lr_4x4(in_);
        }
        FLIPADST_ADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
            in_.reverse();
        }
        IDTX => {
            load_buffer_4x4(input, in_);
            iidentity4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iidentity4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        V_DCT => {
            load_buffer_4x4(input, in_);
            iidentity4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            idct4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        H_DCT => {
            load_buffer_4x4(input, in_);
            idct4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iidentity4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        V_ADST => {
            load_buffer_4x4(input, in_);
            iidentity4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        H_ADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iidentity4_neon(in_, INV_COS_BIT, 1, bd, 0);
        }
        V_FLIPADST => {
            load_buffer_4x4(input, in_);
            iidentity4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iadst4x4_neon(in_, INV_COS_BIT, 1, bd, 0);
            in_.reverse();
        }
        H_FLIPADST => {
            load_buffer_4x4(input, in_);
            iadst4x4_neon(in_, INV_COS_BIT, 0, bd, 0);
            transpose_4x4(in_);
            iidentity4_neon(in_, INV_COS_BIT, 1, bd, 0);
            flip_lr_4x4(in_);
        }
        _ => {
            debug_assert!(false);
            return false;
        }
    }
    true
}

// SAFETY: caller guarantees `input` points to 16 initialized `i32` coefficients
// and `output` covers 4 rows of 4 initialized, writable `u16` pixels at row
// stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x4_neon(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let input_arr = &*(input as *const [i32; 16]);
    let shift1 = -(*av1_inv_txfm_shift_ls[TX_4X4 as usize].add(1) as i32);
    let mut buf = [vdupq_n_s32(0); 4];
    if inv_txfm2d_4x4_core(input_arr, tx_type, bd, &mut buf) {
        let s = stride as isize;
        let pred = [
            vld1_u16(output),
            vld1_u16(output.offset(s)),
            vld1_u16(output.offset(2 * s)),
            vld1_u16(output.offset(3 * s)),
        ];
        let out = recon_buffer_4x4(&mut buf, pred, shift1, bd);
        for (r, &row) in out.iter().enumerate() {
            vst1_u16(output.offset((r as isize) * s), row);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_8x8_core(
    input: &[i32; 64],
    tx_type: TX_TYPE,
    bd: i32,
    shift0: i32,
    out: &mut [int32x4_t; 16],
) -> bool {
    let mut in_ = [vdupq_n_s32(0); 16];
    match tx_type as i32 {
        DCT_DCT => {
            load_buffer_8x8(input, &mut in_);
            idct8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            idct8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
        }
        DCT_ADST => {
            load_buffer_8x8(input, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            idct8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
        }
        ADST_DCT => {
            load_buffer_8x8(input, &mut in_);
            idct8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
        }
        ADST_ADST => {
            load_buffer_8x8(input, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
        }
        FLIPADST_DCT => {
            load_buffer_8x8(input, &mut in_);
            idct8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
            flip_ud_8x8(out);
        }
        DCT_FLIPADST => {
            load_buffer_8x8(input, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            idct8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
            flip_lr_8x8(out);
        }
        ADST_FLIPADST => {
            load_buffer_8x8(input, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
            flip_lr_8x8(out);
        }
        FLIPADST_FLIPADST => {
            load_buffer_8x8(input, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
            flip_lr_8x8(out);
            flip_ud_8x8(out);
        }
        FLIPADST_ADST => {
            load_buffer_8x8(input, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8(out, &mut in_);
            iadst8x8_neon(&in_, out, INV_COS_BIT, 1, bd, 0);
            flip_ud_8x8(out);
        }
        _ => {
            debug_assert!(false);
            return false;
        }
    }
    true
}

// SAFETY: caller guarantees `input` points to 64 initialized `i32` coefficients
// and `output` covers 8 rows of 8 initialized, writable `u16` pixels at row
// stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x8_neon(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let input_arr = &*(input as *const [i32; 64]);
    let shift_ptr = av1_inv_txfm_shift_ls[TX_8X8 as usize];
    let shift0 = -(*shift_ptr as i32);
    let shift1 = -(*shift_ptr.add(1) as i32);
    let mut out = [vdupq_n_s32(0); 16];
    if inv_txfm2d_8x8_core(input_arr, tx_type, bd, shift0, &mut out) {
        let s = stride as isize;
        let pred = [
            vld1q_u16(output),
            vld1q_u16(output.offset(s)),
            vld1q_u16(output.offset(2 * s)),
            vld1q_u16(output.offset(3 * s)),
            vld1q_u16(output.offset(4 * s)),
            vld1q_u16(output.offset(5 * s)),
            vld1q_u16(output.offset(6 * s)),
            vld1q_u16(output.offset(7 * s)),
        ];
        let recon = recon_buffer_8x8(&mut out, pred, shift1, bd);
        for (r, &row) in recon.iter().enumerate() {
            vst1q_u16(output.offset((r as isize) * s), row);
        }
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_4x8_core(
    input: &[i32; 32],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf1: &mut [int32x4_t; 8],
) -> i32 {
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [[vdupq_n_s32(0); 4]; 2];
    load_buffer_32bit_input::<8>(input, 0, &mut buf0[0]);
    load_buffer_32bit_input::<8>(input, 1, &mut buf0[1]);
    round_shift_rect_array_32_neon(&mut buf0[0]);
    round_shift_rect_array_32_neon(&mut buf0[1]);
    highbd_txfm_1d_neon(&mut buf0[0], row_tx_type, 0, INV_COS_BIT, 0, bd, -(shift[0] as i32));
    highbd_txfm_1d_neon(&mut buf0[1], row_tx_type, 0, INV_COS_BIT, 0, bd, -(shift[0] as i32));

    if lr_flip != 0 {
        TRANSPOSE_4X4!(buf0[0][3], buf0[0][2], buf0[0][1], buf0[0][0], buf1[0], buf1[1], buf1[2], buf1[3]);
        TRANSPOSE_4X4!(buf0[1][3], buf0[1][2], buf0[1][1], buf0[1][0], buf1[4], buf1[5], buf1[6], buf1[7]);
    } else {
        TRANSPOSE_4X4!(buf0[0][0], buf0[0][1], buf0[0][2], buf0[0][3], buf1[0], buf1[1], buf1[2], buf1[3]);
        TRANSPOSE_4X4!(buf0[1][0], buf0[1][1], buf0[1][2], buf0[1][3], buf1[4], buf1[5], buf1[6], buf1[7]);
    }

    highbd_txfm_1d_neon(buf1, col_tx_type, 1, INV_COS_BIT, 1, bd, 0);
    round_shift_array_32_neon(buf1, -(shift[1] as i32));
    ud_flip
}

// SAFETY: caller guarantees `input` points to 32 initialized `tran_low_t`
// coefficients and `output` covers 8 rows of 4 initialized, writable `u16`
// pixels at row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x8_neon(
    input: *const tran_low_t,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let input_arr = &*(input as *const [i32; 32]);
    let shift_ptr = av1_inv_txfm_shift_ls[TX_4X8 as usize];
    let shift = [*shift_ptr, *shift_ptr.add(1)];
    let mut buf1 = [vdupq_n_s32(0); 8];
    let ud_flip = inv_txfm2d_4x8_core(input_arr, tx_type, shift, bd, &mut buf1);
    highbd_write_buffer_4xn_neon::<8>(&buf1, output, stride, ud_flip, bd);
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_8x4_core(
    input: &[i32; 32],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf0: &mut [int32x4_t; 8],
) -> i32 {
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    load_buffer_32bit_input::<4>(input, 0, buf0);
    round_shift_rect_array_32_neon(buf0);
    highbd_txfm_1d_neon(buf0, row_tx_type, 1, INV_COS_BIT, 0, bd, -(shift[0] as i32));
    if lr_flip != 0 {
        flip_buf_neon(buf0);
    }

    let (cols, _) = buf0.as_chunks_mut::<4>();
    for col in cols.iter_mut() {
        transpose_4x4(col);
        highbd_txfm_1d_neon(col, col_tx_type, 0, INV_COS_BIT, 1, bd, 0);
        round_shift_array_32_neon(col, -(shift[1] as i32));
    }
    ud_flip
}

// SAFETY: caller guarantees `input` points to 32 initialized `i32` coefficients
// and `output` covers 4 rows of 8 initialized, writable `u16` pixels at row
// stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x4_neon(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let input_arr = &*(input as *const [i32; 32]);
    let shift_ptr = av1_inv_txfm_shift_ls[TX_8X4 as usize];
    let shift = [*shift_ptr, *shift_ptr.add(1)];
    let mut buf0 = [vdupq_n_s32(0); 8];
    let ud_flip = inv_txfm2d_8x4_core(input_arr, tx_type, shift, bd, &mut buf0);
    let (cols, _) = buf0.as_chunks::<4>();
    highbd_write_buffer_8xn_neon::<4>(&cols[0], &cols[1], output, stride, ud_flip, bd);
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_4x16_core(
    input: &[i32; 64],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf1: &mut [int32x4_t; 16],
) -> i32 {
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let mut buf0 = [vdupq_n_s32(0); 4];
    let (b1_chunks, _) = buf1.as_chunks_mut::<4>();
    for i in 0..4 {
        load_buffer_32bit_input::<16>(input, i, &mut buf0);
        highbd_txfm_1d_neon(&mut buf0, row_tx_type, 0, INV_COS_BIT, 0, bd, -(shift[0] as i32));
        let dst = &mut b1_chunks[i];
        if lr_flip != 0 {
            TRANSPOSE_4X4!(buf0[3], buf0[2], buf0[1], buf0[0], dst[0], dst[1], dst[2], dst[3]);
        } else {
            TRANSPOSE_4X4!(buf0[0], buf0[1], buf0[2], buf0[3], dst[0], dst[1], dst[2], dst[3]);
        }
    }

    highbd_txfm_1d_neon(buf1, col_tx_type, 2, INV_COS_BIT, 1, bd, 0);
    round_shift_array_32_neon(buf1, -(shift[1] as i32));
    ud_flip
}

// SAFETY: caller guarantees `input` points to 64 initialized `i32` coefficients
// and `output` covers 16 rows of 4 initialized, writable `u16` pixels at row
// stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x16_neon(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let input_arr = &*(input as *const [i32; 64]);
    let shift_ptr = av1_inv_txfm_shift_ls[TX_4X16 as usize];
    let shift = [*shift_ptr, *shift_ptr.add(1)];
    let mut buf1 = [vdupq_n_s32(0); 16];
    let ud_flip = inv_txfm2d_4x16_core(input_arr, tx_type, shift, bd, &mut buf1);
    highbd_write_buffer_4xn_neon::<16>(&buf1, output, stride, ud_flip, bd);
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_16x4_core(
    input: &[i32; 64],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf0: &mut [int32x4_t; 16],
) -> i32 {
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    load_buffer_32bit_input::<4>(input, 0, buf0);
    highbd_txfm_1d_neon(buf0, row_tx_type, 2, INV_COS_BIT, 0, bd, -(shift[0] as i32));
    if lr_flip != 0 {
        flip_buf_neon(buf0);
    }

    let (cols, _) = buf0.as_chunks_mut::<4>();
    for col in cols.iter_mut() {
        transpose_4x4(col);
        highbd_txfm_1d_neon(col, col_tx_type, 0, INV_COS_BIT, 1, bd, 0);
        round_shift_array_32_neon(col, -(shift[1] as i32));
    }
    ud_flip
}

// SAFETY: caller guarantees `input` points to 64 initialized `i32` coefficients
// and `output` covers 4 rows of 16 initialized, writable `u16` pixels at row
// stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x4_neon(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let input_arr = &*(input as *const [i32; 64]);
    let shift_ptr = av1_inv_txfm_shift_ls[TX_16X4 as usize];
    let shift = [*shift_ptr, *shift_ptr.add(1)];
    let mut buf0 = [vdupq_n_s32(0); 16];
    let ud_flip = inv_txfm2d_16x4_core(input_arr, tx_type, shift, bd, &mut buf0);
    let (cols, _) = buf0.as_chunks::<4>();
    highbd_write_buffer_8xn_neon::<4>(&cols[0], &cols[1], output, stride, ud_flip, bd);
    highbd_write_buffer_8xn_neon::<4>(&cols[2], &cols[3], output.add(8), stride, ud_flip, bd);
}

#[inline(always)]
fn highbd_get_eobx_eoby_scan_default(tx_size: TX_SIZE, eob: i32) -> (i32, i32) {
    if eob == 1 {
        return (0, 0);
    }
    let tx_w_log2: i32 = tx_size_wide_log2_eob[tx_size as usize];
    let eob_row: i32 = (eob - 1) >> tx_w_log2;
    let eobxy: i32 = av1_eob_to_eobxy_default[tx_size as usize][eob_row as usize] as i32;
    (eobxy & 0xFF, eobxy >> 8)
}

#[inline(always)]
const fn fun_idx_for_extent(extent: usize) -> i32 {
    match extent {
        8 => 1,
        16 => 2,
        32 => 3,
        _ => 0,
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_h_identity_rows<
    const W: usize,
    const H: usize,
    const W_DIV4: usize,
    const W_IN: usize,
    const H_IN: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf1: &mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4],
) -> (i32, i32, i32, usize) {
    let buf_size_w_div4: usize = W_IN >> 2;
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let fun_idx: i32 = fun_idx_for_extent(H_IN);
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, _lr_flip) = flip_cfg(tx_type);
    let mut buf0 = [vdupq_n_s32(0); W];

    for i in 0..(H_IN >> 2) {
        load_buffer_32bit_input::<H_IN>(input, i, &mut buf0[..W_IN]);
        if rect_type == 1 || rect_type == -1 {
            round_shift_rect_array_32_neon(&mut buf0[..W_IN]);
        }
        highbd_txfm_1d_neon(&mut buf0, row_tx_type, 0, INV_COS_BIT, 0, bd, -(shift[0] as i32));

        let (b0_chunks, _) = buf0.as_chunks_mut::<4>();
        for j in 0..buf_size_w_div4 {
            transpose_4x4(&mut b0_chunks[j]);
            let (b1_chunks, _) = buf1[j].as_chunks_mut::<4>();
            b1_chunks[i][0].write(b0_chunks[j][0]);
            b1_chunks[i][1].write(b0_chunks[j][1]);
            b1_chunks[i][2].write(b0_chunks[j][2]);
            b1_chunks[i][3].write(b0_chunks[j][3]);
        }
    }
    if buf_size_w_div4 < W_DIV4 {
        let zero = vdupq_n_s32(0);
        for col in &mut buf1[buf_size_w_div4..] {
            for slot in col.iter_mut() {
                slot.write(zero);
            }
        }
    }
    (ud_flip, col_tx_type, fun_idx, buf_size_w_div4)
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_v_identity_rows<
    const W: usize,
    const H: usize,
    const W_DIV4: usize,
    const W_IN: usize,
    const H_IN: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf1: &mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4],
) -> (i32, i32, i32, usize) {
    let buf_size_w_div4: usize = W_IN >> 2;
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let fun_idx: i32 = fun_idx_for_extent(W_IN);
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut buf0 = [vdupq_n_s32(0); W];

    for i in 0..(H_IN >> 2) {
        load_buffer_32bit_input::<H_IN>(input, i, &mut buf0[..W_IN]);
        if rect_type == 1 || rect_type == -1 {
            round_shift_rect_array_32_neon(&mut buf0[..W_IN]);
        }
        highbd_txfm_1d_neon(&mut buf0, row_tx_type, fun_idx, INV_COS_BIT, 0, bd, -(shift[0] as i32));

        let (b0_chunks, _) = buf0.as_chunks::<4>();
        if lr_flip != 0 {
            for j in 0..buf_size_w_div4 {
                let (b1_chunks, _) = buf1[buf_size_w_div4 - 1 - j].as_chunks_mut::<4>();
                let src = &b0_chunks[j];
                let (d0, d1, d2, d3);
                TRANSPOSE_4X4!(src[3], src[2], src[1], src[0], d0, d1, d2, d3);
                let dst = &mut b1_chunks[i];
                dst[0].write(d0);
                dst[1].write(d1);
                dst[2].write(d2);
                dst[3].write(d3);
            }
        } else {
            for j in 0..buf_size_w_div4 {
                let (b1_chunks, _) = buf1[j].as_chunks_mut::<4>();
                let src = &b0_chunks[j];
                let (d0, d1, d2, d3);
                TRANSPOSE_4X4!(src[0], src[1], src[2], src[3], d0, d1, d2, d3);
                let dst = &mut b1_chunks[i];
                dst[0].write(d0);
                dst[1].write(d1);
                dst[2].write(d2);
                dst[3].write(d3);
            }
        }
    }
    if buf_size_w_div4 < W_DIV4 {
        let zero = vdupq_n_s32(0);
        for col in &mut buf1[buf_size_w_div4..] {
            for slot in col.iter_mut() {
                slot.write(zero);
            }
        }
    }
    (ud_flip, col_tx_type, 0, buf_size_w_div4)
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_idtx_rows<
    const W: usize,
    const H: usize,
    const W_DIV4: usize,
    const W_IN: usize,
    const H_IN: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf1: &mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4],
) -> (i32, i32, i32, usize) {
    let buf_size_w_div4: usize = W_IN >> 2;
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let mut buf0 = [vdupq_n_s32(0); W];

    for i in 0..(H_IN >> 2) {
        load_buffer_32bit_input::<H_IN>(input, i, &mut buf0[..W_IN]);
        if rect_type == 1 || rect_type == -1 {
            round_shift_rect_array_32_neon(&mut buf0[..W_IN]);
        }
        highbd_txfm_1d_neon(&mut buf0, row_tx_type, 0, INV_COS_BIT, 0, bd, -(shift[0] as i32));

        let (b0_chunks, _) = buf0.as_chunks_mut::<4>();
        for j in 0..buf_size_w_div4 {
            transpose_4x4(&mut b0_chunks[j]);
            let (b1_chunks, _) = buf1[j].as_chunks_mut::<4>();
            b1_chunks[i][0].write(b0_chunks[j][0]);
            b1_chunks[i][1].write(b0_chunks[j][1]);
            b1_chunks[i][2].write(b0_chunks[j][2]);
            b1_chunks[i][3].write(b0_chunks[j][3]);
        }
    }
    if buf_size_w_div4 < W_DIV4 {
        let zero = vdupq_n_s32(0);
        for col in &mut buf1[buf_size_w_div4..] {
            for slot in col.iter_mut() {
                slot.write(zero);
            }
        }
    }
    (0, col_tx_type, 0, buf_size_w_div4)
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_no_identity_rows<
    const W: usize,
    const H: usize,
    const W_DIV4: usize,
    const W_IN: usize,
    const H_IN: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    shift: [i8; 2],
    bd: i32,
    buf1: &mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4],
) -> (i32, i32, i32, usize) {
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let fun_idx_x: i32 = fun_idx_for_extent(W_IN);
    let fun_idx_y: i32 = fun_idx_for_extent(H_IN);
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut buf0 = [vdupq_n_s32(0); W];

    for i in 0..(H_IN >> 2) {
        load_buffer_32bit_input::<H_IN>(input, i, &mut buf0[..W_IN]);
        if rect_type == 1 || rect_type == -1 {
            round_shift_rect_array_32_neon(&mut buf0[..W_IN]);
        }
        highbd_txfm_1d_neon(&mut buf0, row_tx_type, fun_idx_x, INV_COS_BIT, 0, bd, -(shift[0] as i32));

        let (b0_chunks, _) = buf0.as_chunks::<4>();
        if lr_flip != 0 {
            for j in 0..W_DIV4 {
                let (b1_chunks, _) = buf1[W_DIV4 - 1 - j].as_chunks_mut::<4>();
                let src = &b0_chunks[j];
                let (d0, d1, d2, d3);
                TRANSPOSE_4X4!(src[3], src[2], src[1], src[0], d0, d1, d2, d3);
                let dst = &mut b1_chunks[i];
                dst[0].write(d0);
                dst[1].write(d1);
                dst[2].write(d2);
                dst[3].write(d3);
            }
        } else {
            for j in 0..W_DIV4 {
                let (b1_chunks, _) = buf1[j].as_chunks_mut::<4>();
                let src = &b0_chunks[j];
                let (d0, d1, d2, d3);
                TRANSPOSE_4X4!(src[0], src[1], src[2], src[3], d0, d1, d2, d3);
                let dst = &mut b1_chunks[i];
                dst[0].write(d0);
                dst[1].write(d1);
                dst[2].write(d2);
                dst[3].write(d3);
            }
        }
    }
    (ud_flip, col_tx_type, fun_idx_y, W_DIV4)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_inv_txfm2d_no_identity_rows<
    const W: usize,
    const H: usize,
    const W_DIV4: usize,
    const W_IN: usize,
    const H_IN: usize,
>(
    input: &[i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    shift: [i8; 2],
    bd: i32,
    buf1: &mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4],
) -> (i32, i32, i32, usize) {
    let (eobx, eoby) = highbd_get_eobx_eoby_scan_default(tx_size, eob);
    let buf_size_nonzero_w_div4: usize = ((((eobx + 8) >> 3) << 1) as usize).min(W_IN / 4);
    let buf_size_nonzero_h_div4: usize = ((((eoby + 8) >> 3) << 1) as usize).min(H_IN / 4);
    let rect_type: i32 = get_rect_tx_log_ratio(W as i32, H as i32);
    let fun_idx_x: i32 = lowbd_txfm_all_1d_zeros_idx[eobx as usize];
    let fun_idx_y: i32 = lowbd_txfm_all_1d_zeros_idx[eoby as usize];
    let row_tx_type = hitx_1d_tab[tx_type as usize] as i32;
    let col_tx_type = vitx_1d_tab[tx_type as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut buf0 = [vdupq_n_s32(0); W];

    for i in 0..buf_size_nonzero_h_div4 {
        let input_row = &input[i * W_IN * 4..];
        let (b0_chunks, _) = buf0.as_chunks_mut::<4>();
        for j in 0..buf_size_nonzero_w_div4 {
            load_buffer_4x4_tile::<W_IN>(input_row, j, &mut b0_chunks[j]);
            transpose_4x4(&mut b0_chunks[j]);
        }
        if rect_type == 1 || rect_type == -1 {
            round_shift_rect_array_32_neon(&mut buf0[..buf_size_nonzero_w_div4 * 4]);
        }
        highbd_txfm_1d_neon(&mut buf0, row_tx_type, fun_idx_x, INV_COS_BIT, 0, bd, -(shift[0] as i32));

        let (b0_chunks, _) = buf0.as_chunks::<4>();
        if lr_flip != 0 {
            for j in 0..W_DIV4 {
                let (b1_chunks, _) = buf1[W_DIV4 - 1 - j].as_chunks_mut::<4>();
                let src = &b0_chunks[j];
                let (d0, d1, d2, d3);
                TRANSPOSE_4X4!(src[3], src[2], src[1], src[0], d0, d1, d2, d3);
                let dst = &mut b1_chunks[i];
                dst[0].write(d0);
                dst[1].write(d1);
                dst[2].write(d2);
                dst[3].write(d3);
            }
        } else {
            for j in 0..W_DIV4 {
                let (b1_chunks, _) = buf1[j].as_chunks_mut::<4>();
                let src = &b0_chunks[j];
                let (d0, d1, d2, d3);
                TRANSPOSE_4X4!(src[0], src[1], src[2], src[3], d0, d1, d2, d3);
                let dst = &mut b1_chunks[i];
                dst[0].write(d0);
                dst[1].write(d1);
                dst[2].write(d2);
                dst[3].write(d3);
            }
        }
    }
    if buf_size_nonzero_h_div4 < (H_IN >> 2) {
        let zero = vdupq_n_s32(0);
        for col in buf1.iter_mut() {
            for slot in &mut col[buf_size_nonzero_h_div4 * 4..] {
                slot.write(zero);
            }
        }
    }
    (ud_flip, col_tx_type, fun_idx_y, W_DIV4)
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_finish_col_pair<const H: usize, const H_IN: usize>(
    in0: &[int32x4_t; H_IN],
    in1: &[int32x4_t; H_IN],
    col0: &mut [int32x4_t; H],
    col1: &mut [int32x4_t; H],
    col_tx_type: i32,
    fun_idx_y: i32,
    bd: i32,
    shift1: i32,
) {
    col0[..H_IN].copy_from_slice(in0);
    col1[..H_IN].copy_from_slice(in1);
    highbd_txfm_1d_neon(col0, col_tx_type, fun_idx_y, INV_COS_BIT, 1, bd, 0);
    round_shift_array_32_neon(col0, shift1);
    highbd_txfm_1d_neon(col1, col_tx_type, fun_idx_y, INV_COS_BIT, 1, bd, 0);
    round_shift_array_32_neon(col1, shift1);
}

#[inline]
#[target_feature(enable = "neon")]
fn highbd_finish_cols_in_place<const H: usize, const W_DIV4: usize>(
    buf1: &mut [[int32x4_t; H]; W_DIV4],
    active_cols: usize,
    col_tx_type: i32,
    fun_idx_y: i32,
    bd: i32,
    shift1: i32,
) {
    for col in buf1[..active_cols].iter_mut() {
        highbd_txfm_1d_neon(col, col_tx_type, fun_idx_y, INV_COS_BIT, 1, bd, 0);
        round_shift_array_32_neon(col, shift1);
    }
}

#[inline]
#[target_feature(enable = "neon")]
fn inv_txfm2d_rows_dispatch<
    const W: usize,
    const H: usize,
    const W_DIV4: usize,
    const W_IN: usize,
    const H_IN: usize,
>(
    input_slice: &[i32],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: Option<i32>,
    shift: [i8; 2],
    bd: i32,
    buf1_slots: &mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4],
) -> Option<(i32, i32, i32, usize)> {
    let res = match tx_type as i32 {
        DCT_DCT | ADST_DCT | DCT_ADST | ADST_ADST | FLIPADST_DCT | DCT_FLIPADST
        | FLIPADST_FLIPADST | ADST_FLIPADST | FLIPADST_ADST => match eob {
            Some(eob) => highbd_inv_txfm2d_no_identity_rows::<W, H, W_DIV4, W_IN, H_IN>(
                input_slice,
                tx_type,
                tx_size,
                eob,
                shift,
                bd,
                buf1_slots,
            ),
            None => inv_txfm2d_no_identity_rows::<W, H, W_DIV4, W_IN, H_IN>(
                input_slice,
                tx_type,
                shift,
                bd,
                buf1_slots,
            ),
        },
        V_DCT | V_ADST | V_FLIPADST => inv_txfm2d_h_identity_rows::<W, H, W_DIV4, W_IN, H_IN>(
            input_slice,
            tx_type,
            shift,
            bd,
            buf1_slots,
        ),
        H_DCT | H_ADST | H_FLIPADST => inv_txfm2d_v_identity_rows::<W, H, W_DIV4, W_IN, H_IN>(
            input_slice,
            tx_type,
            shift,
            bd,
            buf1_slots,
        ),
        IDTX => inv_txfm2d_idtx_rows::<W, H, W_DIV4, W_IN, H_IN>(
            input_slice,
            tx_type,
            shift,
            bd,
            buf1_slots,
        ),
        _ => {
            debug_assert!(false);
            return None;
        }
    };
    Some(res)
}

// SAFETY: caller guarantees `input` points to at least the full initialized
// `W_IN * H_IN` (`min(32, W) * min(32, H)`) block of `i32` coefficients, and
// `output` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an initialized,
// writable `u16` destination block of `H` rows by `W` columns at row stride
// `stride`. Every slot of `buf1_uninit` (`[0..W_DIV4][0..H_IN]`) is written by
// `inv_txfm2d_rows_dispatch` whenever it returns `Some(...)` before
// `assume_init_mut()`.
#[inline]
unsafe fn inv_txfm2d_add_universe_neon<
    const W: usize,
    const H: usize,
    const W_DIV4: usize,
    const W_IN: usize,
    const H_IN: usize,
>(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: Option<i32>,
    bd: i32,
) {
    let input_slice = core::slice::from_raw_parts(input, W_IN * H_IN);
    let shift_ptr = av1_inv_txfm_shift_ls[tx_size as usize];
    let shift = [*shift_ptr, *shift_ptr.add(1)];
    let dst = CONVERT_TO_SHORTPTR(output);
    let mut buf1_uninit = core::mem::MaybeUninit::<[[int32x4_t; H_IN]; W_DIV4]>::uninit();
    let buf1_slots: &mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4] =
        &mut *(buf1_uninit.as_mut_ptr()
            as *mut [[core::mem::MaybeUninit<int32x4_t>; H_IN]; W_DIV4]);
    let Some((ud_flip, col_tx_type, fun_idx_y, active_cols)) =
        inv_txfm2d_rows_dispatch::<W, H, W_DIV4, W_IN, H_IN>(
            input_slice, tx_type, tx_size, eob, shift, bd, buf1_slots,
        )
    else {
        return;
    };

    let buf1 = buf1_uninit.assume_init_mut();
    let shift1 = -(shift[1] as i32);
    if H == H_IN {
        let buf1_h: &mut [[int32x4_t; H]; W_DIV4] =
            &mut *(buf1.as_mut_ptr() as *mut [[int32x4_t; H]; W_DIV4]);
        highbd_finish_cols_in_place::<H, W_DIV4>(buf1_h, active_cols, col_tx_type, fun_idx_y, bd, shift1);
        for i in 0..(W >> 3) {
            highbd_write_buffer_8xn_neon::<H>(&buf1_h[2 * i], &buf1_h[2 * i + 1], dst.add(8 * i), stride, ud_flip, bd);
        }
    } else {
        let (mut col0, mut col1) = ([vdupq_n_s32(0); H], [vdupq_n_s32(0); H]);
        for i in 0..(W >> 3) {
            highbd_finish_col_pair::<H, H_IN>(&buf1[2 * i], &buf1[2 * i + 1], &mut col0, &mut col1, col_tx_type, fun_idx_y, bd, shift1);
            highbd_write_buffer_8xn_neon::<H>(&col0, &col1, dst.add(8 * i), stride, ud_flip, bd);
        }
    }
}

// SAFETY: caller guarantees `input` points to 128 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 8x16 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x16_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<8, 16, 2, 8, 16>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_8X16 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 128 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 16x8 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x8_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<16, 8, 4, 16, 8>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_16X8 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 512 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 16x32 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x32_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<16, 32, 4, 16, 32>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_16X32 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 512 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 32x16 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x16_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<32, 16, 8, 32, 16>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_32X16 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 1024 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 32x32 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x32_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<32, 32, 8, 32, 32>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_32X32 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 1024 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 64x64 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x64_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<64, 64, 16, 32, 32>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_64X64 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 1024 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 32x64 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x64_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<32, 64, 8, 32, 32>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_32X64 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 1024 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 64x32 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x32_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<64, 32, 16, 32, 32>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_64X32 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 512 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 64x16 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_64x16_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<64, 16, 16, 32, 16>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_64X16 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 512 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 16x64 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_16x64_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<16, 64, 4, 16, 32>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_16X64 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 256 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 32x8 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_32x8_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<32, 8, 8, 32, 8>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_32X8 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `input` points to 256 initialized `tran_low_t`
// coefficients and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to an
// initialized, writable 8x32 `u16` destination block with row stride `stride`.
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x32_neon(
    input: *const tran_low_t,
    dest: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    inv_txfm2d_add_universe_neon::<8, 32, 2, 8, 32>(
        input,
        dest as *mut u8,
        stride,
        tx_type,
        TX_8X32 as TX_SIZE,
        None,
        bd,
    );
}

// SAFETY: caller guarantees `txfm_param` points to a valid `TxfmParam`, `input`
// points to at least the full initialized
// `min(32, tx_size_wide[tx_size]) * min(32, tx_size_high[tx_size])` block of
// `tran_low_t` coefficients, and `dest` is a `CONVERT_TO_BYTEPTR`-encoded
// pointer to an initialized, writable `u16` destination block of
// `tx_size_high[tx_size]` rows by `tx_size_wide[tx_size]` columns at row
// stride `stride`.
pub unsafe extern "C-unwind" fn av1_highbd_inv_txfm_add_neon(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let tx_size: TX_SIZE = (*txfm_param).tx_size;
    let tx_type: TX_TYPE = (*txfm_param).tx_type;
    let bd: i32 = (*txfm_param).bd;
    match tx_size as i32 {
        TX_8X8 => match tx_type as i32 {
            IDTX | H_DCT | H_ADST | H_FLIPADST | V_DCT | V_ADST | V_FLIPADST => {
                inv_txfm2d_add_universe_neon::<8, 8, 2, 8, 8>(
                    input,
                    dest,
                    stride,
                    tx_type,
                    tx_size,
                    Some((*txfm_param).eob),
                    bd,
                );
            }
            _ => {
                av1_inv_txfm2d_add_8x8_neon(
                    cast_to_int32(input),
                    CONVERT_TO_SHORTPTR(dest),
                    stride,
                    tx_type,
                    bd,
                );
            }
        },
        TX_4X8 => av1_inv_txfm2d_add_4x8_neon(input, CONVERT_TO_SHORTPTR(dest), stride, tx_type, bd),
        TX_8X4 => av1_inv_txfm2d_add_8x4_neon(input, CONVERT_TO_SHORTPTR(dest), stride, tx_type, bd),
        TX_4X4 => {
            debug_assert!(
                av1_ext_tx_used[(*txfm_param).tx_set_type as usize][tx_type as usize] != 0
            );
            if (*txfm_param).lossless != 0 {
                debug_assert!((tx_type as i32) == DCT_DCT);
                av1_highbd_iwht4x4_add(input, dest, stride, (*txfm_param).eob, bd);
                return;
            }
            av1_inv_txfm2d_add_4x4_neon(
                cast_to_int32(input),
                CONVERT_TO_SHORTPTR(dest),
                stride,
                tx_type,
                bd,
            );
        }
        TX_16X4 => av1_inv_txfm2d_add_16x4_neon(input, CONVERT_TO_SHORTPTR(dest), stride, tx_type, bd),
        TX_4X16 => av1_inv_txfm2d_add_4x16_neon(input, CONVERT_TO_SHORTPTR(dest), stride, tx_type, bd),
        TX_8X16 => av1_inv_txfm2d_add_8x16_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_16X8 => av1_inv_txfm2d_add_16x8_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_16X32 => av1_inv_txfm2d_add_16x32_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_32X16 => av1_inv_txfm2d_add_32x16_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_16X16 => inv_txfm2d_add_universe_neon::<16, 16, 4, 16, 16>(
            input,
            dest,
            stride,
            tx_type,
            TX_16X16 as TX_SIZE,
            None,
            bd,
        ),
        TX_32X32 => av1_inv_txfm2d_add_32x32_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_64X64 => av1_inv_txfm2d_add_64x64_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_32X64 => av1_inv_txfm2d_add_32x64_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_64X32 => av1_inv_txfm2d_add_64x32_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_16X64 => av1_inv_txfm2d_add_16x64_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_64X16 => av1_inv_txfm2d_add_64x16_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_32X8 => av1_inv_txfm2d_add_32x8_neon(input, dest as *mut u16, stride, tx_type, bd),
        TX_8X32 => av1_inv_txfm2d_add_8x32_neon(input, dest as *mut u16, stride, tx_type, bd),
        _ => {}
    }
}
