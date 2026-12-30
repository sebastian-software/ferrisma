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

// Ported from upstream/aom/av1/encoder/av1_fwd_txfm1d.c.

use crate::av1::common::av1_txfm::{
    cospi_slice, half_btf, range_check_value, round_shift, sinpi_slice, NewSqrt2,
};
use crate::platform::c_assert;
use crate::types::NewSqrt2Bits;

pub(crate) fn fdct4(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 4] = input[..4].try_into().unwrap();
    let output: &mut [i32; 4] = (&mut output[..4]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 4];
    // Stage 1
    output[0] = input[0] + input[3];
    output[1] = input[1] + input[2];
    output[2] = -input[2] + input[1];
    output[3] = -input[3] + input[0];
    // Stage 2
    step[0] = half_btf(cospi[32], output[0], cospi[32], output[1], bit);
    step[1] = half_btf(-cospi[32], output[1], cospi[32], output[0], bit);
    step[2] = half_btf(cospi[48], output[2], cospi[16], output[3], bit);
    step[3] = half_btf(cospi[48], output[3], -cospi[16], output[2], bit);
    // Stage 3
    output[0] = step[0];
    output[1] = step[2];
    output[2] = step[1];
    output[3] = step[3];
}

pub(crate) fn fdct8(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 8] = input[..8].try_into().unwrap();
    let output: &mut [i32; 8] = (&mut output[..8]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 8];
    // Stage 1
    output[0] = input[0] + input[7];
    output[1] = input[1] + input[6];
    output[2] = input[2] + input[5];
    output[3] = input[3] + input[4];
    output[4] = -input[4] + input[3];
    output[5] = -input[5] + input[2];
    output[6] = -input[6] + input[1];
    output[7] = -input[7] + input[0];
    // Stage 2
    step[0] = output[0] + output[3];
    step[1] = output[1] + output[2];
    step[2] = -output[2] + output[1];
    step[3] = -output[3] + output[0];
    step[4] = output[4];
    step[5] = half_btf(-cospi[32], output[5], cospi[32], output[6], bit);
    step[6] = half_btf(cospi[32], output[6], cospi[32], output[5], bit);
    step[7] = output[7];
    // Stage 3
    output[0] = half_btf(cospi[32], step[0], cospi[32], step[1], bit);
    output[1] = half_btf(-cospi[32], step[1], cospi[32], step[0], bit);
    output[2] = half_btf(cospi[48], step[2], cospi[16], step[3], bit);
    output[3] = half_btf(cospi[48], step[3], -cospi[16], step[2], bit);
    output[4] = step[4] + step[5];
    output[5] = -step[5] + step[4];
    output[6] = -step[6] + step[7];
    output[7] = step[7] + step[6];
    // Stage 4
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = half_btf(cospi[56], output[4], cospi[8], output[7], bit);
    step[5] = half_btf(cospi[24], output[5], cospi[40], output[6], bit);
    step[6] = half_btf(cospi[24], output[6], -cospi[40], output[5], bit);
    step[7] = half_btf(cospi[56], output[7], -cospi[8], output[4], bit);
    // Stage 5
    output[0] = step[0];
    output[1] = step[4];
    output[2] = step[2];
    output[3] = step[6];
    output[4] = step[1];
    output[5] = step[5];
    output[6] = step[3];
    output[7] = step[7];
}

pub(crate) fn fdct16(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 16] = input[..16].try_into().unwrap();
    let output: &mut [i32; 16] = (&mut output[..16]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 16];
    // Stage 1
    output[0] = input[0] + input[15];
    output[1] = input[1] + input[14];
    output[2] = input[2] + input[13];
    output[3] = input[3] + input[12];
    output[4] = input[4] + input[11];
    output[5] = input[5] + input[10];
    output[6] = input[6] + input[9];
    output[7] = input[7] + input[8];
    output[8] = -input[8] + input[7];
    output[9] = -input[9] + input[6];
    output[10] = -input[10] + input[5];
    output[11] = -input[11] + input[4];
    output[12] = -input[12] + input[3];
    output[13] = -input[13] + input[2];
    output[14] = -input[14] + input[1];
    output[15] = -input[15] + input[0];
    // Stage 2
    step[0] = output[0] + output[7];
    step[1] = output[1] + output[6];
    step[2] = output[2] + output[5];
    step[3] = output[3] + output[4];
    step[4] = -output[4] + output[3];
    step[5] = -output[5] + output[2];
    step[6] = -output[6] + output[1];
    step[7] = -output[7] + output[0];
    step[8] = output[8];
    step[9] = output[9];
    step[10] = half_btf(-cospi[32], output[10], cospi[32], output[13], bit);
    step[11] = half_btf(-cospi[32], output[11], cospi[32], output[12], bit);
    step[12] = half_btf(cospi[32], output[12], cospi[32], output[11], bit);
    step[13] = half_btf(cospi[32], output[13], cospi[32], output[10], bit);
    step[14] = output[14];
    step[15] = output[15];
    // Stage 3
    output[0] = step[0] + step[3];
    output[1] = step[1] + step[2];
    output[2] = -step[2] + step[1];
    output[3] = -step[3] + step[0];
    output[4] = step[4];
    output[5] = half_btf(-cospi[32], step[5], cospi[32], step[6], bit);
    output[6] = half_btf(cospi[32], step[6], cospi[32], step[5], bit);
    output[7] = step[7];
    output[8] = step[8] + step[11];
    output[9] = step[9] + step[10];
    output[10] = -step[10] + step[9];
    output[11] = -step[11] + step[8];
    output[12] = -step[12] + step[15];
    output[13] = -step[13] + step[14];
    output[14] = step[14] + step[13];
    output[15] = step[15] + step[12];
    // Stage 4
    step[0] = half_btf(cospi[32], output[0], cospi[32], output[1], bit);
    step[1] = half_btf(-cospi[32], output[1], cospi[32], output[0], bit);
    step[2] = half_btf(cospi[48], output[2], cospi[16], output[3], bit);
    step[3] = half_btf(cospi[48], output[3], -cospi[16], output[2], bit);
    step[4] = output[4] + output[5];
    step[5] = -output[5] + output[4];
    step[6] = -output[6] + output[7];
    step[7] = output[7] + output[6];
    step[8] = output[8];
    step[9] = half_btf(-cospi[16], output[9], cospi[48], output[14], bit);
    step[10] = half_btf(-cospi[48], output[10], -cospi[16], output[13], bit);
    step[11] = output[11];
    step[12] = output[12];
    step[13] = half_btf(cospi[48], output[13], -cospi[16], output[10], bit);
    step[14] = half_btf(cospi[16], output[14], cospi[48], output[9], bit);
    step[15] = output[15];
    // Stage 5
    output[0] = step[0];
    output[1] = step[1];
    output[2] = step[2];
    output[3] = step[3];
    output[4] = half_btf(cospi[56], step[4], cospi[8], step[7], bit);
    output[5] = half_btf(cospi[24], step[5], cospi[40], step[6], bit);
    output[6] = half_btf(cospi[24], step[6], -cospi[40], step[5], bit);
    output[7] = half_btf(cospi[56], step[7], -cospi[8], step[4], bit);
    output[8] = step[8] + step[9];
    output[9] = -step[9] + step[8];
    output[10] = -step[10] + step[11];
    output[11] = step[11] + step[10];
    output[12] = step[12] + step[13];
    output[13] = -step[13] + step[12];
    output[14] = -step[14] + step[15];
    output[15] = step[15] + step[14];
    // Stage 6
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = output[4];
    step[5] = output[5];
    step[6] = output[6];
    step[7] = output[7];
    step[8] = half_btf(cospi[60], output[8], cospi[4], output[15], bit);
    step[9] = half_btf(cospi[28], output[9], cospi[36], output[14], bit);
    step[10] = half_btf(cospi[44], output[10], cospi[20], output[13], bit);
    step[11] = half_btf(cospi[12], output[11], cospi[52], output[12], bit);
    step[12] = half_btf(cospi[12], output[12], -cospi[52], output[11], bit);
    step[13] = half_btf(cospi[44], output[13], -cospi[20], output[10], bit);
    step[14] = half_btf(cospi[28], output[14], -cospi[36], output[9], bit);
    step[15] = half_btf(cospi[60], output[15], -cospi[4], output[8], bit);
    // Stage 7
    output[0] = step[0];
    output[1] = step[8];
    output[2] = step[4];
    output[3] = step[12];
    output[4] = step[2];
    output[5] = step[10];
    output[6] = step[6];
    output[7] = step[14];
    output[8] = step[1];
    output[9] = step[9];
    output[10] = step[5];
    output[11] = step[13];
    output[12] = step[3];
    output[13] = step[11];
    output[14] = step[7];
    output[15] = step[15];
}

