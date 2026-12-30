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

// Ported from upstream/aom/av1/common/av1_inv_txfm1d.c.

use crate::aom_dsp::aom_dsp_common::clamp64;
use crate::av1::common::av1_txfm::{cospi_slice, half_btf, round_shift, sinpi_slice, NewSqrt2};
use crate::platform::c_assert;
use crate::types::NewSqrt2Bits;

#[inline]
pub(crate) extern "C-unwind" fn clamp_value(value: i32, bit: i8) -> i32 {
    if bit <= 0 {
        return value;
    }
    let max_value = (1_i64 << (i32::from(bit) - 1)) - 1;
    let min_value = -(1_i64 << (i32::from(bit) - 1));
    clamp64(i64::from(value), min_value, max_value) as i32
}

pub(crate) fn idct4(input: &[i32], output: &mut [i32], cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 4] = input[..4].try_into().unwrap();
    let output: &mut [i32; 4] = (&mut output[..4]).try_into().unwrap();
    let stage_range: &[i8; 4] = stage_range[..4].try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 4];
    // Stage 1
    output[0] = input[0];
    output[1] = input[2];
    output[2] = input[1];
    output[3] = input[3];
    // Stage 2
    step[0] = half_btf(cospi[32], output[0], cospi[32], output[1], bit);
    step[1] = half_btf(cospi[32], output[0], -cospi[32], output[1], bit);
    step[2] = half_btf(cospi[48], output[2], -cospi[16], output[3], bit);
    step[3] = half_btf(cospi[16], output[2], cospi[48], output[3], bit);
    // Stage 3
    output[0] = clamp_value(step[0] + step[3], stage_range[3]);
    output[1] = clamp_value(step[1] + step[2], stage_range[3]);
    output[2] = clamp_value(step[1] - step[2], stage_range[3]);
    output[3] = clamp_value(step[0] - step[3], stage_range[3]);
}

pub(crate) fn idct8(input: &[i32], output: &mut [i32], cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 8] = input[..8].try_into().unwrap();
    let output: &mut [i32; 8] = (&mut output[..8]).try_into().unwrap();
    let stage_range: &[i8; 6] = stage_range[..6].try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 8];
    // Stage 1
    output[0] = input[0];
    output[1] = input[4];
    output[2] = input[2];
    output[3] = input[6];
    output[4] = input[1];
    output[5] = input[5];
    output[6] = input[3];
    output[7] = input[7];
    // Stage 2
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = half_btf(cospi[56], output[4], -cospi[8], output[7], bit);
    step[5] = half_btf(cospi[24], output[5], -cospi[40], output[6], bit);
    step[6] = half_btf(cospi[40], output[5], cospi[24], output[6], bit);
    step[7] = half_btf(cospi[8], output[4], cospi[56], output[7], bit);
    // Stage 3
    output[0] = half_btf(cospi[32], step[0], cospi[32], step[1], bit);
    output[1] = half_btf(cospi[32], step[0], -cospi[32], step[1], bit);
    output[2] = half_btf(cospi[48], step[2], -cospi[16], step[3], bit);
    output[3] = half_btf(cospi[16], step[2], cospi[48], step[3], bit);
    output[4] = clamp_value(step[4] + step[5], stage_range[3]);
    output[5] = clamp_value(step[4] - step[5], stage_range[3]);
    output[6] = clamp_value(-step[6] + step[7], stage_range[3]);
    output[7] = clamp_value(step[6] + step[7], stage_range[3]);
    // Stage 4
    step[0] = clamp_value(output[0] + output[3], stage_range[4]);
    step[1] = clamp_value(output[1] + output[2], stage_range[4]);
    step[2] = clamp_value(output[1] - output[2], stage_range[4]);
    step[3] = clamp_value(output[0] - output[3], stage_range[4]);
    step[4] = output[4];
    step[5] = half_btf(-cospi[32], output[5], cospi[32], output[6], bit);
    step[6] = half_btf(cospi[32], output[5], cospi[32], output[6], bit);
    step[7] = output[7];
    // Stage 5
    output[0] = clamp_value(step[0] + step[7], stage_range[5]);
    output[1] = clamp_value(step[1] + step[6], stage_range[5]);
    output[2] = clamp_value(step[2] + step[5], stage_range[5]);
    output[3] = clamp_value(step[3] + step[4], stage_range[5]);
    output[4] = clamp_value(step[3] - step[4], stage_range[5]);
    output[5] = clamp_value(step[2] - step[5], stage_range[5]);
    output[6] = clamp_value(step[1] - step[6], stage_range[5]);
    output[7] = clamp_value(step[0] - step[7], stage_range[5]);
}

pub(crate) fn idct16(input: &[i32], output: &mut [i32], cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 16] = input[..16].try_into().unwrap();
    let output: &mut [i32; 16] = (&mut output[..16]).try_into().unwrap();
    let stage_range: &[i8; 8] = stage_range[..8].try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 16];
    // Stage 1
    output[0] = input[0];
    output[1] = input[8];
    output[2] = input[4];
    output[3] = input[12];
    output[4] = input[2];
    output[5] = input[10];
    output[6] = input[6];
    output[7] = input[14];
    output[8] = input[1];
    output[9] = input[9];
    output[10] = input[5];
    output[11] = input[13];
    output[12] = input[3];
    output[13] = input[11];
    output[14] = input[7];
    output[15] = input[15];
    // Stage 2
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = output[4];
    step[5] = output[5];
    step[6] = output[6];
    step[7] = output[7];
    step[8] = half_btf(cospi[60], output[8], -cospi[4], output[15], bit);
    step[9] = half_btf(cospi[28], output[9], -cospi[36], output[14], bit);
    step[10] = half_btf(cospi[44], output[10], -cospi[20], output[13], bit);
    step[11] = half_btf(cospi[12], output[11], -cospi[52], output[12], bit);
    step[12] = half_btf(cospi[52], output[11], cospi[12], output[12], bit);
    step[13] = half_btf(cospi[20], output[10], cospi[44], output[13], bit);
    step[14] = half_btf(cospi[36], output[9], cospi[28], output[14], bit);
    step[15] = half_btf(cospi[4], output[8], cospi[60], output[15], bit);
    // Stage 3
    output[0] = step[0];
    output[1] = step[1];
    output[2] = step[2];
    output[3] = step[3];
    output[4] = half_btf(cospi[56], step[4], -cospi[8], step[7], bit);
    output[5] = half_btf(cospi[24], step[5], -cospi[40], step[6], bit);
    output[6] = half_btf(cospi[40], step[5], cospi[24], step[6], bit);
    output[7] = half_btf(cospi[8], step[4], cospi[56], step[7], bit);
    output[8] = clamp_value(step[8] + step[9], stage_range[3]);
    output[9] = clamp_value(step[8] - step[9], stage_range[3]);
    output[10] = clamp_value(-step[10] + step[11], stage_range[3]);
    output[11] = clamp_value(step[10] + step[11], stage_range[3]);
    output[12] = clamp_value(step[12] + step[13], stage_range[3]);
    output[13] = clamp_value(step[12] - step[13], stage_range[3]);
    output[14] = clamp_value(-step[14] + step[15], stage_range[3]);
    output[15] = clamp_value(step[14] + step[15], stage_range[3]);
    // Stage 4
    step[0] = half_btf(cospi[32], output[0], cospi[32], output[1], bit);
    step[1] = half_btf(cospi[32], output[0], -cospi[32], output[1], bit);
    step[2] = half_btf(cospi[48], output[2], -cospi[16], output[3], bit);
    step[3] = half_btf(cospi[16], output[2], cospi[48], output[3], bit);
    step[4] = clamp_value(output[4] + output[5], stage_range[4]);
    step[5] = clamp_value(output[4] - output[5], stage_range[4]);
    step[6] = clamp_value(-output[6] + output[7], stage_range[4]);
    step[7] = clamp_value(output[6] + output[7], stage_range[4]);
    step[8] = output[8];
    step[9] = half_btf(-cospi[16], output[9], cospi[48], output[14], bit);
    step[10] = half_btf(-cospi[48], output[10], -cospi[16], output[13], bit);
    step[11] = output[11];
    step[12] = output[12];
    step[13] = half_btf(-cospi[16], output[10], cospi[48], output[13], bit);
    step[14] = half_btf(cospi[48], output[9], cospi[16], output[14], bit);
    step[15] = output[15];
    // Stage 5
    output[0] = clamp_value(step[0] + step[3], stage_range[5]);
    output[1] = clamp_value(step[1] + step[2], stage_range[5]);
    output[2] = clamp_value(step[1] - step[2], stage_range[5]);
    output[3] = clamp_value(step[0] - step[3], stage_range[5]);
    output[4] = step[4];
    output[5] = half_btf(-cospi[32], step[5], cospi[32], step[6], bit);
    output[6] = half_btf(cospi[32], step[5], cospi[32], step[6], bit);
    output[7] = step[7];
    output[8] = clamp_value(step[8] + step[11], stage_range[5]);
    output[9] = clamp_value(step[9] + step[10], stage_range[5]);
    output[10] = clamp_value(step[9] - step[10], stage_range[5]);
    output[11] = clamp_value(step[8] - step[11], stage_range[5]);
    output[12] = clamp_value(-step[12] + step[15], stage_range[5]);
    output[13] = clamp_value(-step[13] + step[14], stage_range[5]);
    output[14] = clamp_value(step[13] + step[14], stage_range[5]);
    output[15] = clamp_value(step[12] + step[15], stage_range[5]);
    // Stage 6
    step[0] = clamp_value(output[0] + output[7], stage_range[6]);
    step[1] = clamp_value(output[1] + output[6], stage_range[6]);
    step[2] = clamp_value(output[2] + output[5], stage_range[6]);
    step[3] = clamp_value(output[3] + output[4], stage_range[6]);
    step[4] = clamp_value(output[3] - output[4], stage_range[6]);
    step[5] = clamp_value(output[2] - output[5], stage_range[6]);
    step[6] = clamp_value(output[1] - output[6], stage_range[6]);
    step[7] = clamp_value(output[0] - output[7], stage_range[6]);
    step[8] = output[8];
    step[9] = output[9];
    step[10] = half_btf(-cospi[32], output[10], cospi[32], output[13], bit);
    step[11] = half_btf(-cospi[32], output[11], cospi[32], output[12], bit);
    step[12] = half_btf(cospi[32], output[11], cospi[32], output[12], bit);
    step[13] = half_btf(cospi[32], output[10], cospi[32], output[13], bit);
    step[14] = output[14];
    step[15] = output[15];
    // Stage 7
    output[0] = clamp_value(step[0] + step[15], stage_range[7]);
    output[1] = clamp_value(step[1] + step[14], stage_range[7]);
    output[2] = clamp_value(step[2] + step[13], stage_range[7]);
    output[3] = clamp_value(step[3] + step[12], stage_range[7]);
    output[4] = clamp_value(step[4] + step[11], stage_range[7]);
    output[5] = clamp_value(step[5] + step[10], stage_range[7]);
    output[6] = clamp_value(step[6] + step[9], stage_range[7]);
    output[7] = clamp_value(step[7] + step[8], stage_range[7]);
    output[8] = clamp_value(step[7] - step[8], stage_range[7]);
    output[9] = clamp_value(step[6] - step[9], stage_range[7]);
    output[10] = clamp_value(step[5] - step[10], stage_range[7]);
    output[11] = clamp_value(step[4] - step[11], stage_range[7]);
    output[12] = clamp_value(step[3] - step[12], stage_range[7]);
    output[13] = clamp_value(step[2] - step[13], stage_range[7]);
    output[14] = clamp_value(step[1] - step[14], stage_range[7]);
    output[15] = clamp_value(step[0] - step[15], stage_range[7]);
}

