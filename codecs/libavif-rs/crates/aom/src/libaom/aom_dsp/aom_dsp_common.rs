/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/aom_dsp_common.h: the functions and tables that more than one module uses.

#![forbid(unsafe_code)]

#[inline(always)]
pub(crate) fn AOMMIN(x: i32, y: i32) -> i32 {
    if x < y {
        x
    } else {
        y
    }
}

#[inline(always)]
pub(crate) fn AOMMAX(x: i32, y: i32) -> i32 {
    if x > y {
        x
    } else {
        y
    }
}

#[inline]
pub(crate) extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}

#[inline]
pub(crate) extern "C-unwind" fn clamp64(value: i64, low: i64, high: i64) -> i64 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}

#[inline]
pub(crate) extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
}

#[inline]
pub(crate) extern "C-unwind" fn clip_pixel_highbd(val: i32, bd: i32) -> u16 {
    match bd {
        10 => {
            return clamp(val, 0, 1023) as u16;
        }
        12 => {
            return clamp(val, 0, 4095) as u16;
        }
        8 | _ => {
            return clamp(val, 0, 255) as u16;
        }
    };
}

#[inline]
pub(crate) extern "C-unwind" fn fclamp(value: f64, low: f64, high: f64) -> f64 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}

#[inline]
pub(crate) extern "C-unwind" fn negative_to_zero(value: i32) -> u32 {
    return (value
        & !(value
            >> (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul(8 as usize)
                .wrapping_sub(1 as usize))) as u32;
}

#[inline]
pub(crate) extern "C-unwind" fn saturate_cast_double_to_int(d: f64) -> i32 {
    if d > i32::MAX as f64 {
        return i32::MAX;
    }
    return d as i32;
}