pub(crate) fn fdct32(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 32] = input[..32].try_into().unwrap();
    let output: &mut [i32; 32] = (&mut output[..32]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 32];
    // Stage 1
    output[0] = input[0] + input[31];
    output[1] = input[1] + input[30];
    output[2] = input[2] + input[29];
    output[3] = input[3] + input[28];
    output[4] = input[4] + input[27];
    output[5] = input[5] + input[26];
    output[6] = input[6] + input[25];
    output[7] = input[7] + input[24];
    output[8] = input[8] + input[23];
    output[9] = input[9] + input[22];
    output[10] = input[10] + input[21];
    output[11] = input[11] + input[20];
    output[12] = input[12] + input[19];
    output[13] = input[13] + input[18];
    output[14] = input[14] + input[17];
    output[15] = input[15] + input[16];
    output[16] = -input[16] + input[15];
    output[17] = -input[17] + input[14];
    output[18] = -input[18] + input[13];
    output[19] = -input[19] + input[12];
    output[20] = -input[20] + input[11];
    output[21] = -input[21] + input[10];
    output[22] = -input[22] + input[9];
    output[23] = -input[23] + input[8];
    output[24] = -input[24] + input[7];
    output[25] = -input[25] + input[6];
    output[26] = -input[26] + input[5];
    output[27] = -input[27] + input[4];
    output[28] = -input[28] + input[3];
    output[29] = -input[29] + input[2];
    output[30] = -input[30] + input[1];
    output[31] = -input[31] + input[0];
    // Stage 2
    step[0] = output[0] + output[15];
    step[1] = output[1] + output[14];
    step[2] = output[2] + output[13];
    step[3] = output[3] + output[12];
    step[4] = output[4] + output[11];
    step[5] = output[5] + output[10];
    step[6] = output[6] + output[9];
    step[7] = output[7] + output[8];
    step[8] = -output[8] + output[7];
    step[9] = -output[9] + output[6];
    step[10] = -output[10] + output[5];
    step[11] = -output[11] + output[4];
    step[12] = -output[12] + output[3];
    step[13] = -output[13] + output[2];
    step[14] = -output[14] + output[1];
    step[15] = -output[15] + output[0];
    step[16] = output[16];
    step[17] = output[17];
    step[18] = output[18];
    step[19] = output[19];
    step[20] = half_btf(-cospi[32], output[20], cospi[32], output[27], bit);
    step[21] = half_btf(-cospi[32], output[21], cospi[32], output[26], bit);
    step[22] = half_btf(-cospi[32], output[22], cospi[32], output[25], bit);
    step[23] = half_btf(-cospi[32], output[23], cospi[32], output[24], bit);
    step[24] = half_btf(cospi[32], output[24], cospi[32], output[23], bit);
    step[25] = half_btf(cospi[32], output[25], cospi[32], output[22], bit);
    step[26] = half_btf(cospi[32], output[26], cospi[32], output[21], bit);
    step[27] = half_btf(cospi[32], output[27], cospi[32], output[20], bit);
    step[28] = output[28];
    step[29] = output[29];
    step[30] = output[30];
    step[31] = output[31];
    // Stage 3
    output[0] = step[0] + step[7];
    output[1] = step[1] + step[6];
    output[2] = step[2] + step[5];
    output[3] = step[3] + step[4];
    output[4] = -step[4] + step[3];
    output[5] = -step[5] + step[2];
    output[6] = -step[6] + step[1];
    output[7] = -step[7] + step[0];
    output[8] = step[8];
    output[9] = step[9];
    output[10] = half_btf(-cospi[32], step[10], cospi[32], step[13], bit);
    output[11] = half_btf(-cospi[32], step[11], cospi[32], step[12], bit);
    output[12] = half_btf(cospi[32], step[12], cospi[32], step[11], bit);
    output[13] = half_btf(cospi[32], step[13], cospi[32], step[10], bit);
    output[14] = step[14];
    output[15] = step[15];
    output[16] = step[16] + step[23];
    output[17] = step[17] + step[22];
    output[18] = step[18] + step[21];
    output[19] = step[19] + step[20];
    output[20] = -step[20] + step[19];
    output[21] = -step[21] + step[18];
    output[22] = -step[22] + step[17];
    output[23] = -step[23] + step[16];
    output[24] = -step[24] + step[31];
    output[25] = -step[25] + step[30];
    output[26] = -step[26] + step[29];
    output[27] = -step[27] + step[28];
    output[28] = step[28] + step[27];
    output[29] = step[29] + step[26];
    output[30] = step[30] + step[25];
    output[31] = step[31] + step[24];
    // Stage 4
    step[0] = output[0] + output[3];
    step[1] = output[1] + output[2];
    step[2] = -output[2] + output[1];
    step[3] = -output[3] + output[0];
    step[4] = output[4];
    step[5] = half_btf(-cospi[32], output[5], cospi[32], output[6], bit);
    step[6] = half_btf(cospi[32], output[6], cospi[32], output[5], bit);
    step[7] = output[7];
    step[8] = output[8] + output[11];
    step[9] = output[9] + output[10];
    step[10] = -output[10] + output[9];
    step[11] = -output[11] + output[8];
    step[12] = -output[12] + output[15];
    step[13] = -output[13] + output[14];
    step[14] = output[14] + output[13];
    step[15] = output[15] + output[12];
    step[16] = output[16];
    step[17] = output[17];
    step[18] = half_btf(-cospi[16], output[18], cospi[48], output[29], bit);
    step[19] = half_btf(-cospi[16], output[19], cospi[48], output[28], bit);
    step[20] = half_btf(-cospi[48], output[20], -cospi[16], output[27], bit);
    step[21] = half_btf(-cospi[48], output[21], -cospi[16], output[26], bit);
    step[22] = output[22];
    step[23] = output[23];
    step[24] = output[24];
    step[25] = output[25];
    step[26] = half_btf(cospi[48], output[26], -cospi[16], output[21], bit);
    step[27] = half_btf(cospi[48], output[27], -cospi[16], output[20], bit);
    step[28] = half_btf(cospi[16], output[28], cospi[48], output[19], bit);
    step[29] = half_btf(cospi[16], output[29], cospi[48], output[18], bit);
    step[30] = output[30];
    step[31] = output[31];
    // Stage 5
    output[0] = half_btf(cospi[32], step[0], cospi[32], step[1], bit);
    output[1] = half_btf(-cospi[32], step[1], cospi[32], step[0], bit);
    output[2] = half_btf(cospi[48], step[2], cospi[16], step[3], bit);
    output[3] = half_btf(cospi[48], step[3], -cospi[16], step[2], bit);
    output[4] = step[4] + step[5];
    output[5] = -step[5] + step[4];
    output[6] = -step[6] + step[7];
    output[7] = step[7] + step[6];
    output[8] = step[8];
    output[9] = half_btf(-cospi[16], step[9], cospi[48], step[14], bit);
    output[10] = half_btf(-cospi[48], step[10], -cospi[16], step[13], bit);
    output[11] = step[11];
    output[12] = step[12];
    output[13] = half_btf(cospi[48], step[13], -cospi[16], step[10], bit);
    output[14] = half_btf(cospi[16], step[14], cospi[48], step[9], bit);
    output[15] = step[15];
    output[16] = step[16] + step[19];
    output[17] = step[17] + step[18];
    output[18] = -step[18] + step[17];
    output[19] = -step[19] + step[16];
    output[20] = -step[20] + step[23];
    output[21] = -step[21] + step[22];
    output[22] = step[22] + step[21];
    output[23] = step[23] + step[20];
    output[24] = step[24] + step[27];
    output[25] = step[25] + step[26];
    output[26] = -step[26] + step[25];
    output[27] = -step[27] + step[24];
    output[28] = -step[28] + step[31];
    output[29] = -step[29] + step[30];
    output[30] = step[30] + step[29];
    output[31] = step[31] + step[28];
    // Stage 6
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = half_btf(cospi[56], output[4], cospi[8], output[7], bit);
    step[5] = half_btf(cospi[24], output[5], cospi[40], output[6], bit);
    step[6] = half_btf(cospi[24], output[6], -cospi[40], output[5], bit);
    step[7] = half_btf(cospi[56], output[7], -cospi[8], output[4], bit);
    step[8] = output[8] + output[9];
    step[9] = -output[9] + output[8];
    step[10] = -output[10] + output[11];
    step[11] = output[11] + output[10];
    step[12] = output[12] + output[13];
    step[13] = -output[13] + output[12];
    step[14] = -output[14] + output[15];
    step[15] = output[15] + output[14];
    step[16] = output[16];
    step[17] = half_btf(-cospi[8], output[17], cospi[56], output[30], bit);
    step[18] = half_btf(-cospi[56], output[18], -cospi[8], output[29], bit);
    step[19] = output[19];
    step[20] = output[20];
    step[21] = half_btf(-cospi[40], output[21], cospi[24], output[26], bit);
    step[22] = half_btf(-cospi[24], output[22], -cospi[40], output[25], bit);
    step[23] = output[23];
    step[24] = output[24];
    step[25] = half_btf(cospi[24], output[25], -cospi[40], output[22], bit);
    step[26] = half_btf(cospi[40], output[26], cospi[24], output[21], bit);
    step[27] = output[27];
    step[28] = output[28];
    step[29] = half_btf(cospi[56], output[29], -cospi[8], output[18], bit);
    step[30] = half_btf(cospi[8], output[30], cospi[56], output[17], bit);
    step[31] = output[31];
    // Stage 7
    output[0] = step[0];
    output[1] = step[1];
    output[2] = step[2];
    output[3] = step[3];
    output[4] = step[4];
    output[5] = step[5];
    output[6] = step[6];
    output[7] = step[7];
    output[8] = half_btf(cospi[60], step[8], cospi[4], step[15], bit);
    output[9] = half_btf(cospi[28], step[9], cospi[36], step[14], bit);
    output[10] = half_btf(cospi[44], step[10], cospi[20], step[13], bit);
    output[11] = half_btf(cospi[12], step[11], cospi[52], step[12], bit);
    output[12] = half_btf(cospi[12], step[12], -cospi[52], step[11], bit);
    output[13] = half_btf(cospi[44], step[13], -cospi[20], step[10], bit);
    output[14] = half_btf(cospi[28], step[14], -cospi[36], step[9], bit);
    output[15] = half_btf(cospi[60], step[15], -cospi[4], step[8], bit);
    output[16] = step[16] + step[17];
    output[17] = -step[17] + step[16];
    output[18] = -step[18] + step[19];
    output[19] = step[19] + step[18];
    output[20] = step[20] + step[21];
    output[21] = -step[21] + step[20];
    output[22] = -step[22] + step[23];
    output[23] = step[23] + step[22];
    output[24] = step[24] + step[25];
    output[25] = -step[25] + step[24];
    output[26] = -step[26] + step[27];
    output[27] = step[27] + step[26];
    output[28] = step[28] + step[29];
    output[29] = -step[29] + step[28];
    output[30] = -step[30] + step[31];
    output[31] = step[31] + step[30];
    // Stage 8
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = output[4];
    step[5] = output[5];
    step[6] = output[6];
    step[7] = output[7];
    step[8] = output[8];
    step[9] = output[9];
    step[10] = output[10];
    step[11] = output[11];
    step[12] = output[12];
    step[13] = output[13];
    step[14] = output[14];
    step[15] = output[15];
    step[16] = half_btf(cospi[62], output[16], cospi[2], output[31], bit);
    step[17] = half_btf(cospi[30], output[17], cospi[34], output[30], bit);
    step[18] = half_btf(cospi[46], output[18], cospi[18], output[29], bit);
    step[19] = half_btf(cospi[14], output[19], cospi[50], output[28], bit);
    step[20] = half_btf(cospi[54], output[20], cospi[10], output[27], bit);
    step[21] = half_btf(cospi[22], output[21], cospi[42], output[26], bit);
    step[22] = half_btf(cospi[38], output[22], cospi[26], output[25], bit);
    step[23] = half_btf(cospi[6], output[23], cospi[58], output[24], bit);
    step[24] = half_btf(cospi[6], output[24], -cospi[58], output[23], bit);
    step[25] = half_btf(cospi[38], output[25], -cospi[26], output[22], bit);
    step[26] = half_btf(cospi[22], output[26], -cospi[42], output[21], bit);
    step[27] = half_btf(cospi[54], output[27], -cospi[10], output[20], bit);
    step[28] = half_btf(cospi[14], output[28], -cospi[50], output[19], bit);
    step[29] = half_btf(cospi[46], output[29], -cospi[18], output[18], bit);
    step[30] = half_btf(cospi[30], output[30], -cospi[34], output[17], bit);
    step[31] = half_btf(cospi[62], output[31], -cospi[2], output[16], bit);
    // Stage 9
    output[0] = step[0];
    output[1] = step[16];
    output[2] = step[8];
    output[3] = step[24];
    output[4] = step[4];
    output[5] = step[20];
    output[6] = step[12];
    output[7] = step[28];
    output[8] = step[2];
    output[9] = step[18];
    output[10] = step[10];
    output[11] = step[26];
    output[12] = step[6];
    output[13] = step[22];
    output[14] = step[14];
    output[15] = step[30];
    output[16] = step[1];
    output[17] = step[17];
    output[18] = step[9];
    output[19] = step[25];
    output[20] = step[5];
    output[21] = step[21];
    output[22] = step[13];
    output[23] = step[29];
    output[24] = step[3];
    output[25] = step[19];
    output[26] = step[11];
    output[27] = step[27];
    output[28] = step[7];
    output[29] = step[23];
    output[30] = step[15];
    output[31] = step[31];
}

