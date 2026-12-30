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

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::convolve::get_conv_params;
use crate::av1::common::warped_motion::{av1_get_shear_params, highbd_warp_plane, warp_plane};
use crate::platform::{c_assert, Aligned32};
use crate::types::*;

pub const ERRORADV_BORDER: i32 = 0;
pub const FEAT_COUNT_TR: i32 = 3;
pub const SEG_COUNT_TR: i32 = 48;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::types::*;

    use super::{FEAT_COUNT_TR, SEG_COUNT_TR};

    const ERRORADV_PROD_TR: f64 = 20000.0;
    const ERRORADV_EARLY_TR: f64 = 0.70;
    const MAX_TRANS_MODEL_PARAMS: [usize; 4] = [0, 2, 4, 6];

    #[inline]
    pub(super) fn get_wmtype(wmmat: &[i32; 6]) -> TransformationType {
        if wmmat[5] == (1 << WARPEDMODEL_PREC_BITS)
            && wmmat[4] == 0
            && wmmat[2] == (1 << WARPEDMODEL_PREC_BITS)
            && wmmat[3] == 0
        {
            return if wmmat[1] == 0 && wmmat[0] == 0 {
                IDENTITY as TransformationType
            } else {
                TRANSLATION as TransformationType
            };
        }
        if wmmat[2] == wmmat[5] && wmmat[3] == -wmmat[4] {
            ROTZOOM as TransformationType
        } else {
            AFFINE as TransformationType
        }
    }

    #[inline]
    pub(super) fn is_enough_erroradvantage(
        best_erroradvantage: f64,
        params_cost: i32,
        gm_erroradv_tr: f64,
    ) -> i32 {
        i32::from(
            best_erroradvantage < gm_erroradv_tr
                && (best_erroradvantage * (params_cost as f64)) < ERRORADV_PROD_TR,
        )
    }

    #[inline]
    pub(super) fn convert_to_params(params: &[f64; 6]) -> [i32; 6] {
        let mut model = [0i32; 6];
        model[0] = (params[0] * ((1 << GM_TRANS_PREC_BITS) as f64) + 0.5).floor() as i32;
        model[1] = (params[1] * ((1 << GM_TRANS_PREC_BITS) as f64) + 0.5).floor() as i32;
        model[0] = clamp(model[0], -GM_TRANS_MAX, GM_TRANS_MAX) * GM_TRANS_DECODE_FACTOR;
        model[1] = clamp(model[1], -GM_TRANS_MAX, GM_TRANS_MAX) * GM_TRANS_DECODE_FACTOR;

        for i in 2..6 {
            let diag_value = if i == 2 || i == 5 {
                1 << GM_ALPHA_PREC_BITS
            } else {
                0
            };
            let raw = (params[i] * ((1 << GM_ALPHA_PREC_BITS) as f64) + 0.5).floor() as i32;
            let clamped = clamp(raw - diag_value, -GM_ALPHA_MAX, GM_ALPHA_MAX);
            model[i] = (clamped + diag_value) * GM_ALPHA_DECODE_FACTOR;
        }
        model
    }

    #[inline]
    pub(super) fn add_param_offset(param_index: usize, mut param_value: i32, offset: i32) -> i32 {
        const SCALE_VALS: [i32; 2] = [GM_TRANS_PREC_DIFF, GM_ALPHA_PREC_DIFF];
        const CLAMP_VALS: [i32; 2] = [GM_TRANS_MAX, GM_ALPHA_MAX];
        let param_type = usize::from(param_index >= 2);
        let is_one_centered = i32::from(param_index == 2 || param_index == 5);
        param_value =
            (param_value - (is_one_centered << WARPEDMODEL_PREC_BITS)) >> SCALE_VALS[param_type];
        param_value += offset;
        param_value = clamp(param_value, -CLAMP_VALS[param_type], CLAMP_VALS[param_type]);
        param_value *= 1 << SCALE_VALS[param_type];
        param_value + (is_one_centered << WARPEDMODEL_PREC_BITS)
    }

    #[inline]
    pub(super) fn force_wmtype(wm: &mut WarpedMotionParams, wmtype: TransformationType) {
        match u32::from(wmtype) {
            IDENTITY => {
                wm.wmmat[0] = 0;
                wm.wmmat[1] = 0;
                wm.wmmat[2] = 1 << WARPEDMODEL_PREC_BITS;
                wm.wmmat[3] = 0;
                wm.wmmat[4] = -wm.wmmat[3];
                wm.wmmat[5] = wm.wmmat[2];
            }
            TRANSLATION => {
                wm.wmmat[2] = 1 << WARPEDMODEL_PREC_BITS;
                wm.wmmat[3] = 0;
                wm.wmmat[4] = -wm.wmmat[3];
                wm.wmmat[5] = wm.wmmat[2];
            }
            ROTZOOM => {
                wm.wmmat[4] = -wm.wmmat[3];
                wm.wmmat[5] = wm.wmmat[2];
            }
            AFFINE => {}
            _ => unreachable!("invalid TransformationType in force_wmtype"),
        }
        wm.wmtype = wmtype;
    }

    #[inline(always)]
    pub(super) fn block_sad_u8(
        ref_buf: &[u8],
        ref_stride: usize,
        dst_buf: &[u8],
        dst_stride: usize,
        width: usize,
        height: usize,
    ) -> i32 {
        let mut sad = 0i32;
        for i in 0..height {
            let r_row = &ref_buf[i * ref_stride..i * ref_stride + width];
            let d_row = &dst_buf[i * dst_stride..i * dst_stride + width];
            for j in 0..width {
                sad += (i32::from(d_row[j]) - i32::from(r_row[j])).abs();
            }
        }
        sad
    }

    #[inline(always)]
    pub(super) fn block_sad_u16(
        ref_buf: &[u16],
        ref_stride: usize,
        dst_buf: &[u16],
        dst_stride: usize,
        width: usize,
        height: usize,
    ) -> i32 {
        let mut sad = 0i32;
        for i in 0..height {
            let r_row = &ref_buf[i * ref_stride..i * ref_stride + width];
            let d_row = &dst_buf[i * dst_stride..i * dst_stride + width];
            for j in 0..width {
                sad += (i32::from(d_row[j]) - i32::from(r_row[j])).abs();
            }
        }
        sad
    }

    pub(super) fn segmented_frame_error_u8(
        ref_buf: &[u8],
        ref_stride: usize,
        dst_buf: &[u8],
        dst_stride: usize,
        p_width: usize,
        p_height: usize,
        segment_map: &[u8],
        segment_map_stride: usize,
    ) -> i64 {
        let block = WARP_ERROR_BLOCK as usize;
        let block_log = WARP_ERROR_BLOCK_LOG as usize;
        let error_bsize_w = p_width.min(block);
        let error_bsize_h = p_height.min(block);
        let mut sum_error = 0i64;
        let mut i = 0usize;
        while i < p_height {
            let seg_y = i >> block_log;
            let mut j = 0usize;
            while j < p_width {
                let seg_x = j >> block_log;
                if segment_map[seg_y * segment_map_stride + seg_x] != 0 {
                    let patch_w = error_bsize_w.min(p_width - j);
                    let patch_h = error_bsize_h.min(p_height - i);
                    sum_error += i64::from(block_sad_u8(
                        &ref_buf[i * ref_stride + j..],
                        ref_stride,
                        &dst_buf[i * dst_stride + j..],
                        dst_stride,
                        patch_w,
                        patch_h,
                    ));
                }
                j += block;
            }
            i += block;
        }
        sum_error
    }

    pub(super) fn segmented_frame_error_u16(
        ref_buf: &[u16],
        ref_stride: usize,
        dst_buf: &[u16],
        dst_stride: usize,
        p_width: usize,
        p_height: usize,
        segment_map: &[u8],
        segment_map_stride: usize,
    ) -> i64 {
        let block = WARP_ERROR_BLOCK as usize;
        let block_log = WARP_ERROR_BLOCK_LOG as usize;
        let error_bsize_w = p_width.min(block);
        let error_bsize_h = p_height.min(block);
        let mut sum_error = 0i64;
        let mut i = 0usize;
        while i < p_height {
            let seg_y = i >> block_log;
            let mut j = 0usize;
            while j < p_width {
                let seg_x = j >> block_log;
                if segment_map[seg_y * segment_map_stride + seg_x] != 0 {
                    let patch_w = error_bsize_w.min(p_width - j);
                    let patch_h = error_bsize_h.min(p_height - i);
                    sum_error += i64::from(block_sad_u16(
                        &ref_buf[i * ref_stride + j..],
                        ref_stride,
                        &dst_buf[i * dst_stride + j..],
                        dst_stride,
                        patch_w,
                        patch_h,
                    ));
                }
                j += block;
            }
            i += block;
        }
        sum_error
    }

    pub(super) fn refine_integerized_param<F>(
        wm: &mut WarpedMotionParams,
        wmtype: TransformationType,
        n_refinements: i32,
        ref_frame_error: i64,
        gm_erroradv_tr: f64,
        mut eval_warp_error: F,
    ) -> (i64, bool)
    where
        F: FnMut(&mut WarpedMotionParams, i64) -> i64,
    {
        let n_params = MAX_TRANS_MODEL_PARAMS[wmtype as usize];
        force_wmtype(wm, wmtype);
        wm.wmtype = get_wmtype(&wm.wmmat);

        if n_refinements == 0 {
            let selection_threshold =
                ((ref_frame_error as f64) * gm_erroradv_tr).round_ties_even() as i64;
            return (eval_warp_error(wm, selection_threshold), false);
        }

        let selection_threshold =
            ((ref_frame_error as f64) * ERRORADV_EARLY_TR).round_ties_even() as i64;
        let mut best_error = eval_warp_error(wm, selection_threshold);
        if best_error > selection_threshold {
            return (i64::MAX, false);
        }

        let mut step = 1i32 << (n_refinements - 1);
        for _ in 0..n_refinements {
            for p in 0..n_params {
                let mut step_dir = 0i32;
                let curr_param = wm.wmmat[p];
                let mut best_param = curr_param;

                wm.wmmat[p] = add_param_offset(p, curr_param, -step);
                force_wmtype(wm, wmtype);
                let step_error = eval_warp_error(wm, best_error);
                if step_error < best_error {
                    best_error = step_error;
                    best_param = wm.wmmat[p];
                    step_dir = -1;
                }

                wm.wmmat[p] = add_param_offset(p, curr_param, step);
                force_wmtype(wm, wmtype);
                let step_error = eval_warp_error(wm, best_error);
                if step_error < best_error {
                    best_error = step_error;
                    best_param = wm.wmmat[p];
                    step_dir = 1;
                }

                while step_dir != 0 {
                    wm.wmmat[p] = add_param_offset(p, best_param, step * step_dir);
                    force_wmtype(wm, wmtype);
                    let step_error = eval_warp_error(wm, best_error);
                    if step_error < best_error {
                        best_error = step_error;
                        best_param = wm.wmmat[p];
                    } else {
                        step_dir = 0;
                    }
                }

                wm.wmmat[p] = best_param;
                force_wmtype(wm, wmtype);
            }
            step >>= 1;
        }

        wm.wmtype = get_wmtype(&wm.wmmat);
        (best_error, true)
    }

    pub(super) fn compute_feature_segmentation_map(
        segment_map: &mut [u8],
        width: usize,
        height: usize,
        inliers: &[i32],
    ) {
        let len = width * height;
        let map = &mut segment_map[..len];
        map.fill(0);

        let block_log = WARP_ERROR_BLOCK_LOG as usize;
        for pair in inliers.chunks_exact(2) {
            let seg_x = (pair[0] >> block_log) as usize;
            let seg_y = (pair[1] >> block_log) as usize;
            map[seg_y * width + seg_x] = map[seg_y * width + seg_x].wrapping_add(1);
        }

        let mut seg_count = 0i32;
        for slot in map.iter_mut() {
            let keep = u8::from(i32::from(*slot) >= FEAT_COUNT_TR);
            *slot = keep;
            seg_count += i32::from(keep);
        }

        if seg_count < SEG_COUNT_TR {
            map.fill(1);
        }
    }
}