pub(crate) fn idct32(input: &[i32], output: &mut [i32], cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 32] = input[..32].try_into().unwrap();
    let output: &mut [i32; 32] = (&mut output[..32]).try_into().unwrap();
    let stage_range: &[i8; 10] = stage_range[..10].try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 32];
    // Stage 1
    output[0] = input[0];
    output[1] = input[16];
    output[2] = input[8];
    output[3] = input[24];
    output[4] = input[4];
    output[5] = input[20];
    output[6] = input[12];
    output[7] = input[28];
    output[8] = input[2];
    output[9] = input[18];
    output[10] = input[10];
    output[11] = input[26];
    output[12] = input[6];
    output[13] = input[22];
    output[14] = input[14];
    output[15] = input[30];
    output[16] = input[1];
    output[17] = input[17];
    output[18] = input[9];
    output[19] = input[25];
    output[20] = input[5];
    output[21] = input[21];
    output[22] = input[13];
    output[23] = input[29];
    output[24] = input[3];
    output[25] = input[19];
    output[26] = input[11];
    output[27] = input[27];
    output[28] = input[7];
    output[29] = input[23];
    output[30] = input[15];
    output[31] = input[31];
    // Stage 2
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
    step[16] = half_btf(cospi[62], output[16], -cospi[2], output[31], bit);
    step[17] = half_btf(cospi[30], output[17], -cospi[34], output[30], bit);
    step[18] = half_btf(cospi[46], output[18], -cospi[18], output[29], bit);
    step[19] = half_btf(cospi[14], output[19], -cospi[50], output[28], bit);
    step[20] = half_btf(cospi[54], output[20], -cospi[10], output[27], bit);
    step[21] = half_btf(cospi[22], output[21], -cospi[42], output[26], bit);
    step[22] = half_btf(cospi[38], output[22], -cospi[26], output[25], bit);
    step[23] = half_btf(cospi[6], output[23], -cospi[58], output[24], bit);
    step[24] = half_btf(cospi[58], output[23], cospi[6], output[24], bit);
    step[25] = half_btf(cospi[26], output[22], cospi[38], output[25], bit);
    step[26] = half_btf(cospi[42], output[21], cospi[22], output[26], bit);
    step[27] = half_btf(cospi[10], output[20], cospi[54], output[27], bit);
    step[28] = half_btf(cospi[50], output[19], cospi[14], output[28], bit);
    step[29] = half_btf(cospi[18], output[18], cospi[46], output[29], bit);
    step[30] = half_btf(cospi[34], output[17], cospi[30], output[30], bit);
    step[31] = half_btf(cospi[2], output[16], cospi[62], output[31], bit);
    // Stage 3
    output[0] = step[0];
    output[1] = step[1];
    output[2] = step[2];
    output[3] = step[3];
    output[4] = step[4];
    output[5] = step[5];
    output[6] = step[6];
    output[7] = step[7];
    output[8] = half_btf(cospi[60], step[8], -cospi[4], step[15], bit);
    output[9] = half_btf(cospi[28], step[9], -cospi[36], step[14], bit);
    output[10] = half_btf(cospi[44], step[10], -cospi[20], step[13], bit);
    output[11] = half_btf(cospi[12], step[11], -cospi[52], step[12], bit);
    output[12] = half_btf(cospi[52], step[11], cospi[12], step[12], bit);
    output[13] = half_btf(cospi[20], step[10], cospi[44], step[13], bit);
    output[14] = half_btf(cospi[36], step[9], cospi[28], step[14], bit);
    output[15] = half_btf(cospi[4], step[8], cospi[60], step[15], bit);
    output[16] = clamp_value(step[16] + step[17], stage_range[3]);
    output[17] = clamp_value(step[16] - step[17], stage_range[3]);
    output[18] = clamp_value(-step[18] + step[19], stage_range[3]);
    output[19] = clamp_value(step[18] + step[19], stage_range[3]);
    output[20] = clamp_value(step[20] + step[21], stage_range[3]);
    output[21] = clamp_value(step[20] - step[21], stage_range[3]);
    output[22] = clamp_value(-step[22] + step[23], stage_range[3]);
    output[23] = clamp_value(step[22] + step[23], stage_range[3]);
    output[24] = clamp_value(step[24] + step[25], stage_range[3]);
    output[25] = clamp_value(step[24] - step[25], stage_range[3]);
    output[26] = clamp_value(-step[26] + step[27], stage_range[3]);
    output[27] = clamp_value(step[26] + step[27], stage_range[3]);
    output[28] = clamp_value(step[28] + step[29], stage_range[3]);
    output[29] = clamp_value(step[28] - step[29], stage_range[3]);
    output[30] = clamp_value(-step[30] + step[31], stage_range[3]);
    output[31] = clamp_value(step[30] + step[31], stage_range[3]);
    // Stage 4
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = half_btf(cospi[56], output[4], -cospi[8], output[7], bit);
    step[5] = half_btf(cospi[24], output[5], -cospi[40], output[6], bit);
    step[6] = half_btf(cospi[40], output[5], cospi[24], output[6], bit);
    step[7] = half_btf(cospi[8], output[4], cospi[56], output[7], bit);
    step[8] = clamp_value(output[8] + output[9], stage_range[4]);
    step[9] = clamp_value(output[8] - output[9], stage_range[4]);
    step[10] = clamp_value(-output[10] + output[11], stage_range[4]);
    step[11] = clamp_value(output[10] + output[11], stage_range[4]);
    step[12] = clamp_value(output[12] + output[13], stage_range[4]);
    step[13] = clamp_value(output[12] - output[13], stage_range[4]);
    step[14] = clamp_value(-output[14] + output[15], stage_range[4]);
    step[15] = clamp_value(output[14] + output[15], stage_range[4]);
    step[16] = output[16];
    step[17] = half_btf(-cospi[8], output[17], cospi[56], output[30], bit);
    step[18] = half_btf(-cospi[56], output[18], -cospi[8], output[29], bit);
    step[19] = output[19];
    step[20] = output[20];
    step[21] = half_btf(-cospi[40], output[21], cospi[24], output[26], bit);
    step[22] = half_btf(-cospi[24], output[22], -cospi[40], output[25], bit);
    step[23] = output[23];
    step[24] = output[24];
    step[25] = half_btf(-cospi[40], output[22], cospi[24], output[25], bit);
    step[26] = half_btf(cospi[24], output[21], cospi[40], output[26], bit);
    step[27] = output[27];
    step[28] = output[28];
    step[29] = half_btf(-cospi[8], output[18], cospi[56], output[29], bit);
    step[30] = half_btf(cospi[56], output[17], cospi[8], output[30], bit);
    step[31] = output[31];
    // Stage 5
    output[0] = half_btf(cospi[32], step[0], cospi[32], step[1], bit);
    output[1] = half_btf(cospi[32], step[0], -cospi[32], step[1], bit);
    output[2] = half_btf(cospi[48], step[2], -cospi[16], step[3], bit);
    output[3] = half_btf(cospi[16], step[2], cospi[48], step[3], bit);
    output[4] = clamp_value(step[4] + step[5], stage_range[5]);
    output[5] = clamp_value(step[4] - step[5], stage_range[5]);
    output[6] = clamp_value(-step[6] + step[7], stage_range[5]);
    output[7] = clamp_value(step[6] + step[7], stage_range[5]);
    output[8] = step[8];
    output[9] = half_btf(-cospi[16], step[9], cospi[48], step[14], bit);
    output[10] = half_btf(-cospi[48], step[10], -cospi[16], step[13], bit);
    output[11] = step[11];
    output[12] = step[12];
    output[13] = half_btf(-cospi[16], step[10], cospi[48], step[13], bit);
    output[14] = half_btf(cospi[48], step[9], cospi[16], step[14], bit);
    output[15] = step[15];
    output[16] = clamp_value(step[16] + step[19], stage_range[5]);
    output[17] = clamp_value(step[17] + step[18], stage_range[5]);
    output[18] = clamp_value(step[17] - step[18], stage_range[5]);
    output[19] = clamp_value(step[16] - step[19], stage_range[5]);
    output[20] = clamp_value(-step[20] + step[23], stage_range[5]);
    output[21] = clamp_value(-step[21] + step[22], stage_range[5]);
    output[22] = clamp_value(step[21] + step[22], stage_range[5]);
    output[23] = clamp_value(step[20] + step[23], stage_range[5]);
    output[24] = clamp_value(step[24] + step[27], stage_range[5]);
    output[25] = clamp_value(step[25] + step[26], stage_range[5]);
    output[26] = clamp_value(step[25] - step[26], stage_range[5]);
    output[27] = clamp_value(step[24] - step[27], stage_range[5]);
    output[28] = clamp_value(-step[28] + step[31], stage_range[5]);
    output[29] = clamp_value(-step[29] + step[30], stage_range[5]);
    output[30] = clamp_value(step[29] + step[30], stage_range[5]);
    output[31] = clamp_value(step[28] + step[31], stage_range[5]);
    // Stage 6
    step[0] = clamp_value(output[0] + output[3], stage_range[6]);
    step[1] = clamp_value(output[1] + output[2], stage_range[6]);
    step[2] = clamp_value(output[1] - output[2], stage_range[6]);
    step[3] = clamp_value(output[0] - output[3], stage_range[6]);
    step[4] = output[4];
    step[5] = half_btf(-cospi[32], output[5], cospi[32], output[6], bit);
    step[6] = half_btf(cospi[32], output[5], cospi[32], output[6], bit);
    step[7] = output[7];
    step[8] = clamp_value(output[8] + output[11], stage_range[6]);
    step[9] = clamp_value(output[9] + output[10], stage_range[6]);
    step[10] = clamp_value(output[9] - output[10], stage_range[6]);
    step[11] = clamp_value(output[8] - output[11], stage_range[6]);
    step[12] = clamp_value(-output[12] + output[15], stage_range[6]);
    step[13] = clamp_value(-output[13] + output[14], stage_range[6]);
    step[14] = clamp_value(output[13] + output[14], stage_range[6]);
    step[15] = clamp_value(output[12] + output[15], stage_range[6]);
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
    step[26] = half_btf(-cospi[16], output[21], cospi[48], output[26], bit);
    step[27] = half_btf(-cospi[16], output[20], cospi[48], output[27], bit);
    step[28] = half_btf(cospi[48], output[19], cospi[16], output[28], bit);
    step[29] = half_btf(cospi[48], output[18], cospi[16], output[29], bit);
    step[30] = output[30];
    step[31] = output[31];
    // Stage 7
    output[0] = clamp_value(step[0] + step[7], stage_range[7]);
    output[1] = clamp_value(step[1] + step[6], stage_range[7]);
    output[2] = clamp_value(step[2] + step[5], stage_range[7]);
    output[3] = clamp_value(step[3] + step[4], stage_range[7]);
    output[4] = clamp_value(step[3] - step[4], stage_range[7]);
    output[5] = clamp_value(step[2] - step[5], stage_range[7]);
    output[6] = clamp_value(step[1] - step[6], stage_range[7]);
    output[7] = clamp_value(step[0] - step[7], stage_range[7]);
    output[8] = step[8];
    output[9] = step[9];
    output[10] = half_btf(-cospi[32], step[10], cospi[32], step[13], bit);
    output[11] = half_btf(-cospi[32], step[11], cospi[32], step[12], bit);
    output[12] = half_btf(cospi[32], step[11], cospi[32], step[12], bit);
    output[13] = half_btf(cospi[32], step[10], cospi[32], step[13], bit);
    output[14] = step[14];
    output[15] = step[15];
    output[16] = clamp_value(step[16] + step[23], stage_range[7]);
    output[17] = clamp_value(step[17] + step[22], stage_range[7]);
    output[18] = clamp_value(step[18] + step[21], stage_range[7]);
    output[19] = clamp_value(step[19] + step[20], stage_range[7]);
    output[20] = clamp_value(step[19] - step[20], stage_range[7]);
    output[21] = clamp_value(step[18] - step[21], stage_range[7]);
    output[22] = clamp_value(step[17] - step[22], stage_range[7]);
    output[23] = clamp_value(step[16] - step[23], stage_range[7]);
    output[24] = clamp_value(-step[24] + step[31], stage_range[7]);
    output[25] = clamp_value(-step[25] + step[30], stage_range[7]);
    output[26] = clamp_value(-step[26] + step[29], stage_range[7]);
    output[27] = clamp_value(-step[27] + step[28], stage_range[7]);
    output[28] = clamp_value(step[27] + step[28], stage_range[7]);
    output[29] = clamp_value(step[26] + step[29], stage_range[7]);
    output[30] = clamp_value(step[25] + step[30], stage_range[7]);
    output[31] = clamp_value(step[24] + step[31], stage_range[7]);
    // Stage 8
    step[0] = clamp_value(output[0] + output[15], stage_range[8]);
    step[1] = clamp_value(output[1] + output[14], stage_range[8]);
    step[2] = clamp_value(output[2] + output[13], stage_range[8]);
    step[3] = clamp_value(output[3] + output[12], stage_range[8]);
    step[4] = clamp_value(output[4] + output[11], stage_range[8]);
    step[5] = clamp_value(output[5] + output[10], stage_range[8]);
    step[6] = clamp_value(output[6] + output[9], stage_range[8]);
    step[7] = clamp_value(output[7] + output[8], stage_range[8]);
    step[8] = clamp_value(output[7] - output[8], stage_range[8]);
    step[9] = clamp_value(output[6] - output[9], stage_range[8]);
    step[10] = clamp_value(output[5] - output[10], stage_range[8]);
    step[11] = clamp_value(output[4] - output[11], stage_range[8]);
    step[12] = clamp_value(output[3] - output[12], stage_range[8]);
    step[13] = clamp_value(output[2] - output[13], stage_range[8]);
    step[14] = clamp_value(output[1] - output[14], stage_range[8]);
    step[15] = clamp_value(output[0] - output[15], stage_range[8]);
    step[16] = output[16];
    step[17] = output[17];
    step[18] = output[18];
    step[19] = output[19];
    step[20] = half_btf(-cospi[32], output[20], cospi[32], output[27], bit);
    step[21] = half_btf(-cospi[32], output[21], cospi[32], output[26], bit);
    step[22] = half_btf(-cospi[32], output[22], cospi[32], output[25], bit);
    step[23] = half_btf(-cospi[32], output[23], cospi[32], output[24], bit);
    step[24] = half_btf(cospi[32], output[23], cospi[32], output[24], bit);
    step[25] = half_btf(cospi[32], output[22], cospi[32], output[25], bit);
    step[26] = half_btf(cospi[32], output[21], cospi[32], output[26], bit);
    step[27] = half_btf(cospi[32], output[20], cospi[32], output[27], bit);
    step[28] = output[28];
    step[29] = output[29];
    step[30] = output[30];
    step[31] = output[31];
    // Stage 9
    output[0] = clamp_value(step[0] + step[31], stage_range[9]);
    output[1] = clamp_value(step[1] + step[30], stage_range[9]);
    output[2] = clamp_value(step[2] + step[29], stage_range[9]);
    output[3] = clamp_value(step[3] + step[28], stage_range[9]);
    output[4] = clamp_value(step[4] + step[27], stage_range[9]);
    output[5] = clamp_value(step[5] + step[26], stage_range[9]);
    output[6] = clamp_value(step[6] + step[25], stage_range[9]);
    output[7] = clamp_value(step[7] + step[24], stage_range[9]);
    output[8] = clamp_value(step[8] + step[23], stage_range[9]);
    output[9] = clamp_value(step[9] + step[22], stage_range[9]);
    output[10] = clamp_value(step[10] + step[21], stage_range[9]);
    output[11] = clamp_value(step[11] + step[20], stage_range[9]);
    output[12] = clamp_value(step[12] + step[19], stage_range[9]);
    output[13] = clamp_value(step[13] + step[18], stage_range[9]);
    output[14] = clamp_value(step[14] + step[17], stage_range[9]);
    output[15] = clamp_value(step[15] + step[16], stage_range[9]);
    output[16] = clamp_value(step[15] - step[16], stage_range[9]);
    output[17] = clamp_value(step[14] - step[17], stage_range[9]);
    output[18] = clamp_value(step[13] - step[18], stage_range[9]);
    output[19] = clamp_value(step[12] - step[19], stage_range[9]);
    output[20] = clamp_value(step[11] - step[20], stage_range[9]);
    output[21] = clamp_value(step[10] - step[21], stage_range[9]);
    output[22] = clamp_value(step[9] - step[22], stage_range[9]);
    output[23] = clamp_value(step[8] - step[23], stage_range[9]);
    output[24] = clamp_value(step[7] - step[24], stage_range[9]);
    output[25] = clamp_value(step[6] - step[25], stage_range[9]);
    output[26] = clamp_value(step[5] - step[26], stage_range[9]);
    output[27] = clamp_value(step[4] - step[27], stage_range[9]);
    output[28] = clamp_value(step[3] - step[28], stage_range[9]);
    output[29] = clamp_value(step[2] - step[29], stage_range[9]);
    output[30] = clamp_value(step[1] - step[30], stage_range[9]);
    output[31] = clamp_value(step[0] - step[31], stage_range[9]);
}

