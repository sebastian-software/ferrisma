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

#[forbid(unsafe_code)]
mod core {
    use crate::types::{
        Correspondence, DISFLOW_PATCH_CENTER, MATCH_SZ, MATCH_SZ_BY2, MIN_FEATURE_VARIANCE,
    };

    use super::{PointInfo, THRESHOLD_NCC};

    const MATCH_SZ_U: usize = MATCH_SZ as usize;

    #[inline]
    pub(super) fn compute_mean_stddev_patch(patch: &[u8], stride: usize) -> (f64, f64, bool) {
        let mut sum = 0i32;
        let mut sumsq = 0i32;
        for i in 0..MATCH_SZ_U {
            let row = &patch[i * stride..i * stride + MATCH_SZ_U];
            for &px in row {
                let v = px as i32;
                sum += v;
                sumsq += v * v;
            }
        }
        let mean = sum as f64 / MATCH_SZ as f64;
        let variance = sumsq as f64 - mean * mean;
        if variance < MIN_FEATURE_VARIANCE as f64 {
            return (mean, 0.0f64, false);
        }
        (mean, 1.0f64 / variance.sqrt(), true)
    }

    #[inline]
    pub(super) fn compute_correlation_patch(
        patch1: &[u8],
        stride1: usize,
        mean1: f64,
        one_over_stddev1: f64,
        patch2: &[u8],
        stride2: usize,
        mean2: f64,
        one_over_stddev2: f64,
    ) -> f64 {
        let mut cross = 0i32;
        for i in 0..MATCH_SZ_U {
            let row1 = &patch1[i * stride1..i * stride1 + MATCH_SZ_U];
            let row2 = &patch2[i * stride2..i * stride2 + MATCH_SZ_U];
            for j in 0..MATCH_SZ_U {
                cross += row1[j] as i32 * row2[j] as i32;
            }
        }
        let covariance = cross as f64 - mean1 * mean2;
        covariance * (one_over_stddev1 * one_over_stddev2)
    }

    #[inline]
    fn is_eligible_point(pointx: i32, pointy: i32, width: i32, height: i32) -> bool {
        pointx >= MATCH_SZ_BY2
            && pointy >= MATCH_SZ_BY2
            && pointx + MATCH_SZ_BY2 < width
            && pointy + MATCH_SZ_BY2 < height
    }

    #[inline]
    fn is_eligible_distance(
        point1x: i32,
        point1y: i32,
        point2x: i32,
        point2y: i32,
        width: i32,
        height: i32,
    ) -> bool {
        let thresh = (if width < height { height } else { width }) >> 4;
        let dx = point1x - point2x;
        let dy = point1y - point2y;
        dx * dx + dy * dy <= thresh * thresh
    }

    #[inline]
    fn patch_offset(x: i32, y: i32, stride: usize) -> usize {
        ((y - MATCH_SZ_BY2) as usize) * stride + ((x - MATCH_SZ_BY2) as usize)
    }