pub(crate) fn fdct64(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 64] = input[..64].try_into().unwrap();
    let output: &mut [i32; 64] = (&mut output[..64]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 64];
    // Stage 1
    output[0] = input[0] + input[63];
    output[1] = input[1] + input[62];
    output[2] = input[2] + input[61];
    output[3] = input[3] + input[60];
    output[4] = input[4] + input[59];
    output[5] = input[5] + input[58];
    output[6] = input[6] + input[57];
    output[7] = input[7] + input[56];
    output[8] = input[8] + input[55];
    output[9] = input[9] + input[54];
    output[10] = input[10] + input[53];
    output[11] = input[11] + input[52];
    output[12] = input[12] + input[51];
    output[13] = input[13] + input[50];
    output[14] = input[14] + input[49];
    output[15] = input[15] + input[48];
    output[16] = input[16] + input[47];
    output[17] = input[17] + input[46];
    output[18] = input[18] + input[45];
    output[19] = input[19] + input[44];
    output[20] = input[20] + input[43];
    output[21] = input[21] + input[42];
    output[22] = input[22] + input[41];
    output[23] = input[23] + input[40];
    output[24] = input[24] + input[39];
    output[25] = input[25] + input[38];
    output[26] = input[26] + input[37];
    output[27] = input[27] + input[36];
    output[28] = input[28] + input[35];
    output[29] = input[29] + input[34];
    output[30] = input[30] + input[33];
    output[31] = input[31] + input[32];
    output[32] = -input[32] + input[31];
    output[33] = -input[33] + input[30];
    output[34] = -input[34] + input[29];
    output[35] = -input[35] + input[28];
    output[36] = -input[36] + input[27];
    output[37] = -input[37] + input[26];
    output[38] = -input[38] + input[25];
    output[39] = -input[39] + input[24];
    output[40] = -input[40] + input[23];
    output[41] = -input[41] + input[22];
    output[42] = -input[42] + input[21];
    output[43] = -input[43] + input[20];
    output[44] = -input[44] + input[19];
    output[45] = -input[45] + input[18];
    output[46] = -input[46] + input[17];
    output[47] = -input[47] + input[16];
    output[48] = -input[48] + input[15];
    output[49] = -input[49] + input[14];
    output[50] = -input[50] + input[13];
    output[51] = -input[51] + input[12];
    output[52] = -input[52] + input[11];
    output[53] = -input[53] + input[10];
    output[54] = -input[54] + input[9];
    output[55] = -input[55] + input[8];
    output[56] = -input[56] + input[7];
    output[57] = -input[57] + input[6];
    output[58] = -input[58] + input[5];
    output[59] = -input[59] + input[4];
    output[60] = -input[60] + input[3];
    output[61] = -input[61] + input[2];
    output[62] = -input[62] + input[1];
    output[63] = -input[63] + input[0];
    // Stage 2
    step[0] = output[0] + output[31];
    step[1] = output[1] + output[30];
    step[2] = output[2] + output[29];
    step[3] = output[3] + output[28];
    step[4] = output[4] + output[27];
    step[5] = output[5] + output[26];
    step[6] = output[6] + output[25];
    step[7] = output[7] + output[24];
    step[8] = output[8] + output[23];
    step[9] = output[9] + output[22];
    step[10] = output[10] + output[21];
    step[11] = output[11] + output[20];
    step[12] = output[12] + output[19];
    step[13] = output[13] + output[18];
    step[14] = output[14] + output[17];
    step[15] = output[15] + output[16];
    step[16] = -output[16] + output[15];
    step[17] = -output[17] + output[14];
    step[18] = -output[18] + output[13];
    step[19] = -output[19] + output[12];
    step[20] = -output[20] + output[11];
    step[21] = -output[21] + output[10];
    step[22] = -output[22] + output[9];
    step[23] = -output[23] + output[8];
    step[24] = -output[24] + output[7];
    step[25] = -output[25] + output[6];
    step[26] = -output[26] + output[5];
    step[27] = -output[27] + output[4];
    step[28] = -output[28] + output[3];
    step[29] = -output[29] + output[2];
    step[30] = -output[30] + output[1];
    step[31] = -output[31] + output[0];
    step[32] = output[32];
    step[33] = output[33];
    step[34] = output[34];
    step[35] = output[35];
    step[36] = output[36];
    step[37] = output[37];
    step[38] = output[38];
    step[39] = output[39];
    step[40] = half_btf(-cospi[32], output[40], cospi[32], output[55], bit);
    step[41] = half_btf(-cospi[32], output[41], cospi[32], output[54], bit);
    step[42] = half_btf(-cospi[32], output[42], cospi[32], output[53], bit);
    step[43] = half_btf(-cospi[32], output[43], cospi[32], output[52], bit);
    step[44] = half_btf(-cospi[32], output[44], cospi[32], output[51], bit);
    step[45] = half_btf(-cospi[32], output[45], cospi[32], output[50], bit);
    step[46] = half_btf(-cospi[32], output[46], cospi[32], output[49], bit);
    step[47] = half_btf(-cospi[32], output[47], cospi[32], output[48], bit);
    step[48] = half_btf(cospi[32], output[48], cospi[32], output[47], bit);
    step[49] = half_btf(cospi[32], output[49], cospi[32], output[46], bit);
    step[50] = half_btf(cospi[32], output[50], cospi[32], output[45], bit);
    step[51] = half_btf(cospi[32], output[51], cospi[32], output[44], bit);
    step[52] = half_btf(cospi[32], output[52], cospi[32], output[43], bit);
    step[53] = half_btf(cospi[32], output[53], cospi[32], output[42], bit);
    step[54] = half_btf(cospi[32], output[54], cospi[32], output[41], bit);
    step[55] = half_btf(cospi[32], output[55], cospi[32], output[40], bit);
    step[56] = output[56];
    step[57] = output[57];
    step[58] = output[58];
    step[59] = output[59];
    step[60] = output[60];
    step[61] = output[61];
    step[62] = output[62];
    step[63] = output[63];
    // Stage 3
    output[0] = step[0] + step[15];
    output[1] = step[1] + step[14];
    output[2] = step[2] + step[13];
    output[3] = step[3] + step[12];
    output[4] = step[4] + step[11];
    output[5] = step[5] + step[10];
    output[6] = step[6] + step[9];
    output[7] = step[7] + step[8];
    output[8] = -step[8] + step[7];
    output[9] = -step[9] + step[6];
    output[10] = -step[10] + step[5];
    output[11] = -step[11] + step[4];
    output[12] = -step[12] + step[3];
    output[13] = -step[13] + step[2];
    output[14] = -step[14] + step[1];
    output[15] = -step[15] + step[0];
    output[16] = step[16];
    output[17] = step[17];
    output[18] = step[18];
    output[19] = step[19];
    output[20] = half_btf(-cospi[32], step[20], cospi[32], step[27], bit);
    output[21] = half_btf(-cospi[32], step[21], cospi[32], step[26], bit);
    output[22] = half_btf(-cospi[32], step[22], cospi[32], step[25], bit);
    output[23] = half_btf(-cospi[32], step[23], cospi[32], step[24], bit);
    output[24] = half_btf(cospi[32], step[24], cospi[32], step[23], bit);
    output[25] = half_btf(cospi[32], step[25], cospi[32], step[22], bit);
    output[26] = half_btf(cospi[32], step[26], cospi[32], step[21], bit);
    output[27] = half_btf(cospi[32], step[27], cospi[32], step[20], bit);
    output[28] = step[28];
    output[29] = step[29];
    output[30] = step[30];
    output[31] = step[31];
    output[32] = step[32] + step[47];
    output[33] = step[33] + step[46];
    output[34] = step[34] + step[45];
    output[35] = step[35] + step[44];
    output[36] = step[36] + step[43];
    output[37] = step[37] + step[42];
    output[38] = step[38] + step[41];
    output[39] = step[39] + step[40];
    output[40] = -step[40] + step[39];
    output[41] = -step[41] + step[38];
    output[42] = -step[42] + step[37];
    output[43] = -step[43] + step[36];
    output[44] = -step[44] + step[35];
    output[45] = -step[45] + step[34];
    output[46] = -step[46] + step[33];
    output[47] = -step[47] + step[32];
    output[48] = -step[48] + step[63];
    output[49] = -step[49] + step[62];
    output[50] = -step[50] + step[61];
    output[51] = -step[51] + step[60];
    output[52] = -step[52] + step[59];
    output[53] = -step[53] + step[58];
    output[54] = -step[54] + step[57];
    output[55] = -step[55] + step[56];
    output[56] = step[56] + step[55];
    output[57] = step[57] + step[54];
    output[58] = step[58] + step[53];
    output[59] = step[59] + step[52];
    output[60] = step[60] + step[51];
    output[61] = step[61] + step[50];
    output[62] = step[62] + step[49];
    output[63] = step[63] + step[48];
    // Stage 4
    step[0] = output[0] + output[7];
    step[1] = output[1] + output[6];
    step[2] = output[2] + output[5];
    step[3] = output[3] + output[4];
    step[4] = -output[4] + output[3];
    step[5] = -output[5] + output[2];
    step[6] = -output[6] + output[1];
    step[7] = -output[7] + output[0];
    step[8] = output[8];
    step[9] = output[9];
    step[10] = half_btf(-cospi[32], output[10], cospi[32], output[13], bit);
    step[11] = half_btf(-cospi[32], output[11], cospi[32], output[12], bit);
    step[12] = half_btf(cospi[32], output[12], cospi[32], output[11], bit);
    step[13] = half_btf(cospi[32], output[13], cospi[32], output[10], bit);
    step[14] = output[14];
    step[15] = output[15];
    step[16] = output[16] + output[23];
    step[17] = output[17] + output[22];
    step[18] = output[18] + output[21];
    step[19] = output[19] + output[20];
    step[20] = -output[20] + output[19];
    step[21] = -output[21] + output[18];
    step[22] = -output[22] + output[17];
    step[23] = -output[23] + output[16];
    step[24] = -output[24] + output[31];
    step[25] = -output[25] + output[30];
    step[26] = -output[26] + output[29];
    step[27] = -output[27] + output[28];
    step[28] = output[28] + output[27];
    step[29] = output[29] + output[26];
    step[30] = output[30] + output[25];
    step[31] = output[31] + output[24];
    step[32] = output[32];
    step[33] = output[33];
    step[34] = output[34];
    step[35] = output[35];
    step[36] = half_btf(-cospi[16], output[36], cospi[48], output[59], bit);
    step[37] = half_btf(-cospi[16], output[37], cospi[48], output[58], bit);
    step[38] = half_btf(-cospi[16], output[38], cospi[48], output[57], bit);
    step[39] = half_btf(-cospi[16], output[39], cospi[48], output[56], bit);
    step[40] = half_btf(-cospi[48], output[40], -cospi[16], output[55], bit);
    step[41] = half_btf(-cospi[48], output[41], -cospi[16], output[54], bit);
    step[42] = half_btf(-cospi[48], output[42], -cospi[16], output[53], bit);
    step[43] = half_btf(-cospi[48], output[43], -cospi[16], output[52], bit);
    step[44] = output[44];
    step[45] = output[45];
    step[46] = output[46];
    step[47] = output[47];
    step[48] = output[48];
    step[49] = output[49];
    step[50] = output[50];
    step[51] = output[51];
    step[52] = half_btf(cospi[48], output[52], -cospi[16], output[43], bit);
    step[53] = half_btf(cospi[48], output[53], -cospi[16], output[42], bit);
    step[54] = half_btf(cospi[48], output[54], -cospi[16], output[41], bit);
    step[55] = half_btf(cospi[48], output[55], -cospi[16], output[40], bit);
    step[56] = half_btf(cospi[16], output[56], cospi[48], output[39], bit);
    step[57] = half_btf(cospi[16], output[57], cospi[48], output[38], bit);
    step[58] = half_btf(cospi[16], output[58], cospi[48], output[37], bit);
    step[59] = half_btf(cospi[16], output[59], cospi[48], output[36], bit);
    step[60] = output[60];
    step[61] = output[61];
    step[62] = output[62];
    step[63] = output[63];
    // Stage 5
    output[0] = step[0] + step[3];
    output[1] = step[1] + step[2];
    output[2] = -step[2] + step[1];
    output[3] = -step[3] + step[0];
    output[4] = step[4];
    output[5] = half_btf(-cospi[32], step[5], cospi[32], step[6], bit);
    output[6] = half_btf(cospi[32], step[6], cospi[32], step[5], bit);
    output[7] = step[7];
    output[8] = step[8] + step[11];
    output[9] = step[9] + step[10];
    output[10] = -step[10] + step[9];
    output[11] = -step[11] + step[8];
    output[12] = -step[12] + step[15];
    output[13] = -step[13] + step[14];
    output[14] = step[14] + step[13];
    output[15] = step[15] + step[12];
    output[16] = step[16];
    output[17] = step[17];
    output[18] = half_btf(-cospi[16], step[18], cospi[48], step[29], bit);
    output[19] = half_btf(-cospi[16], step[19], cospi[48], step[28], bit);
    output[20] = half_btf(-cospi[48], step[20], -cospi[16], step[27], bit);
    output[21] = half_btf(-cospi[48], step[21], -cospi[16], step[26], bit);
    output[22] = step[22];
    output[23] = step[23];
    output[24] = step[24];
    output[25] = step[25];
    output[26] = half_btf(cospi[48], step[26], -cospi[16], step[21], bit);
    output[27] = half_btf(cospi[48], step[27], -cospi[16], step[20], bit);
    output[28] = half_btf(cospi[16], step[28], cospi[48], step[19], bit);
    output[29] = half_btf(cospi[16], step[29], cospi[48], step[18], bit);
    output[30] = step[30];
    output[31] = step[31];
    output[32] = step[32] + step[39];
    output[33] = step[33] + step[38];
    output[34] = step[34] + step[37];
    output[35] = step[35] + step[36];
    output[36] = -step[36] + step[35];
    output[37] = -step[37] + step[34];
    output[38] = -step[38] + step[33];
    output[39] = -step[39] + step[32];
    output[40] = -step[40] + step[47];
    output[41] = -step[41] + step[46];
    output[42] = -step[42] + step[45];
    output[43] = -step[43] + step[44];
    output[44] = step[44] + step[43];
    output[45] = step[45] + step[42];
    output[46] = step[46] + step[41];
    output[47] = step[47] + step[40];
    output[48] = step[48] + step[55];
    output[49] = step[49] + step[54];
    output[50] = step[50] + step[53];
    output[51] = step[51] + step[52];
    output[52] = -step[52] + step[51];
    output[53] = -step[53] + step[50];
    output[54] = -step[54] + step[49];
    output[55] = -step[55] + step[48];
    output[56] = -step[56] + step[63];
    output[57] = -step[57] + step[62];
    output[58] = -step[58] + step[61];
    output[59] = -step[59] + step[60];
    output[60] = step[60] + step[59];
    output[61] = step[61] + step[58];
    output[62] = step[62] + step[57];
    output[63] = step[63] + step[56];
    // Stage 6
    step[0] = half_btf(cospi[32], output[0], cospi[32], output[1], bit);
    step[1] = half_btf(-cospi[32], output[1], cospi[32], output[0], bit);
    step[2] = half_btf(cospi[48], output[2], cospi[16], output[3], bit);
    step[3] = half_btf(cospi[48], output[3], -cospi[16], output[2], bit);
    step[4] = output[4] + output[5];
    step[5] = -output[5] + output[4];
    step[6] = -output[6] + output[7];
    step[7] = output[7] + output[6];
    step[8] = output[8];
    step[9] = half_btf(-cospi[16], output[9], cospi[48], output[14], bit);
    step[10] = half_btf(-cospi[48], output[10], -cospi[16], output[13], bit);
    step[11] = output[11];
    step[12] = output[12];
    step[13] = half_btf(cospi[48], output[13], -cospi[16], output[10], bit);
    step[14] = half_btf(cospi[16], output[14], cospi[48], output[9], bit);
    step[15] = output[15];
    step[16] = output[16] + output[19];
    step[17] = output[17] + output[18];
    step[18] = -output[18] + output[17];
    step[19] = -output[19] + output[16];
    step[20] = -output[20] + output[23];
    step[21] = -output[21] + output[22];
    step[22] = output[22] + output[21];
    step[23] = output[23] + output[20];
    step[24] = output[24] + output[27];
    step[25] = output[25] + output[26];
    step[26] = -output[26] + output[25];
    step[27] = -output[27] + output[24];
    step[28] = -output[28] + output[31];
    step[29] = -output[29] + output[30];
    step[30] = output[30] + output[29];
    step[31] = output[31] + output[28];
    step[32] = output[32];
    step[33] = output[33];
    step[34] = half_btf(-cospi[8], output[34], cospi[56], output[61], bit);
    step[35] = half_btf(-cospi[8], output[35], cospi[56], output[60], bit);
    step[36] = half_btf(-cospi[56], output[36], -cospi[8], output[59], bit);
    step[37] = half_btf(-cospi[56], output[37], -cospi[8], output[58], bit);
    step[38] = output[38];
    step[39] = output[39];
    step[40] = output[40];
    step[41] = output[41];
    step[42] = half_btf(-cospi[40], output[42], cospi[24], output[53], bit);
    step[43] = half_btf(-cospi[40], output[43], cospi[24], output[52], bit);
    step[44] = half_btf(-cospi[24], output[44], -cospi[40], output[51], bit);
    step[45] = half_btf(-cospi[24], output[45], -cospi[40], output[50], bit);
    step[46] = output[46];
    step[47] = output[47];
    step[48] = output[48];
    step[49] = output[49];
    step[50] = half_btf(cospi[24], output[50], -cospi[40], output[45], bit);
    step[51] = half_btf(cospi[24], output[51], -cospi[40], output[44], bit);
    step[52] = half_btf(cospi[40], output[52], cospi[24], output[43], bit);
    step[53] = half_btf(cospi[40], output[53], cospi[24], output[42], bit);
    step[54] = output[54];
    step[55] = output[55];
    step[56] = output[56];
    step[57] = output[57];
    step[58] = half_btf(cospi[56], output[58], -cospi[8], output[37], bit);
    step[59] = half_btf(cospi[56], output[59], -cospi[8], output[36], bit);
    step[60] = half_btf(cospi[8], output[60], cospi[56], output[35], bit);
    step[61] = half_btf(cospi[8], output[61], cospi[56], output[34], bit);
    step[62] = output[62];
    step[63] = output[63];
    // Stage 7
    output[0] = step[0];
    output[1] = step[1];
    output[2] = step[2];
    output[3] = step[3];
    output[4] = half_btf(cospi[56], step[4], cospi[8], step[7], bit);
    output[5] = half_btf(cospi[24], step[5], cospi[40], step[6], bit);
    output[6] = half_btf(cospi[24], step[6], -cospi[40], step[5], bit);
    output[7] = half_btf(cospi[56], step[7], -cospi[8], step[4], bit);
    output[8] = step[8] + step[9];
    output[9] = -step[9] + step[8];
    output[10] = -step[10] + step[11];
    output[11] = step[11] + step[10];
    output[12] = step[12] + step[13];
    output[13] = -step[13] + step[12];
    output[14] = -step[14] + step[15];
    output[15] = step[15] + step[14];
    output[16] = step[16];
    output[17] = half_btf(-cospi[8], step[17], cospi[56], step[30], bit);
    output[18] = half_btf(-cospi[56], step[18], -cospi[8], step[29], bit);
    output[19] = step[19];
    output[20] = step[20];
    output[21] = half_btf(-cospi[40], step[21], cospi[24], step[26], bit);
    output[22] = half_btf(-cospi[24], step[22], -cospi[40], step[25], bit);
    output[23] = step[23];
    output[24] = step[24];
    output[25] = half_btf(cospi[24], step[25], -cospi[40], step[22], bit);
    output[26] = half_btf(cospi[40], step[26], cospi[24], step[21], bit);
    output[27] = step[27];
    output[28] = step[28];
    output[29] = half_btf(cospi[56], step[29], -cospi[8], step[18], bit);
    output[30] = half_btf(cospi[8], step[30], cospi[56], step[17], bit);
    output[31] = step[31];
    output[32] = step[32] + step[35];
    output[33] = step[33] + step[34];
    output[34] = -step[34] + step[33];
    output[35] = -step[35] + step[32];
    output[36] = -step[36] + step[39];
    output[37] = -step[37] + step[38];
    output[38] = step[38] + step[37];
    output[39] = step[39] + step[36];
    output[40] = step[40] + step[43];
    output[41] = step[41] + step[42];
    output[42] = -step[42] + step[41];
    output[43] = -step[43] + step[40];
    output[44] = -step[44] + step[47];
    output[45] = -step[45] + step[46];
    output[46] = step[46] + step[45];
    output[47] = step[47] + step[44];
    output[48] = step[48] + step[51];
    output[49] = step[49] + step[50];
    output[50] = -step[50] + step[49];
    output[51] = -step[51] + step[48];
    output[52] = -step[52] + step[55];
    output[53] = -step[53] + step[54];
    output[54] = step[54] + step[53];
    output[55] = step[55] + step[52];
    output[56] = step[56] + step[59];
    output[57] = step[57] + step[58];
    output[58] = -step[58] + step[57];
    output[59] = -step[59] + step[56];
    output[60] = -step[60] + step[63];
    output[61] = -step[61] + step[62];
    output[62] = step[62] + step[61];
    output[63] = step[63] + step[60];
    // Stage 8
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = output[4];
    step[5] = output[5];
    step[6] = output[6];
    step[7] = output[7];
    step[8] = half_btf(cospi[60], output[8], cospi[4], output[15], bit);
    step[9] = half_btf(cospi[28], output[9], cospi[36], output[14], bit);
    step[10] = half_btf(cospi[44], output[10], cospi[20], output[13], bit);
    step[11] = half_btf(cospi[12], output[11], cospi[52], output[12], bit);
    step[12] = half_btf(cospi[12], output[12], -cospi[52], output[11], bit);
    step[13] = half_btf(cospi[44], output[13], -cospi[20], output[10], bit);
    step[14] = half_btf(cospi[28], output[14], -cospi[36], output[9], bit);
    step[15] = half_btf(cospi[60], output[15], -cospi[4], output[8], bit);
    step[16] = output[16] + output[17];
    step[17] = -output[17] + output[16];
    step[18] = -output[18] + output[19];
    step[19] = output[19] + output[18];
    step[20] = output[20] + output[21];
    step[21] = -output[21] + output[20];
    step[22] = -output[22] + output[23];
    step[23] = output[23] + output[22];
    step[24] = output[24] + output[25];
    step[25] = -output[25] + output[24];
    step[26] = -output[26] + output[27];
    step[27] = output[27] + output[26];
    step[28] = output[28] + output[29];
    step[29] = -output[29] + output[28];
    step[30] = -output[30] + output[31];
    step[31] = output[31] + output[30];
    step[32] = output[32];
    step[33] = half_btf(-cospi[4], output[33], cospi[60], output[62], bit);
    step[34] = half_btf(-cospi[60], output[34], -cospi[4], output[61], bit);
    step[35] = output[35];
    step[36] = output[36];
    step[37] = half_btf(-cospi[36], output[37], cospi[28], output[58], bit);
    step[38] = half_btf(-cospi[28], output[38], -cospi[36], output[57], bit);
    step[39] = output[39];
    step[40] = output[40];
    step[41] = half_btf(-cospi[20], output[41], cospi[44], output[54], bit);
    step[42] = half_btf(-cospi[44], output[42], -cospi[20], output[53], bit);
    step[43] = output[43];
    step[44] = output[44];
    step[45] = half_btf(-cospi[52], output[45], cospi[12], output[50], bit);
    step[46] = half_btf(-cospi[12], output[46], -cospi[52], output[49], bit);
    step[47] = output[47];
    step[48] = output[48];
    step[49] = half_btf(cospi[12], output[49], -cospi[52], output[46], bit);
    step[50] = half_btf(cospi[52], output[50], cospi[12], output[45], bit);
    step[51] = output[51];
    step[52] = output[52];
    step[53] = half_btf(cospi[44], output[53], -cospi[20], output[42], bit);
    step[54] = half_btf(cospi[20], output[54], cospi[44], output[41], bit);
    step[55] = output[55];
    step[56] = output[56];
    step[57] = half_btf(cospi[28], output[57], -cospi[36], output[38], bit);
    step[58] = half_btf(cospi[36], output[58], cospi[28], output[37], bit);
    step[59] = output[59];
    step[60] = output[60];
    step[61] = half_btf(cospi[60], output[61], -cospi[4], output[34], bit);
    step[62] = half_btf(cospi[4], output[62], cospi[60], output[33], bit);
    step[63] = output[63];
    // Stage 9
    output[0] = step[0];
    output[1] = step[1];
    output[2] = step[2];
    output[3] = step[3];
    output[4] = step[4];
    output[5] = step[5];
    output[6] = step[6];
    output[7] = step[7];
    output[8] = step[8];
    output[9] = step[9];
    output[10] = step[10];
    output[11] = step[11];
    output[12] = step[12];
    output[13] = step[13];
    output[14] = step[14];
    output[15] = step[15];
    output[16] = half_btf(cospi[62], step[16], cospi[2], step[31], bit);
    output[17] = half_btf(cospi[30], step[17], cospi[34], step[30], bit);
    output[18] = half_btf(cospi[46], step[18], cospi[18], step[29], bit);
    output[19] = half_btf(cospi[14], step[19], cospi[50], step[28], bit);
    output[20] = half_btf(cospi[54], step[20], cospi[10], step[27], bit);
    output[21] = half_btf(cospi[22], step[21], cospi[42], step[26], bit);
    output[22] = half_btf(cospi[38], step[22], cospi[26], step[25], bit);
    output[23] = half_btf(cospi[6], step[23], cospi[58], step[24], bit);
    output[24] = half_btf(cospi[6], step[24], -cospi[58], step[23], bit);
    output[25] = half_btf(cospi[38], step[25], -cospi[26], step[22], bit);
    output[26] = half_btf(cospi[22], step[26], -cospi[42], step[21], bit);
    output[27] = half_btf(cospi[54], step[27], -cospi[10], step[20], bit);
    output[28] = half_btf(cospi[14], step[28], -cospi[50], step[19], bit);
    output[29] = half_btf(cospi[46], step[29], -cospi[18], step[18], bit);
    output[30] = half_btf(cospi[30], step[30], -cospi[34], step[17], bit);
    output[31] = half_btf(cospi[62], step[31], -cospi[2], step[16], bit);
    output[32] = step[32] + step[33];
    output[33] = -step[33] + step[32];
    output[34] = -step[34] + step[35];
    output[35] = step[35] + step[34];
    output[36] = step[36] + step[37];
    output[37] = -step[37] + step[36];
    output[38] = -step[38] + step[39];
    output[39] = step[39] + step[38];
    output[40] = step[40] + step[41];
    output[41] = -step[41] + step[40];
    output[42] = -step[42] + step[43];
    output[43] = step[43] + step[42];
    output[44] = step[44] + step[45];
    output[45] = -step[45] + step[44];
    output[46] = -step[46] + step[47];
    output[47] = step[47] + step[46];
    output[48] = step[48] + step[49];
    output[49] = -step[49] + step[48];
    output[50] = -step[50] + step[51];
    output[51] = step[51] + step[50];
    output[52] = step[52] + step[53];
    output[53] = -step[53] + step[52];
    output[54] = -step[54] + step[55];
    output[55] = step[55] + step[54];
    output[56] = step[56] + step[57];
    output[57] = -step[57] + step[56];
    output[58] = -step[58] + step[59];
    output[59] = step[59] + step[58];
    output[60] = step[60] + step[61];
    output[61] = -step[61] + step[60];
    output[62] = -step[62] + step[63];
    output[63] = step[63] + step[62];
    // Stage 10
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = output[4];
    step[5] = output[5];
    step[6] = output[6];
    step[7] = output[7];
    step[8] = output[8];
    step[9] = output[9];
    step[10] = output[10];
    step[11] = output[11];
    step[12] = output[12];
    step[13] = output[13];
    step[14] = output[14];
    step[15] = output[15];
    step[16] = output[16];
    step[17] = output[17];
    step[18] = output[18];
    step[19] = output[19];
    step[20] = output[20];
    step[21] = output[21];
    step[22] = output[22];
    step[23] = output[23];
    step[24] = output[24];
    step[25] = output[25];
    step[26] = output[26];
    step[27] = output[27];
    step[28] = output[28];
    step[29] = output[29];
    step[30] = output[30];
    step[31] = output[31];
    step[32] = half_btf(cospi[63], output[32], cospi[1], output[63], bit);
    step[33] = half_btf(cospi[31], output[33], cospi[33], output[62], bit);
    step[34] = half_btf(cospi[47], output[34], cospi[17], output[61], bit);
    step[35] = half_btf(cospi[15], output[35], cospi[49], output[60], bit);
    step[36] = half_btf(cospi[55], output[36], cospi[9], output[59], bit);
    step[37] = half_btf(cospi[23], output[37], cospi[41], output[58], bit);
    step[38] = half_btf(cospi[39], output[38], cospi[25], output[57], bit);
    step[39] = half_btf(cospi[7], output[39], cospi[57], output[56], bit);
    step[40] = half_btf(cospi[59], output[40], cospi[5], output[55], bit);
    step[41] = half_btf(cospi[27], output[41], cospi[37], output[54], bit);
    step[42] = half_btf(cospi[43], output[42], cospi[21], output[53], bit);
    step[43] = half_btf(cospi[11], output[43], cospi[53], output[52], bit);
    step[44] = half_btf(cospi[51], output[44], cospi[13], output[51], bit);
    step[45] = half_btf(cospi[19], output[45], cospi[45], output[50], bit);
    step[46] = half_btf(cospi[35], output[46], cospi[29], output[49], bit);
    step[47] = half_btf(cospi[3], output[47], cospi[61], output[48], bit);
    step[48] = half_btf(cospi[3], output[48], -cospi[61], output[47], bit);
    step[49] = half_btf(cospi[35], output[49], -cospi[29], output[46], bit);
    step[50] = half_btf(cospi[19], output[50], -cospi[45], output[45], bit);
    step[51] = half_btf(cospi[51], output[51], -cospi[13], output[44], bit);
    step[52] = half_btf(cospi[11], output[52], -cospi[53], output[43], bit);
    step[53] = half_btf(cospi[43], output[53], -cospi[21], output[42], bit);
    step[54] = half_btf(cospi[27], output[54], -cospi[37], output[41], bit);
    step[55] = half_btf(cospi[59], output[55], -cospi[5], output[40], bit);
    step[56] = half_btf(cospi[7], output[56], -cospi[57], output[39], bit);
    step[57] = half_btf(cospi[39], output[57], -cospi[25], output[38], bit);
    step[58] = half_btf(cospi[23], output[58], -cospi[41], output[37], bit);
    step[59] = half_btf(cospi[55], output[59], -cospi[9], output[36], bit);
    step[60] = half_btf(cospi[15], output[60], -cospi[49], output[35], bit);
    step[61] = half_btf(cospi[47], output[61], -cospi[17], output[34], bit);
    step[62] = half_btf(cospi[31], output[62], -cospi[33], output[33], bit);
    step[63] = half_btf(cospi[63], output[63], -cospi[1], output[32], bit);
    // Stage 11
    output[0] = step[0];
    output[1] = step[32];
    output[2] = step[16];
    output[3] = step[48];
    output[4] = step[8];
    output[5] = step[40];
    output[6] = step[24];
    output[7] = step[56];
    output[8] = step[4];
    output[9] = step[36];
    output[10] = step[20];
    output[11] = step[52];
    output[12] = step[12];
    output[13] = step[44];
    output[14] = step[28];
    output[15] = step[60];
    output[16] = step[2];
    output[17] = step[34];
    output[18] = step[18];
    output[19] = step[50];
    output[20] = step[10];
    output[21] = step[42];
    output[22] = step[26];
    output[23] = step[58];
    output[24] = step[6];
    output[25] = step[38];
    output[26] = step[22];
    output[27] = step[54];
    output[28] = step[14];
    output[29] = step[46];
    output[30] = step[30];
    output[31] = step[62];
    output[32] = step[1];
    output[33] = step[33];
    output[34] = step[17];
    output[35] = step[49];
    output[36] = step[9];
    output[37] = step[41];
    output[38] = step[25];
    output[39] = step[57];
    output[40] = step[5];
    output[41] = step[37];
    output[42] = step[21];
    output[43] = step[53];
    output[44] = step[13];
    output[45] = step[45];
    output[46] = step[29];
    output[47] = step[61];
    output[48] = step[3];
    output[49] = step[35];
    output[50] = step[19];
    output[51] = step[51];
    output[52] = step[11];
    output[53] = step[43];
    output[54] = step[27];
    output[55] = step[59];
    output[56] = step[7];
    output[57] = step[39];
    output[58] = step[23];
    output[59] = step[55];
    output[60] = step[15];
    output[61] = step[47];
    output[62] = step[31];
    output[63] = step[63];
}