pub(crate) fn idct64(input: &[i32], output: &mut [i32], cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 64] = input[..64].try_into().unwrap();
    let output: &mut [i32; 64] = (&mut output[..64]).try_into().unwrap();
    let stage_range: &[i8; 12] = stage_range[..12].try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 64];
    // Stage 1
    output[0] = input[0];
    output[1] = input[32];
    output[2] = input[16];
    output[3] = input[48];
    output[4] = input[8];
    output[5] = input[40];
    output[6] = input[24];
    output[7] = input[56];
    output[8] = input[4];
    output[9] = input[36];
    output[10] = input[20];
    output[11] = input[52];
    output[12] = input[12];
    output[13] = input[44];
    output[14] = input[28];
    output[15] = input[60];
    output[16] = input[2];
    output[17] = input[34];
    output[18] = input[18];
    output[19] = input[50];
    output[20] = input[10];
    output[21] = input[42];
    output[22] = input[26];
    output[23] = input[58];
    output[24] = input[6];
    output[25] = input[38];
    output[26] = input[22];
    output[27] = input[54];
    output[28] = input[14];
    output[29] = input[46];
    output[30] = input[30];
    output[31] = input[62];
    output[32] = input[1];
    output[33] = input[33];
    output[34] = input[17];
    output[35] = input[49];
    output[36] = input[9];
    output[37] = input[41];
    output[38] = input[25];
    output[39] = input[57];
    output[40] = input[5];
    output[41] = input[37];
    output[42] = input[21];
    output[43] = input[53];
    output[44] = input[13];
    output[45] = input[45];
    output[46] = input[29];
    output[47] = input[61];
    output[48] = input[3];
    output[49] = input[35];
    output[50] = input[19];
    output[51] = input[51];
    output[52] = input[11];
    output[53] = input[43];
    output[54] = input[27];
    output[55] = input[59];
    output[56] = input[7];
    output[57] = input[39];
    output[58] = input[23];
    output[59] = input[55];
    output[60] = input[15];
    output[61] = input[47];
    output[62] = input[31];
    output[63] = input[63];
    // Stage 2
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
    step[32] = half_btf(cospi[63], output[32], -cospi[1], output[63], bit);
    step[33] = half_btf(cospi[31], output[33], -cospi[33], output[62], bit);
    step[34] = half_btf(cospi[47], output[34], -cospi[17], output[61], bit);
    step[35] = half_btf(cospi[15], output[35], -cospi[49], output[60], bit);
    step[36] = half_btf(cospi[55], output[36], -cospi[9], output[59], bit);
    step[37] = half_btf(cospi[23], output[37], -cospi[41], output[58], bit);
    step[38] = half_btf(cospi[39], output[38], -cospi[25], output[57], bit);
    step[39] = half_btf(cospi[7], output[39], -cospi[57], output[56], bit);
    step[40] = half_btf(cospi[59], output[40], -cospi[5], output[55], bit);
    step[41] = half_btf(cospi[27], output[41], -cospi[37], output[54], bit);
    step[42] = half_btf(cospi[43], output[42], -cospi[21], output[53], bit);
    step[43] = half_btf(cospi[11], output[43], -cospi[53], output[52], bit);
    step[44] = half_btf(cospi[51], output[44], -cospi[13], output[51], bit);
    step[45] = half_btf(cospi[19], output[45], -cospi[45], output[50], bit);
    step[46] = half_btf(cospi[35], output[46], -cospi[29], output[49], bit);
    step[47] = half_btf(cospi[3], output[47], -cospi[61], output[48], bit);
    step[48] = half_btf(cospi[61], output[47], cospi[3], output[48], bit);
    step[49] = half_btf(cospi[29], output[46], cospi[35], output[49], bit);
    step[50] = half_btf(cospi[45], output[45], cospi[19], output[50], bit);
    step[51] = half_btf(cospi[13], output[44], cospi[51], output[51], bit);
    step[52] = half_btf(cospi[53], output[43], cospi[11], output[52], bit);
    step[53] = half_btf(cospi[21], output[42], cospi[43], output[53], bit);
    step[54] = half_btf(cospi[37], output[41], cospi[27], output[54], bit);
    step[55] = half_btf(cospi[5], output[40], cospi[59], output[55], bit);
    step[56] = half_btf(cospi[57], output[39], cospi[7], output[56], bit);
    step[57] = half_btf(cospi[25], output[38], cospi[39], output[57], bit);
    step[58] = half_btf(cospi[41], output[37], cospi[23], output[58], bit);
    step[59] = half_btf(cospi[9], output[36], cospi[55], output[59], bit);
    step[60] = half_btf(cospi[49], output[35], cospi[15], output[60], bit);
    step[61] = half_btf(cospi[17], output[34], cospi[47], output[61], bit);
    step[62] = half_btf(cospi[33], output[33], cospi[31], output[62], bit);
    step[63] = half_btf(cospi[1], output[32], cospi[63], output[63], bit);
    // Stage 3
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
    output[16] = half_btf(cospi[62], step[16], -cospi[2], step[31], bit);
    output[17] = half_btf(cospi[30], step[17], -cospi[34], step[30], bit);
    output[18] = half_btf(cospi[46], step[18], -cospi[18], step[29], bit);
    output[19] = half_btf(cospi[14], step[19], -cospi[50], step[28], bit);
    output[20] = half_btf(cospi[54], step[20], -cospi[10], step[27], bit);
    output[21] = half_btf(cospi[22], step[21], -cospi[42], step[26], bit);
    output[22] = half_btf(cospi[38], step[22], -cospi[26], step[25], bit);
    output[23] = half_btf(cospi[6], step[23], -cospi[58], step[24], bit);
    output[24] = half_btf(cospi[58], step[23], cospi[6], step[24], bit);
    output[25] = half_btf(cospi[26], step[22], cospi[38], step[25], bit);
    output[26] = half_btf(cospi[42], step[21], cospi[22], step[26], bit);
    output[27] = half_btf(cospi[10], step[20], cospi[54], step[27], bit);
    output[28] = half_btf(cospi[50], step[19], cospi[14], step[28], bit);
    output[29] = half_btf(cospi[18], step[18], cospi[46], step[29], bit);
    output[30] = half_btf(cospi[34], step[17], cospi[30], step[30], bit);
    output[31] = half_btf(cospi[2], step[16], cospi[62], step[31], bit);
    output[32] = clamp_value(step[32] + step[33], stage_range[3]);
    output[33] = clamp_value(step[32] - step[33], stage_range[3]);
    output[34] = clamp_value(-step[34] + step[35], stage_range[3]);
    output[35] = clamp_value(step[34] + step[35], stage_range[3]);
    output[36] = clamp_value(step[36] + step[37], stage_range[3]);
    output[37] = clamp_value(step[36] - step[37], stage_range[3]);
    output[38] = clamp_value(-step[38] + step[39], stage_range[3]);
    output[39] = clamp_value(step[38] + step[39], stage_range[3]);
    output[40] = clamp_value(step[40] + step[41], stage_range[3]);
    output[41] = clamp_value(step[40] - step[41], stage_range[3]);
    output[42] = clamp_value(-step[42] + step[43], stage_range[3]);
    output[43] = clamp_value(step[42] + step[43], stage_range[3]);
    output[44] = clamp_value(step[44] + step[45], stage_range[3]);
    output[45] = clamp_value(step[44] - step[45], stage_range[3]);
    output[46] = clamp_value(-step[46] + step[47], stage_range[3]);
    output[47] = clamp_value(step[46] + step[47], stage_range[3]);
    output[48] = clamp_value(step[48] + step[49], stage_range[3]);
    output[49] = clamp_value(step[48] - step[49], stage_range[3]);
    output[50] = clamp_value(-step[50] + step[51], stage_range[3]);
    output[51] = clamp_value(step[50] + step[51], stage_range[3]);
    output[52] = clamp_value(step[52] + step[53], stage_range[3]);
    output[53] = clamp_value(step[52] - step[53], stage_range[3]);
    output[54] = clamp_value(-step[54] + step[55], stage_range[3]);
    output[55] = clamp_value(step[54] + step[55], stage_range[3]);
    output[56] = clamp_value(step[56] + step[57], stage_range[3]);
    output[57] = clamp_value(step[56] - step[57], stage_range[3]);
    output[58] = clamp_value(-step[58] + step[59], stage_range[3]);
    output[59] = clamp_value(step[58] + step[59], stage_range[3]);
    output[60] = clamp_value(step[60] + step[61], stage_range[3]);
    output[61] = clamp_value(step[60] - step[61], stage_range[3]);
    output[62] = clamp_value(-step[62] + step[63], stage_range[3]);
    output[63] = clamp_value(step[62] + step[63], stage_range[3]);
    // Stage 4
    step[0] = output[0];
    step[1] = output[1];
    step[2] = output[2];
    step[3] = output[3];
    step[4] = output[4];
    step[5] = output[5];
    step[6] = output[6];
    step[7] = output[7];
    step[8] = half_btf(cospi[60], output[8], -cospi[4], output[15], bit);
    step[9] = half_btf(cospi[28], output[9], -cospi[36], output[14], bit);
    step[10] = half_btf(cospi[44], output[10], -cospi[20], output[13], bit);
    step[11] = half_btf(cospi[12], output[11], -cospi[52], output[12], bit);
    step[12] = half_btf(cospi[52], output[11], cospi[12], output[12], bit);
    step[13] = half_btf(cospi[20], output[10], cospi[44], output[13], bit);
    step[14] = half_btf(cospi[36], output[9], cospi[28], output[14], bit);
    step[15] = half_btf(cospi[4], output[8], cospi[60], output[15], bit);
    step[16] = clamp_value(output[16] + output[17], stage_range[4]);
    step[17] = clamp_value(output[16] - output[17], stage_range[4]);
    step[18] = clamp_value(-output[18] + output[19], stage_range[4]);
    step[19] = clamp_value(output[18] + output[19], stage_range[4]);
    step[20] = clamp_value(output[20] + output[21], stage_range[4]);
    step[21] = clamp_value(output[20] - output[21], stage_range[4]);
    step[22] = clamp_value(-output[22] + output[23], stage_range[4]);
    step[23] = clamp_value(output[22] + output[23], stage_range[4]);
    step[24] = clamp_value(output[24] + output[25], stage_range[4]);
    step[25] = clamp_value(output[24] - output[25], stage_range[4]);
    step[26] = clamp_value(-output[26] + output[27], stage_range[4]);
    step[27] = clamp_value(output[26] + output[27], stage_range[4]);
    step[28] = clamp_value(output[28] + output[29], stage_range[4]);
    step[29] = clamp_value(output[28] - output[29], stage_range[4]);
    step[30] = clamp_value(-output[30] + output[31], stage_range[4]);
    step[31] = clamp_value(output[30] + output[31], stage_range[4]);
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
    step[49] = half_btf(-cospi[52], output[46], cospi[12], output[49], bit);
    step[50] = half_btf(cospi[12], output[45], cospi[52], output[50], bit);
    step[51] = output[51];
    step[52] = output[52];
    step[53] = half_btf(-cospi[20], output[42], cospi[44], output[53], bit);
    step[54] = half_btf(cospi[44], output[41], cospi[20], output[54], bit);
    step[55] = output[55];
    step[56] = output[56];
    step[57] = half_btf(-cospi[36], output[38], cospi[28], output[57], bit);
    step[58] = half_btf(cospi[28], output[37], cospi[36], output[58], bit);
    step[59] = output[59];
    step[60] = output[60];
    step[61] = half_btf(-cospi[4], output[34], cospi[60], output[61], bit);
    step[62] = half_btf(cospi[60], output[33], cospi[4], output[62], bit);
    step[63] = output[63];
    // Stage 5
    output[0] = step[0];
    output[1] = step[1];
    output[2] = step[2];
    output[3] = step[3];
    output[4] = half_btf(cospi[56], step[4], -cospi[8], step[7], bit);
    output[5] = half_btf(cospi[24], step[5], -cospi[40], step[6], bit);
    output[6] = half_btf(cospi[40], step[5], cospi[24], step[6], bit);
    output[7] = half_btf(cospi[8], step[4], cospi[56], step[7], bit);
    output[8] = clamp_value(step[8] + step[9], stage_range[5]);
    output[9] = clamp_value(step[8] - step[9], stage_range[5]);
    output[10] = clamp_value(-step[10] + step[11], stage_range[5]);
    output[11] = clamp_value(step[10] + step[11], stage_range[5]);
    output[12] = clamp_value(step[12] + step[13], stage_range[5]);
    output[13] = clamp_value(step[12] - step[13], stage_range[5]);
    output[14] = clamp_value(-step[14] + step[15], stage_range[5]);
    output[15] = clamp_value(step[14] + step[15], stage_range[5]);
    output[16] = step[16];
    output[17] = half_btf(-cospi[8], step[17], cospi[56], step[30], bit);
    output[18] = half_btf(-cospi[56], step[18], -cospi[8], step[29], bit);
    output[19] = step[19];
    output[20] = step[20];
    output[21] = half_btf(-cospi[40], step[21], cospi[24], step[26], bit);
    output[22] = half_btf(-cospi[24], step[22], -cospi[40], step[25], bit);
    output[23] = step[23];
    output[24] = step[24];
    output[25] = half_btf(-cospi[40], step[22], cospi[24], step[25], bit);
    output[26] = half_btf(cospi[24], step[21], cospi[40], step[26], bit);
    output[27] = step[27];
    output[28] = step[28];
    output[29] = half_btf(-cospi[8], step[18], cospi[56], step[29], bit);
    output[30] = half_btf(cospi[56], step[17], cospi[8], step[30], bit);
    output[31] = step[31];
    output[32] = clamp_value(step[32] + step[35], stage_range[5]);
    output[33] = clamp_value(step[33] + step[34], stage_range[5]);
    output[34] = clamp_value(step[33] - step[34], stage_range[5]);
    output[35] = clamp_value(step[32] - step[35], stage_range[5]);
    output[36] = clamp_value(-step[36] + step[39], stage_range[5]);
    output[37] = clamp_value(-step[37] + step[38], stage_range[5]);
    output[38] = clamp_value(step[37] + step[38], stage_range[5]);
    output[39] = clamp_value(step[36] + step[39], stage_range[5]);
    output[40] = clamp_value(step[40] + step[43], stage_range[5]);
    output[41] = clamp_value(step[41] + step[42], stage_range[5]);
    output[42] = clamp_value(step[41] - step[42], stage_range[5]);
    output[43] = clamp_value(step[40] - step[43], stage_range[5]);
    output[44] = clamp_value(-step[44] + step[47], stage_range[5]);
    output[45] = clamp_value(-step[45] + step[46], stage_range[5]);
    output[46] = clamp_value(step[45] + step[46], stage_range[5]);
    output[47] = clamp_value(step[44] + step[47], stage_range[5]);
    output[48] = clamp_value(step[48] + step[51], stage_range[5]);
    output[49] = clamp_value(step[49] + step[50], stage_range[5]);
    output[50] = clamp_value(step[49] - step[50], stage_range[5]);
    output[51] = clamp_value(step[48] - step[51], stage_range[5]);
    output[52] = clamp_value(-step[52] + step[55], stage_range[5]);
    output[53] = clamp_value(-step[53] + step[54], stage_range[5]);
    output[54] = clamp_value(step[53] + step[54], stage_range[5]);
    output[55] = clamp_value(step[52] + step[55], stage_range[5]);
    output[56] = clamp_value(step[56] + step[59], stage_range[5]);
    output[57] = clamp_value(step[57] + step[58], stage_range[5]);
    output[58] = clamp_value(step[57] - step[58], stage_range[5]);
    output[59] = clamp_value(step[56] - step[59], stage_range[5]);
    output[60] = clamp_value(-step[60] + step[63], stage_range[5]);
    output[61] = clamp_value(-step[61] + step[62], stage_range[5]);
    output[62] = clamp_value(step[61] + step[62], stage_range[5]);
    output[63] = clamp_value(step[60] + step[63], stage_range[5]);
    // Stage 6
    step[0] = half_btf(cospi[32], output[0], cospi[32], output[1], bit);
    step[1] = half_btf(cospi[32], output[0], -cospi[32], output[1], bit);
    step[2] = half_btf(cospi[48], output[2], -cospi[16], output[3], bit);
    step[3] = half_btf(cospi[16], output[2], cospi[48], output[3], bit);
    step[4] = clamp_value(output[4] + output[5], stage_range[6]);
    step[5] = clamp_value(output[4] - output[5], stage_range[6]);
    step[6] = clamp_value(-output[6] + output[7], stage_range[6]);
    step[7] = clamp_value(output[6] + output[7], stage_range[6]);
    step[8] = output[8];
    step[9] = half_btf(-cospi[16], output[9], cospi[48], output[14], bit);
    step[10] = half_btf(-cospi[48], output[10], -cospi[16], output[13], bit);
    step[11] = output[11];
    step[12] = output[12];
    step[13] = half_btf(-cospi[16], output[10], cospi[48], output[13], bit);
    step[14] = half_btf(cospi[48], output[9], cospi[16], output[14], bit);
    step[15] = output[15];
    step[16] = clamp_value(output[16] + output[19], stage_range[6]);
    step[17] = clamp_value(output[17] + output[18], stage_range[6]);
    step[18] = clamp_value(output[17] - output[18], stage_range[6]);
    step[19] = clamp_value(output[16] - output[19], stage_range[6]);
    step[20] = clamp_value(-output[20] + output[23], stage_range[6]);
    step[21] = clamp_value(-output[21] + output[22], stage_range[6]);
    step[22] = clamp_value(output[21] + output[22], stage_range[6]);
    step[23] = clamp_value(output[20] + output[23], stage_range[6]);
    step[24] = clamp_value(output[24] + output[27], stage_range[6]);
    step[25] = clamp_value(output[25] + output[26], stage_range[6]);
    step[26] = clamp_value(output[25] - output[26], stage_range[6]);
    step[27] = clamp_value(output[24] - output[27], stage_range[6]);
    step[28] = clamp_value(-output[28] + output[31], stage_range[6]);
    step[29] = clamp_value(-output[29] + output[30], stage_range[6]);
    step[30] = clamp_value(output[29] + output[30], stage_range[6]);
    step[31] = clamp_value(output[28] + output[31], stage_range[6]);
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
    step[50] = half_btf(-cospi[40], output[45], cospi[24], output[50], bit);
    step[51] = half_btf(-cospi[40], output[44], cospi[24], output[51], bit);
    step[52] = half_btf(cospi[24], output[43], cospi[40], output[52], bit);
    step[53] = half_btf(cospi[24], output[42], cospi[40], output[53], bit);
    step[54] = output[54];
    step[55] = output[55];
    step[56] = output[56];
    step[57] = output[57];
    step[58] = half_btf(-cospi[8], output[37], cospi[56], output[58], bit);
    step[59] = half_btf(-cospi[8], output[36], cospi[56], output[59], bit);
    step[60] = half_btf(cospi[56], output[35], cospi[8], output[60], bit);
    step[61] = half_btf(cospi[56], output[34], cospi[8], output[61], bit);
    step[62] = output[62];
    step[63] = output[63];
    // Stage 7
    output[0] = clamp_value(step[0] + step[3], stage_range[7]);
    output[1] = clamp_value(step[1] + step[2], stage_range[7]);
    output[2] = clamp_value(step[1] - step[2], stage_range[7]);
    output[3] = clamp_value(step[0] - step[3], stage_range[7]);
    output[4] = step[4];
    output[5] = half_btf(-cospi[32], step[5], cospi[32], step[6], bit);
    output[6] = half_btf(cospi[32], step[5], cospi[32], step[6], bit);
    output[7] = step[7];
    output[8] = clamp_value(step[8] + step[11], stage_range[7]);
    output[9] = clamp_value(step[9] + step[10], stage_range[7]);
    output[10] = clamp_value(step[9] - step[10], stage_range[7]);
    output[11] = clamp_value(step[8] - step[11], stage_range[7]);
    output[12] = clamp_value(-step[12] + step[15], stage_range[7]);
    output[13] = clamp_value(-step[13] + step[14], stage_range[7]);
    output[14] = clamp_value(step[13] + step[14], stage_range[7]);
    output[15] = clamp_value(step[12] + step[15], stage_range[7]);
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
    output[26] = half_btf(-cospi[16], step[21], cospi[48], step[26], bit);
    output[27] = half_btf(-cospi[16], step[20], cospi[48], step[27], bit);
    output[28] = half_btf(cospi[48], step[19], cospi[16], step[28], bit);
    output[29] = half_btf(cospi[48], step[18], cospi[16], step[29], bit);
    output[30] = step[30];
    output[31] = step[31];
    output[32] = clamp_value(step[32] + step[39], stage_range[7]);
    output[33] = clamp_value(step[33] + step[38], stage_range[7]);
    output[34] = clamp_value(step[34] + step[37], stage_range[7]);
    output[35] = clamp_value(step[35] + step[36], stage_range[7]);
    output[36] = clamp_value(step[35] - step[36], stage_range[7]);
    output[37] = clamp_value(step[34] - step[37], stage_range[7]);
    output[38] = clamp_value(step[33] - step[38], stage_range[7]);
    output[39] = clamp_value(step[32] - step[39], stage_range[7]);
    output[40] = clamp_value(-step[40] + step[47], stage_range[7]);
    output[41] = clamp_value(-step[41] + step[46], stage_range[7]);
    output[42] = clamp_value(-step[42] + step[45], stage_range[7]);
    output[43] = clamp_value(-step[43] + step[44], stage_range[7]);
    output[44] = clamp_value(step[43] + step[44], stage_range[7]);
    output[45] = clamp_value(step[42] + step[45], stage_range[7]);
    output[46] = clamp_value(step[41] + step[46], stage_range[7]);
    output[47] = clamp_value(step[40] + step[47], stage_range[7]);
    output[48] = clamp_value(step[48] + step[55], stage_range[7]);
    output[49] = clamp_value(step[49] + step[54], stage_range[7]);
    output[50] = clamp_value(step[50] + step[53], stage_range[7]);
    output[51] = clamp_value(step[51] + step[52], stage_range[7]);
    output[52] = clamp_value(step[51] - step[52], stage_range[7]);
    output[53] = clamp_value(step[50] - step[53], stage_range[7]);
    output[54] = clamp_value(step[49] - step[54], stage_range[7]);
    output[55] = clamp_value(step[48] - step[55], stage_range[7]);
    output[56] = clamp_value(-step[56] + step[63], stage_range[7]);
    output[57] = clamp_value(-step[57] + step[62], stage_range[7]);
    output[58] = clamp_value(-step[58] + step[61], stage_range[7]);
    output[59] = clamp_value(-step[59] + step[60], stage_range[7]);
    output[60] = clamp_value(step[59] + step[60], stage_range[7]);
    output[61] = clamp_value(step[58] + step[61], stage_range[7]);
    output[62] = clamp_value(step[57] + step[62], stage_range[7]);
    output[63] = clamp_value(step[56] + step[63], stage_range[7]);
    // Stage 8
    step[0] = clamp_value(output[0] + output[7], stage_range[8]);
    step[1] = clamp_value(output[1] + output[6], stage_range[8]);
    step[2] = clamp_value(output[2] + output[5], stage_range[8]);
    step[3] = clamp_value(output[3] + output[4], stage_range[8]);
    step[4] = clamp_value(output[3] - output[4], stage_range[8]);
    step[5] = clamp_value(output[2] - output[5], stage_range[8]);
    step[6] = clamp_value(output[1] - output[6], stage_range[8]);
    step[7] = clamp_value(output[0] - output[7], stage_range[8]);
    step[8] = output[8];
    step[9] = output[9];
    step[10] = half_btf(-cospi[32], output[10], cospi[32], output[13], bit);
    step[11] = half_btf(-cospi[32], output[11], cospi[32], output[12], bit);
    step[12] = half_btf(cospi[32], output[11], cospi[32], output[12], bit);
    step[13] = half_btf(cospi[32], output[10], cospi[32], output[13], bit);
    step[14] = output[14];
    step[15] = output[15];
    step[16] = clamp_value(output[16] + output[23], stage_range[8]);
    step[17] = clamp_value(output[17] + output[22], stage_range[8]);
    step[18] = clamp_value(output[18] + output[21], stage_range[8]);
    step[19] = clamp_value(output[19] + output[20], stage_range[8]);
    step[20] = clamp_value(output[19] - output[20], stage_range[8]);
    step[21] = clamp_value(output[18] - output[21], stage_range[8]);
    step[22] = clamp_value(output[17] - output[22], stage_range[8]);
    step[23] = clamp_value(output[16] - output[23], stage_range[8]);
    step[24] = clamp_value(-output[24] + output[31], stage_range[8]);
    step[25] = clamp_value(-output[25] + output[30], stage_range[8]);
    step[26] = clamp_value(-output[26] + output[29], stage_range[8]);
    step[27] = clamp_value(-output[27] + output[28], stage_range[8]);
    step[28] = clamp_value(output[27] + output[28], stage_range[8]);
    step[29] = clamp_value(output[26] + output[29], stage_range[8]);
    step[30] = clamp_value(output[25] + output[30], stage_range[8]);
    step[31] = clamp_value(output[24] + output[31], stage_range[8]);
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
    step[52] = half_btf(-cospi[16], output[43], cospi[48], output[52], bit);
    step[53] = half_btf(-cospi[16], output[42], cospi[48], output[53], bit);
    step[54] = half_btf(-cospi[16], output[41], cospi[48], output[54], bit);
    step[55] = half_btf(-cospi[16], output[40], cospi[48], output[55], bit);
    step[56] = half_btf(cospi[48], output[39], cospi[16], output[56], bit);
    step[57] = half_btf(cospi[48], output[38], cospi[16], output[57], bit);
    step[58] = half_btf(cospi[48], output[37], cospi[16], output[58], bit);
    step[59] = half_btf(cospi[48], output[36], cospi[16], output[59], bit);
    step[60] = output[60];
    step[61] = output[61];
    step[62] = output[62];
    step[63] = output[63];
    // Stage 9
    output[0] = clamp_value(step[0] + step[15], stage_range[9]);
    output[1] = clamp_value(step[1] + step[14], stage_range[9]);
    output[2] = clamp_value(step[2] + step[13], stage_range[9]);
    output[3] = clamp_value(step[3] + step[12], stage_range[9]);
    output[4] = clamp_value(step[4] + step[11], stage_range[9]);
    output[5] = clamp_value(step[5] + step[10], stage_range[9]);
    output[6] = clamp_value(step[6] + step[9], stage_range[9]);
    output[7] = clamp_value(step[7] + step[8], stage_range[9]);
    output[8] = clamp_value(step[7] - step[8], stage_range[9]);
    output[9] = clamp_value(step[6] - step[9], stage_range[9]);
    output[10] = clamp_value(step[5] - step[10], stage_range[9]);
    output[11] = clamp_value(step[4] - step[11], stage_range[9]);
    output[12] = clamp_value(step[3] - step[12], stage_range[9]);
    output[13] = clamp_value(step[2] - step[13], stage_range[9]);
    output[14] = clamp_value(step[1] - step[14], stage_range[9]);
    output[15] = clamp_value(step[0] - step[15], stage_range[9]);
    output[16] = step[16];
    output[17] = step[17];
    output[18] = step[18];
    output[19] = step[19];
    output[20] = half_btf(-cospi[32], step[20], cospi[32], step[27], bit);
    output[21] = half_btf(-cospi[32], step[21], cospi[32], step[26], bit);
    output[22] = half_btf(-cospi[32], step[22], cospi[32], step[25], bit);
    output[23] = half_btf(-cospi[32], step[23], cospi[32], step[24], bit);
    output[24] = half_btf(cospi[32], step[23], cospi[32], step[24], bit);
    output[25] = half_btf(cospi[32], step[22], cospi[32], step[25], bit);
    output[26] = half_btf(cospi[32], step[21], cospi[32], step[26], bit);
    output[27] = half_btf(cospi[32], step[20], cospi[32], step[27], bit);
    output[28] = step[28];
    output[29] = step[29];
    output[30] = step[30];
    output[31] = step[31];
    output[32] = clamp_value(step[32] + step[47], stage_range[9]);
    output[33] = clamp_value(step[33] + step[46], stage_range[9]);
    output[34] = clamp_value(step[34] + step[45], stage_range[9]);
    output[35] = clamp_value(step[35] + step[44], stage_range[9]);
    output[36] = clamp_value(step[36] + step[43], stage_range[9]);
    output[37] = clamp_value(step[37] + step[42], stage_range[9]);
    output[38] = clamp_value(step[38] + step[41], stage_range[9]);
    output[39] = clamp_value(step[39] + step[40], stage_range[9]);
    output[40] = clamp_value(step[39] - step[40], stage_range[9]);
    output[41] = clamp_value(step[38] - step[41], stage_range[9]);
    output[42] = clamp_value(step[37] - step[42], stage_range[9]);
    output[43] = clamp_value(step[36] - step[43], stage_range[9]);
    output[44] = clamp_value(step[35] - step[44], stage_range[9]);
    output[45] = clamp_value(step[34] - step[45], stage_range[9]);
    output[46] = clamp_value(step[33] - step[46], stage_range[9]);
    output[47] = clamp_value(step[32] - step[47], stage_range[9]);
    output[48] = clamp_value(-step[48] + step[63], stage_range[9]);
    output[49] = clamp_value(-step[49] + step[62], stage_range[9]);
    output[50] = clamp_value(-step[50] + step[61], stage_range[9]);
    output[51] = clamp_value(-step[51] + step[60], stage_range[9]);
    output[52] = clamp_value(-step[52] + step[59], stage_range[9]);
    output[53] = clamp_value(-step[53] + step[58], stage_range[9]);
    output[54] = clamp_value(-step[54] + step[57], stage_range[9]);
    output[55] = clamp_value(-step[55] + step[56], stage_range[9]);
    output[56] = clamp_value(step[55] + step[56], stage_range[9]);
    output[57] = clamp_value(step[54] + step[57], stage_range[9]);
    output[58] = clamp_value(step[53] + step[58], stage_range[9]);
    output[59] = clamp_value(step[52] + step[59], stage_range[9]);
    output[60] = clamp_value(step[51] + step[60], stage_range[9]);
    output[61] = clamp_value(step[50] + step[61], stage_range[9]);
    output[62] = clamp_value(step[49] + step[62], stage_range[9]);
    output[63] = clamp_value(step[48] + step[63], stage_range[9]);
    // Stage 10
    step[0] = clamp_value(output[0] + output[31], stage_range[10]);
    step[1] = clamp_value(output[1] + output[30], stage_range[10]);
    step[2] = clamp_value(output[2] + output[29], stage_range[10]);
    step[3] = clamp_value(output[3] + output[28], stage_range[10]);
    step[4] = clamp_value(output[4] + output[27], stage_range[10]);
    step[5] = clamp_value(output[5] + output[26], stage_range[10]);
    step[6] = clamp_value(output[6] + output[25], stage_range[10]);
    step[7] = clamp_value(output[7] + output[24], stage_range[10]);
    step[8] = clamp_value(output[8] + output[23], stage_range[10]);
    step[9] = clamp_value(output[9] + output[22], stage_range[10]);
    step[10] = clamp_value(output[10] + output[21], stage_range[10]);
    step[11] = clamp_value(output[11] + output[20], stage_range[10]);
    step[12] = clamp_value(output[12] + output[19], stage_range[10]);
    step[13] = clamp_value(output[13] + output[18], stage_range[10]);
    step[14] = clamp_value(output[14] + output[17], stage_range[10]);
    step[15] = clamp_value(output[15] + output[16], stage_range[10]);
    step[16] = clamp_value(output[15] - output[16], stage_range[10]);
    step[17] = clamp_value(output[14] - output[17], stage_range[10]);
    step[18] = clamp_value(output[13] - output[18], stage_range[10]);
    step[19] = clamp_value(output[12] - output[19], stage_range[10]);
    step[20] = clamp_value(output[11] - output[20], stage_range[10]);
    step[21] = clamp_value(output[10] - output[21], stage_range[10]);
    step[22] = clamp_value(output[9] - output[22], stage_range[10]);
    step[23] = clamp_value(output[8] - output[23], stage_range[10]);
    step[24] = clamp_value(output[7] - output[24], stage_range[10]);
    step[25] = clamp_value(output[6] - output[25], stage_range[10]);
    step[26] = clamp_value(output[5] - output[26], stage_range[10]);
    step[27] = clamp_value(output[4] - output[27], stage_range[10]);
    step[28] = clamp_value(output[3] - output[28], stage_range[10]);
    step[29] = clamp_value(output[2] - output[29], stage_range[10]);
    step[30] = clamp_value(output[1] - output[30], stage_range[10]);
    step[31] = clamp_value(output[0] - output[31], stage_range[10]);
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
    step[48] = half_btf(cospi[32], output[47], cospi[32], output[48], bit);
    step[49] = half_btf(cospi[32], output[46], cospi[32], output[49], bit);
    step[50] = half_btf(cospi[32], output[45], cospi[32], output[50], bit);
    step[51] = half_btf(cospi[32], output[44], cospi[32], output[51], bit);
    step[52] = half_btf(cospi[32], output[43], cospi[32], output[52], bit);
    step[53] = half_btf(cospi[32], output[42], cospi[32], output[53], bit);
    step[54] = half_btf(cospi[32], output[41], cospi[32], output[54], bit);
    step[55] = half_btf(cospi[32], output[40], cospi[32], output[55], bit);
    step[56] = output[56];
    step[57] = output[57];
    step[58] = output[58];
    step[59] = output[59];
    step[60] = output[60];
    step[61] = output[61];
    step[62] = output[62];
    step[63] = output[63];
    // Stage 11
    output[0] = clamp_value(step[0] + step[63], stage_range[11]);
    output[1] = clamp_value(step[1] + step[62], stage_range[11]);
    output[2] = clamp_value(step[2] + step[61], stage_range[11]);
    output[3] = clamp_value(step[3] + step[60], stage_range[11]);
    output[4] = clamp_value(step[4] + step[59], stage_range[11]);
    output[5] = clamp_value(step[5] + step[58], stage_range[11]);
    output[6] = clamp_value(step[6] + step[57], stage_range[11]);
    output[7] = clamp_value(step[7] + step[56], stage_range[11]);
    output[8] = clamp_value(step[8] + step[55], stage_range[11]);
    output[9] = clamp_value(step[9] + step[54], stage_range[11]);
    output[10] = clamp_value(step[10] + step[53], stage_range[11]);
    output[11] = clamp_value(step[11] + step[52], stage_range[11]);
    output[12] = clamp_value(step[12] + step[51], stage_range[11]);
    output[13] = clamp_value(step[13] + step[50], stage_range[11]);
    output[14] = clamp_value(step[14] + step[49], stage_range[11]);
    output[15] = clamp_value(step[15] + step[48], stage_range[11]);
    output[16] = clamp_value(step[16] + step[47], stage_range[11]);
    output[17] = clamp_value(step[17] + step[46], stage_range[11]);
    output[18] = clamp_value(step[18] + step[45], stage_range[11]);
    output[19] = clamp_value(step[19] + step[44], stage_range[11]);
    output[20] = clamp_value(step[20] + step[43], stage_range[11]);
    output[21] = clamp_value(step[21] + step[42], stage_range[11]);
    output[22] = clamp_value(step[22] + step[41], stage_range[11]);
    output[23] = clamp_value(step[23] + step[40], stage_range[11]);
    output[24] = clamp_value(step[24] + step[39], stage_range[11]);
    output[25] = clamp_value(step[25] + step[38], stage_range[11]);
    output[26] = clamp_value(step[26] + step[37], stage_range[11]);
    output[27] = clamp_value(step[27] + step[36], stage_range[11]);
    output[28] = clamp_value(step[28] + step[35], stage_range[11]);
    output[29] = clamp_value(step[29] + step[34], stage_range[11]);
    output[30] = clamp_value(step[30] + step[33], stage_range[11]);
    output[31] = clamp_value(step[31] + step[32], stage_range[11]);
    output[32] = clamp_value(step[31] - step[32], stage_range[11]);
    output[33] = clamp_value(step[30] - step[33], stage_range[11]);
    output[34] = clamp_value(step[29] - step[34], stage_range[11]);
    output[35] = clamp_value(step[28] - step[35], stage_range[11]);
    output[36] = clamp_value(step[27] - step[36], stage_range[11]);
    output[37] = clamp_value(step[26] - step[37], stage_range[11]);
    output[38] = clamp_value(step[25] - step[38], stage_range[11]);
    output[39] = clamp_value(step[24] - step[39], stage_range[11]);
    output[40] = clamp_value(step[23] - step[40], stage_range[11]);
    output[41] = clamp_value(step[22] - step[41], stage_range[11]);
    output[42] = clamp_value(step[21] - step[42], stage_range[11]);
    output[43] = clamp_value(step[20] - step[43], stage_range[11]);
    output[44] = clamp_value(step[19] - step[44], stage_range[11]);
    output[45] = clamp_value(step[18] - step[45], stage_range[11]);
    output[46] = clamp_value(step[17] - step[46], stage_range[11]);
    output[47] = clamp_value(step[16] - step[47], stage_range[11]);
    output[48] = clamp_value(step[15] - step[48], stage_range[11]);
    output[49] = clamp_value(step[14] - step[49], stage_range[11]);
    output[50] = clamp_value(step[13] - step[50], stage_range[11]);
    output[51] = clamp_value(step[12] - step[51], stage_range[11]);
    output[52] = clamp_value(step[11] - step[52], stage_range[11]);
    output[53] = clamp_value(step[10] - step[53], stage_range[11]);
    output[54] = clamp_value(step[9] - step[54], stage_range[11]);
    output[55] = clamp_value(step[8] - step[55], stage_range[11]);
    output[56] = clamp_value(step[7] - step[56], stage_range[11]);
    output[57] = clamp_value(step[6] - step[57], stage_range[11]);
    output[58] = clamp_value(step[5] - step[58], stage_range[11]);
    output[59] = clamp_value(step[4] - step[59], stage_range[11]);
    output[60] = clamp_value(step[3] - step[60], stage_range[11]);
    output[61] = clamp_value(step[2] - step[61], stage_range[11]);
    output[62] = clamp_value(step[1] - step[62], stage_range[11]);
    output[63] = clamp_value(step[0] - step[63], stage_range[11]);
}