pub extern "C-unwind" fn av1_is_enough_erroradvantage(
    best_erroradvantage: f64,
    params_cost: i32,
    gm_erroradv_tr: f64,
) -> i32 {
    core::is_enough_erroradvantage(best_erroradvantage, params_cost, gm_erroradv_tr)
}

// SAFETY: caller guarantees `params` points to 6 initialized `f64` values and
// `model` points to writable `WarpedMotionParams` storage (`wmmat`, `wmtype`,
// and `invalid` are written without reading any potentially uninitialized fields).
pub unsafe extern "C-unwind" fn av1_convert_model_to_params(
    params: *const f64,
    model: *mut WarpedMotionParams,
) {
    let params_arr = &*params.cast::<[f64; 6]>();
    let wmmat = core::convert_to_params(params_arr);
    let wmtype = core::get_wmtype(&wmmat);
    (&raw mut (*model).wmmat).write(wmmat);
    (&raw mut (*model).wmtype).write(wmtype);
    (&raw mut (*model).invalid).write(0);
}

// SAFETY: caller guarantees `ref_0` and `dst` point to readable `p_height` rows
// of `p_width` samples at `ref_stride` and `dst_stride` (`u8` when `use_hbd == 0`,
// `CONVERT_TO_BYTEPTR`-encoded `u16` when `use_hbd != 0`), and `segment_map`
// covers `((p_height - 1) >> 5) * segment_map_stride + ((p_width - 1) >> 5) + 1`
// initialized `u8` entries when `p_width > 0 && p_height > 0`.
pub unsafe extern "C-unwind" fn av1_segmented_frame_error(
    use_hbd: i32,
    _bd: i32,
    ref_0: *const u8,
    ref_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    p_width: i32,
    p_height: i32,
    segment_map: *mut u8,
    segment_map_stride: i32,
) -> i64 {
    if p_width <= 0 || p_height <= 0 {
        return 0;
    }
    let pw = p_width as usize;
    let ph = p_height as usize;
    let r_stride = ref_stride as usize;
    let d_stride = dst_stride as usize;
    let seg_stride = segment_map_stride as usize;
    let seg_rows = ((ph - 1) >> (WARP_ERROR_BLOCK_LOG as usize)) + 1;
    let seg_cols = ((pw - 1) >> (WARP_ERROR_BLOCK_LOG as usize)) + 1;
    let seg_len = (seg_rows - 1) * seg_stride + seg_cols;
    let seg_slice = ::core::slice::from_raw_parts(segment_map, seg_len);
    let r_len = (ph - 1) * r_stride + pw;
    let d_len = (ph - 1) * d_stride + pw;

    if use_hbd != 0 {
        let ref16 = ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(ref_0) as *const u16, r_len);
        let dst16 = ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(dst) as *const u16, d_len);
        core::segmented_frame_error_u16(
            ref16, r_stride, dst16, d_stride, pw, ph, seg_slice, seg_stride,
        )
    } else {
        let ref8 = ::core::slice::from_raw_parts(ref_0, r_len);
        let dst8 = ::core::slice::from_raw_parts(dst, d_len);
        core::segmented_frame_error_u8(
            ref8, r_stride, dst8, d_stride, pw, ph, seg_slice, seg_stride,
        )
    }
}

