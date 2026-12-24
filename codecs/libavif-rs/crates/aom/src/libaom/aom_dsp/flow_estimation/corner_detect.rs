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
            if cfg!(debug_assertions) as i32 != 0
                && !(18 <= *scores.offset(i_0 as isize) && *scores.offset(i_0 as isize) <= 255)
            {
                crate::platform::ferrisma_assert_fail(
                    b"FAST_BARRIER <= scores[i] && scores[i] <= 255\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/flow_estimation/corner_detect.c\0" as *const u8
                        as *const core::ffi::c_char,
                    84 as u32,
                    (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                        *b"compute_corner_list\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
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
        if cfg!(debug_assertions) as i32 != 0 && !(threshold != -1) {
            crate::platform::ferrisma_assert_fail(
                b"threshold != -1 && \"Failed to select a valid threshold\"\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/aom_dsp/flow_estimation/corner_detect.c\0" as *const u8
                    as *const core::ffi::c_char,
                98 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"compute_corner_list\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let mut copied_corners: i32 = 0;
        let mut i_1: i32 = 0;
        while i_1 < num_corners {
            if *scores.offset(i_1 as isize) > threshold {
                if cfg!(debug_assertions) as i32 != 0 && !(copied_corners < 4096) {
                    crate::platform::ferrisma_assert_fail(
                        b"copied_corners < MAX_CORNERS\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/aom_dsp/flow_estimation/corner_detect.c\0" as *const u8
                            as *const core::ffi::c_char,
                        103 as u32,
                        (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                            *b"compute_corner_list\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*corners).corners[(2 * copied_corners + 0) as usize] =
                    (*frame_corners_xy.offset(i_1 as isize)).x * (1 << downsample_level);
                (*corners).corners[(2 * copied_corners + 1) as usize] =
                    (*frame_corners_xy.offset(i_1 as isize)).y * (1 << downsample_level);
                copied_corners += 1;
            }
            i_1 += 1;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(copied_corners == found_corners) {
            crate::platform::ferrisma_assert_fail(
                b"copied_corners == found_corners\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/aom_dsp/flow_estimation/corner_detect.c\0" as *const u8
                    as *const core::ffi::c_char,
                111 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"compute_corner_list\0",
                ))
                .as_ptr(),
            );
        } else {
        };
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
    if cfg!(debug_assertions) as i32 != 0 && corners.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"corners\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/corner_detect.c\0" as *const u8
                as *const core::ffi::c_char,
            122 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_compute_corner_list\0",
            ))
            .as_ptr(),
        );
    } else {
    };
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
    if cfg!(debug_assertions) as i32 != 0 && corners.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"corners\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/flow_estimation/corner_detect.c\0" as *const u8
                as *const core::ffi::c_char,
            148 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"aom_is_corner_list_valid\0",
            ))
            .as_ptr(),
        );
    } else {
    };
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
