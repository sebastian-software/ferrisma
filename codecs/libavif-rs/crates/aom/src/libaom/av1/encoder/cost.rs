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

// Ported from upstream/aom/av1/encoder/cost.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::encoder::types::*;
use crate::types::*;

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
#[inline]
unsafe extern "C-unwind" fn get_prob(num: u32, den: u32) -> u8 {
    if cfg!(debug_assertions) as i32 != 0 && !(den != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"den != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/prob.h\0" as *const u8 as *const core::ffi::c_char,
            101 as u32,
            (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"get_prob\0")).as_ptr(),
        );
    } else {
    };
    let p: i32 = (num as u64)
        .wrapping_mul(256 as u64)
        .wrapping_add((den >> 1) as u64)
        .wrapping_div(den as u64) as i32;
    let clipped_prob: i32 = p | 255 - p >> 23 | (p == 0) as i32;
    return clipped_prob as u8;
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_cost_symbol(mut p15: aom_cdf_prob) -> i32 {
    p15 = clamp(p15 as i32, 1, CDF_PROB_TOP - 1) as aom_cdf_prob;
    if cfg!(debug_assertions) as i32 != 0 && !(0 < p15 as i32 && (p15 as i32) < 1 << 15) {
        crate::platform::ferrisma_assert_fail(
            b"0 < p15 && p15 < CDF_PROB_TOP\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cost.h\0" as *const u8 as *const core::ffi::c_char,
            37 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_cost_symbol\0"))
                .as_ptr(),
        );
    } else {
    };
    let shift: i32 = CDF_PROB_BITS - 1 - get_msb(p15 as u32) as i32;
    let prob: i32 = get_prob(((p15 as i32) << shift) as u32, CDF_PROB_TOP as u32) as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(prob >= 128) {
        crate::platform::ferrisma_assert_fail(
            b"prob >= 128\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/cost.h\0" as *const u8 as *const core::ffi::c_char,
            40 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_cost_symbol\0"))
                .as_ptr(),
        );
    } else {
    };
    return av1_prob_cost[(prob - 128) as usize] as i32 + shift * (1 << AV1_PROB_COST_SHIFT);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_prob_cost")]
pub static av1_prob_cost: [u16; 128] = [
    512, 506, 501, 495, 489, 484, 478, 473, 467, 462, 456, 451, 446, 441, 435, 430, 425, 420, 415,
    410, 405, 400, 395, 390, 385, 380, 375, 371, 366, 361, 356, 352, 347, 343, 338, 333, 329, 324,
    320, 316, 311, 307, 302, 298, 294, 289, 285, 281, 277, 273, 268, 264, 260, 256, 252, 248, 244,
    240, 236, 232, 228, 224, 220, 216, 212, 209, 205, 201, 197, 194, 190, 186, 182, 179, 175, 171,
    168, 164, 161, 157, 153, 150, 146, 143, 139, 136, 132, 129, 125, 122, 119, 115, 112, 109, 105,
    102, 99, 95, 92, 89, 86, 82, 79, 76, 73, 70, 66, 63, 60, 57, 54, 51, 48, 45, 42, 38, 35, 32,
    29, 26, 23, 20, 18, 15, 12, 9, 6, 3,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cost_tokens_from_cdf"
)]
pub unsafe extern "C-unwind" fn av1_cost_tokens_from_cdf(
    costs: *mut i32,
    cdf: *const aom_cdf_prob,
    inv_map: *const i32,
) {
    let mut i: i32 = 0;
    let mut prev_cdf: aom_cdf_prob = 0 as aom_cdf_prob;
    i = 0;
    loop {
        let mut p15: aom_cdf_prob =
            (CDF_PROB_TOP - *cdf.offset(i as isize) as i32 - prev_cdf as i32) as aom_cdf_prob;
        p15 = (if (p15 as i32) < EC_MIN_PROB {
            EC_MIN_PROB
        } else {
            p15 as i32
        }) as aom_cdf_prob;
        prev_cdf = (CDF_PROB_TOP - *cdf.offset(i as isize) as i32) as aom_cdf_prob;
        if !inv_map.is_null() {
            *costs.offset(*inv_map.offset(i as isize) as isize) = av1_cost_symbol(p15);
        } else {
            *costs.offset(i as isize) = av1_cost_symbol(p15);
        }
        if *cdf.offset(i as isize) as i32 == CDF_PROB_TOP - (1 << 15) {
            break;
        }
        i += 1;
    }
}