pub(crate) fn iadst8(input: &[i32], output: &mut [i32], cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 8] = input[..8].try_into().unwrap();
    let output: &mut [i32; 8] = (&mut output[..8]).try_into().unwrap();
    let stage_range: &[i8; 6] = stage_range[..6].try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 8];
    // Stage 1
    output[0] = input[7];
    output[1] = input[0];
    output[2] = input[5];
    output[3] = input[2];
    output[4] = input[3];
    output[5] = input[4];
    output[6] = input[1];
    output[7] = input[6];
    // Stage 2
    step[0] = half_btf(cospi[4], output[0], cospi[60], output[1], bit);
    step[1] = half_btf(cospi[60], output[0], -cospi[4], output[1], bit);
    step[2] = half_btf(cospi[20], output[2], cospi[44], output[3], bit);
    step[3] = half_btf(cospi[44], output[2], -cospi[20], output[3], bit);
    step[4] = half_btf(cospi[36], output[4], cospi[28], output[5], bit);
    step[5] = half_btf(cospi[28], output[4], -cospi[36], output[5], bit);
    step[6] = half_btf(cospi[52], output[6], cospi[12], output[7], bit);
    step[7] = half_btf(cospi[12], output[6], -cospi[52], output[7], bit);
    // Stage 3
    output[0] = clamp_value(step[0] + step[4], stage_range[3]);
    output[1] = clamp_value(step[1] + step[5], stage_range[3]);
    output[2] = clamp_value(step[2] + step[6], stage_range[3]);
    output[3] = clamp_value(step[3] + step[7], stage_range[3]);
    output[4] = clamp_value(step[0] - step[4], stage_range[3]);
    output[5] = clamp_value(step[1] - step[5], stage_range[3]);
    output[6] = clamp_value(step[2] - step[6], stage_range[3]);
    output[7] = clamp_value(step[3] - step[7], stage_range[3]);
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
    output[0] = clamp_value(step[0] + step[2], stage_range[5]);
    output[1] = clamp_value(step[1] + step[3], stage_range[5]);
    output[2] = clamp_value(step[0] - step[2], stage_range[5]);
    output[3] = clamp_value(step[1] - step[3], stage_range[5]);
    output[4] = clamp_value(step[4] + step[6], stage_range[5]);
    output[5] = clamp_value(step[5] + step[7], stage_range[5]);
    output[6] = clamp_value(step[4] - step[6], stage_range[5]);
    output[7] = clamp_value(step[5] - step[7], stage_range[5]);
    // Stage 6
    step[0] = output[0];
    step[1] = output[1];
    step[2] = half_btf(cospi[32], output[2], cospi[32], output[3], bit);
    step[3] = half_btf(cospi[32], output[2], -cospi[32], output[3], bit);
    step[4] = output[4];
    step[5] = output[5];
    step[6] = half_btf(cospi[32], output[6], cospi[32], output[7], bit);
    step[7] = half_btf(cospi[32], output[6], -cospi[32], output[7], bit);
    output[0] = step[0];
    output[1] = -step[4];
    output[2] = step[6];
    output[3] = -step[2];
    output[4] = step[3];
    output[5] = -step[7];
    output[6] = step[5];
    output[7] = -step[1];
}

