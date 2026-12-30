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

// Ported from upstream/aom/aom_dsp/fwd_txfm.c.

use core::mem::MaybeUninit;

use crate::types::*;

const COSPI_8_64: tran_high_t = 15137;
const COSPI_16_64: tran_high_t = 11585;
const COSPI_24_64: tran_high_t = 6270;

#[inline]
fn fdct_round_shift(input: tran_high_t) -> tran_high_t {
    (input + (1 << 13)) >> 14
}

fn fdct4x4(input: &[[i16; 4]; 4], output: &mut [MaybeUninit<tran_low_t>; 16]) {
    let mut intermediate = [0 as tran_low_t; 16];
    for i in 0..4 {
        let mut in_high = [
            tran_high_t::from(i32::from(input[0][i]) * 16),
            tran_high_t::from(i32::from(input[1][i]) * 16),
            tran_high_t::from(i32::from(input[2][i]) * 16),
            tran_high_t::from(i32::from(input[3][i]) * 16),
        ];
        if i == 0 && in_high[0] != 0 {
            in_high[0] += 1;
        }
        let step0 = in_high[0] + in_high[3];
        let step1 = in_high[1] + in_high[2];
        let step2 = in_high[1] - in_high[2];
        let step3 = in_high[0] - in_high[3];
        intermediate[i * 4] = fdct_round_shift((step0 + step1) * COSPI_16_64) as tran_low_t;
        intermediate[i * 4 + 1] =
            fdct_round_shift(step2 * COSPI_24_64 + step3 * COSPI_8_64) as tran_low_t;
        intermediate[i * 4 + 2] = fdct_round_shift((step0 - step1) * COSPI_16_64) as tran_low_t;
        intermediate[i * 4 + 3] =
            fdct_round_shift(-step2 * COSPI_8_64 + step3 * COSPI_24_64) as tran_low_t;
    }

    for i in 0..4 {
        let in_high = [
            tran_high_t::from(intermediate[i]),
            tran_high_t::from(intermediate[4 + i]),
            tran_high_t::from(intermediate[8 + i]),
            tran_high_t::from(intermediate[12 + i]),
        ];
        let step0 = in_high[0] + in_high[3];
        let step1 = in_high[1] + in_high[2];
        let step2 = in_high[1] - in_high[2];
        let step3 = in_high[0] - in_high[3];
        let t0 = fdct_round_shift((step0 + step1) * COSPI_16_64) as tran_low_t;
        let t1 = fdct_round_shift(step2 * COSPI_24_64 + step3 * COSPI_8_64) as tran_low_t;
        let t2 = fdct_round_shift((step0 - step1) * COSPI_16_64) as tran_low_t;
        let t3 = fdct_round_shift(-step2 * COSPI_8_64 + step3 * COSPI_24_64) as tran_low_t;
        output[i].write(t0.wrapping_add(1) >> 2);
        output[4 + i].write(t1.wrapping_add(1) >> 2);
        output[8 + i].write(t2.wrapping_add(1) >> 2);
        output[12 + i].write(t3.wrapping_add(1) >> 2);
    }
}

fn fdct4x4_lp(input: &[[i16; 4]; 4], output: &mut [MaybeUninit<i16>; 16]) {
    let mut intermediate = [0i16; 16];
    for i in 0..4 {
        let mut in_high = [
            i32::from(input[0][i]) * 16,
            i32::from(input[1][i]) * 16,
            i32::from(input[2][i]) * 16,
            i32::from(input[3][i]) * 16,
        ];
        if i == 0 && in_high[0] != 0 {
            in_high[0] += 1;
        }
        let step0 = in_high[0].wrapping_add(in_high[3]);
        let step1 = in_high[1].wrapping_add(in_high[2]);
        let step2 = in_high[1].wrapping_sub(in_high[2]);
        let step3 = in_high[0].wrapping_sub(in_high[3]);
        intermediate[i * 4] =
            fdct_round_shift(tran_high_t::from(step0.wrapping_add(step1)) * COSPI_16_64) as i16;
        intermediate[i * 4 + 1] = fdct_round_shift(
            tran_high_t::from(step2) * COSPI_24_64 + tran_high_t::from(step3) * COSPI_8_64,
        ) as i16;
        intermediate[i * 4 + 2] =
            fdct_round_shift(tran_high_t::from(step0.wrapping_sub(step1)) * COSPI_16_64) as i16;
        intermediate[i * 4 + 3] = fdct_round_shift(
            tran_high_t::from(-step2) * COSPI_8_64 + tran_high_t::from(step3) * COSPI_24_64,
        ) as i16;
    }

    for i in 0..4 {
        let in_high = [
            i32::from(intermediate[i]),
            i32::from(intermediate[4 + i]),
            i32::from(intermediate[8 + i]),
            i32::from(intermediate[12 + i]),
        ];
        let step0 = in_high[0].wrapping_add(in_high[3]);
        let step1 = in_high[1].wrapping_add(in_high[2]);
        let step2 = in_high[1].wrapping_sub(in_high[2]);
        let step3 = in_high[0].wrapping_sub(in_high[3]);
        let t0 =
            fdct_round_shift(tran_high_t::from(step0.wrapping_add(step1)) * COSPI_16_64) as i16;
        let t1 = fdct_round_shift(
            tran_high_t::from(step2) * COSPI_24_64 + tran_high_t::from(step3) * COSPI_8_64,
        ) as i16;
        let t2 =
            fdct_round_shift(tran_high_t::from(step0.wrapping_sub(step1)) * COSPI_16_64) as i16;
        let t3 = fdct_round_shift(
            tran_high_t::from(-step2) * COSPI_8_64 + tran_high_t::from(step3) * COSPI_24_64,
        ) as i16;
        output[i].write(((i32::from(t0) + 1) >> 2) as i16);
        output[4 + i].write(((i32::from(t1) + 1) >> 2) as i16);
        output[8 + i].write(((i32::from(t2) + 1) >> 2) as i16);
        output[12 + i].write(((i32::from(t3) + 1) >> 2) as i16);
    }
}

// SAFETY: caller guarantees `input` points to 4 readable rows of 4 `i16` values
// at `stride`, and `output` points to 16 writable (possibly uninitialized)
// `tran_low_t` entries not aliasing `input`.
pub unsafe extern "C-unwind" fn aom_fdct4x4_c(
    input: *const i16,
    output: *mut tran_low_t,
    stride: i32,
) {
    let mut block = [[0i16; 4]; 4];
    for r in 0..4usize {
        block[r].copy_from_slice(core::slice::from_raw_parts(
            input.offset(r as isize * stride as isize),
            4,
        ));
    }
    let out = &mut *(output.cast::<[MaybeUninit<tran_low_t>; 16]>());
    fdct4x4(&block, out);
}

// SAFETY: caller guarantees `input` points to 4 readable rows of 4 `i16` values
// at `stride`, and `output` points to 16 writable (possibly uninitialized)
// `i16` entries not aliasing `input`.
pub unsafe extern "C-unwind" fn aom_fdct4x4_lp_c(input: *const i16, output: *mut i16, stride: i32) {
    let mut block = [[0i16; 4]; 4];
    for r in 0..4usize {
        block[r].copy_from_slice(core::slice::from_raw_parts(
            input.offset(r as isize * stride as isize),
            4,
        ));
    }
    let out = &mut *(output.cast::<[MaybeUninit<i16>; 16]>());
    fdct4x4_lp(&block, out);
}
