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

// Translated from upstream/aom/av1/encoder/x86/highbd_fwd_txfm_avx2.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -mavx2. Function
// names, helper structure, comments, constants, and intrinsic sequences follow
// the original; every function carries `#[target_feature(enable = "avx2")]`.
// The straight-line function bodies were transliterated with statement-
// rewriting scripts (not C2Rust) and then compared with the C function by
// function: identifiers, constants and operators in order (ADR 0058).
//
// Translation notes:
// - All 1D transforms, transposes, rounding shifts, and 2D transform pipelines
//   are safe `#[target_feature(enable = "avx2")]` functions over fixed-size
//   arrays and slices. Raw-pointer loads/stores are confined to the thin
//   load/store helpers and the six `pub unsafe extern "C-unwind"` RTCD entry
//   points.
// - Run-time shift counts (`_mm256_srai_epi32(x, bit)`,
//   `_mm256_slli_epi32(x, shift)` with an `int` or `int8_t` count) are
//   translated with the count-register intrinsics
//   (`_mm256_sra_epi32(x, _mm_cvtsi32_si128(bit as i32))`,
//   `_mm256_sll_epi32`). GCC and Clang emit exactly these instructions for a
//   non-constant count, the count is the C integer promotion of the argument
//   zero-extended by MOVD, and counts above 31 saturate identically, so the
//   result is bit-identical for every count. Constant counts keep the
//   immediate intrinsic with a const generic, as do the immediates of
//   `_mm256_permute2f128_si256` and `_mm256_extractf128_si256`.
// - btf_32_avx2_type0 and btf_32_type0_avx2_new stay macros (macro_rules)
//   because out0 and out1 are assignment targets; the expansion evaluates every
//   argument where the C macro names it.
#![allow(clippy::all)]

use core::arch::x86_64::*;

use crate::av1::common::av1_txfm::{cospi_slice, flip_cfg, get_txh_idx, get_txw_idx};
use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::encoder::av1_fwd_txfm2d::{
    av1_fwd_cos_bit_col, av1_fwd_cos_bit_row, av1_fwd_txfm_shift_ls,
};
use crate::simd::aom_dsp__x86__txfm_common_avx2::round_shift_rect_slice_32_avx2;
use crate::simd::aom_dsp__x86__txfm_common_sse2::mm_reverse_epi16;

// From aom_dsp/txfm_common.h and av1/common/enums.h.
pub type TX_TYPE = u8;
const DCT_DCT: TX_TYPE = 0;
const TX_TYPES: usize = 16;

type TX_SIZE = u8;
const TX_8X8: TX_SIZE = 1;
const TX_16X16: TX_SIZE = 2;
const TX_32X32: TX_SIZE = 3;
const TX_64X64: TX_SIZE = 4;
const TX_8X16: TX_SIZE = 7;
const TX_16X8: TX_SIZE = 8;

// From av1/common/av1_txfm.h.
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;

