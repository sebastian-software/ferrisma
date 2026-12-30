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

use core::mem::MaybeUninit;

use crate::platform::c_assert;
use crate::types::*;

static SEG_FEATURE_DATA_SIGNED: [i32; 8] = [1, 1, 1, 1, 1, 0, 0, 0];
static SEG_FEATURE_DATA_MAX: [i32; 8] = [
    MAXQ,
    MAX_LOOP_FILTER,
    MAX_LOOP_FILTER,
    MAX_LOOP_FILTER,
    MAX_LOOP_FILTER,
    7,
    0,
    0,
];

pub(crate) fn clearall_segfeatures(seg: &mut segmentation) {
    seg.feature_data = [[0; 8]; 8];
    seg.feature_mask = [0; 8];
}

// SAFETY: caller guarantees `seg` points to a valid writable `segmentation`.
pub unsafe extern "C-unwind" fn av1_clearall_segfeatures(seg: *mut segmentation) {
    clearall_segfeatures(&mut *seg);
}

pub(crate) fn calculate_segdata(seg: &mut segmentation) {
    seg.segid_preskip = 0;
    seg.last_active_segid = 0;
    for i in 0..MAX_SEGMENTS {
        for j in 0..(SEG_LVL_MAX as i32) {
            if (seg.feature_mask[i as usize] & (1u32 << j)) != 0 {
                seg.segid_preskip |= u8::from(j >= SEG_LVL_REF_FRAME as i32);
                seg.last_active_segid = i;
            }
        }
    }
}

// SAFETY: caller guarantees `seg` points to an initialized writable `segmentation`.
pub unsafe extern "C-unwind" fn av1_calculate_segdata(seg: *mut segmentation) {
    calculate_segdata(&mut *seg);
}

pub(crate) fn enable_segfeature(
    seg: &mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) {
    seg.feature_mask[segment_id as usize] |= 1u32 << (feature_id as u32);
}

// SAFETY: caller guarantees `seg` points to an initialized writable `segmentation`
// and `segment_id` is in `0..MAX_SEGMENTS`.
pub unsafe extern "C-unwind" fn av1_enable_segfeature(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) {
    enable_segfeature(&mut *seg, segment_id, feature_id);
}

pub extern "C-unwind" fn av1_seg_feature_data_max(feature_id: SEG_LVL_FEATURES) -> i32 {
    SEG_FEATURE_DATA_MAX[feature_id as usize]
}

pub extern "C-unwind" fn av1_is_segfeature_signed(feature_id: SEG_LVL_FEATURES) -> i32 {
    SEG_FEATURE_DATA_SIGNED[feature_id as usize]
}

pub(crate) fn set_segdata(
    seg: &mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
    seg_data: i32,
) {
    let idx = feature_id as usize;
    if seg_data < 0 {
        c_assert!(
            SEG_FEATURE_DATA_SIGNED[idx] != 0,
            c"seg_feature_data_signed[feature_id]",
            c"upstream/aom/av1/common/seg_common.c",
            82,
            c"av1_set_segdata"
        );
        c_assert!(
            -seg_data <= SEG_FEATURE_DATA_MAX[idx],
            c"-seg_data <= seg_feature_data_max[feature_id]",
            c"upstream/aom/av1/common/seg_common.c",
            83,
            c"av1_set_segdata"
        );
    } else {
        c_assert!(
            seg_data <= SEG_FEATURE_DATA_MAX[idx],
            c"seg_data <= seg_feature_data_max[feature_id]",
            c"upstream/aom/av1/common/seg_common.c",
            85,
            c"av1_set_segdata"
        );
    }
    seg.feature_data[segment_id as usize][idx] = seg_data as i16;
}

// SAFETY: caller guarantees `seg` points to an initialized writable `segmentation`
// and `segment_id` is in `0..MAX_SEGMENTS`.
pub unsafe extern "C-unwind" fn av1_set_segdata(
    seg: *mut segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
    seg_data: i32,
) {
    set_segdata(&mut *seg, segment_id, feature_id, seg_data);
}

#[inline]
pub(crate) fn segdata(seg: &segmentation, segment_id: i32, feature_id: SEG_LVL_FEATURES) -> i32 {
    i32::from(seg.feature_data[segment_id as usize][feature_id as usize])
}

// SAFETY: caller guarantees `seg` points to an initialized `segmentation` and
// `segment_id` is in `0..MAX_SEGMENTS`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_segdata(
    seg: *const segmentation,
    segment_id: i32,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    segdata(&*seg, segment_id, feature_id)
}

#[inline]
pub(crate) fn is_segfeature_active(
    seg: &segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> bool {
    seg.enabled != 0 && (seg.feature_mask[segment_id as usize] & (1u32 << (feature_id as u32))) != 0
}

// SAFETY: caller guarantees `seg` points to an initialized `segmentation` and
// `segment_id` is in `0..MAX_SEGMENTS`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn segfeature_active(
    seg: *const segmentation,
    segment_id: u8,
    feature_id: SEG_LVL_FEATURES,
) -> i32 {
    i32::from(is_segfeature_active(&*seg, segment_id, feature_id))
}

#[inline]
pub(crate) fn copy_segfeatures(dst: &mut segmentation, src: &segmentation) {
    dst.feature_mask = src.feature_mask;
    dst.feature_data = src.feature_data;
    dst.segid_preskip = src.segid_preskip;
    dst.last_active_segid = src.last_active_segid;
}

// SAFETY: caller guarantees `dst` and `src` point to valid `segmentation`
// structs (`dst` writable, `src` initialized and non-overlapping with `dst`).
#[inline]
pub(crate) unsafe extern "C-unwind" fn segfeatures_copy(
    dst: *mut segmentation,
    src: *const segmentation,
) {
    copy_segfeatures(&mut *dst, &*src);
}