pub(crate) fn fadst4(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 4] = input[..4].try_into().unwrap();
    let output: &mut [i32; 4] = (&mut output[..4]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let sinpi = sinpi_slice(bit);

    let x0 = input[0];
    let x1 = input[1];
    let x2 = input[2];
    let x3 = input[3];
    if (x0 | x1 | x2 | x3) == 0 {
        output.fill(0);
        return;
    }

    let s0 = sinpi[1] * x0;
    let s1 = sinpi[4] * x0;
    let s2 = sinpi[2] * x1;
    let s3 = sinpi[1] * x1;
    let s4 = sinpi[3] * x2;
    let s5 = sinpi[4] * x3;
    let s6 = sinpi[2] * x3;
    let s7 = (x0 + x1) - x3;

    let x0 = (s0 + s2) + s5;
    let x1 = sinpi[3] * s7;
    let x2 = (s1 - s3) + s6;
    let x3 = s4;

    let s0 = range_check_value(x0 + x3, 0);
    let s1 = x1;
    let s2 = x2 - x3;
    let s3 = (x2 - x0) + x3;

    output[0] = round_shift(i64::from(s0), bit);
    output[1] = round_shift(i64::from(s1), bit);
    output[2] = round_shift(i64::from(s2), bit);
    output[3] = round_shift(i64::from(s3), bit);
}

