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

// Translated from upstream/aom/av1/encoder/x86/av1_fwd_txfm1d_sse4.c
// (ADR 0056, ADR 0058). Upstream compiles this file with -msse4.1. Names,
// order, comments, and intrinsic sequences follow the original.
// The straight-line function bodies were transliterated with statement-
// rewriting scripts (not C2Rust) and then compared with the C function by
// function: identifiers, constants and operators in order (ADR 0058).
//
// Translation notes:
// - The three functions are external in C but are not RTCD functions; they are
//   called only by the other hand-translated forward transforms, so they are
//   plain `pub unsafe fn` items with the `sse4.1` target feature of this file.
// - C arrays become zero-initialized stack arrays that are only accessed
//   through a raw pointer to their first element (`buf0[i]` -> `*buf0.add(i)`),
//   and the array parameters stay raw pointers
//   (`input[startidx]` -> `*input.offset(startidx as isize)`). The C code never
//   reads a local element before writing it.
// - The btf_32_* macros come from av1_txfm1d_sse4.rs and are invoked with the
//   C arguments in the C order. The int8_t `cos_bit` of av1_fdct64_sse4_1 is
//   widened with `as i32` where C promotes it to int (cospi_arr, the rounding
//   constant, and inside the macros).
// - av1_idtx32_sse4_1 shifts by the constant 2, so it keeps the immediate
//   intrinsic (`_mm_slli_epi32::<2>`).
#![allow(clippy::all)]

use core::arch::x86_64::*;

