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

// Translated from upstream/aom/av1/common/x86/av1_inv_txfm_ssse3.h and
// av1_inv_txfm_ssse3.c (ADR 0056, ADR 0058). Upstream compiles the .c file
// with -mssse3. The header items that the high-bitdepth inverse transforms
// use (the eob helpers; the tables are in inv_txfm_tables.rs) were
// translated by hand first. The header's butterfly macros and
// round_shift_16bit_ssse3 were written by hand with the same expansion, and
// the .c file was transliterated with a typing-aware C-subset printer (not
// C2Rust) and reviewed against the C function by function: the same sequence
// of intrinsic and helper calls, and the same identifiers, constants, and
// operators in order, as ADR 0058 describes for the high-bitdepth transforms.
//
// Translation notes:
// - Every function of the .c file carries `ssse3`. The RTCD specialization
//   av1_inv_txfm_add_ssse3 is exported under its upstream name; the other
//   non-static functions, which av1_inv_txfm_avx2.c calls, are public Rust
//   functions.
// - The eob helpers use no intrinsics; they carry `ssse3`, the flag of the
//   header's own translation unit, and inline into SSE4.1 and AVX2 callers.
// - `int *` out-parameters and array parameters stay raw pointers
//   (`in[i]` -> `*in_.offset(i)`), so in-place calls keep the C aliasing.
//   Local arrays are Rust arrays (`x[i]` -> `x[i as usize]`) and start zeroed.
// - C integer conversions are explicit (`as`); `switch` becomes `match` on
//   the `int`-promoted value; `assert` becomes `debug_assert!`. Calling a NULL
//   `transform_1d_ssse3` entry, which C leaves undefined, panics through
//   `Option::unwrap`.
// - Immediate operands become const generics. Shift counts that are run-time
//   `int` values use the count-register intrinsics, which is what GCC and
//   Clang emit for a non-constant count.
// - The butterfly macros read `__rounding` and `cos_bit` from the caller's
//   scope in C; the Rust macros take them as trailing arguments.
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
use crate::simd::aom_dsp__x86__txfm_common_sse2::pair_set_epi16;
use crate::simd::av1__common__inv_txfm_tables::{
    av1_eob_to_eobxy_default, eob_fill, hitx_1d_tab, lowbd_txfm_all_1d_zeros_idx,
    tx_size_wide_log2_eob, vitx_1d_tab,
};
use crate::simd::av1__common__x86__av1_txfm_sse2::{
    btf_16_4p_sse2, btf_16_sse2, flip_buf_sse2, load_32bit_to_16bit, load_buffer_32bit_to_16bit,
    load_buffer_32bit_to_16bit_w4, round_shift_16bit,
};
use crate::types::TxfmParam;

// From av1/common/enums.h.
type TX_SIZE = u8;

// 1D itx types
pub const ITX_TYPES_1D: i32 = 3;

#[inline]
#[target_feature(enable = "ssse3")]
pub(crate) fn get_eobx_eoby_scan_default_val(tx_size: TX_SIZE, eob: i32) -> (i32, i32) {
    if eob == 1 {
        return (0, 0);
    }
    let tx_w_log2: i32 = tx_size_wide_log2_eob[tx_size as usize];
    let eob_row: i32 = (eob - 1) >> tx_w_log2;
    let eobxy: i32 = av1_eob_to_eobxy_default[tx_size as usize][eob_row as usize] as i32;
    (eobxy & 0xFF, eobxy >> 8)
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe fn get_eobx_eoby_scan_default(
    eobx: *mut i32,
    eoby: *mut i32,
    tx_size: TX_SIZE,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and `eobx` and `eoby`
    // are valid, writable `i32` pointers.
    let (x, y) = get_eobx_eoby_scan_default_val(tx_size, eob);
    *eobx = x;
    *eoby = y;
}

#[inline]
#[target_feature(enable = "ssse3")]
pub(crate) fn get_eobx_eoby_scan_h_identity_val(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let eobx_max: i32 = AOMMIN(32, txfm_size_col) - 1;
    let x = if eob >= eobx_max {
        eobx_max
    } else {
        eob_fill[eob as usize]
    };
    let temp_eoby: i32 = eob / (eobx_max + 1);
    debug_assert!(temp_eoby < 32);
    (x, eob_fill[temp_eoby as usize])
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe fn get_eobx_eoby_scan_h_identity(
    eobx: *mut i32,
    eoby: *mut i32,
    tx_size: TX_SIZE,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and `eobx` and `eoby`
    // are valid, writable `i32` pointers.
    let (x, y) = get_eobx_eoby_scan_h_identity_val(tx_size, eob);
    *eobx = x;
    *eoby = y;
}

#[inline]
#[target_feature(enable = "ssse3")]
pub(crate) fn get_eobx_eoby_scan_v_identity_val(tx_size: TX_SIZE, mut eob: i32) -> (i32, i32) {
    eob -= 1;
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let eoby_max: i32 = AOMMIN(32, txfm_size_row) - 1;
    let x = eob_fill[(eob / (eoby_max + 1)) as usize];
    let y = if eob >= eoby_max {
        eoby_max
    } else {
        eob_fill[eob as usize]
    };
    (x, y)
}

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe fn get_eobx_eoby_scan_v_identity(
    eobx: *mut i32,
    eoby: *mut i32,
    tx_size: TX_SIZE,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and `eobx` and `eoby`
    // are valid, writable `i32` pointers.
    let (x, y) = get_eobx_eoby_scan_v_identity_val(tx_size, eob);
    *eobx = x;
    *eoby = y;
}

// From av1/common/enums.h.
type TX_TYPE = u8;

pub const TX_4X4: i32 = 0;
pub const TX_8X8: i32 = 1;
pub const TX_16X16: i32 = 2;
pub const TX_32X32: i32 = 3;
pub const TX_64X64: i32 = 4;
pub const TX_4X8: i32 = 5;
pub const TX_8X4: i32 = 6;
pub const TX_8X16: i32 = 7;
pub const TX_16X8: i32 = 8;
pub const TX_16X32: i32 = 9;
pub const TX_32X16: i32 = 10;
pub const TX_32X64: i32 = 11;
pub const TX_64X32: i32 = 12;
pub const TX_4X16: i32 = 13;
pub const TX_16X4: i32 = 14;
pub const TX_8X32: i32 = 15;
pub const TX_32X8: i32 = 16;
pub const TX_16X64: i32 = 17;
pub const TX_64X16: i32 = 18;
pub const TX_SIZES_ALL: i32 = 19;
pub const TX_SIZES: i32 = TX_4X8;

pub const DCT_DCT: i32 = 0;
pub const ADST_DCT: i32 = 1;
pub const DCT_ADST: i32 = 2;
pub const ADST_ADST: i32 = 3;
pub const FLIPADST_DCT: i32 = 4;
pub const DCT_FLIPADST: i32 = 5;
pub const FLIPADST_FLIPADST: i32 = 6;
pub const ADST_FLIPADST: i32 = 7;
pub const FLIPADST_ADST: i32 = 8;
pub const IDTX: i32 = 9;
pub const V_DCT: i32 = 10;
pub const H_DCT: i32 = 11;
pub const V_ADST: i32 = 12;
pub const H_ADST: i32 = 13;
pub const V_FLIPADST: i32 = 14;
pub const H_FLIPADST: i32 = 15;
pub const TX_TYPES: i32 = 16;

// From av1/common/av1_inv_txfm1d_cfg.h.
pub const INV_COS_BIT: i32 = 12;

// From av1/common/av1_txfm.h.
pub const NewSqrt2Bits: i32 = 12;
// 2^12 * sqrt(2)
pub const NewSqrt2: i32 = 5793;
// 2^12 / sqrt(2)
pub const NewInvSqrt2: i32 = 2896;

// From av1/common/x86/av1_inv_txfm_ssse3.h.
macro_rules! btf_16_ssse3 {
    ($w0:expr, $w1:expr, $in:expr, $out0:expr, $out1:expr) => {{
        let _w0: __m128i = _mm_set1_epi16(($w0 * 8) as i16);
        let _w1: __m128i = _mm_set1_epi16(($w1 * 8) as i16);
        let _in: __m128i = $in;
        $out0 = _mm_mulhrs_epi16(_in, _w0);
        $out1 = _mm_mulhrs_epi16(_in, _w1);
    }};
}
pub(crate) use btf_16_ssse3;

macro_rules! btf_16_adds_subs_sse2 {
    ($in0:expr, $in1:expr) => {{
        let _in0: __m128i = $in0;
        let _in1: __m128i = $in1;
        $in0 = _mm_adds_epi16(_in0, _in1);
        $in1 = _mm_subs_epi16(_in0, _in1);
    }};
}
pub(crate) use btf_16_adds_subs_sse2;

macro_rules! btf_16_subs_adds_sse2 {
    ($in0:expr, $in1:expr) => {{
        let _in0: __m128i = $in0;
        let _in1: __m128i = $in1;
        $in1 = _mm_subs_epi16(_in0, _in1);
        $in0 = _mm_adds_epi16(_in0, _in1);
    }};
}
pub(crate) use btf_16_subs_adds_sse2;

macro_rules! btf_16_adds_subs_out_sse2 {
    ($out0:expr, $out1:expr, $in0:expr, $in1:expr) => {{
        let _in0: __m128i = $in0;
        let _in1: __m128i = $in1;
        $out0 = _mm_adds_epi16(_in0, _in1);
        $out1 = _mm_subs_epi16(_in0, _in1);
    }};
}
pub(crate) use btf_16_adds_subs_out_sse2;

#[inline]
#[target_feature(enable = "ssse3")]
pub unsafe fn round_shift_16bit_ssse3(in_: *mut __m128i, size: i32, bit: i32) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and `in_` points
    // to a valid, aligned buffer of at least `size` `__m128i` vectors.
    if bit < 0 {
        let scale: __m128i = _mm_set1_epi16((1 << (15 + bit)) as i16);
        for i in 0..size {
            *in_.offset(i as isize) = _mm_mulhrs_epi16(*in_.offset(i as isize), scale);
        }
    } else if bit > 0 {
        for i in 0..size {
            *in_.offset(i as isize) =
                _mm_sll_epi16(*in_.offset(i as isize), _mm_cvtsi32_si128(bit));
        }
    }
}

pub type transform_1d_ssse3 = Option<unsafe fn(*const __m128i, *mut __m128i)>;

// ---------------------------------------------------------------------------
// av1/common/x86/av1_inv_txfm_ssse3.c

// TODO(venkatsanampudi@ittiam.com): move this to header file
// Sqrt2, Sqrt2^2, Sqrt2^3, Sqrt2^4, Sqrt2^5
pub static NewSqrt2list: [i32; (TX_SIZES) as usize] =
    [5793, 2 * 4096, 2 * 5793, 4 * 4096, 4 * 5793];

// TODO(binpengsmail@gmail.com): replace some for loop with do {} while
#[inline]
#[target_feature(enable = "ssse3")]
fn idct4_sse2_core(input: &[__m128i; 4], output: &mut [__m128i; 4]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    // stage 1
    let mut x: [__m128i; 4] = [_mm_setzero_si128(); 4];
    x[0] = input[0];
    x[1] = input[2];
    x[2] = input[1];
    x[3] = input[3];
    // stage 2
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p48_m16,
        cospi_p16_p48,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_adds_subs_out_sse2!(output[0], output[3], x[0], x[3]);
    btf_16_adds_subs_out_sse2!(output[1], output[2], x[1], x[2]);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 4 `__m128i`), `output` (>= 4 `__m128i`).
    let input_v: [__m128i; 4] = core::ptr::read(input as *const [__m128i; 4]);
    idct4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 4]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct4_w4_sse2_core(input: &[__m128i; 4], output: &mut [__m128i; 4]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    // stage 1
    let mut x: [__m128i; 4] = [_mm_setzero_si128(); 4];
    x[0] = input[0];
    x[1] = input[2];
    x[2] = input[1];
    x[3] = input[3];
    // stage 2
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p48_m16,
        cospi_p16_p48,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_adds_subs_out_sse2!(output[0], output[3], x[0], x[3]);
    btf_16_adds_subs_out_sse2!(output[1], output[2], x[1], x[2]);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct4_w4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 4 `__m128i`), `output` (>= 4 `__m128i`).
    let input_v: [__m128i; 4] = core::ptr::read(input as *const [__m128i; 4]);
    idct4_w4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 4]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_idct8_low1_ssse3_core(input: &[__m128i; 1], output: &mut [__m128i; 8]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    // stage 1
    let mut x: [__m128i; 2] = [_mm_setzero_si128(); 2];
    x[0] = input[0];
    // stage 2
    // stage 3
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    // stage 4
    // stage 5
    output[0] = x[0];
    output[7] = x[0];
    output[1] = x[1];
    output[6] = x[1];
    output[2] = x[1];
    output[5] = x[1];
    output[3] = x[0];
    output[4] = x[0];
}

