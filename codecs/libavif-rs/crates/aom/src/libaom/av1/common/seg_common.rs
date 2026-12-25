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

// Ported from upstream/aom/av1/common/seg_common.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::memset;

static seg_feature_data_signed: [i32; 8] = [1, 1, 1, 1, 1, 0, 0, 0];
static seg_feature_data_max: [i32; 8] = [
    MAXQ,
    MAX_LOOP_FILTER,
    MAX_LOOP_FILTER,
    MAX_LOOP_FILTER,
    MAX_LOOP_FILTER,
    7,
    0,
    0,
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_clearall_segfeatures"
)]
pub unsafe extern "C-unwind" fn av1_clearall_segfeatures(seg: *mut segmentation) {
    memset(
        &raw mut (*seg).feature_data as *mut [[i16; 8]; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i16; 8]; 8]>() as usize,
    );
    memset(
        &raw mut (*seg).feature_mask as *mut [u32; 8] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[u32; 8]>() as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_calculate_segdata")]
pub unsafe extern "C-unwind" fn av1_calculate_segdata(seg: *mut segmentation) {
    (*seg).segid_preskip = 0 as u8;
    (*seg).last_active_segid = 0;
    let mut i: i32 = 0;
    while i < MAX_SEGMENTS {
        let mut j: i32 = 0;
        while j < SEG_LVL_MAX as i32 {
            if (*seg).feature_mask[i as usize] & (1 << j) as u32 != 0 {
                (*seg).segid_preskip =
                    ((*seg).segid_preskip as i32 | (j >= SEG_LVL_REF_FRAME as i32) as i32) as u8;
                (*seg).last_active_segid = i;
            }
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_enable_segfeature")]
pub unsafe extern "C-unwind" fn av1_enable_segfeature(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) {
    (*seg).feature_mask[segment_id as usize] |= (1 << feature_id as i32) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_seg_feature_data_max"
)]
pub extern "C-unwind" fn av1_seg_feature_data_max(feature_id: SEG_LVL_FEATURES) -> i32 {
    return seg_feature_data_max[feature_id as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_is_segfeature_signed"
)]
pub extern "C-unwind" fn av1_is_segfeature_signed(feature_id: SEG_LVL_FEATURES) -> i32 {
    return seg_feature_data_signed[feature_id as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_set_segdata")]
pub unsafe extern "C-unwind" fn av1_set_segdata(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
    seg_data: i32,
) {
    if seg_data < 0 {
        if cfg!(debug_assertions) as i32 != 0 && seg_feature_data_signed[feature_id as usize] == 0 {
            crate::platform::ferrisma_assert_fail(
                b"seg_feature_data_signed[feature_id]\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/seg_common.c\0" as *const u8 as *const core::ffi::c_char,
                82 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"av1_set_segdata\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if cfg!(debug_assertions) as i32 != 0
            && !(-seg_data <= seg_feature_data_max[feature_id as usize])
        {
            crate::platform::ferrisma_assert_fail(
                b"-seg_data <= seg_feature_data_max[feature_id]\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/seg_common.c\0" as *const u8 as *const core::ffi::c_char,
                83 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"av1_set_segdata\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    } else {
        if cfg!(debug_assertions) as i32 != 0
            && !(seg_data <= seg_feature_data_max[feature_id as usize])
        {
            crate::platform::ferrisma_assert_fail(
                b"seg_data <= seg_feature_data_max[feature_id]\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/seg_common.c\0" as *const u8 as *const core::ffi::c_char,
                85 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"av1_set_segdata\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    (*seg).feature_data[segment_id as usize][feature_id as usize] = seg_data as i16;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn get_segdata(
    seg: *const segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return (*seg).feature_data[segment_id as usize][feature_id as usize] as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn segfeature_active(
    seg: *const segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    return ((*seg).enabled as i32 != 0
        && (*seg).feature_mask[segment_id as usize] & (1 << feature_id as i32) as u32 != 0)
        as i32;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn segfeatures_copy(
    dst: *mut segmentation,
    src: *const segmentation,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    i = 0;
    while i < MAX_SEGMENTS {
        (*dst).feature_mask[i as usize] = (*src).feature_mask[i as usize];
        j = 0;
        while j < SEG_LVL_MAX as i32 {
            (*dst).feature_data[i as usize][j as usize] =
                (*src).feature_data[i as usize][j as usize];
            j += 1;
        }
        i += 1;
    }
    (*dst).segid_preskip = (*src).segid_preskip;
    (*dst).last_active_segid = (*src).last_active_segid;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn set_segment_id(
    mut segment_ids: *mut u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
    mi_stride: i32,
    segment_id: u8,
) {
    segment_ids = segment_ids.offset(mi_offset as isize);
    let mut y: i32 = 0;
    while y < y_mis {
        memset(
            &raw mut *segment_ids.offset((y * mi_stride) as isize) as *mut u8
                as *mut core::ffi::c_void,
            segment_id as i32,
            (x_mis as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        );
        y += 1;
    }
}