use crate::av1::common::av1_txfm::cospi_slice;
use crate::simd::av1__encoder__x86__av1_txfm1d_sse4::{
    btf_32_sse4_1_type0, btf_32_sse4_1_type1, btf_32_type0_sse4_1_new, btf_32_type1_sse4_1_new,
};

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct32_arr_sse4_1(input: &[__m128i; 32], cos_bit: i32) -> [__m128i; 32] {
    let mut buf0 = [_mm_setzero_si128(); 32];
    let mut buf1 = [_mm_setzero_si128(); 32];
    let cospi = cospi_slice(cos_bit);

    // stage 0
    // stage 1
    for i in 0..16 {
        buf1[i] = _mm_add_epi32(input[i], input[31 - i]);
        buf1[31 - i] = _mm_sub_epi32(input[i], input[31 - i]);
    }

    // stage 2
    buf0[0] = _mm_add_epi32(buf1[0], buf1[15]);
    buf0[15] = _mm_sub_epi32(buf1[0], buf1[15]);
    buf0[1] = _mm_add_epi32(buf1[1], buf1[14]);
    buf0[14] = _mm_sub_epi32(buf1[1], buf1[14]);
    buf0[2] = _mm_add_epi32(buf1[2], buf1[13]);
    buf0[13] = _mm_sub_epi32(buf1[2], buf1[13]);
    buf0[3] = _mm_add_epi32(buf1[3], buf1[12]);
    buf0[12] = _mm_sub_epi32(buf1[3], buf1[12]);
    buf0[4] = _mm_add_epi32(buf1[4], buf1[11]);
    buf0[11] = _mm_sub_epi32(buf1[4], buf1[11]);
    buf0[5] = _mm_add_epi32(buf1[5], buf1[10]);
    buf0[10] = _mm_sub_epi32(buf1[5], buf1[10]);
    buf0[6] = _mm_add_epi32(buf1[6], buf1[9]);
    buf0[9] = _mm_sub_epi32(buf1[6], buf1[9]);
    buf0[7] = _mm_add_epi32(buf1[7], buf1[8]);
    buf0[8] = _mm_sub_epi32(buf1[7], buf1[8]);
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    buf0[18] = buf1[18];
    buf0[19] = buf1[19];
    btf_32_sse4_1_type0!(-cospi[32], cospi[32], buf1[20], buf1[27],
                         buf0[20], buf0[27], cos_bit);
    btf_32_sse4_1_type0!(-cospi[32], cospi[32], buf1[21], buf1[26],
                         buf0[21], buf0[26], cos_bit);
    btf_32_sse4_1_type0!(-cospi[32], cospi[32], buf1[22], buf1[25],
                         buf0[22], buf0[25], cos_bit);
    btf_32_sse4_1_type0!(-cospi[32], cospi[32], buf1[23], buf1[24],
                         buf0[23], buf0[24], cos_bit);
    buf0[28] = buf1[28];
    buf0[29] = buf1[29];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];

    // stage 3
    buf1[0] = _mm_add_epi32(buf0[0], buf0[7]);
    buf1[7] = _mm_sub_epi32(buf0[0], buf0[7]);
    buf1[1] = _mm_add_epi32(buf0[1], buf0[6]);
    buf1[6] = _mm_sub_epi32(buf0[1], buf0[6]);
    buf1[2] = _mm_add_epi32(buf0[2], buf0[5]);
    buf1[5] = _mm_sub_epi32(buf0[2], buf0[5]);
    buf1[3] = _mm_add_epi32(buf0[3], buf0[4]);
    buf1[4] = _mm_sub_epi32(buf0[3], buf0[4]);
    buf1[8] = buf0[8];
    buf1[9] = buf0[9];
    btf_32_sse4_1_type0!(-cospi[32], cospi[32], buf0[10], buf0[13],
                         buf1[10], buf1[13], cos_bit);
    btf_32_sse4_1_type0!(-cospi[32], cospi[32], buf0[11], buf0[12],
                         buf1[11], buf1[12], cos_bit);
    buf1[14] = buf0[14];
    buf1[15] = buf0[15];
    buf1[16] = _mm_add_epi32(buf0[16], buf0[23]);
    buf1[23] = _mm_sub_epi32(buf0[16], buf0[23]);
    buf1[17] = _mm_add_epi32(buf0[17], buf0[22]);
    buf1[22] = _mm_sub_epi32(buf0[17], buf0[22]);
    buf1[18] = _mm_add_epi32(buf0[18], buf0[21]);
    buf1[21] = _mm_sub_epi32(buf0[18], buf0[21]);
    buf1[19] = _mm_add_epi32(buf0[19], buf0[20]);
    buf1[20] = _mm_sub_epi32(buf0[19], buf0[20]);
    buf1[24] = _mm_sub_epi32(buf0[31], buf0[24]);
    buf1[31] = _mm_add_epi32(buf0[31], buf0[24]);
    buf1[25] = _mm_sub_epi32(buf0[30], buf0[25]);
    buf1[30] = _mm_add_epi32(buf0[30], buf0[25]);
    buf1[26] = _mm_sub_epi32(buf0[29], buf0[26]);
    buf1[29] = _mm_add_epi32(buf0[29], buf0[26]);
    buf1[27] = _mm_sub_epi32(buf0[28], buf0[27]);
    buf1[28] = _mm_add_epi32(buf0[28], buf0[27]);

    // stage 4
    buf0[0] = _mm_add_epi32(buf1[0], buf1[3]);
    buf0[3] = _mm_sub_epi32(buf1[0], buf1[3]);
    buf0[1] = _mm_add_epi32(buf1[1], buf1[2]);
    buf0[2] = _mm_sub_epi32(buf1[1], buf1[2]);
    buf0[4] = buf1[4];
    btf_32_sse4_1_type0!(-cospi[32], cospi[32], buf1[5], buf1[6], buf0[5],
                         buf0[6], cos_bit);
    buf0[7] = buf1[7];
    buf0[8] = _mm_add_epi32(buf1[8], buf1[11]);
    buf0[11] = _mm_sub_epi32(buf1[8], buf1[11]);
    buf0[9] = _mm_add_epi32(buf1[9], buf1[10]);
    buf0[10] = _mm_sub_epi32(buf1[9], buf1[10]);
    buf0[12] = _mm_sub_epi32(buf1[15], buf1[12]);
    buf0[15] = _mm_add_epi32(buf1[15], buf1[12]);
    buf0[13] = _mm_sub_epi32(buf1[14], buf1[13]);
    buf0[14] = _mm_add_epi32(buf1[14], buf1[13]);
    buf0[16] = buf1[16];
    buf0[17] = buf1[17];
    btf_32_sse4_1_type0!(-cospi[16], cospi[48], buf1[18], buf1[29],
                         buf0[18], buf0[29], cos_bit);
    btf_32_sse4_1_type0!(-cospi[16], cospi[48], buf1[19], buf1[28],
                         buf0[19], buf0[28], cos_bit);
    btf_32_sse4_1_type0!(-cospi[48], -cospi[16], buf1[20], buf1[27],
                         buf0[20], buf0[27], cos_bit);
    btf_32_sse4_1_type0!(-cospi[48], -cospi[16], buf1[21], buf1[26],
                         buf0[21], buf0[26], cos_bit);
    buf0[22] = buf1[22];
    buf0[23] = buf1[23];
    buf0[24] = buf1[24];
    buf0[25] = buf1[25];
    buf0[30] = buf1[30];
    buf0[31] = buf1[31];

    // stage 5
    btf_32_sse4_1_type0!(cospi[32], cospi[32], buf0[0], buf0[1], buf1[0],
                         buf1[1], cos_bit);
    btf_32_sse4_1_type1!(cospi[48], cospi[16], buf0[2], buf0[3], buf1[2],
                         buf1[3], cos_bit);
    buf1[4] = _mm_add_epi32(buf0[4], buf0[5]);
    buf1[5] = _mm_sub_epi32(buf0[4], buf0[5]);
    buf1[6] = _mm_sub_epi32(buf0[7], buf0[6]);
    buf1[7] = _mm_add_epi32(buf0[7], buf0[6]);
    buf1[8] = buf0[8];
    btf_32_sse4_1_type0!(-cospi[16], cospi[48], buf0[9], buf0[14], buf1[9],
                         buf1[14], cos_bit);
    btf_32_sse4_1_type0!(-cospi[48], -cospi[16], buf0[10], buf0[13],
                         buf1[10], buf1[13], cos_bit);
    buf1[11] = buf0[11];
    buf1[12] = buf0[12];
    buf1[15] = buf0[15];
    buf1[16] = _mm_add_epi32(buf0[16], buf0[19]);
    buf1[19] = _mm_sub_epi32(buf0[16], buf0[19]);
    buf1[17] = _mm_add_epi32(buf0[17], buf0[18]);
    buf1[18] = _mm_sub_epi32(buf0[17], buf0[18]);
    buf1[20] = _mm_sub_epi32(buf0[23], buf0[20]);
    buf1[23] = _mm_add_epi32(buf0[23], buf0[20]);
    buf1[21] = _mm_sub_epi32(buf0[22], buf0[21]);
    buf1[22] = _mm_add_epi32(buf0[22], buf0[21]);
    buf1[24] = _mm_add_epi32(buf0[24], buf0[27]);
    buf1[27] = _mm_sub_epi32(buf0[24], buf0[27]);
    buf1[25] = _mm_add_epi32(buf0[25], buf0[26]);
    buf1[26] = _mm_sub_epi32(buf0[25], buf0[26]);
    buf1[28] = _mm_sub_epi32(buf0[31], buf0[28]);
    buf1[31] = _mm_add_epi32(buf0[31], buf0[28]);
    buf1[29] = _mm_sub_epi32(buf0[30], buf0[29]);
    buf1[30] = _mm_add_epi32(buf0[30], buf0[29]);

    // stage 6
    buf0[0] = buf1[0];
    buf0[1] = buf1[1];
    buf0[2] = buf1[2];
    buf0[3] = buf1[3];
    btf_32_sse4_1_type1!(cospi[56], cospi[8], buf1[4], buf1[7], buf0[4],
                         buf0[7], cos_bit);
    btf_32_sse4_1_type1!(cospi[24], cospi[40], buf1[5], buf1[6], buf0[5],
                         buf0[6], cos_bit);
    buf0[8] = _mm_add_epi32(buf1[8], buf1[9]);
    buf0[9] = _mm_sub_epi32(buf1[8], buf1[9]);
    buf0[10] = _mm_sub_epi32(buf1[11], buf1[10]);
    buf0[11] = _mm_add_epi32(buf1[11], buf1[10]);
    buf0[12] = _mm_add_epi32(buf1[12], buf1[13]);
    buf0[13] = _mm_sub_epi32(buf1[12], buf1[13]);
    buf0[14] = _mm_sub_epi32(buf1[15], buf1[14]);
    buf0[15] = _mm_add_epi32(buf1[15], buf1[14]);
    buf0[16] = buf1[16];
    btf_32_sse4_1_type0!(-cospi[8], cospi[56], buf1[17], buf1[30],
                         buf0[17], buf0[30], cos_bit);
    btf_32_sse4_1_type0!(-cospi[56], -cospi[8], buf1[18], buf1[29],
                         buf0[18], buf0[29], cos_bit);
    buf0[19] = buf1[19];
    buf0[20] = buf1[20];
    btf_32_sse4_1_type0!(-cospi[40], cospi[24], buf1[21], buf1[26],
                         buf0[21], buf0[26], cos_bit);
    btf_32_sse4_1_type0!(-cospi[24], -cospi[40], buf1[22], buf1[25],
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
    btf_32_sse4_1_type1!(cospi[60], cospi[4], buf0[8], buf0[15], buf1[8],
                         buf1[15], cos_bit);
    btf_32_sse4_1_type1!(cospi[28], cospi[36], buf0[9], buf0[14], buf1[9],
                         buf1[14], cos_bit);
    btf_32_sse4_1_type1!(cospi[44], cospi[20], buf0[10], buf0[13],
                         buf1[10], buf1[13], cos_bit);
    btf_32_sse4_1_type1!(cospi[12], cospi[52], buf0[11], buf0[12],
                         buf1[11], buf1[12], cos_bit);
    buf1[16] = _mm_add_epi32(buf0[16], buf0[17]);
    buf1[17] = _mm_sub_epi32(buf0[16], buf0[17]);
    buf1[18] = _mm_sub_epi32(buf0[19], buf0[18]);
    buf1[19] = _mm_add_epi32(buf0[19], buf0[18]);
    buf1[20] = _mm_add_epi32(buf0[20], buf0[21]);
    buf1[21] = _mm_sub_epi32(buf0[20], buf0[21]);
    buf1[22] = _mm_sub_epi32(buf0[23], buf0[22]);
    buf1[23] = _mm_add_epi32(buf0[23], buf0[22]);
    buf1[24] = _mm_add_epi32(buf0[24], buf0[25]);
    buf1[25] = _mm_sub_epi32(buf0[24], buf0[25]);
    buf1[26] = _mm_sub_epi32(buf0[27], buf0[26]);
    buf1[27] = _mm_add_epi32(buf0[27], buf0[26]);
    buf1[28] = _mm_add_epi32(buf0[28], buf0[29]);
    buf1[29] = _mm_sub_epi32(buf0[28], buf0[29]);
    buf1[30] = _mm_sub_epi32(buf0[31], buf0[30]);
    buf1[31] = _mm_add_epi32(buf0[31], buf0[30]);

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
    btf_32_sse4_1_type1!(cospi[62], cospi[2], buf1[16], buf1[31], buf0[16],
                         buf0[31], cos_bit);
    btf_32_sse4_1_type1!(cospi[30], cospi[34], buf1[17], buf1[30],
                         buf0[17], buf0[30], cos_bit);
    btf_32_sse4_1_type1!(cospi[46], cospi[18], buf1[18], buf1[29],
                         buf0[18], buf0[29], cos_bit);
    btf_32_sse4_1_type1!(cospi[14], cospi[50], buf1[19], buf1[28],
                         buf0[19], buf0[28], cos_bit);
    btf_32_sse4_1_type1!(cospi[54], cospi[10], buf1[20], buf1[27],
                         buf0[20], buf0[27], cos_bit);
    btf_32_sse4_1_type1!(cospi[22], cospi[42], buf1[21], buf1[26],
                         buf0[21], buf0[26], cos_bit);
    btf_32_sse4_1_type1!(cospi[38], cospi[26], buf1[22], buf1[25],
                         buf0[22], buf0[25], cos_bit);
    btf_32_sse4_1_type1!(cospi[6], cospi[58], buf1[23], buf1[24], buf0[23],
                         buf0[24], cos_bit);

    // stage 9
    let mut out = [_mm_setzero_si128(); 32];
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

#[target_feature(enable = "sse4.1")]
pub unsafe fn av1_fdct32_sse4_1(
    input: *mut __m128i,
    output: *mut __m128i,
    cos_bit: i32,
    stride: i32,
) {
    // SAFETY: caller guarantees `input` has 32 initialized `__m128i` values at offsets
    // `i * stride` (`0..32`), `output` has 32 writable `__m128i` slots at offsets
    // `i * stride` (may alias `input`), and `cos_bit` is in `10..=13`.
    let mut in_arr = [_mm_setzero_si128(); 32];
    for i in 0..32 {
        in_arr[i] = *input.offset((i as i32 * stride) as isize);
    }
    let out_arr = fdct32_arr_sse4_1(&in_arr, cos_bit);
    for i in 0..32 {
        *output.offset((i as i32 * stride) as isize) = out_arr[i];
    }
}

#[inline]
#[target_feature(enable = "sse4.1")]
fn fdct64_arr_sse4_1(input: &[__m128i; 64], cos_bit: i8) -> [__m128i; 64] {
    let cospi = cospi_slice(cos_bit as i32);
    let __rounding: __m128i = _mm_set1_epi32(1 << (cos_bit as i32 - 1));

    let cospi_m32: __m128i = _mm_set1_epi32(-cospi[32]);
    let cospi_p32: __m128i = _mm_set1_epi32(cospi[32]);
    let cospi_m16: __m128i = _mm_set1_epi32(-cospi[16]);
    let cospi_p48: __m128i = _mm_set1_epi32(cospi[48]);
    let cospi_m48: __m128i = _mm_set1_epi32(-cospi[48]);
    let cospi_p16: __m128i = _mm_set1_epi32(cospi[16]);
    let cospi_m08: __m128i = _mm_set1_epi32(-cospi[8]);
    let cospi_p56: __m128i = _mm_set1_epi32(cospi[56]);
    let cospi_m56: __m128i = _mm_set1_epi32(-cospi[56]);
    let cospi_m40: __m128i = _mm_set1_epi32(-cospi[40]);
    let cospi_p24: __m128i = _mm_set1_epi32(cospi[24]);
    let cospi_m24: __m128i = _mm_set1_epi32(-cospi[24]);
    let cospi_p08: __m128i = _mm_set1_epi32(cospi[8]);
    let cospi_p40: __m128i = _mm_set1_epi32(cospi[40]);
    let cospi_p60: __m128i = _mm_set1_epi32(cospi[60]);
    let cospi_p04: __m128i = _mm_set1_epi32(cospi[4]);
    let cospi_p28: __m128i = _mm_set1_epi32(cospi[28]);
    let cospi_p36: __m128i = _mm_set1_epi32(cospi[36]);
    let cospi_p44: __m128i = _mm_set1_epi32(cospi[44]);
    let cospi_p20: __m128i = _mm_set1_epi32(cospi[20]);
    let cospi_p12: __m128i = _mm_set1_epi32(cospi[12]);
    let cospi_p52: __m128i = _mm_set1_epi32(cospi[52]);
    let cospi_m04: __m128i = _mm_set1_epi32(-cospi[4]);
    let cospi_m60: __m128i = _mm_set1_epi32(-cospi[60]);
    let cospi_m36: __m128i = _mm_set1_epi32(-cospi[36]);
    let cospi_m28: __m128i = _mm_set1_epi32(-cospi[28]);
    let cospi_m20: __m128i = _mm_set1_epi32(-cospi[20]);
    let cospi_m44: __m128i = _mm_set1_epi32(-cospi[44]);
    let cospi_m52: __m128i = _mm_set1_epi32(-cospi[52]);
    let cospi_m12: __m128i = _mm_set1_epi32(-cospi[12]);
    let cospi_p62: __m128i = _mm_set1_epi32(cospi[62]);
    let cospi_p02: __m128i = _mm_set1_epi32(cospi[2]);
    let cospi_p30: __m128i = _mm_set1_epi32(cospi[30]);
    let cospi_p34: __m128i = _mm_set1_epi32(cospi[34]);
    let cospi_p46: __m128i = _mm_set1_epi32(cospi[46]);
    let cospi_p18: __m128i = _mm_set1_epi32(cospi[18]);
    let cospi_p14: __m128i = _mm_set1_epi32(cospi[14]);
    let cospi_p50: __m128i = _mm_set1_epi32(cospi[50]);
    let cospi_p54: __m128i = _mm_set1_epi32(cospi[54]);
    let cospi_p10: __m128i = _mm_set1_epi32(cospi[10]);
    let cospi_p22: __m128i = _mm_set1_epi32(cospi[22]);
    let cospi_p42: __m128i = _mm_set1_epi32(cospi[42]);
    let cospi_p38: __m128i = _mm_set1_epi32(cospi[38]);
    let cospi_p26: __m128i = _mm_set1_epi32(cospi[26]);
    let cospi_p06: __m128i = _mm_set1_epi32(cospi[6]);
    let cospi_p58: __m128i = _mm_set1_epi32(cospi[58]);
    let cospi_p63: __m128i = _mm_set1_epi32(cospi[63]);
    let cospi_p01: __m128i = _mm_set1_epi32(cospi[1]);
    let cospi_p31: __m128i = _mm_set1_epi32(cospi[31]);
    let cospi_p33: __m128i = _mm_set1_epi32(cospi[33]);
    let cospi_p47: __m128i = _mm_set1_epi32(cospi[47]);
    let cospi_p17: __m128i = _mm_set1_epi32(cospi[17]);
    let cospi_p15: __m128i = _mm_set1_epi32(cospi[15]);
    let cospi_p49: __m128i = _mm_set1_epi32(cospi[49]);
    let cospi_p55: __m128i = _mm_set1_epi32(cospi[55]);
    let cospi_p09: __m128i = _mm_set1_epi32(cospi[9]);
    let cospi_p23: __m128i = _mm_set1_epi32(cospi[23]);
    let cospi_p41: __m128i = _mm_set1_epi32(cospi[41]);
    let cospi_p39: __m128i = _mm_set1_epi32(cospi[39]);
    let cospi_p25: __m128i = _mm_set1_epi32(cospi[25]);
    let cospi_p07: __m128i = _mm_set1_epi32(cospi[7]);
    let cospi_p57: __m128i = _mm_set1_epi32(cospi[57]);
    let cospi_p59: __m128i = _mm_set1_epi32(cospi[59]);
    let cospi_p05: __m128i = _mm_set1_epi32(cospi[5]);
    let cospi_p27: __m128i = _mm_set1_epi32(cospi[27]);
    let cospi_p37: __m128i = _mm_set1_epi32(cospi[37]);
    let cospi_p43: __m128i = _mm_set1_epi32(cospi[43]);
    let cospi_p21: __m128i = _mm_set1_epi32(cospi[21]);
    let cospi_p11: __m128i = _mm_set1_epi32(cospi[11]);
    let cospi_p53: __m128i = _mm_set1_epi32(cospi[53]);
    let cospi_p51: __m128i = _mm_set1_epi32(cospi[51]);
    let cospi_p13: __m128i = _mm_set1_epi32(cospi[13]);
    let cospi_p19: __m128i = _mm_set1_epi32(cospi[19]);
    let cospi_p45: __m128i = _mm_set1_epi32(cospi[45]);
    let cospi_p35: __m128i = _mm_set1_epi32(cospi[35]);
    let cospi_p29: __m128i = _mm_set1_epi32(cospi[29]);
    let cospi_p03: __m128i = _mm_set1_epi32(cospi[3]);
    let cospi_p61: __m128i = _mm_set1_epi32(cospi[61]);

    // stage 1
    let mut x1 = [_mm_setzero_si128(); 64];
    let mut x2 = [_mm_setzero_si128(); 64];
    for i in 0..32 {
        x1[i] = _mm_add_epi32(input[i], input[63 - i]);
        x1[63 - i] = _mm_sub_epi32(input[i], input[63 - i]);
    }

    // stage 2
    x2[0] = _mm_add_epi32(x1[0], x1[31]);
    x2[31] = _mm_sub_epi32(x1[0], x1[31]);
    x2[1] = _mm_add_epi32(x1[1], x1[30]);
    x2[30] = _mm_sub_epi32(x1[1], x1[30]);
    x2[2] = _mm_add_epi32(x1[2], x1[29]);
    x2[29] = _mm_sub_epi32(x1[2], x1[29]);
    x2[3] = _mm_add_epi32(x1[3], x1[28]);
    x2[28] = _mm_sub_epi32(x1[3], x1[28]);
    x2[4] = _mm_add_epi32(x1[4], x1[27]);
    x2[27] = _mm_sub_epi32(x1[4], x1[27]);
    x2[5] = _mm_add_epi32(x1[5], x1[26]);
    x2[26] = _mm_sub_epi32(x1[5], x1[26]);
    x2[6] = _mm_add_epi32(x1[6], x1[25]);
    x2[25] = _mm_sub_epi32(x1[6], x1[25]);
    x2[7] = _mm_add_epi32(x1[7], x1[24]);
    x2[24] = _mm_sub_epi32(x1[7], x1[24]);
    x2[8] = _mm_add_epi32(x1[8], x1[23]);
    x2[23] = _mm_sub_epi32(x1[8], x1[23]);
    x2[9] = _mm_add_epi32(x1[9], x1[22]);
    x2[22] = _mm_sub_epi32(x1[9], x1[22]);
    x2[10] = _mm_add_epi32(x1[10], x1[21]);
    x2[21] = _mm_sub_epi32(x1[10], x1[21]);
    x2[11] = _mm_add_epi32(x1[11], x1[20]);
    x2[20] = _mm_sub_epi32(x1[11], x1[20]);
    x2[12] = _mm_add_epi32(x1[12], x1[19]);
    x2[19] = _mm_sub_epi32(x1[12], x1[19]);
    x2[13] = _mm_add_epi32(x1[13], x1[18]);
    x2[18] = _mm_sub_epi32(x1[13], x1[18]);
    x2[14] = _mm_add_epi32(x1[14], x1[17]);
    x2[17] = _mm_sub_epi32(x1[14], x1[17]);
    x2[15] = _mm_add_epi32(x1[15], x1[16]);
    x2[16] = _mm_sub_epi32(x1[15], x1[16]);
    x2[32] = x1[32];
    x2[33] = x1[33];
    x2[34] = x1[34];
    x2[35] = x1[35];
    x2[36] = x1[36];
    x2[37] = x1[37];
    x2[38] = x1[38];
    x2[39] = x1[39];
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[40], x1[55], x2[40],
                             x2[55], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[41], x1[54], x2[41],
                             x2[54], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[42], x1[53], x2[42],
                             x2[53], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[43], x1[52], x2[43],
                             x2[52], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[44], x1[51], x2[44],
                             x2[51], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[45], x1[50], x2[45],
                             x2[50], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[46], x1[49], x2[46],
                             x2[49], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[47], x1[48], x2[47],
                             x2[48], __rounding, cos_bit);
    x2[56] = x1[56];
    x2[57] = x1[57];
    x2[58] = x1[58];
    x2[59] = x1[59];
    x2[60] = x1[60];
    x2[61] = x1[61];
    x2[62] = x1[62];
    x2[63] = x1[63];

    // stage 3
    x1[0] = _mm_add_epi32(x2[0], x2[15]);
    x1[15] = _mm_sub_epi32(x2[0], x2[15]);
    x1[1] = _mm_add_epi32(x2[1], x2[14]);
    x1[14] = _mm_sub_epi32(x2[1], x2[14]);
    x1[2] = _mm_add_epi32(x2[2], x2[13]);
    x1[13] = _mm_sub_epi32(x2[2], x2[13]);
    x1[3] = _mm_add_epi32(x2[3], x2[12]);
    x1[12] = _mm_sub_epi32(x2[3], x2[12]);
    x1[4] = _mm_add_epi32(x2[4], x2[11]);
    x1[11] = _mm_sub_epi32(x2[4], x2[11]);
    x1[5] = _mm_add_epi32(x2[5], x2[10]);
    x1[10] = _mm_sub_epi32(x2[5], x2[10]);
    x1[6] = _mm_add_epi32(x2[6], x2[9]);
    x1[9] = _mm_sub_epi32(x2[6], x2[9]);
    x1[7] = _mm_add_epi32(x2[7], x2[8]);
    x1[8] = _mm_sub_epi32(x2[7], x2[8]);
    x1[16] = x2[16];
    x1[17] = x2[17];
    x1[18] = x2[18];
    x1[19] = x2[19];
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x2[20], x2[27], x1[20],
                             x1[27], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x2[21], x2[26], x1[21],
                             x1[26], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x2[22], x2[25], x1[22],
                             x1[25], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x2[23], x2[24], x1[23],
                             x1[24], __rounding, cos_bit);
    x1[28] = x2[28];
    x1[29] = x2[29];
    x1[30] = x2[30];
    x1[31] = x2[31];
    x1[32] = _mm_add_epi32(x2[32], x2[47]);
    x1[47] = _mm_sub_epi32(x2[32], x2[47]);
    x1[33] = _mm_add_epi32(x2[33], x2[46]);
    x1[46] = _mm_sub_epi32(x2[33], x2[46]);
    x1[34] = _mm_add_epi32(x2[34], x2[45]);
    x1[45] = _mm_sub_epi32(x2[34], x2[45]);
    x1[35] = _mm_add_epi32(x2[35], x2[44]);
    x1[44] = _mm_sub_epi32(x2[35], x2[44]);
    x1[36] = _mm_add_epi32(x2[36], x2[43]);
    x1[43] = _mm_sub_epi32(x2[36], x2[43]);
    x1[37] = _mm_add_epi32(x2[37], x2[42]);
    x1[42] = _mm_sub_epi32(x2[37], x2[42]);
    x1[38] = _mm_add_epi32(x2[38], x2[41]);
    x1[41] = _mm_sub_epi32(x2[38], x2[41]);
    x1[39] = _mm_add_epi32(x2[39], x2[40]);
    x1[40] = _mm_sub_epi32(x2[39], x2[40]);
    x1[48] = _mm_sub_epi32(x2[63], x2[48]);
    x1[63] = _mm_add_epi32(x2[63], x2[48]);
    x1[49] = _mm_sub_epi32(x2[62], x2[49]);
    x1[62] = _mm_add_epi32(x2[62], x2[49]);
    x1[50] = _mm_sub_epi32(x2[61], x2[50]);
    x1[61] = _mm_add_epi32(x2[61], x2[50]);
    x1[51] = _mm_sub_epi32(x2[60], x2[51]);
    x1[60] = _mm_add_epi32(x2[60], x2[51]);
    x1[52] = _mm_sub_epi32(x2[59], x2[52]);
    x1[59] = _mm_add_epi32(x2[59], x2[52]);
    x1[53] = _mm_sub_epi32(x2[58], x2[53]);
    x1[58] = _mm_add_epi32(x2[58], x2[53]);
    x1[54] = _mm_sub_epi32(x2[57], x2[54]);
    x1[57] = _mm_add_epi32(x2[57], x2[54]);
    x1[55] = _mm_sub_epi32(x2[56], x2[55]);
    x1[56] = _mm_add_epi32(x2[56], x2[55]);

    // stage 4
    x2[0] = _mm_add_epi32(x1[0], x1[7]);
    x2[7] = _mm_sub_epi32(x1[0], x1[7]);
    x2[1] = _mm_add_epi32(x1[1], x1[6]);
    x2[6] = _mm_sub_epi32(x1[1], x1[6]);
    x2[2] = _mm_add_epi32(x1[2], x1[5]);
    x2[5] = _mm_sub_epi32(x1[2], x1[5]);
    x2[3] = _mm_add_epi32(x1[3], x1[4]);
    x2[4] = _mm_sub_epi32(x1[3], x1[4]);
    x2[8] = x1[8];
    x2[9] = x1[9];
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[10], x1[13], x2[10],
                             x2[13], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x1[11], x1[12], x2[11],
                             x2[12], __rounding, cos_bit);
    x2[14] = x1[14];
    x2[15] = x1[15];
    x2[16] = _mm_add_epi32(x1[16], x1[23]);
    x2[23] = _mm_sub_epi32(x1[16], x1[23]);
    x2[17] = _mm_add_epi32(x1[17], x1[22]);
    x2[22] = _mm_sub_epi32(x1[17], x1[22]);
    x2[18] = _mm_add_epi32(x1[18], x1[21]);
    x2[21] = _mm_sub_epi32(x1[18], x1[21]);
    x2[19] = _mm_add_epi32(x1[19], x1[20]);
    x2[20] = _mm_sub_epi32(x1[19], x1[20]);
    x2[24] = _mm_sub_epi32(x1[31], x1[24]);
    x2[31] = _mm_add_epi32(x1[31], x1[24]);
    x2[25] = _mm_sub_epi32(x1[30], x1[25]);
    x2[30] = _mm_add_epi32(x1[30], x1[25]);
    x2[26] = _mm_sub_epi32(x1[29], x1[26]);
    x2[29] = _mm_add_epi32(x1[29], x1[26]);
    x2[27] = _mm_sub_epi32(x1[28], x1[27]);
    x2[28] = _mm_add_epi32(x1[28], x1[27]);
    x2[32] = x1[32];
    x2[33] = x1[33];
    x2[34] = x1[34];
    x2[35] = x1[35];
    btf_32_type0_sse4_1_new!(cospi_m16, cospi_p48, x1[36], x1[59], x2[36],
                             x2[59], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m16, cospi_p48, x1[37], x1[58], x2[37],
                             x2[58], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m16, cospi_p48, x1[38], x1[57], x2[38],
                             x2[57], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m16, cospi_p48, x1[39], x1[56], x2[39],
                             x2[56], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m48, cospi_m16, x1[40], x1[55], x2[40],
                             x2[55], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m48, cospi_m16, x1[41], x1[54], x2[41],
                             x2[54], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m48, cospi_m16, x1[42], x1[53], x2[42],
                             x2[53], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m48, cospi_m16, x1[43], x1[52], x2[43],
                             x2[52], __rounding, cos_bit);
    x2[44] = x1[44];
    x2[45] = x1[45];
    x2[46] = x1[46];
    x2[47] = x1[47];
    x2[48] = x1[48];
    x2[49] = x1[49];
    x2[50] = x1[50];
    x2[51] = x1[51];
    x2[60] = x1[60];
    x2[61] = x1[61];
    x2[62] = x1[62];
    x2[63] = x1[63];

    // stage 5
    x1[0] = _mm_add_epi32(x2[0], x2[3]);
    x1[3] = _mm_sub_epi32(x2[0], x2[3]);
    x1[1] = _mm_add_epi32(x2[1], x2[2]);
    x1[2] = _mm_sub_epi32(x2[1], x2[2]);
    x1[4] = x2[4];
    btf_32_type0_sse4_1_new!(cospi_m32, cospi_p32, x2[5], x2[6], x1[5], x1[6],
                             __rounding, cos_bit);
    x1[7] = x2[7];
    x1[8] = _mm_add_epi32(x2[8], x2[11]);
    x1[11] = _mm_sub_epi32(x2[8], x2[11]);
    x1[9] = _mm_add_epi32(x2[9], x2[10]);
    x1[10] = _mm_sub_epi32(x2[9], x2[10]);
    x1[12] = _mm_sub_epi32(x2[15], x2[12]);
    x1[15] = _mm_add_epi32(x2[15], x2[12]);
    x1[13] = _mm_sub_epi32(x2[14], x2[13]);
    x1[14] = _mm_add_epi32(x2[14], x2[13]);
    x1[16] = x2[16];
    x1[17] = x2[17];
    btf_32_type0_sse4_1_new!(cospi_m16, cospi_p48, x2[18], x2[29], x1[18],
                             x1[29], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m16, cospi_p48, x2[19], x2[28], x1[19],
                             x1[28], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m48, cospi_m16, x2[20], x2[27], x1[20],
                             x1[27], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m48, cospi_m16, x2[21], x2[26], x1[21],
                             x1[26], __rounding, cos_bit);
    x1[22] = x2[22];
    x1[23] = x2[23];
    x1[24] = x2[24];
    x1[25] = x2[25];
    x1[30] = x2[30];
    x1[31] = x2[31];
    x1[32] = _mm_add_epi32(x2[32], x2[39]);
    x1[39] = _mm_sub_epi32(x2[32], x2[39]);
    x1[33] = _mm_add_epi32(x2[33], x2[38]);
    x1[38] = _mm_sub_epi32(x2[33], x2[38]);
    x1[34] = _mm_add_epi32(x2[34], x2[37]);
    x1[37] = _mm_sub_epi32(x2[34], x2[37]);
    x1[35] = _mm_add_epi32(x2[35], x2[36]);
    x1[36] = _mm_sub_epi32(x2[35], x2[36]);
    x1[40] = _mm_sub_epi32(x2[47], x2[40]);
    x1[47] = _mm_add_epi32(x2[47], x2[40]);
    x1[41] = _mm_sub_epi32(x2[46], x2[41]);
    x1[46] = _mm_add_epi32(x2[46], x2[41]);
    x1[42] = _mm_sub_epi32(x2[45], x2[42]);
    x1[45] = _mm_add_epi32(x2[45], x2[42]);
    x1[43] = _mm_sub_epi32(x2[44], x2[43]);
    x1[44] = _mm_add_epi32(x2[44], x2[43]);
    x1[48] = _mm_add_epi32(x2[48], x2[55]);
    x1[55] = _mm_sub_epi32(x2[48], x2[55]);
    x1[49] = _mm_add_epi32(x2[49], x2[54]);
    x1[54] = _mm_sub_epi32(x2[49], x2[54]);
    x1[50] = _mm_add_epi32(x2[50], x2[53]);
    x1[53] = _mm_sub_epi32(x2[50], x2[53]);
    x1[51] = _mm_add_epi32(x2[51], x2[52]);
    x1[52] = _mm_sub_epi32(x2[51], x2[52]);
    x1[56] = _mm_sub_epi32(x2[63], x2[56]);
    x1[63] = _mm_add_epi32(x2[63], x2[56]);
    x1[57] = _mm_sub_epi32(x2[62], x2[57]);
    x1[62] = _mm_add_epi32(x2[62], x2[57]);
    x1[58] = _mm_sub_epi32(x2[61], x2[58]);
    x1[61] = _mm_add_epi32(x2[61], x2[58]);
    x1[59] = _mm_sub_epi32(x2[60], x2[59]);
    x1[60] = _mm_add_epi32(x2[60], x2[59]);

    // stage 6
    btf_32_type0_sse4_1_new!(cospi_p32, cospi_p32, x1[0], x1[1], x2[0], x2[1],
                             __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p48, cospi_p16, x1[2], x1[3], x2[2], x2[3],
                             __rounding, cos_bit);
    x2[4] = _mm_add_epi32(x1[4], x1[5]);
    x2[5] = _mm_sub_epi32(x1[4], x1[5]);
    x2[6] = _mm_sub_epi32(x1[7], x1[6]);
    x2[7] = _mm_add_epi32(x1[7], x1[6]);
    x2[8] = x1[8];
    btf_32_type0_sse4_1_new!(cospi_m16, cospi_p48, x1[9], x1[14], x2[9], x2[14],
                             __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m48, cospi_m16, x1[10], x1[13], x2[10],
                             x2[13], __rounding, cos_bit);
    x2[11] = x1[11];
    x2[12] = x1[12];
    x2[15] = x1[15];
    x2[16] = _mm_add_epi32(x1[16], x1[19]);
    x2[19] = _mm_sub_epi32(x1[16], x1[19]);
    x2[17] = _mm_add_epi32(x1[17], x1[18]);
    x2[18] = _mm_sub_epi32(x1[17], x1[18]);
    x2[20] = _mm_sub_epi32(x1[23], x1[20]);
    x2[23] = _mm_add_epi32(x1[23], x1[20]);
    x2[21] = _mm_sub_epi32(x1[22], x1[21]);
    x2[22] = _mm_add_epi32(x1[22], x1[21]);
    x2[24] = _mm_add_epi32(x1[24], x1[27]);
    x2[27] = _mm_sub_epi32(x1[24], x1[27]);
    x2[25] = _mm_add_epi32(x1[25], x1[26]);
    x2[26] = _mm_sub_epi32(x1[25], x1[26]);
    x2[28] = _mm_sub_epi32(x1[31], x1[28]);
    x2[31] = _mm_add_epi32(x1[31], x1[28]);
    x2[29] = _mm_sub_epi32(x1[30], x1[29]);
    x2[30] = _mm_add_epi32(x1[30], x1[29]);
    x2[32] = x1[32];
    x2[33] = x1[33];
    btf_32_type0_sse4_1_new!(cospi_m08, cospi_p56, x1[34], x1[61], x2[34],
                             x2[61], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m08, cospi_p56, x1[35], x1[60], x2[35],
                             x2[60], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m56, cospi_m08, x1[36], x1[59], x2[36],
                             x2[59], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m56, cospi_m08, x1[37], x1[58], x2[37],
                             x2[58], __rounding, cos_bit);
    x2[38] = x1[38];
    x2[39] = x1[39];
    x2[40] = x1[40];
    x2[41] = x1[41];
    btf_32_type0_sse4_1_new!(cospi_m40, cospi_p24, x1[42], x1[53], x2[42],
                             x2[53], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m40, cospi_p24, x1[43], x1[52], x2[43],
                             x2[52], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m24, cospi_m40, x1[44], x1[51], x2[44],
                             x2[51], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m24, cospi_m40, x1[45], x1[50], x2[45],
                             x2[50], __rounding, cos_bit);
    x2[46] = x1[46];
    x2[47] = x1[47];
    x2[48] = x1[48];
    x2[49] = x1[49];
    x2[54] = x1[54];
    x2[55] = x1[55];
    x2[56] = x1[56];
    x2[57] = x1[57];
    x2[62] = x1[62];
    x2[63] = x1[63];

    // stage 7
    x1[0] = x2[0];
    x1[1] = x2[1];
    x1[2] = x2[2];
    x1[3] = x2[3];
    btf_32_type1_sse4_1_new!(cospi_p56, cospi_p08, x2[4], x2[7], x1[4], x1[7],
                             __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p24, cospi_p40, x2[5], x2[6], x1[5], x1[6],
                             __rounding, cos_bit);
    x1[8] = _mm_add_epi32(x2[8], x2[9]);
    x1[9] = _mm_sub_epi32(x2[8], x2[9]);
    x1[10] = _mm_sub_epi32(x2[11], x2[10]);
    x1[11] = _mm_add_epi32(x2[11], x2[10]);
    x1[12] = _mm_add_epi32(x2[12], x2[13]);
    x1[13] = _mm_sub_epi32(x2[12], x2[13]);
    x1[14] = _mm_sub_epi32(x2[15], x2[14]);
    x1[15] = _mm_add_epi32(x2[15], x2[14]);
    x1[16] = x2[16];
    btf_32_type0_sse4_1_new!(cospi_m08, cospi_p56, x2[17], x2[30], x1[17],
                             x1[30], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m56, cospi_m08, x2[18], x2[29], x1[18],
                             x1[29], __rounding, cos_bit);
    x1[19] = x2[19];
    x1[20] = x2[20];
    btf_32_type0_sse4_1_new!(cospi_m40, cospi_p24, x2[21], x2[26], x1[21],
                             x1[26], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m24, cospi_m40, x2[22], x2[25], x1[22],
                             x1[25], __rounding, cos_bit);
    x1[23] = x2[23];
    x1[24] = x2[24];
    x1[27] = x2[27];
    x1[28] = x2[28];
    x1[31] = x2[31];
    x1[32] = _mm_add_epi32(x2[32], x2[35]);
    x1[35] = _mm_sub_epi32(x2[32], x2[35]);
    x1[33] = _mm_add_epi32(x2[33], x2[34]);
    x1[34] = _mm_sub_epi32(x2[33], x2[34]);
    x1[36] = _mm_sub_epi32(x2[39], x2[36]);
    x1[39] = _mm_add_epi32(x2[39], x2[36]);
    x1[37] = _mm_sub_epi32(x2[38], x2[37]);
    x1[38] = _mm_add_epi32(x2[38], x2[37]);
    x1[40] = _mm_add_epi32(x2[40], x2[43]);
    x1[43] = _mm_sub_epi32(x2[40], x2[43]);
    x1[41] = _mm_add_epi32(x2[41], x2[42]);
    x1[42] = _mm_sub_epi32(x2[41], x2[42]);
    x1[44] = _mm_sub_epi32(x2[47], x2[44]);
    x1[47] = _mm_add_epi32(x2[47], x2[44]);
    x1[45] = _mm_sub_epi32(x2[46], x2[45]);
    x1[46] = _mm_add_epi32(x2[46], x2[45]);
    x1[48] = _mm_add_epi32(x2[48], x2[51]);
    x1[51] = _mm_sub_epi32(x2[48], x2[51]);
    x1[49] = _mm_add_epi32(x2[49], x2[50]);
    x1[50] = _mm_sub_epi32(x2[49], x2[50]);
    x1[52] = _mm_sub_epi32(x2[55], x2[52]);
    x1[55] = _mm_add_epi32(x2[55], x2[52]);
    x1[53] = _mm_sub_epi32(x2[54], x2[53]);
    x1[54] = _mm_add_epi32(x2[54], x2[53]);
    x1[56] = _mm_add_epi32(x2[56], x2[59]);
    x1[59] = _mm_sub_epi32(x2[56], x2[59]);
    x1[57] = _mm_add_epi32(x2[57], x2[58]);
    x1[58] = _mm_sub_epi32(x2[57], x2[58]);
    x1[60] = _mm_sub_epi32(x2[63], x2[60]);
    x1[63] = _mm_add_epi32(x2[63], x2[60]);
    x1[61] = _mm_sub_epi32(x2[62], x2[61]);
    x1[62] = _mm_add_epi32(x2[62], x2[61]);

    // stage 8
    x2[0] = x1[0];
    x2[1] = x1[1];
    x2[2] = x1[2];
    x2[3] = x1[3];
    x2[4] = x1[4];
    x2[5] = x1[5];
    x2[6] = x1[6];
    x2[7] = x1[7];
    btf_32_type1_sse4_1_new!(cospi_p60, cospi_p04, x1[8], x1[15], x2[8], x2[15],
                             __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p28, cospi_p36, x1[9], x1[14], x2[9], x2[14],
                             __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p44, cospi_p20, x1[10], x1[13], x2[10],
                             x2[13], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p12, cospi_p52, x1[11], x1[12], x2[11],
                             x2[12], __rounding, cos_bit);
    x2[16] = _mm_add_epi32(x1[16], x1[17]);
    x2[17] = _mm_sub_epi32(x1[16], x1[17]);
    x2[18] = _mm_sub_epi32(x1[19], x1[18]);
    x2[19] = _mm_add_epi32(x1[19], x1[18]);
    x2[20] = _mm_add_epi32(x1[20], x1[21]);
    x2[21] = _mm_sub_epi32(x1[20], x1[21]);
    x2[22] = _mm_sub_epi32(x1[23], x1[22]);
    x2[23] = _mm_add_epi32(x1[23], x1[22]);
    x2[24] = _mm_add_epi32(x1[24], x1[25]);
    x2[25] = _mm_sub_epi32(x1[24], x1[25]);
    x2[26] = _mm_sub_epi32(x1[27], x1[26]);
    x2[27] = _mm_add_epi32(x1[27], x1[26]);
    x2[28] = _mm_add_epi32(x1[28], x1[29]);
    x2[29] = _mm_sub_epi32(x1[28], x1[29]);
    x2[30] = _mm_sub_epi32(x1[31], x1[30]);
    x2[31] = _mm_add_epi32(x1[31], x1[30]);
    x2[32] = x1[32];
    btf_32_type0_sse4_1_new!(cospi_m04, cospi_p60, x1[33], x1[62], x2[33],
                             x2[62], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m60, cospi_m04, x1[34], x1[61], x2[34],
                             x2[61], __rounding, cos_bit);
    x2[35] = x1[35];
    x2[36] = x1[36];
    btf_32_type0_sse4_1_new!(cospi_m36, cospi_p28, x1[37], x1[58], x2[37],
                             x2[58], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m28, cospi_m36, x1[38], x1[57], x2[38],
                             x2[57], __rounding, cos_bit);
    x2[39] = x1[39];
    x2[40] = x1[40];
    btf_32_type0_sse4_1_new!(cospi_m20, cospi_p44, x1[41], x1[54], x2[41],
                             x2[54], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m44, cospi_m20, x1[42], x1[53], x2[42],
                             x2[53], __rounding, cos_bit);
    x2[43] = x1[43];
    x2[44] = x1[44];
    btf_32_type0_sse4_1_new!(cospi_m52, cospi_p12, x1[45], x1[50], x2[45],
                             x2[50], __rounding, cos_bit);
    btf_32_type0_sse4_1_new!(cospi_m12, cospi_m52, x1[46], x1[49], x2[46],
                             x2[49], __rounding, cos_bit);
    x2[47] = x1[47];
    x2[48] = x1[48];
    x2[51] = x1[51];
    x2[52] = x1[52];
    x2[55] = x1[55];
    x2[56] = x1[56];
    x2[59] = x1[59];
    x2[60] = x1[60];
    x2[63] = x1[63];

    // stage 9
    x1[0] = x2[0];
    x1[1] = x2[1];
    x1[2] = x2[2];
    x1[3] = x2[3];
    x1[4] = x2[4];
    x1[5] = x2[5];
    x1[6] = x2[6];
    x1[7] = x2[7];
    x1[8] = x2[8];
    x1[9] = x2[9];
    x1[10] = x2[10];
    x1[11] = x2[11];
    x1[12] = x2[12];
    x1[13] = x2[13];
    x1[14] = x2[14];
    x1[15] = x2[15];
    btf_32_type1_sse4_1_new!(cospi_p62, cospi_p02, x2[16], x2[31], x1[16],
                             x1[31], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p30, cospi_p34, x2[17], x2[30], x1[17],
                             x1[30], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p46, cospi_p18, x2[18], x2[29], x1[18],
                             x1[29], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p14, cospi_p50, x2[19], x2[28], x1[19],
                             x1[28], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p54, cospi_p10, x2[20], x2[27], x1[20],
                             x1[27], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p22, cospi_p42, x2[21], x2[26], x1[21],
                             x1[26], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p38, cospi_p26, x2[22], x2[25], x1[22],
                             x1[25], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p06, cospi_p58, x2[23], x2[24], x1[23],
                             x1[24], __rounding, cos_bit);
    x1[32] = _mm_add_epi32(x2[32], x2[33]);
    x1[33] = _mm_sub_epi32(x2[32], x2[33]);
    x1[34] = _mm_sub_epi32(x2[35], x2[34]);
    x1[35] = _mm_add_epi32(x2[35], x2[34]);
    x1[36] = _mm_add_epi32(x2[36], x2[37]);
    x1[37] = _mm_sub_epi32(x2[36], x2[37]);
    x1[38] = _mm_sub_epi32(x2[39], x2[38]);
    x1[39] = _mm_add_epi32(x2[39], x2[38]);
    x1[40] = _mm_add_epi32(x2[40], x2[41]);
    x1[41] = _mm_sub_epi32(x2[40], x2[41]);
    x1[42] = _mm_sub_epi32(x2[43], x2[42]);
    x1[43] = _mm_add_epi32(x2[43], x2[42]);
    x1[44] = _mm_add_epi32(x2[44], x2[45]);
    x1[45] = _mm_sub_epi32(x2[44], x2[45]);
    x1[46] = _mm_sub_epi32(x2[47], x2[46]);
    x1[47] = _mm_add_epi32(x2[47], x2[46]);
    x1[48] = _mm_add_epi32(x2[48], x2[49]);
    x1[49] = _mm_sub_epi32(x2[48], x2[49]);
    x1[50] = _mm_sub_epi32(x2[51], x2[50]);
    x1[51] = _mm_add_epi32(x2[51], x2[50]);
    x1[52] = _mm_add_epi32(x2[52], x2[53]);
    x1[53] = _mm_sub_epi32(x2[52], x2[53]);
    x1[54] = _mm_sub_epi32(x2[55], x2[54]);
    x1[55] = _mm_add_epi32(x2[55], x2[54]);
    x1[56] = _mm_add_epi32(x2[56], x2[57]);
    x1[57] = _mm_sub_epi32(x2[56], x2[57]);
    x1[58] = _mm_sub_epi32(x2[59], x2[58]);
    x1[59] = _mm_add_epi32(x2[59], x2[58]);
    x1[60] = _mm_add_epi32(x2[60], x2[61]);
    x1[61] = _mm_sub_epi32(x2[60], x2[61]);
    x1[62] = _mm_sub_epi32(x2[63], x2[62]);
    x1[63] = _mm_add_epi32(x2[63], x2[62]);

    // stage 10
    x2[0] = x1[0];
    x2[1] = x1[1];
    x2[2] = x1[2];
    x2[3] = x1[3];
    x2[4] = x1[4];
    x2[5] = x1[5];
    x2[6] = x1[6];
    x2[7] = x1[7];
    x2[8] = x1[8];
    x2[9] = x1[9];
    x2[10] = x1[10];
    x2[11] = x1[11];
    x2[12] = x1[12];
    x2[13] = x1[13];
    x2[14] = x1[14];
    x2[15] = x1[15];
    x2[16] = x1[16];
    x2[17] = x1[17];
    x2[18] = x1[18];
    x2[19] = x1[19];
    x2[20] = x1[20];
    x2[21] = x1[21];
    x2[22] = x1[22];
    x2[23] = x1[23];
    x2[24] = x1[24];
    x2[25] = x1[25];
    x2[26] = x1[26];
    x2[27] = x1[27];
    x2[28] = x1[28];
    x2[29] = x1[29];
    x2[30] = x1[30];
    x2[31] = x1[31];
    btf_32_type1_sse4_1_new!(cospi_p63, cospi_p01, x1[32], x1[63], x2[32],
                             x2[63], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p31, cospi_p33, x1[33], x1[62], x2[33],
                             x2[62], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p47, cospi_p17, x1[34], x1[61], x2[34],
                             x2[61], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p15, cospi_p49, x1[35], x1[60], x2[35],
                             x2[60], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p55, cospi_p09, x1[36], x1[59], x2[36],
                             x2[59], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p23, cospi_p41, x1[37], x1[58], x2[37],
                             x2[58], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p39, cospi_p25, x1[38], x1[57], x2[38],
                             x2[57], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p07, cospi_p57, x1[39], x1[56], x2[39],
                             x2[56], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p59, cospi_p05, x1[40], x1[55], x2[40],
                             x2[55], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p27, cospi_p37, x1[41], x1[54], x2[41],
                             x2[54], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p43, cospi_p21, x1[42], x1[53], x2[42],
                             x2[53], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p11, cospi_p53, x1[43], x1[52], x2[43],
                             x2[52], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p51, cospi_p13, x1[44], x1[51], x2[44],
                             x2[51], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p19, cospi_p45, x1[45], x1[50], x2[45],
                             x2[50], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p35, cospi_p29, x1[46], x1[49], x2[46],
                             x2[49], __rounding, cos_bit);
    btf_32_type1_sse4_1_new!(cospi_p03, cospi_p61, x1[47], x1[48], x2[47],
                             x2[48], __rounding, cos_bit);

    // stage 11
    let mut out = [_mm_setzero_si128(); 64];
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

