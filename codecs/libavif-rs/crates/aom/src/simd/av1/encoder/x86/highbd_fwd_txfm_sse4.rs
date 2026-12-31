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

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

use crate::av1::common::av1_txfm::{cospi_slice, flip_cfg, get_txh_idx, get_txw_idx, sinpi_slice};
use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::encoder::av1_fwd_txfm2d::{
    av1_fwd_cos_bit_col, av1_fwd_cos_bit_row, av1_fwd_txfm_shift_ls,
};
use crate::simd::aom_dsp__x86__transpose_sse2::transpose_32bit_4x4;
use crate::simd::aom_dsp__x86__txfm_common_sse2::mm_reverse_epi16;
use crate::simd::av1__common__x86__av1_txfm_sse4::av1_round_shift_rect_array_32_sse4_1;
use crate::simd::av1__common__x86__highbd_txfm_utility_sse4::transpose_8nx8n;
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
unsafe fn _sh2(tx: i32) -> [i8; 2] {
    // SAFETY: Caller guarantees `tx` is a valid `TX_SIZE` index with at least 2 shift entries.
    let s = av1_fwd_txfm_shift_ls[tx as usize];
    [*s, *s.add(1)]
}

#[inline]
unsafe fn _sh3(tx: i32) -> [i8; 3] {
    // SAFETY: Caller guarantees `tx` is a valid `TX_SIZE` index with at least 3 shift entries.
    let s = av1_fwd_txfm_shift_ls[tx as usize];
    [*s, *s.add(1), *s.add(2)]
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _rs_io() -> impl Fn(&[__m128i], &mut [__m128i], i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and invoked slice lengths cover `n`.
    |i, o, n, sh| av1_round_shift_rect_array_32_sse4_1(i.as_ptr(), o.as_mut_ptr(), n, sh, NewSqrt2)
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _rs_inp() -> impl Fn(&mut [__m128i], i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and invoked slice lengths cover `n`.
    |b, n, sh| {
        let p = b.as_mut_ptr();
        av1_round_shift_rect_array_32_sse4_1(p.cast_const(), p, n, sh, NewSqrt2)
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _rs_out(dst: *mut i32) -> impl Fn(&[__m128i], usize, i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `dst` is a 16-byte aligned writable output buffer.
    let o = dst.cast::<__m128i>();
    move |s, off, n, sh| {
        av1_round_shift_rect_array_32_sse4_1(s.as_ptr(), o.add(off), n, sh, NewSqrt2)
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _t8n<const N: usize>() -> impl Fn(&[__m128i; N], &mut [__m128i; N], i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `N` covers the `c x r` transpose block.
    |s, d, c, r| transpose_8nx8n(s.as_ptr(), d.as_mut_ptr(), c, r)
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _t8n_out<const N: usize>(dst: *mut i32) -> impl Fn(&[__m128i; N], i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `dst` is a 16-byte aligned writable buffer for `c x r`.
    let o = dst.cast::<__m128i>();
    move |s, c, r| transpose_8nx8n(s.as_ptr(), o, c, r)
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _tx32_inp<const N: usize>(tx: TX_TYPE) -> impl Fn(&mut [__m128i; N], usize, i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `N` covers the strided 32-point transform.
    move |b, i, bit, n| {
        let p = b.as_mut_ptr().add(i);
        if tx as i32 == DCT_DCT {
            av1_fdct32_sse4_1(p, p, bit, n)
        } else {
            av1_idtx32_sse4_1(p, p, bit, n)
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _tx32_from<const N: usize>(
    src: *mut i32,
    tx: TX_TYPE,
) -> impl Fn(&mut [__m128i; N], usize, i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `src` is a 16-byte aligned readable buffer.
    let s = src.cast::<__m128i>();
    move |d, i, bit, n| {
        if tx as i32 == DCT_DCT {
            av1_fdct32_sse4_1(s.add(i), d.as_mut_ptr().add(i), bit, n)
        } else {
            av1_idtx32_sse4_1(s.add(i), d.as_mut_ptr().add(i), bit, n)
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _tx32_on(buf: *mut i32, tx: TX_TYPE) -> impl Fn(usize, i32, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `buf` is a 16-byte aligned writable buffer.
    let p0 = buf.cast::<__m128i>();
    move |i, bit, n| {
        let p = p0.add(i);
        if tx as i32 == DCT_DCT {
            av1_fdct32_sse4_1(p, p, bit, n)
        } else {
            av1_idtx32_sse4_1(p, p, bit, n)
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _fdct64_inp<const N: usize>() -> impl Fn(&mut [__m128i; N], usize, i8, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `N` covers the strided 64-point transform.
    |b, i, bit, n| {
        let p = b.as_mut_ptr().add(i);
        av1_fdct64_sse4_1(p, p, bit, n, n)
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _fdct64_from<const N: usize>(
    src: *mut i32,
) -> impl Fn(&mut [__m128i; N], usize, i8, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `src` is a 16-byte aligned readable buffer.
    let s = src.cast::<__m128i>();
    move |d, i, bit, n| av1_fdct64_sse4_1(s.add(i), d.as_mut_ptr().add(i), bit, n, n)
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _fdct64_io<const N: usize>(
) -> impl Fn(&mut [__m128i; N], &mut [__m128i; N], usize, i8, i32) {
    // SAFETY: Caller guarantees SSE4.1 is available and `N` covers the strided 64-point transform.
    |s, d, i, bit, n| av1_fdct64_sse4_1(s.as_mut_ptr().add(i), d.as_mut_ptr().add(i), bit, n, n)
}

#[inline]
#[target_feature(enable = "sse4.1")]
unsafe fn _fdct64_to<const N: usize>(dst: *mut i32) -> impl Fn(&mut [__m128i; N], usize, i8) {
    // SAFETY: Caller guarantees SSE4.1 is available and `dst` is a 16-byte aligned writable buffer.
    let o = dst.cast::<__m128i>();
    move |s, i, bit| av1_fdct64_sse4_1(s.as_mut_ptr().add(i), o.add(i), bit, 4, 4)
}

#[inline]
unsafe fn _cp_from<const N: usize>(src: *const i32) -> impl Fn(&mut [__m128i; N]) {
    // SAFETY: Caller guarantees `src` is aligned and readable for `N` `__m128i` vectors.
    let s = src.cast::<__m128i>();
    move |d| core::ptr::copy_nonoverlapping(s, d.as_mut_ptr(), N)
}

#[inline]
unsafe fn _cp_to<const N: usize>(dst: *mut i32) -> impl Fn(&[__m128i; N]) {
    // SAFETY: Caller guarantees `dst` is aligned and writable for `N` `__m128i` vectors.
    let o = dst.cast::<__m128i>();
    move |s| core::ptr::copy_nonoverlapping(s.as_ptr(), o, N)
}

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
fn store_output_w4(
    out_off: isize,
    in_: &[__m128i],
    stride: i32,
    out_size: i32,
    store_out: &impl Fn(isize, __m128i),
) {
    for i in 0..out_size {
        store_out(out_off + (i * stride) as isize, in_[i as usize]);
    }
}

// av1_fwht4x4_sse4_1 is not translated (see the translation notes).

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_4x4(
    in_off: isize,
    in_: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> i64,
) {
    let raw = if flipud == 0 {
        [
            _mm_cvtsi64_si128(load_in(in_off + (0 * stride) as isize)),
            _mm_cvtsi64_si128(load_in(in_off + (1 * stride) as isize)),
            _mm_cvtsi64_si128(load_in(in_off + (2 * stride) as isize)),
            _mm_cvtsi64_si128(load_in(in_off + (3 * stride) as isize)),
        ]
    } else {
        [
            _mm_cvtsi64_si128(load_in(in_off + (3 * stride) as isize)),
            _mm_cvtsi64_si128(load_in(in_off + (2 * stride) as isize)),
            _mm_cvtsi64_si128(load_in(in_off + (1 * stride) as isize)),
            _mm_cvtsi64_si128(load_in(in_off + (0 * stride) as isize)),
        ]
    };
    let out = load_buffer_4x4_post(raw, fliplr, shift);
    in_[..4].copy_from_slice(&out);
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
fn fdct4x4_strided(in_: &[__m128i], out: &mut [__m128i], bit: i32, num_col: usize) {
    let x = [in_[0], in_[num_col], in_[2 * num_col], in_[3 * num_col]];
    let y = fdct4x4_col(x, bit);
    out[..4].copy_from_slice(&y);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct4x4_in_place(buf: &mut [__m128i], bit: i32) {
    let y = fdct4x4_col([buf[0], buf[1], buf[2], buf[3]], bit);
    buf[..4].copy_from_slice(&y);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn write_buffer_4x4(res: &[__m128i; 4], store_out: &impl Fn(isize, __m128i)) {
    for i in 0..4 {
        store_out((i * 4) as isize, res[i]);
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
fn fadst4x4_strided(in_: &[__m128i], out: &mut [__m128i], bit: i32, num_col: usize) {
    let x = [in_[0], in_[num_col], in_[2 * num_col], in_[3 * num_col]];
    let y = fadst4x4_col(x, bit);
    out[..4].copy_from_slice(&y);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fadst4x4_in_place(buf: &mut [__m128i], bit: i32) {
    let y = fadst4x4_col([buf[0], buf[1], buf[2], buf[3]], bit);
    buf[..4].copy_from_slice(&y);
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
fn idtx4x4_strided(in_: &[__m128i], out: &mut [__m128i], col_num: usize) {
    let x = [in_[0], in_[col_num], in_[2 * col_num], in_[3 * col_num]];
    let y = idtx4x4_col(x);
    out[..4].copy_from_slice(&y);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idtx4x4_in_place(buf: &mut [__m128i]) {
    let y = idtx4x4_col([buf[0], buf[1], buf[2], buf[3]]);
    buf[..4].copy_from_slice(&y);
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

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_4x4_body(
    (input_stride, tx_type, shift0): (i32, TX_TYPE, i8),
    load_in: impl Fn(isize) -> i64,
    store_out: impl Fn(isize, __m128i),
) {
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return;
    }
    let txw_idx: i32 = get_txw_idx(TX_4X4 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_4X4 as TX_SIZE);
    let bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut in__: [__m128i; 4] = [_mm_setzero_si128(); 4];
    load_buffer_4x4(
        0,
        &mut in__,
        input_stride,
        ud_flip,
        lr_flip,
        shift0 as i32,
        &load_in,
    );
    let out = txfm2d_4x4_core(in__, tx_type as i32, bit_col, bit_row);
    write_buffer_4x4(&out, &store_out);
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x4_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    input_stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 4 `i16`s at `input_stride`, and `coeff` points to 16 aligned writable `i32`s.
    av1_fwd_txfm2d_4x4_body(
        (
            input_stride,
            tx_type,
            *av1_fwd_txfm_shift_ls[TX_4X4 as usize],
        ),
        _rdu(input),
        _wra(coeff),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_8x8(
    in_off: isize,
    in_: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> __m128i,
) {
    let raw = if flipud == 0 {
        [
            load_in(in_off + (0 * stride) as isize),
            load_in(in_off + (1 * stride) as isize),
            load_in(in_off + (2 * stride) as isize),
            load_in(in_off + (3 * stride) as isize),
            load_in(in_off + (4 * stride) as isize),
            load_in(in_off + (5 * stride) as isize),
            load_in(in_off + (6 * stride) as isize),
            load_in(in_off + (7 * stride) as isize),
        ]
    } else {
        [
            load_in(in_off + (7 * stride) as isize),
            load_in(in_off + (6 * stride) as isize),
            load_in(in_off + (5 * stride) as isize),
            load_in(in_off + (4 * stride) as isize),
            load_in(in_off + (3 * stride) as isize),
            load_in(in_off + (2 * stride) as isize),
            load_in(in_off + (1 * stride) as isize),
            load_in(in_off + (0 * stride) as isize),
        ]
    };
    let out = load_buffer_8x8_post(raw, fliplr, shift);
    in_[..16].copy_from_slice(&out);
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
fn col_txfm_4x8_rounding(in_: &mut [__m128i; 8], shift: i32) {
    let rounding: __m128i = _mm_set1_epi32(1 << (shift - 1));
    let sh = _mm_cvtsi32_si128(shift);
    for v in in_.iter_mut() {
        *v = _mm_sra_epi32(_mm_add_epi32(*v, rounding), sh);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn write_buffer_8x8(res: &[__m128i], out_off: isize, store_out: &impl Fn(isize, __m128i)) {
    for i in 0..16 {
        store_out(out_off + (i * 4) as isize, res[i]);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn write_buffer_16x8(
    res: &[__m128i],
    out_off: isize,
    stride: i32,
    store_out: &impl Fn(isize, __m128i),
) {
    for i in 0..8 {
        let row = out_off + (stride * i) as isize;
        store_out(row, res[(2 * i) as usize]);
        store_out(row + 4, res[(2 * i + 1) as usize]);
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
fn fdct4x8_in_place(buf: &mut [__m128i], bit: i32, col_num: usize) {
    let buf = &mut buf[..7 * col_num + 1];
    let mut x = [_mm_setzero_si128(); 8];
    for r in 0..8 {
        x[r] = buf[r * col_num];
    }
    let y = fdct4x8_col(x, bit);
    for r in 0..8 {
        buf[r * col_num] = y[r];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct8x8_in_place(buf: &mut [__m128i], bit: i32, col_num: usize) {
    fdct4x8_in_place(buf, bit, col_num);
    fdct4x8_in_place(&mut buf[1..], bit, col_num);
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
fn fadst8x8_in_place(buf: &mut [__m128i], bit: i32, col_num: usize) {
    let buf = &mut buf[..8 * col_num];
    for col in 0..col_num {
        let mut x = [_mm_setzero_si128(); 8];
        for r in 0..8 {
            x[r] = buf[col_num * r + col];
        }
        let y = fadst8x8_col(x, bit);
        for r in 0..8 {
            buf[col_num * r + col] = y[r];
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
fn idtx8x8_in_place(buf: &mut [__m128i], col_num: usize) {
    let buf = &mut buf[..8 * col_num];
    for i in 0..col_num {
        let mut x = [_mm_setzero_si128(); 8];
        for r in 0..8 {
            x[r] = buf[r + 8 * i];
        }
        let y = idtx_double8(x);
        for r in 0..8 {
            buf[r + 8 * i] = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idtx32x8_in_place(buf: &mut [__m128i]) {
    let buf = &mut buf[..58];
    for j in 0..2 {
        let mut x = [_mm_setzero_si128(); 8];
        for r in 0..8 {
            x[r] = buf[j + 8 * r];
        }
        let y = idtx_double8(x);
        for r in 0..8 {
            buf[j + 8 * r] = y[r];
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

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_8x8_body(
    (stride, tx_type, shift0, shift1): (i32, TX_TYPE, i8, i8),
    load_in: impl Fn(isize) -> __m128i,
    store_out: impl Fn(isize, __m128i),
) {
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return;
    }
    let txw_idx: i32 = get_txw_idx(TX_8X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X8 as TX_SIZE);
    let bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut in__: [__m128i; 16] = [_mm_setzero_si128(); 16];
    load_buffer_8x8(
        0,
        &mut in__,
        stride,
        ud_flip,
        lr_flip,
        shift0 as i32,
        &load_in,
    );
    let out = txfm2d_8x8_core(&in__, tx_type as i32, bit_col, bit_row, -(shift1 as i32));
    write_buffer_8x8(&out, 0, &store_out);
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 aligned readable rows of 8 `i16`s at `stride`, and `coeff` points to 64 aligned writable `i32`s.
    let s = av1_fwd_txfm_shift_ls[TX_8X8 as usize];
    av1_fwd_txfm2d_8x8_body((stride, tx_type, *s, *s.add(1)), _rda(input), _wra(coeff));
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
fn load_buffer_16x16(
    in_off: isize,
    out: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> __m128i,
) {
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut top_l: isize = in_off;
    let mut top_r: isize = in_off + 8;
    let mut bot_l: isize = in_off + (8 * stride) as isize;
    let mut bot_r: isize = in_off + (8 * stride) as isize + 8;

    if flipud != 0 {
        core::mem::swap(&mut top_l, &mut bot_l);
        core::mem::swap(&mut top_r, &mut bot_r);
    }

    if fliplr != 0 {
        core::mem::swap(&mut top_l, &mut top_r);
        core::mem::swap(&mut bot_l, &mut bot_r);
    }

    load_buffer_8x8(
        top_l,
        &mut in__[0..16],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_8x8(
        bot_l,
        &mut in__[32..48],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_8x8(
        top_r,
        &mut in__[16..32],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_8x8(
        bot_r,
        &mut in__[48..64],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );

    let conv = convert_8x8_to_16x16_val(&in__);
    out[..64].copy_from_slice(&conv);
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_8x16(
    in_off: isize,
    out: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> __m128i,
) {
    let mut top_l: isize = in_off;
    let mut bot_l: isize = in_off + (8 * stride) as isize;

    if flipud != 0 {
        core::mem::swap(&mut top_l, &mut bot_l);
    }

    load_buffer_8x8(
        top_l,
        &mut out[0..16],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_8x8(
        bot_l,
        &mut out[16..32],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_8x4(
    in_off: isize,
    out: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> i64,
) {
    let mut top_l: isize = in_off;
    let mut top_r: isize = in_off + 4;

    if fliplr != 0 {
        core::mem::swap(&mut top_l, &mut top_r);
    }

    load_buffer_4x4(
        top_l,
        &mut out[0..4],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_4x4(
        top_r,
        &mut out[4..8],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_16x4(
    in_off: isize,
    out: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> i64,
) {
    let mut top_l: isize = in_off;
    let mut top_r: isize = in_off + 8;

    if fliplr != 0 {
        core::mem::swap(&mut top_l, &mut top_r);
    }

    load_buffer_8x4(
        top_l,
        &mut out[0..8],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_8x4(
        top_r,
        &mut out[8..16],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_4x8(
    in_off: isize,
    out: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> i64,
) {
    let mut top_l: isize = in_off;
    let mut bot_l: isize = in_off + (4 * stride) as isize;

    if flipud != 0 {
        core::mem::swap(&mut top_l, &mut bot_l);
    }

    load_buffer_4x4(
        top_l,
        &mut out[0..4],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_4x4(
        bot_l,
        &mut out[4..8],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_4x16(
    in_off: isize,
    out: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    load_in: &impl Fn(isize) -> i64,
) {
    let mut top_l: isize = in_off;
    let mut bot_l: isize = in_off + (8 * stride) as isize;

    if flipud != 0 {
        core::mem::swap(&mut top_l, &mut bot_l);
    }
    load_buffer_4x8(
        top_l,
        &mut out[0..8],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
    load_buffer_4x8(
        bot_l,
        &mut out[8..16],
        stride,
        flipud,
        fliplr,
        shift,
        load_in,
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn load_buffer_32x8n(
    out: &mut [__m128i],
    stride: i32,
    flipud: i32,
    fliplr: i32,
    shift: i32,
    height: i32,
    load_in: &impl Fn(isize) -> i64,
) {
    for col in 0..height {
        let in_off = (col * stride) as isize;
        let o = (col * 8) as usize;
        load_buffer_4x4(
            in_off,
            &mut out[o..o + 4],
            4,
            flipud,
            fliplr,
            shift,
            load_in,
        );
        load_buffer_4x4(
            in_off + 16,
            &mut out[o + 4..o + 8],
            4,
            flipud,
            fliplr,
            shift,
            load_in,
        );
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
fn fdct16x16_slice(in_: &[__m128i], out: &mut [__m128i], bit: i32, col_num: usize) {
    let n = 16 * col_num;
    let (in_, out) = (&in_[..n], &mut out[..n]);
    for col in 0..col_num {
        let mut x = [_mm_setzero_si128(); 16];
        for r in 0..16 {
            x[r] = in_[r * col_num + col];
        }
        let y = fdct16x16_col(x, bit);
        for r in 0..16 {
            out[r * col_num + col] = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct16x16_in_place(buf: &mut [__m128i], bit: i32, col_num: usize) {
    let buf = &mut buf[..16 * col_num];
    for col in 0..col_num {
        let mut x = [_mm_setzero_si128(); 16];
        for r in 0..16 {
            x[r] = buf[r * col_num + col];
        }
        let y = fdct16x16_col(x, bit);
        for r in 0..16 {
            buf[r * col_num + col] = y[r];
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
fn fadst16x16_slice(in_: &[__m128i], out: &mut [__m128i], bit: i32, num_cols: usize) {
    let n = 16 * num_cols;
    let (in_, out) = (&in_[..n], &mut out[..n]);
    for col in 0..num_cols {
        let mut x = [_mm_setzero_si128(); 16];
        for r in 0..16 {
            x[r] = in_[r * num_cols + col];
        }
        let y = fadst16x16_col(x, bit);
        for r in 0..16 {
            out[r * num_cols + col] = y[r];
        }
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fadst16x16_in_place(buf: &mut [__m128i], bit: i32, num_cols: usize) {
    let buf = &mut buf[..16 * num_cols];
    for col in 0..num_cols {
        let mut x = [_mm_setzero_si128(); 16];
        for r in 0..16 {
            x[r] = buf[r * num_cols + col];
        }
        let y = fadst16x16_col(x, bit);
        for r in 0..16 {
            buf[r * num_cols + col] = y[r];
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
fn col_txfm_8x16_rounding(in_: &mut [__m128i; 32], shift: i32) {
    for chunk in in_.chunks_exact_mut(16) {
        col_txfm_8x8_rounding_core(chunk.try_into().unwrap(), shift);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn write_buffer_16x16(in_: &[__m128i; 64], store_out: &impl Fn(isize, __m128i)) {
    let size_8x8: isize = 16 * 4;
    write_buffer_8x8(&in_[0..16], 0, store_out);
    write_buffer_8x8(&in_[16..32], size_8x8, store_out);
    write_buffer_8x8(&in_[32..48], 2 * size_8x8, store_out);
    write_buffer_8x8(&in_[48..64], 3 * size_8x8, store_out);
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
fn idtx16x16_slice(in_: &[__m128i], out: &mut [__m128i], col_num: usize) {
    let n = 16 * col_num;
    for (d, &s) in out[..n].iter_mut().zip(in_[..n].iter()) {
        *d = idtx16x16_scale(s);
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn idtx16x16_in_place(buf: &mut [__m128i], col_num: usize) {
    for v in &mut buf[..(16 * col_num)] {
        *v = idtx16x16_scale(*v);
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

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_16x16_body(
    (stride, tx_type, shift0, shift1): (i32, TX_TYPE, i8, i8),
    load_in: impl Fn(isize) -> __m128i,
    store_out: impl Fn(isize, __m128i),
) {
    if (tx_type as usize) >= TX_TYPES {
        debug_assert!(false);
        return;
    }
    let txw_idx: i32 = get_txw_idx(TX_16X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X16 as TX_SIZE);
    let bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut out: [__m128i; 64] = [_mm_setzero_si128(); 64];
    load_buffer_16x16(
        0,
        &mut in__,
        stride,
        ud_flip,
        lr_flip,
        shift0 as i32,
        &load_in,
    );
    txfm2d_16x16_core(
        &mut in__,
        &mut out,
        tx_type as i32,
        bit_col,
        bit_row,
        -(shift1 as i32),
    );
    write_buffer_16x16(&out, &store_out);
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 aligned readable rows of 16 `i16`s at `stride`, and `coeff` points to 256 aligned writable `i32`s.
    let s = av1_fwd_txfm_shift_ls[TX_16X16 as usize];
    av1_fwd_txfm2d_16x16_body((stride, tx_type, *s, *s.add(1)), _rda(input), _wra(coeff));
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

// 1D transform dispatch tags matching upstream `col_highbd_txfm*_arr` / `row_highbd_txfm*_arr`.
#[derive(Copy, Clone)]
enum Txfm1dKind {
    Dct,
    Adst,
    Idtx,
}

const COL_1D_KIND: [Txfm1dKind; TX_TYPES] = [
    Txfm1dKind::Dct,  // DCT_DCT
    Txfm1dKind::Adst, // ADST_DCT
    Txfm1dKind::Dct,  // DCT_ADST
    Txfm1dKind::Adst, // ADST_ADST
    Txfm1dKind::Adst, // FLIPADST_DCT
    Txfm1dKind::Dct,  // DCT_FLIPADST
    Txfm1dKind::Adst, // FLIPADST_FLIPADST
    Txfm1dKind::Adst, // ADST_FLIPADST
    Txfm1dKind::Adst, // FLIPADST_ADST
    Txfm1dKind::Idtx, // IDTX
    Txfm1dKind::Dct,  // V_DCT
    Txfm1dKind::Idtx, // H_DCT
    Txfm1dKind::Adst, // V_ADST
    Txfm1dKind::Idtx, // H_ADST
    Txfm1dKind::Adst, // V_FLIPADST
    Txfm1dKind::Idtx, // H_FLIPADST
];

const ROW_1D_KIND: [Txfm1dKind; TX_TYPES] = [
    Txfm1dKind::Dct,  // DCT_DCT
    Txfm1dKind::Dct,  // ADST_DCT
    Txfm1dKind::Adst, // DCT_ADST
    Txfm1dKind::Adst, // ADST_ADST
    Txfm1dKind::Dct,  // FLIPADST_DCT
    Txfm1dKind::Adst, // DCT_FLIPADST
    Txfm1dKind::Adst, // FLIPADST_FLIPADST
    Txfm1dKind::Adst, // ADST_FLIPADST
    Txfm1dKind::Adst, // FLIPADST_ADST
    Txfm1dKind::Idtx, // IDTX
    Txfm1dKind::Idtx, // V_DCT
    Txfm1dKind::Dct,  // H_DCT
    Txfm1dKind::Idtx, // V_ADST
    Txfm1dKind::Adst, // H_ADST
    Txfm1dKind::Idtx, // V_FLIPADST
    Txfm1dKind::Adst, // H_FLIPADST
];

#[inline]
#[target_feature(enable = "sse4.1")]
fn run_4x4_in_place(buf: &mut [__m128i], kind: Txfm1dKind, bit: i32) {
    match kind {
        Txfm1dKind::Dct => fdct4x4_in_place(buf, bit),
        Txfm1dKind::Adst => fadst4x4_in_place(buf, bit),
        Txfm1dKind::Idtx => idtx4x4_in_place(buf),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn run_4x4_strided(
    in_: &[__m128i],
    out: &mut [__m128i],
    kind: Txfm1dKind,
    bit: i32,
    num_col: usize,
) {
    match kind {
        Txfm1dKind::Dct => fdct4x4_strided(in_, out, bit, num_col),
        Txfm1dKind::Adst => fadst4x4_strided(in_, out, bit, num_col),
        Txfm1dKind::Idtx => idtx4x4_strided(in_, out, num_col),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn run_4x8_in_place(buf: &mut [__m128i], kind: Txfm1dKind, bit: i32, col_num: usize) {
    match kind {
        Txfm1dKind::Dct => fdct4x8_in_place(buf, bit, col_num),
        Txfm1dKind::Adst => fadst8x8_in_place(buf, bit, col_num),
        Txfm1dKind::Idtx => idtx8x8_in_place(buf, col_num),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn run_8x8_in_place(buf: &mut [__m128i], kind: Txfm1dKind, bit: i32, col_num: usize) {
    match kind {
        Txfm1dKind::Dct => fdct8x8_in_place(buf, bit, col_num),
        Txfm1dKind::Adst => fadst8x8_in_place(buf, bit, col_num),
        Txfm1dKind::Idtx => idtx8x8_in_place(buf, col_num),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn run_16x16_in_place(buf: &mut [__m128i], kind: Txfm1dKind, bit: i32, col_num: usize) {
    match kind {
        Txfm1dKind::Dct => fdct16x16_in_place(buf, bit, col_num),
        Txfm1dKind::Adst => fadst16x16_in_place(buf, bit, col_num),
        Txfm1dKind::Idtx => idtx16x16_in_place(buf, col_num),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn run_16x16_slice(
    in_: &[__m128i],
    out: &mut [__m128i],
    kind: Txfm1dKind,
    bit: i32,
    col_num: usize,
) {
    match kind {
        Txfm1dKind::Dct => fdct16x16_slice(in_, out, bit, col_num),
        Txfm1dKind::Adst => fadst16x16_slice(in_, out, bit, col_num),
        Txfm1dKind::Idtx => idtx16x16_slice(in_, out, col_num),
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_16x8_body(
    (stride, tx_type, shifts): (i32, TX_TYPE, [i8; 3]),
    load_in: impl Fn(isize) -> __m128i,
    store_out: impl Fn(isize, __m128i),
    round_shift_rect: impl Fn(&[__m128i], &mut [__m128i], i32, i32),
) {
    let mut in__: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut out_: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let txw_idx: i32 = get_txw_idx(TX_16X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X8 as TX_SIZE);
    let col_kind = COL_1D_KIND[tx_type as usize];
    let row_kind = ROW_1D_KIND[tx_type as usize];
    let bit: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    for i in 0..2 {
        load_buffer_8x8(
            (i * 8) as isize,
            &mut in__[..16],
            stride,
            ud_flip,
            0,
            shifts[0] as i32,
            &load_in,
        );
        run_8x8_in_place(&mut in__[..16], col_kind, bit, 2);
        col_txfm_8x8_rounding_core((&mut in__[..16]).try_into().unwrap(), -(shifts[1] as i32));
        let tr = transpose_8x8_val((&in__[..16]).try_into().unwrap());
        out_[(i * 16) as usize..(i * 16 + 16) as usize].copy_from_slice(&tr);
    }

    if lr_flip != 0 {
        flip_buf_sse4_1(&mut in__, &out_);
        run_16x16_slice(&in__, &mut out_, row_kind, bit, 2);
    } else {
        run_16x16_in_place(&mut out_, row_kind, bit, 2);
    }

    for i in 0..2 {
        round_shift_rect(
            &out_[(i * 16) as usize..(i * 16 + 16) as usize],
            &mut in__[..16],
            16,
            -(shifts[2] as i32),
        );
        write_buffer_8x8(&in__[..16], (i * 64) as isize, &store_out);
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 aligned readable rows of 16 `i16`s at `stride`, and `coeff` points to 128 aligned writable `i32`s.
    av1_fwd_txfm2d_16x8_body(
        (stride, tx_type, _sh3(TX_16X8)),
        _rda(input),
        _wra(coeff),
        _rs_io(),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_8x16_body(
    (stride, tx_type, shifts): (i32, TX_TYPE, [i8; 3]),
    load_in: impl Fn(isize) -> __m128i,
    store_out: impl Fn(isize, __m128i),
    round_shift_rect: impl Fn(&mut [__m128i], i32, i32),
) {
    let mut in__: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let mut out_: [__m128i; 32] = [_mm_setzero_si128(); 32];
    let txw_idx: i32 = get_txw_idx(TX_8X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X16 as TX_SIZE);
    let col_kind = COL_1D_KIND[tx_type as usize];
    let row_kind = ROW_1D_KIND[tx_type as usize];
    let bit: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    load_buffer_8x16(
        0,
        &mut in__,
        stride,
        ud_flip,
        lr_flip,
        shifts[0] as i32,
        &load_in,
    );
    run_16x16_in_place(&mut in__, col_kind, bit, 2);
    col_txfm_8x16_rounding(&mut in__, -(shifts[1] as i32));
    out_[0..16].copy_from_slice(&transpose_8x8_val((&in__[0..16]).try_into().unwrap()));
    out_[16..32].copy_from_slice(&transpose_8x8_val((&in__[16..32]).try_into().unwrap()));

    for i in 0..2 {
        let mut blk = [_mm_setzero_si128(); 16];
        blk.copy_from_slice(&out_[(i * 16) as usize..(i * 16 + 16) as usize]);
        run_8x8_in_place(&mut blk, row_kind, bit, 2);
        round_shift_rect(&mut blk, 16, -(shifts[2] as i32));
        write_buffer_16x8(&blk, (i * 8) as isize, 16, &store_out);
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 aligned readable rows of 8 `i16`s at `stride`, and `coeff` points to 128 writable `i32`s.
    av1_fwd_txfm2d_8x16_body(
        (stride, tx_type, _sh3(TX_8X16)),
        _rda(input),
        _wru(coeff),
        _rs_inp(),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_4x16_body(
    (stride, tx_type, [shift0, shift1]): (i32, TX_TYPE, [i8; 2]),
    load_in: impl Fn(isize) -> i64,
    store_out: impl Fn(isize, __m128i),
    transpose_buf: impl Fn(&[__m128i; 16], &mut [__m128i; 16], i32, i32),
) {
    let mut in__: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut mid: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let txw_idx: i32 = get_txw_idx(TX_4X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_4X16 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_4X16 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_4X16 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_kind = COL_1D_KIND[tx_type as usize];
    let row_kind = ROW_1D_KIND[tx_type as usize];

    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    load_buffer_4x16(
        0,
        &mut in__,
        stride,
        ud_flip,
        lr_flip,
        shift0 as i32,
        &load_in,
    );
    run_16x16_slice(&in__, &mut mid, col_kind, bitcol, 1);
    col_txfm_8x8_rounding_core(&mut mid, -(shift1 as i32));
    transpose_buf(&mid, &mut in__, txfm_size_col, txfm_size_row);

    for i in 0..4usize {
        let mut tmp: [__m128i; 4] = [_mm_setzero_si128(); 4];
        run_4x4_strided(
            &in__[i..],
            &mut tmp,
            row_kind,
            bitrow,
            (txfm_size_row >> 2) as usize,
        );
        store_output_w4(
            (i * 4) as isize,
            &tmp,
            txfm_size_row,
            txfm_size_col,
            &store_out,
        );
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 readable rows of 4 `i16`s at `stride`, and `coeff` points to 64 aligned writable `i32`s.
    av1_fwd_txfm2d_4x16_body(
        (stride, tx_type, _sh2(TX_4X16)),
        _rdu(input),
        _wra(coeff),
        _t8n(),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_16x4_body(
    (stride, tx_type, [shift0, shift1]): (i32, TX_TYPE, [i8; 2]),
    load_in: impl Fn(isize) -> i64,
    store_out: impl Fn(isize, __m128i),
) {
    let mut in__: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let mut out: [__m128i; 16] = [_mm_setzero_si128(); 16];
    let txw_idx: i32 = get_txw_idx(TX_16X4 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X4 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_16X4 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_16X4 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_kind = COL_1D_KIND[tx_type as usize];
    let row_kind = ROW_1D_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    load_buffer_16x4(
        0,
        &mut in__,
        stride,
        ud_flip,
        lr_flip,
        shift0 as i32,
        &load_in,
    );
    for i in 0..(txfm_size_col >> 2) as usize {
        let base = i * txfm_size_row as usize;
        run_4x4_in_place(&mut in__[base..base + 4], col_kind, bitcol);
        let tr =
            transpose_32bit_4x4_val([in__[base], in__[base + 1], in__[base + 2], in__[base + 3]]);
        in__[base..base + 4].copy_from_slice(&tr);
    }
    col_txfm_8x8_rounding_core(&mut in__, -(shift1 as i32));
    run_16x16_slice(&in__, &mut out, row_kind, bitrow, 1);
    write_buffer_8x8(&out, 0, &store_out);
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x4_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 16 `i16`s at `stride`, and `coeff` points to 64 aligned writable `i32`s.
    av1_fwd_txfm2d_16x4_body((stride, tx_type, _sh2(TX_16X4)), _rdu(input), _wra(coeff));
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_16x32_body(
    (stride, tx_type, shifts): (i32, TX_TYPE, [i8; 3]),
    load_in: impl Fn(isize) -> __m128i,
    run_col32: impl Fn(&mut [__m128i; 128], usize, i32, i32),
    transpose_to_out: impl Fn(&[__m128i; 128], i32, i32),
    load_out_128: impl Fn(&mut [__m128i; 128]),
    round_shift_to_out: impl Fn(&[__m128i], usize, i32, i32),
) {
    let mut in__: [__m128i; 128] = [_mm_setzero_si128(); 128];
    let mut tmp: [__m128i; 128] = [_mm_setzero_si128(); 128];
    let txw_idx: i32 = get_txw_idx(TX_16X32 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X32 as TX_SIZE);
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;

    load_buffer_16x16(
        0,
        &mut in__[0..64],
        stride,
        0,
        0,
        shifts[0] as i32,
        &load_in,
    );
    load_buffer_16x16(
        (16 * stride) as isize,
        &mut in__[64..128],
        stride,
        0,
        0,
        shifts[0] as i32,
        &load_in,
    );

    for i in 0..4usize {
        run_col32(&mut in__, i, bitcol, 4);
    }
    col_txfm_16x16_rounding_core((&mut in__[0..64]).try_into().unwrap(), -(shifts[1] as i32));
    col_txfm_16x16_rounding_core(
        (&mut in__[64..128]).try_into().unwrap(),
        -(shifts[1] as i32),
    );
    transpose_to_out(&in__, 16, 32);
    load_out_128(&mut tmp);

    match tx_type as i32 {
        DCT_DCT => fdct16x16_slice(&tmp, &mut in__, bitrow, 8),
        IDTX => idtx16x16_slice(&tmp, &mut in__, 8),
        _ => unreachable!(),
    }
    round_shift_to_out(&in__, 0, 128, -(shifts[2] as i32));
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x32_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 32 aligned readable rows of 16 `i16`s at `stride`, and `coeff` points to 512 aligned writable `i32`s.
    av1_fwd_txfm2d_16x32_body(
        (stride, tx_type, _sh3(TX_16X32)),
        _rda(input),
        _tx32_inp(tx_type),
        _t8n_out(coeff),
        _cp_from(coeff),
        _rs_out(coeff),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_32x64_body(
    (stride, shifts): (i32, [i8; 3]),
    load_in: impl Fn(isize) -> i64,
    run_fdct64: impl Fn(&mut [__m128i; 512], usize, i8, i32),
    transpose_to_out: impl Fn(&[__m128i; 512], i32, i32),
    run_fdct32_from_out: impl Fn(&mut [__m128i; 512], usize, i32, i32),
    round_shift_slice: impl Fn(&[__m128i], usize, i32, i32),
) {
    let mut in__: [__m128i; 512] = [_mm_setzero_si128(); 512];
    let txw_idx: i32 = get_txw_idx(TX_32X64 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_32X64 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_32X64 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_32X64 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let num_row: i32 = txfm_size_row >> 2;
    let num_col: i32 = txfm_size_col >> 2;

    load_buffer_32x8n(
        &mut in__,
        stride,
        0,
        0,
        shifts[0] as i32,
        txfm_size_row,
        &load_in,
    );
    for i in 0..num_col as usize {
        run_fdct64(&mut in__, i, bitcol as i8, num_col);
    }
    for i in 0..num_col as usize {
        let off = i * txfm_size_row as usize;
        col_txfm_16x16_rounding_core(
            (&mut in__[off..off + 64]).try_into().unwrap(),
            -(shifts[1] as i32),
        );
    }
    transpose_to_out(&in__, txfm_size_col, txfm_size_row);

    for i in 0..num_row as usize {
        run_fdct32_from_out(&mut in__, i, bitrow, num_row);
    }
    for i in 0..txfm_size_col as usize {
        round_shift_slice(&in__[i * 16..i * 16 + 8], i * 8, 8, -(shifts[2] as i32));
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x64_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    _tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 64 readable rows of 32 `i16`s at `stride`, and `coeff` points to 1024 aligned writable `i32`s.
    av1_fwd_txfm2d_32x64_body(
        (stride, _sh3(TX_32X64)),
        _rdu(input),
        _fdct64_inp(),
        _t8n_out(coeff),
        _tx32_from(coeff, DCT_DCT as u8),
        _rs_out(coeff),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_64x32_body(
    (stride, shifts): (i32, [i8; 3]),
    load_in: impl Fn(isize) -> i64,
    run_fdct32: impl Fn(&mut [__m128i; 512], usize, i32, i32),
    transpose_to_out: impl Fn(&[__m128i; 512], i32, i32),
    run_fdct64_from_out: impl Fn(&mut [__m128i; 512], usize, i8, i32),
    round_shift_to_out: impl Fn(&[__m128i], usize, i32, i32),
) {
    let mut in__: [__m128i; 512] = [_mm_setzero_si128(); 512];
    let txw_idx: i32 = get_txw_idx(TX_64X32 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_64X32 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_64X32 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_64X32 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let num_row: i32 = txfm_size_row >> 2;
    let num_col: i32 = txfm_size_col >> 2;

    for i in 0..32i32 {
        let row_in = (i * stride) as isize;
        let row_out = (i * 16) as usize;
        load_buffer_4x4(
            row_in,
            &mut in__[row_out..row_out + 4],
            4,
            0,
            0,
            shifts[0] as i32,
            &load_in,
        );
        load_buffer_4x4(
            row_in + 16,
            &mut in__[row_out + 4..row_out + 8],
            4,
            0,
            0,
            shifts[0] as i32,
            &load_in,
        );
        load_buffer_4x4(
            row_in + 32,
            &mut in__[row_out + 8..row_out + 12],
            4,
            0,
            0,
            shifts[0] as i32,
            &load_in,
        );
        load_buffer_4x4(
            row_in + 48,
            &mut in__[row_out + 12..row_out + 16],
            4,
            0,
            0,
            shifts[0] as i32,
            &load_in,
        );
    }

    for i in 0..num_col as usize {
        run_fdct32(&mut in__, i, bitcol, num_col);
    }
    for i in 0..num_row as usize {
        let off = i * txfm_size_col as usize;
        col_txfm_16x16_rounding_core(
            (&mut in__[off..off + 64]).try_into().unwrap(),
            -(shifts[1] as i32),
        );
    }
    transpose_to_out(&in__, txfm_size_col, txfm_size_row);

    for i in 0..num_row as usize {
        run_fdct64_from_out(&mut in__, i, bitrow as i8, num_row);
    }
    round_shift_to_out(&in__, 0, 512, -(shifts[2] as i32));
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x32_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    _tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 32 readable rows of 64 `i16`s at `stride`, and `coeff` points to 2048 aligned writable `i32`s.
    av1_fwd_txfm2d_64x32_body(
        (stride, _sh3(TX_64X32)),
        _rdu(input),
        _tx32_inp(DCT_DCT as u8),
        _t8n_out(coeff),
        _fdct64_from(coeff),
        _rs_out(coeff),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_32x16_body(
    (stride, tx_type, shifts): (i32, TX_TYPE, [i8; 3]),
    load_in: impl Fn(isize) -> i64,
    transpose_to_out: impl Fn(&[__m128i; 128], i32, i32),
    run_row32_from_out: impl Fn(&mut [__m128i; 128], usize, i32, i32),
    round_shift_to_out: impl Fn(&[__m128i], usize, i32, i32),
) {
    let mut in__: [__m128i; 128] = [_mm_setzero_si128(); 128];
    let txw_idx: i32 = get_txw_idx(TX_32X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_32X16 as TX_SIZE);
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;

    load_buffer_32x8n(&mut in__, stride, 0, 0, shifts[0] as i32, 16, &load_in);
    match tx_type as i32 {
        DCT_DCT => fdct16x16_in_place(&mut in__, bitcol, 8),
        IDTX => idtx16x16_in_place(&mut in__, 8),
        _ => unreachable!(),
    }
    col_txfm_16x16_rounding_core((&mut in__[0..64]).try_into().unwrap(), -(shifts[1] as i32));
    col_txfm_16x16_rounding_core(
        (&mut in__[64..128]).try_into().unwrap(),
        -(shifts[1] as i32),
    );
    transpose_to_out(&in__, 32, 16);

    for i in 0..4usize {
        run_row32_from_out(&mut in__, i, bitrow, 4);
    }
    round_shift_to_out(&in__, 0, 128, -(shifts[2] as i32));
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 readable rows of 32 `i16`s at `stride`, and `coeff` points to 512 aligned writable `i32`s.
    av1_fwd_txfm2d_32x16_body(
        (stride, tx_type, _sh3(TX_32X16)),
        _rdu(input),
        _t8n_out(coeff),
        _tx32_from(coeff, tx_type),
        _rs_out(coeff),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_8x32_body(
    (stride, tx_type, [shift0, shift1]): (i32, TX_TYPE, [i8; 2]),
    load_in: impl Fn(isize) -> __m128i,
    run_col32: impl Fn(&mut [__m128i; 64], usize, i32, i32),
    transpose_buf: impl Fn(&[__m128i; 64], &mut [__m128i; 64], i32, i32),
    store_out: impl Fn(isize, __m128i),
) {
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let mut out: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let txw_idx: i32 = get_txw_idx(TX_8X32 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X32 as TX_SIZE);
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let txfm_size_col: i32 = tx_size_wide[TX_8X32 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_8X32 as usize];
    let num_col: i32 = txfm_size_col >> 2;

    load_buffer_8x16(0, &mut in__[0..32], stride, 0, 0, shift0 as i32, &load_in);
    load_buffer_8x16(
        ((txfm_size_row >> 1) * stride) as isize,
        &mut in__[txfm_size_row as usize..txfm_size_row as usize + 32],
        stride,
        0,
        0,
        shift0 as i32,
        &load_in,
    );

    for i in 0..num_col as usize {
        run_col32(&mut in__, i, bitcol, num_col);
    }
    col_txfm_16x16_rounding_core(&mut in__, -(shift1 as i32));
    transpose_buf(&in__, &mut out, txfm_size_col, txfm_size_row);

    for i in (0..txfm_size_col as usize).step_by(2) {
        match tx_type as i32 {
            DCT_DCT => fdct8x8_in_place(&mut out[i..], bitrow, txfm_size_col as usize),
            IDTX => idtx32x8_in_place(&mut out[i..]),
            _ => unreachable!(),
        }
    }
    for i in 0..64 {
        store_out((i * 4) as isize, out[i]);
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x32_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 32 aligned readable rows of 8 `i16`s at `stride`, and `coeff` points to 256 aligned writable `i32`s.
    av1_fwd_txfm2d_8x32_body(
        (stride, tx_type, _sh2(TX_8X32)),
        _rda(input),
        _tx32_inp(tx_type),
        _t8n(),
        _wra(coeff),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_32x8_body(
    (stride, tx_type, [shift0, shift1]): (i32, TX_TYPE, [i8; 2]),
    load_in: impl Fn(isize) -> i64,
    transpose_to_out: impl Fn(&[__m128i; 64], i32, i32),
    run_row32_on_out: impl Fn(usize, i32, i32),
) {
    let mut in__: [__m128i; 64] = [_mm_setzero_si128(); 64];
    let txw_idx: i32 = get_txw_idx(TX_32X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_32X8 as TX_SIZE);
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let txfm_size_col: i32 = tx_size_wide[TX_32X8 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_32X8 as usize];
    let num_col: i32 = txfm_size_row >> 2;

    load_buffer_32x8n(&mut in__, stride, 0, 0, shift0 as i32, 8, &load_in);
    for i in (0..txfm_size_row as usize).step_by(2) {
        match tx_type as i32 {
            DCT_DCT => fdct8x8_in_place(&mut in__[i..], bitcol, txfm_size_row as usize),
            IDTX => idtx32x8_in_place(&mut in__[i..]),
            _ => unreachable!(),
        }
    }
    col_txfm_16x16_rounding_core(&mut in__, -(shift1 as i32));
    transpose_to_out(&in__, txfm_size_col, txfm_size_row);

    for i in 0..num_col as usize {
        run_row32_on_out(i, bitrow, num_col);
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_32x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 readable rows of 32 `i16`s at `stride`, and `coeff` points to 256 aligned writable `i32`s.
    av1_fwd_txfm2d_32x8_body(
        (stride, tx_type, _sh2(TX_32X8)),
        _rdu(input),
        _t8n_out(coeff),
        _tx32_on(coeff, tx_type),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_4x8_body(
    (stride, tx_type, shifts): (i32, TX_TYPE, [i8; 3]),
    load_in: impl Fn(isize) -> i64,
    store_out: impl Fn(isize, __m128i),
    round_shift_rect: impl Fn(&mut [__m128i], i32, i32),
) {
    let mut in__: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let txw_idx: i32 = get_txw_idx(TX_4X8 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_4X8 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_4X8 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_4X8 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_kind = COL_1D_KIND[tx_type as usize];
    let row_kind = ROW_1D_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    load_buffer_4x8(
        0,
        &mut in__,
        stride,
        ud_flip,
        lr_flip,
        shifts[0] as i32,
        &load_in,
    );
    run_4x8_in_place(&mut in__, col_kind, bitcol, 1);
    col_txfm_4x8_rounding(&mut in__, -(shifts[1] as i32));

    for i in 0..2usize {
        let base = i * 4;
        let tr =
            transpose_32bit_4x4_val([in__[base], in__[base + 1], in__[base + 2], in__[base + 3]]);
        in__[base..base + 4].copy_from_slice(&tr);
        run_4x4_in_place(&mut in__[base..base + 4], row_kind, bitrow);
        round_shift_rect(
            &mut in__[base..base + 4],
            txfm_size_col,
            -(shifts[2] as i32),
        );
        store_output_w4(
            (i * 4) as isize,
            &in__[base..base + 4],
            txfm_size_row,
            4,
            &store_out,
        );
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_4x8_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 8 readable rows of 4 `i16`s at `stride`, and `coeff` points to 32 aligned writable `i32`s.
    av1_fwd_txfm2d_4x8_body(
        (stride, tx_type, _sh3(TX_4X8)),
        _rdu(input),
        _wra(coeff),
        _rs_inp(),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_8x4_body(
    (stride, tx_type, shifts): (i32, TX_TYPE, [i8; 3]),
    load_in: impl Fn(isize) -> i64,
    store_out: impl Fn(isize, __m128i),
    round_shift_rect: impl Fn(&mut [__m128i], i32, i32),
) {
    let mut in__: [__m128i; 8] = [_mm_setzero_si128(); 8];
    let txw_idx: i32 = get_txw_idx(TX_8X4 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_8X4 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_8X4 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_8X4 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_kind = COL_1D_KIND[tx_type as usize];
    let row_kind = ROW_1D_KIND[tx_type as usize];
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    load_buffer_8x4(
        0,
        &mut in__,
        stride,
        ud_flip,
        lr_flip,
        shifts[0] as i32,
        &load_in,
    );
    for i in 0..2usize {
        let base = i * txfm_size_row as usize;
        run_4x4_in_place(&mut in__[base..base + 4], col_kind, bitcol);
        let tr =
            transpose_32bit_4x4_val([in__[base], in__[base + 1], in__[base + 2], in__[base + 3]]);
        in__[base..base + 4].copy_from_slice(&tr);
    }
    col_txfm_4x8_rounding(&mut in__, -(shifts[1] as i32));
    run_4x8_in_place(&mut in__, row_kind, bitrow, 1);
    round_shift_rect(&mut in__, txfm_size_col, -(shifts[2] as i32));
    for i in 0..8 {
        store_out((i * 4) as isize, in__[i]);
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_8x4_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 4 readable rows of 8 `i16`s at `stride`, and `coeff` points to 32 aligned writable `i32`s.
    av1_fwd_txfm2d_8x4_body(
        (stride, tx_type, _sh3(TX_8X4)),
        _rdu(input),
        _wra(coeff),
        _rs_inp(),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_16x64_body(
    (stride, tx_type, [shift0, shift1]): (i32, TX_TYPE, [i8; 2]),
    load_in: impl Fn(isize) -> i64,
    run_fdct64: impl Fn(&mut [__m128i; 256], &mut [__m128i; 256], usize, i8, i32),
    transpose_buf: impl Fn(&[__m128i; 256], &mut [__m128i; 256], i32, i32),
    store_out: impl Fn(&[__m128i; 256]),
) {
    let mut in__: [__m128i; 256] = [_mm_setzero_si128(); 256];
    let mut mid: [__m128i; 256] = [_mm_setzero_si128(); 256];
    let txw_idx: i32 = get_txw_idx(TX_16X64 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_16X64 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_16X64 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_16X64 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);
    let num_col: i32 = txfm_size_col >> 2;
    let mut i: i32 = 0;
    while i < txfm_size_row {
        for k in 0..4 {
            let r = i + k;
            let o = (r * num_col) as usize;
            load_buffer_4x4(
                (r * stride) as isize,
                &mut in__[o..o + 4],
                num_col,
                ud_flip,
                lr_flip,
                shift0 as i32,
                &load_in,
            );
        }
        i += num_col;
    }

    for i in 0..num_col as usize {
        run_fdct64(&mut in__, &mut mid, i, bitcol as i8, num_col);
    }
    for base in (0..256).step_by(64) {
        col_txfm_16x16_rounding_core(
            (&mut mid[base..base + 64]).try_into().unwrap(),
            -(shift1 as i32),
        );
    }
    transpose_buf(&mid, &mut in__, txfm_size_col, 32);
    fdct16x16_slice(&in__, &mut mid, bitrow, 8);
    store_out(&mid);
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_16x64_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 64 readable rows of 16 `i16`s at `stride`, and `coeff` points to 1024 aligned writable `i32`s.
    av1_fwd_txfm2d_16x64_body(
        (stride, tx_type, _sh2(TX_16X64)),
        _rdu(input),
        _fdct64_io(),
        _t8n(),
        _cp_to(coeff),
    );
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwd_txfm2d_64x16_body(
    (stride, tx_type, [shift0, shift1]): (i32, TX_TYPE, [i8; 2]),
    load_in: impl Fn(isize) -> i64,
    transpose_buf: impl Fn(&[__m128i; 256], &mut [__m128i; 256], i32, i32),
    run_fdct64_to_out: impl Fn(&mut [__m128i; 256], usize, i8),
    zero_tail: impl Fn(isize, u8, usize),
) {
    let mut in__: [__m128i; 256] = [_mm_setzero_si128(); 256];
    let mut mid: [__m128i; 256] = [_mm_setzero_si128(); 256];
    let txw_idx: i32 = get_txw_idx(TX_64X16 as TX_SIZE);
    let txh_idx: i32 = get_txh_idx(TX_64X16 as TX_SIZE);
    let txfm_size_col: i32 = tx_size_wide[TX_64X16 as usize];
    let txfm_size_row: i32 = tx_size_high[TX_64X16 as usize];
    let bitcol: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let bitrow: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let (ud_flip, lr_flip) = flip_cfg(tx_type);

    for i in 0..txfm_size_row {
        let row_in = (i * stride) as isize;
        let row_out = (i * txfm_size_row) as usize;
        load_buffer_4x4(
            row_in,
            &mut in__[row_out..row_out + 4],
            4,
            ud_flip,
            lr_flip,
            shift0 as i32,
            &load_in,
        );
        load_buffer_4x4(
            row_in + 16,
            &mut in__[row_out + 4..row_out + 8],
            4,
            ud_flip,
            lr_flip,
            shift0 as i32,
            &load_in,
        );
        load_buffer_4x4(
            row_in + 32,
            &mut in__[row_out + 8..row_out + 12],
            4,
            ud_flip,
            lr_flip,
            shift0 as i32,
            &load_in,
        );
        load_buffer_4x4(
            row_in + 48,
            &mut in__[row_out + 12..row_out + 16],
            4,
            ud_flip,
            lr_flip,
            shift0 as i32,
            &load_in,
        );
    }

    fdct16x16_slice(&in__, &mut mid, bitcol, txfm_size_row as usize);
    for base in (0..256).step_by(64) {
        col_txfm_16x16_rounding_core(
            (&mut mid[base..base + 64]).try_into().unwrap(),
            -(shift1 as i32),
        );
    }
    transpose_buf(&mid, &mut in__, txfm_size_col, txfm_size_row);
    for i in 0..4usize {
        run_fdct64_to_out(&mut in__, i, bitrow as i8);
    }
    zero_tail(
        (txfm_size_row * 32) as isize,
        0,
        (txfm_size_row * 32) as usize * core::mem::size_of::<i32>(),
    );
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwd_txfm2d_64x16_sse4_1(
    input: *const i16,
    coeff: *mut i32,
    stride: i32,
    tx_type: TX_TYPE,
    _bd: i32,
) {
    // SAFETY: Caller guarantees SSE4.1 is available, `input` has 16 readable rows of 64 `i16`s at `stride`, and `coeff` points to 1024 aligned writable `i32`s.
    av1_fwd_txfm2d_64x16_body(
        (stride, tx_type, _sh2(TX_64X16)),
        _rdu(input),
        _t8n(),
        _fdct64_to(coeff),
        _wbytes(coeff),
    );
}

// ---------------------------------------------------------------------------
// av1_fwht4x4_sse4_1, transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).

// From aom_dsp/txfm_common.h.
const UNIT_QUANT_SHIFT: i32 = 2;

#[inline]
#[target_feature(enable = "sse4.1")]
fn av1_fwht4x4_sse4_1_body<
    _F0: Fn(isize) -> __m128i,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize) -> i64,
    _F3: Fn(isize, __m128i),
>(
    (_op2, _op4, _op0): (_F0, _F1, _F2),
    (_op1, stride): (_F3, i32),
    _op3: impl Fn(isize, isize),
) {
    let mut in_: [__m128i; 4] = [_mm_setzero_si128(); 4];
    in_[0] = _mm_cvtsi64_si128(_op0(((0 * stride) as isize) * 2_isize));
    in_[1] = _mm_cvtsi64_si128(_op0(((1 * stride) as isize) * 2_isize));
    in_[2] = _mm_cvtsi64_si128(_op0(((2 * stride) as isize) * 2_isize));
    in_[3] = _mm_cvtsi64_si128(_op0(((3 * stride) as isize) * 2_isize));
    // Convert to int32_t.
    _op1(0_isize, _mm_cvtepi16_epi32(in_[0]));
    _op1(1_isize, _mm_cvtepi16_epi32(in_[1]));
    _op1(2_isize, _mm_cvtepi16_epi32(in_[2]));
    _op1(3_isize, _mm_cvtepi16_epi32(in_[3]));
    for i in 0..2 {
        let mut a1: __m128i = _op2(0_isize);
        let mut b1: __m128i = _op2(1_isize);
        let mut c1: __m128i = _op2(2_isize);
        let mut d1: __m128i = _op2(3_isize);
        let mut e1: __m128i;
        a1 = _mm_add_epi32(a1, b1); // a1 += b1
        d1 = _mm_sub_epi32(d1, c1); // d1 = d1 - c1
        e1 = _mm_sub_epi32(a1, d1); // e1 = (a1 - d1) >> 1
        e1 = _mm_srai_epi32::<{ 1 }>(e1);
        b1 = _mm_sub_epi32(e1, b1); // b1 = e1 - b1
        c1 = _mm_sub_epi32(e1, c1); // c1 = e1 - c1
        a1 = _mm_sub_epi32(a1, c1); // a1 -= c1
        d1 = _mm_add_epi32(d1, b1); // d1 += b1
        _op1(0_isize, a1);
        _op1(1_isize, c1);
        _op1(2_isize, d1);
        _op1(3_isize, b1);
        if i == 0 {
            _op3(0_isize, 0_isize);
        }
    }
    _op1(
        0_isize,
        _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(_op2(0_isize)),
    );
    _op1(
        1_isize,
        _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(_op2(1_isize)),
    );
    _op1(
        2_isize,
        _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(_op2(2_isize)),
    );
    _op1(
        3_isize,
        _mm_slli_epi32::<{ UNIT_QUANT_SHIFT }>(_op2(3_isize)),
    );
    _op4(0_isize, _op2(0_isize));
    _op4(4_isize * 4_isize, _op2(1_isize));
    _op4(8_isize * 4_isize, _op2(2_isize));
    _op4(12_isize * 4_isize, _op2(3_isize));
}

#[target_feature(enable = "sse4.1")]
pub unsafe extern "C-unwind" fn av1_fwht4x4_sse4_1(
    input: *const i16,
    output: *mut i32,
    stride: i32,
) {
    // SAFETY: Caller guarantees x86-64 `sse4.1` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_fwht4x4_sse4_1`.
    let mut op = [_mm_setzero_si128(); 4];
    let _p_op = op.as_mut_ptr();
    av1_fwht4x4_sse4_1_body(
        (_rd(_p_op.cast_const()), _wru_b(output), _rdu_b(input)),
        (_wr(_p_op), stride),
        |o0, o1| unsafe { transpose_32bit_4x4(_p_op.offset(o0) as *const _, _p_op.offset(o1)) },
    );
}

// col tranform
