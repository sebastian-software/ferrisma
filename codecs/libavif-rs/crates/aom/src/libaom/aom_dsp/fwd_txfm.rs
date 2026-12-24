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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

static cospi_8_64: tran_high_t = 15137 as tran_high_t;
static cospi_16_64: tran_high_t = 11585 as tran_high_t;
static cospi_24_64: tran_high_t = 6270 as tran_high_t;
#[inline]
extern "C-unwind" fn fdct_round_shift(input: tran_high_t) -> tran_high_t {
    let rv: tran_high_t = input + (1 << 14 >> 1) as tran_high_t >> 14;
    return rv;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fdct4x4_c")]
pub unsafe extern "C-unwind" fn aom_fdct4x4_c(
    mut input: *const i16,
    output: *mut tran_low_t,
    stride: i32,
) {
    let mut intermediate: [tran_low_t; 16] = [0; 16];
    let mut in_low: *const tran_low_t = 0 as *const tran_low_t;
    let mut out: *mut tran_low_t = intermediate.as_mut_ptr();
    let mut pass: i32 = 0;
    while pass < 2 {
        let mut in_high: [tran_high_t; 4] = [0; 4];
        let mut step: [tran_high_t; 4] = [0; 4];
        let mut temp: [tran_low_t; 4] = [0; 4];
        let mut i: i32 = 0;
        while i < 4 {
            if pass == 0 {
                in_high[0] = (*input.offset((0 * stride) as isize) as i32 * 16) as tran_high_t;
                in_high[1] = (*input.offset((1 * stride) as isize) as i32 * 16) as tran_high_t;
                in_high[2] = (*input.offset((2 * stride) as isize) as i32 * 16) as tran_high_t;
                in_high[3] = (*input.offset((3 * stride) as isize) as i32 * 16) as tran_high_t;
                if i == 0 && in_high[0] != 0 {
                    in_high[0] += 1;
                }
                input = input.offset(1);
            } else {
                if cfg!(debug_assertions) as i32 != 0 && in_low.is_null() {
                    crate::platform::ferrisma_assert_fail(
                        b"in_low != NULL\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/aom_dsp/fwd_txfm.c\0" as *const u8
                            as *const core::ffi::c_char,
                        41 as u32,
                        (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(
                            *b"aom_fdct4x4_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                in_high[0] = *in_low.offset((0 * 4) as isize) as tran_high_t;
                in_high[1] = *in_low.offset((1 * 4) as isize) as tran_high_t;
                in_high[2] = *in_low.offset((2 * 4) as isize) as tran_high_t;
                in_high[3] = *in_low.offset((3 * 4) as isize) as tran_high_t;
                in_low = in_low.offset(1);
            }
            step[0] = in_high[0] + in_high[3];
            step[1] = in_high[1] + in_high[2];
            step[2] = in_high[1] - in_high[2];
            step[3] = in_high[0] - in_high[3];
            temp[0] = fdct_round_shift((step[0] + step[1]) * cospi_16_64) as tran_low_t;
            temp[2] = fdct_round_shift((step[0] - step[1]) * cospi_16_64) as tran_low_t;
            temp[1] = fdct_round_shift(step[2] * cospi_24_64 + step[3] * cospi_8_64) as tran_low_t;
            temp[3] = fdct_round_shift(-step[2] * cospi_8_64 + step[3] * cospi_24_64) as tran_low_t;
            if pass == 0 {
                *out.offset(0) = temp[0];
                *out.offset(1) = temp[1];
                *out.offset(2) = temp[2];
                *out.offset(3) = temp[3];
                out = out.offset(4);
            } else {
                *out.offset((0 * 4) as isize) = temp[0];
                *out.offset((1 * 4) as isize) = temp[1];
                *out.offset((2 * 4) as isize) = temp[2];
                *out.offset((3 * 4) as isize) = temp[3];
                out = out.offset(1);
            }
            i += 1;
        }
        in_low = intermediate.as_mut_ptr();
        out = output;
        pass += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < 4 {
        let mut j: i32 = 0;
        while j < 4 {
            *output.offset((j + i_0 * 4) as isize) =
                *output.offset((j + i_0 * 4) as isize) + 1 as tran_low_t >> 2;
            j += 1;
        }
        i_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_fdct4x4_lp_c")]
pub unsafe extern "C-unwind" fn aom_fdct4x4_lp_c(
    mut input: *const i16,
    output: *mut i16,
    stride: i32,
) {
    let mut intermediate: [i16; 16] = [0; 16];
    let mut in_low: *const i16 = 0 as *const i16;
    let mut out: *mut i16 = intermediate.as_mut_ptr();
    let mut pass: i32 = 0;
    while pass < 2 {
        let mut in_high: [i32; 4] = [0; 4];
        let mut step: [i32; 4] = [0; 4];
        let mut temp: [i16; 4] = [0; 4];
        let mut i: i32 = 0;
        while i < 4 {
            if pass == 0 {
                in_high[0] = (*input.offset((0 * stride) as isize) as i32 * 16) as i32;
                in_high[1] = (*input.offset((1 * stride) as isize) as i32 * 16) as i32;
                in_high[2] = (*input.offset((2 * stride) as isize) as i32 * 16) as i32;
                in_high[3] = (*input.offset((3 * stride) as isize) as i32 * 16) as i32;
                input = input.offset(1);
                if i == 0 && in_high[0] != 0 {
                    in_high[0] += 1;
                }
            } else {
                if cfg!(debug_assertions) as i32 != 0 && in_low.is_null() {
                    crate::platform::ferrisma_assert_fail(
                        b"in_low != NULL\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/aom_dsp/fwd_txfm.c\0" as *const u8
                            as *const core::ffi::c_char,
                        110 as u32,
                        (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                            *b"aom_fdct4x4_lp_c\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                in_high[0] = *in_low.offset((0 * 4) as isize) as i32;
                in_high[1] = *in_low.offset((1 * 4) as isize) as i32;
                in_high[2] = *in_low.offset((2 * 4) as isize) as i32;
                in_high[3] = *in_low.offset((3 * 4) as isize) as i32;
                in_low = in_low.offset(1);
            }
            step[0] = in_high[0] + in_high[3];
            step[1] = in_high[1] + in_high[2];
            step[2] = in_high[1] - in_high[2];
            step[3] = in_high[0] - in_high[3];
            temp[0] = fdct_round_shift((step[0] + step[1]) as tran_high_t * cospi_16_64) as i16;
            temp[2] = fdct_round_shift((step[0] - step[1]) as tran_high_t * cospi_16_64) as i16;
            temp[1] = fdct_round_shift(
                step[2] as tran_high_t * cospi_24_64 + step[3] as tran_high_t * cospi_8_64,
            ) as i16;
            temp[3] = fdct_round_shift(
                -step[2] as tran_high_t * cospi_8_64 + step[3] as tran_high_t * cospi_24_64,
            ) as i16;
            if pass == 0 {
                *out.offset(0) = temp[0];
                *out.offset(1) = temp[1];
                *out.offset(2) = temp[2];
                *out.offset(3) = temp[3];
                out = out.offset(4);
            } else {
                *out.offset((0 * 4) as isize) = temp[0];
                *out.offset((1 * 4) as isize) = temp[1];
                *out.offset((2 * 4) as isize) = temp[2];
                *out.offset((3 * 4) as isize) = temp[3];
                out = out.offset(1);
            }
            i += 1;
        }
        in_low = intermediate.as_mut_ptr();
        out = output;
        pass += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < 4 {
        let mut j: i32 = 0;
        while j < 4 {
            *output.offset((j + i_0 * 4) as isize) =
                (*output.offset((j + i_0 * 4) as isize) as i32 + 1 >> 2) as i16;
            j += 1;
        }
        i_0 += 1;
    }
}