pub(crate) fn fadst8(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 8] = input[..8].try_into().unwrap();
    let output: &mut [i32; 8] = (&mut output[..8]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 8];
    // Stage 1
    output[0] = input[0];
    output[1] = -input[7];
    output[2] = -input[3];
    output[3] = input[4];
    output[4] = -input[1];
    output[5] = input[6];
    output[6] = input[2];
    output[7] = -input[5];
    // Stage 2
    step[0] = output[0];
    step[1] = output[1];
    step[2] = half_btf(cospi[32], output[2], cospi[32], output[3], bit);
    step[3] = half_btf(cospi[32], output[2], -cospi[32], output[3], bit);
    step[4] = output[4];
    step[5] = output[5];
    step[6] = half_btf(cospi[32], output[6], cospi[32], output[7], bit);
    step[7] = half_btf(cospi[32], output[6], -cospi[32], output[7], bit);
    // Stage 3
    output[0] = step[0] + step[2];
    output[1] = step[1] + step[3];
    output[2] = step[0] - step[2];
    output[3] = step[1] - step[3];
    output[4] = step[4] + step[6];
    output[5] = step[5] + step[7];
    output[6] = step[4] - step[6];
    output[7] = step[5] - step[7];
    // Stage 4
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = half_btf(cospi[16], output[4], cospi[48], output[5], bit);
    step[5] = half_btf(cospi[48], output[4], -cospi[16], output[5], bit);
    step[6] = half_btf(-cospi[48], output[6], cospi[16], output[7], bit);
    step[7] = half_btf(cospi[16], output[6], cospi[48], output[7], bit);
    // Stage 5
    output[0] = step[0] + step[4];
    output[1] = step[1] + step[5];
    output[2] = step[2] + step[6];
    output[3] = step[3] + step[7];
    output[4] = step[0] - step[4];
    output[5] = step[1] - step[5];
    output[6] = step[2] - step[6];
    output[7] = step[3] - step[7];
    // Stage 6
    step[0] = half_btf(cospi[4], output[0], cospi[60], output[1], bit);
    step[1] = half_btf(cospi[60], output[0], -cospi[4], output[1], bit);
    step[2] = half_btf(cospi[20], output[2], cospi[44], output[3], bit);
    step[3] = half_btf(cospi[44], output[2], -cospi[20], output[3], bit);
    step[4] = half_btf(cospi[36], output[4], cospi[28], output[5], bit);
    step[5] = half_btf(cospi[28], output[4], -cospi[36], output[5], bit);
    step[6] = half_btf(cospi[52], output[6], cospi[12], output[7], bit);
    step[7] = half_btf(cospi[12], output[6], -cospi[52], output[7], bit);
    // Stage 7
    output[0] = step[1];
    output[1] = step[6];
    output[2] = step[3];
    output[3] = step[4];
    output[4] = step[5];
    output[5] = step[2];
    output[6] = step[7];
    output[7] = step[0];
}