pub(crate) fn iadst16(input: &[i32], output: &mut [i32], cos_bit: i8, stage_range: &[i8]) {
    let input: &[i32; 16] = input[..16].try_into().unwrap();
    let output: &mut [i32; 16] = (&mut output[..16]).try_into().unwrap();
    let stage_range: &[i8; 8] = stage_range[..8].try_into().unwrap();
    let bit = i32::from(cos_bit);
    let cospi = cospi_slice(bit);
    let mut step = [0i32; 16];
    // Stage 1
    output[0] = input[15];
    output[1] = input[0];
    output[2] = input[13];
    output[3] = input[2];
    output[4] = input[11];
    output[5] = input[4];
    output[6] = input[9];
    output[7] = input[6];
    output[8] = input[7];
    output[9] = input[8];
    output[10] = input[5];
    output[11] = input[10];
    output[12] = input[3];
    output[13] = input[12];
    output[14] = input[1];
    output[15] = input[14];
    // Stage 2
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
    // Stage 3
    output[0] = clamp_value(step[0] + step[8], stage_range[3]);
    output[1] = clamp_value(step[1] + step[9], stage_range[3]);
    output[2] = clamp_value(step[2] + step[10], stage_range[3]);
    output[3] = clamp_value(step[3] + step[11], stage_range[3]);
    output[4] = clamp_value(step[4] + step[12], stage_range[3]);
    output[5] = clamp_value(step[5] + step[13], stage_range[3]);
    output[6] = clamp_value(step[6] + step[14], stage_range[3]);
    output[7] = clamp_value(step[7] + step[15], stage_range[3]);
    output[8] = clamp_value(step[0] - step[8], stage_range[3]);
    output[9] = clamp_value(step[1] - step[9], stage_range[3]);
    output[10] = clamp_value(step[2] - step[10], stage_range[3]);
    output[11] = clamp_value(step[3] - step[11], stage_range[3]);
    output[12] = clamp_value(step[4] - step[12], stage_range[3]);
    output[13] = clamp_value(step[5] - step[13], stage_range[3]);
    output[14] = clamp_value(step[6] - step[14], stage_range[3]);
    output[15] = clamp_value(step[7] - step[15], stage_range[3]);
    // Stage 4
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
    // Stage 5
    output[0] = clamp_value(step[0] + step[4], stage_range[5]);
    output[1] = clamp_value(step[1] + step[5], stage_range[5]);
    output[2] = clamp_value(step[2] + step[6], stage_range[5]);
    output[3] = clamp_value(step[3] + step[7], stage_range[5]);
    output[4] = clamp_value(step[0] - step[4], stage_range[5]);
    output[5] = clamp_value(step[1] - step[5], stage_range[5]);
    output[6] = clamp_value(step[2] - step[6], stage_range[5]);
    output[7] = clamp_value(step[3] - step[7], stage_range[5]);
    output[8] = clamp_value(step[8] + step[12], stage_range[5]);
    output[9] = clamp_value(step[9] + step[13], stage_range[5]);
    output[10] = clamp_value(step[10] + step[14], stage_range[5]);
    output[11] = clamp_value(step[11] + step[15], stage_range[5]);
    output[12] = clamp_value(step[8] - step[12], stage_range[5]);
    output[13] = clamp_value(step[9] - step[13], stage_range[5]);
    output[14] = clamp_value(step[10] - step[14], stage_range[5]);
    output[15] = clamp_value(step[11] - step[15], stage_range[5]);
    // Stage 6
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
    // Stage 7
    output[0] = clamp_value(step[0] + step[2], stage_range[7]);
    output[1] = clamp_value(step[1] + step[3], stage_range[7]);
    output[2] = clamp_value(step[0] - step[2], stage_range[7]);
    output[3] = clamp_value(step[1] - step[3], stage_range[7]);
    output[4] = clamp_value(step[4] + step[6], stage_range[7]);
    output[5] = clamp_value(step[5] + step[7], stage_range[7]);
    output[6] = clamp_value(step[4] - step[6], stage_range[7]);
    output[7] = clamp_value(step[5] - step[7], stage_range[7]);
    output[8] = clamp_value(step[8] + step[10], stage_range[7]);
    output[9] = clamp_value(step[9] + step[11], stage_range[7]);
    output[10] = clamp_value(step[8] - step[10], stage_range[7]);
    output[11] = clamp_value(step[9] - step[11], stage_range[7]);
    output[12] = clamp_value(step[12] + step[14], stage_range[7]);
    output[13] = clamp_value(step[13] + step[15], stage_range[7]);
    output[14] = clamp_value(step[12] - step[14], stage_range[7]);
    output[15] = clamp_value(step[13] - step[15], stage_range[7]);
    // Stage 8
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
    output[0] = step[0];
    output[1] = -step[8];
    output[2] = step[12];
    output[3] = -step[4];
    output[4] = step[6];
    output[5] = -step[14];
    output[6] = step[10];
    output[7] = -step[2];
    output[8] = step[3];
    output[9] = -step[11];
    output[10] = step[15];
    output[11] = -step[7];
    output[12] = step[5];
    output[13] = -step[13];
    output[14] = step[9];
    output[15] = -step[1];
}