// SAFETY: caller guarantees `wm` is initialized, `ref_0` and `dst` cover the
// declared reference and destination dimensions at `r_stride`/`d_stride`
// (`CONVERT_TO_BYTEPTR`-encoded when `use_hbd != 0`), and `segment_map` covers
// the block grid at `segment_map_stride`.
unsafe fn eval_warp_error(
    wm: &mut WarpedMotionParams,
    use_hbd: i32,
    bd: i32,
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
    best_error: i64,
    segment_map: *const u8,
    segment_map_stride: i32,
) -> i64 {
    if av1_get_shear_params(wm) == 0 {
        return i64::MAX;
    }
    let error_bsize_w = p_width.min(WARP_ERROR_BLOCK);
    let error_bsize_h = p_height.min(WARP_ERROR_BLOCK);
    let mut gm_sumerr = 0i64;

    if use_hbd != 0 {
        let ref16 = CONVERT_TO_SHORTPTR(ref_0) as *const u16;
        let dst16 = CONVERT_TO_SHORTPTR(dst) as *const u16;
        let mut tmp = Aligned32([0u16; 1024]);
        let mut conv_params = get_conv_params(0, 0, bd);
        conv_params.use_dist_wtd_comp_avg = 0;

        let mut i = p_row;
        while i < p_row + p_height {
            let mut j = p_col;
            while j < p_col + p_width {
                let seg_x = j >> WARP_ERROR_BLOCK_LOG;
                let seg_y = i >> WARP_ERROR_BLOCK_LOG;
                if *segment_map.offset((seg_y * segment_map_stride + seg_x) as isize) != 0 {
                    let warp_w = error_bsize_w.min(p_col + ref_width - j);
                    let warp_h = error_bsize_h.min(p_row + ref_height - i);
                    highbd_warp_plane(
                        wm,
                        ref16,
                        ref_width,
                        ref_height,
                        ref_stride,
                        tmp.0.as_mut_ptr(),
                        j,
                        i,
                        warp_w,
                        warp_h,
                        WARP_ERROR_BLOCK,
                        0,
                        0,
                        bd,
                        &raw mut conv_params,
                    );
                    if warp_w > 0 && warp_h > 0 {
                        let d_stride = dst_stride as usize;
                        let w = warp_w as usize;
                        let h = warp_h as usize;
                        let dst_patch = ::core::slice::from_raw_parts(
                            dst16.offset((i * dst_stride + j) as isize),
                            (h - 1) * d_stride + w,
                        );
                        gm_sumerr += i64::from(core::block_sad_u16(
                            &tmp.0,
                            WARP_ERROR_BLOCK as usize,
                            dst_patch,
                            d_stride,
                            w,
                            h,
                        ));
                    }
                    if gm_sumerr > best_error {
                        return i64::MAX;
                    }
                }
                j += WARP_ERROR_BLOCK;
            }
            i += WARP_ERROR_BLOCK;
        }
    } else {
        let mut tmp = Aligned32([0u8; 1024]);
        let mut conv_params = get_conv_params(0, 0, 8);
        conv_params.use_dist_wtd_comp_avg = 0;

        let mut i = p_row;
        while i < p_row + p_height {
            let mut j = p_col;
            while j < p_col + p_width {
                let seg_x = j >> WARP_ERROR_BLOCK_LOG;
                let seg_y = i >> WARP_ERROR_BLOCK_LOG;
                if *segment_map.offset((seg_y * segment_map_stride + seg_x) as isize) != 0 {
                    let warp_w = error_bsize_w.min(p_col + ref_width - j);
                    let warp_h = error_bsize_h.min(p_row + ref_height - i);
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
                        0,
                        0,
                        &raw mut conv_params,
                    );
                    if warp_w > 0 && warp_h > 0 {
                        let d_stride = dst_stride as usize;
                        let w = warp_w as usize;
                        let h = warp_h as usize;
                        let dst_patch = ::core::slice::from_raw_parts(
                            dst.offset((i * dst_stride + j) as isize),
                            (h - 1) * d_stride + w,
                        );
                        gm_sumerr += i64::from(core::block_sad_u8(
                            &tmp.0,
                            WARP_ERROR_BLOCK as usize,
                            dst_patch,
                            d_stride,
                            w,
                            h,
                        ));
                    }
                    if gm_sumerr > best_error {
                        return i64::MAX;
                    }
                }
                j += WARP_ERROR_BLOCK;
            }
            i += WARP_ERROR_BLOCK;
        }
    }

    gm_sumerr
}

