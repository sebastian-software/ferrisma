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

// Translated from upstream/aom/av1/encoder/x86/av1_fwd_txfm_avx2.h and av1_fwd_txfm2d_avx2.c
// (ADR 0056, ADR 0058). Upstream compiles the .c file with -mavx2. The functions were
// transliterated with a typing-aware C-subset printer (not C2Rust) and
// reviewed against the C function by function: the same sequence of intrinsic
// and helper calls, constants and operators in order (ADR 0058).
// TRANSPOSE_8X8_AVX2() reads b0..b3 and writes c0..c3 of its caller; the Rust macro takes
// them as arguments, and its two call sites pass them by name.
//
// Translation notes:
// - Every function carries `avx2`, the flag upstream compiles the file with.
//   The RTCD specializations are exported under their upstream names.
// - Pointer and array parameters stay raw pointers; local arrays are Rust
//   arrays and start zeroed. DECLARE_ALIGNED arrays keep their alignment
//   through `Aligned16`/`Aligned32`.
// - C integer conversions are explicit (`as`); `assert` becomes
//   `debug_assert!`. Immediate operands become const generics; shift counts
//   that are run-time `int` values use the count-register intrinsics, which is
//   what GCC and Clang emit for a non-constant count.
// - Scalar accesses through cast pointers (`*(int *)p`) are unaligned reads
//   and writes, as x86 compilers emit them.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    unused_assignments,
    unused_mut,
    unused_parens
)]
#![allow(unused_variables, dead_code, clippy::all)]

use crate::aom_dsp::aom_dsp_common::AOMMIN;
use crate::av1::common::av1_txfm::{
    cospi_arr, cospi_slice, get_flip_cfg, get_rect_tx_log_ratio, get_txh_idx, get_txw_idx,
    sinpi_arr, sinpi_slice,
};
use crate::av1::common::common_data::{tx_size_high, tx_size_wide};
use crate::av1::encoder::av1_fwd_txfm2d::*;
use crate::av1::encoder::hybrid_fwd_txfm::av1_lowbd_fwd_txfm_c;
use crate::simd::aom_dsp__x86__intrapred_avx2::ptr_ops::*;
use crate::simd::aom_dsp__x86__transpose_sse2::*;
use crate::simd::aom_dsp__x86__txfm_common_avx2::*;
use crate::simd::aom_dsp__x86__txfm_common_sse2::*;
use crate::simd::av1__common__x86__av1_inv_txfm_avx2::{
    btf_16_adds_subs_avx2_val, btf_16_w16_avx2_val, btf_32_add_sub_avx2_val,
};
use crate::simd::av1__common__x86__av1_inv_txfm_ssse3::{
    NewInvSqrt2, NewSqrt2, NewSqrt2Bits, ADST_ADST, ADST_DCT, ADST_FLIPADST, DCT_ADST, DCT_DCT,
    DCT_FLIPADST, FLIPADST_ADST, FLIPADST_DCT, FLIPADST_FLIPADST, H_ADST, H_DCT, H_FLIPADST, IDTX,
    TX_16X16, TX_16X32, TX_16X4, TX_16X64, TX_16X8, TX_32X16, TX_32X32, TX_32X64, TX_32X8, TX_4X16,
    TX_4X4, TX_4X8, TX_64X16, TX_64X32, TX_64X64, TX_8X16, TX_8X32, TX_8X4, TX_8X8, TX_SIZES,
    TX_SIZES_ALL, TX_TYPES, V_ADST, V_DCT, V_FLIPADST,
};
use crate::simd::av1__common__x86__av1_txfm_sse2::*;
use crate::simd::av1__encoder__x86__av1_fwd_txfm_sse2::*;
use crate::simd::av1__encoder__x86__av1_txfm1d_sse4::*;
use crate::types::TxfmParam;
use core::arch::x86_64::*;

// av1/common/enums.h
type TX_SIZE = u8;
type TX_TYPE = u8;

type transform_1d_avx2 = Option<unsafe fn(*const __m256i, *mut __m256i, i8)>;
type FwdTxfm2dFunc = Option<unsafe fn(*const i16, *mut i32, i32, u8, i32)>;