pub(crate) fn fadst16(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 16] = input[..16].try_into().unwrap();
    let output: &mut [i32; 16] = (&mut output[..16]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 16];
    // Stage 1
    output[0] = input[0];
    output[1] = -input[15];
    output[2] = -input[7];
    output[3] = input[8];
    output[4] = -input[3];
    output[5] = input[12];
    output[6] = input[4];
    output[7] = -input[11];
    output[8] = -input[1];
    output[9] = input[14];
    output[10] = input[6];
    output[11] = -input[9];
    output[12] = input[2];
    output[13] = -input[13];
    output[14] = -input[5];
    output[15] = input[10];
    // Stage 2
    step[0] = output[0];
    step[1] = output[1];
    step[2] = half_btf(cospi[32], output[2], cospi[32], output[3], bit);
    step[3] = half_btf(cospi[32], output[2], -cospi[32], output[3], bit);
    step[4] = output[4];
    step[5] = output[5];
    step[6] = half_btf(cospi[32], output[6], cospi[32], output[7], bit);
    step[7] = half_btf(cospi[32], output[6], -cospi[32], output[7], bit);
    step[8] = output[8];
    step[9] = output[9];
    step[10] = half_btf(cospi[32], output[10], cospi[32], output[11], bit);
    step[11] = half_btf(cospi[32], output[10], -cospi[32], output[11], bit);
    step[12] = output[12];
    step[13] = output[13];
    step[14] = half_btf(cospi[32], output[14], cospi[32], output[15], bit);
    step[15] = half_btf(cospi[32], output[14], -cospi[32], output[15], bit);
    // Stage 3
    output[0] = step[0] + step[2];
    output[1] = step[1] + step[3];
    output[2] = step[0] - step[2];
    output[3] = step[1] - step[3];
    output[4] = step[4] + step[6];
    output[5] = step[5] + step[7];
    output[6] = step[4] - step[6];
    output[7] = step[5] - step[7];
    output[8] = step[8] + step[10];
    output[9] = step[9] + step[11];
    output[10] = step[8] - step[10];
    output[11] = step[9] - step[11];
    output[12] = step[12] + step[14];
    output[13] = step[13] + step[15];
    output[14] = step[12] - step[14];
    output[15] = step[13] - step[15];
    // Stage 4
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = half_btf(cospi[16], output[4], cospi[48], output[5], bit);
    step[5] = half_btf(cospi[48], output[4], -cospi[16], output[5], bit);
    step[6] = half_btf(-cospi[48], output[6], cospi[16], output[7], bit);
    step[7] = half_btf(cospi[16], output[6], cospi[48], output[7], bit);
    step[8] = output[8];
    step[9] = output[9];
    step[10] = output[10];
    step[11] = output[11];
    step[12] = half_btf(cospi[16], output[12], cospi[48], output[13], bit);
    step[13] = half_btf(cospi[48], output[12], -cospi[16], output[13], bit);
    step[14] = half_btf(-cospi[48], output[14], cospi[16], output[15], bit);
    step[15] = half_btf(cospi[16], output[14], cospi[48], output[15], bit);
    // Stage 5
    output[0] = step[0] + step[4];
    output[1] = step[1] + step[5];
    output[2] = step[2] + step[6];
    output[3] = step[3] + step[7];
    output[4] = step[0] - step[4];
    output[5] = step[1] - step[5];
    output[6] = step[2] - step[6];
    output[7] = step[3] - step[7];
    output[8] = step[8] + step[12];
    output[9] = step[9] + step[13];
    output[10] = step[10] + step[14];
    output[11] = step[11] + step[15];
    output[12] = step[8] - step[12];
    output[13] = step[9] - step[13];
    output[14] = step[10] - step[14];
    output[15] = step[11] - step[15];
    // Stage 6
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = output[4];
    step[5] = output[5];
    step[6] = output[6];
    step[7] = output[7];
    step[8] = half_btf(cospi[8], output[8], cospi[56], output[9], bit);
    step[9] = half_btf(cospi[56], output[8], -cospi[8], output[9], bit);
    step[10] = half_btf(cospi[40], output[10], cospi[24], output[11], bit);
    step[11] = half_btf(cospi[24], output[10], -cospi[40], output[11], bit);
    step[12] = half_btf(-cospi[56], output[12], cospi[8], output[13], bit);
    step[13] = half_btf(cospi[8], output[12], cospi[56], output[13], bit);
    step[14] = half_btf(-cospi[24], output[14], cospi[40], output[15], bit);
    step[15] = half_btf(cospi[40], output[14], cospi[24], output[15], bit);
    // Stage 7
    output[0] = step[0] + step[8];
    output[1] = step[1] + step[9];
    output[2] = step[2] + step[10];
    output[3] = step[3] + step[11];
    output[4] = step[4] + step[12];
    output[5] = step[5] + step[13];
    output[6] = step[6] + step[14];
    output[7] = step[7] + step[15];
    output[8] = step[0] - step[8];
    output[9] = step[1] - step[9];
    output[10] = step[2] - step[10];
    output[11] = step[3] - step[11];
    output[12] = step[4] - step[12];
    output[13] = step[5] - step[13];
    output[14] = step[6] - step[14];
    output[15] = step[7] - step[15];
    // Stage 8
    step[0] = half_btf(cospi[2], output[0], cospi[62], output[1], bit);
    step[1] = half_btf(cospi[62], output[0], -cospi[2], output[1], bit);
    step[2] = half_btf(cospi[10], output[2], cospi[54], output[3], bit);
    step[3] = half_btf(cospi[54], output[2], -cospi[10], output[3], bit);
    step[4] = half_btf(cospi[18], output[4], cospi[46], output[5], bit);
    step[5] = half_btf(cospi[46], output[4], -cospi[18], output[5], bit);
    step[6] = half_btf(cospi[26], output[6], cospi[38], output[7], bit);
    step[7] = half_btf(cospi[38], output[6], -cospi[26], output[7], bit);
    step[8] = half_btf(cospi[34], output[8], cospi[30], output[9], bit);
    step[9] = half_btf(cospi[30], output[8], -cospi[34], output[9], bit);
    step[10] = half_btf(cospi[42], output[10], cospi[22], output[11], bit);
    step[11] = half_btf(cospi[22], output[10], -cospi[42], output[11], bit);
    step[12] = half_btf(cospi[50], output[12], cospi[14], output[13], bit);
    step[13] = half_btf(cospi[14], output[12], -cospi[50], output[13], bit);
    step[14] = half_btf(cospi[58], output[14], cospi[6], output[15], bit);
    step[15] = half_btf(cospi[6], output[14], -cospi[58], output[15], bit);
    // Stage 9
    output[0] = step[1];
    output[1] = step[14];
    output[2] = step[3];
    output[3] = step[12];
    output[4] = step[5];
    output[5] = step[10];
    output[6] = step[7];
    output[7] = step[8];
    output[8] = step[9];
    output[9] = step[6];
    output[10] = step[11];
    output[11] = step[4];
    output[12] = step[13];
    output[13] = step[2];
    output[14] = step[15];
    output[15] = step[0];
}

