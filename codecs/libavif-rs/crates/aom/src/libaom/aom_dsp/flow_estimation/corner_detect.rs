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
use crate::platform::{c_assert, pthread_mutexattr_t};
use crate::types::*;

pub const FAST_BARRIER: i32 = 18;

#[forbid(unsafe_code)]
mod core {
    use crate::platform::c_assert;
    use crate::third_party::fastfeat::fast::fast9_detect_nonmax;
    use crate::types::{xy, MAX_CORNERS};

    use super::FAST_BARRIER;

    /// Detects FAST-9 non-maximal corners on a downsampled pyramid plane and
    /// selects at most `MAX_CORNERS` highest-scoring corners into `out_corners`.
    pub(super) fn detect_and_select_corners(
        plane: &[u8],
        width: usize,
        height: usize,
        stride: usize,
        downsample_level: i32,
        out_corners: &mut [i32],
    ) -> Option<i32> {
        let (frame_corners_xy, scores) =
            fast9_detect_nonmax(plane, width, height, stride, FAST_BARRIER)?;
        Some(select_corners(
            &frame_corners_xy,
            &scores,
            downsample_level,
            out_corners,
        ))
    }

    pub(super) fn select_corners(
        frame_corners_xy: &[xy],
        scores: &[i32],
        downsample_level: i32,
        out_corners: &mut [i32],
    ) -> i32 {
        let num_corners = frame_corners_xy.len() as i32;
        let scale = 1i32 << downsample_level;
        if num_corners <= MAX_CORNERS {
            for (i, c) in frame_corners_xy.iter().enumerate() {
                out_corners[2 * i] = c.x * scale;
                out_corners[2 * i + 1] = c.y * scale;
            }
            num_corners
        } else {
            let mut histogram = [0i32; 256];
            for &s in scores {
                c_assert!(
                    FAST_BARRIER <= s && s <= 255,
                    c"FAST_BARRIER <= scores[i] && scores[i] <= 255",
                    c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
                    84,
                    c"compute_corner_list"
                );
                histogram[s as usize] += 1;
            }
            let mut threshold = -1i32;
            let mut found_corners = 0i32;
            for bucket in (0..256).rev() {
                if found_corners + histogram[bucket] > MAX_CORNERS {
                    threshold = bucket as i32;
                    break;
                }
                found_corners += histogram[bucket];
            }
            c_assert!(
                threshold != -1,
                c"threshold != -1 && \"Failed to select a valid threshold\"",
                c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
                98,
                c"compute_corner_list"
            );
            let mut copied_corners = 0i32;
            for (c, &s) in frame_corners_xy.iter().zip(scores.iter()) {
                if s > threshold {
                    c_assert!(
                        copied_corners < MAX_CORNERS,
                        c"copied_corners < MAX_CORNERS",
                        c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
                        103,
                        c"compute_corner_list"
                    );
                    let idx = copied_corners as usize;
                    out_corners[2 * idx] = c.x * scale;
                    out_corners[2 * idx + 1] = c.y * scale;
                    copied_corners += 1;
                }
            }
            c_assert!(
                copied_corners == found_corners,
                c"copied_corners == found_corners",
                c"upstream/aom/aom_dsp/flow_estimation/corner_detect.c",
                111,
                c"compute_corner_list"
            );
            copied_corners
        }
    }
}

pub extern "C-unwind" fn av1_get_corner_list_size() -> usize {
    ::core::mem::size_of::<CornerList>()
}

// SAFETY: returned `CornerList` is zero-initialized with an initialized mutex
// and must be freed with `av1_free_corner_list`.
pub unsafe extern "C-unwind" fn av1_alloc_corner_list() -> *mut CornerList {
    let corners = aom_calloc(1, ::core::mem::size_of::<CornerList>()) as *mut CornerList;
    if corners.is_null() {
        return ::core::ptr::null_mut();
    }
    (*corners).valid = false;
    crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
        &raw mut (*corners).mutex,
        ::core::ptr::null::<pthread_mutexattr_t>(),
    ));
    corners
}

