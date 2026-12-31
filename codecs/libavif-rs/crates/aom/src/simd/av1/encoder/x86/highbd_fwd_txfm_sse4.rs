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

// Translated from upstream/aom/av1/encoder/x86/highbd_fwd_txfm_sse4.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse4.1. Function
// names, helper structure, comments, constants, and intrinsic sequences follow
// the original; every function carries `#[target_feature(enable = "sse4.1")]`.
// CONFIG_REALTIME_ONLY is 0 in the translated configuration, so the
// `#if !CONFIG_REALTIME_ONLY` parts are included.
// Pure-vector 1D/2D transform cores, rounding, transposition, and buffer-flip
// helpers run in safe `#[target_feature(enable = "sse4.1")]` functions over
// value arrays; raw-pointer RTCD entrypoints and fnptr-table shims remain
// `unsafe fn` with explicit `SAFETY:` contracts.
#![allow(clippy::all)]

use core::arch::x86_64::*;

use crate::av1::common::av1_txfm::{
    cospi_slice, get_flip_cfg, get_txh_idx, get_txw_idx, sinpi_slice,
};
use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::encoder::av1_fwd_txfm2d::{
    av1_fwd_cos_bit_col, av1_fwd_cos_bit_row, av1_fwd_txfm_shift_ls,
};
use crate::simd::aom_dsp__x86__transpose_sse2::transpose_32bit_4x4;
use crate::simd::aom_dsp__x86__txfm_common_sse2::mm_reverse_epi16;
use crate::simd::av1__common__x86__av1_txfm_sse4::av1_round_shift_rect_array_32_sse4_1;
use crate::simd::av1__common__x86__highbd_txfm_utility_sse4::{
    fwd_transform_1d_sse4_1, transpose_8nx8n, transpose_8x8,
};
use crate::simd::av1__encoder__x86__av1_txfm1d_sse4::{
    av1_fdct32_sse4_1, av1_fdct64_sse4_1, av1_idtx32_sse4_1,
};

// From aom_dsp/txfm_common.h and av1/common/enums.h. The constants are `int`
// valued as in the C switch statements.
pub type TX_TYPE = u8;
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

type TX_SIZE = u8;
const TX_4X4: i32 = 0;
const TX_8X8: i32 = 1;
const TX_16X16: i32 = 2;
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

// From av1/common/av1_txfm.h.
const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
const NewSqrt2: i32 = 5793;