pub(crate) fn fidentity4(input: &[i32], output: &mut [i32], _cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 4] = input[..4].try_into().unwrap();
    let output: &mut [i32; 4] = (&mut output[..4]).try_into().unwrap();
    for i in 0..4 {
        output[i] = round_shift(i64::from(input[i]) * i64::from(NewSqrt2), NewSqrt2Bits);
    }
    c_assert!(
        i32::from(stage_range[0]) + 12 <= 32,
        c"stage_range[0] + NewSqrt2Bits <= 32",
        c"upstream/aom/av1/encoder/av1_fwd_txfm1d.c",
        1069,
        c"av1_fidentity4_c"
    );
}

pub(crate) fn fidentity8(input: &[i32], output: &mut [i32], _cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 8] = input[..8].try_into().unwrap();
    let output: &mut [i32; 8] = (&mut output[..8]).try_into().unwrap();
    for i in 0..8 {
        output[i] = input[i] * 2;
    }
}

pub(crate) fn fidentity16(input: &[i32], output: &mut [i32], _cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 16] = input[..16].try_into().unwrap();
    let output: &mut [i32; 16] = (&mut output[..16]).try_into().unwrap();
    for i in 0..16 {
        output[i] = round_shift(i64::from(input[i]) * 2 * i64::from(NewSqrt2), NewSqrt2Bits);
    }
    c_assert!(
        i32::from(stage_range[0]) + 12 <= 32,
        c"stage_range[0] + NewSqrt2Bits <= 32",
        c"upstream/aom/av1/encoder/av1_fwd_txfm1d.c",
        1085,
        c"av1_fidentity16_c"
    );
}