#[inline]
pub(crate) fn fill_segment_id_row(row: &mut [MaybeUninit<u8>], segment_id: u8) {
    row.fill(MaybeUninit::new(segment_id));
}

// SAFETY: caller guarantees that when `x_mis > 0 && y_mis > 0`,
// `segment_ids.offset(mi_offset as isize)` points to `y_mis` writable
// (possibly uninitialized) rows of `x_mis` bytes spaced by `mi_stride` bytes.
// Only the `x_mis` bytes of each row are touched so concurrent workers may
// safely write disjoint tile columns in the same buffer.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_segment_id(
    segment_ids: *mut u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
    mi_stride: i32,
    segment_id: u8,
) {
    if x_mis <= 0 || y_mis <= 0 {
        return;
    }
    let x = x_mis as usize;
    let y = y_mis as usize;
    let stride = mi_stride as isize;
    let base = segment_ids
        .offset(mi_offset as isize)
        .cast::<MaybeUninit<u8>>();
    for row in 0..y {
        let row_slice = core::slice::from_raw_parts_mut(base.offset((row as isize) * stride), x);
        fill_segment_id_row(row_slice, segment_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_seg() -> segmentation {
        segmentation {
            enabled: 0,
            update_map: 0,
            update_data: 0,
            temporal_update: 0,
            feature_data: [[0; 8]; 8],
            feature_mask: [0; 8],
            last_active_segid: 0,
            segid_preskip: 0,
        }
    }

    #[test]
    fn seg_feature_metadata_and_data() {
        assert_eq!(
            av1_seg_feature_data_max(SEG_LVL_ALT_Q as SEG_LVL_FEATURES),
            MAXQ
        );
        assert_eq!(
            av1_seg_feature_data_max(SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES),
            MAX_LOOP_FILTER
        );
        assert_eq!(
            av1_seg_feature_data_max(SEG_LVL_REF_FRAME as SEG_LVL_FEATURES),
            7
        );
        assert_eq!(
            av1_seg_feature_data_max(SEG_LVL_SKIP as SEG_LVL_FEATURES),
            0
        );
        assert_eq!(
            av1_is_segfeature_signed(SEG_LVL_ALT_Q as SEG_LVL_FEATURES),
            1
        );
        assert_eq!(
            av1_is_segfeature_signed(SEG_LVL_REF_FRAME as SEG_LVL_FEATURES),
            0
        );

        let mut seg = zero_seg();
        seg.enabled = 1;
        enable_segfeature(&mut seg, 2, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
        set_segdata(&mut seg, 2, SEG_LVL_ALT_Q as SEG_LVL_FEATURES, -25);
        calculate_segdata(&mut seg);
        assert!(is_segfeature_active(
            &seg,
            2,
            SEG_LVL_ALT_Q as SEG_LVL_FEATURES
        ));
        assert!(!is_segfeature_active(
            &seg,
            1,
            SEG_LVL_ALT_Q as SEG_LVL_FEATURES
        ));
        assert_eq!(segdata(&seg, 2, SEG_LVL_ALT_Q as SEG_LVL_FEATURES), -25);
        assert_eq!(seg.last_active_segid, 2);
        assert_eq!(seg.segid_preskip, 0);

        enable_segfeature(&mut seg, 5, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
        set_segdata(&mut seg, 5, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES, 3);
        calculate_segdata(&mut seg);
        assert_eq!(seg.last_active_segid, 5);
        assert_eq!(seg.segid_preskip, 1);

        let mut copy = zero_seg();
        copy_segfeatures(&mut copy, &seg);
        assert_eq!(copy.feature_mask, seg.feature_mask);
        assert_eq!(copy.feature_data, seg.feature_data);
        assert_eq!(copy.segid_preskip, 1);
        assert_eq!(copy.last_active_segid, 5);

        clearall_segfeatures(&mut seg);
        assert_eq!(seg.feature_mask, [0; 8]);
        assert_eq!(seg.feature_data, [[0; 8]; 8]);
    }

    #[test]
    fn fill_segment_id_strided_and_concurrent_tile_columns() {
        let mut buf = [0u8; 12];
        // SAFETY: `buf` covers 3 rows of 2 bytes starting at offset 1 with stride 4.
        unsafe {
            set_segment_id(buf.as_mut_ptr(), 1, 2, 3, 4, 7);
        }
        assert_eq!(buf, [0, 7, 7, 0, 0, 7, 7, 0, 0, 7, 7, 0]);

        #[derive(Copy, Clone)]
        struct SendPtr(*mut u8);
        impl SendPtr {
            fn as_ptr(self) -> *mut u8 {
                self.0
            }
        }
        // SAFETY: test threads write strictly disjoint column ranges.
        unsafe impl Send for SendPtr {}

        let mut frame = [0u8; 8 * 16];
        let base = SendPtr(frame.as_mut_ptr());
        std::thread::scope(|s| {
            let t1 = s.spawn(move || {
                // SAFETY: columns 0..8 are disjoint from columns 8..16.
                unsafe { set_segment_id(base.as_ptr(), 0, 8, 8, 16, 3) };
            });
            let t2 = s.spawn(move || {
                // SAFETY: columns 8..16 are disjoint from columns 0..8.
                unsafe { set_segment_id(base.as_ptr(), 8, 8, 8, 16, 5) };
            });
            t1.join().unwrap();
            t2.join().unwrap();
        });
        for row in 0..8 {
            assert_eq!(&frame[row * 16..row * 16 + 8], &[3; 8]);
            assert_eq!(&frame[row * 16 + 8..row * 16 + 16], &[5; 8]);
        }
    }
}
