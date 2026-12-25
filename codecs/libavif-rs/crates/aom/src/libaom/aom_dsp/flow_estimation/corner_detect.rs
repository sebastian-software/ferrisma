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

// Ported from upstream/aom/aom_dsp/flow_estimation/corner_detect.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::pyramid::aom_compute_pyramid;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::platform::c_assert;
use crate::platform::pthread_mutexattr_t;
use crate::third_party::fastfeat::fast::aom_fast9_detect_nonmax;
use crate::types::*;
use libc::{free, memset};

pub const FAST_BARRIER: i32 = 18;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_corner_list_size"
)]
pub extern "C-unwind" fn av1_get_corner_list_size() -> usize {
    return ::core::mem::size_of::<CornerList>() as usize;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_corner_list")]
pub unsafe extern "C-unwind" fn av1_alloc_corner_list() -> *mut CornerList {
    let corners: *mut CornerList =
        aom_calloc(1 as usize, ::core::mem::size_of::<CornerList>() as usize) as *mut CornerList;
    if corners.is_null() {
        return 0 as *mut CornerList;
    }
    (*corners).valid = 0 != 0;
    crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
        &raw mut (*corners).mutex,
        0 as *const pthread_mutexattr_t,
    ));
    return corners;
}
unsafe extern "C-unwind" fn compute_corner_list(
    frame: *const YV12_BUFFER_CONFIG,
    bit_depth: i32,
    mut downsample_level: i32,
    corners: *mut CornerList,
) -> bool {
    let pyr: *mut ImagePyramid = (*frame).y_pyramid as *mut ImagePyramid;
    let layers: i32 = aom_compute_pyramid(frame, bit_depth, downsample_level + 1, pyr) as i32;
    if layers < 0 {
        return 0 != 0;
    }
    downsample_level = layers - 1;
    let buf: *const u8 = (*((*pyr).layers).offset(downsample_level as isize)).buffer;
    let width: i32 = (*((*pyr).layers).offset(downsample_level as isize)).width;
    let height: i32 = (*((*pyr).layers).offset(downsample_level as isize)).height;
    let stride: i32 = (*((*pyr).layers).offset(downsample_level as isize)).stride;
    let mut scores: *mut i32 = 0 as *mut i32;
    let mut num_corners: i32 = 0;
    let frame_corners_xy: *mut xy = aom_fast9_detect_nonmax(
        buf as *const byte,
        width,
        height,
        stride,
        FAST_BARRIER,
        &raw mut scores,
        &raw mut num_corners,
    ) as *mut xy;
    if num_corners < 0 {
        return 0 != 0;
    }
    if num_corners <= MAX_CORNERS {
        let mut i: i32 = 0;
        while i < num_corners {
            (*corners).corners[(2 * i + 0) as usize] =
                (*frame_corners_xy.offset(i as isize)).x * (1 << downsample_level);
            (*corners).corners[(2 * i + 1) as usize] =
                (*frame_corners_xy.offset(i as isize)).y * (1 << downsample_level);
            i += 1;
        }
        (*corners).num_corners = num_corners;
    } else {
        let mut histogram: [i32; 256] = [0; 256];
        memset(
            &raw mut histogram as *mut [i32; 256] as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<[i32; 256]>() as usize,
        );
        let mut i_0: i32 = 0;
        while i_0 < num_corners {
            c_assert!(
                18 <= *scores.offset(i_0 as isize) && *scores.offset(i_0 as isize) <= 255,
                c"FAST_BARRIER <= scores[i] && scores[i] <= 255",
                c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
                84,
                c"compute_corner_list"
            );
            histogram[*scores.offset(i_0 as isize) as usize] += 1;
            i_0 += 1;
        }
        let mut threshold: i32 = -1;
        let mut found_corners: i32 = 0;
        let mut bucket: i32 = 255;
        while bucket >= 0 {
            if found_corners + histogram[bucket as usize] > MAX_CORNERS {
                threshold = bucket;
                break;
            } else {
                found_corners += histogram[bucket as usize];
                bucket -= 1;
            }
        }
        c_assert!(
            threshold != -1,
            c"threshold != -1 && \"Failed to select a valid threshold\"",
            c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
            98,
            c"compute_corner_list"
        );
        let mut copied_corners: i32 = 0;
        let mut i_1: i32 = 0;
        while i_1 < num_corners {
            if *scores.offset(i_1 as isize) > threshold {
                c_assert!(
                    copied_corners < 4096,
                    c"copied_corners < MAX_CORNERS",
                    c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
                    103,
                    c"compute_corner_list"
                );
                (*corners).corners[(2 * copied_corners + 0) as usize] =
                    (*frame_corners_xy.offset(i_1 as isize)).x * (1 << downsample_level);
                (*corners).corners[(2 * copied_corners + 1) as usize] =
                    (*frame_corners_xy.offset(i_1 as isize)).y * (1 << downsample_level);
                copied_corners += 1;
            }
            i_1 += 1;
        }
        c_assert!(
            copied_corners == found_corners,
            c"copied_corners == found_corners",
            c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
            111,
            c"compute_corner_list"
        );
        (*corners).num_corners = copied_corners;
    }
    free(scores as *mut core::ffi::c_void);
    free(frame_corners_xy as *mut core::ffi::c_void);
    return 1 != 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_corner_list"
)]
pub unsafe extern "C-unwind" fn av1_compute_corner_list(
    frame: *const YV12_BUFFER_CONFIG,
    bit_depth: i32,
    downsample_level: i32,
    corners: *mut CornerList,
) -> bool {
    c_assert!(
        !corners.is_null(),
        c"corners",
        c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
        122,
        c"av1_compute_corner_list"
    );
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*corners).mutex,
    ));
    if !(*corners).valid {
        (*corners).valid = compute_corner_list(frame, bit_depth, downsample_level, corners);
    }
    let valid: bool = (*corners).valid;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*corners).mutex,
    ));
    return valid;
}
#[cfg_attr(all(debug_assertions, feature = "c-abi"), no_mangle)]
#[cfg_attr(
    all(debug_assertions, not(feature = "c-abi")),
    export_name = "ferrisma_aom_is_corner_list_valid"
)]
pub unsafe extern "C-unwind" fn aom_is_corner_list_valid(corners: *mut CornerList) -> bool {
    c_assert!(
        !corners.is_null(),
        c"corners",
        c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
        148,
        c"aom_is_corner_list_valid"
    );
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*corners).mutex,
    ));
    let valid: bool = (*corners).valid;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*corners).mutex,
    ));
    return valid;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_invalidate_corner_list"
)]
pub unsafe extern "C-unwind" fn av1_invalidate_corner_list(corners: *mut CornerList) {
    if !corners.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
            &raw mut (*corners).mutex,
        ));
        (*corners).valid = 0 != 0;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
            &raw mut (*corners).mutex,
        ));
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_corner_list")]
pub unsafe extern "C-unwind" fn av1_free_corner_list(corners: *mut CornerList) {
    if !corners.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
            &raw mut (*corners).mutex,
        ));
        aom_free(corners as *mut core::ffi::c_void);
    }
}