pub(crate) fn iadst4(input: &[i32], output: &mut [i32], cos_bit: i8, _stage_range: &[i8]) {
    let input: &[i32; 4] = input[..4].try_into().unwrap();
    let output: &mut [i32; 4] = (&mut output[..4]).try_into().unwrap();
    let bit = i32::from(cos_bit);
    let sinpi = sinpi_slice(bit);
    let mut x0 = i64::from(input[0]);
    let mut x1 = i64::from(input[1]);
    let mut x2 = i64::from(input[2]);
    let mut x3 = i64::from(input[3]);
    if (x0 | x1 | x2 | x3) == 0 {
        output.fill(0);
        return;
    }
    c_assert!(
        sinpi[1] + sinpi[2] == sinpi[4],
        c"sinpi[1] + sinpi[2] == sinpi[4]",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        672,
        c"av1_iadst4"
    );
    let mut s0 = i64::from(sinpi[1]) * x0;
    let mut s1 = i64::from(sinpi[2]) * x0;
    let s2_init = i64::from(sinpi[3]) * x1;
    let s3_init = i64::from(sinpi[4]) * x2;
    let s4 = i64::from(sinpi[1]) * x2;
    let s5 = i64::from(sinpi[2]) * x3;
    let s6 = i64::from(sinpi[4]) * x3;
    let s7 = x0 - x2 + x3;
    s0 += s3_init;
    s1 -= s4;
    let s3 = s2_init;
    let s2 = i64::from(sinpi[3]) * s7;
    s0 += s5;
    s1 -= s6;
    x0 = s0 + s3;
    x1 = s1 + s3;
    x2 = s2;
    x3 = s0 + s1;
    x3 -= s3;
    output[0] = round_shift(x0, bit);
    output[1] = round_shift(x1, bit);
    output[2] = round_shift(x2, bit);
    output[3] = round_shift(x3, bit);
}

