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

// Ported from upstream/aom/av1/common/warped_motion.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::platform::libm::llabs;
use crate::types::*;
use libc::abs;

#[inline]
extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
}
#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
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
#[inline]
extern "C-unwind" fn clip_pixel_highbd(val: i32, bd: i32) -> u16 {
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
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
static block_size_wide: [u8; 22] = [
    4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 32, 64, 64, 64, 128, 128, 4, 16, 8, 32, 16, 64,
];
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_warped_filter")]
pub static av1_warped_filter: [[WarpedFilterCoeff; 8]; 193] = [
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        4 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        3 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        2 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        16 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        23 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        118 as WarpedFilterCoeff,
        30 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        33 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        38 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        41 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        110 as WarpedFilterCoeff,
        43 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        46 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        49 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        51 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        54 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        56 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        59 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        62 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        64 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        67 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        69 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        72 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        84 as WarpedFilterCoeff,
        74 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        77 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        79 as WarpedFilterCoeff,
        79 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        77 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        74 as WarpedFilterCoeff,
        84 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        72 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        69 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        67 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        64 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        62 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        59 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        -22 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        56 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        54 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        51 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        -21 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        49 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        46 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        -20 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        43 as WarpedFilterCoeff,
        110 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        41 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        -19 as WarpedFilterCoeff,
        7 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        38 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        33 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        30 as WarpedFilterCoeff,
        118 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        5 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        23 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        16 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        -1 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        78 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        75 as WarpedFilterCoeff,
        80 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        73 as WarpedFilterCoeff,
        82 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        70 as WarpedFilterCoeff,
        85 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        68 as WarpedFilterCoeff,
        87 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        65 as WarpedFilterCoeff,
        89 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        63 as WarpedFilterCoeff,
        91 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        60 as WarpedFilterCoeff,
        94 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        58 as WarpedFilterCoeff,
        96 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        55 as WarpedFilterCoeff,
        98 as WarpedFilterCoeff,
        -18 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        52 as WarpedFilterCoeff,
        100 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        50 as WarpedFilterCoeff,
        102 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        47 as WarpedFilterCoeff,
        104 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        45 as WarpedFilterCoeff,
        106 as WarpedFilterCoeff,
        -17 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        42 as WarpedFilterCoeff,
        108 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        40 as WarpedFilterCoeff,
        109 as WarpedFilterCoeff,
        -16 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        37 as WarpedFilterCoeff,
        111 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        35 as WarpedFilterCoeff,
        113 as WarpedFilterCoeff,
        -15 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        32 as WarpedFilterCoeff,
        114 as WarpedFilterCoeff,
        -14 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        29 as WarpedFilterCoeff,
        116 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        27 as WarpedFilterCoeff,
        117 as WarpedFilterCoeff,
        -13 as WarpedFilterCoeff,
        3 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        25 as WarpedFilterCoeff,
        119 as WarpedFilterCoeff,
        -12 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        22 as WarpedFilterCoeff,
        120 as WarpedFilterCoeff,
        -11 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        20 as WarpedFilterCoeff,
        121 as WarpedFilterCoeff,
        -10 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        18 as WarpedFilterCoeff,
        122 as WarpedFilterCoeff,
        -9 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        15 as WarpedFilterCoeff,
        123 as WarpedFilterCoeff,
        -8 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        13 as WarpedFilterCoeff,
        124 as WarpedFilterCoeff,
        -7 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        11 as WarpedFilterCoeff,
        125 as WarpedFilterCoeff,
        -6 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        8 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -5 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
        -2 as WarpedFilterCoeff,
        6 as WarpedFilterCoeff,
        126 as WarpedFilterCoeff,
        -4 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        4 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -3 as WarpedFilterCoeff,
        1 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
    [
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
        2 as WarpedFilterCoeff,
        127 as WarpedFilterCoeff,
        -1 as WarpedFilterCoeff,
        0 as WarpedFilterCoeff,
    ],
];
pub const DIV_LUT_PREC_BITS: i32 = 14;
pub const DIV_LUT_BITS: i32 = 8;
static div_lut: [u16; 257] = [
    16384, 16320, 16257, 16194, 16132, 16070, 16009, 15948, 15888, 15828, 15768, 15709, 15650,
    15592, 15534, 15477, 15420, 15364, 15308, 15252, 15197, 15142, 15087, 15033, 14980, 14926,
    14873, 14821, 14769, 14717, 14665, 14614, 14564, 14513, 14463, 14413, 14364, 14315, 14266,
    14218, 14170, 14122, 14075, 14028, 13981, 13935, 13888, 13843, 13797, 13752, 13707, 13662,
    13618, 13574, 13530, 13487, 13443, 13400, 13358, 13315, 13273, 13231, 13190, 13148, 13107,
    13066, 13026, 12985, 12945, 12906, 12866, 12827, 12788, 12749, 12710, 12672, 12633, 12596,
    12558, 12520, 12483, 12446, 12409, 12373, 12336, 12300, 12264, 12228, 12193, 12157, 12122,
    12087, 12053, 12018, 11984, 11950, 11916, 11882, 11848, 11815, 11782, 11749, 11716, 11683,
    11651, 11619, 11586, 11555, 11523, 11491, 11460, 11429, 11398, 11367, 11336, 11305, 11275,
    11245, 11215, 11185, 11155, 11125, 11096, 11067, 11038, 11009, 10980, 10951, 10923, 10894,
    10866, 10838, 10810, 10782, 10755, 10727, 10700, 10673, 10645, 10618, 10592, 10565, 10538,
    10512, 10486, 10460, 10434, 10408, 10382, 10356, 10331, 10305, 10280, 10255, 10230, 10205,
    10180, 10156, 10131, 10107, 10082, 10058, 10034, 10010, 9986, 9963, 9939, 9916, 9892, 9869,
    9846, 9823, 9800, 9777, 9754, 9732, 9709, 9687, 9664, 9642, 9620, 9598, 9576, 9554, 9533, 9511,
    9489, 9468, 9447, 9425, 9404, 9383, 9362, 9341, 9321, 9300, 9279, 9259, 9239, 9218, 9198, 9178,
    9158, 9138, 9118, 9098, 9079, 9059, 9039, 9020, 9001, 8981, 8962, 8943, 8924, 8905, 8886, 8867,
    8849, 8830, 8812, 8793, 8775, 8756, 8738, 8720, 8702, 8684, 8666, 8648, 8630, 8613, 8595, 8577,
    8560, 8542, 8525, 8508, 8490, 8473, 8456, 8439, 8422, 8405, 8389, 8372, 8355, 8339, 8322, 8306,
    8289, 8273, 8257, 8240, 8224, 8208, 8192,
];
unsafe extern "C-unwind" fn resolve_divisor_64(D: u64, shift: *mut i16) -> i16 {
    let mut f: i64 = 0;
    *shift = (if D >> 32 != 0 {
        get_msb((D >> 32) as u32) + 32
    } else {
        get_msb(D as u32)
    }) as i16;
    let e: i64 = D.wrapping_sub((1 as u64) << *shift as i32) as i64;
    if *shift as i32 > DIV_LUT_BITS {
        f = e + ((1 as i64) << *shift as i32 - 8 >> 1) >> *shift as i32 - 8;
    } else {
        f = e << DIV_LUT_BITS - *shift as i32;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(f <= (1 << 8) as i64) {
        crate::platform::ferrisma_assert_fail(
            b"f <= DIV_LUT_NUM\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            183 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"resolve_divisor_64\0"))
                .as_ptr(),
        );
    } else {
    };
    *shift = (*shift as i32 + DIV_LUT_PREC_BITS) as i16;
    return div_lut[f as usize] as i16;
}
unsafe extern "C-unwind" fn resolve_divisor_32(D: u32, shift: *mut i16) -> i16 {
    let mut f: i32 = 0;
    *shift = get_msb(D as u32) as i16;
    let e: i32 = D.wrapping_sub((1 as u32) << *shift as i32) as i32;
    if *shift as i32 > DIV_LUT_BITS {
        f = e + (1 << *shift as i32 - 8 >> 1) >> *shift as i32 - 8;
    } else {
        f = e << DIV_LUT_BITS - *shift as i32;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(f <= 1 << 8) {
        crate::platform::ferrisma_assert_fail(
            b"f <= DIV_LUT_NUM\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            199 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"resolve_divisor_32\0"))
                .as_ptr(),
        );
    } else {
    };
    *shift = (*shift as i32 + DIV_LUT_PREC_BITS) as i16;
    return div_lut[f as usize] as i16;
}
unsafe extern "C-unwind" fn is_affine_valid(wm: *const WarpedMotionParams) -> i32 {
    let mat: *const i32 = ((*wm).wmmat).as_ptr();
    return (*mat.offset(2) > 0) as i32;
}
unsafe extern "C-unwind" fn is_affine_shear_allowed(
    alpha: i16,
    beta: i16,
    gamma: i16,
    delta: i16,
) -> i32 {
    if 4 * abs(alpha as i32) + 7 * abs(beta as i32) >= 1 << WARPEDMODEL_PREC_BITS
        || 4 * abs(gamma as i32) + 4 * abs(delta as i32) >= 1 << WARPEDMODEL_PREC_BITS
    {
        return 0;
    } else {
        return 1;
    };
}
#[cfg(debug_assertions)]
unsafe extern "C-unwind" fn check_model_consistency(wm: *mut WarpedMotionParams) {
    let mut current_block_12: u64;
    match (*wm).wmtype as i32 {
        0 => {
            if cfg!(debug_assertions) as i32 != 0 && !((*wm).wmmat[0] == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"wm->wmmat[0] == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    225 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"check_model_consistency\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !((*wm).wmmat[1] == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"wm->wmmat[1] == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    226 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"check_model_consistency\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_12 = 0;
        }
        1 => {
            current_block_12 = 0;
        }
        2 => {
            current_block_12 = 1;
        }
        3 => {
            current_block_12 = 2;
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && !(0 != 0) {
                crate::platform::ferrisma_assert_fail(
                    b"0 && \"Bad wmtype\"\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    237 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"check_model_consistency\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_12 = 2;
        }
    }
    match current_block_12 {
        0 => {
            if cfg!(debug_assertions) as i32 != 0 && !((*wm).wmmat[2] == 1 << 16) {
                crate::platform::ferrisma_assert_fail(
                    b"wm->wmmat[2] == 1 << WARPEDMODEL_PREC_BITS\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    229 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"check_model_consistency\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !((*wm).wmmat[3] == 0) {
                crate::platform::ferrisma_assert_fail(
                    b"wm->wmmat[3] == 0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    230 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"check_model_consistency\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            current_block_12 = 1;
        }
        _ => {}
    }
    match current_block_12 {
        1 => {
            if cfg!(debug_assertions) as i32 != 0 && !((*wm).wmmat[4] == -(*wm).wmmat[3]) {
                crate::platform::ferrisma_assert_fail(
                    b"wm->wmmat[4] == -wm->wmmat[3]\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    233 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"check_model_consistency\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !((*wm).wmmat[5] == (*wm).wmmat[2]) {
                crate::platform::ferrisma_assert_fail(
                    b"wm->wmmat[5] == wm->wmmat[2]\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    234 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"check_model_consistency\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
        _ => {}
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_shear_params")]
pub unsafe extern "C-unwind" fn av1_get_shear_params(wm: *mut WarpedMotionParams) -> i32 {
    #[cfg(debug_assertions)]
    {
        check_model_consistency(wm);
    }
    let mat: *const i32 = ((*wm).wmmat).as_mut_ptr();
    if is_affine_valid(wm) == 0 {
        return 0;
    }
    (*wm).alpha = clamp(
        *mat.offset(2) - (1 << WARPEDMODEL_PREC_BITS),
        i16::MIN as i32,
        i16::MAX as i32,
    ) as i16;
    (*wm).beta = clamp(*mat.offset(3), i16::MIN as i32, i16::MAX as i32) as i16;
    let mut shift: i16 = 0;
    let y: i16 = (resolve_divisor_32(abs(*mat.offset(2)) as u32, &raw mut shift) as i32
        * (if *mat.offset(2) < 0 { -1 } else { 1 })) as i16;
    let mut v: i64 = *mat.offset(4) as i64 * (1 << WARPEDMODEL_PREC_BITS) as i64 * y as i64;
    (*wm).gamma = clamp(
        (if v < 0 as i64 {
            -(-v + ((1 as i64) << shift as i32 >> 1) >> shift as i32)
        } else {
            v + ((1 as i64) << shift as i32 >> 1) >> shift as i32
        }) as i32,
        i16::MIN as i32,
        i16::MAX as i32,
    ) as i16;
    v = *mat.offset(3) as i64 * *mat.offset(4) as i64 * y as i64;
    (*wm).delta = clamp(
        *mat.offset(5)
            - (if v < 0 as i64 {
                -(-v + ((1 as i64) << shift as i32 >> 1) >> shift as i32)
            } else {
                v + ((1 as i64) << shift as i32 >> 1) >> shift as i32
            }) as i32
            - (1 << WARPEDMODEL_PREC_BITS),
        i16::MIN as i32,
        i16::MAX as i32,
    ) as i16;
    (*wm).alpha = ((if ((*wm).alpha as i32) < 0 {
        -(-((*wm).alpha as i32) + (1 << 6 >> 1) >> 6)
    } else {
        (*wm).alpha as i32 + (1 << 6 >> 1) >> 6
    }) * (1 << WARP_PARAM_REDUCE_BITS)) as i16;
    (*wm).beta = ((if ((*wm).beta as i32) < 0 {
        -(-((*wm).beta as i32) + (1 << 6 >> 1) >> 6)
    } else {
        (*wm).beta as i32 + (1 << 6 >> 1) >> 6
    }) * (1 << WARP_PARAM_REDUCE_BITS)) as i16;
    (*wm).gamma = ((if ((*wm).gamma as i32) < 0 {
        -(-((*wm).gamma as i32) + (1 << 6 >> 1) >> 6)
    } else {
        (*wm).gamma as i32 + (1 << 6 >> 1) >> 6
    }) * (1 << WARP_PARAM_REDUCE_BITS)) as i16;
    (*wm).delta = ((if ((*wm).delta as i32) < 0 {
        -(-((*wm).delta as i32) + (1 << 6 >> 1) >> 6)
    } else {
        (*wm).delta as i32 + (1 << 6 >> 1) >> 6
    }) * (1 << WARP_PARAM_REDUCE_BITS)) as i16;
    if is_affine_shear_allowed((*wm).alpha, (*wm).beta, (*wm).gamma, (*wm).delta) == 0 {
        return 0;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_highbd_warp_affine_c"
)]
pub unsafe extern "C-unwind" fn av1_highbd_warp_affine_c(
    mat: *const i32,
    ref_0: *const u16,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u16,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bd: i32,
    conv_params: *mut ConvolveParams,
    alpha: i16,
    beta: i16,
    gamma: i16,
    delta: i16,
) {
    let mut tmp: [i32; 120] = [0; 120];
    let reduce_bits_horiz: i32 = (*conv_params).round_0;
    let reduce_bits_vert: i32 = if (*conv_params).is_compound != 0 {
        (*conv_params).round_1
    } else {
        2 * FILTER_BITS - reduce_bits_horiz
    };
    let max_bits_horiz: i32 = bd + FILTER_BITS + 1 - reduce_bits_horiz;
    let offset_bits_horiz: i32 = bd + FILTER_BITS - 1;
    let offset_bits_vert: i32 = bd + 2 * FILTER_BITS - reduce_bits_horiz;
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    if cfg!(debug_assertions) as i32 != 0
        && !((*conv_params).is_compound == 0 || !((*conv_params).dst).is_null())
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(conv_params->is_compound, conv_params->dst != NULL)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            306 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_highbd_warp_affine_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bd + 7 + 2 - (*conv_params).round_0 <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"bd + FILTER_BITS + 2 - conv_params->round_0 <= 16\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            310 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"av1_highbd_warp_affine_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = p_row;
    while i < p_row + p_height {
        let mut j: i32 = p_col;
        while j < p_col + p_width {
            let src_x: i32 = (j as i32 + 4) << subsampling_x;
            let src_y: i32 = (i as i32 + 4) << subsampling_y;
            let dst_x: i64 = *mat.offset(2) as i64 * src_x as i64
                + *mat.offset(3) as i64 * src_y as i64
                + *mat.offset(0) as i64;
            let dst_y: i64 = *mat.offset(4) as i64 * src_x as i64
                + *mat.offset(5) as i64 * src_y as i64
                + *mat.offset(1) as i64;
            let x4: i64 = dst_x >> subsampling_x;
            let y4: i64 = dst_y >> subsampling_y;
            let ix4: i32 = (x4 >> WARPEDMODEL_PREC_BITS) as i32;
            let mut sx4: i32 = (x4 & ((1 << WARPEDMODEL_PREC_BITS) - 1) as i64) as i32;
            let iy4: i32 = (y4 >> WARPEDMODEL_PREC_BITS) as i32;
            let mut sy4: i32 = (y4 & ((1 << WARPEDMODEL_PREC_BITS) - 1) as i64) as i32;
            sx4 = (sx4 as i32 + (alpha as i32 * -4 + beta as i32 * -4)) as i32;
            sy4 = (sy4 as i32 + (gamma as i32 * -4 + delta as i32 * -4)) as i32;
            sx4 = (sx4 as i32 & !((1 << WARP_PARAM_REDUCE_BITS) - 1)) as i32;
            sy4 = (sy4 as i32 & !((1 << WARP_PARAM_REDUCE_BITS) - 1)) as i32;
            let mut k: i32 = -7;
            while k < 8 {
                let iy: i32 = clamp(iy4 as i32 + k, 0, height - 1) as i32;
                let mut sx: i32 = sx4 as i32 + beta as i32 * (k + 4);
                let mut l: i32 = -4;
                while l < 4 {
                    let ix: i32 = ix4 as i32 + l - 3;
                    let offs: i32 = (sx + (1 << 16 - 6 >> 1) >> 16 - 6) + WARPEDPIXEL_PREC_SHIFTS;
                    if cfg!(debug_assertions) as i32 != 0 && !(offs >= 0 && offs <= (1 << 6) * 3) {
                        crate::platform::ferrisma_assert_fail(
                            b"offs >= 0 && offs <= WARPEDPIXEL_PREC_SHIFTS * 3\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                as *const core::ffi::c_char,
                            347 as u32,
                            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                                *b"av1_highbd_warp_affine_c\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    let coeffs: *const WarpedFilterCoeff =
                        (av1_warped_filter[offs as usize]).as_ptr();
                    let mut sum: i32 = 1 << offset_bits_horiz;
                    let mut m: i32 = 0;
                    while m < 8 {
                        let sample_x: i32 = clamp(ix + m, 0, width - 1) as i32;
                        sum = (sum as i32
                            + *ref_0.offset((iy * stride + sample_x) as isize) as i32
                                * *coeffs.offset(m as isize) as i32)
                            as i32;
                        m += 1;
                    }
                    sum = sum + (1 << reduce_bits_horiz >> 1) >> reduce_bits_horiz;
                    if cfg!(debug_assertions) as i32 != 0
                        && !(0 <= sum && sum < 1 << max_bits_horiz)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"0 <= sum && sum < (1 << max_bits_horiz)\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                as *const core::ffi::c_char,
                            356 as u32,
                            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                                *b"av1_highbd_warp_affine_c\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    tmp[((k + 7) * 8 + (l + 4)) as usize] = sum;
                    sx += alpha as i32;
                    l += 1;
                }
                k += 1;
            }
            let mut k_0: i32 = -4;
            while k_0
                < (if 4 < p_row + p_height - i - 4 {
                    4
                } else {
                    p_row + p_height - i - 4
                })
            {
                let mut sy: i32 = sy4 as i32 + delta as i32 * (k_0 + 4);
                let mut l_0: i32 = -4;
                while l_0
                    < (if 4 < p_col + p_width - j - 4 {
                        4
                    } else {
                        p_col + p_width - j - 4
                    })
                {
                    let offs_0: i32 = (sy + (1 << 16 - 6 >> 1) >> 16 - 6) + WARPEDPIXEL_PREC_SHIFTS;
                    if cfg!(debug_assertions) as i32 != 0
                        && !(offs_0 >= 0 && offs_0 <= (1 << 6) * 3)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"offs >= 0 && offs <= WARPEDPIXEL_PREC_SHIFTS * 3\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                as *const core::ffi::c_char,
                            368 as u32,
                            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                                *b"av1_highbd_warp_affine_c\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    let coeffs_0: *const WarpedFilterCoeff =
                        (av1_warped_filter[offs_0 as usize]).as_ptr();
                    let mut sum_0: i32 = 1 << offset_bits_vert;
                    let mut m_0: i32 = 0;
                    while m_0 < 8 {
                        sum_0 = (sum_0 as i32
                            + (tmp[((k_0 + m_0 + 4) * 8 + (l_0 + 4)) as usize]
                                * *coeffs_0.offset(m_0 as isize) as i32)
                                as i32) as i32;
                        m_0 += 1;
                    }
                    if (*conv_params).is_compound != 0 {
                        let p: *mut CONV_BUF_TYPE = &raw mut *((*conv_params).dst).offset(
                            ((i - p_row + k_0 + 4) * (*conv_params).dst_stride
                                + (j - p_col + l_0 + 4)) as isize,
                        ) as *mut CONV_BUF_TYPE;
                        sum_0 = sum_0 + (1 << reduce_bits_vert >> 1) >> reduce_bits_vert;
                        if (*conv_params).do_average != 0 {
                            let dst16: *mut u16 = &raw mut *pred.offset(
                                ((i - p_row + k_0 + 4) * p_stride + (j - p_col + l_0 + 4)) as isize,
                            ) as *mut u16;
                            let mut tmp32: i32 = *p as i32;
                            if (*conv_params).use_dist_wtd_comp_avg != 0 {
                                tmp32 = tmp32 * (*conv_params).fwd_offset as i32
                                    + sum_0 * (*conv_params).bck_offset as i32;
                                tmp32 = tmp32 >> DIST_PRECISION_BITS;
                            } else {
                                tmp32 += sum_0;
                                tmp32 = tmp32 >> 1;
                            }
                            tmp32 = tmp32
                                - (1 << offset_bits - (*conv_params).round_1)
                                - (1 << offset_bits - (*conv_params).round_1 - 1);
                            *dst16 = clip_pixel_highbd(
                                tmp32 as i32 + (1 << round_bits >> 1) >> round_bits,
                                bd,
                            );
                        } else {
                            *p = sum_0 as CONV_BUF_TYPE;
                        }
                    } else {
                        let p_0: *mut u16 = &raw mut *pred.offset(
                            ((i - p_row + k_0 + 4) * p_stride + (j - p_col + l_0 + 4)) as isize,
                        ) as *mut u16;
                        sum_0 = sum_0 + (1 << reduce_bits_vert >> 1) >> reduce_bits_vert;
                        if cfg!(debug_assertions) as i32 != 0
                            && !(0 <= sum_0 && sum_0 < 1 << bd + 2)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"0 <= sum && sum < (1 << (bd + 2))\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                405 as u32,
                                (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                                    *b"av1_highbd_warp_affine_c\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        *p_0 = clip_pixel_highbd(sum_0 as i32 - (1 << bd - 1) - (1 << bd), bd);
                    }
                    sy += gamma as i32;
                    l_0 += 1;
                }
                k_0 += 1;
            }
            j += 8;
        }
        i += 8;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_highbd_warp_plane")]
pub unsafe extern "C-unwind" fn highbd_warp_plane(
    wm: *mut WarpedMotionParams,
    ref_0: *const u16,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u16,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bd: i32,
    conv_params: *mut ConvolveParams,
) {
    let mat: *const i32 = ((*wm).wmmat).as_mut_ptr();
    let alpha: i16 = (*wm).alpha;
    let beta: i16 = (*wm).beta;
    let gamma: i16 = (*wm).gamma;
    let delta: i16 = (*wm).delta;
    av1_highbd_warp_affine_c(
        mat,
        ref_0,
        width,
        height,
        stride,
        pred,
        p_col,
        p_row,
        p_width,
        p_height,
        p_stride,
        subsampling_x,
        subsampling_y,
        bd,
        conv_params,
        alpha,
        beta,
        gamma,
        delta,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_warp_affine_c")]
pub unsafe extern "C-unwind" fn av1_warp_affine_c(
    mat: *const i32,
    ref_0: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u8,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    conv_params: *mut ConvolveParams,
    alpha: i16,
    beta: i16,
    gamma: i16,
    delta: i16,
) {
    let mut tmp: [i32; 120] = [0; 120];
    let bd: i32 = 8;
    let reduce_bits_horiz: i32 = (*conv_params).round_0;
    let reduce_bits_vert: i32 = if (*conv_params).is_compound != 0 {
        (*conv_params).round_1
    } else {
        2 * FILTER_BITS - reduce_bits_horiz
    };
    let max_bits_horiz: i32 = bd + FILTER_BITS + 1 - reduce_bits_horiz;
    let offset_bits_horiz: i32 = bd + FILTER_BITS - 1;
    let offset_bits_vert: i32 = bd + 2 * FILTER_BITS - reduce_bits_horiz;
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    if cfg!(debug_assertions) as i32 != 0
        && !((*conv_params).is_compound == 0 || !((*conv_params).dst).is_null())
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(conv_params->is_compound, conv_params->dst != NULL)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            537 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_warp_affine_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*conv_params).do_average == 0 || (*conv_params).is_compound != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(conv_params->do_average, conv_params->is_compound)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            538 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_warp_affine_c\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = p_row;
    while i < p_row + p_height {
        let mut j: i32 = p_col;
        while j < p_col + p_width {
            let src_x: i32 = (j as i32 + 4) << subsampling_x;
            let src_y: i32 = (i as i32 + 4) << subsampling_y;
            let dst_x: i64 = *mat.offset(2) as i64 * src_x as i64
                + *mat.offset(3) as i64 * src_y as i64
                + *mat.offset(0) as i64;
            let dst_y: i64 = *mat.offset(4) as i64 * src_x as i64
                + *mat.offset(5) as i64 * src_y as i64
                + *mat.offset(1) as i64;
            let x4: i64 = dst_x >> subsampling_x;
            let y4: i64 = dst_y >> subsampling_y;
            let ix4: i32 = (x4 >> WARPEDMODEL_PREC_BITS) as i32;
            let mut sx4: i32 = (x4 & ((1 << WARPEDMODEL_PREC_BITS) - 1) as i64) as i32;
            let iy4: i32 = (y4 >> WARPEDMODEL_PREC_BITS) as i32;
            let mut sy4: i32 = (y4 & ((1 << WARPEDMODEL_PREC_BITS) - 1) as i64) as i32;
            sx4 = (sx4 as i32 + (alpha as i32 * -4 + beta as i32 * -4)) as i32;
            sy4 = (sy4 as i32 + (gamma as i32 * -4 + delta as i32 * -4)) as i32;
            sx4 = (sx4 as i32 & !((1 << WARP_PARAM_REDUCE_BITS) - 1)) as i32;
            sy4 = (sy4 as i32 & !((1 << WARP_PARAM_REDUCE_BITS) - 1)) as i32;
            let mut k: i32 = -7;
            while k < 8 {
                let iy: i32 = clamp(iy4 as i32 + k, 0, height - 1) as i32;
                let mut sx: i32 = sx4 as i32 + beta as i32 * (k + 4);
                let mut l: i32 = -4;
                while l < 4 {
                    let ix: i32 = ix4 as i32 + l - 3;
                    let offs: i32 = (sx + (1 << 16 - 6 >> 1) >> 16 - 6) + WARPEDPIXEL_PREC_SHIFTS;
                    if cfg!(debug_assertions) as i32 != 0 && !(offs >= 0 && offs <= (1 << 6) * 3) {
                        crate::platform::ferrisma_assert_fail(
                            b"offs >= 0 && offs <= WARPEDPIXEL_PREC_SHIFTS * 3\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                as *const core::ffi::c_char,
                            578 as u32,
                            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                *b"av1_warp_affine_c\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    let coeffs: *const WarpedFilterCoeff =
                        (av1_warped_filter[offs as usize]).as_ptr();
                    let mut sum: i32 = 1 << offset_bits_horiz;
                    let mut m: i32 = 0;
                    while m < 8 {
                        let sample_x: i32 = clamp(ix + m, 0, width - 1) as i32;
                        sum = (sum as i32
                            + *ref_0.offset((iy * stride + sample_x) as isize) as i32
                                * *coeffs.offset(m as isize) as i32)
                            as i32;
                        m += 1;
                    }
                    sum = sum + (1 << reduce_bits_horiz >> 1) >> reduce_bits_horiz;
                    if cfg!(debug_assertions) as i32 != 0
                        && !(0 <= sum && sum < 1 << max_bits_horiz)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"0 <= sum && sum < (1 << max_bits_horiz)\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                as *const core::ffi::c_char,
                            589 as u32,
                            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                *b"av1_warp_affine_c\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    tmp[((k + 7) * 8 + (l + 4)) as usize] = sum;
                    sx += alpha as i32;
                    l += 1;
                }
                k += 1;
            }
            let mut k_0: i32 = -4;
            while k_0
                < (if 4 < p_row + p_height - i - 4 {
                    4
                } else {
                    p_row + p_height - i - 4
                })
            {
                let mut sy: i32 = sy4 as i32 + delta as i32 * (k_0 + 4);
                let mut l_0: i32 = -4;
                while l_0
                    < (if 4 < p_col + p_width - j - 4 {
                        4
                    } else {
                        p_col + p_width - j - 4
                    })
                {
                    let offs_0: i32 = (sy + (1 << 16 - 6 >> 1) >> 16 - 6) + WARPEDPIXEL_PREC_SHIFTS;
                    if cfg!(debug_assertions) as i32 != 0
                        && !(offs_0 >= 0 && offs_0 <= (1 << 6) * 3)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"offs >= 0 && offs <= WARPEDPIXEL_PREC_SHIFTS * 3\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                as *const core::ffi::c_char,
                            602 as u32,
                            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                *b"av1_warp_affine_c\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    let coeffs_0: *const WarpedFilterCoeff =
                        (av1_warped_filter[offs_0 as usize]).as_ptr();
                    let mut sum_0: i32 = 1 << offset_bits_vert;
                    let mut m_0: i32 = 0;
                    while m_0 < 8 {
                        sum_0 = (sum_0 as i32
                            + (tmp[((k_0 + m_0 + 4) * 8 + (l_0 + 4)) as usize]
                                * *coeffs_0.offset(m_0 as isize) as i32)
                                as i32) as i32;
                        m_0 += 1;
                    }
                    if (*conv_params).is_compound != 0 {
                        let p: *mut CONV_BUF_TYPE = &raw mut *((*conv_params).dst).offset(
                            ((i - p_row + k_0 + 4) * (*conv_params).dst_stride
                                + (j - p_col + l_0 + 4)) as isize,
                        ) as *mut CONV_BUF_TYPE;
                        sum_0 = sum_0 + (1 << reduce_bits_vert >> 1) >> reduce_bits_vert;
                        if (*conv_params).do_average != 0 {
                            let dst8: *mut u8 = &raw mut *pred.offset(
                                ((i - p_row + k_0 + 4) * p_stride + (j - p_col + l_0 + 4)) as isize,
                            ) as *mut u8;
                            let mut tmp32: i32 = *p as i32;
                            if (*conv_params).use_dist_wtd_comp_avg != 0 {
                                tmp32 = tmp32 * (*conv_params).fwd_offset as i32
                                    + sum_0 * (*conv_params).bck_offset as i32;
                                tmp32 = tmp32 >> DIST_PRECISION_BITS;
                            } else {
                                tmp32 += sum_0;
                                tmp32 = tmp32 >> 1;
                            }
                            tmp32 = tmp32
                                - (1 << offset_bits - (*conv_params).round_1)
                                - (1 << offset_bits - (*conv_params).round_1 - 1);
                            *dst8 = clip_pixel(tmp32 as i32 + (1 << round_bits >> 1) >> round_bits);
                        } else {
                            *p = sum_0 as CONV_BUF_TYPE;
                        }
                    } else {
                        let p_0: *mut u8 = &raw mut *pred.offset(
                            ((i - p_row + k_0 + 4) * p_stride + (j - p_col + l_0 + 4)) as isize,
                        ) as *mut u8;
                        sum_0 = sum_0 + (1 << reduce_bits_vert >> 1) >> reduce_bits_vert;
                        if cfg!(debug_assertions) as i32 != 0
                            && !(0 <= sum_0 && sum_0 < 1 << bd + 2)
                        {
                            crate::platform::ferrisma_assert_fail(
                                b"0 <= sum && sum < (1 << (bd + 2))\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/common/warped_motion.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                638 as u32,
                                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                    *b"av1_warp_affine_c\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        *p_0 = clip_pixel(sum_0 as i32 - (1 << bd - 1) - (1 << bd));
                    }
                    sy += gamma as i32;
                    l_0 += 1;
                }
                k_0 += 1;
            }
            j += 8;
        }
        i += 8;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_warp_plane")]
pub unsafe extern "C-unwind" fn warp_plane(
    wm: *mut WarpedMotionParams,
    ref_0: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u8,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    conv_params: *mut ConvolveParams,
) {
    let mat: *const i32 = ((*wm).wmmat).as_mut_ptr();
    let alpha: i16 = (*wm).alpha;
    let beta: i16 = (*wm).beta;
    let gamma: i16 = (*wm).gamma;
    let delta: i16 = (*wm).delta;
    av1_warp_affine_c(
        mat,
        ref_0,
        width,
        height,
        stride,
        pred,
        p_col,
        p_row,
        p_width,
        p_height,
        p_stride,
        subsampling_x,
        subsampling_y,
        conv_params,
        alpha,
        beta,
        gamma,
        delta,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_warp_plane")]
pub unsafe extern "C-unwind" fn av1_warp_plane(
    wm: *mut WarpedMotionParams,
    use_hbd: i32,
    bd: i32,
    ref_0: *const u8,
    width: i32,
    height: i32,
    stride: i32,
    pred: *mut u8,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    p_stride: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    conv_params: *mut ConvolveParams,
) {
    if use_hbd != 0 {
        highbd_warp_plane(
            wm,
            ((ref_0 as usize) << 1) as *mut u16,
            width,
            height,
            stride,
            ((pred as usize) << 1) as *mut u16,
            p_col,
            p_row,
            p_width,
            p_height,
            p_stride,
            subsampling_x,
            subsampling_y,
            bd,
            conv_params,
        );
    } else {
        warp_plane(
            wm,
            ref_0,
            width,
            height,
            stride,
            pred,
            p_col,
            p_row,
            p_width,
            p_height,
            p_stride,
            subsampling_x,
            subsampling_y,
            conv_params,
        );
    };
}
pub const LS_MV_MAX: i32 = 256;
pub const LS_STEP: i32 = 8;
pub const LS_MAT_DOWN_BITS: i32 = 2;
extern "C-unwind" fn get_mult_shift_ndiag(Px: i64, iDet: i16, shift: i32) -> i32 {
    let v: i64 = Px * iDet as i64;
    return clamp64(
        if v < 0 as i64 {
            -(-v + ((1 as i64) << shift >> 1) >> shift)
        } else {
            v + ((1 as i64) << shift >> 1) >> shift
        },
        (-WARPEDMODEL_NONDIAGAFFINE_CLAMP + 1) as i64,
        (WARPEDMODEL_NONDIAGAFFINE_CLAMP - 1) as i64,
    ) as i32;
}
extern "C-unwind" fn get_mult_shift_diag(Px: i64, iDet: i16, shift: i32) -> i32 {
    let v: i64 = Px * iDet as i64;
    return clamp64(
        if v < 0 as i64 {
            -(-v + ((1 as i64) << shift >> 1) >> shift)
        } else {
            v + ((1 as i64) << shift >> 1) >> shift
        },
        ((1 << WARPEDMODEL_PREC_BITS) - WARPEDMODEL_NONDIAGAFFINE_CLAMP + 1) as i64,
        ((1 << WARPEDMODEL_PREC_BITS) + WARPEDMODEL_NONDIAGAFFINE_CLAMP - 1) as i64,
    ) as i32;
}
unsafe extern "C-unwind" fn find_affine_int(
    np: i32,
    pts1: *const i32,
    pts2: *const i32,
    bsize: BLOCK_SIZE,
    mvy: i32,
    mvx: i32,
    wm: *mut WarpedMotionParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let mut A: [[i32; 2]; 2] = [[0, 0], [0, 0]];
    let mut Bx: [i32; 2] = [0, 0];
    let mut By: [i32; 2] = [0, 0];
    let bw: i32 = block_size_wide[bsize as usize] as i32;
    let bh: i32 = block_size_high[bsize as usize] as i32;
    let rsuy: i32 = bh / 2 - 1;
    let rsux: i32 = bw / 2 - 1;
    let suy: i32 = rsuy * 8;
    let sux: i32 = rsux * 8;
    let duy: i32 = suy + mvy;
    let dux: i32 = sux + mvx;
    let mut i: i32 = 0;
    while i < np {
        let dx: i32 = *pts2.offset((i * 2) as isize) - dux;
        let dy: i32 = *pts2.offset((i * 2 + 1) as isize) - duy;
        let sx: i32 = *pts1.offset((i * 2) as isize) - sux;
        let sy: i32 = *pts1.offset((i * 2 + 1) as isize) - suy;
        if abs(sx - dx) < LS_MV_MAX && abs(sy - dy) < LS_MV_MAX {
            A[0][0] = (A[0][0] as i32
                + (sx * sx * 4 + sx * 4 * LS_STEP + LS_STEP * LS_STEP * 2 >> 2 + LS_MAT_DOWN_BITS))
                as i32;
            A[0][1] = (A[0][1] as i32
                + (sx * sy * 4 + (sx + sy) * 2 * LS_STEP + LS_STEP * LS_STEP
                    >> 2 + LS_MAT_DOWN_BITS)) as i32;
            A[1][1] = (A[1][1] as i32
                + (sy * sy * 4 + sy * 4 * LS_STEP + LS_STEP * LS_STEP * 2 >> 2 + LS_MAT_DOWN_BITS))
                as i32;
            Bx[0] = (Bx[0] as i32
                + (sx * dx * 4 + (sx + dx) * 2 * LS_STEP + LS_STEP * LS_STEP * 2
                    >> 2 + LS_MAT_DOWN_BITS)) as i32;
            Bx[1] = (Bx[1] as i32
                + (sy * dx * 4 + (sy + dx) * 2 * LS_STEP + LS_STEP * LS_STEP
                    >> 2 + LS_MAT_DOWN_BITS)) as i32;
            By[0] = (By[0] as i32
                + (sx * dy * 4 + (sx + dy) * 2 * LS_STEP + LS_STEP * LS_STEP
                    >> 2 + LS_MAT_DOWN_BITS)) as i32;
            By[1] = (By[1] as i32
                + (sy * dy * 4 + (sy + dy) * 2 * LS_STEP + LS_STEP * LS_STEP * 2
                    >> 2 + LS_MAT_DOWN_BITS)) as i32;
        }
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0
        && !(A[0][0] >= -(1 << (7 + 4) * 2 + 3 - 2 - 1)
            && A[0][0] <= (1 << (7 + 4) * 2 + 3 - 2 - 1) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"A[0][0] >= LS_MAT_MIN && A[0][0] <= LS_MAT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            855 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_affine_int\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(A[0][1] >= -(1 << (7 + 4) * 2 + 3 - 2 - 1)
            && A[0][1] <= (1 << (7 + 4) * 2 + 3 - 2 - 1) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"A[0][1] >= LS_MAT_MIN && A[0][1] <= LS_MAT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            856 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_affine_int\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(A[1][1] >= -(1 << (7 + 4) * 2 + 3 - 2 - 1)
            && A[1][1] <= (1 << (7 + 4) * 2 + 3 - 2 - 1) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"A[1][1] >= LS_MAT_MIN && A[1][1] <= LS_MAT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            857 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_affine_int\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(Bx[0] >= -(1 << (7 + 4) * 2 + 3 - 2 - 1)
            && Bx[0] <= (1 << (7 + 4) * 2 + 3 - 2 - 1) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"Bx[0] >= LS_MAT_MIN && Bx[0] <= LS_MAT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            858 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_affine_int\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(Bx[1] >= -(1 << (7 + 4) * 2 + 3 - 2 - 1)
            && Bx[1] <= (1 << (7 + 4) * 2 + 3 - 2 - 1) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"Bx[1] >= LS_MAT_MIN && Bx[1] <= LS_MAT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            859 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_affine_int\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(By[0] >= -(1 << (7 + 4) * 2 + 3 - 2 - 1)
            && By[0] <= (1 << (7 + 4) * 2 + 3 - 2 - 1) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"By[0] >= LS_MAT_MIN && By[0] <= LS_MAT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            860 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_affine_int\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(By[1] >= -(1 << (7 + 4) * 2 + 3 - 2 - 1)
            && By[1] <= (1 << (7 + 4) * 2 + 3 - 2 - 1) - 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"By[1] >= LS_MAT_MIN && By[1] <= LS_MAT_MAX\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            861 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"find_affine_int\0"))
                .as_ptr(),
        );
    } else {
    };
    let Det: i64 = A[0][0] as i64 * A[1][1] as i64 - A[0][1] as i64 * A[0][1] as i64;
    if Det == 0 as i64 {
        return 1;
    }
    let mut shift: i16 = 0;
    let mut iDet: i16 = (resolve_divisor_64(llabs(Det as i64) as u64, &raw mut shift) as i32
        * (if Det < 0 as i64 { -1 } else { 1 })) as i16;
    shift = (shift as i32 - WARPEDMODEL_PREC_BITS) as i16;
    if (shift as i32) < 0 {
        iDet = ((iDet as i32) << -(shift as i32)) as i16;
        shift = 0 as i16;
    }
    let mut Px: [i64; 2] = [0; 2];
    let mut Py: [i64; 2] = [0; 2];
    Px[0] = A[1][1] as i64 * Bx[0] as i64 - A[0][1] as i64 * Bx[1] as i64;
    Px[1] = -(A[0][1] as i64) * Bx[0] as i64 + A[0][0] as i64 * Bx[1] as i64;
    Py[0] = A[1][1] as i64 * By[0] as i64 - A[0][1] as i64 * By[1] as i64;
    Py[1] = -(A[0][1] as i64) * By[0] as i64 + A[0][0] as i64 * By[1] as i64;
    (*wm).wmmat[2] = get_mult_shift_diag(Px[0], iDet, shift as i32);
    (*wm).wmmat[3] = get_mult_shift_ndiag(Px[1], iDet, shift as i32);
    (*wm).wmmat[4] = get_mult_shift_ndiag(Py[0], iDet, shift as i32);
    (*wm).wmmat[5] = get_mult_shift_diag(Py[1], iDet, shift as i32);
    let isuy: i32 = mi_row * MI_SIZE + rsuy;
    let isux: i32 = mi_col * MI_SIZE + rsux;
    let vx: i32 = mvx as i32 * (1 << WARPEDMODEL_PREC_BITS - 3)
        - (isux as i32 * ((*wm).wmmat[2] - (1 << WARPEDMODEL_PREC_BITS))
            + isuy as i32 * (*wm).wmmat[3]);
    let vy: i32 = mvy as i32 * (1 << WARPEDMODEL_PREC_BITS - 3)
        - (isux as i32 * (*wm).wmmat[4]
            + isuy as i32 * ((*wm).wmmat[5] - (1 << WARPEDMODEL_PREC_BITS)));
    (*wm).wmmat[0] = clamp(
        vx as i32,
        -WARPEDMODEL_TRANS_CLAMP,
        WARPEDMODEL_TRANS_CLAMP - 1,
    ) as i32;
    (*wm).wmmat[1] = clamp(
        vy as i32,
        -WARPEDMODEL_TRANS_CLAMP,
        WARPEDMODEL_TRANS_CLAMP - 1,
    ) as i32;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_find_projection")]
pub unsafe extern "C-unwind" fn av1_find_projection(
    np: i32,
    pts1: *const i32,
    pts2: *const i32,
    bsize: BLOCK_SIZE,
    mvy: i32,
    mvx: i32,
    wm_params: *mut WarpedMotionParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((*wm_params).wmtype as i32 == AFFINE as i32) {
        crate::platform::ferrisma_assert_fail(
            b"wm_params->wmtype == AFFINE\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/warped_motion.c\0" as *const u8 as *const core::ffi::c_char,
            909 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_find_projection\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if find_affine_int(np, pts1, pts2, bsize, mvy, mvx, wm_params, mi_row, mi_col) != 0 {
        return 1;
    }
    if av1_get_shear_params(wm_params) == 0 {
        return 1;
    }
    return 0;
}