#[target_feature(enable = "ssse3")]
pub unsafe fn av1_idct8_low1_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m128i`), `output` (>= 8 `__m128i`).
    let input_v: [__m128i; 1] = core::ptr::read(input as *const [__m128i; 1]);
    av1_idct8_low1_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 8]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_idct8_sse2_core(input: &[__m128i; 8], output: &mut [__m128i; 8]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    // stage 1
    let mut x: [__m128i; 8] = [_mm_setzero_si128(); 8];
    x[0] = input[0];
    x[1] = input[4];
    x[2] = input[2];
    x[3] = input[6];
    x[4] = input[1];
    x[5] = input[5];
    x[6] = input[3];
    x[7] = input[7];
    // stage 2
    btf_16_sse2!(
        cospi_p56_m08,
        cospi_p08_p56,
        x[4],
        x[7],
        x[4],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p24_m40,
        cospi_p40_p24,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p48_m16,
        cospi_p16_p48,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_subs_adds_sse2!(x[7], x[6]);
    // stage 4
    btf_16_adds_subs_sse2!(x[0], x[3]);
    btf_16_adds_subs_sse2!(x[1], x[2]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    // stage 5
    btf_16_adds_subs_out_sse2!(output[0], output[7], x[0], x[7]);
    btf_16_adds_subs_out_sse2!(output[1], output[6], x[1], x[6]);
    btf_16_adds_subs_out_sse2!(output[2], output[5], x[2], x[5]);
    btf_16_adds_subs_out_sse2!(output[3], output[4], x[3], x[4]);
}

#[target_feature(enable = "ssse3")]
pub unsafe fn av1_idct8_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 8 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    av1_idct8_sse2_core(&input_v, &mut *(output as *mut [__m128i; 8]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct8_w4_sse2_core(input: &[__m128i; 8], output: &mut [__m128i; 8]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    // stage 1
    let mut x: [__m128i; 8] = [_mm_setzero_si128(); 8];
    x[0] = input[0];
    x[1] = input[4];
    x[2] = input[2];
    x[3] = input[6];
    x[4] = input[1];
    x[5] = input[5];
    x[6] = input[3];
    x[7] = input[7];
    // stage 2
    btf_16_4p_sse2!(
        cospi_p56_m08,
        cospi_p08_p56,
        x[4],
        x[7],
        x[4],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p24_m40,
        cospi_p40_p24,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p48_m16,
        cospi_p16_p48,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_subs_adds_sse2!(x[7], x[6]);
    // stage 4
    btf_16_adds_subs_sse2!(x[0], x[3]);
    btf_16_adds_subs_sse2!(x[1], x[2]);
    btf_16_4p_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    // stage 5
    btf_16_adds_subs_out_sse2!(output[0], output[7], x[0], x[7]);
    btf_16_adds_subs_out_sse2!(output[1], output[6], x[1], x[6]);
    btf_16_adds_subs_out_sse2!(output[2], output[5], x[2], x[5]);
    btf_16_adds_subs_out_sse2!(output[3], output[4], x[3], x[4]);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct8_w4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 8 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    idct8_w4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 8]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct16_stage5_sse2_core(
    x: &mut [__m128i; 16],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    btf_16_adds_subs_sse2!(x[0], x[3]);
    btf_16_adds_subs_sse2!(x[1], x[2]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[11]);
    btf_16_adds_subs_sse2!(x[9], x[10]);
    btf_16_subs_adds_sse2!(x[15], x[12]);
    btf_16_subs_adds_sse2!(x[14], x[13]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct16_stage6_sse2_core(
    x: &mut [__m128i; 14],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    btf_16_adds_subs_sse2!(x[0], x[7]);
    btf_16_adds_subs_sse2!(x[1], x[6]);
    btf_16_adds_subs_sse2!(x[2], x[5]);
    btf_16_adds_subs_sse2!(x[3], x[4]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct16_stage7_sse2_core(output: &mut [__m128i; 16], x: &[__m128i; 16]) {
    btf_16_adds_subs_out_sse2!(output[0], output[15], x[0], x[15]);
    btf_16_adds_subs_out_sse2!(output[1], output[14], x[1], x[14]);
    btf_16_adds_subs_out_sse2!(output[2], output[13], x[2], x[13]);
    btf_16_adds_subs_out_sse2!(output[3], output[12], x[3], x[12]);
    btf_16_adds_subs_out_sse2!(output[4], output[11], x[4], x[11]);
    btf_16_adds_subs_out_sse2!(output[5], output[10], x[5], x[10]);
    btf_16_adds_subs_out_sse2!(output[6], output[9], x[6], x[9]);
    btf_16_adds_subs_out_sse2!(output[7], output[8], x[7], x[8]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct16_low1_ssse3_core(input: &[__m128i; 1], output: &mut [__m128i; 16]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    // stage 1
    let mut x: [__m128i; 2] = [_mm_setzero_si128(); 2];
    x[0] = input[0];
    // stage 2
    // stage 3
    // stage 4
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    // stage 5
    // stage 6
    // stage 7
    output[0] = x[0];
    output[15] = x[0];
    output[1] = x[1];
    output[14] = x[1];
    output[2] = x[1];
    output[13] = x[1];
    output[3] = x[0];
    output[12] = x[0];
    output[4] = x[0];
    output[11] = x[0];
    output[5] = x[1];
    output[10] = x[1];
    output[6] = x[1];
    output[9] = x[1];
    output[7] = x[0];
    output[8] = x[0];
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct16_low1_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 1] = core::ptr::read(input as *const [__m128i; 1]);
    idct16_low1_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct16_low8_ssse3_core(input: &[__m128i; 8], output: &mut [__m128i; 16]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    // stage 1
    let mut x: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x[0] = input[0];
    x[2] = input[4];
    x[4] = input[2];
    x[6] = input[6];
    x[8] = input[1];
    x[10] = input[5];
    x[12] = input[3];
    x[14] = input[7];
    // stage 2
    btf_16_ssse3!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_ssse3!(-cospi[36], cospi[28], x[14], x[9], x[14]);
    btf_16_ssse3!(cospi[44], cospi[20], x[10], x[10], x[13]);
    btf_16_ssse3!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    // stage 3
    btf_16_ssse3!(cospi[56], cospi[8], x[4], x[4], x[7]);
    btf_16_ssse3!(-cospi[40], cospi[24], x[6], x[5], x[6]);
    btf_16_adds_subs_sse2!(x[8], x[9]);
    btf_16_subs_adds_sse2!(x[11], x[10]);
    btf_16_adds_subs_sse2!(x[12], x[13]);
    btf_16_subs_adds_sse2!(x[15], x[14]);
    // stage 4
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    btf_16_ssse3!(cospi[48], cospi[16], x[2], x[2], x[3]);
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_subs_adds_sse2!(x[7], x[6]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    idct16_stage5_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct16_stage6_sse2_core(
        (&mut x[..14]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct16_stage7_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct16_low8_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    idct16_low8_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct16_sse2_core(input: &[__m128i; 16], output: &mut [__m128i; 16]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p60_m04: __m128i = pair_set_epi16(cospi[60], -cospi[4]);
    let cospi_p04_p60: __m128i = pair_set_epi16(cospi[4], cospi[60]);
    let cospi_p28_m36: __m128i = pair_set_epi16(cospi[28], -cospi[36]);
    let cospi_p36_p28: __m128i = pair_set_epi16(cospi[36], cospi[28]);
    let cospi_p44_m20: __m128i = pair_set_epi16(cospi[44], -cospi[20]);
    let cospi_p20_p44: __m128i = pair_set_epi16(cospi[20], cospi[44]);
    let cospi_p12_m52: __m128i = pair_set_epi16(cospi[12], -cospi[52]);
    let cospi_p52_p12: __m128i = pair_set_epi16(cospi[52], cospi[12]);
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    // stage 1
    let mut x: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x[0] = input[0];
    x[1] = input[8];
    x[2] = input[4];
    x[3] = input[12];
    x[4] = input[2];
    x[5] = input[10];
    x[6] = input[6];
    x[7] = input[14];
    x[8] = input[1];
    x[9] = input[9];
    x[10] = input[5];
    x[11] = input[13];
    x[12] = input[3];
    x[13] = input[11];
    x[14] = input[7];
    x[15] = input[15];
    // stage 2
    btf_16_sse2!(
        cospi_p60_m04,
        cospi_p04_p60,
        x[8],
        x[15],
        x[8],
        x[15],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p28_m36,
        cospi_p36_p28,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p44_m20,
        cospi_p20_p44,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p12_m52,
        cospi_p52_p12,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_sse2!(
        cospi_p56_m08,
        cospi_p08_p56,
        x[4],
        x[7],
        x[4],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p24_m40,
        cospi_p40_p24,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[9]);
    btf_16_subs_adds_sse2!(x[11], x[10]);
    btf_16_adds_subs_sse2!(x[12], x[13]);
    btf_16_subs_adds_sse2!(x[15], x[14]);
    // stage 4
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p48_m16,
        cospi_p16_p48,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_subs_adds_sse2!(x[7], x[6]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    // stage 5~7
    idct16_stage5_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct16_stage6_sse2_core(
        (&mut x[..14]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct16_stage7_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct16_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    idct16_sse2_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct16_w4_sse2_core(input: &[__m128i; 16], output: &mut [__m128i; 16]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p60_m04: __m128i = pair_set_epi16(cospi[60], -cospi[4]);
    let cospi_p04_p60: __m128i = pair_set_epi16(cospi[4], cospi[60]);
    let cospi_p28_m36: __m128i = pair_set_epi16(cospi[28], -cospi[36]);
    let cospi_p36_p28: __m128i = pair_set_epi16(cospi[36], cospi[28]);
    let cospi_p44_m20: __m128i = pair_set_epi16(cospi[44], -cospi[20]);
    let cospi_p20_p44: __m128i = pair_set_epi16(cospi[20], cospi[44]);
    let cospi_p12_m52: __m128i = pair_set_epi16(cospi[12], -cospi[52]);
    let cospi_p52_p12: __m128i = pair_set_epi16(cospi[52], cospi[12]);
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    // stage 1
    let mut x: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x[0] = input[0];
    x[1] = input[8];
    x[2] = input[4];
    x[3] = input[12];
    x[4] = input[2];
    x[5] = input[10];
    x[6] = input[6];
    x[7] = input[14];
    x[8] = input[1];
    x[9] = input[9];
    x[10] = input[5];
    x[11] = input[13];
    x[12] = input[3];
    x[13] = input[11];
    x[14] = input[7];
    x[15] = input[15];
    // stage 2
    btf_16_4p_sse2!(
        cospi_p60_m04,
        cospi_p04_p60,
        x[8],
        x[15],
        x[8],
        x[15],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p28_m36,
        cospi_p36_p28,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p44_m20,
        cospi_p20_p44,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p12_m52,
        cospi_p52_p12,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_4p_sse2!(
        cospi_p56_m08,
        cospi_p08_p56,
        x[4],
        x[7],
        x[4],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p24_m40,
        cospi_p40_p24,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[9]);
    btf_16_subs_adds_sse2!(x[11], x[10]);
    btf_16_adds_subs_sse2!(x[12], x[13]);
    btf_16_subs_adds_sse2!(x[15], x[14]);
    // stage 4
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p48_m16,
        cospi_p16_p48,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_subs_adds_sse2!(x[7], x[6]);
    btf_16_4p_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    // stage 5
    btf_16_adds_subs_sse2!(x[0], x[3]);
    btf_16_adds_subs_sse2!(x[1], x[2]);
    btf_16_4p_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[11]);
    btf_16_adds_subs_sse2!(x[9], x[10]);
    btf_16_subs_adds_sse2!(x[15], x[12]);
    btf_16_subs_adds_sse2!(x[14], x[13]);
    // stage 6
    btf_16_adds_subs_sse2!(x[0], x[7]);
    btf_16_adds_subs_sse2!(x[1], x[6]);
    btf_16_adds_subs_sse2!(x[2], x[5]);
    btf_16_adds_subs_sse2!(x[3], x[4]);
    btf_16_4p_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    // stage 7
    idct16_stage7_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct16_w4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    idct16_w4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_high16_stage3_sse2_core(x: &mut [__m128i; 32]) {
    btf_16_adds_subs_sse2!(x[16], x[17]);
    btf_16_subs_adds_sse2!(x[19], x[18]);
    btf_16_adds_subs_sse2!(x[20], x[21]);
    btf_16_subs_adds_sse2!(x[23], x[22]);
    btf_16_adds_subs_sse2!(x[24], x[25]);
    btf_16_subs_adds_sse2!(x[27], x[26]);
    btf_16_adds_subs_sse2!(x[28], x[29]);
    btf_16_subs_adds_sse2!(x[31], x[30]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_high16_stage4_sse2_core(
    x: &mut [__m128i; 31],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m08_p56: __m128i = pair_set_epi16(-cospi[8], cospi[56]);
    let cospi_p56_p08: __m128i = pair_set_epi16(cospi[56], cospi[8]);
    let cospi_m56_m08: __m128i = pair_set_epi16(-cospi[56], -cospi[8]);
    let cospi_m40_p24: __m128i = pair_set_epi16(-cospi[40], cospi[24]);
    let cospi_p24_p40: __m128i = pair_set_epi16(cospi[24], cospi[40]);
    let cospi_m24_m40: __m128i = pair_set_epi16(-cospi[24], -cospi[40]);
    btf_16_sse2!(
        cospi_m08_p56,
        cospi_p56_p08,
        x[17],
        x[30],
        x[17],
        x[30],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m56_m08,
        cospi_m08_p56,
        x[18],
        x[29],
        x[18],
        x[29],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m40_p24,
        cospi_p24_p40,
        x[21],
        x[26],
        x[21],
        x[26],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m24_m40,
        cospi_m40_p24,
        x[22],
        x[25],
        x[22],
        x[25],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_high24_stage5_sse2_core(
    x: &mut [__m128i; 32],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[16], x[19]);
    btf_16_adds_subs_sse2!(x[17], x[18]);
    btf_16_subs_adds_sse2!(x[23], x[20]);
    btf_16_subs_adds_sse2!(x[22], x[21]);
    btf_16_adds_subs_sse2!(x[24], x[27]);
    btf_16_adds_subs_sse2!(x[25], x[26]);
    btf_16_subs_adds_sse2!(x[31], x[28]);
    btf_16_subs_adds_sse2!(x[30], x[29]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_high28_stage6_sse2_core(
    x: &mut [__m128i; 30],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[11]);
    btf_16_adds_subs_sse2!(x[9], x[10]);
    btf_16_subs_adds_sse2!(x[15], x[12]);
    btf_16_subs_adds_sse2!(x[14], x[13]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[18],
        x[29],
        x[18],
        x[29],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[19],
        x[28],
        x[19],
        x[28],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[20],
        x[27],
        x[20],
        x[27],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[21],
        x[26],
        x[21],
        x[26],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_stage7_sse2_core(
    x: &mut [__m128i; 32],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    btf_16_adds_subs_sse2!(x[0], x[7]);
    btf_16_adds_subs_sse2!(x[1], x[6]);
    btf_16_adds_subs_sse2!(x[2], x[5]);
    btf_16_adds_subs_sse2!(x[3], x[4]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[16], x[23]);
    btf_16_adds_subs_sse2!(x[17], x[22]);
    btf_16_adds_subs_sse2!(x[18], x[21]);
    btf_16_adds_subs_sse2!(x[19], x[20]);
    btf_16_subs_adds_sse2!(x[31], x[24]);
    btf_16_subs_adds_sse2!(x[30], x[25]);
    btf_16_subs_adds_sse2!(x[29], x[26]);
    btf_16_subs_adds_sse2!(x[28], x[27]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_stage8_sse2_core(
    x: &mut [__m128i; 28],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    btf_16_adds_subs_sse2!(x[0], x[15]);
    btf_16_adds_subs_sse2!(x[1], x[14]);
    btf_16_adds_subs_sse2!(x[2], x[13]);
    btf_16_adds_subs_sse2!(x[3], x[12]);
    btf_16_adds_subs_sse2!(x[4], x[11]);
    btf_16_adds_subs_sse2!(x[5], x[10]);
    btf_16_adds_subs_sse2!(x[6], x[9]);
    btf_16_adds_subs_sse2!(x[7], x[8]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[20],
        x[27],
        x[20],
        x[27],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[21],
        x[26],
        x[21],
        x[26],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[22],
        x[25],
        x[22],
        x[25],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[23],
        x[24],
        x[23],
        x[24],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_stage9_sse2_core(output: &mut [__m128i; 32], x: &[__m128i; 32]) {
    btf_16_adds_subs_out_sse2!(output[0], output[31], x[0], x[31]);
    btf_16_adds_subs_out_sse2!(output[1], output[30], x[1], x[30]);
    btf_16_adds_subs_out_sse2!(output[2], output[29], x[2], x[29]);
    btf_16_adds_subs_out_sse2!(output[3], output[28], x[3], x[28]);
    btf_16_adds_subs_out_sse2!(output[4], output[27], x[4], x[27]);
    btf_16_adds_subs_out_sse2!(output[5], output[26], x[5], x[26]);
    btf_16_adds_subs_out_sse2!(output[6], output[25], x[6], x[25]);
    btf_16_adds_subs_out_sse2!(output[7], output[24], x[7], x[24]);
    btf_16_adds_subs_out_sse2!(output[8], output[23], x[8], x[23]);
    btf_16_adds_subs_out_sse2!(output[9], output[22], x[9], x[22]);
    btf_16_adds_subs_out_sse2!(output[10], output[21], x[10], x[21]);
    btf_16_adds_subs_out_sse2!(output[11], output[20], x[11], x[20]);
    btf_16_adds_subs_out_sse2!(output[12], output[19], x[12], x[19]);
    btf_16_adds_subs_out_sse2!(output[13], output[18], x[13], x[18]);
    btf_16_adds_subs_out_sse2!(output[14], output[17], x[14], x[17]);
    btf_16_adds_subs_out_sse2!(output[15], output[16], x[15], x[16]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_low1_ssse3_core(input: &[__m128i; 1], output: &mut [__m128i; 32]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    // stage 1
    let mut x: [__m128i; 2] = [_mm_setzero_si128(); 2];
    x[0] = input[0];
    // stage 2
    // stage 3
    // stage 4
    // stage 5
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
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
#[target_feature(enable = "ssse3")]
unsafe fn idct32_low1_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m128i`), `output` (>= 32 `__m128i`).
    let input_v: [__m128i; 1] = core::ptr::read(input as *const [__m128i; 1]);
    idct32_low1_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 32]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_low8_ssse3_core(input: &[__m128i; 8], output: &mut [__m128i; 32]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    // stage 1
    let mut x: [__m128i; 32] = [_mm_setzero_si128(); 32];
    x[0] = input[0];
    x[4] = input[4];
    x[8] = input[2];
    x[12] = input[6];
    x[16] = input[1];
    x[20] = input[5];
    x[24] = input[3];
    x[28] = input[7];
    // stage 2
    btf_16_ssse3!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_ssse3!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_ssse3!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_ssse3!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    // stage 3
    btf_16_ssse3!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_ssse3!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    x[17] = x[16];
    x[18] = x[19];
    x[21] = x[20];
    x[22] = x[23];
    x[25] = x[24];
    x[26] = x[27];
    x[29] = x[28];
    x[30] = x[31];
    // stage 4
    btf_16_ssse3!(cospi[56], cospi[8], x[4], x[4], x[7]);
    x[9] = x[8];
    x[10] = x[11];
    x[13] = x[12];
    x[14] = x[15];
    idct32_high16_stage4_sse2_core(
        (&mut x[..31]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 5
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    x[5] = x[4];
    x[6] = x[7];
    idct32_high24_stage5_sse2_core(&mut x, cospi, __rounding, cos_bit);
    // stage 6
    x[3] = x[0];
    x[2] = x[1];
    idct32_high28_stage6_sse2_core(
        (&mut x[..30]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct32_stage7_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct32_stage8_sse2_core(
        (&mut x[..28]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct32_stage9_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct32_low8_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 32 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    idct32_low8_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 32]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_low16_ssse3_core(input: &[__m128i; 16], output: &mut [__m128i; 32]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    // stage 1
    let mut x: [__m128i; 32] = [_mm_setzero_si128(); 32];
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
    btf_16_ssse3!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_ssse3!(-cospi[34], cospi[30], x[30], x[17], x[30]);
    btf_16_ssse3!(cospi[46], cospi[18], x[18], x[18], x[29]);
    btf_16_ssse3!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_ssse3!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_ssse3!(-cospi[42], cospi[22], x[26], x[21], x[26]);
    btf_16_ssse3!(cospi[38], cospi[26], x[22], x[22], x[25]);
    btf_16_ssse3!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    // stage 3
    btf_16_ssse3!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_ssse3!(-cospi[36], cospi[28], x[14], x[9], x[14]);
    btf_16_ssse3!(cospi[44], cospi[20], x[10], x[10], x[13]);
    btf_16_ssse3!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    idct32_high16_stage3_sse2_core(&mut x);
    // stage 4
    btf_16_ssse3!(cospi[56], cospi[8], x[4], x[4], x[7]);
    btf_16_ssse3!(-cospi[40], cospi[24], x[6], x[5], x[6]);
    btf_16_adds_subs_sse2!(x[8], x[9]);
    btf_16_subs_adds_sse2!(x[11], x[10]);
    btf_16_adds_subs_sse2!(x[12], x[13]);
    btf_16_subs_adds_sse2!(x[15], x[14]);
    idct32_high16_stage4_sse2_core(
        (&mut x[..31]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 5
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    btf_16_ssse3!(cospi[48], cospi[16], x[2], x[2], x[3]);
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_subs_adds_sse2!(x[7], x[6]);
    idct32_high24_stage5_sse2_core(&mut x, cospi, __rounding, cos_bit);
    btf_16_adds_subs_sse2!(x[0], x[3]);
    btf_16_adds_subs_sse2!(x[1], x[2]);
    idct32_high28_stage6_sse2_core(
        (&mut x[..30]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct32_stage7_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct32_stage8_sse2_core(
        (&mut x[..28]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct32_stage9_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct32_low16_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 32 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    idct32_low16_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 32]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct32_sse2_core(input: &[__m128i; 32], output: &mut [__m128i; 32]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p62_m02: __m128i = pair_set_epi16(cospi[62], -cospi[2]);
    let cospi_p02_p62: __m128i = pair_set_epi16(cospi[2], cospi[62]);
    let cospi_p30_m34: __m128i = pair_set_epi16(cospi[30], -cospi[34]);
    let cospi_p34_p30: __m128i = pair_set_epi16(cospi[34], cospi[30]);
    let cospi_p46_m18: __m128i = pair_set_epi16(cospi[46], -cospi[18]);
    let cospi_p18_p46: __m128i = pair_set_epi16(cospi[18], cospi[46]);
    let cospi_p14_m50: __m128i = pair_set_epi16(cospi[14], -cospi[50]);
    let cospi_p50_p14: __m128i = pair_set_epi16(cospi[50], cospi[14]);
    let cospi_p54_m10: __m128i = pair_set_epi16(cospi[54], -cospi[10]);
    let cospi_p10_p54: __m128i = pair_set_epi16(cospi[10], cospi[54]);
    let cospi_p22_m42: __m128i = pair_set_epi16(cospi[22], -cospi[42]);
    let cospi_p42_p22: __m128i = pair_set_epi16(cospi[42], cospi[22]);
    let cospi_p38_m26: __m128i = pair_set_epi16(cospi[38], -cospi[26]);
    let cospi_p26_p38: __m128i = pair_set_epi16(cospi[26], cospi[38]);
    let cospi_p06_m58: __m128i = pair_set_epi16(cospi[6], -cospi[58]);
    let cospi_p58_p06: __m128i = pair_set_epi16(cospi[58], cospi[6]);
    let cospi_p60_m04: __m128i = pair_set_epi16(cospi[60], -cospi[4]);
    let cospi_p04_p60: __m128i = pair_set_epi16(cospi[4], cospi[60]);
    let cospi_p28_m36: __m128i = pair_set_epi16(cospi[28], -cospi[36]);
    let cospi_p36_p28: __m128i = pair_set_epi16(cospi[36], cospi[28]);
    let cospi_p44_m20: __m128i = pair_set_epi16(cospi[44], -cospi[20]);
    let cospi_p20_p44: __m128i = pair_set_epi16(cospi[20], cospi[44]);
    let cospi_p12_m52: __m128i = pair_set_epi16(cospi[12], -cospi[52]);
    let cospi_p52_p12: __m128i = pair_set_epi16(cospi[52], cospi[12]);
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    // stage 1
    let mut x: [__m128i; 32] = [_mm_setzero_si128(); 32];
    x[0] = input[0];
    x[1] = input[16];
    x[2] = input[8];
    x[3] = input[24];
    x[4] = input[4];
    x[5] = input[20];
    x[6] = input[12];
    x[7] = input[28];
    x[8] = input[2];
    x[9] = input[18];
    x[10] = input[10];
    x[11] = input[26];
    x[12] = input[6];
    x[13] = input[22];
    x[14] = input[14];
    x[15] = input[30];
    x[16] = input[1];
    x[17] = input[17];
    x[18] = input[9];
    x[19] = input[25];
    x[20] = input[5];
    x[21] = input[21];
    x[22] = input[13];
    x[23] = input[29];
    x[24] = input[3];
    x[25] = input[19];
    x[26] = input[11];
    x[27] = input[27];
    x[28] = input[7];
    x[29] = input[23];
    x[30] = input[15];
    x[31] = input[31];
    // stage 2
    btf_16_sse2!(
        cospi_p62_m02,
        cospi_p02_p62,
        x[16],
        x[31],
        x[16],
        x[31],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p30_m34,
        cospi_p34_p30,
        x[17],
        x[30],
        x[17],
        x[30],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p46_m18,
        cospi_p18_p46,
        x[18],
        x[29],
        x[18],
        x[29],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p14_m50,
        cospi_p50_p14,
        x[19],
        x[28],
        x[19],
        x[28],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p54_m10,
        cospi_p10_p54,
        x[20],
        x[27],
        x[20],
        x[27],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p22_m42,
        cospi_p42_p22,
        x[21],
        x[26],
        x[21],
        x[26],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p38_m26,
        cospi_p26_p38,
        x[22],
        x[25],
        x[22],
        x[25],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p06_m58,
        cospi_p58_p06,
        x[23],
        x[24],
        x[23],
        x[24],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_sse2!(
        cospi_p60_m04,
        cospi_p04_p60,
        x[8],
        x[15],
        x[8],
        x[15],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p28_m36,
        cospi_p36_p28,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p44_m20,
        cospi_p20_p44,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p12_m52,
        cospi_p52_p12,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    idct32_high16_stage3_sse2_core(&mut x);
    // stage 4
    btf_16_sse2!(
        cospi_p56_m08,
        cospi_p08_p56,
        x[4],
        x[7],
        x[4],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p24_m40,
        cospi_p40_p24,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[9]);
    btf_16_subs_adds_sse2!(x[11], x[10]);
    btf_16_adds_subs_sse2!(x[12], x[13]);
    btf_16_subs_adds_sse2!(x[15], x[14]);
    idct32_high16_stage4_sse2_core(
        (&mut x[..31]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 5
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p48_m16,
        cospi_p16_p48,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_adds_subs_sse2!(x[7], x[6]);
    idct32_high24_stage5_sse2_core(&mut x, cospi, __rounding, cos_bit);
    // stage 6
    btf_16_adds_subs_sse2!(x[0], x[3]);
    btf_16_adds_subs_sse2!(x[1], x[2]);
    idct32_high28_stage6_sse2_core(
        (&mut x[..30]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 7~8
    idct32_stage7_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct32_stage8_sse2_core(
        (&mut x[..28]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct32_stage9_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct32_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 32 `__m128i`), `output` (>= 32 `__m128i`).
    let input_v: [__m128i; 32] = core::ptr::read(input as *const [__m128i; 32]);
    idct32_sse2_core(&input_v, &mut *(output as *mut [__m128i; 32]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage4_high32_sse2_core(
    x: &mut [__m128i; 63],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m04_p60: __m128i = pair_set_epi16(-cospi[4], cospi[60]);
    let cospi_p60_p04: __m128i = pair_set_epi16(cospi[60], cospi[4]);
    let cospi_m60_m04: __m128i = pair_set_epi16(-cospi[60], -cospi[4]);
    let cospi_m36_p28: __m128i = pair_set_epi16(-cospi[36], cospi[28]);
    let cospi_p28_p36: __m128i = pair_set_epi16(cospi[28], cospi[36]);
    let cospi_m28_m36: __m128i = pair_set_epi16(-cospi[28], -cospi[36]);
    let cospi_m20_p44: __m128i = pair_set_epi16(-cospi[20], cospi[44]);
    let cospi_p44_p20: __m128i = pair_set_epi16(cospi[44], cospi[20]);
    let cospi_m44_m20: __m128i = pair_set_epi16(-cospi[44], -cospi[20]);
    let cospi_m52_p12: __m128i = pair_set_epi16(-cospi[52], cospi[12]);
    let cospi_p12_p52: __m128i = pair_set_epi16(cospi[12], cospi[52]);
    let cospi_m12_m52: __m128i = pair_set_epi16(-cospi[12], -cospi[52]);
    btf_16_sse2!(
        cospi_m04_p60,
        cospi_p60_p04,
        x[33],
        x[62],
        x[33],
        x[62],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m60_m04,
        cospi_m04_p60,
        x[34],
        x[61],
        x[34],
        x[61],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m36_p28,
        cospi_p28_p36,
        x[37],
        x[58],
        x[37],
        x[58],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m28_m36,
        cospi_m36_p28,
        x[38],
        x[57],
        x[38],
        x[57],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m20_p44,
        cospi_p44_p20,
        x[41],
        x[54],
        x[41],
        x[54],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m44_m20,
        cospi_m20_p44,
        x[42],
        x[53],
        x[42],
        x[53],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m52_p12,
        cospi_p12_p52,
        x[45],
        x[50],
        x[45],
        x[50],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m12_m52,
        cospi_m52_p12,
        x[46],
        x[49],
        x[46],
        x[49],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage5_high48_sse2_core(
    x: &mut [__m128i; 64],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m08_p56: __m128i = pair_set_epi16(-cospi[8], cospi[56]);
    let cospi_p56_p08: __m128i = pair_set_epi16(cospi[56], cospi[8]);
    let cospi_m56_m08: __m128i = pair_set_epi16(-cospi[56], -cospi[8]);
    let cospi_m40_p24: __m128i = pair_set_epi16(-cospi[40], cospi[24]);
    let cospi_p24_p40: __m128i = pair_set_epi16(cospi[24], cospi[40]);
    let cospi_m24_m40: __m128i = pair_set_epi16(-cospi[24], -cospi[40]);
    btf_16_sse2!(
        cospi_m08_p56,
        cospi_p56_p08,
        x[17],
        x[30],
        x[17],
        x[30],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m56_m08,
        cospi_m08_p56,
        x[18],
        x[29],
        x[18],
        x[29],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m40_p24,
        cospi_p24_p40,
        x[21],
        x[26],
        x[21],
        x[26],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m24_m40,
        cospi_m40_p24,
        x[22],
        x[25],
        x[22],
        x[25],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[32], x[35]);
    btf_16_adds_subs_sse2!(x[33], x[34]);
    btf_16_subs_adds_sse2!(x[39], x[36]);
    btf_16_subs_adds_sse2!(x[38], x[37]);
    btf_16_adds_subs_sse2!(x[40], x[43]);
    btf_16_adds_subs_sse2!(x[41], x[42]);
    btf_16_subs_adds_sse2!(x[47], x[44]);
    btf_16_subs_adds_sse2!(x[46], x[45]);
    btf_16_adds_subs_sse2!(x[48], x[51]);
    btf_16_adds_subs_sse2!(x[49], x[50]);
    btf_16_subs_adds_sse2!(x[55], x[52]);
    btf_16_subs_adds_sse2!(x[54], x[53]);
    btf_16_adds_subs_sse2!(x[56], x[59]);
    btf_16_adds_subs_sse2!(x[57], x[58]);
    btf_16_subs_adds_sse2!(x[63], x[60]);
    btf_16_subs_adds_sse2!(x[62], x[61]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage6_high32_sse2_core(
    x: &mut [__m128i; 62],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m08_p56: __m128i = pair_set_epi16(-cospi[8], cospi[56]);
    let cospi_p56_p08: __m128i = pair_set_epi16(cospi[56], cospi[8]);
    let cospi_m56_m08: __m128i = pair_set_epi16(-cospi[56], -cospi[8]);
    let cospi_m40_p24: __m128i = pair_set_epi16(-cospi[40], cospi[24]);
    let cospi_p24_p40: __m128i = pair_set_epi16(cospi[24], cospi[40]);
    let cospi_m24_m40: __m128i = pair_set_epi16(-cospi[24], -cospi[40]);
    btf_16_sse2!(
        cospi_m08_p56,
        cospi_p56_p08,
        x[34],
        x[61],
        x[34],
        x[61],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m08_p56,
        cospi_p56_p08,
        x[35],
        x[60],
        x[35],
        x[60],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m56_m08,
        cospi_m08_p56,
        x[36],
        x[59],
        x[36],
        x[59],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m56_m08,
        cospi_m08_p56,
        x[37],
        x[58],
        x[37],
        x[58],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m40_p24,
        cospi_p24_p40,
        x[42],
        x[53],
        x[42],
        x[53],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m40_p24,
        cospi_p24_p40,
        x[43],
        x[52],
        x[43],
        x[52],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m24_m40,
        cospi_m40_p24,
        x[44],
        x[51],
        x[44],
        x[51],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m24_m40,
        cospi_m40_p24,
        x[45],
        x[50],
        x[45],
        x[50],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage6_high48_sse2_core(
    x: &mut [__m128i; 62],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    btf_16_adds_subs_sse2!(x[16], x[19]);
    btf_16_adds_subs_sse2!(x[17], x[18]);
    btf_16_subs_adds_sse2!(x[23], x[20]);
    btf_16_subs_adds_sse2!(x[22], x[21]);
    btf_16_adds_subs_sse2!(x[24], x[27]);
    btf_16_adds_subs_sse2!(x[25], x[26]);
    btf_16_subs_adds_sse2!(x[31], x[28]);
    btf_16_subs_adds_sse2!(x[30], x[29]);
    idct64_stage6_high32_sse2_core(x, cospi, __rounding, cos_bit);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage7_high48_sse2_core(
    x: &mut [__m128i; 64],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[18],
        x[29],
        x[18],
        x[29],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[19],
        x[28],
        x[19],
        x[28],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[20],
        x[27],
        x[20],
        x[27],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[21],
        x[26],
        x[21],
        x[26],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[32], x[39]);
    btf_16_adds_subs_sse2!(x[33], x[38]);
    btf_16_adds_subs_sse2!(x[34], x[37]);
    btf_16_adds_subs_sse2!(x[35], x[36]);
    btf_16_subs_adds_sse2!(x[47], x[40]);
    btf_16_subs_adds_sse2!(x[46], x[41]);
    btf_16_subs_adds_sse2!(x[45], x[42]);
    btf_16_subs_adds_sse2!(x[44], x[43]);
    btf_16_adds_subs_sse2!(x[48], x[55]);
    btf_16_adds_subs_sse2!(x[49], x[54]);
    btf_16_adds_subs_sse2!(x[50], x[53]);
    btf_16_adds_subs_sse2!(x[51], x[52]);
    btf_16_subs_adds_sse2!(x[63], x[56]);
    btf_16_subs_adds_sse2!(x[62], x[57]);
    btf_16_subs_adds_sse2!(x[61], x[58]);
    btf_16_subs_adds_sse2!(x[60], x[59]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage8_high48_sse2_core(
    x: &mut [__m128i; 60],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    btf_16_adds_subs_sse2!(x[16], x[23]);
    btf_16_adds_subs_sse2!(x[17], x[22]);
    btf_16_adds_subs_sse2!(x[18], x[21]);
    btf_16_adds_subs_sse2!(x[19], x[20]);
    btf_16_subs_adds_sse2!(x[31], x[24]);
    btf_16_subs_adds_sse2!(x[30], x[25]);
    btf_16_subs_adds_sse2!(x[29], x[26]);
    btf_16_subs_adds_sse2!(x[28], x[27]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[36],
        x[59],
        x[36],
        x[59],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[37],
        x[58],
        x[37],
        x[58],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[38],
        x[57],
        x[38],
        x[57],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[39],
        x[56],
        x[39],
        x[56],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[40],
        x[55],
        x[40],
        x[55],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[41],
        x[54],
        x[41],
        x[54],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[42],
        x[53],
        x[42],
        x[53],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[43],
        x[52],
        x[43],
        x[52],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage9_sse2_core(
    x: &mut [__m128i; 64],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    btf_16_adds_subs_sse2!(x[0], x[15]);
    btf_16_adds_subs_sse2!(x[1], x[14]);
    btf_16_adds_subs_sse2!(x[2], x[13]);
    btf_16_adds_subs_sse2!(x[3], x[12]);
    btf_16_adds_subs_sse2!(x[4], x[11]);
    btf_16_adds_subs_sse2!(x[5], x[10]);
    btf_16_adds_subs_sse2!(x[6], x[9]);
    btf_16_adds_subs_sse2!(x[7], x[8]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[20],
        x[27],
        x[20],
        x[27],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[21],
        x[26],
        x[21],
        x[26],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[22],
        x[25],
        x[22],
        x[25],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[23],
        x[24],
        x[23],
        x[24],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[32], x[47]);
    btf_16_adds_subs_sse2!(x[33], x[46]);
    btf_16_adds_subs_sse2!(x[34], x[45]);
    btf_16_adds_subs_sse2!(x[35], x[44]);
    btf_16_adds_subs_sse2!(x[36], x[43]);
    btf_16_adds_subs_sse2!(x[37], x[42]);
    btf_16_adds_subs_sse2!(x[38], x[41]);
    btf_16_adds_subs_sse2!(x[39], x[40]);
    btf_16_subs_adds_sse2!(x[63], x[48]);
    btf_16_subs_adds_sse2!(x[62], x[49]);
    btf_16_subs_adds_sse2!(x[61], x[50]);
    btf_16_subs_adds_sse2!(x[60], x[51]);
    btf_16_subs_adds_sse2!(x[59], x[52]);
    btf_16_subs_adds_sse2!(x[58], x[53]);
    btf_16_subs_adds_sse2!(x[57], x[54]);
    btf_16_subs_adds_sse2!(x[56], x[55]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage10_sse2_core(
    x: &mut [__m128i; 56],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    btf_16_adds_subs_sse2!(x[0], x[31]);
    btf_16_adds_subs_sse2!(x[1], x[30]);
    btf_16_adds_subs_sse2!(x[2], x[29]);
    btf_16_adds_subs_sse2!(x[3], x[28]);
    btf_16_adds_subs_sse2!(x[4], x[27]);
    btf_16_adds_subs_sse2!(x[5], x[26]);
    btf_16_adds_subs_sse2!(x[6], x[25]);
    btf_16_adds_subs_sse2!(x[7], x[24]);
    btf_16_adds_subs_sse2!(x[8], x[23]);
    btf_16_adds_subs_sse2!(x[9], x[22]);
    btf_16_adds_subs_sse2!(x[10], x[21]);
    btf_16_adds_subs_sse2!(x[11], x[20]);
    btf_16_adds_subs_sse2!(x[12], x[19]);
    btf_16_adds_subs_sse2!(x[13], x[18]);
    btf_16_adds_subs_sse2!(x[14], x[17]);
    btf_16_adds_subs_sse2!(x[15], x[16]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[40],
        x[55],
        x[40],
        x[55],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[41],
        x[54],
        x[41],
        x[54],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[42],
        x[53],
        x[42],
        x[53],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[43],
        x[52],
        x[43],
        x[52],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[44],
        x[51],
        x[44],
        x[51],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[45],
        x[50],
        x[45],
        x[50],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[46],
        x[49],
        x[46],
        x[49],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[47],
        x[48],
        x[47],
        x[48],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_stage11_sse2_core(output: &mut [__m128i; 64], x: &[__m128i; 64]) {
    btf_16_adds_subs_out_sse2!(output[0], output[63], x[0], x[63]);
    btf_16_adds_subs_out_sse2!(output[1], output[62], x[1], x[62]);
    btf_16_adds_subs_out_sse2!(output[2], output[61], x[2], x[61]);
    btf_16_adds_subs_out_sse2!(output[3], output[60], x[3], x[60]);
    btf_16_adds_subs_out_sse2!(output[4], output[59], x[4], x[59]);
    btf_16_adds_subs_out_sse2!(output[5], output[58], x[5], x[58]);
    btf_16_adds_subs_out_sse2!(output[6], output[57], x[6], x[57]);
    btf_16_adds_subs_out_sse2!(output[7], output[56], x[7], x[56]);
    btf_16_adds_subs_out_sse2!(output[8], output[55], x[8], x[55]);
    btf_16_adds_subs_out_sse2!(output[9], output[54], x[9], x[54]);
    btf_16_adds_subs_out_sse2!(output[10], output[53], x[10], x[53]);
    btf_16_adds_subs_out_sse2!(output[11], output[52], x[11], x[52]);
    btf_16_adds_subs_out_sse2!(output[12], output[51], x[12], x[51]);
    btf_16_adds_subs_out_sse2!(output[13], output[50], x[13], x[50]);
    btf_16_adds_subs_out_sse2!(output[14], output[49], x[14], x[49]);
    btf_16_adds_subs_out_sse2!(output[15], output[48], x[15], x[48]);
    btf_16_adds_subs_out_sse2!(output[16], output[47], x[16], x[47]);
    btf_16_adds_subs_out_sse2!(output[17], output[46], x[17], x[46]);
    btf_16_adds_subs_out_sse2!(output[18], output[45], x[18], x[45]);
    btf_16_adds_subs_out_sse2!(output[19], output[44], x[19], x[44]);
    btf_16_adds_subs_out_sse2!(output[20], output[43], x[20], x[43]);
    btf_16_adds_subs_out_sse2!(output[21], output[42], x[21], x[42]);
    btf_16_adds_subs_out_sse2!(output[22], output[41], x[22], x[41]);
    btf_16_adds_subs_out_sse2!(output[23], output[40], x[23], x[40]);
    btf_16_adds_subs_out_sse2!(output[24], output[39], x[24], x[39]);
    btf_16_adds_subs_out_sse2!(output[25], output[38], x[25], x[38]);
    btf_16_adds_subs_out_sse2!(output[26], output[37], x[26], x[37]);
    btf_16_adds_subs_out_sse2!(output[27], output[36], x[27], x[36]);
    btf_16_adds_subs_out_sse2!(output[28], output[35], x[28], x[35]);
    btf_16_adds_subs_out_sse2!(output[29], output[34], x[29], x[34]);
    btf_16_adds_subs_out_sse2!(output[30], output[33], x[30], x[33]);
    btf_16_adds_subs_out_sse2!(output[31], output[32], x[31], x[32]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_low1_ssse3_core(input: &[__m128i; 1], output: &mut [__m128i; 64]) {
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    // stage 1
    let mut x: [__m128i; 32] = [_mm_setzero_si128(); 32];
    x[0] = input[0];
    // stage 2
    // stage 3
    // stage 4
    // stage 5
    // stage 6
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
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
#[target_feature(enable = "ssse3")]
unsafe fn idct64_low1_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m128i`), `output` (>= 64 `__m128i`).
    let input_v: [__m128i; 1] = core::ptr::read(input as *const [__m128i; 1]);
    idct64_low1_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 64]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_low8_ssse3_core(input: &[__m128i; 8], output: &mut [__m128i; 64]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_m04_p60: __m128i = pair_set_epi16(-cospi[4], cospi[60]);
    let cospi_p60_p04: __m128i = pair_set_epi16(cospi[60], cospi[4]);
    let cospi_m36_p28: __m128i = pair_set_epi16(-cospi[36], cospi[28]);
    let cospi_m28_m36: __m128i = pair_set_epi16(-cospi[28], -cospi[36]);
    let cospi_m20_p44: __m128i = pair_set_epi16(-cospi[20], cospi[44]);
    let cospi_p44_p20: __m128i = pair_set_epi16(cospi[44], cospi[20]);
    let cospi_m52_p12: __m128i = pair_set_epi16(-cospi[52], cospi[12]);
    let cospi_m12_m52: __m128i = pair_set_epi16(-cospi[12], -cospi[52]);
    let cospi_m08_p56: __m128i = pair_set_epi16(-cospi[8], cospi[56]);
    let cospi_p56_p08: __m128i = pair_set_epi16(cospi[56], cospi[8]);
    let cospi_m40_p24: __m128i = pair_set_epi16(-cospi[40], cospi[24]);
    let cospi_m24_m40: __m128i = pair_set_epi16(-cospi[24], -cospi[40]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    // stage 1
    let mut x: [__m128i; 64] = [_mm_setzero_si128(); 64];
    x[0] = input[0];
    x[8] = input[4];
    x[16] = input[2];
    x[24] = input[6];
    x[32] = input[1];
    x[40] = input[5];
    x[48] = input[3];
    x[56] = input[7];
    // stage 2
    btf_16_ssse3!(cospi[63], cospi[1], x[32], x[32], x[63]);
    btf_16_ssse3!(-cospi[57], cospi[7], x[56], x[39], x[56]);
    btf_16_ssse3!(cospi[59], cospi[5], x[40], x[40], x[55]);
    btf_16_ssse3!(-cospi[61], cospi[3], x[48], x[47], x[48]);
    // stage 3
    btf_16_ssse3!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_ssse3!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    x[33] = x[32];
    x[38] = x[39];
    x[41] = x[40];
    x[46] = x[47];
    x[49] = x[48];
    x[54] = x[55];
    x[57] = x[56];
    x[62] = x[63];
    // stage 4
    btf_16_ssse3!(cospi[60], cospi[4], x[8], x[8], x[15]);
    x[17] = x[16];
    x[22] = x[23];
    x[25] = x[24];
    x[30] = x[31];
    btf_16_sse2!(
        cospi_m04_p60,
        cospi_p60_p04,
        x[33],
        x[62],
        x[33],
        x[62],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m28_m36,
        cospi_m36_p28,
        x[38],
        x[57],
        x[38],
        x[57],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m20_p44,
        cospi_p44_p20,
        x[41],
        x[54],
        x[41],
        x[54],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m12_m52,
        cospi_m52_p12,
        x[46],
        x[49],
        x[46],
        x[49],
        __rounding,
        cos_bit
    );
    // stage 5
    x[9] = x[8];
    x[14] = x[15];
    btf_16_sse2!(
        cospi_m08_p56,
        cospi_p56_p08,
        x[17],
        x[30],
        x[17],
        x[30],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m24_m40,
        cospi_m40_p24,
        x[22],
        x[25],
        x[22],
        x[25],
        __rounding,
        cos_bit
    );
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
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    x[19] = x[16];
    x[18] = x[17];
    x[20] = x[23];
    x[21] = x[22];
    x[27] = x[24];
    x[26] = x[25];
    x[28] = x[31];
    x[29] = x[30];
    idct64_stage6_high32_sse2_core(
        (&mut x[..62]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 7
    x[3] = x[0];
    x[2] = x[1];
    x[11] = x[8];
    x[10] = x[9];
    x[12] = x[15];
    x[13] = x[14];
    idct64_stage7_high48_sse2_core(&mut x, cospi, __rounding, cos_bit);
    // stage 8
    x[7] = x[0];
    x[6] = x[1];
    x[5] = x[2];
    x[4] = x[3];
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    idct64_stage8_high48_sse2_core(
        (&mut x[..60]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct64_stage9_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct64_stage10_sse2_core(
        (&mut x[..56]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct64_stage11_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct64_low8_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 64 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    idct64_low8_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 64]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_low16_ssse3_core(input: &[__m128i; 16], output: &mut [__m128i; 64]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    // stage 1
    let mut x: [__m128i; 64] = [_mm_setzero_si128(); 64];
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
    btf_16_ssse3!(cospi[63], cospi[1], x[32], x[32], x[63]);
    btf_16_ssse3!(-cospi[49], cospi[15], x[60], x[35], x[60]);
    btf_16_ssse3!(cospi[55], cospi[9], x[36], x[36], x[59]);
    btf_16_ssse3!(-cospi[57], cospi[7], x[56], x[39], x[56]);
    btf_16_ssse3!(cospi[59], cospi[5], x[40], x[40], x[55]);
    btf_16_ssse3!(-cospi[53], cospi[11], x[52], x[43], x[52]);
    btf_16_ssse3!(cospi[51], cospi[13], x[44], x[44], x[51]);
    btf_16_ssse3!(-cospi[61], cospi[3], x[48], x[47], x[48]);
    // stage 3
    btf_16_ssse3!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_ssse3!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_ssse3!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_ssse3!(-cospi[58], cospi[6], x[24], x[23], x[24]);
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
    btf_16_ssse3!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_ssse3!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    x[17] = x[16];
    x[18] = x[19];
    x[21] = x[20];
    x[22] = x[23];
    x[25] = x[24];
    x[26] = x[27];
    x[29] = x[28];
    x[30] = x[31];
    idct64_stage4_high32_sse2_core(
        (&mut x[..63]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 5
    btf_16_ssse3!(cospi[56], cospi[8], x[4], x[4], x[7]);
    x[9] = x[8];
    x[10] = x[11];
    x[13] = x[12];
    x[14] = x[15];
    idct64_stage5_high48_sse2_core(&mut x, cospi, __rounding, cos_bit);
    // stage 6
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    x[5] = x[4];
    x[6] = x[7];
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    idct64_stage6_high48_sse2_core(
        (&mut x[..62]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 7
    x[3] = x[0];
    x[2] = x[1];
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[11]);
    btf_16_adds_subs_sse2!(x[9], x[10]);
    btf_16_subs_adds_sse2!(x[15], x[12]);
    btf_16_subs_adds_sse2!(x[14], x[13]);
    idct64_stage7_high48_sse2_core(&mut x, cospi, __rounding, cos_bit);
    // stage 8
    btf_16_adds_subs_sse2!(x[0], x[7]);
    btf_16_adds_subs_sse2!(x[1], x[6]);
    btf_16_adds_subs_sse2!(x[2], x[5]);
    btf_16_adds_subs_sse2!(x[3], x[4]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    idct64_stage8_high48_sse2_core(
        (&mut x[..60]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct64_stage9_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct64_stage10_sse2_core(
        (&mut x[..56]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct64_stage11_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct64_low16_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 64 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    idct64_low16_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 64]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn idct64_low32_ssse3_core(input: &[__m128i; 32], output: &mut [__m128i; 64]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_m16_p48: __m128i = pair_set_epi16(-cospi[16], cospi[48]);
    let cospi_p48_p16: __m128i = pair_set_epi16(cospi[48], cospi[16]);
    let cospi_m48_m16: __m128i = pair_set_epi16(-cospi[48], -cospi[16]);
    let cospi_m32_p32: __m128i = pair_set_epi16(-cospi[32], cospi[32]);
    // stage 1
    let mut x: [__m128i; 64] = [_mm_setzero_si128(); 64];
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
    btf_16_ssse3!(cospi[63], cospi[1], x[32], x[32], x[63]);
    btf_16_ssse3!(-cospi[33], cospi[31], x[62], x[33], x[62]);
    btf_16_ssse3!(cospi[47], cospi[17], x[34], x[34], x[61]);
    btf_16_ssse3!(-cospi[49], cospi[15], x[60], x[35], x[60]);
    btf_16_ssse3!(cospi[55], cospi[9], x[36], x[36], x[59]);
    btf_16_ssse3!(-cospi[41], cospi[23], x[58], x[37], x[58]);
    btf_16_ssse3!(cospi[39], cospi[25], x[38], x[38], x[57]);
    btf_16_ssse3!(-cospi[57], cospi[7], x[56], x[39], x[56]);
    btf_16_ssse3!(cospi[59], cospi[5], x[40], x[40], x[55]);
    btf_16_ssse3!(-cospi[37], cospi[27], x[54], x[41], x[54]);
    btf_16_ssse3!(cospi[43], cospi[21], x[42], x[42], x[53]);
    btf_16_ssse3!(-cospi[53], cospi[11], x[52], x[43], x[52]);
    btf_16_ssse3!(cospi[51], cospi[13], x[44], x[44], x[51]);
    btf_16_ssse3!(-cospi[45], cospi[19], x[50], x[45], x[50]);
    btf_16_ssse3!(cospi[35], cospi[29], x[46], x[46], x[49]);
    btf_16_ssse3!(-cospi[61], cospi[3], x[48], x[47], x[48]);
    // stage 3
    btf_16_ssse3!(cospi[62], cospi[2], x[16], x[16], x[31]);
    btf_16_ssse3!(-cospi[34], cospi[30], x[30], x[17], x[30]);
    btf_16_ssse3!(cospi[46], cospi[18], x[18], x[18], x[29]);
    btf_16_ssse3!(-cospi[50], cospi[14], x[28], x[19], x[28]);
    btf_16_ssse3!(cospi[54], cospi[10], x[20], x[20], x[27]);
    btf_16_ssse3!(-cospi[42], cospi[22], x[26], x[21], x[26]);
    btf_16_ssse3!(cospi[38], cospi[26], x[22], x[22], x[25]);
    btf_16_ssse3!(-cospi[58], cospi[6], x[24], x[23], x[24]);
    btf_16_adds_subs_sse2!(x[32], x[33]);
    btf_16_subs_adds_sse2!(x[35], x[34]);
    btf_16_adds_subs_sse2!(x[36], x[37]);
    btf_16_subs_adds_sse2!(x[39], x[38]);
    btf_16_adds_subs_sse2!(x[40], x[41]);
    btf_16_subs_adds_sse2!(x[43], x[42]);
    btf_16_adds_subs_sse2!(x[44], x[45]);
    btf_16_subs_adds_sse2!(x[47], x[46]);
    btf_16_adds_subs_sse2!(x[48], x[49]);
    btf_16_subs_adds_sse2!(x[51], x[50]);
    btf_16_adds_subs_sse2!(x[52], x[53]);
    btf_16_subs_adds_sse2!(x[55], x[54]);
    btf_16_adds_subs_sse2!(x[56], x[57]);
    btf_16_subs_adds_sse2!(x[59], x[58]);
    btf_16_adds_subs_sse2!(x[60], x[61]);
    btf_16_subs_adds_sse2!(x[63], x[62]);
    // stage 4
    btf_16_ssse3!(cospi[60], cospi[4], x[8], x[8], x[15]);
    btf_16_ssse3!(-cospi[36], cospi[28], x[14], x[9], x[14]);
    btf_16_ssse3!(cospi[44], cospi[20], x[10], x[10], x[13]);
    btf_16_ssse3!(-cospi[52], cospi[12], x[12], x[11], x[12]);
    btf_16_adds_subs_sse2!(x[16], x[17]);
    btf_16_subs_adds_sse2!(x[19], x[18]);
    btf_16_adds_subs_sse2!(x[20], x[21]);
    btf_16_subs_adds_sse2!(x[23], x[22]);
    btf_16_adds_subs_sse2!(x[24], x[25]);
    btf_16_subs_adds_sse2!(x[27], x[26]);
    btf_16_adds_subs_sse2!(x[28], x[29]);
    btf_16_subs_adds_sse2!(x[31], x[30]);
    idct64_stage4_high32_sse2_core(
        (&mut x[..63]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 5
    btf_16_ssse3!(cospi[56], cospi[8], x[4], x[4], x[7]);
    btf_16_ssse3!(-cospi[40], cospi[24], x[6], x[5], x[6]);
    btf_16_adds_subs_sse2!(x[8], x[9]);
    btf_16_subs_adds_sse2!(x[11], x[10]);
    btf_16_adds_subs_sse2!(x[12], x[13]);
    btf_16_subs_adds_sse2!(x[15], x[14]);
    idct64_stage5_high48_sse2_core(&mut x, cospi, __rounding, cos_bit);
    // stage 6
    btf_16_ssse3!(cospi[32], cospi[32], x[0], x[0], x[1]);
    btf_16_ssse3!(cospi[48], cospi[16], x[2], x[2], x[3]);
    btf_16_adds_subs_sse2!(x[4], x[5]);
    btf_16_subs_adds_sse2!(x[7], x[6]);
    btf_16_sse2!(
        cospi_m16_p48,
        cospi_p48_p16,
        x[9],
        x[14],
        x[9],
        x[14],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_m16,
        cospi_m16_p48,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    idct64_stage6_high48_sse2_core(
        (&mut x[..62]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 7
    btf_16_adds_subs_sse2!(x[0], x[3]);
    btf_16_adds_subs_sse2!(x[1], x[2]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[5],
        x[6],
        x[5],
        x[6],
        __rounding,
        cos_bit
    );
    btf_16_adds_subs_sse2!(x[8], x[11]);
    btf_16_adds_subs_sse2!(x[9], x[10]);
    btf_16_subs_adds_sse2!(x[15], x[12]);
    btf_16_subs_adds_sse2!(x[14], x[13]);
    idct64_stage7_high48_sse2_core(&mut x, cospi, __rounding, cos_bit);
    // stage 8
    btf_16_adds_subs_sse2!(x[0], x[7]);
    btf_16_adds_subs_sse2!(x[1], x[6]);
    btf_16_adds_subs_sse2!(x[2], x[5]);
    btf_16_adds_subs_sse2!(x[3], x[4]);
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[10],
        x[13],
        x[10],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m32_p32,
        cospi_p32_p32,
        x[11],
        x[12],
        x[11],
        x[12],
        __rounding,
        cos_bit
    );
    idct64_stage8_high48_sse2_core(
        (&mut x[..60]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    // stage 9~11
    idct64_stage9_sse2_core(&mut x, cospi, __rounding, cos_bit);
    idct64_stage10_sse2_core(
        (&mut x[..56]).try_into().unwrap(),
        cospi,
        __rounding,
        cos_bit,
    );
    idct64_stage11_sse2_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn idct64_low32_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 32 `__m128i`), `output` (>= 64 `__m128i`).
    let input_v: [__m128i; 32] = core::ptr::read(input as *const [__m128i; 32]);
    idct64_low32_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 64]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst4_sse2_core(input: &[__m128i; 4], output: &mut [__m128i; 4]) {
    let sinpi: &[i32; 5] = sinpi_slice(INV_COS_BIT);
    let sinpi_p01_p04: __m128i = pair_set_epi16(sinpi[1], sinpi[4]);
    let sinpi_p02_m01: __m128i = pair_set_epi16(sinpi[2], -sinpi[1]);
    let sinpi_p03_p02: __m128i = pair_set_epi16(sinpi[3], sinpi[2]);
    let sinpi_p03_m04: __m128i = pair_set_epi16(sinpi[3], -sinpi[4]);
    let sinpi_p03_m03: __m128i = pair_set_epi16(sinpi[3], -sinpi[3]);
    let sinpi_0_p03: __m128i = pair_set_epi16(0, sinpi[3]);
    let sinpi_p04_p02: __m128i = pair_set_epi16(sinpi[4], sinpi[2]);
    let sinpi_m03_m01: __m128i = pair_set_epi16(-sinpi[3], -sinpi[1]);
    let mut x0: [__m128i; 4] = [_mm_setzero_si128(); 4];
    x0[0] = input[0];
    x0[1] = input[1];
    x0[2] = input[2];
    x0[3] = input[3];
    let mut u: [__m128i; 4] = [_mm_setzero_si128(); 4];
    u[0] = _mm_unpacklo_epi16(x0[0], x0[2]);
    u[1] = _mm_unpackhi_epi16(x0[0], x0[2]);
    u[2] = _mm_unpacklo_epi16(x0[1], x0[3]);
    u[3] = _mm_unpackhi_epi16(x0[1], x0[3]);
    let mut x1: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x1[0] = _mm_madd_epi16(u[0], sinpi_p01_p04); // x0*sin1 + x2*sin4
    x1[1] = _mm_madd_epi16(u[1], sinpi_p01_p04);
    x1[2] = _mm_madd_epi16(u[0], sinpi_p02_m01); // x0*sin2 - x2*sin1
    x1[3] = _mm_madd_epi16(u[1], sinpi_p02_m01);
    x1[4] = _mm_madd_epi16(u[2], sinpi_p03_p02); // x1*sin3 + x3*sin2
    x1[5] = _mm_madd_epi16(u[3], sinpi_p03_p02);
    x1[6] = _mm_madd_epi16(u[2], sinpi_p03_m04); // x1*sin3 - x3*sin4
    x1[7] = _mm_madd_epi16(u[3], sinpi_p03_m04);
    x1[8] = _mm_madd_epi16(u[0], sinpi_p03_m03); // x0*sin3 - x2*sin3
    x1[9] = _mm_madd_epi16(u[1], sinpi_p03_m03);
    x1[10] = _mm_madd_epi16(u[2], sinpi_0_p03); // x2*sin3
    x1[11] = _mm_madd_epi16(u[3], sinpi_0_p03);
    x1[12] = _mm_madd_epi16(u[0], sinpi_p04_p02); // x0*sin4 + x2*sin2
    x1[13] = _mm_madd_epi16(u[1], sinpi_p04_p02);
    x1[14] = _mm_madd_epi16(u[2], sinpi_m03_m01); // -x1*sin3 - x3*sin1
    x1[15] = _mm_madd_epi16(u[3], sinpi_m03_m01);
    let mut x2: [__m128i; 8] = [_mm_setzero_si128(); 8];
    x2[0] = _mm_add_epi32(x1[0], x1[4]); // x0*sin1 +x2*sin4 +x1*sin3 +x3*sin2
    x2[1] = _mm_add_epi32(x1[1], x1[5]);
    x2[2] = _mm_add_epi32(x1[2], x1[6]); // x0*sin2 -x2*sin1 +x1*sin3 -x3*sin4
    x2[3] = _mm_add_epi32(x1[3], x1[7]);
    x2[4] = _mm_add_epi32(x1[8], x1[10]); // x0*sin3 -x2*sin3 +x3*sin3
    x2[5] = _mm_add_epi32(x1[9], x1[11]);
    x2[6] = _mm_add_epi32(x1[12], x1[14]); // x0*sin1 +x2*sin4 +x0*sin2 -x2*sin1
    x2[7] = _mm_add_epi32(x1[13], x1[15]);
    let rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    for i in 0..4 {
        let mut out0: __m128i = _mm_add_epi32(x2[(2 * i) as usize], rounding);
        let mut out1: __m128i = _mm_add_epi32(x2[(2 * i + 1) as usize], rounding);
        out0 = _mm_srai_epi32::<{ INV_COS_BIT }>(out0);
        out1 = _mm_srai_epi32::<{ INV_COS_BIT }>(out1);
        output[i as usize] = _mm_packs_epi32(out0, out1);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iadst4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 4 `__m128i`), `output` (>= 4 `__m128i`).
    let input_v: [__m128i; 4] = core::ptr::read(input as *const [__m128i; 4]);
    iadst4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 4]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst4_w4_sse2_core(input: &[__m128i; 4], output: &mut [__m128i; 4]) {
    let sinpi: &[i32; 5] = sinpi_slice(INV_COS_BIT);
    let sinpi_p01_p04: __m128i = pair_set_epi16(sinpi[1], sinpi[4]);
    let sinpi_p02_m01: __m128i = pair_set_epi16(sinpi[2], -sinpi[1]);
    let sinpi_p03_p02: __m128i = pair_set_epi16(sinpi[3], sinpi[2]);
    let sinpi_p03_m04: __m128i = pair_set_epi16(sinpi[3], -sinpi[4]);
    let sinpi_p03_m03: __m128i = pair_set_epi16(sinpi[3], -sinpi[3]);
    let sinpi_0_p03: __m128i = pair_set_epi16(0, sinpi[3]);
    let sinpi_p04_p02: __m128i = pair_set_epi16(sinpi[4], sinpi[2]);
    let sinpi_m03_m01: __m128i = pair_set_epi16(-sinpi[3], -sinpi[1]);
    let mut x0: [__m128i; 4] = [_mm_setzero_si128(); 4];
    x0[0] = input[0];
    x0[1] = input[1];
    x0[2] = input[2];
    x0[3] = input[3];
    let mut u: [__m128i; 2] = [_mm_setzero_si128(); 2];
    u[0] = _mm_unpacklo_epi16(x0[0], x0[2]);
    u[1] = _mm_unpacklo_epi16(x0[1], x0[3]);
    let mut x1: [__m128i; 8] = [_mm_setzero_si128(); 8];
    x1[0] = _mm_madd_epi16(u[0], sinpi_p01_p04); // x0*sin1 + x2*sin4
    x1[1] = _mm_madd_epi16(u[0], sinpi_p02_m01); // x0*sin2 - x2*sin1
    x1[2] = _mm_madd_epi16(u[1], sinpi_p03_p02); // x1*sin3 + x3*sin2
    x1[3] = _mm_madd_epi16(u[1], sinpi_p03_m04); // x1*sin3 - x3*sin4
    x1[4] = _mm_madd_epi16(u[0], sinpi_p03_m03); // x0*sin3 - x2*sin3
    x1[5] = _mm_madd_epi16(u[1], sinpi_0_p03); // x2*sin3
    x1[6] = _mm_madd_epi16(u[0], sinpi_p04_p02); // x0*sin4 + x2*sin2
    x1[7] = _mm_madd_epi16(u[1], sinpi_m03_m01); // -x1*sin3 - x3*sin1
    let mut x2: [__m128i; 4] = [_mm_setzero_si128(); 4];
    x2[0] = _mm_add_epi32(x1[0], x1[2]); // x0*sin1 + x2*sin4 + x1*sin3 + x3*sin2
    x2[1] = _mm_add_epi32(x1[1], x1[3]); // x0*sin2 - x2*sin1 + x1*sin3 - x3*sin4
    x2[2] = _mm_add_epi32(x1[4], x1[5]); // x0*sin3 - x2*sin3 + x3*sin3
    x2[3] = _mm_add_epi32(x1[6], x1[7]); // x0*sin4 + x2*sin2 - x1*sin3 - x3*sin1
    let rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    for i in 0..4 {
        let mut out0: __m128i = _mm_add_epi32(x2[i as usize], rounding);
        out0 = _mm_srai_epi32::<{ INV_COS_BIT }>(out0);
        output[i as usize] = _mm_packs_epi32(out0, out0);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iadst4_w4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 4 `__m128i`), `output` (>= 4 `__m128i`).
    let input_v: [__m128i; 4] = core::ptr::read(input as *const [__m128i; 4]);
    iadst4_w4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 4]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_iadst8_low1_ssse3_core(input: &[__m128i; 1], output: &mut [__m128i; 8]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __zero: __m128i = _mm_setzero_si128();
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    // stage 1
    let mut x: [__m128i; 8] = [_mm_setzero_si128(); 8];
    x[1] = input[0];
    // stage 2
    btf_16_ssse3!(cospi[60], -cospi[4], x[1], x[0], x[1]);
    // stage 3
    x[4] = x[0];
    x[5] = x[1];
    // stage 4
    btf_16_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    // stage 5
    x[2] = x[0];
    x[3] = x[1];
    x[6] = x[4];
    x[7] = x[5];
    // stage 6
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    // stage 7
    output[0] = x[0];
    output[1] = _mm_subs_epi16(__zero, x[4]);
    output[2] = x[6];
    output[3] = _mm_subs_epi16(__zero, x[2]);
    output[4] = x[3];
    output[5] = _mm_subs_epi16(__zero, x[7]);
    output[6] = x[5];
    output[7] = _mm_subs_epi16(__zero, x[1]);
}

#[target_feature(enable = "ssse3")]
pub unsafe fn av1_iadst8_low1_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m128i`), `output` (>= 8 `__m128i`).
    let input_v: [__m128i; 1] = core::ptr::read(input as *const [__m128i; 1]);
    av1_iadst8_low1_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 8]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_iadst8_sse2_core(input: &[__m128i; 8], output: &mut [__m128i; 8]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __zero: __m128i = _mm_setzero_si128();
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p04_p60: __m128i = pair_set_epi16(cospi[4], cospi[60]);
    let cospi_p60_m04: __m128i = pair_set_epi16(cospi[60], -cospi[4]);
    let cospi_p20_p44: __m128i = pair_set_epi16(cospi[20], cospi[44]);
    let cospi_p44_m20: __m128i = pair_set_epi16(cospi[44], -cospi[20]);
    let cospi_p36_p28: __m128i = pair_set_epi16(cospi[36], cospi[28]);
    let cospi_p28_m36: __m128i = pair_set_epi16(cospi[28], -cospi[36]);
    let cospi_p52_p12: __m128i = pair_set_epi16(cospi[52], cospi[12]);
    let cospi_p12_m52: __m128i = pair_set_epi16(cospi[12], -cospi[52]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_m48_p16: __m128i = pair_set_epi16(-cospi[48], cospi[16]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    // stage 1
    let mut x: [__m128i; 8] = [_mm_setzero_si128(); 8];
    x[0] = input[7];
    x[1] = input[0];
    x[2] = input[5];
    x[3] = input[2];
    x[4] = input[3];
    x[5] = input[4];
    x[6] = input[1];
    x[7] = input[6];
    // stage 2
    btf_16_sse2!(
        cospi_p04_p60,
        cospi_p60_m04,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p20_p44,
        cospi_p44_m20,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p36_p28,
        cospi_p28_m36,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p52_p12,
        cospi_p12_m52,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_adds_subs_sse2!(x[0], x[4]);
    btf_16_adds_subs_sse2!(x[1], x[5]);
    btf_16_adds_subs_sse2!(x[2], x[6]);
    btf_16_adds_subs_sse2!(x[3], x[7]);
    // stage 4
    btf_16_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_p16,
        cospi_p16_p48,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    // stage 5
    btf_16_adds_subs_sse2!(x[0], x[2]);
    btf_16_adds_subs_sse2!(x[1], x[3]);
    btf_16_adds_subs_sse2!(x[4], x[6]);
    btf_16_adds_subs_sse2!(x[5], x[7]);
    // stage 6
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    // stage 7
    output[0] = x[0];
    output[1] = _mm_subs_epi16(__zero, x[4]);
    output[2] = x[6];
    output[3] = _mm_subs_epi16(__zero, x[2]);
    output[4] = x[3];
    output[5] = _mm_subs_epi16(__zero, x[7]);
    output[6] = x[5];
    output[7] = _mm_subs_epi16(__zero, x[1]);
}

#[target_feature(enable = "ssse3")]
pub unsafe fn av1_iadst8_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 8 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    av1_iadst8_sse2_core(&input_v, &mut *(output as *mut [__m128i; 8]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst8_w4_sse2_core(input: &[__m128i; 8], output: &mut [__m128i; 8]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __zero: __m128i = _mm_setzero_si128();
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p04_p60: __m128i = pair_set_epi16(cospi[4], cospi[60]);
    let cospi_p60_m04: __m128i = pair_set_epi16(cospi[60], -cospi[4]);
    let cospi_p20_p44: __m128i = pair_set_epi16(cospi[20], cospi[44]);
    let cospi_p44_m20: __m128i = pair_set_epi16(cospi[44], -cospi[20]);
    let cospi_p36_p28: __m128i = pair_set_epi16(cospi[36], cospi[28]);
    let cospi_p28_m36: __m128i = pair_set_epi16(cospi[28], -cospi[36]);
    let cospi_p52_p12: __m128i = pair_set_epi16(cospi[52], cospi[12]);
    let cospi_p12_m52: __m128i = pair_set_epi16(cospi[12], -cospi[52]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_m48_p16: __m128i = pair_set_epi16(-cospi[48], cospi[16]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    // stage 1
    let mut x: [__m128i; 8] = [_mm_setzero_si128(); 8];
    x[0] = input[7];
    x[1] = input[0];
    x[2] = input[5];
    x[3] = input[2];
    x[4] = input[3];
    x[5] = input[4];
    x[6] = input[1];
    x[7] = input[6];
    // stage 2
    btf_16_4p_sse2!(
        cospi_p04_p60,
        cospi_p60_m04,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p20_p44,
        cospi_p44_m20,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p36_p28,
        cospi_p28_m36,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p52_p12,
        cospi_p12_m52,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    // stage 3
    btf_16_adds_subs_sse2!(x[0], x[4]);
    btf_16_adds_subs_sse2!(x[1], x[5]);
    btf_16_adds_subs_sse2!(x[2], x[6]);
    btf_16_adds_subs_sse2!(x[3], x[7]);
    // stage 4
    btf_16_4p_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_m48_p16,
        cospi_p16_p48,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    // stage 5
    btf_16_adds_subs_sse2!(x[0], x[2]);
    btf_16_adds_subs_sse2!(x[1], x[3]);
    btf_16_adds_subs_sse2!(x[4], x[6]);
    btf_16_adds_subs_sse2!(x[5], x[7]);
    // stage 6
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    // stage 7
    output[0] = x[0];
    output[1] = _mm_subs_epi16(__zero, x[4]);
    output[2] = x[6];
    output[3] = _mm_subs_epi16(__zero, x[2]);
    output[4] = x[3];
    output[5] = _mm_subs_epi16(__zero, x[7]);
    output[6] = x[5];
    output[7] = _mm_subs_epi16(__zero, x[1]);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iadst8_w4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 8 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    iadst8_w4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 8]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_stage3_ssse3_core(x: &mut [__m128i; 16]) {
    btf_16_adds_subs_sse2!(x[0], x[8]);
    btf_16_adds_subs_sse2!(x[1], x[9]);
    btf_16_adds_subs_sse2!(x[2], x[10]);
    btf_16_adds_subs_sse2!(x[3], x[11]);
    btf_16_adds_subs_sse2!(x[4], x[12]);
    btf_16_adds_subs_sse2!(x[5], x[13]);
    btf_16_adds_subs_sse2!(x[6], x[14]);
    btf_16_adds_subs_sse2!(x[7], x[15]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_stage4_ssse3_core(
    x: &mut [__m128i; 16],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let cospi_m56_p08: __m128i = pair_set_epi16(-cospi[56], cospi[8]);
    let cospi_m24_p40: __m128i = pair_set_epi16(-cospi[24], cospi[40]);
    btf_16_sse2!(
        cospi_p08_p56,
        cospi_p56_m08,
        x[8],
        x[9],
        x[8],
        x[9],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p40_p24,
        cospi_p24_m40,
        x[10],
        x[11],
        x[10],
        x[11],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m56_p08,
        cospi_p08_p56,
        x[12],
        x[13],
        x[12],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m24_p40,
        cospi_p40_p24,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_stage5_ssse3_core(x: &mut [__m128i; 16]) {
    btf_16_adds_subs_sse2!(x[0], x[4]);
    btf_16_adds_subs_sse2!(x[1], x[5]);
    btf_16_adds_subs_sse2!(x[2], x[6]);
    btf_16_adds_subs_sse2!(x[3], x[7]);
    btf_16_adds_subs_sse2!(x[8], x[12]);
    btf_16_adds_subs_sse2!(x[9], x[13]);
    btf_16_adds_subs_sse2!(x[10], x[14]);
    btf_16_adds_subs_sse2!(x[11], x[15]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_stage6_ssse3_core(
    x: &mut [__m128i; 16],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_m48_p16: __m128i = pair_set_epi16(-cospi[48], cospi[16]);
    btf_16_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_p16,
        cospi_p16_p48,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[12],
        x[13],
        x[12],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_m48_p16,
        cospi_p16_p48,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_stage7_ssse3_core(x: &mut [__m128i; 16]) {
    btf_16_adds_subs_sse2!(x[0], x[2]);
    btf_16_adds_subs_sse2!(x[1], x[3]);
    btf_16_adds_subs_sse2!(x[4], x[6]);
    btf_16_adds_subs_sse2!(x[5], x[7]);
    btf_16_adds_subs_sse2!(x[8], x[10]);
    btf_16_adds_subs_sse2!(x[9], x[11]);
    btf_16_adds_subs_sse2!(x[12], x[14]);
    btf_16_adds_subs_sse2!(x[13], x[15]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_stage8_ssse3_core(
    x: &mut [__m128i; 16],
    cospi: &[i32; 64],
    __rounding: __m128i,
    cos_bit: i8,
) {
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[10],
        x[11],
        x[10],
        x[11],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_stage9_ssse3_core(output: &mut [__m128i; 16], x: &[__m128i; 16]) {
    let __zero: __m128i = _mm_setzero_si128();
    output[0] = x[0];
    output[1] = _mm_subs_epi16(__zero, x[8]);
    output[2] = x[12];
    output[3] = _mm_subs_epi16(__zero, x[4]);
    output[4] = x[6];
    output[5] = _mm_subs_epi16(__zero, x[14]);
    output[6] = x[10];
    output[7] = _mm_subs_epi16(__zero, x[2]);
    output[8] = x[3];
    output[9] = _mm_subs_epi16(__zero, x[11]);
    output[10] = x[15];
    output[11] = _mm_subs_epi16(__zero, x[7]);
    output[12] = x[5];
    output[13] = _mm_subs_epi16(__zero, x[13]);
    output[14] = x[9];
    output[15] = _mm_subs_epi16(__zero, x[1]);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_low1_ssse3_core(input: &[__m128i; 1], output: &mut [__m128i; 16]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    // stage 1
    let mut x: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x[1] = input[0];
    // stage 2
    btf_16_ssse3!(cospi[62], -cospi[2], x[1], x[0], x[1]);
    // stage 3
    x[8] = x[0];
    x[9] = x[1];
    // stage 4
    btf_16_sse2!(
        cospi_p08_p56,
        cospi_p56_m08,
        x[8],
        x[9],
        x[8],
        x[9],
        __rounding,
        cos_bit
    );
    // stage 5
    x[4] = x[0];
    x[5] = x[1];
    x[12] = x[8];
    x[13] = x[9];
    // stage 6
    btf_16_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[12],
        x[13],
        x[12],
        x[13],
        __rounding,
        cos_bit
    );
    // stage 7
    x[2] = x[0];
    x[3] = x[1];
    x[6] = x[4];
    x[7] = x[5];
    x[10] = x[8];
    x[11] = x[9];
    x[14] = x[12];
    x[15] = x[13];
    iadst16_stage8_ssse3_core(&mut x, cospi, __rounding, cos_bit);
    iadst16_stage9_ssse3_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iadst16_low1_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 1 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 1] = core::ptr::read(input as *const [__m128i; 1]);
    iadst16_low1_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_low8_ssse3_core(input: &[__m128i; 8], output: &mut [__m128i; 16]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    // stage 1
    let mut x: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x[1] = input[0];
    x[3] = input[2];
    x[5] = input[4];
    x[7] = input[6];
    x[8] = input[7];
    x[10] = input[5];
    x[12] = input[3];
    x[14] = input[1];
    // stage 2
    btf_16_ssse3!(cospi[62], -cospi[2], x[1], x[0], x[1]);
    btf_16_ssse3!(cospi[54], -cospi[10], x[3], x[2], x[3]);
    btf_16_ssse3!(cospi[46], -cospi[18], x[5], x[4], x[5]);
    btf_16_ssse3!(cospi[38], -cospi[26], x[7], x[6], x[7]);
    btf_16_ssse3!(cospi[34], cospi[30], x[8], x[8], x[9]);
    btf_16_ssse3!(cospi[42], cospi[22], x[10], x[10], x[11]);
    btf_16_ssse3!(cospi[50], cospi[14], x[12], x[12], x[13]);
    btf_16_ssse3!(cospi[58], cospi[6], x[14], x[14], x[15]);
    // stage 3
    iadst16_stage3_ssse3_core(&mut x);
    iadst16_stage4_ssse3_core(&mut x, cospi, __rounding, cos_bit);
    iadst16_stage5_ssse3_core(&mut x);
    iadst16_stage6_ssse3_core(&mut x, cospi, __rounding, cos_bit);
    iadst16_stage7_ssse3_core(&mut x);
    iadst16_stage8_ssse3_core(&mut x, cospi, __rounding, cos_bit);
    iadst16_stage9_ssse3_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iadst16_low8_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    iadst16_low8_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_sse2_core(input: &[__m128i; 16], output: &mut [__m128i; 16]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p02_p62: __m128i = pair_set_epi16(cospi[2], cospi[62]);
    let cospi_p62_m02: __m128i = pair_set_epi16(cospi[62], -cospi[2]);
    let cospi_p10_p54: __m128i = pair_set_epi16(cospi[10], cospi[54]);
    let cospi_p54_m10: __m128i = pair_set_epi16(cospi[54], -cospi[10]);
    let cospi_p18_p46: __m128i = pair_set_epi16(cospi[18], cospi[46]);
    let cospi_p46_m18: __m128i = pair_set_epi16(cospi[46], -cospi[18]);
    let cospi_p26_p38: __m128i = pair_set_epi16(cospi[26], cospi[38]);
    let cospi_p38_m26: __m128i = pair_set_epi16(cospi[38], -cospi[26]);
    let cospi_p34_p30: __m128i = pair_set_epi16(cospi[34], cospi[30]);
    let cospi_p30_m34: __m128i = pair_set_epi16(cospi[30], -cospi[34]);
    let cospi_p42_p22: __m128i = pair_set_epi16(cospi[42], cospi[22]);
    let cospi_p22_m42: __m128i = pair_set_epi16(cospi[22], -cospi[42]);
    let cospi_p50_p14: __m128i = pair_set_epi16(cospi[50], cospi[14]);
    let cospi_p14_m50: __m128i = pair_set_epi16(cospi[14], -cospi[50]);
    let cospi_p58_p06: __m128i = pair_set_epi16(cospi[58], cospi[6]);
    let cospi_p06_m58: __m128i = pair_set_epi16(cospi[6], -cospi[58]);
    // stage 1
    let mut x: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x[0] = input[15];
    x[1] = input[0];
    x[2] = input[13];
    x[3] = input[2];
    x[4] = input[11];
    x[5] = input[4];
    x[6] = input[9];
    x[7] = input[6];
    x[8] = input[7];
    x[9] = input[8];
    x[10] = input[5];
    x[11] = input[10];
    x[12] = input[3];
    x[13] = input[12];
    x[14] = input[1];
    x[15] = input[14];
    // stage 2
    btf_16_sse2!(
        cospi_p02_p62,
        cospi_p62_m02,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p10_p54,
        cospi_p54_m10,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p18_p46,
        cospi_p46_m18,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p26_p38,
        cospi_p38_m26,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p34_p30,
        cospi_p30_m34,
        x[8],
        x[9],
        x[8],
        x[9],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p42_p22,
        cospi_p22_m42,
        x[10],
        x[11],
        x[10],
        x[11],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p50_p14,
        cospi_p14_m50,
        x[12],
        x[13],
        x[12],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_sse2!(
        cospi_p58_p06,
        cospi_p06_m58,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
    // stage 3~9
    iadst16_stage3_ssse3_core(&mut x);
    iadst16_stage4_ssse3_core(&mut x, cospi, __rounding, cos_bit);
    iadst16_stage5_ssse3_core(&mut x);
    iadst16_stage6_ssse3_core(&mut x, cospi, __rounding, cos_bit);
    iadst16_stage7_ssse3_core(&mut x);
    iadst16_stage8_ssse3_core(&mut x, cospi, __rounding, cos_bit);
    iadst16_stage9_ssse3_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iadst16_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    iadst16_sse2_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iadst16_w4_sse2_core(input: &[__m128i; 16], output: &mut [__m128i; 16]) {
    let cos_bit: i8 = INV_COS_BIT as i8;
    let cospi: &[i32; 64] = cospi_slice(INV_COS_BIT);
    let __rounding: __m128i = _mm_set1_epi32(1 << (INV_COS_BIT - 1));
    let cospi_p02_p62: __m128i = pair_set_epi16(cospi[2], cospi[62]);
    let cospi_p62_m02: __m128i = pair_set_epi16(cospi[62], -cospi[2]);
    let cospi_p10_p54: __m128i = pair_set_epi16(cospi[10], cospi[54]);
    let cospi_p54_m10: __m128i = pair_set_epi16(cospi[54], -cospi[10]);
    let cospi_p18_p46: __m128i = pair_set_epi16(cospi[18], cospi[46]);
    let cospi_p46_m18: __m128i = pair_set_epi16(cospi[46], -cospi[18]);
    let cospi_p26_p38: __m128i = pair_set_epi16(cospi[26], cospi[38]);
    let cospi_p38_m26: __m128i = pair_set_epi16(cospi[38], -cospi[26]);
    let cospi_p34_p30: __m128i = pair_set_epi16(cospi[34], cospi[30]);
    let cospi_p30_m34: __m128i = pair_set_epi16(cospi[30], -cospi[34]);
    let cospi_p42_p22: __m128i = pair_set_epi16(cospi[42], cospi[22]);
    let cospi_p22_m42: __m128i = pair_set_epi16(cospi[22], -cospi[42]);
    let cospi_p50_p14: __m128i = pair_set_epi16(cospi[50], cospi[14]);
    let cospi_p14_m50: __m128i = pair_set_epi16(cospi[14], -cospi[50]);
    let cospi_p58_p06: __m128i = pair_set_epi16(cospi[58], cospi[6]);
    let cospi_p06_m58: __m128i = pair_set_epi16(cospi[6], -cospi[58]);
    let cospi_p08_p56: __m128i = pair_set_epi16(cospi[8], cospi[56]);
    let cospi_p56_m08: __m128i = pair_set_epi16(cospi[56], -cospi[8]);
    let cospi_p40_p24: __m128i = pair_set_epi16(cospi[40], cospi[24]);
    let cospi_p24_m40: __m128i = pair_set_epi16(cospi[24], -cospi[40]);
    let cospi_m56_p08: __m128i = pair_set_epi16(-cospi[56], cospi[8]);
    let cospi_m24_p40: __m128i = pair_set_epi16(-cospi[24], cospi[40]);
    let cospi_p16_p48: __m128i = pair_set_epi16(cospi[16], cospi[48]);
    let cospi_p48_m16: __m128i = pair_set_epi16(cospi[48], -cospi[16]);
    let cospi_m48_p16: __m128i = pair_set_epi16(-cospi[48], cospi[16]);
    let cospi_p32_p32: __m128i = pair_set_epi16(cospi[32], cospi[32]);
    let cospi_p32_m32: __m128i = pair_set_epi16(cospi[32], -cospi[32]);
    // stage 1
    let mut x: [__m128i; 16] = [_mm_setzero_si128(); 16];
    x[0] = input[15];
    x[1] = input[0];
    x[2] = input[13];
    x[3] = input[2];
    x[4] = input[11];
    x[5] = input[4];
    x[6] = input[9];
    x[7] = input[6];
    x[8] = input[7];
    x[9] = input[8];
    x[10] = input[5];
    x[11] = input[10];
    x[12] = input[3];
    x[13] = input[12];
    x[14] = input[1];
    x[15] = input[14];
    // stage 2
    btf_16_4p_sse2!(
        cospi_p02_p62,
        cospi_p62_m02,
        x[0],
        x[1],
        x[0],
        x[1],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p10_p54,
        cospi_p54_m10,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p18_p46,
        cospi_p46_m18,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p26_p38,
        cospi_p38_m26,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p34_p30,
        cospi_p30_m34,
        x[8],
        x[9],
        x[8],
        x[9],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p42_p22,
        cospi_p22_m42,
        x[10],
        x[11],
        x[10],
        x[11],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p50_p14,
        cospi_p14_m50,
        x[12],
        x[13],
        x[12],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p58_p06,
        cospi_p06_m58,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
    // stage 3
    iadst16_stage3_ssse3_core(&mut x);
    // stage 4
    btf_16_4p_sse2!(
        cospi_p08_p56,
        cospi_p56_m08,
        x[8],
        x[9],
        x[8],
        x[9],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p40_p24,
        cospi_p24_m40,
        x[10],
        x[11],
        x[10],
        x[11],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_m56_p08,
        cospi_p08_p56,
        x[12],
        x[13],
        x[12],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_m24_p40,
        cospi_p40_p24,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
    // stage 5
    iadst16_stage5_ssse3_core(&mut x);
    // stage 6
    btf_16_4p_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[4],
        x[5],
        x[4],
        x[5],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_m48_p16,
        cospi_p16_p48,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p16_p48,
        cospi_p48_m16,
        x[12],
        x[13],
        x[12],
        x[13],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_m48_p16,
        cospi_p16_p48,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
    // stage 7
    iadst16_stage7_ssse3_core(&mut x);
    // stage 8
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[2],
        x[3],
        x[2],
        x[3],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[6],
        x[7],
        x[6],
        x[7],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[10],
        x[11],
        x[10],
        x[11],
        __rounding,
        cos_bit
    );
    btf_16_4p_sse2!(
        cospi_p32_p32,
        cospi_p32_m32,
        x[14],
        x[15],
        x[14],
        x[15],
        __rounding,
        cos_bit
    );
    // stage 9
    iadst16_stage9_ssse3_core(output, &x);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iadst16_w4_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    iadst16_w4_sse2_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iidentity4_ssse3_core(input: &[__m128i; 4], output: &mut [__m128i; 4]) {
    let scale_fractional: i16 = (NewSqrt2 - (1 << NewSqrt2Bits)) as i16;
    let scale: __m128i = _mm_set1_epi16(((scale_fractional as i32) << (15 - NewSqrt2Bits)) as i16);
    for i in 0..4 {
        let mut x: __m128i = _mm_mulhrs_epi16(input[i as usize], scale);
        output[i as usize] = _mm_adds_epi16(x, input[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iidentity4_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 4 `__m128i`), `output` (>= 4 `__m128i`).
    let input_v: [__m128i; 4] = core::ptr::read(input as *const [__m128i; 4]);
    iidentity4_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 4]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iidentity8_sse2_core(input: &[__m128i; 8], output: &mut [__m128i; 8]) {
    for i in 0..8 {
        output[i as usize] = _mm_adds_epi16(input[i as usize], input[i as usize]);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iidentity8_sse2(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 8 `__m128i`), `output` (>= 8 `__m128i`).
    let input_v: [__m128i; 8] = core::ptr::read(input as *const [__m128i; 8]);
    iidentity8_sse2_core(&input_v, &mut *(output as *mut [__m128i; 8]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn iidentity16_ssse3_core(input: &[__m128i; 16], output: &mut [__m128i; 16]) {
    let scale_fractional: i16 = (2 * (NewSqrt2 - (1 << NewSqrt2Bits))) as i16;
    let scale: __m128i = _mm_set1_epi16(((scale_fractional as i32) << (15 - NewSqrt2Bits)) as i16);
    for i in 0..16 {
        let mut x: __m128i = _mm_mulhrs_epi16(input[i as usize], scale);
        let mut srcx2: __m128i = _mm_adds_epi16(input[i as usize], input[i as usize]);
        output[i as usize] = _mm_adds_epi16(x, srcx2);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iidentity16_ssse3(input: *const __m128i, output: *mut __m128i) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments point to valid, aligned buffers: `input` (>= 16 `__m128i`), `output` (>= 16 `__m128i`).
    let input_v: [__m128i; 16] = core::ptr::read(input as *const [__m128i; 16]);
    iidentity16_ssse3_core(&input_v, &mut *(output as *mut [__m128i; 16]));
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_get_recon_8x8_sse2(pred: __m128i, res: __m128i) -> __m128i {
    let zero: __m128i = _mm_setzero_si128();
    let mut x0: __m128i = _mm_adds_epi16(res, _mm_unpacklo_epi8(pred, zero));
    return _mm_packus_epi16(x0, x0);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_write_buffer_4xn_sse2_body(
    (stride, flipud, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, i32),
) {
    let mut j: i32 = if flipud != 0 { height - 1 } else { 0 };
    let step: i32 = if flipud != 0 { -1 } else { 1 };
    let zero: __m128i = _mm_setzero_si128();
    {
        let mut i: i32 = 0;
        while i < height {
            let v: __m128i = _mm_cvtsi32_si128(_op0((i * stride) as isize));
            let mut u: __m128i = _mm_adds_epi16(_op1(j as isize), _mm_unpacklo_epi8(v, zero));
            u = _mm_packus_epi16(u, zero);
            _op2((i * stride) as isize, _mm_cvtsi128_si32(u));
            i += 1;
            j += step;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_write_buffer_8xn_sse2_body(
    (stride, flipud, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> i64,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, i64),
) {
    let mut j: i32 = if flipud != 0 { height - 1 } else { 0 };
    let step: i32 = if flipud != 0 { -1 } else { 1 };
    {
        let mut i: i32 = 0;
        while i < height {
            let v: __m128i = _mm_cvtsi64_si128(_op0((i * stride) as isize));
            let u: __m128i = lowbd_get_recon_8x8_sse2(v, _op1(j as isize));
            _op2((i * stride) as isize, _mm_cvtsi128_si64(u));
            i += 1;
            j += step;
        }
    }
}

// 1D functions process process 8 pixels at one time.
static lowbd_txfm_all_1d_w8_arr: [[transform_1d_ssse3; (ITX_TYPES_1D) as usize];
    (TX_SIZES) as usize] = [
    [Some(idct4_sse2), Some(iadst4_sse2), Some(iidentity4_ssse3)],
    [
        Some(av1_idct8_sse2),
        Some(av1_iadst8_sse2),
        Some(iidentity8_sse2),
    ],
    [
        Some(idct16_sse2),
        Some(iadst16_sse2),
        Some(iidentity16_ssse3),
    ],
    [Some(idct32_sse2), None, None],
    [Some(idct64_low32_ssse3), None, None],
];

// functions for blocks with eob at DC and within
// topleft 8x8, 16x16, 32x32 corner
static lowbd_txfm_all_1d_zeros_w8_arr: [[[transform_1d_ssse3; 4]; (ITX_TYPES_1D) as usize];
    (TX_SIZES) as usize] = [
    [
        [Some(idct4_sse2), Some(idct4_sse2), None, None],
        [Some(iadst4_sse2), Some(iadst4_sse2), None, None],
        [Some(iidentity4_ssse3), Some(iidentity4_ssse3), None, None],
    ],
    [
        [Some(av1_idct8_low1_ssse3), Some(av1_idct8_sse2), None, None],
        [
            Some(av1_iadst8_low1_ssse3),
            Some(av1_iadst8_sse2),
            None,
            None,
        ],
        [Some(iidentity8_sse2), Some(iidentity8_sse2), None, None],
    ],
    [
        [
            Some(idct16_low1_ssse3),
            Some(idct16_low8_ssse3),
            Some(idct16_sse2),
            None,
        ],
        [
            Some(iadst16_low1_ssse3),
            Some(iadst16_low8_ssse3),
            Some(iadst16_sse2),
            None,
        ],
        [None, None, None, None],
    ],
    [
        [
            Some(idct32_low1_ssse3),
            Some(idct32_low8_ssse3),
            Some(idct32_low16_ssse3),
            Some(idct32_sse2),
        ],
        [None, None, None, None],
        [None, None, None, None],
    ],
    [
        [
            Some(idct64_low1_ssse3),
            Some(idct64_low8_ssse3),
            Some(idct64_low16_ssse3),
            Some(idct64_low32_ssse3),
        ],
        [None, None, None, None],
        [None, None, None, None],
    ],
];

// 1D functions process process 4 pixels at one time.
// used in 4x4, 4x8, 4x16, 8x4, 16x4
static lowbd_txfm_all_1d_w4_arr: [[transform_1d_ssse3; (ITX_TYPES_1D) as usize];
    (TX_SIZES) as usize] = [
    [
        Some(idct4_w4_sse2),
        Some(iadst4_w4_sse2),
        Some(iidentity4_ssse3),
    ],
    [
        Some(idct8_w4_sse2),
        Some(iadst8_w4_sse2),
        Some(iidentity8_sse2),
    ],
    [
        Some(idct16_w4_sse2),
        Some(iadst16_w4_sse2),
        Some(iidentity16_ssse3),
    ],
    [None, None, None],
    [None, None, None],
];

#[inline]
#[target_feature(enable = "ssse3")]
fn iidentity_row_8xn_ssse3_ref_body(
    (out, stride, shift, height, txw_idx, rect_type): (&mut [__m128i], i32, i32, i32, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
) {
    let mut input_row: isize = 0_isize;
    let scale: __m128i = _mm_set1_epi16(NewSqrt2list[txw_idx as usize] as i16);
    let rounding: __m128i =
        _mm_set1_epi16(((1 << (NewSqrt2Bits - 1)) + (1 << (NewSqrt2Bits - shift - 1))) as i16);
    let one: __m128i = _mm_set1_epi16(1);
    let scale_rounding: __m128i = _mm_unpacklo_epi16(scale, rounding);
    if rect_type != 1 && rect_type != -1 {
        for i in 0..height {
            let src: __m128i =
                crate::simd::av1__common__x86__av1_txfm_sse2::load_32bit_to_16bit_body(|o| {
                    _op0(((input_row) * 4_isize) + o)
                });
            input_row = input_row + (stride as isize);
            let mut lo: __m128i = _mm_unpacklo_epi16(src, one);
            let mut hi: __m128i = _mm_unpackhi_epi16(src, one);
            lo = _mm_madd_epi16(lo, scale_rounding);
            hi = _mm_madd_epi16(hi, scale_rounding);
            lo = _mm_sra_epi32(lo, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            hi = _mm_sra_epi32(hi, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            out[i as usize] = _mm_packs_epi32(lo, hi);
        }
    } else {
        let rect_scale: __m128i = _mm_set1_epi16((NewInvSqrt2 << (15 - NewSqrt2Bits)) as i16);
        for i in 0..height {
            let mut src: __m128i =
                crate::simd::av1__common__x86__av1_txfm_sse2::load_32bit_to_16bit_body(|o| {
                    _op0(((input_row) * 4_isize) + o)
                });
            src = _mm_mulhrs_epi16(src, rect_scale);
            input_row = input_row + (stride as isize);
            let mut lo: __m128i = _mm_unpacklo_epi16(src, one);
            let mut hi: __m128i = _mm_unpackhi_epi16(src, one);
            lo = _mm_madd_epi16(lo, scale_rounding);
            hi = _mm_madd_epi16(hi, scale_rounding);
            lo = _mm_sra_epi32(lo, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            hi = _mm_sra_epi32(hi, _mm_cvtsi32_si128(NewSqrt2Bits - shift));
            out[i as usize] = _mm_packs_epi32(lo, hi);
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iidentity_row_8xn_ssse3_ref(
    out: &mut [__m128i],
    input: *const i32,
    stride: i32,
    shift: i32,
    height: i32,
    txw_idx: i32,
    rect_type: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`) are valid for the region and alignment accessed by `iidentity_row_8xn_ssse3_ref`.
    iidentity_row_8xn_ssse3_ref_body(
        (out, stride, shift, height, txw_idx, rect_type),
        _rda_b(input),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn iidentity_row_8xn_ssse3(
    out: *mut __m128i,
    input: *const i32,
    stride: i32,
    shift: i32,
    height: i32,
    txw_idx: i32,
    rect_type: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`out`, `input`) are valid for the region and alignment accessed by `iidentity_row_8xn_ssse3`.
    iidentity_row_8xn_ssse3_ref(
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
#[target_feature(enable = "ssse3")]
fn iidentity_col_8xn_ssse3_body(
    (stride, shift, height, txh_idx): (i32, i32, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> i64,
    _op2: impl Fn(isize, i64),
) {
    let mut output: isize = 0;
    let scale: __m128i = _mm_set1_epi16(NewSqrt2list[txh_idx as usize] as i16);
    let scale_rounding: __m128i = _mm_set1_epi16((1 << (NewSqrt2Bits - 1)) as i16);
    let shift_rounding: __m128i = _mm_set1_epi32(1 << (-shift - 1));
    let one: __m128i = _mm_set1_epi16(1);
    let scale_coeff: __m128i = _mm_unpacklo_epi16(scale, scale_rounding);
    let zero: __m128i = _mm_setzero_si128();
    for h in 0..height {
        let mut lo: __m128i = _mm_unpacklo_epi16(_op0(h as isize), one);
        let mut hi: __m128i = _mm_unpackhi_epi16(_op0(h as isize), one);
        lo = _mm_madd_epi16(lo, scale_coeff);
        hi = _mm_madd_epi16(hi, scale_coeff);
        lo = _mm_srai_epi32::<{ NewSqrt2Bits }>(lo);
        hi = _mm_srai_epi32::<{ NewSqrt2Bits }>(hi);
        lo = _mm_add_epi32(lo, shift_rounding);
        hi = _mm_add_epi32(hi, shift_rounding);
        lo = _mm_sra_epi32(lo, _mm_cvtsi32_si128(-shift));
        hi = _mm_sra_epi32(hi, _mm_cvtsi32_si128(-shift));
        let mut x: __m128i = _mm_packs_epi32(lo, hi);
        let pred: __m128i = _mm_cvtsi64_si128(_op1(output));
        x = _mm_adds_epi16(x, _mm_unpacklo_epi8(pred, zero));
        let u: __m128i = _mm_packus_epi16(x, x);
        _op2(output, _mm_cvtsi128_si64(u));
        output = output + (stride as isize);
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_lowbd_inv_txfm2d_add_idtx_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, isize),
    _F2: Fn(isize, i64),
    _F3: Fn(isize) -> i64,
    _F4: Fn(isize) -> __m128i,
>(
    (_op0, tx_size): (_F0, u8),
    (_op2, _op5): (_F1, _F2),
    (_op4, _op3): (_F3, _F4),
    stride: i32,
    _op1: impl Fn(isize, i32, i32, i32, i32, i32),
) {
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
    for i in 0..(col_max >> 3) {
        for j in 0..(row_max >> 3) {
            _op1(
                ((j * 8) as isize) + ((i * 8 * input_stride) as isize),
                row_max,
                _op0(_shift_ti, shift) as i32,
                8,
                txw_idx,
                rect_type,
            );
            _op2(0_isize, 0_isize);
            iidentity_col_8xn_ssse3_body(
                (stride, _op0(_shift_ti, shift + 1_isize) as i32, 8, txh_idx),
                &_op3,
                |o| _op4((((i * 8) as isize) + ((j * 8 * stride) as isize)) + o),
                |o, v| _op5((((i * 8) as isize) + ((j * 8 * stride) as isize)) + o, v),
            );
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe fn av1_lowbd_inv_txfm2d_add_idtx_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_size: u8,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_lowbd_inv_txfm2d_add_idtx_ssse3`.
    let mut buf = [_mm_setzero_si128(); 8];
    let _p_buf = buf.as_mut_ptr();
    av1_lowbd_inv_txfm2d_add_idtx_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_size),
        (_tr8x8(_p_buf.cast_const(), _p_buf), _wru(output)),
        (_rdu(output.cast_const()), _rd(_p_buf.cast_const())),
        stride,
        |o1, a2, a3, a4, a5, a6| unsafe {
            iidentity_row_8xn_ssse3(_p_buf, input.offset(o1), a2, a3, a4, a5, a6)
        },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_inv_txfm2d_add_4x4_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize, isize),
    _F3: Fn(transform_1d_ssse3, isize, isize),
    _F4: Fn(isize) -> i32,
    _F5: Fn(isize) -> __m128i,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, i32),
>(
    (_op6, _op1): (_F0, _F1),
    (_op5, _op2): (_F2, _F3),
    (_op8, _op3): (_F4, _F5),
    (_op0, _op9, tx_size_, tx_type, stride): (_F6, _F7, u8, u8, i32),
    eob: i32,
    _op4: impl Fn(&[__m128i], isize, isize),
    _op7: impl Fn(isize, i32, i32),
) {
    let _ = tx_size_;
    let _ = eob;
    let tx_size: u8 = TX_4X4 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let row_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w4_arr[txw_idx as usize][hitx_1d_tab[tx_type as usize] as usize];
    let col_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w4_arr[txh_idx as usize][vitx_1d_tab[tx_type as usize] as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_32bit_to_16bit_w4_body(
        (txfm_size_row, txfm_size_col),
        &_op0,
        &_op1,
    );
    _op2(row_txfm, 0_isize, 0_isize);
    if lr_flip != 0 {
        let mut temp: [__m128i; 4] = [_mm_setzero_si128(); 4];
        {
            let _fsz = txfm_size_col as isize;
            for _fi in 0.._fsz {
                temp[(_fsz - _fi - 1) as usize] = _op3((0_isize) + _fi);
            }
        };
        _op4(&temp[..], 0_isize, 0_isize);
    } else {
        _op5(0_isize, 0_isize);
    }
    _op2(col_txfm, 0_isize, 0_isize);
    _op7(
        0_isize,
        txfm_size_row,
        _op6(_shift_ti, shift + 1_isize) as i32,
    );
    lowbd_write_buffer_4xn_sse2_body((stride, ud_flip, txfm_size_row), &_op8, &_op3, &_op9);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn lowbd_inv_txfm2d_add_4x4_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size_: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_4x4_ssse3`.
    let mut buf = [_mm_setzero_si128(); 4];
    let _p_buf = buf.as_mut_ptr();
    lowbd_inv_txfm2d_add_4x4_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), _wr(_p_buf)),
        (_tr4x4(_p_buf.cast_const(), _p_buf), _fn_tx2(_p_buf)),
        (_rdu(output.cast_const()), _rd(_p_buf.cast_const())),
        (_rda_b(input), _wru(output), tx_size_, tx_type, stride),
        eob,
        |a0, o0, o1| unsafe { transpose_16bit_4x4(a0.as_ptr().offset(o0), _p_buf.offset(o1)) },
        |o0, a1, a2| unsafe { round_shift_16bit_ssse3(_p_buf.offset(o0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_get_recon_16x16_sse2(pred: __m128i, res0: __m128i, res1: __m128i) -> __m128i {
    let zero: __m128i = _mm_setzero_si128();
    let mut x0: __m128i = _mm_unpacklo_epi8(pred, zero);
    let mut x1: __m128i = _mm_unpackhi_epi8(pred, zero);
    x0 = _mm_adds_epi16(res0, x0);
    x1 = _mm_adds_epi16(res1, x1);
    return _mm_packus_epi16(x0, x1);
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_write_buffer_16xn_sse2_body(
    (stride, flipud, height): (i32, i32, i32),
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize) -> __m128i,
    _op2: impl Fn(isize, __m128i),
) {
    let mut j: i32 = if flipud != 0 { height - 1 } else { 0 };
    let step: i32 = if flipud != 0 { -1 } else { 1 };
    {
        let mut i: i32 = 0;
        while i < height {
            let mut v: __m128i = _op0((i * stride) as isize);
            let mut u: __m128i =
                lowbd_get_recon_16x16_sse2(v, _op1(j as isize), _op1((j + height) as isize));
            _op2((i * stride) as isize, u);
            i += 1;
            j += step;
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn round_shift_ssse3_body(
    size: i32,
    _op0: impl Fn(isize) -> __m128i,
    _op1: impl Fn(isize, __m128i),
) {
    let scale: __m128i = _mm_set1_epi16((NewInvSqrt2 * 8) as i16);
    for i in 0..size {
        _op1(i as isize, _mm_mulhrs_epi16(_op0(i as isize), scale));
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_inv_txfm2d_add_no_identity_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, isize),
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(usize, transform_1d_ssse3, isize, isize),
    _F4: Fn(isize, __m128i),
    _F5: Fn(usize, isize) -> __m128i,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize) -> i64,
    _F8: Fn(isize, __m128i),
    _F9: Fn(isize, i64),
>(
    (_op4, tx_type): (_F0, u8),
    (_op7, _op0): (_F1, _F2),
    (_op3, _op1, tx_size): (_F3, _F4, u8),
    (_op2, _op10): (_F5, _F6),
    (_op13, _op12, _op14): (_F7, _F8, _F9),
    (stride, eob): (i32, i32),
    _op5: impl Fn(usize, isize, i32, i32),
    _op6: impl Fn(&[__m128i], isize, isize),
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
    let buf_size_w_div8: i32 = txfm_size_col >> 3;
    let buf_size_nonzero_w: i32 = ((eobx + 8) >> 3) << 3;
    let buf_size_nonzero_h_div8: i32 = (eoby + 8) >> 3;
    let input_stride: i32 = AOMMIN(32, txfm_size_row);
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    let fun_idx_x: i32 = lowbd_txfm_all_1d_zeros_idx[eobx as usize];
    let fun_idx_y: i32 = lowbd_txfm_all_1d_zeros_idx[eoby as usize];
    let row_txfm: transform_1d_ssse3 = lowbd_txfm_all_1d_zeros_w8_arr[txw_idx as usize]
        [hitx_1d_tab[tx_type as usize] as usize][fun_idx_x as usize];
    let col_txfm: transform_1d_ssse3 = lowbd_txfm_all_1d_zeros_w8_arr[txh_idx as usize]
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
    for i in 0..buf_size_nonzero_h_div8 {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_32bit_to_16bit_body(
            (input_stride, buf_size_nonzero_w),
            |o| _op0((((8 * i) as isize) * 4_isize) + o),
            &_op1,
        );
        if rect_type == 1 || rect_type == -1 {
            round_shift_ssse3_body(buf_size_nonzero_w, |_r0| _op2(0, _r0), &_op1);
        } // rect special code
        _op3(0, row_txfm, 0_isize, 0_isize);
        _op5(0, 0_isize, txfm_size_col, _op4(_shift_ti, shift) as i32);
        let mut _buf1: isize = (i * 8) as isize;
        if lr_flip != 0 {
            for j in 0..buf_size_w_div8 {
                let mut temp: [__m128i; 8] = [_mm_setzero_si128(); 8];
                {
                    let _fsz = 8;
                    for _fi in 0.._fsz {
                        temp[(_fsz - _fi - 1) as usize] = _op2(0, ((8 * j) as isize) + _fi);
                    }
                };
                _op6(
                    &temp[..],
                    0_isize,
                    _buf1 + ((txfm_size_row * (buf_size_w_div8 - 1 - j)) as isize),
                );
            }
        } else {
            for j in 0..buf_size_w_div8 {
                _op7((8 * j) as isize, _buf1 + ((txfm_size_row * j) as isize));
            }
        }
    }
    for i in 0..buf_size_w_div8 {
        _op3(
            1,
            col_txfm,
            (i * txfm_size_row) as isize,
            (i * txfm_size_row) as isize,
        );
        _op5(
            1,
            (i * txfm_size_row) as isize,
            txfm_size_row,
            _op4(_shift_ti, shift + 1_isize) as i32,
        );
    }
    if txfm_size_col >= 16 {
        for i in 0..(txfm_size_col >> 4) {
            lowbd_write_buffer_16xn_sse2_body(
                (stride, ud_flip, txfm_size_row),
                |o| _op10(((16 * i) as isize) + o),
                |o| _op2(1, ((i * txfm_size_row * 2) as isize) + o),
                |o, v| _op12(((16 * i) as isize) + o, v),
            );
        }
    } else if txfm_size_col == 8 {
        lowbd_write_buffer_8xn_sse2_body(
            (stride, ud_flip, txfm_size_row),
            &_op13,
            |_r0| _op2(1, _r0),
            &_op14,
        );
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn lowbd_inv_txfm2d_add_no_identity_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_no_identity_ssse3`.
    let mut buf1 = [_mm_setzero_si128(); (64 * 8) as usize];
    let mut buf0 = [_mm_setzero_si128(); 64];
    let (_p_buf1, _p_buf0) = (buf1.as_mut_ptr(), buf0.as_mut_ptr());
    lowbd_inv_txfm2d_add_no_identity_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_type),
        (_tr8x8(_p_buf0.cast_const(), _p_buf1), _rda_b(input)),
        (_fn_tx2_n([_p_buf0, _p_buf1]), _wr(_p_buf0), tx_size),
        (_rdm_n([_p_buf0, _p_buf1]), _rdu(output.cast_const())),
        (_rdu(output.cast_const()), _wru(output), _wru(output)),
        (stride, eob),
        |i: usize, o0, a1, a2| unsafe {
            round_shift_16bit_ssse3([_p_buf0, _p_buf1][i].offset(o0), a1, a2)
        },
        |a0, o0, o1| unsafe { transpose_16bit_8x8(a0.as_ptr().offset(o0), _p_buf1.offset(o1)) },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_lowbd_inv_txfm2d_add_h_identity_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, isize),
    _F2: Fn(isize, i64),
    _F3: Fn(isize) -> i64,
    _F4: Fn(isize) -> __m128i,
    _F5: Fn(transform_1d_ssse3, isize, isize),
>(
    (_op0, tx_type): (_F0, u8),
    (_op2, _op6): (_F1, _F2),
    (_op4, _op5): (_F3, _F4),
    (_op3, tx_size, stride, eob): (_F5, u8, i32, i32),
    _op1: impl Fn(isize, isize, i32, i32, i32, i32, i32),
) {
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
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
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let buf_size_w_div8: i32 = (eobx + 8) >> 3;
    let buf_size_h_div8: i32 = (eoby + 8) >> 3;
    let input_stride: i32 = AOMMIN(32, txfm_size_row);
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    let fun_idx: i32 = lowbd_txfm_all_1d_zeros_idx[eoby as usize];
    debug_assert!(fun_idx < 5);
    let col_txfm: transform_1d_ssse3 = lowbd_txfm_all_1d_zeros_w8_arr[txh_idx as usize]
        [vitx_1d_tab[tx_type as usize] as usize][fun_idx as usize];
    debug_assert!(!col_txfm.is_none());
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    for i in 0..buf_size_w_div8 {
        for j in 0..buf_size_h_div8 {
            let mut buf0_cur: isize = (j * 8) as isize;
            let mut input_cur: isize = ((i * 8 * input_stride) as isize) + ((j * 8) as isize);
            _op1(
                buf0_cur,
                input_cur,
                input_stride,
                _op0(_shift_ti, shift) as i32,
                8,
                txw_idx,
                rect_type,
            );
            _op2(buf0_cur, buf0_cur);
        }
        _op3(col_txfm, 0_isize, 0_isize);
        let mut mshift: __m128i =
            _mm_set1_epi16((1 << (15 + _op0(_shift_ti, shift + 1_isize) as i32)) as i16);
        let mut k: i32 = if ud_flip != 0 { txfm_size_row - 1 } else { 0 };
        let step: i32 = if ud_flip != 0 { -1 } else { 1 };
        let mut out: isize = (8 * i) as isize;
        {
            let mut j: i32 = 0;
            while j < txfm_size_row {
                let v: __m128i = _mm_cvtsi64_si128(_op4(out));
                let mut res: __m128i = _mm_mulhrs_epi16(_op5(k as isize), mshift);
                let u: __m128i = lowbd_get_recon_8x8_sse2(v, res);
                _op6(out, _mm_cvtsi128_si64(u));
                out = out + (stride as isize);
                j += 1;
                k += step;
            }
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe fn av1_lowbd_inv_txfm2d_add_h_identity_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_lowbd_inv_txfm2d_add_h_identity_ssse3`.
    let mut buf0 = [_mm_setzero_si128(); 64];
    let _p_buf0 = buf0.as_mut_ptr();
    av1_lowbd_inv_txfm2d_add_h_identity_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_type),
        (_tr8x8(_p_buf0.cast_const(), _p_buf0), _wru(output)),
        (_rdu(output.cast_const()), _rd(_p_buf0.cast_const())),
        (_fn_tx2(_p_buf0), tx_size, stride, eob),
        |o0, o1, a2, a3, a4, a5, a6| unsafe {
            iidentity_row_8xn_ssse3(_p_buf0.offset(o0), input.offset(o1), a2, a3, a4, a5, a6)
        },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_lowbd_inv_txfm2d_add_v_identity_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, isize),
    _F2: Fn(isize) -> __m128i,
    _F3: Fn(usize, isize) -> __m128i,
    _F4: Fn(isize) -> i64,
    _F5: Fn(transform_1d_ssse3, isize, isize),
    _F6: Fn(isize, __m128i),
    _F7: Fn(isize, i64),
>(
    (_op4, tx_type): (_F0, u8),
    (_op7, _op0): (_F1, _F2),
    (_op2, _op9): (_F3, _F4),
    (_op3, _op1, _op10, tx_size): (_F5, _F6, _F7, u8),
    (stride, eob): (i32, i32),
    _op5: impl Fn(isize, i32, i32),
    _op6: impl Fn(&[__m128i], isize, isize),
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
    let buf_size_w_div8: i32 = txfm_size_col >> 3;
    let buf_size_nonzero_w: i32 = ((eobx + 8) >> 3) << 3;
    let buf_size_h_div8: i32 = (eoby + 8) >> 3;
    let input_stride: i32 = AOMMIN(32, txfm_size_row);
    let rect_type: i32 = get_rect_tx_log_ratio(txfm_size_col, txfm_size_row);
    let fun_idx: i32 = lowbd_txfm_all_1d_zeros_idx[eobx as usize];
    let row_txfm: transform_1d_ssse3 = lowbd_txfm_all_1d_zeros_w8_arr[txw_idx as usize]
        [hitx_1d_tab[tx_type as usize] as usize][fun_idx as usize];
    debug_assert!(!row_txfm.is_none());
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    for i in 0..buf_size_h_div8 {
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_32bit_to_16bit_body(
            (input_stride, buf_size_nonzero_w),
            |o| _op0((((i * 8) as isize) * 4_isize) + o),
            &_op1,
        );
        if rect_type == 1 || rect_type == -1 {
            round_shift_ssse3_body(buf_size_nonzero_w, |_r0| _op2(0, _r0), &_op1);
        } // rect special code
        _op3(row_txfm, 0_isize, 0_isize);
        _op5(0_isize, txfm_size_col, _op4(_shift_ti, shift) as i32);
        let mut _buf1: isize = 0_isize;
        if lr_flip != 0 {
            for j in 0..buf_size_w_div8 {
                let mut temp: [__m128i; 8] = [_mm_setzero_si128(); 8];
                {
                    let _fsz = 8;
                    for _fi in 0.._fsz {
                        temp[(_fsz - _fi - 1) as usize] = _op2(0, ((8 * j) as isize) + _fi);
                    }
                };
                _op6(
                    &temp[..],
                    0_isize,
                    _buf1 + ((8 * (buf_size_w_div8 - 1 - j)) as isize),
                );
            }
        } else {
            for j in 0..buf_size_w_div8 {
                _op7((8 * j) as isize, _buf1 + ((8 * j) as isize));
            }
        }
        for j in 0..buf_size_w_div8 {
            iidentity_col_8xn_ssse3_body(
                (stride, _op4(_shift_ti, shift + 1_isize) as i32, 8, txh_idx),
                |o| _op2(1, ((j * 8) as isize) + o),
                |o| _op9((((i * 8 * stride) as isize) + ((j * 8) as isize)) + o),
                |o, v| _op10((((i * 8 * stride) as isize) + ((j * 8) as isize)) + o, v),
            );
        }
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe fn av1_lowbd_inv_txfm2d_add_v_identity_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_lowbd_inv_txfm2d_add_v_identity_ssse3`.
    let (mut buf1, mut buf0) = ([_mm_setzero_si128(); 64], [_mm_setzero_si128(); 64]);
    let (_p_buf1, _p_buf0) = (buf1.as_mut_ptr(), buf0.as_mut_ptr());
    av1_lowbd_inv_txfm2d_add_v_identity_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), tx_type),
        (_tr8x8(_p_buf0.cast_const(), _p_buf1), _rda_b(input)),
        (_rdm_n([_p_buf0, _p_buf1]), _rdu(output.cast_const())),
        (_fn_tx2(_p_buf0), _wr(_p_buf0), _wru(output), tx_size),
        (stride, eob),
        |o0, a1, a2| unsafe { round_shift_16bit_ssse3(_p_buf0.offset(o0), a1, a2) },
        |a0, o0, o1| unsafe { transpose_16bit_8x8(a0.as_ptr().offset(o0), _p_buf1.offset(o1)) },
    );
}

// for 32x32,32x64,64x32,64x64,32x8,8x32,16x32,32x16,64x16,16x64
#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_inv_txfm2d_add_universe_ssse3_body(
    (stride, tx_type, tx_size, eob): (i32, u8, u8, i32),
    _op0: impl Fn(i32, u8, u8, i32),
    _op1: impl Fn(i32, u8),
    _op2: impl Fn(i32, u8, u8, i32),
    _op3: impl Fn(i32, u8, u8, i32),
) {
    match tx_type as i32 {
        DCT_DCT => {
            _op0(stride, tx_type, tx_size, eob);
        }
        IDTX => {
            _op1(stride, tx_size);
        }
        V_DCT | V_ADST | V_FLIPADST => {
            _op2(stride, tx_type, tx_size, eob);
        }
        H_DCT | H_ADST | H_FLIPADST => {
            _op3(stride, tx_type, tx_size, eob);
        }
        _ => {
            _op0(stride, tx_type, tx_size, eob);
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn lowbd_inv_txfm2d_add_universe_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_universe_ssse3`.
    lowbd_inv_txfm2d_add_universe_ssse3_body(
        (stride, tx_type, tx_size, eob),
        |a2, a3, a4, a5| unsafe {
            lowbd_inv_txfm2d_add_no_identity_ssse3(input, output, a2, a3, a4, a5)
        },
        |a2, a3| unsafe { av1_lowbd_inv_txfm2d_add_idtx_ssse3(input, output, a2, a3) },
        |a2, a3, a4, a5| unsafe {
            av1_lowbd_inv_txfm2d_add_h_identity_ssse3(input, output, a2, a3, a4, a5)
        },
        |a2, a3, a4, a5| unsafe {
            av1_lowbd_inv_txfm2d_add_v_identity_ssse3(input, output, a2, a3, a4, a5)
        },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_inv_txfm2d_add_4x8_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize, isize),
    _F3: Fn(transform_1d_ssse3, isize, isize),
    _F4: Fn(isize) -> i32,
    _F5: Fn(isize) -> __m128i,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, i32),
>(
    (_op6, _op1): (_F0, _F1),
    (_op5, _op3): (_F2, _F3),
    (_op8, _op2): (_F4, _F5),
    (_op0, _op9, tx_size_, tx_type, stride): (_F6, _F7, u8, u8, i32),
    eob: i32,
    _op4: impl Fn(&[__m128i], isize, isize),
    _op7: impl Fn(isize, i32, i32),
) {
    let _ = tx_size_;
    let _ = eob;
    let tx_size: u8 = TX_4X8 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let row_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w8_arr[txw_idx as usize][hitx_1d_tab[tx_type as usize] as usize];
    let col_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w4_arr[txh_idx as usize][vitx_1d_tab[tx_type as usize] as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_32bit_to_16bit_body(
        (txfm_size_row, txfm_size_col),
        &_op0,
        &_op1,
    );
    round_shift_ssse3_body(txfm_size_col, &_op2, &_op1); // rect special code
    _op3(row_txfm, 0_isize, 0_isize);
    // round_shift_16bit_ssse3(buf, txfm_size_col, shift[0]);// shift[0] is 0
    if lr_flip != 0 {
        let mut temp: [__m128i; 4] = [_mm_setzero_si128(); 4];
        {
            let _fsz = txfm_size_col as isize;
            for _fi in 0.._fsz {
                temp[(_fsz - _fi - 1) as usize] = _op2((0_isize) + _fi);
            }
        };
        _op4(&temp[..], 0_isize, 0_isize);
    } else {
        _op5(0_isize, 0_isize);
    }
    _op3(col_txfm, 0_isize, 0_isize);
    _op7(
        0_isize,
        txfm_size_row,
        _op6(_shift_ti, shift + 1_isize) as i32,
    );
    lowbd_write_buffer_4xn_sse2_body((stride, ud_flip, txfm_size_row), &_op8, &_op2, &_op9);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn lowbd_inv_txfm2d_add_4x8_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size_: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_4x8_ssse3`.
    let mut buf = [_mm_setzero_si128(); 8];
    let _p_buf = buf.as_mut_ptr();
    lowbd_inv_txfm2d_add_4x8_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), _wr(_p_buf)),
        (_tr8x4(_p_buf.cast_const(), _p_buf), _fn_tx2(_p_buf)),
        (_rdu(output.cast_const()), _rd(_p_buf.cast_const())),
        (_rda_b(input), _wru(output), tx_size_, tx_type, stride),
        eob,
        |a0, o0, o1| unsafe { transpose_16bit_8x4(a0.as_ptr().offset(o0), _p_buf.offset(o1)) },
        |o0, a1, a2| unsafe { round_shift_16bit_ssse3(_p_buf.offset(o0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_inv_txfm2d_add_8x4_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize, isize),
    _F3: Fn(transform_1d_ssse3, isize, isize),
    _F4: Fn(isize) -> i64,
    _F5: Fn(isize) -> __m128i,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, i64),
>(
    (_op6, _op1): (_F0, _F1),
    (_op5, _op3): (_F2, _F3),
    (_op8, _op2): (_F4, _F5),
    (_op0, _op9, tx_size_, tx_type, stride): (_F6, _F7, u8, u8, i32),
    eob: i32,
    _op4: impl Fn(&[__m128i], isize, isize),
    _op7: impl Fn(isize, i32, i32),
) {
    let _ = tx_size_;
    let _ = eob;
    let tx_size: u8 = TX_8X4 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let row_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w4_arr[txw_idx as usize][hitx_1d_tab[tx_type as usize] as usize];
    let col_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w8_arr[txh_idx as usize][vitx_1d_tab[tx_type as usize] as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_32bit_to_16bit_w4_body(
        (txfm_size_row, txfm_size_col),
        &_op0,
        &_op1,
    );
    round_shift_ssse3_body(txfm_size_col, &_op2, &_op1); // rect special code
    _op3(row_txfm, 0_isize, 0_isize);
    // round_shift_16bit_ssse3(buf, txfm_size_col, shift[0]); // shift[0] is 0
    if lr_flip != 0 {
        let mut temp: [__m128i; 8] = [_mm_setzero_si128(); 8];
        {
            let _fsz = txfm_size_col as isize;
            for _fi in 0.._fsz {
                temp[(_fsz - _fi - 1) as usize] = _op2((0_isize) + _fi);
            }
        };
        _op4(&temp[..], 0_isize, 0_isize);
    } else {
        _op5(0_isize, 0_isize);
    }
    _op3(col_txfm, 0_isize, 0_isize);
    _op7(
        0_isize,
        txfm_size_row,
        _op6(_shift_ti, shift + 1_isize) as i32,
    );
    lowbd_write_buffer_8xn_sse2_body((stride, ud_flip, txfm_size_row), &_op8, &_op2, &_op9);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn lowbd_inv_txfm2d_add_8x4_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size_: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_8x4_ssse3`.
    let mut buf = [_mm_setzero_si128(); 8];
    let _p_buf = buf.as_mut_ptr();
    lowbd_inv_txfm2d_add_8x4_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), _wr(_p_buf)),
        (_tr4x8(_p_buf.cast_const(), _p_buf), _fn_tx2(_p_buf)),
        (_rdu(output.cast_const()), _rd(_p_buf.cast_const())),
        (_rda_b(input), _wru(output), tx_size_, tx_type, stride),
        eob,
        |a0, o0, o1| unsafe { transpose_16bit_4x8(a0.as_ptr().offset(o0), _p_buf.offset(o1)) },
        |o0, a1, a2| unsafe { round_shift_16bit_ssse3(_p_buf.offset(o0), a1, a2) },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_inv_txfm2d_add_4x16_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize, isize),
    _F3: Fn(transform_1d_ssse3, isize, isize),
    _F4: Fn(isize) -> i32,
    _F5: Fn(isize) -> __m128i,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, i32),
>(
    (_op4, _op1): (_F0, _F1),
    (_op7, _op3): (_F2, _F3),
    (_op8, _op2): (_F4, _F5),
    (_op0, _op9, tx_size_, tx_type, stride): (_F6, _F7, u8, u8, i32),
    eob: i32,
    _op5: impl Fn(isize, i32, i32),
    _op6: impl Fn(&[__m128i], isize, isize),
) {
    let _ = tx_size_;
    let _ = eob;
    let tx_size: u8 = TX_4X16 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let row_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w8_arr[txw_idx as usize][hitx_1d_tab[tx_type as usize] as usize];
    let col_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w4_arr[txh_idx as usize][vitx_1d_tab[tx_type as usize] as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    let row_one_loop: i32 = 8;
    for i in 0..2 {
        let mut input_cur: isize = (i * row_one_loop) as isize;
        let mut buf_cur: isize = (i * row_one_loop) as isize;
        crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_32bit_to_16bit_body(
            (txfm_size_row, txfm_size_col),
            |o| _op0(((input_cur) * 4_isize) + o),
            |o, v| _op1((buf_cur) + o, v),
        );
        if row_txfm == Some(iidentity4_ssse3) {
            let scale: __m128i = pair_set_epi16(NewSqrt2, 3 << (NewSqrt2Bits - 1));
            let ones: __m128i = _mm_set1_epi16(1);
            for j in 0..4 {
                let buf_lo: __m128i = _mm_unpacklo_epi16(_op2(buf_cur + (j as isize)), ones);
                let buf_hi: __m128i = _mm_unpackhi_epi16(_op2(buf_cur + (j as isize)), ones);
                let buf_32_lo: __m128i =
                    _mm_srai_epi32::<{ NewSqrt2Bits + 1 }>(_mm_madd_epi16(buf_lo, scale));
                let buf_32_hi: __m128i =
                    _mm_srai_epi32::<{ NewSqrt2Bits + 1 }>(_mm_madd_epi16(buf_hi, scale));
                _op1(
                    buf_cur + (j as isize),
                    _mm_packs_epi32(buf_32_lo, buf_32_hi),
                );
            }
        } else {
            _op3(row_txfm, buf_cur, buf_cur);
            _op5(buf_cur, row_one_loop, _op4(_shift_ti, shift) as i32);
        }
        if lr_flip != 0 {
            let mut temp: [__m128i; 8] = [_mm_setzero_si128(); 8];
            {
                let _fsz = txfm_size_col as isize;
                for _fi in 0.._fsz {
                    temp[(_fsz - _fi - 1) as usize] = _op2((buf_cur) + _fi);
                }
            };
            _op6(&temp[..], 0_isize, buf_cur);
        } else {
            _op7(buf_cur, buf_cur);
        }
    }
    _op3(col_txfm, 0_isize, 0_isize);
    _op5(
        0_isize,
        txfm_size_row,
        _op4(_shift_ti, shift + 1_isize) as i32,
    );
    lowbd_write_buffer_4xn_sse2_body((stride, ud_flip, txfm_size_row), &_op8, &_op2, &_op9);
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn lowbd_inv_txfm2d_add_4x16_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size_: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_4x16_ssse3`.
    let mut buf = [_mm_setzero_si128(); 16];
    let _p_buf = buf.as_mut_ptr();
    lowbd_inv_txfm2d_add_4x16_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), _wr(_p_buf)),
        (_tr8x4(_p_buf.cast_const(), _p_buf), _fn_tx2(_p_buf)),
        (_rdu(output.cast_const()), _rd(_p_buf.cast_const())),
        (_rda_b(input), _wru(output), tx_size_, tx_type, stride),
        eob,
        |o0, a1, a2| unsafe { round_shift_16bit_ssse3(_p_buf.offset(o0), a1, a2) },
        |a0, o0, o1| unsafe { transpose_16bit_8x4(a0.as_ptr().offset(o0), _p_buf.offset(o1)) },
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
fn lowbd_inv_txfm2d_add_16x4_ssse3_body<
    _F0: Fn(usize, isize) -> i8,
    _F1: Fn(isize, __m128i),
    _F2: Fn(isize, isize),
    _F3: Fn(transform_1d_ssse3, isize, isize),
    _F4: Fn(isize) -> i64,
    _F5: Fn(isize) -> __m128i,
    _F6: Fn(isize) -> __m128i,
    _F7: Fn(isize, i64),
>(
    (_op4, _op1): (_F0, _F1),
    (_op7, _op3): (_F2, _F3),
    (_op8, _op2): (_F4, _F5),
    (_op0, _op9, tx_size_, tx_type, stride): (_F6, _F7, u8, u8, i32),
    eob: i32,
    _op5: impl Fn(isize, i32, i32),
    _op6: impl Fn(&[__m128i], isize, isize),
) {
    let _ = tx_size_;
    let _ = eob;
    let tx_size: u8 = TX_16X4 as u8;
    let _shift_ti: usize = tx_size as usize;
    let mut shift: isize = 0_isize;
    let txw_idx: i32 = get_txw_idx(tx_size);
    let txh_idx: i32 = get_txh_idx(tx_size);
    let txfm_size_col: i32 = tx_size_wide[tx_size as usize];
    let txfm_size_row: i32 = tx_size_high[tx_size as usize];
    let buf_size_w_div8: i32 = txfm_size_col >> 3;
    let row_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w4_arr[txw_idx as usize][hitx_1d_tab[tx_type as usize] as usize];
    let col_txfm: transform_1d_ssse3 =
        lowbd_txfm_all_1d_w8_arr[txh_idx as usize][vitx_1d_tab[tx_type as usize] as usize];
    let mut ud_flip: i32 = 0;
    let mut lr_flip: i32 = 0;
    {
        let (_ud, _lr) = crate::av1::common::av1_txfm::flip_cfg(tx_type);
        ud_flip = _ud;
        lr_flip = _lr;
    };
    let row_one_loop: i32 = 8;
    crate::simd::av1__common__x86__av1_txfm_sse2::load_buffer_32bit_to_16bit_w4_body(
        (txfm_size_row, txfm_size_col),
        &_op0,
        &_op1,
    );
    if row_txfm == Some(iidentity16_ssse3) {
        let scale: __m128i = pair_set_epi16(2 * NewSqrt2, 3 << (NewSqrt2Bits - 1));
        let ones: __m128i = _mm_set1_epi16(1);
        for j in 0..16 {
            let buf_lo: __m128i = _mm_unpacklo_epi16(_op2(j as isize), ones);
            let buf_hi: __m128i = _mm_unpackhi_epi16(_op2(j as isize), ones);
            let buf_32_lo: __m128i =
                _mm_srai_epi32::<{ NewSqrt2Bits + 1 }>(_mm_madd_epi16(buf_lo, scale));
            let buf_32_hi: __m128i =
                _mm_srai_epi32::<{ NewSqrt2Bits + 1 }>(_mm_madd_epi16(buf_hi, scale));
            _op1(j as isize, _mm_packs_epi32(buf_32_lo, buf_32_hi));
        }
    } else {
        _op3(row_txfm, 0_isize, 0_isize);
        _op5(0_isize, txfm_size_col, _op4(_shift_ti, shift) as i32);
    }
    if lr_flip != 0 {
        let mut temp: [__m128i; 16] = [_mm_setzero_si128(); 16];
        {
            let _fsz = 16;
            for _fi in 0.._fsz {
                temp[(_fsz - _fi - 1) as usize] = _op2((0_isize) + _fi);
            }
        };
        _op6(&temp[..], 0_isize, 0_isize);
        _op6(&temp[..], 8 as isize, 8_isize);
    } else {
        _op7(0_isize, 0_isize);
        _op7(row_one_loop as isize, row_one_loop as isize);
    }
    for i in 0..buf_size_w_div8 {
        _op3(
            col_txfm,
            (i * row_one_loop) as isize,
            (i * row_one_loop) as isize,
        );
        _op5(
            (i * row_one_loop) as isize,
            txfm_size_row,
            _op4(_shift_ti, shift + 1_isize) as i32,
        );
    }
    lowbd_write_buffer_8xn_sse2_body((stride, ud_flip, 4), &_op8, &_op2, &_op9);
    lowbd_write_buffer_8xn_sse2_body(
        (stride, ud_flip, 4),
        |o| _op8((8_isize) + o),
        |o| _op2((8_isize) + o),
        |o, v| _op9((8_isize) + o, v),
    );
}

#[inline]
#[target_feature(enable = "ssse3")]
unsafe fn lowbd_inv_txfm2d_add_16x4_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size_: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `lowbd_inv_txfm2d_add_16x4_ssse3`.
    let mut buf = [_mm_setzero_si128(); 16];
    let _p_buf = buf.as_mut_ptr();
    lowbd_inv_txfm2d_add_16x4_ssse3_body(
        (_rd_tab(&raw const av1_inv_txfm_shift_ls), _wr(_p_buf)),
        (_tr4x8(_p_buf.cast_const(), _p_buf), _fn_tx2(_p_buf)),
        (_rdu(output.cast_const()), _rd(_p_buf.cast_const())),
        (_rda_b(input), _wru(output), tx_size_, tx_type, stride),
        eob,
        |o0, a1, a2| unsafe { round_shift_16bit_ssse3(_p_buf.offset(o0), a1, a2) },
        |a0, o0, o1| unsafe { transpose_16bit_4x8(a0.as_ptr().offset(o0), _p_buf.offset(o1)) },
    );
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn av1_lowbd_inv_txfm2d_add_ssse3(
    input: *const i32,
    output: *mut u8,
    stride: i32,
    tx_type: u8,
    tx_size: u8,
    eob: i32,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`input`, `output`) are valid for the region and alignment accessed by `av1_lowbd_inv_txfm2d_add_ssse3`.
    match tx_size as i32 {
        TX_4X4 => {
            lowbd_inv_txfm2d_add_4x4_ssse3(input, output, stride, tx_type, tx_size, eob);
        }
        TX_4X8 => {
            lowbd_inv_txfm2d_add_4x8_ssse3(input, output, stride, tx_type, tx_size, eob);
        }
        TX_8X4 => {
            lowbd_inv_txfm2d_add_8x4_ssse3(input, output, stride, tx_type, tx_size, eob);
        }
        TX_4X16 => {
            lowbd_inv_txfm2d_add_4x16_ssse3(input, output, stride, tx_type, tx_size, eob);
        }
        TX_16X4 => {
            lowbd_inv_txfm2d_add_16x4_ssse3(input, output, stride, tx_type, tx_size, eob);
        }
        _ => {
            lowbd_inv_txfm2d_add_universe_ssse3(input, output, stride, tx_type, tx_size, eob);
        }
    }
}

#[inline]
#[target_feature(enable = "ssse3")]
fn av1_inv_txfm_add_ssse3_body(
    stride: i32,
    _op0: impl Fn(isize) -> i32,
    _op1: impl Fn(isize) -> u8,
    _op2: impl Fn(isize) -> u8,
    _op3: impl Fn(isize) -> i32,
    _op4: impl Fn(i32, u8, u8, i32),
    _op5: impl Fn(i32),
) {
    if !(_op0(0_isize) != 0) {
        let tx_type: u8 = _op1(0_isize);
        _op4(stride, tx_type, _op2(0_isize), _op3(0_isize));
    } else {
        _op5(stride);
    }
}

#[target_feature(enable = "ssse3")]
pub unsafe extern "C-unwind" fn av1_inv_txfm_add_ssse3(
    dqcoeff: *const i32,
    dst: *mut u8,
    stride: i32,
    txfm_param: *const TxfmParam,
) {
    // SAFETY: Caller guarantees x86-64 `ssse3` is available and pointer arguments (`dqcoeff`, `dst`, `txfm_param`) are valid for the region and alignment accessed by `av1_inv_txfm_add_ssse3`.
    av1_inv_txfm_add_ssse3_body(
        stride,
        |o| unsafe { (*txfm_param.offset(o)).lossless },
        |o| unsafe { (*txfm_param.offset(o)).tx_type },
        |o| unsafe { (*txfm_param.offset(o)).tx_size },
        |o| unsafe { (*txfm_param.offset(o)).eob },
        |a2, a3, a4, a5| unsafe { av1_lowbd_inv_txfm2d_add_ssse3(dqcoeff, dst, a2, a3, a4, a5) },
        |a2| unsafe { av1_inv_txfm_add_c(dqcoeff, dst, a2, txfm_param) },
    );
}