pub(crate) fn fidentity32(input: &[i32], output: &mut [i32], _cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 32] = input[..32].try_into().unwrap();
    let output: &mut [i32; 32] = (&mut output[..32]).try_into().unwrap();
    for i in 0..32 {
        output[i] = input[i] * 4;
    }
}

// SAFETY: caller guarantees `input` points to 4 readable `i32` values and
// `output` points to 4 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fdct4(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 4]>().read();
    let mut out = [0i32; 4];
    fdct4(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 4]>().write(out);
}

// SAFETY: caller guarantees `input` points to 8 readable `i32` values and
// `output` points to 8 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fdct8(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 8]>().read();
    let mut out = [0i32; 8];
    fdct8(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 8]>().write(out);
}

// SAFETY: caller guarantees `input` points to 16 readable `i32` values and
// `output` points to 16 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fdct16(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 16]>().read();
    let mut out = [0i32; 16];
    fdct16(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 16]>().write(out);
}

// SAFETY: caller guarantees `input` points to 32 readable `i32` values and
// `output` points to 32 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fdct32(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 32]>().read();
    let mut out = [0i32; 32];
    fdct32(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 32]>().write(out);
}

// SAFETY: caller guarantees `input` points to 64 readable `i32` values and
// `output` points to 64 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fdct64(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 64]>().read();
    let mut out = [0i32; 64];
    fdct64(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 64]>().write(out);
}

// SAFETY: caller guarantees `input` points to 4 readable `i32` values and
// `output` points to 4 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fadst4(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 4]>().read();
    let mut out = [0i32; 4];
    fadst4(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 4]>().write(out);
}

// SAFETY: caller guarantees `input` points to 8 readable `i32` values and
// `output` points to 8 writable (possibly uninitialized) `i32` values
// distinct from `input`; `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fadst8(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/encoder/av1_fwd_txfm1d.c",
        749,
        c"av1_fadst8"
    );
    let inp = input.cast::<[i32; 8]>().read();
    let mut out = [0i32; 8];
    fadst8(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 8]>().write(out);
}

// SAFETY: caller guarantees `input` points to 16 readable `i32` values and
// `output` points to 16 writable (possibly uninitialized) `i32` values
// distinct from `input`; `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fadst16(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/encoder/av1_fwd_txfm1d.c",
        863,
        c"av1_fadst16"
    );
    let inp = input.cast::<[i32; 16]>().read();
    let mut out = [0i32; 16];
    fadst16(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 16]>().write(out);
}

// SAFETY: caller guarantees `input` points to 4 readable `i32` values,
// `output` points to 4 writable (possibly uninitialized) `i32` values, and
// `stage_range` points to at least 1 readable `i8` value.
pub unsafe extern "C-unwind" fn av1_fidentity4_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 4]>().read();
    let mut out = [0i32; 4];
    fidentity4(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 1),
    );
    output.cast::<[i32; 4]>().write(out);
}

// SAFETY: caller guarantees `input` points to 8 readable `i32` values and
// `output` points to 8 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fidentity8_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 8]>().read();
    let mut out = [0i32; 8];
    fidentity8(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 8]>().write(out);
}

// SAFETY: caller guarantees `input` points to 16 readable `i32` values,
// `output` points to 16 writable (possibly uninitialized) `i32` values, and
// `stage_range` points to at least 1 readable `i8` value.
pub unsafe extern "C-unwind" fn av1_fidentity16_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 16]>().read();
    let mut out = [0i32; 16];
    fidentity16(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 1),
    );
    output.cast::<[i32; 16]>().write(out);
}

// SAFETY: caller guarantees `input` points to 32 readable `i32` values and
// `output` points to 32 writable (possibly uninitialized) `i32` values;
// `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_fidentity32_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    _stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 32]>().read();
    let mut out = [0i32; 32];
    fidentity32(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 32]>().write(out);
}

#[cfg(test)]
mod tests {
    use core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn all_1d_fwd_transforms_zero_input_gives_zero_output() {
        let stage_range = [16i8; 12];
        let input = [0i32; 64];
        let mut out = [77i32; 64];

        let funcs: [(usize, fn(&[i32], &mut [i32], i8, &[i8])); 12] = [
            (4, fdct4),
            (8, fdct8),
            (16, fdct16),
            (32, fdct32),
            (64, fdct64),
            (4, fadst4),
            (8, fadst8),
            (16, fadst16),
            (4, fidentity4),
            (8, fidentity8),
            (16, fidentity16),
            (32, fidentity32),
        ];
        for (n, f) in funcs {
            out[..n].fill(77);
            f(&input[..n], &mut out[..n], 12, &stage_range);
            assert!(out[..n].iter().all(|&v| v == 0), "size={n}");
        }
    }

    #[test]
    fn fdct_constant_input_concentrates_in_dc_and_identity_scales_exact() {
        let stage_range = [16i8; 12];
        for (n, f) in [
            (4usize, fdct4 as fn(&[i32], &mut [i32], i8, &[i8])),
            (8, fdct8),
            (16, fdct16),
            (32, fdct32),
            (64, fdct64),
        ] {
            let input = [128i32; 64];
            let mut out = [0i32; 64];
            f(&input[..n], &mut out[..n], 13, &stage_range);
            assert!(out[0] > 0, "fdct{n} DC must be positive");
            assert!(
                out[1..n].iter().all(|&v| v == 0),
                "fdct{n} AC must be zero for constant input: {:?}",
                &out[..n]
            );
        }

        let mut inp = [0i32; 32];
        for (i, slot) in inp.iter_mut().enumerate() {
            *slot = (i as i32 - 16) * 50;
        }
        let mut out4 = [0i32; 4];
        fidentity4(&inp[..4], &mut out4, 13, &stage_range);
        for i in 0..4 {
            assert_eq!(
                out4[i],
                round_shift(i64::from(inp[i]) * i64::from(NewSqrt2), NewSqrt2Bits)
            );
        }
        let mut out8 = [0i32; 8];
        fidentity8(&inp[..8], &mut out8, 13, &stage_range);
        for i in 0..8 {
            assert_eq!(out8[i], inp[i] * 2);
        }
        let mut out16 = [0i32; 16];
        fidentity16(&inp[..16], &mut out16, 13, &stage_range);
        for i in 0..16 {
            assert_eq!(
                out16[i],
                round_shift(i64::from(inp[i]) * 2 * i64::from(NewSqrt2), NewSqrt2Bits)
            );
        }
        let mut out32 = [0i32; 32];
        fidentity32(&inp[..32], &mut out32, 13, &stage_range);
        for i in 0..32 {
            assert_eq!(out32[i], inp[i] * 4);
        }
    }

    #[test]
    fn raw_1d_shims_handle_uninitialized_output_and_in_place() {
        let sr = [16i8; 12];
        let mut inp = [0i32; 64];
        for (i, slot) in inp.iter_mut().enumerate() {
            *slot = ((i as i32 * 37) % 511) - 255;
        }

        // Distinct uninitialized output for all 12 raw shims.
        let mut safe = [0i32; 64];
        let mut uninit = [MaybeUninit::<i32>::uninit(); 64];

        macro_rules! check_shim {
            ($n:expr, $safe_fn:ident, $raw_fn:ident) => {{
                $safe_fn(&inp[..$n], &mut safe[..$n], 12, &sr);
                // SAFETY: `inp` has 64 readable elements, `uninit` has 64 writable
                // elements distinct from `inp`, and `sr` has 12 readable elements.
                unsafe {
                    $raw_fn(
                        inp.as_ptr(),
                        uninit.as_mut_ptr().cast::<i32>(),
                        12,
                        sr.as_ptr(),
                    );
                }
                for i in 0..$n {
                    // SAFETY: `$raw_fn` initialized elements `0..$n`.
                    let got = unsafe { uninit[i].assume_init() };
                    assert_eq!(got, safe[i], "{}[{i}]", stringify!($raw_fn));
                }
            }};
        }

        check_shim!(4, fdct4, av1_fdct4);
        check_shim!(8, fdct8, av1_fdct8);
        check_shim!(16, fdct16, av1_fdct16);
        check_shim!(32, fdct32, av1_fdct32);
        check_shim!(64, fdct64, av1_fdct64);
        check_shim!(4, fadst4, av1_fadst4);
        check_shim!(8, fadst8, av1_fadst8);
        check_shim!(16, fadst16, av1_fadst16);
        check_shim!(4, fidentity4, av1_fidentity4_c);
        check_shim!(8, fidentity8, av1_fidentity8_c);
        check_shim!(16, fidentity16, av1_fidentity16_c);
        check_shim!(32, fidentity32, av1_fidentity32_c);

        // In-place test using single mutable provenance (Miri Stacked & Tree Borrows).
        let mut buf16: [i32; 16] = inp[..16].try_into().unwrap();
        fdct16(&inp[..16], &mut safe[..16], 12, &sr);
        let p = buf16.as_mut_ptr();
        // SAFETY: `p` points to 16 `i32` values; `av1_fdct16` copies input before writing output.
        unsafe {
            av1_fdct16(p, p, 12, core::ptr::null());
        }
        assert_eq!(&buf16[..], &safe[..16]);

        let mut buf4: [i32; 4] = inp[..4].try_into().unwrap();
        fadst4(&inp[..4], &mut safe[..4], 12, &sr);
        let p4 = buf4.as_mut_ptr();
        // SAFETY: `p4` points to 4 `i32` values; `av1_fadst4` copies input before writing output.
        unsafe {
            av1_fadst4(p4, p4, 12, core::ptr::null());
        }
        assert_eq!(&buf4[..], &safe[..4]);
    }
}