// TRANSPOSE_8X8_AVX2() of av1_fwd_txfm2d_avx2.c: the C macro reads b0..b3 and
// writes c0..c3 of its caller.
macro_rules! TRANSPOSE_8X8_AVX2 {
    ($b0:expr, $b1:expr, $b2:expr, $b3:expr, $c0:expr, $c1:expr, $c2:expr, $c3:expr) => {{
        // aa0:    00 10 01 11  02 12 03 13 | 40 50 41 51  42 52 43 53
        // aa1:    04 14 05 15  06 16 07 17 | 44 54 45 55  46 56 47 57
        // aa2:    20 30 21 31  22 32 23 33 | 60 70 61 71  62 72 63 73
        // aa3:    24 34 25 35  26 36 27 37 | 64 74 65 75  66 76 67 77
        let aa0: __m256i = _mm256_unpacklo_epi16($b0, $b1);
        let aa1: __m256i = _mm256_unpackhi_epi16($b0, $b1);
        let aa2: __m256i = _mm256_unpacklo_epi16($b2, $b3);
        let aa3: __m256i = _mm256_unpackhi_epi16($b2, $b3);
        // Unpack 32 bit elements resulting in:
        // bb0: 00 10 20 30  01 11 21 31 | 40 50 60 70  41 51 61 71
        // bb1: 02 12 22 32  03 13 23 33 | 42 52 62 72  43 53 63 73
        // bb2: 04 14 24 34  05 15 25 35 | 44 54 64 74  45 55 65 75
        // bb2: 06 16 26 36  07 17 27 37 | 46 56 66 76  47 57 67 77
        let bb0: __m256i = _mm256_unpacklo_epi32(aa0, aa2);
        let bb1: __m256i = _mm256_unpackhi_epi32(aa0, aa2);
        let bb2: __m256i = _mm256_unpacklo_epi32(aa1, aa3);
        let bb3: __m256i = _mm256_unpackhi_epi32(aa1, aa3);
        // bb0: 00 10 20 30 40 50 60 70| 01 11 21 31 41 51 61 71
        // bb1: 02 12 22 32 42 52 62 72| 03 13 23 33 43 53 63 73
        // bb2: 04 14 24 34 44 54 64 74| 05 15 25 35 45 55 65 75
        // bb2: 06 16 26 36 46 56 66 76| 07 17 27 37 47 57 67 77
        $c0 = _mm256_permute4x64_epi64::<0xd8>(bb0);
        $c1 = _mm256_permute4x64_epi64::<0xd8>(bb1);
        $c2 = _mm256_permute4x64_epi64::<0xd8>(bb2);
        $c3 = _mm256_permute4x64_epi64::<0xd8>(bb3);
    }};
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type0_new_val(
    ww0: __m256i,
    ww1: __m256i,
    in0: __m256i,
    in1: __m256i,
    _r: __m256i,
    cos_bit: i32,
) -> (__m256i, __m256i) {
    let shift = _mm_cvtsi32_si128(cos_bit);
    let temp0 = _mm256_add_epi32(
        _mm256_add_epi32(_mm256_mullo_epi32(in0, ww0), _mm256_mullo_epi32(in1, ww1)),
        _r,
    );
    let temp1 = _mm256_add_epi32(
        _mm256_sub_epi32(_mm256_mullo_epi32(in0, ww1), _mm256_mullo_epi32(in1, ww0)),
        _r,
    );
    (
        _mm256_sra_epi32(temp0, shift),
        _mm256_sra_epi32(temp1, shift),
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type1_new_val(
    ww0: __m256i,
    ww1: __m256i,
    in0: __m256i,
    in1: __m256i,
    _r: __m256i,
    cos_bit: i32,
) -> (__m256i, __m256i) {
    let shift = _mm_cvtsi32_si128(cos_bit);
    let temp0 = _mm256_add_epi32(
        _mm256_add_epi32(_mm256_mullo_epi32(in0, ww0), _mm256_mullo_epi32(in1, ww1)),
        _r,
    );
    let temp1 = _mm256_add_epi32(
        _mm256_sub_epi32(_mm256_mullo_epi32(in1, ww0), _mm256_mullo_epi32(in0, ww1)),
        _r,
    );
    (
        _mm256_sra_epi32(temp0, shift),
        _mm256_sra_epi32(temp1, shift),
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type0_val(
    w0: i32,
    w1: i32,
    in0: __m256i,
    in1: __m256i,
    _r: __m256i,
    cos_bit: i32,
) -> (__m256i, __m256i) {
    btf_32_avx2_type0_new_val(
        _mm256_set1_epi32(w0),
        _mm256_set1_epi32(w1),
        in0,
        in1,
        _r,
        cos_bit,
    )
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type1_val(
    w0: i32,
    w1: i32,
    in0: __m256i,
    in1: __m256i,
    _r: __m256i,
    cos_bit: i32,
) -> (__m256i, __m256i) {
    btf_32_avx2_type1_new_val(
        _mm256_set1_epi32(w0),
        _mm256_set1_epi32(w1),
        in0,
        in1,
        _r,
        cos_bit,
    )
}

// av1/encoder/x86/av1_fwd_txfm_avx2.h

// out0 = in0*w0 + in1*w1
// out1 = -in1*w0 + in0*w1
#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type0_core(
    w0: i32,
    w1: i32,
    in0: &mut __m256i,
    in1: &mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    let mut _in0: __m256i = *in0;
    let mut _in1: __m256i = *in1;
    let ww0: __m256i = _mm256_set1_epi32(w0);
    let ww1: __m256i = _mm256_set1_epi32(w1);
    let in0_w0: __m256i = _mm256_mullo_epi32(_in0, ww0);
    let in1_w1: __m256i = _mm256_mullo_epi32(_in1, ww1);
    let mut temp0: __m256i = _mm256_add_epi32(in0_w0, in1_w1);
    temp0 = _mm256_add_epi32(temp0, _r);
    *in0 = _mm256_sra_epi32(temp0, _mm_cvtsi32_si128(cos_bit));
    let in0_w1: __m256i = _mm256_mullo_epi32(_in0, ww1);
    let in1_w0: __m256i = _mm256_mullo_epi32(_in1, ww0);
    let mut temp1: __m256i = _mm256_sub_epi32(in0_w1, in1_w0);
    temp1 = _mm256_add_epi32(temp1, _r);
    *in1 = _mm256_sra_epi32(temp1, _mm_cvtsi32_si128(cos_bit));
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_32_avx2_type0(
    w0: i32,
    w1: i32,
    in0: *mut __m256i,
    in1: *mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `in0` (valid `__m256i`), `in1` (valid `__m256i`).
    let (mut in0_v, mut in1_v) = (*in0, *in1);
    btf_32_avx2_type0_core(w0, w1, &mut in0_v, &mut in1_v, _r, cos_bit);
    (*in0, *in1) = (in0_v, in1_v);
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type1_core(
    w0: i32,
    w1: i32,
    in0: &mut __m256i,
    in1: &mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    let mut _in0: __m256i = *in0;
    let mut _in1: __m256i = *in1;
    let ww0: __m256i = _mm256_set1_epi32(w0);
    let ww1: __m256i = _mm256_set1_epi32(w1);
    let in0_w0: __m256i = _mm256_mullo_epi32(_in0, ww0);
    let in1_w1: __m256i = _mm256_mullo_epi32(_in1, ww1);
    let mut temp0: __m256i = _mm256_add_epi32(in0_w0, in1_w1);
    temp0 = _mm256_add_epi32(temp0, _r);
    *in0 = _mm256_sra_epi32(temp0, _mm_cvtsi32_si128(cos_bit));
    let in0_w1: __m256i = _mm256_mullo_epi32(_in0, ww1);
    let in1_w0: __m256i = _mm256_mullo_epi32(_in1, ww0);
    let mut temp1: __m256i = _mm256_sub_epi32(in1_w0, in0_w1);
    temp1 = _mm256_add_epi32(temp1, _r);
    *in1 = _mm256_sra_epi32(temp1, _mm_cvtsi32_si128(cos_bit));
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_32_avx2_type1(
    w0: i32,
    w1: i32,
    in0: *mut __m256i,
    in1: *mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `in0` (valid `__m256i`), `in1` (valid `__m256i`).
    let (mut in0_v, mut in1_v) = (*in0, *in1);
    btf_32_avx2_type1_core(w0, w1, &mut in0_v, &mut in1_v, _r, cos_bit);
    (*in0, *in1) = (in0_v, in1_v);
}

// out0 = in0*w0 + in1*w1
// out1 = -in1*w0 + in0*w1
#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type0_new_core(
    ww0: __m256i,
    ww1: __m256i,
    in0: &mut __m256i,
    in1: &mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    let mut _in0: __m256i = *in0;
    let mut _in1: __m256i = *in1;
    let in0_w0: __m256i = _mm256_mullo_epi32(_in0, ww0);
    let in1_w1: __m256i = _mm256_mullo_epi32(_in1, ww1);
    let mut temp0: __m256i = _mm256_add_epi32(in0_w0, in1_w1);
    temp0 = _mm256_add_epi32(temp0, _r);
    *in0 = _mm256_sra_epi32(temp0, _mm_cvtsi32_si128(cos_bit));
    let in0_w1: __m256i = _mm256_mullo_epi32(_in0, ww1);
    let in1_w0: __m256i = _mm256_mullo_epi32(_in1, ww0);
    let mut temp1: __m256i = _mm256_sub_epi32(in0_w1, in1_w0);
    temp1 = _mm256_add_epi32(temp1, _r);
    *in1 = _mm256_sra_epi32(temp1, _mm_cvtsi32_si128(cos_bit));
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_32_avx2_type0_new(
    ww0: __m256i,
    ww1: __m256i,
    in0: *mut __m256i,
    in1: *mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `in0` (valid `__m256i`), `in1` (valid `__m256i`).
    let (mut in0_v, mut in1_v) = (*in0, *in1);
    btf_32_avx2_type0_new_core(ww0, ww1, &mut in0_v, &mut in1_v, _r, cos_bit);
    (*in0, *in1) = (in0_v, in1_v);
}

// out0 = in0*w0 + in1*w1
// out1 = in1*w0 - in0*w1
#[inline]
#[target_feature(enable = "avx2")]
fn btf_32_avx2_type1_new_core(
    ww0: __m256i,
    ww1: __m256i,
    in0: &mut __m256i,
    in1: &mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    let mut _in0: __m256i = *in0;
    let mut _in1: __m256i = *in1;
    let in0_w0: __m256i = _mm256_mullo_epi32(_in0, ww0);
    let in1_w1: __m256i = _mm256_mullo_epi32(_in1, ww1);
    let mut temp0: __m256i = _mm256_add_epi32(in0_w0, in1_w1);
    temp0 = _mm256_add_epi32(temp0, _r);
    *in0 = _mm256_sra_epi32(temp0, _mm_cvtsi32_si128(cos_bit));
    let in0_w1: __m256i = _mm256_mullo_epi32(_in0, ww1);
    let in1_w0: __m256i = _mm256_mullo_epi32(_in1, ww0);
    let mut temp1: __m256i = _mm256_sub_epi32(in1_w0, in0_w1);
    temp1 = _mm256_add_epi32(temp1, _r);
    *in1 = _mm256_sra_epi32(temp1, _mm_cvtsi32_si128(cos_bit));
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn btf_32_avx2_type1_new(
    ww0: __m256i,
    ww1: __m256i,
    in0: *mut __m256i,
    in1: *mut __m256i,
    _r: __m256i,
    cos_bit: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `in0` (valid `__m256i`), `in1` (valid `__m256i`).
    let (mut in0_v, mut in1_v) = (*in0, *in1);
    btf_32_avx2_type1_new_core(ww0, ww1, &mut in0_v, &mut in1_v, _r, cos_bit);
    (*in0, *in1) = (in0_v, in1_v);
}

// AOM_AV1_ENCODER_X86_AV1_FWD_TXFM_AVX2_H_

// ---------------------------------------------------------------------------
// av1/encoder/x86/av1_fwd_txfm2d_avx2.c

#[inline]
#[target_feature(enable = "avx2")]
fn fdct16x16_new_avx2_core(input: &[__m256i; 16], output: &mut [__m256i; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let mut cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let mut cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    let mut cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let mut cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let mut cospi_p24_p40: __m256i = pair_set_w16_epi16(cospi[24] as i16, cospi[40] as i16);
    let mut cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    let mut cospi_p60_p04: __m256i = pair_set_w16_epi16(cospi[60] as i16, cospi[4] as i16);
    let mut cospi_m04_p60: __m256i = pair_set_w16_epi16(-cospi[4] as i16, cospi[60] as i16);
    let mut cospi_p28_p36: __m256i = pair_set_w16_epi16(cospi[28] as i16, cospi[36] as i16);
    let mut cospi_m36_p28: __m256i = pair_set_w16_epi16(-cospi[36] as i16, cospi[28] as i16);
    let mut cospi_p44_p20: __m256i = pair_set_w16_epi16(cospi[44] as i16, cospi[20] as i16);
    let mut cospi_m20_p44: __m256i = pair_set_w16_epi16(-cospi[20] as i16, cospi[44] as i16);
    let mut cospi_p12_p52: __m256i = pair_set_w16_epi16(cospi[12] as i16, cospi[52] as i16);
    let mut cospi_m52_p12: __m256i = pair_set_w16_epi16(-cospi[52] as i16, cospi[12] as i16);
    // stage 1
    let mut x1: [__m256i; 16] = [_mm256_setzero_si256(); 16];
    (x1[0], x1[15]) = btf_16_adds_subs_avx2_val(input[0], input[15]);
    (x1[1], x1[14]) = btf_16_adds_subs_avx2_val(input[1], input[14]);
    (x1[2], x1[13]) = btf_16_adds_subs_avx2_val(input[2], input[13]);
    (x1[3], x1[12]) = btf_16_adds_subs_avx2_val(input[3], input[12]);
    (x1[4], x1[11]) = btf_16_adds_subs_avx2_val(input[4], input[11]);
    (x1[5], x1[10]) = btf_16_adds_subs_avx2_val(input[5], input[10]);
    (x1[6], x1[9]) = btf_16_adds_subs_avx2_val(input[6], input[9]);
    (x1[7], x1[8]) = btf_16_adds_subs_avx2_val(input[7], input[8]);
    // stage 2
    (x1[0], x1[7]) = btf_16_adds_subs_avx2_val(x1[0], x1[7]);
    (x1[1], x1[6]) = btf_16_adds_subs_avx2_val(x1[1], x1[6]);
    (x1[2], x1[5]) = btf_16_adds_subs_avx2_val(x1[2], x1[5]);
    (x1[3], x1[4]) = btf_16_adds_subs_avx2_val(x1[3], x1[4]);
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[11],
        x1[12],
        _r,
        cos_bit as i32,
    );
    // stage 3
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
    // stage 4
    (x1[0], x1[1]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[0],
        x1[1],
        _r,
        cos_bit as i32,
    );
    (x1[2], x1[3]) = btf_16_w16_avx2_val(
        cospi_p48_p16,
        cospi_m16_p48,
        x1[2],
        x1[3],
        _r,
        cos_bit as i32,
    );
    (x1[4], x1[5]) = btf_16_adds_subs_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_16_adds_subs_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[9],
        x1[14],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    // stage 5
    (x1[4], x1[7]) = btf_16_w16_avx2_val(
        cospi_p56_p08,
        cospi_m08_p56,
        x1[4],
        x1[7],
        _r,
        cos_bit as i32,
    );
    (x1[5], x1[6]) = btf_16_w16_avx2_val(
        cospi_p24_p40,
        cospi_m40_p24,
        x1[5],
        x1[6],
        _r,
        cos_bit as i32,
    );
    (x1[8], x1[9]) = btf_16_adds_subs_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_16_adds_subs_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_16_adds_subs_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_16_adds_subs_avx2_val(x1[15], x1[14]);
    // stage 6
    (x1[8], x1[15]) = btf_16_w16_avx2_val(
        cospi_p60_p04,
        cospi_m04_p60,
        x1[8],
        x1[15],
        _r,
        cos_bit as i32,
    );
    (x1[9], x1[14]) = btf_16_w16_avx2_val(
        cospi_p28_p36,
        cospi_m36_p28,
        x1[9],
        x1[14],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_p44_p20,
        cospi_m20_p44,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_p12_p52,
        cospi_m52_p12,
        x1[11],
        x1[12],
        _r,
        cos_bit as i32,
    );
    // stage 7
    output[0] = x1[0];
    output[1] = x1[8];
    output[2] = x1[4];
    output[3] = x1[12];
    output[4] = x1[2];
    output[5] = x1[10];
    output[6] = x1[6];
    output[7] = x1[14];
    output[8] = x1[1];
    output[9] = x1[9];
    output[10] = x1[5];
    output[11] = x1[13];
    output[12] = x1[3];
    output[13] = x1[11];
    output[14] = x1[7];
    output[15] = x1[15];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fdct16x16_new_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 16] = core::ptr::read(input as *const [__m256i; 16]);
    fdct16x16_new_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct16x32_avx2_core(input: &[__m256i; 32], output: &mut [__m256i; 32], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let mut cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let mut cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let mut cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let mut cospi_p24_p40: __m256i = pair_set_w16_epi16(cospi[24] as i16, cospi[40] as i16);
    let mut cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    let mut cospi_m56_m08: __m256i = pair_set_w16_epi16(-cospi[56] as i16, -cospi[8] as i16);
    let mut cospi_m24_m40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, -cospi[40] as i16);
    let mut cospi_p60_p04: __m256i = pair_set_w16_epi16(cospi[60] as i16, cospi[4] as i16);
    let mut cospi_m04_p60: __m256i = pair_set_w16_epi16(-cospi[4] as i16, cospi[60] as i16);
    let mut cospi_p28_p36: __m256i = pair_set_w16_epi16(cospi[28] as i16, cospi[36] as i16);
    let mut cospi_m36_p28: __m256i = pair_set_w16_epi16(-cospi[36] as i16, cospi[28] as i16);
    let mut cospi_p44_p20: __m256i = pair_set_w16_epi16(cospi[44] as i16, cospi[20] as i16);
    let mut cospi_m20_p44: __m256i = pair_set_w16_epi16(-cospi[20] as i16, cospi[44] as i16);
    let mut cospi_p12_p52: __m256i = pair_set_w16_epi16(cospi[12] as i16, cospi[52] as i16);
    let mut cospi_m52_p12: __m256i = pair_set_w16_epi16(-cospi[52] as i16, cospi[12] as i16);
    let mut cospi_p62_p02: __m256i = pair_set_w16_epi16(cospi[62] as i16, cospi[2] as i16);
    let mut cospi_m02_p62: __m256i = pair_set_w16_epi16(-cospi[2] as i16, cospi[62] as i16);
    let mut cospi_p30_p34: __m256i = pair_set_w16_epi16(cospi[30] as i16, cospi[34] as i16);
    let mut cospi_m34_p30: __m256i = pair_set_w16_epi16(-cospi[34] as i16, cospi[30] as i16);
    let mut cospi_p46_p18: __m256i = pair_set_w16_epi16(cospi[46] as i16, cospi[18] as i16);
    let mut cospi_m18_p46: __m256i = pair_set_w16_epi16(-cospi[18] as i16, cospi[46] as i16);
    let mut cospi_p14_p50: __m256i = pair_set_w16_epi16(cospi[14] as i16, cospi[50] as i16);
    let mut cospi_m50_p14: __m256i = pair_set_w16_epi16(-cospi[50] as i16, cospi[14] as i16);
    let mut cospi_p54_p10: __m256i = pair_set_w16_epi16(cospi[54] as i16, cospi[10] as i16);
    let mut cospi_m10_p54: __m256i = pair_set_w16_epi16(-cospi[10] as i16, cospi[54] as i16);
    let mut cospi_p22_p42: __m256i = pair_set_w16_epi16(cospi[22] as i16, cospi[42] as i16);
    let mut cospi_m42_p22: __m256i = pair_set_w16_epi16(-cospi[42] as i16, cospi[22] as i16);
    let mut cospi_p38_p26: __m256i = pair_set_w16_epi16(cospi[38] as i16, cospi[26] as i16);
    let mut cospi_m26_p38: __m256i = pair_set_w16_epi16(-cospi[26] as i16, cospi[38] as i16);
    let mut cospi_p06_p58: __m256i = pair_set_w16_epi16(cospi[6] as i16, cospi[58] as i16);
    let mut cospi_m58_p06: __m256i = pair_set_w16_epi16(-cospi[58] as i16, cospi[6] as i16);
    // stage 1
    let mut x1: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    (x1[0], x1[31]) = btf_16_adds_subs_avx2_val(input[0], input[31]);
    (x1[1], x1[30]) = btf_16_adds_subs_avx2_val(input[1], input[30]);
    (x1[2], x1[29]) = btf_16_adds_subs_avx2_val(input[2], input[29]);
    (x1[3], x1[28]) = btf_16_adds_subs_avx2_val(input[3], input[28]);
    (x1[4], x1[27]) = btf_16_adds_subs_avx2_val(input[4], input[27]);
    (x1[5], x1[26]) = btf_16_adds_subs_avx2_val(input[5], input[26]);
    (x1[6], x1[25]) = btf_16_adds_subs_avx2_val(input[6], input[25]);
    (x1[7], x1[24]) = btf_16_adds_subs_avx2_val(input[7], input[24]);
    (x1[8], x1[23]) = btf_16_adds_subs_avx2_val(input[8], input[23]);
    (x1[9], x1[22]) = btf_16_adds_subs_avx2_val(input[9], input[22]);
    (x1[10], x1[21]) = btf_16_adds_subs_avx2_val(input[10], input[21]);
    (x1[11], x1[20]) = btf_16_adds_subs_avx2_val(input[11], input[20]);
    (x1[12], x1[19]) = btf_16_adds_subs_avx2_val(input[12], input[19]);
    (x1[13], x1[18]) = btf_16_adds_subs_avx2_val(input[13], input[18]);
    (x1[14], x1[17]) = btf_16_adds_subs_avx2_val(input[14], input[17]);
    (x1[15], x1[16]) = btf_16_adds_subs_avx2_val(input[15], input[16]);
    // stage 2
    (x1[0], x1[15]) = btf_16_adds_subs_avx2_val(x1[0], x1[15]);
    (x1[1], x1[14]) = btf_16_adds_subs_avx2_val(x1[1], x1[14]);
    (x1[2], x1[13]) = btf_16_adds_subs_avx2_val(x1[2], x1[13]);
    (x1[3], x1[12]) = btf_16_adds_subs_avx2_val(x1[3], x1[12]);
    (x1[4], x1[11]) = btf_16_adds_subs_avx2_val(x1[4], x1[11]);
    (x1[5], x1[10]) = btf_16_adds_subs_avx2_val(x1[5], x1[10]);
    (x1[6], x1[9]) = btf_16_adds_subs_avx2_val(x1[6], x1[9]);
    (x1[7], x1[8]) = btf_16_adds_subs_avx2_val(x1[7], x1[8]);
    (x1[20], x1[27]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[20],
        x1[27],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    (x1[22], x1[25]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[22],
        x1[25],
        _r,
        cos_bit as i32,
    );
    (x1[23], x1[24]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[23],
        x1[24],
        _r,
        cos_bit as i32,
    );
    // stage 3
    (x1[0], x1[7]) = btf_16_adds_subs_avx2_val(x1[0], x1[7]);
    (x1[1], x1[6]) = btf_16_adds_subs_avx2_val(x1[1], x1[6]);
    (x1[2], x1[5]) = btf_16_adds_subs_avx2_val(x1[2], x1[5]);
    (x1[3], x1[4]) = btf_16_adds_subs_avx2_val(x1[3], x1[4]);
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[11],
        x1[12],
        _r,
        cos_bit as i32,
    );
    (x1[16], x1[23]) = btf_16_adds_subs_avx2_val(x1[16], x1[23]);
    (x1[17], x1[22]) = btf_16_adds_subs_avx2_val(x1[17], x1[22]);
    (x1[18], x1[21]) = btf_16_adds_subs_avx2_val(x1[18], x1[21]);
    (x1[19], x1[20]) = btf_16_adds_subs_avx2_val(x1[19], x1[20]);
    (x1[31], x1[24]) = btf_16_adds_subs_avx2_val(x1[31], x1[24]);
    (x1[30], x1[25]) = btf_16_adds_subs_avx2_val(x1[30], x1[25]);
    (x1[29], x1[26]) = btf_16_adds_subs_avx2_val(x1[29], x1[26]);
    (x1[28], x1[27]) = btf_16_adds_subs_avx2_val(x1[28], x1[27]);
    // stage 4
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
    (x1[18], x1[29]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[18],
        x1[29],
        _r,
        cos_bit as i32,
    );
    (x1[19], x1[28]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[19],
        x1[28],
        _r,
        cos_bit as i32,
    );
    (x1[20], x1[27]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[20],
        x1[27],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    // stage 5
    (x1[0], x1[1]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[0],
        x1[1],
        _r,
        cos_bit as i32,
    );
    (x1[2], x1[3]) = btf_16_w16_avx2_val(
        cospi_p48_p16,
        cospi_m16_p48,
        x1[2],
        x1[3],
        _r,
        cos_bit as i32,
    );
    (x1[4], x1[5]) = btf_16_adds_subs_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_16_adds_subs_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[9],
        x1[14],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[16], x1[19]) = btf_16_adds_subs_avx2_val(x1[16], x1[19]);
    (x1[17], x1[18]) = btf_16_adds_subs_avx2_val(x1[17], x1[18]);
    (x1[23], x1[20]) = btf_16_adds_subs_avx2_val(x1[23], x1[20]);
    (x1[22], x1[21]) = btf_16_adds_subs_avx2_val(x1[22], x1[21]);
    (x1[24], x1[27]) = btf_16_adds_subs_avx2_val(x1[24], x1[27]);
    (x1[25], x1[26]) = btf_16_adds_subs_avx2_val(x1[25], x1[26]);
    (x1[31], x1[28]) = btf_16_adds_subs_avx2_val(x1[31], x1[28]);
    (x1[30], x1[29]) = btf_16_adds_subs_avx2_val(x1[30], x1[29]);
    // stage 6
    (x1[4], x1[7]) = btf_16_w16_avx2_val(
        cospi_p56_p08,
        cospi_m08_p56,
        x1[4],
        x1[7],
        _r,
        cos_bit as i32,
    );
    (x1[5], x1[6]) = btf_16_w16_avx2_val(
        cospi_p24_p40,
        cospi_m40_p24,
        x1[5],
        x1[6],
        _r,
        cos_bit as i32,
    );
    (x1[8], x1[9]) = btf_16_adds_subs_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_16_adds_subs_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_16_adds_subs_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_16_adds_subs_avx2_val(x1[15], x1[14]);
    (x1[17], x1[30]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x1[17],
        x1[30],
        _r,
        cos_bit as i32,
    );
    (x1[18], x1[29]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x1[18],
        x1[29],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    (x1[22], x1[25]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x1[22],
        x1[25],
        _r,
        cos_bit as i32,
    );
    // stage 7
    (x1[8], x1[15]) = btf_16_w16_avx2_val(
        cospi_p60_p04,
        cospi_m04_p60,
        x1[8],
        x1[15],
        _r,
        cos_bit as i32,
    );
    (x1[9], x1[14]) = btf_16_w16_avx2_val(
        cospi_p28_p36,
        cospi_m36_p28,
        x1[9],
        x1[14],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_p44_p20,
        cospi_m20_p44,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_p12_p52,
        cospi_m52_p12,
        x1[11],
        x1[12],
        _r,
        cos_bit as i32,
    );
    (x1[16], x1[17]) = btf_16_adds_subs_avx2_val(x1[16], x1[17]);
    (x1[19], x1[18]) = btf_16_adds_subs_avx2_val(x1[19], x1[18]);
    (x1[20], x1[21]) = btf_16_adds_subs_avx2_val(x1[20], x1[21]);
    (x1[23], x1[22]) = btf_16_adds_subs_avx2_val(x1[23], x1[22]);
    (x1[24], x1[25]) = btf_16_adds_subs_avx2_val(x1[24], x1[25]);
    (x1[27], x1[26]) = btf_16_adds_subs_avx2_val(x1[27], x1[26]);
    (x1[28], x1[29]) = btf_16_adds_subs_avx2_val(x1[28], x1[29]);
    (x1[31], x1[30]) = btf_16_adds_subs_avx2_val(x1[31], x1[30]);
    // stage 8
    (x1[16], x1[31]) = btf_16_w16_avx2_val(
        cospi_p62_p02,
        cospi_m02_p62,
        x1[16],
        x1[31],
        _r,
        cos_bit as i32,
    );
    (x1[17], x1[30]) = btf_16_w16_avx2_val(
        cospi_p30_p34,
        cospi_m34_p30,
        x1[17],
        x1[30],
        _r,
        cos_bit as i32,
    );
    (x1[18], x1[29]) = btf_16_w16_avx2_val(
        cospi_p46_p18,
        cospi_m18_p46,
        x1[18],
        x1[29],
        _r,
        cos_bit as i32,
    );
    (x1[19], x1[28]) = btf_16_w16_avx2_val(
        cospi_p14_p50,
        cospi_m50_p14,
        x1[19],
        x1[28],
        _r,
        cos_bit as i32,
    );
    (x1[20], x1[27]) = btf_16_w16_avx2_val(
        cospi_p54_p10,
        cospi_m10_p54,
        x1[20],
        x1[27],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_p22_p42,
        cospi_m42_p22,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    (x1[22], x1[25]) = btf_16_w16_avx2_val(
        cospi_p38_p26,
        cospi_m26_p38,
        x1[22],
        x1[25],
        _r,
        cos_bit as i32,
    );
    (x1[23], x1[24]) = btf_16_w16_avx2_val(
        cospi_p06_p58,
        cospi_m58_p06,
        x1[23],
        x1[24],
        _r,
        cos_bit as i32,
    );
    // stage 9
    output[0] = x1[0];
    output[1] = x1[16];
    output[2] = x1[8];
    output[3] = x1[24];
    output[4] = x1[4];
    output[5] = x1[20];
    output[6] = x1[12];
    output[7] = x1[28];
    output[8] = x1[2];
    output[9] = x1[18];
    output[10] = x1[10];
    output[11] = x1[26];
    output[12] = x1[6];
    output[13] = x1[22];
    output[14] = x1[14];
    output[15] = x1[30];
    output[16] = x1[1];
    output[17] = x1[17];
    output[18] = x1[9];
    output[19] = x1[25];
    output[20] = x1[5];
    output[21] = x1[21];
    output[22] = x1[13];
    output[23] = x1[29];
    output[24] = x1[3];
    output[25] = x1[19];
    output[26] = x1[11];
    output[27] = x1[27];
    output[28] = x1[7];
    output[29] = x1[23];
    output[30] = x1[15];
    output[31] = x1[31];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fdct16x32_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 32 `__m256i`), `output` (>= 32 `__m256i`).
    let input_v: [__m256i; 32] = core::ptr::read(input as *const [__m256i; 32]);
    fdct16x32_avx2_core(&input_v, &mut *(output as *mut [__m256i; 32]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct16x64_new_avx2_core(input: &[__m256i; 64], output: &mut [__m256i; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let mut cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let mut cospi_m48_m16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, -cospi[16] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let mut cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let mut cospi_m56_m08: __m256i = pair_set_w16_epi16(-cospi[56] as i16, -cospi[8] as i16);
    let mut cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    let mut cospi_p24_p40: __m256i = pair_set_w16_epi16(cospi[24] as i16, cospi[40] as i16);
    let mut cospi_m24_m40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, -cospi[40] as i16);
    let mut cospi_p60_p04: __m256i = pair_set_w16_epi16(cospi[60] as i16, cospi[4] as i16);
    let mut cospi_m04_p60: __m256i = pair_set_w16_epi16(-cospi[4] as i16, cospi[60] as i16);
    let mut cospi_p28_p36: __m256i = pair_set_w16_epi16(cospi[28] as i16, cospi[36] as i16);
    let mut cospi_m36_p28: __m256i = pair_set_w16_epi16(-cospi[36] as i16, cospi[28] as i16);
    let mut cospi_p44_p20: __m256i = pair_set_w16_epi16(cospi[44] as i16, cospi[20] as i16);
    let mut cospi_m20_p44: __m256i = pair_set_w16_epi16(-cospi[20] as i16, cospi[44] as i16);
    let mut cospi_p12_p52: __m256i = pair_set_w16_epi16(cospi[12] as i16, cospi[52] as i16);
    let mut cospi_m52_p12: __m256i = pair_set_w16_epi16(-cospi[52] as i16, cospi[12] as i16);
    let mut cospi_m60_m04: __m256i = pair_set_w16_epi16(-cospi[60] as i16, -cospi[4] as i16);
    let mut cospi_m28_m36: __m256i = pair_set_w16_epi16(-cospi[28] as i16, -cospi[36] as i16);
    let mut cospi_m44_m20: __m256i = pair_set_w16_epi16(-cospi[44] as i16, -cospi[20] as i16);
    let mut cospi_m12_m52: __m256i = pair_set_w16_epi16(-cospi[12] as i16, -cospi[52] as i16);
    let mut cospi_p62_p02: __m256i = pair_set_w16_epi16(cospi[62] as i16, cospi[2] as i16);
    let mut cospi_m02_p62: __m256i = pair_set_w16_epi16(-cospi[2] as i16, cospi[62] as i16);
    let mut cospi_p30_p34: __m256i = pair_set_w16_epi16(cospi[30] as i16, cospi[34] as i16);
    let mut cospi_m34_p30: __m256i = pair_set_w16_epi16(-cospi[34] as i16, cospi[30] as i16);
    let mut cospi_p46_p18: __m256i = pair_set_w16_epi16(cospi[46] as i16, cospi[18] as i16);
    let mut cospi_m18_p46: __m256i = pair_set_w16_epi16(-cospi[18] as i16, cospi[46] as i16);
    let mut cospi_p14_p50: __m256i = pair_set_w16_epi16(cospi[14] as i16, cospi[50] as i16);
    let mut cospi_m50_p14: __m256i = pair_set_w16_epi16(-cospi[50] as i16, cospi[14] as i16);
    let mut cospi_p54_p10: __m256i = pair_set_w16_epi16(cospi[54] as i16, cospi[10] as i16);
    let mut cospi_m10_p54: __m256i = pair_set_w16_epi16(-cospi[10] as i16, cospi[54] as i16);
    let mut cospi_p22_p42: __m256i = pair_set_w16_epi16(cospi[22] as i16, cospi[42] as i16);
    let mut cospi_m42_p22: __m256i = pair_set_w16_epi16(-cospi[42] as i16, cospi[22] as i16);
    let mut cospi_p38_p26: __m256i = pair_set_w16_epi16(cospi[38] as i16, cospi[26] as i16);
    let mut cospi_m26_p38: __m256i = pair_set_w16_epi16(-cospi[26] as i16, cospi[38] as i16);
    let mut cospi_p06_p58: __m256i = pair_set_w16_epi16(cospi[6] as i16, cospi[58] as i16);
    let mut cospi_m58_p06: __m256i = pair_set_w16_epi16(-cospi[58] as i16, cospi[6] as i16);
    let mut cospi_p63_p01: __m256i = pair_set_w16_epi16(cospi[63] as i16, cospi[1] as i16);
    let mut cospi_m01_p63: __m256i = pair_set_w16_epi16(-cospi[1] as i16, cospi[63] as i16);
    let mut cospi_p31_p33: __m256i = pair_set_w16_epi16(cospi[31] as i16, cospi[33] as i16);
    let mut cospi_m33_p31: __m256i = pair_set_w16_epi16(-cospi[33] as i16, cospi[31] as i16);
    let mut cospi_p47_p17: __m256i = pair_set_w16_epi16(cospi[47] as i16, cospi[17] as i16);
    let mut cospi_m17_p47: __m256i = pair_set_w16_epi16(-cospi[17] as i16, cospi[47] as i16);
    let mut cospi_p15_p49: __m256i = pair_set_w16_epi16(cospi[15] as i16, cospi[49] as i16);
    let mut cospi_m49_p15: __m256i = pair_set_w16_epi16(-cospi[49] as i16, cospi[15] as i16);
    let mut cospi_p55_p09: __m256i = pair_set_w16_epi16(cospi[55] as i16, cospi[9] as i16);
    let mut cospi_m09_p55: __m256i = pair_set_w16_epi16(-cospi[9] as i16, cospi[55] as i16);
    let mut cospi_p23_p41: __m256i = pair_set_w16_epi16(cospi[23] as i16, cospi[41] as i16);
    let mut cospi_m41_p23: __m256i = pair_set_w16_epi16(-cospi[41] as i16, cospi[23] as i16);
    let mut cospi_p39_p25: __m256i = pair_set_w16_epi16(cospi[39] as i16, cospi[25] as i16);
    let mut cospi_m25_p39: __m256i = pair_set_w16_epi16(-cospi[25] as i16, cospi[39] as i16);
    let mut cospi_p07_p57: __m256i = pair_set_w16_epi16(cospi[7] as i16, cospi[57] as i16);
    let mut cospi_m57_p07: __m256i = pair_set_w16_epi16(-cospi[57] as i16, cospi[7] as i16);
    let mut cospi_p59_p05: __m256i = pair_set_w16_epi16(cospi[59] as i16, cospi[5] as i16);
    let mut cospi_m05_p59: __m256i = pair_set_w16_epi16(-cospi[5] as i16, cospi[59] as i16);
    let mut cospi_p27_p37: __m256i = pair_set_w16_epi16(cospi[27] as i16, cospi[37] as i16);
    let mut cospi_m37_p27: __m256i = pair_set_w16_epi16(-cospi[37] as i16, cospi[27] as i16);
    let mut cospi_p43_p21: __m256i = pair_set_w16_epi16(cospi[43] as i16, cospi[21] as i16);
    let mut cospi_m21_p43: __m256i = pair_set_w16_epi16(-cospi[21] as i16, cospi[43] as i16);
    let mut cospi_p11_p53: __m256i = pair_set_w16_epi16(cospi[11] as i16, cospi[53] as i16);
    let mut cospi_m53_p11: __m256i = pair_set_w16_epi16(-cospi[53] as i16, cospi[11] as i16);
    let mut cospi_p51_p13: __m256i = pair_set_w16_epi16(cospi[51] as i16, cospi[13] as i16);
    let mut cospi_m13_p51: __m256i = pair_set_w16_epi16(-cospi[13] as i16, cospi[51] as i16);
    let mut cospi_p19_p45: __m256i = pair_set_w16_epi16(cospi[19] as i16, cospi[45] as i16);
    let mut cospi_m45_p19: __m256i = pair_set_w16_epi16(-cospi[45] as i16, cospi[19] as i16);
    let mut cospi_p35_p29: __m256i = pair_set_w16_epi16(cospi[35] as i16, cospi[29] as i16);
    let mut cospi_m29_p35: __m256i = pair_set_w16_epi16(-cospi[29] as i16, cospi[35] as i16);
    let mut cospi_p03_p61: __m256i = pair_set_w16_epi16(cospi[3] as i16, cospi[61] as i16);
    let mut cospi_m61_p03: __m256i = pair_set_w16_epi16(-cospi[61] as i16, cospi[3] as i16);
    // stage 1
    let mut x1: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    (x1[0], x1[63]) = btf_16_adds_subs_avx2_val(input[0], input[63]);
    (x1[1], x1[62]) = btf_16_adds_subs_avx2_val(input[1], input[62]);
    (x1[2], x1[61]) = btf_16_adds_subs_avx2_val(input[2], input[61]);
    (x1[3], x1[60]) = btf_16_adds_subs_avx2_val(input[3], input[60]);
    (x1[4], x1[59]) = btf_16_adds_subs_avx2_val(input[4], input[59]);
    (x1[5], x1[58]) = btf_16_adds_subs_avx2_val(input[5], input[58]);
    (x1[6], x1[57]) = btf_16_adds_subs_avx2_val(input[6], input[57]);
    (x1[7], x1[56]) = btf_16_adds_subs_avx2_val(input[7], input[56]);
    (x1[8], x1[55]) = btf_16_adds_subs_avx2_val(input[8], input[55]);
    (x1[9], x1[54]) = btf_16_adds_subs_avx2_val(input[9], input[54]);
    (x1[10], x1[53]) = btf_16_adds_subs_avx2_val(input[10], input[53]);
    (x1[11], x1[52]) = btf_16_adds_subs_avx2_val(input[11], input[52]);
    (x1[12], x1[51]) = btf_16_adds_subs_avx2_val(input[12], input[51]);
    (x1[13], x1[50]) = btf_16_adds_subs_avx2_val(input[13], input[50]);
    (x1[14], x1[49]) = btf_16_adds_subs_avx2_val(input[14], input[49]);
    (x1[15], x1[48]) = btf_16_adds_subs_avx2_val(input[15], input[48]);
    (x1[16], x1[47]) = btf_16_adds_subs_avx2_val(input[16], input[47]);
    (x1[17], x1[46]) = btf_16_adds_subs_avx2_val(input[17], input[46]);
    (x1[18], x1[45]) = btf_16_adds_subs_avx2_val(input[18], input[45]);
    (x1[19], x1[44]) = btf_16_adds_subs_avx2_val(input[19], input[44]);
    (x1[20], x1[43]) = btf_16_adds_subs_avx2_val(input[20], input[43]);
    (x1[21], x1[42]) = btf_16_adds_subs_avx2_val(input[21], input[42]);
    (x1[22], x1[41]) = btf_16_adds_subs_avx2_val(input[22], input[41]);
    (x1[23], x1[40]) = btf_16_adds_subs_avx2_val(input[23], input[40]);
    (x1[24], x1[39]) = btf_16_adds_subs_avx2_val(input[24], input[39]);
    (x1[25], x1[38]) = btf_16_adds_subs_avx2_val(input[25], input[38]);
    (x1[26], x1[37]) = btf_16_adds_subs_avx2_val(input[26], input[37]);
    (x1[27], x1[36]) = btf_16_adds_subs_avx2_val(input[27], input[36]);
    (x1[28], x1[35]) = btf_16_adds_subs_avx2_val(input[28], input[35]);
    (x1[29], x1[34]) = btf_16_adds_subs_avx2_val(input[29], input[34]);
    (x1[30], x1[33]) = btf_16_adds_subs_avx2_val(input[30], input[33]);
    (x1[31], x1[32]) = btf_16_adds_subs_avx2_val(input[31], input[32]);
    // stage 2
    (x1[0], x1[31]) = btf_16_adds_subs_avx2_val(x1[0], x1[31]);
    (x1[1], x1[30]) = btf_16_adds_subs_avx2_val(x1[1], x1[30]);
    (x1[2], x1[29]) = btf_16_adds_subs_avx2_val(x1[2], x1[29]);
    (x1[3], x1[28]) = btf_16_adds_subs_avx2_val(x1[3], x1[28]);
    (x1[4], x1[27]) = btf_16_adds_subs_avx2_val(x1[4], x1[27]);
    (x1[5], x1[26]) = btf_16_adds_subs_avx2_val(x1[5], x1[26]);
    (x1[6], x1[25]) = btf_16_adds_subs_avx2_val(x1[6], x1[25]);
    (x1[7], x1[24]) = btf_16_adds_subs_avx2_val(x1[7], x1[24]);
    (x1[8], x1[23]) = btf_16_adds_subs_avx2_val(x1[8], x1[23]);
    (x1[9], x1[22]) = btf_16_adds_subs_avx2_val(x1[9], x1[22]);
    (x1[10], x1[21]) = btf_16_adds_subs_avx2_val(x1[10], x1[21]);
    (x1[11], x1[20]) = btf_16_adds_subs_avx2_val(x1[11], x1[20]);
    (x1[12], x1[19]) = btf_16_adds_subs_avx2_val(x1[12], x1[19]);
    (x1[13], x1[18]) = btf_16_adds_subs_avx2_val(x1[13], x1[18]);
    (x1[14], x1[17]) = btf_16_adds_subs_avx2_val(x1[14], x1[17]);
    (x1[15], x1[16]) = btf_16_adds_subs_avx2_val(x1[15], x1[16]);
    (x1[40], x1[55]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[40],
        x1[55],
        _r,
        cos_bit as i32,
    );
    (x1[41], x1[54]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[41],
        x1[54],
        _r,
        cos_bit as i32,
    );
    (x1[42], x1[53]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[42],
        x1[53],
        _r,
        cos_bit as i32,
    );
    (x1[43], x1[52]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[43],
        x1[52],
        _r,
        cos_bit as i32,
    );
    (x1[44], x1[51]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[44],
        x1[51],
        _r,
        cos_bit as i32,
    );
    (x1[45], x1[50]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[45],
        x1[50],
        _r,
        cos_bit as i32,
    );
    (x1[46], x1[49]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[46],
        x1[49],
        _r,
        cos_bit as i32,
    );
    (x1[47], x1[48]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[47],
        x1[48],
        _r,
        cos_bit as i32,
    );
    // stage 3
    (x1[0], x1[15]) = btf_16_adds_subs_avx2_val(x1[0], x1[15]);
    (x1[1], x1[14]) = btf_16_adds_subs_avx2_val(x1[1], x1[14]);
    (x1[2], x1[13]) = btf_16_adds_subs_avx2_val(x1[2], x1[13]);
    (x1[3], x1[12]) = btf_16_adds_subs_avx2_val(x1[3], x1[12]);
    (x1[4], x1[11]) = btf_16_adds_subs_avx2_val(x1[4], x1[11]);
    (x1[5], x1[10]) = btf_16_adds_subs_avx2_val(x1[5], x1[10]);
    (x1[6], x1[9]) = btf_16_adds_subs_avx2_val(x1[6], x1[9]);
    (x1[7], x1[8]) = btf_16_adds_subs_avx2_val(x1[7], x1[8]);
    (x1[20], x1[27]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[20],
        x1[27],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    (x1[22], x1[25]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[22],
        x1[25],
        _r,
        cos_bit as i32,
    );
    (x1[23], x1[24]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[23],
        x1[24],
        _r,
        cos_bit as i32,
    );
    (x1[32], x1[47]) = btf_16_adds_subs_avx2_val(x1[32], x1[47]);
    (x1[33], x1[46]) = btf_16_adds_subs_avx2_val(x1[33], x1[46]);
    (x1[34], x1[45]) = btf_16_adds_subs_avx2_val(x1[34], x1[45]);
    (x1[35], x1[44]) = btf_16_adds_subs_avx2_val(x1[35], x1[44]);
    (x1[36], x1[43]) = btf_16_adds_subs_avx2_val(x1[36], x1[43]);
    (x1[37], x1[42]) = btf_16_adds_subs_avx2_val(x1[37], x1[42]);
    (x1[38], x1[41]) = btf_16_adds_subs_avx2_val(x1[38], x1[41]);
    (x1[39], x1[40]) = btf_16_adds_subs_avx2_val(x1[39], x1[40]);
    (x1[63], x1[48]) = btf_16_adds_subs_avx2_val(x1[63], x1[48]);
    (x1[62], x1[49]) = btf_16_adds_subs_avx2_val(x1[62], x1[49]);
    (x1[61], x1[50]) = btf_16_adds_subs_avx2_val(x1[61], x1[50]);
    (x1[60], x1[51]) = btf_16_adds_subs_avx2_val(x1[60], x1[51]);
    (x1[59], x1[52]) = btf_16_adds_subs_avx2_val(x1[59], x1[52]);
    (x1[58], x1[53]) = btf_16_adds_subs_avx2_val(x1[58], x1[53]);
    (x1[57], x1[54]) = btf_16_adds_subs_avx2_val(x1[57], x1[54]);
    (x1[56], x1[55]) = btf_16_adds_subs_avx2_val(x1[56], x1[55]);
    // stage 4
    (x1[0], x1[7]) = btf_16_adds_subs_avx2_val(x1[0], x1[7]);
    (x1[1], x1[6]) = btf_16_adds_subs_avx2_val(x1[1], x1[6]);
    (x1[2], x1[5]) = btf_16_adds_subs_avx2_val(x1[2], x1[5]);
    (x1[3], x1[4]) = btf_16_adds_subs_avx2_val(x1[3], x1[4]);
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[11],
        x1[12],
        _r,
        cos_bit as i32,
    );
    (x1[16], x1[23]) = btf_16_adds_subs_avx2_val(x1[16], x1[23]);
    (x1[17], x1[22]) = btf_16_adds_subs_avx2_val(x1[17], x1[22]);
    (x1[18], x1[21]) = btf_16_adds_subs_avx2_val(x1[18], x1[21]);
    (x1[19], x1[20]) = btf_16_adds_subs_avx2_val(x1[19], x1[20]);
    (x1[31], x1[24]) = btf_16_adds_subs_avx2_val(x1[31], x1[24]);
    (x1[30], x1[25]) = btf_16_adds_subs_avx2_val(x1[30], x1[25]);
    (x1[29], x1[26]) = btf_16_adds_subs_avx2_val(x1[29], x1[26]);
    (x1[28], x1[27]) = btf_16_adds_subs_avx2_val(x1[28], x1[27]);
    (x1[36], x1[59]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[36],
        x1[59],
        _r,
        cos_bit as i32,
    );
    (x1[37], x1[58]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[37],
        x1[58],
        _r,
        cos_bit as i32,
    );
    (x1[38], x1[57]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[38],
        x1[57],
        _r,
        cos_bit as i32,
    );
    (x1[39], x1[56]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[39],
        x1[56],
        _r,
        cos_bit as i32,
    );
    (x1[40], x1[55]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[40],
        x1[55],
        _r,
        cos_bit as i32,
    );
    (x1[41], x1[54]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[41],
        x1[54],
        _r,
        cos_bit as i32,
    );
    (x1[42], x1[53]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[42],
        x1[53],
        _r,
        cos_bit as i32,
    );
    (x1[43], x1[52]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[43],
        x1[52],
        _r,
        cos_bit as i32,
    );
    // stage 5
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
    (x1[18], x1[29]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[18],
        x1[29],
        _r,
        cos_bit as i32,
    );
    (x1[19], x1[28]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[19],
        x1[28],
        _r,
        cos_bit as i32,
    );
    (x1[20], x1[27]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[20],
        x1[27],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    (x1[32], x1[39]) = btf_16_adds_subs_avx2_val(x1[32], x1[39]);
    (x1[33], x1[38]) = btf_16_adds_subs_avx2_val(x1[33], x1[38]);
    (x1[34], x1[37]) = btf_16_adds_subs_avx2_val(x1[34], x1[37]);
    (x1[35], x1[36]) = btf_16_adds_subs_avx2_val(x1[35], x1[36]);
    (x1[47], x1[40]) = btf_16_adds_subs_avx2_val(x1[47], x1[40]);
    (x1[46], x1[41]) = btf_16_adds_subs_avx2_val(x1[46], x1[41]);
    (x1[45], x1[42]) = btf_16_adds_subs_avx2_val(x1[45], x1[42]);
    (x1[44], x1[43]) = btf_16_adds_subs_avx2_val(x1[44], x1[43]);
    (x1[48], x1[55]) = btf_16_adds_subs_avx2_val(x1[48], x1[55]);
    (x1[49], x1[54]) = btf_16_adds_subs_avx2_val(x1[49], x1[54]);
    (x1[50], x1[53]) = btf_16_adds_subs_avx2_val(x1[50], x1[53]);
    (x1[51], x1[52]) = btf_16_adds_subs_avx2_val(x1[51], x1[52]);
    (x1[63], x1[56]) = btf_16_adds_subs_avx2_val(x1[63], x1[56]);
    (x1[62], x1[57]) = btf_16_adds_subs_avx2_val(x1[62], x1[57]);
    (x1[61], x1[58]) = btf_16_adds_subs_avx2_val(x1[61], x1[58]);
    (x1[60], x1[59]) = btf_16_adds_subs_avx2_val(x1[60], x1[59]);
    // stage 6
    (x1[0], x1[1]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[0],
        x1[1],
        _r,
        cos_bit as i32,
    );
    (x1[2], x1[3]) = btf_16_w16_avx2_val(
        cospi_p48_p16,
        cospi_m16_p48,
        x1[2],
        x1[3],
        _r,
        cos_bit as i32,
    );
    (x1[4], x1[5]) = btf_16_adds_subs_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_16_adds_subs_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) = btf_16_w16_avx2_val(
        cospi_m16_p48,
        cospi_p48_p16,
        x1[9],
        x1[14],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_m48_m16,
        cospi_m16_p48,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[16], x1[19]) = btf_16_adds_subs_avx2_val(x1[16], x1[19]);
    (x1[17], x1[18]) = btf_16_adds_subs_avx2_val(x1[17], x1[18]);
    (x1[23], x1[20]) = btf_16_adds_subs_avx2_val(x1[23], x1[20]);
    (x1[22], x1[21]) = btf_16_adds_subs_avx2_val(x1[22], x1[21]);
    (x1[24], x1[27]) = btf_16_adds_subs_avx2_val(x1[24], x1[27]);
    (x1[25], x1[26]) = btf_16_adds_subs_avx2_val(x1[25], x1[26]);
    (x1[31], x1[28]) = btf_16_adds_subs_avx2_val(x1[31], x1[28]);
    (x1[30], x1[29]) = btf_16_adds_subs_avx2_val(x1[30], x1[29]);
    (x1[34], x1[61]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x1[34],
        x1[61],
        _r,
        cos_bit as i32,
    );
    (x1[35], x1[60]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x1[35],
        x1[60],
        _r,
        cos_bit as i32,
    );
    (x1[36], x1[59]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x1[36],
        x1[59],
        _r,
        cos_bit as i32,
    );
    (x1[37], x1[58]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x1[37],
        x1[58],
        _r,
        cos_bit as i32,
    );
    (x1[42], x1[53]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x1[42],
        x1[53],
        _r,
        cos_bit as i32,
    );
    (x1[43], x1[52]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x1[43],
        x1[52],
        _r,
        cos_bit as i32,
    );
    (x1[44], x1[51]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x1[44],
        x1[51],
        _r,
        cos_bit as i32,
    );
    (x1[45], x1[50]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x1[45],
        x1[50],
        _r,
        cos_bit as i32,
    );
    // stage 7
    (x1[4], x1[7]) = btf_16_w16_avx2_val(
        cospi_p56_p08,
        cospi_m08_p56,
        x1[4],
        x1[7],
        _r,
        cos_bit as i32,
    );
    (x1[5], x1[6]) = btf_16_w16_avx2_val(
        cospi_p24_p40,
        cospi_m40_p24,
        x1[5],
        x1[6],
        _r,
        cos_bit as i32,
    );
    (x1[8], x1[9]) = btf_16_adds_subs_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_16_adds_subs_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_16_adds_subs_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_16_adds_subs_avx2_val(x1[15], x1[14]);
    (x1[17], x1[30]) = btf_16_w16_avx2_val(
        cospi_m08_p56,
        cospi_p56_p08,
        x1[17],
        x1[30],
        _r,
        cos_bit as i32,
    );
    (x1[18], x1[29]) = btf_16_w16_avx2_val(
        cospi_m56_m08,
        cospi_m08_p56,
        x1[18],
        x1[29],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_m40_p24,
        cospi_p24_p40,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    (x1[22], x1[25]) = btf_16_w16_avx2_val(
        cospi_m24_m40,
        cospi_m40_p24,
        x1[22],
        x1[25],
        _r,
        cos_bit as i32,
    );
    (x1[32], x1[35]) = btf_16_adds_subs_avx2_val(x1[32], x1[35]);
    (x1[33], x1[34]) = btf_16_adds_subs_avx2_val(x1[33], x1[34]);
    (x1[39], x1[36]) = btf_16_adds_subs_avx2_val(x1[39], x1[36]);
    (x1[38], x1[37]) = btf_16_adds_subs_avx2_val(x1[38], x1[37]);
    (x1[40], x1[43]) = btf_16_adds_subs_avx2_val(x1[40], x1[43]);
    (x1[41], x1[42]) = btf_16_adds_subs_avx2_val(x1[41], x1[42]);
    (x1[47], x1[44]) = btf_16_adds_subs_avx2_val(x1[47], x1[44]);
    (x1[46], x1[45]) = btf_16_adds_subs_avx2_val(x1[46], x1[45]);
    (x1[48], x1[51]) = btf_16_adds_subs_avx2_val(x1[48], x1[51]);
    (x1[49], x1[50]) = btf_16_adds_subs_avx2_val(x1[49], x1[50]);
    (x1[55], x1[52]) = btf_16_adds_subs_avx2_val(x1[55], x1[52]);
    (x1[54], x1[53]) = btf_16_adds_subs_avx2_val(x1[54], x1[53]);
    (x1[56], x1[59]) = btf_16_adds_subs_avx2_val(x1[56], x1[59]);
    (x1[57], x1[58]) = btf_16_adds_subs_avx2_val(x1[57], x1[58]);
    (x1[63], x1[60]) = btf_16_adds_subs_avx2_val(x1[63], x1[60]);
    (x1[62], x1[61]) = btf_16_adds_subs_avx2_val(x1[62], x1[61]);
    // stage 8
    (x1[8], x1[15]) = btf_16_w16_avx2_val(
        cospi_p60_p04,
        cospi_m04_p60,
        x1[8],
        x1[15],
        _r,
        cos_bit as i32,
    );
    (x1[9], x1[14]) = btf_16_w16_avx2_val(
        cospi_p28_p36,
        cospi_m36_p28,
        x1[9],
        x1[14],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[13]) = btf_16_w16_avx2_val(
        cospi_p44_p20,
        cospi_m20_p44,
        x1[10],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[11], x1[12]) = btf_16_w16_avx2_val(
        cospi_p12_p52,
        cospi_m52_p12,
        x1[11],
        x1[12],
        _r,
        cos_bit as i32,
    );
    (x1[16], x1[17]) = btf_16_adds_subs_avx2_val(x1[16], x1[17]);
    (x1[19], x1[18]) = btf_16_adds_subs_avx2_val(x1[19], x1[18]);
    (x1[20], x1[21]) = btf_16_adds_subs_avx2_val(x1[20], x1[21]);
    (x1[23], x1[22]) = btf_16_adds_subs_avx2_val(x1[23], x1[22]);
    (x1[24], x1[25]) = btf_16_adds_subs_avx2_val(x1[24], x1[25]);
    (x1[27], x1[26]) = btf_16_adds_subs_avx2_val(x1[27], x1[26]);
    (x1[28], x1[29]) = btf_16_adds_subs_avx2_val(x1[28], x1[29]);
    (x1[31], x1[30]) = btf_16_adds_subs_avx2_val(x1[31], x1[30]);
    (x1[33], x1[62]) = btf_16_w16_avx2_val(
        cospi_m04_p60,
        cospi_p60_p04,
        x1[33],
        x1[62],
        _r,
        cos_bit as i32,
    );
    (x1[34], x1[61]) = btf_16_w16_avx2_val(
        cospi_m60_m04,
        cospi_m04_p60,
        x1[34],
        x1[61],
        _r,
        cos_bit as i32,
    );
    (x1[37], x1[58]) = btf_16_w16_avx2_val(
        cospi_m36_p28,
        cospi_p28_p36,
        x1[37],
        x1[58],
        _r,
        cos_bit as i32,
    );
    (x1[38], x1[57]) = btf_16_w16_avx2_val(
        cospi_m28_m36,
        cospi_m36_p28,
        x1[38],
        x1[57],
        _r,
        cos_bit as i32,
    );
    (x1[41], x1[54]) = btf_16_w16_avx2_val(
        cospi_m20_p44,
        cospi_p44_p20,
        x1[41],
        x1[54],
        _r,
        cos_bit as i32,
    );
    (x1[42], x1[53]) = btf_16_w16_avx2_val(
        cospi_m44_m20,
        cospi_m20_p44,
        x1[42],
        x1[53],
        _r,
        cos_bit as i32,
    );
    (x1[45], x1[50]) = btf_16_w16_avx2_val(
        cospi_m52_p12,
        cospi_p12_p52,
        x1[45],
        x1[50],
        _r,
        cos_bit as i32,
    );
    (x1[46], x1[49]) = btf_16_w16_avx2_val(
        cospi_m12_m52,
        cospi_m52_p12,
        x1[46],
        x1[49],
        _r,
        cos_bit as i32,
    );
    // stage 9
    (x1[16], x1[31]) = btf_16_w16_avx2_val(
        cospi_p62_p02,
        cospi_m02_p62,
        x1[16],
        x1[31],
        _r,
        cos_bit as i32,
    );
    (x1[17], x1[30]) = btf_16_w16_avx2_val(
        cospi_p30_p34,
        cospi_m34_p30,
        x1[17],
        x1[30],
        _r,
        cos_bit as i32,
    );
    (x1[18], x1[29]) = btf_16_w16_avx2_val(
        cospi_p46_p18,
        cospi_m18_p46,
        x1[18],
        x1[29],
        _r,
        cos_bit as i32,
    );
    (x1[19], x1[28]) = btf_16_w16_avx2_val(
        cospi_p14_p50,
        cospi_m50_p14,
        x1[19],
        x1[28],
        _r,
        cos_bit as i32,
    );
    (x1[20], x1[27]) = btf_16_w16_avx2_val(
        cospi_p54_p10,
        cospi_m10_p54,
        x1[20],
        x1[27],
        _r,
        cos_bit as i32,
    );
    (x1[21], x1[26]) = btf_16_w16_avx2_val(
        cospi_p22_p42,
        cospi_m42_p22,
        x1[21],
        x1[26],
        _r,
        cos_bit as i32,
    );
    (x1[22], x1[25]) = btf_16_w16_avx2_val(
        cospi_p38_p26,
        cospi_m26_p38,
        x1[22],
        x1[25],
        _r,
        cos_bit as i32,
    );
    (x1[23], x1[24]) = btf_16_w16_avx2_val(
        cospi_p06_p58,
        cospi_m58_p06,
        x1[23],
        x1[24],
        _r,
        cos_bit as i32,
    );
    (x1[32], x1[33]) = btf_16_adds_subs_avx2_val(x1[32], x1[33]);
    (x1[35], x1[34]) = btf_16_adds_subs_avx2_val(x1[35], x1[34]);
    (x1[36], x1[37]) = btf_16_adds_subs_avx2_val(x1[36], x1[37]);
    (x1[39], x1[38]) = btf_16_adds_subs_avx2_val(x1[39], x1[38]);
    (x1[40], x1[41]) = btf_16_adds_subs_avx2_val(x1[40], x1[41]);
    (x1[43], x1[42]) = btf_16_adds_subs_avx2_val(x1[43], x1[42]);
    (x1[44], x1[45]) = btf_16_adds_subs_avx2_val(x1[44], x1[45]);
    (x1[47], x1[46]) = btf_16_adds_subs_avx2_val(x1[47], x1[46]);
    (x1[48], x1[49]) = btf_16_adds_subs_avx2_val(x1[48], x1[49]);
    (x1[51], x1[50]) = btf_16_adds_subs_avx2_val(x1[51], x1[50]);
    (x1[52], x1[53]) = btf_16_adds_subs_avx2_val(x1[52], x1[53]);
    (x1[55], x1[54]) = btf_16_adds_subs_avx2_val(x1[55], x1[54]);
    (x1[56], x1[57]) = btf_16_adds_subs_avx2_val(x1[56], x1[57]);
    (x1[59], x1[58]) = btf_16_adds_subs_avx2_val(x1[59], x1[58]);
    (x1[60], x1[61]) = btf_16_adds_subs_avx2_val(x1[60], x1[61]);
    (x1[63], x1[62]) = btf_16_adds_subs_avx2_val(x1[63], x1[62]);
    // stage 10
    (x1[32], x1[63]) = btf_16_w16_avx2_val(
        cospi_p63_p01,
        cospi_m01_p63,
        x1[32],
        x1[63],
        _r,
        cos_bit as i32,
    );
    (x1[33], x1[62]) = btf_16_w16_avx2_val(
        cospi_p31_p33,
        cospi_m33_p31,
        x1[33],
        x1[62],
        _r,
        cos_bit as i32,
    );
    (x1[34], x1[61]) = btf_16_w16_avx2_val(
        cospi_p47_p17,
        cospi_m17_p47,
        x1[34],
        x1[61],
        _r,
        cos_bit as i32,
    );
    (x1[35], x1[60]) = btf_16_w16_avx2_val(
        cospi_p15_p49,
        cospi_m49_p15,
        x1[35],
        x1[60],
        _r,
        cos_bit as i32,
    );
    (x1[36], x1[59]) = btf_16_w16_avx2_val(
        cospi_p55_p09,
        cospi_m09_p55,
        x1[36],
        x1[59],
        _r,
        cos_bit as i32,
    );
    (x1[37], x1[58]) = btf_16_w16_avx2_val(
        cospi_p23_p41,
        cospi_m41_p23,
        x1[37],
        x1[58],
        _r,
        cos_bit as i32,
    );
    (x1[38], x1[57]) = btf_16_w16_avx2_val(
        cospi_p39_p25,
        cospi_m25_p39,
        x1[38],
        x1[57],
        _r,
        cos_bit as i32,
    );
    (x1[39], x1[56]) = btf_16_w16_avx2_val(
        cospi_p07_p57,
        cospi_m57_p07,
        x1[39],
        x1[56],
        _r,
        cos_bit as i32,
    );
    (x1[40], x1[55]) = btf_16_w16_avx2_val(
        cospi_p59_p05,
        cospi_m05_p59,
        x1[40],
        x1[55],
        _r,
        cos_bit as i32,
    );
    (x1[41], x1[54]) = btf_16_w16_avx2_val(
        cospi_p27_p37,
        cospi_m37_p27,
        x1[41],
        x1[54],
        _r,
        cos_bit as i32,
    );
    (x1[42], x1[53]) = btf_16_w16_avx2_val(
        cospi_p43_p21,
        cospi_m21_p43,
        x1[42],
        x1[53],
        _r,
        cos_bit as i32,
    );
    (x1[43], x1[52]) = btf_16_w16_avx2_val(
        cospi_p11_p53,
        cospi_m53_p11,
        x1[43],
        x1[52],
        _r,
        cos_bit as i32,
    );
    (x1[44], x1[51]) = btf_16_w16_avx2_val(
        cospi_p51_p13,
        cospi_m13_p51,
        x1[44],
        x1[51],
        _r,
        cos_bit as i32,
    );
    (x1[45], x1[50]) = btf_16_w16_avx2_val(
        cospi_p19_p45,
        cospi_m45_p19,
        x1[45],
        x1[50],
        _r,
        cos_bit as i32,
    );
    (x1[46], x1[49]) = btf_16_w16_avx2_val(
        cospi_p35_p29,
        cospi_m29_p35,
        x1[46],
        x1[49],
        _r,
        cos_bit as i32,
    );
    (x1[47], x1[48]) = btf_16_w16_avx2_val(
        cospi_p03_p61,
        cospi_m61_p03,
        x1[47],
        x1[48],
        _r,
        cos_bit as i32,
    );
    // stage 11
    output[0] = x1[0];
    output[1] = x1[32];
    output[2] = x1[16];
    output[3] = x1[48];
    output[4] = x1[8];
    output[5] = x1[40];
    output[6] = x1[24];
    output[7] = x1[56];
    output[8] = x1[4];
    output[9] = x1[36];
    output[10] = x1[20];
    output[11] = x1[52];
    output[12] = x1[12];
    output[13] = x1[44];
    output[14] = x1[28];
    output[15] = x1[60];
    output[16] = x1[2];
    output[17] = x1[34];
    output[18] = x1[18];
    output[19] = x1[50];
    output[20] = x1[10];
    output[21] = x1[42];
    output[22] = x1[26];
    output[23] = x1[58];
    output[24] = x1[6];
    output[25] = x1[38];
    output[26] = x1[22];
    output[27] = x1[54];
    output[28] = x1[14];
    output[29] = x1[46];
    output[30] = x1[30];
    output[31] = x1[62];
    output[32] = x1[1];
    output[33] = x1[33];
    output[34] = x1[17];
    output[35] = x1[49];
    output[36] = x1[9];
    output[37] = x1[41];
    output[38] = x1[25];
    output[39] = x1[57];
    output[40] = x1[5];
    output[41] = x1[37];
    output[42] = x1[21];
    output[43] = x1[53];
    output[44] = x1[13];
    output[45] = x1[45];
    output[46] = x1[29];
    output[47] = x1[61];
    output[48] = x1[3];
    output[49] = x1[35];
    output[50] = x1[19];
    output[51] = x1[51];
    output[52] = x1[11];
    output[53] = x1[43];
    output[54] = x1[27];
    output[55] = x1[59];
    output[56] = x1[7];
    output[57] = x1[39];
    output[58] = x1[23];
    output[59] = x1[55];
    output[60] = x1[15];
    output[61] = x1[47];
    output[62] = x1[31];
    output[63] = x1[63];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fdct16x64_new_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 64 `__m256i`), `output` (>= 64 `__m256i`).
    let input_v: [__m256i; 64] = core::ptr::read(input as *const [__m256i; 64]);
    fdct16x64_new_avx2_core(&input_v, &mut *(output as *mut [__m256i; 64]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct32_avx2_core(input: &[__m256i; 32], output: &mut [__m256i; 32], cos_bit: i8) {
    let mut x1: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    // stage 0
    // stage 1
    (x1[0], x1[31]) = btf_32_add_sub_avx2_val(input[0], input[31]);
    (x1[1], x1[30]) = btf_32_add_sub_avx2_val(input[1], input[30]);
    (x1[2], x1[29]) = btf_32_add_sub_avx2_val(input[2], input[29]);
    (x1[3], x1[28]) = btf_32_add_sub_avx2_val(input[3], input[28]);
    (x1[4], x1[27]) = btf_32_add_sub_avx2_val(input[4], input[27]);
    (x1[5], x1[26]) = btf_32_add_sub_avx2_val(input[5], input[26]);
    (x1[6], x1[25]) = btf_32_add_sub_avx2_val(input[6], input[25]);
    (x1[7], x1[24]) = btf_32_add_sub_avx2_val(input[7], input[24]);
    (x1[8], x1[23]) = btf_32_add_sub_avx2_val(input[8], input[23]);
    (x1[9], x1[22]) = btf_32_add_sub_avx2_val(input[9], input[22]);
    (x1[10], x1[21]) = btf_32_add_sub_avx2_val(input[10], input[21]);
    (x1[11], x1[20]) = btf_32_add_sub_avx2_val(input[11], input[20]);
    (x1[12], x1[19]) = btf_32_add_sub_avx2_val(input[12], input[19]);
    (x1[13], x1[18]) = btf_32_add_sub_avx2_val(input[13], input[18]);
    (x1[14], x1[17]) = btf_32_add_sub_avx2_val(input[14], input[17]);
    (x1[15], x1[16]) = btf_32_add_sub_avx2_val(input[15], input[16]);
    // stage 2
    (x1[0], x1[15]) = btf_32_add_sub_avx2_val(x1[0], x1[15]);
    (x1[1], x1[14]) = btf_32_add_sub_avx2_val(x1[1], x1[14]);
    (x1[2], x1[13]) = btf_32_add_sub_avx2_val(x1[2], x1[13]);
    (x1[3], x1[12]) = btf_32_add_sub_avx2_val(x1[3], x1[12]);
    (x1[4], x1[11]) = btf_32_add_sub_avx2_val(x1[4], x1[11]);
    (x1[5], x1[10]) = btf_32_add_sub_avx2_val(x1[5], x1[10]);
    (x1[6], x1[9]) = btf_32_add_sub_avx2_val(x1[6], x1[9]);
    (x1[7], x1[8]) = btf_32_add_sub_avx2_val(x1[7], x1[8]);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[23], x1[24], _r, cos_bit as i32);
    // stage 3
    (x1[0], x1[7]) = btf_32_add_sub_avx2_val(x1[0], x1[7]);
    (x1[1], x1[6]) = btf_32_add_sub_avx2_val(x1[1], x1[6]);
    (x1[2], x1[5]) = btf_32_add_sub_avx2_val(x1[2], x1[5]);
    (x1[3], x1[4]) = btf_32_add_sub_avx2_val(x1[3], x1[4]);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[23]) = btf_32_add_sub_avx2_val(x1[16], x1[23]);
    (x1[17], x1[22]) = btf_32_add_sub_avx2_val(x1[17], x1[22]);
    (x1[18], x1[21]) = btf_32_add_sub_avx2_val(x1[18], x1[21]);
    (x1[19], x1[20]) = btf_32_add_sub_avx2_val(x1[19], x1[20]);
    (x1[31], x1[24]) = btf_32_add_sub_avx2_val(x1[31], x1[24]);
    (x1[30], x1[25]) = btf_32_add_sub_avx2_val(x1[30], x1[25]);
    (x1[29], x1[26]) = btf_32_add_sub_avx2_val(x1[29], x1[26]);
    (x1[28], x1[27]) = btf_32_add_sub_avx2_val(x1[28], x1[27]);
    // stage 4
    (x1[0], x1[3]) = btf_32_add_sub_avx2_val(x1[0], x1[3]);
    (x1[1], x1[2]) = btf_32_add_sub_avx2_val(x1[1], x1[2]);
    (x1[5], x1[6]) = btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[11]) = btf_32_add_sub_avx2_val(x1[8], x1[11]);
    (x1[9], x1[10]) = btf_32_add_sub_avx2_val(x1[9], x1[10]);
    (x1[15], x1[12]) = btf_32_add_sub_avx2_val(x1[15], x1[12]);
    (x1[14], x1[13]) = btf_32_add_sub_avx2_val(x1[14], x1[13]);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_val(-cospi[16], cospi[48], x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type0_val(-cospi[16], cospi[48], x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_val(-cospi[48], -cospi[16], x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_val(-cospi[48], -cospi[16], x1[21], x1[26], _r, cos_bit as i32);
    // stage 5
    (x1[0], x1[1]) = btf_32_avx2_type0_val(cospi[32], cospi[32], x1[0], x1[1], _r, cos_bit as i32);
    (x1[2], x1[3]) = btf_32_avx2_type1_val(cospi[48], cospi[16], x1[2], x1[3], _r, cos_bit as i32);
    (x1[4], x1[5]) = btf_32_add_sub_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_32_add_sub_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) =
        btf_32_avx2_type0_val(-cospi[16], cospi[48], x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_val(-cospi[48], -cospi[16], x1[10], x1[13], _r, cos_bit as i32);
    (x1[16], x1[19]) = btf_32_add_sub_avx2_val(x1[16], x1[19]);
    (x1[17], x1[18]) = btf_32_add_sub_avx2_val(x1[17], x1[18]);
    (x1[23], x1[20]) = btf_32_add_sub_avx2_val(x1[23], x1[20]);
    (x1[22], x1[21]) = btf_32_add_sub_avx2_val(x1[22], x1[21]);
    (x1[24], x1[27]) = btf_32_add_sub_avx2_val(x1[24], x1[27]);
    (x1[25], x1[26]) = btf_32_add_sub_avx2_val(x1[25], x1[26]);
    (x1[31], x1[28]) = btf_32_add_sub_avx2_val(x1[31], x1[28]);
    (x1[30], x1[29]) = btf_32_add_sub_avx2_val(x1[30], x1[29]);
    // stage 6
    (x1[4], x1[7]) = btf_32_avx2_type1_val(cospi[56], cospi[8], x1[4], x1[7], _r, cos_bit as i32);
    (x1[5], x1[6]) = btf_32_avx2_type1_val(cospi[24], cospi[40], x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[9]) = btf_32_add_sub_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_32_add_sub_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_32_add_sub_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_32_add_sub_avx2_val(x1[15], x1[14]);
    (x1[17], x1[30]) =
        btf_32_avx2_type0_val(-cospi[8], cospi[56], x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_val(-cospi[56], -cospi[8], x1[18], x1[29], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_val(-cospi[40], cospi[24], x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_val(-cospi[24], -cospi[40], x1[22], x1[25], _r, cos_bit as i32);
    // stage 7
    (x1[8], x1[15]) = btf_32_avx2_type1_val(cospi[60], cospi[4], x1[8], x1[15], _r, cos_bit as i32);
    (x1[9], x1[14]) =
        btf_32_avx2_type1_val(cospi[28], cospi[36], x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type1_val(cospi[44], cospi[20], x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type1_val(cospi[12], cospi[52], x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[17]) = btf_32_add_sub_avx2_val(x1[16], x1[17]);
    (x1[19], x1[18]) = btf_32_add_sub_avx2_val(x1[19], x1[18]);
    (x1[20], x1[21]) = btf_32_add_sub_avx2_val(x1[20], x1[21]);
    (x1[23], x1[22]) = btf_32_add_sub_avx2_val(x1[23], x1[22]);
    (x1[24], x1[25]) = btf_32_add_sub_avx2_val(x1[24], x1[25]);
    (x1[27], x1[26]) = btf_32_add_sub_avx2_val(x1[27], x1[26]);
    (x1[28], x1[29]) = btf_32_add_sub_avx2_val(x1[28], x1[29]);
    (x1[31], x1[30]) = btf_32_add_sub_avx2_val(x1[31], x1[30]);
    // stage 8
    (x1[16], x1[31]) =
        btf_32_avx2_type1_val(cospi[62], cospi[2], x1[16], x1[31], _r, cos_bit as i32);
    (x1[17], x1[30]) =
        btf_32_avx2_type1_val(cospi[30], cospi[34], x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type1_val(cospi[46], cospi[18], x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type1_val(cospi[14], cospi[50], x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type1_val(cospi[54], cospi[10], x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type1_val(cospi[22], cospi[42], x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type1_val(cospi[38], cospi[26], x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type1_val(cospi[6], cospi[58], x1[23], x1[24], _r, cos_bit as i32);
    // stage 9
    output[0] = x1[0];
    output[1] = x1[16];
    output[2] = x1[8];
    output[3] = x1[24];
    output[4] = x1[4];
    output[5] = x1[20];
    output[6] = x1[12];
    output[7] = x1[28];
    output[8] = x1[2];
    output[9] = x1[18];
    output[10] = x1[10];
    output[11] = x1[26];
    output[12] = x1[6];
    output[13] = x1[22];
    output[14] = x1[14];
    output[15] = x1[30];
    output[16] = x1[1];
    output[17] = x1[17];
    output[18] = x1[9];
    output[19] = x1[25];
    output[20] = x1[5];
    output[21] = x1[21];
    output[22] = x1[13];
    output[23] = x1[29];
    output[24] = x1[3];
    output[25] = x1[19];
    output[26] = x1[11];
    output[27] = x1[27];
    output[28] = x1[7];
    output[29] = x1[23];
    output[30] = x1[15];
    output[31] = x1[31];
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct32_avx2_body(cos_bit: i8, _op0: impl Fn(isize) -> __m256i, _op1: impl Fn(isize, __m256i)) {
    let mut x1: [__m256i; 32] = [_mm256_setzero_si256(); 32];
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    (x1[0], x1[31]) = btf_32_add_sub_avx2_val(_op0(0_isize), _op0(31_isize));
    (x1[1], x1[30]) = btf_32_add_sub_avx2_val(_op0(1_isize), _op0(30_isize));
    (x1[2], x1[29]) = btf_32_add_sub_avx2_val(_op0(2_isize), _op0(29_isize));
    (x1[3], x1[28]) = btf_32_add_sub_avx2_val(_op0(3_isize), _op0(28_isize));
    (x1[4], x1[27]) = btf_32_add_sub_avx2_val(_op0(4_isize), _op0(27_isize));
    (x1[5], x1[26]) = btf_32_add_sub_avx2_val(_op0(5_isize), _op0(26_isize));
    (x1[6], x1[25]) = btf_32_add_sub_avx2_val(_op0(6_isize), _op0(25_isize));
    (x1[7], x1[24]) = btf_32_add_sub_avx2_val(_op0(7_isize), _op0(24_isize));
    (x1[8], x1[23]) = btf_32_add_sub_avx2_val(_op0(8_isize), _op0(23_isize));
    (x1[9], x1[22]) = btf_32_add_sub_avx2_val(_op0(9_isize), _op0(22_isize));
    (x1[10], x1[21]) = btf_32_add_sub_avx2_val(_op0(10_isize), _op0(21_isize));
    (x1[11], x1[20]) = btf_32_add_sub_avx2_val(_op0(11_isize), _op0(20_isize));
    (x1[12], x1[19]) = btf_32_add_sub_avx2_val(_op0(12_isize), _op0(19_isize));
    (x1[13], x1[18]) = btf_32_add_sub_avx2_val(_op0(13_isize), _op0(18_isize));
    (x1[14], x1[17]) = btf_32_add_sub_avx2_val(_op0(14_isize), _op0(17_isize));
    (x1[15], x1[16]) = btf_32_add_sub_avx2_val(_op0(15_isize), _op0(16_isize));
    (x1[0], x1[15]) = btf_32_add_sub_avx2_val(x1[0], x1[15]);
    (x1[1], x1[14]) = btf_32_add_sub_avx2_val(x1[1], x1[14]);
    (x1[2], x1[13]) = btf_32_add_sub_avx2_val(x1[2], x1[13]);
    (x1[3], x1[12]) = btf_32_add_sub_avx2_val(x1[3], x1[12]);
    (x1[4], x1[11]) = btf_32_add_sub_avx2_val(x1[4], x1[11]);
    (x1[5], x1[10]) = btf_32_add_sub_avx2_val(x1[5], x1[10]);
    (x1[6], x1[9]) = btf_32_add_sub_avx2_val(x1[6], x1[9]);
    (x1[7], x1[8]) = btf_32_add_sub_avx2_val(x1[7], x1[8]);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[23], x1[24], _r, cos_bit as i32);
    (x1[0], x1[7]) = btf_32_add_sub_avx2_val(x1[0], x1[7]);
    (x1[1], x1[6]) = btf_32_add_sub_avx2_val(x1[1], x1[6]);
    (x1[2], x1[5]) = btf_32_add_sub_avx2_val(x1[2], x1[5]);
    (x1[3], x1[4]) = btf_32_add_sub_avx2_val(x1[3], x1[4]);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[23]) = btf_32_add_sub_avx2_val(x1[16], x1[23]);
    (x1[17], x1[22]) = btf_32_add_sub_avx2_val(x1[17], x1[22]);
    (x1[18], x1[21]) = btf_32_add_sub_avx2_val(x1[18], x1[21]);
    (x1[19], x1[20]) = btf_32_add_sub_avx2_val(x1[19], x1[20]);
    (x1[31], x1[24]) = btf_32_add_sub_avx2_val(x1[31], x1[24]);
    (x1[30], x1[25]) = btf_32_add_sub_avx2_val(x1[30], x1[25]);
    (x1[29], x1[26]) = btf_32_add_sub_avx2_val(x1[29], x1[26]);
    (x1[28], x1[27]) = btf_32_add_sub_avx2_val(x1[28], x1[27]);
    (x1[0], x1[3]) = btf_32_add_sub_avx2_val(x1[0], x1[3]);
    (x1[1], x1[2]) = btf_32_add_sub_avx2_val(x1[1], x1[2]);
    (x1[5], x1[6]) = btf_32_avx2_type0_val(-cospi[32], cospi[32], x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[11]) = btf_32_add_sub_avx2_val(x1[8], x1[11]);
    (x1[9], x1[10]) = btf_32_add_sub_avx2_val(x1[9], x1[10]);
    (x1[15], x1[12]) = btf_32_add_sub_avx2_val(x1[15], x1[12]);
    (x1[14], x1[13]) = btf_32_add_sub_avx2_val(x1[14], x1[13]);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_val(-cospi[16], cospi[48], x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type0_val(-cospi[16], cospi[48], x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_val(-cospi[48], -cospi[16], x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_val(-cospi[48], -cospi[16], x1[21], x1[26], _r, cos_bit as i32);
    (x1[0], x1[1]) = btf_32_avx2_type0_val(cospi[32], cospi[32], x1[0], x1[1], _r, cos_bit as i32);
    (x1[2], x1[3]) = btf_32_avx2_type1_val(cospi[48], cospi[16], x1[2], x1[3], _r, cos_bit as i32);
    (x1[4], x1[5]) = btf_32_add_sub_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_32_add_sub_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) =
        btf_32_avx2_type0_val(-cospi[16], cospi[48], x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_val(-cospi[48], -cospi[16], x1[10], x1[13], _r, cos_bit as i32);
    (x1[16], x1[19]) = btf_32_add_sub_avx2_val(x1[16], x1[19]);
    (x1[17], x1[18]) = btf_32_add_sub_avx2_val(x1[17], x1[18]);
    (x1[23], x1[20]) = btf_32_add_sub_avx2_val(x1[23], x1[20]);
    (x1[22], x1[21]) = btf_32_add_sub_avx2_val(x1[22], x1[21]);
    (x1[24], x1[27]) = btf_32_add_sub_avx2_val(x1[24], x1[27]);
    (x1[25], x1[26]) = btf_32_add_sub_avx2_val(x1[25], x1[26]);
    (x1[31], x1[28]) = btf_32_add_sub_avx2_val(x1[31], x1[28]);
    (x1[30], x1[29]) = btf_32_add_sub_avx2_val(x1[30], x1[29]);
    (x1[4], x1[7]) = btf_32_avx2_type1_val(cospi[56], cospi[8], x1[4], x1[7], _r, cos_bit as i32);
    (x1[5], x1[6]) = btf_32_avx2_type1_val(cospi[24], cospi[40], x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[9]) = btf_32_add_sub_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_32_add_sub_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_32_add_sub_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_32_add_sub_avx2_val(x1[15], x1[14]);
    (x1[17], x1[30]) =
        btf_32_avx2_type0_val(-cospi[8], cospi[56], x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_val(-cospi[56], -cospi[8], x1[18], x1[29], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_val(-cospi[40], cospi[24], x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_val(-cospi[24], -cospi[40], x1[22], x1[25], _r, cos_bit as i32);
    (x1[8], x1[15]) = btf_32_avx2_type1_val(cospi[60], cospi[4], x1[8], x1[15], _r, cos_bit as i32);
    (x1[9], x1[14]) =
        btf_32_avx2_type1_val(cospi[28], cospi[36], x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type1_val(cospi[44], cospi[20], x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type1_val(cospi[12], cospi[52], x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[17]) = btf_32_add_sub_avx2_val(x1[16], x1[17]);
    (x1[19], x1[18]) = btf_32_add_sub_avx2_val(x1[19], x1[18]);
    (x1[20], x1[21]) = btf_32_add_sub_avx2_val(x1[20], x1[21]);
    (x1[23], x1[22]) = btf_32_add_sub_avx2_val(x1[23], x1[22]);
    (x1[24], x1[25]) = btf_32_add_sub_avx2_val(x1[24], x1[25]);
    (x1[27], x1[26]) = btf_32_add_sub_avx2_val(x1[27], x1[26]);
    (x1[28], x1[29]) = btf_32_add_sub_avx2_val(x1[28], x1[29]);
    (x1[31], x1[30]) = btf_32_add_sub_avx2_val(x1[31], x1[30]);
    (x1[16], x1[31]) =
        btf_32_avx2_type1_val(cospi[62], cospi[2], x1[16], x1[31], _r, cos_bit as i32);
    (x1[17], x1[30]) =
        btf_32_avx2_type1_val(cospi[30], cospi[34], x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type1_val(cospi[46], cospi[18], x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type1_val(cospi[14], cospi[50], x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type1_val(cospi[54], cospi[10], x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type1_val(cospi[22], cospi[42], x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type1_val(cospi[38], cospi[26], x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type1_val(cospi[6], cospi[58], x1[23], x1[24], _r, cos_bit as i32);
    _op1(0_isize, x1[0]);
    _op1(1_isize, x1[16]);
    _op1(2_isize, x1[8]);
    _op1(3_isize, x1[24]);
    _op1(4_isize, x1[4]);
    _op1(5_isize, x1[20]);
    _op1(6_isize, x1[12]);
    _op1(7_isize, x1[28]);
    _op1(8_isize, x1[2]);
    _op1(9_isize, x1[18]);
    _op1(10_isize, x1[10]);
    _op1(11_isize, x1[26]);
    _op1(12_isize, x1[6]);
    _op1(13_isize, x1[22]);
    _op1(14_isize, x1[14]);
    _op1(15_isize, x1[30]);
    _op1(16_isize, x1[1]);
    _op1(17_isize, x1[17]);
    _op1(18_isize, x1[9]);
    _op1(19_isize, x1[25]);
    _op1(20_isize, x1[5]);
    _op1(21_isize, x1[21]);
    _op1(22_isize, x1[13]);
    _op1(23_isize, x1[29]);
    _op1(24_isize, x1[3]);
    _op1(25_isize, x1[19]);
    _op1(26_isize, x1[11]);
    _op1(27_isize, x1[27]);
    _op1(28_isize, x1[7]);
    _op1(29_isize, x1[23]);
    _op1(30_isize, x1[15]);
    _op1(31_isize, x1[31]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_new_avx2_core(input: &[__m256i; 64], output: &mut [__m256i; 64], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_m32: __m256i = _mm256_set1_epi32(-cospi[32]);
    let mut cospi_p32: __m256i = _mm256_set1_epi32(cospi[32]);
    let mut cospi_m16: __m256i = _mm256_set1_epi32(-cospi[16]);
    let mut cospi_p48: __m256i = _mm256_set1_epi32(cospi[48]);
    let mut cospi_m48: __m256i = _mm256_set1_epi32(-cospi[48]);
    let mut cospi_p16: __m256i = _mm256_set1_epi32(cospi[16]);
    let mut cospi_m08: __m256i = _mm256_set1_epi32(-cospi[8]);
    let mut cospi_p56: __m256i = _mm256_set1_epi32(cospi[56]);
    let mut cospi_m56: __m256i = _mm256_set1_epi32(-cospi[56]);
    let mut cospi_m40: __m256i = _mm256_set1_epi32(-cospi[40]);
    let mut cospi_p24: __m256i = _mm256_set1_epi32(cospi[24]);
    let mut cospi_m24: __m256i = _mm256_set1_epi32(-cospi[24]);
    let mut cospi_p08: __m256i = _mm256_set1_epi32(cospi[8]);
    let mut cospi_p40: __m256i = _mm256_set1_epi32(cospi[40]);
    let mut cospi_p60: __m256i = _mm256_set1_epi32(cospi[60]);
    let mut cospi_p04: __m256i = _mm256_set1_epi32(cospi[4]);
    let mut cospi_p28: __m256i = _mm256_set1_epi32(cospi[28]);
    let mut cospi_p36: __m256i = _mm256_set1_epi32(cospi[36]);
    let mut cospi_p44: __m256i = _mm256_set1_epi32(cospi[44]);
    let mut cospi_p20: __m256i = _mm256_set1_epi32(cospi[20]);
    let mut cospi_p12: __m256i = _mm256_set1_epi32(cospi[12]);
    let mut cospi_p52: __m256i = _mm256_set1_epi32(cospi[52]);
    let mut cospi_m04: __m256i = _mm256_set1_epi32(-cospi[4]);
    let mut cospi_m60: __m256i = _mm256_set1_epi32(-cospi[60]);
    let mut cospi_m36: __m256i = _mm256_set1_epi32(-cospi[36]);
    let mut cospi_m28: __m256i = _mm256_set1_epi32(-cospi[28]);
    let mut cospi_m20: __m256i = _mm256_set1_epi32(-cospi[20]);
    let mut cospi_m44: __m256i = _mm256_set1_epi32(-cospi[44]);
    let mut cospi_m52: __m256i = _mm256_set1_epi32(-cospi[52]);
    let mut cospi_m12: __m256i = _mm256_set1_epi32(-cospi[12]);
    let mut cospi_p62: __m256i = _mm256_set1_epi32(cospi[62]);
    let mut cospi_p02: __m256i = _mm256_set1_epi32(cospi[2]);
    let mut cospi_p30: __m256i = _mm256_set1_epi32(cospi[30]);
    let mut cospi_p34: __m256i = _mm256_set1_epi32(cospi[34]);
    let mut cospi_p46: __m256i = _mm256_set1_epi32(cospi[46]);
    let mut cospi_p18: __m256i = _mm256_set1_epi32(cospi[18]);
    let mut cospi_p14: __m256i = _mm256_set1_epi32(cospi[14]);
    let mut cospi_p50: __m256i = _mm256_set1_epi32(cospi[50]);
    let mut cospi_p54: __m256i = _mm256_set1_epi32(cospi[54]);
    let mut cospi_p10: __m256i = _mm256_set1_epi32(cospi[10]);
    let mut cospi_p22: __m256i = _mm256_set1_epi32(cospi[22]);
    let mut cospi_p42: __m256i = _mm256_set1_epi32(cospi[42]);
    let mut cospi_p38: __m256i = _mm256_set1_epi32(cospi[38]);
    let mut cospi_p26: __m256i = _mm256_set1_epi32(cospi[26]);
    let mut cospi_p06: __m256i = _mm256_set1_epi32(cospi[6]);
    let mut cospi_p58: __m256i = _mm256_set1_epi32(cospi[58]);
    let mut cospi_p63: __m256i = _mm256_set1_epi32(cospi[63]);
    let mut cospi_p01: __m256i = _mm256_set1_epi32(cospi[1]);
    let mut cospi_p31: __m256i = _mm256_set1_epi32(cospi[31]);
    let mut cospi_p33: __m256i = _mm256_set1_epi32(cospi[33]);
    let mut cospi_p47: __m256i = _mm256_set1_epi32(cospi[47]);
    let mut cospi_p17: __m256i = _mm256_set1_epi32(cospi[17]);
    let mut cospi_p15: __m256i = _mm256_set1_epi32(cospi[15]);
    let mut cospi_p49: __m256i = _mm256_set1_epi32(cospi[49]);
    let mut cospi_p55: __m256i = _mm256_set1_epi32(cospi[55]);
    let mut cospi_p09: __m256i = _mm256_set1_epi32(cospi[9]);
    let mut cospi_p23: __m256i = _mm256_set1_epi32(cospi[23]);
    let mut cospi_p41: __m256i = _mm256_set1_epi32(cospi[41]);
    let mut cospi_p39: __m256i = _mm256_set1_epi32(cospi[39]);
    let mut cospi_p25: __m256i = _mm256_set1_epi32(cospi[25]);
    let mut cospi_p07: __m256i = _mm256_set1_epi32(cospi[7]);
    let mut cospi_p57: __m256i = _mm256_set1_epi32(cospi[57]);
    let mut cospi_p59: __m256i = _mm256_set1_epi32(cospi[59]);
    let mut cospi_p05: __m256i = _mm256_set1_epi32(cospi[5]);
    let mut cospi_p27: __m256i = _mm256_set1_epi32(cospi[27]);
    let mut cospi_p37: __m256i = _mm256_set1_epi32(cospi[37]);
    let mut cospi_p43: __m256i = _mm256_set1_epi32(cospi[43]);
    let mut cospi_p21: __m256i = _mm256_set1_epi32(cospi[21]);
    let mut cospi_p11: __m256i = _mm256_set1_epi32(cospi[11]);
    let mut cospi_p53: __m256i = _mm256_set1_epi32(cospi[53]);
    let mut cospi_p51: __m256i = _mm256_set1_epi32(cospi[51]);
    let mut cospi_p13: __m256i = _mm256_set1_epi32(cospi[13]);
    let mut cospi_p19: __m256i = _mm256_set1_epi32(cospi[19]);
    let mut cospi_p45: __m256i = _mm256_set1_epi32(cospi[45]);
    let mut cospi_p35: __m256i = _mm256_set1_epi32(cospi[35]);
    let mut cospi_p29: __m256i = _mm256_set1_epi32(cospi[29]);
    let mut cospi_p03: __m256i = _mm256_set1_epi32(cospi[3]);
    let mut cospi_p61: __m256i = _mm256_set1_epi32(cospi[61]);
    // stage 1
    let mut x1: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    (x1[0], x1[63]) = btf_32_add_sub_avx2_val(input[0], input[63]);
    (x1[1], x1[62]) = btf_32_add_sub_avx2_val(input[1], input[62]);
    (x1[2], x1[61]) = btf_32_add_sub_avx2_val(input[2], input[61]);
    (x1[3], x1[60]) = btf_32_add_sub_avx2_val(input[3], input[60]);
    (x1[4], x1[59]) = btf_32_add_sub_avx2_val(input[4], input[59]);
    (x1[5], x1[58]) = btf_32_add_sub_avx2_val(input[5], input[58]);
    (x1[6], x1[57]) = btf_32_add_sub_avx2_val(input[6], input[57]);
    (x1[7], x1[56]) = btf_32_add_sub_avx2_val(input[7], input[56]);
    (x1[8], x1[55]) = btf_32_add_sub_avx2_val(input[8], input[55]);
    (x1[9], x1[54]) = btf_32_add_sub_avx2_val(input[9], input[54]);
    (x1[10], x1[53]) = btf_32_add_sub_avx2_val(input[10], input[53]);
    (x1[11], x1[52]) = btf_32_add_sub_avx2_val(input[11], input[52]);
    (x1[12], x1[51]) = btf_32_add_sub_avx2_val(input[12], input[51]);
    (x1[13], x1[50]) = btf_32_add_sub_avx2_val(input[13], input[50]);
    (x1[14], x1[49]) = btf_32_add_sub_avx2_val(input[14], input[49]);
    (x1[15], x1[48]) = btf_32_add_sub_avx2_val(input[15], input[48]);
    (x1[16], x1[47]) = btf_32_add_sub_avx2_val(input[16], input[47]);
    (x1[17], x1[46]) = btf_32_add_sub_avx2_val(input[17], input[46]);
    (x1[18], x1[45]) = btf_32_add_sub_avx2_val(input[18], input[45]);
    (x1[19], x1[44]) = btf_32_add_sub_avx2_val(input[19], input[44]);
    (x1[20], x1[43]) = btf_32_add_sub_avx2_val(input[20], input[43]);
    (x1[21], x1[42]) = btf_32_add_sub_avx2_val(input[21], input[42]);
    (x1[22], x1[41]) = btf_32_add_sub_avx2_val(input[22], input[41]);
    (x1[23], x1[40]) = btf_32_add_sub_avx2_val(input[23], input[40]);
    (x1[24], x1[39]) = btf_32_add_sub_avx2_val(input[24], input[39]);
    (x1[25], x1[38]) = btf_32_add_sub_avx2_val(input[25], input[38]);
    (x1[26], x1[37]) = btf_32_add_sub_avx2_val(input[26], input[37]);
    (x1[27], x1[36]) = btf_32_add_sub_avx2_val(input[27], input[36]);
    (x1[28], x1[35]) = btf_32_add_sub_avx2_val(input[28], input[35]);
    (x1[29], x1[34]) = btf_32_add_sub_avx2_val(input[29], input[34]);
    (x1[30], x1[33]) = btf_32_add_sub_avx2_val(input[30], input[33]);
    (x1[31], x1[32]) = btf_32_add_sub_avx2_val(input[31], input[32]);
    // stage 2
    (x1[0], x1[31]) = btf_32_add_sub_avx2_val(x1[0], x1[31]);
    (x1[1], x1[30]) = btf_32_add_sub_avx2_val(x1[1], x1[30]);
    (x1[2], x1[29]) = btf_32_add_sub_avx2_val(x1[2], x1[29]);
    (x1[3], x1[28]) = btf_32_add_sub_avx2_val(x1[3], x1[28]);
    (x1[4], x1[27]) = btf_32_add_sub_avx2_val(x1[4], x1[27]);
    (x1[5], x1[26]) = btf_32_add_sub_avx2_val(x1[5], x1[26]);
    (x1[6], x1[25]) = btf_32_add_sub_avx2_val(x1[6], x1[25]);
    (x1[7], x1[24]) = btf_32_add_sub_avx2_val(x1[7], x1[24]);
    (x1[8], x1[23]) = btf_32_add_sub_avx2_val(x1[8], x1[23]);
    (x1[9], x1[22]) = btf_32_add_sub_avx2_val(x1[9], x1[22]);
    (x1[10], x1[21]) = btf_32_add_sub_avx2_val(x1[10], x1[21]);
    (x1[11], x1[20]) = btf_32_add_sub_avx2_val(x1[11], x1[20]);
    (x1[12], x1[19]) = btf_32_add_sub_avx2_val(x1[12], x1[19]);
    (x1[13], x1[18]) = btf_32_add_sub_avx2_val(x1[13], x1[18]);
    (x1[14], x1[17]) = btf_32_add_sub_avx2_val(x1[14], x1[17]);
    (x1[15], x1[16]) = btf_32_add_sub_avx2_val(x1[15], x1[16]);
    (x1[40], x1[55]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[40], x1[55], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[43], x1[52], _r, cos_bit as i32);
    (x1[44], x1[51]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[44], x1[51], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[45], x1[50], _r, cos_bit as i32);
    (x1[46], x1[49]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[46], x1[49], _r, cos_bit as i32);
    (x1[47], x1[48]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[47], x1[48], _r, cos_bit as i32);
    // stage 3
    (x1[0], x1[15]) = btf_32_add_sub_avx2_val(x1[0], x1[15]);
    (x1[1], x1[14]) = btf_32_add_sub_avx2_val(x1[1], x1[14]);
    (x1[2], x1[13]) = btf_32_add_sub_avx2_val(x1[2], x1[13]);
    (x1[3], x1[12]) = btf_32_add_sub_avx2_val(x1[3], x1[12]);
    (x1[4], x1[11]) = btf_32_add_sub_avx2_val(x1[4], x1[11]);
    (x1[5], x1[10]) = btf_32_add_sub_avx2_val(x1[5], x1[10]);
    (x1[6], x1[9]) = btf_32_add_sub_avx2_val(x1[6], x1[9]);
    (x1[7], x1[8]) = btf_32_add_sub_avx2_val(x1[7], x1[8]);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[23], x1[24], _r, cos_bit as i32);
    (x1[32], x1[47]) = btf_32_add_sub_avx2_val(x1[32], x1[47]);
    (x1[33], x1[46]) = btf_32_add_sub_avx2_val(x1[33], x1[46]);
    (x1[34], x1[45]) = btf_32_add_sub_avx2_val(x1[34], x1[45]);
    (x1[35], x1[44]) = btf_32_add_sub_avx2_val(x1[35], x1[44]);
    (x1[36], x1[43]) = btf_32_add_sub_avx2_val(x1[36], x1[43]);
    (x1[37], x1[42]) = btf_32_add_sub_avx2_val(x1[37], x1[42]);
    (x1[38], x1[41]) = btf_32_add_sub_avx2_val(x1[38], x1[41]);
    (x1[39], x1[40]) = btf_32_add_sub_avx2_val(x1[39], x1[40]);
    (x1[63], x1[48]) = btf_32_add_sub_avx2_val(x1[63], x1[48]);
    (x1[62], x1[49]) = btf_32_add_sub_avx2_val(x1[62], x1[49]);
    (x1[61], x1[50]) = btf_32_add_sub_avx2_val(x1[61], x1[50]);
    (x1[60], x1[51]) = btf_32_add_sub_avx2_val(x1[60], x1[51]);
    (x1[59], x1[52]) = btf_32_add_sub_avx2_val(x1[59], x1[52]);
    (x1[58], x1[53]) = btf_32_add_sub_avx2_val(x1[58], x1[53]);
    (x1[57], x1[54]) = btf_32_add_sub_avx2_val(x1[57], x1[54]);
    (x1[56], x1[55]) = btf_32_add_sub_avx2_val(x1[56], x1[55]);
    // stage 4
    (x1[0], x1[7]) = btf_32_add_sub_avx2_val(x1[0], x1[7]);
    (x1[1], x1[6]) = btf_32_add_sub_avx2_val(x1[1], x1[6]);
    (x1[2], x1[5]) = btf_32_add_sub_avx2_val(x1[2], x1[5]);
    (x1[3], x1[4]) = btf_32_add_sub_avx2_val(x1[3], x1[4]);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[23]) = btf_32_add_sub_avx2_val(x1[16], x1[23]);
    (x1[17], x1[22]) = btf_32_add_sub_avx2_val(x1[17], x1[22]);
    (x1[18], x1[21]) = btf_32_add_sub_avx2_val(x1[18], x1[21]);
    (x1[19], x1[20]) = btf_32_add_sub_avx2_val(x1[19], x1[20]);
    (x1[31], x1[24]) = btf_32_add_sub_avx2_val(x1[31], x1[24]);
    (x1[30], x1[25]) = btf_32_add_sub_avx2_val(x1[30], x1[25]);
    (x1[29], x1[26]) = btf_32_add_sub_avx2_val(x1[29], x1[26]);
    (x1[28], x1[27]) = btf_32_add_sub_avx2_val(x1[28], x1[27]);
    (x1[36], x1[59]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[36], x1[59], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[37], x1[58], _r, cos_bit as i32);
    (x1[38], x1[57]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[38], x1[57], _r, cos_bit as i32);
    (x1[39], x1[56]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[39], x1[56], _r, cos_bit as i32);
    (x1[40], x1[55]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[40], x1[55], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[43], x1[52], _r, cos_bit as i32);
    // stage 5
    (x1[0], x1[3]) = btf_32_add_sub_avx2_val(x1[0], x1[3]);
    (x1[1], x1[2]) = btf_32_add_sub_avx2_val(x1[1], x1[2]);
    (x1[5], x1[6]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[11]) = btf_32_add_sub_avx2_val(x1[8], x1[11]);
    (x1[9], x1[10]) = btf_32_add_sub_avx2_val(x1[9], x1[10]);
    (x1[15], x1[12]) = btf_32_add_sub_avx2_val(x1[15], x1[12]);
    (x1[14], x1[13]) = btf_32_add_sub_avx2_val(x1[14], x1[13]);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[21], x1[26], _r, cos_bit as i32);
    (x1[32], x1[39]) = btf_32_add_sub_avx2_val(x1[32], x1[39]);
    (x1[33], x1[38]) = btf_32_add_sub_avx2_val(x1[33], x1[38]);
    (x1[34], x1[37]) = btf_32_add_sub_avx2_val(x1[34], x1[37]);
    (x1[35], x1[36]) = btf_32_add_sub_avx2_val(x1[35], x1[36]);
    (x1[47], x1[40]) = btf_32_add_sub_avx2_val(x1[47], x1[40]);
    (x1[46], x1[41]) = btf_32_add_sub_avx2_val(x1[46], x1[41]);
    (x1[45], x1[42]) = btf_32_add_sub_avx2_val(x1[45], x1[42]);
    (x1[44], x1[43]) = btf_32_add_sub_avx2_val(x1[44], x1[43]);
    (x1[48], x1[55]) = btf_32_add_sub_avx2_val(x1[48], x1[55]);
    (x1[49], x1[54]) = btf_32_add_sub_avx2_val(x1[49], x1[54]);
    (x1[50], x1[53]) = btf_32_add_sub_avx2_val(x1[50], x1[53]);
    (x1[51], x1[52]) = btf_32_add_sub_avx2_val(x1[51], x1[52]);
    (x1[63], x1[56]) = btf_32_add_sub_avx2_val(x1[63], x1[56]);
    (x1[62], x1[57]) = btf_32_add_sub_avx2_val(x1[62], x1[57]);
    (x1[61], x1[58]) = btf_32_add_sub_avx2_val(x1[61], x1[58]);
    (x1[60], x1[59]) = btf_32_add_sub_avx2_val(x1[60], x1[59]);
    // stage 6
    (x1[0], x1[1]) =
        btf_32_avx2_type0_new_val(cospi_p32, cospi_p32, x1[0], x1[1], _r, cos_bit as i32);
    (x1[2], x1[3]) =
        btf_32_avx2_type1_new_val(cospi_p48, cospi_p16, x1[2], x1[3], _r, cos_bit as i32);
    (x1[4], x1[5]) = btf_32_add_sub_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_32_add_sub_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[10], x1[13], _r, cos_bit as i32);
    (x1[16], x1[19]) = btf_32_add_sub_avx2_val(x1[16], x1[19]);
    (x1[17], x1[18]) = btf_32_add_sub_avx2_val(x1[17], x1[18]);
    (x1[23], x1[20]) = btf_32_add_sub_avx2_val(x1[23], x1[20]);
    (x1[22], x1[21]) = btf_32_add_sub_avx2_val(x1[22], x1[21]);
    (x1[24], x1[27]) = btf_32_add_sub_avx2_val(x1[24], x1[27]);
    (x1[25], x1[26]) = btf_32_add_sub_avx2_val(x1[25], x1[26]);
    (x1[31], x1[28]) = btf_32_add_sub_avx2_val(x1[31], x1[28]);
    (x1[30], x1[29]) = btf_32_add_sub_avx2_val(x1[30], x1[29]);
    (x1[34], x1[61]) =
        btf_32_avx2_type0_new_val(cospi_m08, cospi_p56, x1[34], x1[61], _r, cos_bit as i32);
    (x1[35], x1[60]) =
        btf_32_avx2_type0_new_val(cospi_m08, cospi_p56, x1[35], x1[60], _r, cos_bit as i32);
    (x1[36], x1[59]) =
        btf_32_avx2_type0_new_val(cospi_m56, cospi_m08, x1[36], x1[59], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type0_new_val(cospi_m56, cospi_m08, x1[37], x1[58], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m40, cospi_p24, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type0_new_val(cospi_m40, cospi_p24, x1[43], x1[52], _r, cos_bit as i32);
    (x1[44], x1[51]) =
        btf_32_avx2_type0_new_val(cospi_m24, cospi_m40, x1[44], x1[51], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type0_new_val(cospi_m24, cospi_m40, x1[45], x1[50], _r, cos_bit as i32);
    // stage 7
    (x1[4], x1[7]) =
        btf_32_avx2_type1_new_val(cospi_p56, cospi_p08, x1[4], x1[7], _r, cos_bit as i32);
    (x1[5], x1[6]) =
        btf_32_avx2_type1_new_val(cospi_p24, cospi_p40, x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[9]) = btf_32_add_sub_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_32_add_sub_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_32_add_sub_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_32_add_sub_avx2_val(x1[15], x1[14]);
    (x1[17], x1[30]) =
        btf_32_avx2_type0_new_val(cospi_m08, cospi_p56, x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_new_val(cospi_m56, cospi_m08, x1[18], x1[29], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_new_val(cospi_m40, cospi_p24, x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_new_val(cospi_m24, cospi_m40, x1[22], x1[25], _r, cos_bit as i32);
    (x1[32], x1[35]) = btf_32_add_sub_avx2_val(x1[32], x1[35]);
    (x1[33], x1[34]) = btf_32_add_sub_avx2_val(x1[33], x1[34]);
    (x1[39], x1[36]) = btf_32_add_sub_avx2_val(x1[39], x1[36]);
    (x1[38], x1[37]) = btf_32_add_sub_avx2_val(x1[38], x1[37]);
    (x1[40], x1[43]) = btf_32_add_sub_avx2_val(x1[40], x1[43]);
    (x1[41], x1[42]) = btf_32_add_sub_avx2_val(x1[41], x1[42]);
    (x1[47], x1[44]) = btf_32_add_sub_avx2_val(x1[47], x1[44]);
    (x1[46], x1[45]) = btf_32_add_sub_avx2_val(x1[46], x1[45]);
    (x1[48], x1[51]) = btf_32_add_sub_avx2_val(x1[48], x1[51]);
    (x1[49], x1[50]) = btf_32_add_sub_avx2_val(x1[49], x1[50]);
    (x1[55], x1[52]) = btf_32_add_sub_avx2_val(x1[55], x1[52]);
    (x1[54], x1[53]) = btf_32_add_sub_avx2_val(x1[54], x1[53]);
    (x1[56], x1[59]) = btf_32_add_sub_avx2_val(x1[56], x1[59]);
    (x1[57], x1[58]) = btf_32_add_sub_avx2_val(x1[57], x1[58]);
    (x1[63], x1[60]) = btf_32_add_sub_avx2_val(x1[63], x1[60]);
    (x1[62], x1[61]) = btf_32_add_sub_avx2_val(x1[62], x1[61]);
    // stage 8
    (x1[8], x1[15]) =
        btf_32_avx2_type1_new_val(cospi_p60, cospi_p04, x1[8], x1[15], _r, cos_bit as i32);
    (x1[9], x1[14]) =
        btf_32_avx2_type1_new_val(cospi_p28, cospi_p36, x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type1_new_val(cospi_p44, cospi_p20, x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type1_new_val(cospi_p12, cospi_p52, x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[17]) = btf_32_add_sub_avx2_val(x1[16], x1[17]);
    (x1[19], x1[18]) = btf_32_add_sub_avx2_val(x1[19], x1[18]);
    (x1[20], x1[21]) = btf_32_add_sub_avx2_val(x1[20], x1[21]);
    (x1[23], x1[22]) = btf_32_add_sub_avx2_val(x1[23], x1[22]);
    (x1[24], x1[25]) = btf_32_add_sub_avx2_val(x1[24], x1[25]);
    (x1[27], x1[26]) = btf_32_add_sub_avx2_val(x1[27], x1[26]);
    (x1[28], x1[29]) = btf_32_add_sub_avx2_val(x1[28], x1[29]);
    (x1[31], x1[30]) = btf_32_add_sub_avx2_val(x1[31], x1[30]);
    (x1[33], x1[62]) =
        btf_32_avx2_type0_new_val(cospi_m04, cospi_p60, x1[33], x1[62], _r, cos_bit as i32);
    (x1[34], x1[61]) =
        btf_32_avx2_type0_new_val(cospi_m60, cospi_m04, x1[34], x1[61], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type0_new_val(cospi_m36, cospi_p28, x1[37], x1[58], _r, cos_bit as i32);
    (x1[38], x1[57]) =
        btf_32_avx2_type0_new_val(cospi_m28, cospi_m36, x1[38], x1[57], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type0_new_val(cospi_m20, cospi_p44, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m44, cospi_m20, x1[42], x1[53], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type0_new_val(cospi_m52, cospi_p12, x1[45], x1[50], _r, cos_bit as i32);
    (x1[46], x1[49]) =
        btf_32_avx2_type0_new_val(cospi_m12, cospi_m52, x1[46], x1[49], _r, cos_bit as i32);
    // stage 9
    (x1[16], x1[31]) =
        btf_32_avx2_type1_new_val(cospi_p62, cospi_p02, x1[16], x1[31], _r, cos_bit as i32);
    (x1[17], x1[30]) =
        btf_32_avx2_type1_new_val(cospi_p30, cospi_p34, x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type1_new_val(cospi_p46, cospi_p18, x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type1_new_val(cospi_p14, cospi_p50, x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type1_new_val(cospi_p54, cospi_p10, x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type1_new_val(cospi_p22, cospi_p42, x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type1_new_val(cospi_p38, cospi_p26, x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type1_new_val(cospi_p06, cospi_p58, x1[23], x1[24], _r, cos_bit as i32);
    (x1[32], x1[33]) = btf_32_add_sub_avx2_val(x1[32], x1[33]);
    (x1[35], x1[34]) = btf_32_add_sub_avx2_val(x1[35], x1[34]);
    (x1[36], x1[37]) = btf_32_add_sub_avx2_val(x1[36], x1[37]);
    (x1[39], x1[38]) = btf_32_add_sub_avx2_val(x1[39], x1[38]);
    (x1[40], x1[41]) = btf_32_add_sub_avx2_val(x1[40], x1[41]);
    (x1[43], x1[42]) = btf_32_add_sub_avx2_val(x1[43], x1[42]);
    (x1[44], x1[45]) = btf_32_add_sub_avx2_val(x1[44], x1[45]);
    (x1[47], x1[46]) = btf_32_add_sub_avx2_val(x1[47], x1[46]);
    (x1[48], x1[49]) = btf_32_add_sub_avx2_val(x1[48], x1[49]);
    (x1[51], x1[50]) = btf_32_add_sub_avx2_val(x1[51], x1[50]);
    (x1[52], x1[53]) = btf_32_add_sub_avx2_val(x1[52], x1[53]);
    (x1[55], x1[54]) = btf_32_add_sub_avx2_val(x1[55], x1[54]);
    (x1[56], x1[57]) = btf_32_add_sub_avx2_val(x1[56], x1[57]);
    (x1[59], x1[58]) = btf_32_add_sub_avx2_val(x1[59], x1[58]);
    (x1[60], x1[61]) = btf_32_add_sub_avx2_val(x1[60], x1[61]);
    (x1[63], x1[62]) = btf_32_add_sub_avx2_val(x1[63], x1[62]);
    // stage 10
    (x1[32], x1[63]) =
        btf_32_avx2_type1_new_val(cospi_p63, cospi_p01, x1[32], x1[63], _r, cos_bit as i32);
    (x1[33], x1[62]) =
        btf_32_avx2_type1_new_val(cospi_p31, cospi_p33, x1[33], x1[62], _r, cos_bit as i32);
    (x1[34], x1[61]) =
        btf_32_avx2_type1_new_val(cospi_p47, cospi_p17, x1[34], x1[61], _r, cos_bit as i32);
    (x1[35], x1[60]) =
        btf_32_avx2_type1_new_val(cospi_p15, cospi_p49, x1[35], x1[60], _r, cos_bit as i32);
    (x1[36], x1[59]) =
        btf_32_avx2_type1_new_val(cospi_p55, cospi_p09, x1[36], x1[59], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type1_new_val(cospi_p23, cospi_p41, x1[37], x1[58], _r, cos_bit as i32);
    (x1[38], x1[57]) =
        btf_32_avx2_type1_new_val(cospi_p39, cospi_p25, x1[38], x1[57], _r, cos_bit as i32);
    (x1[39], x1[56]) =
        btf_32_avx2_type1_new_val(cospi_p07, cospi_p57, x1[39], x1[56], _r, cos_bit as i32);
    (x1[40], x1[55]) =
        btf_32_avx2_type1_new_val(cospi_p59, cospi_p05, x1[40], x1[55], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type1_new_val(cospi_p27, cospi_p37, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type1_new_val(cospi_p43, cospi_p21, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type1_new_val(cospi_p11, cospi_p53, x1[43], x1[52], _r, cos_bit as i32);
    (x1[44], x1[51]) =
        btf_32_avx2_type1_new_val(cospi_p51, cospi_p13, x1[44], x1[51], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type1_new_val(cospi_p19, cospi_p45, x1[45], x1[50], _r, cos_bit as i32);
    (x1[46], x1[49]) =
        btf_32_avx2_type1_new_val(cospi_p35, cospi_p29, x1[46], x1[49], _r, cos_bit as i32);
    (x1[47], x1[48]) =
        btf_32_avx2_type1_new_val(cospi_p03, cospi_p61, x1[47], x1[48], _r, cos_bit as i32);
    // stage 11
    output[0] = x1[0];
    output[1] = x1[32];
    output[2] = x1[16];
    output[3] = x1[48];
    output[4] = x1[8];
    output[5] = x1[40];
    output[6] = x1[24];
    output[7] = x1[56];
    output[8] = x1[4];
    output[9] = x1[36];
    output[10] = x1[20];
    output[11] = x1[52];
    output[12] = x1[12];
    output[13] = x1[44];
    output[14] = x1[28];
    output[15] = x1[60];
    output[16] = x1[2];
    output[17] = x1[34];
    output[18] = x1[18];
    output[19] = x1[50];
    output[20] = x1[10];
    output[21] = x1[42];
    output[22] = x1[26];
    output[23] = x1[58];
    output[24] = x1[6];
    output[25] = x1[38];
    output[26] = x1[22];
    output[27] = x1[54];
    output[28] = x1[14];
    output[29] = x1[46];
    output[30] = x1[30];
    output[31] = x1[62];
    output[32] = x1[1];
    output[33] = x1[33];
    output[34] = x1[17];
    output[35] = x1[49];
    output[36] = x1[9];
    output[37] = x1[41];
    output[38] = x1[25];
    output[39] = x1[57];
    output[40] = x1[5];
    output[41] = x1[37];
    output[42] = x1[21];
    output[43] = x1[53];
    output[44] = x1[13];
    output[45] = x1[45];
    output[46] = x1[29];
    output[47] = x1[61];
    output[48] = x1[3];
    output[49] = x1[35];
    output[50] = x1[19];
    output[51] = x1[51];
    output[52] = x1[11];
    output[53] = x1[43];
    output[54] = x1[27];
    output[55] = x1[59];
    output[56] = x1[7];
    output[57] = x1[39];
    output[58] = x1[23];
    output[59] = x1[55];
    output[60] = x1[15];
    output[61] = x1[47];
    output[62] = x1[31];
    output[63] = x1[63];
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct64_new_avx2_body(
    cos_bit: i8,
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_m32: __m256i = _mm256_set1_epi32(-cospi[32]);
    let mut cospi_p32: __m256i = _mm256_set1_epi32(cospi[32]);
    let mut cospi_m16: __m256i = _mm256_set1_epi32(-cospi[16]);
    let mut cospi_p48: __m256i = _mm256_set1_epi32(cospi[48]);
    let mut cospi_m48: __m256i = _mm256_set1_epi32(-cospi[48]);
    let mut cospi_p16: __m256i = _mm256_set1_epi32(cospi[16]);
    let mut cospi_m08: __m256i = _mm256_set1_epi32(-cospi[8]);
    let mut cospi_p56: __m256i = _mm256_set1_epi32(cospi[56]);
    let mut cospi_m56: __m256i = _mm256_set1_epi32(-cospi[56]);
    let mut cospi_m40: __m256i = _mm256_set1_epi32(-cospi[40]);
    let mut cospi_p24: __m256i = _mm256_set1_epi32(cospi[24]);
    let mut cospi_m24: __m256i = _mm256_set1_epi32(-cospi[24]);
    let mut cospi_p08: __m256i = _mm256_set1_epi32(cospi[8]);
    let mut cospi_p40: __m256i = _mm256_set1_epi32(cospi[40]);
    let mut cospi_p60: __m256i = _mm256_set1_epi32(cospi[60]);
    let mut cospi_p04: __m256i = _mm256_set1_epi32(cospi[4]);
    let mut cospi_p28: __m256i = _mm256_set1_epi32(cospi[28]);
    let mut cospi_p36: __m256i = _mm256_set1_epi32(cospi[36]);
    let mut cospi_p44: __m256i = _mm256_set1_epi32(cospi[44]);
    let mut cospi_p20: __m256i = _mm256_set1_epi32(cospi[20]);
    let mut cospi_p12: __m256i = _mm256_set1_epi32(cospi[12]);
    let mut cospi_p52: __m256i = _mm256_set1_epi32(cospi[52]);
    let mut cospi_m04: __m256i = _mm256_set1_epi32(-cospi[4]);
    let mut cospi_m60: __m256i = _mm256_set1_epi32(-cospi[60]);
    let mut cospi_m36: __m256i = _mm256_set1_epi32(-cospi[36]);
    let mut cospi_m28: __m256i = _mm256_set1_epi32(-cospi[28]);
    let mut cospi_m20: __m256i = _mm256_set1_epi32(-cospi[20]);
    let mut cospi_m44: __m256i = _mm256_set1_epi32(-cospi[44]);
    let mut cospi_m52: __m256i = _mm256_set1_epi32(-cospi[52]);
    let mut cospi_m12: __m256i = _mm256_set1_epi32(-cospi[12]);
    let mut cospi_p62: __m256i = _mm256_set1_epi32(cospi[62]);
    let mut cospi_p02: __m256i = _mm256_set1_epi32(cospi[2]);
    let mut cospi_p30: __m256i = _mm256_set1_epi32(cospi[30]);
    let mut cospi_p34: __m256i = _mm256_set1_epi32(cospi[34]);
    let mut cospi_p46: __m256i = _mm256_set1_epi32(cospi[46]);
    let mut cospi_p18: __m256i = _mm256_set1_epi32(cospi[18]);
    let mut cospi_p14: __m256i = _mm256_set1_epi32(cospi[14]);
    let mut cospi_p50: __m256i = _mm256_set1_epi32(cospi[50]);
    let mut cospi_p54: __m256i = _mm256_set1_epi32(cospi[54]);
    let mut cospi_p10: __m256i = _mm256_set1_epi32(cospi[10]);
    let mut cospi_p22: __m256i = _mm256_set1_epi32(cospi[22]);
    let mut cospi_p42: __m256i = _mm256_set1_epi32(cospi[42]);
    let mut cospi_p38: __m256i = _mm256_set1_epi32(cospi[38]);
    let mut cospi_p26: __m256i = _mm256_set1_epi32(cospi[26]);
    let mut cospi_p06: __m256i = _mm256_set1_epi32(cospi[6]);
    let mut cospi_p58: __m256i = _mm256_set1_epi32(cospi[58]);
    let mut cospi_p63: __m256i = _mm256_set1_epi32(cospi[63]);
    let mut cospi_p01: __m256i = _mm256_set1_epi32(cospi[1]);
    let mut cospi_p31: __m256i = _mm256_set1_epi32(cospi[31]);
    let mut cospi_p33: __m256i = _mm256_set1_epi32(cospi[33]);
    let mut cospi_p47: __m256i = _mm256_set1_epi32(cospi[47]);
    let mut cospi_p17: __m256i = _mm256_set1_epi32(cospi[17]);
    let mut cospi_p15: __m256i = _mm256_set1_epi32(cospi[15]);
    let mut cospi_p49: __m256i = _mm256_set1_epi32(cospi[49]);
    let mut cospi_p55: __m256i = _mm256_set1_epi32(cospi[55]);
    let mut cospi_p09: __m256i = _mm256_set1_epi32(cospi[9]);
    let mut cospi_p23: __m256i = _mm256_set1_epi32(cospi[23]);
    let mut cospi_p41: __m256i = _mm256_set1_epi32(cospi[41]);
    let mut cospi_p39: __m256i = _mm256_set1_epi32(cospi[39]);
    let mut cospi_p25: __m256i = _mm256_set1_epi32(cospi[25]);
    let mut cospi_p07: __m256i = _mm256_set1_epi32(cospi[7]);
    let mut cospi_p57: __m256i = _mm256_set1_epi32(cospi[57]);
    let mut cospi_p59: __m256i = _mm256_set1_epi32(cospi[59]);
    let mut cospi_p05: __m256i = _mm256_set1_epi32(cospi[5]);
    let mut cospi_p27: __m256i = _mm256_set1_epi32(cospi[27]);
    let mut cospi_p37: __m256i = _mm256_set1_epi32(cospi[37]);
    let mut cospi_p43: __m256i = _mm256_set1_epi32(cospi[43]);
    let mut cospi_p21: __m256i = _mm256_set1_epi32(cospi[21]);
    let mut cospi_p11: __m256i = _mm256_set1_epi32(cospi[11]);
    let mut cospi_p53: __m256i = _mm256_set1_epi32(cospi[53]);
    let mut cospi_p51: __m256i = _mm256_set1_epi32(cospi[51]);
    let mut cospi_p13: __m256i = _mm256_set1_epi32(cospi[13]);
    let mut cospi_p19: __m256i = _mm256_set1_epi32(cospi[19]);
    let mut cospi_p45: __m256i = _mm256_set1_epi32(cospi[45]);
    let mut cospi_p35: __m256i = _mm256_set1_epi32(cospi[35]);
    let mut cospi_p29: __m256i = _mm256_set1_epi32(cospi[29]);
    let mut cospi_p03: __m256i = _mm256_set1_epi32(cospi[3]);
    let mut cospi_p61: __m256i = _mm256_set1_epi32(cospi[61]);
    let mut x1: [__m256i; 64] = [_mm256_setzero_si256(); 64];
    (x1[0], x1[63]) = btf_32_add_sub_avx2_val(_op0(0_isize), _op0(63_isize));
    (x1[1], x1[62]) = btf_32_add_sub_avx2_val(_op0(1_isize), _op0(62_isize));
    (x1[2], x1[61]) = btf_32_add_sub_avx2_val(_op0(2_isize), _op0(61_isize));
    (x1[3], x1[60]) = btf_32_add_sub_avx2_val(_op0(3_isize), _op0(60_isize));
    (x1[4], x1[59]) = btf_32_add_sub_avx2_val(_op0(4_isize), _op0(59_isize));
    (x1[5], x1[58]) = btf_32_add_sub_avx2_val(_op0(5_isize), _op0(58_isize));
    (x1[6], x1[57]) = btf_32_add_sub_avx2_val(_op0(6_isize), _op0(57_isize));
    (x1[7], x1[56]) = btf_32_add_sub_avx2_val(_op0(7_isize), _op0(56_isize));
    (x1[8], x1[55]) = btf_32_add_sub_avx2_val(_op0(8_isize), _op0(55_isize));
    (x1[9], x1[54]) = btf_32_add_sub_avx2_val(_op0(9_isize), _op0(54_isize));
    (x1[10], x1[53]) = btf_32_add_sub_avx2_val(_op0(10_isize), _op0(53_isize));
    (x1[11], x1[52]) = btf_32_add_sub_avx2_val(_op0(11_isize), _op0(52_isize));
    (x1[12], x1[51]) = btf_32_add_sub_avx2_val(_op0(12_isize), _op0(51_isize));
    (x1[13], x1[50]) = btf_32_add_sub_avx2_val(_op0(13_isize), _op0(50_isize));
    (x1[14], x1[49]) = btf_32_add_sub_avx2_val(_op0(14_isize), _op0(49_isize));
    (x1[15], x1[48]) = btf_32_add_sub_avx2_val(_op0(15_isize), _op0(48_isize));
    (x1[16], x1[47]) = btf_32_add_sub_avx2_val(_op0(16_isize), _op0(47_isize));
    (x1[17], x1[46]) = btf_32_add_sub_avx2_val(_op0(17_isize), _op0(46_isize));
    (x1[18], x1[45]) = btf_32_add_sub_avx2_val(_op0(18_isize), _op0(45_isize));
    (x1[19], x1[44]) = btf_32_add_sub_avx2_val(_op0(19_isize), _op0(44_isize));
    (x1[20], x1[43]) = btf_32_add_sub_avx2_val(_op0(20_isize), _op0(43_isize));
    (x1[21], x1[42]) = btf_32_add_sub_avx2_val(_op0(21_isize), _op0(42_isize));
    (x1[22], x1[41]) = btf_32_add_sub_avx2_val(_op0(22_isize), _op0(41_isize));
    (x1[23], x1[40]) = btf_32_add_sub_avx2_val(_op0(23_isize), _op0(40_isize));
    (x1[24], x1[39]) = btf_32_add_sub_avx2_val(_op0(24_isize), _op0(39_isize));
    (x1[25], x1[38]) = btf_32_add_sub_avx2_val(_op0(25_isize), _op0(38_isize));
    (x1[26], x1[37]) = btf_32_add_sub_avx2_val(_op0(26_isize), _op0(37_isize));
    (x1[27], x1[36]) = btf_32_add_sub_avx2_val(_op0(27_isize), _op0(36_isize));
    (x1[28], x1[35]) = btf_32_add_sub_avx2_val(_op0(28_isize), _op0(35_isize));
    (x1[29], x1[34]) = btf_32_add_sub_avx2_val(_op0(29_isize), _op0(34_isize));
    (x1[30], x1[33]) = btf_32_add_sub_avx2_val(_op0(30_isize), _op0(33_isize));
    (x1[31], x1[32]) = btf_32_add_sub_avx2_val(_op0(31_isize), _op0(32_isize));
    (x1[0], x1[31]) = btf_32_add_sub_avx2_val(x1[0], x1[31]);
    (x1[1], x1[30]) = btf_32_add_sub_avx2_val(x1[1], x1[30]);
    (x1[2], x1[29]) = btf_32_add_sub_avx2_val(x1[2], x1[29]);
    (x1[3], x1[28]) = btf_32_add_sub_avx2_val(x1[3], x1[28]);
    (x1[4], x1[27]) = btf_32_add_sub_avx2_val(x1[4], x1[27]);
    (x1[5], x1[26]) = btf_32_add_sub_avx2_val(x1[5], x1[26]);
    (x1[6], x1[25]) = btf_32_add_sub_avx2_val(x1[6], x1[25]);
    (x1[7], x1[24]) = btf_32_add_sub_avx2_val(x1[7], x1[24]);
    (x1[8], x1[23]) = btf_32_add_sub_avx2_val(x1[8], x1[23]);
    (x1[9], x1[22]) = btf_32_add_sub_avx2_val(x1[9], x1[22]);
    (x1[10], x1[21]) = btf_32_add_sub_avx2_val(x1[10], x1[21]);
    (x1[11], x1[20]) = btf_32_add_sub_avx2_val(x1[11], x1[20]);
    (x1[12], x1[19]) = btf_32_add_sub_avx2_val(x1[12], x1[19]);
    (x1[13], x1[18]) = btf_32_add_sub_avx2_val(x1[13], x1[18]);
    (x1[14], x1[17]) = btf_32_add_sub_avx2_val(x1[14], x1[17]);
    (x1[15], x1[16]) = btf_32_add_sub_avx2_val(x1[15], x1[16]);
    (x1[40], x1[55]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[40], x1[55], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[43], x1[52], _r, cos_bit as i32);
    (x1[44], x1[51]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[44], x1[51], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[45], x1[50], _r, cos_bit as i32);
    (x1[46], x1[49]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[46], x1[49], _r, cos_bit as i32);
    (x1[47], x1[48]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[47], x1[48], _r, cos_bit as i32);
    (x1[0], x1[15]) = btf_32_add_sub_avx2_val(x1[0], x1[15]);
    (x1[1], x1[14]) = btf_32_add_sub_avx2_val(x1[1], x1[14]);
    (x1[2], x1[13]) = btf_32_add_sub_avx2_val(x1[2], x1[13]);
    (x1[3], x1[12]) = btf_32_add_sub_avx2_val(x1[3], x1[12]);
    (x1[4], x1[11]) = btf_32_add_sub_avx2_val(x1[4], x1[11]);
    (x1[5], x1[10]) = btf_32_add_sub_avx2_val(x1[5], x1[10]);
    (x1[6], x1[9]) = btf_32_add_sub_avx2_val(x1[6], x1[9]);
    (x1[7], x1[8]) = btf_32_add_sub_avx2_val(x1[7], x1[8]);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[23], x1[24], _r, cos_bit as i32);
    (x1[32], x1[47]) = btf_32_add_sub_avx2_val(x1[32], x1[47]);
    (x1[33], x1[46]) = btf_32_add_sub_avx2_val(x1[33], x1[46]);
    (x1[34], x1[45]) = btf_32_add_sub_avx2_val(x1[34], x1[45]);
    (x1[35], x1[44]) = btf_32_add_sub_avx2_val(x1[35], x1[44]);
    (x1[36], x1[43]) = btf_32_add_sub_avx2_val(x1[36], x1[43]);
    (x1[37], x1[42]) = btf_32_add_sub_avx2_val(x1[37], x1[42]);
    (x1[38], x1[41]) = btf_32_add_sub_avx2_val(x1[38], x1[41]);
    (x1[39], x1[40]) = btf_32_add_sub_avx2_val(x1[39], x1[40]);
    (x1[63], x1[48]) = btf_32_add_sub_avx2_val(x1[63], x1[48]);
    (x1[62], x1[49]) = btf_32_add_sub_avx2_val(x1[62], x1[49]);
    (x1[61], x1[50]) = btf_32_add_sub_avx2_val(x1[61], x1[50]);
    (x1[60], x1[51]) = btf_32_add_sub_avx2_val(x1[60], x1[51]);
    (x1[59], x1[52]) = btf_32_add_sub_avx2_val(x1[59], x1[52]);
    (x1[58], x1[53]) = btf_32_add_sub_avx2_val(x1[58], x1[53]);
    (x1[57], x1[54]) = btf_32_add_sub_avx2_val(x1[57], x1[54]);
    (x1[56], x1[55]) = btf_32_add_sub_avx2_val(x1[56], x1[55]);
    (x1[0], x1[7]) = btf_32_add_sub_avx2_val(x1[0], x1[7]);
    (x1[1], x1[6]) = btf_32_add_sub_avx2_val(x1[1], x1[6]);
    (x1[2], x1[5]) = btf_32_add_sub_avx2_val(x1[2], x1[5]);
    (x1[3], x1[4]) = btf_32_add_sub_avx2_val(x1[3], x1[4]);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[23]) = btf_32_add_sub_avx2_val(x1[16], x1[23]);
    (x1[17], x1[22]) = btf_32_add_sub_avx2_val(x1[17], x1[22]);
    (x1[18], x1[21]) = btf_32_add_sub_avx2_val(x1[18], x1[21]);
    (x1[19], x1[20]) = btf_32_add_sub_avx2_val(x1[19], x1[20]);
    (x1[31], x1[24]) = btf_32_add_sub_avx2_val(x1[31], x1[24]);
    (x1[30], x1[25]) = btf_32_add_sub_avx2_val(x1[30], x1[25]);
    (x1[29], x1[26]) = btf_32_add_sub_avx2_val(x1[29], x1[26]);
    (x1[28], x1[27]) = btf_32_add_sub_avx2_val(x1[28], x1[27]);
    (x1[36], x1[59]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[36], x1[59], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[37], x1[58], _r, cos_bit as i32);
    (x1[38], x1[57]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[38], x1[57], _r, cos_bit as i32);
    (x1[39], x1[56]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[39], x1[56], _r, cos_bit as i32);
    (x1[40], x1[55]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[40], x1[55], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[43], x1[52], _r, cos_bit as i32);
    (x1[0], x1[3]) = btf_32_add_sub_avx2_val(x1[0], x1[3]);
    (x1[1], x1[2]) = btf_32_add_sub_avx2_val(x1[1], x1[2]);
    (x1[5], x1[6]) =
        btf_32_avx2_type0_new_val(cospi_m32, cospi_p32, x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[11]) = btf_32_add_sub_avx2_val(x1[8], x1[11]);
    (x1[9], x1[10]) = btf_32_add_sub_avx2_val(x1[9], x1[10]);
    (x1[15], x1[12]) = btf_32_add_sub_avx2_val(x1[15], x1[12]);
    (x1[14], x1[13]) = btf_32_add_sub_avx2_val(x1[14], x1[13]);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[21], x1[26], _r, cos_bit as i32);
    (x1[32], x1[39]) = btf_32_add_sub_avx2_val(x1[32], x1[39]);
    (x1[33], x1[38]) = btf_32_add_sub_avx2_val(x1[33], x1[38]);
    (x1[34], x1[37]) = btf_32_add_sub_avx2_val(x1[34], x1[37]);
    (x1[35], x1[36]) = btf_32_add_sub_avx2_val(x1[35], x1[36]);
    (x1[47], x1[40]) = btf_32_add_sub_avx2_val(x1[47], x1[40]);
    (x1[46], x1[41]) = btf_32_add_sub_avx2_val(x1[46], x1[41]);
    (x1[45], x1[42]) = btf_32_add_sub_avx2_val(x1[45], x1[42]);
    (x1[44], x1[43]) = btf_32_add_sub_avx2_val(x1[44], x1[43]);
    (x1[48], x1[55]) = btf_32_add_sub_avx2_val(x1[48], x1[55]);
    (x1[49], x1[54]) = btf_32_add_sub_avx2_val(x1[49], x1[54]);
    (x1[50], x1[53]) = btf_32_add_sub_avx2_val(x1[50], x1[53]);
    (x1[51], x1[52]) = btf_32_add_sub_avx2_val(x1[51], x1[52]);
    (x1[63], x1[56]) = btf_32_add_sub_avx2_val(x1[63], x1[56]);
    (x1[62], x1[57]) = btf_32_add_sub_avx2_val(x1[62], x1[57]);
    (x1[61], x1[58]) = btf_32_add_sub_avx2_val(x1[61], x1[58]);
    (x1[60], x1[59]) = btf_32_add_sub_avx2_val(x1[60], x1[59]);
    (x1[0], x1[1]) =
        btf_32_avx2_type0_new_val(cospi_p32, cospi_p32, x1[0], x1[1], _r, cos_bit as i32);
    (x1[2], x1[3]) =
        btf_32_avx2_type1_new_val(cospi_p48, cospi_p16, x1[2], x1[3], _r, cos_bit as i32);
    (x1[4], x1[5]) = btf_32_add_sub_avx2_val(x1[4], x1[5]);
    (x1[7], x1[6]) = btf_32_add_sub_avx2_val(x1[7], x1[6]);
    (x1[9], x1[14]) =
        btf_32_avx2_type0_new_val(cospi_m16, cospi_p48, x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type0_new_val(cospi_m48, cospi_m16, x1[10], x1[13], _r, cos_bit as i32);
    (x1[16], x1[19]) = btf_32_add_sub_avx2_val(x1[16], x1[19]);
    (x1[17], x1[18]) = btf_32_add_sub_avx2_val(x1[17], x1[18]);
    (x1[23], x1[20]) = btf_32_add_sub_avx2_val(x1[23], x1[20]);
    (x1[22], x1[21]) = btf_32_add_sub_avx2_val(x1[22], x1[21]);
    (x1[24], x1[27]) = btf_32_add_sub_avx2_val(x1[24], x1[27]);
    (x1[25], x1[26]) = btf_32_add_sub_avx2_val(x1[25], x1[26]);
    (x1[31], x1[28]) = btf_32_add_sub_avx2_val(x1[31], x1[28]);
    (x1[30], x1[29]) = btf_32_add_sub_avx2_val(x1[30], x1[29]);
    (x1[34], x1[61]) =
        btf_32_avx2_type0_new_val(cospi_m08, cospi_p56, x1[34], x1[61], _r, cos_bit as i32);
    (x1[35], x1[60]) =
        btf_32_avx2_type0_new_val(cospi_m08, cospi_p56, x1[35], x1[60], _r, cos_bit as i32);
    (x1[36], x1[59]) =
        btf_32_avx2_type0_new_val(cospi_m56, cospi_m08, x1[36], x1[59], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type0_new_val(cospi_m56, cospi_m08, x1[37], x1[58], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m40, cospi_p24, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type0_new_val(cospi_m40, cospi_p24, x1[43], x1[52], _r, cos_bit as i32);
    (x1[44], x1[51]) =
        btf_32_avx2_type0_new_val(cospi_m24, cospi_m40, x1[44], x1[51], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type0_new_val(cospi_m24, cospi_m40, x1[45], x1[50], _r, cos_bit as i32);
    (x1[4], x1[7]) =
        btf_32_avx2_type1_new_val(cospi_p56, cospi_p08, x1[4], x1[7], _r, cos_bit as i32);
    (x1[5], x1[6]) =
        btf_32_avx2_type1_new_val(cospi_p24, cospi_p40, x1[5], x1[6], _r, cos_bit as i32);
    (x1[8], x1[9]) = btf_32_add_sub_avx2_val(x1[8], x1[9]);
    (x1[11], x1[10]) = btf_32_add_sub_avx2_val(x1[11], x1[10]);
    (x1[12], x1[13]) = btf_32_add_sub_avx2_val(x1[12], x1[13]);
    (x1[15], x1[14]) = btf_32_add_sub_avx2_val(x1[15], x1[14]);
    (x1[17], x1[30]) =
        btf_32_avx2_type0_new_val(cospi_m08, cospi_p56, x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type0_new_val(cospi_m56, cospi_m08, x1[18], x1[29], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type0_new_val(cospi_m40, cospi_p24, x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type0_new_val(cospi_m24, cospi_m40, x1[22], x1[25], _r, cos_bit as i32);
    (x1[32], x1[35]) = btf_32_add_sub_avx2_val(x1[32], x1[35]);
    (x1[33], x1[34]) = btf_32_add_sub_avx2_val(x1[33], x1[34]);
    (x1[39], x1[36]) = btf_32_add_sub_avx2_val(x1[39], x1[36]);
    (x1[38], x1[37]) = btf_32_add_sub_avx2_val(x1[38], x1[37]);
    (x1[40], x1[43]) = btf_32_add_sub_avx2_val(x1[40], x1[43]);
    (x1[41], x1[42]) = btf_32_add_sub_avx2_val(x1[41], x1[42]);
    (x1[47], x1[44]) = btf_32_add_sub_avx2_val(x1[47], x1[44]);
    (x1[46], x1[45]) = btf_32_add_sub_avx2_val(x1[46], x1[45]);
    (x1[48], x1[51]) = btf_32_add_sub_avx2_val(x1[48], x1[51]);
    (x1[49], x1[50]) = btf_32_add_sub_avx2_val(x1[49], x1[50]);
    (x1[55], x1[52]) = btf_32_add_sub_avx2_val(x1[55], x1[52]);
    (x1[54], x1[53]) = btf_32_add_sub_avx2_val(x1[54], x1[53]);
    (x1[56], x1[59]) = btf_32_add_sub_avx2_val(x1[56], x1[59]);
    (x1[57], x1[58]) = btf_32_add_sub_avx2_val(x1[57], x1[58]);
    (x1[63], x1[60]) = btf_32_add_sub_avx2_val(x1[63], x1[60]);
    (x1[62], x1[61]) = btf_32_add_sub_avx2_val(x1[62], x1[61]);
    (x1[8], x1[15]) =
        btf_32_avx2_type1_new_val(cospi_p60, cospi_p04, x1[8], x1[15], _r, cos_bit as i32);
    (x1[9], x1[14]) =
        btf_32_avx2_type1_new_val(cospi_p28, cospi_p36, x1[9], x1[14], _r, cos_bit as i32);
    (x1[10], x1[13]) =
        btf_32_avx2_type1_new_val(cospi_p44, cospi_p20, x1[10], x1[13], _r, cos_bit as i32);
    (x1[11], x1[12]) =
        btf_32_avx2_type1_new_val(cospi_p12, cospi_p52, x1[11], x1[12], _r, cos_bit as i32);
    (x1[16], x1[17]) = btf_32_add_sub_avx2_val(x1[16], x1[17]);
    (x1[19], x1[18]) = btf_32_add_sub_avx2_val(x1[19], x1[18]);
    (x1[20], x1[21]) = btf_32_add_sub_avx2_val(x1[20], x1[21]);
    (x1[23], x1[22]) = btf_32_add_sub_avx2_val(x1[23], x1[22]);
    (x1[24], x1[25]) = btf_32_add_sub_avx2_val(x1[24], x1[25]);
    (x1[27], x1[26]) = btf_32_add_sub_avx2_val(x1[27], x1[26]);
    (x1[28], x1[29]) = btf_32_add_sub_avx2_val(x1[28], x1[29]);
    (x1[31], x1[30]) = btf_32_add_sub_avx2_val(x1[31], x1[30]);
    (x1[33], x1[62]) =
        btf_32_avx2_type0_new_val(cospi_m04, cospi_p60, x1[33], x1[62], _r, cos_bit as i32);
    (x1[34], x1[61]) =
        btf_32_avx2_type0_new_val(cospi_m60, cospi_m04, x1[34], x1[61], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type0_new_val(cospi_m36, cospi_p28, x1[37], x1[58], _r, cos_bit as i32);
    (x1[38], x1[57]) =
        btf_32_avx2_type0_new_val(cospi_m28, cospi_m36, x1[38], x1[57], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type0_new_val(cospi_m20, cospi_p44, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type0_new_val(cospi_m44, cospi_m20, x1[42], x1[53], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type0_new_val(cospi_m52, cospi_p12, x1[45], x1[50], _r, cos_bit as i32);
    (x1[46], x1[49]) =
        btf_32_avx2_type0_new_val(cospi_m12, cospi_m52, x1[46], x1[49], _r, cos_bit as i32);
    (x1[16], x1[31]) =
        btf_32_avx2_type1_new_val(cospi_p62, cospi_p02, x1[16], x1[31], _r, cos_bit as i32);
    (x1[17], x1[30]) =
        btf_32_avx2_type1_new_val(cospi_p30, cospi_p34, x1[17], x1[30], _r, cos_bit as i32);
    (x1[18], x1[29]) =
        btf_32_avx2_type1_new_val(cospi_p46, cospi_p18, x1[18], x1[29], _r, cos_bit as i32);
    (x1[19], x1[28]) =
        btf_32_avx2_type1_new_val(cospi_p14, cospi_p50, x1[19], x1[28], _r, cos_bit as i32);
    (x1[20], x1[27]) =
        btf_32_avx2_type1_new_val(cospi_p54, cospi_p10, x1[20], x1[27], _r, cos_bit as i32);
    (x1[21], x1[26]) =
        btf_32_avx2_type1_new_val(cospi_p22, cospi_p42, x1[21], x1[26], _r, cos_bit as i32);
    (x1[22], x1[25]) =
        btf_32_avx2_type1_new_val(cospi_p38, cospi_p26, x1[22], x1[25], _r, cos_bit as i32);
    (x1[23], x1[24]) =
        btf_32_avx2_type1_new_val(cospi_p06, cospi_p58, x1[23], x1[24], _r, cos_bit as i32);
    (x1[32], x1[33]) = btf_32_add_sub_avx2_val(x1[32], x1[33]);
    (x1[35], x1[34]) = btf_32_add_sub_avx2_val(x1[35], x1[34]);
    (x1[36], x1[37]) = btf_32_add_sub_avx2_val(x1[36], x1[37]);
    (x1[39], x1[38]) = btf_32_add_sub_avx2_val(x1[39], x1[38]);
    (x1[40], x1[41]) = btf_32_add_sub_avx2_val(x1[40], x1[41]);
    (x1[43], x1[42]) = btf_32_add_sub_avx2_val(x1[43], x1[42]);
    (x1[44], x1[45]) = btf_32_add_sub_avx2_val(x1[44], x1[45]);
    (x1[47], x1[46]) = btf_32_add_sub_avx2_val(x1[47], x1[46]);
    (x1[48], x1[49]) = btf_32_add_sub_avx2_val(x1[48], x1[49]);
    (x1[51], x1[50]) = btf_32_add_sub_avx2_val(x1[51], x1[50]);
    (x1[52], x1[53]) = btf_32_add_sub_avx2_val(x1[52], x1[53]);
    (x1[55], x1[54]) = btf_32_add_sub_avx2_val(x1[55], x1[54]);
    (x1[56], x1[57]) = btf_32_add_sub_avx2_val(x1[56], x1[57]);
    (x1[59], x1[58]) = btf_32_add_sub_avx2_val(x1[59], x1[58]);
    (x1[60], x1[61]) = btf_32_add_sub_avx2_val(x1[60], x1[61]);
    (x1[63], x1[62]) = btf_32_add_sub_avx2_val(x1[63], x1[62]);
    (x1[32], x1[63]) =
        btf_32_avx2_type1_new_val(cospi_p63, cospi_p01, x1[32], x1[63], _r, cos_bit as i32);
    (x1[33], x1[62]) =
        btf_32_avx2_type1_new_val(cospi_p31, cospi_p33, x1[33], x1[62], _r, cos_bit as i32);
    (x1[34], x1[61]) =
        btf_32_avx2_type1_new_val(cospi_p47, cospi_p17, x1[34], x1[61], _r, cos_bit as i32);
    (x1[35], x1[60]) =
        btf_32_avx2_type1_new_val(cospi_p15, cospi_p49, x1[35], x1[60], _r, cos_bit as i32);
    (x1[36], x1[59]) =
        btf_32_avx2_type1_new_val(cospi_p55, cospi_p09, x1[36], x1[59], _r, cos_bit as i32);
    (x1[37], x1[58]) =
        btf_32_avx2_type1_new_val(cospi_p23, cospi_p41, x1[37], x1[58], _r, cos_bit as i32);
    (x1[38], x1[57]) =
        btf_32_avx2_type1_new_val(cospi_p39, cospi_p25, x1[38], x1[57], _r, cos_bit as i32);
    (x1[39], x1[56]) =
        btf_32_avx2_type1_new_val(cospi_p07, cospi_p57, x1[39], x1[56], _r, cos_bit as i32);
    (x1[40], x1[55]) =
        btf_32_avx2_type1_new_val(cospi_p59, cospi_p05, x1[40], x1[55], _r, cos_bit as i32);
    (x1[41], x1[54]) =
        btf_32_avx2_type1_new_val(cospi_p27, cospi_p37, x1[41], x1[54], _r, cos_bit as i32);
    (x1[42], x1[53]) =
        btf_32_avx2_type1_new_val(cospi_p43, cospi_p21, x1[42], x1[53], _r, cos_bit as i32);
    (x1[43], x1[52]) =
        btf_32_avx2_type1_new_val(cospi_p11, cospi_p53, x1[43], x1[52], _r, cos_bit as i32);
    (x1[44], x1[51]) =
        btf_32_avx2_type1_new_val(cospi_p51, cospi_p13, x1[44], x1[51], _r, cos_bit as i32);
    (x1[45], x1[50]) =
        btf_32_avx2_type1_new_val(cospi_p19, cospi_p45, x1[45], x1[50], _r, cos_bit as i32);
    (x1[46], x1[49]) =
        btf_32_avx2_type1_new_val(cospi_p35, cospi_p29, x1[46], x1[49], _r, cos_bit as i32);
    (x1[47], x1[48]) =
        btf_32_avx2_type1_new_val(cospi_p03, cospi_p61, x1[47], x1[48], _r, cos_bit as i32);
    _op1(0_isize, x1[0]);
    _op1(1_isize, x1[32]);
    _op1(2_isize, x1[16]);
    _op1(3_isize, x1[48]);
    _op1(4_isize, x1[8]);
    _op1(5_isize, x1[40]);
    _op1(6_isize, x1[24]);
    _op1(7_isize, x1[56]);
    _op1(8_isize, x1[4]);
    _op1(9_isize, x1[36]);
    _op1(10_isize, x1[20]);
    _op1(11_isize, x1[52]);
    _op1(12_isize, x1[12]);
    _op1(13_isize, x1[44]);
    _op1(14_isize, x1[28]);
    _op1(15_isize, x1[60]);
    _op1(16_isize, x1[2]);
    _op1(17_isize, x1[34]);
    _op1(18_isize, x1[18]);
    _op1(19_isize, x1[50]);
    _op1(20_isize, x1[10]);
    _op1(21_isize, x1[42]);
    _op1(22_isize, x1[26]);
    _op1(23_isize, x1[58]);
    _op1(24_isize, x1[6]);
    _op1(25_isize, x1[38]);
    _op1(26_isize, x1[22]);
    _op1(27_isize, x1[54]);
    _op1(28_isize, x1[14]);
    _op1(29_isize, x1[46]);
    _op1(30_isize, x1[30]);
    _op1(31_isize, x1[62]);
    _op1(32_isize, x1[1]);
    _op1(33_isize, x1[33]);
    _op1(34_isize, x1[17]);
    _op1(35_isize, x1[49]);
    _op1(36_isize, x1[9]);
    _op1(37_isize, x1[41]);
    _op1(38_isize, x1[25]);
    _op1(39_isize, x1[57]);
    _op1(40_isize, x1[5]);
    _op1(41_isize, x1[37]);
    _op1(42_isize, x1[21]);
    _op1(43_isize, x1[53]);
    _op1(44_isize, x1[13]);
    _op1(45_isize, x1[45]);
    _op1(46_isize, x1[29]);
    _op1(47_isize, x1[61]);
    _op1(48_isize, x1[3]);
    _op1(49_isize, x1[35]);
    _op1(50_isize, x1[19]);
    _op1(51_isize, x1[51]);
    _op1(52_isize, x1[11]);
    _op1(53_isize, x1[43]);
    _op1(54_isize, x1[27]);
    _op1(55_isize, x1[59]);
    _op1(56_isize, x1[7]);
    _op1(57_isize, x1[39]);
    _op1(58_isize, x1[23]);
    _op1(59_isize, x1[55]);
    _op1(60_isize, x1[15]);
    _op1(61_isize, x1[47]);
    _op1(62_isize, x1[31]);
    _op1(63_isize, x1[63]);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fadst16x16_new_avx2_core(input: &[__m256i; 16], output: &mut [__m256i; 16], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let __zero: __m256i = _mm256_setzero_si256();
    let _r: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_p16_p48: __m256i = pair_set_w16_epi16(cospi[16] as i16, cospi[48] as i16);
    let mut cospi_p48_m16: __m256i = pair_set_w16_epi16(cospi[48] as i16, -cospi[16] as i16);
    let mut cospi_m48_p16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, cospi[16] as i16);
    let mut cospi_p08_p56: __m256i = pair_set_w16_epi16(cospi[8] as i16, cospi[56] as i16);
    let mut cospi_p56_m08: __m256i = pair_set_w16_epi16(cospi[56] as i16, -cospi[8] as i16);
    let mut cospi_p40_p24: __m256i = pair_set_w16_epi16(cospi[40] as i16, cospi[24] as i16);
    let mut cospi_p24_m40: __m256i = pair_set_w16_epi16(cospi[24] as i16, -cospi[40] as i16);
    let mut cospi_m56_p08: __m256i = pair_set_w16_epi16(-cospi[56] as i16, cospi[8] as i16);
    let mut cospi_m24_p40: __m256i = pair_set_w16_epi16(-cospi[24] as i16, cospi[40] as i16);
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
    x1[0] = input[0];
    x1[1] = _mm256_subs_epi16(__zero, input[15]);
    x1[2] = _mm256_subs_epi16(__zero, input[7]);
    x1[3] = input[8];
    x1[4] = _mm256_subs_epi16(__zero, input[3]);
    x1[5] = input[12];
    x1[6] = input[4];
    x1[7] = _mm256_subs_epi16(__zero, input[11]);
    x1[8] = _mm256_subs_epi16(__zero, input[1]);
    x1[9] = input[14];
    x1[10] = input[6];
    x1[11] = _mm256_subs_epi16(__zero, input[9]);
    x1[12] = input[2];
    x1[13] = _mm256_subs_epi16(__zero, input[13]);
    x1[14] = _mm256_subs_epi16(__zero, input[5]);
    x1[15] = input[10];
    // stage 2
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
    // stage 3
    (x1[0], x1[2]) = btf_16_adds_subs_avx2_val(x1[0], x1[2]);
    (x1[1], x1[3]) = btf_16_adds_subs_avx2_val(x1[1], x1[3]);
    (x1[4], x1[6]) = btf_16_adds_subs_avx2_val(x1[4], x1[6]);
    (x1[5], x1[7]) = btf_16_adds_subs_avx2_val(x1[5], x1[7]);
    (x1[8], x1[10]) = btf_16_adds_subs_avx2_val(x1[8], x1[10]);
    (x1[9], x1[11]) = btf_16_adds_subs_avx2_val(x1[9], x1[11]);
    (x1[12], x1[14]) = btf_16_adds_subs_avx2_val(x1[12], x1[14]);
    (x1[13], x1[15]) = btf_16_adds_subs_avx2_val(x1[13], x1[15]);
    // stage 4
    (x1[4], x1[5]) = btf_16_w16_avx2_val(
        cospi_p16_p48,
        cospi_p48_m16,
        x1[4],
        x1[5],
        _r,
        cos_bit as i32,
    );
    (x1[6], x1[7]) = btf_16_w16_avx2_val(
        cospi_m48_p16,
        cospi_p16_p48,
        x1[6],
        x1[7],
        _r,
        cos_bit as i32,
    );
    (x1[12], x1[13]) = btf_16_w16_avx2_val(
        cospi_p16_p48,
        cospi_p48_m16,
        x1[12],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[14], x1[15]) = btf_16_w16_avx2_val(
        cospi_m48_p16,
        cospi_p16_p48,
        x1[14],
        x1[15],
        _r,
        cos_bit as i32,
    );
    // stage 5
    (x1[0], x1[4]) = btf_16_adds_subs_avx2_val(x1[0], x1[4]);
    (x1[1], x1[5]) = btf_16_adds_subs_avx2_val(x1[1], x1[5]);
    (x1[2], x1[6]) = btf_16_adds_subs_avx2_val(x1[2], x1[6]);
    (x1[3], x1[7]) = btf_16_adds_subs_avx2_val(x1[3], x1[7]);
    (x1[8], x1[12]) = btf_16_adds_subs_avx2_val(x1[8], x1[12]);
    (x1[9], x1[13]) = btf_16_adds_subs_avx2_val(x1[9], x1[13]);
    (x1[10], x1[14]) = btf_16_adds_subs_avx2_val(x1[10], x1[14]);
    (x1[11], x1[15]) = btf_16_adds_subs_avx2_val(x1[11], x1[15]);
    // stage 6
    (x1[8], x1[9]) = btf_16_w16_avx2_val(
        cospi_p08_p56,
        cospi_p56_m08,
        x1[8],
        x1[9],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[11]) = btf_16_w16_avx2_val(
        cospi_p40_p24,
        cospi_p24_m40,
        x1[10],
        x1[11],
        _r,
        cos_bit as i32,
    );
    (x1[12], x1[13]) = btf_16_w16_avx2_val(
        cospi_m56_p08,
        cospi_p08_p56,
        x1[12],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[14], x1[15]) = btf_16_w16_avx2_val(
        cospi_m24_p40,
        cospi_p40_p24,
        x1[14],
        x1[15],
        _r,
        cos_bit as i32,
    );
    // stage 7
    (x1[0], x1[8]) = btf_16_adds_subs_avx2_val(x1[0], x1[8]);
    (x1[1], x1[9]) = btf_16_adds_subs_avx2_val(x1[1], x1[9]);
    (x1[2], x1[10]) = btf_16_adds_subs_avx2_val(x1[2], x1[10]);
    (x1[3], x1[11]) = btf_16_adds_subs_avx2_val(x1[3], x1[11]);
    (x1[4], x1[12]) = btf_16_adds_subs_avx2_val(x1[4], x1[12]);
    (x1[5], x1[13]) = btf_16_adds_subs_avx2_val(x1[5], x1[13]);
    (x1[6], x1[14]) = btf_16_adds_subs_avx2_val(x1[6], x1[14]);
    (x1[7], x1[15]) = btf_16_adds_subs_avx2_val(x1[7], x1[15]);
    // stage 8
    (x1[0], x1[1]) = btf_16_w16_avx2_val(
        cospi_p02_p62,
        cospi_p62_m02,
        x1[0],
        x1[1],
        _r,
        cos_bit as i32,
    );
    (x1[2], x1[3]) = btf_16_w16_avx2_val(
        cospi_p10_p54,
        cospi_p54_m10,
        x1[2],
        x1[3],
        _r,
        cos_bit as i32,
    );
    (x1[4], x1[5]) = btf_16_w16_avx2_val(
        cospi_p18_p46,
        cospi_p46_m18,
        x1[4],
        x1[5],
        _r,
        cos_bit as i32,
    );
    (x1[6], x1[7]) = btf_16_w16_avx2_val(
        cospi_p26_p38,
        cospi_p38_m26,
        x1[6],
        x1[7],
        _r,
        cos_bit as i32,
    );
    (x1[8], x1[9]) = btf_16_w16_avx2_val(
        cospi_p34_p30,
        cospi_p30_m34,
        x1[8],
        x1[9],
        _r,
        cos_bit as i32,
    );
    (x1[10], x1[11]) = btf_16_w16_avx2_val(
        cospi_p42_p22,
        cospi_p22_m42,
        x1[10],
        x1[11],
        _r,
        cos_bit as i32,
    );
    (x1[12], x1[13]) = btf_16_w16_avx2_val(
        cospi_p50_p14,
        cospi_p14_m50,
        x1[12],
        x1[13],
        _r,
        cos_bit as i32,
    );
    (x1[14], x1[15]) = btf_16_w16_avx2_val(
        cospi_p58_p06,
        cospi_p06_m58,
        x1[14],
        x1[15],
        _r,
        cos_bit as i32,
    );
    // stage 9
    output[0] = x1[1];
    output[1] = x1[14];
    output[2] = x1[3];
    output[3] = x1[12];
    output[4] = x1[5];
    output[5] = x1[10];
    output[6] = x1[7];
    output[7] = x1[8];
    output[8] = x1[9];
    output[9] = x1[6];
    output[10] = x1[11];
    output[11] = x1[4];
    output[12] = x1[13];
    output[13] = x1[2];
    output[14] = x1[15];
    output[15] = x1[0];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fadst16x16_new_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 16] = core::ptr::read(input as *const [__m256i; 16]);
    fadst16x16_new_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fidentity16x16_new_avx2_core(input: &[__m256i; 16], output: &mut [__m256i; 16], cos_bit: i8) {
    let _ = cos_bit;
    let one: __m256i = _mm256_set1_epi16(1);
    for i in 0..16 {
        let a_lo: __m256i = _mm256_unpacklo_epi16(input[i as usize], one);
        let a_hi: __m256i = _mm256_unpackhi_epi16(input[i as usize], one);
        let b_lo: __m256i = scale_round_avx2(a_lo, 2 * NewSqrt2);
        let b_hi: __m256i = scale_round_avx2(a_hi, 2 * NewSqrt2);
        output[i as usize] = _mm256_packs_epi32(b_lo, b_hi);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fidentity16x16_new_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m256i`), `output` (>= 16 `__m256i`).
    let input_v: [__m256i; 16] = core::ptr::read(input as *const [__m256i; 16]);
    fidentity16x16_new_avx2_core(&input_v, &mut *(output as *mut [__m256i; 16]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fidentity16x32_avx2_core(input: &[__m256i; 32], output: &mut [__m256i; 32], cos_bit: i8) {
    let _ = cos_bit;
    for i in 0..32 {
        output[i as usize] = _mm256_slli_epi16::<{ 2 }>(input[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fidentity16x32_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 32 `__m256i`), `output` (>= 32 `__m256i`).
    let input_v: [__m256i; 32] = core::ptr::read(input as *const [__m256i; 32]);
    fidentity16x32_avx2_core(&input_v, &mut *(output as *mut [__m256i; 32]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_output_32bit_w16_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
    _op2: impl Fn(isize) -> __m256i,
) {
    for i in 0..out_size {
        _op1(((stride * i) as isize) * 4_isize, _op0(i as isize));
        _op1(
            (((stride * i) as isize) + 8_isize) * 4_isize,
            _op2(i as isize),
        );
    }
}

// Store 8 16 bit values. Sign extend the values.
#[inline]
#[target_feature(enable = "avx2")]
fn store_buffer_16bit_to_32bit_w16_avx2_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    let mut out: isize = 0;
    for i in 0..out_size {
        _op1(
            out * 4_isize,
            _mm256_cvtepi16_epi32(_mm256_castsi256_si128(_op0(i as isize))),
        );
        _op1(
            (out + 8_isize) * 4_isize,
            _mm256_cvtepi16_epi32(_mm256_extracti128_si256::<1>(_op0(i as isize))),
        );
        out = out + (stride as isize);
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_rect_16bit_to_32bit_avx2_body(a: __m256i, _op0: impl Fn(isize, __m256i)) {
    let one: __m256i = _mm256_set1_epi16(1);
    let a_reoder: __m256i = _mm256_permute4x64_epi64::<0xd8>(a);
    let a_lo: __m256i = _mm256_unpacklo_epi16(a_reoder, one);
    let a_hi: __m256i = _mm256_unpackhi_epi16(a_reoder, one);
    let b_lo: __m256i = scale_round_avx2(a_lo, NewSqrt2);
    let b_hi: __m256i = scale_round_avx2(a_hi, NewSqrt2);
    _op0(0_isize, b_lo);
    _op0(8_isize * 4_isize, b_hi);
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_rect_buffer_16bit_to_32bit_w16_avx2_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m256i,
    _op1: impl Fn(isize, __m256i),
) {
    for i in 0..out_size {
        store_rect_16bit_to_32bit_avx2_body(_op0(i as isize), |o, v| {
            _op1((((i * stride) as isize) * 4_isize) + o, v)
        });
    }
}

static col_txfm16x32_arr: [transform_1d_avx2; (TX_TYPES) as usize] = [
    Some(fdct16x32_avx2),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(fidentity16x32_avx2),
    Some(fdct16x32_avx2),
    Some(fidentity16x32_avx2),
    None,
    None,
    None,
    None,
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
static row_txfm16x32_arr: [transform_1d_avx2; (TX_TYPES) as usize] = [
    Some(fdct16x32_avx2),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(fidentity16x32_avx2),
    Some(fidentity16x32_avx2),
    Some(fdct16x32_avx2),
    None,
    None,
    None,
    None,
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
static col_txfm16x16_arr: [transform_1d_avx2; (TX_TYPES) as usize] = [
    Some(fdct16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fdct16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fdct16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
    Some(fdct16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
static row_txfm16x16_arr: [transform_1d_avx2; (TX_TYPES) as usize] = [
    Some(fdct16x16_new_avx2),
    Some(fdct16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fdct16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
    Some(fdct16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
    Some(fadst16x16_new_avx2),
    Some(fidentity16x16_new_avx2),
    Some(fadst16x16_new_avx2),
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
#[inline]
#[target_feature(enable = "avx2")]
fn load_buffer_and_round_shift_ref_body(
    (stride, out, bit): (i32, &mut [__m128i; 8], i32),
    _op0: impl Fn(isize) -> __m128i,
) {
    out[0] = _op0(((0 * stride) as isize) * 2_isize);
    out[1] = _op0(((1 * stride) as isize) * 2_isize);
    out[2] = _op0(((2 * stride) as isize) * 2_isize);
    out[3] = _op0(((3 * stride) as isize) * 2_isize);
    out[4] = _op0(((4 * stride) as isize) * 2_isize);
    out[5] = _op0(((5 * stride) as isize) * 2_isize);
    out[6] = _op0(((6 * stride) as isize) * 2_isize);
    out[7] = _op0(((7 * stride) as isize) * 2_isize);
    out[0] = _mm_sll_epi16(out[0], _mm_cvtsi32_si128(bit));
    out[1] = _mm_sll_epi16(out[1], _mm_cvtsi32_si128(bit));
    out[2] = _mm_sll_epi16(out[2], _mm_cvtsi32_si128(bit));
    out[3] = _mm_sll_epi16(out[3], _mm_cvtsi32_si128(bit));
    out[4] = _mm_sll_epi16(out[4], _mm_cvtsi32_si128(bit));
    out[5] = _mm_sll_epi16(out[5], _mm_cvtsi32_si128(bit));
    out[6] = _mm_sll_epi16(out[6], _mm_cvtsi32_si128(bit));
    out[7] = _mm_sll_epi16(out[7], _mm_cvtsi32_si128(bit));
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn load_buffer_and_round_shift_ref(
    in_: *const i16,
    stride: i32,
    out: &mut [__m128i; 8],
    bit: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`in_`) are valid for the region and alignment accessed by `load_buffer_and_round_shift_ref`.
    load_buffer_and_round_shift_ref_body((stride, out, bit), _rda_b(in_));
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_buffer_and_flip_round_shift_ref_body(
    (stride, out, bit): (i32, &mut [__m128i; 8], i32),
    _op0: impl Fn(isize) -> __m128i,
) {
    out[7] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((0 * stride) as isize) * 2_isize) + o)
    });
    out[6] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((1 * stride) as isize) * 2_isize) + o)
    });
    out[5] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((2 * stride) as isize) * 2_isize) + o)
    });
    out[4] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((3 * stride) as isize) * 2_isize) + o)
    });
    out[3] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((4 * stride) as isize) * 2_isize) + o)
    });
    out[2] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((5 * stride) as isize) * 2_isize) + o)
    });
    out[1] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((6 * stride) as isize) * 2_isize) + o)
    });
    out[0] = crate::simd::av1__common__x86__av1_txfm_sse2::load_16bit_to_16bit_body(|o| {
        _op0((((7 * stride) as isize) * 2_isize) + o)
    });
    out[7] = _mm_sll_epi16(out[7], _mm_cvtsi32_si128(bit));
    out[6] = _mm_sll_epi16(out[6], _mm_cvtsi32_si128(bit));
    out[5] = _mm_sll_epi16(out[5], _mm_cvtsi32_si128(bit));
    out[4] = _mm_sll_epi16(out[4], _mm_cvtsi32_si128(bit));
    out[3] = _mm_sll_epi16(out[3], _mm_cvtsi32_si128(bit));
    out[2] = _mm_sll_epi16(out[2], _mm_cvtsi32_si128(bit));
    out[1] = _mm_sll_epi16(out[1], _mm_cvtsi32_si128(bit));
    out[0] = _mm_sll_epi16(out[0], _mm_cvtsi32_si128(bit));
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn load_buffer_and_flip_round_shift_ref(
    in_: *const i16,
    stride: i32,
    out: &mut [__m128i; 8],
    bit: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`in_`) are valid for the region and alignment accessed by `load_buffer_and_flip_round_shift_ref`.
    load_buffer_and_flip_round_shift_ref_body((stride, out, bit), _rda_b(in_));
}

// aa0:    00 10 01 11  02 12 03 13 | 40 50 41 51  42 52 43 53
// aa1:    04 14 05 15  06 16 07 17 | 44 54 45 55  46 56 47 57
// aa2:    20 30 21 31  22 32 23 33 | 60 70 61 71  62 72 63 73
// aa3:    24 34 25 35  26 36 27 37 | 64 74 65 75  66 76 67 77
// Unpack 32 bit elements resulting in:
// bb0: 00 10 20 30  01 11 21 31 | 40 50 60 70  41 51 61 71
// bb1: 02 12 22 32  03 13 23 33 | 42 52 62 72  43 53 63 73
// bb2: 04 14 24 34  05 15 25 35 | 44 54 64 74  45 55 65 75
// bb2: 06 16 26 36  07 17 27 37 | 46 56 66 76  47 57 67 77
// bb0: 00 10 20 30 40 50 60 70| 01 11 21 31 41 51 61 71
// bb1: 02 12 22 32 42 52 62 72| 03 13 23 33 43 53 63 73
// bb2: 04 14 24 34 44 54 64 74| 05 15 25 35 45 55 65 75
// bb2: 06 16 26 36 46 56 66 76| 07 17 27 37 47 57 67 77
#[inline]
#[target_feature(enable = "avx2")]
fn transpose_round_shift_flip_8x8_core(in_: &[__m128i; 8], out: &mut [__m128i; 8], mut bit: i32) {
    let mut c0: __m256i;
    let mut c1: __m256i;
    let mut c2: __m256i;
    let mut c3: __m256i;
    bit = -bit;
    let rounding: __m256i = _mm256_set1_epi16((1 << (bit - 1)) as i16);
    let s04: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[0]), in_[4]);
    let s15: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[1]), in_[5]);
    let s26: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[2]), in_[6]);
    let s37: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[3]), in_[7]);
    let a0: __m256i = _mm256_adds_epi16(s04, rounding);
    let a1: __m256i = _mm256_adds_epi16(s15, rounding);
    let a2: __m256i = _mm256_adds_epi16(s26, rounding);
    let a3: __m256i = _mm256_adds_epi16(s37, rounding);
    // b0: 00 01 02 03  04 05 06 07 | 40 41 42 43  44 45 46 47
    // b1: 10 11 12 13  14 15 16 17 | 50 51 52 53  54 55 56 57
    // b2: 20 21 22 23  24 25 26 27 | 60 61 62 63  64 65 66 67
    // b3: 30 31 32 33  34 35 36 37 | 70 71 72 73  74 75 76 77
    let b0: __m256i = _mm256_sra_epi16(a0, _mm_cvtsi32_si128(bit));
    let b1: __m256i = _mm256_sra_epi16(a1, _mm_cvtsi32_si128(bit));
    let b2: __m256i = _mm256_sra_epi16(a2, _mm_cvtsi32_si128(bit));
    let b3: __m256i = _mm256_sra_epi16(a3, _mm_cvtsi32_si128(bit));
    TRANSPOSE_8X8_AVX2!(b0, b1, b2, b3, c0, c1, c2, c3);
    // Unpack 64 bit elements resulting in:
    // out[7]: 00 10 20 30  40 50 60 70
    // out[6]: 01 11 21 31  41 51 61 71
    // out[5]: 02 12 22 32  42 52 62 72
    // out[4]: 03 13 23 33  43 53 63 73
    // out[3]: 04 14 24 34  44 54 64 74
    // out[2]: 05 15 25 35  45 55 65 75
    // out[1]: 06 16 26 36  46 56 66 76
    // out[0]: 07 17 27 37  47 57 67 77
    out[7] = _mm256_castsi256_si128(c0);
    out[6] = _mm256_extractf128_si256::<1>(c0);
    out[5] = _mm256_castsi256_si128(c1);
    out[4] = _mm256_extractf128_si256::<1>(c1);
    out[3] = _mm256_castsi256_si128(c2);
    out[2] = _mm256_extractf128_si256::<1>(c2);
    out[1] = _mm256_castsi256_si128(c3);
    out[0] = _mm256_extractf128_si256::<1>(c3);
}

#[inline]
#[target_feature(enable = "avx2")]
fn transpose_round_shift_flip_8x8_body(
    mut bit: i32,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    let mut c0: __m256i;
    let mut c1: __m256i;
    let mut c2: __m256i;
    let mut c3: __m256i;
    bit = -bit;
    let rounding: __m256i = _mm256_set1_epi16((1 << (bit - 1)) as i16);
    let s04: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(0_isize)), _op0(4_isize));
    let s15: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(1_isize)), _op0(5_isize));
    let s26: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(2_isize)), _op0(6_isize));
    let s37: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(3_isize)), _op0(7_isize));
    let a0: __m256i = _mm256_adds_epi16(s04, rounding);
    let a1: __m256i = _mm256_adds_epi16(s15, rounding);
    let a2: __m256i = _mm256_adds_epi16(s26, rounding);
    let a3: __m256i = _mm256_adds_epi16(s37, rounding);
    let b0: __m256i = _mm256_sra_epi16(a0, _mm_cvtsi32_si128(bit));
    let b1: __m256i = _mm256_sra_epi16(a1, _mm_cvtsi32_si128(bit));
    let b2: __m256i = _mm256_sra_epi16(a2, _mm_cvtsi32_si128(bit));
    let b3: __m256i = _mm256_sra_epi16(a3, _mm_cvtsi32_si128(bit));
    TRANSPOSE_8X8_AVX2!(b0, b1, b2, b3, c0, c1, c2, c3);
    _op1(7_isize, _mm256_castsi256_si128(c0));
    _op1(6_isize, _mm256_extractf128_si256::<1>(c0));
    _op1(5_isize, _mm256_castsi256_si128(c1));
    _op1(4_isize, _mm256_extractf128_si256::<1>(c1));
    _op1(3_isize, _mm256_castsi256_si128(c2));
    _op1(2_isize, _mm256_extractf128_si256::<1>(c2));
    _op1(1_isize, _mm256_castsi256_si128(c3));
    _op1(0_isize, _mm256_extractf128_si256::<1>(c3));
}

#[inline]
#[target_feature(enable = "avx2")]
fn transpose_round_shift_8x8_core(in_: &[__m128i; 8], out: &mut [__m128i; 8], mut bit: i32) {
    let mut c0: __m256i;
    let mut c1: __m256i;
    let mut c2: __m256i;
    let mut c3: __m256i;
    bit = -bit;
    let rounding: __m256i = _mm256_set1_epi16((1 << (bit - 1)) as i16);
    let s04: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[0]), in_[4]);
    let s15: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[1]), in_[5]);
    let s26: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[2]), in_[6]);
    let s37: __m256i = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(in_[3]), in_[7]);
    let a0: __m256i = _mm256_adds_epi16(s04, rounding);
    let a1: __m256i = _mm256_adds_epi16(s15, rounding);
    let a2: __m256i = _mm256_adds_epi16(s26, rounding);
    let a3: __m256i = _mm256_adds_epi16(s37, rounding);
    // b0: 00 01 02 03  04 05 06 07 | 40 41 42 43  44 45 46 47
    // b1: 10 11 12 13  14 15 16 17 | 50 51 52 53  54 55 56 57
    // b2: 20 21 22 23  24 25 26 27 | 60 61 62 63  64 65 66 67
    // b3: 30 31 32 33  34 35 36 37 | 70 71 72 73  74 75 76 77
    let b0: __m256i = _mm256_sra_epi16(a0, _mm_cvtsi32_si128(bit));
    let b1: __m256i = _mm256_sra_epi16(a1, _mm_cvtsi32_si128(bit));
    let b2: __m256i = _mm256_sra_epi16(a2, _mm_cvtsi32_si128(bit));
    let b3: __m256i = _mm256_sra_epi16(a3, _mm_cvtsi32_si128(bit));
    TRANSPOSE_8X8_AVX2!(b0, b1, b2, b3, c0, c1, c2, c3);
    // Unpack 64 bit elements resulting in:
    // out[7]: 00 10 20 30  40 50 60 70
    // out[6]: 01 11 21 31  41 51 61 71
    // out[5]: 02 12 22 32  42 52 62 72
    // out[4]: 03 13 23 33  43 53 63 73
    // out[3]: 04 14 24 34  44 54 64 74
    // out[2]: 05 15 25 35  45 55 65 75
    // out[1]: 06 16 26 36  46 56 66 76
    // out[0]: 07 17 27 37  47 57 67 77
    out[0] = _mm256_castsi256_si128(c0);
    out[1] = _mm256_extractf128_si256::<1>(c0);
    out[2] = _mm256_castsi256_si128(c1);
    out[3] = _mm256_extractf128_si256::<1>(c1);
    out[4] = _mm256_castsi256_si128(c2);
    out[5] = _mm256_extractf128_si256::<1>(c2);
    out[6] = _mm256_castsi256_si128(c3);
    out[7] = _mm256_extractf128_si256::<1>(c3);
}

#[inline]
#[target_feature(enable = "avx2")]
fn transpose_round_shift_8x8_body(
    mut bit: i32,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    let mut c0: __m256i;
    let mut c1: __m256i;
    let mut c2: __m256i;
    let mut c3: __m256i;
    bit = -bit;
    let rounding: __m256i = _mm256_set1_epi16((1 << (bit - 1)) as i16);
    let s04: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(0_isize)), _op0(4_isize));
    let s15: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(1_isize)), _op0(5_isize));
    let s26: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(2_isize)), _op0(6_isize));
    let s37: __m256i =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(_op0(3_isize)), _op0(7_isize));
    let a0: __m256i = _mm256_adds_epi16(s04, rounding);
    let a1: __m256i = _mm256_adds_epi16(s15, rounding);
    let a2: __m256i = _mm256_adds_epi16(s26, rounding);
    let a3: __m256i = _mm256_adds_epi16(s37, rounding);
    let b0: __m256i = _mm256_sra_epi16(a0, _mm_cvtsi32_si128(bit));
    let b1: __m256i = _mm256_sra_epi16(a1, _mm_cvtsi32_si128(bit));
    let b2: __m256i = _mm256_sra_epi16(a2, _mm_cvtsi32_si128(bit));
    let b3: __m256i = _mm256_sra_epi16(a3, _mm_cvtsi32_si128(bit));
    TRANSPOSE_8X8_AVX2!(b0, b1, b2, b3, c0, c1, c2, c3);
    _op1(0_isize, _mm256_castsi256_si128(c0));
    _op1(1_isize, _mm256_extractf128_si256::<1>(c0));
    _op1(2_isize, _mm256_castsi256_si128(c1));
    _op1(3_isize, _mm256_extractf128_si256::<1>(c1));
    _op1(4_isize, _mm256_castsi256_si128(c2));
    _op1(5_isize, _mm256_extractf128_si256::<1>(c2));
    _op1(6_isize, _mm256_castsi256_si128(c3));
    _op1(7_isize, _mm256_extractf128_si256::<1>(c3));
}

#[inline]
#[target_feature(enable = "avx2")]
fn store_buffer_16bit_to_32bit_w8_avx2_body(
    (stride, out_size): (i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m256i),
) {
    for i in 0..out_size {
        _op1(
            ((i * stride) as isize) * 4_isize,
            _mm256_cvtepi16_epi32(_op0(i as isize)),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn av1_lowbd_fwd_txfm2d_8x8_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, transform_1d_sse2, isize, isize, i8),
    _F2: Fn(isize, __m256i),
    _F3: Fn(usize, isize) -> __m128i,
    _F4: Fn(isize, __m128i),
>(
    (_op0, tx_type, bd): (_F0, u8, i32),
    (_op3, _op8, stride): (_F1, _F2, i32),
    (_op4, _op5): (_F3, _F4),
    _op1: impl Fn(isize, i32, isize, i32),
    _op2: impl Fn(isize, i32, isize, i32),
) {
    let _ = bd;
    let mut buf: isize = 0;
    let _shift_ti: usize = TX_8X8 as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(TX_8X8 as u8);
    let txh_idx: i32 = get_txh_idx(TX_8X8 as u8);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let col_txfm: transform_1d_sse2 = col_txfm8x8_arr[tx_type as usize];
    let row_txfm: transform_1d_sse2 = row_txfm8x8_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    // Condition to check shift bit is avoided while round shifting, by assuming
    // that shift[0] will always be positive.
    debug_assert!((_op0(_shift_ti, shift) as i32) > 0);
    if ud_flip != 0 {
        _op1(0_isize, stride, 0_isize, _op0(_shift_ti, shift) as i32);
    } else {
        _op2(0_isize, stride, 0_isize, _op0(_shift_ti, shift) as i32);
    }
    _op3(0, col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
    // Condition to check shift bit is avoided while round shifting, by assuming
    // that shift[1] will always be negative.
    debug_assert!((_op0(_shift_ti, shift + 1_isize) as i32) < 0);
    if lr_flip != 0 {
        transpose_round_shift_flip_8x8_body(
            _op0(_shift_ti, shift + 1_isize) as i32,
            |_r0| _op4(0, _r0),
            &_op5,
        );
    } else {
        transpose_round_shift_8x8_body(
            _op0(_shift_ti, shift + 1_isize) as i32,
            |_r0| _op4(0, _r0),
            &_op5,
        );
    }
    buf = 0_isize;
    _op3(1, row_txfm, buf, buf, cos_bit_row as i8);
    // Round and shift operation is avoided here as the shift bit is assumed to be
    // zero always.
    debug_assert!((_op0(_shift_ti, shift + 2_isize) as i32) == 0);
    store_buffer_16bit_to_32bit_w8_avx2_body((8, 8), |o| _op4(1, (buf) + o), &_op8);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn av1_lowbd_fwd_txfm2d_8x8_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_lowbd_fwd_txfm2d_8x8_avx2`.
    let (mut buf0, mut buf1) = ([_mm_setzero_si128(); 8], [_mm_setzero_si128(); 8]);
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    av1_lowbd_fwd_txfm2d_8x8_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_fn_tx3_n([_p_buf0, _p_buf1]), _wra_b(output), stride),
        (_rdm_n([_p_buf0, _p_buf1]), _wr(_p_buf1)),
        |o0, a1, o2, a3| unsafe {
            load_buffer_and_flip_round_shift_ref(
                input.offset(o0),
                a1,
                &mut *(_p_buf0.offset(o2) as *mut [__m128i; 8]),
                a3,
            )
        },
        |o0, a1, o2, a3| unsafe {
            load_buffer_and_round_shift_ref(
                input.offset(o0),
                a1,
                &mut *(_p_buf0.offset(o2) as *mut [__m128i; 8]),
                a3,
            )
        },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_16x16_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, isize) -> __m256i,
    _F2: Fn(transform_1d_avx2, isize, isize, i8),
>(
    (_op2, tx_type, bd): (_F0, u8, i32),
    (_op9, _op4, stride): (_F1, _F2, i32),
    _op11: impl Fn(isize, __m256i),
    _op0: impl Fn(isize, i32, i32),
    _op1: impl Fn(isize, i32, i32),
    _op3: impl Fn(isize, i32, i32),
    _op5: impl Fn(isize, isize),
    _op6: impl Fn(isize, (bool, isize), i32),
    _op7: impl Fn(transform_1d_avx2, (bool, isize), (bool, isize), i8),
    _op8: impl Fn((bool, isize), i32, i32),
) {
    let _ = bd;
    let tx_size: u8 = TX_16X16 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = col_txfm16x16_arr[tx_type as usize];
    let row_txfm: transform_1d_avx2 = row_txfm16x16_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    let i: i32 = 0;
    if ud_flip != 0 {
        _op0((16 * i) as isize, stride, height);
    } else {
        _op1((16 * i) as isize, stride, height);
    }
    _op3(0_isize, height, _op2(_shift_ti, shift) as i32);
    _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
    _op3(0_isize, height, _op2(_shift_ti, shift + 1_isize) as i32);
    _op5(0_isize, ((0 * width) as isize) + ((16 * i) as isize));
    let mut buf: (bool, isize) = (false, 0);
    if lr_flip != 0 {
        buf = (false, 0_isize);
        _op6((width * i) as isize, buf, width);
    } else {
        buf = (true, (width * i) as isize);
    }
    _op7(row_txfm, buf, buf, cos_bit_row as i8);
    _op8(buf, width, _op2(_shift_ti, shift + 2_isize) as i32);
    store_buffer_16bit_to_32bit_w16_avx2_body(
        (height, width),
        |o| {
            if buf.0 {
                _op9(1, (buf.1) + o)
            } else {
                _op9(0, (buf.1) + o)
            }
        },
        |o, v| _op11((((i * 16) as isize) * 4_isize) + o, v),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_16x16_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_16x16_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 16];
    let mut buf1 = [_mm256_setzero_si256(); 16];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let _s0 = |(s, o): (bool, isize)| unsafe { (if s { _p_buf1 } else { _p_buf0 }).offset(o) };
    lowbd_fwd_txfm2d_16x16_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rdm_n([_p_buf0, _p_buf1]), _fn_tx3(_p_buf0), stride),
        _wra_b(output),
        |o0, a1, a3| unsafe {
            load_buffer_16bit_to_16bit_flip_avx2(input.offset(o0), a1, _p_buf0, a3)
        },
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |o0, p1, a2| unsafe { flip_buf_avx2(_p_buf1.offset(o0), _s0(p1), a2) },
        |f, p0, p1, a2| unsafe { f.unwrap()(_s0(p0) as *const _, _s0(p1), a2) },
        |p0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_s0(p0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_32x32_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, isize) -> __m256i,
    _F2: Fn(transform_1d_avx2, isize, isize, i8),
>(
    (_op2, tx_type, bd): (_F0, u8, i32),
    (_op9, _op4, stride): (_F1, _F2, i32),
    _op11: impl Fn(isize, __m256i),
    _op0: impl Fn(isize, i32, i32),
    _op1: impl Fn(isize, i32, i32),
    _op3: impl Fn(isize, i32, i32),
    _op5: impl Fn(isize, isize),
    _op6: impl Fn(isize, (bool, isize), i32),
    _op7: impl Fn(transform_1d_avx2, (bool, isize), (bool, isize), i8),
    _op8: impl Fn((bool, isize), i32, i32),
) {
    let _ = bd;
    let tx_size: u8 = TX_32X32 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = col_txfm16x32_arr[tx_type as usize];
    let row_txfm: transform_1d_avx2 = row_txfm16x32_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    for i in 0..2 {
        if ud_flip != 0 {
            _op0((16 * i) as isize, stride, height);
        } else {
            _op1((16 * i) as isize, stride, height);
        }
        _op3(0_isize, height, _op2(_shift_ti, shift) as i32);
        _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        _op3(0_isize, height, _op2(_shift_ti, shift + 1_isize) as i32);
        _op5(
            (0 * 16) as isize,
            ((0 * width) as isize) + ((16 * i) as isize),
        );
        _op5(
            (1 * 16) as isize,
            ((1 * width) as isize) + ((16 * i) as isize),
        );
    }
    for i in 0..2 {
        let mut buf: (bool, isize) = (false, 0);
        if lr_flip != 0 {
            buf = (false, 0_isize);
            _op6((width * i) as isize, buf, width);
        } else {
            buf = (true, (width * i) as isize);
        }
        _op7(row_txfm, buf, buf, cos_bit_row as i8);
        _op8(buf, width, _op2(_shift_ti, shift + 2_isize) as i32);
        store_buffer_16bit_to_32bit_w16_avx2_body(
            (height, width),
            |o| {
                if buf.0 {
                    _op9(1, (buf.1) + o)
                } else {
                    _op9(0, (buf.1) + o)
                }
            },
            |o, v| _op11((((i * 16) as isize) * 4_isize) + o, v),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_32x32_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_32x32_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 32];
    let mut buf1 = [_mm256_setzero_si256(); 128];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let _s0 = |(s, o): (bool, isize)| unsafe { (if s { _p_buf1 } else { _p_buf0 }).offset(o) };
    lowbd_fwd_txfm2d_32x32_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rdm_n([_p_buf0, _p_buf1]), _fn_tx3(_p_buf0), stride),
        _wra_b(output),
        |o0, a1, a3| unsafe {
            load_buffer_16bit_to_16bit_flip_avx2(input.offset(o0), a1, _p_buf0, a3)
        },
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |o0, p1, a2| unsafe { flip_buf_avx2(_p_buf1.offset(o0), _s0(p1), a2) },
        |f, p0, p1, a2| unsafe { f.unwrap()(_s0(p0) as *const _, _s0(p1), a2) },
        |p0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_s0(p0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_64x64_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(transform_1d_avx2, isize, isize, i8),
    _F3: Fn(usize, isize) -> __m256i,
    _F4: Fn(usize, isize, __m256i),
>(
    (_op1, tx_type, bd): (_F0, u8, i32),
    (_op5, _op3, stride): (_F1, _F2, i32),
    (_op8, _op6): (_F3, _F4),
    _op12: impl Fn(isize, __m256i),
    _op0: impl Fn(isize, i32, i32),
    _op2: impl Fn(isize, i32, i32),
    _op4: impl Fn(isize, isize),
    _op10: impl Fn(usize, i32, i32),
) {
    let _ = bd;
    let _ = tx_type;
    debug_assert!((tx_type as i32) == DCT_DCT);
    let tx_size: u8 = TX_64X64 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = Some(fdct16x64_new_avx2);
    let width_div16: i32 = width >> 4;
    let height_div16: i32 = height >> 4;
    for i in 0..width_div16 {
        _op0((16 * i) as isize, stride, height);
        _op2(0_isize, height, _op1(_shift_ti, shift) as i32);
        _op3(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        _op2(0_isize, height, _op1(_shift_ti, shift + 1_isize) as i32);
        {
            let mut j: i32 = 0;
            while j < AOMMIN(2, height_div16) {
                _op4(
                    (j * 16) as isize,
                    ((j * width) as isize) + ((16 * i) as isize),
                );
                j += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < AOMMIN(2, height_div16) {
            let mut buf: isize = ((width * i) as isize) * 32_isize;
            for j in 0..width {
                _op6(
                    0,
                    j as isize,
                    _mm256_cvtepi16_epi32(_op5(buf + (((j * 2) as isize) * 16_isize))),
                );
                _op6(
                    1,
                    j as isize,
                    _mm256_cvtepi16_epi32(_op5(buf + (((j * 2 + 1) as isize) * 16_isize))),
                );
            }
            fdct64_new_avx2_body(
                cos_bit_row as i8,
                |_r0| _op8(0, _r0),
                |_r0, _r1| _op6(0, _r0, _r1),
            );
            fdct64_new_avx2_body(
                cos_bit_row as i8,
                |_r0| _op8(1, _r0),
                |_r0, _r1| _op6(1, _r0, _r1),
            );
            _op10(0, 32, -(_op1(_shift_ti, shift + 2_isize) as i32));
            _op10(1, 32, -(_op1(_shift_ti, shift + 2_isize) as i32));
            store_output_32bit_w16_body(
                (32, 32),
                |_r0| _op8(0, _r0),
                |o, v| _op12((((i * 16) as isize) * 4_isize) + o, v),
                |_r0| _op8(1, _r0),
            );
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_64x64_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_64x64_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let mut buf1 = [_mm256_setzero_si256(); 256];
    let mut bufA = [_mm256_setzero_si256(); 64];
    let mut bufB = [_mm256_setzero_si256(); 64];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let (_p_bufA, _p_bufB) = (bufA.as_mut_ptr(), bufB.as_mut_ptr());
    lowbd_fwd_txfm2d_64x64_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rda_b(_p_buf1.cast_const()), _fn_tx3(_p_buf0), stride),
        (_rdm_n([_p_bufA, _p_bufB]), _wr_n([_p_bufA, _p_bufB])),
        _wra_b(output),
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |i: usize, a2, a3| unsafe {
            round_shift_array_32_avx2([_p_bufA, _p_bufB][i], [_p_bufA, _p_bufB][i], a2, a3)
        },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_16x32_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, isize) -> __m256i,
    _F2: Fn(transform_1d_avx2, isize, isize, i8),
>(
    (_op2, tx_type, bd): (_F0, u8, i32),
    (_op9, _op4, stride): (_F1, _F2, i32),
    _op11: impl Fn(isize, __m256i),
    _op0: impl Fn(i32, i32),
    _op1: impl Fn(i32, i32),
    _op3: impl Fn(isize, i32, i32),
    _op5: impl Fn(isize, isize),
    _op6: impl Fn(isize, (bool, isize), i32),
    _op7: impl Fn(transform_1d_avx2, (bool, isize), (bool, isize), i8),
    _op8: impl Fn((bool, isize), i32, i32),
) {
    let _ = bd;
    let tx_size: u8 = TX_16X32 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = col_txfm16x32_arr[tx_type as usize];
    let row_txfm: transform_1d_avx2 = row_txfm16x16_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    if ud_flip != 0 {
        _op0(stride, height);
    } else {
        _op1(stride, height);
    }
    _op3(0_isize, height, _op2(_shift_ti, shift) as i32);
    _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
    _op3(0_isize, height, _op2(_shift_ti, shift + 1_isize) as i32);
    _op5(0_isize, 0_isize);
    _op5(16_isize, 16_isize);
    for i in 0..2 {
        let mut buf: (bool, isize) = (false, 0);
        if lr_flip != 0 {
            buf = (false, 0_isize);
            _op6((width * i) as isize, buf, width);
        } else {
            buf = (true, (width * i) as isize);
        }
        _op7(row_txfm, buf, buf, cos_bit_row as i8);
        _op8(buf, width, _op2(_shift_ti, shift + 2_isize) as i32);
        store_rect_buffer_16bit_to_32bit_w16_avx2_body(
            (height, width),
            |o| {
                if buf.0 {
                    _op9(1, (buf.1) + o)
                } else {
                    _op9(0, (buf.1) + o)
                }
            },
            |o, v| _op11((((i * 16) as isize) * 4_isize) + o, v),
        );
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_16x32_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_16x32_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 32];
    let mut buf1 = [_mm256_setzero_si256(); 32];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let _s0 = |(s, o): (bool, isize)| unsafe { (if s { _p_buf1 } else { _p_buf0 }).offset(o) };
    lowbd_fwd_txfm2d_16x32_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rdm_n([_p_buf0, _p_buf1]), _fn_tx3(_p_buf0), stride),
        _wra_b(output),
        |a1, a3| unsafe { load_buffer_16bit_to_16bit_flip_avx2(input, a1, _p_buf0, a3) },
        |a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input, a1, _p_buf0, a3) },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |o0, p1, a2| unsafe { flip_buf_avx2(_p_buf1.offset(o0), _s0(p1), a2) },
        |f, p0, p1, a2| unsafe { f.unwrap()(_s0(p0) as *const _, _s0(p1), a2) },
        |p0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_s0(p0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_32x16_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, isize) -> __m256i,
    _F2: Fn(transform_1d_avx2, isize, isize, i8),
>(
    (_op2, tx_type, bd): (_F0, u8, i32),
    (_op9, _op4, stride): (_F1, _F2, i32),
    _op11: impl Fn(isize, __m256i),
    _op0: impl Fn(isize, i32, i32),
    _op1: impl Fn(isize, i32, i32),
    _op3: impl Fn(isize, i32, i32),
    _op5: impl Fn(isize, isize),
    _op6: impl Fn(isize, (bool, isize), i32),
    _op7: impl Fn(transform_1d_avx2, (bool, isize), (bool, isize), i8),
    _op8: impl Fn((bool, isize), i32, i32),
) {
    let _ = bd;
    let _shift_ti: usize = TX_32X16 as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(TX_32X16 as u8);
    let txh_idx: i32 = get_txh_idx(TX_32X16 as u8);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = 32;
    let height: i32 = 16;
    let col_txfm: transform_1d_avx2 = col_txfm16x16_arr[tx_type as usize];
    let row_txfm: transform_1d_avx2 = row_txfm16x32_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    for i in 0..2 {
        if ud_flip != 0 {
            _op0((16 * i) as isize, stride, height);
        } else {
            _op1((16 * i) as isize, stride, height);
        }
        _op3(0_isize, height, _op2(_shift_ti, shift) as i32);
        _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        _op3(0_isize, height, _op2(_shift_ti, shift + 1_isize) as i32);
        _op5(0_isize, ((0 * width) as isize) + ((16 * i) as isize));
    }
    let mut buf: (bool, isize) = (false, 0);
    if lr_flip != 0 {
        buf = (false, 0_isize);
        _op6(0_isize, buf, width);
    } else {
        buf = (true, 0_isize);
    }
    _op7(row_txfm, buf, buf, cos_bit_row as i8);
    _op8(buf, width, _op2(_shift_ti, shift + 2_isize) as i32);
    store_rect_buffer_16bit_to_32bit_w16_avx2_body(
        (height, width),
        |o| {
            if buf.0 {
                _op9(1, (buf.1) + o)
            } else {
                _op9(0, (buf.1) + o)
            }
        },
        &_op11,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_32x16_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_32x16_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 32];
    let mut buf1 = [_mm256_setzero_si256(); 64];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let _s0 = |(s, o): (bool, isize)| unsafe { (if s { _p_buf1 } else { _p_buf0 }).offset(o) };
    lowbd_fwd_txfm2d_32x16_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rdm_n([_p_buf0, _p_buf1]), _fn_tx3(_p_buf0), stride),
        _wra_b(output),
        |o0, a1, a3| unsafe {
            load_buffer_16bit_to_16bit_flip_avx2(input.offset(o0), a1, _p_buf0, a3)
        },
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |o0, p1, a2| unsafe { flip_buf_avx2(_p_buf1.offset(o0), _s0(p1), a2) },
        |f, p0, p1, a2| unsafe { f.unwrap()(_s0(p0) as *const _, _s0(p1), a2) },
        |p0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_s0(p0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_64x32_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(transform_1d_avx2, isize, isize, i8),
    _F3: Fn(usize, isize) -> __m256i,
    _F4: Fn(usize, isize, __m256i),
>(
    (_op1, tx_type, bd): (_F0, u8, i32),
    (_op5, _op3, stride): (_F1, _F2, i32),
    (_op8, _op6): (_F3, _F4),
    _op12: impl Fn(isize, __m256i),
    _op0: impl Fn(isize, i32, i32),
    _op2: impl Fn(isize, i32, i32),
    _op4: impl Fn(isize, isize),
    _op10: impl Fn(usize, i32, i32, i32),
) {
    let _ = bd;
    let tx_size: u8 = TX_64X32 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = col_txfm16x32_arr[tx_type as usize];
    let width_div16: i32 = width >> 4;
    let height_div16: i32 = height >> 4;
    for i in 0..width_div16 {
        _op0((16 * i) as isize, stride, height);
        _op2(0_isize, height, _op1(_shift_ti, shift) as i32);
        _op3(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        _op2(0_isize, height, _op1(_shift_ti, shift + 1_isize) as i32);
        {
            let mut j: i32 = 0;
            while j < AOMMIN(4, height_div16) {
                _op4(
                    (j * 16) as isize,
                    ((j * width) as isize) + ((16 * i) as isize),
                );
                j += 1;
            }
        }
    }
    debug_assert!((tx_type as i32) == DCT_DCT);
    {
        let mut i: i32 = 0;
        while i < AOMMIN(2, height_div16) {
            let mut buf: isize = ((width * i) as isize) * 32_isize;
            for j in 0..width {
                _op6(
                    0,
                    j as isize,
                    _mm256_cvtepi16_epi32(_op5(buf + (((j * 2) as isize) * 16_isize))),
                );
                _op6(
                    1,
                    j as isize,
                    _mm256_cvtepi16_epi32(_op5(buf + (((j * 2 + 1) as isize) * 16_isize))),
                );
            }
            fdct64_new_avx2_body(
                cos_bit_row as i8,
                |_r0| _op8(0, _r0),
                |_r0, _r1| _op6(0, _r0, _r1),
            );
            fdct64_new_avx2_body(
                cos_bit_row as i8,
                |_r0| _op8(1, _r0),
                |_r0, _r1| _op6(1, _r0, _r1),
            );
            _op10(0, 32, -(_op1(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            _op10(1, 32, -(_op1(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            store_output_32bit_w16_body(
                (32, 32),
                |_r0| _op8(0, _r0),
                |o, v| _op12((((i * 16) as isize) * 4_isize) + o, v),
                |_r0| _op8(1, _r0),
            );
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_64x32_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_64x32_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let mut buf1 = [_mm256_setzero_si256(); 256];
    let mut bufA = [_mm256_setzero_si256(); 64];
    let mut bufB = [_mm256_setzero_si256(); 64];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let (_p_bufA, _p_bufB) = (bufA.as_mut_ptr(), bufB.as_mut_ptr());
    lowbd_fwd_txfm2d_64x32_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rda_b(_p_buf1.cast_const()), _fn_tx3(_p_buf0), stride),
        (_rdm_n([_p_bufA, _p_bufB]), _wr_n([_p_bufA, _p_bufB])),
        _wra_b(output),
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |i: usize, a2, a3, a4| unsafe {
            round_shift_rect_array_32_avx2([_p_bufA, _p_bufB][i], [_p_bufA, _p_bufB][i], a2, a3, a4)
        },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_32x64_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize) -> __m128i,
    _F2: Fn(transform_1d_avx2, isize, isize, i8),
    _F3: Fn(usize, isize) -> __m256i,
    _F4: Fn(usize, isize, __m256i),
>(
    (_op1, tx_type, bd): (_F0, u8, i32),
    (_op5, _op3, stride): (_F1, _F2, i32),
    (_op8, _op6): (_F3, _F4),
    _op12: impl Fn(isize, __m256i),
    _op0: impl Fn(isize, i32, i32),
    _op2: impl Fn(isize, i32, i32),
    _op4: impl Fn(isize, isize),
    _op10: impl Fn(usize, i32, i32, i32),
) {
    let _ = bd;
    let _ = tx_type;
    debug_assert!((tx_type as i32) == DCT_DCT);
    let tx_size: u8 = TX_32X64 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = Some(fdct16x64_new_avx2);
    let width_div16: i32 = width >> 4;
    let height_div16: i32 = height >> 4;
    for i in 0..width_div16 {
        _op0((16 * i) as isize, stride, height);
        _op2(0_isize, height, _op1(_shift_ti, shift) as i32);
        _op3(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        _op2(0_isize, height, _op1(_shift_ti, shift + 1_isize) as i32);
        {
            let mut j: i32 = 0;
            while j < AOMMIN(2, height_div16) {
                _op4(
                    (j * 16) as isize,
                    ((j * width) as isize) + ((16 * i) as isize),
                );
                j += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < AOMMIN(2, height_div16) {
            let mut buf: isize = ((width * i) as isize) * 32_isize;
            for j in 0..width {
                _op6(
                    0,
                    j as isize,
                    _mm256_cvtepi16_epi32(_op5(buf + (((j * 2) as isize) * 16_isize))),
                );
                _op6(
                    1,
                    j as isize,
                    _mm256_cvtepi16_epi32(_op5(buf + (((j * 2 + 1) as isize) * 16_isize))),
                );
            }
            fdct32_avx2_body(
                cos_bit_row as i8,
                |_r0| _op8(0, _r0),
                |_r0, _r1| _op6(0, _r0, _r1),
            );
            fdct32_avx2_body(
                cos_bit_row as i8,
                |_r0| _op8(1, _r0),
                |_r0, _r1| _op6(1, _r0, _r1),
            );
            _op10(0, 32, -(_op1(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            _op10(1, 32, -(_op1(_shift_ti, shift + 2_isize) as i32), NewSqrt2);
            store_output_32bit_w16_body(
                (32, 32),
                |_r0| _op8(0, _r0),
                |o, v| _op12((((i * 16) as isize) * 4_isize) + o, v),
                |_r0| _op8(1, _r0),
            );
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_32x64_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_32x64_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let mut buf1 = [_mm256_setzero_si256(); 256];
    let mut bufA = [_mm256_setzero_si256(); 32];
    let mut bufB = [_mm256_setzero_si256(); 32];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let (_p_bufA, _p_bufB) = (bufA.as_mut_ptr(), bufB.as_mut_ptr());
    lowbd_fwd_txfm2d_32x64_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rda_b(_p_buf1.cast_const()), _fn_tx3(_p_buf0), stride),
        (_rdm_n([_p_bufA, _p_bufB]), _wr_n([_p_bufA, _p_bufB])),
        _wra_b(output),
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf0.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
        |i: usize, a2, a3, a4| unsafe {
            round_shift_rect_array_32_avx2([_p_bufA, _p_bufB][i], [_p_bufA, _p_bufB][i], a2, a3, a4)
        },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_16x64_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, transform_1d_avx2, isize, isize, i8),
    _F2: Fn(isize, __m256i),
>(
    (_op1, tx_type, bd): (_F0, u8, i32),
    (_op3, _op8, stride): (_F1, _F2, i32),
    _op7: impl Fn(isize) -> __m256i,
    _op0: impl Fn(isize, i32, i32),
    _op2: impl Fn(usize, isize, i32, i32),
    _op4: impl Fn(isize, isize),
) {
    let _ = bd;
    let _ = tx_type;
    debug_assert!((tx_type as i32) == DCT_DCT);
    let tx_size: u8 = TX_16X64 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = Some(fdct16x64_new_avx2);
    let row_txfm: transform_1d_avx2 = Some(fdct16x16_new_avx2);
    let width_div16: i32 = width >> 4;
    let height_div16: i32 = height >> 4;
    for i in 0..width_div16 {
        _op0((16 * i) as isize, stride, height);
        _op2(0, 0_isize, height, _op1(_shift_ti, shift) as i32);
        _op3(0, col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        _op2(0, 0_isize, height, _op1(_shift_ti, shift + 1_isize) as i32);
        for j in 0..height_div16 {
            _op4(
                (j * 16) as isize,
                ((j * width) as isize) + ((16 * i) as isize),
            );
        }
    }
    {
        let mut i: i32 = 0;
        while i < AOMMIN(2, height_div16) {
            let mut buf: isize = (width * i) as isize;
            _op3(1, row_txfm, buf, buf, cos_bit_row as i8);
            _op2(1, buf, width, _op1(_shift_ti, shift + 2_isize) as i32);
            store_buffer_16bit_to_32bit_w16_avx2_body(
                (32, width),
                |o| _op7((buf) + o),
                |o, v| _op8((((width * i) as isize) * 4_isize) + o, v),
            );
            i += 1;
        }
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_16x64_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_16x64_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let mut buf1 = [_mm256_setzero_si256(); 64];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    lowbd_fwd_txfm2d_16x64_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_fn_tx3_n([_p_buf0, _p_buf1]), _wra_b(output), stride),
        _rd(_p_buf1.cast_const()),
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |i: usize, o0, a1, a2| unsafe {
            round_shift_16bit_w16_avx2([_p_buf0, _p_buf1][i].offset(o0), a1, a2)
        },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_64x16_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, transform_1d_avx2, isize, isize, i8),
    _F2: Fn(isize, u8, usize),
    _F3: Fn(isize) -> __m256i,
    _F4: Fn(isize) -> i32,
>(
    (_op1, tx_type, bd): (_F0, u8, i32),
    (_op3, _op10, stride): (_F1, _F2, i32),
    (_op7, _op9): (_F3, _F4),
    _op8: impl Fn(isize, __m256i),
    _op0: impl Fn(isize, i32, i32),
    _op2: impl Fn(usize, isize, i32, i32),
    _op4: impl Fn(isize, isize),
) {
    let _ = bd;
    let _ = tx_type;
    debug_assert!((tx_type as i32) == DCT_DCT);
    let tx_size: u8 = TX_64X16 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = tx_size_wide[tx_size as usize];
    let height: i32 = tx_size_high[tx_size as usize];
    let col_txfm: transform_1d_avx2 = Some(fdct16x16_new_avx2);
    let row_txfm: transform_1d_avx2 = Some(fdct16x64_new_avx2);
    let width_div16: i32 = width >> 4;
    let height_div16: i32 = height >> 4;
    for i in 0..width_div16 {
        _op0((16 * i) as isize, stride, height);
        _op2(0, 0_isize, height, _op1(_shift_ti, shift) as i32);
        _op3(0, col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
        _op2(0, 0_isize, height, _op1(_shift_ti, shift + 1_isize) as i32);
        for j in 0..height_div16 {
            _op4(
                (j * 16) as isize,
                ((j * width) as isize) + ((16 * i) as isize),
            );
        }
    }
    for i in 0..height_div16 {
        let mut buf: isize = (width * i) as isize;
        _op3(1, row_txfm, buf, buf, cos_bit_row as i8);
        _op2(1, buf, width, _op1(_shift_ti, shift + 2_isize) as i32);
        store_buffer_16bit_to_32bit_w16_avx2_body(
            (16, 32),
            |o| _op7((buf) + o),
            |o, v| _op8((((16 * i) as isize) * 4_isize) + o, v),
        );
    }
    // Zero out the bottom 16x32 area.
    _op10(
        (16 * 32) as isize,
        0,
        (16 * 32) as usize * core::mem::size_of::<i32>(),
    );
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_64x16_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_64x16_avx2`.
    let mut buf0 = [_mm256_setzero_si256(); 64];
    let mut buf1 = [_mm256_setzero_si256(); 64];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    lowbd_fwd_txfm2d_64x16_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_fn_tx3_n([_p_buf0, _p_buf1]), _wbytes(output), stride),
        (_rd(_p_buf1.cast_const()), _rd(output.cast_const())),
        _wra_b(output),
        |o0, a1, a3| unsafe { load_buffer_16bit_to_16bit_avx2(input.offset(o0), a1, _p_buf0, a3) },
        |i: usize, o0, a1, a2| unsafe {
            round_shift_16bit_w16_avx2([_p_buf0, _p_buf1][i].offset(o0), a1, a2)
        },
        |o0, o1| unsafe {
            transpose_16bit_16x16_avx2(_p_buf0.offset(o0) as *const _, _p_buf1.offset(o1))
        },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn btf_16_avx2_core(
    w0: __m256i,
    w1: __m256i,
    in0: __m256i,
    in1: __m256i,
    out0: &mut __m128i,
    out1: &mut __m128i,
    out2: &mut __m128i,
    out3: &mut __m128i,
    __rounding: __m256i,
    cos_bit: i8,
) {
    let mut t0: __m256i = _mm256_unpacklo_epi16(in0, in1);
    let mut t1: __m256i = _mm256_unpackhi_epi16(in0, in1);
    let mut u0: __m256i = _mm256_madd_epi16(t0, w0);
    let mut u1: __m256i = _mm256_madd_epi16(t1, w0);
    let mut v0: __m256i = _mm256_madd_epi16(t0, w1);
    let mut v1: __m256i = _mm256_madd_epi16(t1, w1);
    let mut a0: __m256i = _mm256_add_epi32(u0, __rounding);
    let mut a1: __m256i = _mm256_add_epi32(u1, __rounding);
    let mut b0: __m256i = _mm256_add_epi32(v0, __rounding);
    let mut b1: __m256i = _mm256_add_epi32(v1, __rounding);
    let mut c0: __m256i = _mm256_sra_epi32(a0, _mm_cvtsi32_si128(cos_bit as i32));
    let mut c1: __m256i = _mm256_sra_epi32(a1, _mm_cvtsi32_si128(cos_bit as i32));
    let mut d0: __m256i = _mm256_sra_epi32(b0, _mm_cvtsi32_si128(cos_bit as i32));
    let mut d1: __m256i = _mm256_sra_epi32(b1, _mm_cvtsi32_si128(cos_bit as i32));
    let mut temp0: __m256i = _mm256_packs_epi32(c0, c1);
    let mut temp1: __m256i = _mm256_packs_epi32(d0, d1);
    *out0 = _mm256_castsi256_si128(temp0);
    *out1 = _mm256_castsi256_si128(temp1);
    *out2 = _mm256_extracti128_si256::<0x01>(temp0);
    *out3 = _mm256_extracti128_si256::<0x01>(temp1);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct8x8_new_avx2_core(input: &[__m256i; 8], output: &mut [__m256i; 8], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let __rounding: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_m32_p32: __m256i = pair_set_w16_epi16(-cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_p48_p16: __m256i = pair_set_w16_epi16(cospi[48] as i16, cospi[16] as i16);
    let mut cospi_m16_p48: __m256i = pair_set_w16_epi16(-cospi[16] as i16, cospi[48] as i16);
    let mut cospi_p56_p08: __m256i = pair_set_w16_epi16(cospi[56] as i16, cospi[8] as i16);
    let mut cospi_m08_p56: __m256i = pair_set_w16_epi16(-cospi[8] as i16, cospi[56] as i16);
    let mut cospi_p24_p40: __m256i = pair_set_w16_epi16(cospi[24] as i16, cospi[40] as i16);
    let mut cospi_m40_p24: __m256i = pair_set_w16_epi16(-cospi[40] as i16, cospi[24] as i16);
    // stage 1
    let mut x1: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x1[0] = _mm256_adds_epi16(input[0], input[7]);
    x1[7] = _mm256_subs_epi16(input[0], input[7]);
    x1[1] = _mm256_adds_epi16(input[1], input[6]);
    x1[6] = _mm256_subs_epi16(input[1], input[6]);
    x1[2] = _mm256_adds_epi16(input[2], input[5]);
    x1[5] = _mm256_subs_epi16(input[2], input[5]);
    x1[3] = _mm256_adds_epi16(input[3], input[4]);
    x1[4] = _mm256_subs_epi16(input[3], input[4]);
    // stage 2
    let mut x2: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x2[0] = _mm256_adds_epi16(x1[0], x1[3]);
    x2[3] = _mm256_subs_epi16(x1[0], x1[3]);
    x2[1] = _mm256_adds_epi16(x1[1], x1[2]);
    x2[2] = _mm256_subs_epi16(x1[1], x1[2]);
    x2[4] = x1[4];
    (x1[5], x1[6]) = btf_16_w16_avx2_val(
        cospi_m32_p32,
        cospi_p32_p32,
        x1[5],
        x1[6],
        __rounding,
        cos_bit as i32,
    );
    x2[5] = x1[5];
    x2[6] = x1[6];
    x2[7] = x1[7];
    // stage 3
    let mut x3: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    (x2[0], x2[1]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x2[0],
        x2[1],
        __rounding,
        cos_bit as i32,
    );
    x3[0] = x2[0];
    x3[1] = x2[1];
    (x2[2], x2[3]) = btf_16_w16_avx2_val(
        cospi_p48_p16,
        cospi_m16_p48,
        x2[2],
        x2[3],
        __rounding,
        cos_bit as i32,
    );
    x3[2] = x2[2];
    x3[3] = x2[3];
    x3[4] = _mm256_adds_epi16(x2[4], x2[5]);
    x3[5] = _mm256_subs_epi16(x2[4], x2[5]);
    x3[6] = _mm256_subs_epi16(x2[7], x2[6]);
    x3[7] = _mm256_adds_epi16(x2[7], x2[6]);
    // stage 4
    let mut x4: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x4[0] = x3[0];
    x4[1] = x3[1];
    x4[2] = x3[2];
    x4[3] = x3[3];
    (x3[4], x3[7]) = btf_16_w16_avx2_val(
        cospi_p56_p08,
        cospi_m08_p56,
        x3[4],
        x3[7],
        __rounding,
        cos_bit as i32,
    );
    x4[4] = x3[4];
    x4[7] = x3[7];
    (x3[5], x3[6]) = btf_16_w16_avx2_val(
        cospi_p24_p40,
        cospi_m40_p24,
        x3[5],
        x3[6],
        __rounding,
        cos_bit as i32,
    );
    x4[5] = x3[5];
    x4[6] = x3[6];
    // stage 5
    output[0] = x4[0];
    output[1] = x4[4];
    output[2] = x4[2];
    output[3] = x4[6];
    output[4] = x4[1];
    output[5] = x4[5];
    output[6] = x4[3];
    output[7] = x4[7];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fdct8x8_new_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m256i`), `output` (>= 8 `__m256i`).
    let input_v: [__m256i; 8] = core::ptr::read(input as *const [__m256i; 8]);
    fdct8x8_new_avx2_core(&input_v, &mut *(output as *mut [__m256i; 8]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fadst8x8_new_avx2_core(input: &[__m256i; 8], output: &mut [__m256i; 8], cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let __zero: __m256i = _mm256_setzero_si256();
    let __rounding: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut cospi_p32_p32: __m256i = pair_set_w16_epi16(cospi[32] as i16, cospi[32] as i16);
    let mut cospi_p32_m32: __m256i = pair_set_w16_epi16(cospi[32] as i16, -cospi[32] as i16);
    let mut cospi_p16_p48: __m256i = pair_set_w16_epi16(cospi[16] as i16, cospi[48] as i16);
    let mut cospi_p48_m16: __m256i = pair_set_w16_epi16(cospi[48] as i16, -cospi[16] as i16);
    let mut cospi_m48_p16: __m256i = pair_set_w16_epi16(-cospi[48] as i16, cospi[16] as i16);
    let mut cospi_p04_p60: __m256i = pair_set_w16_epi16(cospi[4] as i16, cospi[60] as i16);
    let mut cospi_p60_m04: __m256i = pair_set_w16_epi16(cospi[60] as i16, -cospi[4] as i16);
    let mut cospi_p20_p44: __m256i = pair_set_w16_epi16(cospi[20] as i16, cospi[44] as i16);
    let mut cospi_p44_m20: __m256i = pair_set_w16_epi16(cospi[44] as i16, -cospi[20] as i16);
    let mut cospi_p36_p28: __m256i = pair_set_w16_epi16(cospi[36] as i16, cospi[28] as i16);
    let mut cospi_p28_m36: __m256i = pair_set_w16_epi16(cospi[28] as i16, -cospi[36] as i16);
    let mut cospi_p52_p12: __m256i = pair_set_w16_epi16(cospi[52] as i16, cospi[12] as i16);
    let mut cospi_p12_m52: __m256i = pair_set_w16_epi16(cospi[12] as i16, -cospi[52] as i16);
    // stage 1
    let mut x1: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x1[0] = input[0];
    x1[1] = _mm256_subs_epi16(__zero, input[7]);
    x1[2] = _mm256_subs_epi16(__zero, input[3]);
    x1[3] = input[4];
    x1[4] = _mm256_subs_epi16(__zero, input[1]);
    x1[5] = input[6];
    x1[6] = input[2];
    x1[7] = _mm256_subs_epi16(__zero, input[5]);
    // stage 2
    let mut x2: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x2[0] = x1[0];
    x2[1] = x1[1];
    (x1[2], x1[3]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[2],
        x1[3],
        __rounding,
        cos_bit as i32,
    );
    x2[2] = x1[2];
    x2[3] = x1[3];
    x2[4] = x1[4];
    x2[5] = x1[5];
    (x1[6], x1[7]) = btf_16_w16_avx2_val(
        cospi_p32_p32,
        cospi_p32_m32,
        x1[6],
        x1[7],
        __rounding,
        cos_bit as i32,
    );
    x2[6] = x1[6];
    x2[7] = x1[7];
    // stage 3
    let mut x3: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x3[0] = _mm256_adds_epi16(x2[0], x2[2]);
    x3[2] = _mm256_subs_epi16(x2[0], x2[2]);
    x3[1] = _mm256_adds_epi16(x2[1], x2[3]);
    x3[3] = _mm256_subs_epi16(x2[1], x2[3]);
    x3[4] = _mm256_adds_epi16(x2[4], x2[6]);
    x3[6] = _mm256_subs_epi16(x2[4], x2[6]);
    x3[5] = _mm256_adds_epi16(x2[5], x2[7]);
    x3[7] = _mm256_subs_epi16(x2[5], x2[7]);
    // stage 4
    let mut x4: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x4[0] = x3[0];
    x4[1] = x3[1];
    x4[2] = x3[2];
    x4[3] = x3[3];
    (x3[4], x3[5]) = btf_16_w16_avx2_val(
        cospi_p16_p48,
        cospi_p48_m16,
        x3[4],
        x3[5],
        __rounding,
        cos_bit as i32,
    );
    x4[4] = x3[4];
    x4[5] = x3[5];
    (x3[6], x3[7]) = btf_16_w16_avx2_val(
        cospi_m48_p16,
        cospi_p16_p48,
        x3[6],
        x3[7],
        __rounding,
        cos_bit as i32,
    );
    x4[6] = x3[6];
    x4[7] = x3[7];
    // stage 5
    let mut x5: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x5[0] = _mm256_adds_epi16(x4[0], x4[4]);
    x5[4] = _mm256_subs_epi16(x4[0], x4[4]);
    x5[1] = _mm256_adds_epi16(x4[1], x4[5]);
    x5[5] = _mm256_subs_epi16(x4[1], x4[5]);
    x5[2] = _mm256_adds_epi16(x4[2], x4[6]);
    x5[6] = _mm256_subs_epi16(x4[2], x4[6]);
    x5[3] = _mm256_adds_epi16(x4[3], x4[7]);
    x5[7] = _mm256_subs_epi16(x4[3], x4[7]);
    // stage 6
    let mut x6: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    (x5[0], x5[1]) = btf_16_w16_avx2_val(
        cospi_p04_p60,
        cospi_p60_m04,
        x5[0],
        x5[1],
        __rounding,
        cos_bit as i32,
    );
    x6[0] = x5[0];
    x6[1] = x5[1];
    (x5[2], x5[3]) = btf_16_w16_avx2_val(
        cospi_p20_p44,
        cospi_p44_m20,
        x5[2],
        x5[3],
        __rounding,
        cos_bit as i32,
    );
    x6[2] = x5[2];
    x6[3] = x5[3];
    (x5[4], x5[5]) = btf_16_w16_avx2_val(
        cospi_p36_p28,
        cospi_p28_m36,
        x5[4],
        x5[5],
        __rounding,
        cos_bit as i32,
    );
    x6[4] = x5[4];
    x6[5] = x5[5];
    (x5[6], x5[7]) = btf_16_w16_avx2_val(
        cospi_p52_p12,
        cospi_p12_m52,
        x5[6],
        x5[7],
        __rounding,
        cos_bit as i32,
    );
    x6[6] = x5[6];
    x6[7] = x5[7];
    // stage 7
    output[0] = x6[1];
    output[1] = x6[6];
    output[2] = x6[3];
    output[3] = x6[4];
    output[4] = x6[5];
    output[5] = x6[2];
    output[6] = x6[7];
    output[7] = x6[0];
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fadst8x8_new_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m256i`), `output` (>= 8 `__m256i`).
    let input_v: [__m256i; 8] = core::ptr::read(input as *const [__m256i; 8]);
    fadst8x8_new_avx2_core(&input_v, &mut *(output as *mut [__m256i; 8]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fidentity8x8_new_avx2_core(input: &[__m256i; 8], output: &mut [__m256i; 8], cos_bit: i8) {
    let _ = cos_bit;
    output[0] = _mm256_adds_epi16(input[0], input[0]);
    output[1] = _mm256_adds_epi16(input[1], input[1]);
    output[2] = _mm256_adds_epi16(input[2], input[2]);
    output[3] = _mm256_adds_epi16(input[3], input[3]);
    output[4] = _mm256_adds_epi16(input[4], input[4]);
    output[5] = _mm256_adds_epi16(input[5], input[5]);
    output[6] = _mm256_adds_epi16(input[6], input[6]);
    output[7] = _mm256_adds_epi16(input[7], input[7]);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fidentity8x8_new_avx2(input: *const __m256i, output: *mut __m256i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m256i`), `output` (>= 8 `__m256i`).
    let input_v: [__m256i; 8] = core::ptr::read(input as *const [__m256i; 8]);
    fidentity8x8_new_avx2_core(&input_v, &mut *(output as *mut [__m256i; 8]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fdct8x16_new_avx2_core(input: &[__m128i; 16], output: &mut [__m128i; 16], mut cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let __rounding_256: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let __rounding: __m128i = _mm_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut temp0: __m128i = _mm_setzero_si128();
    let mut temp1: __m128i = _mm_setzero_si128();
    let mut temp2: __m128i = _mm_setzero_si128();
    let mut temp3: __m128i = _mm_setzero_si128();
    let mut in0: __m256i = _mm256_setzero_si256();
    let mut in1: __m256i = _mm256_setzero_si256();
    let mut cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let mut cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let mut cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let mut cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let mut cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let mut cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    let mut cospi_p56_p08: __m128i = pair_set_epi16(cospi[56], cospi[8]);
    let mut cospi_m08_p56: __m128i = pair_set_epi16(-cospi[8], cospi[56]);
    let mut cospi_p24_p40: __m128i = pair_set_epi16(cospi[24], cospi[40]);
    let mut cospi_m40_p24: __m128i = pair_set_epi16(-cospi[40], cospi[24]);
    let mut cospi_p60_p04: __m128i = pair_set_epi16(cospi[60], cospi[4]);
    let mut cospi_m04_p60: __m128i = pair_set_epi16(-cospi[4], cospi[60]);
    let mut cospi_p28_p36: __m128i = pair_set_epi16(cospi[28], cospi[36]);
    let mut cospi_m36_p28: __m128i = pair_set_epi16(-cospi[36], cospi[28]);
    let mut cospi_p44_p20: __m128i = pair_set_epi16(cospi[44], cospi[20]);
    let mut cospi_m20_p44: __m128i = pair_set_epi16(-cospi[20], cospi[44]);
    let mut cospi_p12_p52: __m128i = pair_set_epi16(cospi[12], cospi[52]);
    let mut cospi_m52_p12: __m128i = pair_set_epi16(-cospi[52], cospi[12]);
    let mut cospi_arr: [__m256i; 12] = [_mm256_setzero_si256(); 12];
    cospi_arr[0] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_m32_p32), cospi_m32_p32);
    cospi_arr[1] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p32_p32), cospi_p32_p32);
    cospi_arr[2] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p32_p32), cospi_p48_p16);
    cospi_arr[3] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p32_m32), cospi_m16_p48);
    cospi_arr[4] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_m16_p48), cospi_m48_m16);
    cospi_arr[5] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p48_p16), cospi_m16_p48);
    cospi_arr[6] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p56_p08), cospi_p24_p40);
    cospi_arr[7] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_m08_p56), cospi_m40_p24);
    cospi_arr[8] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p60_p04), cospi_p28_p36);
    cospi_arr[9] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_m04_p60), cospi_m36_p28);
    cospi_arr[10] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p44_p20), cospi_p12_p52);
    cospi_arr[11] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_m20_p44), cospi_m52_p12);
    let mut x: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x[0] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[0]), input[1]);
    x[1] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[15]), input[14]);
    x[2] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[2]), input[3]);
    x[3] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[13]), input[12]);
    x[4] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[5]), input[4]);
    x[5] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[10]), input[11]);
    x[6] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[7]), input[6]);
    x[7] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[8]), input[9]);
    // stage 1
    let mut x1: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x1[0] = _mm256_adds_epi16(x[0], x[1]);
    x1[7] = _mm256_subs_epi16(x[0], x[1]);
    x1[1] = _mm256_adds_epi16(x[2], x[3]);
    x1[6] = _mm256_subs_epi16(x[2], x[3]);
    x1[2] = _mm256_adds_epi16(x[4], x[5]);
    x1[5] = _mm256_subs_epi16(x[4], x[5]);
    x1[3] = _mm256_adds_epi16(x[6], x[7]);
    x1[4] = _mm256_subs_epi16(x[6], x[7]);
    // stage 2
    let mut x2: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x2[0] = _mm256_adds_epi16(x1[0], x1[3]);
    x2[7] = _mm256_subs_epi16(x1[0], x1[3]);
    x2[1] = _mm256_adds_epi16(x1[1], x1[2]);
    x2[6] = _mm256_subs_epi16(x1[1], x1[2]);
    x2[2] = x1[4];
    x2[3] = x1[7];
    btf_16_avx2_core(
        cospi_arr[0],
        cospi_arr[1],
        x1[5],
        x1[6],
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x2[4] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp2), temp0);
    x2[5] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp3), temp1);
    // stage 3
    let mut x3: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x2[1] = _mm256_permute4x64_epi64::<0x4e>(x2[1]);
    x3[0] = _mm256_adds_epi16(x2[0], x2[1]);
    x3[1] = _mm256_subs_epi16(x2[0], x2[1]);
    x3[2] = _mm256_blend_epi32::<0xf0>(x2[7], x2[6]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        _mm256_castsi256_si128(x2[6]),
        _mm256_extractf128_si256::<0x01>(x2[7]),
        temp0,
        temp1,
        __rounding,
        cos_bit
    );
    x3[7] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp1), temp0);
    x3[3] = _mm256_adds_epi16(x2[2], x2[4]);
    x3[4] = _mm256_subs_epi16(x2[2], x2[4]);
    x3[5] = _mm256_adds_epi16(x2[3], x2[5]);
    x3[6] = _mm256_subs_epi16(x2[3], x2[5]);
    // stage 4
    let mut x4: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x4[0] = _mm256_blend_epi32::<0xf0>(x3[0], x3[1]);
    x4[1] = _mm256_permute2f128_si256::<0x21>(x3[0], x3[1]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[2],
            cospi_arr[3],
            x4[0],
            x4[1],
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[0] = _rw_4;
        output[8] = _rw_5;
        output[4] = _rw_6;
        output[12] = _rw_7;
    }
    x4[2] = _mm256_adds_epi16(x3[2], x3[7]);
    x4[3] = _mm256_subs_epi16(x3[2], x3[7]);
    x4[4] = _mm256_permute2f128_si256::<0x20>(x3[3], x3[4]);
    x4[5] = _mm256_permute2f128_si256::<0x20>(x3[6], x3[5]);
    in0 = _mm256_permute2f128_si256::<0x31>(x3[3], x3[4]);
    in1 = _mm256_permute2f128_si256::<0x31>(x3[5], x3[6]);
    btf_16_avx2_core(
        cospi_arr[4],
        cospi_arr[5],
        in0,
        in1,
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x4[6] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp0), temp2);
    x4[7] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp3), temp1);
    // stage 5
    let mut x5: [__m256i; 4] = [_mm256_setzero_si256(); 4];
    in0 = _mm256_permute2f128_si256::<0x31>(x4[2], x4[3]);
    in1 = _mm256_permute2f128_si256::<0x20>(x4[2], x4[3]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[6],
            cospi_arr[7],
            in0,
            in1,
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[2] = _rw_4;
        output[14] = _rw_5;
        output[10] = _rw_6;
        output[6] = _rw_7;
    }
    x5[0] = _mm256_adds_epi16(x4[4], x4[6]);
    x5[1] = _mm256_subs_epi16(x4[4], x4[6]);
    x5[2] = _mm256_adds_epi16(x4[5], x4[7]);
    x5[3] = _mm256_subs_epi16(x4[5], x4[7]);
    // stage 6
    in0 = _mm256_permute2f128_si256::<0x20>(x5[0], x5[1]);
    in1 = _mm256_permute2f128_si256::<0x31>(x5[2], x5[3]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[8],
            cospi_arr[9],
            in0,
            in1,
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[1] = _rw_4;
        output[15] = _rw_5;
        output[9] = _rw_6;
        output[7] = _rw_7;
    }
    in0 = _mm256_permute2f128_si256::<0x31>(x5[1], x5[0]);
    in1 = _mm256_permute2f128_si256::<0x20>(x5[3], x5[2]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[10],
            cospi_arr[11],
            in0,
            in1,
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[5] = _rw_4;
        output[11] = _rw_5;
        output[13] = _rw_6;
        output[3] = _rw_7;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fdct8x16_new_avx2(input: *const __m128i, output: *mut __m128i, mut cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    fdct8x16_new_avx2_core(&input_v, &mut *(output as *mut [__m128i; 16]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fadst8x16_new_avx2_core(input: &[__m128i; 16], output: &mut [__m128i; 16], mut cos_bit: i8) {
    let cospi: &[i32; 64] = cospi_slice(cos_bit as i32);
    let __zero: __m256i = _mm256_setzero_si256();
    let __rounding_256: __m256i = _mm256_set1_epi32(1 << (cos_bit as i32 - 1));
    let mut in0: __m256i = _mm256_setzero_si256();
    let mut in1: __m256i = _mm256_setzero_si256();
    let mut temp0: __m128i = _mm_setzero_si128();
    let mut temp1: __m128i = _mm_setzero_si128();
    let mut temp2: __m128i = _mm_setzero_si128();
    let mut temp3: __m128i = _mm_setzero_si128();
    let mut cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let mut cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let mut cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let mut cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let mut cospi_m48_p16: __m128i = pair_set_epi16(-cospi[48], cospi[16]);
    let mut cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let mut cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let mut cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let mut cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let mut cospi_m56_p08: __m128i = pair_set_epi16(-cospi[56], cospi[8]);
    let mut cospi_m24_p40: __m128i = pair_set_epi16(-cospi[24], cospi[40]);
    let mut cospi_p02_p62: __m128i = pair_set_epi16(cospi[2], cospi[62]);
    let mut cospi_p62_m02: __m128i = pair_set_epi16(cospi[62], -cospi[2]);
    let mut cospi_p10_p54: __m128i = pair_set_epi16(cospi[10], cospi[54]);
    let mut cospi_p54_m10: __m128i = pair_set_epi16(cospi[54], -cospi[10]);
    let mut cospi_p18_p46: __m128i = pair_set_epi16(cospi[18], cospi[46]);
    let mut cospi_p46_m18: __m128i = pair_set_epi16(cospi[46], -cospi[18]);
    let mut cospi_p26_p38: __m128i = pair_set_epi16(cospi[26], cospi[38]);
    let mut cospi_p38_m26: __m128i = pair_set_epi16(cospi[38], -cospi[26]);
    let mut cospi_p34_p30: __m128i = pair_set_epi16(cospi[34], cospi[30]);
    let mut cospi_p30_m34: __m128i = pair_set_epi16(cospi[30], -cospi[34]);
    let mut cospi_p42_p22: __m128i = pair_set_epi16(cospi[42], cospi[22]);
    let mut cospi_p22_m42: __m128i = pair_set_epi16(cospi[22], -cospi[42]);
    let mut cospi_p50_p14: __m128i = pair_set_epi16(cospi[50], cospi[14]);
    let mut cospi_p14_m50: __m128i = pair_set_epi16(cospi[14], -cospi[50]);
    let mut cospi_p58_p06: __m128i = pair_set_epi16(cospi[58], cospi[6]);
    let mut cospi_p06_m58: __m128i = pair_set_epi16(cospi[6], -cospi[58]);
    let mut cospi_arr: [__m256i; 20] = [_mm256_setzero_si256(); 20];
    cospi_arr[0] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p32_p32), cospi_p32_p32);
    cospi_arr[1] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p32_m32), cospi_p32_m32);
    cospi_arr[2] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p32_p32), cospi_p32_p32);
    cospi_arr[3] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p32_m32), cospi_p32_m32);
    cospi_arr[4] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p16_p48), cospi_m48_p16);
    cospi_arr[5] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p48_m16), cospi_p16_p48);
    cospi_arr[6] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p16_p48), cospi_m48_p16);
    cospi_arr[7] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p48_m16), cospi_p16_p48);
    cospi_arr[8] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p08_p56), cospi_p40_p24);
    cospi_arr[9] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p56_m08), cospi_p24_m40);
    cospi_arr[10] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_m56_p08), cospi_m24_p40);
    cospi_arr[11] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p08_p56), cospi_p40_p24);
    cospi_arr[12] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p02_p62), cospi_p10_p54);
    cospi_arr[13] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p62_m02), cospi_p54_m10);
    cospi_arr[14] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p18_p46), cospi_p26_p38);
    cospi_arr[15] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p46_m18), cospi_p38_m26);
    cospi_arr[16] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p34_p30), cospi_p42_p22);
    cospi_arr[17] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p30_m34), cospi_p22_m42);
    cospi_arr[18] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p50_p14), cospi_p58_p06);
    cospi_arr[19] =
        _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(cospi_p14_m50), cospi_p06_m58);
    let mut x: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x[0] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[0]), input[4]);
    x[1] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[2]), input[6]);
    x[2] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[8]), input[12]);
    x[3] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[10]), input[14]);
    x[4] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[1]), input[9]);
    x[5] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[3]), input[11]);
    x[6] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[5]), input[13]);
    x[7] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(input[7]), input[15]);
    // stage 1
    let mut x1: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x1[0] = x[0];
    x1[1] = _mm256_subs_epi16(__zero, x[7]);
    x1[2] = x[2];
    x1[3] = _mm256_subs_epi16(__zero, x[5]);
    x1[4] = _mm256_subs_epi16(__zero, x[4]);
    x1[5] = x[3];
    x1[6] = _mm256_subs_epi16(__zero, x[6]);
    x1[7] = x[1];
    // stage 2
    let mut x2: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x2[0] = _mm256_blend_epi32::<0xf0>(x1[0], x1[1]);
    x2[3] = _mm256_blend_epi32::<0xf0>(x1[3], x1[2]);
    x2[4] = _mm256_blend_epi32::<0xf0>(x1[4], x1[5]);
    x2[7] = _mm256_blend_epi32::<0xf0>(x1[7], x1[6]);
    in0 = _mm256_blend_epi32::<0xf0>(x1[1], x1[0]);
    in1 = _mm256_blend_epi32::<0xf0>(x1[2], x1[3]);
    btf_16_avx2_core(
        cospi_arr[0],
        cospi_arr[1],
        in0,
        in1,
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x2[1] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp0), temp1);
    x2[2] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp2), temp3);
    in0 = _mm256_permute2f128_si256::<0x21>(x1[7], x1[6]);
    in1 = _mm256_permute2f128_si256::<0x21>(x1[4], x1[5]);
    btf_16_avx2_core(
        cospi_arr[2],
        cospi_arr[3],
        in0,
        in1,
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x2[5] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp0), temp1);
    x2[6] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp2), temp3);
    // stage 3
    let mut x3: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x3[0] = _mm256_adds_epi16(x2[0], x2[1]);
    x3[1] = _mm256_subs_epi16(x2[0], x2[1]);
    x3[2] = _mm256_adds_epi16(x2[3], x2[2]);
    x3[3] = _mm256_subs_epi16(x2[3], x2[2]);
    x3[4] = _mm256_adds_epi16(x2[4], x2[5]);
    x3[5] = _mm256_subs_epi16(x2[4], x2[5]);
    x3[6] = _mm256_adds_epi16(x2[7], x2[6]);
    x3[7] = _mm256_subs_epi16(x2[7], x2[6]);
    // stage 4
    let mut x4: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x4[0] = x3[0];
    x4[1] = x3[1];
    x4[4] = x3[4];
    x4[5] = x3[5];
    in0 = _mm256_permute2f128_si256::<0x20>(x3[2], x3[3]);
    in1 = _mm256_permute2f128_si256::<0x31>(x3[2], x3[3]);
    btf_16_avx2_core(
        cospi_arr[4],
        cospi_arr[5],
        in0,
        in1,
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x4[2] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp0), temp1);
    x4[3] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp2), temp3);
    in0 = _mm256_permute2f128_si256::<0x20>(x3[6], x3[7]);
    in1 = _mm256_permute2f128_si256::<0x31>(x3[6], x3[7]);
    btf_16_avx2_core(
        cospi_arr[6],
        cospi_arr[7],
        in0,
        in1,
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x4[6] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp0), temp1);
    x4[7] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp2), temp3);
    // stage 5
    let mut x5: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x5[0] = _mm256_adds_epi16(x4[0], x4[2]);
    x5[1] = _mm256_subs_epi16(x4[0], x4[2]);
    x5[2] = _mm256_adds_epi16(x4[1], x4[3]);
    x5[3] = _mm256_subs_epi16(x4[1], x4[3]);
    x5[4] = _mm256_adds_epi16(x4[4], x4[6]);
    x5[5] = _mm256_subs_epi16(x4[4], x4[6]);
    x5[6] = _mm256_adds_epi16(x4[5], x4[7]);
    x5[7] = _mm256_subs_epi16(x4[5], x4[7]);
    // stage 6
    let mut x6: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x6[0] = x5[0];
    x6[1] = x5[2];
    x6[2] = x5[1];
    x6[3] = x5[3];
    in0 = _mm256_permute2f128_si256::<0x20>(x5[4], x5[6]);
    in1 = _mm256_permute2f128_si256::<0x31>(x5[4], x5[6]);
    btf_16_avx2_core(
        cospi_arr[8],
        cospi_arr[9],
        in0,
        in1,
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x6[4] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp0), temp1);
    x6[5] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp2), temp3);
    in0 = _mm256_permute2f128_si256::<0x20>(x5[5], x5[7]);
    in1 = _mm256_permute2f128_si256::<0x31>(x5[5], x5[7]);
    btf_16_avx2_core(
        cospi_arr[10],
        cospi_arr[11],
        in0,
        in1,
        &mut temp0,
        &mut temp1,
        &mut temp2,
        &mut temp3,
        __rounding_256,
        cos_bit,
    );
    x6[6] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp0), temp1);
    x6[7] = _mm256_insertf128_si256::<0x1>(_mm256_castsi128_si256(temp2), temp3);
    // stage 7
    let mut x7: [__m256i; 8] = [_mm256_setzero_si256(); 8];
    x7[0] = _mm256_adds_epi16(x6[0], x6[4]);
    x7[1] = _mm256_subs_epi16(x6[0], x6[4]);
    x7[2] = _mm256_adds_epi16(x6[1], x6[5]);
    x7[3] = _mm256_subs_epi16(x6[1], x6[5]);
    x7[4] = _mm256_adds_epi16(x6[2], x6[6]);
    x7[5] = _mm256_subs_epi16(x6[2], x6[6]);
    x7[6] = _mm256_adds_epi16(x6[3], x6[7]);
    x7[7] = _mm256_subs_epi16(x6[3], x6[7]);
    // stage 8
    in0 = _mm256_permute2f128_si256::<0x20>(x7[0], x7[2]);
    in1 = _mm256_permute2f128_si256::<0x31>(x7[0], x7[2]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[12],
            cospi_arr[13],
            in0,
            in1,
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[15] = _rw_4;
        output[0] = _rw_5;
        output[13] = _rw_6;
        output[2] = _rw_7;
    }
    in0 = _mm256_permute2f128_si256::<0x20>(x7[4], x7[6]);
    in1 = _mm256_permute2f128_si256::<0x31>(x7[4], x7[6]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[14],
            cospi_arr[15],
            in0,
            in1,
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[11] = _rw_4;
        output[4] = _rw_5;
        output[9] = _rw_6;
        output[6] = _rw_7;
    }
    in0 = _mm256_permute2f128_si256::<0x20>(x7[1], x7[3]);
    in1 = _mm256_permute2f128_si256::<0x31>(x7[1], x7[3]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[16],
            cospi_arr[17],
            in0,
            in1,
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[7] = _rw_4;
        output[8] = _rw_5;
        output[5] = _rw_6;
        output[10] = _rw_7;
    }
    in0 = _mm256_permute2f128_si256::<0x20>(x7[5], x7[7]);
    in1 = _mm256_permute2f128_si256::<0x31>(x7[5], x7[7]);
    {
        let mut _rw_4 = _mm_setzero_si128();
        let mut _rw_5 = _mm_setzero_si128();
        let mut _rw_6 = _mm_setzero_si128();
        let mut _rw_7 = _mm_setzero_si128();
        btf_16_avx2_core(
            cospi_arr[18],
            cospi_arr[19],
            in0,
            in1,
            &mut _rw_4,
            &mut _rw_5,
            &mut _rw_6,
            &mut _rw_7,
            __rounding_256,
            cos_bit,
        );
        output[3] = _rw_4;
        output[12] = _rw_5;
        output[1] = _rw_6;
        output[14] = _rw_7;
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fadst8x16_new_avx2(input: *const __m128i, output: *mut __m128i, mut cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    fadst8x16_new_avx2_core(&input_v, &mut *(output as *mut [__m128i; 16]), cos_bit);
}

#[inline]
#[target_feature(enable = "avx2")]
fn fidentity8x16_new_avx2_body(
    cos_bit: i8,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    let _ = cos_bit;
    let one: __m256i = _mm256_set1_epi16(1);
    let mut temp: __m256i;
    for i in (0..16).step_by(2) {
        temp = _mm256_insertf128_si256::<0x1>(
            _mm256_castsi128_si256(_op0(i as isize)),
            _op0((i + 1) as isize),
        );
        let a_lo: __m256i = _mm256_unpacklo_epi16(temp, one);
        let a_hi: __m256i = _mm256_unpackhi_epi16(temp, one);
        let b_lo: __m256i = scale_round_avx2(a_lo, 2 * NewSqrt2);
        let b_hi: __m256i = scale_round_avx2(a_hi, 2 * NewSqrt2);
        temp = _mm256_packs_epi32(b_lo, b_hi);
        _op1(i as isize, _mm256_castsi256_si128(temp));
        _op1((i + 1) as isize, _mm256_extractf128_si256::<0x1>(temp));
    }
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn fidentity8x16_new_avx2(input: *const __m128i, output: *mut __m128i, cos_bit: i8) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `fidentity8x16_new_avx2`.
    fidentity8x16_new_avx2_body(cos_bit, _rd(input), _wr(output));
}

static row_txfm8x16_arr: [transform_1d_avx2; (TX_TYPES) as usize] = [
    Some(fdct8x8_new_avx2),
    Some(fdct8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fdct8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
    Some(fdct8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
    Some(fadst8x8_new_avx2),
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
static col_txfm8x16_arr: [transform_1d_sse2; (TX_TYPES) as usize] = [
    Some(fdct8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fdct8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fdct8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
    Some(fdct8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
static col_txfm16x8_arr: [transform_1d_avx2; (TX_TYPES) as usize] = [
    Some(fdct8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fdct8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fdct8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
    Some(fdct8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
    Some(fadst8x8_new_avx2),
    Some(fidentity8x8_new_avx2),
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
static row_txfm16x8_arr: [transform_1d_sse2; (TX_TYPES) as usize] = [
    Some(fdct8x16_new_avx2),
    Some(fdct8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fdct8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
    Some(fdct8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
    Some(fadst8x16_new_avx2),
    Some(fidentity8x16_new_avx2),
    Some(fadst8x16_new_avx2),
];

// DCT_DCT
// ADST_DCT
// DCT_ADST
// ADST_ADST
// FLIPADST_DCT
// DCT_FLIPADST
// FLIPADST_FLIPADST
// ADST_FLIPADST
// FLIPADST_ADST
// IDTX
// V_DCT
// H_DCT
// V_ADST
// H_ADST
// V_FLIPADST
// H_FLIPADST
#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_8x16_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, isize),
    _F2: Fn(isize, __m256i),
    _F3: Fn(usize, isize) -> __m128i,
    _F4: Fn(isize) -> __m256i,
    _F5: Fn(transform_1d_sse2, isize, isize, i8),
    _F6: Fn(transform_1d_avx2, isize, isize, i8),
    _F7: Fn(isize) -> __m128i,
    _F8: Fn(isize, __m128i),
>(
    (_op2, tx_type, bd): (_F0, u8, i32),
    (_op5, _op12): (_F1, _F2),
    (_op3, _op11): (_F3, _F4),
    (_op4, _op9, _op0): (_F5, _F6, _F7),
    (_op1, stride): (_F8, i32),
    _op7: impl Fn((bool, isize), __m128i),
    _op8: impl Fn((bool, isize), (bool, isize), isize),
    _op10: impl Fn(isize, i32, i32),
) {
    let _ = bd;
    let _shift_ti: usize = TX_8X16 as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(TX_8X16 as u8);
    let txh_idx: i32 = get_txh_idx(TX_8X16 as u8);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = 8;
    let height: i32 = 16;
    let col_txfm: transform_1d_sse2 = col_txfm8x16_arr[tx_type as usize];
    let row_txfm: transform_1d_avx2 = row_txfm8x16_arr[tx_type as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    if ud_flip != 0 {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_flip_body(
            (stride, height),
            &_op0,
            &_op1,
        );
    } else {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_body(
            (stride, height),
            &_op0,
            &_op1,
        );
    }
    crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
        (height, _op2(_shift_ti, shift) as i32),
        |_r0| _op3(0, _r0),
        &_op1,
    );
    _op4(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
    crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
        (height, _op2(_shift_ti, shift + 1_isize) as i32),
        |_r0| _op3(0, _r0),
        &_op1,
    );
    _op5(0_isize, 0_isize);
    _op5(8_isize, 8_isize);
    let mut bufl: (bool, isize) = (false, 0);
    let mut bufu: (bool, isize) = (false, 0);
    if lr_flip != 0 {
        bufl = (false, 0_isize);
        bufu = (false, 8_isize);
        {
            let _fsz = width as isize;
            for _fi in 0.._fsz {
                _op7(
                    (bufl.0, (bufl.1) + _fsz - _fi - 1),
                    _op3(1, ((width * 0) as isize) + _fi),
                );
            }
        };
        {
            let _fsz = width as isize;
            for _fi in 0.._fsz {
                _op7(
                    (bufu.0, (bufu.1) + _fsz - _fi - 1),
                    _op3(1, ((width * 1) as isize) + _fi),
                );
            }
        };
    } else {
        bufl = (true, (width * 0) as isize);
        bufu = (true, (width * 1) as isize);
    }
    _op8(bufl, bufu, 0_isize);
    _op9(row_txfm, 0_isize, 0_isize, cos_bit_row as i8);
    _op10(0_isize, width, _op2(_shift_ti, shift + 2_isize) as i32);
    store_rect_buffer_16bit_to_32bit_w16_avx2_body((height, width), &_op11, &_op12);
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_8x16_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_8x16_avx2`.
    let (mut buf0, mut buf1) = ([_mm_setzero_si128(); 16], [_mm_setzero_si128(); 16]);
    let mut buf2 = [_mm256_setzero_si256(); 8];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let _p_buf2 = buf2.as_mut_ptr();
    let _s0 = |(s, o): (bool, isize)| unsafe { (if s { _p_buf1 } else { _p_buf0 }).offset(o) };
    lowbd_fwd_txfm2d_8x16_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_tr8x8(_p_buf0.cast_const(), _p_buf1), _wra_b(output)),
        (_rdm_n([_p_buf0, _p_buf1]), _rd(_p_buf2.cast_const())),
        (_fn_tx3(_p_buf0), _fn_tx3(_p_buf2), _rda_b(input)),
        (_wr(_p_buf0), stride),
        |(s, o), v| unsafe { *(_s0((s, o))) = v },
        |p0, p1, o2| unsafe {
            pack_reg(_s0(p0) as *const _, _s0(p1) as *const _, _p_buf2.offset(o2))
        },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf2.offset(o0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "avx2")]
fn lowbd_fwd_txfm2d_16x8_avx2_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(usize, isize) -> __m128i,
    _F2: Fn(usize, isize, __m128i),
    _F3: Fn(transform_1d_avx2, isize, isize, i8),
    _F4: Fn(isize, __m128i),
    _F5: Fn(isize) -> __m128i,
>(
    (_op3, tx_type, bd): (_F0, u8, i32),
    (_op8, _op1): (_F1, _F2),
    (_op5, _op13, _op0): (_F3, _F4, _F5),
    stride: i32,
    _op2: impl Fn(isize, isize, isize),
    _op4: impl Fn(isize, i32, i32),
    _op6: impl Fn(isize, isize),
    _op7: impl Fn(isize, isize),
    _op9: impl Fn((bool, isize), __m128i),
    _op10: impl Fn(transform_1d_sse2, (bool, isize), (bool, isize), i8),
) {
    let _ = bd;
    let _shift_ti: usize = TX_16X8 as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(TX_16X8 as u8);
    let txh_idx: i32 = get_txh_idx(TX_16X8 as u8);
    let cos_bit_col: i32 = av1_fwd_cos_bit_col[txw_idx as usize][txh_idx as usize] as i32;
    let cos_bit_row: i32 = av1_fwd_cos_bit_row[txw_idx as usize][txh_idx as usize] as i32;
    let width: i32 = 16;
    let height: i32 = 8;
    let col_txfm: transform_1d_avx2 = col_txfm16x8_arr[tx_type as usize];
    let row_txfm: transform_1d_sse2 = row_txfm16x8_arr[tx_type as usize];
    let mut buf: (bool, isize) = (false, 0);
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    if ud_flip != 0 {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_flip_body(
            (stride, height),
            |o| _op0((((8 * 0) as isize) * 2_isize) + o),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_flip_body(
            (stride, height),
            |o| _op0((((8 * 1) as isize) * 2_isize) + o),
            |o, v| _op1(0, (8_isize) + o, v),
        );
    } else {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_body(
            (stride, height),
            |o| _op0((((8 * 0) as isize) * 2_isize) + o),
            |_r0, _r1| _op1(0, _r0, _r1),
        );
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_16bit_to_16bit_body(
            (stride, height),
            |o| _op0((((8 * 1) as isize) * 2_isize) + o),
            |o, v| _op1(0, (8_isize) + o, v),
        );
    }
    _op2(0_isize, 8_isize, 0_isize);
    _op4(0_isize, height, _op3(_shift_ti, shift) as i32);
    _op5(col_txfm, 0_isize, 0_isize, cos_bit_col as i8);
    _op4(0_isize, height, _op3(_shift_ti, shift + 1_isize) as i32);
    _op6(0_isize, 0_isize);
    _op7(0_isize, 0_isize);
    if lr_flip != 0 {
        buf = (false, 0_isize);
        {
            let _fsz = width as isize;
            for _fi in 0.._fsz {
                _op9((buf.0, (buf.1) + _fsz - _fi - 1), _op8(0, (0_isize) + _fi));
            }
        };
    } else {
        buf = (true, 0_isize);
    }
    _op10(row_txfm, buf, buf, cos_bit_row as i8);
    crate::simd::av1__common__x86__av1_txfm_sse2::round_shift_16bit_body(
        (width, _op3(_shift_ti, shift + 2_isize) as i32),
        |o| {
            if buf.0 {
                _op8(0, (buf.1) + o)
            } else {
                _op8(1, (buf.1) + o)
            }
        },
        |o, v| {
            if buf.0 {
                _op1(1, (buf.1) + o, v)
            } else {
                _op1(0, (buf.1) + o, v)
            }
        },
    );
    crate::simd::av1__common__x86__av1_txfm_sse2::store_rect_buffer_16bit_to_32bit_w8_body(
        (height, width),
        |o| {
            if buf.0 {
                _op8(0, (buf.1) + o)
            } else {
                _op8(1, (buf.1) + o)
            }
        },
        &_op13,
    );
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn lowbd_fwd_txfm2d_16x8_avx2(
    input: *const i16,
    output: *mut i32,
    stride: i32,
    tx_type: u8,
    bd: i32,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_fwd_txfm2d_16x8_avx2`.
    let (mut buf0, mut buf1) = ([_mm_setzero_si128(); 16], [_mm_setzero_si128(); 16]);
    let mut buf2 = [_mm256_setzero_si256(); 8];
    let (_p_buf0, _p_buf1) = (buf0.as_mut_ptr(), buf1.as_mut_ptr());
    let _p_buf2 = buf2.as_mut_ptr();
    let _s0 = |(s, o): (bool, isize)| unsafe { (if s { _p_buf1 } else { _p_buf0 }).offset(o) };
    lowbd_fwd_txfm2d_16x8_avx2_body(
        (_rd_tab(&raw const av1_fwd_txfm_shift_ls), tx_type, bd),
        (_rdm_n([_p_buf1, _p_buf0]), _wr_n([_p_buf0, _p_buf1])),
        (_fn_tx3(_p_buf2), _wra_b(output), _rda_b(input)),
        stride,
        |o0, o1, o2| unsafe {
            pack_reg(
                _p_buf0.offset(o0) as *const _,
                _p_buf0.offset(o1) as *const _,
                _p_buf2.offset(o2),
            )
        },
        |o0, a1, a2| unsafe { round_shift_16bit_w16_avx2(_p_buf2.offset(o0), a1, a2) },
        |o0, o1| unsafe {
            transpose_16bit_16x8_avx2(_p_buf2.offset(o0) as *const _, _p_buf2.offset(o1))
        },
        |o0, o1| unsafe { extract_reg(_p_buf2.offset(o0) as *const _, _p_buf1.offset(o1)) },
        |(s, o), v| unsafe { *(_s0((s, o))) = v },
        |f, p0, p1, a2| unsafe { f.unwrap()(_s0(p0) as *const _, _s0(p1), a2) },
    );
}

static fwd_txfm2d_func_ls: [FwdTxfm2dFunc; (TX_SIZES_ALL) as usize] = [
    Some(av1_lowbd_fwd_txfm2d_4x4_sse2),
    Some(av1_lowbd_fwd_txfm2d_8x8_avx2),
    Some(lowbd_fwd_txfm2d_16x16_avx2),
    Some(lowbd_fwd_txfm2d_32x32_avx2),
    Some(lowbd_fwd_txfm2d_64x64_avx2),
    Some(av1_lowbd_fwd_txfm2d_4x8_sse2),
    Some(av1_lowbd_fwd_txfm2d_8x4_sse2),
    Some(lowbd_fwd_txfm2d_8x16_avx2),
    Some(lowbd_fwd_txfm2d_16x8_avx2),
    Some(lowbd_fwd_txfm2d_16x32_avx2),
    Some(lowbd_fwd_txfm2d_32x16_avx2),
    Some(lowbd_fwd_txfm2d_32x64_avx2),
    Some(lowbd_fwd_txfm2d_64x32_avx2),
    Some(av1_lowbd_fwd_txfm2d_4x16_sse2),
    Some(av1_lowbd_fwd_txfm2d_16x4_sse2),
    Some(av1_lowbd_fwd_txfm2d_8x32_sse2),
    Some(av1_lowbd_fwd_txfm2d_32x8_sse2),
    Some(lowbd_fwd_txfm2d_16x64_avx2),
    Some(lowbd_fwd_txfm2d_64x16_avx2),
];

// 4x4 transform
// 8x8 transform
// 16x16 transform
// 32x32 transform
// 64x64 transform
// 4x8 transform
// 8x4 transform
// 8x16 transform
// 16x8 transform
// 16x32 transform
// 32x16 transform
// 32x64 transform
// 64x32 transform
// 4x16 transform
// 16x4 transform
// 8x32 transform
// 32x8 transform
// 16x64 transform
// 64x16 transform
#[inline]
#[target_feature(enable = "avx2")]
fn av1_lowbd_fwd_txfm_avx2_body(
    diff_stride: i32,
    _op0: impl Fn(isize) -> u8,
    _op1: impl Fn(isize) -> i32,
    _op2: impl Fn(i32),
    _op3: impl Fn(isize) -> u8,
    _op4: impl Fn(isize) -> i32,
    _op5: impl Fn(FwdTxfm2dFunc, i32, u8, i32),
) {
    let mut fwd_txfm2d_func: FwdTxfm2dFunc = fwd_txfm2d_func_ls[_op0(0_isize) as usize];
    if _op1(0_isize) != 0 && (_op0(0_isize) as i32) == TX_4X4 {
        _op2(diff_stride);
    } else {
        _op5(fwd_txfm2d_func, diff_stride, _op3(0_isize), _op4(0_isize));
    }
}

#[target_feature(enable = "avx2")]
pub unsafe extern "C-unwind" fn av1_lowbd_fwd_txfm_avx2(
    src_diff: *const i16,
    coeff: *mut i32,
    diff_stride: i32,
    txfm_param: *mut TxfmParam,
) {
    // SAFETY: Caller guarantees x86-64 `avx2` is available and pointer arguments (`src_diff`, `coeff`, `txfm_param`) are valid for the region and alignment accessed by `av1_lowbd_fwd_txfm_avx2`.
    av1_lowbd_fwd_txfm_avx2_body(
        diff_stride,
        |o| unsafe { (*txfm_param.offset(o)).tx_size },
        |o| unsafe { (*txfm_param.offset(o)).lossless },
        |a2| unsafe { av1_lowbd_fwd_txfm_c(src_diff, coeff, a2, txfm_param) },
        |o| unsafe { (*txfm_param.offset(o)).tx_type },
        |o| unsafe { (*txfm_param.offset(o)).bd },
        |f, a2, a3, a4| unsafe { f.unwrap()(src_diff, coeff, a2, a3, a4) },
    );
}