    pub(super) fn determine_correspondence<F>(
        src: &[u8],
        src_corners: &[i32],
        num_src_corners: usize,
        ref_img: &[u8],
        ref_corners: &[i32],
        num_ref_corners: usize,
        width: i32,
        height: i32,
        src_stride: usize,
        ref_stride: usize,
        correspondences: &mut Vec<Correspondence>,
        mut refine_flow: F,
    ) where
        F: FnMut(i32, i32, &mut f64, &mut f64),
    {
        if crate::platform::faults::fails() {
            return;
        }
        let mut src_point_info = Vec::new();
        if src_point_info.try_reserve_exact(num_src_corners).is_err() {
            return;
        }
        if crate::platform::faults::fails() {
            return;
        }
        let mut ref_point_info = Vec::new();
        if ref_point_info.try_reserve_exact(num_ref_corners).is_err() {
            return;
        }

        for i in 0..num_src_corners {
            let src_x = src_corners[2 * i];
            let src_y = src_corners[2 * i + 1];
            if !is_eligible_point(src_x, src_y, width, height) {
                continue;
            }
            let off = patch_offset(src_x, src_y, src_stride);
            let (mean, one_over_stddev, ok) = compute_mean_stddev_patch(&src[off..], src_stride);
            if ok {
                src_point_info.push(PointInfo {
                    x: src_x,
                    y: src_y,
                    mean,
                    one_over_stddev,
                    best_match_idx: 0,
                    best_match_corr: THRESHOLD_NCC,
                });
            }
        }
        if src_point_info.is_empty() {
            return;
        }

        for j in 0..num_ref_corners {
            let ref_x = ref_corners[2 * j];
            let ref_y = ref_corners[2 * j + 1];
            if !is_eligible_point(ref_x, ref_y, width, height) {
                continue;
            }
            let off = patch_offset(ref_x, ref_y, ref_stride);
            let (mean, one_over_stddev, ok) =
                compute_mean_stddev_patch(&ref_img[off..], ref_stride);
            if ok {
                ref_point_info.push(PointInfo {
                    x: ref_x,
                    y: ref_y,
                    mean,
                    one_over_stddev,
                    best_match_idx: 0,
                    best_match_corr: THRESHOLD_NCC,
                });
            }
        }
        if ref_point_info.is_empty() {
            return;
        }

        for (i, src_point) in src_point_info.iter_mut().enumerate() {
            let src_off = patch_offset(src_point.x, src_point.y, src_stride);
            for (j, ref_point) in ref_point_info.iter_mut().enumerate() {
                if !is_eligible_distance(
                    src_point.x,
                    src_point.y,
                    ref_point.x,
                    ref_point.y,
                    width,
                    height,
                ) {
                    continue;
                }
                let ref_off = patch_offset(ref_point.x, ref_point.y, ref_stride);
                let corr = compute_correlation_patch(
                    &src[src_off..],
                    src_stride,
                    src_point.mean,
                    src_point.one_over_stddev,
                    &ref_img[ref_off..],
                    ref_stride,
                    ref_point.mean,
                    ref_point.one_over_stddev,
                );
                if corr > src_point.best_match_corr {
                    src_point.best_match_idx = j as i32;
                    src_point.best_match_corr = corr;
                }
                if corr > ref_point.best_match_corr {
                    ref_point.best_match_idx = i as i32;
                    ref_point.best_match_corr = corr;
                }
            }
        }

        for (i, point) in src_point_info.iter().enumerate() {
            if point.best_match_corr < THRESHOLD_NCC {
                continue;
            }
            let match_point = &ref_point_info[point.best_match_idx as usize];
            if match_point.best_match_idx == i as i32 {
                let sx = point.x;
                let sy = point.y;
                let rx = match_point.x;
                let ry = match_point.y;
                let mut u = (rx - sx) as f64;
                let mut v = (ry - sy) as f64;
                let patch_tl_x = sx - DISFLOW_PATCH_CENTER;
                let patch_tl_y = sy - DISFLOW_PATCH_CENTER;
                refine_flow(patch_tl_x, patch_tl_y, &mut u, &mut v);
                correspondences.push(Correspondence {
                    x: sx as f64,
                    y: sy as f64,
                    rx: sx as f64 + u,
                    ry: sy as f64 + v,
                });
            }
        }
    }

    #[inline]
    pub(super) fn patch_window_len(stride: i32) -> (usize, usize) {
        let s = stride as usize;
        (s, (MATCH_SZ_U - 1) * s + MATCH_SZ_U)
    }

    #[inline]
    pub(super) fn patch_base_offset(x: i32, y: i32, stride: i32) -> isize {
        ((y - MATCH_SZ_BY2) * stride + (x - MATCH_SZ_BY2)) as isize
    }

