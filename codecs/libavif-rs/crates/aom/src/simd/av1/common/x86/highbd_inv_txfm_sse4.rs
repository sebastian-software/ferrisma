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

// Translated from upstream/aom/av1/common/x86/highbd_inv_txfm_sse4.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse4.1. Function
// names, helper structure, comments, constants, and the intrinsic sequence
// follow the original statement by statement.
//
// Safety architecture:
// - All 1D transform kernels, butterfly stages, rounding/clamping helpers,
//   transposes, and 2D transform cores are safe `#[target_feature(enable = "sse4.1")]`
//   functions operating on exact fixed-size vector arrays (`&mut [__m128i; N]`)
//   and fixed-size cosine/sine lookup slices (`&[i32; 64]`, `&[i32; 5]`).
// - `unsafe` is confined strictly to raw-pointer coefficient loads,
//   reconstructed-pixel read-modify-write stores, and the thin RTCD/public
//   entry-point dispatch wrappers (`av1_highbd_iwht4x4_16_add_sse4_1`,
//   `av1_inv_txfm2d_add_4x4_sse4_1`, `av1_inv_txfm2d_add_8x8_sse4_1`,
//   `av1_highbd_inv_txfm2d_add_universe_sse4_1`,
//   `av1_highbd_inv_txfm_add_sse4_1`), each documented with exact
//   initialized-extent and non-overlap invariants.
#![allow(non_snake_case, non_upper_case_globals, unused_assignments, unused_mut, unused_parens)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::aom_dsp::aom_dsp_common::AOMMIN;
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_txfm::{
    cospi_slice, flip_cfg, get_log_range, get_log_range_out, get_rect_tx_log_ratio, get_txh_idx,
    get_txw_idx, sinpi_slice,
};
use crate::av1::common::blockd::av1_ext_tx_used;
use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::common::idct::{av1_highbd_iwht4x4_add, cast_to_int32};
use crate::simd::av1__common__inv_txfm_tables::{
    av1_eob_to_eobxy_default, eob_fill, hitx_1d_tab, lowbd_txfm_all_1d_zeros_idx,
    tx_size_wide_log2_eob, vitx_1d_tab,
};
use crate::simd::av1__common__x86__av1_txfm_sse4::av1_round_shift_32_sse4_1;
use crate::simd::av1__common__x86__highbd_txfm_utility_sse4::TRANSPOSE_4X4;
use crate::types::{TxfmParam, tran_low_t};
use core::arch::x86_64::*;

// ---------------------------------------------------------------------------
// Header items used by the original translation unit.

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

// aom_dsp/txfm_common.h
const UNIT_QUANT_SHIFT: i32 = 2;

// av1/common/av1_inv_txfm1d_cfg.h
const INV_COS_BIT: i32 = 12;

// av1/common/av1_txfm.h
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;
// 2^12 / sqrt(2)
const NewInvSqrt2: i32 = 2896;

// Safe inverse-transform stage shift table matching `av1_inv_txfm_shift_ls`.
const INV_TXFM_SHIFT_LS: [[i8; 2]; 19] = [
    [0, -4],  // TX_4X4
    [-1, -4], // TX_8X8
    [-2, -4], // TX_16X16
    [-2, -4], // TX_32X32
    [-2, -4], // TX_64X64
    [0, -4],  // TX_4X8
    [0, -4],  // TX_8X4
    [-1, -4], // TX_8X16
    [-1, -4], // TX_16X8
    [-1, -4], // TX_16X32
    [-1, -4], // TX_32X16
    [-1, -4], // TX_32X64
    [-1, -4], // TX_64X32
    [-1, -4], // TX_4X16
    [-1, -4], // TX_16X4
    [-2, -4], // TX_8X32
    [-2, -4], // TX_32X8
    [-2, -4], // TX_16X64
    [-2, -4], // TX_64X16
];

#[inline]
pub(crate) fn inv_txfm_shift(tx_size: TX_SIZE) -> [i8; 2] {
    INV_TXFM_SHIFT_LS[tx_size as usize]
}

#[inline]
pub(crate) fn eobx_eoby_scan_default(tx_size: TX_SIZE, eob: i32) -> (i32, i32) {
    if eob == 1 {
        return (0, 0);
    }
    let tx_w_log2 = tx_size_wide_log2_eob[tx_size as usize];
    let eob_row = (eob - 1) >> tx_w_log2;
    let eobxy = i32::from(av1_eob_to_eobxy_default[tx_size as usize][eob_row as usize]);
    (eobxy & 0xFF, eobxy >> 8)
}

#[inline]
fn eobx_eoby_scan_h_identity(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_col = tx_size_wide[tx_size as usize];
    let eobx_max = AOMMIN(32, txfm_size_col) - 1;
    let eobx = if eob >= eobx_max { eobx_max } else { eob_fill[eob as usize] };
    let temp_eoby = eob / (eobx_max + 1);
    debug_assert!(temp_eoby < 32);
    (eobx, eob_fill[temp_eoby as usize])
}

#[inline]
fn eobx_eoby_scan_v_identity(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_row = tx_size_high[tx_size as usize];
    let eoby_max = AOMMIN(32, txfm_size_row) - 1;
    let eobx = eob_fill[(eob / (eoby_max + 1)) as usize];
    let eoby = if eob >= eoby_max { eoby_max } else { eob_fill[eob as usize] };
    (eobx, eoby)
}