// SAFETY: caller guarantees `wm` points to an initialized `WarpedMotionParams`,
// `ref_0` and `dst` cover the declared frame planes (`CONVERT_TO_BYTEPTR`-encoded
// when `use_hbd != 0`), and `segment_map` covers the active block grid at
// `segment_map_stride`.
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
    let border = ERRORADV_BORDER;
    let dst_shifted = dst
        .offset((border * d_stride) as isize)
        .offset(border as isize);
    let p_width = d_width - 2 * border;
    let p_height = d_height - 2 * border;
    let wm_ref = &mut *wm;

    let (best_error, need_shear_check) = core::refine_integerized_param(
        wm_ref,
        wmtype,
        n_refinements,
        ref_frame_error,
        gm_erroradv_tr,
        |cand, thresh| {
            eval_warp_error(
                cand,
                use_hbd,
                bd,
                ref_0,
                r_width,
                r_height,
                r_stride,
                dst_shifted,
                d_stride,
                border,
                border,
                p_width,
                p_height,
                thresh,
                segment_map,
                segment_map_stride,
            )
        },
    );

    if need_shear_check && av1_get_shear_params(wm_ref) == 0 {
        c_assert!(
            false,
            c"0",
            c"upstream/aom/av1/encoder/global_motion.c",
            476,
            c"av1_refine_integerized_param"
        );
    }
    best_error
}