    pub(super) fn prepare_feature_match_layers(
        src_layer0: &crate::types::PyramidLayer,
        ref_layer0: &crate::types::PyramidLayer,
        num_src: usize,
        mem_alloc_failed: &mut bool,
    ) -> Option<(Vec<Correspondence>, usize, usize)> {
        crate::platform::c_assert!(
            ref_layer0.width == src_layer0.width,
            c"ref_pyramid->layers[0].width == src_width",
            c"upstream/aom/aom_dsp/flow_estimation/corner_match.c",
            289,
            c"av1_compute_global_motion_feature_match"
        );
        crate::platform::c_assert!(
            ref_layer0.height == src_layer0.height,
            c"ref_pyramid->layers[0].height == src_height",
            c"upstream/aom/aom_dsp/flow_estimation/corner_match.c",
            290,
            c"av1_compute_global_motion_feature_match"
        );
        if crate::platform::faults::fails() {
            *mem_alloc_failed = true;
            return None;
        }
        let mut correspondences = Vec::new();
        if correspondences.try_reserve_exact(num_src).is_err() {
            *mem_alloc_failed = true;
            return None;
        }
        let (w, h) = (src_layer0.width as usize, src_layer0.height as usize);
        let has_area = src_layer0.width > 2 * MATCH_SZ_BY2 && src_layer0.height > 2 * MATCH_SZ_BY2;
        let src_len = if has_area {
            h * src_layer0.stride as usize + w + 1
        } else {
            0
        };
        let ref_len = if has_area {
            h * ref_layer0.stride as usize + w + 1
        } else {
            0
        };
        Some((correspondences, src_len, ref_len))
    }
    pub(super) fn run_feature_match<F>(
        sl: &crate::types::PyramidLayer,
        rl: &crate::types::PyramidLayer,
        s_p: &[u8],
        s_xy: &[i32],
        r_p: &[u8],
        r_xy: &[i32],
        cs: &mut Vec<Correspondence>,
        flow: F,
    ) where
        F: FnMut(i32, i32, &mut f64, &mut f64),
    {
        determine_correspondence(
            s_p,
            s_xy,
            s_xy.len() / 2,
            r_p,
            r_xy,
            r_xy.len() / 2,
            sl.width,
            sl.height,
            sl.stride as usize,
            rl.stride as usize,
            cs,
            flow,
        );
    }
}

use ::core::slice::from_raw_parts as sl;

// SAFETY: caller guarantees `frame` is readable over the `MATCH_SZ x MATCH_SZ`
// window centered at `(x, y)` with non-negative `stride`, and `mean` and
// `one_over_stddev` are valid for writes.
pub unsafe extern "C-unwind" fn aom_compute_mean_stddev_c(
    f: *const u8,
    st: i32,
    x: i32,
    y: i32,
    mean: *mut f64,
    inv_sd: *mut f64,
) -> bool {
    let (s, len) = core::patch_window_len(st);
    let p = sl(f.offset(core::patch_base_offset(x, y, st)), len);
    let (m, isd, ok) = core::compute_mean_stddev_patch(p, s);
    *mean = m;
    *inv_sd = isd;
    ok
}

// SAFETY: caller guarantees `frame1` and `frame2` are readable over their
// respective `MATCH_SZ x MATCH_SZ` windows centered at `(x1, y1)` and
// `(x2, y2)` with non-negative strides `stride1` and `stride2`.
pub unsafe extern "C-unwind" fn aom_compute_correlation_c(
    f1: *const u8,
    s1: i32,
    x1: i32,
    y1: i32,
    m1: f64,
    is1: f64,
    f2: *const u8,
    s2: i32,
    x2: i32,
    y2: i32,
    m2: f64,
    is2: f64,
) -> f64 {
    let ((u1, l1), (u2, l2)) = (core::patch_window_len(s1), core::patch_window_len(s2));
    let p1 = sl(f1.offset(core::patch_base_offset(x1, y1, s1)), l1);
    let p2 = sl(f2.offset(core::patch_base_offset(x2, y2, s2)), l2);
    core::compute_correlation_patch(p1, u1, m1, is1, p2, u2, m2, is2)
}

