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

// Ported from upstream/aom/av1/common/scale.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_scaled_x(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).x_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).x_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_scaled_y(val: i32, sf: *const scale_factors) -> i32 {
    let off: i32 = ((*sf).y_scale_fp - (1 << REF_SCALE_SHIFT)) * (1 << SUBPEL_BITS - 1);
    let tval: i64 = val as i64 * (*sf).y_scale_fp as i64 + off as i64;
    return (if tval < 0 as i64 {
        -(-tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4))
    } else {
        tval + ((1 as i64) << 14 - (10 - 4) >> 1) >> 14 - (10 - 4)
    }) as i32;
}
#[inline]
pub(crate) extern "C-unwind" fn valid_ref_frame_size(
    ref_width: i32,
    ref_height: i32,
    this_width: i32,
    this_height: i32,
) -> i32 {
    return (2 * this_width >= ref_width
        && 2 * this_height >= ref_height
        && this_width <= 16 * ref_width
        && this_height <= 16 * ref_height) as i32;
}
extern "C-unwind" fn get_fixed_point_scale_factor(other_size: i32, this_size: i32) -> i32 {
    return ((other_size << REF_SCALE_SHIFT) + this_size / 2) / this_size;
}
extern "C-unwind" fn fixed_point_scale_to_coarse_point_scale(scale_fp: i32) -> i32 {
    return scale_fp + (1 << 14 - 10 >> 1) >> 14 - 10;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_scale_mv")]
pub unsafe extern "C-unwind" fn av1_scale_mv(
    mvq4: *const MV,
    x: i32,
    y: i32,
    sf: *const scale_factors,
) -> MV32 {
    let x_off_q4: i32 = av1_scaled_x(x << SUBPEL_BITS, sf) as i32;
    let y_off_q4: i32 = av1_scaled_y(y << SUBPEL_BITS, sf) as i32;
    let res: MV32 = {
        let init = mv32 {
            row: av1_scaled_y((y << SUBPEL_BITS) + (*mvq4).row as i32, sf) as i32 - y_off_q4 as i32,
            col: av1_scaled_x((x << SUBPEL_BITS) + (*mvq4).col as i32, sf) as i32 - x_off_q4 as i32,
        };
        init
    };
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_setup_scale_factors_for_frame"
)]
pub unsafe extern "C-unwind" fn av1_setup_scale_factors_for_frame(
    sf: *mut scale_factors,
    other_w: i32,
    other_h: i32,
    this_w: i32,
    this_h: i32,
) {
    if valid_ref_frame_size(other_w, other_h, this_w, this_h) == 0 {
        (*sf).x_scale_fp = REF_INVALID_SCALE;
        (*sf).y_scale_fp = REF_INVALID_SCALE;
        return;
    }
    (*sf).x_scale_fp = get_fixed_point_scale_factor(other_w, this_w);
    (*sf).y_scale_fp = get_fixed_point_scale_factor(other_h, this_h);
    (*sf).x_step_q4 = fixed_point_scale_to_coarse_point_scale((*sf).x_scale_fp);
    (*sf).y_step_q4 = fixed_point_scale_to_coarse_point_scale((*sf).y_scale_fp);
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_scaled(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            71 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_is_scaled\0"))
                .as_ptr(),
        );
    } else {
    };
    return (av1_is_valid_scale(sf) != 0
        && ((*sf).x_scale_fp != REF_NO_SCALE || (*sf).y_scale_fp != REF_NO_SCALE))
        as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_valid_scale(sf: *const scale_factors) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && sf.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"sf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/scale.h\0" as *const u8 as *const core::ffi::c_char,
            65 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_is_valid_scale\0"))
                .as_ptr(),
        );
    } else {
    };
    return ((*sf).x_scale_fp != REF_INVALID_SCALE && (*sf).y_scale_fp != REF_INVALID_SCALE) as i32;
}

#[inline]
pub(crate) extern "C-unwind" fn av1_unscaled_value(val: i32, sf: *const scale_factors) -> i32 {
    return val * (1 << SCALE_EXTRA_BITS);
}