// ---------------------------------------------------------------------------

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_clamp_epi16(u: __m128i, bd: i32) -> __m128i {
    let zero: __m128i = _mm_setzero_si128();
    let one: __m128i = _mm_set1_epi16(1);
    let max: __m128i = _mm_sub_epi16(_mm_sll_epi16(one, _mm_cvtsi32_si128(bd)), one);
    let mut clamped: __m128i;
    let mut mask: __m128i;

    mask = _mm_cmpgt_epi16(u, max);
    clamped = _mm_andnot_si128(mask, u);
    mask = _mm_and_si128(mask, max);
    clamped = _mm_or_si128(mask, clamped);
    mask = _mm_cmpgt_epi16(clamped, zero);
    clamped = _mm_and_si128(clamped, mask);

    clamped
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn round_shift_n_sse4_1<const N: usize>(buf: &mut [__m128i; N], shift: i32) {
    if shift != 0 {
        let rnding: __m128i = _mm_set1_epi32(1 << (shift - 1));
        let shift_v: __m128i = _mm_cvtsi32_si128(shift);
        for chunk in buf.chunks_exact_mut(4) {
            chunk[0] = _mm_sra_epi32(_mm_add_epi32(chunk[0], rnding), shift_v);
            chunk[1] = _mm_sra_epi32(_mm_add_epi32(chunk[1], rnding), shift_v);
            chunk[2] = _mm_sra_epi32(_mm_add_epi32(chunk[2], rnding), shift_v);
            chunk[3] = _mm_sra_epi32(_mm_add_epi32(chunk[3], rnding), shift_v);
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_clamp_epi32_sse4_1<const N: usize>(
    buf: &mut [__m128i; N],
    clamp_lo: __m128i,
    clamp_hi: __m128i,
) {
    for chunk in buf.chunks_exact_mut(4) {
        chunk[0] = _mm_min_epi32(_mm_max_epi32(chunk[0], clamp_lo), clamp_hi);
        chunk[1] = _mm_min_epi32(_mm_max_epi32(chunk[1], clamp_lo), clamp_hi);
        chunk[2] = _mm_min_epi32(_mm_max_epi32(chunk[2], clamp_lo), clamp_hi);
        chunk[3] = _mm_min_epi32(_mm_max_epi32(chunk[3], clamp_lo), clamp_hi);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn round_shift_array_32_in_place_sse4_1(buf: &mut [__m128i], bit: i32) {
    if bit > 0 {
        for v in buf.iter_mut() {
            *v = av1_round_shift_32_sse4_1(*v, bit);
        }
    } else {
        let shift_v = _mm_cvtsi32_si128(-bit);
        for v in buf.iter_mut() {
            *v = _mm_sll_epi32(*v, shift_v);
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn round_shift_rect_array_32_in_place_sse4_1(buf: &mut [__m128i], bit: i32, val: i32) {
    let sqrt2 = _mm_set1_epi32(val);
    if bit > 0 {
        for v in buf.iter_mut() {
            let r0 = av1_round_shift_32_sse4_1(*v, bit);
            let r1 = _mm_mullo_epi32(sqrt2, r0);
            *v = av1_round_shift_32_sse4_1(r1, NewSqrt2Bits);
        }
    } else {
        let shift_v = _mm_cvtsi32_si128(-bit);
        for v in buf.iter_mut() {
            let r0 = _mm_sll_epi32(*v, shift_v);
            let r1 = _mm_mullo_epi32(sqrt2, r0);
            *v = av1_round_shift_32_sse4_1(r1, NewSqrt2Bits);
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn transpose_32bit_4x4_in_place(buf: &mut [__m128i; 4]) {
    TRANSPOSE_4X4!(buf[0], buf[1], buf[2], buf[3], buf[0], buf[1], buf[2], buf[3]);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn transpose_8x8_sse4(in_: &[__m128i; 16], out: &mut [__m128i; 16]) {
    TRANSPOSE_4X4!(in_[0], in_[2], in_[4], in_[6], out[0], out[2], out[4], out[6]);
    TRANSPOSE_4X4!(in_[1], in_[3], in_[5], in_[7], out[8], out[10], out[12], out[14]);
    TRANSPOSE_4X4!(in_[8], in_[10], in_[12], in_[14], out[1], out[3], out[5], out[7]);
    TRANSPOSE_4X4!(in_[9], in_[11], in_[13], in_[15], out[9], out[11], out[13], out[15]);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn half_btf_0_val_sse4_1(w0: __m128i, n0: __m128i, rounding: __m128i, bit: i32) -> __m128i {
    let mut x = _mm_mullo_epi32(w0, n0);
    x = _mm_add_epi32(x, rounding);
    _mm_sra_epi32(x, _mm_cvtsi32_si128(bit))
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn half_btf_val_sse4_1(
    w0: __m128i,
    n0: __m128i,
    w1: __m128i,
    n1: __m128i,
    rounding: __m128i,
    bit: i32,
) -> __m128i {
    let mut x = _mm_mullo_epi32(w0, n0);
    let y = _mm_mullo_epi32(w1, n1);
    x = _mm_add_epi32(x, y);
    x = _mm_add_epi32(x, rounding);
    _mm_sra_epi32(x, _mm_cvtsi32_si128(bit))
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_get_recon_8x8_sse4_1(pred: __m128i, res0: __m128i, res1: __m128i, bd: i32) -> __m128i {
    let mut x0: __m128i = _mm_cvtepi16_epi32(pred);
    let mut x1: __m128i = _mm_cvtepi16_epi32(_mm_srli_si128::<8>(pred));
    let min_clip_val: __m128i = _mm_setzero_si128();
    let max_clip_val: __m128i = _mm_set1_epi32((1 << bd) - 1);
    x0 = _mm_add_epi32(res0, x0);
    x1 = _mm_add_epi32(res1, x1);
    x0 = _mm_max_epi32(x0, min_clip_val);
    x0 = _mm_min_epi32(x0, max_clip_val);
    x1 = _mm_max_epi32(x1, min_clip_val);
    x1 = _mm_min_epi32(x1, max_clip_val);
    _mm_packus_epi32(x0, x1)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn highbd_get_recon_4xn_sse4_1(pred: __m128i, res0: __m128i, bd: i32) -> __m128i {
    let mut x0: __m128i = _mm_cvtepi16_epi32(pred);
    x0 = _mm_add_epi32(res0, x0);
    x0 = _mm_packus_epi32(x0, x0);
    highbd_clamp_epi16(x0, bd)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn get_recon_8x8(
    pred: __m128i,
    mut res_lo: __m128i,
    mut res_hi: __m128i,
    fliplr: i32,
    bd: i32,
) -> __m128i {
    let zero: __m128i = _mm_setzero_si128();
    let mut x0 = _mm_unpacklo_epi16(pred, zero);
    let mut x1 = _mm_unpackhi_epi16(pred, zero);

    if fliplr != 0 {
        res_lo = _mm_shuffle_epi32::<0x1B>(res_lo);
        res_hi = _mm_shuffle_epi32::<0x1B>(res_hi);
        x0 = _mm_add_epi32(res_hi, x0);
        x1 = _mm_add_epi32(res_lo, x1);
    } else {
        x0 = _mm_add_epi32(res_lo, x0);
        x1 = _mm_add_epi32(res_hi, x1);
    }

    x0 = _mm_packus_epi32(x0, x1);
    highbd_clamp_epi16(x0, bd)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn addsub_sse4_1(
    in0: __m128i,
    in1: __m128i,
    clamp_lo: __m128i,
    clamp_hi: __m128i,
) -> (__m128i, __m128i) {
    let mut a0 = _mm_add_epi32(in0, in1);
    let mut a1 = _mm_sub_epi32(in0, in1);

    a0 = _mm_max_epi32(a0, clamp_lo);
    a0 = _mm_min_epi32(a0, clamp_hi);
    a1 = _mm_max_epi32(a1, clamp_lo);
    a1 = _mm_min_epi32(a1, clamp_hi);

    (a0, a1)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn shift_and_clamp_sse4_1(
    in0: __m128i,
    in1: __m128i,
    clamp_lo: __m128i,
    clamp_hi: __m128i,
    shift: i32,
) -> (__m128i, __m128i) {
    let offset: __m128i = _mm_set1_epi32((1 << shift) >> 1);
    let mut in0_w_offset: __m128i = _mm_add_epi32(in0, offset);
    let mut in1_w_offset: __m128i = _mm_add_epi32(in1, offset);

    let shift_v = _mm_cvtsi32_si128(shift);
    in0_w_offset = _mm_sra_epi32(in0_w_offset, shift_v);
    in1_w_offset = _mm_sra_epi32(in1_w_offset, shift_v);

    in0_w_offset = _mm_max_epi32(in0_w_offset, clamp_lo);
    in0_w_offset = _mm_min_epi32(in0_w_offset, clamp_hi);
    in1_w_offset = _mm_max_epi32(in1_w_offset, clamp_lo);
    in1_w_offset = _mm_min_epi32(in1_w_offset, clamp_hi);

    (in0_w_offset, in1_w_offset)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn neg_shift_sse4_1(
    in0: __m128i,
    in1: __m128i,
    clamp_lo: __m128i,
    clamp_hi: __m128i,
    shift: i32,
) -> (__m128i, __m128i) {
    let offset: __m128i = _mm_set1_epi32((1 << shift) >> 1);
    let mut a0: __m128i = _mm_add_epi32(offset, in0);
    let mut a1: __m128i = _mm_sub_epi32(offset, in1);

    let shift_v = _mm_cvtsi32_si128(shift);
    a0 = _mm_sra_epi32(a0, shift_v);
    a1 = _mm_sra_epi32(a1, shift_v);

    a0 = _mm_max_epi32(a0, clamp_lo);
    a0 = _mm_min_epi32(a0, clamp_hi);
    a1 = _mm_max_epi32(a1, clamp_lo);
    a1 = _mm_min_epi32(a1, clamp_hi);

    (a0, a1)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn iwht4x4_16_core_sse4_1(mut op: [__m128i; 4]) -> [__m128i; 2] {
    // Shift before-hand.
    op[0] = _mm_srai_epi32::<UNIT_QUANT_SHIFT>(op[0]);
    op[1] = _mm_srai_epi32::<UNIT_QUANT_SHIFT>(op[1]);
    op[2] = _mm_srai_epi32::<UNIT_QUANT_SHIFT>(op[2]);
    op[3] = _mm_srai_epi32::<UNIT_QUANT_SHIFT>(op[3]);

    for i in 0..2 {
        let mut a1: __m128i = op[0];
        let mut c1: __m128i = op[1];
        let mut d1: __m128i = op[2];
        let mut b1: __m128i = op[3];
        a1 = _mm_add_epi32(a1, c1); // a1 += c1
        d1 = _mm_sub_epi32(d1, b1); // d1 -= b1
        let mut e1: __m128i = _mm_sub_epi32(a1, d1); // e1 = (a1 - d1) >> 1
        e1 = _mm_srai_epi32::<1>(e1);
        b1 = _mm_sub_epi32(e1, b1); // b1 = e1 - b1
        c1 = _mm_sub_epi32(e1, c1); // c1 = e1 - c1
        a1 = _mm_sub_epi32(a1, b1); // a1 -= b1
        d1 = _mm_add_epi32(d1, c1); // d1 += c1

        op[0] = a1;
        op[1] = b1;
        op[2] = c1;
        op[3] = d1;
        if i == 0 {
            transpose_32bit_4x4_in_place(&mut op);
        }
    }

    // Convert to int16_t. The C code checks that we are in range.
    [_mm_packs_epi32(op[0], op[1]), _mm_packs_epi32(op[2], op[3])]
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn recon_4x4_sse4_1(
    in_: &mut [__m128i; 4],
    pred: [__m128i; 4],
    fliplr: i32,
    flipud: i32,
    shift: i32,
    bd: i32,
) -> [__m128i; 4] {
    let zero: __m128i = _mm_setzero_si128();
    round_shift_n_sse4_1(in_, shift);

    let v0 = _mm_unpacklo_epi16(pred[0], zero);
    let v1 = _mm_unpacklo_epi16(pred[1], zero);
    let v2 = _mm_unpacklo_epi16(pred[2], zero);
    let v3 = _mm_unpacklo_epi16(pred[3], zero);

    if fliplr != 0 {
        in_[0] = _mm_shuffle_epi32::<0x1B>(in_[0]);
        in_[1] = _mm_shuffle_epi32::<0x1B>(in_[1]);
        in_[2] = _mm_shuffle_epi32::<0x1B>(in_[2]);
        in_[3] = _mm_shuffle_epi32::<0x1B>(in_[3]);
    }

    let (u0, u1, u2, u3) = if flipud != 0 {
        (
            _mm_add_epi32(in_[3], v0),
            _mm_add_epi32(in_[2], v1),
            _mm_add_epi32(in_[1], v2),
            _mm_add_epi32(in_[0], v3),
        )
    } else {
        (
            _mm_add_epi32(in_[0], v0),
            _mm_add_epi32(in_[1], v1),
            _mm_add_epi32(in_[2], v2),
            _mm_add_epi32(in_[3], v3),
        )
    };

    let p0 = highbd_clamp_epi16(_mm_packus_epi32(u0, u1), bd);
    let p2 = highbd_clamp_epi16(_mm_packus_epi32(u2, u3), bd);

    [
        _mm_unpacklo_epi64(p0, p0),
        _mm_unpackhi_epi64(p0, p0),
        _mm_unpacklo_epi64(p2, p2),
        _mm_unpackhi_epi64(p2, p2),
    ]
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn recon_8x8_sse4_1(
    in_: &mut [__m128i; 16],
    pred: [__m128i; 8],
    fliplr: i32,
    flipud: i32,
    shift: i32,
    bd: i32,
) -> [__m128i; 8] {
    round_shift_n_sse4_1(in_, shift);
    if flipud != 0 {
        [
            get_recon_8x8(pred[0], in_[14], in_[15], fliplr, bd),
            get_recon_8x8(pred[1], in_[12], in_[13], fliplr, bd),
            get_recon_8x8(pred[2], in_[10], in_[11], fliplr, bd),
            get_recon_8x8(pred[3], in_[8], in_[9], fliplr, bd),
            get_recon_8x8(pred[4], in_[6], in_[7], fliplr, bd),
            get_recon_8x8(pred[5], in_[4], in_[5], fliplr, bd),
            get_recon_8x8(pred[6], in_[2], in_[3], fliplr, bd),
            get_recon_8x8(pred[7], in_[0], in_[1], fliplr, bd),
        ]
    } else {
        [
            get_recon_8x8(pred[0], in_[0], in_[1], fliplr, bd),
            get_recon_8x8(pred[1], in_[2], in_[3], fliplr, bd),
            get_recon_8x8(pred[2], in_[4], in_[5], fliplr, bd),
            get_recon_8x8(pred[3], in_[6], in_[7], fliplr, bd),
            get_recon_8x8(pred[4], in_[8], in_[9], fliplr, bd),
            get_recon_8x8(pred[5], in_[10], in_[11], fliplr, bd),
            get_recon_8x8(pred[6], in_[12], in_[13], fliplr, bd),
            get_recon_8x8(pred[7], in_[14], in_[15], fliplr, bd),
        ]
    }
}

// SAFETY: caller guarantees `output` points to `height` readable and writable
// rows of 4 initialized `u16` pixels spaced by `stride` elements (which may be
// negative), and `in_.len() >= height`.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn highbd_write_buffer_4xn_sse4_1(
    in_: &[__m128i],
    output: *mut u16,
    stride: isize,
    flipud: i32,
    height: usize,
    bd: i32,
) {
    let in_ = &in_[..height];
    for i in 0..height {
        let j = if flipud != 0 { height - 1 - i } else { i };
        let row_ptr = output.offset((i as isize) * stride);
        let v: __m128i = _mm_loadl_epi64(row_ptr as *const __m128i);
        let u: __m128i = highbd_get_recon_4xn_sse4_1(v, in_[j], bd);
        _mm_storel_epi64(row_ptr as *mut __m128i, u);
    }
}

// SAFETY: caller guarantees `output` points to `height` readable and writable
// rows of 8 initialized `u16` pixels spaced by `stride` elements (which may be
// negative), and `in_.len() >= 2 * height`.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn highbd_write_buffer_8xn_sse4_1(
    in_: &[__m128i],
    output: *mut u16,
    stride: isize,
    flipud: i32,
    height: usize,
    bd: i32,
) {
    let in_ = &in_[..height * 2];
    for i in 0..height {
        let j = if flipud != 0 { height - 1 - i } else { i };
        let row_ptr = output.offset((i as isize) * stride);
        let v: __m128i = _mm_loadu_si128(row_ptr as *const __m128i);
        let u: __m128i = highbd_get_recon_8x8_sse4_1(v, in_[j], in_[j + height], bd);
        _mm_storeu_si128(row_ptr as *mut __m128i, u);
    }
}

// SAFETY: caller guarantees `in_` points to `out.len()` readable strips of 4
// initialized `i32` coefficients spaced by `stride` elements.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_32bit_input(in_: *const i32, stride: isize, out: &mut [__m128i]) {
    for (i, dst) in out.iter_mut().enumerate() {
        *dst = _mm_loadu_si128(in_.offset((i as isize) * stride) as *const __m128i);
    }
}

// SAFETY: caller guarantees `coeff` points to 16 initialized `i32` coefficients.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_4x4(coeff: *const i32) -> [__m128i; 4] {
    [
        _mm_loadu_si128(coeff.add(0) as *const __m128i),
        _mm_loadu_si128(coeff.add(4) as *const __m128i),
        _mm_loadu_si128(coeff.add(8) as *const __m128i),
        _mm_loadu_si128(coeff.add(12) as *const __m128i),
    ]
}

// SAFETY: caller guarantees `coeff` points to 64 initialized `i32` coefficients.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_8x8(coeff: *const i32) -> [__m128i; 16] {
    [
        _mm_loadu_si128(coeff.add(0) as *const __m128i),
        _mm_loadu_si128(coeff.add(4) as *const __m128i),
        _mm_loadu_si128(coeff.add(8) as *const __m128i),
        _mm_loadu_si128(coeff.add(12) as *const __m128i),
        _mm_loadu_si128(coeff.add(16) as *const __m128i),
        _mm_loadu_si128(coeff.add(20) as *const __m128i),
        _mm_loadu_si128(coeff.add(24) as *const __m128i),
        _mm_loadu_si128(coeff.add(28) as *const __m128i),
        _mm_loadu_si128(coeff.add(32) as *const __m128i),
        _mm_loadu_si128(coeff.add(36) as *const __m128i),
        _mm_loadu_si128(coeff.add(40) as *const __m128i),
        _mm_loadu_si128(coeff.add(44) as *const __m128i),
        _mm_loadu_si128(coeff.add(48) as *const __m128i),
        _mm_loadu_si128(coeff.add(52) as *const __m128i),
        _mm_loadu_si128(coeff.add(56) as *const __m128i),
        _mm_loadu_si128(coeff.add(60) as *const __m128i),
    ]
}

// SAFETY: caller guarantees `output` points to 4 readable and writable rows of
// 4 initialized `u16` pixels spaced by `stride` elements (which may be negative).
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn write_buffer_4x4(
    in_: &mut [__m128i; 4],
    output: *mut u16,
    stride: isize,
    fliplr: i32,
    flipud: i32,
    shift: i32,
    bd: i32,
) {
    let pred = [
        _mm_loadl_epi64(output.offset(0 * stride) as *const __m128i),
        _mm_loadl_epi64(output.offset(1 * stride) as *const __m128i),
        _mm_loadl_epi64(output.offset(2 * stride) as *const __m128i),
        _mm_loadl_epi64(output.offset(3 * stride) as *const __m128i),
    ];
    let out = recon_4x4_sse4_1(in_, pred, fliplr, flipud, shift, bd);
    _mm_storel_epi64(output.offset(0 * stride) as *mut __m128i, out[0]);
    _mm_storel_epi64(output.offset(1 * stride) as *mut __m128i, out[1]);
    _mm_storel_epi64(output.offset(2 * stride) as *mut __m128i, out[2]);
    _mm_storel_epi64(output.offset(3 * stride) as *mut __m128i, out[3]);
}

// SAFETY: caller guarantees `output` points to 8 readable and writable rows of
// 8 initialized `u16` pixels spaced by `stride` elements (which may be negative).
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn write_buffer_8x8(
    in_: &mut [__m128i; 16],
    output: *mut u16,
    stride: isize,
    fliplr: i32,
    flipud: i32,
    shift: i32,
    bd: i32,
) {
    let pred = [
        _mm_loadu_si128(output.offset(0 * stride) as *const __m128i),
        _mm_loadu_si128(output.offset(1 * stride) as *const __m128i),
        _mm_loadu_si128(output.offset(2 * stride) as *const __m128i),
        _mm_loadu_si128(output.offset(3 * stride) as *const __m128i),
        _mm_loadu_si128(output.offset(4 * stride) as *const __m128i),
        _mm_loadu_si128(output.offset(5 * stride) as *const __m128i),
        _mm_loadu_si128(output.offset(6 * stride) as *const __m128i),
        _mm_loadu_si128(output.offset(7 * stride) as *const __m128i),
    ];
    let out = recon_8x8_sse4_1(in_, pred, fliplr, flipud, shift, bd);
    _mm_storeu_si128(output.offset(0 * stride) as *mut __m128i, out[0]);
    _mm_storeu_si128(output.offset(1 * stride) as *mut __m128i, out[1]);
    _mm_storeu_si128(output.offset(2 * stride) as *mut __m128i, out[2]);
    _mm_storeu_si128(output.offset(3 * stride) as *mut __m128i, out[3]);
    _mm_storeu_si128(output.offset(4 * stride) as *mut __m128i, out[4]);
    _mm_storeu_si128(output.offset(5 * stride) as *mut __m128i, out[5]);
    _mm_storeu_si128(output.offset(6 * stride) as *mut __m128i, out[6]);
    _mm_storeu_si128(output.offset(7 * stride) as *mut __m128i, out[7]);
}

// SAFETY: caller guarantees `input` points to 16 initialized `tran_low_t`
// coefficients and `dest8` is a `CONVERT_TO_BYTEPTR`-encoded pointer to 4
// initialized readable and writable rows of 4 `u16` pixels spaced by `stride`
// elements (which may be negative) not overlapping `input`.
#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_highbd_iwht4x4_16_add_sse4_1(
    input: *const tran_low_t,
    dest8: *mut u8,
    stride: i32,
    bd: i32,
) {
    // 4-point reversible, orthonormal inverse Walsh-Hadamard in 3.5 adds,
    // 0.5 shifts per pixel.
    let dest: *mut u16 = CONVERT_TO_SHORTPTR(dest8);
    let stride = stride as isize;
    let packed = iwht4x4_16_core_sse4_1(load_buffer_4x4(input));

    // Load uint16_t.
    let tmp0 = _mm_loadl_epi64(dest.offset(0 * stride) as *const __m128i);
    let tmp1 = _mm_loadl_epi64(dest.offset(1 * stride) as *const __m128i);
    let mut dst0 = _mm_unpacklo_epi64(tmp0, tmp1);
    let tmp2 = _mm_loadl_epi64(dest.offset(2 * stride) as *const __m128i);
    let tmp3 = _mm_loadl_epi64(dest.offset(3 * stride) as *const __m128i);
    let mut dst1 = _mm_unpacklo_epi64(tmp2, tmp3);

    // Add to the previous results and clamp.
    dst0 = highbd_clamp_epi16(_mm_add_epi16(dst0, packed[0]), bd);
    dst1 = highbd_clamp_epi16(_mm_add_epi16(dst1, packed[1]), bd);

    // Store.
    _mm_storel_epi64(dest.offset(0 * stride) as *mut __m128i, dst0);
    dst0 = _mm_srli_si128::<8>(dst0);
    _mm_storel_epi64(dest.offset(1 * stride) as *mut __m128i, dst0);
    _mm_storel_epi64(dest.offset(2 * stride) as *mut __m128i, dst1);
    dst1 = _mm_srli_si128::<8>(dst1);
    _mm_storel_epi64(dest.offset(3 * stride) as *mut __m128i, dst1);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct32_stage4_sse4_1(
    bf1: &mut [__m128i; 32],
    mut cospim8: __m128i,
    mut cospi56: __m128i,
    mut cospi8: __m128i,
    mut cospim56: __m128i,
    mut cospim40: __m128i,
    mut cospi24: __m128i,
    mut cospi40: __m128i,
    mut cospim24: __m128i,
    mut rounding: __m128i,
    mut bit: i32,
) {
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    temp1 = half_btf_val_sse4_1(cospim8, bf1[17], cospi56, bf1[30], rounding, bit);
    bf1[30] = half_btf_val_sse4_1(cospi56, bf1[17], cospi8, bf1[30], rounding, bit);
    bf1[17] = temp1;

    temp2 = half_btf_val_sse4_1(cospim56, bf1[18], cospim8, bf1[29], rounding, bit);
    bf1[29] = half_btf_val_sse4_1(cospim8, bf1[18], cospi56, bf1[29], rounding, bit);
    bf1[18] = temp2;

    temp1 = half_btf_val_sse4_1(cospim40, bf1[21], cospi24, bf1[26], rounding, bit);
    bf1[26] = half_btf_val_sse4_1(cospi24, bf1[21], cospi40, bf1[26], rounding, bit);
    bf1[21] = temp1;

    temp2 = half_btf_val_sse4_1(cospim24, bf1[22], cospim40, bf1[25], rounding, bit);
    bf1[25] = half_btf_val_sse4_1(cospim40, bf1[22], cospi24, bf1[25], rounding, bit);
    bf1[22] = temp2;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct32_stage5_sse4_1(
    bf1: &mut [__m128i; 32],
    mut cospim16: __m128i,
    mut cospi48: __m128i,
    mut cospi16: __m128i,
    mut cospim48: __m128i,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
    mut rounding: __m128i,
    mut bit: i32,
) {
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    temp1 = half_btf_val_sse4_1(cospim16, bf1[9], cospi48, bf1[14], rounding, bit);
    bf1[14] = half_btf_val_sse4_1(cospi48, bf1[9], cospi16, bf1[14], rounding, bit);
    bf1[9] = temp1;

    temp2 = half_btf_val_sse4_1(cospim48, bf1[10], cospim16, bf1[13], rounding, bit);
    bf1[13] = half_btf_val_sse4_1(cospim16, bf1[10], cospi48, bf1[13], rounding, bit);
    bf1[10] = temp2;

    (bf1[16], bf1[19]) = addsub_sse4_1(bf1[16], bf1[19], clamp_lo, clamp_hi);
    (bf1[17], bf1[18]) = addsub_sse4_1(bf1[17], bf1[18], clamp_lo, clamp_hi);
    (bf1[23], bf1[20]) = addsub_sse4_1(bf1[23], bf1[20], clamp_lo, clamp_hi);
    (bf1[22], bf1[21]) = addsub_sse4_1(bf1[22], bf1[21], clamp_lo, clamp_hi);
    (bf1[24], bf1[27]) = addsub_sse4_1(bf1[24], bf1[27], clamp_lo, clamp_hi);
    (bf1[25], bf1[26]) = addsub_sse4_1(bf1[25], bf1[26], clamp_lo, clamp_hi);
    (bf1[31], bf1[28]) = addsub_sse4_1(bf1[31], bf1[28], clamp_lo, clamp_hi);
    (bf1[30], bf1[29]) = addsub_sse4_1(bf1[30], bf1[29], clamp_lo, clamp_hi);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct32_stage6_sse4_1(
    bf1: &mut [__m128i; 32],
    mut cospim32: __m128i,
    mut cospi32: __m128i,
    mut cospim16: __m128i,
    mut cospi48: __m128i,
    mut cospi16: __m128i,
    mut cospim48: __m128i,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
    mut rounding: __m128i,
    mut bit: i32,
) {
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    temp1 = half_btf_val_sse4_1(cospim32, bf1[5], cospi32, bf1[6], rounding, bit);
    bf1[6] = half_btf_val_sse4_1(cospi32, bf1[5], cospi32, bf1[6], rounding, bit);
    bf1[5] = temp1;

    (bf1[8], bf1[11]) = addsub_sse4_1(bf1[8], bf1[11], clamp_lo, clamp_hi);
    (bf1[9], bf1[10]) = addsub_sse4_1(bf1[9], bf1[10], clamp_lo, clamp_hi);
    (bf1[15], bf1[12]) = addsub_sse4_1(bf1[15], bf1[12], clamp_lo, clamp_hi);
    (bf1[14], bf1[13]) = addsub_sse4_1(bf1[14], bf1[13], clamp_lo, clamp_hi);

    temp1 = half_btf_val_sse4_1(cospim16, bf1[18], cospi48, bf1[29], rounding, bit);
    bf1[29] = half_btf_val_sse4_1(cospi48, bf1[18], cospi16, bf1[29], rounding, bit);
    bf1[18] = temp1;
    temp2 = half_btf_val_sse4_1(cospim16, bf1[19], cospi48, bf1[28], rounding, bit);
    bf1[28] = half_btf_val_sse4_1(cospi48, bf1[19], cospi16, bf1[28], rounding, bit);
    bf1[19] = temp2;
    temp1 = half_btf_val_sse4_1(cospim48, bf1[20], cospim16, bf1[27], rounding, bit);
    bf1[27] = half_btf_val_sse4_1(cospim16, bf1[20], cospi48, bf1[27], rounding, bit);
    bf1[20] = temp1;
    temp2 = half_btf_val_sse4_1(cospim48, bf1[21], cospim16, bf1[26], rounding, bit);
    bf1[26] = half_btf_val_sse4_1(cospim16, bf1[21], cospi48, bf1[26], rounding, bit);
    bf1[21] = temp2;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct32_stage7_sse4_1(
    bf1: &mut [__m128i; 32],
    mut cospim32: __m128i,
    mut cospi32: __m128i,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
    mut rounding: __m128i,
    mut bit: i32,
) {
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    (bf1[0], bf1[7]) = addsub_sse4_1(bf1[0], bf1[7], clamp_lo, clamp_hi);
    (bf1[1], bf1[6]) = addsub_sse4_1(bf1[1], bf1[6], clamp_lo, clamp_hi);
    (bf1[2], bf1[5]) = addsub_sse4_1(bf1[2], bf1[5], clamp_lo, clamp_hi);
    (bf1[3], bf1[4]) = addsub_sse4_1(bf1[3], bf1[4], clamp_lo, clamp_hi);

    temp1 = half_btf_val_sse4_1(cospim32, bf1[10], cospi32, bf1[13], rounding, bit);
    bf1[13] = half_btf_val_sse4_1(cospi32, bf1[10], cospi32, bf1[13], rounding, bit);
    bf1[10] = temp1;
    temp2 = half_btf_val_sse4_1(cospim32, bf1[11], cospi32, bf1[12], rounding, bit);
    bf1[12] = half_btf_val_sse4_1(cospi32, bf1[11], cospi32, bf1[12], rounding, bit);
    bf1[11] = temp2;

    (bf1[16], bf1[23]) = addsub_sse4_1(bf1[16], bf1[23], clamp_lo, clamp_hi);
    (bf1[17], bf1[22]) = addsub_sse4_1(bf1[17], bf1[22], clamp_lo, clamp_hi);
    (bf1[18], bf1[21]) = addsub_sse4_1(bf1[18], bf1[21], clamp_lo, clamp_hi);
    (bf1[19], bf1[20]) = addsub_sse4_1(bf1[19], bf1[20], clamp_lo, clamp_hi);
    (bf1[31], bf1[24]) = addsub_sse4_1(bf1[31], bf1[24], clamp_lo, clamp_hi);
    (bf1[30], bf1[25]) = addsub_sse4_1(bf1[30], bf1[25], clamp_lo, clamp_hi);
    (bf1[29], bf1[26]) = addsub_sse4_1(bf1[29], bf1[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[27]) = addsub_sse4_1(bf1[28], bf1[27], clamp_lo, clamp_hi);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct32_stage8_sse4_1(
    bf1: &mut [__m128i; 32],
    mut cospim32: __m128i,
    mut cospi32: __m128i,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
    mut rounding: __m128i,
    mut bit: i32,
) {
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    (bf1[0], bf1[15]) = addsub_sse4_1(bf1[0], bf1[15], clamp_lo, clamp_hi);
    (bf1[1], bf1[14]) = addsub_sse4_1(bf1[1], bf1[14], clamp_lo, clamp_hi);
    (bf1[2], bf1[13]) = addsub_sse4_1(bf1[2], bf1[13], clamp_lo, clamp_hi);
    (bf1[3], bf1[12]) = addsub_sse4_1(bf1[3], bf1[12], clamp_lo, clamp_hi);
    (bf1[4], bf1[11]) = addsub_sse4_1(bf1[4], bf1[11], clamp_lo, clamp_hi);
    (bf1[5], bf1[10]) = addsub_sse4_1(bf1[5], bf1[10], clamp_lo, clamp_hi);
    (bf1[6], bf1[9]) = addsub_sse4_1(bf1[6], bf1[9], clamp_lo, clamp_hi);
    (bf1[7], bf1[8]) = addsub_sse4_1(bf1[7], bf1[8], clamp_lo, clamp_hi);

    temp1 = half_btf_val_sse4_1(cospim32, bf1[20], cospi32, bf1[27], rounding, bit);
    bf1[27] = half_btf_val_sse4_1(cospi32, bf1[20], cospi32, bf1[27], rounding, bit);
    bf1[20] = temp1;
    temp2 = half_btf_val_sse4_1(cospim32, bf1[21], cospi32, bf1[26], rounding, bit);
    bf1[26] = half_btf_val_sse4_1(cospi32, bf1[21], cospi32, bf1[26], rounding, bit);
    bf1[21] = temp2;
    temp1 = half_btf_val_sse4_1(cospim32, bf1[22], cospi32, bf1[25], rounding, bit);
    bf1[25] = half_btf_val_sse4_1(cospi32, bf1[22], cospi32, bf1[25], rounding, bit);
    bf1[22] = temp1;
    temp2 = half_btf_val_sse4_1(cospim32, bf1[23], cospi32, bf1[24], rounding, bit);
    bf1[24] = half_btf_val_sse4_1(cospi32, bf1[23], cospi32, bf1[24], rounding, bit);
    bf1[23] = temp2;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct32_stage9_sse4_1(
    bf1: &[__m128i; 32],
    out: &mut [__m128i; 32],
    mut do_cols: i32,
    mut bd: i32,
    mut out_shift: i32,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
) {
    (out[0], out[31]) = addsub_sse4_1(bf1[0], bf1[31], clamp_lo, clamp_hi);
    (out[1], out[30]) = addsub_sse4_1(bf1[1], bf1[30], clamp_lo, clamp_hi);
    (out[2], out[29]) = addsub_sse4_1(bf1[2], bf1[29], clamp_lo, clamp_hi);
    (out[3], out[28]) = addsub_sse4_1(bf1[3], bf1[28], clamp_lo, clamp_hi);
    (out[4], out[27]) = addsub_sse4_1(bf1[4], bf1[27], clamp_lo, clamp_hi);
    (out[5], out[26]) = addsub_sse4_1(bf1[5], bf1[26], clamp_lo, clamp_hi);
    (out[6], out[25]) = addsub_sse4_1(bf1[6], bf1[25], clamp_lo, clamp_hi);
    (out[7], out[24]) = addsub_sse4_1(bf1[7], bf1[24], clamp_lo, clamp_hi);
    (out[8], out[23]) = addsub_sse4_1(bf1[8], bf1[23], clamp_lo, clamp_hi);
    (out[9], out[22]) = addsub_sse4_1(bf1[9], bf1[22], clamp_lo, clamp_hi);
    (out[10], out[21]) = addsub_sse4_1(bf1[10], bf1[21], clamp_lo, clamp_hi);
    (out[11], out[20]) = addsub_sse4_1(bf1[11], bf1[20], clamp_lo, clamp_hi);
    (out[12], out[19]) = addsub_sse4_1(bf1[12], bf1[19], clamp_lo, clamp_hi);
    (out[13], out[18]) = addsub_sse4_1(bf1[13], bf1[18], clamp_lo, clamp_hi);
    (out[14], out[17]) = addsub_sse4_1(bf1[14], bf1[17], clamp_lo, clamp_hi);
    (out[15], out[16]) = addsub_sse4_1(bf1[15], bf1[16], clamp_lo, clamp_hi);

    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
        round_shift_n_sse4_1(out, out_shift);
        highbd_clamp_epi32_sse4_1(out, clamp_lo_out, clamp_hi_out);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct64_stage8_sse4_1(
    u: &mut [__m128i; 64],
    mut cospim32: __m128i,
    mut cospi32: __m128i,
    mut cospim16: __m128i,
    mut cospi48: __m128i,
    mut cospi16: __m128i,
    mut cospim48: __m128i,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
    mut rnding: __m128i,
    mut bit: i32,
) {
    let mut i: i32 = 0;
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    let mut temp3: __m128i;
    let mut temp4: __m128i;
    temp1 = half_btf_val_sse4_1(cospim32, u[10], cospi32, u[13], rnding, bit);
    u[13] = half_btf_val_sse4_1(cospi32, u[10], cospi32, u[13], rnding, bit);
    u[10] = temp1;
    temp2 = half_btf_val_sse4_1(cospim32, u[11], cospi32, u[12], rnding, bit);
    u[12] = half_btf_val_sse4_1(cospi32, u[11], cospi32, u[12], rnding, bit);
    u[11] = temp2;

    for i in 16..20 {
        (u[i as usize], u[(i ^ 7) as usize]) = addsub_sse4_1(u[i as usize], u[(i ^ 7) as usize], clamp_lo, clamp_hi);
        (u[(i ^ 15) as usize], u[(i ^ 8) as usize]) = addsub_sse4_1(u[(i ^ 15) as usize], u[(i ^ 8) as usize], clamp_lo, clamp_hi);
    }

    temp1 = half_btf_val_sse4_1(cospim16, u[36], cospi48, u[59], rnding, bit);
    temp2 = half_btf_val_sse4_1(cospim16, u[37], cospi48, u[58], rnding, bit);
    temp3 = half_btf_val_sse4_1(cospim16, u[38], cospi48, u[57], rnding, bit);
    temp4 = half_btf_val_sse4_1(cospim16, u[39], cospi48, u[56], rnding, bit);
    u[56] = half_btf_val_sse4_1(cospi48, u[39], cospi16, u[56], rnding, bit);
    u[57] = half_btf_val_sse4_1(cospi48, u[38], cospi16, u[57], rnding, bit);
    u[58] = half_btf_val_sse4_1(cospi48, u[37], cospi16, u[58], rnding, bit);
    u[59] = half_btf_val_sse4_1(cospi48, u[36], cospi16, u[59], rnding, bit);
    u[36] = temp1;
    u[37] = temp2;
    u[38] = temp3;
    u[39] = temp4;

    temp1 = half_btf_val_sse4_1(cospim48, u[40], cospim16, u[55], rnding, bit);
    temp2 = half_btf_val_sse4_1(cospim48, u[41], cospim16, u[54], rnding, bit);
    temp3 = half_btf_val_sse4_1(cospim48, u[42], cospim16, u[53], rnding, bit);
    temp4 = half_btf_val_sse4_1(cospim48, u[43], cospim16, u[52], rnding, bit);
    u[52] = half_btf_val_sse4_1(cospim16, u[43], cospi48, u[52], rnding, bit);
    u[53] = half_btf_val_sse4_1(cospim16, u[42], cospi48, u[53], rnding, bit);
    u[54] = half_btf_val_sse4_1(cospim16, u[41], cospi48, u[54], rnding, bit);
    u[55] = half_btf_val_sse4_1(cospim16, u[40], cospi48, u[55], rnding, bit);
    u[40] = temp1;
    u[41] = temp2;
    u[42] = temp3;
    u[43] = temp4;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct64_stage9_sse4_1(
    u: &mut [__m128i; 64],
    mut cospim32: __m128i,
    mut cospi32: __m128i,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
    mut rnding: __m128i,
    mut bit: i32,
) {
    let mut i: i32 = 0;
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    let mut temp3: __m128i;
    let mut temp4: __m128i;
    for i in 0..8 {
        (u[i as usize], u[(15 - i) as usize]) = addsub_sse4_1(u[i as usize], u[(15 - i) as usize], clamp_lo, clamp_hi);
    }

    temp1 = half_btf_val_sse4_1(cospim32, u[20], cospi32, u[27], rnding, bit);
    temp2 = half_btf_val_sse4_1(cospim32, u[21], cospi32, u[26], rnding, bit);
    temp3 = half_btf_val_sse4_1(cospim32, u[22], cospi32, u[25], rnding, bit);
    temp4 = half_btf_val_sse4_1(cospim32, u[23], cospi32, u[24], rnding, bit);
    u[24] = half_btf_val_sse4_1(cospi32, u[23], cospi32, u[24], rnding, bit);
    u[25] = half_btf_val_sse4_1(cospi32, u[22], cospi32, u[25], rnding, bit);
    u[26] = half_btf_val_sse4_1(cospi32, u[21], cospi32, u[26], rnding, bit);
    u[27] = half_btf_val_sse4_1(cospi32, u[20], cospi32, u[27], rnding, bit);
    u[20] = temp1;
    u[21] = temp2;
    u[22] = temp3;
    u[23] = temp4;
    for i in 32..40 {
        (u[i as usize], u[(i ^ 15) as usize]) = addsub_sse4_1(u[i as usize], u[(i ^ 15) as usize], clamp_lo, clamp_hi);
    }

    for i in 48..56 {
        (u[(i ^ 15) as usize], u[i as usize]) = addsub_sse4_1(u[(i ^ 15) as usize], u[i as usize], clamp_lo, clamp_hi);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct64_stage10_sse4_1(
    u: &mut [__m128i; 64],
    mut cospim32: __m128i,
    mut cospi32: __m128i,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
    mut rnding: __m128i,
    mut bit: i32,
) {
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    let mut temp3: __m128i;
    let mut temp4: __m128i;
    for i in 0..16 {
        (u[i as usize], u[(31 - i) as usize]) = addsub_sse4_1(u[i as usize], u[(31 - i) as usize], clamp_lo, clamp_hi);
    }

    temp1 = half_btf_val_sse4_1(cospim32, u[40], cospi32, u[55], rnding, bit);
    temp2 = half_btf_val_sse4_1(cospim32, u[41], cospi32, u[54], rnding, bit);
    temp3 = half_btf_val_sse4_1(cospim32, u[42], cospi32, u[53], rnding, bit);
    temp4 = half_btf_val_sse4_1(cospim32, u[43], cospi32, u[52], rnding, bit);
    u[52] = half_btf_val_sse4_1(cospi32, u[43], cospi32, u[52], rnding, bit);
    u[53] = half_btf_val_sse4_1(cospi32, u[42], cospi32, u[53], rnding, bit);
    u[54] = half_btf_val_sse4_1(cospi32, u[41], cospi32, u[54], rnding, bit);
    u[55] = half_btf_val_sse4_1(cospi32, u[40], cospi32, u[55], rnding, bit);
    u[40] = temp1;
    u[41] = temp2;
    u[42] = temp3;
    u[43] = temp4;

    temp1 = half_btf_val_sse4_1(cospim32, u[44], cospi32, u[51], rnding, bit);
    temp2 = half_btf_val_sse4_1(cospim32, u[45], cospi32, u[50], rnding, bit);
    temp3 = half_btf_val_sse4_1(cospim32, u[46], cospi32, u[49], rnding, bit);
    temp4 = half_btf_val_sse4_1(cospim32, u[47], cospi32, u[48], rnding, bit);
    u[48] = half_btf_val_sse4_1(cospi32, u[47], cospi32, u[48], rnding, bit);
    u[49] = half_btf_val_sse4_1(cospi32, u[46], cospi32, u[49], rnding, bit);
    u[50] = half_btf_val_sse4_1(cospi32, u[45], cospi32, u[50], rnding, bit);
    u[51] = half_btf_val_sse4_1(cospi32, u[44], cospi32, u[51], rnding, bit);
    u[44] = temp1;
    u[45] = temp2;
    u[46] = temp3;
    u[47] = temp4;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idct64_stage11_sse4_1(
    u: &[__m128i; 64],
    out: &mut [__m128i; 64],
    mut do_cols: i32,
    mut bd: i32,
    mut out_shift: i32,
    mut clamp_lo: __m128i,
    mut clamp_hi: __m128i,
) {
    for i in 0..32 {
        (out[i as usize], out[(63 - i) as usize]) = addsub_sse4_1(u[i as usize], u[(63 - i) as usize], clamp_lo, clamp_hi);
    }

    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        round_shift_n_sse4_1(out, out_shift);
        highbd_clamp_epi32_sse4_1(out, clamp_lo_out, clamp_hi_out);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct8x8_sse4_1(
    in_: &[__m128i; 16],
    out: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut u0: __m128i;
    let mut u1: __m128i;
    let mut u2: __m128i;
    let mut u3: __m128i;
    let mut u4: __m128i;
    let mut u5: __m128i;
    let mut u6: __m128i;
    let mut u7: __m128i;
    let mut v0: __m128i;
    let mut v1: __m128i;
    let mut v2: __m128i;
    let mut v3: __m128i;
    let mut v4: __m128i;
    let mut v5: __m128i;
    let mut v6: __m128i;
    let mut v7: __m128i;
    let mut x: __m128i;
    let mut y: __m128i;
    let mut col: i32 = 0;

    // Note:
    //  Even column: 0, 2, ..., 14
    //  Odd column: 1, 3, ..., 15
    //  one even column plus one odd column constructs one row (8 coeffs)
    //  total we have 8 rows (8x8).
    for col in 0..2 {
        // stage 0
        // stage 1
        // stage 2
        u0 = in_[(0 * 2 + col) as usize];
        u1 = in_[(4 * 2 + col) as usize];
        u2 = in_[(2 * 2 + col) as usize];
        u3 = in_[(6 * 2 + col) as usize];

        x = _mm_mullo_epi32(in_[(1 * 2 + col) as usize], cospi56);
        y = _mm_mullo_epi32(in_[(7 * 2 + col) as usize], cospim8);
        u4 = _mm_add_epi32(x, y);
        u4 = _mm_add_epi32(u4, rnding);
        u4 = _mm_sra_epi32(u4, _mm_cvtsi32_si128(bit));

        x = _mm_mullo_epi32(in_[(1 * 2 + col) as usize], cospi8);
        y = _mm_mullo_epi32(in_[(7 * 2 + col) as usize], cospi56);
        u7 = _mm_add_epi32(x, y);
        u7 = _mm_add_epi32(u7, rnding);
        u7 = _mm_sra_epi32(u7, _mm_cvtsi32_si128(bit));

        x = _mm_mullo_epi32(in_[(5 * 2 + col) as usize], cospi24);
        y = _mm_mullo_epi32(in_[(3 * 2 + col) as usize], cospim40);
        u5 = _mm_add_epi32(x, y);
        u5 = _mm_add_epi32(u5, rnding);
        u5 = _mm_sra_epi32(u5, _mm_cvtsi32_si128(bit));

        x = _mm_mullo_epi32(in_[(5 * 2 + col) as usize], cospi40);
        y = _mm_mullo_epi32(in_[(3 * 2 + col) as usize], cospi24);
        u6 = _mm_add_epi32(x, y);
        u6 = _mm_add_epi32(u6, rnding);
        u6 = _mm_sra_epi32(u6, _mm_cvtsi32_si128(bit));

        // stage 3
        x = _mm_mullo_epi32(u0, cospi32);
        y = _mm_mullo_epi32(u1, cospi32);
        v0 = _mm_add_epi32(x, y);
        v0 = _mm_add_epi32(v0, rnding);
        v0 = _mm_sra_epi32(v0, _mm_cvtsi32_si128(bit));

        v1 = _mm_sub_epi32(x, y);
        v1 = _mm_add_epi32(v1, rnding);
        v1 = _mm_sra_epi32(v1, _mm_cvtsi32_si128(bit));

        x = _mm_mullo_epi32(u2, cospi48);
        y = _mm_mullo_epi32(u3, cospim16);
        v2 = _mm_add_epi32(x, y);
        v2 = _mm_add_epi32(v2, rnding);
        v2 = _mm_sra_epi32(v2, _mm_cvtsi32_si128(bit));

        x = _mm_mullo_epi32(u2, cospi16);
        y = _mm_mullo_epi32(u3, cospi48);
        v3 = _mm_add_epi32(x, y);
        v3 = _mm_add_epi32(v3, rnding);
        v3 = _mm_sra_epi32(v3, _mm_cvtsi32_si128(bit));

        (v4, v5) = addsub_sse4_1(u4, u5, clamp_lo, clamp_hi);
        (v7, v6) = addsub_sse4_1(u7, u6, clamp_lo, clamp_hi);

        // stage 4
        (u0, u3) = addsub_sse4_1(v0, v3, clamp_lo, clamp_hi);
        (u1, u2) = addsub_sse4_1(v1, v2, clamp_lo, clamp_hi);
        u4 = v4;
        u7 = v7;

        x = _mm_mullo_epi32(v5, cospi32);
        y = _mm_mullo_epi32(v6, cospi32);
        u6 = _mm_add_epi32(y, x);
        u6 = _mm_add_epi32(u6, rnding);
        u6 = _mm_sra_epi32(u6, _mm_cvtsi32_si128(bit));

        u5 = _mm_sub_epi32(y, x);
        u5 = _mm_add_epi32(u5, rnding);
        u5 = _mm_sra_epi32(u5, _mm_cvtsi32_si128(bit));

        // stage 5
        (out[(0 * 2 + col) as usize], out[(7 * 2 + col) as usize]) = addsub_sse4_1(u0, u7, clamp_lo, clamp_hi);
        (out[(1 * 2 + col) as usize], out[(6 * 2 + col) as usize]) = addsub_sse4_1(u1, u6, clamp_lo, clamp_hi);
        (out[(2 * 2 + col) as usize], out[(5 * 2 + col) as usize]) = addsub_sse4_1(u2, u5, clamp_lo, clamp_hi);
        (out[(3 * 2 + col) as usize], out[(4 * 2 + col) as usize]) = addsub_sse4_1(u3, u4, clamp_lo, clamp_hi);
    }

    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
        round_shift_n_sse4_1(out, out_shift);
        highbd_clamp_epi32_sse4_1(out, clamp_lo_out, clamp_hi_out);
    }
}

#[target_feature(enable = "sse4.1")]
fn iadst8x8_sse4_1(
    in_: &[__m128i; 16],
    out: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut kZero: __m128i = _mm_setzero_si128();
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut u: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut v: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut x: __m128i;

    // Even 8 points: 0, 2, ..., 14
    // stage 0
    // stage 1
    // stage 2
    // (1)
    u[0] = _mm_mullo_epi32(in_[14], cospi4);
    x = _mm_mullo_epi32(in_[0], cospi60);
    u[0] = _mm_add_epi32(u[0], x);
    u[0] = _mm_add_epi32(u[0], rnding);
    u[0] = _mm_sra_epi32(u[0], _mm_cvtsi32_si128(bit));

    u[1] = _mm_mullo_epi32(in_[14], cospi60);
    x = _mm_mullo_epi32(in_[0], cospi4);
    u[1] = _mm_sub_epi32(u[1], x);
    u[1] = _mm_add_epi32(u[1], rnding);
    u[1] = _mm_sra_epi32(u[1], _mm_cvtsi32_si128(bit));

    // (2)
    u[2] = _mm_mullo_epi32(in_[10], cospi20);
    x = _mm_mullo_epi32(in_[4], cospi44);
    u[2] = _mm_add_epi32(u[2], x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_mullo_epi32(in_[10], cospi44);
    x = _mm_mullo_epi32(in_[4], cospi20);
    u[3] = _mm_sub_epi32(u[3], x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    // (3)
    u[4] = _mm_mullo_epi32(in_[6], cospi36);
    x = _mm_mullo_epi32(in_[8], cospi28);
    u[4] = _mm_add_epi32(u[4], x);
    u[4] = _mm_add_epi32(u[4], rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    u[5] = _mm_mullo_epi32(in_[6], cospi28);
    x = _mm_mullo_epi32(in_[8], cospi36);
    u[5] = _mm_sub_epi32(u[5], x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    // (4)
    u[6] = _mm_mullo_epi32(in_[2], cospi52);
    x = _mm_mullo_epi32(in_[12], cospi12);
    u[6] = _mm_add_epi32(u[6], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_mullo_epi32(in_[2], cospi12);
    x = _mm_mullo_epi32(in_[12], cospi52);
    u[7] = _mm_sub_epi32(u[7], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 3
    (v[0], v[4]) = addsub_sse4_1(u[0], u[4], clamp_lo, clamp_hi);
    (v[1], v[5]) = addsub_sse4_1(u[1], u[5], clamp_lo, clamp_hi);
    (v[2], v[6]) = addsub_sse4_1(u[2], u[6], clamp_lo, clamp_hi);
    (v[3], v[7]) = addsub_sse4_1(u[3], u[7], clamp_lo, clamp_hi);

    // stage 4
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];

    u[4] = _mm_mullo_epi32(v[4], cospi16);
    x = _mm_mullo_epi32(v[5], cospi48);
    u[4] = _mm_add_epi32(u[4], x);
    u[4] = _mm_add_epi32(u[4], rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    u[5] = _mm_mullo_epi32(v[4], cospi48);
    x = _mm_mullo_epi32(v[5], cospi16);
    u[5] = _mm_sub_epi32(u[5], x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    u[6] = _mm_mullo_epi32(v[6], cospim48);
    x = _mm_mullo_epi32(v[7], cospi16);
    u[6] = _mm_add_epi32(u[6], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_mullo_epi32(v[6], cospi16);
    x = _mm_mullo_epi32(v[7], cospim48);
    u[7] = _mm_sub_epi32(u[7], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 5
    (v[0], v[2]) = addsub_sse4_1(u[0], u[2], clamp_lo, clamp_hi);
    (v[1], v[3]) = addsub_sse4_1(u[1], u[3], clamp_lo, clamp_hi);
    (v[4], v[6]) = addsub_sse4_1(u[4], u[6], clamp_lo, clamp_hi);
    (v[5], v[7]) = addsub_sse4_1(u[5], u[7], clamp_lo, clamp_hi);

    // stage 6
    u[0] = v[0];
    u[1] = v[1];
    u[4] = v[4];
    u[5] = v[5];

    v[0] = _mm_mullo_epi32(v[2], cospi32);
    x = _mm_mullo_epi32(v[3], cospi32);
    u[2] = _mm_add_epi32(v[0], x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_sub_epi32(v[0], x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    v[0] = _mm_mullo_epi32(v[6], cospi32);
    x = _mm_mullo_epi32(v[7], cospi32);
    u[6] = _mm_add_epi32(v[0], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_sub_epi32(v[0], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 7
    if do_cols != 0 {
        out[0] = u[0];
        out[2] = _mm_sub_epi32(kZero, u[4]);
        out[4] = u[6];
        out[6] = _mm_sub_epi32(kZero, u[2]);
        out[8] = u[3];
        out[10] = _mm_sub_epi32(kZero, u[7]);
        out[12] = u[5];
        out[14] = _mm_sub_epi32(kZero, u[1]);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        (out[0], out[2]) = neg_shift_sse4_1(u[0], u[4], clamp_lo_out, clamp_hi_out, out_shift);
        (out[4], out[6]) = neg_shift_sse4_1(u[6], u[2], clamp_lo_out, clamp_hi_out, out_shift);
        (out[8], out[10]) = neg_shift_sse4_1(u[3], u[7], clamp_lo_out, clamp_hi_out, out_shift);
        (out[12], out[14]) = neg_shift_sse4_1(u[5], u[1], clamp_lo_out, clamp_hi_out, out_shift);
    }

    // Odd 8 points: 1, 3, ..., 15
    // stage 0
    // stage 1
    // stage 2
    // (1)
    u[0] = _mm_mullo_epi32(in_[15], cospi4);
    x = _mm_mullo_epi32(in_[1], cospi60);
    u[0] = _mm_add_epi32(u[0], x);
    u[0] = _mm_add_epi32(u[0], rnding);
    u[0] = _mm_sra_epi32(u[0], _mm_cvtsi32_si128(bit));

    u[1] = _mm_mullo_epi32(in_[15], cospi60);
    x = _mm_mullo_epi32(in_[1], cospi4);
    u[1] = _mm_sub_epi32(u[1], x);
    u[1] = _mm_add_epi32(u[1], rnding);
    u[1] = _mm_sra_epi32(u[1], _mm_cvtsi32_si128(bit));

    // (2)
    u[2] = _mm_mullo_epi32(in_[11], cospi20);
    x = _mm_mullo_epi32(in_[5], cospi44);
    u[2] = _mm_add_epi32(u[2], x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_mullo_epi32(in_[11], cospi44);
    x = _mm_mullo_epi32(in_[5], cospi20);
    u[3] = _mm_sub_epi32(u[3], x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    // (3)
    u[4] = _mm_mullo_epi32(in_[7], cospi36);
    x = _mm_mullo_epi32(in_[9], cospi28);
    u[4] = _mm_add_epi32(u[4], x);
    u[4] = _mm_add_epi32(u[4], rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    u[5] = _mm_mullo_epi32(in_[7], cospi28);
    x = _mm_mullo_epi32(in_[9], cospi36);
    u[5] = _mm_sub_epi32(u[5], x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    // (4)
    u[6] = _mm_mullo_epi32(in_[3], cospi52);
    x = _mm_mullo_epi32(in_[13], cospi12);
    u[6] = _mm_add_epi32(u[6], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_mullo_epi32(in_[3], cospi12);
    x = _mm_mullo_epi32(in_[13], cospi52);
    u[7] = _mm_sub_epi32(u[7], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 3
    (v[0], v[4]) = addsub_sse4_1(u[0], u[4], clamp_lo, clamp_hi);
    (v[1], v[5]) = addsub_sse4_1(u[1], u[5], clamp_lo, clamp_hi);
    (v[2], v[6]) = addsub_sse4_1(u[2], u[6], clamp_lo, clamp_hi);
    (v[3], v[7]) = addsub_sse4_1(u[3], u[7], clamp_lo, clamp_hi);

    // stage 4
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];

    u[4] = _mm_mullo_epi32(v[4], cospi16);
    x = _mm_mullo_epi32(v[5], cospi48);
    u[4] = _mm_add_epi32(u[4], x);
    u[4] = _mm_add_epi32(u[4], rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    u[5] = _mm_mullo_epi32(v[4], cospi48);
    x = _mm_mullo_epi32(v[5], cospi16);
    u[5] = _mm_sub_epi32(u[5], x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    u[6] = _mm_mullo_epi32(v[6], cospim48);
    x = _mm_mullo_epi32(v[7], cospi16);
    u[6] = _mm_add_epi32(u[6], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_mullo_epi32(v[6], cospi16);
    x = _mm_mullo_epi32(v[7], cospim48);
    u[7] = _mm_sub_epi32(u[7], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 5
    (v[0], v[2]) = addsub_sse4_1(u[0], u[2], clamp_lo, clamp_hi);
    (v[1], v[3]) = addsub_sse4_1(u[1], u[3], clamp_lo, clamp_hi);
    (v[4], v[6]) = addsub_sse4_1(u[4], u[6], clamp_lo, clamp_hi);
    (v[5], v[7]) = addsub_sse4_1(u[5], u[7], clamp_lo, clamp_hi);

    // stage 6
    u[0] = v[0];
    u[1] = v[1];
    u[4] = v[4];
    u[5] = v[5];

    v[0] = _mm_mullo_epi32(v[2], cospi32);
    x = _mm_mullo_epi32(v[3], cospi32);
    u[2] = _mm_add_epi32(v[0], x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_sub_epi32(v[0], x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    v[0] = _mm_mullo_epi32(v[6], cospi32);
    x = _mm_mullo_epi32(v[7], cospi32);
    u[6] = _mm_add_epi32(v[0], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_sub_epi32(v[0], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 7
    if do_cols != 0 {
        out[1] = u[0];
        out[3] = _mm_sub_epi32(kZero, u[4]);
        out[5] = u[6];
        out[7] = _mm_sub_epi32(kZero, u[2]);
        out[9] = u[3];
        out[11] = _mm_sub_epi32(kZero, u[7]);
        out[13] = u[5];
        out[15] = _mm_sub_epi32(kZero, u[1]);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        (out[1], out[3]) = neg_shift_sse4_1(u[0], u[4], clamp_lo_out, clamp_hi_out, out_shift);
        (out[5], out[7]) = neg_shift_sse4_1(u[6], u[2], clamp_lo_out, clamp_hi_out, out_shift);
        (out[9], out[11]) = neg_shift_sse4_1(u[3], u[7], clamp_lo_out, clamp_hi_out, out_shift);
        (out[13], out[15]) = neg_shift_sse4_1(u[5], u[1], clamp_lo_out, clamp_hi_out, out_shift);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct4x4_sse4_1(
    buf: &mut [__m128i; 4],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut u0: __m128i;
    let mut u1: __m128i;
    let mut u2: __m128i;
    let mut u3: __m128i;
    let mut v0: __m128i;
    let mut v1: __m128i;
    let mut v2: __m128i;
    let mut v3: __m128i;
    let mut x: __m128i;
    let mut y: __m128i;

    // Stage 0
    // Stage 1
    // Stage 2
    u0 = buf[0];
    u1 = buf[1];
    u2 = buf[2];
    u3 = buf[3];

    x = _mm_mullo_epi32(u0, cospi32);
    y = _mm_mullo_epi32(u2, cospi32);
    v0 = _mm_add_epi32(x, y);
    v0 = _mm_add_epi32(v0, rnding);
    v0 = _mm_sra_epi32(v0, _mm_cvtsi32_si128(bit));

    v1 = _mm_sub_epi32(x, y);
    v1 = _mm_add_epi32(v1, rnding);
    v1 = _mm_sra_epi32(v1, _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u1, cospi48);
    y = _mm_mullo_epi32(u3, cospim16);
    v2 = _mm_add_epi32(x, y);
    v2 = _mm_add_epi32(v2, rnding);
    v2 = _mm_sra_epi32(v2, _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u1, cospi16);
    y = _mm_mullo_epi32(u3, cospi48);
    v3 = _mm_add_epi32(x, y);
    v3 = _mm_add_epi32(v3, rnding);
    v3 = _mm_sra_epi32(v3, _mm_cvtsi32_si128(bit));

    // Stage 3
    (buf[0], buf[3]) = addsub_sse4_1(v0, v3, clamp_lo, clamp_hi);
    (buf[1], buf[2]) = addsub_sse4_1(v1, v2, clamp_lo, clamp_hi);

    if do_cols == 0 {
        log_range = get_log_range_out(bd);
        clamp_lo = _mm_set1_epi32(-(1 << (log_range - 1)));
        clamp_hi = _mm_set1_epi32((1 << (log_range - 1)) - 1);

        (buf[0], buf[3]) = shift_and_clamp_sse4_1(buf[0], buf[3], clamp_lo, clamp_hi, out_shift);
        (buf[1], buf[2]) = shift_and_clamp_sse4_1(buf[1], buf[2], clamp_lo, clamp_hi, out_shift);
    }
}

#[target_feature(enable = "sse4.1")]
fn iadst4x4_sse4_1(
    buf: &mut [__m128i; 4],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let sinpi: &[i32; 5] = sinpi_slice(bit);
    let mut zero: __m128i = _mm_setzero_si128();
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit + 4 - 1));
    rnding = _mm_unpacklo_epi32(rnding, zero);
    let mut mul: __m128i = _mm_set1_epi32(1 << 4);
    let mut sinpi1: __m128i = _mm_set1_epi32(sinpi[1]);
    let mut sinpi2: __m128i = _mm_set1_epi32(sinpi[2]);
    let mut sinpi3: __m128i = _mm_set1_epi32(sinpi[3]);
    let mut sinpi4: __m128i = _mm_set1_epi32(sinpi[4]);
    let mut t: __m128i;
    let mut s0: __m128i;
    let mut s1: __m128i;
    let mut s2: __m128i;
    let mut s3: __m128i;
    let mut s4: __m128i;
    let mut s5: __m128i;
    let mut s6: __m128i;
    let mut s7: __m128i;
    let mut x0: __m128i;
    let mut x1: __m128i;
    let mut x2: __m128i;
    let mut x3: __m128i;
    let mut u0: __m128i;
    let mut u1: __m128i;
    let mut u2: __m128i;
    let mut u3: __m128i;
    let mut u0_low: __m128i;
    let mut u1_low: __m128i;
    let mut u2_low: __m128i;
    let mut u3_low: __m128i;
    let mut u0_high: __m128i;
    let mut u1_high: __m128i;
    let mut u2_high: __m128i;
    let mut u3_high: __m128i;

    x0 = buf[0];
    x1 = buf[1];
    x2 = buf[2];
    x3 = buf[3];

    s0 = _mm_mullo_epi32(x0, sinpi1);
    s1 = _mm_mullo_epi32(x0, sinpi2);
    s2 = _mm_mullo_epi32(x1, sinpi3);
    s3 = _mm_mullo_epi32(x2, sinpi4);
    s4 = _mm_mullo_epi32(x2, sinpi1);
    s5 = _mm_mullo_epi32(x3, sinpi2);
    s6 = _mm_mullo_epi32(x3, sinpi4);
    t = _mm_sub_epi32(x0, x2);
    s7 = _mm_add_epi32(t, x3);

    t = _mm_add_epi32(s0, s3);
    s0 = _mm_add_epi32(t, s5);
    t = _mm_sub_epi32(s1, s4);
    s1 = _mm_sub_epi32(t, s6);
    s3 = s2;
    s2 = _mm_mullo_epi32(s7, sinpi3);

    u0 = _mm_add_epi32(s0, s3);
    u1 = _mm_add_epi32(s1, s3);
    u2 = s2;
    t = _mm_add_epi32(s0, s1);
    u3 = _mm_sub_epi32(t, s3);

    // u0
    u0_low = _mm_mul_epi32(u0, mul);
    u0_low = _mm_add_epi64(u0_low, rnding);

    u0 = _mm_srli_si128::<4>(u0);
    u0_high = _mm_mul_epi32(u0, mul);
    u0_high = _mm_add_epi64(u0_high, rnding);

    u0_low = _mm_srli_si128::<2>(u0_low);
    u0_high = _mm_srli_si128::<2>(u0_high);

    u0 = _mm_unpacklo_epi32(u0_low, u0_high);
    u0_high = _mm_unpackhi_epi32(u0_low, u0_high);
    u0 = _mm_unpacklo_epi64(u0, u0_high);

    // u1
    u1_low = _mm_mul_epi32(u1, mul);
    u1_low = _mm_add_epi64(u1_low, rnding);

    u1 = _mm_srli_si128::<4>(u1);
    u1_high = _mm_mul_epi32(u1, mul);
    u1_high = _mm_add_epi64(u1_high, rnding);

    u1_low = _mm_srli_si128::<2>(u1_low);
    u1_high = _mm_srli_si128::<2>(u1_high);

    u1 = _mm_unpacklo_epi32(u1_low, u1_high);
    u1_high = _mm_unpackhi_epi32(u1_low, u1_high);
    u1 = _mm_unpacklo_epi64(u1, u1_high);

    // u2
    u2_low = _mm_mul_epi32(u2, mul);
    u2_low = _mm_add_epi64(u2_low, rnding);

    u2 = _mm_srli_si128::<4>(u2);
    u2_high = _mm_mul_epi32(u2, mul);
    u2_high = _mm_add_epi64(u2_high, rnding);

    u2_low = _mm_srli_si128::<2>(u2_low);
    u2_high = _mm_srli_si128::<2>(u2_high);

    u2 = _mm_unpacklo_epi32(u2_low, u2_high);
    u2_high = _mm_unpackhi_epi32(u2_low, u2_high);
    u2 = _mm_unpacklo_epi64(u2, u2_high);

    // u3
    u3_low = _mm_mul_epi32(u3, mul);
    u3_low = _mm_add_epi64(u3_low, rnding);

    u3 = _mm_srli_si128::<4>(u3);
    u3_high = _mm_mul_epi32(u3, mul);
    u3_high = _mm_add_epi64(u3_high, rnding);

    u3_low = _mm_srli_si128::<2>(u3_low);
    u3_high = _mm_srli_si128::<2>(u3_high);

    u3 = _mm_unpacklo_epi32(u3_low, u3_high);
    u3_high = _mm_unpackhi_epi32(u3_low, u3_high);
    u3 = _mm_unpacklo_epi64(u3, u3_high);

    buf[0] = u0;
    buf[1] = u1;
    buf[2] = u2;
    buf[3] = u3;

    if do_cols == 0 {
        let mut log_range: i32 = get_log_range_out(bd);
        let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
        let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "sse4.1")]
fn iidentity4_sse4_1(
    buf: &mut [__m128i; 4],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let _ = bit;
    let mut zero: __m128i = _mm_setzero_si128();
    let mut fact: __m128i = _mm_set1_epi32(NewSqrt2);
    let mut offset: __m128i = _mm_set1_epi32(1 << (NewSqrt2Bits - 1));
    let mut a0_low: __m128i;
    let mut a1_low: __m128i;
    let mut a0_high: __m128i;
    let mut a1_high: __m128i;

    offset = _mm_unpacklo_epi32(offset, zero);

    for i in 0..4 {
        a0_low = _mm_mul_epi32(buf[i as usize], fact);
        a0_low = _mm_add_epi32(a0_low, offset);
        a0_low = _mm_srli_epi64::<NewSqrt2Bits>(a0_low);

        a0_high = _mm_srli_si128::<4>(buf[i as usize]);
        a0_high = _mm_mul_epi32(a0_high, fact);
        a0_high = _mm_add_epi32(a0_high, offset);
        a0_high = _mm_srli_epi64::<NewSqrt2Bits>(a0_high);

        a1_low = _mm_unpacklo_epi32(a0_low, a0_high);
        a1_high = _mm_unpackhi_epi32(a0_low, a0_high);
        buf[i as usize] = _mm_unpacklo_epi64(a1_low, a1_high);
    }

    if do_cols == 0 {
        let mut log_range: i32 = get_log_range_out(bd);
        let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
        let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "sse4.1")]
fn iidentity8_sse4_1(
    buf: &mut [__m128i; 8],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let _ = bit;
    buf[0] = _mm_add_epi32(buf[0], buf[0]);
    buf[1] = _mm_add_epi32(buf[1], buf[1]);
    buf[2] = _mm_add_epi32(buf[2], buf[2]);
    buf[3] = _mm_add_epi32(buf[3], buf[3]);
    buf[4] = _mm_add_epi32(buf[4], buf[4]);
    buf[5] = _mm_add_epi32(buf[5], buf[5]);
    buf[6] = _mm_add_epi32(buf[6], buf[6]);
    buf[7] = _mm_add_epi32(buf[7], buf[7]);

    if do_cols == 0 {
        let mut log_range: i32 = get_log_range_out(bd);
        let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
        let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct8x8_low1_sse4_1(
    buf: &mut [__m128i; 8],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut x: __m128i;

    // stage 0
    // stage 1
    // stage 2
    // stage 3
    x = _mm_mullo_epi32(buf[0], cospi32);
    x = _mm_add_epi32(x, rnding);
    x = _mm_sra_epi32(x, _mm_cvtsi32_si128(bit));

    // stage 4
    // stage 5
    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        clamp_lo = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        clamp_hi = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        let mut offset: __m128i = _mm_set1_epi32((1 << out_shift) >> 1);
        x = _mm_add_epi32(x, offset);
        x = _mm_sra_epi32(x, _mm_cvtsi32_si128(out_shift));
    }

    x = _mm_max_epi32(x, clamp_lo);
    x = _mm_min_epi32(x, clamp_hi);
    buf[0] = x;
    buf[1] = x;
    buf[2] = x;
    buf[3] = x;
    buf[4] = x;
    buf[5] = x;
    buf[6] = x;
    buf[7] = x;
}

#[target_feature(enable = "sse4.1")]
fn idct8x8_new_sse4_1(
    buf: &mut [__m128i; 8],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut u0: __m128i;
    let mut u1: __m128i;
    let mut u2: __m128i;
    let mut u3: __m128i;
    let mut u4: __m128i;
    let mut u5: __m128i;
    let mut u6: __m128i;
    let mut u7: __m128i;
    let mut v0: __m128i;
    let mut v1: __m128i;
    let mut v2: __m128i;
    let mut v3: __m128i;
    let mut v4: __m128i;
    let mut v5: __m128i;
    let mut v6: __m128i;
    let mut v7: __m128i;
    let mut x: __m128i;
    let mut y: __m128i;

    // stage 0
    // stage 1
    // stage 2
    u0 = buf[0];
    u1 = buf[4];
    u2 = buf[2];
    u3 = buf[6];

    x = _mm_mullo_epi32(buf[1], cospi56);
    y = _mm_mullo_epi32(buf[7], cospim8);
    u4 = _mm_add_epi32(x, y);
    u4 = _mm_add_epi32(u4, rnding);
    u4 = _mm_sra_epi32(u4, _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[1], cospi8);
    y = _mm_mullo_epi32(buf[7], cospi56);
    u7 = _mm_add_epi32(x, y);
    u7 = _mm_add_epi32(u7, rnding);
    u7 = _mm_sra_epi32(u7, _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[5], cospi24);
    y = _mm_mullo_epi32(buf[3], cospim40);
    u5 = _mm_add_epi32(x, y);
    u5 = _mm_add_epi32(u5, rnding);
    u5 = _mm_sra_epi32(u5, _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[5], cospi40);
    y = _mm_mullo_epi32(buf[3], cospi24);
    u6 = _mm_add_epi32(x, y);
    u6 = _mm_add_epi32(u6, rnding);
    u6 = _mm_sra_epi32(u6, _mm_cvtsi32_si128(bit));

    // stage 3
    x = _mm_mullo_epi32(u0, cospi32);
    y = _mm_mullo_epi32(u1, cospi32);
    v0 = _mm_add_epi32(x, y);
    v0 = _mm_add_epi32(v0, rnding);
    v0 = _mm_sra_epi32(v0, _mm_cvtsi32_si128(bit));

    v1 = _mm_sub_epi32(x, y);
    v1 = _mm_add_epi32(v1, rnding);
    v1 = _mm_sra_epi32(v1, _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u2, cospi48);
    y = _mm_mullo_epi32(u3, cospim16);
    v2 = _mm_add_epi32(x, y);
    v2 = _mm_add_epi32(v2, rnding);
    v2 = _mm_sra_epi32(v2, _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u2, cospi16);
    y = _mm_mullo_epi32(u3, cospi48);
    v3 = _mm_add_epi32(x, y);
    v3 = _mm_add_epi32(v3, rnding);
    v3 = _mm_sra_epi32(v3, _mm_cvtsi32_si128(bit));

    (v4, v5) = addsub_sse4_1(u4, u5, clamp_lo, clamp_hi);
    (v7, v6) = addsub_sse4_1(u7, u6, clamp_lo, clamp_hi);

    // stage 4
    (u0, u3) = addsub_sse4_1(v0, v3, clamp_lo, clamp_hi);
    (u1, u2) = addsub_sse4_1(v1, v2, clamp_lo, clamp_hi);
    u4 = v4;
    u7 = v7;

    x = _mm_mullo_epi32(v5, cospi32);
    y = _mm_mullo_epi32(v6, cospi32);
    u6 = _mm_add_epi32(y, x);
    u6 = _mm_add_epi32(u6, rnding);
    u6 = _mm_sra_epi32(u6, _mm_cvtsi32_si128(bit));

    u5 = _mm_sub_epi32(y, x);
    u5 = _mm_add_epi32(u5, rnding);
    u5 = _mm_sra_epi32(u5, _mm_cvtsi32_si128(bit));

    // stage 5
    (buf[0], buf[7]) = addsub_sse4_1(u0, u7, clamp_lo, clamp_hi);
    (buf[1], buf[6]) = addsub_sse4_1(u1, u6, clamp_lo, clamp_hi);
    (buf[2], buf[5]) = addsub_sse4_1(u2, u5, clamp_lo, clamp_hi);
    (buf[3], buf[4]) = addsub_sse4_1(u3, u4, clamp_lo, clamp_hi);

    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo_out, clamp_hi_out);
    }
}

#[target_feature(enable = "sse4.1")]
fn iadst8x8_low1_sse4_1(
    buf: &mut [__m128i; 8],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut kZero: __m128i = _mm_setzero_si128();
    let mut u: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut x: __m128i;

    // stage 0
    // stage 1
    // stage 2

    x = _mm_mullo_epi32(buf[0], cospi60);
    u[0] = _mm_add_epi32(x, rnding);
    u[0] = _mm_sra_epi32(u[0], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[0], cospi4);
    u[1] = _mm_sub_epi32(kZero, x);
    u[1] = _mm_add_epi32(u[1], rnding);
    u[1] = _mm_sra_epi32(u[1], _mm_cvtsi32_si128(bit));

    // stage 3
    // stage 4
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    temp1 = _mm_mullo_epi32(u[0], cospi16);
    x = _mm_mullo_epi32(u[1], cospi48);
    temp1 = _mm_add_epi32(temp1, x);
    temp1 = _mm_add_epi32(temp1, rnding);
    temp1 = _mm_sra_epi32(temp1, _mm_cvtsi32_si128(bit));
    u[4] = temp1;

    temp2 = _mm_mullo_epi32(u[0], cospi48);
    x = _mm_mullo_epi32(u[1], cospi16);
    u[5] = _mm_sub_epi32(temp2, x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    // stage 5
    // stage 6
    temp1 = _mm_mullo_epi32(u[0], cospi32);
    x = _mm_mullo_epi32(u[1], cospi32);
    u[2] = _mm_add_epi32(temp1, x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_sub_epi32(temp1, x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    temp1 = _mm_mullo_epi32(u[4], cospi32);
    x = _mm_mullo_epi32(u[5], cospi32);
    u[6] = _mm_add_epi32(temp1, x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_sub_epi32(temp1, x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 7
    if do_cols != 0 {
        buf[0] = u[0];
        buf[1] = _mm_sub_epi32(kZero, u[4]);
        buf[2] = u[6];
        buf[3] = _mm_sub_epi32(kZero, u[2]);
        buf[4] = u[3];
        buf[5] = _mm_sub_epi32(kZero, u[7]);
        buf[6] = u[5];
        buf[7] = _mm_sub_epi32(kZero, u[1]);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        (buf[0], buf[1]) = neg_shift_sse4_1(u[0], u[4], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[2], buf[3]) = neg_shift_sse4_1(u[6], u[2], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[4], buf[5]) = neg_shift_sse4_1(u[3], u[7], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[6], buf[7]) = neg_shift_sse4_1(u[5], u[1], clamp_lo_out, clamp_hi_out, out_shift);
    }
}

#[target_feature(enable = "sse4.1")]
fn iadst8x8_new_sse4_1(
    buf: &mut [__m128i; 8],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut kZero: __m128i = _mm_setzero_si128();
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut u: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut v: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let mut x: __m128i;

    // stage 0
    // stage 1
    // stage 2

    u[0] = _mm_mullo_epi32(buf[7], cospi4);
    x = _mm_mullo_epi32(buf[0], cospi60);
    u[0] = _mm_add_epi32(u[0], x);
    u[0] = _mm_add_epi32(u[0], rnding);
    u[0] = _mm_sra_epi32(u[0], _mm_cvtsi32_si128(bit));

    u[1] = _mm_mullo_epi32(buf[7], cospi60);
    x = _mm_mullo_epi32(buf[0], cospi4);
    u[1] = _mm_sub_epi32(u[1], x);
    u[1] = _mm_add_epi32(u[1], rnding);
    u[1] = _mm_sra_epi32(u[1], _mm_cvtsi32_si128(bit));

    // (2)
    u[2] = _mm_mullo_epi32(buf[5], cospi20);
    x = _mm_mullo_epi32(buf[2], cospi44);
    u[2] = _mm_add_epi32(u[2], x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_mullo_epi32(buf[5], cospi44);
    x = _mm_mullo_epi32(buf[2], cospi20);
    u[3] = _mm_sub_epi32(u[3], x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    // (3)
    u[4] = _mm_mullo_epi32(buf[3], cospi36);
    x = _mm_mullo_epi32(buf[4], cospi28);
    u[4] = _mm_add_epi32(u[4], x);
    u[4] = _mm_add_epi32(u[4], rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    u[5] = _mm_mullo_epi32(buf[3], cospi28);
    x = _mm_mullo_epi32(buf[4], cospi36);
    u[5] = _mm_sub_epi32(u[5], x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    // (4)
    u[6] = _mm_mullo_epi32(buf[1], cospi52);
    x = _mm_mullo_epi32(buf[6], cospi12);
    u[6] = _mm_add_epi32(u[6], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_mullo_epi32(buf[1], cospi12);
    x = _mm_mullo_epi32(buf[6], cospi52);
    u[7] = _mm_sub_epi32(u[7], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 3
    (v[0], v[4]) = addsub_sse4_1(u[0], u[4], clamp_lo, clamp_hi);
    (v[1], v[5]) = addsub_sse4_1(u[1], u[5], clamp_lo, clamp_hi);
    (v[2], v[6]) = addsub_sse4_1(u[2], u[6], clamp_lo, clamp_hi);
    (v[3], v[7]) = addsub_sse4_1(u[3], u[7], clamp_lo, clamp_hi);

    // stage 4
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];

    u[4] = _mm_mullo_epi32(v[4], cospi16);
    x = _mm_mullo_epi32(v[5], cospi48);
    u[4] = _mm_add_epi32(u[4], x);
    u[4] = _mm_add_epi32(u[4], rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    u[5] = _mm_mullo_epi32(v[4], cospi48);
    x = _mm_mullo_epi32(v[5], cospi16);
    u[5] = _mm_sub_epi32(u[5], x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    u[6] = _mm_mullo_epi32(v[6], cospim48);
    x = _mm_mullo_epi32(v[7], cospi16);
    u[6] = _mm_add_epi32(u[6], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_mullo_epi32(v[6], cospi16);
    x = _mm_mullo_epi32(v[7], cospim48);
    u[7] = _mm_sub_epi32(u[7], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 5
    (v[0], v[2]) = addsub_sse4_1(u[0], u[2], clamp_lo, clamp_hi);
    (v[1], v[3]) = addsub_sse4_1(u[1], u[3], clamp_lo, clamp_hi);
    (v[4], v[6]) = addsub_sse4_1(u[4], u[6], clamp_lo, clamp_hi);
    (v[5], v[7]) = addsub_sse4_1(u[5], u[7], clamp_lo, clamp_hi);

    // stage 6
    u[0] = v[0];
    u[1] = v[1];
    u[4] = v[4];
    u[5] = v[5];

    v[0] = _mm_mullo_epi32(v[2], cospi32);
    x = _mm_mullo_epi32(v[3], cospi32);
    u[2] = _mm_add_epi32(v[0], x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_sub_epi32(v[0], x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    v[0] = _mm_mullo_epi32(v[6], cospi32);
    x = _mm_mullo_epi32(v[7], cospi32);
    u[6] = _mm_add_epi32(v[0], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_sub_epi32(v[0], x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    // stage 7
    if do_cols != 0 {
        buf[0] = u[0];
        buf[1] = _mm_sub_epi32(kZero, u[4]);
        buf[2] = u[6];
        buf[3] = _mm_sub_epi32(kZero, u[2]);
        buf[4] = u[3];
        buf[5] = _mm_sub_epi32(kZero, u[7]);
        buf[6] = u[5];
        buf[7] = _mm_sub_epi32(kZero, u[1]);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        (buf[0], buf[1]) = neg_shift_sse4_1(u[0], u[4], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[2], buf[3]) = neg_shift_sse4_1(u[6], u[2], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[4], buf[5]) = neg_shift_sse4_1(u[3], u[7], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[6], buf[7]) = neg_shift_sse4_1(u[5], u[1], clamp_lo_out, clamp_hi_out, out_shift);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct16x16_low1_sse4_1(
    buf: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    // stage 0
    // stage 1
    // stage 2
    // stage 3
    // stage 4
    buf[0] = _mm_mullo_epi32(buf[0], cospi32);
    buf[0] = _mm_add_epi32(buf[0], rnding);
    buf[0] = _mm_sra_epi32(buf[0], _mm_cvtsi32_si128(bit));

    // stage 5
    // stage 6
    // stage 7
    if do_cols == 0 {
        log_range = get_log_range_out(bd);
        clamp_lo = _mm_set1_epi32(-(1 << (log_range - 1)));
        clamp_hi = _mm_set1_epi32((1 << (log_range - 1)) - 1);
        if out_shift != 0 {
            let mut offset: __m128i = _mm_set1_epi32((1 << out_shift) >> 1);
            buf[0] = _mm_add_epi32(buf[0], offset);
            buf[0] = _mm_sra_epi32(buf[0], _mm_cvtsi32_si128(out_shift));
        }
    }

    buf[0] = _mm_max_epi32(buf[0], clamp_lo);
    buf[0] = _mm_min_epi32(buf[0], clamp_hi);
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

#[target_feature(enable = "sse4.1")]
fn idct16x16_low8_sse4_1(
    buf: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut u: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut x: __m128i;
    let mut y: __m128i;
    // stage 0
    // stage 1
    u[0] = buf[0];
    u[2] = buf[4];
    u[4] = buf[2];
    u[6] = buf[6];
    u[8] = buf[1];
    u[10] = buf[5];
    u[12] = buf[3];
    u[14] = buf[7];

    // stage 2
    u[15] = half_btf_0_val_sse4_1(cospi4, u[8], rnding, bit);
    u[8] = half_btf_0_val_sse4_1(cospi60, u[8], rnding, bit);

    u[9] = half_btf_0_val_sse4_1(cospim36, u[14], rnding, bit);
    u[14] = half_btf_0_val_sse4_1(cospi28, u[14], rnding, bit);

    u[13] = half_btf_0_val_sse4_1(cospi20, u[10], rnding, bit);
    u[10] = half_btf_0_val_sse4_1(cospi44, u[10], rnding, bit);

    u[11] = half_btf_0_val_sse4_1(cospim52, u[12], rnding, bit);
    u[12] = half_btf_0_val_sse4_1(cospi12, u[12], rnding, bit);

    // stage 3
    u[7] = half_btf_0_val_sse4_1(cospi8, u[4], rnding, bit);
    u[4] = half_btf_0_val_sse4_1(cospi56, u[4], rnding, bit);
    u[5] = half_btf_0_val_sse4_1(cospim40, u[6], rnding, bit);
    u[6] = half_btf_0_val_sse4_1(cospi24, u[6], rnding, bit);

    (u[8], u[9]) = addsub_sse4_1(u[8], u[9], clamp_lo, clamp_hi);
    (u[11], u[10]) = addsub_sse4_1(u[11], u[10], clamp_lo, clamp_hi);
    (u[12], u[13]) = addsub_sse4_1(u[12], u[13], clamp_lo, clamp_hi);
    (u[15], u[14]) = addsub_sse4_1(u[15], u[14], clamp_lo, clamp_hi);

    // stage 4
    x = _mm_mullo_epi32(u[0], cospi32);
    u[0] = _mm_add_epi32(x, rnding);
    u[0] = _mm_sra_epi32(u[0], _mm_cvtsi32_si128(bit));
    u[1] = u[0];

    u[3] = half_btf_0_val_sse4_1(cospi16, u[2], rnding, bit);
    u[2] = half_btf_0_val_sse4_1(cospi48, u[2], rnding, bit);

    (u[4], u[5]) = addsub_sse4_1(u[4], u[5], clamp_lo, clamp_hi);
    (u[7], u[6]) = addsub_sse4_1(u[7], u[6], clamp_lo, clamp_hi);

    x = half_btf_val_sse4_1(cospim16, u[9], cospi48, u[14], rnding, bit);
    u[14] = half_btf_val_sse4_1(cospi48, u[9], cospi16, u[14], rnding, bit);
    u[9] = x;
    y = half_btf_val_sse4_1(cospim48, u[10], cospim16, u[13], rnding, bit);
    u[13] = half_btf_val_sse4_1(cospim16, u[10], cospi48, u[13], rnding, bit);
    u[10] = y;

    // stage 5
    (u[0], u[3]) = addsub_sse4_1(u[0], u[3], clamp_lo, clamp_hi);
    (u[1], u[2]) = addsub_sse4_1(u[1], u[2], clamp_lo, clamp_hi);

    x = _mm_mullo_epi32(u[5], cospi32);
    y = _mm_mullo_epi32(u[6], cospi32);
    u[5] = _mm_sub_epi32(y, x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    u[6] = _mm_add_epi32(y, x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    (u[8], u[11]) = addsub_sse4_1(u[8], u[11], clamp_lo, clamp_hi);
    (u[9], u[10]) = addsub_sse4_1(u[9], u[10], clamp_lo, clamp_hi);
    (u[15], u[12]) = addsub_sse4_1(u[15], u[12], clamp_lo, clamp_hi);
    (u[14], u[13]) = addsub_sse4_1(u[14], u[13], clamp_lo, clamp_hi);

    // stage 6
    (u[0], u[7]) = addsub_sse4_1(u[0], u[7], clamp_lo, clamp_hi);
    (u[1], u[6]) = addsub_sse4_1(u[1], u[6], clamp_lo, clamp_hi);
    (u[2], u[5]) = addsub_sse4_1(u[2], u[5], clamp_lo, clamp_hi);
    (u[3], u[4]) = addsub_sse4_1(u[3], u[4], clamp_lo, clamp_hi);

    x = _mm_mullo_epi32(u[10], cospi32);
    y = _mm_mullo_epi32(u[13], cospi32);
    u[10] = _mm_sub_epi32(y, x);
    u[10] = _mm_add_epi32(u[10], rnding);
    u[10] = _mm_sra_epi32(u[10], _mm_cvtsi32_si128(bit));

    u[13] = _mm_add_epi32(x, y);
    u[13] = _mm_add_epi32(u[13], rnding);
    u[13] = _mm_sra_epi32(u[13], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[11], cospi32);
    y = _mm_mullo_epi32(u[12], cospi32);
    u[11] = _mm_sub_epi32(y, x);
    u[11] = _mm_add_epi32(u[11], rnding);
    u[11] = _mm_sra_epi32(u[11], _mm_cvtsi32_si128(bit));

    u[12] = _mm_add_epi32(x, y);
    u[12] = _mm_add_epi32(u[12], rnding);
    u[12] = _mm_sra_epi32(u[12], _mm_cvtsi32_si128(bit));
    // stage 7
    (buf[0], buf[15]) = addsub_sse4_1(u[0], u[15], clamp_lo, clamp_hi);
    (buf[1], buf[14]) = addsub_sse4_1(u[1], u[14], clamp_lo, clamp_hi);
    (buf[2], buf[13]) = addsub_sse4_1(u[2], u[13], clamp_lo, clamp_hi);
    (buf[3], buf[12]) = addsub_sse4_1(u[3], u[12], clamp_lo, clamp_hi);
    (buf[4], buf[11]) = addsub_sse4_1(u[4], u[11], clamp_lo, clamp_hi);
    (buf[5], buf[10]) = addsub_sse4_1(u[5], u[10], clamp_lo, clamp_hi);
    (buf[6], buf[9]) = addsub_sse4_1(u[6], u[9], clamp_lo, clamp_hi);
    (buf[7], buf[8]) = addsub_sse4_1(u[7], u[8], clamp_lo, clamp_hi);

    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo_out, clamp_hi_out);
    }
}

#[target_feature(enable = "sse4.1")]
fn iadst16x16_low1_sse4_1(
    buf: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut zero: __m128i = _mm_setzero_si128();
    let mut v: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut x: __m128i;
    let mut y: __m128i;
    let mut temp1: __m128i;
    let mut temp2: __m128i;
    // stage 0
    // stage 1
    // stage 2
    x = _mm_mullo_epi32(buf[0], cospi62);
    v[0] = _mm_add_epi32(x, rnding);
    v[0] = _mm_sra_epi32(v[0], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[0], cospi2);
    v[1] = _mm_sub_epi32(zero, x);
    v[1] = _mm_add_epi32(v[1], rnding);
    v[1] = _mm_sra_epi32(v[1], _mm_cvtsi32_si128(bit));

    // stage 3
    v[8] = v[0];
    v[9] = v[1];

    // stage 4
    temp1 = _mm_mullo_epi32(v[8], cospi8);
    x = _mm_mullo_epi32(v[9], cospi56);
    temp1 = _mm_add_epi32(temp1, x);
    temp1 = _mm_add_epi32(temp1, rnding);
    temp1 = _mm_sra_epi32(temp1, _mm_cvtsi32_si128(bit));

    temp2 = _mm_mullo_epi32(v[8], cospi56);
    x = _mm_mullo_epi32(v[9], cospi8);
    temp2 = _mm_sub_epi32(temp2, x);
    temp2 = _mm_add_epi32(temp2, rnding);
    temp2 = _mm_sra_epi32(temp2, _mm_cvtsi32_si128(bit));
    v[8] = temp1;
    v[9] = temp2;

    // stage 5
    v[4] = v[0];
    v[5] = v[1];
    v[12] = v[8];
    v[13] = v[9];

    // stage 6
    temp1 = _mm_mullo_epi32(v[4], cospi16);
    x = _mm_mullo_epi32(v[5], cospi48);
    temp1 = _mm_add_epi32(temp1, x);
    temp1 = _mm_add_epi32(temp1, rnding);
    temp1 = _mm_sra_epi32(temp1, _mm_cvtsi32_si128(bit));

    temp2 = _mm_mullo_epi32(v[4], cospi48);
    x = _mm_mullo_epi32(v[5], cospi16);
    temp2 = _mm_sub_epi32(temp2, x);
    temp2 = _mm_add_epi32(temp2, rnding);
    temp2 = _mm_sra_epi32(temp2, _mm_cvtsi32_si128(bit));
    v[4] = temp1;
    v[5] = temp2;

    temp1 = _mm_mullo_epi32(v[12], cospi16);
    x = _mm_mullo_epi32(v[13], cospi48);
    temp1 = _mm_add_epi32(temp1, x);
    temp1 = _mm_add_epi32(temp1, rnding);
    temp1 = _mm_sra_epi32(temp1, _mm_cvtsi32_si128(bit));

    temp2 = _mm_mullo_epi32(v[12], cospi48);
    x = _mm_mullo_epi32(v[13], cospi16);
    temp2 = _mm_sub_epi32(temp2, x);
    temp2 = _mm_add_epi32(temp2, rnding);
    temp2 = _mm_sra_epi32(temp2, _mm_cvtsi32_si128(bit));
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
    y = _mm_mullo_epi32(v[2], cospi32);
    x = _mm_mullo_epi32(v[3], cospi32);
    v[2] = _mm_add_epi32(y, x);
    v[2] = _mm_add_epi32(v[2], rnding);
    v[2] = _mm_sra_epi32(v[2], _mm_cvtsi32_si128(bit));

    v[3] = _mm_sub_epi32(y, x);
    v[3] = _mm_add_epi32(v[3], rnding);
    v[3] = _mm_sra_epi32(v[3], _mm_cvtsi32_si128(bit));

    y = _mm_mullo_epi32(v[6], cospi32);
    x = _mm_mullo_epi32(v[7], cospi32);
    v[6] = _mm_add_epi32(y, x);
    v[6] = _mm_add_epi32(v[6], rnding);
    v[6] = _mm_sra_epi32(v[6], _mm_cvtsi32_si128(bit));

    v[7] = _mm_sub_epi32(y, x);
    v[7] = _mm_add_epi32(v[7], rnding);
    v[7] = _mm_sra_epi32(v[7], _mm_cvtsi32_si128(bit));

    y = _mm_mullo_epi32(v[10], cospi32);
    x = _mm_mullo_epi32(v[11], cospi32);
    v[10] = _mm_add_epi32(y, x);
    v[10] = _mm_add_epi32(v[10], rnding);
    v[10] = _mm_sra_epi32(v[10], _mm_cvtsi32_si128(bit));

    v[11] = _mm_sub_epi32(y, x);
    v[11] = _mm_add_epi32(v[11], rnding);
    v[11] = _mm_sra_epi32(v[11], _mm_cvtsi32_si128(bit));

    y = _mm_mullo_epi32(v[14], cospi32);
    x = _mm_mullo_epi32(v[15], cospi32);
    v[14] = _mm_add_epi32(y, x);
    v[14] = _mm_add_epi32(v[14], rnding);
    v[14] = _mm_sra_epi32(v[14], _mm_cvtsi32_si128(bit));

    v[15] = _mm_sub_epi32(y, x);
    v[15] = _mm_add_epi32(v[15], rnding);
    v[15] = _mm_sra_epi32(v[15], _mm_cvtsi32_si128(bit));

    // stage 9
    if do_cols != 0 {
        buf[0] = v[0];
        buf[1] = _mm_sub_epi32(zero, v[8]);
        buf[2] = v[12];
        buf[3] = _mm_sub_epi32(zero, v[4]);
        buf[4] = v[6];
        buf[5] = _mm_sub_epi32(zero, v[14]);
        buf[6] = v[10];
        buf[7] = _mm_sub_epi32(zero, v[2]);
        buf[8] = v[3];
        buf[9] = _mm_sub_epi32(zero, v[11]);
        buf[10] = v[15];
        buf[11] = _mm_sub_epi32(zero, v[7]);
        buf[12] = v[5];
        buf[13] = _mm_sub_epi32(zero, v[13]);
        buf[14] = v[9];
        buf[15] = _mm_sub_epi32(zero, v[1]);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        (buf[0], buf[1]) = neg_shift_sse4_1(v[0], v[8], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[2], buf[3]) = neg_shift_sse4_1(v[12], v[4], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[4], buf[5]) = neg_shift_sse4_1(v[6], v[14], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[6], buf[7]) = neg_shift_sse4_1(v[10], v[2], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[8], buf[9]) = neg_shift_sse4_1(v[3], v[11], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[10], buf[11]) = neg_shift_sse4_1(v[15], v[7], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[12], buf[13]) = neg_shift_sse4_1(v[5], v[13], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[14], buf[15]) = neg_shift_sse4_1(v[9], v[1], clamp_lo_out, clamp_hi_out, out_shift);
    }
}

#[target_feature(enable = "sse4.1")]
fn iadst16x16_low8_sse4_1(
    buf: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let mut cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let mut cospi18: __m128i = _mm_set1_epi32(cospi[18]);
    let mut cospi46: __m128i = _mm_set1_epi32(cospi[46]);
    let mut cospi26: __m128i = _mm_set1_epi32(cospi[26]);
    let mut cospi38: __m128i = _mm_set1_epi32(cospi[38]);
    let mut cospi34: __m128i = _mm_set1_epi32(cospi[34]);
    let mut cospi30: __m128i = _mm_set1_epi32(cospi[30]);
    let mut cospi42: __m128i = _mm_set1_epi32(cospi[42]);
    let mut cospi22: __m128i = _mm_set1_epi32(cospi[22]);
    let mut cospi50: __m128i = _mm_set1_epi32(cospi[50]);
    let mut cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let mut cospi58: __m128i = _mm_set1_epi32(cospi[58]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut zero: __m128i = _mm_setzero_si128();
    let mut u: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut x: __m128i;
    let mut y: __m128i;

    // stage 0
    // stage 1
    // stage 2
    x = _mm_mullo_epi32(buf[0], cospi62);
    u[0] = _mm_add_epi32(x, rnding);
    u[0] = _mm_sra_epi32(u[0], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[0], cospi2);
    u[1] = _mm_sub_epi32(zero, x);
    u[1] = _mm_add_epi32(u[1], rnding);
    u[1] = _mm_sra_epi32(u[1], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[2], cospi54);
    u[2] = _mm_add_epi32(x, rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[2], cospi10);
    u[3] = _mm_sub_epi32(zero, x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[4], cospi46);
    u[4] = _mm_add_epi32(x, rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[4], cospi18);
    u[5] = _mm_sub_epi32(zero, x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[6], cospi38);
    u[6] = _mm_add_epi32(x, rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(buf[6], cospi26);
    u[7] = _mm_sub_epi32(zero, x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    u[8] = _mm_mullo_epi32(buf[7], cospi34);
    u[8] = _mm_add_epi32(u[8], rnding);
    u[8] = _mm_sra_epi32(u[8], _mm_cvtsi32_si128(bit));

    u[9] = _mm_mullo_epi32(buf[7], cospi30);
    u[9] = _mm_add_epi32(u[9], rnding);
    u[9] = _mm_sra_epi32(u[9], _mm_cvtsi32_si128(bit));

    u[10] = _mm_mullo_epi32(buf[5], cospi42);
    u[10] = _mm_add_epi32(u[10], rnding);
    u[10] = _mm_sra_epi32(u[10], _mm_cvtsi32_si128(bit));

    u[11] = _mm_mullo_epi32(buf[5], cospi22);
    u[11] = _mm_add_epi32(u[11], rnding);
    u[11] = _mm_sra_epi32(u[11], _mm_cvtsi32_si128(bit));

    u[12] = _mm_mullo_epi32(buf[3], cospi50);
    u[12] = _mm_add_epi32(u[12], rnding);
    u[12] = _mm_sra_epi32(u[12], _mm_cvtsi32_si128(bit));

    u[13] = _mm_mullo_epi32(buf[3], cospi14);
    u[13] = _mm_add_epi32(u[13], rnding);
    u[13] = _mm_sra_epi32(u[13], _mm_cvtsi32_si128(bit));

    u[14] = _mm_mullo_epi32(buf[1], cospi58);
    u[14] = _mm_add_epi32(u[14], rnding);
    u[14] = _mm_sra_epi32(u[14], _mm_cvtsi32_si128(bit));

    u[15] = _mm_mullo_epi32(buf[1], cospi6);
    u[15] = _mm_add_epi32(u[15], rnding);
    u[15] = _mm_sra_epi32(u[15], _mm_cvtsi32_si128(bit));

    // stage 3
    (u[0], u[8]) = addsub_sse4_1(u[0], u[8], clamp_lo, clamp_hi);
    (u[1], u[9]) = addsub_sse4_1(u[1], u[9], clamp_lo, clamp_hi);
    (u[2], u[10]) = addsub_sse4_1(u[2], u[10], clamp_lo, clamp_hi);
    (u[3], u[11]) = addsub_sse4_1(u[3], u[11], clamp_lo, clamp_hi);
    (u[4], u[12]) = addsub_sse4_1(u[4], u[12], clamp_lo, clamp_hi);
    (u[5], u[13]) = addsub_sse4_1(u[5], u[13], clamp_lo, clamp_hi);
    (u[6], u[14]) = addsub_sse4_1(u[6], u[14], clamp_lo, clamp_hi);
    (u[7], u[15]) = addsub_sse4_1(u[7], u[15], clamp_lo, clamp_hi);

    // stage 4
    y = _mm_mullo_epi32(u[8], cospi56);
    x = _mm_mullo_epi32(u[9], cospi56);
    u[8] = _mm_mullo_epi32(u[8], cospi8);
    u[8] = _mm_add_epi32(u[8], x);
    u[8] = _mm_add_epi32(u[8], rnding);
    u[8] = _mm_sra_epi32(u[8], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[9], cospi8);
    u[9] = _mm_sub_epi32(y, x);
    u[9] = _mm_add_epi32(u[9], rnding);
    u[9] = _mm_sra_epi32(u[9], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[11], cospi24);
    y = _mm_mullo_epi32(u[10], cospi24);
    u[10] = _mm_mullo_epi32(u[10], cospi40);
    u[10] = _mm_add_epi32(u[10], x);
    u[10] = _mm_add_epi32(u[10], rnding);
    u[10] = _mm_sra_epi32(u[10], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[11], cospi40);
    u[11] = _mm_sub_epi32(y, x);
    u[11] = _mm_add_epi32(u[11], rnding);
    u[11] = _mm_sra_epi32(u[11], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[13], cospi8);
    y = _mm_mullo_epi32(u[12], cospi8);
    u[12] = _mm_mullo_epi32(u[12], cospim56);
    u[12] = _mm_add_epi32(u[12], x);
    u[12] = _mm_add_epi32(u[12], rnding);
    u[12] = _mm_sra_epi32(u[12], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[13], cospim56);
    u[13] = _mm_sub_epi32(y, x);
    u[13] = _mm_add_epi32(u[13], rnding);
    u[13] = _mm_sra_epi32(u[13], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[15], cospi40);
    y = _mm_mullo_epi32(u[14], cospi40);
    u[14] = _mm_mullo_epi32(u[14], cospim24);
    u[14] = _mm_add_epi32(u[14], x);
    u[14] = _mm_add_epi32(u[14], rnding);
    u[14] = _mm_sra_epi32(u[14], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[15], cospim24);
    u[15] = _mm_sub_epi32(y, x);
    u[15] = _mm_add_epi32(u[15], rnding);
    u[15] = _mm_sra_epi32(u[15], _mm_cvtsi32_si128(bit));

    // stage 5
    (u[0], u[4]) = addsub_sse4_1(u[0], u[4], clamp_lo, clamp_hi);
    (u[1], u[5]) = addsub_sse4_1(u[1], u[5], clamp_lo, clamp_hi);
    (u[2], u[6]) = addsub_sse4_1(u[2], u[6], clamp_lo, clamp_hi);
    (u[3], u[7]) = addsub_sse4_1(u[3], u[7], clamp_lo, clamp_hi);
    (u[8], u[12]) = addsub_sse4_1(u[8], u[12], clamp_lo, clamp_hi);
    (u[9], u[13]) = addsub_sse4_1(u[9], u[13], clamp_lo, clamp_hi);
    (u[10], u[14]) = addsub_sse4_1(u[10], u[14], clamp_lo, clamp_hi);
    (u[11], u[15]) = addsub_sse4_1(u[11], u[15], clamp_lo, clamp_hi);

    // stage 6
    x = _mm_mullo_epi32(u[5], cospi48);
    y = _mm_mullo_epi32(u[4], cospi48);
    u[4] = _mm_mullo_epi32(u[4], cospi16);
    u[4] = _mm_add_epi32(u[4], x);
    u[4] = _mm_add_epi32(u[4], rnding);
    u[4] = _mm_sra_epi32(u[4], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[5], cospi16);
    u[5] = _mm_sub_epi32(y, x);
    u[5] = _mm_add_epi32(u[5], rnding);
    u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[7], cospi16);
    y = _mm_mullo_epi32(u[6], cospi16);
    u[6] = _mm_mullo_epi32(u[6], cospim48);
    u[6] = _mm_add_epi32(u[6], x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[7], cospim48);
    u[7] = _mm_sub_epi32(y, x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[13], cospi48);
    y = _mm_mullo_epi32(u[12], cospi48);
    u[12] = _mm_mullo_epi32(u[12], cospi16);
    u[12] = _mm_add_epi32(u[12], x);
    u[12] = _mm_add_epi32(u[12], rnding);
    u[12] = _mm_sra_epi32(u[12], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[13], cospi16);
    u[13] = _mm_sub_epi32(y, x);
    u[13] = _mm_add_epi32(u[13], rnding);
    u[13] = _mm_sra_epi32(u[13], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[15], cospi16);
    y = _mm_mullo_epi32(u[14], cospi16);
    u[14] = _mm_mullo_epi32(u[14], cospim48);
    u[14] = _mm_add_epi32(u[14], x);
    u[14] = _mm_add_epi32(u[14], rnding);
    u[14] = _mm_sra_epi32(u[14], _mm_cvtsi32_si128(bit));

    x = _mm_mullo_epi32(u[15], cospim48);
    u[15] = _mm_sub_epi32(y, x);
    u[15] = _mm_add_epi32(u[15], rnding);
    u[15] = _mm_sra_epi32(u[15], _mm_cvtsi32_si128(bit));

    // stage 7
    (u[0], u[2]) = addsub_sse4_1(u[0], u[2], clamp_lo, clamp_hi);
    (u[1], u[3]) = addsub_sse4_1(u[1], u[3], clamp_lo, clamp_hi);
    (u[4], u[6]) = addsub_sse4_1(u[4], u[6], clamp_lo, clamp_hi);
    (u[5], u[7]) = addsub_sse4_1(u[5], u[7], clamp_lo, clamp_hi);
    (u[8], u[10]) = addsub_sse4_1(u[8], u[10], clamp_lo, clamp_hi);
    (u[9], u[11]) = addsub_sse4_1(u[9], u[11], clamp_lo, clamp_hi);
    (u[12], u[14]) = addsub_sse4_1(u[12], u[14], clamp_lo, clamp_hi);
    (u[13], u[15]) = addsub_sse4_1(u[13], u[15], clamp_lo, clamp_hi);

    // stage 8
    y = _mm_mullo_epi32(u[2], cospi32);
    x = _mm_mullo_epi32(u[3], cospi32);
    u[2] = _mm_add_epi32(y, x);
    u[2] = _mm_add_epi32(u[2], rnding);
    u[2] = _mm_sra_epi32(u[2], _mm_cvtsi32_si128(bit));

    u[3] = _mm_sub_epi32(y, x);
    u[3] = _mm_add_epi32(u[3], rnding);
    u[3] = _mm_sra_epi32(u[3], _mm_cvtsi32_si128(bit));
    y = _mm_mullo_epi32(u[6], cospi32);
    x = _mm_mullo_epi32(u[7], cospi32);
    u[6] = _mm_add_epi32(y, x);
    u[6] = _mm_add_epi32(u[6], rnding);
    u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

    u[7] = _mm_sub_epi32(y, x);
    u[7] = _mm_add_epi32(u[7], rnding);
    u[7] = _mm_sra_epi32(u[7], _mm_cvtsi32_si128(bit));

    y = _mm_mullo_epi32(u[10], cospi32);
    x = _mm_mullo_epi32(u[11], cospi32);
    u[10] = _mm_add_epi32(y, x);
    u[10] = _mm_add_epi32(u[10], rnding);
    u[10] = _mm_sra_epi32(u[10], _mm_cvtsi32_si128(bit));

    u[11] = _mm_sub_epi32(y, x);
    u[11] = _mm_add_epi32(u[11], rnding);
    u[11] = _mm_sra_epi32(u[11], _mm_cvtsi32_si128(bit));

    y = _mm_mullo_epi32(u[14], cospi32);
    x = _mm_mullo_epi32(u[15], cospi32);
    u[14] = _mm_add_epi32(y, x);
    u[14] = _mm_add_epi32(u[14], rnding);
    u[14] = _mm_sra_epi32(u[14], _mm_cvtsi32_si128(bit));

    u[15] = _mm_sub_epi32(y, x);
    u[15] = _mm_add_epi32(u[15], rnding);
    u[15] = _mm_sra_epi32(u[15], _mm_cvtsi32_si128(bit));

    // stage 9
    if do_cols != 0 {
        buf[0] = u[0];
        buf[1] = _mm_sub_epi32(zero, u[8]);
        buf[2] = u[12];
        buf[3] = _mm_sub_epi32(zero, u[4]);
        buf[4] = u[6];
        buf[5] = _mm_sub_epi32(zero, u[14]);
        buf[6] = u[10];
        buf[7] = _mm_sub_epi32(zero, u[2]);
        buf[8] = u[3];
        buf[9] = _mm_sub_epi32(zero, u[11]);
        buf[10] = u[15];
        buf[11] = _mm_sub_epi32(zero, u[7]);
        buf[12] = u[5];
        buf[13] = _mm_sub_epi32(zero, u[13]);
        buf[14] = u[9];
        buf[15] = _mm_sub_epi32(zero, u[1]);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        (buf[0], buf[1]) = neg_shift_sse4_1(u[0], u[8], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[2], buf[3]) = neg_shift_sse4_1(u[12], u[4], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[4], buf[5]) = neg_shift_sse4_1(u[6], u[14], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[6], buf[7]) = neg_shift_sse4_1(u[10], u[2], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[8], buf[9]) = neg_shift_sse4_1(u[3], u[11], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[10], buf[11]) = neg_shift_sse4_1(u[15], u[7], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[12], buf[13]) = neg_shift_sse4_1(u[5], u[13], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[14], buf[15]) = neg_shift_sse4_1(u[9], u[1], clamp_lo_out, clamp_hi_out, out_shift);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct16x16_sse4_1(
    buf: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospim4: __m128i = _mm_set1_epi32(-cospi[4]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospim20: __m128i = _mm_set1_epi32(-cospi[20]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let mut cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut u: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut v: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut x: __m128i;
    let mut y: __m128i;

    {
        // stage 0
        // stage 1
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

        v[8] = half_btf_val_sse4_1(cospi60, u[8], cospim4, u[15], rnding, bit);
        v[9] = half_btf_val_sse4_1(cospi28, u[9], cospim36, u[14], rnding, bit);
        v[10] = half_btf_val_sse4_1(cospi44, u[10], cospim20, u[13], rnding, bit);
        v[11] = half_btf_val_sse4_1(cospi12, u[11], cospim52, u[12], rnding, bit);
        v[12] = half_btf_val_sse4_1(cospi52, u[11], cospi12, u[12], rnding, bit);
        v[13] = half_btf_val_sse4_1(cospi20, u[10], cospi44, u[13], rnding, bit);
        v[14] = half_btf_val_sse4_1(cospi36, u[9], cospi28, u[14], rnding, bit);
        v[15] = half_btf_val_sse4_1(cospi4, u[8], cospi60, u[15], rnding, bit);

        // stage 3
        u[0] = v[0];
        u[1] = v[1];
        u[2] = v[2];
        u[3] = v[3];
        u[4] = half_btf_val_sse4_1(cospi56, v[4], cospim8, v[7], rnding, bit);
        u[5] = half_btf_val_sse4_1(cospi24, v[5], cospim40, v[6], rnding, bit);
        u[6] = half_btf_val_sse4_1(cospi40, v[5], cospi24, v[6], rnding, bit);
        u[7] = half_btf_val_sse4_1(cospi8, v[4], cospi56, v[7], rnding, bit);
        (u[8], u[9]) = addsub_sse4_1(v[8], v[9], clamp_lo, clamp_hi);
        (u[11], u[10]) = addsub_sse4_1(v[11], v[10], clamp_lo, clamp_hi);
        (u[12], u[13]) = addsub_sse4_1(v[12], v[13], clamp_lo, clamp_hi);
        (u[15], u[14]) = addsub_sse4_1(v[15], v[14], clamp_lo, clamp_hi);

        // stage 4
        x = _mm_mullo_epi32(u[0], cospi32);
        y = _mm_mullo_epi32(u[1], cospi32);
        v[0] = _mm_add_epi32(x, y);
        v[0] = _mm_add_epi32(v[0], rnding);
        v[0] = _mm_sra_epi32(v[0], _mm_cvtsi32_si128(bit));

        v[1] = _mm_sub_epi32(x, y);
        v[1] = _mm_add_epi32(v[1], rnding);
        v[1] = _mm_sra_epi32(v[1], _mm_cvtsi32_si128(bit));

        v[2] = half_btf_val_sse4_1(cospi48, u[2], cospim16, u[3], rnding, bit);
        v[3] = half_btf_val_sse4_1(cospi16, u[2], cospi48, u[3], rnding, bit);
        (v[4], v[5]) = addsub_sse4_1(u[4], u[5], clamp_lo, clamp_hi);
        (v[7], v[6]) = addsub_sse4_1(u[7], u[6], clamp_lo, clamp_hi);
        v[8] = u[8];
        v[9] = half_btf_val_sse4_1(cospim16, u[9], cospi48, u[14], rnding, bit);
        v[10] = half_btf_val_sse4_1(cospim48, u[10], cospim16, u[13], rnding, bit);
        v[11] = u[11];
        v[12] = u[12];
        v[13] = half_btf_val_sse4_1(cospim16, u[10], cospi48, u[13], rnding, bit);
        v[14] = half_btf_val_sse4_1(cospi48, u[9], cospi16, u[14], rnding, bit);
        v[15] = u[15];

        // stage 5
        (u[0], u[3]) = addsub_sse4_1(v[0], v[3], clamp_lo, clamp_hi);
        (u[1], u[2]) = addsub_sse4_1(v[1], v[2], clamp_lo, clamp_hi);
        u[4] = v[4];

        x = _mm_mullo_epi32(v[5], cospi32);
        y = _mm_mullo_epi32(v[6], cospi32);
        u[5] = _mm_sub_epi32(y, x);
        u[5] = _mm_add_epi32(u[5], rnding);
        u[5] = _mm_sra_epi32(u[5], _mm_cvtsi32_si128(bit));

        u[6] = _mm_add_epi32(y, x);
        u[6] = _mm_add_epi32(u[6], rnding);
        u[6] = _mm_sra_epi32(u[6], _mm_cvtsi32_si128(bit));

        u[7] = v[7];
        (u[8], u[11]) = addsub_sse4_1(v[8], v[11], clamp_lo, clamp_hi);
        (u[9], u[10]) = addsub_sse4_1(v[9], v[10], clamp_lo, clamp_hi);
        (u[15], u[12]) = addsub_sse4_1(v[15], v[12], clamp_lo, clamp_hi);
        (u[14], u[13]) = addsub_sse4_1(v[14], v[13], clamp_lo, clamp_hi);

        // stage 6
        (v[0], v[7]) = addsub_sse4_1(u[0], u[7], clamp_lo, clamp_hi);
        (v[1], v[6]) = addsub_sse4_1(u[1], u[6], clamp_lo, clamp_hi);
        (v[2], v[5]) = addsub_sse4_1(u[2], u[5], clamp_lo, clamp_hi);
        (v[3], v[4]) = addsub_sse4_1(u[3], u[4], clamp_lo, clamp_hi);
        v[8] = u[8];
        v[9] = u[9];

        x = _mm_mullo_epi32(u[10], cospi32);
        y = _mm_mullo_epi32(u[13], cospi32);
        v[10] = _mm_sub_epi32(y, x);
        v[10] = _mm_add_epi32(v[10], rnding);
        v[10] = _mm_sra_epi32(v[10], _mm_cvtsi32_si128(bit));

        v[13] = _mm_add_epi32(x, y);
        v[13] = _mm_add_epi32(v[13], rnding);
        v[13] = _mm_sra_epi32(v[13], _mm_cvtsi32_si128(bit));

        x = _mm_mullo_epi32(u[11], cospi32);
        y = _mm_mullo_epi32(u[12], cospi32);
        v[11] = _mm_sub_epi32(y, x);
        v[11] = _mm_add_epi32(v[11], rnding);
        v[11] = _mm_sra_epi32(v[11], _mm_cvtsi32_si128(bit));

        v[12] = _mm_add_epi32(x, y);
        v[12] = _mm_add_epi32(v[12], rnding);
        v[12] = _mm_sra_epi32(v[12], _mm_cvtsi32_si128(bit));

        v[14] = u[14];
        v[15] = u[15];

        // stage 7
        (buf[0], buf[15]) = addsub_sse4_1(v[0], v[15], clamp_lo, clamp_hi);
        (buf[1], buf[14]) = addsub_sse4_1(v[1], v[14], clamp_lo, clamp_hi);
        (buf[2], buf[13]) = addsub_sse4_1(v[2], v[13], clamp_lo, clamp_hi);
        (buf[3], buf[12]) = addsub_sse4_1(v[3], v[12], clamp_lo, clamp_hi);
        (buf[4], buf[11]) = addsub_sse4_1(v[4], v[11], clamp_lo, clamp_hi);
        (buf[5], buf[10]) = addsub_sse4_1(v[5], v[10], clamp_lo, clamp_hi);
        (buf[6], buf[9]) = addsub_sse4_1(v[6], v[9], clamp_lo, clamp_hi);
        (buf[7], buf[8]) = addsub_sse4_1(v[7], v[8], clamp_lo, clamp_hi);

        if do_cols == 0 {
            let mut log_range_out: i32 = get_log_range_out(bd);
            let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
            let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
            round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo_out, clamp_hi_out);
        }
    }
}

#[target_feature(enable = "sse4.1")]
fn iadst16x16_sse4_1(
    buf: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let mut cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let mut cospi18: __m128i = _mm_set1_epi32(cospi[18]);
    let mut cospi46: __m128i = _mm_set1_epi32(cospi[46]);
    let mut cospi26: __m128i = _mm_set1_epi32(cospi[26]);
    let mut cospi38: __m128i = _mm_set1_epi32(cospi[38]);
    let mut cospi34: __m128i = _mm_set1_epi32(cospi[34]);
    let mut cospi30: __m128i = _mm_set1_epi32(cospi[30]);
    let mut cospi42: __m128i = _mm_set1_epi32(cospi[42]);
    let mut cospi22: __m128i = _mm_set1_epi32(cospi[22]);
    let mut cospi50: __m128i = _mm_set1_epi32(cospi[50]);
    let mut cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let mut cospi58: __m128i = _mm_set1_epi32(cospi[58]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut zero: __m128i = _mm_setzero_si128();
    let mut u: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut v: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut x: __m128i;
    let mut y: __m128i;
    // Calculate the column 0, 1, 2, 3
    // stage 0
    // stage 1
    // stage 2
    v[0] = _mm_mullo_epi32(buf[15], cospi2);
    x = _mm_mullo_epi32(buf[0], cospi62);
    v[0] = _mm_add_epi32(v[0], x);
    v[0] = _mm_add_epi32(v[0], rnding);
    v[0] = _mm_sra_epi32(v[0], _mm_cvtsi32_si128(bit));

    v[1] = _mm_mullo_epi32(buf[15], cospi62);
    x = _mm_mullo_epi32(buf[0], cospi2);
    v[1] = _mm_sub_epi32(v[1], x);
    v[1] = _mm_add_epi32(v[1], rnding);
    v[1] = _mm_sra_epi32(v[1], _mm_cvtsi32_si128(bit));

    v[2] = _mm_mullo_epi32(buf[13], cospi10);
    x = _mm_mullo_epi32(buf[2], cospi54);
    v[2] = _mm_add_epi32(v[2], x);
    v[2] = _mm_add_epi32(v[2], rnding);
    v[2] = _mm_sra_epi32(v[2], _mm_cvtsi32_si128(bit));

    v[3] = _mm_mullo_epi32(buf[13], cospi54);
    x = _mm_mullo_epi32(buf[2], cospi10);
    v[3] = _mm_sub_epi32(v[3], x);
    v[3] = _mm_add_epi32(v[3], rnding);
    v[3] = _mm_sra_epi32(v[3], _mm_cvtsi32_si128(bit));

    v[4] = _mm_mullo_epi32(buf[11], cospi18);
    x = _mm_mullo_epi32(buf[4], cospi46);
    v[4] = _mm_add_epi32(v[4], x);
    v[4] = _mm_add_epi32(v[4], rnding);
    v[4] = _mm_sra_epi32(v[4], _mm_cvtsi32_si128(bit));

    v[5] = _mm_mullo_epi32(buf[11], cospi46);
    x = _mm_mullo_epi32(buf[4], cospi18);
    v[5] = _mm_sub_epi32(v[5], x);
    v[5] = _mm_add_epi32(v[5], rnding);
    v[5] = _mm_sra_epi32(v[5], _mm_cvtsi32_si128(bit));

    v[6] = _mm_mullo_epi32(buf[9], cospi26);
    x = _mm_mullo_epi32(buf[6], cospi38);
    v[6] = _mm_add_epi32(v[6], x);
    v[6] = _mm_add_epi32(v[6], rnding);
    v[6] = _mm_sra_epi32(v[6], _mm_cvtsi32_si128(bit));

    v[7] = _mm_mullo_epi32(buf[9], cospi38);
    x = _mm_mullo_epi32(buf[6], cospi26);
    v[7] = _mm_sub_epi32(v[7], x);
    v[7] = _mm_add_epi32(v[7], rnding);
    v[7] = _mm_sra_epi32(v[7], _mm_cvtsi32_si128(bit));

    v[8] = _mm_mullo_epi32(buf[7], cospi34);
    x = _mm_mullo_epi32(buf[8], cospi30);
    v[8] = _mm_add_epi32(v[8], x);
    v[8] = _mm_add_epi32(v[8], rnding);
    v[8] = _mm_sra_epi32(v[8], _mm_cvtsi32_si128(bit));

    v[9] = _mm_mullo_epi32(buf[7], cospi30);
    x = _mm_mullo_epi32(buf[8], cospi34);
    v[9] = _mm_sub_epi32(v[9], x);
    v[9] = _mm_add_epi32(v[9], rnding);
    v[9] = _mm_sra_epi32(v[9], _mm_cvtsi32_si128(bit));

    v[10] = _mm_mullo_epi32(buf[5], cospi42);
    x = _mm_mullo_epi32(buf[10], cospi22);
    v[10] = _mm_add_epi32(v[10], x);
    v[10] = _mm_add_epi32(v[10], rnding);
    v[10] = _mm_sra_epi32(v[10], _mm_cvtsi32_si128(bit));

    v[11] = _mm_mullo_epi32(buf[5], cospi22);
    x = _mm_mullo_epi32(buf[10], cospi42);
    v[11] = _mm_sub_epi32(v[11], x);
    v[11] = _mm_add_epi32(v[11], rnding);
    v[11] = _mm_sra_epi32(v[11], _mm_cvtsi32_si128(bit));

    v[12] = _mm_mullo_epi32(buf[3], cospi50);
    x = _mm_mullo_epi32(buf[12], cospi14);
    v[12] = _mm_add_epi32(v[12], x);
    v[12] = _mm_add_epi32(v[12], rnding);
    v[12] = _mm_sra_epi32(v[12], _mm_cvtsi32_si128(bit));

    v[13] = _mm_mullo_epi32(buf[3], cospi14);
    x = _mm_mullo_epi32(buf[12], cospi50);
    v[13] = _mm_sub_epi32(v[13], x);
    v[13] = _mm_add_epi32(v[13], rnding);
    v[13] = _mm_sra_epi32(v[13], _mm_cvtsi32_si128(bit));

    v[14] = _mm_mullo_epi32(buf[1], cospi58);
    x = _mm_mullo_epi32(buf[14], cospi6);
    v[14] = _mm_add_epi32(v[14], x);
    v[14] = _mm_add_epi32(v[14], rnding);
    v[14] = _mm_sra_epi32(v[14], _mm_cvtsi32_si128(bit));

    v[15] = _mm_mullo_epi32(buf[1], cospi6);
    x = _mm_mullo_epi32(buf[14], cospi58);
    v[15] = _mm_sub_epi32(v[15], x);
    v[15] = _mm_add_epi32(v[15], rnding);
    v[15] = _mm_sra_epi32(v[15], _mm_cvtsi32_si128(bit));

    // stage 3
    (u[0], u[8]) = addsub_sse4_1(v[0], v[8], clamp_lo, clamp_hi);
    (u[1], u[9]) = addsub_sse4_1(v[1], v[9], clamp_lo, clamp_hi);
    (u[2], u[10]) = addsub_sse4_1(v[2], v[10], clamp_lo, clamp_hi);
    (u[3], u[11]) = addsub_sse4_1(v[3], v[11], clamp_lo, clamp_hi);
    (u[4], u[12]) = addsub_sse4_1(v[4], v[12], clamp_lo, clamp_hi);
    (u[5], u[13]) = addsub_sse4_1(v[5], v[13], clamp_lo, clamp_hi);
    (u[6], u[14]) = addsub_sse4_1(v[6], v[14], clamp_lo, clamp_hi);
    (u[7], u[15]) = addsub_sse4_1(v[7], v[15], clamp_lo, clamp_hi);

    // stage 4
    v[0] = u[0];
    v[1] = u[1];
    v[2] = u[2];
    v[3] = u[3];
    v[4] = u[4];
    v[5] = u[5];
    v[6] = u[6];
    v[7] = u[7];

    v[8] = _mm_mullo_epi32(u[8], cospi8);
    x = _mm_mullo_epi32(u[9], cospi56);
    v[8] = _mm_add_epi32(v[8], x);
    v[8] = _mm_add_epi32(v[8], rnding);
    v[8] = _mm_sra_epi32(v[8], _mm_cvtsi32_si128(bit));

    v[9] = _mm_mullo_epi32(u[8], cospi56);
    x = _mm_mullo_epi32(u[9], cospi8);
    v[9] = _mm_sub_epi32(v[9], x);
    v[9] = _mm_add_epi32(v[9], rnding);
    v[9] = _mm_sra_epi32(v[9], _mm_cvtsi32_si128(bit));

    v[10] = _mm_mullo_epi32(u[10], cospi40);
    x = _mm_mullo_epi32(u[11], cospi24);
    v[10] = _mm_add_epi32(v[10], x);
    v[10] = _mm_add_epi32(v[10], rnding);
    v[10] = _mm_sra_epi32(v[10], _mm_cvtsi32_si128(bit));

    v[11] = _mm_mullo_epi32(u[10], cospi24);
    x = _mm_mullo_epi32(u[11], cospi40);
    v[11] = _mm_sub_epi32(v[11], x);
    v[11] = _mm_add_epi32(v[11], rnding);
    v[11] = _mm_sra_epi32(v[11], _mm_cvtsi32_si128(bit));

    v[12] = _mm_mullo_epi32(u[12], cospim56);
    x = _mm_mullo_epi32(u[13], cospi8);
    v[12] = _mm_add_epi32(v[12], x);
    v[12] = _mm_add_epi32(v[12], rnding);
    v[12] = _mm_sra_epi32(v[12], _mm_cvtsi32_si128(bit));

    v[13] = _mm_mullo_epi32(u[12], cospi8);
    x = _mm_mullo_epi32(u[13], cospim56);
    v[13] = _mm_sub_epi32(v[13], x);
    v[13] = _mm_add_epi32(v[13], rnding);
    v[13] = _mm_sra_epi32(v[13], _mm_cvtsi32_si128(bit));

    v[14] = _mm_mullo_epi32(u[14], cospim24);
    x = _mm_mullo_epi32(u[15], cospi40);
    v[14] = _mm_add_epi32(v[14], x);
    v[14] = _mm_add_epi32(v[14], rnding);
    v[14] = _mm_sra_epi32(v[14], _mm_cvtsi32_si128(bit));

    v[15] = _mm_mullo_epi32(u[14], cospi40);
    x = _mm_mullo_epi32(u[15], cospim24);
    v[15] = _mm_sub_epi32(v[15], x);
    v[15] = _mm_add_epi32(v[15], rnding);
    v[15] = _mm_sra_epi32(v[15], _mm_cvtsi32_si128(bit));

    // stage 5
    (u[0], u[4]) = addsub_sse4_1(v[0], v[4], clamp_lo, clamp_hi);
    (u[1], u[5]) = addsub_sse4_1(v[1], v[5], clamp_lo, clamp_hi);
    (u[2], u[6]) = addsub_sse4_1(v[2], v[6], clamp_lo, clamp_hi);
    (u[3], u[7]) = addsub_sse4_1(v[3], v[7], clamp_lo, clamp_hi);
    (u[8], u[12]) = addsub_sse4_1(v[8], v[12], clamp_lo, clamp_hi);
    (u[9], u[13]) = addsub_sse4_1(v[9], v[13], clamp_lo, clamp_hi);
    (u[10], u[14]) = addsub_sse4_1(v[10], v[14], clamp_lo, clamp_hi);
    (u[11], u[15]) = addsub_sse4_1(v[11], v[15], clamp_lo, clamp_hi);

    // stage 6
    v[0] = u[0];
    v[1] = u[1];
    v[2] = u[2];
    v[3] = u[3];

    v[4] = _mm_mullo_epi32(u[4], cospi16);
    x = _mm_mullo_epi32(u[5], cospi48);
    v[4] = _mm_add_epi32(v[4], x);
    v[4] = _mm_add_epi32(v[4], rnding);
    v[4] = _mm_sra_epi32(v[4], _mm_cvtsi32_si128(bit));

    v[5] = _mm_mullo_epi32(u[4], cospi48);
    x = _mm_mullo_epi32(u[5], cospi16);
    v[5] = _mm_sub_epi32(v[5], x);
    v[5] = _mm_add_epi32(v[5], rnding);
    v[5] = _mm_sra_epi32(v[5], _mm_cvtsi32_si128(bit));

    v[6] = _mm_mullo_epi32(u[6], cospim48);
    x = _mm_mullo_epi32(u[7], cospi16);
    v[6] = _mm_add_epi32(v[6], x);
    v[6] = _mm_add_epi32(v[6], rnding);
    v[6] = _mm_sra_epi32(v[6], _mm_cvtsi32_si128(bit));

    v[7] = _mm_mullo_epi32(u[6], cospi16);
    x = _mm_mullo_epi32(u[7], cospim48);
    v[7] = _mm_sub_epi32(v[7], x);
    v[7] = _mm_add_epi32(v[7], rnding);
    v[7] = _mm_sra_epi32(v[7], _mm_cvtsi32_si128(bit));

    v[8] = u[8];
    v[9] = u[9];
    v[10] = u[10];
    v[11] = u[11];

    v[12] = _mm_mullo_epi32(u[12], cospi16);
    x = _mm_mullo_epi32(u[13], cospi48);
    v[12] = _mm_add_epi32(v[12], x);
    v[12] = _mm_add_epi32(v[12], rnding);
    v[12] = _mm_sra_epi32(v[12], _mm_cvtsi32_si128(bit));

    v[13] = _mm_mullo_epi32(u[12], cospi48);
    x = _mm_mullo_epi32(u[13], cospi16);
    v[13] = _mm_sub_epi32(v[13], x);
    v[13] = _mm_add_epi32(v[13], rnding);
    v[13] = _mm_sra_epi32(v[13], _mm_cvtsi32_si128(bit));

    v[14] = _mm_mullo_epi32(u[14], cospim48);
    x = _mm_mullo_epi32(u[15], cospi16);
    v[14] = _mm_add_epi32(v[14], x);
    v[14] = _mm_add_epi32(v[14], rnding);
    v[14] = _mm_sra_epi32(v[14], _mm_cvtsi32_si128(bit));

    v[15] = _mm_mullo_epi32(u[14], cospi16);
    x = _mm_mullo_epi32(u[15], cospim48);
    v[15] = _mm_sub_epi32(v[15], x);
    v[15] = _mm_add_epi32(v[15], rnding);
    v[15] = _mm_sra_epi32(v[15], _mm_cvtsi32_si128(bit));

    // stage 7
    (u[0], u[2]) = addsub_sse4_1(v[0], v[2], clamp_lo, clamp_hi);
    (u[1], u[3]) = addsub_sse4_1(v[1], v[3], clamp_lo, clamp_hi);
    (u[4], u[6]) = addsub_sse4_1(v[4], v[6], clamp_lo, clamp_hi);
    (u[5], u[7]) = addsub_sse4_1(v[5], v[7], clamp_lo, clamp_hi);
    (u[8], u[10]) = addsub_sse4_1(v[8], v[10], clamp_lo, clamp_hi);
    (u[9], u[11]) = addsub_sse4_1(v[9], v[11], clamp_lo, clamp_hi);
    (u[12], u[14]) = addsub_sse4_1(v[12], v[14], clamp_lo, clamp_hi);
    (u[13], u[15]) = addsub_sse4_1(v[13], v[15], clamp_lo, clamp_hi);

    // stage 8
    v[0] = u[0];
    v[1] = u[1];

    y = _mm_mullo_epi32(u[2], cospi32);
    x = _mm_mullo_epi32(u[3], cospi32);
    v[2] = _mm_add_epi32(y, x);
    v[2] = _mm_add_epi32(v[2], rnding);
    v[2] = _mm_sra_epi32(v[2], _mm_cvtsi32_si128(bit));

    v[3] = _mm_sub_epi32(y, x);
    v[3] = _mm_add_epi32(v[3], rnding);
    v[3] = _mm_sra_epi32(v[3], _mm_cvtsi32_si128(bit));

    v[4] = u[4];
    v[5] = u[5];

    y = _mm_mullo_epi32(u[6], cospi32);
    x = _mm_mullo_epi32(u[7], cospi32);
    v[6] = _mm_add_epi32(y, x);
    v[6] = _mm_add_epi32(v[6], rnding);
    v[6] = _mm_sra_epi32(v[6], _mm_cvtsi32_si128(bit));

    v[7] = _mm_sub_epi32(y, x);
    v[7] = _mm_add_epi32(v[7], rnding);
    v[7] = _mm_sra_epi32(v[7], _mm_cvtsi32_si128(bit));

    v[8] = u[8];
    v[9] = u[9];

    y = _mm_mullo_epi32(u[10], cospi32);
    x = _mm_mullo_epi32(u[11], cospi32);
    v[10] = _mm_add_epi32(y, x);
    v[10] = _mm_add_epi32(v[10], rnding);
    v[10] = _mm_sra_epi32(v[10], _mm_cvtsi32_si128(bit));

    v[11] = _mm_sub_epi32(y, x);
    v[11] = _mm_add_epi32(v[11], rnding);
    v[11] = _mm_sra_epi32(v[11], _mm_cvtsi32_si128(bit));

    v[12] = u[12];
    v[13] = u[13];

    y = _mm_mullo_epi32(u[14], cospi32);
    x = _mm_mullo_epi32(u[15], cospi32);
    v[14] = _mm_add_epi32(y, x);
    v[14] = _mm_add_epi32(v[14], rnding);
    v[14] = _mm_sra_epi32(v[14], _mm_cvtsi32_si128(bit));

    v[15] = _mm_sub_epi32(y, x);
    v[15] = _mm_add_epi32(v[15], rnding);
    v[15] = _mm_sra_epi32(v[15], _mm_cvtsi32_si128(bit));

    // stage 9
    if do_cols != 0 {
        buf[0] = v[0];
        buf[1] = _mm_sub_epi32(zero, v[8]);
        buf[2] = v[12];
        buf[3] = _mm_sub_epi32(zero, v[4]);
        buf[4] = v[6];
        buf[5] = _mm_sub_epi32(zero, v[14]);
        buf[6] = v[10];
        buf[7] = _mm_sub_epi32(zero, v[2]);
        buf[8] = v[3];
        buf[9] = _mm_sub_epi32(zero, v[11]);
        buf[10] = v[15];
        buf[11] = _mm_sub_epi32(zero, v[7]);
        buf[12] = v[5];
        buf[13] = _mm_sub_epi32(zero, v[13]);
        buf[14] = v[9];
        buf[15] = _mm_sub_epi32(zero, v[1]);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);

        (buf[0], buf[1]) = neg_shift_sse4_1(v[0], v[8], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[2], buf[3]) = neg_shift_sse4_1(v[12], v[4], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[4], buf[5]) = neg_shift_sse4_1(v[6], v[14], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[6], buf[7]) = neg_shift_sse4_1(v[10], v[2], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[8], buf[9]) = neg_shift_sse4_1(v[3], v[11], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[10], buf[11]) = neg_shift_sse4_1(v[15], v[7], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[12], buf[13]) = neg_shift_sse4_1(v[5], v[13], clamp_lo_out, clamp_hi_out, out_shift);
        (buf[14], buf[15]) = neg_shift_sse4_1(v[9], v[1], clamp_lo_out, clamp_hi_out, out_shift);
    }
}

#[target_feature(enable = "sse4.1")]
fn iidentity16_sse4_1(
    buf: &mut [__m128i; 16],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let _ = bit;
    let mut fact: __m128i = _mm_set1_epi32(2 * NewSqrt2);
    let mut offset: __m128i = _mm_set1_epi32(1 << (NewSqrt2Bits - 1));
    let mut a0_low: __m128i;
    let mut a0_high: __m128i;
    let mut a1_low: __m128i;
    let mut a1_high: __m128i;
    let mut zero: __m128i = _mm_setzero_si128();
    offset = _mm_unpacklo_epi32(offset, zero);

    for i in 0..16 {
        a0_low = _mm_mul_epi32(buf[i as usize], fact);
        a0_low = _mm_add_epi32(a0_low, offset);
        a0_low = _mm_srli_epi64::<NewSqrt2Bits>(a0_low);

        a0_high = _mm_srli_si128::<4>(buf[i as usize]);
        a0_high = _mm_mul_epi32(a0_high, fact);
        a0_high = _mm_add_epi32(a0_high, offset);
        a0_high = _mm_srli_epi64::<NewSqrt2Bits>(a0_high);

        a1_low = _mm_unpacklo_epi32(a0_low, a0_high);
        a1_high = _mm_unpackhi_epi32(a0_low, a0_high);
        buf[i as usize] = _mm_unpacklo_epi64(a1_low, a1_high);
    }

    if do_cols == 0 {
        let mut log_range: i32 = get_log_range_out(bd);
        let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
        let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct64x64_low1_sse4_1(
    buf: &mut [__m128i; 64],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);

    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);

    {
        let mut x: __m128i;

        // stage 1
        // stage 2
        // stage 3
        // stage 4
        // stage 5
        // stage 6
        x = half_btf_0_val_sse4_1(cospi32, buf[0], rnding, bit);

        // stage 8
        // stage 9
        // stage 10
        // stage 11
        if do_cols == 0 {
            let mut log_range_out: i32 = get_log_range_out(bd);
            clamp_lo = _mm_set1_epi32(-(1 << (log_range_out - 1)));
            clamp_hi = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
            if out_shift != 0 {
                let mut offset: __m128i = _mm_set1_epi32((1 << out_shift) >> 1);
                x = _mm_add_epi32(x, offset);
                x = _mm_sra_epi32(x, _mm_cvtsi32_si128(out_shift));
            }
        }
        x = _mm_max_epi32(x, clamp_lo);
        x = _mm_min_epi32(x, clamp_hi);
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

#[target_feature(enable = "sse4.1")]
fn idct64x64_low8_sse4_1(
    buf: &mut [__m128i; 64],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);

    let mut cospi1: __m128i = _mm_set1_epi32(cospi[1]);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospi3: __m128i = _mm_set1_epi32(cospi[3]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospim4: __m128i = _mm_set1_epi32(-cospi[4]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospim12: __m128i = _mm_set1_epi32(-cospi[12]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut cospim20: __m128i = _mm_set1_epi32(-cospi[20]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospim28: __m128i = _mm_set1_epi32(-cospi[28]);
    let mut cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let mut cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospi63: __m128i = _mm_set1_epi32(cospi[63]);
    let mut cospim57: __m128i = _mm_set1_epi32(-cospi[57]);
    let mut cospi7: __m128i = _mm_set1_epi32(cospi[7]);
    let mut cospi5: __m128i = _mm_set1_epi32(cospi[5]);
    let mut cospi59: __m128i = _mm_set1_epi32(cospi[59]);
    let mut cospim61: __m128i = _mm_set1_epi32(-cospi[61]);
    let mut cospim58: __m128i = _mm_set1_epi32(-cospi[58]);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);

    {
        let mut u: [__m128i; 64] = [_mm_setzero_si128(); 64];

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
        u[63] = half_btf_0_val_sse4_1(cospi1, u[32], rnding, bit);
        u[32] = half_btf_0_val_sse4_1(cospi63, u[32], rnding, bit);
        u[39] = half_btf_0_val_sse4_1(cospim57, u[56], rnding, bit);
        u[56] = half_btf_0_val_sse4_1(cospi7, u[56], rnding, bit);
        u[55] = half_btf_0_val_sse4_1(cospi5, u[40], rnding, bit);
        u[40] = half_btf_0_val_sse4_1(cospi59, u[40], rnding, bit);
        u[47] = half_btf_0_val_sse4_1(cospim61, u[48], rnding, bit);
        u[48] = half_btf_0_val_sse4_1(cospi3, u[48], rnding, bit);

        // stage 3
        u[31] = half_btf_0_val_sse4_1(cospi2, u[16], rnding, bit);
        u[16] = half_btf_0_val_sse4_1(cospi62, u[16], rnding, bit);
        u[23] = half_btf_0_val_sse4_1(cospim58, u[24], rnding, bit);
        u[24] = half_btf_0_val_sse4_1(cospi6, u[24], rnding, bit);
        u[33] = u[32];
        u[38] = u[39];
        u[41] = u[40];
        u[46] = u[47];
        u[49] = u[48];
        u[54] = u[55];
        u[57] = u[56];
        u[62] = u[63];

        // stage 4
        let mut temp1: __m128i;
        let mut temp2: __m128i;
        u[15] = half_btf_0_val_sse4_1(cospi4, u[8], rnding, bit);
        u[8] = half_btf_0_val_sse4_1(cospi60, u[8], rnding, bit);
        u[17] = u[16];
        u[22] = u[23];
        u[25] = u[24];
        u[30] = u[31];

        temp1 = half_btf_val_sse4_1(cospim4, u[33], cospi60, u[62], rnding, bit);
        u[62] = half_btf_val_sse4_1(cospi60, u[33], cospi4, u[62], rnding, bit);
        u[33] = temp1;

        temp2 = half_btf_val_sse4_1(cospim36, u[38], cospi28, u[57], rnding, bit);
        u[38] = half_btf_val_sse4_1(cospim28, u[38], cospim36, u[57], rnding, bit);
        u[57] = temp2;

        temp1 = half_btf_val_sse4_1(cospim20, u[41], cospi44, u[54], rnding, bit);
        u[54] = half_btf_val_sse4_1(cospi44, u[41], cospi20, u[54], rnding, bit);
        u[41] = temp1;

        temp2 = half_btf_val_sse4_1(cospim12, u[46], cospim52, u[49], rnding, bit);
        u[49] = half_btf_val_sse4_1(cospim52, u[46], cospi12, u[49], rnding, bit);
        u[46] = temp2;

        // stage 5
        u[9] = u[8];
        u[14] = u[15];

        temp1 = half_btf_val_sse4_1(cospim8, u[17], cospi56, u[30], rnding, bit);
        u[30] = half_btf_val_sse4_1(cospi56, u[17], cospi8, u[30], rnding, bit);
        u[17] = temp1;

        temp2 = half_btf_val_sse4_1(cospim24, u[22], cospim40, u[25], rnding, bit);
        u[25] = half_btf_val_sse4_1(cospim40, u[22], cospi24, u[25], rnding, bit);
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
        temp1 = half_btf_0_val_sse4_1(cospi32, u[0], rnding, bit);
        u[1] = half_btf_0_val_sse4_1(cospi32, u[0], rnding, bit);
        u[0] = temp1;

        temp2 = half_btf_val_sse4_1(cospim16, u[9], cospi48, u[14], rnding, bit);
        u[14] = half_btf_val_sse4_1(cospi48, u[9], cospi16, u[14], rnding, bit);
        u[9] = temp2;
        u[19] = u[16];
        u[18] = u[17];
        u[20] = u[23];
        u[21] = u[22];
        u[27] = u[24];
        u[26] = u[25];
        u[28] = u[31];
        u[29] = u[30];

        temp1 = half_btf_val_sse4_1(cospim8, u[34], cospi56, u[61], rnding, bit);
        u[61] = half_btf_val_sse4_1(cospi56, u[34], cospi8, u[61], rnding, bit);
        u[34] = temp1;
        temp2 = half_btf_val_sse4_1(cospim8, u[35], cospi56, u[60], rnding, bit);
        u[60] = half_btf_val_sse4_1(cospi56, u[35], cospi8, u[60], rnding, bit);
        u[35] = temp2;
        temp1 = half_btf_val_sse4_1(cospim56, u[36], cospim8, u[59], rnding, bit);
        u[59] = half_btf_val_sse4_1(cospim8, u[36], cospi56, u[59], rnding, bit);
        u[36] = temp1;
        temp2 = half_btf_val_sse4_1(cospim56, u[37], cospim8, u[58], rnding, bit);
        u[58] = half_btf_val_sse4_1(cospim8, u[37], cospi56, u[58], rnding, bit);
        u[37] = temp2;
        temp1 = half_btf_val_sse4_1(cospim40, u[42], cospi24, u[53], rnding, bit);
        u[53] = half_btf_val_sse4_1(cospi24, u[42], cospi40, u[53], rnding, bit);
        u[42] = temp1;
        temp2 = half_btf_val_sse4_1(cospim40, u[43], cospi24, u[52], rnding, bit);
        u[52] = half_btf_val_sse4_1(cospi24, u[43], cospi40, u[52], rnding, bit);
        u[43] = temp2;
        temp1 = half_btf_val_sse4_1(cospim24, u[44], cospim40, u[51], rnding, bit);
        u[51] = half_btf_val_sse4_1(cospim40, u[44], cospi24, u[51], rnding, bit);
        u[44] = temp1;
        temp2 = half_btf_val_sse4_1(cospim24, u[45], cospim40, u[50], rnding, bit);
        u[50] = half_btf_val_sse4_1(cospim40, u[45], cospi24, u[50], rnding, bit);
        u[45] = temp2;

        // stage 7
        u[3] = u[0];
        u[2] = u[1];
        u[11] = u[8];
        u[10] = u[9];
        u[12] = u[15];
        u[13] = u[14];

        temp1 = half_btf_val_sse4_1(cospim16, u[18], cospi48, u[29], rnding, bit);
        u[29] = half_btf_val_sse4_1(cospi48, u[18], cospi16, u[29], rnding, bit);
        u[18] = temp1;
        temp2 = half_btf_val_sse4_1(cospim16, u[19], cospi48, u[28], rnding, bit);
        u[28] = half_btf_val_sse4_1(cospi48, u[19], cospi16, u[28], rnding, bit);
        u[19] = temp2;
        temp1 = half_btf_val_sse4_1(cospim48, u[20], cospim16, u[27], rnding, bit);
        u[27] = half_btf_val_sse4_1(cospim16, u[20], cospi48, u[27], rnding, bit);
        u[20] = temp1;
        temp2 = half_btf_val_sse4_1(cospim48, u[21], cospim16, u[26], rnding, bit);
        u[26] = half_btf_val_sse4_1(cospim16, u[21], cospi48, u[26], rnding, bit);
        u[21] = temp2;
        for i in (32..64).step_by(16) {
            for j in i..i + 4 {
                (u[j as usize], u[(j ^ 7) as usize]) = addsub_sse4_1(u[j as usize], u[(j ^ 7) as usize], clamp_lo, clamp_hi);
                (u[(j ^ 15) as usize], u[(j ^ 8) as usize]) = addsub_sse4_1(u[(j ^ 15) as usize], u[(j ^ 8) as usize], clamp_lo, clamp_hi);
            }
        }

        // stage 8
        u[7] = u[0];
        u[6] = u[1];
        u[5] = u[2];
        u[4] = u[3];

        idct64_stage8_sse4_1(&mut u, cospim32, cospi32, cospim16, cospi48, cospi16, cospim48, clamp_lo, clamp_hi, rnding, bit);

        // stage 9
        idct64_stage9_sse4_1(&mut u, cospim32, cospi32, clamp_lo, clamp_hi, rnding, bit);

        // stage 10
        idct64_stage10_sse4_1(&mut u, cospim32, cospi32, clamp_lo, clamp_hi, rnding, bit);

        // stage 11
        idct64_stage11_sse4_1(&u, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct64x64_low16_sse4_1(
    buf: &mut [__m128i; 64],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);

    let mut cospi1: __m128i = _mm_set1_epi32(cospi[1]);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospi3: __m128i = _mm_set1_epi32(cospi[3]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi5: __m128i = _mm_set1_epi32(cospi[5]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi7: __m128i = _mm_set1_epi32(cospi[7]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi9: __m128i = _mm_set1_epi32(cospi[9]);
    let mut cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let mut cospi11: __m128i = _mm_set1_epi32(cospi[11]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi13: __m128i = _mm_set1_epi32(cospi[13]);
    let mut cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let mut cospi15: __m128i = _mm_set1_epi32(cospi[15]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi51: __m128i = _mm_set1_epi32(cospi[51]);
    let mut cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let mut cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let mut cospi55: __m128i = _mm_set1_epi32(cospi[55]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi59: __m128i = _mm_set1_epi32(cospi[59]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi63: __m128i = _mm_set1_epi32(cospi[63]);

    let mut cospim4: __m128i = _mm_set1_epi32(-cospi[4]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospim12: __m128i = _mm_set1_epi32(-cospi[12]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut cospim20: __m128i = _mm_set1_epi32(-cospi[20]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospim28: __m128i = _mm_set1_epi32(-cospi[28]);
    let mut cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let mut cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospim44: __m128i = _mm_set1_epi32(-cospi[44]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospim49: __m128i = _mm_set1_epi32(-cospi[49]);
    let mut cospim50: __m128i = _mm_set1_epi32(-cospi[50]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut cospim53: __m128i = _mm_set1_epi32(-cospi[53]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospim57: __m128i = _mm_set1_epi32(-cospi[57]);
    let mut cospim58: __m128i = _mm_set1_epi32(-cospi[58]);
    let mut cospim60: __m128i = _mm_set1_epi32(-cospi[60]);
    let mut cospim61: __m128i = _mm_set1_epi32(-cospi[61]);

    {
        let mut u: [__m128i; 64] = [_mm_setzero_si128(); 64];
        let mut tmp1: __m128i;
        let mut tmp2: __m128i;
        let mut tmp3: __m128i;
        let mut tmp4: __m128i;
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
        u[63] = half_btf_0_val_sse4_1(cospi1, u[32], rnding, bit);
        u[32] = half_btf_0_val_sse4_1(cospi63, u[32], rnding, bit);
        u[35] = half_btf_0_val_sse4_1(cospim49, u[60], rnding, bit);
        u[60] = half_btf_0_val_sse4_1(cospi15, u[60], rnding, bit);
        u[59] = half_btf_0_val_sse4_1(cospi9, u[36], rnding, bit);
        u[36] = half_btf_0_val_sse4_1(cospi55, u[36], rnding, bit);
        u[39] = half_btf_0_val_sse4_1(cospim57, u[56], rnding, bit);
        u[56] = half_btf_0_val_sse4_1(cospi7, u[56], rnding, bit);
        u[55] = half_btf_0_val_sse4_1(cospi5, u[40], rnding, bit);
        u[40] = half_btf_0_val_sse4_1(cospi59, u[40], rnding, bit);
        u[43] = half_btf_0_val_sse4_1(cospim53, u[52], rnding, bit);
        u[52] = half_btf_0_val_sse4_1(cospi11, u[52], rnding, bit);
        u[47] = half_btf_0_val_sse4_1(cospim61, u[48], rnding, bit);
        u[48] = half_btf_0_val_sse4_1(cospi3, u[48], rnding, bit);
        u[51] = half_btf_0_val_sse4_1(cospi13, u[44], rnding, bit);
        u[44] = half_btf_0_val_sse4_1(cospi51, u[44], rnding, bit);

        // stage 3
        u[31] = half_btf_0_val_sse4_1(cospi2, u[16], rnding, bit);
        u[16] = half_btf_0_val_sse4_1(cospi62, u[16], rnding, bit);
        u[19] = half_btf_0_val_sse4_1(cospim50, u[28], rnding, bit);
        u[28] = half_btf_0_val_sse4_1(cospi14, u[28], rnding, bit);
        u[27] = half_btf_0_val_sse4_1(cospi10, u[20], rnding, bit);
        u[20] = half_btf_0_val_sse4_1(cospi54, u[20], rnding, bit);
        u[23] = half_btf_0_val_sse4_1(cospim58, u[24], rnding, bit);
        u[24] = half_btf_0_val_sse4_1(cospi6, u[24], rnding, bit);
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
        u[15] = half_btf_0_val_sse4_1(cospi4, u[8], rnding, bit);
        u[8] = half_btf_0_val_sse4_1(cospi60, u[8], rnding, bit);
        u[11] = half_btf_0_val_sse4_1(cospim52, u[12], rnding, bit);
        u[12] = half_btf_0_val_sse4_1(cospi12, u[12], rnding, bit);

        u[17] = u[16];
        u[18] = u[19];
        u[21] = u[20];
        u[22] = u[23];
        u[25] = u[24];
        u[26] = u[27];
        u[29] = u[28];
        u[30] = u[31];

        tmp1 = half_btf_val_sse4_1(cospim4, u[33], cospi60, u[62], rnding, bit);
        tmp2 = half_btf_val_sse4_1(cospim60, u[34], cospim4, u[61], rnding, bit);
        tmp3 = half_btf_val_sse4_1(cospim36, u[37], cospi28, u[58], rnding, bit);
        tmp4 = half_btf_val_sse4_1(cospim28, u[38], cospim36, u[57], rnding, bit);
        u[57] = half_btf_val_sse4_1(cospim36, u[38], cospi28, u[57], rnding, bit);
        u[58] = half_btf_val_sse4_1(cospi28, u[37], cospi36, u[58], rnding, bit);
        u[61] = half_btf_val_sse4_1(cospim4, u[34], cospi60, u[61], rnding, bit);
        u[62] = half_btf_val_sse4_1(cospi60, u[33], cospi4, u[62], rnding, bit);
        u[33] = tmp1;
        u[34] = tmp2;
        u[37] = tmp3;
        u[38] = tmp4;

        tmp1 = half_btf_val_sse4_1(cospim20, u[41], cospi44, u[54], rnding, bit);
        tmp2 = half_btf_val_sse4_1(cospim44, u[42], cospim20, u[53], rnding, bit);
        tmp3 = half_btf_val_sse4_1(cospim52, u[45], cospi12, u[50], rnding, bit);
        tmp4 = half_btf_val_sse4_1(cospim12, u[46], cospim52, u[49], rnding, bit);
        u[49] = half_btf_val_sse4_1(cospim52, u[46], cospi12, u[49], rnding, bit);
        u[50] = half_btf_val_sse4_1(cospi12, u[45], cospi52, u[50], rnding, bit);
        u[53] = half_btf_val_sse4_1(cospim20, u[42], cospi44, u[53], rnding, bit);
        u[54] = half_btf_val_sse4_1(cospi44, u[41], cospi20, u[54], rnding, bit);
        u[41] = tmp1;
        u[42] = tmp2;
        u[45] = tmp3;
        u[46] = tmp4;

        // stage 5
        u[7] = half_btf_0_val_sse4_1(cospi8, u[4], rnding, bit);
        u[4] = half_btf_0_val_sse4_1(cospi56, u[4], rnding, bit);

        u[9] = u[8];
        u[10] = u[11];
        u[13] = u[12];
        u[14] = u[15];

        tmp1 = half_btf_val_sse4_1(cospim8, u[17], cospi56, u[30], rnding, bit);
        tmp2 = half_btf_val_sse4_1(cospim56, u[18], cospim8, u[29], rnding, bit);
        tmp3 = half_btf_val_sse4_1(cospim40, u[21], cospi24, u[26], rnding, bit);
        tmp4 = half_btf_val_sse4_1(cospim24, u[22], cospim40, u[25], rnding, bit);
        u[25] = half_btf_val_sse4_1(cospim40, u[22], cospi24, u[25], rnding, bit);
        u[26] = half_btf_val_sse4_1(cospi24, u[21], cospi40, u[26], rnding, bit);
        u[29] = half_btf_val_sse4_1(cospim8, u[18], cospi56, u[29], rnding, bit);
        u[30] = half_btf_val_sse4_1(cospi56, u[17], cospi8, u[30], rnding, bit);
        u[17] = tmp1;
        u[18] = tmp2;
        u[21] = tmp3;
        u[22] = tmp4;

        for i in (32..64).step_by(8) {
            (u[(i + 0) as usize], u[(i + 3) as usize]) = addsub_sse4_1(u[(i + 0) as usize], u[(i + 3) as usize], clamp_lo, clamp_hi);
            (u[(i + 1) as usize], u[(i + 2) as usize]) = addsub_sse4_1(u[(i + 1) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);

            (u[(i + 7) as usize], u[(i + 4) as usize]) = addsub_sse4_1(u[(i + 7) as usize], u[(i + 4) as usize], clamp_lo, clamp_hi);
            (u[(i + 6) as usize], u[(i + 5) as usize]) = addsub_sse4_1(u[(i + 6) as usize], u[(i + 5) as usize], clamp_lo, clamp_hi);
        }

        // stage 6
        tmp1 = half_btf_0_val_sse4_1(cospi32, u[0], rnding, bit);
        u[1] = half_btf_0_val_sse4_1(cospi32, u[0], rnding, bit);
        u[0] = tmp1;
        u[5] = u[4];
        u[6] = u[7];

        tmp1 = half_btf_val_sse4_1(cospim16, u[9], cospi48, u[14], rnding, bit);
        u[14] = half_btf_val_sse4_1(cospi48, u[9], cospi16, u[14], rnding, bit);
        u[9] = tmp1;
        tmp2 = half_btf_val_sse4_1(cospim48, u[10], cospim16, u[13], rnding, bit);
        u[13] = half_btf_val_sse4_1(cospim16, u[10], cospi48, u[13], rnding, bit);
        u[10] = tmp2;

        for i in (16..32).step_by(8) {
            (u[(i + 0) as usize], u[(i + 3) as usize]) = addsub_sse4_1(u[(i + 0) as usize], u[(i + 3) as usize], clamp_lo, clamp_hi);
            (u[(i + 1) as usize], u[(i + 2) as usize]) = addsub_sse4_1(u[(i + 1) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);

            (u[(i + 7) as usize], u[(i + 4) as usize]) = addsub_sse4_1(u[(i + 7) as usize], u[(i + 4) as usize], clamp_lo, clamp_hi);
            (u[(i + 6) as usize], u[(i + 5) as usize]) = addsub_sse4_1(u[(i + 6) as usize], u[(i + 5) as usize], clamp_lo, clamp_hi);
        }

        tmp1 = half_btf_val_sse4_1(cospim8, u[34], cospi56, u[61], rnding, bit);
        tmp2 = half_btf_val_sse4_1(cospim8, u[35], cospi56, u[60], rnding, bit);
        tmp3 = half_btf_val_sse4_1(cospim56, u[36], cospim8, u[59], rnding, bit);
        tmp4 = half_btf_val_sse4_1(cospim56, u[37], cospim8, u[58], rnding, bit);
        u[58] = half_btf_val_sse4_1(cospim8, u[37], cospi56, u[58], rnding, bit);
        u[59] = half_btf_val_sse4_1(cospim8, u[36], cospi56, u[59], rnding, bit);
        u[60] = half_btf_val_sse4_1(cospi56, u[35], cospi8, u[60], rnding, bit);
        u[61] = half_btf_val_sse4_1(cospi56, u[34], cospi8, u[61], rnding, bit);
        u[34] = tmp1;
        u[35] = tmp2;
        u[36] = tmp3;
        u[37] = tmp4;

        tmp1 = half_btf_val_sse4_1(cospim40, u[42], cospi24, u[53], rnding, bit);
        tmp2 = half_btf_val_sse4_1(cospim40, u[43], cospi24, u[52], rnding, bit);
        tmp3 = half_btf_val_sse4_1(cospim24, u[44], cospim40, u[51], rnding, bit);
        tmp4 = half_btf_val_sse4_1(cospim24, u[45], cospim40, u[50], rnding, bit);
        u[50] = half_btf_val_sse4_1(cospim40, u[45], cospi24, u[50], rnding, bit);
        u[51] = half_btf_val_sse4_1(cospim40, u[44], cospi24, u[51], rnding, bit);
        u[52] = half_btf_val_sse4_1(cospi24, u[43], cospi40, u[52], rnding, bit);
        u[53] = half_btf_val_sse4_1(cospi24, u[42], cospi40, u[53], rnding, bit);
        u[42] = tmp1;
        u[43] = tmp2;
        u[44] = tmp3;
        u[45] = tmp4;

        // stage 7
        u[3] = u[0];
        u[2] = u[1];
        tmp1 = half_btf_val_sse4_1(cospim32, u[5], cospi32, u[6], rnding, bit);
        u[6] = half_btf_val_sse4_1(cospi32, u[5], cospi32, u[6], rnding, bit);
        u[5] = tmp1;
        (u[8], u[11]) = addsub_sse4_1(u[8], u[11], clamp_lo, clamp_hi);
        (u[9], u[10]) = addsub_sse4_1(u[9], u[10], clamp_lo, clamp_hi);
        (u[15], u[12]) = addsub_sse4_1(u[15], u[12], clamp_lo, clamp_hi);
        (u[14], u[13]) = addsub_sse4_1(u[14], u[13], clamp_lo, clamp_hi);

        tmp1 = half_btf_val_sse4_1(cospim16, u[18], cospi48, u[29], rnding, bit);
        tmp2 = half_btf_val_sse4_1(cospim16, u[19], cospi48, u[28], rnding, bit);
        tmp3 = half_btf_val_sse4_1(cospim48, u[20], cospim16, u[27], rnding, bit);
        tmp4 = half_btf_val_sse4_1(cospim48, u[21], cospim16, u[26], rnding, bit);
        u[26] = half_btf_val_sse4_1(cospim16, u[21], cospi48, u[26], rnding, bit);
        u[27] = half_btf_val_sse4_1(cospim16, u[20], cospi48, u[27], rnding, bit);
        u[28] = half_btf_val_sse4_1(cospi48, u[19], cospi16, u[28], rnding, bit);
        u[29] = half_btf_val_sse4_1(cospi48, u[18], cospi16, u[29], rnding, bit);
        u[18] = tmp1;
        u[19] = tmp2;
        u[20] = tmp3;
        u[21] = tmp4;

        for i in (32..64).step_by(16) {
            for j in i..i + 4 {
                (u[j as usize], u[(j ^ 7) as usize]) = addsub_sse4_1(u[j as usize], u[(j ^ 7) as usize], clamp_lo, clamp_hi);
                (u[(j ^ 15) as usize], u[(j ^ 8) as usize]) = addsub_sse4_1(u[(j ^ 15) as usize], u[(j ^ 8) as usize], clamp_lo, clamp_hi);
            }
        }

        // stage 8
        for i in 0..4 {
            (u[i as usize], u[(7 - i) as usize]) = addsub_sse4_1(u[i as usize], u[(7 - i) as usize], clamp_lo, clamp_hi);
        }

        idct64_stage8_sse4_1(&mut u, cospim32, cospi32, cospim16, cospi48, cospi16, cospim48, clamp_lo, clamp_hi, rnding, bit);

        // stage 9
        idct64_stage9_sse4_1(&mut u, cospim32, cospi32, clamp_lo, clamp_hi, rnding, bit);

        // stage 10
        idct64_stage10_sse4_1(&mut u, cospim32, cospi32, clamp_lo, clamp_hi, rnding, bit);

        // stage 11
        idct64_stage11_sse4_1(&u, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
    }
}

#[target_feature(enable = "sse4.1")]
fn idct64x64_sse4_1(
    buf: &mut [__m128i; 64],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);

    let mut cospi1: __m128i = _mm_set1_epi32(cospi[1]);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospi3: __m128i = _mm_set1_epi32(cospi[3]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospi5: __m128i = _mm_set1_epi32(cospi[5]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi7: __m128i = _mm_set1_epi32(cospi[7]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospi9: __m128i = _mm_set1_epi32(cospi[9]);
    let mut cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let mut cospi11: __m128i = _mm_set1_epi32(cospi[11]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi13: __m128i = _mm_set1_epi32(cospi[13]);
    let mut cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let mut cospi15: __m128i = _mm_set1_epi32(cospi[15]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospi17: __m128i = _mm_set1_epi32(cospi[17]);
    let mut cospi18: __m128i = _mm_set1_epi32(cospi[18]);
    let mut cospi19: __m128i = _mm_set1_epi32(cospi[19]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi21: __m128i = _mm_set1_epi32(cospi[21]);
    let mut cospi22: __m128i = _mm_set1_epi32(cospi[22]);
    let mut cospi23: __m128i = _mm_set1_epi32(cospi[23]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospi25: __m128i = _mm_set1_epi32(cospi[25]);
    let mut cospi26: __m128i = _mm_set1_epi32(cospi[26]);
    let mut cospi27: __m128i = _mm_set1_epi32(cospi[27]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi29: __m128i = _mm_set1_epi32(cospi[29]);
    let mut cospi30: __m128i = _mm_set1_epi32(cospi[30]);
    let mut cospi31: __m128i = _mm_set1_epi32(cospi[31]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospi35: __m128i = _mm_set1_epi32(cospi[35]);
    let mut cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let mut cospi38: __m128i = _mm_set1_epi32(cospi[38]);
    let mut cospi39: __m128i = _mm_set1_epi32(cospi[39]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi43: __m128i = _mm_set1_epi32(cospi[43]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi46: __m128i = _mm_set1_epi32(cospi[46]);
    let mut cospi47: __m128i = _mm_set1_epi32(cospi[47]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospi51: __m128i = _mm_set1_epi32(cospi[51]);
    let mut cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let mut cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let mut cospi55: __m128i = _mm_set1_epi32(cospi[55]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi59: __m128i = _mm_set1_epi32(cospi[59]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi63: __m128i = _mm_set1_epi32(cospi[63]);

    let mut cospim4: __m128i = _mm_set1_epi32(-cospi[4]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospim12: __m128i = _mm_set1_epi32(-cospi[12]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut cospim20: __m128i = _mm_set1_epi32(-cospi[20]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospim28: __m128i = _mm_set1_epi32(-cospi[28]);
    let mut cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let mut cospim33: __m128i = _mm_set1_epi32(-cospi[33]);
    let mut cospim34: __m128i = _mm_set1_epi32(-cospi[34]);
    let mut cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let mut cospim37: __m128i = _mm_set1_epi32(-cospi[37]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospim41: __m128i = _mm_set1_epi32(-cospi[41]);
    let mut cospim42: __m128i = _mm_set1_epi32(-cospi[42]);
    let mut cospim44: __m128i = _mm_set1_epi32(-cospi[44]);
    let mut cospim45: __m128i = _mm_set1_epi32(-cospi[45]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospim49: __m128i = _mm_set1_epi32(-cospi[49]);
    let mut cospim50: __m128i = _mm_set1_epi32(-cospi[50]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut cospim53: __m128i = _mm_set1_epi32(-cospi[53]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospim57: __m128i = _mm_set1_epi32(-cospi[57]);
    let mut cospim58: __m128i = _mm_set1_epi32(-cospi[58]);
    let mut cospim60: __m128i = _mm_set1_epi32(-cospi[60]);
    let mut cospim61: __m128i = _mm_set1_epi32(-cospi[61]);

    {
        let mut u: [__m128i; 64] = [_mm_setzero_si128(); 64];
        let mut v: [__m128i; 64] = [_mm_setzero_si128(); 64];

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
        v[32] = half_btf_0_val_sse4_1(cospi63, u[32], rnding, bit);
        v[33] = half_btf_0_val_sse4_1(cospim33, u[62], rnding, bit);
        v[34] = half_btf_0_val_sse4_1(cospi47, u[34], rnding, bit);
        v[35] = half_btf_0_val_sse4_1(cospim49, u[60], rnding, bit);
        v[36] = half_btf_0_val_sse4_1(cospi55, u[36], rnding, bit);
        v[37] = half_btf_0_val_sse4_1(cospim41, u[58], rnding, bit);
        v[38] = half_btf_0_val_sse4_1(cospi39, u[38], rnding, bit);
        v[39] = half_btf_0_val_sse4_1(cospim57, u[56], rnding, bit);
        v[40] = half_btf_0_val_sse4_1(cospi59, u[40], rnding, bit);
        v[41] = half_btf_0_val_sse4_1(cospim37, u[54], rnding, bit);
        v[42] = half_btf_0_val_sse4_1(cospi43, u[42], rnding, bit);
        v[43] = half_btf_0_val_sse4_1(cospim53, u[52], rnding, bit);
        v[44] = half_btf_0_val_sse4_1(cospi51, u[44], rnding, bit);
        v[45] = half_btf_0_val_sse4_1(cospim45, u[50], rnding, bit);
        v[46] = half_btf_0_val_sse4_1(cospi35, u[46], rnding, bit);
        v[47] = half_btf_0_val_sse4_1(cospim61, u[48], rnding, bit);
        v[48] = half_btf_0_val_sse4_1(cospi3, u[48], rnding, bit);
        v[49] = half_btf_0_val_sse4_1(cospi29, u[46], rnding, bit);
        v[50] = half_btf_0_val_sse4_1(cospi19, u[50], rnding, bit);
        v[51] = half_btf_0_val_sse4_1(cospi13, u[44], rnding, bit);
        v[52] = half_btf_0_val_sse4_1(cospi11, u[52], rnding, bit);
        v[53] = half_btf_0_val_sse4_1(cospi21, u[42], rnding, bit);
        v[54] = half_btf_0_val_sse4_1(cospi27, u[54], rnding, bit);
        v[55] = half_btf_0_val_sse4_1(cospi5, u[40], rnding, bit);
        v[56] = half_btf_0_val_sse4_1(cospi7, u[56], rnding, bit);
        v[57] = half_btf_0_val_sse4_1(cospi25, u[38], rnding, bit);
        v[58] = half_btf_0_val_sse4_1(cospi23, u[58], rnding, bit);
        v[59] = half_btf_0_val_sse4_1(cospi9, u[36], rnding, bit);
        v[60] = half_btf_0_val_sse4_1(cospi15, u[60], rnding, bit);
        v[61] = half_btf_0_val_sse4_1(cospi17, u[34], rnding, bit);
        v[62] = half_btf_0_val_sse4_1(cospi31, u[62], rnding, bit);
        v[63] = half_btf_0_val_sse4_1(cospi1, u[32], rnding, bit);

        // stage 3
        u[16] = half_btf_0_val_sse4_1(cospi62, v[16], rnding, bit);
        u[17] = half_btf_0_val_sse4_1(cospim34, v[30], rnding, bit);
        u[18] = half_btf_0_val_sse4_1(cospi46, v[18], rnding, bit);
        u[19] = half_btf_0_val_sse4_1(cospim50, v[28], rnding, bit);
        u[20] = half_btf_0_val_sse4_1(cospi54, v[20], rnding, bit);
        u[21] = half_btf_0_val_sse4_1(cospim42, v[26], rnding, bit);
        u[22] = half_btf_0_val_sse4_1(cospi38, v[22], rnding, bit);
        u[23] = half_btf_0_val_sse4_1(cospim58, v[24], rnding, bit);
        u[24] = half_btf_0_val_sse4_1(cospi6, v[24], rnding, bit);
        u[25] = half_btf_0_val_sse4_1(cospi26, v[22], rnding, bit);
        u[26] = half_btf_0_val_sse4_1(cospi22, v[26], rnding, bit);
        u[27] = half_btf_0_val_sse4_1(cospi10, v[20], rnding, bit);
        u[28] = half_btf_0_val_sse4_1(cospi14, v[28], rnding, bit);
        u[29] = half_btf_0_val_sse4_1(cospi18, v[18], rnding, bit);
        u[30] = half_btf_0_val_sse4_1(cospi30, v[30], rnding, bit);
        u[31] = half_btf_0_val_sse4_1(cospi2, v[16], rnding, bit);

        for i in (32..64).step_by(4) {
            (u[(i + 0) as usize], u[(i + 1) as usize]) = addsub_sse4_1(v[(i + 0) as usize], v[(i + 1) as usize], clamp_lo, clamp_hi);
            (u[(i + 3) as usize], u[(i + 2) as usize]) = addsub_sse4_1(v[(i + 3) as usize], v[(i + 2) as usize], clamp_lo, clamp_hi);
        }

        // stage 4
        v[8] = half_btf_0_val_sse4_1(cospi60, u[8], rnding, bit);
        v[9] = half_btf_0_val_sse4_1(cospim36, u[14], rnding, bit);
        v[10] = half_btf_0_val_sse4_1(cospi44, u[10], rnding, bit);
        v[11] = half_btf_0_val_sse4_1(cospim52, u[12], rnding, bit);
        v[12] = half_btf_0_val_sse4_1(cospi12, u[12], rnding, bit);
        v[13] = half_btf_0_val_sse4_1(cospi20, u[10], rnding, bit);
        v[14] = half_btf_0_val_sse4_1(cospi28, u[14], rnding, bit);
        v[15] = half_btf_0_val_sse4_1(cospi4, u[8], rnding, bit);

        for i in (16..32).step_by(4) {
            (v[(i + 0) as usize], v[(i + 1) as usize]) = addsub_sse4_1(u[(i + 0) as usize], u[(i + 1) as usize], clamp_lo, clamp_hi);
            (v[(i + 3) as usize], v[(i + 2) as usize]) = addsub_sse4_1(u[(i + 3) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);
        }

        for i in (32..64).step_by(4) {
            v[(i + 0) as usize] = u[(i + 0) as usize];
            v[(i + 3) as usize] = u[(i + 3) as usize];
        }

        v[33] = half_btf_val_sse4_1(cospim4, u[33], cospi60, u[62], rnding, bit);
        v[34] = half_btf_val_sse4_1(cospim60, u[34], cospim4, u[61], rnding, bit);
        v[37] = half_btf_val_sse4_1(cospim36, u[37], cospi28, u[58], rnding, bit);
        v[38] = half_btf_val_sse4_1(cospim28, u[38], cospim36, u[57], rnding, bit);
        v[41] = half_btf_val_sse4_1(cospim20, u[41], cospi44, u[54], rnding, bit);
        v[42] = half_btf_val_sse4_1(cospim44, u[42], cospim20, u[53], rnding, bit);
        v[45] = half_btf_val_sse4_1(cospim52, u[45], cospi12, u[50], rnding, bit);
        v[46] = half_btf_val_sse4_1(cospim12, u[46], cospim52, u[49], rnding, bit);
        v[49] = half_btf_val_sse4_1(cospim52, u[46], cospi12, u[49], rnding, bit);
        v[50] = half_btf_val_sse4_1(cospi12, u[45], cospi52, u[50], rnding, bit);
        v[53] = half_btf_val_sse4_1(cospim20, u[42], cospi44, u[53], rnding, bit);
        v[54] = half_btf_val_sse4_1(cospi44, u[41], cospi20, u[54], rnding, bit);
        v[57] = half_btf_val_sse4_1(cospim36, u[38], cospi28, u[57], rnding, bit);
        v[58] = half_btf_val_sse4_1(cospi28, u[37], cospi36, u[58], rnding, bit);
        v[61] = half_btf_val_sse4_1(cospim4, u[34], cospi60, u[61], rnding, bit);
        v[62] = half_btf_val_sse4_1(cospi60, u[33], cospi4, u[62], rnding, bit);

        // stage 5
        u[4] = half_btf_0_val_sse4_1(cospi56, v[4], rnding, bit);
        u[5] = half_btf_0_val_sse4_1(cospim40, v[6], rnding, bit);
        u[6] = half_btf_0_val_sse4_1(cospi24, v[6], rnding, bit);
        u[7] = half_btf_0_val_sse4_1(cospi8, v[4], rnding, bit);

        for i in (8..16).step_by(4) {
            (u[(i + 0) as usize], u[(i + 1) as usize]) = addsub_sse4_1(v[(i + 0) as usize], v[(i + 1) as usize], clamp_lo, clamp_hi);
            (u[(i + 3) as usize], u[(i + 2) as usize]) = addsub_sse4_1(v[(i + 3) as usize], v[(i + 2) as usize], clamp_lo, clamp_hi);
        }

        for i in (16..32).step_by(4) {
            u[(i + 0) as usize] = v[(i + 0) as usize];
            u[(i + 3) as usize] = v[(i + 3) as usize];
        }

        u[17] = half_btf_val_sse4_1(cospim8, v[17], cospi56, v[30], rnding, bit);
        u[18] = half_btf_val_sse4_1(cospim56, v[18], cospim8, v[29], rnding, bit);
        u[21] = half_btf_val_sse4_1(cospim40, v[21], cospi24, v[26], rnding, bit);
        u[22] = half_btf_val_sse4_1(cospim24, v[22], cospim40, v[25], rnding, bit);
        u[25] = half_btf_val_sse4_1(cospim40, v[22], cospi24, v[25], rnding, bit);
        u[26] = half_btf_val_sse4_1(cospi24, v[21], cospi40, v[26], rnding, bit);
        u[29] = half_btf_val_sse4_1(cospim8, v[18], cospi56, v[29], rnding, bit);
        u[30] = half_btf_val_sse4_1(cospi56, v[17], cospi8, v[30], rnding, bit);

        for i in (32..64).step_by(8) {
            (u[(i + 0) as usize], u[(i + 3) as usize]) = addsub_sse4_1(v[(i + 0) as usize], v[(i + 3) as usize], clamp_lo, clamp_hi);
            (u[(i + 1) as usize], u[(i + 2) as usize]) = addsub_sse4_1(v[(i + 1) as usize], v[(i + 2) as usize], clamp_lo, clamp_hi);

            (u[(i + 7) as usize], u[(i + 4) as usize]) = addsub_sse4_1(v[(i + 7) as usize], v[(i + 4) as usize], clamp_lo, clamp_hi);
            (u[(i + 6) as usize], u[(i + 5) as usize]) = addsub_sse4_1(v[(i + 6) as usize], v[(i + 5) as usize], clamp_lo, clamp_hi);
        }

        // stage 6
        v[0] = half_btf_0_val_sse4_1(cospi32, u[0], rnding, bit);
        v[1] = half_btf_0_val_sse4_1(cospi32, u[0], rnding, bit);
        v[2] = half_btf_0_val_sse4_1(cospi48, u[2], rnding, bit);
        v[3] = half_btf_0_val_sse4_1(cospi16, u[2], rnding, bit);

        (v[4], v[5]) = addsub_sse4_1(u[4], u[5], clamp_lo, clamp_hi);
        (v[7], v[6]) = addsub_sse4_1(u[7], u[6], clamp_lo, clamp_hi);

        for i in (8..16).step_by(4) {
            v[(i + 0) as usize] = u[(i + 0) as usize];
            v[(i + 3) as usize] = u[(i + 3) as usize];
        }

        v[9] = half_btf_val_sse4_1(cospim16, u[9], cospi48, u[14], rnding, bit);
        v[10] = half_btf_val_sse4_1(cospim48, u[10], cospim16, u[13], rnding, bit);
        v[13] = half_btf_val_sse4_1(cospim16, u[10], cospi48, u[13], rnding, bit);
        v[14] = half_btf_val_sse4_1(cospi48, u[9], cospi16, u[14], rnding, bit);

        for i in (16..32).step_by(8) {
            (v[(i + 0) as usize], v[(i + 3) as usize]) = addsub_sse4_1(u[(i + 0) as usize], u[(i + 3) as usize], clamp_lo, clamp_hi);
            (v[(i + 1) as usize], v[(i + 2) as usize]) = addsub_sse4_1(u[(i + 1) as usize], u[(i + 2) as usize], clamp_lo, clamp_hi);

            (v[(i + 7) as usize], v[(i + 4) as usize]) = addsub_sse4_1(u[(i + 7) as usize], u[(i + 4) as usize], clamp_lo, clamp_hi);
            (v[(i + 6) as usize], v[(i + 5) as usize]) = addsub_sse4_1(u[(i + 6) as usize], u[(i + 5) as usize], clamp_lo, clamp_hi);
        }

        for i in (32..64).step_by(8) {
            v[(i + 0) as usize] = u[(i + 0) as usize];
            v[(i + 1) as usize] = u[(i + 1) as usize];
            v[(i + 6) as usize] = u[(i + 6) as usize];
            v[(i + 7) as usize] = u[(i + 7) as usize];
        }

        v[34] = half_btf_val_sse4_1(cospim8, u[34], cospi56, u[61], rnding, bit);
        v[35] = half_btf_val_sse4_1(cospim8, u[35], cospi56, u[60], rnding, bit);
        v[36] = half_btf_val_sse4_1(cospim56, u[36], cospim8, u[59], rnding, bit);
        v[37] = half_btf_val_sse4_1(cospim56, u[37], cospim8, u[58], rnding, bit);
        v[42] = half_btf_val_sse4_1(cospim40, u[42], cospi24, u[53], rnding, bit);
        v[43] = half_btf_val_sse4_1(cospim40, u[43], cospi24, u[52], rnding, bit);
        v[44] = half_btf_val_sse4_1(cospim24, u[44], cospim40, u[51], rnding, bit);
        v[45] = half_btf_val_sse4_1(cospim24, u[45], cospim40, u[50], rnding, bit);
        v[50] = half_btf_val_sse4_1(cospim40, u[45], cospi24, u[50], rnding, bit);
        v[51] = half_btf_val_sse4_1(cospim40, u[44], cospi24, u[51], rnding, bit);
        v[52] = half_btf_val_sse4_1(cospi24, u[43], cospi40, u[52], rnding, bit);
        v[53] = half_btf_val_sse4_1(cospi24, u[42], cospi40, u[53], rnding, bit);
        v[58] = half_btf_val_sse4_1(cospim8, u[37], cospi56, u[58], rnding, bit);
        v[59] = half_btf_val_sse4_1(cospim8, u[36], cospi56, u[59], rnding, bit);
        v[60] = half_btf_val_sse4_1(cospi56, u[35], cospi8, u[60], rnding, bit);
        v[61] = half_btf_val_sse4_1(cospi56, u[34], cospi8, u[61], rnding, bit);

        // stage 7
        (u[0], u[3]) = addsub_sse4_1(v[0], v[3], clamp_lo, clamp_hi);
        (u[1], u[2]) = addsub_sse4_1(v[1], v[2], clamp_lo, clamp_hi);

        u[4] = v[4];
        u[7] = v[7];
        u[5] = half_btf_val_sse4_1(cospim32, v[5], cospi32, v[6], rnding, bit);
        u[6] = half_btf_val_sse4_1(cospi32, v[5], cospi32, v[6], rnding, bit);

        (u[8], u[11]) = addsub_sse4_1(v[8], v[11], clamp_lo, clamp_hi);
        (u[9], u[10]) = addsub_sse4_1(v[9], v[10], clamp_lo, clamp_hi);
        (u[15], u[12]) = addsub_sse4_1(v[15], v[12], clamp_lo, clamp_hi);
        (u[14], u[13]) = addsub_sse4_1(v[14], v[13], clamp_lo, clamp_hi);

        for i in (16..32).step_by(8) {
            u[(i + 0) as usize] = v[(i + 0) as usize];
            u[(i + 1) as usize] = v[(i + 1) as usize];
            u[(i + 6) as usize] = v[(i + 6) as usize];
            u[(i + 7) as usize] = v[(i + 7) as usize];
        }

        u[18] = half_btf_val_sse4_1(cospim16, v[18], cospi48, v[29], rnding, bit);
        u[19] = half_btf_val_sse4_1(cospim16, v[19], cospi48, v[28], rnding, bit);
        u[20] = half_btf_val_sse4_1(cospim48, v[20], cospim16, v[27], rnding, bit);
        u[21] = half_btf_val_sse4_1(cospim48, v[21], cospim16, v[26], rnding, bit);
        u[26] = half_btf_val_sse4_1(cospim16, v[21], cospi48, v[26], rnding, bit);
        u[27] = half_btf_val_sse4_1(cospim16, v[20], cospi48, v[27], rnding, bit);
        u[28] = half_btf_val_sse4_1(cospi48, v[19], cospi16, v[28], rnding, bit);
        u[29] = half_btf_val_sse4_1(cospi48, v[18], cospi16, v[29], rnding, bit);

        for i in (32..64).step_by(16) {
            for j in i..i + 4 {
                (u[j as usize], u[(j ^ 7) as usize]) = addsub_sse4_1(v[j as usize], v[(j ^ 7) as usize], clamp_lo, clamp_hi);
                (u[(j ^ 15) as usize], u[(j ^ 8) as usize]) = addsub_sse4_1(v[(j ^ 15) as usize], v[(j ^ 8) as usize], clamp_lo, clamp_hi);
            }
        }

        // stage 8
        for i in 0..4 {
            (v[i as usize], v[(7 - i) as usize]) = addsub_sse4_1(u[i as usize], u[(7 - i) as usize], clamp_lo, clamp_hi);
        }

        v[8] = u[8];
        v[9] = u[9];
        v[14] = u[14];
        v[15] = u[15];

        v[10] = half_btf_val_sse4_1(cospim32, u[10], cospi32, u[13], rnding, bit);
        v[11] = half_btf_val_sse4_1(cospim32, u[11], cospi32, u[12], rnding, bit);
        v[12] = half_btf_val_sse4_1(cospi32, u[11], cospi32, u[12], rnding, bit);
        v[13] = half_btf_val_sse4_1(cospi32, u[10], cospi32, u[13], rnding, bit);

        for i in 16..20 {
            (v[i as usize], v[(i ^ 7) as usize]) = addsub_sse4_1(u[i as usize], u[(i ^ 7) as usize], clamp_lo, clamp_hi);
            (v[(i ^ 15) as usize], v[(i ^ 8) as usize]) = addsub_sse4_1(u[(i ^ 15) as usize], u[(i ^ 8) as usize], clamp_lo, clamp_hi);
        }

        for i in 32..36 {
            v[i as usize] = u[i as usize];
            v[(i + 12) as usize] = u[(i + 12) as usize];
            v[(i + 16) as usize] = u[(i + 16) as usize];
            v[(i + 28) as usize] = u[(i + 28) as usize];
        }

        v[36] = half_btf_val_sse4_1(cospim16, u[36], cospi48, u[59], rnding, bit);
        v[37] = half_btf_val_sse4_1(cospim16, u[37], cospi48, u[58], rnding, bit);
        v[38] = half_btf_val_sse4_1(cospim16, u[38], cospi48, u[57], rnding, bit);
        v[39] = half_btf_val_sse4_1(cospim16, u[39], cospi48, u[56], rnding, bit);
        v[40] = half_btf_val_sse4_1(cospim48, u[40], cospim16, u[55], rnding, bit);
        v[41] = half_btf_val_sse4_1(cospim48, u[41], cospim16, u[54], rnding, bit);
        v[42] = half_btf_val_sse4_1(cospim48, u[42], cospim16, u[53], rnding, bit);
        v[43] = half_btf_val_sse4_1(cospim48, u[43], cospim16, u[52], rnding, bit);
        v[52] = half_btf_val_sse4_1(cospim16, u[43], cospi48, u[52], rnding, bit);
        v[53] = half_btf_val_sse4_1(cospim16, u[42], cospi48, u[53], rnding, bit);
        v[54] = half_btf_val_sse4_1(cospim16, u[41], cospi48, u[54], rnding, bit);
        v[55] = half_btf_val_sse4_1(cospim16, u[40], cospi48, u[55], rnding, bit);
        v[56] = half_btf_val_sse4_1(cospi48, u[39], cospi16, u[56], rnding, bit);
        v[57] = half_btf_val_sse4_1(cospi48, u[38], cospi16, u[57], rnding, bit);
        v[58] = half_btf_val_sse4_1(cospi48, u[37], cospi16, u[58], rnding, bit);
        v[59] = half_btf_val_sse4_1(cospi48, u[36], cospi16, u[59], rnding, bit);

        // stage 9
        for i in 0..8 {
            (u[i as usize], u[(15 - i) as usize]) = addsub_sse4_1(v[i as usize], v[(15 - i) as usize], clamp_lo, clamp_hi);
        }

        for i in 16..20 {
            u[i as usize] = v[i as usize];
            u[(i + 12) as usize] = v[(i + 12) as usize];
        }

        u[20] = half_btf_val_sse4_1(cospim32, v[20], cospi32, v[27], rnding, bit);
        u[21] = half_btf_val_sse4_1(cospim32, v[21], cospi32, v[26], rnding, bit);
        u[22] = half_btf_val_sse4_1(cospim32, v[22], cospi32, v[25], rnding, bit);
        u[23] = half_btf_val_sse4_1(cospim32, v[23], cospi32, v[24], rnding, bit);
        u[24] = half_btf_val_sse4_1(cospi32, v[23], cospi32, v[24], rnding, bit);
        u[25] = half_btf_val_sse4_1(cospi32, v[22], cospi32, v[25], rnding, bit);
        u[26] = half_btf_val_sse4_1(cospi32, v[21], cospi32, v[26], rnding, bit);
        u[27] = half_btf_val_sse4_1(cospi32, v[20], cospi32, v[27], rnding, bit);

        for i in 32..40 {
            (u[i as usize], u[(i ^ 15) as usize]) = addsub_sse4_1(v[i as usize], v[(i ^ 15) as usize], clamp_lo, clamp_hi);
        }

        for i in 48..56 {
            (u[(i ^ 15) as usize], u[i as usize]) = addsub_sse4_1(v[(i ^ 15) as usize], v[i as usize], clamp_lo, clamp_hi);
        }

        // stage 10
        for i in 0..16 {
            (v[i as usize], v[(31 - i) as usize]) = addsub_sse4_1(u[i as usize], u[(31 - i) as usize], clamp_lo, clamp_hi);
        }

        for i in 32..40 {
            v[i as usize] = u[i as usize];
        }

        v[40] = half_btf_val_sse4_1(cospim32, u[40], cospi32, u[55], rnding, bit);
        v[41] = half_btf_val_sse4_1(cospim32, u[41], cospi32, u[54], rnding, bit);
        v[42] = half_btf_val_sse4_1(cospim32, u[42], cospi32, u[53], rnding, bit);
        v[43] = half_btf_val_sse4_1(cospim32, u[43], cospi32, u[52], rnding, bit);
        v[44] = half_btf_val_sse4_1(cospim32, u[44], cospi32, u[51], rnding, bit);
        v[45] = half_btf_val_sse4_1(cospim32, u[45], cospi32, u[50], rnding, bit);
        v[46] = half_btf_val_sse4_1(cospim32, u[46], cospi32, u[49], rnding, bit);
        v[47] = half_btf_val_sse4_1(cospim32, u[47], cospi32, u[48], rnding, bit);
        v[48] = half_btf_val_sse4_1(cospi32, u[47], cospi32, u[48], rnding, bit);
        v[49] = half_btf_val_sse4_1(cospi32, u[46], cospi32, u[49], rnding, bit);
        v[50] = half_btf_val_sse4_1(cospi32, u[45], cospi32, u[50], rnding, bit);
        v[51] = half_btf_val_sse4_1(cospi32, u[44], cospi32, u[51], rnding, bit);
        v[52] = half_btf_val_sse4_1(cospi32, u[43], cospi32, u[52], rnding, bit);
        v[53] = half_btf_val_sse4_1(cospi32, u[42], cospi32, u[53], rnding, bit);
        v[54] = half_btf_val_sse4_1(cospi32, u[41], cospi32, u[54], rnding, bit);
        v[55] = half_btf_val_sse4_1(cospi32, u[40], cospi32, u[55], rnding, bit);

        for i in 56..64 {
            v[i as usize] = u[i as usize];
        }

        // stage 11
        for i in 0..32 {
            (buf[i as usize], buf[(63 - i) as usize]) = addsub_sse4_1(v[i as usize], v[(63 - i) as usize], clamp_lo, clamp_hi);
        }

        if do_cols == 0 {
            let mut log_range_out: i32 = get_log_range_out(bd);
            let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
            let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
            round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo_out, clamp_hi_out);
        }
    }
}

#[target_feature(enable = "sse4.1")]
fn idct32x32_low1_sse4_1(
    buf: &mut [__m128i; 32],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut rounding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut bf1: __m128i;

    // stage 0
    // stage 1
    bf1 = buf[0];

    // stage 2
    // stage 3
    // stage 4
    // stage 5
    bf1 = half_btf_0_val_sse4_1(cospi32, bf1, rounding, bit);

    // stage 6
    // stage 7
    // stage 8
    // stage 9
    if do_cols != 0 {
        bf1 = _mm_max_epi32(bf1, clamp_lo);
        bf1 = _mm_min_epi32(bf1, clamp_hi);
    } else {
        let mut log_range_out: i32 = get_log_range_out(bd);
        clamp_lo = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        clamp_hi = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
        if out_shift != 0 {
            let mut offset: __m128i = _mm_set1_epi32((1 << out_shift) >> 1);
            bf1 = _mm_add_epi32(bf1, offset);
            bf1 = _mm_sra_epi32(bf1, _mm_cvtsi32_si128(out_shift));
        }
    }

    bf1 = _mm_max_epi32(bf1, clamp_lo);
    bf1 = _mm_min_epi32(bf1, clamp_hi);
    buf[0] = bf1;
    buf[1] = bf1;
    buf[2] = bf1;
    buf[3] = bf1;
    buf[4] = bf1;
    buf[5] = bf1;
    buf[6] = bf1;
    buf[7] = bf1;
    buf[8] = bf1;
    buf[9] = bf1;
    buf[10] = bf1;
    buf[11] = bf1;
    buf[12] = bf1;
    buf[13] = bf1;
    buf[14] = bf1;
    buf[15] = bf1;
    buf[16] = bf1;
    buf[17] = bf1;
    buf[18] = bf1;
    buf[19] = bf1;
    buf[20] = bf1;
    buf[21] = bf1;
    buf[22] = bf1;
    buf[23] = bf1;
    buf[24] = bf1;
    buf[25] = bf1;
    buf[26] = bf1;
    buf[27] = bf1;
    buf[28] = bf1;
    buf[29] = bf1;
    buf[30] = bf1;
    buf[31] = bf1;
}

#[target_feature(enable = "sse4.1")]
fn idct32x32_low8_sse4_1(
    buf: &mut [__m128i; 32],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let mut cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospim58: __m128i = _mm_set1_epi32(-cospi[58]);
    let mut cospim50: __m128i = _mm_set1_epi32(-cospi[50]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut rounding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut bf1: [__m128i; 32] = [_mm_setzero_si128(); 32];

    // stage 0
    // stage 1
    bf1[0] = buf[0];
    bf1[4] = buf[4];
    bf1[8] = buf[2];
    bf1[12] = buf[6];
    bf1[16] = buf[1];
    bf1[20] = buf[5];
    bf1[24] = buf[3];
    bf1[28] = buf[7];

    // stage 2
    bf1[31] = half_btf_0_val_sse4_1(cospi2, bf1[16], rounding, bit);
    bf1[16] = half_btf_0_val_sse4_1(cospi62, bf1[16], rounding, bit);
    bf1[19] = half_btf_0_val_sse4_1(cospim50, bf1[28], rounding, bit);
    bf1[28] = half_btf_0_val_sse4_1(cospi14, bf1[28], rounding, bit);
    bf1[27] = half_btf_0_val_sse4_1(cospi10, bf1[20], rounding, bit);
    bf1[20] = half_btf_0_val_sse4_1(cospi54, bf1[20], rounding, bit);
    bf1[23] = half_btf_0_val_sse4_1(cospim58, bf1[24], rounding, bit);
    bf1[24] = half_btf_0_val_sse4_1(cospi6, bf1[24], rounding, bit);

    // stage 3
    bf1[15] = half_btf_0_val_sse4_1(cospi4, bf1[8], rounding, bit);
    bf1[8] = half_btf_0_val_sse4_1(cospi60, bf1[8], rounding, bit);

    bf1[11] = half_btf_0_val_sse4_1(cospim52, bf1[12], rounding, bit);
    bf1[12] = half_btf_0_val_sse4_1(cospi12, bf1[12], rounding, bit);
    bf1[17] = bf1[16];
    bf1[18] = bf1[19];
    bf1[21] = bf1[20];
    bf1[22] = bf1[23];
    bf1[25] = bf1[24];
    bf1[26] = bf1[27];
    bf1[29] = bf1[28];
    bf1[30] = bf1[31];

    // stage 4 :
    bf1[7] = half_btf_0_val_sse4_1(cospi8, bf1[4], rounding, bit);
    bf1[4] = half_btf_0_val_sse4_1(cospi56, bf1[4], rounding, bit);

    bf1[9] = bf1[8];
    bf1[10] = bf1[11];
    bf1[13] = bf1[12];
    bf1[14] = bf1[15];

    idct32_stage4_sse4_1(&mut bf1, cospim8, cospi56, cospi8, cospim56, cospim40, cospi24, cospi40, cospim24, rounding, bit);

    // stage 5
    bf1[0] = half_btf_0_val_sse4_1(cospi32, bf1[0], rounding, bit);
    bf1[1] = bf1[0];
    bf1[5] = bf1[4];
    bf1[6] = bf1[7];

    idct32_stage5_sse4_1(&mut bf1, cospim16, cospi48, cospi16, cospim48, clamp_lo, clamp_hi, rounding, bit);

    // stage 6
    bf1[3] = bf1[0];
    bf1[2] = bf1[1];

    idct32_stage6_sse4_1(&mut bf1, cospim32, cospi32, cospim16, cospi48, cospi16, cospim48, clamp_lo, clamp_hi, rounding, bit);

    // stage 7
    idct32_stage7_sse4_1(&mut bf1, cospim32, cospi32, clamp_lo, clamp_hi, rounding, bit);

    // stage 8
    idct32_stage8_sse4_1(&mut bf1, cospim32, cospi32, clamp_lo, clamp_hi, rounding, bit);

    // stage 9
    idct32_stage9_sse4_1(&bf1, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
}

#[target_feature(enable = "sse4.1")]
fn idct32x32_low16_sse4_1(
    buf: &mut [__m128i; 32],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi30: __m128i = _mm_set1_epi32(cospi[30]);
    let mut cospi46: __m128i = _mm_set1_epi32(cospi[46]);
    let mut cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let mut cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let mut cospi22: __m128i = _mm_set1_epi32(cospi[22]);
    let mut cospi38: __m128i = _mm_set1_epi32(cospi[38]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi26: __m128i = _mm_set1_epi32(cospi[26]);
    let mut cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let mut cospi18: __m128i = _mm_set1_epi32(cospi[18]);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospim58: __m128i = _mm_set1_epi32(-cospi[58]);
    let mut cospim42: __m128i = _mm_set1_epi32(-cospi[42]);
    let mut cospim50: __m128i = _mm_set1_epi32(-cospi[50]);
    let mut cospim34: __m128i = _mm_set1_epi32(-cospi[34]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut rounding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut bf1: [__m128i; 32] = [_mm_setzero_si128(); 32];

    // stage 0
    // stage 1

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
    bf1[31] = half_btf_0_val_sse4_1(cospi2, bf1[16], rounding, bit);
    bf1[16] = half_btf_0_val_sse4_1(cospi62, bf1[16], rounding, bit);
    bf1[17] = half_btf_0_val_sse4_1(cospim34, bf1[30], rounding, bit);
    bf1[30] = half_btf_0_val_sse4_1(cospi30, bf1[30], rounding, bit);
    bf1[29] = half_btf_0_val_sse4_1(cospi18, bf1[18], rounding, bit);
    bf1[18] = half_btf_0_val_sse4_1(cospi46, bf1[18], rounding, bit);
    bf1[19] = half_btf_0_val_sse4_1(cospim50, bf1[28], rounding, bit);
    bf1[28] = half_btf_0_val_sse4_1(cospi14, bf1[28], rounding, bit);
    bf1[27] = half_btf_0_val_sse4_1(cospi10, bf1[20], rounding, bit);
    bf1[20] = half_btf_0_val_sse4_1(cospi54, bf1[20], rounding, bit);
    bf1[21] = half_btf_0_val_sse4_1(cospim42, bf1[26], rounding, bit);
    bf1[26] = half_btf_0_val_sse4_1(cospi22, bf1[26], rounding, bit);
    bf1[25] = half_btf_0_val_sse4_1(cospi26, bf1[22], rounding, bit);
    bf1[22] = half_btf_0_val_sse4_1(cospi38, bf1[22], rounding, bit);
    bf1[23] = half_btf_0_val_sse4_1(cospim58, bf1[24], rounding, bit);
    bf1[24] = half_btf_0_val_sse4_1(cospi6, bf1[24], rounding, bit);

    // stage 3
    bf1[15] = half_btf_0_val_sse4_1(cospi4, bf1[8], rounding, bit);
    bf1[8] = half_btf_0_val_sse4_1(cospi60, bf1[8], rounding, bit);
    bf1[9] = half_btf_0_val_sse4_1(cospim36, bf1[14], rounding, bit);
    bf1[14] = half_btf_0_val_sse4_1(cospi28, bf1[14], rounding, bit);
    bf1[13] = half_btf_0_val_sse4_1(cospi20, bf1[10], rounding, bit);
    bf1[10] = half_btf_0_val_sse4_1(cospi44, bf1[10], rounding, bit);
    bf1[11] = half_btf_0_val_sse4_1(cospim52, bf1[12], rounding, bit);
    bf1[12] = half_btf_0_val_sse4_1(cospi12, bf1[12], rounding, bit);

    (bf1[16], bf1[17]) = addsub_sse4_1(bf1[16], bf1[17], clamp_lo, clamp_hi);
    (bf1[19], bf1[18]) = addsub_sse4_1(bf1[19], bf1[18], clamp_lo, clamp_hi);
    (bf1[20], bf1[21]) = addsub_sse4_1(bf1[20], bf1[21], clamp_lo, clamp_hi);
    (bf1[23], bf1[22]) = addsub_sse4_1(bf1[23], bf1[22], clamp_lo, clamp_hi);
    (bf1[24], bf1[25]) = addsub_sse4_1(bf1[24], bf1[25], clamp_lo, clamp_hi);
    (bf1[27], bf1[26]) = addsub_sse4_1(bf1[27], bf1[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[29]) = addsub_sse4_1(bf1[28], bf1[29], clamp_lo, clamp_hi);
    (bf1[31], bf1[30]) = addsub_sse4_1(bf1[31], bf1[30], clamp_lo, clamp_hi);
    // stage 4
    bf1[7] = half_btf_0_val_sse4_1(cospi8, bf1[4], rounding, bit);
    bf1[4] = half_btf_0_val_sse4_1(cospi56, bf1[4], rounding, bit);
    bf1[5] = half_btf_0_val_sse4_1(cospim40, bf1[6], rounding, bit);
    bf1[6] = half_btf_0_val_sse4_1(cospi24, bf1[6], rounding, bit);

    (bf1[8], bf1[9]) = addsub_sse4_1(bf1[8], bf1[9], clamp_lo, clamp_hi);
    (bf1[11], bf1[10]) = addsub_sse4_1(bf1[11], bf1[10], clamp_lo, clamp_hi);
    (bf1[12], bf1[13]) = addsub_sse4_1(bf1[12], bf1[13], clamp_lo, clamp_hi);
    (bf1[15], bf1[14]) = addsub_sse4_1(bf1[15], bf1[14], clamp_lo, clamp_hi);

    idct32_stage4_sse4_1(&mut bf1, cospim8, cospi56, cospi8, cospim56, cospim40, cospi24, cospi40, cospim24, rounding, bit);

    // stage 5
    bf1[0] = half_btf_0_val_sse4_1(cospi32, bf1[0], rounding, bit);
    bf1[1] = bf1[0];
    bf1[3] = half_btf_0_val_sse4_1(cospi16, bf1[2], rounding, bit);
    bf1[2] = half_btf_0_val_sse4_1(cospi48, bf1[2], rounding, bit);

    (bf1[4], bf1[5]) = addsub_sse4_1(bf1[4], bf1[5], clamp_lo, clamp_hi);
    (bf1[7], bf1[6]) = addsub_sse4_1(bf1[7], bf1[6], clamp_lo, clamp_hi);

    idct32_stage5_sse4_1(&mut bf1, cospim16, cospi48, cospi16, cospim48, clamp_lo, clamp_hi, rounding, bit);

    // stage 6
    (bf1[0], bf1[3]) = addsub_sse4_1(bf1[0], bf1[3], clamp_lo, clamp_hi);
    (bf1[1], bf1[2]) = addsub_sse4_1(bf1[1], bf1[2], clamp_lo, clamp_hi);

    idct32_stage6_sse4_1(&mut bf1, cospim32, cospi32, cospim16, cospi48, cospi16, cospim48, clamp_lo, clamp_hi, rounding, bit);

    // stage 7
    idct32_stage7_sse4_1(&mut bf1, cospim32, cospi32, clamp_lo, clamp_hi, rounding, bit);

    // stage 8
    idct32_stage8_sse4_1(&mut bf1, cospim32, cospi32, clamp_lo, clamp_hi, rounding, bit);
    // stage 9
    idct32_stage9_sse4_1(&bf1, buf, do_cols, bd, out_shift, clamp_lo, clamp_hi);
}

#[target_feature(enable = "sse4.1")]
fn idct32x32_sse4_1(
    buf: &mut [__m128i; 32],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let cospi: &[i32; 64] = cospi_slice(bit);
    let mut cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let mut cospi30: __m128i = _mm_set1_epi32(cospi[30]);
    let mut cospi46: __m128i = _mm_set1_epi32(cospi[46]);
    let mut cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let mut cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let mut cospi22: __m128i = _mm_set1_epi32(cospi[22]);
    let mut cospi38: __m128i = _mm_set1_epi32(cospi[38]);
    let mut cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let mut cospi58: __m128i = _mm_set1_epi32(cospi[58]);
    let mut cospi26: __m128i = _mm_set1_epi32(cospi[26]);
    let mut cospi42: __m128i = _mm_set1_epi32(cospi[42]);
    let mut cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let mut cospi50: __m128i = _mm_set1_epi32(cospi[50]);
    let mut cospi18: __m128i = _mm_set1_epi32(cospi[18]);
    let mut cospi34: __m128i = _mm_set1_epi32(cospi[34]);
    let mut cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let mut cospim58: __m128i = _mm_set1_epi32(-cospi[58]);
    let mut cospim26: __m128i = _mm_set1_epi32(-cospi[26]);
    let mut cospim42: __m128i = _mm_set1_epi32(-cospi[42]);
    let mut cospim10: __m128i = _mm_set1_epi32(-cospi[10]);
    let mut cospim50: __m128i = _mm_set1_epi32(-cospi[50]);
    let mut cospim18: __m128i = _mm_set1_epi32(-cospi[18]);
    let mut cospim34: __m128i = _mm_set1_epi32(-cospi[34]);
    let mut cospim2: __m128i = _mm_set1_epi32(-cospi[2]);
    let mut cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let mut cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let mut cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let mut cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let mut cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let mut cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let mut cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let mut cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let mut cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let mut cospim20: __m128i = _mm_set1_epi32(-cospi[20]);
    let mut cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let mut cospim4: __m128i = _mm_set1_epi32(-cospi[4]);
    let mut cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let mut cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let mut cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let mut cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let mut cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let mut cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let mut cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let mut cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let mut cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let mut cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let mut cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let mut cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let mut cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let mut cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let mut rounding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let mut log_range: i32 = get_log_range(bd, do_cols);
    let mut clamp_lo: __m128i = _mm_set1_epi32(-(1 << (log_range - 1)));
    let mut clamp_hi: __m128i = _mm_set1_epi32((1 << (log_range - 1)) - 1);
    let mut bf1: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut bf0: [__m128i; 32] = [_mm_setzero_si128(); 32];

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
    bf0[0] = bf1[0];
    bf0[1] = bf1[1];
    bf0[2] = bf1[2];
    bf0[3] = bf1[3];
    bf0[4] = bf1[4];
    bf0[5] = bf1[5];
    bf0[6] = bf1[6];
    bf0[7] = bf1[7];
    bf0[8] = bf1[8];
    bf0[9] = bf1[9];
    bf0[10] = bf1[10];
    bf0[11] = bf1[11];
    bf0[12] = bf1[12];
    bf0[13] = bf1[13];
    bf0[14] = bf1[14];
    bf0[15] = bf1[15];
    bf0[16] = half_btf_val_sse4_1(cospi62, bf1[16], cospim2, bf1[31], rounding, bit);
    bf0[17] = half_btf_val_sse4_1(cospi30, bf1[17], cospim34, bf1[30], rounding, bit);
    bf0[18] = half_btf_val_sse4_1(cospi46, bf1[18], cospim18, bf1[29], rounding, bit);
    bf0[19] = half_btf_val_sse4_1(cospi14, bf1[19], cospim50, bf1[28], rounding, bit);
    bf0[20] = half_btf_val_sse4_1(cospi54, bf1[20], cospim10, bf1[27], rounding, bit);
    bf0[21] = half_btf_val_sse4_1(cospi22, bf1[21], cospim42, bf1[26], rounding, bit);
    bf0[22] = half_btf_val_sse4_1(cospi38, bf1[22], cospim26, bf1[25], rounding, bit);
    bf0[23] = half_btf_val_sse4_1(cospi6, bf1[23], cospim58, bf1[24], rounding, bit);
    bf0[24] = half_btf_val_sse4_1(cospi58, bf1[23], cospi6, bf1[24], rounding, bit);
    bf0[25] = half_btf_val_sse4_1(cospi26, bf1[22], cospi38, bf1[25], rounding, bit);
    bf0[26] = half_btf_val_sse4_1(cospi42, bf1[21], cospi22, bf1[26], rounding, bit);
    bf0[27] = half_btf_val_sse4_1(cospi10, bf1[20], cospi54, bf1[27], rounding, bit);
    bf0[28] = half_btf_val_sse4_1(cospi50, bf1[19], cospi14, bf1[28], rounding, bit);
    bf0[29] = half_btf_val_sse4_1(cospi18, bf1[18], cospi46, bf1[29], rounding, bit);
    bf0[30] = half_btf_val_sse4_1(cospi34, bf1[17], cospi30, bf1[30], rounding, bit);
    bf0[31] = half_btf_val_sse4_1(cospi2, bf1[16], cospi62, bf1[31], rounding, bit);

    // stage 3
    bf1[0] = bf0[0];
    bf1[1] = bf0[1];
    bf1[2] = bf0[2];
    bf1[3] = bf0[3];
    bf1[4] = bf0[4];
    bf1[5] = bf0[5];
    bf1[6] = bf0[6];
    bf1[7] = bf0[7];
    bf1[8] = half_btf_val_sse4_1(cospi60, bf0[8], cospim4, bf0[15], rounding, bit);
    bf1[9] = half_btf_val_sse4_1(cospi28, bf0[9], cospim36, bf0[14], rounding, bit);
    bf1[10] = half_btf_val_sse4_1(cospi44, bf0[10], cospim20, bf0[13], rounding, bit);
    bf1[11] = half_btf_val_sse4_1(cospi12, bf0[11], cospim52, bf0[12], rounding, bit);
    bf1[12] = half_btf_val_sse4_1(cospi52, bf0[11], cospi12, bf0[12], rounding, bit);
    bf1[13] = half_btf_val_sse4_1(cospi20, bf0[10], cospi44, bf0[13], rounding, bit);
    bf1[14] = half_btf_val_sse4_1(cospi36, bf0[9], cospi28, bf0[14], rounding, bit);
    bf1[15] = half_btf_val_sse4_1(cospi4, bf0[8], cospi60, bf0[15], rounding, bit);

    (bf1[16], bf1[17]) = addsub_sse4_1(bf0[16], bf0[17], clamp_lo, clamp_hi);
    (bf1[19], bf1[18]) = addsub_sse4_1(bf0[19], bf0[18], clamp_lo, clamp_hi);
    (bf1[20], bf1[21]) = addsub_sse4_1(bf0[20], bf0[21], clamp_lo, clamp_hi);
    (bf1[23], bf1[22]) = addsub_sse4_1(bf0[23], bf0[22], clamp_lo, clamp_hi);
    (bf1[24], bf1[25]) = addsub_sse4_1(bf0[24], bf0[25], clamp_lo, clamp_hi);
    (bf1[27], bf1[26]) = addsub_sse4_1(bf0[27], bf0[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[29]) = addsub_sse4_1(bf0[28], bf0[29], clamp_lo, clamp_hi);
    (bf1[31], bf1[30]) = addsub_sse4_1(bf0[31], bf0[30], clamp_lo, clamp_hi);

    // stage 4
    bf0[0] = bf1[0];
    bf0[1] = bf1[1];
    bf0[2] = bf1[2];
    bf0[3] = bf1[3];
    bf0[4] = half_btf_val_sse4_1(cospi56, bf1[4], cospim8, bf1[7], rounding, bit);
    bf0[5] = half_btf_val_sse4_1(cospi24, bf1[5], cospim40, bf1[6], rounding, bit);
    bf0[6] = half_btf_val_sse4_1(cospi40, bf1[5], cospi24, bf1[6], rounding, bit);
    bf0[7] = half_btf_val_sse4_1(cospi8, bf1[4], cospi56, bf1[7], rounding, bit);

    (bf0[8], bf0[9]) = addsub_sse4_1(bf1[8], bf1[9], clamp_lo, clamp_hi);
    (bf0[11], bf0[10]) = addsub_sse4_1(bf1[11], bf1[10], clamp_lo, clamp_hi);
    (bf0[12], bf0[13]) = addsub_sse4_1(bf1[12], bf1[13], clamp_lo, clamp_hi);
    (bf0[15], bf0[14]) = addsub_sse4_1(bf1[15], bf1[14], clamp_lo, clamp_hi);

    bf0[16] = bf1[16];
    bf0[17] = half_btf_val_sse4_1(cospim8, bf1[17], cospi56, bf1[30], rounding, bit);
    bf0[18] = half_btf_val_sse4_1(cospim56, bf1[18], cospim8, bf1[29], rounding, bit);
    bf0[19] = bf1[19];
    bf0[20] = bf1[20];
    bf0[21] = half_btf_val_sse4_1(cospim40, bf1[21], cospi24, bf1[26], rounding, bit);
    bf0[22] = half_btf_val_sse4_1(cospim24, bf1[22], cospim40, bf1[25], rounding, bit);
    bf0[23] = bf1[23];
    bf0[24] = bf1[24];
    bf0[25] = half_btf_val_sse4_1(cospim40, bf1[22], cospi24, bf1[25], rounding, bit);
    bf0[26] = half_btf_val_sse4_1(cospi24, bf1[21], cospi40, bf1[26], rounding, bit);
    bf0[27] = bf1[27];
    bf0[28] = bf1[28];
    bf0[29] = half_btf_val_sse4_1(cospim8, bf1[18], cospi56, bf1[29], rounding, bit);
    bf0[30] = half_btf_val_sse4_1(cospi56, bf1[17], cospi8, bf1[30], rounding, bit);
    bf0[31] = bf1[31];

    // stage 5
    bf1[0] = half_btf_val_sse4_1(cospi32, bf0[0], cospi32, bf0[1], rounding, bit);
    bf1[1] = half_btf_val_sse4_1(cospi32, bf0[0], cospim32, bf0[1], rounding, bit);
    bf1[2] = half_btf_val_sse4_1(cospi48, bf0[2], cospim16, bf0[3], rounding, bit);
    bf1[3] = half_btf_val_sse4_1(cospi16, bf0[2], cospi48, bf0[3], rounding, bit);
    (bf1[4], bf1[5]) = addsub_sse4_1(bf0[4], bf0[5], clamp_lo, clamp_hi);
    (bf1[7], bf1[6]) = addsub_sse4_1(bf0[7], bf0[6], clamp_lo, clamp_hi);
    bf1[8] = bf0[8];
    bf1[9] = half_btf_val_sse4_1(cospim16, bf0[9], cospi48, bf0[14], rounding, bit);
    bf1[10] = half_btf_val_sse4_1(cospim48, bf0[10], cospim16, bf0[13], rounding, bit);
    bf1[11] = bf0[11];
    bf1[12] = bf0[12];
    bf1[13] = half_btf_val_sse4_1(cospim16, bf0[10], cospi48, bf0[13], rounding, bit);
    bf1[14] = half_btf_val_sse4_1(cospi48, bf0[9], cospi16, bf0[14], rounding, bit);
    bf1[15] = bf0[15];
    (bf1[16], bf1[19]) = addsub_sse4_1(bf0[16], bf0[19], clamp_lo, clamp_hi);
    (bf1[17], bf1[18]) = addsub_sse4_1(bf0[17], bf0[18], clamp_lo, clamp_hi);
    (bf1[23], bf1[20]) = addsub_sse4_1(bf0[23], bf0[20], clamp_lo, clamp_hi);
    (bf1[22], bf1[21]) = addsub_sse4_1(bf0[22], bf0[21], clamp_lo, clamp_hi);
    (bf1[24], bf1[27]) = addsub_sse4_1(bf0[24], bf0[27], clamp_lo, clamp_hi);
    (bf1[25], bf1[26]) = addsub_sse4_1(bf0[25], bf0[26], clamp_lo, clamp_hi);
    (bf1[31], bf1[28]) = addsub_sse4_1(bf0[31], bf0[28], clamp_lo, clamp_hi);
    (bf1[30], bf1[29]) = addsub_sse4_1(bf0[30], bf0[29], clamp_lo, clamp_hi);

    // stage 6
    (bf0[0], bf0[3]) = addsub_sse4_1(bf1[0], bf1[3], clamp_lo, clamp_hi);
    (bf0[1], bf0[2]) = addsub_sse4_1(bf1[1], bf1[2], clamp_lo, clamp_hi);
    bf0[4] = bf1[4];
    bf0[5] = half_btf_val_sse4_1(cospim32, bf1[5], cospi32, bf1[6], rounding, bit);
    bf0[6] = half_btf_val_sse4_1(cospi32, bf1[5], cospi32, bf1[6], rounding, bit);
    bf0[7] = bf1[7];
    (bf0[8], bf0[11]) = addsub_sse4_1(bf1[8], bf1[11], clamp_lo, clamp_hi);
    (bf0[9], bf0[10]) = addsub_sse4_1(bf1[9], bf1[10], clamp_lo, clamp_hi);
    (bf0[15], bf0[12]) = addsub_sse4_1(bf1[15], bf1[12], clamp_lo, clamp_hi);
    (bf0[14], bf0[13]) = addsub_sse4_1(bf1[14], bf1[13], clamp_lo, clamp_hi);
    bf0[16] = bf1[16];
    bf0[17] = bf1[17];
    bf0[18] = half_btf_val_sse4_1(cospim16, bf1[18], cospi48, bf1[29], rounding, bit);
    bf0[19] = half_btf_val_sse4_1(cospim16, bf1[19], cospi48, bf1[28], rounding, bit);
    bf0[20] = half_btf_val_sse4_1(cospim48, bf1[20], cospim16, bf1[27], rounding, bit);
    bf0[21] = half_btf_val_sse4_1(cospim48, bf1[21], cospim16, bf1[26], rounding, bit);
    bf0[22] = bf1[22];
    bf0[23] = bf1[23];
    bf0[24] = bf1[24];
    bf0[25] = bf1[25];
    bf0[26] = half_btf_val_sse4_1(cospim16, bf1[21], cospi48, bf1[26], rounding, bit);
    bf0[27] = half_btf_val_sse4_1(cospim16, bf1[20], cospi48, bf1[27], rounding, bit);
    bf0[28] = half_btf_val_sse4_1(cospi48, bf1[19], cospi16, bf1[28], rounding, bit);
    bf0[29] = half_btf_val_sse4_1(cospi48, bf1[18], cospi16, bf1[29], rounding, bit);
    bf0[30] = bf1[30];
    bf0[31] = bf1[31];

    // stage 7
    (bf1[0], bf1[7]) = addsub_sse4_1(bf0[0], bf0[7], clamp_lo, clamp_hi);
    (bf1[1], bf1[6]) = addsub_sse4_1(bf0[1], bf0[6], clamp_lo, clamp_hi);
    (bf1[2], bf1[5]) = addsub_sse4_1(bf0[2], bf0[5], clamp_lo, clamp_hi);
    (bf1[3], bf1[4]) = addsub_sse4_1(bf0[3], bf0[4], clamp_lo, clamp_hi);
    bf1[8] = bf0[8];
    bf1[9] = bf0[9];
    bf1[10] = half_btf_val_sse4_1(cospim32, bf0[10], cospi32, bf0[13], rounding, bit);
    bf1[11] = half_btf_val_sse4_1(cospim32, bf0[11], cospi32, bf0[12], rounding, bit);
    bf1[12] = half_btf_val_sse4_1(cospi32, bf0[11], cospi32, bf0[12], rounding, bit);
    bf1[13] = half_btf_val_sse4_1(cospi32, bf0[10], cospi32, bf0[13], rounding, bit);
    bf1[14] = bf0[14];
    bf1[15] = bf0[15];
    (bf1[16], bf1[23]) = addsub_sse4_1(bf0[16], bf0[23], clamp_lo, clamp_hi);
    (bf1[17], bf1[22]) = addsub_sse4_1(bf0[17], bf0[22], clamp_lo, clamp_hi);
    (bf1[18], bf1[21]) = addsub_sse4_1(bf0[18], bf0[21], clamp_lo, clamp_hi);
    (bf1[19], bf1[20]) = addsub_sse4_1(bf0[19], bf0[20], clamp_lo, clamp_hi);
    (bf1[31], bf1[24]) = addsub_sse4_1(bf0[31], bf0[24], clamp_lo, clamp_hi);
    (bf1[30], bf1[25]) = addsub_sse4_1(bf0[30], bf0[25], clamp_lo, clamp_hi);
    (bf1[29], bf1[26]) = addsub_sse4_1(bf0[29], bf0[26], clamp_lo, clamp_hi);
    (bf1[28], bf1[27]) = addsub_sse4_1(bf0[28], bf0[27], clamp_lo, clamp_hi);

    // stage 8
    (bf0[0], bf0[15]) = addsub_sse4_1(bf1[0], bf1[15], clamp_lo, clamp_hi);
    (bf0[1], bf0[14]) = addsub_sse4_1(bf1[1], bf1[14], clamp_lo, clamp_hi);
    (bf0[2], bf0[13]) = addsub_sse4_1(bf1[2], bf1[13], clamp_lo, clamp_hi);
    (bf0[3], bf0[12]) = addsub_sse4_1(bf1[3], bf1[12], clamp_lo, clamp_hi);
    (bf0[4], bf0[11]) = addsub_sse4_1(bf1[4], bf1[11], clamp_lo, clamp_hi);
    (bf0[5], bf0[10]) = addsub_sse4_1(bf1[5], bf1[10], clamp_lo, clamp_hi);
    (bf0[6], bf0[9]) = addsub_sse4_1(bf1[6], bf1[9], clamp_lo, clamp_hi);
    (bf0[7], bf0[8]) = addsub_sse4_1(bf1[7], bf1[8], clamp_lo, clamp_hi);
    bf0[16] = bf1[16];
    bf0[17] = bf1[17];
    bf0[18] = bf1[18];
    bf0[19] = bf1[19];
    bf0[20] = half_btf_val_sse4_1(cospim32, bf1[20], cospi32, bf1[27], rounding, bit);
    bf0[21] = half_btf_val_sse4_1(cospim32, bf1[21], cospi32, bf1[26], rounding, bit);
    bf0[22] = half_btf_val_sse4_1(cospim32, bf1[22], cospi32, bf1[25], rounding, bit);
    bf0[23] = half_btf_val_sse4_1(cospim32, bf1[23], cospi32, bf1[24], rounding, bit);
    bf0[24] = half_btf_val_sse4_1(cospi32, bf1[23], cospi32, bf1[24], rounding, bit);
    bf0[25] = half_btf_val_sse4_1(cospi32, bf1[22], cospi32, bf1[25], rounding, bit);
    bf0[26] = half_btf_val_sse4_1(cospi32, bf1[21], cospi32, bf1[26], rounding, bit);
    bf0[27] = half_btf_val_sse4_1(cospi32, bf1[20], cospi32, bf1[27], rounding, bit);
    bf0[28] = bf1[28];
    bf0[29] = bf1[29];
    bf0[30] = bf1[30];
    bf0[31] = bf1[31];

    // stage 9
    (buf[0], buf[31]) = addsub_sse4_1(bf0[0], bf0[31], clamp_lo, clamp_hi);
    (buf[1], buf[30]) = addsub_sse4_1(bf0[1], bf0[30], clamp_lo, clamp_hi);
    (buf[2], buf[29]) = addsub_sse4_1(bf0[2], bf0[29], clamp_lo, clamp_hi);
    (buf[3], buf[28]) = addsub_sse4_1(bf0[3], bf0[28], clamp_lo, clamp_hi);
    (buf[4], buf[27]) = addsub_sse4_1(bf0[4], bf0[27], clamp_lo, clamp_hi);
    (buf[5], buf[26]) = addsub_sse4_1(bf0[5], bf0[26], clamp_lo, clamp_hi);
    (buf[6], buf[25]) = addsub_sse4_1(bf0[6], bf0[25], clamp_lo, clamp_hi);
    (buf[7], buf[24]) = addsub_sse4_1(bf0[7], bf0[24], clamp_lo, clamp_hi);
    (buf[8], buf[23]) = addsub_sse4_1(bf0[8], bf0[23], clamp_lo, clamp_hi);
    (buf[9], buf[22]) = addsub_sse4_1(bf0[9], bf0[22], clamp_lo, clamp_hi);
    (buf[10], buf[21]) = addsub_sse4_1(bf0[10], bf0[21], clamp_lo, clamp_hi);
    (buf[11], buf[20]) = addsub_sse4_1(bf0[11], bf0[20], clamp_lo, clamp_hi);
    (buf[12], buf[19]) = addsub_sse4_1(bf0[12], bf0[19], clamp_lo, clamp_hi);
    (buf[13], buf[18]) = addsub_sse4_1(bf0[13], bf0[18], clamp_lo, clamp_hi);
    (buf[14], buf[17]) = addsub_sse4_1(bf0[14], bf0[17], clamp_lo, clamp_hi);
    (buf[15], buf[16]) = addsub_sse4_1(bf0[15], bf0[16], clamp_lo, clamp_hi);

    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo_out, clamp_hi_out);
    }
}

#[target_feature(enable = "sse4.1")]
fn iidentity32_sse4_1(
    buf: &mut [__m128i; 32],
    bit: i32,
    do_cols: i32,
    bd: i32,
    out_shift: i32,
) {
    let _ = bit;
    for i in (0..32).step_by(16) {
        buf[i as usize] = _mm_slli_epi32::<2>(buf[i as usize]);
        buf[(i + 1) as usize] = _mm_slli_epi32::<2>(buf[(i + 1) as usize]);
        buf[(i + 2) as usize] = _mm_slli_epi32::<2>(buf[(i + 2) as usize]);
        buf[(i + 3) as usize] = _mm_slli_epi32::<2>(buf[(i + 3) as usize]);
        buf[(i + 4) as usize] = _mm_slli_epi32::<2>(buf[(i + 4) as usize]);
        buf[(i + 5) as usize] = _mm_slli_epi32::<2>(buf[(i + 5) as usize]);
        buf[(i + 6) as usize] = _mm_slli_epi32::<2>(buf[(i + 6) as usize]);
        buf[(i + 7) as usize] = _mm_slli_epi32::<2>(buf[(i + 7) as usize]);
        buf[(i + 8) as usize] = _mm_slli_epi32::<2>(buf[(i + 8) as usize]);
        buf[(i + 9) as usize] = _mm_slli_epi32::<2>(buf[(i + 9) as usize]);
        buf[(i + 10) as usize] = _mm_slli_epi32::<2>(buf[(i + 10) as usize]);
        buf[(i + 11) as usize] = _mm_slli_epi32::<2>(buf[(i + 11) as usize]);
        buf[(i + 12) as usize] = _mm_slli_epi32::<2>(buf[(i + 12) as usize]);
        buf[(i + 13) as usize] = _mm_slli_epi32::<2>(buf[(i + 13) as usize]);
        buf[(i + 14) as usize] = _mm_slli_epi32::<2>(buf[(i + 14) as usize]);
        buf[(i + 15) as usize] = _mm_slli_epi32::<2>(buf[(i + 15) as usize]);
    }

    if do_cols == 0 {
        let mut log_range_out: i32 = get_log_range_out(bd);
        let mut clamp_lo_out: __m128i = _mm_set1_epi32(-(1 << (log_range_out - 1)));
        let mut clamp_hi_out: __m128i = _mm_set1_epi32((1 << (log_range_out - 1)) - 1);
        round_shift_n_sse4_1(buf, out_shift);
        highbd_clamp_epi32_sse4_1(buf, clamp_lo_out, clamp_hi_out);
    }
}


#[inline]
#[target_feature(enable = "sse4.1")]
fn inv_txfm2d_4x4_core_sse4_1(
    buf: &mut [__m128i; 4],
    tx_type: TX_TYPE,
    bd: i32,
) -> Option<(i32, i32)> {
    let (fliplr, flipud) = match tx_type as i32 {
        DCT_DCT => {
            idct4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            idct4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        ADST_DCT => {
            idct4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        DCT_ADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            idct4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        ADST_ADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        FLIPADST_DCT => {
            idct4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 1)
        }
        DCT_FLIPADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            idct4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (1, 0)
        }
        FLIPADST_FLIPADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (1, 1)
        }
        ADST_FLIPADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (1, 0)
        }
        FLIPADST_ADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 1)
        }
        IDTX => {
            iidentity4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iidentity4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        V_DCT => {
            iidentity4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            idct4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        H_DCT => {
            idct4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iidentity4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        V_ADST => {
            iidentity4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        H_ADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iidentity4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        V_FLIPADST => {
            iidentity4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iadst4x4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (0, 1)
        }
        H_FLIPADST => {
            iadst4x4_sse4_1(buf, INV_COS_BIT, 0, bd, 0);
            transpose_32bit_4x4_in_place(buf);
            iidentity4_sse4_1(buf, INV_COS_BIT, 1, bd, 0);
            (1, 0)
        }
        _ => {
            debug_assert!(false);
            return None;
        }
    };
    Some((fliplr, flipud))
}

// SAFETY: caller guarantees `input` points to 16 initialized `i32` coefficients
// and `output` points to 4 initialized readable and writable rows of 4 `u16`
// pixels spaced by `stride` elements (which may be negative) not overlapping `input`.
#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_4x4_sse4_1(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut buf = load_buffer_4x4(input);
    let shift = inv_txfm_shift(TX_4X4 as TX_SIZE);
    if let Some((fliplr, flipud)) = inv_txfm2d_4x4_core_sse4_1(&mut buf, tx_type, bd) {
        write_buffer_4x4(&mut buf, output, stride as isize, fliplr, flipud, -i32::from(shift[1]), bd);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn inv_txfm2d_8x8_core_sse4_1(
    in_: &mut [__m128i; 16],
    tx_type: TX_TYPE,
    shift0: i32,
    bd: i32,
) -> Option<([__m128i; 16], i32, i32)> {
    let mut out = [_mm_setzero_si128(); 16];
    let (fliplr, flipud) = match tx_type as i32 {
        DCT_DCT => {
            idct8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            idct8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        DCT_ADST => {
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            idct8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        ADST_DCT => {
            idct8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        ADST_ADST => {
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (0, 0)
        }
        FLIPADST_DCT => {
            idct8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (0, 1)
        }
        DCT_FLIPADST => {
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            idct8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (1, 0)
        }
        ADST_FLIPADST => {
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (1, 0)
        }
        FLIPADST_FLIPADST => {
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (1, 1)
        }
        FLIPADST_ADST => {
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 0, bd, shift0);
            transpose_8x8_sse4(&out, in_);
            iadst8x8_sse4_1(in_, &mut out, INV_COS_BIT, 1, bd, 0);
            (0, 1)
        }
        _ => {
            debug_assert!(false);
            return None;
        }
    };
    Some((out, fliplr, flipud))
}

// SAFETY: caller guarantees `input` points to 64 initialized `i32` coefficients
// and `output` points to 8 initialized readable and writable rows of 8 `u16`
// pixels spaced by `stride` elements (which may be negative) not overlapping `input`.
#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_inv_txfm2d_add_8x8_sse4_1(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    let mut in_ = load_buffer_8x8(input);
    let shift = inv_txfm_shift(TX_8X8 as TX_SIZE);
    if let Some((mut out, fliplr, flipud)) =
        inv_txfm2d_8x8_core_sse4_1(&mut in_, tx_type, -i32::from(shift[0]), bd)
    {
        write_buffer_8x8(&mut out, output, stride as isize, fliplr, flipud, -i32::from(shift[1]), bd);
    }
}

#[derive(Clone, Copy)]
enum Txfm1dSse4 {
    Idct4,
    Iadst4,
    Iidentity4,
    Idct8Low1,
    Idct8New,
    Iadst8Low1,
    Iadst8New,
    Iidentity8,
    Idct16Low1,
    Idct16Low8,
    Idct16,
    Iadst16Low1,
    Iadst16Low8,
    Iadst16,
    Iidentity16,
    Idct32Low1,
    Idct32Low8,
    Idct32Low16,
    Idct32,
    Iidentity32,
    Idct64Low1,
    Idct64Low8,
    Idct64Low16,
    Idct64,
}

impl Txfm1dSse4 {
    #[inline]
    #[target_feature(enable = "sse4.1")]
    fn apply(self, buf: &mut [__m128i], bit: i32, do_cols: i32, bd: i32, out_shift: i32) {
        match self {
            Self::Idct4 => {
                idct4x4_sse4_1((&mut buf[..4]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Iadst4 => {
                iadst4x4_sse4_1((&mut buf[..4]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Iidentity4 => {
                iidentity4_sse4_1((&mut buf[..4]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Idct8Low1 => idct8x8_low1_sse4_1(
                (&mut buf[..8]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct8New => {
                idct8x8_new_sse4_1((&mut buf[..8]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Iadst8Low1 => iadst8x8_low1_sse4_1(
                (&mut buf[..8]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Iadst8New => iadst8x8_new_sse4_1(
                (&mut buf[..8]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Iidentity8 => {
                iidentity8_sse4_1((&mut buf[..8]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Idct16Low1 => idct16x16_low1_sse4_1(
                (&mut buf[..16]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct16Low8 => idct16x16_low8_sse4_1(
                (&mut buf[..16]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct16 => {
                idct16x16_sse4_1((&mut buf[..16]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Iadst16Low1 => iadst16x16_low1_sse4_1(
                (&mut buf[..16]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Iadst16Low8 => iadst16x16_low8_sse4_1(
                (&mut buf[..16]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Iadst16 => {
                iadst16x16_sse4_1((&mut buf[..16]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Iidentity16 => iidentity16_sse4_1(
                (&mut buf[..16]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct32Low1 => idct32x32_low1_sse4_1(
                (&mut buf[..32]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct32Low8 => idct32x32_low8_sse4_1(
                (&mut buf[..32]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct32Low16 => idct32x32_low16_sse4_1(
                (&mut buf[..32]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct32 => {
                idct32x32_sse4_1((&mut buf[..32]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
            Self::Iidentity32 => iidentity32_sse4_1(
                (&mut buf[..32]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct64Low1 => idct64x64_low1_sse4_1(
                (&mut buf[..64]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct64Low8 => idct64x64_low8_sse4_1(
                (&mut buf[..64]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct64Low16 => idct64x64_low16_sse4_1(
                (&mut buf[..64]).try_into().unwrap(),
                bit,
                do_cols,
                bd,
                out_shift,
            ),
            Self::Idct64 => {
                idct64x64_sse4_1((&mut buf[..64]).try_into().unwrap(), bit, do_cols, bd, out_shift)
            }
        }
    }
}

static HIGHBD_TXFM_1D_SSE4: [[[Option<Txfm1dSse4>; 4]; 3]; 5] = [
    [
        [Some(Txfm1dSse4::Idct4), None, None, None],
        [Some(Txfm1dSse4::Iadst4), None, None, None],
        [
            Some(Txfm1dSse4::Iidentity4),
            Some(Txfm1dSse4::Iidentity4),
            Some(Txfm1dSse4::Iidentity4),
            None,
        ],
    ],
    [
        [Some(Txfm1dSse4::Idct8Low1), Some(Txfm1dSse4::Idct8New), None, None],
        [Some(Txfm1dSse4::Iadst8Low1), Some(Txfm1dSse4::Iadst8New), None, None],
        [Some(Txfm1dSse4::Iidentity8), Some(Txfm1dSse4::Iidentity8), None, None],
    ],
    [
        [
            Some(Txfm1dSse4::Idct16Low1),
            Some(Txfm1dSse4::Idct16Low8),
            Some(Txfm1dSse4::Idct16),
            None,
        ],
        [
            Some(Txfm1dSse4::Iadst16Low1),
            Some(Txfm1dSse4::Iadst16Low8),
            Some(Txfm1dSse4::Iadst16),
            None,
        ],
        [Some(Txfm1dSse4::Iidentity16), None, Some(Txfm1dSse4::Iidentity16), None],
    ],
    [
        [
            Some(Txfm1dSse4::Idct32Low1),
            Some(Txfm1dSse4::Idct32Low8),
            Some(Txfm1dSse4::Idct32Low16),
            Some(Txfm1dSse4::Idct32),
        ],
        [None, None, None, None],
        [Some(Txfm1dSse4::Iidentity32), None, None, None],
    ],
    [
        [
            Some(Txfm1dSse4::Idct64Low1),
            Some(Txfm1dSse4::Idct64Low8),
            Some(Txfm1dSse4::Idct64Low16),
            Some(Txfm1dSse4::Idct64),
        ],
        [None, None, None, None],
        [None, None, None, None],
    ],
];

struct UniversePlanSse4 {
    shift0: i32,
    shift1: i32,
    txfm_size_col: usize,
    txfm_size_row: usize,
    buf_size_w_div4: usize,
    load_w: usize,
    num_h_strips: usize,
    input_stride: isize,
    rect_type: i32,
    row_txfm: Txfm1dSse4,
    col_txfm: Txfm1dSse4,
    ud_flip: i32,
    lr_flip: i32,
}

#[inline]
fn plan_universe_sse4(tx_type: TX_TYPE, tx_size: TX_SIZE, eob: i32) -> Option<UniversePlanSse4> {
    let shift = inv_txfm_shift(tx_size);
    let txw_idx = get_txw_idx(tx_size) as usize;
    let txh_idx = get_txh_idx(tx_size) as usize;
    let txfm_size_col = tx_size_wide[tx_size as usize];
    let txfm_size_row = tx_size_high[tx_size as usize];
    let row_max = AOMMIN(32, txfm_size_row);
    let input_stride = row_max as isize;
    let rect_type = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    let h_tab = hitx_1d_tab[tx_type as usize] as usize;
    let v_tab = vitx_1d_tab[tx_type as usize] as usize;

    let (buf_size_w_div4, load_w, num_h_strips, row_fun_idx, col_fun_idx, ud_flip, lr_flip) =
        match tx_type as i32 {
            DCT_DCT | ADST_DCT | DCT_ADST | ADST_ADST | FLIPADST_DCT | DCT_FLIPADST
            | FLIPADST_FLIPADST | ADST_FLIPADST | FLIPADST_ADST => {
                let (eobx, eoby) = eobx_eoby_scan_default(tx_size, eob);
                let (ud, lr) = flip_cfg(tx_type);
                (
                    (txfm_size_col >> 2) as usize,
                    (((eobx + 8) >> 3) << 3) as usize,
                    (((eoby + 8) >> 3) << 1) as usize,
                    lowbd_txfm_all_1d_zeros_idx[eobx as usize] as usize,
                    lowbd_txfm_all_1d_zeros_idx[eoby as usize] as usize,
                    ud,
                    lr,
                )
            }
            V_DCT | V_ADST | V_FLIPADST => {
                let (_eobx, eoby) = eobx_eoby_scan_v_identity(tx_size, eob);
                let (ud, _lr) = flip_cfg(tx_type);
                let buf_size_w = AOMMIN(32, txfm_size_col);
                (
                    (buf_size_w >> 2) as usize,
                    buf_size_w as usize,
                    (((eoby + 8) >> 3) << 1) as usize,
                    0,
                    lowbd_txfm_all_1d_zeros_idx[eoby as usize] as usize,
                    ud,
                    0,
                )
            }
            H_DCT | H_ADST | H_FLIPADST => {
                let (eobx, _eoby) = eobx_eoby_scan_h_identity(tx_size, eob);
                let (ud, lr) = flip_cfg(tx_type);
                let buf_size_w = AOMMIN(32, txfm_size_col);
                (
                    (buf_size_w >> 2) as usize,
                    (((eobx + 8) >> 3) << 3) as usize,
                    (row_max >> 2) as usize,
                    lowbd_txfm_all_1d_zeros_idx[eobx as usize] as usize,
                    0,
                    ud,
                    lr,
                )
            }
            IDTX => {
                let buf_size_w = AOMMIN(32, txfm_size_col);
                (
                    (buf_size_w >> 2) as usize,
                    buf_size_w as usize,
                    (row_max >> 2) as usize,
                    0,
                    0,
                    0,
                    0,
                )
            }
            _ => {
                debug_assert!(false);
                return None;
            }
        };

    let row_txfm = HIGHBD_TXFM_1D_SSE4[txw_idx][h_tab][row_fun_idx];
    let col_txfm = HIGHBD_TXFM_1D_SSE4[txh_idx][v_tab][col_fun_idx];
    debug_assert!(col_txfm.is_some());
    debug_assert!(row_txfm.is_some());
    Some(UniversePlanSse4 {
        shift0: -i32::from(shift[0]),
        shift1: -i32::from(shift[1]),
        txfm_size_col: txfm_size_col as usize,
        txfm_size_row: txfm_size_row as usize,
        buf_size_w_div4,
        load_w,
        num_h_strips,
        input_stride,
        rect_type,
        row_txfm: row_txfm.unwrap(),
        col_txfm: col_txfm.unwrap(),
        ud_flip,
        lr_flip,
    })
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn stage1_row_txfm_and_transpose_sse4(
    buf0: &mut [__m128i],
    buf1: &mut [__m128i],
    strip_idx: usize,
    plan: &UniversePlanSse4,
    bd: i32,
) {
    if plan.rect_type == 1 || plan.rect_type == -1 {
        round_shift_rect_array_32_in_place_sse4_1(&mut buf0[..plan.load_w], 0, NewInvSqrt2);
    }
    plan.row_txfm.apply(&mut buf0[..plan.txfm_size_col], INV_COS_BIT, 0, bd, plan.shift0);

    let strip_off = strip_idx * 4;
    if plan.lr_flip != 0 {
        for j in 0..plan.buf_size_w_div4 {
            let dst_off = (plan.buf_size_w_div4 - 1 - j) * plan.txfm_size_row + strip_off;
            TRANSPOSE_4X4!(
                buf0[4 * j + 3],
                buf0[4 * j + 2],
                buf0[4 * j + 1],
                buf0[4 * j],
                buf1[dst_off],
                buf1[dst_off + 1],
                buf1[dst_off + 2],
                buf1[dst_off + 3]
            );
        }
    } else {
        for j in 0..plan.buf_size_w_div4 {
            let dst_off = j * plan.txfm_size_row + strip_off;
            TRANSPOSE_4X4!(
                buf0[4 * j],
                buf0[4 * j + 1],
                buf0[4 * j + 2],
                buf0[4 * j + 3],
                buf1[dst_off],
                buf1[dst_off + 1],
                buf1[dst_off + 2],
                buf1[dst_off + 3]
            );
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn stage2_col_txfm_sse4(buf1: &mut [__m128i], plan: &UniversePlanSse4, bd: i32) {
    for i in 0..plan.buf_size_w_div4 {
        let col = &mut buf1[i * plan.txfm_size_row..(i + 1) * plan.txfm_size_row];
        plan.col_txfm.apply(col, INV_COS_BIT, 1, bd, 0);
        round_shift_array_32_in_place_sse4_1(col, plan.shift1);
    }
}

// SAFETY: caller guarantees `input` points to the initialized `min(32, width) x min(32, height)`
// coefficient grid at stride `plan.input_stride`, `output` points to `plan.txfm_size_row`
// initialized readable and writable rows of `plan.txfm_size_col` `u16` pixels spaced by
// `stride` elements (which may be negative) not overlapping `input`, `buf0.len() >=
// plan.txfm_size_col`, and `buf1.len() >= plan.buf_size_w_div4 * plan.txfm_size_row`.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn highbd_inv_txfm2d_universe_with_bufs_sse4(
    input: *const i32,
    output: *mut u16,
    stride: isize,
    plan: &UniversePlanSse4,
    bd: i32,
    buf0: &mut [__m128i],
    buf1: &mut [__m128i],
) {
    for i in 0..plan.num_h_strips {
        load_buffer_32bit_input(input.add(i * 4), plan.input_stride, &mut buf0[..plan.load_w]);
        stage1_row_txfm_and_transpose_sse4(buf0, buf1, i, plan, bd);
    }
    stage2_col_txfm_sse4(buf1, plan, bd);
    for i in 0..(plan.txfm_size_col >> 3) {
        highbd_write_buffer_8xn_sse4_1(
            &buf1[i * plan.txfm_size_row * 2..],
            output.add(8 * i),
            stride,
            plan.ud_flip,
            plan.txfm_size_row,
            bd,
        );
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn core_4x8_sse41(
    buf0: &mut [__m128i; 8],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) -> ([__m128i; 8], i32) {
    let shift = inv_txfm_shift(tx_size);
    let txw_idx = get_txw_idx(tx_size) as usize;
    let txh_idx = get_txh_idx(tx_size) as usize;
    let row_txfm = HIGHBD_TXFM_1D_SSE4[txw_idx][hitx_1d_tab[tx_type as usize] as usize][0];
    let col_txfm = HIGHBD_TXFM_1D_SSE4[txh_idx][vitx_1d_tab[tx_type as usize] as usize][1];
    debug_assert!(col_txfm.is_some());
    debug_assert!(row_txfm.is_some());
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let row_txfm = row_txfm.unwrap();
    let col_txfm = col_txfm.unwrap();

    round_shift_rect_array_32_in_place_sse4_1(buf0, 0, NewInvSqrt2);
    row_txfm.apply(&mut buf0[0..4], INV_COS_BIT, 0, bd, -i32::from(shift[0]));
    row_txfm.apply(&mut buf0[4..8], INV_COS_BIT, 0, bd, -i32::from(shift[0]));

    let mut buf1 = [_mm_setzero_si128(); 8];
    if lr_flip != 0 {
        TRANSPOSE_4X4!(buf0[3], buf0[2], buf0[1], buf0[0], buf1[0], buf1[1], buf1[2], buf1[3]);
        TRANSPOSE_4X4!(buf0[7], buf0[6], buf0[5], buf0[4], buf1[4], buf1[5], buf1[6], buf1[7]);
    } else {
        TRANSPOSE_4X4!(buf0[0], buf0[1], buf0[2], buf0[3], buf1[0], buf1[1], buf1[2], buf1[3]);
        TRANSPOSE_4X4!(buf0[4], buf0[5], buf0[6], buf0[7], buf1[4], buf1[5], buf1[6], buf1[7]);
    }

    col_txfm.apply(&mut buf1, INV_COS_BIT, 1, bd, 0);
    round_shift_array_32_in_place_sse4_1(&mut buf1, -i32::from(shift[1]));
    (buf1, ud_flip)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn core_8x4_sse41(
    buf0: &mut [__m128i; 8],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) -> i32 {
    let shift = inv_txfm_shift(tx_size);
    let txw_idx = get_txw_idx(tx_size) as usize;
    let txh_idx = get_txh_idx(tx_size) as usize;
    let row_txfm = HIGHBD_TXFM_1D_SSE4[txw_idx][hitx_1d_tab[tx_type as usize] as usize][1];
    let col_txfm = HIGHBD_TXFM_1D_SSE4[txh_idx][vitx_1d_tab[tx_type as usize] as usize][0];
    debug_assert!(col_txfm.is_some());
    debug_assert!(row_txfm.is_some());
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let row_txfm = row_txfm.unwrap();
    let col_txfm = col_txfm.unwrap();

    round_shift_rect_array_32_in_place_sse4_1(buf0, 0, NewInvSqrt2);
    row_txfm.apply(buf0, INV_COS_BIT, 0, bd, -i32::from(shift[0]));

    if lr_flip != 0 {
        buf0.reverse();
    }

    for i in 0..2 {
        let cur: &mut [__m128i; 4] = (&mut buf0[i * 4..i * 4 + 4]).try_into().unwrap();
        transpose_32bit_4x4_in_place(cur);
        col_txfm.apply(cur, INV_COS_BIT, 1, bd, 0);
    }
    round_shift_array_32_in_place_sse4_1(buf0, -i32::from(shift[1]));
    ud_flip
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn core_4x16_sse4_1(
    buf0: &mut [__m128i; 16],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) -> ([__m128i; 16], i32) {
    let shift = inv_txfm_shift(tx_size);
    let txw_idx = get_txw_idx(tx_size) as usize;
    let txh_idx = get_txh_idx(tx_size) as usize;
    let row_txfm = HIGHBD_TXFM_1D_SSE4[txw_idx][hitx_1d_tab[tx_type as usize] as usize][0];
    let col_txfm = HIGHBD_TXFM_1D_SSE4[txh_idx][vitx_1d_tab[tx_type as usize] as usize][2];
    debug_assert!(col_txfm.is_some());
    debug_assert!(row_txfm.is_some());
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let row_txfm = row_txfm.unwrap();
    let col_txfm = col_txfm.unwrap();

    for i in 0..4 {
        row_txfm.apply(&mut buf0[i * 4..i * 4 + 4], INV_COS_BIT, 0, bd, -i32::from(shift[0]));
    }

    let mut buf1 = [_mm_setzero_si128(); 16];
    if lr_flip != 0 {
        for j in 0..4 {
            TRANSPOSE_4X4!(
                buf0[4 * j + 3],
                buf0[4 * j + 2],
                buf0[4 * j + 1],
                buf0[4 * j],
                buf1[4 * j],
                buf1[4 * j + 1],
                buf1[4 * j + 2],
                buf1[4 * j + 3]
            );
        }
    } else {
        for j in 0..4 {
            TRANSPOSE_4X4!(
                buf0[4 * j],
                buf0[4 * j + 1],
                buf0[4 * j + 2],
                buf0[4 * j + 3],
                buf1[4 * j],
                buf1[4 * j + 1],
                buf1[4 * j + 2],
                buf1[4 * j + 3]
            );
        }
    }

    col_txfm.apply(&mut buf1, INV_COS_BIT, 1, bd, 0);
    round_shift_array_32_in_place_sse4_1(&mut buf1, -i32::from(shift[1]));
    (buf1, ud_flip)
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn core_16x4_sse4_1(
    buf0: &mut [__m128i; 16],
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) -> i32 {
    let shift = inv_txfm_shift(tx_size);
    let txw_idx = get_txw_idx(tx_size) as usize;
    let txh_idx = get_txh_idx(tx_size) as usize;
    let row_txfm = HIGHBD_TXFM_1D_SSE4[txw_idx][hitx_1d_tab[tx_type as usize] as usize][2];
    let col_txfm = HIGHBD_TXFM_1D_SSE4[txh_idx][vitx_1d_tab[tx_type as usize] as usize][0];
    debug_assert!(col_txfm.is_some());
    debug_assert!(row_txfm.is_some());
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let row_txfm = row_txfm.unwrap();
    let col_txfm = col_txfm.unwrap();

    row_txfm.apply(buf0, INV_COS_BIT, 0, bd, -i32::from(shift[0]));
    if lr_flip != 0 {
        buf0.reverse();
    }

    for i in 0..4 {
        let cur: &mut [__m128i; 4] = (&mut buf0[i * 4..i * 4 + 4]).try_into().unwrap();
        transpose_32bit_4x4_in_place(cur);
        col_txfm.apply(cur, INV_COS_BIT, 1, bd, 0);
    }
    round_shift_array_32_in_place_sse4_1(buf0, -i32::from(shift[1]));
    ud_flip
}

// SAFETY: caller guarantees `input` points to 32 initialized `i32` coefficients
// (4 columns of 8 at stride 8), and `output` points to 8 initialized readable
// and writable rows of 4 `u16` pixels spaced by `stride` elements (which may be
// negative) not overlapping `input`.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn highbd_inv_txfm2d_add_4x8_sse41(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let mut buf0 = [_mm_setzero_si128(); 8];
    load_buffer_32bit_input(input, 8, &mut buf0[0..4]);
    load_buffer_32bit_input(input.add(4), 8, &mut buf0[4..8]);
    let (buf1, ud_flip) = core_4x8_sse41(&mut buf0, tx_type, tx_size, bd);
    highbd_write_buffer_4xn_sse4_1(&buf1, output, stride as isize, ud_flip, 8, bd);
}

// SAFETY: caller guarantees `input` points to 32 initialized `i32` coefficients
// (8 columns of 4 at stride 4), and `output` points to 4 initialized readable
// and writable rows of 8 `u16` pixels spaced by `stride` elements (which may be
// negative) not overlapping `input`.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn highbd_inv_txfm2d_add_8x4_sse41(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let mut buf0 = [_mm_setzero_si128(); 8];
    load_buffer_32bit_input(input, 4, &mut buf0);
    let ud_flip = core_8x4_sse41(&mut buf0, tx_type, tx_size, bd);
    highbd_write_buffer_8xn_sse4_1(&buf0, output, stride as isize, ud_flip, 4, bd);
}

// SAFETY: caller guarantees `input` points to 64 initialized `i32` coefficients
// (4 columns of 16 at stride 16), and `output` points to 16 initialized
// readable and writable rows of 4 `u16` pixels spaced by `stride` elements
// (which may be negative) not overlapping `input`.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn highbd_inv_txfm2d_add_4x16_sse4_1(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let mut buf0 = [_mm_setzero_si128(); 16];
    for i in 0..4 {
        load_buffer_32bit_input(input.add(i * 4), 16, &mut buf0[i * 4..i * 4 + 4]);
    }
    let (buf1, ud_flip) = core_4x16_sse4_1(&mut buf0, tx_type, tx_size, bd);
    highbd_write_buffer_4xn_sse4_1(&buf1, output, stride as isize, ud_flip, 16, bd);
}

// SAFETY: caller guarantees `input` points to 64 initialized `i32` coefficients
// (16 columns of 4 at stride 4), and `output` points to 4 initialized readable
// and writable rows of 16 `u16` pixels spaced by `stride` elements (which may
// be negative) not overlapping `input`.
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn highbd_inv_txfm2d_add_16x4_sse4_1(
    input: *const i32,
    output: *mut u16,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    bd: i32,
) {
    let mut buf0 = [_mm_setzero_si128(); 16];
    load_buffer_32bit_input(input, 4, &mut buf0);
    let ud_flip = core_16x4_sse4_1(&mut buf0, tx_type, tx_size, bd);
    for i in 0..2 {
        highbd_write_buffer_8xn_sse4_1(
            &buf0[i * 8..],
            output.add(8 * i),
            stride as isize,
            ud_flip,
            4,
            bd,
        );
    }
}

// SAFETY: caller guarantees `tx_size` is a valid non-4xN/Nx4 transform size,
// `eob >= 1`, `input` points to the initialized `min(32, width) x min(32, height)`
// coefficient block, and `output` is a `CONVERT_TO_BYTEPTR`-encoded pointer to
// `height` initialized readable and writable rows of `width` `u16` pixels
// spaced by `stride` elements (which may be negative) not overlapping `input`.
#[inline]
#[target_feature(enable = "sse4.1")]
pub unsafe fn av1_highbd_inv_txfm2d_add_universe_sse4_1(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: TX_TYPE,
    tx_size: TX_SIZE,
    eob: i32,
    bd: i32,
) {
    let Some(plan) = plan_universe_sse4(tx_type, tx_size, eob) else {
        return;
    };
    let output = CONVERT_TO_SHORTPTR(output);
    let stride = stride as isize;
    let active_buf1 = plan.buf_size_w_div4 * plan.txfm_size_row;
    let zero = _mm_setzero_si128();
    match active_buf1 {
        16 => {
            let mut buf0 = [zero; 8];
            let mut buf1 = [zero; 16];
            highbd_inv_txfm2d_universe_with_bufs_sse4(
                input, output, stride, &plan, bd, &mut buf0, &mut buf1,
            );
        }
        32 => {
            let mut buf0 = [zero; 16];
            let mut buf1 = [zero; 32];
            highbd_inv_txfm2d_universe_with_bufs_sse4(
                input, output, stride, &plan, bd, &mut buf0, &mut buf1,
            );
        }
        64 => {
            let mut buf0 = [zero; 32];
            let mut buf1 = [zero; 64];
            highbd_inv_txfm2d_universe_with_bufs_sse4(
                input, output, stride, &plan, bd, &mut buf0, &mut buf1,
            );
        }
        128 => {
            let mut buf0 = [zero; 32];
            let mut buf1 = [zero; 128];
            highbd_inv_txfm2d_universe_with_bufs_sse4(
                input, output, stride, &plan, bd, &mut buf0, &mut buf1,
            );
        }
        256 => {
            let mut buf0 = [zero; 64];
            let mut buf1 = [zero; 256];
            highbd_inv_txfm2d_universe_with_bufs_sse4(
                input, output, stride, &plan, bd, &mut buf0, &mut buf1,
            );
        }
        512 => {
            let mut buf0 = [zero; 64];
            let mut buf1 = [zero; 512];
            highbd_inv_txfm2d_universe_with_bufs_sse4(
                input, output, stride, &plan, bd, &mut buf0, &mut buf1,
            );
        }
        _ => {
            let mut buf0 = [zero; 64];
            let mut buf1 = [zero; 64 * 16];
            highbd_inv_txfm2d_universe_with_bufs_sse4(
                input, output, stride, &plan, bd, &mut buf0, &mut buf1,
            );
        }
    }
}

// SAFETY: caller guarantees `txfm_param` points to an initialized `TxfmParam`
// with valid `tx_size`, `tx_type`, `tx_set_type`, `bd`, `lossless`, and
// `eob >= 1`; `input` points to the initialized `min(32, width) x min(32, height)`
// coefficient block; and `dest` is a `CONVERT_TO_BYTEPTR`-encoded pointer to
// `height` initialized readable and writable rows of `width` `u16` pixels
// spaced by `stride` elements (which may be negative) not overlapping `input`.
#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_highbd_inv_txfm_add_sse4_1(
    input: *const tran_low_t,
    dest: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    let param = &*txfm_param;
    debug_assert!(av1_ext_tx_used[param.tx_set_type as usize][param.tx_type as usize] != 0);
    let tx_size: TX_SIZE = param.tx_size;
    let tx_type: TX_TYPE = param.tx_type;
    let bd: i32 = param.bd;
    match tx_size as i32 {
        TX_8X8 => match tx_type as i32 {
            IDTX | H_DCT | H_ADST | H_FLIPADST | V_DCT | V_ADST | V_FLIPADST => {
                av1_highbd_inv_txfm2d_add_universe_sse4_1(
                    input, dest, stride, tx_type, tx_size, param.eob, bd,
                );
            }
            _ => {
                av1_inv_txfm2d_add_8x8_sse4_1(
                    cast_to_int32(input),
                    CONVERT_TO_SHORTPTR(dest),
                    stride,
                    tx_type,
                    bd,
                );
            }
        },
        TX_4X8 => {
            highbd_inv_txfm2d_add_4x8_sse41(
                input,
                CONVERT_TO_SHORTPTR(dest),
                stride,
                tx_type,
                tx_size,
                bd,
            );
        }
        TX_8X4 => {
            highbd_inv_txfm2d_add_8x4_sse41(
                input,
                CONVERT_TO_SHORTPTR(dest),
                stride,
                tx_type,
                tx_size,
                bd,
            );
        }
        TX_4X4 => {
            if param.lossless != 0 {
                debug_assert!(tx_type as i32 == DCT_DCT);
                av1_highbd_iwht4x4_add(input, dest, stride, param.eob, bd);
                return;
            }
            av1_inv_txfm2d_add_4x4_sse4_1(
                cast_to_int32(input),
                CONVERT_TO_SHORTPTR(dest),
                stride,
                tx_type,
                bd,
            );
        }
        TX_16X4 => {
            highbd_inv_txfm2d_add_16x4_sse4_1(
                input,
                CONVERT_TO_SHORTPTR(dest),
                stride,
                tx_type,
                tx_size,
                bd,
            );
        }
        TX_4X16 => {
            highbd_inv_txfm2d_add_4x16_sse4_1(
                input,
                CONVERT_TO_SHORTPTR(dest),
                stride,
                tx_type,
                tx_size,
                bd,
            );
        }
        _ => {
            av1_highbd_inv_txfm2d_add_universe_sse4_1(
                input, dest, stride, tx_type, tx_size, param.eob, bd,
            );
        }
    }
}