// SAFETY: caller guarantees `corners` points to an allocated `CornerList` and
// `frame` points to a valid `YV12_BUFFER_CONFIG` with an allocated `y_pyramid`.
// Mutable access to `corners` fields is serialized by `(*corners).mutex`
// without forming `&mut *corners`.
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
        let pyr = (*frame).y_pyramid;
        let layers = aom_compute_pyramid(frame, bit_depth, downsample_level + 1, pyr);
        let ok = if layers < 0 {
            false
        } else {
            let level = layers - 1;
            let layer = *(*pyr).layers.offset(level as isize);
            let w = layer.width as usize;
            let h = layer.height as usize;
            let stride = layer.stride as usize;
            let plane_len = if h > 0 && w > 0 {
                (h - 1) * stride + w
            } else {
                0
            };
            let plane = ::core::slice::from_raw_parts(layer.buffer, plane_len);
            let out_corners = ::core::slice::from_raw_parts_mut(
                (&raw mut (*corners).corners).cast::<i32>(),
                (2 * MAX_CORNERS) as usize,
            );
            match core::detect_and_select_corners(plane, w, h, stride, level, out_corners) {
                Some(n) => {
                    (*corners).num_corners = n;
                    true
                }
                None => false,
            }
        };
        (*corners).valid = ok;
    }
    let valid = (*corners).valid;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*corners).mutex,
    ));
    valid
}

// SAFETY: caller guarantees `corners` points to an allocated `CornerList`.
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
    let valid = (*corners).valid;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*corners).mutex,
    ));
    valid
}

// SAFETY: caller guarantees `corners` is either null or points to an allocated
// `CornerList`.
pub unsafe extern "C-unwind" fn av1_invalidate_corner_list(corners: *mut CornerList) {
    if !corners.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
            &raw mut (*corners).mutex,
        ));
        (*corners).valid = false;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
            &raw mut (*corners).mutex,
        ));
    }
}

// SAFETY: caller guarantees `corners` is either null or points to an exclusively
// owned `CornerList` allocated by `av1_alloc_corner_list` with no concurrent users.
pub unsafe extern "C-unwind" fn av1_free_corner_list(corners: *mut CornerList) {
    if !corners.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
            &raw mut (*corners).mutex,
        ));
        aom_free(corners.cast());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_and_select_corners_scales_and_caps_at_max_corners() {
        let w = 32usize;
        let h = 32usize;
        let mut plane = vec![10u8; w * h];
        // Bright square with a slight gradient so corner peaks are strict local maxima.
        for y in 12..22 {
            for x in 12..22 {
                plane[y * w + x] = (200 + (x - 12) * 3 + (y - 12) * 2) as u8;
            }
        }
        let mut out = vec![0i32; (2 * MAX_CORNERS) as usize];
        let n = core::detect_and_select_corners(&plane, w, h, w, 1, &mut out).unwrap();
        assert!(n > 0);
        for i in 0..n as usize {
            assert_eq!(out[2 * i] % 2, 0);
            assert_eq!(out[2 * i + 1] % 2, 0);
        }

        // Exercise the > MAX_CORNERS histogram truncation path.
        let total = (MAX_CORNERS as usize) + 200;
        let mut pts = Vec::with_capacity(total);
        let mut scores = Vec::with_capacity(total);
        for i in 0..total {
            pts.push(xy {
                x: (i % 256) as i32,
                y: (i / 256) as i32,
            });
            scores.push(if i < 100 { 250 } else { 50 });
        }
        let kept = core::select_corners(&pts, &scores, 0, &mut out);
        assert_eq!(kept, 100);
    }

    #[test]
    fn alloc_invalidate_and_free_corner_list() {
        assert_eq!(
            av1_get_corner_list_size(),
            ::core::mem::size_of::<CornerList>()
        );
        // SAFETY: allocates and frees a valid `CornerList`.
        unsafe {
            let list = av1_alloc_corner_list();
            assert!(!list.is_null());
            assert!(!aom_is_corner_list_valid(list));
            av1_invalidate_corner_list(list);
            assert!(!aom_is_corner_list_valid(list));
            av1_free_corner_list(list);
            av1_free_corner_list(::core::ptr::null_mut());
        }
    }
}