// SAFETY: caller guarantees `width >= 0`, `height >= 0`, `segment_map` points
// to `width * height` writable (possibly uninitialized) `u8` entries, and when
// `num_inliers > 0`, `inliers` points to `2 * num_inliers` initialized `i32`
// coordinates within the `[0, width << 5) x [0, height << 5)` frame bounds.
pub unsafe extern "C-unwind" fn av1_compute_feature_segmentation_map(
    segment_map: *mut u8,
    width: i32,
    height: i32,
    inliers: *mut i32,
    num_inliers: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let len = w * h;
    // Zero-initialize before slicing so uninitialized `aom_malloc` storage is
    // sound under `-Zmiri-recursive-validation`.
    segment_map.write_bytes(0, len);
    let seg_slice = ::core::slice::from_raw_parts_mut(segment_map, len);
    let inlier_slice = if num_inliers > 0 {
        ::core::slice::from_raw_parts(inliers, (num_inliers as usize) * 2)
    } else {
        &[]
    };
    core::compute_feature_segmentation_map(seg_slice, w, h, inlier_slice);
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn convert_model_to_params_handles_uninit_and_classifies_types() {
        let params_id = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
        let mut slot = MaybeUninit::<WarpedMotionParams>::uninit();
        unsafe { av1_convert_model_to_params(params_id.as_ptr(), slot.as_mut_ptr()) };
        let wmmat = unsafe { (&raw const (*slot.as_ptr()).wmmat).read() };
        let wmtype = unsafe { (&raw const (*slot.as_ptr()).wmtype).read() };
        assert_eq!(u32::from(wmtype), IDENTITY);
        assert_eq!(wmmat[0], 0);
        assert_eq!(wmmat[2], 1 << WARPEDMODEL_PREC_BITS);

        let params_rot = [2.0, -3.0, 1.02, 0.05, -0.05, 1.02];
        unsafe { av1_convert_model_to_params(params_rot.as_ptr(), slot.as_mut_ptr()) };
        let wmtype_rot = unsafe { (&raw const (*slot.as_ptr()).wmtype).read() };
        assert_eq!(u32::from(wmtype_rot), ROTZOOM);
    }

    #[test]
    fn feature_segmentation_map_handles_uninit_and_fallback() {
        let w = 4usize;
        let h = 4usize;
        let mut map = [MaybeUninit::<u8>::uninit(); 16];
        let inliers = [0i32, 0, 5, 5, 10, 10];
        unsafe {
            av1_compute_feature_segmentation_map(
                map.as_mut_ptr().cast(),
                w as i32,
                h as i32,
                inliers.as_ptr().cast_mut(),
                3,
            );
        }
        // Only 1 segment >= FEAT_COUNT_TR (< SEG_COUNT_TR = 48), so fallback fills all with 1.
        for cell in &map {
            assert_eq!(unsafe { cell.assume_init() }, 1);
        }
    }

    #[test]
    fn segmented_frame_error_skips_zero_segments() {
        let r = vec![10_u8; 64 * 64];
        let mut d = vec![10_u8; 64 * 64];
        d[0] = 20; // in segment (0, 0)
        d[32 * 64 + 32] = 50; // in segment (1, 1)
        let mut seg = [0_u8, 0, 0, 1]; // only segment (1, 1) active
        let err = unsafe {
            av1_segmented_frame_error(
                0,
                8,
                r.as_ptr(),
                64,
                d.as_mut_ptr(),
                64,
                64,
                64,
                seg.as_mut_ptr(),
                2,
            )
        };
        assert_eq!(err, 40);
    }

    #[test]
    fn erroradvantage_thresholds() {
        assert_eq!(av1_is_enough_erroradvantage(0.5, 1000, 0.65), 1);
        assert_eq!(av1_is_enough_erroradvantage(0.7, 1000, 0.65), 0);
        assert_eq!(av1_is_enough_erroradvantage(0.5, 50_000, 0.65), 0);
    }
}
