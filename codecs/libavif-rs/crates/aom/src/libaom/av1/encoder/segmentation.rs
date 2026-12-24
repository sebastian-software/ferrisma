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

// Ported from upstream/aom/av1/encoder/segmentation.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::av1::common::seg_common::av1_clearall_segfeatures;
use crate::types::*;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_enable_segmentation"
)]
pub unsafe extern "C-unwind" fn av1_enable_segmentation(seg: *mut segmentation) {
    (*seg).enabled = 1 as u8;
    (*seg).update_map = 1 as u8;
    (*seg).update_data = 1 as u8;
    (*seg).temporal_update = 0 as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_disable_segmentation"
)]
pub unsafe extern "C-unwind" fn av1_disable_segmentation(seg: *mut segmentation) {
    (*seg).enabled = 0 as u8;
    (*seg).update_map = 0 as u8;
    (*seg).update_data = 0 as u8;
    (*seg).temporal_update = 0 as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_disable_segfeature"
)]
pub unsafe extern "C-unwind" fn av1_disable_segfeature(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) {
    (*seg).feature_mask[segment_id as usize] &= !((1 as u32) << feature_id as i32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_clear_segdata")]
pub unsafe extern "C-unwind" fn av1_clear_segdata(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) {
    (*seg).feature_data[segment_id as usize][feature_id as usize] = 0 as i16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_reset_segment_features"
)]
pub unsafe extern "C-unwind" fn av1_reset_segment_features(cm: *mut AV1_COMMON) {
    let seg: *mut segmentation = &raw mut (*cm).seg;
    (*seg).enabled = 0 as u8;
    (*seg).update_map = 0 as u8;
    (*seg).update_data = 0 as u8;
    av1_clearall_segfeatures(seg);
}