// SAFETY: caller guarantees `src` and `ref_0` point to valid
// `YV12_BUFFER_CONFIG` buffers with allocated pyramids and corner lists,
// `src_layer0.buffer` and `ref_layer0.buffer` each have at least 1 sample of
// initialized right and bottom border (matching libaom's `YV12_BUFFER_CONFIG`
// frame border contract, since `MATCH_SZ = 16` with `MATCH_SZ_BY2 = 7` reads
// up to row `height` and column `width` for corners at `(width - 8, height - 8)`),
// `motion_models` points to `num_motion_models` writable `MotionModel` entries,
// and `mem_alloc_failed` is valid for writes. Shared pyramid/corner reads avoid
// forming `&mut` references to shared structs.
pub unsafe extern "C-unwind" fn av1_compute_global_motion_feature_match(
    ty: TransformationType,
    src: *mut YV12_BUFFER_CONFIG,
    ref_0: *mut YV12_BUFFER_CONFIG,
    bd: i32,
    dl: i32,
    mm: *mut MotionModel,
    nm: i32,
    oom: *mut bool,
) -> bool {
    let (sp, sc, rp, rc) = (
        (*src).y_pyramid,
        (*src).corners,
        (*ref_0).y_pyramid,
        (*ref_0).corners,
    );
    let ok = aom_compute_pyramid(src, bd, 1, sp) >= 0 && av1_compute_corner_list(src, bd, dl, sc);
    // Preserve upstream libaom's exact call (passing `src` for `ref_corners`,
    // matching `upstream/aom/aom_dsp/flow_estimation/corner_match.c:278`).
    let ok = ok
        && aom_compute_pyramid(ref_0, bd, 1, rp) >= 0
        && av1_compute_corner_list(src, bd, dl, rc);
    if !ok {
        *oom = true;
        return false;
    }
    let (s0, r0) = (*(*sp).layers, *(*rp).layers);
    let (ns, nr) = (
        (*sc).num_corners.max(0) as usize,
        (*rc).num_corners.max(0) as usize,
    );
    let Some((mut cs, sn, rn)) = core::prepare_feature_match_layers(&s0, &r0, ns, &mut *oom) else {
        return false;
    };
    let (s_p, r_p) = (sl(s0.buffer, sn), sl(r0.buffer, rn));
    let (s_xy, r_xy) = (
        sl((&raw const (*sc).corners).cast(), 2 * ns),
        sl((&raw const (*rc).corners).cast(), 2 * nr),
    );
    let flow = |px, py, u: &mut f64, v: &mut f64| {
        aom_compute_flow_at_point_c(
            s0.buffer, r0.buffer, px, py, s0.width, s0.height, s0.stride, u, v,
        )
    };
    core::run_feature_match(&s0, &r0, s_p, s_xy, r_p, r_xy, &mut cs, flow);
    ransac(cs.as_ptr(), cs.len() as i32, ty, mm, nm, oom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_stddev_and_correlation_self_match_is_one() {
        const W: i32 = 32;
        const H: i32 = 32;
        let mut frame = vec![0u8; (W * H) as usize];
        for y in 0..H {
            for x in 0..W {
                frame[(y * W + x) as usize] = ((x * 17 + y * 29) & 0xff) as u8;
            }
        }
        let mut mean = 0.0f64;
        let mut inv_sd = 0.0f64;
        // SAFETY: (16, 16) has a full 16x16 window inside the 32x32 buffer.
        unsafe {
            let ok = aom_compute_mean_stddev_c(
                frame.as_ptr(),
                W,
                16,
                16,
                &raw mut mean,
                &raw mut inv_sd,
            );
            assert!(ok);
            let corr = aom_compute_correlation_c(
                frame.as_ptr(),
                W,
                16,
                16,
                mean,
                inv_sd,
                frame.as_ptr(),
                W,
                16,
                16,
                mean,
                inv_sd,
            );
            assert!((corr - 1.0).abs() < 1e-12);
        }

        // Flat patch fails MIN_FEATURE_VARIANCE check.
        let flat = vec![100u8; (W * H) as usize];
        // SAFETY: valid 32x32 buffer.
        unsafe {
            let ok =
                aom_compute_mean_stddev_c(flat.as_ptr(), W, 16, 16, &raw mut mean, &raw mut inv_sd);
            assert!(!ok);
            assert_eq!(inv_sd, 0.0);
        }
    }

    #[test]
    fn determine_correspondence_handles_bottom_right_edge_corner_in_border() {
        // Corner at (W - 8, H - 8) is eligible (`x + 7 < W`, `y + 7 < H`) and
        // reads through row `H` and column `W` (1 sample into the bottom/right
        // frame border, matching upstream libaom).
        const W: i32 = 32;
        const H: i32 = 32;
        const STRIDE: usize = 40;
        let len = (H as usize) * STRIDE + (W as usize) + 1;
        let mut src = vec![0u8; len];
        for y in 0..=(H as usize) {
            for x in 0..=(W as usize) {
                if y * STRIDE + x < len {
                    src[y * STRIDE + x] = ((x * 23 + y * 41) & 0xff) as u8;
                }
            }
        }
        let ref_img = src.clone();
        let corners = [W - 8, H - 8];
        let mut correspondences = Vec::new();
        core::determine_correspondence(
            &src,
            &corners,
            1,
            &ref_img,
            &corners,
            1,
            W,
            H,
            STRIDE,
            STRIDE,
            &mut correspondences,
            |_tl_x, _tl_y, _u, _v| {},
        );
        assert_eq!(correspondences.len(), 1);
        assert_eq!(correspondences[0].x, (W - 8) as f64);
        assert_eq!(correspondences[0].y, (H - 8) as f64);
    }

    #[test]
    fn feature_match_computes_ref_corners_from_src_matching_upstream_c() {
        use crate::aom_dsp::flow_estimation::corner_detect::{
            av1_alloc_corner_list, av1_free_corner_list,
        };
        use crate::aom_dsp::pyramid::{aom_alloc_pyramid, aom_free_pyramid};

        const W: i32 = 32;
        const H: i32 = 32;
        const BORDER: usize = 16;
        const STRIDE: usize = W as usize + 2 * BORDER;

        // `src` has a bright gradient square that produces FAST-9 corners;
        // `ref_0` is completely flat (0 corners of its own).
        let mut src_buf = vec![10u8; (H as usize + 2 * BORDER) * STRIDE];
        for y in 12..22 {
            for x in 12..22 {
                src_buf[(BORDER + y) * STRIDE + (BORDER + x)] =
                    (200 + (x - 12) * 3 + (y - 12) * 2) as u8;
            }
        }
        let mut ref_buf = vec![128u8; (H as usize + 2 * BORDER) * STRIDE];

        // SAFETY: zeroed `YV12_BUFFER_CONFIG` and `MotionModel` are valid for
        // the fields populated below; pyramids and corner lists are freed before
        // returning.
        unsafe {
            let mut src_cfg: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            src_cfg.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = W;
            src_cfg.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = H;
            src_cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = STRIDE as i32;
            src_cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer =
                src_buf.as_mut_ptr().add(BORDER * STRIDE + BORDER);
            src_cfg.y_pyramid = aom_alloc_pyramid(W, H, false);
            src_cfg.corners = av1_alloc_corner_list();

            let mut ref_cfg: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            ref_cfg.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = W;
            ref_cfg.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = H;
            ref_cfg.c2rust_unnamed_3.c2rust_unnamed.y_stride = STRIDE as i32;
            ref_cfg.c2rust_unnamed_4.c2rust_unnamed.y_buffer =
                ref_buf.as_mut_ptr().add(BORDER * STRIDE + BORDER);
            ref_cfg.y_pyramid = aom_alloc_pyramid(W, H, false);
            ref_cfg.corners = av1_alloc_corner_list();

            let mut inliers = vec![0i32; 2 * MAX_CORNERS as usize];
            let mut model = MotionModel {
                params: [0.0; 6],
                inliers: inliers.as_mut_ptr(),
                num_inliers: 0,
            };
            let mut oom = false;
            let _ = av1_compute_global_motion_feature_match(
                ROTZOOM as TransformationType,
                &raw mut src_cfg,
                &raw mut ref_cfg,
                8,
                0,
                &raw mut model,
                1,
                &raw mut oom,
            );
            assert!(!oom);
            let src_n = (*src_cfg.corners).num_corners;
            let ref_n = (*ref_cfg.corners).num_corners;
            assert!(src_n > 0, "src must produce corners");
            // Upstream `corner_match.c:278` passes `src` when computing
            // `ref_corners`, so `ref_cfg.corners` receives `src`'s corners even
            // though `ref_buf` is flat.
            assert_eq!(ref_n, src_n);
            assert_eq!(
                sl(
                    (&raw const (*ref_cfg.corners).corners).cast::<i32>(),
                    (2 * ref_n) as usize
                ),
                sl(
                    (&raw const (*src_cfg.corners).corners).cast::<i32>(),
                    (2 * src_n) as usize
                )
            );

            aom_free_pyramid(src_cfg.y_pyramid);
            av1_free_corner_list(src_cfg.corners);
            aom_free_pyramid(ref_cfg.y_pyramid);
            av1_free_corner_list(ref_cfg.corners);
        }
    }
}
