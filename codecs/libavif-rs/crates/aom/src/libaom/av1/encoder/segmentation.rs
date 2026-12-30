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

use crate::av1::common::seg_common::av1_clearall_segfeatures;
use crate::types::*;

#[forbid(unsafe_code)]
mod safe {
    use crate::types::*;

    #[inline]
    pub(super) fn enable_segmentation(seg: &mut segmentation) {
        seg.enabled = 1;
        seg.update_map = 1;
        seg.update_data = 1;
        seg.temporal_update = 0;
    }

    #[inline]
    pub(super) fn disable_segmentation(seg: &mut segmentation) {
        seg.enabled = 0;
        seg.update_map = 0;
        seg.update_data = 0;
        seg.temporal_update = 0;
    }

    #[inline]
    pub(super) fn disable_segfeature(
        seg: &mut segmentation,
        segment_id: i32,
        feature_id: SEG_LVL_FEATURES,
    ) {
        seg.feature_mask[segment_id as usize] &= !(1u32 << feature_id as i32);
    }

    #[inline]
    pub(super) fn clear_segdata(
        seg: &mut segmentation,
        segment_id: i32,
        feature_id: SEG_LVL_FEATURES,
    ) {
        seg.feature_data[segment_id as usize][feature_id as usize] = 0;
    }

    #[inline]
    pub(super) fn reset_segment_flags(seg: &mut segmentation) {
        seg.enabled = 0;
        seg.update_map = 0;
        seg.update_data = 0;
    }
}

// SAFETY: caller guarantees `seg` points to an initialized, exclusively
// accessible `segmentation` struct.
pub unsafe extern "C-unwind" fn av1_enable_segmentation(seg: *mut segmentation) {
    safe::enable_segmentation(&mut *seg);
}

// SAFETY: caller guarantees `seg` points to an initialized, exclusively
// accessible `segmentation` struct.
pub unsafe extern "C-unwind" fn av1_disable_segmentation(seg: *mut segmentation) {
    safe::disable_segmentation(&mut *seg);
}

// SAFETY: caller guarantees `seg` points to an initialized, exclusively
// accessible `segmentation` struct and `segment_id` / `feature_id` are in bounds.
pub unsafe extern "C-unwind" fn av1_disable_segfeature(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) {
    safe::disable_segfeature(&mut *seg, segment_id, feature_id);
}

// SAFETY: caller guarantees `seg` points to an initialized, exclusively
// accessible `segmentation` struct and `segment_id` / `feature_id` are in bounds.
pub unsafe extern "C-unwind" fn av1_clear_segdata(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) {
    safe::clear_segdata(&mut *seg, segment_id, feature_id);
}

// SAFETY: caller guarantees `cm` points to a valid `AV1_COMMON` whose `seg`
// field is initialized and exclusively accessible for this call.
pub unsafe extern "C-unwind" fn av1_reset_segment_features(cm: *mut AV1_COMMON) {
    let seg: *mut segmentation = &raw mut (*cm).seg;
    safe::reset_segment_flags(&mut *seg);
    av1_clearall_segfeatures(seg);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn enable_disable_and_clear_segfeature() {
        // SAFETY: zeroed `segmentation` is valid for all integer/array fields.
        let mut seg: segmentation = unsafe { MaybeUninit::zeroed().assume_init() };
        seg.temporal_update = 1;
        seg.feature_mask[2] = 0b1111;
        seg.feature_data[2][SEG_LVL_ALT_Q as usize] = -42;

        // SAFETY: `seg` is initialized and exclusively borrowed.
        unsafe {
            av1_enable_segmentation(&raw mut seg);
            assert_eq!(seg.enabled, 1);
            assert_eq!(seg.update_map, 1);
            assert_eq!(seg.update_data, 1);
            assert_eq!(seg.temporal_update, 0);

            av1_disable_segfeature(&raw mut seg, 2, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
            assert_eq!(seg.feature_mask[2], 0b1111 & !(1u32 << SEG_LVL_ALT_Q));

            av1_clear_segdata(&raw mut seg, 2, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
            assert_eq!(seg.feature_data[2][SEG_LVL_ALT_Q as usize], 0);

            av1_disable_segmentation(&raw mut seg);
            assert_eq!(seg.enabled, 0);
            assert_eq!(seg.update_map, 0);
            assert_eq!(seg.update_data, 0);
        }
    }
}