#[derive(Copy, Clone)]
enum Txfm1dKind {
    Dct,
    Adst,
    Idtx,
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_rows_8x8_core_avx2(mut load_row: impl FnMut(isize) -> __m128i) -> [__m128i; 8] {
    [
        load_row(0),
        load_row(1),
        load_row(2),
        load_row(3),
        load_row(4),
        load_row(5),
        load_row(6),
        load_row(7),
    ]
}

#[inline]
#[target_feature(enable = "avx2")]
fn convert_buffer_8x8_avx2(
    rows: [__m128i; 8],
    flipud: i32,
    fliplr: i32,
    shift: i32,
) -> [__m256i; 8] {
    let ordered = if flipud == 0 {
        rows
    } else {
        [
            rows[7], rows[6], rows[5], rows[4], rows[3], rows[2], rows[1], rows[0],
        ]
    };
    let mut out = [_mm256_setzero_si256(); 8];
    let shift_v = _mm_cvtsi32_si128(shift);
    for i in 0..8 {
        let v = if fliplr == 0 {
            _mm256_cvtepi16_epi32(ordered[i])
        } else {
            _mm256_cvtepi16_epi32(mm_reverse_epi16(ordered[i]))
        };
        out[i] = _mm256_sll_epi32(v, shift_v);
    }
    out
}

#[inline]
#[target_feature(enable = "avx2")]
fn col_txfm_8x8_rounding(in_: &mut [__m256i], shift: i32) {
    let rounding = _mm256_set1_epi32(1 << (shift - 1));
    let shift_v = _mm_cvtsi32_si128(shift);
    for v in in_[..8].iter_mut() {
        *v = _mm256_sra_epi32(_mm256_add_epi32(*v, rounding), shift_v);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_rows_16xn_core_avx2<const H: usize>(
    flipud: i32,
    mut load_row: impl FnMut(isize) -> __m256i,
) -> [__m256i; H] {
    let mut out1 = [_mm256_setzero_si256(); H];
    if flipud == 0 {
        for i in 0..H {
            out1[i] = load_row(i as isize);
        }
    } else {
        for i in 0..H {
            out1[H - 1 - i] = load_row(i as isize);
        }
    }
    out1
}

#[inline]
#[target_feature(enable = "avx2")]
fn unpack_rows_16xn_avx2<const H: usize>(
    raw: &[__m256i; H],
    out: &mut [__m256i],
    out_off: usize,
    outstride: usize,
    fliplr: i32,
) {
    if fliplr == 0 {
        for i in 0..H {
            out[out_off + i * outstride] = _mm256_cvtepi16_epi32(_mm256_castsi256_si128(raw[i]));
            out[out_off + i * outstride + 1] =
                _mm256_cvtepi16_epi32(_mm256_extractf128_si256::<1>(raw[i]));
        }
    } else {
        for i in 0..H {
            out[out_off + i * outstride + 1] =
                _mm256_cvtepi16_epi32(mm_reverse_epi16(_mm256_castsi256_si128(raw[i])));
            out[out_off + i * outstride] =
                _mm256_cvtepi16_epi32(mm_reverse_epi16(_mm256_extractf128_si256::<1>(raw[i])));
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm_transpose_8x8_avx2(
    in_: &[__m256i],
    in_off: usize,
    instride: usize,
    out: &mut [__m256i],
    out_off: usize,
    outstride: usize,
) {
    let u0 = _mm256_unpacklo_epi32(in_[in_off], in_[in_off + instride]);
    let u1 = _mm256_unpackhi_epi32(in_[in_off], in_[in_off + instride]);

    let u2 = _mm256_unpacklo_epi32(in_[in_off + 2 * instride], in_[in_off + 3 * instride]);
    let u3 = _mm256_unpackhi_epi32(in_[in_off + 2 * instride], in_[in_off + 3 * instride]);

    let u4 = _mm256_unpacklo_epi32(in_[in_off + 4 * instride], in_[in_off + 5 * instride]);
    let u5 = _mm256_unpackhi_epi32(in_[in_off + 4 * instride], in_[in_off + 5 * instride]);

    let u6 = _mm256_unpacklo_epi32(in_[in_off + 6 * instride], in_[in_off + 7 * instride]);
    let u7 = _mm256_unpackhi_epi32(in_[in_off + 6 * instride], in_[in_off + 7 * instride]);

    let x0 = _mm256_unpacklo_epi64(u0, u2);
    let x1 = _mm256_unpacklo_epi64(u4, u6);
    out[out_off] = _mm256_permute2f128_si256::<0x20>(x0, x1);
    out[out_off + 4 * outstride] = _mm256_permute2f128_si256::<0x31>(x0, x1);

    let x0 = _mm256_unpackhi_epi64(u0, u2);
    let x1 = _mm256_unpackhi_epi64(u4, u6);
    out[out_off + outstride] = _mm256_permute2f128_si256::<0x20>(x0, x1);
    out[out_off + 5 * outstride] = _mm256_permute2f128_si256::<0x31>(x0, x1);

    let x0 = _mm256_unpacklo_epi64(u1, u3);
    let x1 = _mm256_unpacklo_epi64(u5, u7);
    out[out_off + 2 * outstride] = _mm256_permute2f128_si256::<0x20>(x0, x1);
    out[out_off + 6 * outstride] = _mm256_permute2f128_si256::<0x31>(x0, x1);

    let x0 = _mm256_unpackhi_epi64(u1, u3);
    let x1 = _mm256_unpackhi_epi64(u5, u7);
    out[out_off + 3 * outstride] = _mm256_permute2f128_si256::<0x20>(x0, x1);
    out[out_off + 7 * outstride] = _mm256_permute2f128_si256::<0x31>(x0, x1);
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_32_8xn_avx2(
    in_: &mut [__m256i],
    off: usize,
    size: usize,
    mut bit: i32,
    stride: usize,
) {
    if bit < 0 {
        bit = -bit;
        let round = _mm256_set1_epi32(1 << (bit - 1));
        let shift = _mm_cvtsi32_si128(bit);
        for i in 0..size {
            let idx = off + stride * i;
            in_[idx] = _mm256_sra_epi32(_mm256_add_epi32(in_[idx], round), shift);
        }
    } else if bit > 0 {
        let shift = _mm_cvtsi32_si128(bit);
        for i in 0..size {
            let idx = off + stride * i;
            in_[idx] = _mm256_sll_epi32(in_[idx], shift);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_round_shift_32_avx2(v: __m256i, bit: i32) -> __m256i {
    let round = _mm256_set1_epi32(1 << (bit - 1));
    _mm256_sra_epi32(_mm256_add_epi32(v, round), _mm_cvtsi32_si128(bit))
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_buffer_core_avx2(in_: &[__m256i], mut store_row: impl FnMut(isize, __m256i)) {
    for (i, &v) in in_.iter().enumerate() {
        store_row(i as isize, v);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm_transpose_16x16_avx2(in_: &[__m256i; 32], out: &mut [__m256i; 32]) {
    fwd_txfm_transpose_8x8_avx2(in_, 0, 2, out, 0, 2);
    fwd_txfm_transpose_8x8_avx2(in_, 1, 2, out, 16, 2);
    fwd_txfm_transpose_8x8_avx2(in_, 16, 2, out, 1, 2);
    fwd_txfm_transpose_8x8_avx2(in_, 17, 2, out, 17, 2);
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_half_btf_avx2(
    w0: __m256i,
    n0: __m256i,
    w1: __m256i,
    n1: __m256i,
    rounding: __m256i,
    bit: i32,
) -> __m256i {
    let x = _mm256_mullo_epi32(w0, n0);
    let y = _mm256_mullo_epi32(w1, n1);
    let x = _mm256_add_epi32(x, y);
    let x = _mm256_add_epi32(x, rounding);
    // _mm256_srai_epi32(x, bit) with a run-time count.
    _mm256_sra_epi32(x, _mm_cvtsi32_si128(bit))
}

macro_rules! btf_32_avx2_type0 {
    ($w0:expr, $w1:expr, $in0:expr, $in1:expr, $out0:expr, $out1:expr, $bit:expr) => {{
        let ww0: __m256i = _mm256_set1_epi32($w0);
        let ww1: __m256i = _mm256_set1_epi32($w1);
        let in0_w0: __m256i = _mm256_mullo_epi32($in0, ww0);
        let in1_w1: __m256i = _mm256_mullo_epi32($in1, ww1);
        $out0 = btf_round_shift_32_avx2(_mm256_add_epi32(in0_w0, in1_w1), ($bit) as i32);
        let in0_w1: __m256i = _mm256_mullo_epi32($in0, ww1);
        let in1_w0: __m256i = _mm256_mullo_epi32($in1, ww0);
        $out1 = btf_round_shift_32_avx2(_mm256_sub_epi32(in0_w1, in1_w0), ($bit) as i32);
    }};
}

macro_rules! btf_32_type0_avx2_new {
    ($ww0:expr, $ww1:expr, $in0:expr, $in1:expr, $out0:expr, $out1:expr, $r:expr, $bit:expr) => {{
        let in0_w0: __m256i = _mm256_mullo_epi32($in0, $ww0);
        let in1_w1: __m256i = _mm256_mullo_epi32($in1, $ww1);
        $out0 = _mm256_add_epi32(in0_w0, in1_w1);
        $out0 = _mm256_add_epi32($out0, $r);
        // _mm256_srai_epi32(out0, bit) with a run-time count.
        $out0 = _mm256_sra_epi32($out0, _mm_cvtsi32_si128(($bit) as i32));
        let in0_w1: __m256i = _mm256_mullo_epi32($in0, $ww1);
        let in1_w0: __m256i = _mm256_mullo_epi32($in1, $ww0);
        $out1 = _mm256_sub_epi32(in0_w1, in1_w0);
        $out1 = _mm256_add_epi32($out1, $r);
        // _mm256_srai_epi32(out1, bit) with a run-time count.
        $out1 = _mm256_sra_epi32($out1, _mm_cvtsi32_si128(($bit) as i32));
    }};
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct8_avx2(in_: &[__m256i], out: &mut [__m256i], bit: i8, col_num: usize, outstride: usize) {
    let cospi = cospi_slice(bit as i32);
    let cospi32: __m256i = _mm256_set1_epi32(cospi[32]);
    let cospim32: __m256i = _mm256_set1_epi32(-cospi[32]);
    let cospi48: __m256i = _mm256_set1_epi32(cospi[48]);
    let cospi16: __m256i = _mm256_set1_epi32(cospi[16]);
    let cospi56: __m256i = _mm256_set1_epi32(cospi[56]);
    let cospi8: __m256i = _mm256_set1_epi32(cospi[8]);
    let cospi24: __m256i = _mm256_set1_epi32(cospi[24]);
    let cospi40: __m256i = _mm256_set1_epi32(cospi[40]);
    let rnding: __m256i = _mm256_set1_epi32(1 << (bit - 1));
    let mut u = [_mm256_setzero_si256(); 8];
    let mut v = [_mm256_setzero_si256(); 8];
    let mut col: usize = 0;
    while col < col_num {
        u[0] = _mm256_add_epi32(in_[0 * col_num + col],
                                     in_[7 * col_num + col]);
        v[7] = _mm256_sub_epi32(in_[0 * col_num + col],
                                     in_[7 * col_num + col]);
        u[1] = _mm256_add_epi32(in_[1 * col_num + col],
                                     in_[6 * col_num + col]);
        u[6] = _mm256_sub_epi32(in_[1 * col_num + col],
                                     in_[6 * col_num + col]);
        u[2] = _mm256_add_epi32(in_[2 * col_num + col],
                                     in_[5 * col_num + col]);
        u[5] = _mm256_sub_epi32(in_[2 * col_num + col],
                                     in_[5 * col_num + col]);
        u[3] = _mm256_add_epi32(in_[3 * col_num + col],
                                     in_[4 * col_num + col]);
        v[4] = _mm256_sub_epi32(in_[3 * col_num + col],
                                     in_[4 * col_num + col]);
        v[0] = _mm256_add_epi32(u[0], u[3]);
        v[3] = _mm256_sub_epi32(u[0], u[3]);
        v[1] = _mm256_add_epi32(u[1], u[2]);
        v[2] = _mm256_sub_epi32(u[1], u[2]);

        v[5] = _mm256_mullo_epi32(u[5], cospim32);
        v[6] = _mm256_mullo_epi32(u[6], cospi32);
        v[5] = _mm256_add_epi32(v[5], v[6]);
        v[5] = _mm256_add_epi32(v[5], rnding);
        v[5] = _mm256_sra_epi32(v[5], _mm_cvtsi32_si128(bit as i32));

        u[0] = _mm256_mullo_epi32(u[5], cospi32);
        v[6] = _mm256_mullo_epi32(u[6], cospim32);
        v[6] = _mm256_sub_epi32(u[0], v[6]);
        v[6] = _mm256_add_epi32(v[6], rnding);
        v[6] = _mm256_sra_epi32(v[6], _mm_cvtsi32_si128(bit as i32));

        // stage 3
        // type 0
        v[0] = _mm256_mullo_epi32(v[0], cospi32);
        v[1] = _mm256_mullo_epi32(v[1], cospi32);
        u[0] = _mm256_add_epi32(v[0], v[1]);
        u[0] = _mm256_add_epi32(u[0], rnding);
        u[0] = _mm256_sra_epi32(u[0], _mm_cvtsi32_si128(bit as i32));

        u[1] = _mm256_sub_epi32(v[0], v[1]);
        u[1] = _mm256_add_epi32(u[1], rnding);
        u[1] = _mm256_sra_epi32(u[1], _mm_cvtsi32_si128(bit as i32));

        // type 1
        v[0] = _mm256_mullo_epi32(v[2], cospi48);
        v[1] = _mm256_mullo_epi32(v[3], cospi16);
        u[2] = _mm256_add_epi32(v[0], v[1]);
        u[2] = _mm256_add_epi32(u[2], rnding);
        u[2] = _mm256_sra_epi32(u[2], _mm_cvtsi32_si128(bit as i32));

        v[0] = _mm256_mullo_epi32(v[2], cospi16);
        v[1] = _mm256_mullo_epi32(v[3], cospi48);
        u[3] = _mm256_sub_epi32(v[1], v[0]);
        u[3] = _mm256_add_epi32(u[3], rnding);
        u[3] = _mm256_sra_epi32(u[3], _mm_cvtsi32_si128(bit as i32));

        u[4] = _mm256_add_epi32(v[4], v[5]);
        u[5] = _mm256_sub_epi32(v[4], v[5]);
        u[6] = _mm256_sub_epi32(v[7], v[6]);
        u[7] = _mm256_add_epi32(v[7], v[6]);

        // stage 4
        // stage 5
        v[0] = _mm256_mullo_epi32(u[4], cospi56);
        v[1] = _mm256_mullo_epi32(u[7], cospi8);
        v[0] = _mm256_add_epi32(v[0], v[1]);
        v[0] = _mm256_add_epi32(v[0], rnding);
        out[1 * outstride + col] =
            _mm256_sra_epi32(v[0], _mm_cvtsi32_si128(bit as i32));  // buf0[4]

        v[0] = _mm256_mullo_epi32(u[4], cospi8);
        v[1] = _mm256_mullo_epi32(u[7], cospi56);
        v[0] = _mm256_sub_epi32(v[1], v[0]);
        v[0] = _mm256_add_epi32(v[0], rnding);
        out[7 * outstride + col] =
            _mm256_sra_epi32(v[0], _mm_cvtsi32_si128(bit as i32));  // buf0[7]

        v[0] = _mm256_mullo_epi32(u[5], cospi24);
        v[1] = _mm256_mullo_epi32(u[6], cospi40);
        v[0] = _mm256_add_epi32(v[0], v[1]);
        v[0] = _mm256_add_epi32(v[0], rnding);
        out[5 * outstride + col] =
            _mm256_sra_epi32(v[0], _mm_cvtsi32_si128(bit as i32));  // buf0[5]

        v[0] = _mm256_mullo_epi32(u[5], cospi40);
        v[1] = _mm256_mullo_epi32(u[6], cospi24);
        v[0] = _mm256_sub_epi32(v[1], v[0]);
        v[0] = _mm256_add_epi32(v[0], rnding);
        out[3 * outstride + col] =
            _mm256_sra_epi32(v[0], _mm_cvtsi32_si128(bit as i32));  // buf0[6]

        out[0 * outstride + col] = u[0];  // buf0[0]
        out[4 * outstride + col] = u[1];  // buf0[1]
        out[2 * outstride + col] = u[2];  // buf0[2]
        out[6 * outstride + col] = u[3];  // buf0[3]
        col += 1;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fadst8_avx2(in_: &[__m256i], out: &mut [__m256i], bit: i8, col_num: usize, outstride: usize) {
    let cospi = cospi_slice(bit as i32);
    let cospi32: __m256i = _mm256_set1_epi32(cospi[32]);
    let cospi16: __m256i = _mm256_set1_epi32(cospi[16]);
    let cospim16: __m256i = _mm256_set1_epi32(-cospi[16]);
    let cospi48: __m256i = _mm256_set1_epi32(cospi[48]);
    let cospim48: __m256i = _mm256_set1_epi32(-cospi[48]);
    let cospi4: __m256i = _mm256_set1_epi32(cospi[4]);
    let cospim4: __m256i = _mm256_set1_epi32(-cospi[4]);
    let cospi60: __m256i = _mm256_set1_epi32(cospi[60]);
    let cospi20: __m256i = _mm256_set1_epi32(cospi[20]);
    let cospim20: __m256i = _mm256_set1_epi32(-cospi[20]);
    let cospi44: __m256i = _mm256_set1_epi32(cospi[44]);
    let cospi28: __m256i = _mm256_set1_epi32(cospi[28]);
    let cospi36: __m256i = _mm256_set1_epi32(cospi[36]);
    let cospim36: __m256i = _mm256_set1_epi32(-cospi[36]);
    let cospi52: __m256i = _mm256_set1_epi32(cospi[52]);
    let cospim52: __m256i = _mm256_set1_epi32(-cospi[52]);
    let cospi12: __m256i = _mm256_set1_epi32(cospi[12]);
    let rnding: __m256i = _mm256_set1_epi32(1 << (bit - 1));
    let zero: __m256i = _mm256_setzero_si256();
    let mut u0: __m256i;
    let mut u1: __m256i;
    let mut u2: __m256i;
    let mut u3: __m256i;
    let mut u4: __m256i;
    let mut u5: __m256i;
    let mut u6: __m256i;
    let mut u7: __m256i;
    let mut v0: __m256i;
    let mut v1: __m256i;
    let mut v2: __m256i;
    let mut v3: __m256i;
    let mut v4: __m256i;
    let mut v5: __m256i;
    let mut v6: __m256i;
    let mut v7: __m256i;
    let mut x: __m256i;
    let mut y: __m256i;
    let mut col: usize = 0;
    while col < col_num {
        u0 = in_[0 * col_num + col];
        u1 = _mm256_sub_epi32(zero, in_[7 * col_num + col]);
        u2 = _mm256_sub_epi32(zero, in_[3 * col_num + col]);
        u3 = in_[4 * col_num + col];
        u4 = _mm256_sub_epi32(zero, in_[1 * col_num + col]);
        u5 = in_[6 * col_num + col];
        u6 = in_[2 * col_num + col];
        u7 = _mm256_sub_epi32(zero, in_[5 * col_num + col]);

        // stage 2
        v0 = u0;
        v1 = u1;

        x = _mm256_mullo_epi32(u2, cospi32);
        y = _mm256_mullo_epi32(u3, cospi32);
        v2 = _mm256_add_epi32(x, y);
        v2 = _mm256_add_epi32(v2, rnding);
        v2 = _mm256_sra_epi32(v2, _mm_cvtsi32_si128(bit as i32));

        v3 = _mm256_sub_epi32(x, y);
        v3 = _mm256_add_epi32(v3, rnding);
        v3 = _mm256_sra_epi32(v3, _mm_cvtsi32_si128(bit as i32));

        v4 = u4;
        v5 = u5;

        x = _mm256_mullo_epi32(u6, cospi32);
        y = _mm256_mullo_epi32(u7, cospi32);
        v6 = _mm256_add_epi32(x, y);
        v6 = _mm256_add_epi32(v6, rnding);
        v6 = _mm256_sra_epi32(v6, _mm_cvtsi32_si128(bit as i32));

        v7 = _mm256_sub_epi32(x, y);
        v7 = _mm256_add_epi32(v7, rnding);
        v7 = _mm256_sra_epi32(v7, _mm_cvtsi32_si128(bit as i32));

        // stage 3
        u0 = _mm256_add_epi32(v0, v2);
        u1 = _mm256_add_epi32(v1, v3);
        u2 = _mm256_sub_epi32(v0, v2);
        u3 = _mm256_sub_epi32(v1, v3);
        u4 = _mm256_add_epi32(v4, v6);
        u5 = _mm256_add_epi32(v5, v7);
        u6 = _mm256_sub_epi32(v4, v6);
        u7 = _mm256_sub_epi32(v5, v7);

        // stage 4
        v0 = u0;
        v1 = u1;
        v2 = u2;
        v3 = u3;

        x = _mm256_mullo_epi32(u4, cospi16);
        y = _mm256_mullo_epi32(u5, cospi48);
        v4 = _mm256_add_epi32(x, y);
        v4 = _mm256_add_epi32(v4, rnding);
        v4 = _mm256_sra_epi32(v4, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u4, cospi48);
        y = _mm256_mullo_epi32(u5, cospim16);
        v5 = _mm256_add_epi32(x, y);
        v5 = _mm256_add_epi32(v5, rnding);
        v5 = _mm256_sra_epi32(v5, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u6, cospim48);
        y = _mm256_mullo_epi32(u7, cospi16);
        v6 = _mm256_add_epi32(x, y);
        v6 = _mm256_add_epi32(v6, rnding);
        v6 = _mm256_sra_epi32(v6, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u6, cospi16);
        y = _mm256_mullo_epi32(u7, cospi48);
        v7 = _mm256_add_epi32(x, y);
        v7 = _mm256_add_epi32(v7, rnding);
        v7 = _mm256_sra_epi32(v7, _mm_cvtsi32_si128(bit as i32));

        // stage 5
        u0 = _mm256_add_epi32(v0, v4);
        u1 = _mm256_add_epi32(v1, v5);
        u2 = _mm256_add_epi32(v2, v6);
        u3 = _mm256_add_epi32(v3, v7);
        u4 = _mm256_sub_epi32(v0, v4);
        u5 = _mm256_sub_epi32(v1, v5);
        u6 = _mm256_sub_epi32(v2, v6);
        u7 = _mm256_sub_epi32(v3, v7);

        // stage 6
        x = _mm256_mullo_epi32(u0, cospi4);
        y = _mm256_mullo_epi32(u1, cospi60);
        v0 = _mm256_add_epi32(x, y);
        v0 = _mm256_add_epi32(v0, rnding);
        v0 = _mm256_sra_epi32(v0, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u0, cospi60);
        y = _mm256_mullo_epi32(u1, cospim4);
        v1 = _mm256_add_epi32(x, y);
        v1 = _mm256_add_epi32(v1, rnding);
        v1 = _mm256_sra_epi32(v1, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u2, cospi20);
        y = _mm256_mullo_epi32(u3, cospi44);
        v2 = _mm256_add_epi32(x, y);
        v2 = _mm256_add_epi32(v2, rnding);
        v2 = _mm256_sra_epi32(v2, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u2, cospi44);
        y = _mm256_mullo_epi32(u3, cospim20);
        v3 = _mm256_add_epi32(x, y);
        v3 = _mm256_add_epi32(v3, rnding);
        v3 = _mm256_sra_epi32(v3, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u4, cospi36);
        y = _mm256_mullo_epi32(u5, cospi28);
        v4 = _mm256_add_epi32(x, y);
        v4 = _mm256_add_epi32(v4, rnding);
        v4 = _mm256_sra_epi32(v4, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u4, cospi28);
        y = _mm256_mullo_epi32(u5, cospim36);
        v5 = _mm256_add_epi32(x, y);
        v5 = _mm256_add_epi32(v5, rnding);
        v5 = _mm256_sra_epi32(v5, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u6, cospi52);
        y = _mm256_mullo_epi32(u7, cospi12);
        v6 = _mm256_add_epi32(x, y);
        v6 = _mm256_add_epi32(v6, rnding);
        v6 = _mm256_sra_epi32(v6, _mm_cvtsi32_si128(bit as i32));

        x = _mm256_mullo_epi32(u6, cospi12);
        y = _mm256_mullo_epi32(u7, cospim52);
        v7 = _mm256_add_epi32(x, y);
        v7 = _mm256_add_epi32(v7, rnding);
        v7 = _mm256_sra_epi32(v7, _mm_cvtsi32_si128(bit as i32));

        // stage 7
        out[0 * outstride + col] = v1;
        out[1 * outstride + col] = v6;
        out[2 * outstride + col] = v3;
        out[3 * outstride + col] = v4;
        out[4 * outstride + col] = v5;
        out[5 * outstride + col] = v2;
        out[6 * outstride + col] = v7;
        out[7 * outstride + col] = v0;
        col += 1;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn idtx8_avx2(in_: &[__m256i], out: &mut [__m256i], bit: i8, col_num: usize, outstride: usize) {
    let _ = (bit, outstride);
    let num_iters = 8 * col_num;
    for i in 0..num_iters {
        out[i] = _mm256_add_epi32(in_[i], in_[i]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn apply_txfm8_avx2(
    kind: Txfm1dKind,
    in_: &[__m256i],
    out: &mut [__m256i],
    bit: i8,
    col_num: usize,
    outstride: usize,
) {
    match kind {
        Txfm1dKind::Dct => fdct8_avx2(in_, out, bit, col_num, outstride),
        Txfm1dKind::Adst => fadst8_avx2(in_, out, bit, col_num, outstride),
        Txfm1dKind::Idtx => idtx8_avx2(in_, out, bit, col_num, outstride),
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_8x8_safe_avx2(
    rows: [__m128i; 8],
    tx_type: TX_TYPE,
    shift0: i32,
    shift1: i32,
) -> Option<[__m256i; 8]> {
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return None;
    }
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let txw_idx = get_txw_idx(TX_8X8) as usize;
    let txh_idx = get_txh_idx(TX_8X8) as usize;
    let col_bit = av1_fwd_cos_bit_col[txw_idx][txh_idx];
    let row_bit = av1_fwd_cos_bit_row[txw_idx][txh_idx];
    let col_kind = col_highbd_txfm8x8_arr[tx_type as usize].unwrap();
    let row_kind = row_highbd_txfm8x8_arr[tx_type as usize].unwrap();

    let mut in_ = convert_buffer_8x8_avx2(rows, ud_flip, lr_flip, shift0);
    let mut out = [_mm256_setzero_si256(); 8];
    apply_txfm8_avx2(col_kind, &in_, &mut out, col_bit, 1, 1);
    col_txfm_8x8_rounding(&mut out, -shift1);
    fwd_txfm_transpose_8x8_avx2(&out, 0, 1, &mut in_, 0, 1);
    apply_txfm8_avx2(row_kind, &in_, &mut out, row_bit, 1, 1);
    Some(out)
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_8x8_entry_avx2(
    tx_type: TX_TYPE,
    shifts: [i32; 2],
    load_row: impl FnMut(isize) -> __m128i,
    store_row: impl FnMut(isize, __m256i),
) {
    let rows = load_rows_8x8_core_avx2(load_row);
    if let Some(out) = fwd_txfm2d_8x8_safe_avx2(rows, tx_type, shifts[0], shifts[1]) {
        store_buffer_core_avx2(&out, store_row);
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x8_avx2(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: caller guarantees `input` has 8 rows of 8 initialized `i16` values (each
    // row 16-byte aligned, spaced by `stride`), and `coeff` is 32-byte aligned with 64
    // writable `i32` slots. `av1_fwd_txfm_shift_ls[TX_8X8]` points to a static `[i8; 3]`.
    let shift = av1_fwd_txfm_shift_ls[TX_8X8 as usize];
    fwd_txfm2d_8x8_entry_avx2(
        tx_type,
        [*shift.add(0) as i32, *shift.add(1) as i32],
        |r| _mm_load_si128(input.offset(r * stride as isize) as *const __m128i),
        |i, v| _mm256_store_si256(coeff.offset(i * 8) as *mut __m256i, v),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct16_avx2(in_: &[__m256i], out: &mut [__m256i], bit: i8, col_num: usize, outstride: usize) {
    let cospi = cospi_slice(bit as i32);
    let cospi32: __m256i = _mm256_set1_epi32(cospi[32]);
    let cospim32: __m256i = _mm256_set1_epi32(-cospi[32]);
    let cospi48: __m256i = _mm256_set1_epi32(cospi[48]);
    let cospi16: __m256i = _mm256_set1_epi32(cospi[16]);
    let cospim48: __m256i = _mm256_set1_epi32(-cospi[48]);
    let cospim16: __m256i = _mm256_set1_epi32(-cospi[16]);
    let cospi56: __m256i = _mm256_set1_epi32(cospi[56]);
    let cospi8: __m256i = _mm256_set1_epi32(cospi[8]);
    let cospi24: __m256i = _mm256_set1_epi32(cospi[24]);
    let cospi40: __m256i = _mm256_set1_epi32(cospi[40]);
    let cospi60: __m256i = _mm256_set1_epi32(cospi[60]);
    let cospi4: __m256i = _mm256_set1_epi32(cospi[4]);
    let cospi28: __m256i = _mm256_set1_epi32(cospi[28]);
    let cospi36: __m256i = _mm256_set1_epi32(cospi[36]);
    let cospi44: __m256i = _mm256_set1_epi32(cospi[44]);
    let cospi20: __m256i = _mm256_set1_epi32(cospi[20]);
    let cospi12: __m256i = _mm256_set1_epi32(cospi[12]);
    let cospi52: __m256i = _mm256_set1_epi32(cospi[52]);
    let rnding: __m256i = _mm256_set1_epi32(1 << (bit - 1));
    let mut u = [_mm256_setzero_si256(); 16];
    let mut v = [_mm256_setzero_si256(); 16];
    let mut x: __m256i;
    let mut col: usize;

    // Calculate the column 0, 1, 2, 3
    col = 0;
    while col < col_num {
        // stage 0
        // stage 1
        u[0] = _mm256_add_epi32(in_[0 * col_num + col],
                                     in_[15 * col_num + col]);
        u[15] = _mm256_sub_epi32(in_[0 * col_num + col],
                                      in_[15 * col_num + col]);
        u[1] = _mm256_add_epi32(in_[1 * col_num + col],
                                     in_[14 * col_num + col]);
        u[14] = _mm256_sub_epi32(in_[1 * col_num + col],
                                      in_[14 * col_num + col]);
        u[2] = _mm256_add_epi32(in_[2 * col_num + col],
                                     in_[13 * col_num + col]);
        u[13] = _mm256_sub_epi32(in_[2 * col_num + col],
                                      in_[13 * col_num + col]);
        u[3] = _mm256_add_epi32(in_[3 * col_num + col],
                                     in_[12 * col_num + col]);
        u[12] = _mm256_sub_epi32(in_[3 * col_num + col],
                                      in_[12 * col_num + col]);
        u[4] = _mm256_add_epi32(in_[4 * col_num + col],
                                     in_[11 * col_num + col]);
        u[11] = _mm256_sub_epi32(in_[4 * col_num + col],
                                      in_[11 * col_num + col]);
        u[5] = _mm256_add_epi32(in_[5 * col_num + col],
                                     in_[10 * col_num + col]);
        u[10] = _mm256_sub_epi32(in_[5 * col_num + col],
                                      in_[10 * col_num + col]);
        u[6] = _mm256_add_epi32(in_[6 * col_num + col],
                                     in_[9 * col_num + col]);
        u[9] = _mm256_sub_epi32(in_[6 * col_num + col],
                                     in_[9 * col_num + col]);
        u[7] = _mm256_add_epi32(in_[7 * col_num + col],
                                     in_[8 * col_num + col]);
        u[8] = _mm256_sub_epi32(in_[7 * col_num + col],
                                     in_[8 * col_num + col]);

        // stage 2
        v[0] = _mm256_add_epi32(u[0], u[7]);
        v[7] = _mm256_sub_epi32(u[0], u[7]);
        v[1] = _mm256_add_epi32(u[1], u[6]);
        v[6] = _mm256_sub_epi32(u[1], u[6]);
        v[2] = _mm256_add_epi32(u[2], u[5]);
        v[5] = _mm256_sub_epi32(u[2], u[5]);
        v[3] = _mm256_add_epi32(u[3], u[4]);
        v[4] = _mm256_sub_epi32(u[3], u[4]);
        v[8] = u[8];
        v[9] = u[9];

        v[10] = _mm256_mullo_epi32(u[10], cospim32);
        x = _mm256_mullo_epi32(u[13], cospi32);
        v[10] = _mm256_add_epi32(v[10], x);
        v[10] = _mm256_add_epi32(v[10], rnding);
        v[10] = _mm256_sra_epi32(v[10], _mm_cvtsi32_si128(bit as i32));

        v[13] = _mm256_mullo_epi32(u[10], cospi32);
        x = _mm256_mullo_epi32(u[13], cospim32);
        v[13] = _mm256_sub_epi32(v[13], x);
        v[13] = _mm256_add_epi32(v[13], rnding);
        v[13] = _mm256_sra_epi32(v[13], _mm_cvtsi32_si128(bit as i32));

        v[11] = _mm256_mullo_epi32(u[11], cospim32);
        x = _mm256_mullo_epi32(u[12], cospi32);
        v[11] = _mm256_add_epi32(v[11], x);
        v[11] = _mm256_add_epi32(v[11], rnding);
        v[11] = _mm256_sra_epi32(v[11], _mm_cvtsi32_si128(bit as i32));

        v[12] = _mm256_mullo_epi32(u[11], cospi32);
        x = _mm256_mullo_epi32(u[12], cospim32);
        v[12] = _mm256_sub_epi32(v[12], x);
        v[12] = _mm256_add_epi32(v[12], rnding);
        v[12] = _mm256_sra_epi32(v[12], _mm_cvtsi32_si128(bit as i32));
        v[14] = u[14];
        v[15] = u[15];

        // stage 3
        u[0] = _mm256_add_epi32(v[0], v[3]);
        u[3] = _mm256_sub_epi32(v[0], v[3]);
        u[1] = _mm256_add_epi32(v[1], v[2]);
        u[2] = _mm256_sub_epi32(v[1], v[2]);
        u[4] = v[4];

        u[5] = _mm256_mullo_epi32(v[5], cospim32);
        x = _mm256_mullo_epi32(v[6], cospi32);
        u[5] = _mm256_add_epi32(u[5], x);
        u[5] = _mm256_add_epi32(u[5], rnding);
        u[5] = _mm256_sra_epi32(u[5], _mm_cvtsi32_si128(bit as i32));

        u[6] = _mm256_mullo_epi32(v[5], cospi32);
        x = _mm256_mullo_epi32(v[6], cospim32);
        u[6] = _mm256_sub_epi32(u[6], x);
        u[6] = _mm256_add_epi32(u[6], rnding);
        u[6] = _mm256_sra_epi32(u[6], _mm_cvtsi32_si128(bit as i32));

        u[7] = v[7];
        u[8] = _mm256_add_epi32(v[8], v[11]);
        u[11] = _mm256_sub_epi32(v[8], v[11]);
        u[9] = _mm256_add_epi32(v[9], v[10]);
        u[10] = _mm256_sub_epi32(v[9], v[10]);
        u[12] = _mm256_sub_epi32(v[15], v[12]);
        u[15] = _mm256_add_epi32(v[15], v[12]);
        u[13] = _mm256_sub_epi32(v[14], v[13]);
        u[14] = _mm256_add_epi32(v[14], v[13]);

        // stage 4
        u[0] = _mm256_mullo_epi32(u[0], cospi32);
        u[1] = _mm256_mullo_epi32(u[1], cospi32);
        v[0] = _mm256_add_epi32(u[0], u[1]);
        v[0] = _mm256_add_epi32(v[0], rnding);
        v[0] = _mm256_sra_epi32(v[0], _mm_cvtsi32_si128(bit as i32));

        v[1] = _mm256_sub_epi32(u[0], u[1]);
        v[1] = _mm256_add_epi32(v[1], rnding);
        v[1] = _mm256_sra_epi32(v[1], _mm_cvtsi32_si128(bit as i32));

        v[2] = _mm256_mullo_epi32(u[2], cospi48);
        x = _mm256_mullo_epi32(u[3], cospi16);
        v[2] = _mm256_add_epi32(v[2], x);
        v[2] = _mm256_add_epi32(v[2], rnding);
        v[2] = _mm256_sra_epi32(v[2], _mm_cvtsi32_si128(bit as i32));

        v[3] = _mm256_mullo_epi32(u[2], cospi16);
        x = _mm256_mullo_epi32(u[3], cospi48);
        v[3] = _mm256_sub_epi32(x, v[3]);
        v[3] = _mm256_add_epi32(v[3], rnding);
        v[3] = _mm256_sra_epi32(v[3], _mm_cvtsi32_si128(bit as i32));

        v[4] = _mm256_add_epi32(u[4], u[5]);
        v[5] = _mm256_sub_epi32(u[4], u[5]);
        v[6] = _mm256_sub_epi32(u[7], u[6]);
        v[7] = _mm256_add_epi32(u[7], u[6]);
        v[8] = u[8];

        v[9] = _mm256_mullo_epi32(u[9], cospim16);
        x = _mm256_mullo_epi32(u[14], cospi48);
        v[9] = _mm256_add_epi32(v[9], x);
        v[9] = _mm256_add_epi32(v[9], rnding);
        v[9] = _mm256_sra_epi32(v[9], _mm_cvtsi32_si128(bit as i32));

        v[14] = _mm256_mullo_epi32(u[9], cospi48);
        x = _mm256_mullo_epi32(u[14], cospim16);
        v[14] = _mm256_sub_epi32(v[14], x);
        v[14] = _mm256_add_epi32(v[14], rnding);
        v[14] = _mm256_sra_epi32(v[14], _mm_cvtsi32_si128(bit as i32));

        v[10] = _mm256_mullo_epi32(u[10], cospim48);
        x = _mm256_mullo_epi32(u[13], cospim16);
        v[10] = _mm256_add_epi32(v[10], x);
        v[10] = _mm256_add_epi32(v[10], rnding);
        v[10] = _mm256_sra_epi32(v[10], _mm_cvtsi32_si128(bit as i32));

        v[13] = _mm256_mullo_epi32(u[10], cospim16);
        x = _mm256_mullo_epi32(u[13], cospim48);
        v[13] = _mm256_sub_epi32(v[13], x);
        v[13] = _mm256_add_epi32(v[13], rnding);
        v[13] = _mm256_sra_epi32(v[13], _mm_cvtsi32_si128(bit as i32));

        v[11] = u[11];
        v[12] = u[12];
        v[15] = u[15];

        // stage 5
        u[0] = v[0];
        u[1] = v[1];
        u[2] = v[2];
        u[3] = v[3];

        u[4] = _mm256_mullo_epi32(v[4], cospi56);
        x = _mm256_mullo_epi32(v[7], cospi8);
        u[4] = _mm256_add_epi32(u[4], x);
        u[4] = _mm256_add_epi32(u[4], rnding);
        u[4] = _mm256_sra_epi32(u[4], _mm_cvtsi32_si128(bit as i32));

        u[7] = _mm256_mullo_epi32(v[4], cospi8);
        x = _mm256_mullo_epi32(v[7], cospi56);
        u[7] = _mm256_sub_epi32(x, u[7]);
        u[7] = _mm256_add_epi32(u[7], rnding);
        u[7] = _mm256_sra_epi32(u[7], _mm_cvtsi32_si128(bit as i32));

        u[5] = _mm256_mullo_epi32(v[5], cospi24);
        x = _mm256_mullo_epi32(v[6], cospi40);
        u[5] = _mm256_add_epi32(u[5], x);
        u[5] = _mm256_add_epi32(u[5], rnding);
        u[5] = _mm256_sra_epi32(u[5], _mm_cvtsi32_si128(bit as i32));

        u[6] = _mm256_mullo_epi32(v[5], cospi40);
        x = _mm256_mullo_epi32(v[6], cospi24);
        u[6] = _mm256_sub_epi32(x, u[6]);
        u[6] = _mm256_add_epi32(u[6], rnding);
        u[6] = _mm256_sra_epi32(u[6], _mm_cvtsi32_si128(bit as i32));

        u[8] = _mm256_add_epi32(v[8], v[9]);
        u[9] = _mm256_sub_epi32(v[8], v[9]);
        u[10] = _mm256_sub_epi32(v[11], v[10]);
        u[11] = _mm256_add_epi32(v[11], v[10]);
        u[12] = _mm256_add_epi32(v[12], v[13]);
        u[13] = _mm256_sub_epi32(v[12], v[13]);
        u[14] = _mm256_sub_epi32(v[15], v[14]);
        u[15] = _mm256_add_epi32(v[15], v[14]);

        // stage 6
        v[0] = u[0];
        v[1] = u[1];
        v[2] = u[2];
        v[3] = u[3];
        v[4] = u[4];
        v[5] = u[5];
        v[6] = u[6];
        v[7] = u[7];

        v[8] = _mm256_mullo_epi32(u[8], cospi60);
        x = _mm256_mullo_epi32(u[15], cospi4);
        v[8] = _mm256_add_epi32(v[8], x);
        v[8] = _mm256_add_epi32(v[8], rnding);
        v[8] = _mm256_sra_epi32(v[8], _mm_cvtsi32_si128(bit as i32));

        v[15] = _mm256_mullo_epi32(u[8], cospi4);
        x = _mm256_mullo_epi32(u[15], cospi60);
        v[15] = _mm256_sub_epi32(x, v[15]);
        v[15] = _mm256_add_epi32(v[15], rnding);
        v[15] = _mm256_sra_epi32(v[15], _mm_cvtsi32_si128(bit as i32));

        v[9] = _mm256_mullo_epi32(u[9], cospi28);
        x = _mm256_mullo_epi32(u[14], cospi36);
        v[9] = _mm256_add_epi32(v[9], x);
        v[9] = _mm256_add_epi32(v[9], rnding);
        v[9] = _mm256_sra_epi32(v[9], _mm_cvtsi32_si128(bit as i32));

        v[14] = _mm256_mullo_epi32(u[9], cospi36);
        x = _mm256_mullo_epi32(u[14], cospi28);
        v[14] = _mm256_sub_epi32(x, v[14]);
        v[14] = _mm256_add_epi32(v[14], rnding);
        v[14] = _mm256_sra_epi32(v[14], _mm_cvtsi32_si128(bit as i32));

        v[10] = _mm256_mullo_epi32(u[10], cospi44);
        x = _mm256_mullo_epi32(u[13], cospi20);
        v[10] = _mm256_add_epi32(v[10], x);
        v[10] = _mm256_add_epi32(v[10], rnding);
        v[10] = _mm256_sra_epi32(v[10], _mm_cvtsi32_si128(bit as i32));

        v[13] = _mm256_mullo_epi32(u[10], cospi20);
        x = _mm256_mullo_epi32(u[13], cospi44);
        v[13] = _mm256_sub_epi32(x, v[13]);
        v[13] = _mm256_add_epi32(v[13], rnding);
        v[13] = _mm256_sra_epi32(v[13], _mm_cvtsi32_si128(bit as i32));

        v[11] = _mm256_mullo_epi32(u[11], cospi12);
        x = _mm256_mullo_epi32(u[12], cospi52);
        v[11] = _mm256_add_epi32(v[11], x);
        v[11] = _mm256_add_epi32(v[11], rnding);
        v[11] = _mm256_sra_epi32(v[11], _mm_cvtsi32_si128(bit as i32));

        v[12] = _mm256_mullo_epi32(u[11], cospi52);
        x = _mm256_mullo_epi32(u[12], cospi12);
        v[12] = _mm256_sub_epi32(x, v[12]);
        v[12] = _mm256_add_epi32(v[12], rnding);
        v[12] = _mm256_sra_epi32(v[12], _mm_cvtsi32_si128(bit as i32));

        out[0 * outstride + col] = v[0];
        out[1 * outstride + col] = v[8];
        out[2 * outstride + col] = v[4];
        out[3 * outstride + col] = v[12];
        out[4 * outstride + col] = v[2];
        out[5 * outstride + col] = v[10];
        out[6 * outstride + col] = v[6];
        out[7 * outstride + col] = v[14];
        out[8 * outstride + col] = v[1];
        out[9 * outstride + col] = v[9];
        out[10 * outstride + col] = v[5];
        out[11 * outstride + col] = v[13];
        out[12 * outstride + col] = v[3];
        out[13 * outstride + col] = v[11];
        out[14 * outstride + col] = v[7];
        out[15 * outstride + col] = v[15];
        col += 1;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fadst16_avx2(in_: &[__m256i], out: &mut [__m256i], bit: i8, num_cols: usize, outstride: usize) {
    let cospi = cospi_slice(bit as i32);
    let cospi32: __m256i = _mm256_set1_epi32(cospi[32]);
    let cospi48: __m256i = _mm256_set1_epi32(cospi[48]);
    let cospi16: __m256i = _mm256_set1_epi32(cospi[16]);
    let cospim16: __m256i = _mm256_set1_epi32(-cospi[16]);
    let cospim48: __m256i = _mm256_set1_epi32(-cospi[48]);
    let cospi8: __m256i = _mm256_set1_epi32(cospi[8]);
    let cospi56: __m256i = _mm256_set1_epi32(cospi[56]);
    let cospim56: __m256i = _mm256_set1_epi32(-cospi[56]);
    let cospim8: __m256i = _mm256_set1_epi32(-cospi[8]);
    let cospi24: __m256i = _mm256_set1_epi32(cospi[24]);
    let cospim24: __m256i = _mm256_set1_epi32(-cospi[24]);
    let cospim40: __m256i = _mm256_set1_epi32(-cospi[40]);
    let cospi40: __m256i = _mm256_set1_epi32(cospi[40]);
    let cospi2: __m256i = _mm256_set1_epi32(cospi[2]);
    let cospi62: __m256i = _mm256_set1_epi32(cospi[62]);
    let cospim2: __m256i = _mm256_set1_epi32(-cospi[2]);
    let cospi10: __m256i = _mm256_set1_epi32(cospi[10]);
    let cospi54: __m256i = _mm256_set1_epi32(cospi[54]);
    let cospim10: __m256i = _mm256_set1_epi32(-cospi[10]);
    let cospi18: __m256i = _mm256_set1_epi32(cospi[18]);
    let cospi46: __m256i = _mm256_set1_epi32(cospi[46]);
    let cospim18: __m256i = _mm256_set1_epi32(-cospi[18]);
    let cospi26: __m256i = _mm256_set1_epi32(cospi[26]);
    let cospi38: __m256i = _mm256_set1_epi32(cospi[38]);
    let cospim26: __m256i = _mm256_set1_epi32(-cospi[26]);
    let cospi34: __m256i = _mm256_set1_epi32(cospi[34]);
    let cospi30: __m256i = _mm256_set1_epi32(cospi[30]);
    let cospim34: __m256i = _mm256_set1_epi32(-cospi[34]);
    let cospi42: __m256i = _mm256_set1_epi32(cospi[42]);
    let cospi22: __m256i = _mm256_set1_epi32(cospi[22]);
    let cospim42: __m256i = _mm256_set1_epi32(-cospi[42]);
    let cospi50: __m256i = _mm256_set1_epi32(cospi[50]);
    let cospi14: __m256i = _mm256_set1_epi32(cospi[14]);
    let cospim50: __m256i = _mm256_set1_epi32(-cospi[50]);
    let cospi58: __m256i = _mm256_set1_epi32(cospi[58]);
    let cospi6: __m256i = _mm256_set1_epi32(cospi[6]);
    let cospim58: __m256i = _mm256_set1_epi32(-cospi[58]);
    let rnding: __m256i = _mm256_set1_epi32(1 << (bit - 1));
    let zero: __m256i = _mm256_setzero_si256();

    let mut u = [_mm256_setzero_si256(); 16];
    let mut v = [_mm256_setzero_si256(); 16];
    let mut x: __m256i;
    let mut y: __m256i;
    let mut col: usize;

    col = 0;
    while col < num_cols {
        // stage 0
        // stage 1
        u[0] = in_[0 * num_cols + col];
        u[1] = _mm256_sub_epi32(zero, in_[15 * num_cols + col]);
        u[2] = _mm256_sub_epi32(zero, in_[7 * num_cols + col]);
        u[3] = in_[8 * num_cols + col];
        u[4] = _mm256_sub_epi32(zero, in_[3 * num_cols + col]);
        u[5] = in_[12 * num_cols + col];
        u[6] = in_[4 * num_cols + col];
        u[7] = _mm256_sub_epi32(zero, in_[11 * num_cols + col]);
        u[8] = _mm256_sub_epi32(zero, in_[1 * num_cols + col]);
        u[9] = in_[14 * num_cols + col];
        u[10] = in_[6 * num_cols + col];
        u[11] = _mm256_sub_epi32(zero, in_[9 * num_cols + col]);
        u[12] = in_[2 * num_cols + col];
        u[13] = _mm256_sub_epi32(zero, in_[13 * num_cols + col]);
        u[14] = _mm256_sub_epi32(zero, in_[5 * num_cols + col]);
        u[15] = in_[10 * num_cols + col];

        // stage 2
        v[0] = u[0];
        v[1] = u[1];

        x = _mm256_mullo_epi32(u[2], cospi32);
        y = _mm256_mullo_epi32(u[3], cospi32);
        v[2] = _mm256_add_epi32(x, y);
        v[2] = _mm256_add_epi32(v[2], rnding);
        v[2] = _mm256_sra_epi32(v[2], _mm_cvtsi32_si128(bit as i32));

        v[3] = _mm256_sub_epi32(x, y);
        v[3] = _mm256_add_epi32(v[3], rnding);
        v[3] = _mm256_sra_epi32(v[3], _mm_cvtsi32_si128(bit as i32));

        v[4] = u[4];
        v[5] = u[5];

        x = _mm256_mullo_epi32(u[6], cospi32);
        y = _mm256_mullo_epi32(u[7], cospi32);
        v[6] = _mm256_add_epi32(x, y);
        v[6] = _mm256_add_epi32(v[6], rnding);
        v[6] = _mm256_sra_epi32(v[6], _mm_cvtsi32_si128(bit as i32));

        v[7] = _mm256_sub_epi32(x, y);
        v[7] = _mm256_add_epi32(v[7], rnding);
        v[7] = _mm256_sra_epi32(v[7], _mm_cvtsi32_si128(bit as i32));

        v[8] = u[8];
        v[9] = u[9];

        x = _mm256_mullo_epi32(u[10], cospi32);
        y = _mm256_mullo_epi32(u[11], cospi32);
        v[10] = _mm256_add_epi32(x, y);
        v[10] = _mm256_add_epi32(v[10], rnding);
        v[10] = _mm256_sra_epi32(v[10], _mm_cvtsi32_si128(bit as i32));

        v[11] = _mm256_sub_epi32(x, y);
        v[11] = _mm256_add_epi32(v[11], rnding);
        v[11] = _mm256_sra_epi32(v[11], _mm_cvtsi32_si128(bit as i32));

        v[12] = u[12];
        v[13] = u[13];

        x = _mm256_mullo_epi32(u[14], cospi32);
        y = _mm256_mullo_epi32(u[15], cospi32);
        v[14] = _mm256_add_epi32(x, y);
        v[14] = _mm256_add_epi32(v[14], rnding);
        v[14] = _mm256_sra_epi32(v[14], _mm_cvtsi32_si128(bit as i32));

        v[15] = _mm256_sub_epi32(x, y);
        v[15] = _mm256_add_epi32(v[15], rnding);
        v[15] = _mm256_sra_epi32(v[15], _mm_cvtsi32_si128(bit as i32));

        // stage 3
        u[0] = _mm256_add_epi32(v[0], v[2]);
        u[1] = _mm256_add_epi32(v[1], v[3]);
        u[2] = _mm256_sub_epi32(v[0], v[2]);
        u[3] = _mm256_sub_epi32(v[1], v[3]);
        u[4] = _mm256_add_epi32(v[4], v[6]);
        u[5] = _mm256_add_epi32(v[5], v[7]);
        u[6] = _mm256_sub_epi32(v[4], v[6]);
        u[7] = _mm256_sub_epi32(v[5], v[7]);
        u[8] = _mm256_add_epi32(v[8], v[10]);
        u[9] = _mm256_add_epi32(v[9], v[11]);
        u[10] = _mm256_sub_epi32(v[8], v[10]);
        u[11] = _mm256_sub_epi32(v[9], v[11]);
        u[12] = _mm256_add_epi32(v[12], v[14]);
        u[13] = _mm256_add_epi32(v[13], v[15]);
        u[14] = _mm256_sub_epi32(v[12], v[14]);
        u[15] = _mm256_sub_epi32(v[13], v[15]);

        // stage 4
        v[0] = u[0];
        v[1] = u[1];
        v[2] = u[2];
        v[3] = u[3];
        v[4] = av1_half_btf_avx2(cospi16, u[4], cospi48, u[5], rnding, bit as i32);
        v[5] = av1_half_btf_avx2(cospi48, u[4], cospim16, u[5], rnding, bit as i32);
        v[6] = av1_half_btf_avx2(cospim48, u[6], cospi16, u[7], rnding, bit as i32);
        v[7] = av1_half_btf_avx2(cospi16, u[6], cospi48, u[7], rnding, bit as i32);
        v[8] = u[8];
        v[9] = u[9];
        v[10] = u[10];
        v[11] = u[11];
        v[12] = av1_half_btf_avx2(cospi16, u[12], cospi48, u[13], rnding,
                                       bit as i32);
        v[13] = av1_half_btf_avx2(cospi48, u[12], cospim16, u[13], rnding,
                                       bit as i32);
        v[14] = av1_half_btf_avx2(cospim48, u[14], cospi16, u[15], rnding,
                                       bit as i32);
        v[15] = av1_half_btf_avx2(cospi16, u[14], cospi48, u[15], rnding,
                                       bit as i32);

        // stage 5
        u[0] = _mm256_add_epi32(v[0], v[4]);
        u[1] = _mm256_add_epi32(v[1], v[5]);
        u[2] = _mm256_add_epi32(v[2], v[6]);
        u[3] = _mm256_add_epi32(v[3], v[7]);
        u[4] = _mm256_sub_epi32(v[0], v[4]);
        u[5] = _mm256_sub_epi32(v[1], v[5]);
        u[6] = _mm256_sub_epi32(v[2], v[6]);
        u[7] = _mm256_sub_epi32(v[3], v[7]);
        u[8] = _mm256_add_epi32(v[8], v[12]);
        u[9] = _mm256_add_epi32(v[9], v[13]);
        u[10] = _mm256_add_epi32(v[10], v[14]);
        u[11] = _mm256_add_epi32(v[11], v[15]);
        u[12] = _mm256_sub_epi32(v[8], v[12]);
        u[13] = _mm256_sub_epi32(v[9], v[13]);
        u[14] = _mm256_sub_epi32(v[10], v[14]);
        u[15] = _mm256_sub_epi32(v[11], v[15]);

        // stage 6
        v[0] = u[0];
        v[1] = u[1];
        v[2] = u[2];
        v[3] = u[3];
        v[4] = u[4];
        v[5] = u[5];
        v[6] = u[6];
        v[7] = u[7];
        v[8] = av1_half_btf_avx2(cospi8, u[8], cospi56, u[9], rnding, bit as i32);
        v[9] = av1_half_btf_avx2(cospi56, u[8], cospim8, u[9], rnding, bit as i32);
        v[10] = av1_half_btf_avx2(cospi40, u[10], cospi24, u[11], rnding,
                                       bit as i32);
        v[11] = av1_half_btf_avx2(cospi24, u[10], cospim40, u[11], rnding,
                                       bit as i32);
        v[12] = av1_half_btf_avx2(cospim56, u[12], cospi8, u[13], rnding,
                                       bit as i32);
        v[13] = av1_half_btf_avx2(cospi8, u[12], cospi56, u[13], rnding,
                                       bit as i32);
        v[14] = av1_half_btf_avx2(cospim24, u[14], cospi40, u[15], rnding,
                                       bit as i32);
        v[15] = av1_half_btf_avx2(cospi40, u[14], cospi24, u[15], rnding,
                                       bit as i32);

        // stage 7
        u[0] = _mm256_add_epi32(v[0], v[8]);
        u[1] = _mm256_add_epi32(v[1], v[9]);
        u[2] = _mm256_add_epi32(v[2], v[10]);
        u[3] = _mm256_add_epi32(v[3], v[11]);
        u[4] = _mm256_add_epi32(v[4], v[12]);
        u[5] = _mm256_add_epi32(v[5], v[13]);
        u[6] = _mm256_add_epi32(v[6], v[14]);
        u[7] = _mm256_add_epi32(v[7], v[15]);
        u[8] = _mm256_sub_epi32(v[0], v[8]);
        u[9] = _mm256_sub_epi32(v[1], v[9]);
        u[10] = _mm256_sub_epi32(v[2], v[10]);
        u[11] = _mm256_sub_epi32(v[3], v[11]);
        u[12] = _mm256_sub_epi32(v[4], v[12]);
        u[13] = _mm256_sub_epi32(v[5], v[13]);
        u[14] = _mm256_sub_epi32(v[6], v[14]);
        u[15] = _mm256_sub_epi32(v[7], v[15]);

        // stage 8
        v[0] = av1_half_btf_avx2(cospi2, u[0], cospi62, u[1], rnding, bit as i32);
        v[1] = av1_half_btf_avx2(cospi62, u[0], cospim2, u[1], rnding, bit as i32);
        v[2] = av1_half_btf_avx2(cospi10, u[2], cospi54, u[3], rnding, bit as i32);
        v[3] = av1_half_btf_avx2(cospi54, u[2], cospim10, u[3], rnding, bit as i32);
        v[4] = av1_half_btf_avx2(cospi18, u[4], cospi46, u[5], rnding, bit as i32);
        v[5] = av1_half_btf_avx2(cospi46, u[4], cospim18, u[5], rnding, bit as i32);
        v[6] = av1_half_btf_avx2(cospi26, u[6], cospi38, u[7], rnding, bit as i32);
        v[7] = av1_half_btf_avx2(cospi38, u[6], cospim26, u[7], rnding, bit as i32);
        v[8] = av1_half_btf_avx2(cospi34, u[8], cospi30, u[9], rnding, bit as i32);
        v[9] = av1_half_btf_avx2(cospi30, u[8], cospim34, u[9], rnding, bit as i32);
        v[10] = av1_half_btf_avx2(cospi42, u[10], cospi22, u[11], rnding,
                                       bit as i32);
        v[11] = av1_half_btf_avx2(cospi22, u[10], cospim42, u[11], rnding,
                                       bit as i32);
        v[12] = av1_half_btf_avx2(cospi50, u[12], cospi14, u[13], rnding,
                                       bit as i32);
        v[13] = av1_half_btf_avx2(cospi14, u[12], cospim50, u[13], rnding,
                                       bit as i32);
        v[14] = av1_half_btf_avx2(cospi58, u[14], cospi6, u[15], rnding,
                                       bit as i32);
        v[15] = av1_half_btf_avx2(cospi6, u[14], cospim58, u[15], rnding,
                                       bit as i32);

        // stage 9
        out[0 * outstride + col] = v[1];
        out[1 * outstride + col] = v[14];
        out[2 * outstride + col] = v[3];
        out[3 * outstride + col] = v[12];
        out[4 * outstride + col] = v[5];
        out[5 * outstride + col] = v[10];
        out[6 * outstride + col] = v[7];
        out[7 * outstride + col] = v[8];
        out[8 * outstride + col] = v[9];
        out[9 * outstride + col] = v[6];
        out[10 * outstride + col] = v[11];
        out[11 * outstride + col] = v[4];
        out[12 * outstride + col] = v[13];
        out[13 * outstride + col] = v[2];
        out[14 * outstride + col] = v[15];
        out[15 * outstride + col] = v[0];
        col += 1;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn idtx16_avx2(in_: &[__m256i], out: &mut [__m256i], bit: i8, col_num: usize, outstride: usize) {
    let _ = (bit, outstride);
    let fact = _mm256_set1_epi32(2 * NewSqrt2);
    let offset = _mm256_set1_epi32(1 << (NewSqrt2Bits - 1));
    let num_iters = 16 * col_num;
    for i in 0..num_iters {
        let a_low = _mm256_add_epi32(_mm256_mullo_epi32(in_[i], fact), offset);
        out[i] = _mm256_srai_epi32::<NewSqrt2Bits>(a_low);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn apply_txfm16_avx2(
    kind: Txfm1dKind,
    in_: &[__m256i],
    out: &mut [__m256i],
    bit: i8,
    col_num: usize,
    outstride: usize,
) {
    match kind {
        Txfm1dKind::Dct => fdct16_avx2(in_, out, bit, col_num, outstride),
        Txfm1dKind::Adst => fadst16_avx2(in_, out, bit, col_num, outstride),
        Txfm1dKind::Idtx => idtx16_avx2(in_, out, bit, col_num, outstride),
    }
}

static col_highbd_txfm8x16_arr: [Option<Txfm1dKind>; TX_TYPES] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    Some(Txfm1dKind::Adst), // ADST_DCT
    Some(Txfm1dKind::Dct),  // DCT_ADST
    Some(Txfm1dKind::Adst), // ADST_ADST
    Some(Txfm1dKind::Adst), // FLIPADST_DCT
    Some(Txfm1dKind::Dct),  // DCT_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_FLIPADST
    Some(Txfm1dKind::Adst), // ADST_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Dct),  // V_DCT
    Some(Txfm1dKind::Idtx), // H_DCT
    Some(Txfm1dKind::Adst), // V_ADST
    Some(Txfm1dKind::Idtx), // H_ADST
    Some(Txfm1dKind::Adst), // V_FLIPADST
    Some(Txfm1dKind::Idtx), // H_FLIPADST
];
static row_highbd_txfm8x8_arr: [Option<Txfm1dKind>; TX_TYPES] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    Some(Txfm1dKind::Dct),  // ADST_DCT
    Some(Txfm1dKind::Adst), // DCT_ADST
    Some(Txfm1dKind::Adst), // ADST_ADST
    Some(Txfm1dKind::Dct),  // FLIPADST_DCT
    Some(Txfm1dKind::Adst), // DCT_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_FLIPADST
    Some(Txfm1dKind::Adst), // ADST_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Idtx), // V_DCT
    Some(Txfm1dKind::Dct),  // H_DCT
    Some(Txfm1dKind::Idtx), // V_ADST
    Some(Txfm1dKind::Adst), // H_ADST
    Some(Txfm1dKind::Idtx), // V_FLIPADST
    Some(Txfm1dKind::Adst), // H_FLIPADST
];

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_8x16_safe_avx2(
    top: [__m128i; 8],
    bot: [__m128i; 8],
    tx_type: TX_TYPE,
    shifts: [i32; 3],
) -> [__m256i; 16] {
    let txw_idx = get_txw_idx(TX_8X16) as usize;
    let txh_idx = get_txh_idx(TX_8X16) as usize;
    let col_kind = col_highbd_txfm8x16_arr[tx_type as usize].unwrap();
    let row_kind = row_highbd_txfm8x8_arr[tx_type as usize].unwrap();
    let bit = av1_fwd_cos_bit_col[txw_idx][txh_idx];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    let (first, second) = if ud_flip != 0 { (bot, top) } else { (top, bot) };
    let top_v = convert_buffer_8x8_avx2(first, ud_flip, lr_flip, shifts[0]);
    let bot_v = convert_buffer_8x8_avx2(second, ud_flip, lr_flip, shifts[0]);
    let mut in_ = [_mm256_setzero_si256(); 16];
    in_[..8].copy_from_slice(&top_v);
    in_[8..].copy_from_slice(&bot_v);

    let mut out = [_mm256_setzero_si256(); 16];
    apply_txfm16_avx2(col_kind, &in_, &mut out, bit, 1, 1);
    col_txfm_8x8_rounding(&mut out[..8], -shifts[1]);
    col_txfm_8x8_rounding(&mut out[8..], -shifts[1]);
    fwd_txfm_transpose_8x8_avx2(&out, 0, 1, &mut in_, 0, 2);
    fwd_txfm_transpose_8x8_avx2(&out, 8, 1, &mut in_, 1, 2);
    apply_txfm8_avx2(row_kind, &in_, &mut out, bit, 2, 2);
    round_shift_rect_slice_32_avx2(&mut out, -shifts[2], NewSqrt2);
    out
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_8x16_entry_avx2(
    tx_type: TX_TYPE,
    shifts: [i32; 3],
    mut load_row: impl FnMut(isize) -> __m128i,
    store_row: impl FnMut(isize, __m256i),
) {
    let top = load_rows_8x8_core_avx2(&mut load_row);
    let bot = load_rows_8x8_core_avx2(|r| load_row(r + 8));
    let out = fwd_txfm2d_8x16_safe_avx2(top, bot, tx_type, shifts);
    store_buffer_core_avx2(&out, store_row);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x16_avx2(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: caller guarantees `input` has 16 rows of 8 initialized `i16` values (each
    // row 16-byte aligned, spaced by `stride`), and `coeff` is 32-byte aligned with 128
    // writable `i32` slots. `av1_fwd_txfm_shift_ls[TX_8X16]` points to a static `[i8; 3]`.
    let shift = av1_fwd_txfm_shift_ls[TX_8X16 as usize];
    fwd_txfm2d_8x16_entry_avx2(
        tx_type,
        [*shift.add(0) as i32, *shift.add(1) as i32, *shift.add(2) as i32],
        |r| _mm_load_si128(input.offset(r * stride as isize) as *const __m128i),
        |i, v| _mm256_store_si256(coeff.offset(i * 8) as *mut __m256i, v),
    );
}

static col_highbd_txfm8x8_arr: [Option<Txfm1dKind>; TX_TYPES] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    Some(Txfm1dKind::Adst), // ADST_DCT
    Some(Txfm1dKind::Dct),  // DCT_ADST
    Some(Txfm1dKind::Adst), // ADST_ADST
    Some(Txfm1dKind::Adst), // FLIPADST_DCT
    Some(Txfm1dKind::Dct),  // DCT_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_FLIPADST
    Some(Txfm1dKind::Adst), // ADST_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Dct),  // V_DCT
    Some(Txfm1dKind::Idtx), // H_DCT
    Some(Txfm1dKind::Adst), // V_ADST
    Some(Txfm1dKind::Idtx), // H_ADST
    Some(Txfm1dKind::Adst), // V_FLIPADST
    Some(Txfm1dKind::Idtx), // H_FLIPADST
];
static row_highbd_txfm8x16_arr: [Option<Txfm1dKind>; TX_TYPES] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    Some(Txfm1dKind::Dct),  // ADST_DCT
    Some(Txfm1dKind::Adst), // DCT_ADST
    Some(Txfm1dKind::Adst), // ADST_ADST
    Some(Txfm1dKind::Dct),  // FLIPADST_DCT
    Some(Txfm1dKind::Adst), // DCT_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_FLIPADST
    Some(Txfm1dKind::Adst), // ADST_FLIPADST
    Some(Txfm1dKind::Adst), // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    Some(Txfm1dKind::Idtx), // V_DCT
    Some(Txfm1dKind::Dct),  // H_DCT
    Some(Txfm1dKind::Idtx), // V_ADST
    Some(Txfm1dKind::Adst), // H_ADST
    Some(Txfm1dKind::Idtx), // V_FLIPADST
    Some(Txfm1dKind::Adst), // H_FLIPADST
];

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_16x8_safe_avx2(
    raw: &[__m256i; 8],
    tx_type: TX_TYPE,
    shifts: [i32; 3],
    lr_flip: i32,
) -> [__m256i; 16] {
    let txw_idx = get_txw_idx(TX_16X8) as usize;
    let txh_idx = get_txh_idx(TX_16X8) as usize;
    let col_kind = col_highbd_txfm8x8_arr[tx_type as usize].unwrap();
    let row_kind = row_highbd_txfm8x16_arr[tx_type as usize].unwrap();
    let bit = av1_fwd_cos_bit_col[txw_idx][txh_idx];

    let mut in_ = [_mm256_setzero_si256(); 16];
    let mut out = [_mm256_setzero_si256(); 16];
    unpack_rows_16xn_avx2(raw, &mut in_, 0, 2, lr_flip);
    round_shift_32_8xn_avx2(&mut in_, 0, 16, shifts[0], 1);
    apply_txfm8_avx2(col_kind, &in_, &mut out, bit, 2, 2);
    round_shift_32_8xn_avx2(&mut out, 0, 16, shifts[1], 1);
    fwd_txfm_transpose_8x8_avx2(&out, 0, 2, &mut in_, 0, 1);
    fwd_txfm_transpose_8x8_avx2(&out, 1, 2, &mut in_, 8, 1);
    apply_txfm16_avx2(row_kind, &in_, &mut out, bit, 1, 1);
    round_shift_rect_slice_32_avx2(&mut out, -shifts[2], NewSqrt2);
    out
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_16x8_entry_avx2(
    tx_type: TX_TYPE,
    shifts: [i32; 3],
    load_row: impl FnMut(isize) -> __m256i,
    store_row: impl FnMut(isize, __m256i),
) {
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let raw = load_rows_16xn_core_avx2::<8>(ud_flip, load_row);
    let out = fwd_txfm2d_16x8_safe_avx2(&raw, tx_type, shifts, lr_flip);
    store_buffer_core_avx2(&out, store_row);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x8_avx2(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: caller guarantees `input` has 8 rows of 16 initialized `i16` values spaced
    // by `stride`, and `coeff` is 32-byte aligned with 128 writable `i32` slots.
    // `av1_fwd_txfm_shift_ls[TX_16X8]` points to a static `[i8; 3]`.
    let shift = av1_fwd_txfm_shift_ls[TX_16X8 as usize];
    fwd_txfm2d_16x8_entry_avx2(
        tx_type,
        [*shift.add(0) as i32, *shift.add(1) as i32, *shift.add(2) as i32],
        |r| _mm256_loadu_si256(input.offset(r * stride as isize) as *const __m256i),
        |i, v| _mm256_store_si256(coeff.offset(i * 8) as *mut __m256i, v),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_16x16_safe_avx2(
    raw: &[__m256i; 16],
    tx_type: TX_TYPE,
    shifts: [i32; 3],
    lr_flip: i32,
) -> [__m256i; 32] {
    let txw_idx = get_txw_idx(TX_16X16) as usize;
    let txh_idx = get_txh_idx(TX_16X16) as usize;
    let col_bit = av1_fwd_cos_bit_col[txw_idx][txh_idx];
    let row_bit = av1_fwd_cos_bit_row[txw_idx][txh_idx];
    let col_kind = col_highbd_txfm8x16_arr[tx_type as usize].unwrap();
    let row_kind = row_highbd_txfm8x16_arr[tx_type as usize].unwrap();

    let mut in_ = [_mm256_setzero_si256(); 32];
    let mut out = [_mm256_setzero_si256(); 32];
    unpack_rows_16xn_avx2(raw, &mut in_, 0, 2, lr_flip);
    round_shift_32_8xn_avx2(&mut in_, 0, 32, shifts[0], 1);
    apply_txfm16_avx2(col_kind, &in_, &mut out, col_bit, 2, 2);
    round_shift_32_8xn_avx2(&mut out, 0, 32, shifts[1], 1);
    fwd_txfm_transpose_16x16_avx2(&out, &mut in_);
    apply_txfm16_avx2(row_kind, &in_, &mut out, row_bit, 2, 2);
    out
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_16x16_entry_avx2(
    tx_type: TX_TYPE,
    shifts: [i32; 3],
    load_row: impl FnMut(isize) -> __m256i,
    store_row: impl FnMut(isize, __m256i),
) {
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return;
    }
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let raw = load_rows_16xn_core_avx2::<16>(ud_flip, load_row);
    let out = fwd_txfm2d_16x16_safe_avx2(&raw, tx_type, shifts, lr_flip);
    store_buffer_core_avx2(&out, store_row);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x16_avx2(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: caller guarantees `input` has 16 rows of 16 initialized `i16` values spaced
    // by `stride`, and `coeff` is 32-byte aligned with 256 writable `i32` slots.
    // `av1_fwd_txfm_shift_ls[TX_16X16]` points to a static `[i8; 3]`.
    let shift = av1_fwd_txfm_shift_ls[TX_16X16 as usize];
    fwd_txfm2d_16x16_entry_avx2(
        tx_type,
        [*shift.add(0) as i32, *shift.add(1) as i32, *shift.add(2) as i32],
        |r| _mm256_loadu_si256(input.offset(r * stride as isize) as *const __m256i),
        |i, v| _mm256_store_si256(coeff.offset(i * 8) as *mut __m256i, v),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct32_arr_avx2(input: &[__m256i; 32], cos_bit: i8) -> [__m256i; 32] {
    let mut buf0 = [_mm256_setzero_si256(); 32];
    let mut buf1 = [_mm256_setzero_si256(); 32];
    let cospi = cospi_slice(cos_bit as i32);

    // stage 0
    // stage 1
    for i in 0..16 {
        buf1[i] = _mm256_add_epi32(input[i], input[31 - i]);
        buf1[31 - i] = _mm256_sub_epi32(input[i], input[31 - i]);
    }

    // stage 2
    buf0[0] = _mm256_add_epi32(buf1[0], buf1[15]);
    buf0[15] = _mm256_sub_epi32(buf1[0], buf1[15]);
    buf0[1] = _mm256_add_epi32(buf1[1], buf1[14]);
    buf0[14] = _mm256_sub_epi32(buf1[1], buf1[14]);
    buf0[2] = _mm256_add_epi32(buf1[2], buf1[13]);
    buf0[13] = _mm256_sub_epi32(buf1[2], buf1[13]);
    buf0[3] = _mm256_add_epi32(buf1[3], buf1[12]);
    buf0[12] = _mm256_sub_epi32(buf1[3], buf1[12]);
    buf0[4] = _mm256_add_epi32(buf1[4], buf1[11]);
    buf0[11] = _mm256_sub_epi32(buf1[4], buf1[11]);
    buf0[5] = _mm256_add_epi32(buf1[5], buf1[10]);
    buf0[10] = _mm256_sub_epi32(buf1[5], buf1[10]);
    buf0[6] = _mm256_add_epi32(buf1[6], buf1[9]);
    buf0[9] = _mm256_sub_epi32(buf1[6], buf1[9]);
    buf0[7] = _mm256_add_epi32(buf1[7], buf1[8]);
    buf0[8] = _mm256_sub_epi32(buf1[7], buf1[8]);
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    buf0[18] = buf1[18];
    buf0[19] = buf1[19];
    btf_32_avx2_type0!(-cospi[32], cospi[32], buf1[20], buf1[27], buf0[20],
                       buf0[27], cos_bit);
    btf_32_avx2_type0!(-cospi[32], cospi[32], buf1[21], buf1[26], buf0[21],
                       buf0[26], cos_bit);
    btf_32_avx2_type0!(-cospi[32], cospi[32], buf1[22], buf1[25], buf0[22],
                       buf0[25], cos_bit);
    btf_32_avx2_type0!(-cospi[32], cospi[32], buf1[23], buf1[24], buf0[23],
                       buf0[24], cos_bit);
    buf0[28] = buf1[28];
    buf0[29] = buf1[29];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];

    // stage 3
    buf1[0] = _mm256_add_epi32(buf0[0], buf0[7]);
    buf1[7] = _mm256_sub_epi32(buf0[0], buf0[7]);
    buf1[1] = _mm256_add_epi32(buf0[1], buf0[6]);
    buf1[6] = _mm256_sub_epi32(buf0[1], buf0[6]);
    buf1[2] = _mm256_add_epi32(buf0[2], buf0[5]);
    buf1[5] = _mm256_sub_epi32(buf0[2], buf0[5]);
    buf1[3] = _mm256_add_epi32(buf0[3], buf0[4]);
    buf1[4] = _mm256_sub_epi32(buf0[3], buf0[4]);
    buf1[8] = buf0[8];
    buf1[9] = buf0[9];
    btf_32_avx2_type0!(-cospi[32], cospi[32], buf0[10], buf0[13], buf1[10],
                       buf1[13], cos_bit);
    btf_32_avx2_type0!(-cospi[32], cospi[32], buf0[11], buf0[12], buf1[11],
                       buf1[12], cos_bit);
    buf1[14] = buf0[14];
    buf1[15] = buf0[15];
    buf1[16] = _mm256_add_epi32(buf0[16], buf0[23]);
    buf1[23] = _mm256_sub_epi32(buf0[16], buf0[23]);
    buf1[17] = _mm256_add_epi32(buf0[17], buf0[22]);
    buf1[22] = _mm256_sub_epi32(buf0[17], buf0[22]);
    buf1[18] = _mm256_add_epi32(buf0[18], buf0[21]);
    buf1[21] = _mm256_sub_epi32(buf0[18], buf0[21]);
    buf1[19] = _mm256_add_epi32(buf0[19], buf0[20]);
    buf1[20] = _mm256_sub_epi32(buf0[19], buf0[20]);
    buf1[24] = _mm256_sub_epi32(buf0[31], buf0[24]);
    buf1[31] = _mm256_add_epi32(buf0[31], buf0[24]);
    buf1[25] = _mm256_sub_epi32(buf0[30], buf0[25]);
    buf1[30] = _mm256_add_epi32(buf0[30], buf0[25]);
    buf1[26] = _mm256_sub_epi32(buf0[29], buf0[26]);
    buf1[29] = _mm256_add_epi32(buf0[29], buf0[26]);
    buf1[27] = _mm256_sub_epi32(buf0[28], buf0[27]);
    buf1[28] = _mm256_add_epi32(buf0[28], buf0[27]);

    // stage 4
    buf0[0] = _mm256_add_epi32(buf1[0], buf1[3]);
    buf0[3] = _mm256_sub_epi32(buf1[0], buf1[3]);
    buf0[1] = _mm256_add_epi32(buf1[1], buf1[2]);
    buf0[2] = _mm256_sub_epi32(buf1[1], buf1[2]);
    buf0[4] = buf1[4];
    btf_32_avx2_type0!(-cospi[32], cospi[32], buf1[5], buf1[6], buf0[5],
                       buf0[6], cos_bit);
    buf0[7] = buf1[7];
    buf0[8] = _mm256_add_epi32(buf1[8], buf1[11]);
    buf0[11] = _mm256_sub_epi32(buf1[8], buf1[11]);
    buf0[9] = _mm256_add_epi32(buf1[9], buf1[10]);
    buf0[10] = _mm256_sub_epi32(buf1[9], buf1[10]);
    buf0[12] = _mm256_sub_epi32(buf1[15], buf1[12]);
    buf0[15] = _mm256_add_epi32(buf1[15], buf1[12]);
    buf0[13] = _mm256_sub_epi32(buf1[14], buf1[13]);
    buf0[14] = _mm256_add_epi32(buf1[14], buf1[13]);
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    btf_32_avx2_type0!(-cospi[16], cospi[48], buf1[18], buf1[29], buf0[18],
                       buf0[29], cos_bit);
    btf_32_avx2_type0!(-cospi[16], cospi[48], buf1[19], buf1[28], buf0[19],
                       buf0[28], cos_bit);
    btf_32_avx2_type0!(-cospi[48], -cospi[16], buf1[20], buf1[27],
                       buf0[20], buf0[27], cos_bit);
    btf_32_avx2_type0!(-cospi[48], -cospi[16], buf1[21], buf1[26],
                       buf0[21], buf0[26], cos_bit);
    buf0[22] = buf1[22];
    buf0[23] = buf1[23];
    buf0[24] = buf1[24];
    buf0[25] = buf1[25];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];

    // stage 5
    btf_32_avx2_type0!(cospi[32], cospi[32], buf0[0], buf0[1], buf1[0],
                       buf1[1], cos_bit);
    btf_32_avx2_type0!(cospi[16], cospi[48], buf0[3], buf0[2], buf1[2],
                       buf1[3], cos_bit);
    buf1[4] = _mm256_add_epi32(buf0[4], buf0[5]);
    buf1[5] = _mm256_sub_epi32(buf0[4], buf0[5]);
    buf1[6] = _mm256_sub_epi32(buf0[7], buf0[6]);
    buf1[7] = _mm256_add_epi32(buf0[7], buf0[6]);
    buf1[8] = buf0[8];
    btf_32_avx2_type0!(-cospi[16], cospi[48], buf0[9], buf0[14], buf1[9],
                       buf1[14], cos_bit);
    btf_32_avx2_type0!(-cospi[48], -cospi[16], buf0[10], buf0[13],
                       buf1[10], buf1[13], cos_bit);
    buf1[11] = buf0[11];
    buf1[12] = buf0[12];
    buf1[15] = buf0[15];
    buf1[16] = _mm256_add_epi32(buf0[16], buf0[19]);
    buf1[19] = _mm256_sub_epi32(buf0[16], buf0[19]);
    buf1[17] = _mm256_add_epi32(buf0[17], buf0[18]);
    buf1[18] = _mm256_sub_epi32(buf0[17], buf0[18]);
    buf1[20] = _mm256_sub_epi32(buf0[23], buf0[20]);
    buf1[23] = _mm256_add_epi32(buf0[23], buf0[20]);
    buf1[21] = _mm256_sub_epi32(buf0[22], buf0[21]);
    buf1[22] = _mm256_add_epi32(buf0[22], buf0[21]);
    buf1[24] = _mm256_add_epi32(buf0[24], buf0[27]);
    buf1[27] = _mm256_sub_epi32(buf0[24], buf0[27]);
    buf1[25] = _mm256_add_epi32(buf0[25], buf0[26]);
    buf1[26] = _mm256_sub_epi32(buf0[25], buf0[26]);
    buf1[28] = _mm256_sub_epi32(buf0[31], buf0[28]);
    buf1[31] = _mm256_add_epi32(buf0[31], buf0[28]);
    buf1[29] = _mm256_sub_epi32(buf0[30], buf0[29]);
    buf1[30] = _mm256_add_epi32(buf0[30], buf0[29]);

    // stage 6
    buf0[0] = buf1[0];
    buf0[1] = buf1[1];
    buf0[2] = buf1[2];
    buf0[3] = buf1[3];
    btf_32_avx2_type0!(cospi[8], cospi[56], buf1[7], buf1[4], buf0[4],
                       buf0[7], cos_bit);
    btf_32_avx2_type0!(cospi[40], cospi[24], buf1[6], buf1[5], buf0[5],
                       buf0[6], cos_bit);
    buf0[8] = _mm256_add_epi32(buf1[8], buf1[9]);
    buf0[9] = _mm256_sub_epi32(buf1[8], buf1[9]);
    buf0[10] = _mm256_sub_epi32(buf1[11], buf1[10]);
    buf0[11] = _mm256_add_epi32(buf1[11], buf1[10]);
    buf0[12] = _mm256_add_epi32(buf1[12], buf1[13]);
    buf0[13] = _mm256_sub_epi32(buf1[12], buf1[13]);
    buf0[14] = _mm256_sub_epi32(buf1[15], buf1[14]);
    buf0[15] = _mm256_add_epi32(buf1[15], buf1[14]);
    buf0[16] = buf1[16];
    btf_32_avx2_type0!(-cospi[8], cospi[56], buf1[17], buf1[30], buf0[17],
                       buf0[30], cos_bit);
    btf_32_avx2_type0!(-cospi[56], -cospi[8], buf1[18], buf1[29], buf0[18],
                       buf0[29], cos_bit);
    buf0[19] = buf1[19];
    buf0[20] = buf1[20];
    btf_32_avx2_type0!(-cospi[40], cospi[24], buf1[21], buf1[26], buf0[21],
                       buf0[26], cos_bit);
    btf_32_avx2_type0!(-cospi[24], -cospi[40], buf1[22], buf1[25],
                       buf0[22], buf0[25], cos_bit);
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
    btf_32_avx2_type0!(cospi[4], cospi[60], buf0[15], buf0[8], buf1[8],
                       buf1[15], cos_bit);
    btf_32_avx2_type0!(cospi[36], cospi[28], buf0[14], buf0[9], buf1[9],
                       buf1[14], cos_bit);
    btf_32_avx2_type0!(cospi[20], cospi[44], buf0[13], buf0[10], buf1[10],
                       buf1[13], cos_bit);
    btf_32_avx2_type0!(cospi[52], cospi[12], buf0[12], buf0[11], buf1[11],
                       buf1[12], cos_bit);
    buf1[16] = _mm256_add_epi32(buf0[16], buf0[17]);
    buf1[17] = _mm256_sub_epi32(buf0[16], buf0[17]);
    buf1[18] = _mm256_sub_epi32(buf0[19], buf0[18]);
    buf1[19] = _mm256_add_epi32(buf0[19], buf0[18]);
    buf1[20] = _mm256_add_epi32(buf0[20], buf0[21]);
    buf1[21] = _mm256_sub_epi32(buf0[20], buf0[21]);
    buf1[22] = _mm256_sub_epi32(buf0[23], buf0[22]);
    buf1[23] = _mm256_add_epi32(buf0[23], buf0[22]);
    buf1[24] = _mm256_add_epi32(buf0[24], buf0[25]);
    buf1[25] = _mm256_sub_epi32(buf0[24], buf0[25]);
    buf1[26] = _mm256_sub_epi32(buf0[27], buf0[26]);
    buf1[27] = _mm256_add_epi32(buf0[27], buf0[26]);
    buf1[28] = _mm256_add_epi32(buf0[28], buf0[29]);
    buf1[29] = _mm256_sub_epi32(buf0[28], buf0[29]);
    buf1[30] = _mm256_sub_epi32(buf0[31], buf0[30]);
    buf1[31] = _mm256_add_epi32(buf0[31], buf0[30]);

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
    btf_32_avx2_type0!(cospi[2], cospi[62], buf1[31], buf1[16], buf0[16],
                       buf0[31], cos_bit);
    btf_32_avx2_type0!(cospi[34], cospi[30], buf1[30], buf1[17], buf0[17],
                       buf0[30], cos_bit);
    btf_32_avx2_type0!(cospi[18], cospi[46], buf1[29], buf1[18], buf0[18],
                       buf0[29], cos_bit);
    btf_32_avx2_type0!(cospi[50], cospi[14], buf1[28], buf1[19], buf0[19],
                       buf0[28], cos_bit);
    btf_32_avx2_type0!(cospi[10], cospi[54], buf1[27], buf1[20], buf0[20],
                       buf0[27], cos_bit);
    btf_32_avx2_type0!(cospi[42], cospi[22], buf1[26], buf1[21], buf0[21],
                       buf0[26], cos_bit);
    btf_32_avx2_type0!(cospi[26], cospi[38], buf1[25], buf1[22], buf0[22],
                       buf0[25], cos_bit);
    btf_32_avx2_type0!(cospi[58], cospi[6], buf1[24], buf1[23], buf0[23],
                       buf0[24], cos_bit);

    // stage 9
    let mut out = [_mm256_setzero_si256(); 32];
    out[0] = buf0[0];
    out[31] = buf0[31];
    out[1] = buf0[16];
    out[30] = buf0[15];
    out[2] = buf0[8];
    out[29] = buf0[23];
    out[3] = buf0[24];
    out[28] = buf0[7];
    out[4] = buf0[4];
    out[27] = buf0[27];
    out[5] = buf0[20];
    out[26] = buf0[11];
    out[6] = buf0[12];
    out[25] = buf0[19];
    out[7] = buf0[28];
    out[24] = buf0[3];
    out[8] = buf0[2];
    out[23] = buf0[29];
    out[9] = buf0[18];
    out[22] = buf0[13];
    out[10] = buf0[10];
    out[21] = buf0[21];
    out[11] = buf0[26];
    out[20] = buf0[5];
    out[12] = buf0[6];
    out[19] = buf0[25];
    out[13] = buf0[22];
    out[18] = buf0[9];
    out[14] = buf0[14];
    out[17] = buf0[17];
    out[15] = buf0[30];
    out[16] = buf0[1];
    out
}

#[inline]
#[target_feature(enable = "avx2")]
fn idtx32_arr_avx2(input: &[__m256i; 32]) -> [__m256i; 32] {
    let mut out = [_mm256_setzero_si256(); 32];
    for i in 0..32 {
        out[i] = _mm256_slli_epi32::<2>(input[i]);
    }
    out
}

#[inline]
#[target_feature(enable = "avx2")]
fn apply_txfm32_strided_avx2(
    kind: Txfm1dKind,
    buf: &mut [__m256i],
    off: usize,
    stride: usize,
    cos_bit: i8,
) {
    let mut in_arr = [_mm256_setzero_si256(); 32];
    for k in 0..32 {
        in_arr[k] = buf[off + k * stride];
    }
    let out_arr = match kind {
        Txfm1dKind::Dct => fdct32_arr_avx2(&in_arr, cos_bit),
        Txfm1dKind::Idtx => idtx32_arr_avx2(&in_arr),
        Txfm1dKind::Adst => unreachable!(),
    };
    for k in 0..32 {
        buf[off + k * stride] = out_arr[k];
    }
}

static col_txfm8x32_arr: [Option<Txfm1dKind>; TX_TYPES] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    None,                   // ADST_DCT
    None,                   // DCT_ADST
    None,                   // ADST_ADST
    None,                   // FLIPADST_DCT
    None,                   // DCT_FLIPADST
    None,                   // FLIPADST_FLIPADST
    None,                   // ADST_FLIPADST
    None,                   // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    None,                   // V_DCT
    None,                   // H_DCT
    None,                   // V_ADST
    None,                   // H_ADST
    None,                   // V_FLIPADST
    None,                   // H_FLIPADST
];
static row_txfm8x32_arr: [Option<Txfm1dKind>; TX_TYPES] = [
    Some(Txfm1dKind::Dct),  // DCT_DCT
    None,                   // ADST_DCT
    None,                   // DCT_ADST
    None,                   // ADST_ADST
    None,                   // FLIPADST_DCT
    None,                   // DCT_FLIPADST
    None,                   // FLIPADST_FLIPADST
    None,                   // ADST_FLIPADST
    None,                   // FLIPADST_ADST
    Some(Txfm1dKind::Idtx), // IDTX
    None,                   // V_DCT
    None,                   // H_DCT
    None,                   // V_ADST
    None,                   // H_ADST
    None,                   // V_FLIPADST
    None,                   // H_FLIPADST
];

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_32x32_safe_avx2(
    buf0: &mut [__m256i; 128],
    tx_type: TX_TYPE,
    shifts: [i32; 3],
) -> [__m256i; 128] {
    let mut buf1 = [_mm256_setzero_si256(); 128];
    let txw_idx = get_txw_idx(TX_32X32) as usize;
    let txh_idx = get_txh_idx(TX_32X32) as usize;
    let cos_bit_col = av1_fwd_cos_bit_col[txw_idx][txh_idx];
    let cos_bit_row = av1_fwd_cos_bit_row[txw_idx][txh_idx];
    let width = tx_size_wide[TX_32X32 as usize] as usize;
    let height = tx_size_high[TX_32X32 as usize] as usize;
    let col_kind = col_txfm8x32_arr[tx_type as usize].unwrap();
    let row_kind = row_txfm8x32_arr[tx_type as usize].unwrap();
    let width_div16 = width >> 4;
    let width_div8 = width >> 3;

    for i in 0..width_div16 {
        let c0 = i << 1;
        let c1 = c0 + 1;
        round_shift_32_8xn_avx2(buf0, c0, height, shifts[0], width_div8);
        round_shift_32_8xn_avx2(buf0, c1, height, shifts[0], width_div8);
        apply_txfm32_strided_avx2(col_kind, buf0, c0, width_div8, cos_bit_col);
        apply_txfm32_strided_avx2(col_kind, buf0, c1, width_div8, cos_bit_col);
        round_shift_32_8xn_avx2(buf0, c0, height, shifts[1], width_div8);
        round_shift_32_8xn_avx2(buf0, c1, height, shifts[1], width_div8);
    }

    let mut r = 0;
    while r < height {
        for c in 0..width_div8 {
            fwd_txfm_transpose_8x8_avx2(
                buf0,
                r * width_div8 + c,
                width_div8,
                &mut buf1,
                c * 8 * width_div8 + (r >> 3),
                width_div8,
            );
        }
        r += 8;
    }

    for i in 0..width_div16 {
        let c0 = i << 1;
        let c1 = c0 + 1;
        apply_txfm32_strided_avx2(row_kind, &mut buf1, c0, width_div8, cos_bit_row);
        apply_txfm32_strided_avx2(row_kind, &mut buf1, c1, width_div8, cos_bit_row);
        round_shift_32_8xn_avx2(&mut buf1, c0, height, shifts[2], width_div8);
        round_shift_32_8xn_avx2(&mut buf1, c1, height, shifts[2], width_div8);
    }

    buf1
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_32x32_entry_avx2(
    tx_type: TX_TYPE,
    shifts: [i32; 3],
    mut load_strip_row: impl FnMut(isize, isize) -> __m256i,
    store_row: impl FnMut(isize, __m256i),
) {
    let mut buf0 = [_mm256_setzero_si256(); 128];
    for i in 0..2usize {
        let col_off = (i << 4) as isize;
        let strip = load_rows_16xn_core_avx2::<32>(0, |r| load_strip_row(col_off, r));
        unpack_rows_16xn_avx2(&strip, &mut buf0, i << 1, 4, 0);
    }
    let buf1 = fwd_txfm2d_32x32_safe_avx2(&mut buf0, tx_type, shifts);
    store_buffer_core_avx2(&buf1, store_row);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x32_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: caller guarantees `input` has 32 rows of 32 initialized `i16` values spaced
    // by `stride`, and `output` is 32-byte aligned with 1024 writable `i32` slots.
    // `av1_fwd_txfm_shift_ls[TX_32X32]` points to a static `[i8; 3]`.
    let shift = av1_fwd_txfm_shift_ls[TX_32X32 as usize];
    fwd_txfm2d_32x32_entry_avx2(
        tx_type,
        [*shift.add(0) as i32, *shift.add(1) as i32, *shift.add(2) as i32],
        |col, r| _mm256_loadu_si256(input.offset(r * stride as isize + col) as *const __m256i),
        |i, v| _mm256_store_si256(output.offset(i * 8) as *mut __m256i, v),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage2_avx2(
    x1: &[__m256i; 64],
    x2: &mut [__m256i; 64],
    cospi_m32: __m256i,
    cospi_p32: __m256i,
    __rounding: __m256i,
    cos_bit: i8,
) {
    x2[0] = _mm256_add_epi32(x1[0], x1[31]);
    x2[31] = _mm256_sub_epi32(x1[0], x1[31]);
    x2[1] = _mm256_add_epi32(x1[1], x1[30]);
    x2[30] = _mm256_sub_epi32(x1[1], x1[30]);
    x2[2] = _mm256_add_epi32(x1[2], x1[29]);
    x2[29] = _mm256_sub_epi32(x1[2], x1[29]);
    x2[3] = _mm256_add_epi32(x1[3], x1[28]);
    x2[28] = _mm256_sub_epi32(x1[3], x1[28]);
    x2[4] = _mm256_add_epi32(x1[4], x1[27]);
    x2[27] = _mm256_sub_epi32(x1[4], x1[27]);
    x2[5] = _mm256_add_epi32(x1[5], x1[26]);
    x2[26] = _mm256_sub_epi32(x1[5], x1[26]);
    x2[6] = _mm256_add_epi32(x1[6], x1[25]);
    x2[25] = _mm256_sub_epi32(x1[6], x1[25]);
    x2[7] = _mm256_add_epi32(x1[7], x1[24]);
    x2[24] = _mm256_sub_epi32(x1[7], x1[24]);
    x2[8] = _mm256_add_epi32(x1[8], x1[23]);
    x2[23] = _mm256_sub_epi32(x1[8], x1[23]);
    x2[9] = _mm256_add_epi32(x1[9], x1[22]);
    x2[22] = _mm256_sub_epi32(x1[9], x1[22]);
    x2[10] = _mm256_add_epi32(x1[10], x1[21]);
    x2[21] = _mm256_sub_epi32(x1[10], x1[21]);
    x2[11] = _mm256_add_epi32(x1[11], x1[20]);
    x2[20] = _mm256_sub_epi32(x1[11], x1[20]);
    x2[12] = _mm256_add_epi32(x1[12], x1[19]);
    x2[19] = _mm256_sub_epi32(x1[12], x1[19]);
    x2[13] = _mm256_add_epi32(x1[13], x1[18]);
    x2[18] = _mm256_sub_epi32(x1[13], x1[18]);
    x2[14] = _mm256_add_epi32(x1[14], x1[17]);
    x2[17] = _mm256_sub_epi32(x1[14], x1[17]);
    x2[15] = _mm256_add_epi32(x1[15], x1[16]);
    x2[16] = _mm256_sub_epi32(x1[15], x1[16]);
    x2[32] = x1[32];
    x2[33] = x1[33];
    x2[34] = x1[34];
    x2[35] = x1[35];
    x2[36] = x1[36];
    x2[37] = x1[37];
    x2[38] = x1[38];
    x2[39] = x1[39];
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[40], x1[55], x2[40],
                           x2[55], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[41], x1[54], x2[41],
                           x2[54], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[42], x1[53], x2[42],
                           x2[53], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[43], x1[52], x2[43],
                           x2[52], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[44], x1[51], x2[44],
                           x2[51], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[45], x1[50], x2[45],
                           x2[50], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[46], x1[49], x2[46],
                           x2[49], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x1[47], x1[48], x2[47],
                           x2[48], __rounding, cos_bit);
    x2[56] = x1[56];
    x2[57] = x1[57];
    x2[58] = x1[58];
    x2[59] = x1[59];
    x2[60] = x1[60];
    x2[61] = x1[61];
    x2[62] = x1[62];
    x2[63] = x1[63];
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage3_avx2(
    x2: &[__m256i; 64],
    x3: &mut [__m256i; 64],
    cospi_m32: __m256i,
    cospi_p32: __m256i,
    __rounding: __m256i,
    cos_bit: i8,
) {
    x3[0] = _mm256_add_epi32(x2[0], x2[15]);
    x3[15] = _mm256_sub_epi32(x2[0], x2[15]);
    x3[1] = _mm256_add_epi32(x2[1], x2[14]);
    x3[14] = _mm256_sub_epi32(x2[1], x2[14]);
    x3[2] = _mm256_add_epi32(x2[2], x2[13]);
    x3[13] = _mm256_sub_epi32(x2[2], x2[13]);
    x3[3] = _mm256_add_epi32(x2[3], x2[12]);
    x3[12] = _mm256_sub_epi32(x2[3], x2[12]);
    x3[4] = _mm256_add_epi32(x2[4], x2[11]);
    x3[11] = _mm256_sub_epi32(x2[4], x2[11]);
    x3[5] = _mm256_add_epi32(x2[5], x2[10]);
    x3[10] = _mm256_sub_epi32(x2[5], x2[10]);
    x3[6] = _mm256_add_epi32(x2[6], x2[9]);
    x3[9] = _mm256_sub_epi32(x2[6], x2[9]);
    x3[7] = _mm256_add_epi32(x2[7], x2[8]);
    x3[8] = _mm256_sub_epi32(x2[7], x2[8]);
    x3[16] = x2[16];
    x3[17] = x2[17];
    x3[18] = x2[18];
    x3[19] = x2[19];
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x2[20], x2[27], x3[20],
                           x3[27], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x2[21], x2[26], x3[21],
                           x3[26], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x2[22], x2[25], x3[22],
                           x3[25], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x2[23], x2[24], x3[23],
                           x3[24], __rounding, cos_bit);
    x3[28] = x2[28];
    x3[29] = x2[29];
    x3[30] = x2[30];
    x3[31] = x2[31];
    x3[32] = _mm256_add_epi32(x2[32], x2[47]);
    x3[47] = _mm256_sub_epi32(x2[32], x2[47]);
    x3[33] = _mm256_add_epi32(x2[33], x2[46]);
    x3[46] = _mm256_sub_epi32(x2[33], x2[46]);
    x3[34] = _mm256_add_epi32(x2[34], x2[45]);
    x3[45] = _mm256_sub_epi32(x2[34], x2[45]);
    x3[35] = _mm256_add_epi32(x2[35], x2[44]);
    x3[44] = _mm256_sub_epi32(x2[35], x2[44]);
    x3[36] = _mm256_add_epi32(x2[36], x2[43]);
    x3[43] = _mm256_sub_epi32(x2[36], x2[43]);
    x3[37] = _mm256_add_epi32(x2[37], x2[42]);
    x3[42] = _mm256_sub_epi32(x2[37], x2[42]);
    x3[38] = _mm256_add_epi32(x2[38], x2[41]);
    x3[41] = _mm256_sub_epi32(x2[38], x2[41]);
    x3[39] = _mm256_add_epi32(x2[39], x2[40]);
    x3[40] = _mm256_sub_epi32(x2[39], x2[40]);
    x3[48] = _mm256_sub_epi32(x2[63], x2[48]);
    x3[63] = _mm256_add_epi32(x2[63], x2[48]);
    x3[49] = _mm256_sub_epi32(x2[62], x2[49]);
    x3[62] = _mm256_add_epi32(x2[62], x2[49]);
    x3[50] = _mm256_sub_epi32(x2[61], x2[50]);
    x3[61] = _mm256_add_epi32(x2[61], x2[50]);
    x3[51] = _mm256_sub_epi32(x2[60], x2[51]);
    x3[60] = _mm256_add_epi32(x2[60], x2[51]);
    x3[52] = _mm256_sub_epi32(x2[59], x2[52]);
    x3[59] = _mm256_add_epi32(x2[59], x2[52]);
    x3[53] = _mm256_sub_epi32(x2[58], x2[53]);
    x3[58] = _mm256_add_epi32(x2[58], x2[53]);
    x3[54] = _mm256_sub_epi32(x2[57], x2[54]);
    x3[57] = _mm256_add_epi32(x2[57], x2[54]);
    x3[55] = _mm256_sub_epi32(x2[56], x2[55]);
    x3[56] = _mm256_add_epi32(x2[56], x2[55]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage4_avx2(
    x3: &[__m256i; 64],
    x4: &mut [__m256i; 64],
    cospi_m32: __m256i,
    cospi_p32: __m256i,
    cospi_m16: __m256i,
    cospi_p48: __m256i,
    cospi_m48: __m256i,
    __rounding: __m256i,
    cos_bit: i8,
) {
    x4[0] = _mm256_add_epi32(x3[0], x3[7]);
    x4[7] = _mm256_sub_epi32(x3[0], x3[7]);
    x4[1] = _mm256_add_epi32(x3[1], x3[6]);
    x4[6] = _mm256_sub_epi32(x3[1], x3[6]);
    x4[2] = _mm256_add_epi32(x3[2], x3[5]);
    x4[5] = _mm256_sub_epi32(x3[2], x3[5]);
    x4[3] = _mm256_add_epi32(x3[3], x3[4]);
    x4[4] = _mm256_sub_epi32(x3[3], x3[4]);
    x4[8] = x3[8];
    x4[9] = x3[9];
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x3[10], x3[13], x4[10],
                           x4[13], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x3[11], x3[12], x4[11],
                           x4[12], __rounding, cos_bit);
    x4[14] = x3[14];
    x4[15] = x3[15];
    x4[16] = _mm256_add_epi32(x3[16], x3[23]);
    x4[23] = _mm256_sub_epi32(x3[16], x3[23]);
    x4[17] = _mm256_add_epi32(x3[17], x3[22]);
    x4[22] = _mm256_sub_epi32(x3[17], x3[22]);
    x4[18] = _mm256_add_epi32(x3[18], x3[21]);
    x4[21] = _mm256_sub_epi32(x3[18], x3[21]);
    x4[19] = _mm256_add_epi32(x3[19], x3[20]);
    x4[20] = _mm256_sub_epi32(x3[19], x3[20]);
    x4[24] = _mm256_sub_epi32(x3[31], x3[24]);
    x4[31] = _mm256_add_epi32(x3[31], x3[24]);
    x4[25] = _mm256_sub_epi32(x3[30], x3[25]);
    x4[30] = _mm256_add_epi32(x3[30], x3[25]);
    x4[26] = _mm256_sub_epi32(x3[29], x3[26]);
    x4[29] = _mm256_add_epi32(x3[29], x3[26]);
    x4[27] = _mm256_sub_epi32(x3[28], x3[27]);
    x4[28] = _mm256_add_epi32(x3[28], x3[27]);
    x4[32] = x3[32];
    x4[33] = x3[33];
    x4[34] = x3[34];
    x4[35] = x3[35];
    btf_32_type0_avx2_new!(cospi_m16, cospi_p48, x3[36], x3[59], x4[36],
                           x4[59], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m16, cospi_p48, x3[37], x3[58], x4[37],
                           x4[58], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m16, cospi_p48, x3[38], x3[57], x4[38],
                           x4[57], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m16, cospi_p48, x3[39], x3[56], x4[39],
                           x4[56], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m48, cospi_m16, x3[40], x3[55], x4[40],
                           x4[55], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m48, cospi_m16, x3[41], x3[54], x4[41],
                           x4[54], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m48, cospi_m16, x3[42], x3[53], x4[42],
                           x4[53], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m48, cospi_m16, x3[43], x3[52], x4[43],
                           x4[52], __rounding, cos_bit);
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
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage5_avx2(
    x4: &[__m256i; 64],
    x5: &mut [__m256i; 64],
    cospi_m32: __m256i,
    cospi_p32: __m256i,
    cospi_m16: __m256i,
    cospi_p48: __m256i,
    cospi_m48: __m256i,
    __rounding: __m256i,
    cos_bit: i8,
) {
    x5[0] = _mm256_add_epi32(x4[0], x4[3]);
    x5[3] = _mm256_sub_epi32(x4[0], x4[3]);
    x5[1] = _mm256_add_epi32(x4[1], x4[2]);
    x5[2] = _mm256_sub_epi32(x4[1], x4[2]);
    x5[4] = x4[4];
    btf_32_type0_avx2_new!(cospi_m32, cospi_p32, x4[5], x4[6], x5[5], x5[6],
                           __rounding, cos_bit);
    x5[7] = x4[7];
    x5[8] = _mm256_add_epi32(x4[8], x4[11]);
    x5[11] = _mm256_sub_epi32(x4[8], x4[11]);
    x5[9] = _mm256_add_epi32(x4[9], x4[10]);
    x5[10] = _mm256_sub_epi32(x4[9], x4[10]);
    x5[12] = _mm256_sub_epi32(x4[15], x4[12]);
    x5[15] = _mm256_add_epi32(x4[15], x4[12]);
    x5[13] = _mm256_sub_epi32(x4[14], x4[13]);
    x5[14] = _mm256_add_epi32(x4[14], x4[13]);
    x5[16] = x4[16];
    x5[17] = x4[17];
    btf_32_type0_avx2_new!(cospi_m16, cospi_p48, x4[18], x4[29], x5[18],
                           x5[29], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m16, cospi_p48, x4[19], x4[28], x5[19],
                           x5[28], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m48, cospi_m16, x4[20], x4[27], x5[20],
                           x5[27], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m48, cospi_m16, x4[21], x4[26], x5[21],
                           x5[26], __rounding, cos_bit);
    x5[22] = x4[22];
    x5[23] = x4[23];
    x5[24] = x4[24];
    x5[25] = x4[25];
    x5[30] = x4[30];
    x5[31] = x4[31];
    x5[32] = _mm256_add_epi32(x4[32], x4[39]);
    x5[39] = _mm256_sub_epi32(x4[32], x4[39]);
    x5[33] = _mm256_add_epi32(x4[33], x4[38]);
    x5[38] = _mm256_sub_epi32(x4[33], x4[38]);
    x5[34] = _mm256_add_epi32(x4[34], x4[37]);
    x5[37] = _mm256_sub_epi32(x4[34], x4[37]);
    x5[35] = _mm256_add_epi32(x4[35], x4[36]);
    x5[36] = _mm256_sub_epi32(x4[35], x4[36]);
    x5[40] = _mm256_sub_epi32(x4[47], x4[40]);
    x5[47] = _mm256_add_epi32(x4[47], x4[40]);
    x5[41] = _mm256_sub_epi32(x4[46], x4[41]);
    x5[46] = _mm256_add_epi32(x4[46], x4[41]);
    x5[42] = _mm256_sub_epi32(x4[45], x4[42]);
    x5[45] = _mm256_add_epi32(x4[45], x4[42]);
    x5[43] = _mm256_sub_epi32(x4[44], x4[43]);
    x5[44] = _mm256_add_epi32(x4[44], x4[43]);
    x5[48] = _mm256_add_epi32(x4[48], x4[55]);
    x5[55] = _mm256_sub_epi32(x4[48], x4[55]);
    x5[49] = _mm256_add_epi32(x4[49], x4[54]);
    x5[54] = _mm256_sub_epi32(x4[49], x4[54]);
    x5[50] = _mm256_add_epi32(x4[50], x4[53]);
    x5[53] = _mm256_sub_epi32(x4[50], x4[53]);
    x5[51] = _mm256_add_epi32(x4[51], x4[52]);
    x5[52] = _mm256_sub_epi32(x4[51], x4[52]);
    x5[56] = _mm256_sub_epi32(x4[63], x4[56]);
    x5[63] = _mm256_add_epi32(x4[63], x4[56]);
    x5[57] = _mm256_sub_epi32(x4[62], x4[57]);
    x5[62] = _mm256_add_epi32(x4[62], x4[57]);
    x5[58] = _mm256_sub_epi32(x4[61], x4[58]);
    x5[61] = _mm256_add_epi32(x4[61], x4[58]);
    x5[59] = _mm256_sub_epi32(x4[60], x4[59]);
    x5[60] = _mm256_add_epi32(x4[60], x4[59]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage6_avx2(
    x5: &[__m256i; 64],
    x6: &mut [__m256i; 64],
    cospi_p16: __m256i,
    cospi_p32: __m256i,
    cospi_m16: __m256i,
    cospi_p48: __m256i,
    cospi_m48: __m256i,
    cospi_m08: __m256i,
    cospi_p56: __m256i,
    cospi_m56: __m256i,
    cospi_m40: __m256i,
    cospi_p24: __m256i,
    cospi_m24: __m256i,
    __rounding: __m256i,
    cos_bit: i8,
) {
    btf_32_type0_avx2_new!(cospi_p32, cospi_p32, x5[0], x5[1], x6[0], x6[1],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p16, cospi_p48, x5[3], x5[2], x6[2], x6[3],
                           __rounding, cos_bit);
    x6[4] = _mm256_add_epi32(x5[4], x5[5]);
    x6[5] = _mm256_sub_epi32(x5[4], x5[5]);
    x6[6] = _mm256_sub_epi32(x5[7], x5[6]);
    x6[7] = _mm256_add_epi32(x5[7], x5[6]);
    x6[8] = x5[8];
    btf_32_type0_avx2_new!(cospi_m16, cospi_p48, x5[9], x5[14], x6[9], x6[14],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m48, cospi_m16, x5[10], x5[13], x6[10],
                           x6[13], __rounding, cos_bit);
    x6[11] = x5[11];
    x6[12] = x5[12];
    x6[15] = x5[15];
    x6[16] = _mm256_add_epi32(x5[16], x5[19]);
    x6[19] = _mm256_sub_epi32(x5[16], x5[19]);
    x6[17] = _mm256_add_epi32(x5[17], x5[18]);
    x6[18] = _mm256_sub_epi32(x5[17], x5[18]);
    x6[20] = _mm256_sub_epi32(x5[23], x5[20]);
    x6[23] = _mm256_add_epi32(x5[23], x5[20]);
    x6[21] = _mm256_sub_epi32(x5[22], x5[21]);
    x6[22] = _mm256_add_epi32(x5[22], x5[21]);
    x6[24] = _mm256_add_epi32(x5[24], x5[27]);
    x6[27] = _mm256_sub_epi32(x5[24], x5[27]);
    x6[25] = _mm256_add_epi32(x5[25], x5[26]);
    x6[26] = _mm256_sub_epi32(x5[25], x5[26]);
    x6[28] = _mm256_sub_epi32(x5[31], x5[28]);
    x6[31] = _mm256_add_epi32(x5[31], x5[28]);
    x6[29] = _mm256_sub_epi32(x5[30], x5[29]);
    x6[30] = _mm256_add_epi32(x5[30], x5[29]);
    x6[32] = x5[32];
    x6[33] = x5[33];
    btf_32_type0_avx2_new!(cospi_m08, cospi_p56, x5[34], x5[61], x6[34],
                           x6[61], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m08, cospi_p56, x5[35], x5[60], x6[35],
                           x6[60], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m56, cospi_m08, x5[36], x5[59], x6[36],
                           x6[59], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m56, cospi_m08, x5[37], x5[58], x6[37],
                           x6[58], __rounding, cos_bit);
    x6[38] = x5[38];
    x6[39] = x5[39];
    x6[40] = x5[40];
    x6[41] = x5[41];
    btf_32_type0_avx2_new!(cospi_m40, cospi_p24, x5[42], x5[53], x6[42],
                           x6[53], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m40, cospi_p24, x5[43], x5[52], x6[43],
                           x6[52], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m24, cospi_m40, x5[44], x5[51], x6[44],
                           x6[51], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m24, cospi_m40, x5[45], x5[50], x6[45],
                           x6[50], __rounding, cos_bit);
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
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage7_avx2(
    x6: &[__m256i; 64],
    x7: &mut [__m256i; 64],
    cospi_p08: __m256i,
    cospi_p56: __m256i,
    cospi_p40: __m256i,
    cospi_p24: __m256i,
    cospi_m08: __m256i,
    cospi_m56: __m256i,
    cospi_m40: __m256i,
    cospi_m24: __m256i,
    __rounding: __m256i,
    cos_bit: i8,
) {
    x7[0] = x6[0];
    x7[1] = x6[1];
    x7[2] = x6[2];
    x7[3] = x6[3];
    btf_32_type0_avx2_new!(cospi_p08, cospi_p56, x6[7], x6[4], x7[4], x7[7],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p40, cospi_p24, x6[6], x6[5], x7[5], x7[6],
                           __rounding, cos_bit);
    x7[8] = _mm256_add_epi32(x6[8], x6[9]);
    x7[9] = _mm256_sub_epi32(x6[8], x6[9]);
    x7[10] = _mm256_sub_epi32(x6[11], x6[10]);
    x7[11] = _mm256_add_epi32(x6[11], x6[10]);
    x7[12] = _mm256_add_epi32(x6[12], x6[13]);
    x7[13] = _mm256_sub_epi32(x6[12], x6[13]);
    x7[14] = _mm256_sub_epi32(x6[15], x6[14]);
    x7[15] = _mm256_add_epi32(x6[15], x6[14]);
    x7[16] = x6[16];
    btf_32_type0_avx2_new!(cospi_m08, cospi_p56, x6[17], x6[30], x7[17],
                           x7[30], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m56, cospi_m08, x6[18], x6[29], x7[18],
                           x7[29], __rounding, cos_bit);
    x7[19] = x6[19];
    x7[20] = x6[20];
    btf_32_type0_avx2_new!(cospi_m40, cospi_p24, x6[21], x6[26], x7[21],
                           x7[26], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m24, cospi_m40, x6[22], x6[25], x7[22],
                           x7[25], __rounding, cos_bit);
    x7[23] = x6[23];
    x7[24] = x6[24];
    x7[27] = x6[27];
    x7[28] = x6[28];
    x7[31] = x6[31];
    x7[32] = _mm256_add_epi32(x6[32], x6[35]);
    x7[35] = _mm256_sub_epi32(x6[32], x6[35]);
    x7[33] = _mm256_add_epi32(x6[33], x6[34]);
    x7[34] = _mm256_sub_epi32(x6[33], x6[34]);
    x7[36] = _mm256_sub_epi32(x6[39], x6[36]);
    x7[39] = _mm256_add_epi32(x6[39], x6[36]);
    x7[37] = _mm256_sub_epi32(x6[38], x6[37]);
    x7[38] = _mm256_add_epi32(x6[38], x6[37]);
    x7[40] = _mm256_add_epi32(x6[40], x6[43]);
    x7[43] = _mm256_sub_epi32(x6[40], x6[43]);
    x7[41] = _mm256_add_epi32(x6[41], x6[42]);
    x7[42] = _mm256_sub_epi32(x6[41], x6[42]);
    x7[44] = _mm256_sub_epi32(x6[47], x6[44]);
    x7[47] = _mm256_add_epi32(x6[47], x6[44]);
    x7[45] = _mm256_sub_epi32(x6[46], x6[45]);
    x7[46] = _mm256_add_epi32(x6[46], x6[45]);
    x7[48] = _mm256_add_epi32(x6[48], x6[51]);
    x7[51] = _mm256_sub_epi32(x6[48], x6[51]);
    x7[49] = _mm256_add_epi32(x6[49], x6[50]);
    x7[50] = _mm256_sub_epi32(x6[49], x6[50]);
    x7[52] = _mm256_sub_epi32(x6[55], x6[52]);
    x7[55] = _mm256_add_epi32(x6[55], x6[52]);
    x7[53] = _mm256_sub_epi32(x6[54], x6[53]);
    x7[54] = _mm256_add_epi32(x6[54], x6[53]);
    x7[56] = _mm256_add_epi32(x6[56], x6[59]);
    x7[59] = _mm256_sub_epi32(x6[56], x6[59]);
    x7[57] = _mm256_add_epi32(x6[57], x6[58]);
    x7[58] = _mm256_sub_epi32(x6[57], x6[58]);
    x7[60] = _mm256_sub_epi32(x6[63], x6[60]);
    x7[63] = _mm256_add_epi32(x6[63], x6[60]);
    x7[61] = _mm256_sub_epi32(x6[62], x6[61]);
    x7[62] = _mm256_add_epi32(x6[62], x6[61]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage8_avx2(
    x7: &[__m256i; 64],
    x8: &mut [__m256i; 64],
    cospi: &[i32; 64],
    __rounding: __m256i,
    cos_bit: i8,
) {
    let cospi_p60: __m256i = _mm256_set1_epi32(cospi[60]);
    let cospi_p04: __m256i = _mm256_set1_epi32(cospi[4]);
    let cospi_p28: __m256i = _mm256_set1_epi32(cospi[28]);
    let cospi_p36: __m256i = _mm256_set1_epi32(cospi[36]);
    let cospi_p44: __m256i = _mm256_set1_epi32(cospi[44]);
    let cospi_p20: __m256i = _mm256_set1_epi32(cospi[20]);
    let cospi_p12: __m256i = _mm256_set1_epi32(cospi[12]);
    let cospi_p52: __m256i = _mm256_set1_epi32(cospi[52]);
    let cospi_m04: __m256i = _mm256_set1_epi32(-cospi[4]);
    let cospi_m60: __m256i = _mm256_set1_epi32(-cospi[60]);
    let cospi_m36: __m256i = _mm256_set1_epi32(-cospi[36]);
    let cospi_m28: __m256i = _mm256_set1_epi32(-cospi[28]);
    let cospi_m20: __m256i = _mm256_set1_epi32(-cospi[20]);
    let cospi_m44: __m256i = _mm256_set1_epi32(-cospi[44]);
    let cospi_m52: __m256i = _mm256_set1_epi32(-cospi[52]);
    let cospi_m12: __m256i = _mm256_set1_epi32(-cospi[12]);

    x8[0] = x7[0];
    x8[1] = x7[1];
    x8[2] = x7[2];
    x8[3] = x7[3];
    x8[4] = x7[4];
    x8[5] = x7[5];
    x8[6] = x7[6];
    x8[7] = x7[7];

    btf_32_type0_avx2_new!(cospi_p04, cospi_p60, x7[15], x7[8], x8[8], x8[15],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p36, cospi_p28, x7[14], x7[9], x8[9], x8[14],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p20, cospi_p44, x7[13], x7[10], x8[10], x8[13],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p52, cospi_p12, x7[12], x7[11], x8[11], x8[12],
                           __rounding, cos_bit);
    x8[16] = _mm256_add_epi32(x7[16], x7[17]);
    x8[17] = _mm256_sub_epi32(x7[16], x7[17]);
    x8[18] = _mm256_sub_epi32(x7[19], x7[18]);
    x8[19] = _mm256_add_epi32(x7[19], x7[18]);
    x8[20] = _mm256_add_epi32(x7[20], x7[21]);
    x8[21] = _mm256_sub_epi32(x7[20], x7[21]);
    x8[22] = _mm256_sub_epi32(x7[23], x7[22]);
    x8[23] = _mm256_add_epi32(x7[23], x7[22]);
    x8[24] = _mm256_add_epi32(x7[24], x7[25]);
    x8[25] = _mm256_sub_epi32(x7[24], x7[25]);
    x8[26] = _mm256_sub_epi32(x7[27], x7[26]);
    x8[27] = _mm256_add_epi32(x7[27], x7[26]);
    x8[28] = _mm256_add_epi32(x7[28], x7[29]);
    x8[29] = _mm256_sub_epi32(x7[28], x7[29]);
    x8[30] = _mm256_sub_epi32(x7[31], x7[30]);
    x8[31] = _mm256_add_epi32(x7[31], x7[30]);
    x8[32] = x7[32];
    btf_32_type0_avx2_new!(cospi_m04, cospi_p60, x7[33], x7[62], x8[33], x8[62],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m60, cospi_m04, x7[34], x7[61], x8[34], x8[61],
                           __rounding, cos_bit);
    x8[35] = x7[35];
    x8[36] = x7[36];
    btf_32_type0_avx2_new!(cospi_m36, cospi_p28, x7[37], x7[58], x8[37], x8[58],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m28, cospi_m36, x7[38], x7[57], x8[38], x8[57],
                           __rounding, cos_bit);
    x8[39] = x7[39];
    x8[40] = x7[40];
    btf_32_type0_avx2_new!(cospi_m20, cospi_p44, x7[41], x7[54], x8[41], x8[54],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m44, cospi_m20, x7[42], x7[53], x8[42], x8[53],
                           __rounding, cos_bit);
    x8[43] = x7[43];
    x8[44] = x7[44];
    btf_32_type0_avx2_new!(cospi_m52, cospi_p12, x7[45], x7[50], x8[45], x8[50],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_m12, cospi_m52, x7[46], x7[49], x8[46], x8[49],
                           __rounding, cos_bit);
    x8[47] = x7[47];
    x8[48] = x7[48];
    x8[51] = x7[51];
    x8[52] = x7[52];
    x8[55] = x7[55];
    x8[56] = x7[56];
    x8[59] = x7[59];
    x8[60] = x7[60];
    x8[63] = x7[63];
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage9_avx2(
    x8: &[__m256i; 64],
    x9: &mut [__m256i; 64],
    cospi: &[i32; 64],
    __rounding: __m256i,
    cos_bit: i8,
) {
    let cospi_p62: __m256i = _mm256_set1_epi32(cospi[62]);
    let cospi_p02: __m256i = _mm256_set1_epi32(cospi[2]);
    let cospi_p30: __m256i = _mm256_set1_epi32(cospi[30]);
    let cospi_p34: __m256i = _mm256_set1_epi32(cospi[34]);
    let cospi_p46: __m256i = _mm256_set1_epi32(cospi[46]);
    let cospi_p18: __m256i = _mm256_set1_epi32(cospi[18]);
    let cospi_p14: __m256i = _mm256_set1_epi32(cospi[14]);
    let cospi_p50: __m256i = _mm256_set1_epi32(cospi[50]);
    let cospi_p54: __m256i = _mm256_set1_epi32(cospi[54]);
    let cospi_p10: __m256i = _mm256_set1_epi32(cospi[10]);
    let cospi_p22: __m256i = _mm256_set1_epi32(cospi[22]);
    let cospi_p42: __m256i = _mm256_set1_epi32(cospi[42]);
    let cospi_p38: __m256i = _mm256_set1_epi32(cospi[38]);
    let cospi_p26: __m256i = _mm256_set1_epi32(cospi[26]);
    let cospi_p06: __m256i = _mm256_set1_epi32(cospi[6]);
    let cospi_p58: __m256i = _mm256_set1_epi32(cospi[58]);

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
    btf_32_type0_avx2_new!(cospi_p02, cospi_p62, x8[31], x8[16], x9[16], x9[31],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p34, cospi_p30, x8[30], x8[17], x9[17], x9[30],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p18, cospi_p46, x8[29], x8[18], x9[18], x9[29],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p50, cospi_p14, x8[28], x8[19], x9[19], x9[28],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p10, cospi_p54, x8[27], x8[20], x9[20], x9[27],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p42, cospi_p22, x8[26], x8[21], x9[21], x9[26],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p26, cospi_p38, x8[25], x8[22], x9[22], x9[25],
                           __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p58, cospi_p06, x8[24], x8[23], x9[23], x9[24],
                           __rounding, cos_bit);
    x9[32] = _mm256_add_epi32(x8[32], x8[33]);
    x9[33] = _mm256_sub_epi32(x8[32], x8[33]);
    x9[34] = _mm256_sub_epi32(x8[35], x8[34]);
    x9[35] = _mm256_add_epi32(x8[35], x8[34]);
    x9[36] = _mm256_add_epi32(x8[36], x8[37]);
    x9[37] = _mm256_sub_epi32(x8[36], x8[37]);
    x9[38] = _mm256_sub_epi32(x8[39], x8[38]);
    x9[39] = _mm256_add_epi32(x8[39], x8[38]);
    x9[40] = _mm256_add_epi32(x8[40], x8[41]);
    x9[41] = _mm256_sub_epi32(x8[40], x8[41]);
    x9[42] = _mm256_sub_epi32(x8[43], x8[42]);
    x9[43] = _mm256_add_epi32(x8[43], x8[42]);
    x9[44] = _mm256_add_epi32(x8[44], x8[45]);
    x9[45] = _mm256_sub_epi32(x8[44], x8[45]);
    x9[46] = _mm256_sub_epi32(x8[47], x8[46]);
    x9[47] = _mm256_add_epi32(x8[47], x8[46]);
    x9[48] = _mm256_add_epi32(x8[48], x8[49]);
    x9[49] = _mm256_sub_epi32(x8[48], x8[49]);
    x9[50] = _mm256_sub_epi32(x8[51], x8[50]);
    x9[51] = _mm256_add_epi32(x8[51], x8[50]);
    x9[52] = _mm256_add_epi32(x8[52], x8[53]);
    x9[53] = _mm256_sub_epi32(x8[52], x8[53]);
    x9[54] = _mm256_sub_epi32(x8[55], x8[54]);
    x9[55] = _mm256_add_epi32(x8[55], x8[54]);
    x9[56] = _mm256_add_epi32(x8[56], x8[57]);
    x9[57] = _mm256_sub_epi32(x8[56], x8[57]);
    x9[58] = _mm256_sub_epi32(x8[59], x8[58]);
    x9[59] = _mm256_add_epi32(x8[59], x8[58]);
    x9[60] = _mm256_add_epi32(x8[60], x8[61]);
    x9[61] = _mm256_sub_epi32(x8[60], x8[61]);
    x9[62] = _mm256_sub_epi32(x8[63], x8[62]);
    x9[63] = _mm256_add_epi32(x8[63], x8[62]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_stage10_avx2(
    x9: &[__m256i; 64],
    x10: &mut [__m256i; 64],
    cospi: &[i32; 64],
    __rounding: __m256i,
    cos_bit: i8,
) {
    let cospi_p63: __m256i = _mm256_set1_epi32(cospi[63]);
    let cospi_p01: __m256i = _mm256_set1_epi32(cospi[1]);
    let cospi_p31: __m256i = _mm256_set1_epi32(cospi[31]);
    let cospi_p33: __m256i = _mm256_set1_epi32(cospi[33]);
    let cospi_p47: __m256i = _mm256_set1_epi32(cospi[47]);
    let cospi_p17: __m256i = _mm256_set1_epi32(cospi[17]);
    let cospi_p15: __m256i = _mm256_set1_epi32(cospi[15]);
    let cospi_p49: __m256i = _mm256_set1_epi32(cospi[49]);
    let cospi_p55: __m256i = _mm256_set1_epi32(cospi[55]);
    let cospi_p09: __m256i = _mm256_set1_epi32(cospi[9]);
    let cospi_p23: __m256i = _mm256_set1_epi32(cospi[23]);
    let cospi_p41: __m256i = _mm256_set1_epi32(cospi[41]);
    let cospi_p39: __m256i = _mm256_set1_epi32(cospi[39]);
    let cospi_p25: __m256i = _mm256_set1_epi32(cospi[25]);
    let cospi_p07: __m256i = _mm256_set1_epi32(cospi[7]);
    let cospi_p57: __m256i = _mm256_set1_epi32(cospi[57]);
    let cospi_p59: __m256i = _mm256_set1_epi32(cospi[59]);
    let cospi_p05: __m256i = _mm256_set1_epi32(cospi[5]);
    let cospi_p27: __m256i = _mm256_set1_epi32(cospi[27]);
    let cospi_p37: __m256i = _mm256_set1_epi32(cospi[37]);
    let cospi_p43: __m256i = _mm256_set1_epi32(cospi[43]);
    let cospi_p21: __m256i = _mm256_set1_epi32(cospi[21]);
    let cospi_p11: __m256i = _mm256_set1_epi32(cospi[11]);
    let cospi_p53: __m256i = _mm256_set1_epi32(cospi[53]);
    let cospi_p51: __m256i = _mm256_set1_epi32(cospi[51]);
    let cospi_p13: __m256i = _mm256_set1_epi32(cospi[13]);
    let cospi_p19: __m256i = _mm256_set1_epi32(cospi[19]);
    let cospi_p45: __m256i = _mm256_set1_epi32(cospi[45]);
    let cospi_p35: __m256i = _mm256_set1_epi32(cospi[35]);
    let cospi_p29: __m256i = _mm256_set1_epi32(cospi[29]);
    let cospi_p03: __m256i = _mm256_set1_epi32(cospi[3]);
    let cospi_p61: __m256i = _mm256_set1_epi32(cospi[61]);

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
    btf_32_type0_avx2_new!(cospi_p01, cospi_p63, x9[63], x9[32], x10[32],
                           x10[63], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p33, cospi_p31, x9[62], x9[33], x10[33],
                           x10[62], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p17, cospi_p47, x9[61], x9[34], x10[34],
                           x10[61], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p49, cospi_p15, x9[60], x9[35], x10[35],
                           x10[60], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p09, cospi_p55, x9[59], x9[36], x10[36],
                           x10[59], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p41, cospi_p23, x9[58], x9[37], x10[37],
                           x10[58], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p25, cospi_p39, x9[57], x9[38], x10[38],
                           x10[57], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p57, cospi_p07, x9[56], x9[39], x10[39],
                           x10[56], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p05, cospi_p59, x9[55], x9[40], x10[40],
                           x10[55], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p37, cospi_p27, x9[54], x9[41], x10[41],
                           x10[54], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p21, cospi_p43, x9[53], x9[42], x10[42],
                           x10[53], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p53, cospi_p11, x9[52], x9[43], x10[43],
                           x10[52], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p13, cospi_p51, x9[51], x9[44], x10[44],
                           x10[51], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p45, cospi_p19, x9[50], x9[45], x10[45],
                           x10[50], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p29, cospi_p35, x9[49], x9[46], x10[46],
                           x10[49], __rounding, cos_bit);
    btf_32_type0_avx2_new!(cospi_p61, cospi_p03, x9[48], x9[47], x10[47],
                           x10[48], __rounding, cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_arr_avx2(input: &[__m256i; 64], cos_bit: i8) -> [__m256i; 64] {
    let cospi = cospi_slice(cos_bit as i32);
    let __rounding = _mm256_set1_epi32(1 << (cos_bit - 1));
    let cospi_m32 = _mm256_set1_epi32(-cospi[32]);
    let cospi_p32 = _mm256_set1_epi32(cospi[32]);
    let cospi_m16 = _mm256_set1_epi32(-cospi[16]);
    let cospi_p48 = _mm256_set1_epi32(cospi[48]);
    let cospi_m48 = _mm256_set1_epi32(-cospi[48]);
    let cospi_p16 = _mm256_set1_epi32(cospi[16]);
    let cospi_m08 = _mm256_set1_epi32(-cospi[8]);
    let cospi_p56 = _mm256_set1_epi32(cospi[56]);
    let cospi_m56 = _mm256_set1_epi32(-cospi[56]);
    let cospi_m40 = _mm256_set1_epi32(-cospi[40]);
    let cospi_p24 = _mm256_set1_epi32(cospi[24]);
    let cospi_m24 = _mm256_set1_epi32(-cospi[24]);
    let cospi_p08 = _mm256_set1_epi32(cospi[8]);
    let cospi_p40 = _mm256_set1_epi32(cospi[40]);

    // stage 1
    let mut x1 = [_mm256_setzero_si256(); 64];
    for i in 0..32 {
        x1[i] = _mm256_add_epi32(input[i], input[63 - i]);
        x1[63 - i] = _mm256_sub_epi32(input[i], input[63 - i]);
    }

    // stage 2
    let mut x2 = [_mm256_setzero_si256(); 64];
    fdct64_stage2_avx2(&x1, &mut x2, cospi_m32, cospi_p32, __rounding, cos_bit);
    // stage 3
    fdct64_stage3_avx2(&x2, &mut x1, cospi_m32, cospi_p32, __rounding, cos_bit);
    // stage 4
    fdct64_stage4_avx2(
        &x1,
        &mut x2,
        cospi_m32,
        cospi_p32,
        cospi_m16,
        cospi_p48,
        cospi_m48,
        __rounding,
        cos_bit,
    );
    // stage 5
    fdct64_stage5_avx2(
        &x2,
        &mut x1,
        cospi_m32,
        cospi_p32,
        cospi_m16,
        cospi_p48,
        cospi_m48,
        __rounding,
        cos_bit,
    );
    // stage 6
    fdct64_stage6_avx2(
        &x1,
        &mut x2,
        cospi_p16,
        cospi_p32,
        cospi_m16,
        cospi_p48,
        cospi_m48,
        cospi_m08,
        cospi_p56,
        cospi_m56,
        cospi_m40,
        cospi_p24,
        cospi_m24,
        __rounding,
        cos_bit,
    );
    // stage 7
    fdct64_stage7_avx2(
        &x2,
        &mut x1,
        cospi_p08,
        cospi_p56,
        cospi_p40,
        cospi_p24,
        cospi_m08,
        cospi_m56,
        cospi_m40,
        cospi_m24,
        __rounding,
        cos_bit,
    );
    // stage 8
    fdct64_stage8_avx2(&x1, &mut x2, cospi, __rounding, cos_bit);
    // stage 9
    fdct64_stage9_avx2(&x2, &mut x1, cospi, __rounding, cos_bit);
    // stage 10
    fdct64_stage10_avx2(&x1, &mut x2, cospi, __rounding, cos_bit);

    // stage 11
    let mut out = [_mm256_setzero_si256(); 64];
    out[0] = x2[0];
    out[63] = x2[63];
    out[1] = x2[32];
    out[62] = x2[31];
    out[2] = x2[16];
    out[61] = x2[47];
    out[3] = x2[48];
    out[60] = x2[15];
    out[4] = x2[8];
    out[59] = x2[55];
    out[5] = x2[40];
    out[58] = x2[23];
    out[6] = x2[24];
    out[57] = x2[39];
    out[7] = x2[56];
    out[56] = x2[7];
    out[8] = x2[4];
    out[55] = x2[59];
    out[9] = x2[36];
    out[54] = x2[27];
    out[10] = x2[20];
    out[53] = x2[43];
    out[11] = x2[52];
    out[52] = x2[11];
    out[12] = x2[12];
    out[51] = x2[51];
    out[13] = x2[44];
    out[50] = x2[19];
    out[14] = x2[28];
    out[49] = x2[35];
    out[15] = x2[60];
    out[48] = x2[3];
    out[16] = x2[2];
    out[47] = x2[61];
    out[17] = x2[34];
    out[46] = x2[29];
    out[18] = x2[18];
    out[45] = x2[45];
    out[19] = x2[50];
    out[44] = x2[13];
    out[20] = x2[10];
    out[43] = x2[53];
    out[21] = x2[42];
    out[42] = x2[21];
    out[22] = x2[26];
    out[41] = x2[37];
    out[23] = x2[58];
    out[40] = x2[5];
    out[24] = x2[6];
    out[39] = x2[57];
    out[25] = x2[38];
    out[38] = x2[25];
    out[26] = x2[22];
    out[37] = x2[41];
    out[27] = x2[54];
    out[36] = x2[9];
    out[28] = x2[14];
    out[35] = x2[49];
    out[29] = x2[46];
    out[34] = x2[17];
    out[30] = x2[30];
    out[33] = x2[33];
    out[31] = x2[62];
    out[32] = x2[1];
    out
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_inplace_strided_avx2(buf: &mut [__m256i], off: usize, stride: usize, cos_bit: i8) {
    let mut in_arr = [_mm256_setzero_si256(); 64];
    for k in 0..64 {
        in_arr[k] = buf[off + k * stride];
    }
    let out_arr = fdct64_arr_avx2(&in_arr, cos_bit);
    for k in 0..64 {
        buf[off + k * stride] = out_arr[k];
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_strided_avx2(
    input: &[__m256i],
    in_off: usize,
    instride: usize,
    output: &mut [__m256i],
    out_off: usize,
    outstride: usize,
    cos_bit: i8,
) {
    let mut in_arr = [_mm256_setzero_si256(); 64];
    for k in 0..64 {
        in_arr[k] = input[in_off + k * instride];
    }
    let out_arr = fdct64_arr_avx2(&in_arr, cos_bit);
    for k in 0..64 {
        output[out_off + k * outstride] = out_arr[k];
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_64x64_safe_avx2(buf0: &mut [__m256i; 512], shifts: [i32; 3]) {
    let mut buf1 = [_mm256_setzero_si256(); 512];
    let txw_idx = get_txw_idx(TX_64X64) as usize;
    let txh_idx = get_txh_idx(TX_64X64) as usize;
    let cos_bit_col = av1_fwd_cos_bit_col[txw_idx][txh_idx];
    let cos_bit_row = av1_fwd_cos_bit_row[txw_idx][txh_idx];
    let width = tx_size_wide[TX_64X64 as usize] as usize;
    let height = tx_size_high[TX_64X64 as usize] as usize;
    let width_div16 = width >> 4;
    let width_div8 = width >> 3;

    for i in 0..width_div16 {
        let c0 = i << 1;
        let c1 = c0 + 1;
        round_shift_32_8xn_avx2(buf0, c0, height, shifts[0], width_div8);
        round_shift_32_8xn_avx2(buf0, c1, height, shifts[0], width_div8);
        fdct64_inplace_strided_avx2(buf0, c0, width_div8, cos_bit_col);
        fdct64_inplace_strided_avx2(buf0, c1, width_div8, cos_bit_col);
        round_shift_32_8xn_avx2(buf0, c0, height, shifts[1], width_div8);
        round_shift_32_8xn_avx2(buf0, c1, height, shifts[1], width_div8);
    }

    let mut r = 0;
    while r < height {
        for c in 0..width_div8 {
            fwd_txfm_transpose_8x8_avx2(
                buf0,
                r * width_div8 + c,
                width_div8,
                &mut buf1,
                c * 8 * width_div8 + (r >> 3),
                width_div8,
            );
        }
        r += 8;
    }

    for i in 0..2usize {
        let c0 = i << 1;
        let c1 = c0 + 1;
        fdct64_strided_avx2(&buf1, c0, width_div8, buf0, c0, width_div16, cos_bit_row);
        fdct64_strided_avx2(&buf1, c1, width_div8, buf0, c1, width_div16, cos_bit_row);
        round_shift_32_8xn_avx2(buf0, c0, height >> 1, shifts[2], width_div16);
        round_shift_32_8xn_avx2(buf0, c1, height >> 1, shifts[2], width_div16);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn fwd_txfm2d_64x64_entry_avx2(
    tx_type: TX_TYPE,
    shifts: [i32; 3],
    mut load_strip_row: impl FnMut(isize, isize) -> __m256i,
    store_row: impl FnMut(isize, __m256i),
) {
    debug_assert!(tx_type == DCT_DCT);
    let mut buf0 = [_mm256_setzero_si256(); 512];
    for i in 0..4usize {
        let col_off = (i << 4) as isize;
        let strip = load_rows_16xn_core_avx2::<64>(0, |r| load_strip_row(col_off, r));
        unpack_rows_16xn_avx2(&strip, &mut buf0, i << 1, 8, 0);
    }
    fwd_txfm2d_64x64_safe_avx2(&mut buf0, shifts);
    store_buffer_core_avx2(&buf0[..128], store_row);
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x64_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: caller guarantees `input` has 64 rows of 64 initialized `i16` values spaced
    // by `stride`, and `output` is 32-byte aligned with 1024 writable `i32` slots (the
    // top-left 32x32 coefficients). `av1_fwd_txfm_shift_ls[TX_64X64]` points to a static
    // `[i8; 3]`.
    let shift = av1_fwd_txfm_shift_ls[TX_64X64 as usize];
    fwd_txfm2d_64x64_entry_avx2(
        tx_type,
        [*shift.add(0) as i32, *shift.add(1) as i32, *shift.add(2) as i32],
        |col, r| _mm256_loadu_si256(input.offset(r * stride as isize + col) as *const __m256i),
        |i, v| _mm256_store_si256(output.offset(i * 8) as *mut __m256i, v),
    );
}
