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

// Ported from upstream/aom/aom_dsp/flow_estimation/corner_match.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::flow_estimation::corner_detect::av1_compute_corner_list;
use crate::aom_dsp::flow_estimation::disflow::aom_compute_flow_at_point_c;
use crate::aom_dsp::flow_estimation::ransac::ransac;
use crate::aom_dsp::pyramid::aom_compute_pyramid;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::platform::libm::sqrt;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct PointInfo {
    pub x: i32,
    pub y: i32,
    pub mean: f64,
    pub one_over_stddev: f64,
    pub best_match_idx: i32,
    pub best_match_corr: f64,
}
pub const THRESHOLD_NCC: f64 = 0.75f64;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_compute_mean_stddev_c"
)]
pub unsafe extern "C-unwind" fn aom_compute_mean_stddev_c(
    frame: *const u8,
    stride: i32,
    x: i32,
    y: i32,
    mean: *mut f64,
    one_over_stddev: *mut f64,
) -> bool {
    let mut sum: i32 = 0;
    let mut sumsq: i32 = 0;
    let mut i: i32 = 0;
    while i < MATCH_SZ {
        let mut j: i32 = 0;
        while j < MATCH_SZ {
            sum += *frame
                .offset(((i + y - MATCH_SZ_BY2) * stride + (j + x - MATCH_SZ_BY2)) as isize)
                as i32;
            sumsq += *frame
                .offset(((i + y - MATCH_SZ_BY2) * stride + (j + x - MATCH_SZ_BY2)) as isize)
                as i32
                * *frame.offset(((i + y - MATCH_SZ_BY2) * stride + (j + x - MATCH_SZ_BY2)) as isize)
                    as i32;
            j += 1;
        }
        i += 1;
    }
    *mean = sum as f64 / MATCH_SZ as f64;
    let variance: f64 = sumsq as f64 - *mean * *mean;
    if variance < MIN_FEATURE_VARIANCE as f64 {
        *one_over_stddev = 0.0f64;
        return 0 != 0;
    }
    *one_over_stddev = 1.0f64 / sqrt(variance);
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_compute_correlation_c"
)]
pub unsafe extern "C-unwind" fn aom_compute_correlation_c(
    frame1: *const u8,
    stride1: i32,
    x1: i32,
    y1: i32,
    mean1: f64,
    one_over_stddev1: f64,
    frame2: *const u8,
    stride2: i32,
    x2: i32,
    y2: i32,
    mean2: f64,
    one_over_stddev2: f64,
) -> f64 {
    let mut v1: i32 = 0;
    let mut v2: i32 = 0;
    let mut cross: i32 = 0;
    let mut i: i32 = 0;
    while i < MATCH_SZ {
        let mut j: i32 = 0;
        while j < MATCH_SZ {
            v1 = *frame1
                .offset(((i + y1 - MATCH_SZ_BY2) * stride1 + (j + x1 - MATCH_SZ_BY2)) as isize)
                as i32;
            v2 = *frame2
                .offset(((i + y2 - MATCH_SZ_BY2) * stride2 + (j + x2 - MATCH_SZ_BY2)) as isize)
                as i32;
            cross += v1 * v2;
            j += 1;
        }
        i += 1;
    }
    let covariance: f64 = cross as f64 - mean1 * mean2;
    let correlation: f64 = covariance * (one_over_stddev1 * one_over_stddev2);
    return correlation;
}
extern "C-unwind" fn is_eligible_point(pointx: i32, pointy: i32, width: i32, height: i32) -> i32 {
    return (pointx >= MATCH_SZ_BY2
        && pointy >= MATCH_SZ_BY2
        && pointx + MATCH_SZ_BY2 < width
        && pointy + MATCH_SZ_BY2 < height) as i32;
}
extern "C-unwind" fn is_eligible_distance(
    point1x: i32,
    point1y: i32,
    point2x: i32,
    point2y: i32,
    width: i32,
    height: i32,
) -> i32 {
    let thresh: i32 = (if width < height { height } else { width }) >> 4;
    return ((point1x - point2x) * (point1x - point2x) + (point1y - point2y) * (point1y - point2y)
        <= thresh * thresh) as i32;
}
unsafe extern "C-unwind" fn determine_correspondence(
    src: *const u8,
    src_corners: *const i32,
    num_src_corners: i32,
    ref_0: *const u8,
    ref_corners: *const i32,
    num_ref_corners: i32,
    width: i32,
    height: i32,
    src_stride: i32,
    ref_stride: i32,
    correspondences: *mut Correspondence,
) -> i32 {
    let mut src_point_count: i32 = 0;
    let mut ref_point_count: i32 = 0;
    let mut src_point_info: *mut PointInfo = 0 as *mut PointInfo;
    let mut ref_point_info: *mut PointInfo = 0 as *mut PointInfo;
    let mut num_correspondences: i32 = 0;
    src_point_info = aom_calloc(
        num_src_corners as usize,
        ::core::mem::size_of::<PointInfo>() as usize,
    ) as *mut PointInfo;
    if !src_point_info.is_null() {
        ref_point_info = aom_calloc(
            num_ref_corners as usize,
            ::core::mem::size_of::<PointInfo>() as usize,
        ) as *mut PointInfo;
        if !ref_point_info.is_null() {
            src_point_count = 0;
            let mut i: i32 = 0;
            while i < num_src_corners {
                let src_x: i32 = *src_corners.offset((2 * i) as isize);
                let src_y: i32 = *src_corners.offset((2 * i + 1) as isize);
                if !(is_eligible_point(src_x, src_y, width, height) == 0) {
                    let point: *mut PointInfo =
                        &raw mut *src_point_info.offset(src_point_count as isize) as *mut PointInfo;
                    (*point).x = src_x;
                    (*point).y = src_y;
                    (*point).best_match_corr = THRESHOLD_NCC;
                    if aom_compute_mean_stddev_c(
                        src,
                        src_stride,
                        src_x,
                        src_y,
                        &raw mut (*point).mean,
                        &raw mut (*point).one_over_stddev,
                    ) {
                        src_point_count += 1;
                    }
                }
                i += 1;
            }
            if !(src_point_count == 0) {
                ref_point_count = 0;
                let mut j: i32 = 0;
                while j < num_ref_corners {
                    let ref_x: i32 = *ref_corners.offset((2 * j) as isize);
                    let ref_y: i32 = *ref_corners.offset((2 * j + 1) as isize);
                    if !(is_eligible_point(ref_x, ref_y, width, height) == 0) {
                        let point_0: *mut PointInfo = &raw mut *ref_point_info
                            .offset(ref_point_count as isize)
                            as *mut PointInfo;
                        (*point_0).x = ref_x;
                        (*point_0).y = ref_y;
                        (*point_0).best_match_corr = THRESHOLD_NCC;
                        if aom_compute_mean_stddev_c(
                            ref_0,
                            ref_stride,
                            ref_x,
                            ref_y,
                            &raw mut (*point_0).mean,
                            &raw mut (*point_0).one_over_stddev,
                        ) {
                            ref_point_count += 1;
                        }
                    }
                    j += 1;
                }
                if !(ref_point_count == 0) {
                    let mut i_0: i32 = 0;
                    while i_0 < src_point_count {
                        let src_point: *mut PointInfo =
                            &raw mut *src_point_info.offset(i_0 as isize) as *mut PointInfo;
                        let mut j_0: i32 = 0;
                        while j_0 < ref_point_count {
                            let ref_point: *mut PointInfo =
                                &raw mut *ref_point_info.offset(j_0 as isize) as *mut PointInfo;
                            if !(is_eligible_distance(
                                (*src_point).x,
                                (*src_point).y,
                                (*ref_point).x,
                                (*ref_point).y,
                                width,
                                height,
                            ) == 0)
                            {
                                let corr: f64 = aom_compute_correlation_c(
                                    src,
                                    src_stride,
                                    (*src_point).x,
                                    (*src_point).y,
                                    (*src_point).mean,
                                    (*src_point).one_over_stddev,
                                    ref_0,
                                    ref_stride,
                                    (*ref_point).x,
                                    (*ref_point).y,
                                    (*ref_point).mean,
                                    (*ref_point).one_over_stddev,
                                );
                                if corr > (*src_point).best_match_corr {
                                    (*src_point).best_match_idx = j_0;
                                    (*src_point).best_match_corr = corr;
                                }
                                if corr > (*ref_point).best_match_corr {
                                    (*ref_point).best_match_idx = i_0;
                                    (*ref_point).best_match_corr = corr;
                                }
                            }
                            j_0 += 1;
                        }
                        i_0 += 1;
                    }
                    let mut i_1: i32 = 0;
                    while i_1 < src_point_count {
                        let point_1: *mut PointInfo =
                            &raw mut *src_point_info.offset(i_1 as isize) as *mut PointInfo;
                        if !((*point_1).best_match_corr < THRESHOLD_NCC) {
                            let match_point: *mut PointInfo = &raw mut *ref_point_info
                                .offset((*point_1).best_match_idx as isize)
                                as *mut PointInfo;
                            if (*match_point).best_match_idx == i_1 {
                                let sx: i32 = (*point_1).x;
                                let sy: i32 = (*point_1).y;
                                let rx: i32 = (*match_point).x;
                                let ry: i32 = (*match_point).y;
                                let mut u: f64 = (rx - sx) as f64;
                                let mut v: f64 = (ry - sy) as f64;
                                let patch_tl_x: i32 = sx - DISFLOW_PATCH_CENTER;
                                let patch_tl_y: i32 = sy - DISFLOW_PATCH_CENTER;
                                aom_compute_flow_at_point_c(
                                    src as *const u8,
                                    ref_0 as *const u8,
                                    patch_tl_x,
                                    patch_tl_y,
                                    width,
                                    height,
                                    src_stride,
                                    &raw mut u,
                                    &raw mut v,
                                );
                                let correspondence: *mut Correspondence = &raw mut *correspondences
                                    .offset(num_correspondences as isize)
                                    as *mut Correspondence;
                                (*correspondence).x = sx as f64;
                                (*correspondence).y = sy as f64;
                                (*correspondence).rx = sx as f64 + u;
                                (*correspondence).ry = sy as f64 + v;
                                num_correspondences += 1;
                            }
                        }
                        i_1 += 1;
                    }
                }
            }
        }
    }
    aom_free(src_point_info as *mut core::ffi::c_void);
    aom_free(ref_point_info as *mut core::ffi::c_void);
    return num_correspondences;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_global_motion_feature_match"
)]
pub unsafe extern "C-unwind" fn av1_compute_global_motion_feature_match(
    type_0: TransformationType,
    src: *mut YV12_BUFFER_CONFIG,
    ref_0: *mut YV12_BUFFER_CONFIG,
    bit_depth: i32,
    downsample_level: i32,
    motion_models: *mut MotionModel,
    num_motion_models: i32,
    mem_alloc_failed: *mut bool,
) -> bool {
    let mut num_correspondences: i32 = 0;
    let mut correspondences: *mut Correspondence = 0 as *mut Correspondence;
    let src_pyramid: *mut ImagePyramid = (*src).y_pyramid as *mut ImagePyramid;
    let src_corners: *mut CornerList = (*src).corners as *mut CornerList;
    let ref_pyramid: *mut ImagePyramid = (*ref_0).y_pyramid as *mut ImagePyramid;
    let ref_corners: *mut CornerList = (*ref_0).corners as *mut CornerList;
    if aom_compute_pyramid(src, bit_depth, 1, src_pyramid) < 0 {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    if !av1_compute_corner_list(src, bit_depth, downsample_level, src_corners) {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    if aom_compute_pyramid(ref_0, bit_depth, 1, ref_pyramid) < 0 {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    if !av1_compute_corner_list(src, bit_depth, downsample_level, ref_corners) {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    let src_buffer: *const u8 = (*((*src_pyramid).layers).offset(0)).buffer;
    let src_width: i32 = (*((*src_pyramid).layers).offset(0)).width;
    let src_height: i32 = (*((*src_pyramid).layers).offset(0)).height;
    let src_stride: i32 = (*((*src_pyramid).layers).offset(0)).stride;
    let ref_buffer: *const u8 = (*((*ref_pyramid).layers).offset(0)).buffer;
    if cfg!(debug_assertions) as i32 != 0
        && !((*((*ref_pyramid).layers).offset(0)).width == src_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"ref_pyramid->layers[0].width == src_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/corner_match.c\0" as *const u8
                as *const core::ffi::c_char,
            289 as u32,
            (::core::mem::transmute::<[u8; 40], [core::ffi::c_char; 40]>(
                *b"av1_compute_global_motion_feature_match\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*((*ref_pyramid).layers).offset(0)).height == src_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"ref_pyramid->layers[0].height == src_height\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/corner_match.c\0" as *const u8
                as *const core::ffi::c_char,
            290 as u32,
            (::core::mem::transmute::<[u8; 40], [core::ffi::c_char; 40]>(
                *b"av1_compute_global_motion_feature_match\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let ref_stride: i32 = (*((*ref_pyramid).layers).offset(0)).stride;
    correspondences = aom_malloc(
        ((*src_corners).num_corners as usize)
            .wrapping_mul(::core::mem::size_of::<Correspondence>() as usize),
    ) as *mut Correspondence;
    if correspondences.is_null() {
        *mem_alloc_failed = 1 != 0;
        return 0 != 0;
    }
    num_correspondences = determine_correspondence(
        src_buffer as *const u8,
        ((*src_corners).corners).as_mut_ptr(),
        (*src_corners).num_corners,
        ref_buffer as *const u8,
        ((*ref_corners).corners).as_mut_ptr(),
        (*ref_corners).num_corners,
        src_width,
        src_height,
        src_stride,
        ref_stride,
        correspondences,
    );
    let result: bool = ransac(
        correspondences,
        num_correspondences,
        type_0,
        motion_models,
        num_motion_models,
        mem_alloc_failed,
    );
    aom_free(correspondences as *mut core::ffi::c_void);
    return result;
}