#[inline]
#[target_feature(enable = "sse4.1")]
fn half_btf_sse4_1_val(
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
fn transpose_32bit_4x4_val(x: [__m128i; 4]) -> [__m128i; 4] {
    let u0 = _mm_unpacklo_epi32(x[0], x[1]);
    let u1 = _mm_unpackhi_epi32(x[0], x[1]);
    let u2 = _mm_unpacklo_epi32(x[2], x[3]);
    let u3 = _mm_unpackhi_epi32(x[2], x[3]);
    [
        _mm_unpacklo_epi64(u0, u2),
        _mm_unpackhi_epi64(u0, u2),
        _mm_unpacklo_epi64(u1, u3),
        _mm_unpackhi_epi64(u1, u3),
    ]
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn transpose_8x8_val(in_: &[__m128i; 16]) -> [__m128i; 16] {
    let mut out = [_mm_setzero_si128(); 16];
    let t0 = transpose_32bit_4x4_val([in_[0], in_[2], in_[4], in_[6]]);
    let t1 = transpose_32bit_4x4_val([in_[1], in_[3], in_[5], in_[7]]);
    let t2 = transpose_32bit_4x4_val([in_[8], in_[10], in_[12], in_[14]]);
    let t3 = transpose_32bit_4x4_val([in_[9], in_[11], in_[13], in_[15]]);
    out[0] = t0[0];
    out[2] = t0[1];
    out[4] = t0[2];
    out[6] = t0[3];
    out[8] = t1[0];
    out[10] = t1[1];
    out[12] = t1[2];
    out[14] = t1[3];
    out[1] = t2[0];
    out[3] = t2[1];
    out[5] = t2[2];
    out[7] = t2[3];
    out[9] = t3[0];
    out[11] = t3[1];
    out[13] = t3[2];
    out[15] = t3[3];
    out
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn transpose_16x16_into(in_: &[__m128i; 64], out: &mut [__m128i; 64]) {
    macro_rules! t4x4 {
        ($s:literal, $d:literal) => {{
            let t = transpose_32bit_4x4_val([in_[$s], in_[$s + 4], in_[$s + 8], in_[$s + 12]]);
            out[$d] = t[0];
            out[$d + 4] = t[1];
            out[$d + 8] = t[2];
            out[$d + 12] = t[3];
        }};
    }
    t4x4!(0, 0);
    t4x4!(1, 16);
    t4x4!(16, 1);
    t4x4!(17, 17);
    t4x4!(2, 32);
    t4x4!(3, 48);
    t4x4!(18, 33);
    t4x4!(19, 49);
    t4x4!(32, 2);
    t4x4!(33, 18);
    t4x4!(48, 3);
    t4x4!(49, 19);
    t4x4!(34, 34);
    t4x4!(35, 50);
    t4x4!(50, 35);
    t4x4!(51, 51);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_4x4_post(mut v: [__m128i; 4], fliplr: i32, shift: i32) -> [__m128i; 4] {
    if fliplr != 0 {
        for x in &mut v {
            *x = _mm_shufflelo_epi16::<0x1b>(*x);
        }
    }
    let sh = _mm_cvtsi32_si128(shift);
    for x in &mut v {
        *x = _mm_sll_epi32(_mm_cvtepi16_epi32(*x), sh);
    }
    v
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_8x8_post(mut rows: [__m128i; 8], fliplr: i32, shift: i32) -> [__m128i; 16] {
    if fliplr != 0 {
        for r in &mut rows {
            *r = mm_reverse_epi16(*r);
        }
    }
    let sh = _mm_cvtsi32_si128(shift);
    let mut out = [_mm_setzero_si128(); 16];
    for i in 0..8 {
        let u = _mm_unpackhi_epi64(rows[i], rows[i]);
        out[2 * i] = _mm_sll_epi32(_mm_cvtepi16_epi32(rows[i]), sh);
        out[2 * i + 1] = _mm_sll_epi32(_mm_cvtepi16_epi32(u), sh);
    }
    out
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn store_output_w4(out: *mut i32, in_: *const __m128i, stride: i32, out_size: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `in_` has `out_size` readable `__m128i`s, and `out` has `out_size` 16-byte-aligned rows of 4 `i32`s at `stride`.
    for i in 0..out_size {
        _mm_store_si128(
            out.offset((i * stride) as isize) as *mut __m128i,
            *in_.offset(i as isize),
        );
    }
}

// av1_fwht4x4_sse4_1 is not translated (see the translation notes).

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_4x4(
    input: *const i16,
    in_: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 4 `i16`s at `stride`, and `in_` points to 4 writable `__m128i`s.
    let raw = if flipud == 0 {
        [
            _mm_loadl_epi64(input.offset((0 * stride) as isize) as *const __m128i),
            _mm_loadl_epi64(input.offset((1 * stride) as isize) as *const __m128i),
            _mm_loadl_epi64(input.offset((2 * stride) as isize) as *const __m128i),
            _mm_loadl_epi64(input.offset((3 * stride) as isize) as *const __m128i),
        ]
    } else {
        [
            _mm_loadl_epi64(input.offset((3 * stride) as isize) as *const __m128i),
            _mm_loadl_epi64(input.offset((2 * stride) as isize) as *const __m128i),
            _mm_loadl_epi64(input.offset((1 * stride) as isize) as *const __m128i),
            _mm_loadl_epi64(input.offset((0 * stride) as isize) as *const __m128i),
        ]
    };
    let out = load_buffer_4x4_post(raw, fliplr, shift);
    for i in 0..4 {
        *in_.add(i) = out[i];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct4x4_col(x: [__m128i; 4], bit: i32) -> [__m128i; 4] {
    let cospi = cospi_slice(bit);
    let cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let sh = _mm_cvtsi32_si128(bit);

    let s0 = _mm_add_epi32(x[0], x[3]);
    let s3 = _mm_sub_epi32(x[0], x[3]);
    let s1 = _mm_add_epi32(x[1], x[2]);
    let s2 = _mm_sub_epi32(x[1], x[2]);

    // btf_32_sse4_1_type0(cospi32, cospi32, s[01], u[02], bit);
    let m0 = _mm_mullo_epi32(s0, cospi32);
    let m1 = _mm_mullo_epi32(s1, cospi32);
    let u0 = _mm_sra_epi32(_mm_add_epi32(_mm_add_epi32(m0, m1), rnding), sh);
    let u2 = _mm_sra_epi32(_mm_add_epi32(_mm_sub_epi32(m0, m1), rnding), sh);

    // btf_32_sse4_1_type1(cospi48, cospi16, s[23], u[13], bit);
    let v0 = _mm_mullo_epi32(s2, cospi48);
    let v1 = _mm_mullo_epi32(s3, cospi16);
    let u1 = _mm_sra_epi32(_mm_add_epi32(_mm_add_epi32(v0, v1), rnding), sh);

    let v0 = _mm_mullo_epi32(s2, cospi16);
    let v1 = _mm_mullo_epi32(s3, cospi48);
    let u3 = _mm_sra_epi32(_mm_add_epi32(_mm_sub_epi32(v1, v0), rnding), sh);

    [u0, u1, u2, u3]
}

// We only use stage-2 bit;
// shift[0] is used in load_buffer_4x4()
// shift[1] is used in txfm_func_col()
// shift[2] is used in txfm_func_row()
#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn fdct4x4_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, num_col: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `in_` has 4 readable entries at stride `num_col`, and `out` has 4 writable entries (aliasing allowed).
    let x = [
        *in_.add(0),
        *in_.offset(num_col as isize),
        *in_.offset((2 * num_col) as isize),
        *in_.offset((3 * num_col) as isize),
    ];
    let y = fdct4x4_col(x, bit);
    for i in 0..4 {
        *out.add(i) = y[i];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn write_buffer_4x4(res: *mut __m128i, output: *mut i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `res` has 4 readable `__m128i`s, and `output` points to 16 aligned writable `i32`s.
    for i in 0..4 {
        _mm_store_si128(output.add(i * 4) as *mut __m128i, *res.add(i));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fadst4x4_col(in_: [__m128i; 4], bit: i32) -> [__m128i; 4] {
    let sinpi = sinpi_slice(bit);
    let rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let sinpi1: __m128i = _mm_set1_epi32(sinpi[1]);
    let sinpi2: __m128i = _mm_set1_epi32(sinpi[2]);
    let sinpi3: __m128i = _mm_set1_epi32(sinpi[3]);
    let sinpi4: __m128i = _mm_set1_epi32(sinpi[4]);
    let sh = _mm_cvtsi32_si128(bit);

    let s0 = _mm_mullo_epi32(in_[0], sinpi1);
    let s1 = _mm_mullo_epi32(in_[0], sinpi4);
    let t = _mm_add_epi32(in_[0], in_[1]);
    let s2 = _mm_mullo_epi32(in_[1], sinpi2);
    let s3 = _mm_mullo_epi32(in_[1], sinpi1);
    let s4 = _mm_mullo_epi32(in_[2], sinpi3);
    let s5 = _mm_mullo_epi32(in_[3], sinpi4);
    let s6 = _mm_mullo_epi32(in_[3], sinpi2);
    let s7 = _mm_sub_epi32(t, in_[3]);

    let x0 = _mm_add_epi32(_mm_add_epi32(s0, s2), s5);
    let x1 = _mm_mullo_epi32(s7, sinpi3);
    let x2 = _mm_add_epi32(_mm_sub_epi32(s1, s3), s6);
    let x3 = s4;

    let o0 = _mm_add_epi32(x0, x3);
    let o1 = x1;
    let o2 = _mm_sub_epi32(x2, x3);
    let o3 = _mm_add_epi32(_mm_sub_epi32(x2, x0), x3);

    [
        _mm_sra_epi32(_mm_add_epi32(o0, rnding), sh),
        _mm_sra_epi32(_mm_add_epi32(o1, rnding), sh),
        _mm_sra_epi32(_mm_add_epi32(o2, rnding), sh),
        _mm_sra_epi32(_mm_add_epi32(o3, rnding), sh),
    ]
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn fadst4x4_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, num_col: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `in_` has 4 readable entries at stride `num_col`, and `out` has 4 writable entries (aliasing allowed).
    let x = [
        *in_.offset((0 * num_col) as isize),
        *in_.offset((1 * num_col) as isize),
        *in_.offset((2 * num_col) as isize),
        *in_.offset((3 * num_col) as isize),
    ];
    let y = fadst4x4_col(x, bit);
    for i in 0..4 {
        *out.add(i) = y[i];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idtx4x4_col(in_: [__m128i; 4]) -> [__m128i; 4] {
    let fact: __m128i = _mm_set1_epi32(NewSqrt2);
    let offset: __m128i = _mm_set1_epi32(1 << (NewSqrt2Bits - 1));
    let mut out = [_mm_setzero_si128(); 4];
    for i in 0..4 {
        let a_low = _mm_add_epi32(_mm_mullo_epi32(in_[i], fact), offset);
        out[i] = _mm_srai_epi32::<NewSqrt2Bits>(a_low);
    }
    out
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn idtx4x4_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `in_` has 4 readable entries at stride `col_num`, and `out` has 4 writable entries (aliasing allowed).
    let _ = bit;
    let x = [
        *in_.offset((0 * col_num) as isize),
        *in_.offset((1 * col_num) as isize),
        *in_.offset((2 * col_num) as isize),
        *in_.offset((3 * col_num) as isize),
    ];
    let y = idtx4x4_col(x);
    for i in 0..4 {
        *out.add(i) = y[i];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn txfm2d_4x4_core(x: [__m128i; 4], tx_type: i32, bit_col: i32, bit_row: i32) -> [__m128i; 4] {
    let c = match tx_type {
        DCT_DCT | DCT_ADST | DCT_FLIPADST | V_DCT => fdct4x4_col(x, bit_col),
        ADST_DCT | ADST_ADST | FLIPADST_DCT | FLIPADST_FLIPADST | ADST_FLIPADST | FLIPADST_ADST
        | V_ADST => fadst4x4_col(x, bit_col),
        V_FLIPADST => fadst4x4_col(x, bit_row),
        IDTX => idtx4x4_col(x),
        H_DCT | H_ADST | H_FLIPADST => idtx4x4_col(x),
        _ => x,
    };
    let t = transpose_32bit_4x4_val(c);
    match tx_type {
        DCT_DCT | ADST_DCT | FLIPADST_DCT => fdct4x4_col(t, bit_row),
        H_DCT => fdct4x4_col(t, bit_col),
        DCT_ADST | ADST_ADST | DCT_FLIPADST | FLIPADST_FLIPADST | ADST_FLIPADST | FLIPADST_ADST
        | H_FLIPADST => fadst4x4_col(t, bit_row),
        H_ADST => fadst4x4_col(t, bit_col),
        IDTX | V_DCT | V_ADST | V_FLIPADST => idtx4x4_col(t),
        _ => t,
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x4_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    input_stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 4 `i16`s at `input_stride`, and `coeff` points to 16 aligned writable `i32`s.
    let _ = bd;
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return;
    }
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_4X4 as usize];
    let txw_idx: i32 = get_txw_idx(TX_4X4 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_4X4 as TX_SIZE);
    let bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);
    let mut in__: [__m128i; 4] = [_mm_setzero_si128(); 4];
    load_buffer_4x4(
        input,
        in__.as_mut_ptr(),
        input_stride,
        ud_flip,
        lr_flip,
        *shift.add(0) as i32,
    );
    let mut out = txfm2d_4x4_core(in__, tx_type as i32, bit_col, bit_row);
    write_buffer_4x4(out.as_mut_ptr(), coeff);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_8x8(
    input: *const i16,
    in_: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 aligned readable rows of 8 `i16`s at `stride`, and `in_` points to 16 writable `__m128i`s.
    let raw = if flipud == 0 {
        [
            _mm_load_si128(input.offset((0 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((1 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((2 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((3 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((4 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((5 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((6 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((7 * stride) as isize) as *const __m128i),
        ]
    } else {
        [
            _mm_load_si128(input.offset((7 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((6 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((5 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((4 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((3 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((2 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((1 * stride) as isize) as *const __m128i),
            _mm_load_si128(input.offset((0 * stride) as isize) as *const __m128i),
        ]
    };
    let out = load_buffer_8x8_post(raw, fliplr, shift);
    for i in 0..16 {
        *in_.add(i) = out[i];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn col_txfm_8x8_rounding_core(in_: &mut [__m128i; 16], shift: i32) {
    let rounding: __m128i = _mm_set1_epi32(1 << (shift - 1));
    let sh = _mm_cvtsi32_si128(shift);
    for v in in_.iter_mut() {
        *v = _mm_sra_epi32(_mm_add_epi32(*v, rounding), sh);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn col_txfm_8x8_rounding(in_: *mut __m128i, shift: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_` points to 16 aligned, exclusively writable `__m128i`s.
    col_txfm_8x8_rounding_core(&mut *(in_ as *mut [__m128i; 16]), shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn col_txfm_4x8_rounding(in_: &mut [__m128i; 8], shift: i32) {
    let rounding: __m128i = _mm_set1_epi32(1 << (shift - 1));
    let sh = _mm_cvtsi32_si128(shift);
    for v in in_.iter_mut() {
        *v = _mm_sra_epi32(_mm_add_epi32(*v, rounding), sh);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn write_buffer_8x8(res: *const __m128i, output: *mut i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `res` has 16 readable `__m128i`s, and `output` points to 64 aligned writable `i32`s.
    for i in 0..16 {
        _mm_store_si128(output.add(i * 4) as *mut __m128i, *res.add(i));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn write_buffer_16x8(res: *const __m128i, output: *mut i32, stride: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `res` has 16 readable `__m128i`s, and `output` has 8 writable rows of 8 `i32`s at `stride`.
    for i in 0..8 {
        let row = output.offset((stride * i) as isize);
        _mm_storeu_si128(row as *mut __m128i, *res.add((2 * i) as usize));
        _mm_storeu_si128(row.add(4) as *mut __m128i, *res.add((2 * i + 1) as usize));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct4x8_col(x: [__m128i; 8], bit: i32) -> [__m128i; 8] {
    let cospi = cospi_slice(bit);
    let cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let sh = _mm_cvtsi32_si128(bit);
    let mut u = [_mm_setzero_si128(); 8];
    let mut v = [_mm_setzero_si128(); 8];

    // stage 1
    u[0] = _mm_add_epi32(x[0], x[7]);
    v[7] = _mm_sub_epi32(x[0], x[7]);
    u[1] = _mm_add_epi32(x[1], x[6]);
    u[6] = _mm_sub_epi32(x[1], x[6]);
    u[2] = _mm_add_epi32(x[2], x[5]);
    u[5] = _mm_sub_epi32(x[2], x[5]);
    u[3] = _mm_add_epi32(x[3], x[4]);
    v[4] = _mm_sub_epi32(x[3], x[4]);

    // stage 2
    v[0] = _mm_add_epi32(u[0], u[3]);
    v[3] = _mm_sub_epi32(u[0], u[3]);
    v[1] = _mm_add_epi32(u[1], u[2]);
    v[2] = _mm_sub_epi32(u[1], u[2]);

    v[5] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_add_epi32(
                _mm_mullo_epi32(u[5], cospim32),
                _mm_mullo_epi32(u[6], cospi32),
            ),
            rnding,
        ),
        sh,
    );
    v[6] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[5], cospi32),
                _mm_mullo_epi32(u[6], cospim32),
            ),
            rnding,
        ),
        sh,
    );

    // stage 3
    let m0 = _mm_mullo_epi32(v[0], cospi32);
    let m1 = _mm_mullo_epi32(v[1], cospi32);
    u[0] = _mm_sra_epi32(_mm_add_epi32(_mm_add_epi32(m0, m1), rnding), sh);
    u[1] = _mm_sra_epi32(_mm_add_epi32(_mm_sub_epi32(m0, m1), rnding), sh);

    u[2] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_add_epi32(
                _mm_mullo_epi32(v[2], cospi48),
                _mm_mullo_epi32(v[3], cospi16),
            ),
            rnding,
        ),
        sh,
    );
    u[3] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(v[3], cospi48),
                _mm_mullo_epi32(v[2], cospi16),
            ),
            rnding,
        ),
        sh,
    );

    u[4] = _mm_add_epi32(v[4], v[5]);
    u[5] = _mm_sub_epi32(v[4], v[5]);
    u[6] = _mm_sub_epi32(v[7], v[6]);
    u[7] = _mm_add_epi32(v[7], v[6]);

    // stage 4/5
    let o1 = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_add_epi32(
                _mm_mullo_epi32(u[4], cospi56),
                _mm_mullo_epi32(u[7], cospi8),
            ),
            rnding,
        ),
        sh,
    );
    let o7 = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[7], cospi56),
                _mm_mullo_epi32(u[4], cospi8),
            ),
            rnding,
        ),
        sh,
    );
    let o5 = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_add_epi32(
                _mm_mullo_epi32(u[5], cospi24),
                _mm_mullo_epi32(u[6], cospi40),
            ),
            rnding,
        ),
        sh,
    );
    let o3 = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[6], cospi24),
                _mm_mullo_epi32(u[5], cospi40),
            ),
            rnding,
        ),
        sh,
    );

    [u[0], o1, u[2], o3, u[1], o5, u[3], o7]
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn fdct4x8_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover 8 entries at stride `col_num` (aliasing allowed).
    let mut x = [_mm_setzero_si128(); 8];
    for r in 0..8 {
        x[r] = *in_.offset((r as i32 * col_num) as isize);
    }
    let y = fdct4x8_col(x, bit);
    for r in 0..8 {
        *out.offset((r as i32 * col_num) as isize) = y[r];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn fdct8x8_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover 2 columns of 8 entries at stride `col_num`.
    fdct4x8_sse4_1(in_, out, bit, col_num);
    fdct4x8_sse4_1(in_.add(1), out.add(1), bit, col_num);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fadst8x8_col(in_: [__m128i; 8], bit: i32) -> [__m128i; 8] {
    let cospi = cospi_slice(bit);
    let cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let cospim4: __m128i = _mm_set1_epi32(-cospi[4]);
    let cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let cospim20: __m128i = _mm_set1_epi32(-cospi[20]);
    let cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let cospim36: __m128i = _mm_set1_epi32(-cospi[36]);
    let cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let cospim52: __m128i = _mm_set1_epi32(-cospi[52]);
    let cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let zero: __m128i = _mm_setzero_si128();
    let sh = _mm_cvtsi32_si128(bit);

    // stage 1
    let u0 = in_[0];
    let u1 = _mm_sub_epi32(zero, in_[7]);
    let u2 = _mm_sub_epi32(zero, in_[3]);
    let u3 = in_[4];
    let u4 = _mm_sub_epi32(zero, in_[1]);
    let u5 = in_[6];
    let u6 = in_[2];
    let u7 = _mm_sub_epi32(zero, in_[5]);

    // stage 2
    let v0 = u0;
    let v1 = u1;
    let x = _mm_mullo_epi32(u2, cospi32);
    let y = _mm_mullo_epi32(u3, cospi32);
    let v2 = _mm_sra_epi32(_mm_add_epi32(_mm_add_epi32(x, y), rnding), sh);
    let v3 = _mm_sra_epi32(_mm_add_epi32(_mm_sub_epi32(x, y), rnding), sh);
    let v4 = u4;
    let v5 = u5;
    let x = _mm_mullo_epi32(u6, cospi32);
    let y = _mm_mullo_epi32(u7, cospi32);
    let v6 = _mm_sra_epi32(_mm_add_epi32(_mm_add_epi32(x, y), rnding), sh);
    let v7 = _mm_sra_epi32(_mm_add_epi32(_mm_sub_epi32(x, y), rnding), sh);

    // stage 3
    let u0 = _mm_add_epi32(v0, v2);
    let u1 = _mm_add_epi32(v1, v3);
    let u2 = _mm_sub_epi32(v0, v2);
    let u3 = _mm_sub_epi32(v1, v3);
    let u4 = _mm_add_epi32(v4, v6);
    let u5 = _mm_add_epi32(v5, v7);
    let u6 = _mm_sub_epi32(v4, v6);
    let u7 = _mm_sub_epi32(v5, v7);

    // stage 4
    let v0 = u0;
    let v1 = u1;
    let v2 = u2;
    let v3 = u3;
    let v4 = half_btf_sse4_1_val(u4, cospi16, u5, cospi48, rnding, bit);
    let v5 = half_btf_sse4_1_val(u4, cospi48, u5, cospim16, rnding, bit);
    let v6 = half_btf_sse4_1_val(u6, cospim48, u7, cospi16, rnding, bit);
    let v7 = half_btf_sse4_1_val(u6, cospi16, u7, cospi48, rnding, bit);

    // stage 5
    let u0 = _mm_add_epi32(v0, v4);
    let u1 = _mm_add_epi32(v1, v5);
    let u2 = _mm_add_epi32(v2, v6);
    let u3 = _mm_add_epi32(v3, v7);
    let u4 = _mm_sub_epi32(v0, v4);
    let u5 = _mm_sub_epi32(v1, v5);
    let u6 = _mm_sub_epi32(v2, v6);
    let u7 = _mm_sub_epi32(v3, v7);

    // stage 6
    let v0 = half_btf_sse4_1_val(u0, cospi4, u1, cospi60, rnding, bit);
    let v1 = half_btf_sse4_1_val(u0, cospi60, u1, cospim4, rnding, bit);
    let v2 = half_btf_sse4_1_val(u2, cospi20, u3, cospi44, rnding, bit);
    let v3 = half_btf_sse4_1_val(u2, cospi44, u3, cospim20, rnding, bit);
    let v4 = half_btf_sse4_1_val(u4, cospi36, u5, cospi28, rnding, bit);
    let v5 = half_btf_sse4_1_val(u4, cospi28, u5, cospim36, rnding, bit);
    let v6 = half_btf_sse4_1_val(u6, cospi52, u7, cospi12, rnding, bit);
    let v7 = half_btf_sse4_1_val(u6, cospi12, u7, cospim52, rnding, bit);

    // stage 7
    [v1, v6, v3, v4, v5, v2, v7, v0]
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn fadst8x8_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover `col_num` columns of 8 entries (aliasing allowed).
    for col in 0..col_num {
        let mut x = [_mm_setzero_si128(); 8];
        for r in 0..8 {
            x[r] = *in_.offset((col_num * r as i32 + col) as isize);
        }
        let y = fadst8x8_col(x, bit);
        for r in 0..8 {
            *out.offset((col_num * r as i32 + col) as isize) = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idtx_double8(in_: [__m128i; 8]) -> [__m128i; 8] {
    let mut out = [_mm_setzero_si128(); 8];
    for r in 0..8 {
        out[r] = _mm_add_epi32(in_[r], in_[r]);
    }
    out
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn idtx8x8_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover `8 * col_num` entries (aliasing allowed).
    let _ = bit;
    for i in 0..col_num {
        let mut x = [_mm_setzero_si128(); 8];
        for r in 0..8 {
            x[r] = *in_.offset((r as i32 + 8 * i) as isize);
        }
        let y = idtx_double8(x);
        for r in 0..8 {
            *out.offset((r as i32 + 8 * i) as isize) = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn idtx32x8_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover 2 columns of 8 entries at stride 8 (aliasing allowed).
    let _ = bit;
    let _ = col_num;
    for j in 0..2 {
        let mut x = [_mm_setzero_si128(); 8];
        for r in 0..8 {
            x[r] = *in_.offset((j + 8 * r as i32) as isize);
        }
        let y = idtx_double8(x);
        for r in 0..8 {
            *out.offset((j + 8 * r as i32) as isize) = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn apply_8x8_1d(in_: &[__m128i; 16], kind: i32, bit: i32) -> [__m128i; 16] {
    let mut out = [_mm_setzero_si128(); 16];
    if kind == 2 {
        for i in 0..2 {
            let mut x = [_mm_setzero_si128(); 8];
            for r in 0..8 {
                x[r] = in_[r + 8 * i];
            }
            let y = idtx_double8(x);
            for r in 0..8 {
                out[r + 8 * i] = y[r];
            }
        }
        return out;
    }
    for col in 0..2 {
        let mut x = [_mm_setzero_si128(); 8];
        for r in 0..8 {
            x[r] = in_[2 * r + col];
        }
        let y = if kind == 0 {
            fdct4x8_col(x, bit)
        } else {
            fadst8x8_col(x, bit)
        };
        for r in 0..8 {
            out[2 * r + col] = y[r];
        }
    }
    out
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn txfm2d_8x8_core(
    in_: &[__m128i; 16],
    tx_type: i32,
    bit_col: i32,
    bit_row: i32,
    shift1: i32,
) -> [__m128i; 16] {
    let (col_k, row_k, row_bit) = match tx_type {
        DCT_DCT => (0, 0, bit_row),
        ADST_DCT | FLIPADST_DCT => (1, 0, bit_row),
        DCT_ADST | DCT_FLIPADST => (0, 1, bit_row),
        ADST_ADST | FLIPADST_FLIPADST | ADST_FLIPADST | FLIPADST_ADST => (1, 1, bit_row),
        IDTX => (2, 2, bit_col),
        V_DCT => (0, 2, bit_col),
        H_DCT => (2, 0, bit_col),
        V_ADST | V_FLIPADST => (1, 2, bit_col),
        H_ADST | H_FLIPADST => (2, 1, bit_col),
        _ => return *in_,
    };
    let mut mid = apply_8x8_1d(in_, col_k, bit_col);
    col_txfm_8x8_rounding_core(&mut mid, shift1);
    let tr = transpose_8x8_val(&mid);
    apply_8x8_1d(&tr, row_k, row_bit)
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 aligned readable rows of 8 `i16`s at `stride`, and `coeff` points to 64 aligned writable `i32`s.
    let _ = bd;
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return;
    }
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_8X8 as usize];
    let txw_idx: i32 = get_txw_idx(TX_8X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X8 as TX_SIZE);
    let bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);
    let mut in__: [__m128i; 16] = [_mm_setzero_si128(); 16];
    load_buffer_8x8(
        input,
        in__.as_mut_ptr(),
        stride,
        ud_flip,
        lr_flip,
        *shift.add(0) as i32,
    );
    let out = txfm2d_8x8_core(
        &in__,
        tx_type as i32,
        bit_col,
        bit_row,
        -(*shift.add(1) as i32),
    );
    write_buffer_8x8(out.as_ptr(), coeff);
}

// Hybrid Transform 16x16
#[inline]
#[target_feature(enable = "sse4.1")]
fn convert_8x8_to_16x16_val(in_: &[__m128i; 64]) -> [__m128i; 64] {
    let mut out = [_mm_setzero_si128(); 64];
    let mut dst_index: usize = 0;
    let mut src_index: usize = 0;

    // row 0, 1, .., 7
    for _ in 0..8 {
        out[dst_index] = in_[src_index];
        out[dst_index + 1] = in_[src_index + 1];
        out[dst_index + 2] = in_[src_index + 16];
        out[dst_index + 3] = in_[src_index + 17];
        dst_index += 4;
        src_index += 2;
    }

    // row 8, 9, ..., 15
    src_index += 16;
    for _ in 8..16 {
        out[dst_index] = in_[src_index];
        out[dst_index + 1] = in_[src_index + 1];
        out[dst_index + 2] = in_[src_index + 16];
        out[dst_index + 3] = in_[src_index + 17];
        dst_index += 4;
        src_index += 2;
    }
    out
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_16x16(
    input: *const i16,
    out: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 aligned readable rows of 16 `i16`s at `stride`, and `out` points to 64 writable `__m128i`s.
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let in_: *mut __m128i = in__.as_mut_ptr();
    // Load 4 8x8 blocks
    let mut topL: *const i16 = input;
    let mut topR: *const i16 = input.add(8);
    let mut botL: *const i16 = input.offset((8 * stride) as isize);
    let mut botR: *const i16 = input.offset((8 * stride) as isize).add(8);

    if flipud != 0 {
        core::mem::swap(&mut topL, &mut botL);
        core::mem::swap(&mut topR, &mut botR);
    }

    if fliplr != 0 {
        core::mem::swap(&mut topL, &mut topR);
        core::mem::swap(&mut botL, &mut botR);
    }

    // load first 8 columns
    load_buffer_8x8(topL, in_.add(0), stride, flipud, fliplr, shift);
    load_buffer_8x8(botL, in_.add(32), stride, flipud, fliplr, shift);

    // load second 8 columns
    load_buffer_8x8(topR, in_.add(16), stride, flipud, fliplr, shift);
    load_buffer_8x8(botR, in_.add(48), stride, flipud, fliplr, shift);

    let conv = convert_8x8_to_16x16_val(&in__);
    for i in 0..64 {
        *out.add(i) = conv[i];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_8x16(
    input: *const i16,
    out: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 aligned readable rows of 8 `i16`s at `stride`, and `out` points to 32 writable `__m128i`s.
    let mut topL: *const i16 = input;
    let mut botL: *const i16 = input.offset((8 * stride) as isize);

    if flipud != 0 {
        core::mem::swap(&mut topL, &mut botL);
    }

    load_buffer_8x8(topL, out, stride, flipud, fliplr, shift);
    load_buffer_8x8(botL, out.add(16), stride, flipud, fliplr, shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_8x4(
    input: *const i16,
    out: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 8 `i16`s at `stride`, and `out` points to 8 writable `__m128i`s.
    let mut topL: *const i16 = input;
    let mut topR: *const i16 = input.add(4);

    if fliplr != 0 {
        core::mem::swap(&mut topL, &mut topR);
    }

    load_buffer_4x4(topL, out, stride, flipud, fliplr, shift);
    load_buffer_4x4(topR, out.add(4), stride, flipud, fliplr, shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_16x4(
    input: *const i16,
    out: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 16 `i16`s at `stride`, and `out` points to 16 writable `__m128i`s.
    let mut topL: *const i16 = input;
    let mut topR: *const i16 = input.add(8);

    if fliplr != 0 {
        core::mem::swap(&mut topL, &mut topR);
    }

    load_buffer_8x4(topL, out, stride, flipud, fliplr, shift);
    load_buffer_8x4(topR, out.add(8), stride, flipud, fliplr, shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_4x8(
    input: *const i16,
    out: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 readable rows of 4 `i16`s at `stride`, and `out` points to 8 writable `__m128i`s.
    let mut topL: *const i16 = input;
    let mut botL: *const i16 = input.offset((4 * stride) as isize);

    if flipud != 0 {
        core::mem::swap(&mut topL, &mut botL);
    }

    load_buffer_4x4(topL, out, stride, flipud, fliplr, shift);
    load_buffer_4x4(botL, out.add(4), stride, flipud, fliplr, shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_4x16(
    input: *const i16,
    out: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 readable rows of 4 `i16`s at `stride`, and `out` points to 16 writable `__m128i`s.
    let mut topL: *const i16 = input;
    let mut botL: *const i16 = input.offset((8 * stride) as isize);

    if flipud != 0 {
        core::mem::swap(&mut topL, &mut botL);
    }
    load_buffer_4x8(topL, out, stride, flipud, fliplr, shift);
    load_buffer_4x8(botL, out.add(8), stride, flipud, fliplr, shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn load_buffer_32x8n(
    input: *const i16,
    out: *mut __m128i,
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has `height` readable rows of 32 `i16`s at `stride`, and `out` points to `8 * height` writable `__m128i`s.
    for col in 0..height {
        let in_ = input.offset((col * stride) as isize);
        let output = out.offset((col * 8) as isize);
        load_buffer_4x4(in_, output, 4, flipud, fliplr, shift);
        load_buffer_4x4(in_.add(16), output.add(4), 4, flipud, fliplr, shift);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct16x16_col(in_: [__m128i; 16], bit: i32) -> [__m128i; 16] {
    let cospi = cospi_slice(bit);
    let cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let cospim32: __m128i = _mm_set1_epi32(-cospi[32]);
    let cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let cospi60: __m128i = _mm_set1_epi32(cospi[60]);
    let cospi4: __m128i = _mm_set1_epi32(cospi[4]);
    let cospi28: __m128i = _mm_set1_epi32(cospi[28]);
    let cospi36: __m128i = _mm_set1_epi32(cospi[36]);
    let cospi44: __m128i = _mm_set1_epi32(cospi[44]);
    let cospi20: __m128i = _mm_set1_epi32(cospi[20]);
    let cospi12: __m128i = _mm_set1_epi32(cospi[12]);
    let cospi52: __m128i = _mm_set1_epi32(cospi[52]);
    let rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let sh = _mm_cvtsi32_si128(bit);
    let mut u = [_mm_setzero_si128(); 16];
    let mut v = [_mm_setzero_si128(); 16];

    // stage 1
    for k in 0..8 {
        u[k] = _mm_add_epi32(in_[k], in_[15 - k]);
        u[15 - k] = _mm_sub_epi32(in_[k], in_[15 - k]);
    }

    // stage 2
    for k in 0..4 {
        v[k] = _mm_add_epi32(u[k], u[7 - k]);
        v[7 - k] = _mm_sub_epi32(u[k], u[7 - k]);
    }
    v[8] = u[8];
    v[9] = u[9];
    v[10] = half_btf_sse4_1_val(u[10], cospim32, u[13], cospi32, rnding, bit);
    v[13] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[10], cospi32),
                _mm_mullo_epi32(u[13], cospim32),
            ),
            rnding,
        ),
        sh,
    );
    v[11] = half_btf_sse4_1_val(u[11], cospim32, u[12], cospi32, rnding, bit);
    v[12] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[11], cospi32),
                _mm_mullo_epi32(u[12], cospim32),
            ),
            rnding,
        ),
        sh,
    );
    v[14] = u[14];
    v[15] = u[15];

    // stage 3
    u[0] = _mm_add_epi32(v[0], v[3]);
    u[3] = _mm_sub_epi32(v[0], v[3]);
    u[1] = _mm_add_epi32(v[1], v[2]);
    u[2] = _mm_sub_epi32(v[1], v[2]);
    u[4] = v[4];
    u[5] = half_btf_sse4_1_val(v[5], cospim32, v[6], cospi32, rnding, bit);
    u[6] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(v[5], cospi32),
                _mm_mullo_epi32(v[6], cospim32),
            ),
            rnding,
        ),
        sh,
    );
    u[7] = v[7];
    u[8] = _mm_add_epi32(v[8], v[11]);
    u[11] = _mm_sub_epi32(v[8], v[11]);
    u[9] = _mm_add_epi32(v[9], v[10]);
    u[10] = _mm_sub_epi32(v[9], v[10]);
    u[12] = _mm_sub_epi32(v[15], v[12]);
    u[15] = _mm_add_epi32(v[15], v[12]);
    u[13] = _mm_sub_epi32(v[14], v[13]);
    u[14] = _mm_add_epi32(v[14], v[13]);

    // stage 4
    let m0 = _mm_mullo_epi32(u[0], cospi32);
    let m1 = _mm_mullo_epi32(u[1], cospi32);
    v[0] = _mm_sra_epi32(_mm_add_epi32(_mm_add_epi32(m0, m1), rnding), sh);
    v[1] = _mm_sra_epi32(_mm_add_epi32(_mm_sub_epi32(m0, m1), rnding), sh);
    v[2] = half_btf_sse4_1_val(u[2], cospi48, u[3], cospi16, rnding, bit);
    v[3] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[3], cospi48),
                _mm_mullo_epi32(u[2], cospi16),
            ),
            rnding,
        ),
        sh,
    );
    v[4] = _mm_add_epi32(u[4], u[5]);
    v[5] = _mm_sub_epi32(u[4], u[5]);
    v[6] = _mm_sub_epi32(u[7], u[6]);
    v[7] = _mm_add_epi32(u[7], u[6]);
    v[8] = u[8];
    v[9] = half_btf_sse4_1_val(u[9], cospim16, u[14], cospi48, rnding, bit);
    v[14] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[9], cospi48),
                _mm_mullo_epi32(u[14], cospim16),
            ),
            rnding,
        ),
        sh,
    );
    v[10] = half_btf_sse4_1_val(u[10], cospim48, u[13], cospim16, rnding, bit);
    v[13] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[10], cospim16),
                _mm_mullo_epi32(u[13], cospim48),
            ),
            rnding,
        ),
        sh,
    );
    v[11] = u[11];
    v[12] = u[12];
    v[15] = u[15];

    // stage 5
    u[0] = v[0];
    u[1] = v[1];
    u[2] = v[2];
    u[3] = v[3];
    u[4] = half_btf_sse4_1_val(v[4], cospi56, v[7], cospi8, rnding, bit);
    u[7] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(v[7], cospi56),
                _mm_mullo_epi32(v[4], cospi8),
            ),
            rnding,
        ),
        sh,
    );
    u[5] = half_btf_sse4_1_val(v[5], cospi24, v[6], cospi40, rnding, bit);
    u[6] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(v[6], cospi24),
                _mm_mullo_epi32(v[5], cospi40),
            ),
            rnding,
        ),
        sh,
    );
    u[8] = _mm_add_epi32(v[8], v[9]);
    u[9] = _mm_sub_epi32(v[8], v[9]);
    u[10] = _mm_sub_epi32(v[11], v[10]);
    u[11] = _mm_add_epi32(v[11], v[10]);
    u[12] = _mm_add_epi32(v[12], v[13]);
    u[13] = _mm_sub_epi32(v[12], v[13]);
    u[14] = _mm_sub_epi32(v[15], v[14]);
    u[15] = _mm_add_epi32(v[15], v[14]);

    // stage 6
    for k in 0..8 {
        v[k] = u[k];
    }
    v[8] = half_btf_sse4_1_val(u[8], cospi60, u[15], cospi4, rnding, bit);
    v[15] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[15], cospi60),
                _mm_mullo_epi32(u[8], cospi4),
            ),
            rnding,
        ),
        sh,
    );
    v[9] = half_btf_sse4_1_val(u[9], cospi28, u[14], cospi36, rnding, bit);
    v[14] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[14], cospi28),
                _mm_mullo_epi32(u[9], cospi36),
            ),
            rnding,
        ),
        sh,
    );
    v[10] = half_btf_sse4_1_val(u[10], cospi44, u[13], cospi20, rnding, bit);
    v[13] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[13], cospi44),
                _mm_mullo_epi32(u[10], cospi20),
            ),
            rnding,
        ),
        sh,
    );
    v[11] = half_btf_sse4_1_val(u[11], cospi12, u[12], cospi52, rnding, bit);
    v[12] = _mm_sra_epi32(
        _mm_add_epi32(
            _mm_sub_epi32(
                _mm_mullo_epi32(u[12], cospi12),
                _mm_mullo_epi32(u[11], cospi52),
            ),
            rnding,
        ),
        sh,
    );

    [
        v[0], v[8], v[4], v[12], v[2], v[10], v[6], v[14], v[1], v[9], v[5], v[13], v[3], v[11],
        v[7], v[15],
    ]
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn fdct16x16_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover `col_num` columns of 16 entries (aliasing allowed).
    for col in 0..col_num {
        let mut x = [_mm_setzero_si128(); 16];
        for r in 0..16 {
            x[r] = *in_.offset((r as i32 * col_num + col) as isize);
        }
        let y = fdct16x16_col(x, bit);
        for r in 0..16 {
            *out.offset((r as i32 * col_num + col) as isize) = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fadst16x16_col(in_: [__m128i; 16], bit: i32) -> [__m128i; 16] {
    let cospi = cospi_slice(bit);
    let cospi32: __m128i = _mm_set1_epi32(cospi[32]);
    let cospi48: __m128i = _mm_set1_epi32(cospi[48]);
    let cospi16: __m128i = _mm_set1_epi32(cospi[16]);
    let cospim16: __m128i = _mm_set1_epi32(-cospi[16]);
    let cospim48: __m128i = _mm_set1_epi32(-cospi[48]);
    let cospi8: __m128i = _mm_set1_epi32(cospi[8]);
    let cospi56: __m128i = _mm_set1_epi32(cospi[56]);
    let cospim56: __m128i = _mm_set1_epi32(-cospi[56]);
    let cospim8: __m128i = _mm_set1_epi32(-cospi[8]);
    let cospi24: __m128i = _mm_set1_epi32(cospi[24]);
    let cospim24: __m128i = _mm_set1_epi32(-cospi[24]);
    let cospim40: __m128i = _mm_set1_epi32(-cospi[40]);
    let cospi40: __m128i = _mm_set1_epi32(cospi[40]);
    let cospi2: __m128i = _mm_set1_epi32(cospi[2]);
    let cospi62: __m128i = _mm_set1_epi32(cospi[62]);
    let cospim2: __m128i = _mm_set1_epi32(-cospi[2]);
    let cospi10: __m128i = _mm_set1_epi32(cospi[10]);
    let cospi54: __m128i = _mm_set1_epi32(cospi[54]);
    let cospim10: __m128i = _mm_set1_epi32(-cospi[10]);
    let cospi18: __m128i = _mm_set1_epi32(cospi[18]);
    let cospi46: __m128i = _mm_set1_epi32(cospi[46]);
    let cospim18: __m128i = _mm_set1_epi32(-cospi[18]);
    let cospi26: __m128i = _mm_set1_epi32(cospi[26]);
    let cospi38: __m128i = _mm_set1_epi32(cospi[38]);
    let cospim26: __m128i = _mm_set1_epi32(-cospi[26]);
    let cospi34: __m128i = _mm_set1_epi32(cospi[34]);
    let cospi30: __m128i = _mm_set1_epi32(cospi[30]);
    let cospim34: __m128i = _mm_set1_epi32(-cospi[34]);
    let cospi42: __m128i = _mm_set1_epi32(cospi[42]);
    let cospi22: __m128i = _mm_set1_epi32(cospi[22]);
    let cospim42: __m128i = _mm_set1_epi32(-cospi[42]);
    let cospi50: __m128i = _mm_set1_epi32(cospi[50]);
    let cospi14: __m128i = _mm_set1_epi32(cospi[14]);
    let cospim50: __m128i = _mm_set1_epi32(-cospi[50]);
    let cospi58: __m128i = _mm_set1_epi32(cospi[58]);
    let cospi6: __m128i = _mm_set1_epi32(cospi[6]);
    let cospim58: __m128i = _mm_set1_epi32(-cospi[58]);
    let rnding: __m128i = _mm_set1_epi32(1 << (bit - 1));
    let zero: __m128i = _mm_setzero_si128();
    let sh = _mm_cvtsi32_si128(bit);
    let mut u = [_mm_setzero_si128(); 16];
    let mut v = [_mm_setzero_si128(); 16];

    // stage 1
    u[0] = in_[0];
    u[1] = _mm_sub_epi32(zero, in_[15]);
    u[2] = _mm_sub_epi32(zero, in_[7]);
    u[3] = in_[8];
    u[4] = _mm_sub_epi32(zero, in_[3]);
    u[5] = in_[12];
    u[6] = in_[4];
    u[7] = _mm_sub_epi32(zero, in_[11]);
    u[8] = _mm_sub_epi32(zero, in_[1]);
    u[9] = in_[14];
    u[10] = in_[6];
    u[11] = _mm_sub_epi32(zero, in_[9]);
    u[12] = in_[2];
    u[13] = _mm_sub_epi32(zero, in_[13]);
    u[14] = _mm_sub_epi32(zero, in_[5]);
    u[15] = in_[10];

    // stage 2
    for base in (0..16).step_by(4) {
        v[base] = u[base];
        v[base + 1] = u[base + 1];
        let x = _mm_mullo_epi32(u[base + 2], cospi32);
        let y = _mm_mullo_epi32(u[base + 3], cospi32);
        v[base + 2] = _mm_sra_epi32(_mm_add_epi32(_mm_add_epi32(x, y), rnding), sh);
        v[base + 3] = _mm_sra_epi32(_mm_add_epi32(_mm_sub_epi32(x, y), rnding), sh);
    }

    // stage 3
    for base in (0..16).step_by(4) {
        u[base] = _mm_add_epi32(v[base], v[base + 2]);
        u[base + 1] = _mm_add_epi32(v[base + 1], v[base + 3]);
        u[base + 2] = _mm_sub_epi32(v[base], v[base + 2]);
        u[base + 3] = _mm_sub_epi32(v[base + 1], v[base + 3]);
    }

    // stage 4
    for k in 0..4 {
        v[k] = u[k];
        v[8 + k] = u[8 + k];
    }
    for base in [4usize, 12usize] {
        v[base] = half_btf_sse4_1_val(cospi16, u[base], cospi48, u[base + 1], rnding, bit);
        v[base + 1] = half_btf_sse4_1_val(cospi48, u[base], cospim16, u[base + 1], rnding, bit);
        v[base + 2] = half_btf_sse4_1_val(cospim48, u[base + 2], cospi16, u[base + 3], rnding, bit);
        v[base + 3] = half_btf_sse4_1_val(cospi16, u[base + 2], cospi48, u[base + 3], rnding, bit);
    }

    // stage 5
    for k in 0..4 {
        u[k] = _mm_add_epi32(v[k], v[k + 4]);
        u[k + 4] = _mm_sub_epi32(v[k], v[k + 4]);
        u[8 + k] = _mm_add_epi32(v[8 + k], v[12 + k]);
        u[12 + k] = _mm_sub_epi32(v[8 + k], v[12 + k]);
    }

    // stage 6
    for k in 0..8 {
        v[k] = u[k];
    }
    v[8] = half_btf_sse4_1_val(cospi8, u[8], cospi56, u[9], rnding, bit);
    v[9] = half_btf_sse4_1_val(cospi56, u[8], cospim8, u[9], rnding, bit);
    v[10] = half_btf_sse4_1_val(cospi40, u[10], cospi24, u[11], rnding, bit);
    v[11] = half_btf_sse4_1_val(cospi24, u[10], cospim40, u[11], rnding, bit);
    v[12] = half_btf_sse4_1_val(cospim56, u[12], cospi8, u[13], rnding, bit);
    v[13] = half_btf_sse4_1_val(cospi8, u[12], cospi56, u[13], rnding, bit);
    v[14] = half_btf_sse4_1_val(cospim24, u[14], cospi40, u[15], rnding, bit);
    v[15] = half_btf_sse4_1_val(cospi40, u[14], cospi24, u[15], rnding, bit);

    // stage 7
    for k in 0..8 {
        u[k] = _mm_add_epi32(v[k], v[k + 8]);
        u[k + 8] = _mm_sub_epi32(v[k], v[k + 8]);
    }

    // stage 8
    v[0] = half_btf_sse4_1_val(cospi2, u[0], cospi62, u[1], rnding, bit);
    v[1] = half_btf_sse4_1_val(cospi62, u[0], cospim2, u[1], rnding, bit);
    v[2] = half_btf_sse4_1_val(cospi10, u[2], cospi54, u[3], rnding, bit);
    v[3] = half_btf_sse4_1_val(cospi54, u[2], cospim10, u[3], rnding, bit);
    v[4] = half_btf_sse4_1_val(cospi18, u[4], cospi46, u[5], rnding, bit);
    v[5] = half_btf_sse4_1_val(cospi46, u[4], cospim18, u[5], rnding, bit);
    v[6] = half_btf_sse4_1_val(cospi26, u[6], cospi38, u[7], rnding, bit);
    v[7] = half_btf_sse4_1_val(cospi38, u[6], cospim26, u[7], rnding, bit);
    v[8] = half_btf_sse4_1_val(cospi34, u[8], cospi30, u[9], rnding, bit);
    v[9] = half_btf_sse4_1_val(cospi30, u[8], cospim34, u[9], rnding, bit);
    v[10] = half_btf_sse4_1_val(cospi42, u[10], cospi22, u[11], rnding, bit);
    v[11] = half_btf_sse4_1_val(cospi22, u[10], cospim42, u[11], rnding, bit);
    v[12] = half_btf_sse4_1_val(cospi50, u[12], cospi14, u[13], rnding, bit);
    v[13] = half_btf_sse4_1_val(cospi14, u[12], cospim50, u[13], rnding, bit);
    v[14] = half_btf_sse4_1_val(cospi58, u[14], cospi6, u[15], rnding, bit);
    v[15] = half_btf_sse4_1_val(cospi6, u[14], cospim58, u[15], rnding, bit);

    // stage 9
    [
        v[1], v[14], v[3], v[12], v[5], v[10], v[7], v[8], v[9], v[6], v[11], v[4], v[13], v[2],
        v[15], v[0],
    ]
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn fadst16x16_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, num_cols: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover `num_cols` columns of 16 entries (aliasing allowed).
    for col in 0..num_cols {
        let mut x = [_mm_setzero_si128(); 16];
        for r in 0..16 {
            x[r] = *in_.offset((r as i32 * num_cols + col) as isize);
        }
        let y = fadst16x16_col(x, bit);
        for r in 0..16 {
            *out.offset((r as i32 * num_cols + col) as isize) = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn col_txfm_16x16_rounding_core(in_: &mut [__m128i; 64], shift: i32) {
    for chunk in in_.chunks_exact_mut(16) {
        col_txfm_8x8_rounding_core(chunk.try_into().unwrap(), shift);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn col_txfm_16x16_rounding(in_: *mut __m128i, shift: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_` points to 64 aligned, exclusively writable `__m128i`s.
    col_txfm_16x16_rounding_core(&mut *(in_ as *mut [__m128i; 64]), shift);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn col_txfm_8x16_rounding(in_: &mut [__m128i; 32], shift: i32) {
    for chunk in in_.chunks_exact_mut(16) {
        col_txfm_8x8_rounding_core(chunk.try_into().unwrap(), shift);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn write_buffer_16x16(in_: *const __m128i, mut output: *mut i32) {
    // SAFETY: Caller guarantees SSE4.1 is available, `in_` has 64 readable `__m128i`s, and `output` points to 256 aligned writable `i32`s.
    let size_8x8: i32 = 16 * 4;
    write_buffer_8x8(in_.add(0), output);
    output = output.offset(size_8x8 as isize);
    write_buffer_8x8(in_.add(16), output);
    output = output.offset(size_8x8 as isize);
    write_buffer_8x8(in_.add(32), output);
    output = output.offset(size_8x8 as isize);
    write_buffer_8x8(in_.add(48), output);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idtx16x16_scale(v: __m128i) -> __m128i {
    let fact: __m128i = _mm_set1_epi32(2 * NewSqrt2);
    let offset: __m128i = _mm_set1_epi32(1 << (NewSqrt2Bits - 1));
    _mm_srai_epi32::<NewSqrt2Bits>(_mm_add_epi32(_mm_mullo_epi32(v, fact), offset))
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn idtx16x16_sse4_1(in_: *mut __m128i, out: *mut __m128i, bit: i32, col_num: i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `in_`/`out` cover `16 * col_num` entries (aliasing allowed).
    let _ = bit;
    let num_iters: i32 = 16 * col_num;
    for i in 0..num_iters {
        *out.offset(i as isize) = idtx16x16_scale(*in_.offset(i as isize));
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn apply_16x16_1d_into(in_: &[__m128i; 64], out: &mut [__m128i; 64], kind: i32, bit: i32) {
    if kind == 2 {
        for (dst, &src) in out.iter_mut().zip(in_.iter()) {
            *dst = idtx16x16_scale(src);
        }
        return;
    }
    for col in 0..4 {
        let mut x = [_mm_setzero_si128(); 16];
        for (dst, row) in x.iter_mut().zip(in_.chunks_exact(4)) {
            *dst = row[col];
        }
        let y = if kind == 0 {
            fdct16x16_col(x, bit)
        } else {
            fadst16x16_col(x, bit)
        };
        for (row, &val) in out.chunks_exact_mut(4).zip(y.iter()) {
            row[col] = val;
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn txfm2d_16x16_core(
    buf: &mut [__m128i; 64],
    out: &mut [__m128i; 64],
    tx_type: i32,
    bit_col: i32,
    bit_row: i32,
    shift1: i32,
) {
    let (col_k, row_k) = match tx_type {
        DCT_DCT => (0, 0),
        ADST_DCT | FLIPADST_DCT => (1, 0),
        DCT_ADST | DCT_FLIPADST => (0, 1),
        ADST_ADST | FLIPADST_FLIPADST | ADST_FLIPADST | FLIPADST_ADST => (1, 1),
        IDTX => (2, 2),
        V_DCT => (0, 2),
        H_DCT => (2, 0),
        V_ADST | V_FLIPADST => (1, 2),
        H_ADST | H_FLIPADST => (2, 1),
        _ => return,
    };
    apply_16x16_1d_into(buf, out, col_k, bit_col);
    col_txfm_16x16_rounding_core(out, shift1);
    transpose_16x16_into(out, buf);
    apply_16x16_1d_into(buf, out, row_k, bit_row);
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 aligned readable rows of 16 `i16`s at `stride`, and `coeff` points to 256 aligned writable `i32`s.
    let _ = bd;
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return;
    }
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_16X16 as usize];
    let txw_idx: i32 = get_txw_idx(TX_16X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X16 as TX_SIZE);
    let bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut out: [__m128i; 64] = [_mm_setzero_si128(); 64];
    load_buffer_16x16(
        input,
        in__.as_mut_ptr(),
        stride,
        ud_flip,
        lr_flip,
        *shift.add(0) as i32,
    );
    txfm2d_16x16_core(
        &mut in__,
        &mut out,
        tx_type as i32,
        bit_col,
        bit_row,
        -(*shift.add(1) as i32),
    );
    write_buffer_16x16(out.as_ptr(), coeff);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn flip_buf_sse4_1(in_: &mut [__m128i; 32], out: &[__m128i; 32]) {
    for i in (0..32).step_by(2) {
        in_[30 - i] = out[i];
    }
    for i in (1..32).step_by(2) {
        in_[32 - i] = out[i];
    }
}

static col_highbd_txfm8x8_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct8x8_sse4_1),  // DCT_DCT
    Some(fadst8x8_sse4_1), // ADST_DCT
    Some(fdct8x8_sse4_1),  // DCT_ADST
    Some(fadst8x8_sse4_1), // ADST_ADST
    Some(fadst8x8_sse4_1), // FLIPADST_DCT
    Some(fdct8x8_sse4_1),  // DCT_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_FLIPADST
    Some(fadst8x8_sse4_1), // ADST_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_ADST
    Some(idtx8x8_sse4_1),  // IDTX
    Some(fdct8x8_sse4_1),  // V_DCT
    Some(idtx8x8_sse4_1),  // H_DCT
    Some(fadst8x8_sse4_1), // V_ADST
    Some(idtx8x8_sse4_1),  // H_ADST
    Some(fadst8x8_sse4_1), // V_FLIPADST
    Some(idtx8x8_sse4_1),  // H_FLIPADST
];
static row_highbd_txfm32x8_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct8x8_sse4_1),  // DCT_DCT
    None,                  // ADST_DCT
    None,                  // DCT_ADST
    None,                  // ADST_ADST
    None,                  // FLIPADST_DCT
    None,                  // DCT_FLIPADST
    None,                  // FLIPADST_FLIPADST
    None,                  // ADST_FLIPADST
    None,                  // FLIPADST-ADST
    Some(idtx32x8_sse4_1), // IDTX
    None,                  // V_DCT
    None,                  // H_DCT
    None,                  // V_ADST
    None,                  // H_ADST
    None,                  // V_FLIPADST
    None,                  // H_FLIPADST
];
static col_highbd_txfm4x8_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct4x8_sse4_1),  // DCT_DCT
    Some(fadst8x8_sse4_1), // ADST_DCT
    Some(fdct4x8_sse4_1),  // DCT_ADST
    Some(fadst8x8_sse4_1), // ADST_ADST
    Some(fadst8x8_sse4_1), // FLIPADST_DCT
    Some(fdct4x8_sse4_1),  // DCT_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_FLIPADST
    Some(fadst8x8_sse4_1), // ADST_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_ADST
    Some(idtx8x8_sse4_1),  // IDTX
    Some(fdct4x8_sse4_1),  // V_DCT
    Some(idtx8x8_sse4_1),  // H_DCT
    Some(fadst8x8_sse4_1), // V_ADST
    Some(idtx8x8_sse4_1),  // H_ADST
    Some(fadst8x8_sse4_1), // V_FLIPADST
    Some(idtx8x8_sse4_1),  // H_FLIPADST
];

static row_highbd_txfm8x16_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct16x16_sse4_1),  // DCT_DCT
    Some(fdct16x16_sse4_1),  // ADST_DCT
    Some(fadst16x16_sse4_1), // DCT_ADST
    Some(fadst16x16_sse4_1), // ADST_ADST
    Some(fdct16x16_sse4_1),  // FLIPADST_DCT
    Some(fadst16x16_sse4_1), // DCT_FLIPADST
    Some(fadst16x16_sse4_1), // FLIPADST_FLIPADST
    Some(fadst16x16_sse4_1), // ADST_FLIPADST
    Some(fadst16x16_sse4_1), // FLIPADST_ADST
    Some(idtx16x16_sse4_1),  // IDTX
    Some(idtx16x16_sse4_1),  // V_DCT
    Some(fdct16x16_sse4_1),  // H_DCT
    Some(idtx16x16_sse4_1),  // V_ADST
    Some(fadst16x16_sse4_1), // H_ADST
    Some(idtx16x16_sse4_1),  // V_FLIPADST
    Some(fadst16x16_sse4_1), // H_FLIPADST
];

static col_highbd_txfm8x16_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct16x16_sse4_1),  // DCT_DCT
    Some(fadst16x16_sse4_1), // ADST_DCT
    Some(fdct16x16_sse4_1),  // DCT_ADST
    Some(fadst16x16_sse4_1), // ADST_ADST
    Some(fadst16x16_sse4_1), // FLIPADST_DCT
    Some(fdct16x16_sse4_1),  // DCT_FLIPADST
    Some(fadst16x16_sse4_1), // FLIPADST_FLIPADST
    Some(fadst16x16_sse4_1), // ADST_FLIPADST
    Some(fadst16x16_sse4_1), // FLIPADST_ADST
    Some(idtx16x16_sse4_1),  // IDTX
    Some(fdct16x16_sse4_1),  // V_DCT
    Some(idtx16x16_sse4_1),  // H_DCT
    Some(fadst16x16_sse4_1), // V_ADST
    Some(idtx16x16_sse4_1),  // H_ADST
    Some(fadst16x16_sse4_1), // V_FLIPADST
    Some(idtx16x16_sse4_1),  // H_FLIPADST
];
static row_highbd_txfm8x8_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct8x8_sse4_1),  // DCT_DCT
    Some(fdct8x8_sse4_1),  // ADST_DCT
    Some(fadst8x8_sse4_1), // DCT_ADST
    Some(fadst8x8_sse4_1), // ADST_ADST
    Some(fdct8x8_sse4_1),  // FLIPADST_DCT
    Some(fadst8x8_sse4_1), // DCT_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_FLIPADST
    Some(fadst8x8_sse4_1), // ADST_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_ADST
    Some(idtx8x8_sse4_1),  // IDTX
    Some(idtx8x8_sse4_1),  // V_DCT
    Some(fdct8x8_sse4_1),  // H_DCT
    Some(idtx8x8_sse4_1),  // V_ADST
    Some(fadst8x8_sse4_1), // H_ADST
    Some(idtx8x8_sse4_1),  // V_FLIPADST
    Some(fadst8x8_sse4_1), // H_FLIPADST
];

static row_highbd_txfm4x8_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct4x8_sse4_1),  // DCT_DCT
    Some(fdct4x8_sse4_1),  // ADST_DCT
    Some(fadst8x8_sse4_1), // DCT_ADST
    Some(fadst8x8_sse4_1), // ADST_ADST
    Some(fdct4x8_sse4_1),  // FLIPADST_DCT
    Some(fadst8x8_sse4_1), // DCT_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_FLIPADST
    Some(fadst8x8_sse4_1), // ADST_FLIPADST
    Some(fadst8x8_sse4_1), // FLIPADST_ADST
    Some(idtx8x8_sse4_1),  // IDTX
    Some(idtx8x8_sse4_1),  // V_DCT
    Some(fdct4x8_sse4_1),  // H_DCT
    Some(idtx8x8_sse4_1),  // V_ADST
    Some(fadst8x8_sse4_1), // H_ADST
    Some(idtx8x8_sse4_1),  // V_FLIPADST
    Some(fadst8x8_sse4_1), // H_FLIPADST
];

static row_highbd_txfm4x4_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct4x4_sse4_1),  // DCT_DCT
    Some(fdct4x4_sse4_1),  // ADST_DCT
    Some(fadst4x4_sse4_1), // DCT_ADST
    Some(fadst4x4_sse4_1), // ADST_ADST
    Some(fdct4x4_sse4_1),  // FLIPADST_DCT
    Some(fadst4x4_sse4_1), // DCT_FLIPADST
    Some(fadst4x4_sse4_1), // FLIPADST_FLIPADST
    Some(fadst4x4_sse4_1), // ADST_FLIPADST
    Some(fadst4x4_sse4_1), // FLIPADST_ADST
    Some(idtx4x4_sse4_1),  // IDTX
    Some(idtx4x4_sse4_1),  // V_DCT
    Some(fdct4x4_sse4_1),  // H_DCT
    Some(idtx4x4_sse4_1),  // V_ADST
    Some(fadst4x4_sse4_1), // H_ADST
    Some(idtx4x4_sse4_1),  // V_FLIPADST
    Some(fadst4x4_sse4_1), // H_FLIPADST
];

static col_highbd_txfm4x4_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct4x4_sse4_1),  // DCT_DCT
    Some(fadst4x4_sse4_1), // ADST_DCT
    Some(fdct4x4_sse4_1),  // DCT_ADST
    Some(fadst4x4_sse4_1), // ADST_ADST
    Some(fadst4x4_sse4_1), // FLIPADST_DCT
    Some(fdct4x4_sse4_1),  // DCT_FLIPADST
    Some(fadst4x4_sse4_1), // FLIPADST_FLIPADST
    Some(fadst4x4_sse4_1), // ADST_FLIPADST
    Some(fadst4x4_sse4_1), // FLIPADST_ADST
    Some(idtx4x4_sse4_1),  // IDTX
    Some(fdct4x4_sse4_1),  // V_DCT
    Some(idtx4x4_sse4_1),  // H_DCT
    Some(fadst4x4_sse4_1), // V_ADST
    Some(idtx4x4_sse4_1),  // H_ADST
    Some(fadst4x4_sse4_1), // V_FLIPADST
    Some(idtx4x4_sse4_1),  // H_FLIPADST
];

static col_highbd_txfm8x32_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(av1_fdct32_sse4_1), // DCT_DCT
    None,                    // ADST_DCT
    None,                    // DCT_ADST
    None,                    // ADST_ADST
    None,                    // FLIPADST_DCT
    None,                    // DCT_FLIPADST
    None,                    // FLIPADST_FLIPADST
    None,                    // ADST_FLIPADST
    None,                    // FLIPADST_ADST
    Some(av1_idtx32_sse4_1), // IDTX
    None,                    // V_DCT
    None,                    // H_DCT
    None,                    // V_ADST
    None,                    // H_ADST
    None,                    // V_FLIPADST
    None,                    // H_FLIPADST
];

static row_highbd_txfm8x32_arr: [fwd_transform_1d_sse4_1; TX_TYPES] = [
    Some(fdct16x16_sse4_1), // DCT_DCT
    None,                   // ADST_DCT
    None,                   // DCT_ADST
    None,                   // ADST_ADST
    None,                   // FLIPADST_DCT
    None,                   // DCT_FLIPADST
    None,                   // FLIPADST_FLIPADST
    None,                   // ADST_FLIPADST
    None,                   // FLIPADST_ADST
    Some(idtx16x16_sse4_1), // IDTX
    None,                   // V_DCT
    None,                   // H_DCT
    None,                   // V_ADST
    None,                   // H_ADST
    None,                   // V_FLIPADST
    None,                   // H_FLIPADST
];

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 aligned readable rows of 16 `i16`s at `stride`, and `coeff` points to 128 aligned writable `i32`s.
    let mut in__: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let mut out_: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let out: *mut __m128i = out_.as_mut_ptr();
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_16X8 as usize];
    let txw_idx: i32 = get_txw_idx(TX_16X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X8 as TX_SIZE);
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm8x8_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm8x16_arr[tx_type as usize];
    let bit: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);

    for i in 0..2 {
        load_buffer_8x8(
            input.offset((i * 8) as isize),
            in_,
            stride,
            ud_flip,
            0,
            *shift.add(0) as i32,
        );
        col_txfm.unwrap()(in_, in_, bit, 2);
        col_txfm_8x8_rounding(in_, -(*shift.add(1) as i32));
        transpose_8x8(in_, out.offset((i * 16) as isize));
    }

    if lr_flip != 0 {
        flip_buf_sse4_1(
            &mut *(in_ as *mut [__m128i; 32]),
            &*(out as *const [__m128i; 32]),
        );
        row_txfm.unwrap()(in_, out, bit, 2);
    } else {
        row_txfm.unwrap()(out, out, bit, 2);
    }

    for i in 0..2 {
        av1_round_shift_rect_array_32_sse4_1(
            out.offset((i * 16) as isize),
            in_,
            16,
            -(*shift.add(2) as i32),
            NewSqrt2,
        );
        write_buffer_8x8(in_, coeff.offset((i * 64) as isize));
    }
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 aligned readable rows of 8 `i16`s at `stride`, and `coeff` points to 128 writable `i32`s.
    let mut in__: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let mut out_: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let out: *mut __m128i = out_.as_mut_ptr();
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_8X16 as usize];
    let txw_idx: i32 = get_txw_idx(TX_8X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X16 as TX_SIZE);
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm8x16_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm8x8_arr[tx_type as usize];
    let bit: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);

    load_buffer_8x16(input, in_, stride, ud_flip, lr_flip, *shift.add(0) as i32);
    col_txfm.unwrap()(in_, in_, bit, 2);
    col_txfm_8x16_rounding(&mut *(in_ as *mut [__m128i; 32]), -(*shift.add(1) as i32));
    transpose_8x8(in_, out);
    transpose_8x8(in_.add(16), out.add(16));

    for i in 0..2 {
        row_txfm.unwrap()(out.offset((i * 16) as isize), out, bit, 2);
        av1_round_shift_rect_array_32_sse4_1(out, out, 16, -(*shift.add(2) as i32), NewSqrt2);
        write_buffer_16x8(out, coeff.offset((i * 8) as isize), 16);
    }
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 readable rows of 4 `i16`s at `stride`, and `coeff` points to 64 aligned writable `i32`s.
    let mut in__: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoeff128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_4X16 as usize];
    let txw_idx: i32 = get_txw_idx(TX_4X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_4X16 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_4X16 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_4X16 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm8x16_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm4x4_arr[tx_type as usize];

    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);
    // col transform
    load_buffer_4x16(input, in_, stride, ud_flip, lr_flip, *shift.add(0) as i32);
    col_txfm.unwrap()(in_, outcoeff128, bitcol, 1);
    col_txfm_8x8_rounding(outcoeff128, -(*shift.add(1) as i32));
    transpose_8nx8n(outcoeff128, in_, txfm_size_col, txfm_size_row);

    // row transform
    for i in 0..4 {
        let mut tmp_: [__m128i; 4] = [_mm_setzero_si128(); 4];
        let tmp: *mut __m128i = tmp_.as_mut_ptr();
        row_txfm.unwrap()(in_.offset(i as isize), tmp, bitrow, txfm_size_row >> 2);
        store_output_w4(
            coeff.offset((i * 4) as isize),
            tmp,
            txfm_size_row,
            txfm_size_col,
        );
    }
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x4_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 16 `i16`s at `stride`, and `coeff` points to 64 aligned writable `i32`s.
    let mut in__: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoeff128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_16X4 as usize];
    let txw_idx: i32 = get_txw_idx(TX_16X4 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X4 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_16X4 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_16X4 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm4x4_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm8x16_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);

    // col transform
    load_buffer_16x4(input, in_, stride, ud_flip, lr_flip, *shift.add(0) as i32);

    for i in 0..(txfm_size_col >> 2) {
        let cur_in: *mut __m128i = in_.offset((i * txfm_size_row) as isize);
        col_txfm.unwrap()(cur_in, cur_in, bitcol, 1);
        transpose_32bit_4x4(cur_in, cur_in);
    }
    col_txfm_8x8_rounding_core(&mut *(in_ as *mut [__m128i; 16]), -(*shift.add(1) as i32));

    // row transform
    row_txfm.unwrap()(in_, outcoeff128, bitrow, 1);
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x32_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 32 aligned readable rows of 16 `i16`s at `stride`, and `coeff` points to 512 aligned writable `i32`s.
    let mut in__: [__m128i; 128] = [_mm_setzero_si128(); 128];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoef128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_16X32 as usize];
    let txw_idx: i32 = get_txw_idx(TX_16X32 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X32 as TX_SIZE);
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm8x32_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm8x32_arr[tx_type as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;

    // column transform
    load_buffer_16x16(input, in_, stride, 0, 0, *shift.add(0) as i32);
    load_buffer_16x16(
        input.offset((16 * stride) as isize),
        in_.add(64),
        stride,
        0,
        0,
        *shift.add(0) as i32,
    );

    for i in 0..4 {
        col_txfm.unwrap()(in_.offset(i as isize), in_.offset(i as isize), bitcol, 4);
    }
    col_txfm_16x16_rounding(in_.add(0), -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(in_.add(64), -(*shift.add(1) as i32));
    transpose_8nx8n(in_, outcoef128, 16, 32);

    // row transform
    row_txfm.unwrap()(outcoef128, in_, bitrow, 8);
    av1_round_shift_rect_array_32_sse4_1(in_, outcoef128, 128, -(*shift.add(2) as i32), NewSqrt2);
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x64_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 64 readable rows of 32 `i16`s at `stride`, and `coeff` points to 1024 aligned writable `i32`s.
    let _ = tx_type;
    let mut in__: [__m128i; 512] = [_mm_setzero_si128(); 512];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoef128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_32X64 as usize];
    let txw_idx: i32 = get_txw_idx(TX_32X64 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_32X64 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_32X64 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_32X64 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let num_row: i32 = txfm_size_row >> 2;
    let num_col: i32 = txfm_size_col >> 2;

    // column transform
    load_buffer_32x8n(
        input,
        in_,
        stride,
        0,
        0,
        *shift.add(0) as i32,
        txfm_size_row,
    );
    for i in 0..num_col {
        av1_fdct64_sse4_1(
            in_.offset(i as isize),
            in_.offset(i as isize),
            bitcol as i8,
            num_col,
            num_col,
        );
    }
    for i in 0..num_col {
        col_txfm_16x16_rounding(
            in_.offset((i * txfm_size_row) as isize),
            -(*shift.add(1) as i32),
        );
    }
    transpose_8nx8n(in_, outcoef128, txfm_size_col, txfm_size_row);

    // row transform
    for i in 0..num_row {
        av1_fdct32_sse4_1(
            outcoef128.offset(i as isize),
            in_.offset(i as isize),
            bitrow,
            num_row,
        );
    }
    for i in 0..txfm_size_col {
        av1_round_shift_rect_array_32_sse4_1(
            in_.offset((i * 16) as isize),
            outcoef128.offset((i * 8) as isize),
            8,
            -(*shift.add(2) as i32),
            NewSqrt2,
        );
    }
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x32_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 32 readable rows of 64 `i16`s at `stride`, and `coeff` points to 2048 aligned writable `i32`s.
    let _ = tx_type;
    let mut in__: [__m128i; 512] = [_mm_setzero_si128(); 512];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoef128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_64X32 as usize];
    let txw_idx: i32 = get_txw_idx(TX_64X32 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_64X32 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_64X32 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_64X32 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let num_row: i32 = txfm_size_row >> 2;
    let num_col: i32 = txfm_size_col >> 2;

    // column transform
    for i in 0..32 {
        load_buffer_4x4(
            input.add(0).offset((i * stride) as isize),
            in_.add(0).offset((i * 16) as isize),
            4,
            0,
            0,
            *shift.add(0) as i32,
        );
        load_buffer_4x4(
            input.add(16).offset((i * stride) as isize),
            in_.add(4).offset((i * 16) as isize),
            4,
            0,
            0,
            *shift.add(0) as i32,
        );
        load_buffer_4x4(
            input.add(32).offset((i * stride) as isize),
            in_.add(8).offset((i * 16) as isize),
            4,
            0,
            0,
            *shift.add(0) as i32,
        );
        load_buffer_4x4(
            input.add(48).offset((i * stride) as isize),
            in_.add(12).offset((i * 16) as isize),
            4,
            0,
            0,
            *shift.add(0) as i32,
        );
    }

    for i in 0..num_col {
        av1_fdct32_sse4_1(
            in_.offset(i as isize),
            in_.offset(i as isize),
            bitcol,
            num_col,
        );
    }

    for i in 0..num_row {
        col_txfm_16x16_rounding(
            in_.offset((i * txfm_size_col) as isize),
            -(*shift.add(1) as i32),
        );
    }
    transpose_8nx8n(in_, outcoef128, txfm_size_col, txfm_size_row);

    // row transform
    for i in 0..num_row {
        av1_fdct64_sse4_1(
            outcoef128.offset(i as isize),
            in_.offset(i as isize),
            bitrow as i8,
            num_row,
            num_row,
        );
    }
    av1_round_shift_rect_array_32_sse4_1(in_, outcoef128, 512, -(*shift.add(2) as i32), NewSqrt2);
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 readable rows of 32 `i16`s at `stride`, and `coeff` points to 512 aligned writable `i32`s.
    let mut in__: [__m128i; 128] = [_mm_setzero_si128(); 128];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoef128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_32X16 as usize];
    let txw_idx: i32 = get_txw_idx(TX_32X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_32X16 as TX_SIZE);
    let col_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm8x32_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm8x32_arr[tx_type as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;

    // column transform
    load_buffer_32x8n(input, in_, stride, 0, 0, *shift.add(0) as i32, 16);
    col_txfm.unwrap()(in_, in_, bitcol, 8);
    col_txfm_16x16_rounding(in_.add(0), -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(in_.add(64), -(*shift.add(1) as i32));
    transpose_8nx8n(in_, outcoef128, 32, 16);

    // row transform
    for i in 0..4 {
        row_txfm.unwrap()(
            outcoef128.offset(i as isize),
            in_.offset(i as isize),
            bitrow,
            4,
        );
    }
    av1_round_shift_rect_array_32_sse4_1(in_, outcoef128, 128, -(*shift.add(2) as i32), NewSqrt2);
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x32_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 32 aligned readable rows of 8 `i16`s at `stride`, and `coeff` points to 256 aligned writable `i32`s.
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoef128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_8X32 as usize];
    let txw_idx: i32 = get_txw_idx(TX_8X32 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X32 as TX_SIZE);
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm8x32_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm32x8_arr[tx_type as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;

    let txfm_size_col: i32 = tx_size_wide[TX_8X32 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_8X32 as usize];
    let num_col: i32 = txfm_size_col >> 2;

    // column transform
    load_buffer_8x16(input, in_, stride, 0, 0, *shift.add(0) as i32);
    load_buffer_8x16(
        input.offset(((txfm_size_row >> 1) * stride) as isize),
        in_.offset(txfm_size_row as isize),
        stride,
        0,
        0,
        *shift.add(0) as i32,
    );

    for i in 0..num_col {
        col_txfm.unwrap()(
            in_.offset(i as isize),
            in_.offset(i as isize),
            bitcol,
            num_col,
        );
    }
    col_txfm_16x16_rounding_core(&mut *(in_ as *mut [__m128i; 64]), -(*shift.add(1) as i32));
    transpose_8nx8n(in_, outcoef128, txfm_size_col, txfm_size_row);

    // row transform
    for i in (0..txfm_size_col).step_by(2) {
        row_txfm.unwrap()(
            outcoef128.offset(i as isize),
            outcoef128.offset(i as isize),
            bitrow,
            txfm_size_col,
        );
    }
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 readable rows of 32 `i16`s at `stride`, and `coeff` points to 256 aligned writable `i32`s.
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoef128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_32X8 as usize];
    let txw_idx: i32 = get_txw_idx(TX_32X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_32X8 as TX_SIZE);
    let col_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm32x8_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm8x32_arr[tx_type as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;

    let txfm_size_col: i32 = tx_size_wide[TX_32X8 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_32X8 as usize];
    let num_col: i32 = txfm_size_row >> 2;

    // column transform
    load_buffer_32x8n(input, in_, stride, 0, 0, *shift.add(0) as i32, 8);
    for i in (0..txfm_size_row).step_by(2) {
        col_txfm.unwrap()(
            in_.offset(i as isize),
            in_.offset(i as isize),
            bitcol,
            txfm_size_row,
        );
    }

    col_txfm_16x16_rounding_core(&mut *(in_ as *mut [__m128i; 64]), -(*shift.add(1) as i32));
    transpose_8nx8n(in_, outcoef128, txfm_size_col, txfm_size_row);

    // row transform
    for i in 0..num_col {
        row_txfm.unwrap()(
            outcoef128.offset(i as isize),
            outcoef128.offset(i as isize),
            bitrow,
            num_col,
        );
    }
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 readable rows of 4 `i16`s at `stride`, and `coeff` points to 32 aligned writable `i32`s.
    let mut in__: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_4X8 as usize];
    let txw_idx: i32 = get_txw_idx(TX_4X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_4X8 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_4X8 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_4X8 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm4x8_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm4x4_arr[tx_type as usize];

    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);

    load_buffer_4x8(input, in_, stride, ud_flip, lr_flip, *shift.add(0) as i32);
    col_txfm.unwrap()(in_, in_, bitcol, 1);
    col_txfm_4x8_rounding(&mut *(in_ as *mut [__m128i; 8]), -(*shift.add(1) as i32));

    for i in 0..2 {
        let cur_in: *mut __m128i = in_.offset((i * 4) as isize);
        transpose_32bit_4x4(cur_in, cur_in);
        row_txfm.unwrap()(cur_in, cur_in, bitrow, 1);
        av1_round_shift_rect_array_32_sse4_1(
            cur_in,
            cur_in,
            txfm_size_col,
            -(*shift.add(2) as i32),
            NewSqrt2,
        );
        store_output_w4(coeff.offset((i * 4) as isize), cur_in, txfm_size_row, 4);
    }
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x4_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 8 `i16`s at `stride`, and `coeff` points to 32 aligned writable `i32`s.
    let mut in__: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoeff128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_8X4 as usize];
    let txw_idx: i32 = get_txw_idx(TX_8X4 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X4 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_8X4 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_8X4 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_txfm: fwd_transform_1d_sse4_1 = col_highbd_txfm4x4_arr[tx_type as usize];
    let row_txfm: fwd_transform_1d_sse4_1 = row_highbd_txfm4x8_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);
    // col tranform
    load_buffer_8x4(input, in_, stride, ud_flip, lr_flip, *shift.add(0) as i32);
    for i in 0..2 {
        let cur_in: *mut __m128i = in_.offset((i * txfm_size_row) as isize);
        col_txfm.unwrap()(cur_in, cur_in, bitcol, 1);
        transpose_32bit_4x4(cur_in, cur_in);
    }
    col_txfm_4x8_rounding(&mut *(in_ as *mut [__m128i; 8]), -(*shift.add(1) as i32));

    // row tranform
    row_txfm.unwrap()(in_, outcoeff128, bitrow, 1);
    av1_round_shift_rect_array_32_sse4_1(
        outcoeff128,
        outcoeff128,
        txfm_size_col,
        -(*shift.add(2) as i32),
        NewSqrt2,
    );
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x64_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 64 readable rows of 16 `i16`s at `stride`, and `coeff` points to 1024 aligned writable `i32`s.
    let mut in__: [__m128i; 256] = [_mm_setzero_si128(); 256];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoeff128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_16X64 as usize];
    let txw_idx: i32 = get_txw_idx(TX_16X64 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X64 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_16X64 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_16X64 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);
    let num_col: i32 = txfm_size_col >> 2;
    // col tranform
    {
        let mut i: i32 = 0;
        while i < txfm_size_row {
            load_buffer_4x4(
                input.offset(((i + 0) * stride) as isize),
                in_.offset(((i + 0) * num_col) as isize),
                num_col,
                ud_flip,
                lr_flip,
                *shift.add(0) as i32,
            );
            load_buffer_4x4(
                input.offset(((i + 1) * stride) as isize),
                in_.offset(((i + 1) * num_col) as isize),
                num_col,
                ud_flip,
                lr_flip,
                *shift.add(0) as i32,
            );
            load_buffer_4x4(
                input.offset(((i + 2) * stride) as isize),
                in_.offset(((i + 2) * num_col) as isize),
                num_col,
                ud_flip,
                lr_flip,
                *shift.add(0) as i32,
            );
            load_buffer_4x4(
                input.offset(((i + 3) * stride) as isize),
                in_.offset(((i + 3) * num_col) as isize),
                num_col,
                ud_flip,
                lr_flip,
                *shift.add(0) as i32,
            );
            i += num_col;
        }
    }

    for i in 0..num_col {
        av1_fdct64_sse4_1(
            in_.offset(i as isize),
            outcoeff128.offset(i as isize),
            bitcol as i8,
            num_col,
            num_col,
        );
    }

    col_txfm_16x16_rounding(outcoeff128, -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(outcoeff128.add(64), -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(outcoeff128.add(128), -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(outcoeff128.add(192), -(*shift.add(1) as i32));

    transpose_8nx8n(outcoeff128, in_, txfm_size_col, 32);
    fdct16x16_sse4_1(in_, outcoeff128, bitrow, 8);
    let _ = bd;
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 readable rows of 64 `i16`s at `stride`, and `coeff` points to 1024 aligned writable `i32`s.
    let mut in__: [__m128i; 256] = [_mm_setzero_si128(); 256];
    let in_: *mut __m128i = in__.as_mut_ptr();
    let outcoeff128: *mut __m128i = coeff as *mut __m128i;
    let shift: *const i8 = av1_fwd_txfm_shift_ls[TX_64X16 as usize];
    let txw_idx: i32 = get_txw_idx(TX_64X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_64X16 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_64X16 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_64X16 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    get_flip_cfg(tx_type, &mut ud_flip, &mut lr_flip);
    // col tranform
    for i in 0..txfm_size_row {
        load_buffer_4x4(
            input.add(0).offset((i * stride) as isize),
            in_.add(0).offset((i * txfm_size_row) as isize),
            4,
            ud_flip,
            lr_flip,
            *shift.add(0) as i32,
        );
        load_buffer_4x4(
            input.add(16).offset((i * stride) as isize),
            in_.add(4).offset((i * txfm_size_row) as isize),
            4,
            ud_flip,
            lr_flip,
            *shift.add(0) as i32,
        );
        load_buffer_4x4(
            input.add(32).offset((i * stride) as isize),
            in_.add(8).offset((i * txfm_size_row) as isize),
            4,
            ud_flip,
            lr_flip,
            *shift.add(0) as i32,
        );
        load_buffer_4x4(
            input.add(48).offset((i * stride) as isize),
            in_.add(12).offset((i * txfm_size_row) as isize),
            4,
            ud_flip,
            lr_flip,
            *shift.add(0) as i32,
        );
    }

    fdct16x16_sse4_1(in_, outcoeff128, bitcol, txfm_size_row);
    col_txfm_16x16_rounding(outcoeff128, -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(outcoeff128.add(64), -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(outcoeff128.add(128), -(*shift.add(1) as i32));
    col_txfm_16x16_rounding(outcoeff128.add(192), -(*shift.add(1) as i32));

    transpose_8nx8n(outcoeff128, in_, txfm_size_col, txfm_size_row);
    for i in 0..4 {
        av1_fdct64_sse4_1(
            in_.offset(i as isize),
            outcoeff128.offset(i as isize),
            bitrow as i8,
            4,
            4,
        );
    }
    core::ptr::write_bytes(
        coeff.offset((txfm_size_row * 32) as isize),
        0,
        (txfm_size_row * 32) as usize,
    );
    let _ = bd;
}

// ---------------------------------------------------------------------------
// av1_fwht4x4_sse4_1, transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).

// From aom_dsp/txfm_common.h.
const UNIT_QUANT_SHIFT: i32 = 2;

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwht4x4_sse4_1_simd_1(in_: &[__m128i; 4], op: &mut [__m128i; 4]) {
    op[0] = _mm_cvtepi16_epi32(in_[0]);
    op[1] = _mm_cvtepi16_epi32(in_[1]);
    op[2] = _mm_cvtepi16_epi32(in_[2]);
    op[3] = _mm_cvtepi16_epi32(in_[3]);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwht4x4_sse4_1_simd_2(op: &mut [__m128i; 4]) {
    let mut a1: __m128i = op[0];
    let mut b1: __m128i = op[1];
    let mut c1: __m128i = op[2];
    let mut d1: __m128i = op[3];
    let mut e1: __m128i = _mm_setzero_si128();
    a1 = _mm_add_epi32(a1, b1); // a1 += b1
    d1 = _mm_sub_epi32(d1, c1); // d1 = d1 - c1
    e1 = _mm_sub_epi32(a1, d1); // e1 = (a1 - d1) >> 1
    e1 = _mm_srai_epi32::<{ 1 }>(e1);
    b1 = _mm_sub_epi32(e1, b1); // b1 = e1 - b1
    c1 = _mm_sub_epi32(e1, c1); // c1 = e1 - c1
    a1 = _mm_sub_epi32(a1, c1); // a1 -= c1
    d1 = _mm_add_epi32(d1, b1); // d1 += b1
    op[0] = a1;
    op[1] = c1;
    op[2] = d1;
    op[3] = b1;
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwht4x4_sse4_1_simd_3(op: &mut [__m128i; 4]) {
    op[0] = _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(op[0]);
    op[1] = _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(op[1]);
    op[2] = _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(op[2]);
    op[3] = _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(op[3]);
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwht4x4_sse4_1(
    input: *const i16,
    output: *mut i32,
    stride: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_fwht4x4_sse4_1`.
    let mut in_: [__m128i; 4] = [_mm_setzero_si128(); 4];
    in_[0] = _mm_loadl_epi64(input.offset((0 * stride) as isize) as *const __m128i);
    in_[1] = _mm_loadl_epi64(input.offset((1 * stride) as isize) as *const __m128i);
    in_[2] = _mm_loadl_epi64(input.offset((2 * stride) as isize) as *const __m128i);
    in_[3] = _mm_loadl_epi64(input.offset((3 * stride) as isize) as *const __m128i);
    // Convert to int32_t.
    let mut op: [__m128i; 4] = [_mm_setzero_si128(); 4];
    av1_fwht4x4_sse4_1_simd_1(&in_, &mut op);
    for i in 0..2 {
        av1_fwht4x4_sse4_1_simd_2(&mut op);
        if i == 0 {
            transpose_32bit_4x4(op.as_mut_ptr() as *const __m128i, op.as_mut_ptr());
        }
    }
    av1_fwht4x4_sse4_1_simd_3(&mut op);
    _mm_storeu_si128(output as *mut __m128i, op[0]);
    _mm_storeu_si128(output.offset(4) as *mut __m128i, op[1]);
    _mm_storeu_si128(output.offset(8) as *mut __m128i, op[2]);
    _mm_storeu_si128(output.offset(12) as *mut __m128i, op[3]);
}

// col tranform
