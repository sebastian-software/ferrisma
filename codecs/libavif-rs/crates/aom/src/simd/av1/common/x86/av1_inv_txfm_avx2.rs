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

// Translated from upstream/aom/av1/common/x86/av1_inv_txfm_avx2.h and
// av1_inv_txfm_avx2.c (ADR 0056, ADR 0058). Upstream compiles the .c file
// with -mavx2. The header macro btf_16_w16_0_avx2 was written by hand with the
// same expansion; the header's inline functions and the .c file were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of
// intrinsic and helper calls, and the same identifiers, constants, and
// operators in order, as ADR 0058 describes for the high-bitdepth transforms.
//
// Translation notes:
// - Every function carries `avx2`. The RTCD specialization
//   av1_inv_txfm_add_avx2 is exported under its upstream name;
//   av1_lowbd_inv_txfm2d_add_avx2, which the original test instantiates, is a
//   public function with the C ABI.
// - The sizes and types that upstream hands to the SSSE3 kernels
//   (av1_lowbd_inv_txfm2d_add_ssse3 and its identity variants, the 8-point
//   1D transforms) call their translations in av1_inv_txfm_ssse3.rs.
// - Array parameters stay raw pointers; local arrays are Rust arrays and
//   start zeroed. C integer conversions are explicit (`as`); `switch` becomes
//   `match`; `assert` becomes `debug_assert!`; calling a NULL transform entry
//   panics through `Option::unwrap`.
// - Immediate operands become const generics. Shift counts that are run-time
//   `int` values use the count-register intrinsics, which is what GCC and
//   Clang emit for a non-constant count.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use core::arch::x86_64::*;

use crate::aom_dsp::aom_dsp_common::AOMMIN;
use crate::av1::common::av1_inv_txfm2d::av1_inv_txfm_shift_ls;
use crate::av1::common::av1_txfm::{
    cospi_arr, cospi_slice, get_flip_cfg, get_rect_tx_log_ratio, get_txh_idx, get_txw_idx,
    sinpi_arr, sinpi_slice,
};
use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::common::idct::av1_inv_txfm_add_c;
use crate::simd::aom_dsp__x86__transpose_sse2::{
    transpose_16bit_4x4, transpose_16bit_4x8, transpose_16bit_8x4, transpose_16bit_8x8,
};
use crate::simd::aom_dsp__x86__txfm_common_avx2::{
    btf_16_adds_subs_avx2, btf_16_adds_subs_out_avx2, btf_16_w16_avx2, btf_32_add_sub_avx2,
    btf_32_add_sub_out_avx2, flip_buf_avx2, load_32bit_to_16bit_w16_avx2,
    load_buffer_32bit_to_16bit_w16_avx2, pair_set_w16_epi16, round_shift_16bit_w16_avx2,
    transpose_16bit_16x16_avx2, transpose_16bit_16x8_avx2,
};
use crate::simd::aom_dsp__x86__txfm_common_sse2::pair_set_epi16;
use crate::simd::av1__common__inv_txfm_tables::{
    hitx_1d_tab, lowbd_txfm_all_1d_zeros_idx, vitx_1d_tab,
};
use crate::simd::av1__common__x86__av1_inv_txfm_ssse3::*;
use crate::simd::av1__common__x86__av1_txfm_sse2::{
    btf_16_4p_sse2, btf_16_sse2, flip_buf_sse2, load_32bit_to_16bit, load_buffer_32bit_to_16bit,
    round_shift_16bit,
};
use crate::types::TxfmParam;

// half input is zero
macro_rules! btf_16_w16_0_avx2 {
    ($w0:expr, $w1:expr, $in:expr, $out0:expr, $out1:expr) => {{
        let _w0: __m256i = _mm256_set1_epi16(($w0 * 8) as i16);
        let _w1: __m256i = _mm256_set1_epi16(($w1 * 8) as i16);
        let _in: __m256i = $in;
        $out0 = _mm256_mulhrs_epi16(_in, _w0);
        $out1 = _mm256_mulhrs_epi16(_in, _w1);
    }};
}

pub type transform_1d_avx2 = Option<unsafe fn(*const __m256i, *mut __m256i)>;

#[inline]
#[target_feature(enable = "avx2")]
pub(crate) fn btf_16_w16_avx2_val(
    w0: __m256i,
    w1: __m256i,
    in0: __m256i,
    in1: __m256i,
    _r: __m256i,
    cos_bit: i32,
) -> (__m256i, __m256i) {
    let t0 = _mm256_unpacklo_epi16(in0, in1);
    let t1 = _mm256_unpackhi_epi16(in0, in1);
    let u0 = _mm256_madd_epi16(t0, w0);
    let u1 = _mm256_madd_epi16(t1, w0);
    let v0 = _mm256_madd_epi16(t0, w1);
    let v1 = _mm256_madd_epi16(t1, w1);
    let a0 = _mm256_add_epi32(u0, _r);
    let a1 = _mm256_add_epi32(u1, _r);
    let b0 = _mm256_add_epi32(v0, _r);
    let b1 = _mm256_add_epi32(v1, _r);
    let c0 = _mm256_sra_epi32(a0, _mm_cvtsi32_si128(cos_bit));
    let c1 = _mm256_sra_epi32(a1, _mm_cvtsi32_si128(cos_bit));
    let d0 = _mm256_sra_epi32(b0, _mm_cvtsi32_si128(cos_bit));
    let d1 = _mm256_sra_epi32(b1, _mm_cvtsi32_si128(cos_bit));
    (_mm256_packs_epi32(c0, c1), _mm256_packs_epi32(d0, d1))
}

#[inline]
#[target_feature(enable = "avx2")]
pub(crate) fn btf_16_adds_subs_avx2_val(in0: __m256i, in1: __m256i) -> (__m256i, __m256i) {
    (_mm256_adds_epi16(in0, in1), _mm256_subs_epi16(in0, in1))
}