pub(crate) fn iidentity4(input: &[i32], output: &mut [i32], _cos_bit: i8, stage_range: &[i8]) {
    for (out, &inp) in output[..4].iter_mut().zip(&input[..4]) {
        *out = round_shift(i64::from(NewSqrt2) * i64::from(inp), NewSqrt2Bits);
    }
    c_assert!(
        i32::from(stage_range[0]) + 12 <= 32,
        c"stage_range[0] + NewSqrt2Bits <= 32",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        1036,
        c"av1_iidentity4_c"
    );
}

pub(crate) fn iidentity8(input: &[i32], output: &mut [i32], _cos_bit: i8, _stage_range: &[i8]) {
    for (out, &inp) in output[..8].iter_mut().zip(&input[..8]) {
        *out = (i64::from(inp) * 2) as i32;
    }
}

pub(crate) fn iidentity16(input: &[i32], output: &mut [i32], _cos_bit: i8, stage_range: &[i8]) {
    for (out, &inp) in output[..16].iter_mut().zip(&input[..16]) {
        *out = round_shift(i64::from(NewSqrt2) * 2 * i64::from(inp), NewSqrt2Bits);
    }
    c_assert!(
        i32::from(stage_range[0]) + 12 <= 32,
        c"stage_range[0] + NewSqrt2Bits <= 32",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        1052,
        c"av1_iidentity16_c"
    );
}

