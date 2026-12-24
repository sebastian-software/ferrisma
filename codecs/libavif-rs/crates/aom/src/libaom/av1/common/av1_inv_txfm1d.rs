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
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::av1_txfm::{av1_cospi_arr_data, av1_range_check_buf, av1_sinpi_arr_data};
use crate::types::*;

#[inline]
extern "C-unwind" fn clamp64(value: i64, low: i64, high: i64) -> i64 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
static cos_bit_min: i32 = 10;
static NewSqrt2: i32 = 5793;
#[inline]
extern "C-unwind" fn cospi_arr(n: i32) -> *const i32 {
    return (av1_cospi_arr_data[(n - cos_bit_min) as usize]).as_ptr();
}
#[inline]
extern "C-unwind" fn sinpi_arr(n: i32) -> *const i32 {
    return (av1_sinpi_arr_data[(n - cos_bit_min) as usize]).as_ptr();
}
#[inline]
extern "C-unwind" fn range_check_value64(value: i64, bit: i8) -> i64 {
    return value;
}
#[inline]
unsafe extern "C-unwind" fn round_shift(value: i64, bit: i32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(bit >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"bit >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_txfm.h\0" as *const u8 as *const core::ffi::c_char,
            119 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"round_shift\0"))
                .as_ptr(),
        );
    } else {
    };
    return (value + ((1 as i64) << bit - 1) >> bit) as i32;
}
#[inline]
extern "C-unwind" fn half_btf(w0: i32, in0: i32, w1: i32, in1: i32, bit: i32) -> i32 {
    let result_64: i64 = (w0 * in0) as i64 + (w1 * in1) as i64;
    let intermediate: i64 = result_64 + ((1 as i64) << bit - 1);
    return (intermediate >> bit) as i32;
}
#[inline]
extern "C-unwind" fn clamp_value(value: i32, bit: i8) -> i32 {
    if bit as i32 <= 0 {
        return value;
    }
    let max_value: i64 = ((1 as i64) << bit as i32 - 1) - 1 as i64;
    let min_value: i64 = -((1 as i64) << bit as i32 - 1);
    return clamp64(value as i64, min_value, max_value) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_idct4")]
pub unsafe extern "C-unwind" fn av1_idct4(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(output != input as *mut i32) {
        crate::platform::ferrisma_assert_fail(
            b"output != input\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            18 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"av1_idct4\0")).as_ptr(),
        );
    } else {
    };
    let size: i32 = 4;
    let cospi: *const i32 = cospi_arr(cos_bit as i32);
    let mut stage: i32 = 0;
    let mut bf0: *mut i32 = 0 as *mut i32;
    let mut bf1: *mut i32 = 0 as *mut i32;
    let mut step: [i32; 4] = [0; 4];
    stage += 1;
    bf1 = output;
    *bf1.offset(0) = *input.offset(0);
    *bf1.offset(1) = *input.offset(2);
    *bf1.offset(2) = *input.offset(1);
    *bf1.offset(3) = *input.offset(3);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        *cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(1) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        -*cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(2) = half_btf(
        *cospi.offset(48),
        *bf0.offset(2),
        -*cospi.offset(16),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(16),
        *bf0.offset(2),
        *cospi.offset(48),
        *bf0.offset(3),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(1) - *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(0) - *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_idct8")]
pub unsafe extern "C-unwind" fn av1_idct8(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(output != input as *mut i32) {
        crate::platform::ferrisma_assert_fail(
            b"output != input\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            59 as u32,
            (::core::mem::transmute::<[u8; 10], [core::ffi::c_char; 10]>(*b"av1_idct8\0")).as_ptr(),
        );
    } else {
    };
    let size: i32 = 8;
    let cospi: *const i32 = cospi_arr(cos_bit as i32);
    let mut stage: i32 = 0;
    let mut bf0: *mut i32 = 0 as *mut i32;
    let mut bf1: *mut i32 = 0 as *mut i32;
    let mut step: [i32; 8] = [0; 8];
    stage += 1;
    bf1 = output;
    *bf1.offset(0) = *input.offset(0);
    *bf1.offset(1) = *input.offset(4);
    *bf1.offset(2) = *input.offset(2);
    *bf1.offset(3) = *input.offset(6);
    *bf1.offset(4) = *input.offset(1);
    *bf1.offset(5) = *input.offset(5);
    *bf1.offset(6) = *input.offset(3);
    *bf1.offset(7) = *input.offset(7);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = half_btf(
        *cospi.offset(56),
        *bf0.offset(4),
        -*cospi.offset(8),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(24),
        *bf0.offset(5),
        -*cospi.offset(40),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(40),
        *bf0.offset(5),
        *cospi.offset(24),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(8),
        *bf0.offset(4),
        *cospi.offset(56),
        *bf0.offset(7),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        *cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(1) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        -*cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(2) = half_btf(
        *cospi.offset(48),
        *bf0.offset(2),
        -*cospi.offset(16),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(16),
        *bf0.offset(2),
        *cospi.offset(48),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(4) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        -*bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(1) - *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(0) - *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = *bf0.offset(7);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(3) - *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(2) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(1) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(0) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_idct16")]
pub unsafe extern "C-unwind" fn av1_idct16(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(output != input as *mut i32) {
        crate::platform::ferrisma_assert_fail(
            b"output != input\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            140 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"av1_idct16\0"))
                .as_ptr(),
        );
    } else {
    };
    let size: i32 = 16;
    let cospi: *const i32 = cospi_arr(cos_bit as i32);
    let mut stage: i32 = 0;
    let mut bf0: *mut i32 = 0 as *mut i32;
    let mut bf1: *mut i32 = 0 as *mut i32;
    let mut step: [i32; 16] = [0; 16];
    stage += 1;
    bf1 = output;
    *bf1.offset(0) = *input.offset(0);
    *bf1.offset(1) = *input.offset(8);
    *bf1.offset(2) = *input.offset(4);
    *bf1.offset(3) = *input.offset(12);
    *bf1.offset(4) = *input.offset(2);
    *bf1.offset(5) = *input.offset(10);
    *bf1.offset(6) = *input.offset(6);
    *bf1.offset(7) = *input.offset(14);
    *bf1.offset(8) = *input.offset(1);
    *bf1.offset(9) = *input.offset(9);
    *bf1.offset(10) = *input.offset(5);
    *bf1.offset(11) = *input.offset(13);
    *bf1.offset(12) = *input.offset(3);
    *bf1.offset(13) = *input.offset(11);
    *bf1.offset(14) = *input.offset(7);
    *bf1.offset(15) = *input.offset(15);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = *bf0.offset(6);
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = half_btf(
        *cospi.offset(60),
        *bf0.offset(8),
        -*cospi.offset(4),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(9) = half_btf(
        *cospi.offset(28),
        *bf0.offset(9),
        -*cospi.offset(36),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        *cospi.offset(44),
        *bf0.offset(10),
        -*cospi.offset(20),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        *cospi.offset(12),
        *bf0.offset(11),
        -*cospi.offset(52),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        *cospi.offset(52),
        *bf0.offset(11),
        *cospi.offset(12),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(20),
        *bf0.offset(10),
        *cospi.offset(44),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        *cospi.offset(36),
        *bf0.offset(9),
        *cospi.offset(28),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(15) = half_btf(
        *cospi.offset(4),
        *bf0.offset(8),
        *cospi.offset(60),
        *bf0.offset(15),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = half_btf(
        *cospi.offset(56),
        *bf0.offset(4),
        -*cospi.offset(8),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(24),
        *bf0.offset(5),
        -*cospi.offset(40),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(40),
        *bf0.offset(5),
        *cospi.offset(24),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(8),
        *bf0.offset(4),
        *cospi.offset(56),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(8) - *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        -*bf0.offset(10) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(10) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(12) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(12) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        -*bf0.offset(14) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(14) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        *cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(1) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        -*cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(2) = half_btf(
        *cospi.offset(48),
        *bf0.offset(2),
        -*cospi.offset(16),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(16),
        *bf0.offset(2),
        *cospi.offset(48),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(4) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        -*bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(9),
        *cospi.offset(48),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(10),
        -*cospi.offset(16),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = *bf0.offset(11);
    *bf1.offset(12) = *bf0.offset(12);
    *bf1.offset(13) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(10),
        *cospi.offset(48),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        *cospi.offset(48),
        *bf0.offset(9),
        *cospi.offset(16),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(15) = *bf0.offset(15);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(1) - *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(0) - *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(9) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(8) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        -*bf0.offset(12) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        -*bf0.offset(13) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(13) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(12) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(3) - *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(2) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(1) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(0) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(10),
        *cospi.offset(32),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(11),
        *cospi.offset(32),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        *cospi.offset(32),
        *bf0.offset(11),
        *cospi.offset(32),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(32),
        *bf0.offset(10),
        *cospi.offset(32),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = *bf0.offset(14);
    *bf1.offset(15) = *bf0.offset(15);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(6) + *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(7) + *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(7) - *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(6) - *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(5) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(4) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(3) - *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(2) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(1) - *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(0) - *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_idct32")]
pub unsafe extern "C-unwind" fn av1_idct32(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(output != input as *mut i32) {
        crate::platform::ferrisma_assert_fail(
            b"output != input\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            305 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"av1_idct32\0"))
                .as_ptr(),
        );
    } else {
    };
    let size: i32 = 32;
    let cospi: *const i32 = cospi_arr(cos_bit as i32);
    let mut stage: i32 = 0;
    let mut bf0: *mut i32 = 0 as *mut i32;
    let mut bf1: *mut i32 = 0 as *mut i32;
    let mut step: [i32; 32] = [0; 32];
    stage += 1;
    bf1 = output;
    *bf1.offset(0) = *input.offset(0);
    *bf1.offset(1) = *input.offset(16);
    *bf1.offset(2) = *input.offset(8);
    *bf1.offset(3) = *input.offset(24);
    *bf1.offset(4) = *input.offset(4);
    *bf1.offset(5) = *input.offset(20);
    *bf1.offset(6) = *input.offset(12);
    *bf1.offset(7) = *input.offset(28);
    *bf1.offset(8) = *input.offset(2);
    *bf1.offset(9) = *input.offset(18);
    *bf1.offset(10) = *input.offset(10);
    *bf1.offset(11) = *input.offset(26);
    *bf1.offset(12) = *input.offset(6);
    *bf1.offset(13) = *input.offset(22);
    *bf1.offset(14) = *input.offset(14);
    *bf1.offset(15) = *input.offset(30);
    *bf1.offset(16) = *input.offset(1);
    *bf1.offset(17) = *input.offset(17);
    *bf1.offset(18) = *input.offset(9);
    *bf1.offset(19) = *input.offset(25);
    *bf1.offset(20) = *input.offset(5);
    *bf1.offset(21) = *input.offset(21);
    *bf1.offset(22) = *input.offset(13);
    *bf1.offset(23) = *input.offset(29);
    *bf1.offset(24) = *input.offset(3);
    *bf1.offset(25) = *input.offset(19);
    *bf1.offset(26) = *input.offset(11);
    *bf1.offset(27) = *input.offset(27);
    *bf1.offset(28) = *input.offset(7);
    *bf1.offset(29) = *input.offset(23);
    *bf1.offset(30) = *input.offset(15);
    *bf1.offset(31) = *input.offset(31);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = *bf0.offset(6);
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = *bf0.offset(10);
    *bf1.offset(11) = *bf0.offset(11);
    *bf1.offset(12) = *bf0.offset(12);
    *bf1.offset(13) = *bf0.offset(13);
    *bf1.offset(14) = *bf0.offset(14);
    *bf1.offset(15) = *bf0.offset(15);
    *bf1.offset(16) = half_btf(
        *cospi.offset(62),
        *bf0.offset(16),
        -*cospi.offset(2),
        *bf0.offset(31),
        cos_bit as i32,
    );
    *bf1.offset(17) = half_btf(
        *cospi.offset(30),
        *bf0.offset(17),
        -*cospi.offset(34),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(18) = half_btf(
        *cospi.offset(46),
        *bf0.offset(18),
        -*cospi.offset(18),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(19) = half_btf(
        *cospi.offset(14),
        *bf0.offset(19),
        -*cospi.offset(50),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(20) = half_btf(
        *cospi.offset(54),
        *bf0.offset(20),
        -*cospi.offset(10),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(21) = half_btf(
        *cospi.offset(22),
        *bf0.offset(21),
        -*cospi.offset(42),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = half_btf(
        *cospi.offset(38),
        *bf0.offset(22),
        -*cospi.offset(26),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(23) = half_btf(
        *cospi.offset(6),
        *bf0.offset(23),
        -*cospi.offset(58),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(24) = half_btf(
        *cospi.offset(58),
        *bf0.offset(23),
        *cospi.offset(6),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(25) = half_btf(
        *cospi.offset(26),
        *bf0.offset(22),
        *cospi.offset(38),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(26) = half_btf(
        *cospi.offset(42),
        *bf0.offset(21),
        *cospi.offset(22),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = half_btf(
        *cospi.offset(10),
        *bf0.offset(20),
        *cospi.offset(54),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(28) = half_btf(
        *cospi.offset(50),
        *bf0.offset(19),
        *cospi.offset(14),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(29) = half_btf(
        *cospi.offset(18),
        *bf0.offset(18),
        *cospi.offset(46),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(30) = half_btf(
        *cospi.offset(34),
        *bf0.offset(17),
        *cospi.offset(30),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(31) = half_btf(
        *cospi.offset(2),
        *bf0.offset(16),
        *cospi.offset(62),
        *bf0.offset(31),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = *bf0.offset(6);
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = half_btf(
        *cospi.offset(60),
        *bf0.offset(8),
        -*cospi.offset(4),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(9) = half_btf(
        *cospi.offset(28),
        *bf0.offset(9),
        -*cospi.offset(36),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        *cospi.offset(44),
        *bf0.offset(10),
        -*cospi.offset(20),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        *cospi.offset(12),
        *bf0.offset(11),
        -*cospi.offset(52),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        *cospi.offset(52),
        *bf0.offset(11),
        *cospi.offset(12),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(20),
        *bf0.offset(10),
        *cospi.offset(44),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        *cospi.offset(36),
        *bf0.offset(9),
        *cospi.offset(28),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(15) = half_btf(
        *cospi.offset(4),
        *bf0.offset(8),
        *cospi.offset(60),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(16) = clamp_value(
        *bf0.offset(16) + *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(16) - *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        -*bf0.offset(18) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(18) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        *bf0.offset(20) + *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        *bf0.offset(20) - *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        -*bf0.offset(22) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(22) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        *bf0.offset(24) + *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        *bf0.offset(24) - *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        -*bf0.offset(26) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        *bf0.offset(26) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        *bf0.offset(28) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        *bf0.offset(28) - *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        -*bf0.offset(30) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(30) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = half_btf(
        *cospi.offset(56),
        *bf0.offset(4),
        -*cospi.offset(8),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(24),
        *bf0.offset(5),
        -*cospi.offset(40),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(40),
        *bf0.offset(5),
        *cospi.offset(24),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(8),
        *bf0.offset(4),
        *cospi.offset(56),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(8) - *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        -*bf0.offset(10) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(10) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(12) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(12) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        -*bf0.offset(14) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(14) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = *bf0.offset(16);
    *bf1.offset(17) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(17),
        *cospi.offset(56),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(18) = half_btf(
        -*cospi.offset(56),
        *bf0.offset(18),
        -*cospi.offset(8),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(19) = *bf0.offset(19);
    *bf1.offset(20) = *bf0.offset(20);
    *bf1.offset(21) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(21),
        *cospi.offset(24),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = half_btf(
        -*cospi.offset(24),
        *bf0.offset(22),
        -*cospi.offset(40),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(23) = *bf0.offset(23);
    *bf1.offset(24) = *bf0.offset(24);
    *bf1.offset(25) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(22),
        *cospi.offset(24),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(26) = half_btf(
        *cospi.offset(24),
        *bf0.offset(21),
        *cospi.offset(40),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = *bf0.offset(27);
    *bf1.offset(28) = *bf0.offset(28);
    *bf1.offset(29) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(18),
        *cospi.offset(56),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(30) = half_btf(
        *cospi.offset(56),
        *bf0.offset(17),
        *cospi.offset(8),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(31) = *bf0.offset(31);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        *cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(1) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        -*cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(2) = half_btf(
        *cospi.offset(48),
        *bf0.offset(2),
        -*cospi.offset(16),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(16),
        *bf0.offset(2),
        *cospi.offset(48),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(4) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        -*bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(9),
        *cospi.offset(48),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(10),
        -*cospi.offset(16),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = *bf0.offset(11);
    *bf1.offset(12) = *bf0.offset(12);
    *bf1.offset(13) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(10),
        *cospi.offset(48),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        *cospi.offset(48),
        *bf0.offset(9),
        *cospi.offset(16),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(15) = *bf0.offset(15);
    *bf1.offset(16) = clamp_value(
        *bf0.offset(16) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(17) + *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        *bf0.offset(17) - *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(16) - *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        -*bf0.offset(20) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        -*bf0.offset(21) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        *bf0.offset(21) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(20) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        *bf0.offset(24) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        *bf0.offset(25) + *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        *bf0.offset(25) - *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        *bf0.offset(24) - *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        -*bf0.offset(28) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        -*bf0.offset(29) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        *bf0.offset(29) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(28) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(1) - *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(0) - *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(9) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(8) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        -*bf0.offset(12) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        -*bf0.offset(13) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(13) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(12) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = *bf0.offset(16);
    *bf1.offset(17) = *bf0.offset(17);
    *bf1.offset(18) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(18),
        *cospi.offset(48),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(19) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(19),
        *cospi.offset(48),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(20) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(20),
        -*cospi.offset(16),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(21) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(21),
        -*cospi.offset(16),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = *bf0.offset(22);
    *bf1.offset(23) = *bf0.offset(23);
    *bf1.offset(24) = *bf0.offset(24);
    *bf1.offset(25) = *bf0.offset(25);
    *bf1.offset(26) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(21),
        *cospi.offset(48),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(20),
        *cospi.offset(48),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(28) = half_btf(
        *cospi.offset(48),
        *bf0.offset(19),
        *cospi.offset(16),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(29) = half_btf(
        *cospi.offset(48),
        *bf0.offset(18),
        *cospi.offset(16),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(30) = *bf0.offset(30);
    *bf1.offset(31) = *bf0.offset(31);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(3) - *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(2) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(1) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(0) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(10),
        *cospi.offset(32),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(11),
        *cospi.offset(32),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        *cospi.offset(32),
        *bf0.offset(11),
        *cospi.offset(32),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(32),
        *bf0.offset(10),
        *cospi.offset(32),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = *bf0.offset(14);
    *bf1.offset(15) = *bf0.offset(15);
    *bf1.offset(16) = clamp_value(
        *bf0.offset(16) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(17) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        *bf0.offset(18) + *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(19) + *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        *bf0.offset(19) - *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        *bf0.offset(18) - *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        *bf0.offset(17) - *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(16) - *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        -*bf0.offset(24) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        -*bf0.offset(25) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        -*bf0.offset(26) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        -*bf0.offset(27) + *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        *bf0.offset(27) + *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        *bf0.offset(26) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        *bf0.offset(25) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(24) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(6) + *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(7) + *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(7) - *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(6) - *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(5) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(4) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(3) - *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(2) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(1) - *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(0) - *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = *bf0.offset(16);
    *bf1.offset(17) = *bf0.offset(17);
    *bf1.offset(18) = *bf0.offset(18);
    *bf1.offset(19) = *bf0.offset(19);
    *bf1.offset(20) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(20),
        *cospi.offset(32),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(21) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(21),
        *cospi.offset(32),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(22),
        *cospi.offset(32),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(23) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(23),
        *cospi.offset(32),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(24) = half_btf(
        *cospi.offset(32),
        *bf0.offset(23),
        *cospi.offset(32),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(25) = half_btf(
        *cospi.offset(32),
        *bf0.offset(22),
        *cospi.offset(32),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(26) = half_btf(
        *cospi.offset(32),
        *bf0.offset(21),
        *cospi.offset(32),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = half_btf(
        *cospi.offset(32),
        *bf0.offset(20),
        *cospi.offset(32),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(28) = *bf0.offset(28);
    *bf1.offset(29) = *bf0.offset(29);
    *bf1.offset(30) = *bf0.offset(30);
    *bf1.offset(31) = *bf0.offset(31);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(6) + *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(7) + *bf0.offset(24),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(10) + *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(11) + *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(12) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(13) + *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(14) + *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(15) + *bf0.offset(16),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = clamp_value(
        *bf0.offset(15) - *bf0.offset(16),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(14) - *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        *bf0.offset(13) - *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(12) - *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        *bf0.offset(11) - *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        *bf0.offset(10) - *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        *bf0.offset(9) - *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(8) - *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        *bf0.offset(7) - *bf0.offset(24),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        *bf0.offset(6) - *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        *bf0.offset(5) - *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        *bf0.offset(4) - *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        *bf0.offset(3) - *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        *bf0.offset(2) - *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        *bf0.offset(1) - *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(0) - *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_iadst4")]
pub unsafe extern "C-unwind" fn av1_iadst4(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let bit: i32 = cos_bit as i32;
    let sinpi: *const i32 = sinpi_arr(bit);
    let mut s0: i64 = 0;
    let mut s1: i64 = 0;
    let mut s2: i64 = 0;
    let mut s3: i64 = 0;
    let mut s4: i64 = 0;
    let mut s5: i64 = 0;
    let mut s6: i64 = 0;
    let mut s7: i64 = 0;
    let mut x0: i64 = *input.offset(0) as i64;
    let mut x1: i64 = *input.offset(1) as i64;
    let mut x2: i64 = *input.offset(2) as i64;
    let mut x3: i64 = *input.offset(3) as i64;
    if x0 | x1 | x2 | x3 == 0 {
        let fresh0 = &raw mut *output.offset(3);
        *fresh0 = 0;
        let fresh1 = &raw mut *output.offset(2);
        *fresh1 = *fresh0;
        let fresh2 = &raw mut *output.offset(1);
        *fresh2 = *fresh1;
        *output.offset(0) = *fresh2;
        return;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(*sinpi.offset(1) + *sinpi.offset(2) == *sinpi.offset(4))
    {
        crate::platform::ferrisma_assert_fail(
            b"sinpi[1] + sinpi[2] == sinpi[4]\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            672 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"av1_iadst4\0"))
                .as_ptr(),
        );
    } else {
    };
    s0 = range_check_value64(
        *sinpi.offset(1) as i64 * x0,
        (*stage_range.offset(1) as i32 + bit) as i8,
    );
    s1 = range_check_value64(
        *sinpi.offset(2) as i64 * x0,
        (*stage_range.offset(1) as i32 + bit) as i8,
    );
    s2 = range_check_value64(
        *sinpi.offset(3) as i64 * x1,
        (*stage_range.offset(1) as i32 + bit) as i8,
    );
    s3 = range_check_value64(
        *sinpi.offset(4) as i64 * x2,
        (*stage_range.offset(1) as i32 + bit) as i8,
    );
    s4 = range_check_value64(
        *sinpi.offset(1) as i64 * x2,
        (*stage_range.offset(1) as i32 + bit) as i8,
    );
    s5 = range_check_value64(
        *sinpi.offset(2) as i64 * x3,
        (*stage_range.offset(1) as i32 + bit) as i8,
    );
    s6 = range_check_value64(
        *sinpi.offset(4) as i64 * x3,
        (*stage_range.offset(1) as i32 + bit) as i8,
    );
    s7 = range_check_value64(x0 - x2 + x3, *stage_range.offset(2));
    s0 = range_check_value64(s0 + s3, (*stage_range.offset(3) as i32 + bit) as i8);
    s1 = range_check_value64(s1 - s4, (*stage_range.offset(3) as i32 + bit) as i8);
    s3 = range_check_value64(s2, (*stage_range.offset(3) as i32 + bit) as i8);
    s2 = range_check_value64(
        *sinpi.offset(3) as i64 * s7,
        (*stage_range.offset(3) as i32 + bit) as i8,
    );
    s0 = range_check_value64(s0 + s5, (*stage_range.offset(4) as i32 + bit) as i8);
    s1 = range_check_value64(s1 - s6, (*stage_range.offset(4) as i32 + bit) as i8);
    x0 = range_check_value64(s0 + s3, (*stage_range.offset(5) as i32 + bit) as i8);
    x1 = range_check_value64(s1 + s3, (*stage_range.offset(5) as i32 + bit) as i8);
    x2 = range_check_value64(s2, (*stage_range.offset(5) as i32 + bit) as i8);
    x3 = range_check_value64(s0 + s1, (*stage_range.offset(5) as i32 + bit) as i8);
    x3 = range_check_value64(x3 - s3, (*stage_range.offset(6) as i32 + bit) as i8);
    *output.offset(0) = round_shift(x0, bit);
    *output.offset(1) = round_shift(x1, bit);
    *output.offset(2) = round_shift(x2, bit);
    *output.offset(3) = round_shift(x3, bit);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_iadst8")]
pub unsafe extern "C-unwind" fn av1_iadst8(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(output != input as *mut i32) {
        crate::platform::ferrisma_assert_fail(
            b"output != input\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            715 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"av1_iadst8\0"))
                .as_ptr(),
        );
    } else {
    };
    let size: i32 = 8;
    let cospi: *const i32 = cospi_arr(cos_bit as i32);
    let mut stage: i32 = 0;
    let mut bf0: *mut i32 = 0 as *mut i32;
    let mut bf1: *mut i32 = 0 as *mut i32;
    let mut step: [i32; 8] = [0; 8];
    stage += 1;
    bf1 = output;
    *bf1.offset(0) = *input.offset(7);
    *bf1.offset(1) = *input.offset(0);
    *bf1.offset(2) = *input.offset(5);
    *bf1.offset(3) = *input.offset(2);
    *bf1.offset(4) = *input.offset(3);
    *bf1.offset(5) = *input.offset(4);
    *bf1.offset(6) = *input.offset(1);
    *bf1.offset(7) = *input.offset(6);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = half_btf(
        *cospi.offset(4),
        *bf0.offset(0),
        *cospi.offset(60),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(1) = half_btf(
        *cospi.offset(60),
        *bf0.offset(0),
        -*cospi.offset(4),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(2) = half_btf(
        *cospi.offset(20),
        *bf0.offset(2),
        *cospi.offset(44),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(44),
        *bf0.offset(2),
        -*cospi.offset(20),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = half_btf(
        *cospi.offset(36),
        *bf0.offset(4),
        *cospi.offset(28),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(28),
        *bf0.offset(4),
        -*cospi.offset(36),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(52),
        *bf0.offset(6),
        *cospi.offset(12),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(12),
        *bf0.offset(6),
        -*cospi.offset(52),
        *bf0.offset(7),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(0) - *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(1) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(2) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(3) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = half_btf(
        *cospi.offset(16),
        *bf0.offset(4),
        *cospi.offset(48),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(48),
        *bf0.offset(4),
        -*cospi.offset(16),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(6),
        *cospi.offset(16),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(16),
        *bf0.offset(6),
        *cospi.offset(48),
        *bf0.offset(7),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(0) - *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(1) - *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(4) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(5) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = half_btf(
        *cospi.offset(32),
        *bf0.offset(2),
        *cospi.offset(32),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(32),
        *bf0.offset(2),
        -*cospi.offset(32),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = half_btf(
        *cospi.offset(32),
        *bf0.offset(6),
        *cospi.offset(32),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(32),
        *bf0.offset(6),
        -*cospi.offset(32),
        *bf0.offset(7),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = -*bf0.offset(4);
    *bf1.offset(2) = *bf0.offset(6);
    *bf1.offset(3) = -*bf0.offset(2);
    *bf1.offset(4) = *bf0.offset(3);
    *bf1.offset(5) = -*bf0.offset(7);
    *bf1.offset(6) = *bf0.offset(5);
    *bf1.offset(7) = -*bf0.offset(1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_iadst16")]
pub unsafe extern "C-unwind" fn av1_iadst16(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(output != input as *mut i32) {
        crate::platform::ferrisma_assert_fail(
            b"output != input\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            823 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"av1_iadst16\0"))
                .as_ptr(),
        );
    } else {
    };
    let size: i32 = 16;
    let cospi: *const i32 = cospi_arr(cos_bit as i32);
    let mut stage: i32 = 0;
    let mut bf0: *mut i32 = 0 as *mut i32;
    let mut bf1: *mut i32 = 0 as *mut i32;
    let mut step: [i32; 16] = [0; 16];
    stage += 1;
    bf1 = output;
    *bf1.offset(0) = *input.offset(15);
    *bf1.offset(1) = *input.offset(0);
    *bf1.offset(2) = *input.offset(13);
    *bf1.offset(3) = *input.offset(2);
    *bf1.offset(4) = *input.offset(11);
    *bf1.offset(5) = *input.offset(4);
    *bf1.offset(6) = *input.offset(9);
    *bf1.offset(7) = *input.offset(6);
    *bf1.offset(8) = *input.offset(7);
    *bf1.offset(9) = *input.offset(8);
    *bf1.offset(10) = *input.offset(5);
    *bf1.offset(11) = *input.offset(10);
    *bf1.offset(12) = *input.offset(3);
    *bf1.offset(13) = *input.offset(12);
    *bf1.offset(14) = *input.offset(1);
    *bf1.offset(15) = *input.offset(14);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = half_btf(
        *cospi.offset(2),
        *bf0.offset(0),
        *cospi.offset(62),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(1) = half_btf(
        *cospi.offset(62),
        *bf0.offset(0),
        -*cospi.offset(2),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(2) = half_btf(
        *cospi.offset(10),
        *bf0.offset(2),
        *cospi.offset(54),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(54),
        *bf0.offset(2),
        -*cospi.offset(10),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = half_btf(
        *cospi.offset(18),
        *bf0.offset(4),
        *cospi.offset(46),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(46),
        *bf0.offset(4),
        -*cospi.offset(18),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(26),
        *bf0.offset(6),
        *cospi.offset(38),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(38),
        *bf0.offset(6),
        -*cospi.offset(26),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(8) = half_btf(
        *cospi.offset(34),
        *bf0.offset(8),
        *cospi.offset(30),
        *bf0.offset(9),
        cos_bit as i32,
    );
    *bf1.offset(9) = half_btf(
        *cospi.offset(30),
        *bf0.offset(8),
        -*cospi.offset(34),
        *bf0.offset(9),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        *cospi.offset(42),
        *bf0.offset(10),
        *cospi.offset(22),
        *bf0.offset(11),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        *cospi.offset(22),
        *bf0.offset(10),
        -*cospi.offset(42),
        *bf0.offset(11),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        *cospi.offset(50),
        *bf0.offset(12),
        *cospi.offset(14),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(14),
        *bf0.offset(12),
        -*cospi.offset(50),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        *cospi.offset(58),
        *bf0.offset(14),
        *cospi.offset(6),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(15) = half_btf(
        *cospi.offset(6),
        *bf0.offset(14),
        -*cospi.offset(58),
        *bf0.offset(15),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(6) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(7) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(0) - *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(1) - *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(2) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(3) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(4) - *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(5) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(6) - *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(7) - *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = *bf0.offset(6);
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = half_btf(
        *cospi.offset(8),
        *bf0.offset(8),
        *cospi.offset(56),
        *bf0.offset(9),
        cos_bit as i32,
    );
    *bf1.offset(9) = half_btf(
        *cospi.offset(56),
        *bf0.offset(8),
        -*cospi.offset(8),
        *bf0.offset(9),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        *cospi.offset(40),
        *bf0.offset(10),
        *cospi.offset(24),
        *bf0.offset(11),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        *cospi.offset(24),
        *bf0.offset(10),
        -*cospi.offset(40),
        *bf0.offset(11),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        -*cospi.offset(56),
        *bf0.offset(12),
        *cospi.offset(8),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(8),
        *bf0.offset(12),
        *cospi.offset(56),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        -*cospi.offset(24),
        *bf0.offset(14),
        *cospi.offset(40),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(15) = half_btf(
        *cospi.offset(40),
        *bf0.offset(14),
        *cospi.offset(24),
        *bf0.offset(15),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(0) - *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(1) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(2) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(3) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(10) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(11) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(8) - *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(9) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(10) - *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(11) - *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = half_btf(
        *cospi.offset(16),
        *bf0.offset(4),
        *cospi.offset(48),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(48),
        *bf0.offset(4),
        -*cospi.offset(16),
        *bf0.offset(5),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(6),
        *cospi.offset(16),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(16),
        *bf0.offset(6),
        *cospi.offset(48),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = *bf0.offset(10);
    *bf1.offset(11) = *bf0.offset(11);
    *bf1.offset(12) = half_btf(
        *cospi.offset(16),
        *bf0.offset(12),
        *cospi.offset(48),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(48),
        *bf0.offset(12),
        -*cospi.offset(16),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(14),
        *cospi.offset(16),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(15) = half_btf(
        *cospi.offset(16),
        *bf0.offset(14),
        *cospi.offset(48),
        *bf0.offset(15),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(0) - *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(1) - *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(4) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(5) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(8) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(9) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(12) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(13) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(12) - *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(13) - *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = half_btf(
        *cospi.offset(32),
        *bf0.offset(2),
        *cospi.offset(32),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(32),
        *bf0.offset(2),
        -*cospi.offset(32),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = half_btf(
        *cospi.offset(32),
        *bf0.offset(6),
        *cospi.offset(32),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(32),
        *bf0.offset(6),
        -*cospi.offset(32),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = half_btf(
        *cospi.offset(32),
        *bf0.offset(10),
        *cospi.offset(32),
        *bf0.offset(11),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        *cospi.offset(32),
        *bf0.offset(10),
        -*cospi.offset(32),
        *bf0.offset(11),
        cos_bit as i32,
    );
    *bf1.offset(12) = *bf0.offset(12);
    *bf1.offset(13) = *bf0.offset(13);
    *bf1.offset(14) = half_btf(
        *cospi.offset(32),
        *bf0.offset(14),
        *cospi.offset(32),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(15) = half_btf(
        *cospi.offset(32),
        *bf0.offset(14),
        -*cospi.offset(32),
        *bf0.offset(15),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = -*bf0.offset(8);
    *bf1.offset(2) = *bf0.offset(12);
    *bf1.offset(3) = -*bf0.offset(4);
    *bf1.offset(4) = *bf0.offset(6);
    *bf1.offset(5) = -*bf0.offset(14);
    *bf1.offset(6) = *bf0.offset(10);
    *bf1.offset(7) = -*bf0.offset(2);
    *bf1.offset(8) = *bf0.offset(3);
    *bf1.offset(9) = -*bf0.offset(11);
    *bf1.offset(10) = *bf0.offset(15);
    *bf1.offset(11) = -*bf0.offset(7);
    *bf1.offset(12) = *bf0.offset(5);
    *bf1.offset(13) = -*bf0.offset(13);
    *bf1.offset(14) = *bf0.offset(9);
    *bf1.offset(15) = -*bf0.offset(1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_iidentity4_c")]
pub unsafe extern "C-unwind" fn av1_iidentity4_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let mut i: i32 = 0;
    while i < 4 {
        *output.offset(i as isize) = round_shift(
            NewSqrt2 as i64 * *input.offset(i as isize) as i64,
            NewSqrt2Bits as i32,
        );
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(*stage_range.offset(0) as i32 + 12 <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"stage_range[0] + NewSqrt2Bits <= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            1036 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"av1_iidentity4_c\0"))
                .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_iidentity8_c")]
pub unsafe extern "C-unwind" fn av1_iidentity8_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let mut i: i32 = 0;
    while i < 8 {
        *output.offset(i as isize) = (*input.offset(i as isize) as i64 * 2 as i64) as i32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_iidentity16_c")]
pub unsafe extern "C-unwind" fn av1_iidentity16_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let mut i: i32 = 0;
    while i < 16 {
        *output.offset(i as isize) = round_shift(
            NewSqrt2 as i64 * 2 as i64 * *input.offset(i as isize) as i64,
            NewSqrt2Bits as i32,
        );
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(*stage_range.offset(0) as i32 + 12 <= 32) {
        crate::platform::ferrisma_assert_fail(
            b"stage_range[0] + NewSqrt2Bits <= 32\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            1052 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_iidentity16_c\0"))
                .as_ptr(),
        );
    } else {
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_iidentity32_c")]
pub unsafe extern "C-unwind" fn av1_iidentity32_c(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    let mut i: i32 = 0;
    while i < 32 {
        *output.offset(i as isize) = (*input.offset(i as isize) as i64 * 4 as i64) as i32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_idct64")]
pub unsafe extern "C-unwind" fn av1_idct64(
    input: *const i32,
    output: *mut i32,
    cos_bit: i8,
    stage_range: *const i8,
) {
    if cfg!(debug_assertions) as i32 != 0 && !(output != input as *mut i32) {
        crate::platform::ferrisma_assert_fail(
            b"output != input\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/av1_inv_txfm1d.c\0" as *const u8 as *const core::ffi::c_char,
            1064 as u32,
            (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"av1_idct64\0"))
                .as_ptr(),
        );
    } else {
    };
    let size: i32 = 64;
    let cospi: *const i32 = cospi_arr(cos_bit as i32);
    let mut stage: i32 = 0;
    let mut bf0: *mut i32 = 0 as *mut i32;
    let mut bf1: *mut i32 = 0 as *mut i32;
    let mut step: [i32; 64] = [0; 64];
    stage += 1;
    bf1 = output;
    *bf1.offset(0) = *input.offset(0);
    *bf1.offset(1) = *input.offset(32);
    *bf1.offset(2) = *input.offset(16);
    *bf1.offset(3) = *input.offset(48);
    *bf1.offset(4) = *input.offset(8);
    *bf1.offset(5) = *input.offset(40);
    *bf1.offset(6) = *input.offset(24);
    *bf1.offset(7) = *input.offset(56);
    *bf1.offset(8) = *input.offset(4);
    *bf1.offset(9) = *input.offset(36);
    *bf1.offset(10) = *input.offset(20);
    *bf1.offset(11) = *input.offset(52);
    *bf1.offset(12) = *input.offset(12);
    *bf1.offset(13) = *input.offset(44);
    *bf1.offset(14) = *input.offset(28);
    *bf1.offset(15) = *input.offset(60);
    *bf1.offset(16) = *input.offset(2);
    *bf1.offset(17) = *input.offset(34);
    *bf1.offset(18) = *input.offset(18);
    *bf1.offset(19) = *input.offset(50);
    *bf1.offset(20) = *input.offset(10);
    *bf1.offset(21) = *input.offset(42);
    *bf1.offset(22) = *input.offset(26);
    *bf1.offset(23) = *input.offset(58);
    *bf1.offset(24) = *input.offset(6);
    *bf1.offset(25) = *input.offset(38);
    *bf1.offset(26) = *input.offset(22);
    *bf1.offset(27) = *input.offset(54);
    *bf1.offset(28) = *input.offset(14);
    *bf1.offset(29) = *input.offset(46);
    *bf1.offset(30) = *input.offset(30);
    *bf1.offset(31) = *input.offset(62);
    *bf1.offset(32) = *input.offset(1);
    *bf1.offset(33) = *input.offset(33);
    *bf1.offset(34) = *input.offset(17);
    *bf1.offset(35) = *input.offset(49);
    *bf1.offset(36) = *input.offset(9);
    *bf1.offset(37) = *input.offset(41);
    *bf1.offset(38) = *input.offset(25);
    *bf1.offset(39) = *input.offset(57);
    *bf1.offset(40) = *input.offset(5);
    *bf1.offset(41) = *input.offset(37);
    *bf1.offset(42) = *input.offset(21);
    *bf1.offset(43) = *input.offset(53);
    *bf1.offset(44) = *input.offset(13);
    *bf1.offset(45) = *input.offset(45);
    *bf1.offset(46) = *input.offset(29);
    *bf1.offset(47) = *input.offset(61);
    *bf1.offset(48) = *input.offset(3);
    *bf1.offset(49) = *input.offset(35);
    *bf1.offset(50) = *input.offset(19);
    *bf1.offset(51) = *input.offset(51);
    *bf1.offset(52) = *input.offset(11);
    *bf1.offset(53) = *input.offset(43);
    *bf1.offset(54) = *input.offset(27);
    *bf1.offset(55) = *input.offset(59);
    *bf1.offset(56) = *input.offset(7);
    *bf1.offset(57) = *input.offset(39);
    *bf1.offset(58) = *input.offset(23);
    *bf1.offset(59) = *input.offset(55);
    *bf1.offset(60) = *input.offset(15);
    *bf1.offset(61) = *input.offset(47);
    *bf1.offset(62) = *input.offset(31);
    *bf1.offset(63) = *input.offset(63);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = *bf0.offset(6);
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = *bf0.offset(10);
    *bf1.offset(11) = *bf0.offset(11);
    *bf1.offset(12) = *bf0.offset(12);
    *bf1.offset(13) = *bf0.offset(13);
    *bf1.offset(14) = *bf0.offset(14);
    *bf1.offset(15) = *bf0.offset(15);
    *bf1.offset(16) = *bf0.offset(16);
    *bf1.offset(17) = *bf0.offset(17);
    *bf1.offset(18) = *bf0.offset(18);
    *bf1.offset(19) = *bf0.offset(19);
    *bf1.offset(20) = *bf0.offset(20);
    *bf1.offset(21) = *bf0.offset(21);
    *bf1.offset(22) = *bf0.offset(22);
    *bf1.offset(23) = *bf0.offset(23);
    *bf1.offset(24) = *bf0.offset(24);
    *bf1.offset(25) = *bf0.offset(25);
    *bf1.offset(26) = *bf0.offset(26);
    *bf1.offset(27) = *bf0.offset(27);
    *bf1.offset(28) = *bf0.offset(28);
    *bf1.offset(29) = *bf0.offset(29);
    *bf1.offset(30) = *bf0.offset(30);
    *bf1.offset(31) = *bf0.offset(31);
    *bf1.offset(32) = half_btf(
        *cospi.offset(63),
        *bf0.offset(32),
        -*cospi.offset(1),
        *bf0.offset(63),
        cos_bit as i32,
    );
    *bf1.offset(33) = half_btf(
        *cospi.offset(31),
        *bf0.offset(33),
        -*cospi.offset(33),
        *bf0.offset(62),
        cos_bit as i32,
    );
    *bf1.offset(34) = half_btf(
        *cospi.offset(47),
        *bf0.offset(34),
        -*cospi.offset(17),
        *bf0.offset(61),
        cos_bit as i32,
    );
    *bf1.offset(35) = half_btf(
        *cospi.offset(15),
        *bf0.offset(35),
        -*cospi.offset(49),
        *bf0.offset(60),
        cos_bit as i32,
    );
    *bf1.offset(36) = half_btf(
        *cospi.offset(55),
        *bf0.offset(36),
        -*cospi.offset(9),
        *bf0.offset(59),
        cos_bit as i32,
    );
    *bf1.offset(37) = half_btf(
        *cospi.offset(23),
        *bf0.offset(37),
        -*cospi.offset(41),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(38) = half_btf(
        *cospi.offset(39),
        *bf0.offset(38),
        -*cospi.offset(25),
        *bf0.offset(57),
        cos_bit as i32,
    );
    *bf1.offset(39) = half_btf(
        *cospi.offset(7),
        *bf0.offset(39),
        -*cospi.offset(57),
        *bf0.offset(56),
        cos_bit as i32,
    );
    *bf1.offset(40) = half_btf(
        *cospi.offset(59),
        *bf0.offset(40),
        -*cospi.offset(5),
        *bf0.offset(55),
        cos_bit as i32,
    );
    *bf1.offset(41) = half_btf(
        *cospi.offset(27),
        *bf0.offset(41),
        -*cospi.offset(37),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(42) = half_btf(
        *cospi.offset(43),
        *bf0.offset(42),
        -*cospi.offset(21),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(43) = half_btf(
        *cospi.offset(11),
        *bf0.offset(43),
        -*cospi.offset(53),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(44) = half_btf(
        *cospi.offset(51),
        *bf0.offset(44),
        -*cospi.offset(13),
        *bf0.offset(51),
        cos_bit as i32,
    );
    *bf1.offset(45) = half_btf(
        *cospi.offset(19),
        *bf0.offset(45),
        -*cospi.offset(45),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(46) = half_btf(
        *cospi.offset(35),
        *bf0.offset(46),
        -*cospi.offset(29),
        *bf0.offset(49),
        cos_bit as i32,
    );
    *bf1.offset(47) = half_btf(
        *cospi.offset(3),
        *bf0.offset(47),
        -*cospi.offset(61),
        *bf0.offset(48),
        cos_bit as i32,
    );
    *bf1.offset(48) = half_btf(
        *cospi.offset(61),
        *bf0.offset(47),
        *cospi.offset(3),
        *bf0.offset(48),
        cos_bit as i32,
    );
    *bf1.offset(49) = half_btf(
        *cospi.offset(29),
        *bf0.offset(46),
        *cospi.offset(35),
        *bf0.offset(49),
        cos_bit as i32,
    );
    *bf1.offset(50) = half_btf(
        *cospi.offset(45),
        *bf0.offset(45),
        *cospi.offset(19),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(51) = half_btf(
        *cospi.offset(13),
        *bf0.offset(44),
        *cospi.offset(51),
        *bf0.offset(51),
        cos_bit as i32,
    );
    *bf1.offset(52) = half_btf(
        *cospi.offset(53),
        *bf0.offset(43),
        *cospi.offset(11),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(53) = half_btf(
        *cospi.offset(21),
        *bf0.offset(42),
        *cospi.offset(43),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(54) = half_btf(
        *cospi.offset(37),
        *bf0.offset(41),
        *cospi.offset(27),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(55) = half_btf(
        *cospi.offset(5),
        *bf0.offset(40),
        *cospi.offset(59),
        *bf0.offset(55),
        cos_bit as i32,
    );
    *bf1.offset(56) = half_btf(
        *cospi.offset(57),
        *bf0.offset(39),
        *cospi.offset(7),
        *bf0.offset(56),
        cos_bit as i32,
    );
    *bf1.offset(57) = half_btf(
        *cospi.offset(25),
        *bf0.offset(38),
        *cospi.offset(39),
        *bf0.offset(57),
        cos_bit as i32,
    );
    *bf1.offset(58) = half_btf(
        *cospi.offset(41),
        *bf0.offset(37),
        *cospi.offset(23),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(59) = half_btf(
        *cospi.offset(9),
        *bf0.offset(36),
        *cospi.offset(55),
        *bf0.offset(59),
        cos_bit as i32,
    );
    *bf1.offset(60) = half_btf(
        *cospi.offset(49),
        *bf0.offset(35),
        *cospi.offset(15),
        *bf0.offset(60),
        cos_bit as i32,
    );
    *bf1.offset(61) = half_btf(
        *cospi.offset(17),
        *bf0.offset(34),
        *cospi.offset(47),
        *bf0.offset(61),
        cos_bit as i32,
    );
    *bf1.offset(62) = half_btf(
        *cospi.offset(33),
        *bf0.offset(33),
        *cospi.offset(31),
        *bf0.offset(62),
        cos_bit as i32,
    );
    *bf1.offset(63) = half_btf(
        *cospi.offset(1),
        *bf0.offset(32),
        *cospi.offset(63),
        *bf0.offset(63),
        cos_bit as i32,
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = *bf0.offset(6);
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = *bf0.offset(10);
    *bf1.offset(11) = *bf0.offset(11);
    *bf1.offset(12) = *bf0.offset(12);
    *bf1.offset(13) = *bf0.offset(13);
    *bf1.offset(14) = *bf0.offset(14);
    *bf1.offset(15) = *bf0.offset(15);
    *bf1.offset(16) = half_btf(
        *cospi.offset(62),
        *bf0.offset(16),
        -*cospi.offset(2),
        *bf0.offset(31),
        cos_bit as i32,
    );
    *bf1.offset(17) = half_btf(
        *cospi.offset(30),
        *bf0.offset(17),
        -*cospi.offset(34),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(18) = half_btf(
        *cospi.offset(46),
        *bf0.offset(18),
        -*cospi.offset(18),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(19) = half_btf(
        *cospi.offset(14),
        *bf0.offset(19),
        -*cospi.offset(50),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(20) = half_btf(
        *cospi.offset(54),
        *bf0.offset(20),
        -*cospi.offset(10),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(21) = half_btf(
        *cospi.offset(22),
        *bf0.offset(21),
        -*cospi.offset(42),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = half_btf(
        *cospi.offset(38),
        *bf0.offset(22),
        -*cospi.offset(26),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(23) = half_btf(
        *cospi.offset(6),
        *bf0.offset(23),
        -*cospi.offset(58),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(24) = half_btf(
        *cospi.offset(58),
        *bf0.offset(23),
        *cospi.offset(6),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(25) = half_btf(
        *cospi.offset(26),
        *bf0.offset(22),
        *cospi.offset(38),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(26) = half_btf(
        *cospi.offset(42),
        *bf0.offset(21),
        *cospi.offset(22),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = half_btf(
        *cospi.offset(10),
        *bf0.offset(20),
        *cospi.offset(54),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(28) = half_btf(
        *cospi.offset(50),
        *bf0.offset(19),
        *cospi.offset(14),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(29) = half_btf(
        *cospi.offset(18),
        *bf0.offset(18),
        *cospi.offset(46),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(30) = half_btf(
        *cospi.offset(34),
        *bf0.offset(17),
        *cospi.offset(30),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(31) = half_btf(
        *cospi.offset(2),
        *bf0.offset(16),
        *cospi.offset(62),
        *bf0.offset(31),
        cos_bit as i32,
    );
    *bf1.offset(32) = clamp_value(
        *bf0.offset(32) + *bf0.offset(33),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(33) = clamp_value(
        *bf0.offset(32) - *bf0.offset(33),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(34) = clamp_value(
        -*bf0.offset(34) + *bf0.offset(35),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(35) = clamp_value(
        *bf0.offset(34) + *bf0.offset(35),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(36) = clamp_value(
        *bf0.offset(36) + *bf0.offset(37),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(37) = clamp_value(
        *bf0.offset(36) - *bf0.offset(37),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(38) = clamp_value(
        -*bf0.offset(38) + *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(39) = clamp_value(
        *bf0.offset(38) + *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(40) = clamp_value(
        *bf0.offset(40) + *bf0.offset(41),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(41) = clamp_value(
        *bf0.offset(40) - *bf0.offset(41),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(42) = clamp_value(
        -*bf0.offset(42) + *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(43) = clamp_value(
        *bf0.offset(42) + *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(44) = clamp_value(
        *bf0.offset(44) + *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(45) = clamp_value(
        *bf0.offset(44) - *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(46) = clamp_value(
        -*bf0.offset(46) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(47) = clamp_value(
        *bf0.offset(46) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(48) = clamp_value(
        *bf0.offset(48) + *bf0.offset(49),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(49) = clamp_value(
        *bf0.offset(48) - *bf0.offset(49),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(50) = clamp_value(
        -*bf0.offset(50) + *bf0.offset(51),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(51) = clamp_value(
        *bf0.offset(50) + *bf0.offset(51),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(52) = clamp_value(
        *bf0.offset(52) + *bf0.offset(53),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(53) = clamp_value(
        *bf0.offset(52) - *bf0.offset(53),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(54) = clamp_value(
        -*bf0.offset(54) + *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(55) = clamp_value(
        *bf0.offset(54) + *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(56) = clamp_value(
        *bf0.offset(56) + *bf0.offset(57),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(57) = clamp_value(
        *bf0.offset(56) - *bf0.offset(57),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(58) = clamp_value(
        -*bf0.offset(58) + *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(59) = clamp_value(
        *bf0.offset(58) + *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(60) = clamp_value(
        *bf0.offset(60) + *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(61) = clamp_value(
        *bf0.offset(60) - *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(62) = clamp_value(
        -*bf0.offset(62) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(63) = clamp_value(
        *bf0.offset(62) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = *bf0.offset(5);
    *bf1.offset(6) = *bf0.offset(6);
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = half_btf(
        *cospi.offset(60),
        *bf0.offset(8),
        -*cospi.offset(4),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(9) = half_btf(
        *cospi.offset(28),
        *bf0.offset(9),
        -*cospi.offset(36),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        *cospi.offset(44),
        *bf0.offset(10),
        -*cospi.offset(20),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        *cospi.offset(12),
        *bf0.offset(11),
        -*cospi.offset(52),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        *cospi.offset(52),
        *bf0.offset(11),
        *cospi.offset(12),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(20),
        *bf0.offset(10),
        *cospi.offset(44),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        *cospi.offset(36),
        *bf0.offset(9),
        *cospi.offset(28),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(15) = half_btf(
        *cospi.offset(4),
        *bf0.offset(8),
        *cospi.offset(60),
        *bf0.offset(15),
        cos_bit as i32,
    );
    *bf1.offset(16) = clamp_value(
        *bf0.offset(16) + *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(16) - *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        -*bf0.offset(18) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(18) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        *bf0.offset(20) + *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        *bf0.offset(20) - *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        -*bf0.offset(22) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(22) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        *bf0.offset(24) + *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        *bf0.offset(24) - *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        -*bf0.offset(26) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        *bf0.offset(26) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        *bf0.offset(28) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        *bf0.offset(28) - *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        -*bf0.offset(30) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(30) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(32) = *bf0.offset(32);
    *bf1.offset(33) = half_btf(
        -*cospi.offset(4),
        *bf0.offset(33),
        *cospi.offset(60),
        *bf0.offset(62),
        cos_bit as i32,
    );
    *bf1.offset(34) = half_btf(
        -*cospi.offset(60),
        *bf0.offset(34),
        -*cospi.offset(4),
        *bf0.offset(61),
        cos_bit as i32,
    );
    *bf1.offset(35) = *bf0.offset(35);
    *bf1.offset(36) = *bf0.offset(36);
    *bf1.offset(37) = half_btf(
        -*cospi.offset(36),
        *bf0.offset(37),
        *cospi.offset(28),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(38) = half_btf(
        -*cospi.offset(28),
        *bf0.offset(38),
        -*cospi.offset(36),
        *bf0.offset(57),
        cos_bit as i32,
    );
    *bf1.offset(39) = *bf0.offset(39);
    *bf1.offset(40) = *bf0.offset(40);
    *bf1.offset(41) = half_btf(
        -*cospi.offset(20),
        *bf0.offset(41),
        *cospi.offset(44),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(42) = half_btf(
        -*cospi.offset(44),
        *bf0.offset(42),
        -*cospi.offset(20),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(43) = *bf0.offset(43);
    *bf1.offset(44) = *bf0.offset(44);
    *bf1.offset(45) = half_btf(
        -*cospi.offset(52),
        *bf0.offset(45),
        *cospi.offset(12),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(46) = half_btf(
        -*cospi.offset(12),
        *bf0.offset(46),
        -*cospi.offset(52),
        *bf0.offset(49),
        cos_bit as i32,
    );
    *bf1.offset(47) = *bf0.offset(47);
    *bf1.offset(48) = *bf0.offset(48);
    *bf1.offset(49) = half_btf(
        -*cospi.offset(52),
        *bf0.offset(46),
        *cospi.offset(12),
        *bf0.offset(49),
        cos_bit as i32,
    );
    *bf1.offset(50) = half_btf(
        *cospi.offset(12),
        *bf0.offset(45),
        *cospi.offset(52),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(51) = *bf0.offset(51);
    *bf1.offset(52) = *bf0.offset(52);
    *bf1.offset(53) = half_btf(
        -*cospi.offset(20),
        *bf0.offset(42),
        *cospi.offset(44),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(54) = half_btf(
        *cospi.offset(44),
        *bf0.offset(41),
        *cospi.offset(20),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(55) = *bf0.offset(55);
    *bf1.offset(56) = *bf0.offset(56);
    *bf1.offset(57) = half_btf(
        -*cospi.offset(36),
        *bf0.offset(38),
        *cospi.offset(28),
        *bf0.offset(57),
        cos_bit as i32,
    );
    *bf1.offset(58) = half_btf(
        *cospi.offset(28),
        *bf0.offset(37),
        *cospi.offset(36),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(59) = *bf0.offset(59);
    *bf1.offset(60) = *bf0.offset(60);
    *bf1.offset(61) = half_btf(
        -*cospi.offset(4),
        *bf0.offset(34),
        *cospi.offset(60),
        *bf0.offset(61),
        cos_bit as i32,
    );
    *bf1.offset(62) = half_btf(
        *cospi.offset(60),
        *bf0.offset(33),
        *cospi.offset(4),
        *bf0.offset(62),
        cos_bit as i32,
    );
    *bf1.offset(63) = *bf0.offset(63);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = *bf0.offset(0);
    *bf1.offset(1) = *bf0.offset(1);
    *bf1.offset(2) = *bf0.offset(2);
    *bf1.offset(3) = *bf0.offset(3);
    *bf1.offset(4) = half_btf(
        *cospi.offset(56),
        *bf0.offset(4),
        -*cospi.offset(8),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(5) = half_btf(
        *cospi.offset(24),
        *bf0.offset(5),
        -*cospi.offset(40),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(40),
        *bf0.offset(5),
        *cospi.offset(24),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = half_btf(
        *cospi.offset(8),
        *bf0.offset(4),
        *cospi.offset(56),
        *bf0.offset(7),
        cos_bit as i32,
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(8) - *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        -*bf0.offset(10) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(10) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(12) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(12) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        -*bf0.offset(14) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(14) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = *bf0.offset(16);
    *bf1.offset(17) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(17),
        *cospi.offset(56),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(18) = half_btf(
        -*cospi.offset(56),
        *bf0.offset(18),
        -*cospi.offset(8),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(19) = *bf0.offset(19);
    *bf1.offset(20) = *bf0.offset(20);
    *bf1.offset(21) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(21),
        *cospi.offset(24),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = half_btf(
        -*cospi.offset(24),
        *bf0.offset(22),
        -*cospi.offset(40),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(23) = *bf0.offset(23);
    *bf1.offset(24) = *bf0.offset(24);
    *bf1.offset(25) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(22),
        *cospi.offset(24),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(26) = half_btf(
        *cospi.offset(24),
        *bf0.offset(21),
        *cospi.offset(40),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = *bf0.offset(27);
    *bf1.offset(28) = *bf0.offset(28);
    *bf1.offset(29) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(18),
        *cospi.offset(56),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(30) = half_btf(
        *cospi.offset(56),
        *bf0.offset(17),
        *cospi.offset(8),
        *bf0.offset(30),
        cos_bit as i32,
    );
    *bf1.offset(31) = *bf0.offset(31);
    *bf1.offset(32) = clamp_value(
        *bf0.offset(32) + *bf0.offset(35),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(33) = clamp_value(
        *bf0.offset(33) + *bf0.offset(34),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(34) = clamp_value(
        *bf0.offset(33) - *bf0.offset(34),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(35) = clamp_value(
        *bf0.offset(32) - *bf0.offset(35),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(36) = clamp_value(
        -*bf0.offset(36) + *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(37) = clamp_value(
        -*bf0.offset(37) + *bf0.offset(38),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(38) = clamp_value(
        *bf0.offset(37) + *bf0.offset(38),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(39) = clamp_value(
        *bf0.offset(36) + *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(40) = clamp_value(
        *bf0.offset(40) + *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(41) = clamp_value(
        *bf0.offset(41) + *bf0.offset(42),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(42) = clamp_value(
        *bf0.offset(41) - *bf0.offset(42),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(43) = clamp_value(
        *bf0.offset(40) - *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(44) = clamp_value(
        -*bf0.offset(44) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(45) = clamp_value(
        -*bf0.offset(45) + *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(46) = clamp_value(
        *bf0.offset(45) + *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(47) = clamp_value(
        *bf0.offset(44) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(48) = clamp_value(
        *bf0.offset(48) + *bf0.offset(51),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(49) = clamp_value(
        *bf0.offset(49) + *bf0.offset(50),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(50) = clamp_value(
        *bf0.offset(49) - *bf0.offset(50),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(51) = clamp_value(
        *bf0.offset(48) - *bf0.offset(51),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(52) = clamp_value(
        -*bf0.offset(52) + *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(53) = clamp_value(
        -*bf0.offset(53) + *bf0.offset(54),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(54) = clamp_value(
        *bf0.offset(53) + *bf0.offset(54),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(55) = clamp_value(
        *bf0.offset(52) + *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(56) = clamp_value(
        *bf0.offset(56) + *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(57) = clamp_value(
        *bf0.offset(57) + *bf0.offset(58),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(58) = clamp_value(
        *bf0.offset(57) - *bf0.offset(58),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(59) = clamp_value(
        *bf0.offset(56) - *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(60) = clamp_value(
        -*bf0.offset(60) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(61) = clamp_value(
        -*bf0.offset(61) + *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(62) = clamp_value(
        *bf0.offset(61) + *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(63) = clamp_value(
        *bf0.offset(60) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        *cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(1) = half_btf(
        *cospi.offset(32),
        *bf0.offset(0),
        -*cospi.offset(32),
        *bf0.offset(1),
        cos_bit as i32,
    );
    *bf1.offset(2) = half_btf(
        *cospi.offset(48),
        *bf0.offset(2),
        -*cospi.offset(16),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(3) = half_btf(
        *cospi.offset(16),
        *bf0.offset(2),
        *cospi.offset(48),
        *bf0.offset(3),
        cos_bit as i32,
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(4) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        -*bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(6) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(9),
        *cospi.offset(48),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(10) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(10),
        -*cospi.offset(16),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = *bf0.offset(11);
    *bf1.offset(12) = *bf0.offset(12);
    *bf1.offset(13) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(10),
        *cospi.offset(48),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = half_btf(
        *cospi.offset(48),
        *bf0.offset(9),
        *cospi.offset(16),
        *bf0.offset(14),
        cos_bit as i32,
    );
    *bf1.offset(15) = *bf0.offset(15);
    *bf1.offset(16) = clamp_value(
        *bf0.offset(16) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(17) + *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        *bf0.offset(17) - *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(16) - *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        -*bf0.offset(20) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        -*bf0.offset(21) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        *bf0.offset(21) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(20) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        *bf0.offset(24) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        *bf0.offset(25) + *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        *bf0.offset(25) - *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        *bf0.offset(24) - *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        -*bf0.offset(28) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        -*bf0.offset(29) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        *bf0.offset(29) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(28) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(32) = *bf0.offset(32);
    *bf1.offset(33) = *bf0.offset(33);
    *bf1.offset(34) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(34),
        *cospi.offset(56),
        *bf0.offset(61),
        cos_bit as i32,
    );
    *bf1.offset(35) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(35),
        *cospi.offset(56),
        *bf0.offset(60),
        cos_bit as i32,
    );
    *bf1.offset(36) = half_btf(
        -*cospi.offset(56),
        *bf0.offset(36),
        -*cospi.offset(8),
        *bf0.offset(59),
        cos_bit as i32,
    );
    *bf1.offset(37) = half_btf(
        -*cospi.offset(56),
        *bf0.offset(37),
        -*cospi.offset(8),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(38) = *bf0.offset(38);
    *bf1.offset(39) = *bf0.offset(39);
    *bf1.offset(40) = *bf0.offset(40);
    *bf1.offset(41) = *bf0.offset(41);
    *bf1.offset(42) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(42),
        *cospi.offset(24),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(43) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(43),
        *cospi.offset(24),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(44) = half_btf(
        -*cospi.offset(24),
        *bf0.offset(44),
        -*cospi.offset(40),
        *bf0.offset(51),
        cos_bit as i32,
    );
    *bf1.offset(45) = half_btf(
        -*cospi.offset(24),
        *bf0.offset(45),
        -*cospi.offset(40),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(46) = *bf0.offset(46);
    *bf1.offset(47) = *bf0.offset(47);
    *bf1.offset(48) = *bf0.offset(48);
    *bf1.offset(49) = *bf0.offset(49);
    *bf1.offset(50) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(45),
        *cospi.offset(24),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(51) = half_btf(
        -*cospi.offset(40),
        *bf0.offset(44),
        *cospi.offset(24),
        *bf0.offset(51),
        cos_bit as i32,
    );
    *bf1.offset(52) = half_btf(
        *cospi.offset(24),
        *bf0.offset(43),
        *cospi.offset(40),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(53) = half_btf(
        *cospi.offset(24),
        *bf0.offset(42),
        *cospi.offset(40),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(54) = *bf0.offset(54);
    *bf1.offset(55) = *bf0.offset(55);
    *bf1.offset(56) = *bf0.offset(56);
    *bf1.offset(57) = *bf0.offset(57);
    *bf1.offset(58) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(37),
        *cospi.offset(56),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(59) = half_btf(
        -*cospi.offset(8),
        *bf0.offset(36),
        *cospi.offset(56),
        *bf0.offset(59),
        cos_bit as i32,
    );
    *bf1.offset(60) = half_btf(
        *cospi.offset(56),
        *bf0.offset(35),
        *cospi.offset(8),
        *bf0.offset(60),
        cos_bit as i32,
    );
    *bf1.offset(61) = half_btf(
        *cospi.offset(56),
        *bf0.offset(34),
        *cospi.offset(8),
        *bf0.offset(61),
        cos_bit as i32,
    );
    *bf1.offset(62) = *bf0.offset(62);
    *bf1.offset(63) = *bf0.offset(63);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(1) - *bf0.offset(2),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(0) - *bf0.offset(3),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = *bf0.offset(4);
    *bf1.offset(5) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(6) = half_btf(
        *cospi.offset(32),
        *bf0.offset(5),
        *cospi.offset(32),
        *bf0.offset(6),
        cos_bit as i32,
    );
    *bf1.offset(7) = *bf0.offset(7);
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(9) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(8) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        -*bf0.offset(12) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        -*bf0.offset(13) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(13) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(12) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = *bf0.offset(16);
    *bf1.offset(17) = *bf0.offset(17);
    *bf1.offset(18) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(18),
        *cospi.offset(48),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(19) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(19),
        *cospi.offset(48),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(20) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(20),
        -*cospi.offset(16),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(21) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(21),
        -*cospi.offset(16),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = *bf0.offset(22);
    *bf1.offset(23) = *bf0.offset(23);
    *bf1.offset(24) = *bf0.offset(24);
    *bf1.offset(25) = *bf0.offset(25);
    *bf1.offset(26) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(21),
        *cospi.offset(48),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(20),
        *cospi.offset(48),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(28) = half_btf(
        *cospi.offset(48),
        *bf0.offset(19),
        *cospi.offset(16),
        *bf0.offset(28),
        cos_bit as i32,
    );
    *bf1.offset(29) = half_btf(
        *cospi.offset(48),
        *bf0.offset(18),
        *cospi.offset(16),
        *bf0.offset(29),
        cos_bit as i32,
    );
    *bf1.offset(30) = *bf0.offset(30);
    *bf1.offset(31) = *bf0.offset(31);
    *bf1.offset(32) = clamp_value(
        *bf0.offset(32) + *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(33) = clamp_value(
        *bf0.offset(33) + *bf0.offset(38),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(34) = clamp_value(
        *bf0.offset(34) + *bf0.offset(37),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(35) = clamp_value(
        *bf0.offset(35) + *bf0.offset(36),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(36) = clamp_value(
        *bf0.offset(35) - *bf0.offset(36),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(37) = clamp_value(
        *bf0.offset(34) - *bf0.offset(37),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(38) = clamp_value(
        *bf0.offset(33) - *bf0.offset(38),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(39) = clamp_value(
        *bf0.offset(32) - *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(40) = clamp_value(
        -*bf0.offset(40) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(41) = clamp_value(
        -*bf0.offset(41) + *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(42) = clamp_value(
        -*bf0.offset(42) + *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(43) = clamp_value(
        -*bf0.offset(43) + *bf0.offset(44),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(44) = clamp_value(
        *bf0.offset(43) + *bf0.offset(44),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(45) = clamp_value(
        *bf0.offset(42) + *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(46) = clamp_value(
        *bf0.offset(41) + *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(47) = clamp_value(
        *bf0.offset(40) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(48) = clamp_value(
        *bf0.offset(48) + *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(49) = clamp_value(
        *bf0.offset(49) + *bf0.offset(54),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(50) = clamp_value(
        *bf0.offset(50) + *bf0.offset(53),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(51) = clamp_value(
        *bf0.offset(51) + *bf0.offset(52),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(52) = clamp_value(
        *bf0.offset(51) - *bf0.offset(52),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(53) = clamp_value(
        *bf0.offset(50) - *bf0.offset(53),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(54) = clamp_value(
        *bf0.offset(49) - *bf0.offset(54),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(55) = clamp_value(
        *bf0.offset(48) - *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(56) = clamp_value(
        -*bf0.offset(56) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(57) = clamp_value(
        -*bf0.offset(57) + *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(58) = clamp_value(
        -*bf0.offset(58) + *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(59) = clamp_value(
        -*bf0.offset(59) + *bf0.offset(60),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(60) = clamp_value(
        *bf0.offset(59) + *bf0.offset(60),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(61) = clamp_value(
        *bf0.offset(58) + *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(62) = clamp_value(
        *bf0.offset(57) + *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(63) = clamp_value(
        *bf0.offset(56) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(3) - *bf0.offset(4),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(2) - *bf0.offset(5),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(1) - *bf0.offset(6),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(0) - *bf0.offset(7),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = *bf0.offset(8);
    *bf1.offset(9) = *bf0.offset(9);
    *bf1.offset(10) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(10),
        *cospi.offset(32),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(11) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(11),
        *cospi.offset(32),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(12) = half_btf(
        *cospi.offset(32),
        *bf0.offset(11),
        *cospi.offset(32),
        *bf0.offset(12),
        cos_bit as i32,
    );
    *bf1.offset(13) = half_btf(
        *cospi.offset(32),
        *bf0.offset(10),
        *cospi.offset(32),
        *bf0.offset(13),
        cos_bit as i32,
    );
    *bf1.offset(14) = *bf0.offset(14);
    *bf1.offset(15) = *bf0.offset(15);
    *bf1.offset(16) = clamp_value(
        *bf0.offset(16) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(17) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        *bf0.offset(18) + *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(19) + *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        *bf0.offset(19) - *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        *bf0.offset(18) - *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        *bf0.offset(17) - *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(16) - *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        -*bf0.offset(24) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        -*bf0.offset(25) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        -*bf0.offset(26) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        -*bf0.offset(27) + *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        *bf0.offset(27) + *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        *bf0.offset(26) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        *bf0.offset(25) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(24) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(32) = *bf0.offset(32);
    *bf1.offset(33) = *bf0.offset(33);
    *bf1.offset(34) = *bf0.offset(34);
    *bf1.offset(35) = *bf0.offset(35);
    *bf1.offset(36) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(36),
        *cospi.offset(48),
        *bf0.offset(59),
        cos_bit as i32,
    );
    *bf1.offset(37) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(37),
        *cospi.offset(48),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(38) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(38),
        *cospi.offset(48),
        *bf0.offset(57),
        cos_bit as i32,
    );
    *bf1.offset(39) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(39),
        *cospi.offset(48),
        *bf0.offset(56),
        cos_bit as i32,
    );
    *bf1.offset(40) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(40),
        -*cospi.offset(16),
        *bf0.offset(55),
        cos_bit as i32,
    );
    *bf1.offset(41) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(41),
        -*cospi.offset(16),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(42) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(42),
        -*cospi.offset(16),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(43) = half_btf(
        -*cospi.offset(48),
        *bf0.offset(43),
        -*cospi.offset(16),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(44) = *bf0.offset(44);
    *bf1.offset(45) = *bf0.offset(45);
    *bf1.offset(46) = *bf0.offset(46);
    *bf1.offset(47) = *bf0.offset(47);
    *bf1.offset(48) = *bf0.offset(48);
    *bf1.offset(49) = *bf0.offset(49);
    *bf1.offset(50) = *bf0.offset(50);
    *bf1.offset(51) = *bf0.offset(51);
    *bf1.offset(52) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(43),
        *cospi.offset(48),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(53) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(42),
        *cospi.offset(48),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(54) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(41),
        *cospi.offset(48),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(55) = half_btf(
        -*cospi.offset(16),
        *bf0.offset(40),
        *cospi.offset(48),
        *bf0.offset(55),
        cos_bit as i32,
    );
    *bf1.offset(56) = half_btf(
        *cospi.offset(48),
        *bf0.offset(39),
        *cospi.offset(16),
        *bf0.offset(56),
        cos_bit as i32,
    );
    *bf1.offset(57) = half_btf(
        *cospi.offset(48),
        *bf0.offset(38),
        *cospi.offset(16),
        *bf0.offset(57),
        cos_bit as i32,
    );
    *bf1.offset(58) = half_btf(
        *cospi.offset(48),
        *bf0.offset(37),
        *cospi.offset(16),
        *bf0.offset(58),
        cos_bit as i32,
    );
    *bf1.offset(59) = half_btf(
        *cospi.offset(48),
        *bf0.offset(36),
        *cospi.offset(16),
        *bf0.offset(59),
        cos_bit as i32,
    );
    *bf1.offset(60) = *bf0.offset(60);
    *bf1.offset(61) = *bf0.offset(61);
    *bf1.offset(62) = *bf0.offset(62);
    *bf1.offset(63) = *bf0.offset(63);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(6) + *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(7) + *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(7) - *bf0.offset(8),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(6) - *bf0.offset(9),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(5) - *bf0.offset(10),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(4) - *bf0.offset(11),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(3) - *bf0.offset(12),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(2) - *bf0.offset(13),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(1) - *bf0.offset(14),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(0) - *bf0.offset(15),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = *bf0.offset(16);
    *bf1.offset(17) = *bf0.offset(17);
    *bf1.offset(18) = *bf0.offset(18);
    *bf1.offset(19) = *bf0.offset(19);
    *bf1.offset(20) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(20),
        *cospi.offset(32),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(21) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(21),
        *cospi.offset(32),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(22) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(22),
        *cospi.offset(32),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(23) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(23),
        *cospi.offset(32),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(24) = half_btf(
        *cospi.offset(32),
        *bf0.offset(23),
        *cospi.offset(32),
        *bf0.offset(24),
        cos_bit as i32,
    );
    *bf1.offset(25) = half_btf(
        *cospi.offset(32),
        *bf0.offset(22),
        *cospi.offset(32),
        *bf0.offset(25),
        cos_bit as i32,
    );
    *bf1.offset(26) = half_btf(
        *cospi.offset(32),
        *bf0.offset(21),
        *cospi.offset(32),
        *bf0.offset(26),
        cos_bit as i32,
    );
    *bf1.offset(27) = half_btf(
        *cospi.offset(32),
        *bf0.offset(20),
        *cospi.offset(32),
        *bf0.offset(27),
        cos_bit as i32,
    );
    *bf1.offset(28) = *bf0.offset(28);
    *bf1.offset(29) = *bf0.offset(29);
    *bf1.offset(30) = *bf0.offset(30);
    *bf1.offset(31) = *bf0.offset(31);
    *bf1.offset(32) = clamp_value(
        *bf0.offset(32) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(33) = clamp_value(
        *bf0.offset(33) + *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(34) = clamp_value(
        *bf0.offset(34) + *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(35) = clamp_value(
        *bf0.offset(35) + *bf0.offset(44),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(36) = clamp_value(
        *bf0.offset(36) + *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(37) = clamp_value(
        *bf0.offset(37) + *bf0.offset(42),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(38) = clamp_value(
        *bf0.offset(38) + *bf0.offset(41),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(39) = clamp_value(
        *bf0.offset(39) + *bf0.offset(40),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(40) = clamp_value(
        *bf0.offset(39) - *bf0.offset(40),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(41) = clamp_value(
        *bf0.offset(38) - *bf0.offset(41),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(42) = clamp_value(
        *bf0.offset(37) - *bf0.offset(42),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(43) = clamp_value(
        *bf0.offset(36) - *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(44) = clamp_value(
        *bf0.offset(35) - *bf0.offset(44),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(45) = clamp_value(
        *bf0.offset(34) - *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(46) = clamp_value(
        *bf0.offset(33) - *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(47) = clamp_value(
        *bf0.offset(32) - *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(48) = clamp_value(
        -*bf0.offset(48) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(49) = clamp_value(
        -*bf0.offset(49) + *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(50) = clamp_value(
        -*bf0.offset(50) + *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(51) = clamp_value(
        -*bf0.offset(51) + *bf0.offset(60),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(52) = clamp_value(
        -*bf0.offset(52) + *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(53) = clamp_value(
        -*bf0.offset(53) + *bf0.offset(58),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(54) = clamp_value(
        -*bf0.offset(54) + *bf0.offset(57),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(55) = clamp_value(
        -*bf0.offset(55) + *bf0.offset(56),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(56) = clamp_value(
        *bf0.offset(55) + *bf0.offset(56),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(57) = clamp_value(
        *bf0.offset(54) + *bf0.offset(57),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(58) = clamp_value(
        *bf0.offset(53) + *bf0.offset(58),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(59) = clamp_value(
        *bf0.offset(52) + *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(60) = clamp_value(
        *bf0.offset(51) + *bf0.offset(60),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(61) = clamp_value(
        *bf0.offset(50) + *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(62) = clamp_value(
        *bf0.offset(49) + *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(63) = clamp_value(
        *bf0.offset(48) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = output;
    bf1 = step.as_mut_ptr();
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(6) + *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(7) + *bf0.offset(24),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(10) + *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(11) + *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(12) + *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(13) + *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(14) + *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(15) + *bf0.offset(16),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = clamp_value(
        *bf0.offset(15) - *bf0.offset(16),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(14) - *bf0.offset(17),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        *bf0.offset(13) - *bf0.offset(18),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(12) - *bf0.offset(19),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        *bf0.offset(11) - *bf0.offset(20),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        *bf0.offset(10) - *bf0.offset(21),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        *bf0.offset(9) - *bf0.offset(22),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(8) - *bf0.offset(23),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        *bf0.offset(7) - *bf0.offset(24),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        *bf0.offset(6) - *bf0.offset(25),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        *bf0.offset(5) - *bf0.offset(26),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        *bf0.offset(4) - *bf0.offset(27),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        *bf0.offset(3) - *bf0.offset(28),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        *bf0.offset(2) - *bf0.offset(29),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        *bf0.offset(1) - *bf0.offset(30),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(0) - *bf0.offset(31),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(32) = *bf0.offset(32);
    *bf1.offset(33) = *bf0.offset(33);
    *bf1.offset(34) = *bf0.offset(34);
    *bf1.offset(35) = *bf0.offset(35);
    *bf1.offset(36) = *bf0.offset(36);
    *bf1.offset(37) = *bf0.offset(37);
    *bf1.offset(38) = *bf0.offset(38);
    *bf1.offset(39) = *bf0.offset(39);
    *bf1.offset(40) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(40),
        *cospi.offset(32),
        *bf0.offset(55),
        cos_bit as i32,
    );
    *bf1.offset(41) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(41),
        *cospi.offset(32),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(42) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(42),
        *cospi.offset(32),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(43) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(43),
        *cospi.offset(32),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(44) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(44),
        *cospi.offset(32),
        *bf0.offset(51),
        cos_bit as i32,
    );
    *bf1.offset(45) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(45),
        *cospi.offset(32),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(46) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(46),
        *cospi.offset(32),
        *bf0.offset(49),
        cos_bit as i32,
    );
    *bf1.offset(47) = half_btf(
        -*cospi.offset(32),
        *bf0.offset(47),
        *cospi.offset(32),
        *bf0.offset(48),
        cos_bit as i32,
    );
    *bf1.offset(48) = half_btf(
        *cospi.offset(32),
        *bf0.offset(47),
        *cospi.offset(32),
        *bf0.offset(48),
        cos_bit as i32,
    );
    *bf1.offset(49) = half_btf(
        *cospi.offset(32),
        *bf0.offset(46),
        *cospi.offset(32),
        *bf0.offset(49),
        cos_bit as i32,
    );
    *bf1.offset(50) = half_btf(
        *cospi.offset(32),
        *bf0.offset(45),
        *cospi.offset(32),
        *bf0.offset(50),
        cos_bit as i32,
    );
    *bf1.offset(51) = half_btf(
        *cospi.offset(32),
        *bf0.offset(44),
        *cospi.offset(32),
        *bf0.offset(51),
        cos_bit as i32,
    );
    *bf1.offset(52) = half_btf(
        *cospi.offset(32),
        *bf0.offset(43),
        *cospi.offset(32),
        *bf0.offset(52),
        cos_bit as i32,
    );
    *bf1.offset(53) = half_btf(
        *cospi.offset(32),
        *bf0.offset(42),
        *cospi.offset(32),
        *bf0.offset(53),
        cos_bit as i32,
    );
    *bf1.offset(54) = half_btf(
        *cospi.offset(32),
        *bf0.offset(41),
        *cospi.offset(32),
        *bf0.offset(54),
        cos_bit as i32,
    );
    *bf1.offset(55) = half_btf(
        *cospi.offset(32),
        *bf0.offset(40),
        *cospi.offset(32),
        *bf0.offset(55),
        cos_bit as i32,
    );
    *bf1.offset(56) = *bf0.offset(56);
    *bf1.offset(57) = *bf0.offset(57);
    *bf1.offset(58) = *bf0.offset(58);
    *bf1.offset(59) = *bf0.offset(59);
    *bf1.offset(60) = *bf0.offset(60);
    *bf1.offset(61) = *bf0.offset(61);
    *bf1.offset(62) = *bf0.offset(62);
    *bf1.offset(63) = *bf0.offset(63);
    av1_range_check_buf(stage, input, bf1, size, *stage_range.offset(stage as isize));
    stage += 1;
    bf0 = step.as_mut_ptr();
    bf1 = output;
    *bf1.offset(0) = clamp_value(
        *bf0.offset(0) + *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(1) = clamp_value(
        *bf0.offset(1) + *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(2) = clamp_value(
        *bf0.offset(2) + *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(3) = clamp_value(
        *bf0.offset(3) + *bf0.offset(60),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(4) = clamp_value(
        *bf0.offset(4) + *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(5) = clamp_value(
        *bf0.offset(5) + *bf0.offset(58),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(6) = clamp_value(
        *bf0.offset(6) + *bf0.offset(57),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(7) = clamp_value(
        *bf0.offset(7) + *bf0.offset(56),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(8) = clamp_value(
        *bf0.offset(8) + *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(9) = clamp_value(
        *bf0.offset(9) + *bf0.offset(54),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(10) = clamp_value(
        *bf0.offset(10) + *bf0.offset(53),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(11) = clamp_value(
        *bf0.offset(11) + *bf0.offset(52),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(12) = clamp_value(
        *bf0.offset(12) + *bf0.offset(51),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(13) = clamp_value(
        *bf0.offset(13) + *bf0.offset(50),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(14) = clamp_value(
        *bf0.offset(14) + *bf0.offset(49),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(15) = clamp_value(
        *bf0.offset(15) + *bf0.offset(48),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(16) = clamp_value(
        *bf0.offset(16) + *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(17) = clamp_value(
        *bf0.offset(17) + *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(18) = clamp_value(
        *bf0.offset(18) + *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(19) = clamp_value(
        *bf0.offset(19) + *bf0.offset(44),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(20) = clamp_value(
        *bf0.offset(20) + *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(21) = clamp_value(
        *bf0.offset(21) + *bf0.offset(42),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(22) = clamp_value(
        *bf0.offset(22) + *bf0.offset(41),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(23) = clamp_value(
        *bf0.offset(23) + *bf0.offset(40),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(24) = clamp_value(
        *bf0.offset(24) + *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(25) = clamp_value(
        *bf0.offset(25) + *bf0.offset(38),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(26) = clamp_value(
        *bf0.offset(26) + *bf0.offset(37),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(27) = clamp_value(
        *bf0.offset(27) + *bf0.offset(36),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(28) = clamp_value(
        *bf0.offset(28) + *bf0.offset(35),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(29) = clamp_value(
        *bf0.offset(29) + *bf0.offset(34),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(30) = clamp_value(
        *bf0.offset(30) + *bf0.offset(33),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(31) = clamp_value(
        *bf0.offset(31) + *bf0.offset(32),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(32) = clamp_value(
        *bf0.offset(31) - *bf0.offset(32),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(33) = clamp_value(
        *bf0.offset(30) - *bf0.offset(33),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(34) = clamp_value(
        *bf0.offset(29) - *bf0.offset(34),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(35) = clamp_value(
        *bf0.offset(28) - *bf0.offset(35),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(36) = clamp_value(
        *bf0.offset(27) - *bf0.offset(36),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(37) = clamp_value(
        *bf0.offset(26) - *bf0.offset(37),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(38) = clamp_value(
        *bf0.offset(25) - *bf0.offset(38),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(39) = clamp_value(
        *bf0.offset(24) - *bf0.offset(39),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(40) = clamp_value(
        *bf0.offset(23) - *bf0.offset(40),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(41) = clamp_value(
        *bf0.offset(22) - *bf0.offset(41),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(42) = clamp_value(
        *bf0.offset(21) - *bf0.offset(42),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(43) = clamp_value(
        *bf0.offset(20) - *bf0.offset(43),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(44) = clamp_value(
        *bf0.offset(19) - *bf0.offset(44),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(45) = clamp_value(
        *bf0.offset(18) - *bf0.offset(45),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(46) = clamp_value(
        *bf0.offset(17) - *bf0.offset(46),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(47) = clamp_value(
        *bf0.offset(16) - *bf0.offset(47),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(48) = clamp_value(
        *bf0.offset(15) - *bf0.offset(48),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(49) = clamp_value(
        *bf0.offset(14) - *bf0.offset(49),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(50) = clamp_value(
        *bf0.offset(13) - *bf0.offset(50),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(51) = clamp_value(
        *bf0.offset(12) - *bf0.offset(51),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(52) = clamp_value(
        *bf0.offset(11) - *bf0.offset(52),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(53) = clamp_value(
        *bf0.offset(10) - *bf0.offset(53),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(54) = clamp_value(
        *bf0.offset(9) - *bf0.offset(54),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(55) = clamp_value(
        *bf0.offset(8) - *bf0.offset(55),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(56) = clamp_value(
        *bf0.offset(7) - *bf0.offset(56),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(57) = clamp_value(
        *bf0.offset(6) - *bf0.offset(57),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(58) = clamp_value(
        *bf0.offset(5) - *bf0.offset(58),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(59) = clamp_value(
        *bf0.offset(4) - *bf0.offset(59),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(60) = clamp_value(
        *bf0.offset(3) - *bf0.offset(60),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(61) = clamp_value(
        *bf0.offset(2) - *bf0.offset(61),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(62) = clamp_value(
        *bf0.offset(1) - *bf0.offset(62),
        *stage_range.offset(stage as isize),
    );
    *bf1.offset(63) = clamp_value(
        *bf0.offset(0) - *bf0.offset(63),
        *stage_range.offset(stage as isize),
    );
}

#[cfg(feature = "port-test-bridges")]
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_port_aom_inline_round_shift"
)]
pub unsafe extern "C-unwind" fn port_aom_inline_round_shift(value: i64, bit: i32) -> i32 {
    round_shift(value, bit)
}