#[inline]
#[target_feature(enable = "avx2")]
pub(crate) fn btf_32_add_sub_avx2_val(in0: __m256i, in1: __m256i) -> (__m256i, __m256i) {
    (_mm256_add_epi32(in0, in1), _mm256_sub_epi32(in0, in1))
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_avx2_body(
    size: i32,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let scale: __m256i = _mm256_set1_epi16((NewInvSqrt2 * 8) as i16);
    for i in 0..size {
        _op1(i as isize, _mm256_mulhrs_epi16(_op0(i as isize), scale));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn round_shift_avx2(input: *const __m256i, output: *mut __m256i, size: i32) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `round_shift_avx2`.
    round_shift_avx2_body(size, _rd(input), _wr(output));
}

#[inline]
#[target_feature(enable = "avx2")]
fn write_recon_w16_avx2_body(
    res: __m256i,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    let mut pred: __m128i = _op0(0_isize);
    let mut u: __m256i = _mm256_adds_epi16(_mm256_cvtepu8_epi16(pred), res);
    let mut y: __m128i =
        _mm256_castsi256_si128(_mm256_permute4x64_epi64::<168>(_mm256_packus_epi16(u, u)));
    _op1(0_isize, y);
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn write_recon_w16_avx2(res: __m256i, output: *mut u8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`output`) are valid for the region and alignment accessed by `write_recon_w16_avx2`.
    write_recon_w16_avx2_body(res, _rdu(output.cast_const()), _wru(output));
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_write_buffer_16xn_avx2_body(
    (stride, flipud, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut j: i32 = if flipud != 0 { height - 1 } else { 0 };
    let step: i32 = if flipud != 0 { -1 } else { 1 };
    {
        let mut i: i32 = 0;
        while i < height {
            write_recon_w16_avx2_body(
                _op0(j as isize),
                |o| _op1(((i * stride) as isize) + o),
                |o, v| _op2(((i * stride) as isize) + o, v),
            );
            i += 1;
            j += step;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn lowbd_write_buffer_16xn_avx2(
    in_: *mut __m256i,
    output: *mut u8,
    stride: i32,
    flipud: i32,
    height: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`in_`, `output`) are valid for the region and alignment accessed by `lowbd_write_buffer_16xn_avx2`.
    lowbd_write_buffer_16xn_avx2_body(
        (stride, flipud, height),
        _rd(in_.cast_const()),
        _rdu(output.cast_const()),
        _wru(output),
    );
}

// ---------------------------------------------------------------------------
// av1/common/x86/av1_inv_txfm_avx2.c

#[inline]
#[target_feature(enable = "avx2")]
fn idct16_stage5_avx2_core(x1: &mut [__m256i; 16], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    (x1[0], x1[3]) = btf_16_adds_subs_avx2_val(x1[0], x1[3]);
    (x1[1], x1[2]) = btf_16_adds_subs_avx2_val(x1[1], x1[2]);
    (x1[5], x1[6]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[5],
        x1[6],
        _r,
        cos_bit as i32,
    );
    (x1[8], x1[11]) = btf_16_adds_subs_avx2_val(x1[8], x1[11]);
    (x1[9], x1[10]) = btf_16_adds_subs_avx2_val(x1[9], x1[10]);
    (x1[15], x1[12]) = btf_16_adds_subs_avx2_val(x1[15], x1[12]);
    (x1[14], x1[13]) = btf_16_adds_subs_avx2_val(x1[14], x1[13]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct16_stage6_avx2_core(x: &mut [__m256i; 14], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    (x[0], x[7]) = btf_16_adds_subs_avx2_val(x[0], x[7]);
    (x[1], x[6]) = btf_16_adds_subs_avx2_val(x[1], x[6]);
    (x[2], x[5]) = btf_16_adds_subs_avx2_val(x[2], x[5]);
    (x[3], x[4]) = btf_16_adds_subs_avx2_val(x[3], x[4]);
    (x[10], x[13]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        _r,
        cos_bit as i32,
    );
    (x[11], x[12]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct16_stage7_avx2_core(output: &mut [__m256i; 16], x1: &[__m256i; 16]) {
    (output[0], output[15]) = btf_16_adds_subs_avx2_val(x1[0], x1[15]);
    (output[1], output[14]) = btf_16_adds_subs_avx2_val(x1[1], x1[14]);
    (output[2], output[13]) = btf_16_adds_subs_avx2_val(x1[2], x1[13]);
    (output[3], output[12]) = btf_16_adds_subs_avx2_val(x1[3], x1[12]);
    (output[4], output[11]) = btf_16_adds_subs_avx2_val(x1[4], x1[11]);
    (output[5], output[10]) = btf_16_adds_subs_avx2_val(x1[5], x1[10]);
    (output[6], output[9]) = btf_16_adds_subs_avx2_val(x1[6], x1[9]);
    (output[7], output[8]) = btf_16_adds_subs_avx2_val(x1[7], x1[8]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct16_avx2_core(input: &[__m256i; 16], output: &mut [__m256i; 16]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let mut cospi_p60_m04: __m256i = pair_set_w16_epi16(cospi[60] as i16, -cospi[4] as i16);
    let mut cospi_p04_p60: __m256i = pair_set_w16_epi16(cospi[4] as i16, cospi[60] as i16);
    let mut cospi_p28_m36: __m256i = pair_set_w16_epi16(cospi[28] as i16, -cospi[36] as i16);
    let mut cospi_p36_p28: __m256i = pair_set_w16_epi16(cospi[36] as i16, cospi[28] as i16);
    let mut cospi_p44_m20: __m256i = pair_set_w16_epi16(cospi[44] as i16, -cospi[20] as i16);
    let mut cospi_p20_p44: __m256i = pair_set_w16_epi16(cospi[20] as i16, cospi[44] as i16);
    let mut cospi_p12_m52: __m256i = pair_set_w16_epi16(cospi[12] as i16, -cospi[52] as i16);
    let mut cospi_p52_p12: __m256i = pair_set_w16_epi16(cospi[52] as i16, cospi[12] as i16);
    let mut cospi_p56_m08: __m256i = pair_set_w16_epi16(cospi[56] as i16, -cospi[8] as i16);
    let mut cospi_p08_p56: __m256i = pair_set_w16_epi16(cospi[8] as i16, cospi[56] as i16);
    let mut cospi_p24_m40: __m256i = pair_set_w16_epi16(cospi[24] as i16, -cospi[40] as i16);
    let mut cospi_p40_p24: __m256i = pair_set_w16_epi16(cospi[40] as i16, cospi[24] as i16);
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_p48_m16: __m256i = pair_set_w16_epi16(cospi[48] as i16, -cospi[16] as i16);
    let mut cospi_p16_p48: __m256i = pair_set_w16_epi16(cospi[16] as i16, cospi[48] as i16);
    let mut cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let mut cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let mut cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    // stage 1
    let mut x1: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    x1[0] = input[0];
    x1[1] = input[8];
    x1[2] = input[4];
    x1[3] = input[12];
    x1[4] = input[2];
    x1[5] = input[10];
    x1[6] = input[6];
    x1[7] = input[14];
    x1[8] = input[1];
    x1[9] = input[9];
    x1[10] = input[5];
    x1[11] = input[13];
    x1[12] = input[3];
    x1[13] = input[11];
    x1[14] = input[7];
    x1[15] = input[15];
    // stage 2
    (x1[8], x1[15]) =
        btf_16_w16_avx2_val(cospi_p60_m04, cospi_p04_p60, x1[8], x1[15], _r, INV_COS_BIT);
    (x1[9], x1[14]) =
        btf_16_w16_avx2_val(cospi_p28_m36, cospi_p36_p28, x1[9], x1[14], _r, INV_COS_BIT);
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_p44_m20,
        cospi_p20_p44,
        x1[10],
        x1[13],
        _r,
        INV_COS_BIT,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_p12_m52,
        cospi_p52_p12,
        x1[11],
        x1[12],
        _r,
        INV_COS_BIT,
    );
    // stage 3
    (x1[4], x1[7]) =
        btf_16_w16_avx2_val(cospi_p56_m08, cospi_p08_p56, x1[4], x1[7], _r, INV_COS_BIT);
    (x1[5], x1[6]) =
        btf_16_w16_avx2_val(cospi_p24_m40, cospi_p40_p24, x1[5], x1[6], _r, INV_COS_BIT);
    (x1[8], x1[9]) = btf_16_adds_subs_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_16_adds_subs_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_16_adds_subs_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_16_adds_subs_avx2_val(x1[15], x1[14]);
    // stage 4
    (x1[0], x1[1]) =
        btf_16_w16_avx2_val(cospi_p32_p32, cospi_p32_m32, x1[0], x1[1], _r, INV_COS_BIT);
    (x1[2], x1[3]) =
        btf_16_w16_avx2_val(cospi_p48_m16, cospi_p16_p48, x1[2], x1[3], _r, INV_COS_BIT);
    (x1[4], x1[5]) = btf_16_adds_subs_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_16_adds_subs_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) =
        btf_16_w16_avx2_val(cospi_m16_p48, cospi_p48_p16, x1[9], x1[14], _r, INV_COS_BIT);
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[10],
        x1[13],
        _r,
        INV_COS_BIT,
    );
    idct16_stage5_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    idct16_stage6_avx2_core(
        (&mut x1[..14]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct16_stage7_avx2_core(output, &x1);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct16_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 16] = core::ptr::read(input as *const [__m256i; 16]);
    idct16_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct16_low8_avx2_core(input: &[__m256i; 8], output: &mut [__m256i; 16]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    // stage 1
    let mut x1: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    x1[0] = input[0];
    x1[2] = input[4];
    x1[4] = input[2];
    x1[6] = input[6];
    x1[8] = input[1];
    x1[10] = input[5];
    x1[12] = input[3];
    x1[14] = input[7];
    // stage 2
    btf_16_w16_0_avx2!(cospi[60], cospi[4], x1[8], x1[8], x1[15]);
    btf_16_w16_0_avx2!(-cospi[36], cospi[28], x1[14], x1[9], x1[14]);
    btf_16_w16_0_avx2!(cospi[44], cospi[20], x1[10], x1[10], x1[13]);
    btf_16_w16_0_avx2!(-cospi[52], cospi[12], x1[12], x1[11], x1[12]);
    // stage 3
    btf_16_w16_0_avx2!(cospi[56], cospi[8], x1[4], x1[4], x1[7]);
    btf_16_w16_0_avx2!(-cospi[40], cospi[24], x1[6], x1[5], x1[6]);
    (x1[8], x1[9]) = btf_16_adds_subs_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_16_adds_subs_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_16_adds_subs_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_16_adds_subs_avx2_val(x1[15], x1[14]);
    // stage 4
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x1[0], x1[0], x1[1]);
    btf_16_w16_0_avx2!(cospi[48], cospi[16], x1[2], x1[2], x1[3]);
    (x1[4], x1[5]) = btf_16_adds_subs_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_16_adds_subs_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) =
        btf_16_w16_avx2_val(cospi_m16_p48, cospi_p48_p16, x1[9], x1[14], _r, INV_COS_BIT);
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[10],
        x1[13],
        _r,
        INV_COS_BIT,
    );
    idct16_stage5_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    idct16_stage6_avx2_core(
        (&mut x1[..14]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct16_stage7_avx2_core(output, &x1);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct16_low8_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 8] = core::ptr::read(input as *const [__m256i; 8]);
    idct16_low8_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct16_low1_avx2_core(input: &[__m256i; 1], output: &mut [__m256i; 16]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    // stage 1
    let mut x1: [__m256i; 2] = [_mm256_setzero_si256(); 2];
    x1[0] = input[0];
    // stage 2
    // stage 3
    // stage 4
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x1[0], x1[0], x1[1]);
    // stage 5
    // stage 6
    output[0] = x1[0];
    output[1] = x1[1];
    output[2] = x1[1];
    output[3] = x1[0];
    output[4] = x1[0];
    output[5] = x1[1];
    output[6] = x1[1];
    output[7] = x1[0];
    output[8] = x1[0];
    output[9] = x1[1];
    output[10] = x1[1];
    output[11] = x1[0];
    output[12] = x1[0];
    output[13] = x1[1];
    output[14] = x1[1];
    output[15] = x1[0];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct16_low1_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 1] = core::ptr::read(input as *const [__m256i; 1]);
    idct16_low1_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_stage3_avx2_core(x: &mut [__m256i; 16]) {
    (x[0], x[8]) = btf_16_adds_subs_avx2_val(x[0], x[8]);
    (x[1], x[9]) = btf_16_adds_subs_avx2_val(x[1], x[9]);
    (x[2], x[10]) = btf_16_adds_subs_avx2_val(x[2], x[10]);
    (x[3], x[11]) = btf_16_adds_subs_avx2_val(x[3], x[11]);
    (x[4], x[12]) = btf_16_adds_subs_avx2_val(x[4], x[12]);
    (x[5], x[13]) = btf_16_adds_subs_avx2_val(x[5], x[13]);
    (x[6], x[14]) = btf_16_adds_subs_avx2_val(x[6], x[14]);
    (x[7], x[15]) = btf_16_adds_subs_avx2_val(x[7], x[15]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_stage4_avx2_core(x: &mut [__m256i; 16], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let cospi_p08_p56: __m256i = pair_set_w16_epi16(cospi[8] as i16, cospi[56] as i16);
    let cospi_p56_m08: __m256i = pair_set_w16_epi16(cospi[56] as i16, -cospi[8] as i16);
    let cospi_p40_p24: __m256i = pair_set_w16_epi16(cospi[40] as i16, cospi[24] as i16);
    let cospi_p24_m40: __m256i = pair_set_w16_epi16(cospi[24] as i16, -cospi[40] as i16);
    let cospi_m56_p08: __m256i = pair_set_w16_epi16(-cospi[56] as i16, cospi[8] as i16);
    let cospi_m24_p40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, cospi[40] as i16);
    (x[8], x[9]) =
        btf_16_w16_avx2_val(cospi_p08_p56, cospi_p56_m08, x[8], x[9], _r, cos_bit as i32);
    (x[10], x[11]) = btf_16_w16_avx2_val(
        cospi_p40_p24,
        cospi_p24_m40,
        x[10],
        x[11],
        _r,
        cos_bit as i32,
    );
    (x[12], x[13]) = btf_16_w16_avx2_val(
        cospi_m56_p08,
        cospi_p08_p56,
        x[12],
        x[13],
        _r,
        cos_bit as i32,
    );
    (x[14], x[15]) = btf_16_w16_avx2_val(
        cospi_m24_p40,
        cospi_p40_p24,
        x[14],
        x[15],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_stage5_avx2_core(x: &mut [__m256i; 16]) {
    (x[0], x[4]) = btf_16_adds_subs_avx2_val(x[0], x[4]);
    (x[1], x[5]) = btf_16_adds_subs_avx2_val(x[1], x[5]);
    (x[2], x[6]) = btf_16_adds_subs_avx2_val(x[2], x[6]);
    (x[3], x[7]) = btf_16_adds_subs_avx2_val(x[3], x[7]);
    (x[8], x[12]) = btf_16_adds_subs_avx2_val(x[8], x[12]);
    (x[9], x[13]) = btf_16_adds_subs_avx2_val(x[9], x[13]);
    (x[10], x[14]) = btf_16_adds_subs_avx2_val(x[10], x[14]);
    (x[11], x[15]) = btf_16_adds_subs_avx2_val(x[11], x[15]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_stage6_avx2_core(x: &mut [__m256i; 16], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let cospi_p16_p48: __m256i = pair_set_w16_epi16(cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_m16: __m256i = pair_set_w16_epi16(cospi[48] as i16, -cospi[16] as i16);
    let cospi_m48_p16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, cospi[16] as i16);
    (x[4], x[5]) =
        btf_16_w16_avx2_val(cospi_p16_p48, cospi_p48_m16, x[4], x[5], _r, cos_bit as i32);
    (x[6], x[7]) =
        btf_16_w16_avx2_val(cospi_m48_p16, cospi_p16_p48, x[6], x[7], _r, cos_bit as i32);
    (x[12], x[13]) = btf_16_w16_avx2_val(
        cospi_p16_p48,
        cospi_p48_m16,
        x[12],
        x[13],
        _r,
        cos_bit as i32,
    );
    (x[14], x[15]) = btf_16_w16_avx2_val(
        cospi_m48_p16,
        cospi_p16_p48,
        x[14],
        x[15],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_stage7_avx2_core(x: &mut [__m256i; 16]) {
    (x[0], x[2]) = btf_16_adds_subs_avx2_val(x[0], x[2]);
    (x[1], x[3]) = btf_16_adds_subs_avx2_val(x[1], x[3]);
    (x[4], x[6]) = btf_16_adds_subs_avx2_val(x[4], x[6]);
    (x[5], x[7]) = btf_16_adds_subs_avx2_val(x[5], x[7]);
    (x[8], x[10]) = btf_16_adds_subs_avx2_val(x[8], x[10]);
    (x[9], x[11]) = btf_16_adds_subs_avx2_val(x[9], x[11]);
    (x[12], x[14]) = btf_16_adds_subs_avx2_val(x[12], x[14]);
    (x[13], x[15]) = btf_16_adds_subs_avx2_val(x[13], x[15]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_stage8_avx2_core(x1: &mut [__m256i; 16], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    (x1[2], x1[3]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[2],
        x1[3],
        _r,
        cos_bit as i32,
    );
    (x1[6], x1[7]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[6],
        x1[7],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[11]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[10],
        x1[11],
        _r,
        cos_bit as i32,
    );
    (x1[14], x1[15]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[14],
        x1[15],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_stage9_avx2_core(output: &mut [__m256i; 16], x1: &[__m256i; 16]) {
    let __zero: __m256i = _mm256_setzero_si256();
    output[0] = x1[0];
    output[1] = _mm256_subs_epi16(__zero, x1[8]);
    output[2] = x1[12];
    output[3] = _mm256_subs_epi16(__zero, x1[4]);
    output[4] = x1[6];
    output[5] = _mm256_subs_epi16(__zero, x1[14]);
    output[6] = x1[10];
    output[7] = _mm256_subs_epi16(__zero, x1[2]);
    output[8] = x1[3];
    output[9] = _mm256_subs_epi16(__zero, x1[11]);
    output[10] = x1[15];
    output[11] = _mm256_subs_epi16(__zero, x1[7]);
    output[12] = x1[5];
    output[13] = _mm256_subs_epi16(__zero, x1[13]);
    output[14] = x1[9];
    output[15] = _mm256_subs_epi16(__zero, x1[1]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_avx2_core(input: &[__m256i; 16], output: &mut [__m256i; 16]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let mut cospi_p02_p62: __m256i = pair_set_w16_epi16(cospi[2] as i16, cospi[62] as i16);
    let mut cospi_p62_m02: __m256i = pair_set_w16_epi16(cospi[62] as i16, -cospi[2] as i16);
    let mut cospi_p10_p54: __m256i = pair_set_w16_epi16(cospi[10] as i16, cospi[54] as i16);
    let mut cospi_p54_m10: __m256i = pair_set_w16_epi16(cospi[54] as i16, -cospi[10] as i16);
    let mut cospi_p18_p46: __m256i = pair_set_w16_epi16(cospi[18] as i16, cospi[46] as i16);
    let mut cospi_p46_m18: __m256i = pair_set_w16_epi16(cospi[46] as i16, -cospi[18] as i16);
    let mut cospi_p26_p38: __m256i = pair_set_w16_epi16(cospi[26] as i16, cospi[38] as i16);
    let mut cospi_p38_m26: __m256i = pair_set_w16_epi16(cospi[38] as i16, -cospi[26] as i16);
    let mut cospi_p34_p30: __m256i = pair_set_w16_epi16(cospi[34] as i16, cospi[30] as i16);
    let mut cospi_p30_m34: __m256i = pair_set_w16_epi16(cospi[30] as i16, -cospi[34] as i16);
    let mut cospi_p42_p22: __m256i = pair_set_w16_epi16(cospi[42] as i16, cospi[22] as i16);
    let mut cospi_p22_m42: __m256i = pair_set_w16_epi16(cospi[22] as i16, -cospi[42] as i16);
    let mut cospi_p50_p14: __m256i = pair_set_w16_epi16(cospi[50] as i16, cospi[14] as i16);
    let mut cospi_p14_m50: __m256i = pair_set_w16_epi16(cospi[14] as i16, -cospi[50] as i16);
    let mut cospi_p58_p06: __m256i = pair_set_w16_epi16(cospi[58] as i16, cospi[6] as i16);
    let mut cospi_p06_m58: __m256i = pair_set_w16_epi16(cospi[6] as i16, -cospi[58] as i16);
    // stage 1
    let mut x1: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    x1[0] = input[15];
    x1[1] = input[0];
    x1[2] = input[13];
    x1[3] = input[2];
    x1[4] = input[11];
    x1[5] = input[4];
    x1[6] = input[9];
    x1[7] = input[6];
    x1[8] = input[7];
    x1[9] = input[8];
    x1[10] = input[5];
    x1[11] = input[10];
    x1[12] = input[3];
    x1[13] = input[12];
    x1[14] = input[1];
    x1[15] = input[14];
    // stage 2
    (x1[0], x1[1]) =
        btf_16_w16_avx2_val(cospi_p02_p62, cospi_p62_m02, x1[0], x1[1], _r, INV_COS_BIT);
    (x1[2], x1[3]) =
        btf_16_w16_avx2_val(cospi_p10_p54, cospi_p54_m10, x1[2], x1[3], _r, INV_COS_BIT);
    (x1[4], x1[5]) =
        btf_16_w16_avx2_val(cospi_p18_p46, cospi_p46_m18, x1[4], x1[5], _r, INV_COS_BIT);
    (x1[6], x1[7]) =
        btf_16_w16_avx2_val(cospi_p26_p38, cospi_p38_m26, x1[6], x1[7], _r, INV_COS_BIT);
    (x1[8], x1[9]) =
        btf_16_w16_avx2_val(cospi_p34_p30, cospi_p30_m34, x1[8], x1[9], _r, INV_COS_BIT);
    (x1[10], x1[11]) = btf_16_w16_avx2_val(
        cospi_p42_p22,
        cospi_p22_m42,
        x1[10],
        x1[11],
        _r,
        INV_COS_BIT,
    );
    (x1[12], x1[13]) = btf_16_w16_avx2_val(
        cospi_p50_p14,
        cospi_p14_m50,
        x1[12],
        x1[13],
        _r,
        INV_COS_BIT,
    );
    (x1[14], x1[15]) = btf_16_w16_avx2_val(
        cospi_p58_p06,
        cospi_p06_m58,
        x1[14],
        x1[15],
        _r,
        INV_COS_BIT,
    );
    iadst16_stage3_avx2_core(&mut x1);
    iadst16_stage4_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    iadst16_stage5_avx2_core(&mut x1);
    iadst16_stage6_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    iadst16_stage7_avx2_core(&mut x1);
    iadst16_stage8_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    iadst16_stage9_avx2_core(output, &x1);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn iadst16_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 16] = core::ptr::read(input as *const [__m256i; 16]);
    iadst16_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_low8_avx2_core(input: &[__m256i; 8], output: &mut [__m256i; 16]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    // stage 1
    let mut x1: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    x1[1] = input[0];
    x1[3] = input[2];
    x1[5] = input[4];
    x1[7] = input[6];
    x1[8] = input[7];
    x1[10] = input[5];
    x1[12] = input[3];
    x1[14] = input[1];
    // stage 2
    btf_16_w16_0_avx2!(cospi[62], -cospi[2], x1[1], x1[0], x1[1]);
    btf_16_w16_0_avx2!(cospi[54], -cospi[10], x1[3], x1[2], x1[3]);
    btf_16_w16_0_avx2!(cospi[46], -cospi[18], x1[5], x1[4], x1[5]);
    btf_16_w16_0_avx2!(cospi[38], -cospi[26], x1[7], x1[6], x1[7]);
    btf_16_w16_0_avx2!(cospi[34], cospi[30], x1[8], x1[8], x1[9]);
    btf_16_w16_0_avx2!(cospi[42], cospi[22], x1[10], x1[10], x1[11]);
    btf_16_w16_0_avx2!(cospi[50], cospi[14], x1[12], x1[12], x1[13]);
    btf_16_w16_0_avx2!(cospi[58], cospi[06], x1[14], x1[14], x1[15]);
    iadst16_stage3_avx2_core(&mut x1);
    iadst16_stage4_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    iadst16_stage5_avx2_core(&mut x1);
    iadst16_stage6_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    iadst16_stage7_avx2_core(&mut x1);
    iadst16_stage8_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    iadst16_stage9_avx2_core(output, &x1);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn iadst16_low8_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 8] = core::ptr::read(input as *const [__m256i; 8]);
    iadst16_low8_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn iadst16_low1_avx2_core(input: &[__m256i; 1], output: &mut [__m256i; 16]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p08_p56: __m256i = pair_set_w16_epi16(cospi[8] as i16, cospi[56] as i16);
    let cospi_p56_m08: __m256i = pair_set_w16_epi16(cospi[56] as i16, -cospi[8] as i16);
    let cospi_p16_p48: __m256i = pair_set_w16_epi16(cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_m16: __m256i = pair_set_w16_epi16(cospi[48] as i16, -cospi[16] as i16);
    // stage 1
    let mut x1: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    x1[1] = input[0];
    // stage 2
    btf_16_w16_0_avx2!(cospi[62], -cospi[2], x1[1], x1[0], x1[1]);
    // stage 3
    x1[8] = x1[0];
    x1[9] = x1[1];
    // stage 4
    (x1[8], x1[9]) =
        btf_16_w16_avx2_val(cospi_p08_p56, cospi_p56_m08, x1[8], x1[9], _r, INV_COS_BIT);
    // stage 5
    x1[4] = x1[0];
    x1[5] = x1[1];
    x1[12] = x1[8];
    x1[13] = x1[9];
    // stage 6
    (x1[4], x1[5]) =
        btf_16_w16_avx2_val(cospi_p16_p48, cospi_p48_m16, x1[4], x1[5], _r, INV_COS_BIT);
    (x1[12], x1[13]) = btf_16_w16_avx2_val(
        cospi_p16_p48,
        cospi_p48_m16,
        x1[12],
        x1[13],
        _r,
        INV_COS_BIT,
    );
    // stage 7
    x1[2] = x1[0];
    x1[3] = x1[1];
    x1[6] = x1[4];
    x1[7] = x1[5];
    x1[10] = x1[8];
    x1[11] = x1[9];
    x1[14] = x1[12];
    x1[15] = x1[13];
    iadst16_stage8_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    iadst16_stage9_avx2_core(output, &x1);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn iadst16_low1_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 1] = core::ptr::read(input as *const [__m256i; 1]);
    iadst16_low1_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_high16_stage3_avx2_core(x: &mut [__m256i; 32]) {
    (x[16], x[17]) = btf_16_adds_subs_avx2_val(x[16], x[17]);
    (x[19], x[18]) = btf_16_adds_subs_avx2_val(x[19], x[18]);
    (x[20], x[21]) = btf_16_adds_subs_avx2_val(x[20], x[21]);
    (x[23], x[22]) = btf_16_adds_subs_avx2_val(x[23], x[22]);
    (x[24], x[25]) = btf_16_adds_subs_avx2_val(x[24], x[25]);
    (x[27], x[26]) = btf_16_adds_subs_avx2_val(x[27], x[26]);
    (x[28], x[29]) = btf_16_adds_subs_avx2_val(x[28], x[29]);
    (x[31], x[30]) = btf_16_adds_subs_avx2_val(x[31], x[30]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_high16_stage4_avx2_core(
    x: &mut [__m256i; 31],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let cospi_m56_m08: __m256i = pair_set_w16_epi16(-cospi[56] as i16, -cospi[8] as i16);
    let cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    let cospi_p24_p40: __m256i = pair_set_w16_epi16(cospi[24] as i16, cospi[40] as i16);
    let cospi_m24_m40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, -cospi[40] as i16);
    (x[17], x[30]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x[17],
        x[30],
        _r,
        cos_bit as i32,
    );
    (x[18], x[29]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x[18],
        x[29],
        _r,
        cos_bit as i32,
    );
    (x[21], x[26]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x[21],
        x[26],
        _r,
        cos_bit as i32,
    );
    (x[22], x[25]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x[22],
        x[25],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_high24_stage5_avx2_core(
    x: &mut [__m256i; 32],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    (x[9], x[14]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        _r,
        cos_bit as i32,
    );
    (x[10], x[13]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[10],
        x[13],
        _r,
        cos_bit as i32,
    );
    (x[16], x[19]) = btf_16_adds_subs_avx2_val(x[16], x[19]);
    (x[17], x[18]) = btf_16_adds_subs_avx2_val(x[17], x[18]);
    (x[23], x[20]) = btf_16_adds_subs_avx2_val(x[23], x[20]);
    (x[22], x[21]) = btf_16_adds_subs_avx2_val(x[22], x[21]);
    (x[24], x[27]) = btf_16_adds_subs_avx2_val(x[24], x[27]);
    (x[25], x[26]) = btf_16_adds_subs_avx2_val(x[25], x[26]);
    (x[31], x[28]) = btf_16_adds_subs_avx2_val(x[31], x[28]);
    (x[30], x[29]) = btf_16_adds_subs_avx2_val(x[30], x[29]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_high28_stage6_avx2_core(
    x: &mut [__m256i; 30],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    (x[5], x[6]) =
        btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[5], x[6], _r, cos_bit as i32);
    (x[8], x[11]) = btf_16_adds_subs_avx2_val(x[8], x[11]);
    (x[9], x[10]) = btf_16_adds_subs_avx2_val(x[9], x[10]);
    (x[15], x[12]) = btf_16_adds_subs_avx2_val(x[15], x[12]);
    (x[14], x[13]) = btf_16_adds_subs_avx2_val(x[14], x[13]);
    (x[18], x[29]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[18],
        x[29],
        _r,
        cos_bit as i32,
    );
    (x[19], x[28]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[19],
        x[28],
        _r,
        cos_bit as i32,
    );
    (x[20], x[27]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[20],
        x[27],
        _r,
        cos_bit as i32,
    );
    (x[21], x[26]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[21],
        x[26],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_stage7_avx2_core(x: &mut [__m256i; 32], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    (x[0], x[7]) = btf_16_adds_subs_avx2_val(x[0], x[7]);
    (x[1], x[6]) = btf_16_adds_subs_avx2_val(x[1], x[6]);
    (x[2], x[5]) = btf_16_adds_subs_avx2_val(x[2], x[5]);
    (x[3], x[4]) = btf_16_adds_subs_avx2_val(x[3], x[4]);
    (x[10], x[13]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        _r,
        cos_bit as i32,
    );
    (x[11], x[12]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        _r,
        cos_bit as i32,
    );
    (x[16], x[23]) = btf_16_adds_subs_avx2_val(x[16], x[23]);
    (x[17], x[22]) = btf_16_adds_subs_avx2_val(x[17], x[22]);
    (x[18], x[21]) = btf_16_adds_subs_avx2_val(x[18], x[21]);
    (x[19], x[20]) = btf_16_adds_subs_avx2_val(x[19], x[20]);
    (x[31], x[24]) = btf_16_adds_subs_avx2_val(x[31], x[24]);
    (x[30], x[25]) = btf_16_adds_subs_avx2_val(x[30], x[25]);
    (x[29], x[26]) = btf_16_adds_subs_avx2_val(x[29], x[26]);
    (x[28], x[27]) = btf_16_adds_subs_avx2_val(x[28], x[27]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_stage8_avx2_core(x: &mut [__m256i; 28], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    (x[0], x[15]) = btf_16_adds_subs_avx2_val(x[0], x[15]);
    (x[1], x[14]) = btf_16_adds_subs_avx2_val(x[1], x[14]);
    (x[2], x[13]) = btf_16_adds_subs_avx2_val(x[2], x[13]);
    (x[3], x[12]) = btf_16_adds_subs_avx2_val(x[3], x[12]);
    (x[4], x[11]) = btf_16_adds_subs_avx2_val(x[4], x[11]);
    (x[5], x[10]) = btf_16_adds_subs_avx2_val(x[5], x[10]);
    (x[6], x[9]) = btf_16_adds_subs_avx2_val(x[6], x[9]);
    (x[7], x[8]) = btf_16_adds_subs_avx2_val(x[7], x[8]);
    (x[20], x[27]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[20],
        x[27],
        _r,
        cos_bit as i32,
    );
    (x[21], x[26]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[21],
        x[26],
        _r,
        cos_bit as i32,
    );
    (x[22], x[25]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[22],
        x[25],
        _r,
        cos_bit as i32,
    );
    (x[23], x[24]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[23],
        x[24],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_stage9_avx2_core(output: &mut [__m256i; 32], x: &[__m256i; 32]) {
    (output[0], output[31]) = btf_16_adds_subs_avx2_val(x[0], x[31]);
    (output[1], output[30]) = btf_16_adds_subs_avx2_val(x[1], x[30]);
    (output[2], output[29]) = btf_16_adds_subs_avx2_val(x[2], x[29]);
    (output[3], output[28]) = btf_16_adds_subs_avx2_val(x[3], x[28]);
    (output[4], output[27]) = btf_16_adds_subs_avx2_val(x[4], x[27]);
    (output[5], output[26]) = btf_16_adds_subs_avx2_val(x[5], x[26]);
    (output[6], output[25]) = btf_16_adds_subs_avx2_val(x[6], x[25]);
    (output[7], output[24]) = btf_16_adds_subs_avx2_val(x[7], x[24]);
    (output[8], output[23]) = btf_16_adds_subs_avx2_val(x[8], x[23]);
    (output[9], output[22]) = btf_16_adds_subs_avx2_val(x[9], x[22]);
    (output[10], output[21]) = btf_16_adds_subs_avx2_val(x[10], x[21]);
    (output[11], output[20]) = btf_16_adds_subs_avx2_val(x[11], x[20]);
    (output[12], output[19]) = btf_16_adds_subs_avx2_val(x[12], x[19]);
    (output[13], output[18]) = btf_16_adds_subs_avx2_val(x[13], x[18]);
    (output[14], output[17]) = btf_16_adds_subs_avx2_val(x[14], x[17]);
    (output[15], output[16]) = btf_16_adds_subs_avx2_val(x[15], x[16]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_low1_avx2_core(input: &[__m256i; 1], output: &mut [__m256i; 32]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    // stage 1
    let mut x: [__m256i; 2] = [_mm256_setzero_si256(); 2];
    x[0] = input[0];
    // stage 2
    // stage 3
    // stage 4
    // stage 5
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x[0], x[0], x[1]);
    // stage 6
    // stage 7
    // stage 8
    // stage 9
    output[0] = x[0];
    output[31] = x[0];
    output[1] = x[1];
    output[30] = x[1];
    output[2] = x[1];
    output[29] = x[1];
    output[3] = x[0];
    output[28] = x[0];
    output[4] = x[0];
    output[27] = x[0];
    output[5] = x[1];
    output[26] = x[1];
    output[6] = x[1];
    output[25] = x[1];
    output[7] = x[0];
    output[24] = x[0];
    output[8] = x[0];
    output[23] = x[0];
    output[9] = x[1];
    output[22] = x[1];
    output[10] = x[1];
    output[21] = x[1];
    output[11] = x[0];
    output[20] = x[0];
    output[12] = x[0];
    output[19] = x[0];
    output[13] = x[1];
    output[18] = x[1];
    output[14] = x[1];
    output[17] = x[1];
    output[15] = x[0];
    output[16] = x[0];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct32_low1_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m256i`), `output` (>= 32 `__m256i`).
    let input_v: [__m256i; 1] = core::ptr::read(input as *const [__m256i; 1]);
    idct32_low1_avx2_core(&input_v, &mut *(output as *mut [__m256i; 32]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_low8_avx2_core(input: &[__m256i; 8], output: &mut [__m256i; 32]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    // stage 1
    let mut x: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    x[0] = input[0];
    x[4] = input[4];
    x[8] = input[2];
    x[12] = input[6];
    x[16] = input[1];
    x[20] = input[5];
    x[24] = input[3];
    x[28] = input[7];
    // stage 2
    btf_16_w16_0_avx2!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_w16_0_avx2!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_w16_0_avx2!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_w16_0_avx2!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    // stage 3
    btf_16_w16_0_avx2!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_w16_0_avx2!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    x[17] = x[16];
    x[18] = x[19];
    x[21] = x[20];
    x[22] = x[23];
    x[25] = x[24];
    x[26] = x[27];
    x[29] = x[28];
    x[30] = x[31];
    // stage 4
    btf_16_w16_0_avx2!(cospi[56], cospi[8], x[4], x[4], x[7]);
    x[9] = x[8];
    x[10] = x[11];
    x[13] = x[12];
    x[14] = x[15];
    idct32_high16_stage4_avx2_core(
        (&mut x[..31]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 5
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x[0], x[0], x[1]);
    x[5] = x[4];
    x[6] = x[7];
    idct32_high24_stage5_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    // stage 6
    x[3] = x[0];
    x[2] = x[1];
    idct32_high28_stage6_avx2_core(
        (&mut x[..30]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct32_stage7_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    idct32_stage8_avx2_core(
        (&mut x[..28]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct32_stage9_avx2_core(output, &x);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct32_low8_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m256i`), `output` (>= 32 `__m256i`).
    let input_v: [__m256i; 8] = core::ptr::read(input as *const [__m256i; 8]);
    idct32_low8_avx2_core(&input_v, &mut *(output as *mut [__m256i; 32]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_low16_avx2_core(input: &[__m256i; 16], output: &mut [__m256i; 32]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    // stage 1
    let mut x: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    x[0] = input[0];
    x[2] = input[8];
    x[4] = input[4];
    x[6] = input[12];
    x[8] = input[2];
    x[10] = input[10];
    x[12] = input[6];
    x[14] = input[14];
    x[16] = input[1];
    x[18] = input[9];
    x[20] = input[5];
    x[22] = input[13];
    x[24] = input[3];
    x[26] = input[11];
    x[28] = input[7];
    x[30] = input[15];
    // stage 2
    btf_16_w16_0_avx2!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_w16_0_avx2!(-cospi[34], cospi[30], x[30], x[17], x[30]);
    btf_16_w16_0_avx2!(cospi[46], cospi[18], x[18], x[18], x[29]);
    btf_16_w16_0_avx2!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_w16_0_avx2!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_w16_0_avx2!(-cospi[42], cospi[22], x[26], x[21], x[26]);
    btf_16_w16_0_avx2!(cospi[38], cospi[26], x[22], x[22], x[25]);
    btf_16_w16_0_avx2!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    // stage 3
    btf_16_w16_0_avx2!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_w16_0_avx2!(-cospi[36], cospi[28], x[14], x[9], x[14]);
    btf_16_w16_0_avx2!(cospi[44], cospi[20], x[10], x[10], x[13]);
    btf_16_w16_0_avx2!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    idct32_high16_stage3_avx2_core(&mut x);
    // stage 4
    btf_16_w16_0_avx2!(cospi[56], cospi[8], x[4], x[4], x[7]);
    btf_16_w16_0_avx2!(-cospi[40], cospi[24], x[6], x[5], x[6]);
    (x[8], x[9]) = btf_16_adds_subs_avx2_val(x[8], x[9]);
    (x[11], x[10]) = btf_16_adds_subs_avx2_val(x[11], x[10]);
    (x[12], x[13]) = btf_16_adds_subs_avx2_val(x[12], x[13]);
    (x[15], x[14]) = btf_16_adds_subs_avx2_val(x[15], x[14]);
    idct32_high16_stage4_avx2_core(
        (&mut x[..31]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 5
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x[0], x[0], x[1]);
    btf_16_w16_0_avx2!(cospi[48], cospi[16], x[2], x[2], x[3]);
    (x[4], x[5]) = btf_16_adds_subs_avx2_val(x[4], x[5]);
    (x[7], x[6]) = btf_16_adds_subs_avx2_val(x[7], x[6]);
    idct32_high24_stage5_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    (x[0], x[3]) = btf_16_adds_subs_avx2_val(x[0], x[3]);
    (x[1], x[2]) = btf_16_adds_subs_avx2_val(x[1], x[2]);
    idct32_high28_stage6_avx2_core(
        (&mut x[..30]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct32_stage7_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    idct32_stage8_avx2_core(
        (&mut x[..28]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct32_stage9_avx2_core(output, &x);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct32_low16_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m256i`), `output` (>= 32 `__m256i`).
    let input_v: [__m256i; 16] = core::ptr::read(input as *const [__m256i; 16]);
    idct32_low16_avx2_core(&input_v, &mut *(output as *mut [__m256i; 32]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct32_avx2_core(input: &[__m256i; 32], output: &mut [__m256i; 32]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let mut cospi_p62_m02: __m256i = pair_set_w16_epi16(cospi[62] as i16, -cospi[2] as i16);
    let mut cospi_p02_p62: __m256i = pair_set_w16_epi16(cospi[2] as i16, cospi[62] as i16);
    let mut cospi_p30_m34: __m256i = pair_set_w16_epi16(cospi[30] as i16, -cospi[34] as i16);
    let mut cospi_p34_p30: __m256i = pair_set_w16_epi16(cospi[34] as i16, cospi[30] as i16);
    let mut cospi_p46_m18: __m256i = pair_set_w16_epi16(cospi[46] as i16, -cospi[18] as i16);
    let mut cospi_p18_p46: __m256i = pair_set_w16_epi16(cospi[18] as i16, cospi[46] as i16);
    let mut cospi_p14_m50: __m256i = pair_set_w16_epi16(cospi[14] as i16, -cospi[50] as i16);
    let mut cospi_p50_p14: __m256i = pair_set_w16_epi16(cospi[50] as i16, cospi[14] as i16);
    let mut cospi_p54_m10: __m256i = pair_set_w16_epi16(cospi[54] as i16, -cospi[10] as i16);
    let mut cospi_p10_p54: __m256i = pair_set_w16_epi16(cospi[10] as i16, cospi[54] as i16);
    let mut cospi_p22_m42: __m256i = pair_set_w16_epi16(cospi[22] as i16, -cospi[42] as i16);
    let mut cospi_p42_p22: __m256i = pair_set_w16_epi16(cospi[42] as i16, cospi[22] as i16);
    let mut cospi_p38_m26: __m256i = pair_set_w16_epi16(cospi[38] as i16, -cospi[26] as i16);
    let mut cospi_p26_p38: __m256i = pair_set_w16_epi16(cospi[26] as i16, cospi[38] as i16);
    let mut cospi_p06_m58: __m256i = pair_set_w16_epi16(cospi[6] as i16, -cospi[58] as i16);
    let mut cospi_p58_p06: __m256i = pair_set_w16_epi16(cospi[58] as i16, cospi[6] as i16);
    let mut cospi_p60_m04: __m256i = pair_set_w16_epi16(cospi[60] as i16, -cospi[4] as i16);
    let mut cospi_p04_p60: __m256i = pair_set_w16_epi16(cospi[4] as i16, cospi[60] as i16);
    let mut cospi_p28_m36: __m256i = pair_set_w16_epi16(cospi[28] as i16, -cospi[36] as i16);
    let mut cospi_p36_p28: __m256i = pair_set_w16_epi16(cospi[36] as i16, cospi[28] as i16);
    let mut cospi_p44_m20: __m256i = pair_set_w16_epi16(cospi[44] as i16, -cospi[20] as i16);
    let mut cospi_p20_p44: __m256i = pair_set_w16_epi16(cospi[20] as i16, cospi[44] as i16);
    let mut cospi_p12_m52: __m256i = pair_set_w16_epi16(cospi[12] as i16, -cospi[52] as i16);
    let mut cospi_p52_p12: __m256i = pair_set_w16_epi16(cospi[52] as i16, cospi[12] as i16);
    let mut cospi_p56_m08: __m256i = pair_set_w16_epi16(cospi[56] as i16, -cospi[8] as i16);
    let mut cospi_p08_p56: __m256i = pair_set_w16_epi16(cospi[8] as i16, cospi[56] as i16);
    let mut cospi_p24_m40: __m256i = pair_set_w16_epi16(cospi[24] as i16, -cospi[40] as i16);
    let mut cospi_p40_p24: __m256i = pair_set_w16_epi16(cospi[40] as i16, cospi[24] as i16);
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_p48_m16: __m256i = pair_set_w16_epi16(cospi[48] as i16, -cospi[16] as i16);
    let mut cospi_p16_p48: __m256i = pair_set_w16_epi16(cospi[16] as i16, cospi[48] as i16);
    // stage 1
    let mut x1: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    x1[0] = input[0];
    x1[1] = input[16];
    x1[2] = input[8];
    x1[3] = input[24];
    x1[4] = input[4];
    x1[5] = input[20];
    x1[6] = input[12];
    x1[7] = input[28];
    x1[8] = input[2];
    x1[9] = input[18];
    x1[10] = input[10];
    x1[11] = input[26];
    x1[12] = input[6];
    x1[13] = input[22];
    x1[14] = input[14];
    x1[15] = input[30];
    x1[16] = input[1];
    x1[17] = input[17];
    x1[18] = input[9];
    x1[19] = input[25];
    x1[20] = input[5];
    x1[21] = input[21];
    x1[22] = input[13];
    x1[23] = input[29];
    x1[24] = input[3];
    x1[25] = input[19];
    x1[26] = input[11];
    x1[27] = input[27];
    x1[28] = input[7];
    x1[29] = input[23];
    x1[30] = input[15];
    x1[31] = input[31];
    // stage 2
    (x1[16], x1[31]) = btf_16_w16_avx2_val(
        cospi_p62_m02,
        cospi_p02_p62,
        x1[16],
        x1[31],
        _r,
        INV_COS_BIT,
    );
    (x1[17], x1[30]) = btf_16_w16_avx2_val(
        cospi_p30_m34,
        cospi_p34_p30,
        x1[17],
        x1[30],
        _r,
        INV_COS_BIT,
    );
    (x1[18], x1[29]) = btf_16_w16_avx2_val(
        cospi_p46_m18,
        cospi_p18_p46,
        x1[18],
        x1[29],
        _r,
        INV_COS_BIT,
    );
    (x1[19], x1[28]) = btf_16_w16_avx2_val(
        cospi_p14_m50,
        cospi_p50_p14,
        x1[19],
        x1[28],
        _r,
        INV_COS_BIT,
    );
    (x1[20], x1[27]) = btf_16_w16_avx2_val(
        cospi_p54_m10,
        cospi_p10_p54,
        x1[20],
        x1[27],
        _r,
        INV_COS_BIT,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_p22_m42,
        cospi_p42_p22,
        x1[21],
        x1[26],
        _r,
        INV_COS_BIT,
    );
    (x1[22], x1[25]) = btf_16_w16_avx2_val(
        cospi_p38_m26,
        cospi_p26_p38,
        x1[22],
        x1[25],
        _r,
        INV_COS_BIT,
    );
    (x1[23], x1[24]) = btf_16_w16_avx2_val(
        cospi_p06_m58,
        cospi_p58_p06,
        x1[23],
        x1[24],
        _r,
        INV_COS_BIT,
    );
    // stage 3
    (x1[8], x1[15]) =
        btf_16_w16_avx2_val(cospi_p60_m04, cospi_p04_p60, x1[8], x1[15], _r, INV_COS_BIT);
    (x1[9], x1[14]) =
        btf_16_w16_avx2_val(cospi_p28_m36, cospi_p36_p28, x1[9], x1[14], _r, INV_COS_BIT);
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_p44_m20,
        cospi_p20_p44,
        x1[10],
        x1[13],
        _r,
        INV_COS_BIT,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_p12_m52,
        cospi_p52_p12,
        x1[11],
        x1[12],
        _r,
        INV_COS_BIT,
    );
    idct32_high16_stage3_avx2_core(&mut x1);
    // stage 4
    (x1[4], x1[7]) =
        btf_16_w16_avx2_val(cospi_p56_m08, cospi_p08_p56, x1[4], x1[7], _r, INV_COS_BIT);
    (x1[5], x1[6]) =
        btf_16_w16_avx2_val(cospi_p24_m40, cospi_p40_p24, x1[5], x1[6], _r, INV_COS_BIT);
    (x1[8], x1[9]) = btf_16_adds_subs_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_16_adds_subs_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_16_adds_subs_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_16_adds_subs_avx2_val(x1[15], x1[14]);
    idct32_high16_stage4_avx2_core(
        (&mut x1[..31]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 5
    (x1[0], x1[1]) =
        btf_16_w16_avx2_val(cospi_p32_p32, cospi_p32_m32, x1[0], x1[1], _r, INV_COS_BIT);
    (x1[2], x1[3]) =
        btf_16_w16_avx2_val(cospi_p48_m16, cospi_p16_p48, x1[2], x1[3], _r, INV_COS_BIT);
    (x1[4], x1[5]) = btf_16_adds_subs_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_16_adds_subs_avx2_val(x1[7], x1[6]);
    idct32_high24_stage5_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    // stage 6
    (x1[0], x1[3]) = btf_16_adds_subs_avx2_val(x1[0], x1[3]);
    (x1[1], x1[2]) = btf_16_adds_subs_avx2_val(x1[1], x1[2]);
    idct32_high28_stage6_avx2_core(
        (&mut x1[..30]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct32_stage7_avx2_core(&mut x1, cospi, _r, INV_COS_BIT as i8);
    idct32_stage8_avx2_core(
        (&mut x1[..28]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct32_stage9_avx2_core(output, &x1);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct32_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 32 `__m256i`), `output` (>= 32 `__m256i`).
    let input_v: [__m256i; 32] = core::ptr::read(input as *const [__m256i; 32]);
    idct32_avx2_core(&input_v, &mut *(output as *mut [__m256i; 32]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage4_high32_avx2_core(
    x: &mut [__m256i; 63],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let _ = cos_bit;
    let cospi_m04_p60: __m256i = pair_set_w16_epi16(-cospi[4] as i16, cospi[60] as i16);
    let cospi_p60_p04: __m256i = pair_set_w16_epi16(cospi[60] as i16, cospi[4] as i16);
    let cospi_m60_m04: __m256i = pair_set_w16_epi16(-cospi[60] as i16, -cospi[4] as i16);
    let cospi_m36_p28: __m256i = pair_set_w16_epi16(-cospi[36] as i16, cospi[28] as i16);
    let cospi_p28_p36: __m256i = pair_set_w16_epi16(cospi[28] as i16, cospi[36] as i16);
    let cospi_m28_m36: __m256i = pair_set_w16_epi16(-cospi[28] as i16, -cospi[36] as i16);
    let cospi_m20_p44: __m256i = pair_set_w16_epi16(-cospi[20] as i16, cospi[44] as i16);
    let cospi_p44_p20: __m256i = pair_set_w16_epi16(cospi[44] as i16, cospi[20] as i16);
    let cospi_m44_m20: __m256i = pair_set_w16_epi16(-cospi[44] as i16, -cospi[20] as i16);
    let cospi_m52_p12: __m256i = pair_set_w16_epi16(-cospi[52] as i16, cospi[12] as i16);
    let cospi_p12_p52: __m256i = pair_set_w16_epi16(cospi[12] as i16, cospi[52] as i16);
    let cospi_m12_m52: __m256i = pair_set_w16_epi16(-cospi[12] as i16, -cospi[52] as i16);
    (x[33], x[62]) = btf_16_w16_avx2_val(
        cospi_m04_p60,
        cospi_p60_p04,
        x[33],
        x[62],
        _r,
        cos_bit as i32,
    );
    (x[34], x[61]) = btf_16_w16_avx2_val(
        cospi_m60_m04,
        cospi_m04_p60,
        x[34],
        x[61],
        _r,
        cos_bit as i32,
    );
    (x[37], x[58]) = btf_16_w16_avx2_val(
        cospi_m36_p28,
        cospi_p28_p36,
        x[37],
        x[58],
        _r,
        cos_bit as i32,
    );
    (x[38], x[57]) = btf_16_w16_avx2_val(
        cospi_m28_m36,
        cospi_m36_p28,
        x[38],
        x[57],
        _r,
        cos_bit as i32,
    );
    (x[41], x[54]) = btf_16_w16_avx2_val(
        cospi_m20_p44,
        cospi_p44_p20,
        x[41],
        x[54],
        _r,
        cos_bit as i32,
    );
    (x[42], x[53]) = btf_16_w16_avx2_val(
        cospi_m44_m20,
        cospi_m20_p44,
        x[42],
        x[53],
        _r,
        cos_bit as i32,
    );
    (x[45], x[50]) = btf_16_w16_avx2_val(
        cospi_m52_p12,
        cospi_p12_p52,
        x[45],
        x[50],
        _r,
        cos_bit as i32,
    );
    (x[46], x[49]) = btf_16_w16_avx2_val(
        cospi_m12_m52,
        cospi_m52_p12,
        x[46],
        x[49],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage5_high48_avx2_core(
    x: &mut [__m256i; 64],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let _ = cos_bit;
    let cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let cospi_m56_m08: __m256i = pair_set_w16_epi16(-cospi[56] as i16, -cospi[8] as i16);
    let cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    let cospi_p24_p40: __m256i = pair_set_w16_epi16(cospi[24] as i16, cospi[40] as i16);
    let cospi_m24_m40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, -cospi[40] as i16);
    (x[17], x[30]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x[17],
        x[30],
        _r,
        cos_bit as i32,
    );
    (x[18], x[29]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x[18],
        x[29],
        _r,
        cos_bit as i32,
    );
    (x[21], x[26]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x[21],
        x[26],
        _r,
        cos_bit as i32,
    );
    (x[22], x[25]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x[22],
        x[25],
        _r,
        cos_bit as i32,
    );
    (x[32], x[35]) = btf_16_adds_subs_avx2_val(x[32], x[35]);
    (x[33], x[34]) = btf_16_adds_subs_avx2_val(x[33], x[34]);
    (x[39], x[36]) = btf_16_adds_subs_avx2_val(x[39], x[36]);
    (x[38], x[37]) = btf_16_adds_subs_avx2_val(x[38], x[37]);
    (x[40], x[43]) = btf_16_adds_subs_avx2_val(x[40], x[43]);
    (x[41], x[42]) = btf_16_adds_subs_avx2_val(x[41], x[42]);
    (x[47], x[44]) = btf_16_adds_subs_avx2_val(x[47], x[44]);
    (x[46], x[45]) = btf_16_adds_subs_avx2_val(x[46], x[45]);
    (x[48], x[51]) = btf_16_adds_subs_avx2_val(x[48], x[51]);
    (x[49], x[50]) = btf_16_adds_subs_avx2_val(x[49], x[50]);
    (x[55], x[52]) = btf_16_adds_subs_avx2_val(x[55], x[52]);
    (x[54], x[53]) = btf_16_adds_subs_avx2_val(x[54], x[53]);
    (x[56], x[59]) = btf_16_adds_subs_avx2_val(x[56], x[59]);
    (x[57], x[58]) = btf_16_adds_subs_avx2_val(x[57], x[58]);
    (x[63], x[60]) = btf_16_adds_subs_avx2_val(x[63], x[60]);
    (x[62], x[61]) = btf_16_adds_subs_avx2_val(x[62], x[61]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage6_high32_avx2_core(
    x: &mut [__m256i; 62],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let _ = cos_bit;
    let cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let cospi_m56_m08: __m256i = pair_set_w16_epi16(-cospi[56] as i16, -cospi[8] as i16);
    let cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    let cospi_p24_p40: __m256i = pair_set_w16_epi16(cospi[24] as i16, cospi[40] as i16);
    let cospi_m24_m40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, -cospi[40] as i16);
    (x[34], x[61]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x[34],
        x[61],
        _r,
        cos_bit as i32,
    );
    (x[35], x[60]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x[35],
        x[60],
        _r,
        cos_bit as i32,
    );
    (x[36], x[59]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x[36],
        x[59],
        _r,
        cos_bit as i32,
    );
    (x[37], x[58]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x[37],
        x[58],
        _r,
        cos_bit as i32,
    );
    (x[42], x[53]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x[42],
        x[53],
        _r,
        cos_bit as i32,
    );
    (x[43], x[52]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x[43],
        x[52],
        _r,
        cos_bit as i32,
    );
    (x[44], x[51]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x[44],
        x[51],
        _r,
        cos_bit as i32,
    );
    (x[45], x[50]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x[45],
        x[50],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage6_high48_avx2_core(
    x: &mut [__m256i; 62],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    (x[16], x[19]) = btf_16_adds_subs_avx2_val(x[16], x[19]);
    (x[17], x[18]) = btf_16_adds_subs_avx2_val(x[17], x[18]);
    (x[23], x[20]) = btf_16_adds_subs_avx2_val(x[23], x[20]);
    (x[22], x[21]) = btf_16_adds_subs_avx2_val(x[22], x[21]);
    (x[24], x[27]) = btf_16_adds_subs_avx2_val(x[24], x[27]);
    (x[25], x[26]) = btf_16_adds_subs_avx2_val(x[25], x[26]);
    (x[31], x[28]) = btf_16_adds_subs_avx2_val(x[31], x[28]);
    (x[30], x[29]) = btf_16_adds_subs_avx2_val(x[30], x[29]);
    idct64_stage6_high32_avx2_core(x, cospi, _r, cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage7_high48_avx2_core(
    x: &mut [__m256i; 64],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let _ = cos_bit;
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    (x[18], x[29]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[18],
        x[29],
        _r,
        cos_bit as i32,
    );
    (x[19], x[28]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[19],
        x[28],
        _r,
        cos_bit as i32,
    );
    (x[20], x[27]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[20],
        x[27],
        _r,
        cos_bit as i32,
    );
    (x[21], x[26]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[21],
        x[26],
        _r,
        cos_bit as i32,
    );
    (x[32], x[39]) = btf_16_adds_subs_avx2_val(x[32], x[39]);
    (x[33], x[38]) = btf_16_adds_subs_avx2_val(x[33], x[38]);
    (x[34], x[37]) = btf_16_adds_subs_avx2_val(x[34], x[37]);
    (x[35], x[36]) = btf_16_adds_subs_avx2_val(x[35], x[36]);
    (x[47], x[40]) = btf_16_adds_subs_avx2_val(x[47], x[40]);
    (x[46], x[41]) = btf_16_adds_subs_avx2_val(x[46], x[41]);
    (x[45], x[42]) = btf_16_adds_subs_avx2_val(x[45], x[42]);
    (x[44], x[43]) = btf_16_adds_subs_avx2_val(x[44], x[43]);
    (x[48], x[55]) = btf_16_adds_subs_avx2_val(x[48], x[55]);
    (x[49], x[54]) = btf_16_adds_subs_avx2_val(x[49], x[54]);
    (x[50], x[53]) = btf_16_adds_subs_avx2_val(x[50], x[53]);
    (x[51], x[52]) = btf_16_adds_subs_avx2_val(x[51], x[52]);
    (x[63], x[56]) = btf_16_adds_subs_avx2_val(x[63], x[56]);
    (x[62], x[57]) = btf_16_adds_subs_avx2_val(x[62], x[57]);
    (x[61], x[58]) = btf_16_adds_subs_avx2_val(x[61], x[58]);
    (x[60], x[59]) = btf_16_adds_subs_avx2_val(x[60], x[59]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage8_high48_avx2_core(
    x: &mut [__m256i; 60],
    cospi: &[i32; 64],
    _r: __m256i,
    cos_bit: i8,
) {
    let _ = cos_bit;
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    (x[16], x[23]) = btf_16_adds_subs_avx2_val(x[16], x[23]);
    (x[17], x[22]) = btf_16_adds_subs_avx2_val(x[17], x[22]);
    (x[18], x[21]) = btf_16_adds_subs_avx2_val(x[18], x[21]);
    (x[19], x[20]) = btf_16_adds_subs_avx2_val(x[19], x[20]);
    (x[31], x[24]) = btf_16_adds_subs_avx2_val(x[31], x[24]);
    (x[30], x[25]) = btf_16_adds_subs_avx2_val(x[30], x[25]);
    (x[29], x[26]) = btf_16_adds_subs_avx2_val(x[29], x[26]);
    (x[28], x[27]) = btf_16_adds_subs_avx2_val(x[28], x[27]);
    (x[36], x[59]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[36],
        x[59],
        _r,
        cos_bit as i32,
    );
    (x[37], x[58]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[37],
        x[58],
        _r,
        cos_bit as i32,
    );
    (x[38], x[57]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[38],
        x[57],
        _r,
        cos_bit as i32,
    );
    (x[39], x[56]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x[39],
        x[56],
        _r,
        cos_bit as i32,
    );
    (x[40], x[55]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[40],
        x[55],
        _r,
        cos_bit as i32,
    );
    (x[41], x[54]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[41],
        x[54],
        _r,
        cos_bit as i32,
    );
    (x[42], x[53]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[42],
        x[53],
        _r,
        cos_bit as i32,
    );
    (x[43], x[52]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x[43],
        x[52],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage9_avx2_core(x: &mut [__m256i; 64], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let _ = cos_bit;
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    (x[0], x[15]) = btf_16_adds_subs_avx2_val(x[0], x[15]);
    (x[1], x[14]) = btf_16_adds_subs_avx2_val(x[1], x[14]);
    (x[2], x[13]) = btf_16_adds_subs_avx2_val(x[2], x[13]);
    (x[3], x[12]) = btf_16_adds_subs_avx2_val(x[3], x[12]);
    (x[4], x[11]) = btf_16_adds_subs_avx2_val(x[4], x[11]);
    (x[5], x[10]) = btf_16_adds_subs_avx2_val(x[5], x[10]);
    (x[6], x[9]) = btf_16_adds_subs_avx2_val(x[6], x[9]);
    (x[7], x[8]) = btf_16_adds_subs_avx2_val(x[7], x[8]);
    (x[20], x[27]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[20],
        x[27],
        _r,
        cos_bit as i32,
    );
    (x[21], x[26]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[21],
        x[26],
        _r,
        cos_bit as i32,
    );
    (x[22], x[25]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[22],
        x[25],
        _r,
        cos_bit as i32,
    );
    (x[23], x[24]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[23],
        x[24],
        _r,
        cos_bit as i32,
    );
    (x[32], x[47]) = btf_16_adds_subs_avx2_val(x[32], x[47]);
    (x[33], x[46]) = btf_16_adds_subs_avx2_val(x[33], x[46]);
    (x[34], x[45]) = btf_16_adds_subs_avx2_val(x[34], x[45]);
    (x[35], x[44]) = btf_16_adds_subs_avx2_val(x[35], x[44]);
    (x[36], x[43]) = btf_16_adds_subs_avx2_val(x[36], x[43]);
    (x[37], x[42]) = btf_16_adds_subs_avx2_val(x[37], x[42]);
    (x[38], x[41]) = btf_16_adds_subs_avx2_val(x[38], x[41]);
    (x[39], x[40]) = btf_16_adds_subs_avx2_val(x[39], x[40]);
    (x[63], x[48]) = btf_16_adds_subs_avx2_val(x[63], x[48]);
    (x[62], x[49]) = btf_16_adds_subs_avx2_val(x[62], x[49]);
    (x[61], x[50]) = btf_16_adds_subs_avx2_val(x[61], x[50]);
    (x[60], x[51]) = btf_16_adds_subs_avx2_val(x[60], x[51]);
    (x[59], x[52]) = btf_16_adds_subs_avx2_val(x[59], x[52]);
    (x[58], x[53]) = btf_16_adds_subs_avx2_val(x[58], x[53]);
    (x[57], x[54]) = btf_16_adds_subs_avx2_val(x[57], x[54]);
    (x[56], x[55]) = btf_16_adds_subs_avx2_val(x[56], x[55]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage10_avx2_core(x: &mut [__m256i; 56], cospi: &[i32; 64], _r: __m256i, cos_bit: i8) {
    let _ = cos_bit;
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    (x[0], x[31]) = btf_16_adds_subs_avx2_val(x[0], x[31]);
    (x[1], x[30]) = btf_16_adds_subs_avx2_val(x[1], x[30]);
    (x[2], x[29]) = btf_16_adds_subs_avx2_val(x[2], x[29]);
    (x[3], x[28]) = btf_16_adds_subs_avx2_val(x[3], x[28]);
    (x[4], x[27]) = btf_16_adds_subs_avx2_val(x[4], x[27]);
    (x[5], x[26]) = btf_16_adds_subs_avx2_val(x[5], x[26]);
    (x[6], x[25]) = btf_16_adds_subs_avx2_val(x[6], x[25]);
    (x[7], x[24]) = btf_16_adds_subs_avx2_val(x[7], x[24]);
    (x[8], x[23]) = btf_16_adds_subs_avx2_val(x[8], x[23]);
    (x[9], x[22]) = btf_16_adds_subs_avx2_val(x[9], x[22]);
    (x[10], x[21]) = btf_16_adds_subs_avx2_val(x[10], x[21]);
    (x[11], x[20]) = btf_16_adds_subs_avx2_val(x[11], x[20]);
    (x[12], x[19]) = btf_16_adds_subs_avx2_val(x[12], x[19]);
    (x[13], x[18]) = btf_16_adds_subs_avx2_val(x[13], x[18]);
    (x[14], x[17]) = btf_16_adds_subs_avx2_val(x[14], x[17]);
    (x[15], x[16]) = btf_16_adds_subs_avx2_val(x[15], x[16]);
    (x[40], x[55]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[40],
        x[55],
        _r,
        cos_bit as i32,
    );
    (x[41], x[54]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[41],
        x[54],
        _r,
        cos_bit as i32,
    );
    (x[42], x[53]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[42],
        x[53],
        _r,
        cos_bit as i32,
    );
    (x[43], x[52]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[43],
        x[52],
        _r,
        cos_bit as i32,
    );
    (x[44], x[51]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[44],
        x[51],
        _r,
        cos_bit as i32,
    );
    (x[45], x[50]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[45],
        x[50],
        _r,
        cos_bit as i32,
    );
    (x[46], x[49]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[46],
        x[49],
        _r,
        cos_bit as i32,
    );
    (x[47], x[48]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x[47],
        x[48],
        _r,
        cos_bit as i32,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_stage11_avx2_core(output: &mut [__m256i; 64], x: &[__m256i; 64]) {
    (output[0], output[63]) = btf_16_adds_subs_avx2_val(x[0], x[63]);
    (output[1], output[62]) = btf_16_adds_subs_avx2_val(x[1], x[62]);
    (output[2], output[61]) = btf_16_adds_subs_avx2_val(x[2], x[61]);
    (output[3], output[60]) = btf_16_adds_subs_avx2_val(x[3], x[60]);
    (output[4], output[59]) = btf_16_adds_subs_avx2_val(x[4], x[59]);
    (output[5], output[58]) = btf_16_adds_subs_avx2_val(x[5], x[58]);
    (output[6], output[57]) = btf_16_adds_subs_avx2_val(x[6], x[57]);
    (output[7], output[56]) = btf_16_adds_subs_avx2_val(x[7], x[56]);
    (output[8], output[55]) = btf_16_adds_subs_avx2_val(x[8], x[55]);
    (output[9], output[54]) = btf_16_adds_subs_avx2_val(x[9], x[54]);
    (output[10], output[53]) = btf_16_adds_subs_avx2_val(x[10], x[53]);
    (output[11], output[52]) = btf_16_adds_subs_avx2_val(x[11], x[52]);
    (output[12], output[51]) = btf_16_adds_subs_avx2_val(x[12], x[51]);
    (output[13], output[50]) = btf_16_adds_subs_avx2_val(x[13], x[50]);
    (output[14], output[49]) = btf_16_adds_subs_avx2_val(x[14], x[49]);
    (output[15], output[48]) = btf_16_adds_subs_avx2_val(x[15], x[48]);
    (output[16], output[47]) = btf_16_adds_subs_avx2_val(x[16], x[47]);
    (output[17], output[46]) = btf_16_adds_subs_avx2_val(x[17], x[46]);
    (output[18], output[45]) = btf_16_adds_subs_avx2_val(x[18], x[45]);
    (output[19], output[44]) = btf_16_adds_subs_avx2_val(x[19], x[44]);
    (output[20], output[43]) = btf_16_adds_subs_avx2_val(x[20], x[43]);
    (output[21], output[42]) = btf_16_adds_subs_avx2_val(x[21], x[42]);
    (output[22], output[41]) = btf_16_adds_subs_avx2_val(x[22], x[41]);
    (output[23], output[40]) = btf_16_adds_subs_avx2_val(x[23], x[40]);
    (output[24], output[39]) = btf_16_adds_subs_avx2_val(x[24], x[39]);
    (output[25], output[38]) = btf_16_adds_subs_avx2_val(x[25], x[38]);
    (output[26], output[37]) = btf_16_adds_subs_avx2_val(x[26], x[37]);
    (output[27], output[36]) = btf_16_adds_subs_avx2_val(x[27], x[36]);
    (output[28], output[35]) = btf_16_adds_subs_avx2_val(x[28], x[35]);
    (output[29], output[34]) = btf_16_adds_subs_avx2_val(x[29], x[34]);
    (output[30], output[33]) = btf_16_adds_subs_avx2_val(x[30], x[33]);
    (output[31], output[32]) = btf_16_adds_subs_avx2_val(x[31], x[32]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_low1_avx2_core(input: &[__m256i; 1], output: &mut [__m256i; 64]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    // stage 1
    let mut x: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    x[0] = input[0];
    // stage 2
    // stage 3
    // stage 4
    // stage 5
    // stage 6
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x[0], x[0], x[1]);
    // stage 7
    // stage 8
    // stage 9
    // stage 10
    // stage 11
    output[0] = x[0];
    output[63] = x[0];
    output[1] = x[1];
    output[62] = x[1];
    output[2] = x[1];
    output[61] = x[1];
    output[3] = x[0];
    output[60] = x[0];
    output[4] = x[0];
    output[59] = x[0];
    output[5] = x[1];
    output[58] = x[1];
    output[6] = x[1];
    output[57] = x[1];
    output[7] = x[0];
    output[56] = x[0];
    output[8] = x[0];
    output[55] = x[0];
    output[9] = x[1];
    output[54] = x[1];
    output[10] = x[1];
    output[53] = x[1];
    output[11] = x[0];
    output[52] = x[0];
    output[12] = x[0];
    output[51] = x[0];
    output[13] = x[1];
    output[50] = x[1];
    output[14] = x[1];
    output[49] = x[1];
    output[15] = x[0];
    output[48] = x[0];
    output[16] = x[0];
    output[47] = x[0];
    output[17] = x[1];
    output[46] = x[1];
    output[18] = x[1];
    output[45] = x[1];
    output[19] = x[0];
    output[44] = x[0];
    output[20] = x[0];
    output[43] = x[0];
    output[21] = x[1];
    output[42] = x[1];
    output[22] = x[1];
    output[41] = x[1];
    output[23] = x[0];
    output[40] = x[0];
    output[24] = x[0];
    output[39] = x[0];
    output[25] = x[1];
    output[38] = x[1];
    output[26] = x[1];
    output[37] = x[1];
    output[27] = x[0];
    output[36] = x[0];
    output[28] = x[0];
    output[35] = x[0];
    output[29] = x[1];
    output[34] = x[1];
    output[30] = x[1];
    output[33] = x[1];
    output[31] = x[0];
    output[32] = x[0];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct64_low1_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m256i`), `output` (>= 64 `__m256i`).
    let input_v: [__m256i; 1] = core::ptr::read(input as *const [__m256i; 1]);
    idct64_low1_avx2_core(&input_v, &mut *(output as *mut [__m256i; 64]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_low8_avx2_core(input: &[__m256i; 8], output: &mut [__m256i; 64]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_m04_p60: __m256i = pair_set_w16_epi16(-cospi[4] as i16, cospi[60] as i16);
    let cospi_p60_p04: __m256i = pair_set_w16_epi16(cospi[60] as i16, cospi[4] as i16);
    let cospi_m36_p28: __m256i = pair_set_w16_epi16(-cospi[36] as i16, cospi[28] as i16);
    let cospi_m28_m36: __m256i = pair_set_w16_epi16(-cospi[28] as i16, -cospi[36] as i16);
    let cospi_m20_p44: __m256i = pair_set_w16_epi16(-cospi[20] as i16, cospi[44] as i16);
    let cospi_p44_p20: __m256i = pair_set_w16_epi16(cospi[44] as i16, cospi[20] as i16);
    let cospi_m52_p12: __m256i = pair_set_w16_epi16(-cospi[52] as i16, cospi[12] as i16);
    let cospi_m12_m52: __m256i = pair_set_w16_epi16(-cospi[12] as i16, -cospi[52] as i16);
    let cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    let cospi_m24_m40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, -cospi[40] as i16);
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    // stage 1
    let mut x: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    x[0] = input[0];
    x[8] = input[4];
    x[16] = input[2];
    x[24] = input[6];
    x[32] = input[1];
    x[40] = input[5];
    x[48] = input[3];
    x[56] = input[7];
    // stage 2
    btf_16_w16_0_avx2!(cospi[63], cospi[1], x[32], x[32], x[63]);
    btf_16_w16_0_avx2!(-cospi[57], cospi[7], x[56], x[39], x[56]);
    btf_16_w16_0_avx2!(cospi[59], cospi[5], x[40], x[40], x[55]);
    btf_16_w16_0_avx2!(-cospi[61], cospi[3], x[48], x[47], x[48]);
    // stage 3
    btf_16_w16_0_avx2!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_w16_0_avx2!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    x[33] = x[32];
    x[38] = x[39];
    x[41] = x[40];
    x[46] = x[47];
    x[49] = x[48];
    x[54] = x[55];
    x[57] = x[56];
    x[62] = x[63];
    // stage 4
    btf_16_w16_0_avx2!(cospi[60], cospi[4], x[8], x[8], x[15]);
    x[17] = x[16];
    x[22] = x[23];
    x[25] = x[24];
    x[30] = x[31];
    (x[33], x[62]) =
        btf_16_w16_avx2_val(cospi_m04_p60, cospi_p60_p04, x[33], x[62], _r, INV_COS_BIT);
    (x[38], x[57]) =
        btf_16_w16_avx2_val(cospi_m28_m36, cospi_m36_p28, x[38], x[57], _r, INV_COS_BIT);
    (x[41], x[54]) =
        btf_16_w16_avx2_val(cospi_m20_p44, cospi_p44_p20, x[41], x[54], _r, INV_COS_BIT);
    (x[46], x[49]) =
        btf_16_w16_avx2_val(cospi_m12_m52, cospi_m52_p12, x[46], x[49], _r, INV_COS_BIT);
    // stage 5
    x[9] = x[8];
    x[14] = x[15];
    (x[17], x[30]) =
        btf_16_w16_avx2_val(cospi_m08_p56, cospi_p56_p08, x[17], x[30], _r, INV_COS_BIT);
    (x[22], x[25]) =
        btf_16_w16_avx2_val(cospi_m24_m40, cospi_m40_p24, x[22], x[25], _r, INV_COS_BIT);
    x[35] = x[32];
    x[34] = x[33];
    x[36] = x[39];
    x[37] = x[38];
    x[43] = x[40];
    x[42] = x[41];
    x[44] = x[47];
    x[45] = x[46];
    x[51] = x[48];
    x[50] = x[49];
    x[52] = x[55];
    x[53] = x[54];
    x[59] = x[56];
    x[58] = x[57];
    x[60] = x[63];
    x[61] = x[62];
    // stage 6
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x[0], x[0], x[1]);
    (x[9], x[14]) = btf_16_w16_avx2_val(cospi_m16_p48, cospi_p48_p16, x[9], x[14], _r, INV_COS_BIT);
    x[19] = x[16];
    x[18] = x[17];
    x[20] = x[23];
    x[21] = x[22];
    x[27] = x[24];
    x[26] = x[25];
    x[28] = x[31];
    x[29] = x[30];
    idct64_stage6_high32_avx2_core(
        (&mut x[..62]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 7
    x[3] = x[0];
    x[2] = x[1];
    x[11] = x[8];
    x[10] = x[9];
    x[12] = x[15];
    x[13] = x[14];
    idct64_stage7_high48_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    // stage 8
    x[7] = x[0];
    x[6] = x[1];
    x[5] = x[2];
    x[4] = x[3];
    (x[10], x[13]) =
        btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[10], x[13], _r, INV_COS_BIT);
    (x[11], x[12]) =
        btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[11], x[12], _r, INV_COS_BIT);
    idct64_stage8_high48_avx2_core(
        (&mut x[..60]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct64_stage9_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    idct64_stage10_avx2_core(
        (&mut x[..56]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct64_stage11_avx2_core(output, &x);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct64_low8_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m256i`), `output` (>= 64 `__m256i`).
    let input_v: [__m256i; 8] = core::ptr::read(input as *const [__m256i; 8]);
    idct64_low8_avx2_core(&input_v, &mut *(output as *mut [__m256i; 64]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_low16_avx2_core(input: &[__m256i; 16], output: &mut [__m256i; 64]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    // stage 1
    let mut x: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    x[0] = input[0];
    x[4] = input[8];
    x[8] = input[4];
    x[12] = input[12];
    x[16] = input[2];
    x[20] = input[10];
    x[24] = input[6];
    x[28] = input[14];
    x[32] = input[1];
    x[36] = input[9];
    x[40] = input[5];
    x[44] = input[13];
    x[48] = input[3];
    x[52] = input[11];
    x[56] = input[7];
    x[60] = input[15];
    // stage 2
    btf_16_w16_0_avx2!(cospi[63], cospi[1], x[32], x[32], x[63]);
    btf_16_w16_0_avx2!(-cospi[49], cospi[15], x[60], x[35], x[60]);
    btf_16_w16_0_avx2!(cospi[55], cospi[9], x[36], x[36], x[59]);
    btf_16_w16_0_avx2!(-cospi[57], cospi[7], x[56], x[39], x[56]);
    btf_16_w16_0_avx2!(cospi[59], cospi[5], x[40], x[40], x[55]);
    btf_16_w16_0_avx2!(-cospi[53], cospi[11], x[52], x[43], x[52]);
    btf_16_w16_0_avx2!(cospi[51], cospi[13], x[44], x[44], x[51]);
    btf_16_w16_0_avx2!(-cospi[61], cospi[3], x[48], x[47], x[48]);
    // stage 3
    btf_16_w16_0_avx2!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_w16_0_avx2!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_w16_0_avx2!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_w16_0_avx2!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    x[33] = x[32];
    x[34] = x[35];
    x[37] = x[36];
    x[38] = x[39];
    x[41] = x[40];
    x[42] = x[43];
    x[45] = x[44];
    x[46] = x[47];
    x[49] = x[48];
    x[50] = x[51];
    x[53] = x[52];
    x[54] = x[55];
    x[57] = x[56];
    x[58] = x[59];
    x[61] = x[60];
    x[62] = x[63];
    // stage 4
    btf_16_w16_0_avx2!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_w16_0_avx2!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    x[17] = x[16];
    x[18] = x[19];
    x[21] = x[20];
    x[22] = x[23];
    x[25] = x[24];
    x[26] = x[27];
    x[29] = x[28];
    x[30] = x[31];
    idct64_stage4_high32_avx2_core(
        (&mut x[..63]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 5
    btf_16_w16_0_avx2!(cospi[56], cospi[8], x[4], x[4], x[7]);
    x[9] = x[8];
    x[10] = x[11];
    x[13] = x[12];
    x[14] = x[15];
    idct64_stage5_high48_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    // stage 6
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x[0], x[0], x[1]);
    x[5] = x[4];
    x[6] = x[7];
    (x[9], x[14]) = btf_16_w16_avx2_val(cospi_m16_p48, cospi_p48_p16, x[9], x[14], _r, INV_COS_BIT);
    (x[10], x[13]) =
        btf_16_w16_avx2_val(cospi_m48_m16, cospi_m16_p48, x[10], x[13], _r, INV_COS_BIT);
    idct64_stage6_high48_avx2_core(
        (&mut x[..62]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 7
    x[3] = x[0];
    x[2] = x[1];
    (x[5], x[6]) = btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[5], x[6], _r, INV_COS_BIT);
    (x[8], x[11]) = btf_16_adds_subs_avx2_val(x[8], x[11]);
    (x[9], x[10]) = btf_16_adds_subs_avx2_val(x[9], x[10]);
    (x[15], x[12]) = btf_16_adds_subs_avx2_val(x[15], x[12]);
    (x[14], x[13]) = btf_16_adds_subs_avx2_val(x[14], x[13]);
    idct64_stage7_high48_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    // stage 8
    (x[0], x[7]) = btf_16_adds_subs_avx2_val(x[0], x[7]);
    (x[1], x[6]) = btf_16_adds_subs_avx2_val(x[1], x[6]);
    (x[2], x[5]) = btf_16_adds_subs_avx2_val(x[2], x[5]);
    (x[3], x[4]) = btf_16_adds_subs_avx2_val(x[3], x[4]);
    (x[10], x[13]) =
        btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[10], x[13], _r, INV_COS_BIT);
    (x[11], x[12]) =
        btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[11], x[12], _r, INV_COS_BIT);
    idct64_stage8_high48_avx2_core(
        (&mut x[..60]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct64_stage9_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    idct64_stage10_avx2_core(
        (&mut x[..56]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct64_stage11_avx2_core(output, &x);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct64_low16_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m256i`), `output` (>= 64 `__m256i`).
    let input_v: [__m256i; 16] = core::ptr::read(input as *const [__m256i; 16]);
    idct64_low16_avx2_core(&input_v, &mut *(output as *mut [__m256i; 64]));
}

#[inline]
#[target_feature(enable = "avx2")]
fn idct64_low32_avx2_core(input: &[__m256i; 32], output: &mut [__m256i; 64]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let _r: __m256i = _mm256_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    let cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    // stage 1
    let mut x: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    x[0] = input[0];
    x[2] = input[16];
    x[4] = input[8];
    x[6] = input[24];
    x[8] = input[4];
    x[10] = input[20];
    x[12] = input[12];
    x[14] = input[28];
    x[16] = input[2];
    x[18] = input[18];
    x[20] = input[10];
    x[22] = input[26];
    x[24] = input[6];
    x[26] = input[22];
    x[28] = input[14];
    x[30] = input[30];
    x[32] = input[1];
    x[34] = input[17];
    x[36] = input[9];
    x[38] = input[25];
    x[40] = input[5];
    x[42] = input[21];
    x[44] = input[13];
    x[46] = input[29];
    x[48] = input[3];
    x[50] = input[19];
    x[52] = input[11];
    x[54] = input[27];
    x[56] = input[7];
    x[58] = input[23];
    x[60] = input[15];
    x[62] = input[31];
    // stage 2
    btf_16_w16_0_avx2!(cospi[63], cospi[1], x[32], x[32], x[63]);
    btf_16_w16_0_avx2!(-cospi[33], cospi[31], x[62], x[33], x[62]);
    btf_16_w16_0_avx2!(cospi[47], cospi[17], x[34], x[34], x[61]);
    btf_16_w16_0_avx2!(-cospi[49], cospi[15], x[60], x[35], x[60]);
    btf_16_w16_0_avx2!(cospi[55], cospi[9], x[36], x[36], x[59]);
    btf_16_w16_0_avx2!(-cospi[41], cospi[23], x[58], x[37], x[58]);
    btf_16_w16_0_avx2!(cospi[39], cospi[25], x[38], x[38], x[57]);
    btf_16_w16_0_avx2!(-cospi[57], cospi[7], x[56], x[39], x[56]);
    btf_16_w16_0_avx2!(cospi[59], cospi[5], x[40], x[40], x[55]);
    btf_16_w16_0_avx2!(-cospi[37], cospi[27], x[54], x[41], x[54]);
    btf_16_w16_0_avx2!(cospi[43], cospi[21], x[42], x[42], x[53]);
    btf_16_w16_0_avx2!(-cospi[53], cospi[11], x[52], x[43], x[52]);
    btf_16_w16_0_avx2!(cospi[51], cospi[13], x[44], x[44], x[51]);
    btf_16_w16_0_avx2!(-cospi[45], cospi[19], x[50], x[45], x[50]);
    btf_16_w16_0_avx2!(cospi[35], cospi[29], x[46], x[46], x[49]);
    btf_16_w16_0_avx2!(-cospi[61], cospi[3], x[48], x[47], x[48]);
    // stage 3
    btf_16_w16_0_avx2!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_w16_0_avx2!(-cospi[34], cospi[30], x[30], x[17], x[30]);
    btf_16_w16_0_avx2!(cospi[46], cospi[18], x[18], x[18], x[29]);
    btf_16_w16_0_avx2!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_w16_0_avx2!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_w16_0_avx2!(-cospi[42], cospi[22], x[26], x[21], x[26]);
    btf_16_w16_0_avx2!(cospi[38], cospi[26], x[22], x[22], x[25]);
    btf_16_w16_0_avx2!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    (x[32], x[33]) = btf_16_adds_subs_avx2_val(x[32], x[33]);
    (x[35], x[34]) = btf_16_adds_subs_avx2_val(x[35], x[34]);
    (x[36], x[37]) = btf_16_adds_subs_avx2_val(x[36], x[37]);
    (x[39], x[38]) = btf_16_adds_subs_avx2_val(x[39], x[38]);
    (x[40], x[41]) = btf_16_adds_subs_avx2_val(x[40], x[41]);
    (x[43], x[42]) = btf_16_adds_subs_avx2_val(x[43], x[42]);
    (x[44], x[45]) = btf_16_adds_subs_avx2_val(x[44], x[45]);
    (x[47], x[46]) = btf_16_adds_subs_avx2_val(x[47], x[46]);
    (x[48], x[49]) = btf_16_adds_subs_avx2_val(x[48], x[49]);
    (x[51], x[50]) = btf_16_adds_subs_avx2_val(x[51], x[50]);
    (x[52], x[53]) = btf_16_adds_subs_avx2_val(x[52], x[53]);
    (x[55], x[54]) = btf_16_adds_subs_avx2_val(x[55], x[54]);
    (x[56], x[57]) = btf_16_adds_subs_avx2_val(x[56], x[57]);
    (x[59], x[58]) = btf_16_adds_subs_avx2_val(x[59], x[58]);
    (x[60], x[61]) = btf_16_adds_subs_avx2_val(x[60], x[61]);
    (x[63], x[62]) = btf_16_adds_subs_avx2_val(x[63], x[62]);
    // stage 4
    btf_16_w16_0_avx2!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_w16_0_avx2!(-cospi[36], cospi[28], x[14], x[9], x[14]);
    btf_16_w16_0_avx2!(cospi[44], cospi[20], x[10], x[10], x[13]);
    btf_16_w16_0_avx2!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    (x[16], x[17]) = btf_16_adds_subs_avx2_val(x[16], x[17]);
    (x[19], x[18]) = btf_16_adds_subs_avx2_val(x[19], x[18]);
    (x[20], x[21]) = btf_16_adds_subs_avx2_val(x[20], x[21]);
    (x[23], x[22]) = btf_16_adds_subs_avx2_val(x[23], x[22]);
    (x[24], x[25]) = btf_16_adds_subs_avx2_val(x[24], x[25]);
    (x[27], x[26]) = btf_16_adds_subs_avx2_val(x[27], x[26]);
    (x[28], x[29]) = btf_16_adds_subs_avx2_val(x[28], x[29]);
    (x[31], x[30]) = btf_16_adds_subs_avx2_val(x[31], x[30]);
    idct64_stage4_high32_avx2_core(
        (&mut x[..63]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 5
    btf_16_w16_0_avx2!(cospi[56], cospi[8], x[4], x[4], x[7]);
    btf_16_w16_0_avx2!(-cospi[40], cospi[24], x[6], x[5], x[6]);
    (x[8], x[9]) = btf_16_adds_subs_avx2_val(x[8], x[9]);
    (x[11], x[10]) = btf_16_adds_subs_avx2_val(x[11], x[10]);
    (x[12], x[13]) = btf_16_adds_subs_avx2_val(x[12], x[13]);
    (x[15], x[14]) = btf_16_adds_subs_avx2_val(x[15], x[14]);
    idct64_stage5_high48_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    // stage 6
    btf_16_w16_0_avx2!(cospi[32], cospi[32], x[0], x[0], x[1]);
    btf_16_w16_0_avx2!(cospi[48], cospi[16], x[2], x[2], x[3]);
    (x[4], x[5]) = btf_16_adds_subs_avx2_val(x[4], x[5]);
    (x[7], x[6]) = btf_16_adds_subs_avx2_val(x[7], x[6]);
    (x[9], x[14]) = btf_16_w16_avx2_val(cospi_m16_p48, cospi_p48_p16, x[9], x[14], _r, INV_COS_BIT);
    (x[10], x[13]) =
        btf_16_w16_avx2_val(cospi_m48_m16, cospi_m16_p48, x[10], x[13], _r, INV_COS_BIT);
    idct64_stage6_high48_avx2_core(
        (&mut x[..62]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 7
    (x[0], x[3]) = btf_16_adds_subs_avx2_val(x[0], x[3]);
    (x[1], x[2]) = btf_16_adds_subs_avx2_val(x[1], x[2]);
    (x[5], x[6]) = btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[5], x[6], _r, INV_COS_BIT);
    (x[8], x[11]) = btf_16_adds_subs_avx2_val(x[8], x[11]);
    (x[9], x[10]) = btf_16_adds_subs_avx2_val(x[9], x[10]);
    (x[15], x[12]) = btf_16_adds_subs_avx2_val(x[15], x[12]);
    (x[14], x[13]) = btf_16_adds_subs_avx2_val(x[14], x[13]);
    idct64_stage7_high48_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    // stage 8
    (x[0], x[7]) = btf_16_adds_subs_avx2_val(x[0], x[7]);
    (x[1], x[6]) = btf_16_adds_subs_avx2_val(x[1], x[6]);
    (x[2], x[5]) = btf_16_adds_subs_avx2_val(x[2], x[5]);
    (x[3], x[4]) = btf_16_adds_subs_avx2_val(x[3], x[4]);
    (x[10], x[13]) =
        btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[10], x[13], _r, INV_COS_BIT);
    (x[11], x[12]) =
        btf_16_w16_avx2_val(cospi_m32_p32, cospi_p32_p32, x[11], x[12], _r, INV_COS_BIT);
    idct64_stage8_high48_avx2_core(
        (&mut x[..60]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    // stage 9~11
    idct64_stage9_avx2_core(&mut x, cospi, _r, INV_COS_BIT as i8);
    idct64_stage10_avx2_core(
        (&mut x[..56]).try_into().unwrap(),
        cospi,
        _r,
        INV_COS_BIT as i8,
    );
    idct64_stage11_avx2_core(output, &x);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn idct64_low32_avx2(input: *const __m256i, output: *mut __m256i) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 32 `__m256i`), `output` (>= 64 `__m256i`).
    let input_v: [__m256i; 32] = core::ptr::read(input as *const [__m256i; 32]);
    idct64_low32_avx2_core(&input_v, &mut *(output as *mut [__m256i; 64]));
}

// 1D functions process 16 pixels at one time.
static lowbd_txfm_all_1d_zeros_w16_arr: [[[transform_1d_avx2; 4]; (ITX_TYPES_1D) as usize];
    (TX_SIZES) as usize] = [
    [
        [None, None, None, None],
        [None, None, None, None],
        [None, None, None, None],
    ],
    [
        [None, None, None, None],
        [None, None, None, None],
        [None, None, None, None],
    ],
    [
        [
            Some(idct16_low1_avx2),
            Some(idct16_low8_avx2),
            Some(idct16_avx2),
            None,
        ],
        [
            Some(iadst16_low1_avx2),
            Some(iadst16_low8_avx2),
            Some(iadst16_avx2),
            None,
        ],
        [None, None, None, None],
    ],
    [
        [
            Some(idct32_low1_avx2),
            Some(idct32_low8_avx2),
            Some(idct32_low16_avx2),
            Some(idct32_avx2),
        ],
        [None, None, None, None],
        [None, None, None, None],
    ],
    [
        [
            Some(idct64_low1_avx2),
            Some(idct64_low8_avx2),
            Some(idct64_low16_avx2),
            Some(idct64_low32_avx2),
        ],
        [None, None, None, None],
        [None, None, None, None],
    ],
];

// only process w >= 16 h >= 16
#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_inv_txfm2d_add_no_identity_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, transform_1d_avx2, isize, isize),
    _F2: Fn(usize, isize) -> __m256i,
    _F3: Fn(usize, isize, __m256i),
>(
    (_op0, tx_type): (_F0, u8),
    (_op3, tx_size, stride, eob): (_F1, u8, i32, i32),
    (_op4, _op5): (_F2, _F3),
    _op1: impl Fn(isize, i32, i32),
    _op2: impl Fn(isize, isize, i32),
    _op6: impl Fn(isize, &mut [__m256i], isize, i32),
    _op7: impl Fn(&[__m256i], isize, isize),
    _op8: impl Fn(isize, isize),
    _op12: impl Fn(isize, isize, i32, i32, i32),
) {
    let mut eobx: i32 = 0;
    let mut eoby: i32 = 0;
    {
        let (_ex, _ey) =
            crate::simd::av1__common__x86__av1_inv_txfm_ssse3::get_eobx_eoby_scan_default_val(
                tx_size, eob,
            );
        eobx = _ex;
        eoby = _ey;
    };
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let buf_size_w_div16: i32 = txfm_size_col >> 4;
    let buf_size_nonzero_w: i32 = ((eobx + 16) >> 4) << 4;
    let buf_size_nonzero_h_div16: i32 = (eoby + 16) >> 4;
    let input_stride: i32 = AOMMIN(32, txfm_size_row);
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    let fun_idx_x: i32 = lowbd_txfm_all_1d_zeros_idx[eobx as usize];
    let fun_idx_y: i32 = lowbd_txfm_all_1d_zeros_idx[eoby as usize];
    let row_txfm: transform_1d_avx2 = lowbd_txfm_all_1d_zeros_w16_arr[txw_idx as usize]
        [hitx_1d_tab[tx_type as usize] as usize][fun_idx_x as usize];
    let col_txfm: transform_1d_avx2 = lowbd_txfm_all_1d_zeros_w16_arr[txh_idx as usize]
        [vitx_1d_tab[tx_type as usize] as usize][fun_idx_y as usize];
    debug_assert!(!col_txfm.is_none());
    debug_assert!(!row_txfm.is_none());
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    let scale0: __m256i = _mm256_set1_epi16((1 << (15 + _op0(_shift_ti, shift) as i32)) as i16);
    for i in 0..buf_size_nonzero_h_div16 {
        _op1((16 * i) as isize, input_stride, buf_size_nonzero_w);
        if rect_type == 1 || rect_type == -1 {
            _op2(0_isize, 0_isize, buf_size_nonzero_w);
        } // rect special code
        _op3(0, row_txfm, 0_isize, 0_isize);
        for j in 0..txfm_size_col {
            _op5(
                0,
                j as isize,
                _mm256_mulhrs_epi16(_op4(0, j as isize), scale0),
            );
        }
        let mut buf1_cur: isize = (i << 4) as isize;
        if lr_flip != 0 {
            for j in 0..buf_size_w_div16 {
                let mut temp: [__m256i; 16] = [_mm256_setzero_si256(); 16];
                _op6((16 * j) as isize, &mut temp[..], 0_isize, 16);
                let mut offset: i32 = txfm_size_row * (buf_size_w_div16 - 1 - j);
                _op7(&temp[..], 0_isize, buf1_cur + (offset as isize));
            }
        } else {
            for j in 0..buf_size_w_div16 {
                _op8((16 * j) as isize, buf1_cur + ((txfm_size_row * j) as isize));
            }
        }
    }
    let scale1: __m256i =
        _mm256_set1_epi16((1 << (15 + _op0(_shift_ti, shift + 1_isize) as i32)) as i16);
    for i in 0..buf_size_w_div16 {
        let mut buf1_cur: isize = (i * txfm_size_row) as isize;
        _op3(1, col_txfm, buf1_cur, buf1_cur);
        for j in 0..txfm_size_row {
            _op5(
                1,
                buf1_cur + (j as isize),
                _mm256_mulhrs_epi16(_op4(1, buf1_cur + (j as isize)), scale1),
            );
        }
    }
    for i in 0..buf_size_w_div16 {
        _op12(
            (i * txfm_size_row) as isize,
            (16 * i) as isize,
            stride,
            ud_flip,
            txfm_size_row,
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_inv_txfm2d_add_no_identity_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_no_identity_avx2`.
    let mut buf1 = [_mm256_setzero_si256(); (64 * 16) as usize];
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let (_p_buf1, _p_buf0) = (buf1.as_mut_ptr(), buf0.as_mut_ptr());
    lowbd_inv_txfm2d_add_no_identity_avx2_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_type),
        (_fn_tx2_n([_p_buf0, _p_buf1]), tx_size, stride, eob),
        (_rdm_n([_p_buf0, _p_buf1]), _wr_n([_p_buf0, _p_buf1])),
        |o0, a1, a3| unsafe {
            load_buffer_32bit_to_16bit_w16_avx2(input.offset(o0), a1, _p_buf0, a3)
        },
        |o0, o1, a2| unsafe {
            round_shift_avx2(_p_buf0.offset(o0) as *const _, _p_buf0.offset(o1), a2)
        },
        |o0, a1, o1, a2| unsafe {
            flip_buf_avx2(_p_buf0.offset(o0), a1.as_mut_ptr().offset(o1), a2)
        },
        |a0, o0, o1| unsafe {
            transpose_16bit_16x16_avx2(a0.as_ptr().offset(o0), _p_buf1.offset(o1))
        },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |o0, o1, a2, a3, a4| unsafe {
            lowbd_write_buffer_16xn_avx2(_p_buf1.offset(o0), output.offset(o1), a2, a3, a4)
        },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn iidentity_row_16xn_avx2_ref_body(
    (out, stride, shift, height, txw_idx, rect_type): (&mut [__m256i], i32, i32, i32, i32, i32),
    _op0: impl Fn(isize) -> __m256i,
) {
    let mut input_row: isize = 0_isize;
    let scale: __m256i = _mm256_set1_epi16(NewSqrt2list[txw_idx as usize] as i16);
    let _r: __m256i =
        _mm256_set1_epi16(((1 << (NewSqrt2Bits - 1)) + (1 << (NewSqrt2Bits - shift - 1))) as i16);
    let one: __m256i = _mm256_set1_epi16(1);
    let scale__r: __m256i = _mm256_unpacklo_epi16(scale, _r);
    if rect_type != 1 && rect_type != -1 {
        for i in 0..height {
            let src: __m256i = _op0(input_row);
            input_row = input_row + (stride as isize);
            let mut lo: __m256i = _mm256_unpacklo_epi16(src, one);
            let mut hi: __m256i = _mm256_unpackhi_epi16(src, one);
            lo = _mm256_madd_epi16(lo, scale__r);
            hi = _mm256_madd_epi16(hi, scale__r);
            lo = _mm256_sra_epi32(lo, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            hi = _mm256_sra_epi32(hi, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            out[i as usize] = _mm256_packs_epi32(lo, hi);
        }
    } else {
        let rect_scale: __m256i = _mm256_set1_epi16((NewInvSqrt2 << (15 - NewSqrt2Bits)) as i16);
        for i in 0..height {
            let mut src: __m256i = _op0(input_row);
            src = _mm256_mulhrs_epi16(src, rect_scale);
            input_row = input_row + (stride as isize);
            let mut lo: __m256i = _mm256_unpacklo_epi16(src, one);
            let mut hi: __m256i = _mm256_unpackhi_epi16(src, one);
            lo = _mm256_madd_epi16(lo, scale__r);
            hi = _mm256_madd_epi16(hi, scale__r);
            lo = _mm256_sra_epi32(lo, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            hi = _mm256_sra_epi32(hi, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            out[i as usize] = _mm256_packs_epi32(lo, hi);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn iidentity_row_16xn_avx2_ref(
    out: &mut [__m256i],
    input: *const i32,
    stride: i32,
    shift: i32,
    height: i32,
    txw_idx: i32,
    rect_type: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`) are valid for the region and alignment accessed by `iidentity_row_16xn_avx2_ref`.
    iidentity_row_16xn_avx2_ref_body(
        (out, stride, shift, height, txw_idx, rect_type),
        |o0| unsafe { load_32bit_to_16bit_w16_avx2(input.offset(o0)) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn iidentity_row_16xn_avx2(
    out: *mut __m256i,
    input: *const i32,
    stride: i32,
    shift: i32,
    height: i32,
    txw_idx: i32,
    rect_type: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`out`, `input`) are valid for the region and alignment accessed by `iidentity_row_16xn_avx2`.
    iidentity_row_16xn_avx2_ref(
        core::slice::from_raw_parts_mut(out, height as usize),
        input,
        stride,
        shift,
        height,
        txw_idx,
        rect_type,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn iidentity_col_16xn_avx2_body(
    (stride, shift, height, txh_idx): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(__m256i, isize),
) {
    let mut output: isize = 0;
    let scale: __m256i = _mm256_set1_epi16(NewSqrt2list[txh_idx as usize] as i16);
    let scale__r: __m256i = _mm256_set1_epi16((1 << (NewSqrt2Bits - 1)) as i16);
    let shift__r: __m256i = _mm256_set1_epi32(1 << (-shift - 1));
    let one: __m256i = _mm256_set1_epi16(1);
    let scale_coeff: __m256i = _mm256_unpacklo_epi16(scale, scale__r);
    for h in 0..height {
        let mut lo: __m256i = _mm256_unpacklo_epi16(_op0(h as isize), one);
        let mut hi: __m256i = _mm256_unpackhi_epi16(_op0(h as isize), one);
        lo = _mm256_madd_epi16(lo, scale_coeff);
        hi = _mm256_madd_epi16(hi, scale_coeff);
        lo = _mm256_srai_epi32::<{ NewSqrt2Bits }>(lo);
        hi = _mm256_srai_epi32::<{ NewSqrt2Bits }>(hi);
        lo = _mm256_add_epi32(lo, shift__r);
        hi = _mm256_add_epi32(hi, shift__r);
        lo = _mm256_sra_epi32(lo, _mm_cvtsi32_si128(-shift));
        hi = _mm256_sra_epi32(hi, _mm_cvtsi32_si128(-shift));
        let x: __m256i = _mm256_packs_epi32(lo, hi);
        _op1(x, output);
        output = output + (stride as isize);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_inv_txfm2d_add_idtx_avx2_body<_F0: Fn(usize, isize) -> i8, _F1: Fn(isize) -> __m256i>(
    (_op0, tx_size): (_F0, u8),
    (_op3, stride, eob): (_F1, i32, i32),
    _op1: impl Fn(isize, i32, i32, i32, i32, i32),
    _op2: impl Fn(isize, isize),
    _op4: impl Fn(__m256i, isize),
) {
    let _ = eob;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let col_max: i32 = AOMMIN(32, txfm_size_col);
    let row_max: i32 = AOMMIN(32, txfm_size_row);
    let input_stride: i32 = row_max;
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    for i in 0..(col_max >> 4) {
        for j in 0..(row_max >> 4) {
            _op1(
                ((j * 16) as isize) + ((i * 16 * input_stride) as isize),
                row_max,
                _op0(_shift_ti, shift) as i32,
                16,
                txw_idx,
                rect_type,
            );
            _op2(0_isize, 0_isize);
            iidentity_col_16xn_avx2_body(
                (stride, _op0(_shift_ti, shift + 1_isize) as i32, 16, txh_idx),
                &_op3,
                |a0, o1| {
                    _op4(
                        a0,
                        (((i * 16) as isize) + ((j * 16 * stride) as isize)) + o1,
                    )
                },
            );
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_inv_txfm2d_add_idtx_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_idtx_avx2`.
    let mut buf = [_mm256_setzero_si256(); 32];
    let _p_buf = buf.as_mut_ptr();
    lowbd_inv_txfm2d_add_idtx_avx2_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_size),
        (_rd(_p_buf.cast_const()), stride, eob),
        |o1, a2, a3, a4, a5, a6| unsafe {
            iidentity_row_16xn_avx2(_p_buf, input.offset(o1), a2, a3, a4, a5, a6)
        },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf.offset(o0) as *const _, _p_buf.offset(o1))
        },
        |a0, o1| unsafe { write_recon_w16_avx2(a0, output.offset(o1)) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_inv_txfm2d_add_h_identity_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize) -> __m256i,
    _F2: Fn(transform_1d_avx2, isize, isize),
>(
    (_op0, tx_type): (_F0, u8),
    (_op4, _op3, tx_size): (_F1, _F2, u8),
    (stride, eob): (i32, i32),
    _op1: impl Fn(isize, isize, i32, i32, i32, i32, i32),
    _op2: impl Fn(isize, isize),
    _op5: impl Fn(__m256i, isize),
) {
    let mut eobx: i32 = 0;
    let mut eoby: i32 = 0;
    {
        let (_ex, _ey) =
            crate::simd::av1__common__x86__av1_inv_txfm_ssse3::get_eobx_eoby_scan_h_identity_val(
                tx_size, eob,
            );
        eobx = _ex;
        eoby = _ey;
    };
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let txfm_size_row_notzero: i32 = AOMMIN(32, txfm_size_row);
    let input_stride: i32 = txfm_size_row_notzero;
    let buf_size_w_div16: i32 = (eobx + 16) >> 4;
    let buf_size_h_div16: i32 = (eoby + 16) >> 4;
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    let fun_idx_y: i32 = lowbd_txfm_all_1d_zeros_idx[eoby as usize];
    let col_txfm: transform_1d_avx2 = lowbd_txfm_all_1d_zeros_w16_arr[txh_idx as usize]
        [vitx_1d_tab[tx_type as usize] as usize][fun_idx_y as usize];
    debug_assert!(!col_txfm.is_none());
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    for i in 0..buf_size_w_div16 {
        for j in 0..buf_size_h_div16 {
            let mut buf0_cur: isize = (j * 16) as isize;
            let mut input_cur: isize = ((i * 16 * input_stride) as isize) + ((j * 16) as isize);
            _op1(
                buf0_cur,
                input_cur,
                input_stride,
                _op0(_shift_ti, shift) as i32,
                16,
                txw_idx,
                rect_type,
            );
            _op2(buf0_cur, buf0_cur);
        }
        _op3(col_txfm, 0_isize, 0_isize);
        let mut mshift: __m256i =
            _mm256_set1_epi16((1 << (15 + _op0(_shift_ti, shift + 1_isize) as i32)) as i16);
        let mut k: i32 = if ud_flip != 0 { txfm_size_row - 1 } else { 0 };
        let step: i32 = if ud_flip != 0 { -1 } else { 1 };
        {
            let mut j: i32 = 0;
            while j < txfm_size_row {
                let mut res: __m256i = _mm256_mulhrs_epi16(_op4(k as isize), mshift);
                _op5(res, ((i << 4) as isize) + ((j * stride) as isize));
                j += 1;
                k += step;
            }
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_inv_txfm2d_add_h_identity_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_h_identity_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let _p_buf0 = buf0.as_mut_ptr();
    lowbd_inv_txfm2d_add_h_identity_avx2_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_type),
        (_rd(_p_buf0.cast_const()), _fn_tx2(_p_buf0), tx_size),
        (stride, eob),
        |o0, o1, a2, a3, a4, a5, a6| unsafe {
            iidentity_row_16xn_avx2(_p_buf0.offset(o0), input.offset(o1), a2, a3, a4, a5, a6)
        },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf0.offset(o1))
        },
        |a0, o1| unsafe { write_recon_w16_avx2(a0, output.offset(o1)) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_inv_txfm2d_add_v_identity_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize) -> __m256i,
    _F2: Fn(transform_1d_avx2, isize, isize),
>(
    (_op3, tx_type): (_F0, u8),
    (_op8, _op2, tx_size): (_F1, _F2, u8),
    (stride, eob): (i32, i32),
    _op0: impl Fn(isize, i32, i32),
    _op1: impl Fn(isize, isize, i32),
    _op4: impl Fn(isize, i32, i32),
    _op5: impl Fn(isize, &mut [__m256i], isize, i32),
    _op6: impl Fn(&[__m256i], isize, isize),
    _op7: impl Fn(isize, isize),
    _op9: impl Fn(__m256i, isize),
) {
    let mut eobx: i32 = 0;
    let mut eoby: i32 = 0;
    {
        let (_ex, _ey) =
            crate::simd::av1__common__x86__av1_inv_txfm_ssse3::get_eobx_eoby_scan_v_identity_val(
                tx_size, eob,
            );
        eobx = _ex;
        eoby = _ey;
    };
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let buf_size_w_div16: i32 = txfm_size_col >> 4;
    let buf_size_h_div16: i32 = (eoby + 16) >> 4;
    let buf_size_nonzero_w: i32 = ((eobx + 8) >> 3) << 3;
    let input_stride: i32 = AOMMIN(32, txfm_size_row);
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    let fun_idx_x: i32 = lowbd_txfm_all_1d_zeros_idx[eobx as usize];
    let row_txfm: transform_1d_avx2 = lowbd_txfm_all_1d_zeros_w16_arr[txw_idx as usize]
        [hitx_1d_tab[tx_type as usize] as usize][fun_idx_x as usize];
    debug_assert!(!row_txfm.is_none());
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    for i in 0..buf_size_h_div16 {
        _op0((i * 16) as isize, input_stride, buf_size_nonzero_w);
        if rect_type == 1 || rect_type == -1 {
            _op1(0_isize, 0_isize, buf_size_nonzero_w);
        } // rect special code
        _op2(row_txfm, 0_isize, 0_isize);
        _op4(0_isize, txfm_size_col, _op3(_shift_ti, shift) as i32);
        let mut _buf1: isize = 0_isize;
        if lr_flip != 0 {
            for j in 0..buf_size_w_div16 {
                let mut temp: [__m256i; 16] = [_mm256_setzero_si256(); 16];
                _op5((16 * j) as isize, &mut temp[..], 0_isize, 16);
                _op6(
                    &temp[..],
                    0_isize,
                    _buf1 + ((16 * (buf_size_w_div16 - 1 - j)) as isize),
                );
            }
        } else {
            for j in 0..buf_size_w_div16 {
                _op7((16 * j) as isize, _buf1 + ((16 * j) as isize));
            }
        }
        for j in 0..buf_size_w_div16 {
            iidentity_col_16xn_avx2_body(
                (stride, _op3(_shift_ti, shift + 1_isize) as i32, 16, txh_idx),
                |o| _op8(((j * 16) as isize) + o),
                |a0, o1| {
                    _op9(
                        a0,
                        (((i * 16 * stride) as isize) + ((j * 16) as isize)) + o1,
                    )
                },
            );
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_inv_txfm2d_add_v_identity_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_v_identity_avx2`.
    let mut buf1 = [_mm256_setzero_si256(); 64];
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let (_p_buf1, _p_buf0) = (buf1.as_mut_ptr(), buf0.as_mut_ptr());
    lowbd_inv_txfm2d_add_v_identity_avx2_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_type),
        (_rd(_p_buf1.cast_const()), _fn_tx2(_p_buf0), tx_size),
        (stride, eob),
        |o0, a1, a3| unsafe {
            load_buffer_32bit_to_16bit_w16_avx2(input.offset(o0), a1, _p_buf0, a3)
        },
        |o0, o1, a2| unsafe {
            round_shift_avx2(_p_buf0.offset(o0) as *const _, _p_buf0.offset(o1), a2)
        },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, a1, o1, a2| unsafe {
            flip_buf_avx2(_p_buf0.offset(o0), a1.as_mut_ptr().offset(o1), a2)
        },
        |a0, o0, o1| unsafe {
            transpose_16bit_16x16_avx2(a0.as_ptr().offset(o0), _p_buf1.offset(o1))
        },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |a0, o1| unsafe { write_recon_w16_avx2(a0, output.offset(o1)) },
    );
}

static lowbd_txfm_all_1d_zeros_8x8_arr: [[transform_1d_ssse3; 2]; 2] = [
    [Some(av1_idct8_low1_ssse3), Some(av1_idct8_sse2)],
    [Some(av1_iadst8_low1_ssse3), Some(av1_iadst8_sse2)],
];

#[inline]
#[target_feature(enable = "avx2")]
fn load_buffer_avx2_ref_body(
    (stride, out): (i32, &mut [__m128i; 8]),
    _op0: impl Fn(isize) -> __m256i,
) {
    let a: __m256i = _op0(0_isize);
    let b: __m256i = _op0(((stride * 1) as isize) * 4_isize);
    let c: __m256i = _op0(((stride * 2) as isize) * 4_isize);
    let d: __m256i = _op0(((stride * 3) as isize) * 4_isize);
    let e: __m256i = _op0(((stride * 4) as isize) * 4_isize);
    let f: __m256i = _op0(((stride * 5) as isize) * 4_isize);
    let g: __m256i = _op0(((stride * 6) as isize) * 4_isize);
    let h: __m256i = _op0(((stride * 7) as isize) * 4_isize);
    // a0 a1 a2 a3 b0 b1 b2 b3 a4 a5 a6 a7 b4 b5 b6 b7
    let ab_16bit: __m256i = _mm256_packs_epi32(a, b);
    // c0 c1 c2 c3 d0 d1 d2 d3 c4 c5 c6 c7 d4 d5 d6 d7
    let cd_16bit: __m256i = _mm256_packs_epi32(c, d);
    // e0 e1 e2 e3 f0 f1 f2 f3 e4 e5 e6 e7 f4 f5 f6 f7
    let ef_16bit: __m256i = _mm256_packs_epi32(e, f);
    // g0 g1 g2 g3 h0 h1 h2 h3 g4 g5 g6 g7 h4 h5 h6 h7
    let gh_16bit: __m256i = _mm256_packs_epi32(g, h);
    // a0 a1 a2 a3 a4 a5 a6 a7 b0 b1 b2 b3 b4 b5 b6 b7
    let ab: __m256i = _mm256_permute4x64_epi64::<0xd8>(ab_16bit);
    // c0 c1 c2 c3 c4 c5 c6 c7 d0 d1 d2 d3 d4 d5 d6 d7
    let cd: __m256i = _mm256_permute4x64_epi64::<0xd8>(cd_16bit);
    // e0 e1 e2 e3 e4 e5 e6 e7 f0 f1 f2 f3 f4 f5 f6 f7
    let ef: __m256i = _mm256_permute4x64_epi64::<0xd8>(ef_16bit);
    // g0 g1 g2 g3 g4 g5 g6 g7 h0 h1 h2 h3 h4 h5 h6 h7
    let gh: __m256i = _mm256_permute4x64_epi64::<0xd8>(gh_16bit);
    out[0] = _mm256_castsi256_si128(ab);
    out[1] = _mm256_extractf128_si256::<1>(ab);
    out[2] = _mm256_castsi256_si128(cd);
    out[3] = _mm256_extractf128_si256::<1>(cd);
    out[4] = _mm256_castsi256_si128(ef);
    out[5] = _mm256_extractf128_si256::<1>(ef);
    out[6] = _mm256_castsi256_si128(gh);
    out[7] = _mm256_extractf128_si256::<1>(gh);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn load_buffer_avx2_ref(in_: *const i32, stride: i32, out: &mut [__m128i; 8]) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`in_`) are valid for the region and alignment accessed by `load_buffer_avx2_ref`.
    load_buffer_avx2_ref_body((stride, out), _rda_b(in_));
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_and_transpose_avx2_ref_body(
    (out, bit, lr_flip): (&mut [__m128i; 8], i32, i32),
    _op0: impl Fn(isize) -> __m128i,
) {
    let mut buf_temp: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let scale: __m256i = _mm256_set1_epi16((1 << (15 + bit)) as i16);
    let mut j: i32 = if lr_flip != 0 { 7 } else { 0 };
    let step: i32 = if lr_flip != 0 { -1 } else { 1 };
    // 70 71 72 73 74 75 76 77 | 30 31 32 33 34 35 36 37
    buf_temp[0] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + 4 * step) as isize),
    );
    j += step;
    // 60 61 62 63 64 65 66 67 | 20 21 22 23 24 25 26 27
    buf_temp[1] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + 4 * step) as isize),
    );
    j += step;
    // 50 51 52 53 54 55 56 57 | 10 11 12 13 14 15 16 17
    buf_temp[2] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + 4 * step) as isize),
    );
    j += step;
    // 40 41 42 43 44 45 46 47 | 00 01 02 03 04 05 06 07
    buf_temp[3] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + 4 * step) as isize),
    );
    // 70 71 72 73 74 75 76 77 | 30 31 32 33 34 35 36 37
    buf_temp[0] = _mm256_mulhrs_epi16(buf_temp[0], scale);
    // 60 61 62 63 64 65 66 67 | 20 21 22 23 24 25 26 27
    buf_temp[1] = _mm256_mulhrs_epi16(buf_temp[1], scale);
    // 50 51 52 53 54 55 56 57 | 10 11 12 13 14 15 16 17
    buf_temp[2] = _mm256_mulhrs_epi16(buf_temp[2], scale);
    // 40 41 42 43 44 45 46 47 | 00 01 02 03 04 05 06 07
    buf_temp[3] = _mm256_mulhrs_epi16(buf_temp[3], scale);
    // 70 60 71 61 72 62 73 63 | 30 20 31 21 32 22 33 23
    let unpcklo0: __m256i = _mm256_unpacklo_epi16(buf_temp[0], buf_temp[1]);
    // 74 64 75 65 76 66 77 67 | 34 24 35 25 36 26 37 27
    let unpckhi0: __m256i = _mm256_unpackhi_epi16(buf_temp[0], buf_temp[1]);
    // 50 40 51 41 52 42 53 43 | 10 00 11 01 12 02 13 03
    let unpcklo1: __m256i = _mm256_unpacklo_epi16(buf_temp[2], buf_temp[3]);
    // 54 44 55 45 56 46 57 47 | 14 04 15 05 16 06 17 07
    let unpckhi1: __m256i = _mm256_unpackhi_epi16(buf_temp[2], buf_temp[3]);
    // 70 60 50 40 71 61 51 41 | 30 20 10 00 31 21 11 01
    let unpcklo00: __m256i = _mm256_unpacklo_epi32(unpcklo0, unpcklo1);
    // 72 62 52 42 73 63 53 43 | 32 22 12 02 33 23 13 03
    let unpckhi00: __m256i = _mm256_unpackhi_epi32(unpcklo0, unpcklo1);
    // 74 64 54 44 75 65 55 45 | 34 24 14 04 35 25 15 05
    let unpcklo01: __m256i = _mm256_unpacklo_epi32(unpckhi0, unpckhi1);
    // 76 66 56 46 77 67 57 47 | 36 26 16 06 37 27 17 07
    let unpckhi01: __m256i = _mm256_unpackhi_epi32(unpckhi0, unpckhi1);
    // 70 60 50 40 30 20 10 00 | 71 61 51 41 31 21 11 01
    let reg_00: __m256i = _mm256_permute4x64_epi64::<0xd8>(unpcklo00);
    // 72 62 52 42 32 22 12 02 | 73 63 53 43 33 23 13 03
    let reg_01: __m256i = _mm256_permute4x64_epi64::<0xd8>(unpckhi00);
    // 74 64 54 44 34 24 14 04 | 75 65 55 45 35 25 15 05
    let reg_10: __m256i = _mm256_permute4x64_epi64::<0xd8>(unpcklo01);
    // 76 66 56 46 36 26 16 06 | 77 67 57 47 37 27 17 07
    let reg_11: __m256i = _mm256_permute4x64_epi64::<0xd8>(unpckhi01);
    // 70 60 50 40 30 20 10 00
    out[0] = _mm256_castsi256_si128(reg_00);
    // 71 61 51 41 31 21 11 01
    out[1] = _mm256_extracti128_si256::<1>(reg_00);
    // 72 62 52 42 32 22 12 02
    out[2] = _mm256_castsi256_si128(reg_01);
    // 73 63 53 43 33 23 13 03
    out[3] = _mm256_extracti128_si256::<1>(reg_01);
    // 74 64 54 44 34 24 14 04
    out[4] = _mm256_castsi256_si128(reg_10);
    // 75 65 55 45 35 25 15 05
    out[5] = _mm256_extracti128_si256::<1>(reg_10);
    // 76 66 56 46 36 26 16 06
    out[6] = _mm256_castsi256_si128(reg_11);
    // 77 67 57 47 37 27 17 07
    out[7] = _mm256_extracti128_si256::<1>(reg_11);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn round_and_transpose_avx2_ref(
    in_: *const __m128i,
    out: &mut [__m128i; 8],
    bit: i32,
    lr_flip: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`in_`) are valid for the region and alignment accessed by `round_and_transpose_avx2_ref`.
    round_and_transpose_avx2_ref_body((out, bit, lr_flip), _rd(in_));
}

#[inline]
#[target_feature(enable = "avx2")]
fn round_shift_lowbd_write_buffer_avx2_body(
    (bit, stride, flipud): (i32, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, i64),
) {
    let mut in_256: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let mut v_256: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    let mut j: i32 = if flipud != 0 { 7 } else { 0 };
    let step: i32 = if flipud != 0 { -1 } else { 1 };
    let scale: __m256i = _mm256_set1_epi16((1 << (15 + bit)) as i16);
    let zero: __m256i = _mm256_setzero_si256();
    // in[0], in[1]
    in_256[0] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + step) as isize),
    );
    j += 2 * step;
    // in[2], in[3]
    in_256[1] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + step) as isize),
    );
    j += 2 * step;
    // in[4], in[5]
    in_256[2] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + step) as isize),
    );
    j += 2 * step;
    // in[6], in[7]
    in_256[3] = _mm256_inserti128_si256::<1>(
        _mm256_castsi128_si256(_op0(j as isize)),
        _op0((j + step) as isize),
    );
    // i00 i01 i02 i03 i04 i05 i06 i07 i10 i11 i12 i13 i14 i15 i16 i17
    in_256[0] = _mm256_mulhrs_epi16(in_256[0], scale);
    // i20 i21 i22 i23 i24 i25 i26 i27 i30 i31 i32 i33 i34 i35 i36 i37
    in_256[1] = _mm256_mulhrs_epi16(in_256[1], scale);
    // i40 i41 i42 i43 i44 i45 i46 i47 i50 i51 i52 i53 i54 i55 i56 i57
    in_256[2] = _mm256_mulhrs_epi16(in_256[2], scale);
    // i60 i61 i62 i63 i64 i65 i66 i67 i70 i71 i72 i73 i74 i75 i76 i77
    in_256[3] = _mm256_mulhrs_epi16(in_256[3], scale);
    let v0: __m128i = _mm_cvtsi64_si128(_op1(0_isize));
    let v1: __m128i = _mm_cvtsi64_si128(_op1(stride as isize));
    let v2: __m128i = _mm_cvtsi64_si128(_op1((2 * stride) as isize));
    let v3: __m128i = _mm_cvtsi64_si128(_op1((3 * stride) as isize));
    let v4: __m128i = _mm_cvtsi64_si128(_op1((4 * stride) as isize));
    let v5: __m128i = _mm_cvtsi64_si128(_op1((5 * stride) as isize));
    let v6: __m128i = _mm_cvtsi64_si128(_op1((6 * stride) as isize));
    let v7: __m128i = _mm_cvtsi64_si128(_op1((7 * stride) as isize));
    v_256[0] = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(v0), v1);
    v_256[1] = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(v2), v3);
    v_256[2] = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(v4), v5);
    v_256[3] = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(v6), v7);
    let unpcklo0: __m256i = _mm256_unpacklo_epi8(v_256[0], zero);
    let unpcklo1: __m256i = _mm256_unpacklo_epi8(v_256[1], zero);
    let unpcklo2: __m256i = _mm256_unpacklo_epi8(v_256[2], zero);
    let unpcklo3: __m256i = _mm256_unpacklo_epi8(v_256[3], zero);
    // 00 01 10 11
    let x0: __m256i = _mm256_adds_epi16(in_256[0], unpcklo0);
    // 20 21 30 31
    let x1: __m256i = _mm256_adds_epi16(in_256[1], unpcklo1);
    // 40 41 50 51
    let x2: __m256i = _mm256_adds_epi16(in_256[2], unpcklo2);
    // 60 61 70 71
    let x3: __m256i = _mm256_adds_epi16(in_256[3], unpcklo3);
    // 00 01 20 21 10 11 30 31
    let res_0123: __m256i = _mm256_packus_epi16(x0, x1);
    // 40 41 60 61 50 51 70 71
    let res_4567: __m256i = _mm256_packus_epi16(x2, x3);
    // 00 01 20 21
    let res_02: __m128i = _mm256_castsi256_si128(res_0123);
    // 10 11 30 31
    let res_13: __m128i = _mm256_extracti128_si256::<1>(res_0123);
    // 40 41 60 61
    let res_46: __m128i = _mm256_castsi256_si128(res_4567);
    // 50 51 70 71
    let res_57: __m128i = _mm256_extracti128_si256::<1>(res_4567);
    // 00 01
    _op2(0_isize, _mm_cvtsi128_si64(res_02));
    // 10 11
    _op2(stride as isize, _mm_cvtsi128_si64(res_13));
    // 20 21
    _op2(
        (2 * stride) as isize,
        _mm_cvtsi128_si64(_mm_unpackhi_epi64(res_02, res_02)),
    );
    // 30 31
    _op2(
        (3 * stride) as isize,
        _mm_cvtsi128_si64(_mm_unpackhi_epi64(res_13, res_13)),
    );
    // 40 41
    _op2((4 * stride) as isize, _mm_cvtsi128_si64(res_46));
    // 50 51
    _op2((5 * stride) as isize, _mm_cvtsi128_si64(res_57));
    // 60 61
    _op2(
        (6 * stride) as isize,
        _mm_cvtsi128_si64(_mm_unpackhi_epi64(res_46, res_46)),
    );
    // 70 71
    _op2(
        (7 * stride) as isize,
        _mm_cvtsi128_si64(_mm_unpackhi_epi64(res_57, res_57)),
    );
}

// AVX2 implementation has the advantage when combined multiple operations
// together.
#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_inv_txfm2d_8x8_no_identity_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, transform_1d_ssse3, isize, isize),
    _F2: Fn(isize, i64),
    _F3: Fn(isize) -> __m128i,
    _F4: Fn(isize) -> i64,
>(
    (_op2, tx_type): (_F0, u8),
    (_op1, _op7, tx_size): (_F1, _F2, u8),
    (_op5, _op6): (_F3, _F4),
    (stride, eob): (i32, i32),
    _op0: impl Fn(isize, i32, isize),
    _op3: impl Fn(isize, isize, i32, i32),
) {
    let input_stride: i32 = 8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    debug_assert!((hitx_1d_tab[tx_type as usize] as i32) < 2);
    debug_assert!((vitx_1d_tab[tx_type as usize] as i32) < 2);
    let row_txfm: transform_1d_ssse3 = lowbd_txfm_all_1d_zeros_8x8_arr
        [hitx_1d_tab[tx_type as usize] as usize][(eob != 1) as i32 as usize];
    let col_txfm: transform_1d_ssse3 = lowbd_txfm_all_1d_zeros_8x8_arr
        [vitx_1d_tab[tx_type as usize] as usize][(eob != 1) as i32 as usize];
    debug_assert!(!col_txfm.is_none());
    debug_assert!(!row_txfm.is_none());
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    let mut buf0_cur: isize = 0_isize;
    _op0(0_isize, input_stride, buf0_cur);
    _op1(0, row_txfm, 0_isize, 0_isize);
    debug_assert!((_op2(_shift_ti, shift) as i32) < 0);
    let mut _buf1: isize = 0_isize;
    _op3(0_isize, _buf1, _op2(_shift_ti, shift) as i32, lr_flip);
    debug_assert!((_op2(_shift_ti, shift + 1_isize) as i32) < 0);
    _op1(1, col_txfm, 0_isize, 0_isize);
    round_shift_lowbd_write_buffer_avx2_body(
        (_op2(_shift_ti, shift + 1_isize) as i32, stride, ud_flip),
        &_op5,
        &_op6,
        &_op7,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_inv_txfm2d_8x8_no_identity_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_8x8_no_identity_avx2`.
    let (mut buf1, mut buf0) = ([_mm_setzero_si128(); 8], [_mm_setzero_si128(); 8]);
    let (_p_buf1, _p_buf0) = (buf1.as_mut_ptr(), buf0.as_mut_ptr());
    lowbd_inv_txfm2d_8x8_no_identity_avx2_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_type),
        (_fn_tx2_n([_p_buf0, _p_buf1]), _wru(output), tx_size),
        (_rd(_p_buf1.cast_const()), _rdu(output.cast_const())),
        (stride, eob),
        |o0, a1, o2| unsafe {
            load_buffer_avx2_ref(
                input.offset(o0),
                a1,
                &mut *(_p_buf0.offset(o2) as *mut [__m128i; 8]),
            )
        },
        |o0, o1, a2, a3| unsafe {
            round_and_transpose_avx2_ref(
                _p_buf0.offset(o0) as *const _,
                &mut *(_p_buf1.offset(o1) as *mut [__m128i; 8]),
                a2,
                a3,
            )
        },
    );
}

// AVX2 implementation of 8x8 inverse transform. Observed that coding AVX2 for
// tx_type with identity in either of the direction has no advantage.
#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_inv_txfm2d_add_8x8_avx2_body(
    (stride, tx_type, tx_size, eob): (i32, u8, u8, i32),
    _op0: impl Fn(i32, u8),
    _op1: impl Fn(i32, u8, u8, i32),
    _op2: impl Fn(i32, u8, u8, i32),
    _op3: impl Fn(i32, u8, u8, i32),
) {
    match tx_type as i32 {
        IDTX => {
            _op0(stride, tx_size);
        }
        V_DCT | V_ADST | V_FLIPADST => {
            _op1(stride, tx_type, tx_size, eob);
        }
        H_DCT | H_ADST | H_FLIPADST => {
            _op2(stride, tx_type, tx_size, eob);
        }
        _ => {
            _op3(stride, tx_type, tx_size, eob);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_inv_txfm2d_add_8x8_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_8x8_avx2`.
    lowbd_inv_txfm2d_add_8x8_avx2_body(
        (stride, tx_type, tx_size, eob),
        |a2, a3| unsafe { av1_lowbd_inv_txfm2d_add_idtx_ssse3(input, output, a2, a3) },
        |a2, a3, a4, a5| unsafe {
            av1_lowbd_inv_txfm2d_add_h_identity_ssse3(input, output, a2, a3, a4, a5)
        },
        |a2, a3, a4, a5| unsafe {
            av1_lowbd_inv_txfm2d_add_v_identity_ssse3(input, output, a2, a3, a4, a5)
        },
        |a2, a3, a4, a5| unsafe {
            lowbd_inv_txfm2d_8x8_no_identity_avx2(input, output, a2, a3, a4, a5)
        },
    );
}

// for 32x32,32x64,64x32,64x64,16x32,32x16,64x16,16x64
#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_inv_txfm2d_add_universe_avx2_body(
    (stride, tx_type, tx_size, eob): (i32, u8, u8, i32),
    _op0: impl Fn(i32, u8, u8, i32),
    _op1: impl Fn(i32, u8, i32),
    _op2: impl Fn(i32, u8, u8, i32),
    _op3: impl Fn(i32, u8, u8, i32),
    _op4: impl Fn(i32, u8, u8, i32),
) {
    let _ = eob;
    match tx_type as i32 {
        DCT_DCT | ADST_DCT | DCT_ADST | ADST_ADST | FLIPADST_DCT | DCT_FLIPADST
        | FLIPADST_FLIPADST | ADST_FLIPADST | FLIPADST_ADST => {
            // ADST in vertical, DCT in horizontal
            // DCT  in vertical, ADST in horizontal
            // ADST in both directions
            _op0(stride, tx_type, tx_size, eob);
        }
        IDTX => {
            _op1(stride, tx_size, eob);
        }
        V_DCT | V_ADST | V_FLIPADST => {
            _op2(stride, tx_type, tx_size, eob);
        }
        H_DCT | H_ADST | H_FLIPADST => {
            _op3(stride, tx_type, tx_size, eob);
        }
        _ => {
            _op4(stride, tx_type, tx_size, eob);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_inv_txfm2d_add_universe_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_universe_avx2`.
    lowbd_inv_txfm2d_add_universe_avx2_body(
        (stride, tx_type, tx_size, eob),
        |a2, a3, a4, a5| unsafe {
            lowbd_inv_txfm2d_add_no_identity_avx2(input, output, a2, a3, a4, a5)
        },
        |a2, a3, a4| unsafe { lowbd_inv_txfm2d_add_idtx_avx2(input, output, a2, a3, a4) },
        |a2, a3, a4, a5| unsafe {
            lowbd_inv_txfm2d_add_h_identity_avx2(input, output, a2, a3, a4, a5)
        },
        |a2, a3, a4, a5| unsafe {
            lowbd_inv_txfm2d_add_v_identity_avx2(input, output, a2, a3, a4, a5)
        },
        |a2, a3, a4, a5| unsafe { av1_lowbd_inv_txfm2d_add_ssse3(input, output, a2, a3, a4, a5) },
    );
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_lowbd_inv_txfm2d_add_avx2(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_lowbd_inv_txfm2d_add_avx2`.
    match tx_size as i32 {
        TX_4X4 | TX_4X8 | TX_8X4 | TX_8X16 | TX_16X8 | TX_4X16 | TX_16X4 | TX_8X32 | TX_32X8 => {
            av1_lowbd_inv_txfm2d_add_ssse3(input, output, stride, tx_type, tx_size, eob);
        }
        TX_8X8 => {
            lowbd_inv_txfm2d_add_8x8_avx2(input, output, stride, tx_type, tx_size, eob);
        }
        _ => {
            debug_assert!((tx_size as i32) < TX_SIZES_ALL);
            lowbd_inv_txfm2d_add_universe_avx2(input, output, stride, tx_type, tx_size, eob);
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_inv_txfm_add_avx2_body(
    stride: i32,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i32,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize) -> i32,
    _op4: impl Fn(i32, u8, u8, i32),
    _op5: impl Fn(i32),
) {
    let tx_type: u8 = _op0(0_isize);
    if !(_op1(0_isize) != 0) {
        _op4(stride, tx_type, _op2(0_isize), _op3(0_isize));
    } else {
        _op5(stride);
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_inv_txfm_add_avx2(
    dqcoeff: *const i32,
    dst: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`dqcoeff`, `dst`, `txfm_param`) are valid for the region and alignment accessed by `av1_inv_txfm_add_avx2`.
    av1_inv_txfm_add_avx2_body(
        stride,
        |o| unsafe { (*txfm_param.offset(o)).tx_type },
        |o| unsafe { (*txfm_param.offset(o)).lossless },
        |o| unsafe { (*txfm_param.offset(o)).tx_size },
        |o| unsafe { (*txfm_param.offset(o)).eob },
        |a2, a3, a4, a5| unsafe { av1_lowbd_inv_txfm2d_add_avx2(dqcoeff, dst, a2, a3, a4, a5) },
        |a2| unsafe { av1_inv_txfm_add_c(dqcoeff, dst, a2, txfm_param) },
    );
}