#[target_feature(enable = "sse4.1")]
pub unsafe fn av1_fdct64_sse4_1(
    input: *mut __m128i,
    output: *mut __m128i,
    cos_bit: i8,
    instride: i32,
    outstride: i32,
) {
    // SAFETY: caller guarantees `input` has 64 initialized `__m128i` values at offsets
    // `i * instride` (`0..64`), `output` has 64 writable `__m128i` slots at offsets
    // `i * outstride` (may alias `input`), and `cos_bit` is in `10..=13`.
    let mut in_arr = [_mm_setzero_si128(); 64];
    for i in 0..64 {
        in_arr[i] = *input.offset((i as i32 * instride) as isize);
    }
    let out_arr = fdct64_arr_sse4_1(&in_arr, cos_bit);
    for i in 0..64 {
        *output.offset((i as i32 * outstride) as isize) = out_arr[i];
    }
}

#[target_feature(enable = "sse4.1")]
pub unsafe fn av1_idtx32_sse4_1(
    input: *mut __m128i,
    output: *mut __m128i,
    cos_bit: i32,
    col_num: i32,
) {
    // SAFETY: caller guarantees `input` has 32 initialized `__m128i` values at offsets
    // `i * col_num` (`0..32`) and `output` has 32 writable `__m128i` slots at offsets
    // `i * col_num` (may alias `input`, as each lane is read before its slot is written).
    let _ = cos_bit;
    for i in 0..32 {
        let off = (i * col_num) as isize;
        *output.offset(off) = _mm_slli_epi32::<2>(*input.offset(off));
    }
}
