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

// Ported from upstream/aom/av1/encoder/global_motion.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::sad::{aom_highbd_sad32x32_c, aom_sad32x32_c};
use crate::av1::common::warped_motion::{av1_get_shear_params, highbd_warp_plane, warp_plane};
use crate::platform::libm::{floor, lrint};
use crate::types::*;
use libc::{abs, memset};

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
unsafe extern "C-unwind" fn get_wmtype(gm: *const WarpedMotionParams) -> TransformationType {
    if (*gm).wmmat[5] == 1 << WARPEDMODEL_PREC_BITS
        && (*gm).wmmat[4] == 0
        && (*gm).wmmat[2] == 1 << WARPEDMODEL_PREC_BITS
        && (*gm).wmmat[3] == 0
    {
        return (if (*gm).wmmat[1] == 0 && (*gm).wmmat[0] == 0 {
            IDENTITY as i32
        } else {
            TRANSLATION as i32
        }) as TransformationType;
    }
    if (*gm).wmmat[2] == (*gm).wmmat[5] && (*gm).wmmat[3] == -(*gm).wmmat[4] {
        return ROTZOOM as i32 as TransformationType;
    } else {
        return AFFINE as i32 as TransformationType;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_conv_params_no_round(
    cmp_index: i32,
    plane: i32,
    dst: *mut CONV_BUF_TYPE,
    dst_stride: i32,
    is_compound: i32,
    bd: i32,
) -> ConvolveParams {
    let mut conv_params: ConvolveParams = ConvolveParams {
        do_average: 0,
        dst: 0 as *mut CONV_BUF_TYPE,
        dst_stride: 0,
        round_0: 0,
        round_1: 0,
        plane: 0,
        is_compound: 0,
        use_dist_wtd_comp_avg: 0,
        fwd_offset: 0,
        bck_offset: 0,
    };
    if cfg!(debug_assertions) as i32 != 0 && !(cmp_index == 0 || is_compound != 0) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cmp_index, is_compound)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8 as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"get_conv_params_no_round\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    conv_params.is_compound = is_compound;
    conv_params.use_dist_wtd_comp_avg = 0;
    conv_params.round_0 = ROUND0_BITS;
    conv_params.round_1 = if is_compound != 0 {
        COMPOUND_ROUND1_BITS
    } else {
        2 * FILTER_BITS - conv_params.round_0
    };
    let intbufrange: i32 = bd + FILTER_BITS - conv_params.round_0 + 2;
    if cfg!(debug_assertions) as i32 != 0 && !(!(bd < 12) || intbufrange <= 16) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(bd < 12, intbufrange <= 16)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/convolve.h\0" as *const u8 as *const core::ffi::c_char,
            82 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"get_conv_params_no_round\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if intbufrange > 16 {
        conv_params.round_0 += intbufrange - 16;
        if is_compound == 0 {
            conv_params.round_1 -= intbufrange - 16;
        }
    }
    conv_params.dst = dst;
    conv_params.dst_stride = dst_stride;
    conv_params.plane = plane;
    conv_params.do_average = cmp_index;
    return conv_params;
}
#[inline]
unsafe extern "C-unwind" fn get_conv_params(
    do_average: i32,
    plane: i32,
    bd: i32,
) -> ConvolveParams {
    return get_conv_params_no_round(do_average, plane, 0 as *mut CONV_BUF_TYPE, 0, 0, bd);
}
static erroradv_prod_tr: f64 = 20000 as f64;
static erroradv_early_tr: f64 = 0.70f64;
pub const ERRORADV_BORDER: i32 = 0;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_is_enough_erroradvantage"
)]
pub extern "C-unwind" fn av1_is_enough_erroradvantage(
    best_erroradvantage: f64,
    params_cost: i32,
    gm_erroradv_tr: f64,
) -> i32 {
    return (best_erroradvantage < gm_erroradv_tr
        && (best_erroradvantage * params_cost as f64) < erroradv_prod_tr) as i32;
}
unsafe extern "C-unwind" fn convert_to_params(params: *const f64, model: *mut i32) {
    let mut i: i32 = 0;
    *model.offset(0) = floor(*params.offset(0) * (1 << GM_TRANS_PREC_BITS) as f64 + 0.5f64) as i32;
    *model.offset(1) = floor(*params.offset(1) * (1 << GM_TRANS_PREC_BITS) as f64 + 0.5f64) as i32;
    *model.offset(0) =
        clamp(*model.offset(0), -GM_TRANS_MAX, GM_TRANS_MAX) as i32 * GM_TRANS_DECODE_FACTOR as i32;
    *model.offset(1) =
        clamp(*model.offset(1), -GM_TRANS_MAX, GM_TRANS_MAX) as i32 * GM_TRANS_DECODE_FACTOR as i32;
    i = 2;
    while i < 6 {
        let diag_value: i32 = if i == 2 || i == 5 {
            1 << GM_ALPHA_PREC_BITS
        } else {
            0
        };
        *model.offset(i as isize) =
            floor(*params.offset(i as isize) * (1 << GM_ALPHA_PREC_BITS) as f64 + 0.5f64) as i32;
        *model.offset(i as isize) = clamp(
            *model.offset(i as isize) - diag_value,
            -GM_ALPHA_MAX,
            GM_ALPHA_MAX,
        ) as i32;
        *model.offset(i as isize) =
            (*model.offset(i as isize) + diag_value as i32) * GM_ALPHA_DECODE_FACTOR as i32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_convert_model_to_params"
)]
pub unsafe extern "C-unwind" fn av1_convert_model_to_params(
    params: *const f64,
    model: *mut WarpedMotionParams,
) {
    convert_to_params(params, ((*model).wmmat).as_mut_ptr());
    (*model).wmtype = get_wmtype(model);
    (*model).invalid = 0 as i8;
}
extern "C-unwind" fn add_param_offset(param_index: i32, mut param_value: i32, offset: i32) -> i32 {
    let scale_vals: [i32; 2] = [GM_TRANS_PREC_DIFF, GM_ALPHA_PREC_DIFF];
    let clamp_vals: [i32; 2] = [GM_TRANS_MAX, GM_ALPHA_MAX];
    let param_type: i32 = if param_index < 2 { 0 } else { 1 };
    let is_one_centered: i32 = (param_index == 2 || param_index == 5) as i32;
    param_value = param_value - ((is_one_centered as i32) << WARPEDMODEL_PREC_BITS)
        >> scale_vals[param_type as usize];
    param_value += offset;
    param_value = clamp(
        param_value as i32,
        -clamp_vals[param_type as usize],
        clamp_vals[param_type as usize],
    ) as i32;
    param_value = (param_value as i32 * (1 << scale_vals[param_type as usize])) as i32;
    return param_value + ((is_one_centered as i32) << WARPEDMODEL_PREC_BITS);
}
unsafe extern "C-unwind" fn force_wmtype(wm: *mut WarpedMotionParams, wmtype: TransformationType) {
    let mut current_block_12: u64;
    match wmtype as i32 {
        0 => {
            (*wm).wmmat[0] = 0;
            (*wm).wmmat[1] = 0;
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
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/global_motion.c\0" as *const u8
                        as *const core::ffi::c_char,
                    108 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"force_wmtype\0",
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
            (*wm).wmmat[2] = (1 << WARPEDMODEL_PREC_BITS) as i32;
            (*wm).wmmat[3] = 0;
            current_block_12 = 1;
        }
        _ => {}
    }
    match current_block_12 {
        1 => {
            (*wm).wmmat[4] = -(*wm).wmmat[3];
            (*wm).wmmat[5] = (*wm).wmmat[2];
        }
        _ => {}
    }
    (*wm).wmtype = wmtype;
}
#[inline]
unsafe extern "C-unwind" fn generic_sad_highbd(
    ref_0: *const u16,
    ref_stride: i32,
    dst: *const u16,
    dst_stride: i32,
    p_width: i32,
    p_height: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(p_width <= 1 << 5 && p_height <= 1 << 5) {
        crate::platform::ferrisma_assert_fail(
            b"p_width <= WARP_ERROR_BLOCK && p_height <= WARP_ERROR_BLOCK\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/global_motion.c\0" as *const u8 as *const core::ffi::c_char,
            120 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"generic_sad_highbd\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut sad: i32 = 0;
    let mut i: i32 = 0;
    while i < p_height {
        let mut j: i32 = 0;
        while j < p_width {
            sad += abs(*dst.offset((j + i * dst_stride) as isize) as i32
                - *ref_0.offset((j + i * ref_stride) as isize) as i32);
            j += 1;
        }
        i += 1;
    }
    return sad;
}
unsafe extern "C-unwind" fn highbd_segmented_frame_error(
    ref_0: *const u16,
    ref_stride: i32,
    dst: *const u16,
    dst_stride: i32,
    p_width: i32,
    p_height: i32,
    bd: i32,
    segment_map: *mut u8,
    segment_map_stride: i32,
) -> i64 {
    let mut patch_w: i32 = 0;
    let mut patch_h: i32 = 0;
    let error_bsize_w: i32 = if p_width < 1 << 5 { p_width } else { 1 << 5 };
    let error_bsize_h: i32 = if p_height < 1 << 5 { p_height } else { 1 << 5 };
    let mut sum_error: i64 = 0 as i64;
    let mut i: i32 = 0;
    while i < p_height {
        let mut j: i32 = 0;
        while j < p_width {
            let seg_x: i32 = j >> WARP_ERROR_BLOCK_LOG;
            let seg_y: i32 = i >> WARP_ERROR_BLOCK_LOG;
            if !(*segment_map.offset((seg_y * segment_map_stride + seg_x) as isize) == 0) {
                patch_w = if error_bsize_w < p_width - j {
                    error_bsize_w
                } else {
                    p_width - j
                };
                patch_h = if error_bsize_h < p_height - i {
                    error_bsize_h
                } else {
                    p_height - i
                };
                if patch_w == WARP_ERROR_BLOCK && patch_h == WARP_ERROR_BLOCK {
                    sum_error += aom_highbd_sad32x32_c(
                        (ref_0.offset(j as isize).offset((i * ref_stride) as isize) as usize >> 1)
                            as *mut u8,
                        ref_stride,
                        (dst.offset(j as isize).offset((i * dst_stride) as isize) as usize >> 1)
                            as *mut u8,
                        dst_stride,
                    ) as i64;
                } else {
                    sum_error += generic_sad_highbd(
                        ref_0.offset(j as isize).offset((i * ref_stride) as isize),
                        ref_stride,
                        dst.offset(j as isize).offset((i * dst_stride) as isize),
                        dst_stride,
                        patch_w,
                        patch_h,
                    ) as i64;
                }
            }
            j += WARP_ERROR_BLOCK;
        }
        i += WARP_ERROR_BLOCK;
    }
    return sum_error;
}
unsafe extern "C-unwind" fn highbd_warp_error(
    wm: *mut WarpedMotionParams,
    ref_0: *const u16,
    ref_width: i32,
    ref_height: i32,
    ref_stride: i32,
    dst: *const u16,
    dst_stride: i32,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    bd: i32,
    best_error: i64,
    segment_map: *mut u8,
    segment_map_stride: i32,
) -> i64 {
    let mut gm_sumerr: i64 = 0 as i64;
    let error_bsize_w: i32 = if p_width < 1 << 5 { p_width } else { 1 << 5 };
    let error_bsize_h: i32 = if p_height < 1 << 5 { p_height } else { 1 << 5 };
    let mut tmp: crate::platform::Aligned32<[u16; 1024]> = crate::platform::Aligned32([0; 1024]);
    let mut conv_params: ConvolveParams = get_conv_params(0, 0, bd);
    conv_params.use_dist_wtd_comp_avg = 0;
    let mut i: i32 = p_row;
    while i < p_row + p_height {
        let mut j: i32 = p_col;
        while j < p_col + p_width {
            let seg_x: i32 = j >> WARP_ERROR_BLOCK_LOG;
            let seg_y: i32 = i >> WARP_ERROR_BLOCK_LOG;
            if !(*segment_map.offset((seg_y * segment_map_stride + seg_x) as isize) == 0) {
                let warp_w: i32 = if error_bsize_w < p_col + ref_width - j {
                    error_bsize_w
                } else {
                    p_col + ref_width - j
                };
                let warp_h: i32 = if error_bsize_h < p_row + ref_height - i {
                    error_bsize_h
                } else {
                    p_row + ref_height - i
                };
                highbd_warp_plane(
                    wm,
                    ref_0,
                    ref_width,
                    ref_height,
                    ref_stride,
                    tmp.0.as_mut_ptr(),
                    j,
                    i,
                    warp_w,
                    warp_h,
                    WARP_ERROR_BLOCK,
                    subsampling_x,
                    subsampling_y,
                    bd,
                    &raw mut conv_params,
                );
                if warp_w == WARP_ERROR_BLOCK && warp_h == WARP_ERROR_BLOCK {
                    gm_sumerr += aom_highbd_sad32x32_c(
                        (tmp.0.as_mut_ptr() as usize >> 1) as *mut u8,
                        WARP_ERROR_BLOCK,
                        (dst.offset(j as isize).offset((i * dst_stride) as isize) as usize >> 1)
                            as *mut u8,
                        dst_stride,
                    ) as i64;
                } else {
                    gm_sumerr += generic_sad_highbd(
                        tmp.0.as_mut_ptr(),
                        WARP_ERROR_BLOCK,
                        dst.offset(j as isize).offset((i * dst_stride) as isize),
                        dst_stride,
                        warp_w,
                        warp_h,
                    ) as i64;
                }
                if gm_sumerr > best_error {
                    return i64::MAX as i64;
                }
            }
            j += WARP_ERROR_BLOCK;
        }
        i += WARP_ERROR_BLOCK;
    }
    return gm_sumerr;
}
#[inline]
unsafe extern "C-unwind" fn generic_sad(
    ref_0: *const u8,
    ref_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    p_width: i32,
    p_height: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(p_width <= 1 << 5 && p_height <= 1 << 5) {
        crate::platform::ferrisma_assert_fail(
            b"p_width <= WARP_ERROR_BLOCK && p_height <= WARP_ERROR_BLOCK\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/global_motion.c\0" as *const u8 as *const core::ffi::c_char,
            225 as u32,
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"generic_sad\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut sad: i32 = 0;
    let mut i: i32 = 0;
    while i < p_height {
        let mut j: i32 = 0;
        while j < p_width {
            sad += abs(*dst.offset((j + i * dst_stride) as isize) as i32
                - *ref_0.offset((j + i * ref_stride) as isize) as i32);
            j += 1;
        }
        i += 1;
    }
    return sad;
}
unsafe extern "C-unwind" fn segmented_frame_error(
    ref_0: *const u8,
    ref_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    p_width: i32,
    p_height: i32,
    segment_map: *mut u8,
    segment_map_stride: i32,
) -> i64 {
    let mut patch_w: i32 = 0;
    let mut patch_h: i32 = 0;
    let error_bsize_w: i32 = if p_width < 1 << 5 { p_width } else { 1 << 5 };
    let error_bsize_h: i32 = if p_height < 1 << 5 { p_height } else { 1 << 5 };
    let mut sum_error: i64 = 0 as i64;
    let mut i: i32 = 0;
    while i < p_height {
        let mut j: i32 = 0;
        while j < p_width {
            let seg_x: i32 = j >> WARP_ERROR_BLOCK_LOG;
            let seg_y: i32 = i >> WARP_ERROR_BLOCK_LOG;
            if !(*segment_map.offset((seg_y * segment_map_stride + seg_x) as isize) == 0) {
                patch_w = if error_bsize_w < p_width - j {
                    error_bsize_w
                } else {
                    p_width - j
                };
                patch_h = if error_bsize_h < p_height - i {
                    error_bsize_h
                } else {
                    p_height - i
                };
                if patch_w == WARP_ERROR_BLOCK && patch_h == WARP_ERROR_BLOCK {
                    sum_error += aom_sad32x32_c(
                        ref_0.offset(j as isize).offset((i * ref_stride) as isize),
                        ref_stride,
                        dst.offset(j as isize).offset((i * dst_stride) as isize),
                        dst_stride,
                    ) as i64;
                } else {
                    sum_error += generic_sad(
                        ref_0.offset(j as isize).offset((i * ref_stride) as isize),
                        ref_stride,
                        dst.offset(j as isize).offset((i * dst_stride) as isize),
                        dst_stride,
                        patch_w,
                        patch_h,
                    ) as i64;
                }
            }
            j += WARP_ERROR_BLOCK;
        }
        i += WARP_ERROR_BLOCK;
    }
    return sum_error;
}
unsafe extern "C-unwind" fn warp_error(
    wm: *mut WarpedMotionParams,
    ref_0: *const u8,
    ref_width: i32,
    ref_height: i32,
    ref_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    best_error: i64,
    segment_map: *mut u8,
    segment_map_stride: i32,
) -> i64 {
    let mut gm_sumerr: i64 = 0 as i64;
    let mut warp_w: i32 = 0;
    let mut warp_h: i32 = 0;
    let error_bsize_w: i32 = if p_width < 1 << 5 { p_width } else { 1 << 5 };
    let error_bsize_h: i32 = if p_height < 1 << 5 { p_height } else { 1 << 5 };
    let mut tmp: crate::platform::Aligned16<[u8; 1024]> = crate::platform::Aligned16([0; 1024]);
    let mut conv_params: ConvolveParams = get_conv_params(0, 0, 8);
    conv_params.use_dist_wtd_comp_avg = 0;
    let mut i: i32 = p_row;
    while i < p_row + p_height {
        let mut j: i32 = p_col;
        while j < p_col + p_width {
            let seg_x: i32 = j >> WARP_ERROR_BLOCK_LOG;
            let seg_y: i32 = i >> WARP_ERROR_BLOCK_LOG;
            if !(*segment_map.offset((seg_y * segment_map_stride + seg_x) as isize) == 0) {
                warp_w = if error_bsize_w < p_col + ref_width - j {
                    error_bsize_w
                } else {
                    p_col + ref_width - j
                };
                warp_h = if error_bsize_h < p_row + ref_height - i {
                    error_bsize_h
                } else {
                    p_row + ref_height - i
                };
                warp_plane(
                    wm,
                    ref_0,
                    ref_width,
                    ref_height,
                    ref_stride,
                    tmp.0.as_mut_ptr(),
                    j,
                    i,
                    warp_w,
                    warp_h,
                    WARP_ERROR_BLOCK,
                    subsampling_x,
                    subsampling_y,
                    &raw mut conv_params,
                );
                if warp_w == WARP_ERROR_BLOCK && warp_h == WARP_ERROR_BLOCK {
                    gm_sumerr += aom_sad32x32_c(
                        tmp.0.as_mut_ptr(),
                        WARP_ERROR_BLOCK,
                        dst.offset(j as isize).offset((i * dst_stride) as isize),
                        dst_stride,
                    ) as i64;
                } else {
                    gm_sumerr += generic_sad(
                        tmp.0.as_mut_ptr(),
                        WARP_ERROR_BLOCK,
                        dst.offset(j as isize).offset((i * dst_stride) as isize),
                        dst_stride,
                        warp_w,
                        warp_h,
                    ) as i64;
                }
                if gm_sumerr > best_error {
                    return i64::MAX as i64;
                }
            }
            j += WARP_ERROR_BLOCK;
        }
        i += WARP_ERROR_BLOCK;
    }
    return gm_sumerr;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_segmented_frame_error"
)]
pub unsafe extern "C-unwind" fn av1_segmented_frame_error(
    use_hbd: i32,
    bd: i32,
    ref_0: *const u8,
    ref_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    p_width: i32,
    p_height: i32,
    segment_map: *mut u8,
    segment_map_stride: i32,
) -> i64 {
    if use_hbd != 0 {
        return highbd_segmented_frame_error(
            ((ref_0 as usize) << 1) as *mut u16,
            ref_stride,
            ((dst as usize) << 1) as *mut u16,
            dst_stride,
            p_width,
            p_height,
            bd,
            segment_map,
            segment_map_stride,
        );
    }
    return segmented_frame_error(
        ref_0,
        ref_stride,
        dst,
        dst_stride,
        p_width,
        p_height,
        segment_map,
        segment_map_stride,
    );
}
unsafe extern "C-unwind" fn get_warp_error(
    wm: *mut WarpedMotionParams,
    use_hbd: i32,
    bd: i32,
    ref_0: *const u8,
    ref_width: i32,
    ref_height: i32,
    ref_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    p_col: i32,
    p_row: i32,
    p_width: i32,
    p_height: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    best_error: i64,
    segment_map: *mut u8,
    segment_map_stride: i32,
) -> i64 {
    if av1_get_shear_params(wm) == 0 {
        return i64::MAX as i64;
    }
    if use_hbd != 0 {
        return highbd_warp_error(
            wm,
            ((ref_0 as usize) << 1) as *mut u16,
            ref_width,
            ref_height,
            ref_stride,
            ((dst as usize) << 1) as *mut u16,
            dst_stride,
            p_col,
            p_row,
            p_width,
            p_height,
            subsampling_x,
            subsampling_y,
            bd,
            best_error,
            segment_map,
            segment_map_stride,
        );
    }
    return warp_error(
        wm,
        ref_0,
        ref_width,
        ref_height,
        ref_stride,
        dst,
        dst_stride,
        p_col,
        p_row,
        p_width,
        p_height,
        subsampling_x,
        subsampling_y,
        best_error,
        segment_map,
        segment_map_stride,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_refine_integerized_param"
)]
pub unsafe extern "C-unwind" fn av1_refine_integerized_param(
    wm: *mut WarpedMotionParams,
    wmtype: TransformationType,
    use_hbd: i32,
    bd: i32,
    ref_0: *mut u8,
    r_width: i32,
    r_height: i32,
    r_stride: i32,
    dst: *mut u8,
    d_width: i32,
    d_height: i32,
    d_stride: i32,
    n_refinements: i32,
    ref_frame_error: i64,
    segment_map: *mut u8,
    segment_map_stride: i32,
    gm_erroradv_tr: f64,
) -> i64 {
    static max_trans_model_params: [i32; 4] = [0, 2, 4, 6];
    let border: i32 = ERRORADV_BORDER;
    let mut i: i32 = 0;
    let mut p: i32 = 0;
    let n_params: i32 = max_trans_model_params[wmtype as usize];
    let param_mat: *mut i32 = ((*wm).wmmat).as_mut_ptr();
    let mut step_error: i64 = 0;
    let mut best_error: i64 = 0;
    let mut step: i32 = 0;
    let mut param: *mut i32 = 0 as *mut i32;
    let mut curr_param: i32 = 0;
    let mut best_param: i32 = 0;
    force_wmtype(wm, wmtype);
    (*wm).wmtype = get_wmtype(wm);
    if n_refinements == 0 {
        let selection_threshold: i64 = lrint(ref_frame_error as f64 * gm_erroradv_tr) as i64;
        return get_warp_error(
            wm,
            use_hbd,
            bd,
            ref_0,
            r_width,
            r_height,
            r_stride,
            dst.offset((border * d_stride) as isize)
                .offset(border as isize),
            d_stride,
            border,
            border,
            d_width - 2 * border,
            d_height - 2 * border,
            0,
            0,
            selection_threshold,
            segment_map,
            segment_map_stride,
        );
    }
    let selection_threshold_0: i64 = lrint(ref_frame_error as f64 * erroradv_early_tr) as i64;
    best_error = get_warp_error(
        wm,
        use_hbd,
        bd,
        ref_0,
        r_width,
        r_height,
        r_stride,
        dst.offset((border * d_stride) as isize)
            .offset(border as isize),
        d_stride,
        border,
        border,
        d_width - 2 * border,
        d_height - 2 * border,
        0,
        0,
        selection_threshold_0,
        segment_map,
        segment_map_stride,
    );
    if best_error > selection_threshold_0 {
        return i64::MAX as i64;
    }
    step = (1 << n_refinements - 1) as i32;
    i = 0;
    while i < n_refinements {
        p = 0;
        while p < n_params {
            let mut step_dir: i32 = 0;
            param = param_mat.offset(p as isize);
            curr_param = *param;
            best_param = curr_param;
            *param = add_param_offset(p, curr_param, -step);
            force_wmtype(wm, wmtype);
            step_error = get_warp_error(
                wm,
                use_hbd,
                bd,
                ref_0,
                r_width,
                r_height,
                r_stride,
                dst.offset((border * d_stride) as isize)
                    .offset(border as isize),
                d_stride,
                border,
                border,
                d_width - 2 * border,
                d_height - 2 * border,
                0,
                0,
                best_error,
                segment_map,
                segment_map_stride,
            );
            if step_error < best_error {
                best_error = step_error;
                best_param = *param;
                step_dir = -1;
            }
            *param = add_param_offset(p, curr_param, step);
            force_wmtype(wm, wmtype);
            step_error = get_warp_error(
                wm,
                use_hbd,
                bd,
                ref_0,
                r_width,
                r_height,
                r_stride,
                dst.offset((border * d_stride) as isize)
                    .offset(border as isize),
                d_stride,
                border,
                border,
                d_width - 2 * border,
                d_height - 2 * border,
                0,
                0,
                best_error,
                segment_map,
                segment_map_stride,
            );
            if step_error < best_error {
                best_error = step_error;
                best_param = *param;
                step_dir = 1;
            }
            while step_dir != 0 {
                *param = add_param_offset(p, best_param, step * step_dir as i32);
                force_wmtype(wm, wmtype);
                step_error = get_warp_error(
                    wm,
                    use_hbd,
                    bd,
                    ref_0,
                    r_width,
                    r_height,
                    r_stride,
                    dst.offset((border * d_stride) as isize)
                        .offset(border as isize),
                    d_stride,
                    border,
                    border,
                    d_width - 2 * border,
                    d_height - 2 * border,
                    0,
                    0,
                    best_error,
                    segment_map,
                    segment_map_stride,
                );
                if step_error < best_error {
                    best_error = step_error;
                    best_param = *param;
                } else {
                    step_dir = 0;
                }
            }
            *param = best_param;
            force_wmtype(wm, wmtype);
            p += 1;
        }
        i += 1;
        step >>= 1;
    }
    (*wm).wmtype = get_wmtype(wm);
    if av1_get_shear_params(wm) == 0 {
        if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
            crate::platform::ferrisma_assert_fail(
                b"0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/global_motion.c\0" as *const u8
                    as *const core::ffi::c_char,
                476 as u32,
                (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                    *b"av1_refine_integerized_param\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    return best_error;
}
pub const FEAT_COUNT_TR: i32 = 3;
pub const SEG_COUNT_TR: i32 = 48;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_feature_segmentation_map"
)]
pub unsafe extern "C-unwind" fn av1_compute_feature_segmentation_map(
    segment_map: *mut u8,
    width: i32,
    height: i32,
    inliers: *mut i32,
    num_inliers: i32,
) {
    let mut seg_count: i32 = 0;
    memset(
        segment_map as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul(width as usize)
            .wrapping_mul(height as usize),
    );
    let mut i: i32 = 0;
    while i < num_inliers {
        let x: i32 = *inliers.offset((i * 2) as isize);
        let y: i32 = *inliers.offset((i * 2 + 1) as isize);
        let seg_x: i32 = x >> WARP_ERROR_BLOCK_LOG;
        let seg_y: i32 = y >> WARP_ERROR_BLOCK_LOG;
        let fresh0 = &raw mut *segment_map.offset((seg_y * width + seg_x) as isize);
        *fresh0 = (*fresh0 as i32 + 1) as u8;
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < height {
        let mut j: i32 = 0;
        while j < width {
            let feat_count: u8 = *segment_map.offset((i_0 * width + j) as isize);
            *segment_map.offset((i_0 * width + j) as isize) =
                (feat_count as i32 >= FEAT_COUNT_TR) as i32 as u8;
            seg_count += *segment_map.offset((i_0 * width + j) as isize) as i32;
            j += 1;
        }
        i_0 += 1;
    }
    if seg_count < SEG_COUNT_TR {
        memset(
            segment_map as *mut core::ffi::c_void,
            1,
            ((width * height) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
    }
}