pub(crate) fn iidentity32(input: &[i32], output: &mut [i32], _cos_bit: i8, _stage_range: &[i8]) {
    for (out, &inp) in output[..32].iter_mut().zip(&input[..32]) {
        *out = (i64::from(inp) * 4) as i32;
    }
}

// SAFETY: caller guarantees `input` points to 4 readable `i32` values,
// `output` points to 4 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 4 readable `i8` values.
pub unsafe extern "C-unwind" fn av1_idct4(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        18,
        c"av1_idct4"
    );
    let inp = input.cast::<[i32; 4]>().read();
    let mut out = [0i32; 4];
    idct4(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 4),
    );
    output.cast::<[i32; 4]>().write(out);
}

// SAFETY: caller guarantees `input` points to 8 readable `i32` values,
// `output` points to 8 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 6 readable `i8` values.
pub unsafe extern "C-unwind" fn av1_idct8(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        59,
        c"av1_idct8"
    );
    let inp = input.cast::<[i32; 8]>().read();
    let mut out = [0i32; 8];
    idct8(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 6),
    );
    output.cast::<[i32; 8]>().write(out);
}

// SAFETY: caller guarantees `input` points to 16 readable `i32` values,
// `output` points to 16 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 8 readable `i8` values.
pub unsafe extern "C-unwind" fn av1_idct16(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        140,
        c"av1_idct16"
    );
    let inp = input.cast::<[i32; 16]>().read();
    let mut out = [0i32; 16];
    idct16(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 8),
    );
    output.cast::<[i32; 16]>().write(out);
}

// SAFETY: caller guarantees `input` points to 32 readable `i32` values,
// `output` points to 32 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 10 readable `i8` values.
pub unsafe extern "C-unwind" fn av1_idct32(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        305,
        c"av1_idct32"
    );
    let inp = input.cast::<[i32; 32]>().read();
    let mut out = [0i32; 32];
    idct32(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 10),
    );
    output.cast::<[i32; 32]>().write(out);
}

// SAFETY: caller guarantees `input` points to 64 readable `i32` values,
// `output` points to 64 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 12 readable `i8` values.
pub unsafe extern "C-unwind" fn av1_idct64(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        1064,
        c"av1_idct64"
    );
    let inp = input.cast::<[i32; 64]>().read();
    let mut out = [0i32; 64];
    idct64(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 12),
    );
    output.cast::<[i32; 64]>().write(out);
}

// SAFETY: caller guarantees `input` points to 4 readable `i32` values,
// `output` points to 4 writable (possibly uninitialized) `i32` values, `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_iadst4(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 4]>().read();
    let mut out = [0i32; 4];
    iadst4(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 4]>().write(out);
}

// SAFETY: caller guarantees `input` points to 8 readable `i32` values,
// `output` points to 8 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 6 readable `i8` values.
pub unsafe extern "C-unwind" fn av1_iadst8(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        715,
        c"av1_iadst8"
    );
    let inp = input.cast::<[i32; 8]>().read();
    let mut out = [0i32; 8];
    iadst8(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 6),
    );
    output.cast::<[i32; 8]>().write(out);
}

// SAFETY: caller guarantees `input` points to 16 readable `i32` values,
// `output` points to 16 writable (possibly uninitialized) `i32` values distinct from `input`, and `stage_range` points to at least 8 readable `i8` values.
pub unsafe extern "C-unwind" fn av1_iadst16(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    c_assert!(
        output != input.cast_mut(),
        c"output != input",
        c"upstream/aom/av1/common/av1_inv_txfm1d.c",
        823,
        c"av1_iadst16"
    );
    let inp = input.cast::<[i32; 16]>().read();
    let mut out = [0i32; 16];
    iadst16(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 8),
    );
    output.cast::<[i32; 16]>().write(out);
}

// SAFETY: caller guarantees `input` points to 4 readable `i32` values,
// `output` points to 4 writable (possibly uninitialized) `i32` values, and
// `stage_range` points to at least 1 readable `i8` value.
pub unsafe extern "C-unwind" fn av1_iidentity4_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 4]>().read();
    let mut out = [0i32; 4];
    iidentity4(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 1),
    );
    output.cast::<[i32; 4]>().write(out);
}

// SAFETY: caller guarantees `input` points to 8 readable `i32` values,
// `output` points to 8 writable (possibly uninitialized) `i32` values, `stage_range` is unused.
pub unsafe extern "C-unwind" fn av1_iidentity8_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 8]>().read();
    let mut out = [0i32; 8];
    iidentity8(&inp, &mut out, cos_bit, &[]);
    output.cast::<[i32; 8]>().write(out);
}

// SAFETY: caller guarantees `input` points to 16 readable `i32` values,
// `output` points to 16 writable (possibly uninitialized) `i32` values, and
// `stage_range` points to at least 1 readable `i8` value.
pub unsafe extern "C-unwind" fn av1_iidentity16_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let inp = input.cast::<[i32; 16]>().read();
    let mut out = [0i32; 16];
    iidentity16(
        &inp,
        &mut out,
        cos_bit,
        core::slice::from_raw_parts(stage_range, 1),
    );
    output.cast::<[i32; 16]>().write(out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_value_bounds_for_8_10_12_bit_ranges() {
        assert_eq!(clamp_value(123456, 0), 123456);
        assert_eq!(clamp_value(-123456, -1), -123456);
        for bit in [16i8, 18, 20] {
            let max_v = ((1_i64 << (i32::from(bit) - 1)) - 1) as i32;
            let min_v = (-(1_i64 << (i32::from(bit) - 1))) as i32;
            assert_eq!(clamp_value(max_v, bit), max_v);
            assert_eq!(clamp_value(max_v + 1, bit), max_v);
            assert_eq!(clamp_value(min_v, bit), min_v);
            assert_eq!(clamp_value(min_v - 1, bit), min_v);
        }
    }

    #[test]
    fn all_1d_transforms_zero_input_gives_zero_output() {
        let stage_range = [16i8; 12];
        let input = [0i32; 64];
        let mut out = [99i32; 64];

        let funcs: [(usize, fn(&[i32], &mut [i32], i8, &[i8])); 12] = [
            (4, idct4),
            (8, idct8),
            (16, idct16),
            (32, idct32),
            (64, idct64),
            (4, iadst4),
            (8, iadst8),
            (16, iadst16),
            (4, iidentity4),
            (8, iidentity8),
            (16, iidentity16),
            (32, iidentity32),
        ];
        for (n, f) in funcs {
            out[..n].fill(99);
            f(&input[..n], &mut out[..n], 12, &stage_range);
            assert!(out[..n].iter().all(|&v| v == 0), "size={n}");
        }
    }

    #[test]
    fn idct_dc_impulse_is_constant_and_identity_scales_exact() {
        let stage_range = [20i8; 12];
        // DC impulse through IDCT4/8/16/32/64 produces uniform samples.
        for (n, f) in [
            (4usize, idct4 as fn(&[i32], &mut [i32], i8, &[i8])),
            (8, idct8),
            (16, idct16),
            (32, idct32),
            (64, idct64),
        ] {
            let mut input = [0i32; 64];
            input[0] = 1024;
            let mut out = [0i32; 64];
            f(&input[..n], &mut out[..n], 12, &stage_range);
            let first = out[0];
            assert!(first > 0, "idct{n} DC must be positive");
            assert!(
                out[..n].iter().all(|&v| v == first),
                "idct{n} DC must be flat: {:?}",
                &out[..n]
            );
        }

        // Identity scaling factors: sqrt(2), 2, 2*sqrt(2), 4.
        let mut inp = [0i32; 32];
        for (i, slot) in inp.iter_mut().enumerate() {
            *slot = (i as i32 - 16) * 100;
        }
        let mut out4 = [0i32; 4];
        iidentity4(&inp[..4], &mut out4, 12, &stage_range);
        for i in 0..4 {
            assert_eq!(
                out4[i],
                round_shift(i64::from(NewSqrt2) * i64::from(inp[i]), NewSqrt2Bits)
            );
        }
        let mut out8 = [0i32; 8];
        iidentity8(&inp[..8], &mut out8, 12, &stage_range);
        for i in 0..8 {
            assert_eq!(out8[i], inp[i] * 2);
        }
        let mut out16 = [0i32; 16];
        iidentity16(&inp[..16], &mut out16, 12, &stage_range);
        for i in 0..16 {
            assert_eq!(
                out16[i],
                round_shift(i64::from(NewSqrt2) * 2 * i64::from(inp[i]), NewSqrt2Bits)
            );
        }
        let mut out32 = [0i32; 32];
        iidentity32(&inp[..32], &mut out32, 12, &stage_range);
        for i in 0..32 {
            assert_eq!(out32[i], inp[i] * 4);
        }
    }

    #[test]
    fn raw_1d_shims_match_safe_cores_and_clamp_stage_range() {
        let tight_sr = [12i8; 12];
        let mut inp = [0i32; 64];
        for (i, slot) in inp.iter_mut().enumerate() {
            *slot = if i % 2 == 0 { 1500 } else { -1200 };
        }
        let mut safe_out = [0i32; 64];
        let mut shim_out = [0i32; 64];

        idct16(&inp[..16], &mut safe_out[..16], 12, &tight_sr);
        // SAFETY: `inp`, `shim_out`, and `tight_sr` have sufficient length and are distinct.
        unsafe {
            av1_idct16(inp.as_ptr(), shim_out.as_mut_ptr(), 12, tight_sr.as_ptr());
        }
        assert_eq!(&safe_out[..16], &shim_out[..16]);
        // Output clamped to signed 12-bit range [-2048, 2047].
        assert!(safe_out[..16].iter().all(|&v| (-2048..=2047).contains(&v)));

        iadst4(&inp[..4], &mut safe_out[..4], 12, &tight_sr);
        let mut in_place = [inp[0], inp[1], inp[2], inp[3]];
        let p = in_place.as_mut_ptr();
        // SAFETY: `p` points to 4 `i32` values; `av1_iadst4` reads input before writing output.
        unsafe {
            av1_iadst4(p, p, 12, core::ptr::null());
        }
        assert_eq!(&safe_out[..4], &in_place);
    }
}
