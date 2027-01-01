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
            // After a change to a smaller size, the corners of the source can still have the old
            // one. The original also counts those behind the map, but it never reads them back.
            if let Some(count) = map.get_mut(seg_y * width + seg_x) {
                *count = count.wrapping_add(1);
            }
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

    pub(super) struct SegFrameDims {
        pub pw: usize,
        pub ph: usize,
        pub r_stride: usize,
        pub d_stride: usize,
        pub seg_stride: usize,
        pub seg_len: usize,
        pub r_len: usize,
        pub d_len: usize,
    }

    pub(super) fn segmented_frame_dims(
        p_width: i32,
        p_height: i32,
        ref_stride: i32,
        dst_stride: i32,
        segment_map_stride: i32,
    ) -> Option<SegFrameDims> {
        if p_width <= 0 || p_height <= 0 {
            return None;
        }
        let pw = usize::try_from(p_width).expect("p_width > 0");
        let ph = usize::try_from(p_height).expect("p_height > 0");
        let r_stride = usize::try_from(ref_stride).expect("ref_stride >= 0");
        let d_stride = usize::try_from(dst_stride).expect("dst_stride >= 0");
        let seg_stride = usize::try_from(segment_map_stride).expect("seg_stride >= 0");
        let seg_rows = ((ph - 1) >> (WARP_ERROR_BLOCK_LOG as usize)) + 1;
        let seg_cols = ((pw - 1) >> (WARP_ERROR_BLOCK_LOG as usize)) + 1;
        let seg_len = (seg_rows - 1)
            .checked_mul(seg_stride)
            .and_then(|v| v.checked_add(seg_cols))
            .expect("seg_len overflow");
        let r_len = (ph - 1)
            .checked_mul(r_stride)
            .and_then(|v| v.checked_add(pw))
            .expect("r_len overflow");
        let d_len = (ph - 1)
            .checked_mul(d_stride)
            .and_then(|v| v.checked_add(pw))
            .expect("d_len overflow");
        Some(SegFrameDims {
            pw,
            ph,
            r_stride,
            d_stride,
            seg_stride,
            seg_len,
            r_len,
            d_len,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn eval_warp_grid(
        p_col: i32,
        p_row: i32,
        p_width: i32,
        p_height: i32,
        ref_width: i32,
        ref_height: i32,
        best_error: i64,
        seg_map: &[u8],
        seg_stride: i32,
        mut eval_block: impl FnMut(i32, i32, i32, i32) -> i32,
    ) -> i64 {
        let error_bsize_w = p_width.min(WARP_ERROR_BLOCK);
        let error_bsize_h = p_height.min(WARP_ERROR_BLOCK);
        let mut gm_sumerr = 0i64;
        let mut i = p_row;
        while i < p_row + p_height {
            let mut j = p_col;
            while j < p_col + p_width {
                let seg_idx = ((i >> WARP_ERROR_BLOCK_LOG) * seg_stride
                    + (j >> WARP_ERROR_BLOCK_LOG)) as usize;
                if seg_map[seg_idx] != 0 {
                    let warp_w = error_bsize_w.min(p_col + ref_width - j);
                    let warp_h = error_bsize_h.min(p_row + ref_height - i);
                    gm_sumerr += i64::from(eval_block(j, i, warp_w, warp_h));
                    if gm_sumerr > best_error {
                        return i64::MAX;
                    }
                }
                j += WARP_ERROR_BLOCK;
            }
            i += WARP_ERROR_BLOCK;
        }
        gm_sumerr
    }

    pub(super) fn seg_frame_err_u8(r: &[u8], dst: &[u8], seg: &[u8], d: &SegFrameDims) -> i64 {
        segmented_frame_error_u8(
            r,
            d.r_stride,
            dst,
            d.d_stride,
            d.pw,
            d.ph,
            seg,
            d.seg_stride,
        )
    }

    pub(super) fn seg_frame_err_u16(r: &[u16], dst: &[u16], seg: &[u8], d: &SegFrameDims) -> i64 {
        segmented_frame_error_u16(
            r,
            d.r_stride,
            dst,
            d.d_stride,
            d.pw,
            d.ph,
            seg,
            d.seg_stride,
        )
    }

    pub(super) fn eval_warp_grid_u16<'a>(
        s: &super::WarpEvalSpec,
        best_error: i64,
        seg_map: &[u8],
        mut warp: impl FnMut(&mut [u16; 1024], i32, i32, i32, i32),
        mut dst_slice: impl FnMut(isize, usize) -> &'a [u16],
    ) -> i64 {
        let ds = s.d_st as usize;
        let bs = WARP_ERROR_BLOCK as usize;
        let mut tmp = crate::platform::Aligned32([0u16; 1024]);
        eval_warp_grid_spec(s, best_error, seg_map, |j, i, ww, wh| {
            warp(&mut tmp.0, j, i, ww, wh);
            if ww <= 0 || wh <= 0 {
                return 0;
            }
            let (w, h) = (ww as usize, wh as usize);
            let dp = dst_slice((i * s.d_st + j) as isize, (h - 1) * ds + w);
            block_sad_u16(&tmp.0, bs, dp, ds, w, h)
        })
    }

    pub(super) fn eval_warp_grid_u8<'a>(
        s: &super::WarpEvalSpec,
        best_error: i64,
        seg_map: &[u8],
        mut warp: impl FnMut(&mut [u8; 1024], i32, i32, i32, i32),
        mut dst_slice: impl FnMut(isize, usize) -> &'a [u8],
    ) -> i64 {
        let ds = s.d_st as usize;
        let bs = WARP_ERROR_BLOCK as usize;
        let mut tmp = crate::platform::Aligned32([0u8; 1024]);
        eval_warp_grid_spec(s, best_error, seg_map, |j, i, ww, wh| {
            warp(&mut tmp.0, j, i, ww, wh);
            if ww <= 0 || wh <= 0 {
                return 0;
            }
            let (w, h) = (ww as usize, wh as usize);
            let dp = dst_slice((i * s.d_st + j) as isize, (h - 1) * ds + w);
            block_sad_u8(&tmp.0, bs, dp, ds, w, h)
        })
    }

    pub(super) fn eval_warp_grid_spec(
        s: &super::WarpEvalSpec,
        best_error: i64,
        seg_map: &[u8],
        eval_block: impl FnMut(i32, i32, i32, i32) -> i32,
    ) -> i64 {
        eval_warp_grid(
            s.p_col, s.p_row, s.p_w, s.p_h, s.r_w, s.r_h, best_error, seg_map, s.seg_st, eval_block,
        )
    }

    pub(super) fn warp_seg_len(
        p_col: i32,
        p_row: i32,
        p_width: i32,
        p_height: i32,
        seg_stride: i32,
    ) -> usize {
        if p_width <= 0 || p_height <= 0 {
            return 0;
        }
        let stride = usize::try_from(seg_stride).expect("warp_seg_len: seg_stride >= 0");
        let max_y =
            usize::try_from((i64::from(p_row) + i64::from(p_height) - 1) >> WARP_ERROR_BLOCK_LOG)
                .expect("warp_seg_len: max_y >= 0");
        let max_x =
            usize::try_from((i64::from(p_col) + i64::from(p_width) - 1) >> WARP_ERROR_BLOCK_LOG)
                .expect("warp_seg_len: max_x >= 0");
        max_y
            .checked_mul(stride)
            .and_then(|v| v.checked_add(max_x))
            .and_then(|v| v.checked_add(1))
            .expect("warp_seg_len overflow")
    }

    pub(super) fn assert_shear_valid(ok: bool) {
        if !ok {
            crate::platform::c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/global_motion.c",
                476,
                c"av1_refine_integerized_param"
            );
        }
    }

    pub(super) fn seg_map_dims(
        width: i32,
        height: i32,
        num_inliers: i32,
    ) -> Option<(usize, usize, usize, usize)> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let w = usize::try_from(width).expect("w > 0");
        let h = usize::try_from(height).expect("h > 0");
        let len = w.checked_mul(h).expect("seg map len overflow");
        let n_in = if num_inliers > 0 {
            usize::try_from(num_inliers)
                .expect("n > 0")
                .checked_mul(2)
                .expect("inliers overflow")
        } else {
            0
        };
        Some((w, h, len, n_in))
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
    let wmmat = core::convert_to_params(&*params.cast::<[f64; 6]>());
    (&raw mut (*model).wmmat).write(wmmat);
    (&raw mut (*model).wmtype).write(core::get_wmtype(&wmmat));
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
    let (rs, ds, ss) = (ref_stride, dst_stride, segment_map_stride);
    let Some(d) = core::segmented_frame_dims(p_width, p_height, rs, ds, ss) else {
        return 0;
    };
    let seg = ::core::slice::from_raw_parts(segment_map, d.seg_len);
    if use_hbd != 0 {
        let r = ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(ref_0) as *const u16, d.r_len);
        let p = ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(dst) as *const u16, d.d_len);
        core::seg_frame_err_u16(r, p, seg, &d)
    } else {
        let r = ::core::slice::from_raw_parts(ref_0, d.r_len);
        let p = ::core::slice::from_raw_parts(dst, d.d_len);
        core::seg_frame_err_u8(r, p, seg, &d)
    }
}

#[derive(Clone, Copy)]
struct WarpEvalSpec {
    use_hbd: bool,
    bd: i32,
    r_w: i32,
    r_h: i32,
    r_st: i32,
    d_st: i32,
    p_col: i32,
    p_row: i32,
    p_w: i32,
    p_h: i32,
    seg_st: i32,
    seg_len: usize,
}

#[allow(clippy::too_many_arguments)]
fn build_warp_eval_spec(
    use_hbd: i32,
    bd: i32,
    r_w: i32,
    r_h: i32,
    r_st: i32,
    d_w: i32,
    d_h: i32,
    d_st: i32,
    seg_st: i32,
) -> WarpEvalSpec {
    let b = ERRORADV_BORDER;
    let (p_w, p_h) = (d_w - 2 * b, d_h - 2 * b);
    WarpEvalSpec {
        use_hbd: use_hbd != 0,
        bd,
        r_w,
        r_h,
        r_st,
        d_st,
        p_col: b,
        p_row: b,
        p_w,
        p_h,
        seg_st,
        seg_len: core::warp_seg_len(b, b, p_w, p_h, seg_st),
    }
}

// SAFETY: caller guarantees `wm` is initialized, `ref_0` and `dst` cover the
// declared reference and destination dimensions at `spec.r_st`/`spec.d_st`
// (`CONVERT_TO_BYTEPTR`-encoded when `spec.use_hbd`), and `segment_map` covers
// the block grid at `spec.seg_st`.
unsafe fn eval_warp_error(
    wm: &mut WarpedMotionParams,
    s: &WarpEvalSpec,
    ref_0: *const u8,
    dst: *const u8,
    best_error: i64,
    segment_map: *const u8,
) -> i64 {
    if av1_get_shear_params(wm) == 0 {
        return i64::MAX;
    }
    let seg = if s.seg_len == 0 {
        &[][..]
    } else {
        ::core::slice::from_raw_parts(segment_map, s.seg_len)
    };
    let (rw, rh, rs, bd, b) = (s.r_w, s.r_h, s.r_st, s.bd, WARP_ERROR_BLOCK);
    let mut cp = get_conv_params(0, 0, if s.use_hbd { bd } else { 8 });
    cp.use_dist_wtd_comp_avg = 0;
    if s.use_hbd {
        let r16 = CONVERT_TO_SHORTPTR(ref_0) as *const u16;
        let d16 = CONVERT_TO_SHORTPTR(dst) as *const u16;
        let w = |t: &mut [u16; 1024], j, i, ww, wh| {
            let p = t.as_mut_ptr();
            highbd_warp_plane(
                wm,
                r16,
                rw,
                rh,
                rs,
                p,
                j,
                i,
                ww,
                wh,
                b,
                0,
                0,
                bd,
                &raw mut cp,
            );
        };
        let d = |o, n| ::core::slice::from_raw_parts(d16.offset(o), n);
        core::eval_warp_grid_u16(s, best_error, seg, w, d)
    } else {
        let w = |t: &mut [u8; 1024], j, i, ww, wh| {
            let p = t.as_mut_ptr();
            warp_plane(wm, ref_0, rw, rh, rs, p, j, i, ww, wh, b, 0, 0, &raw mut cp);
        };
        let d = |o, n| ::core::slice::from_raw_parts(dst.offset(o), n);
        core::eval_warp_grid_u8(s, best_error, seg, w, d)
    }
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
    let (rw, rh, rs) = (r_width, r_height, r_stride);
    let (dw, dh, ds, ss) = (d_width, d_height, d_stride, segment_map_stride);
    let spec = build_warp_eval_spec(use_hbd, bd, rw, rh, rs, dw, dh, ds, ss);
    let dst_s = dst.offset((ERRORADV_BORDER * ds + ERRORADV_BORDER) as isize);
    let w = &mut *wm;
    let f = |c: &mut _, t| eval_warp_error(c, &spec, ref_0, dst_s, t, segment_map);
    let (nr, re, tr) = (n_refinements, ref_frame_error, gm_erroradv_tr);
    let (best, chk) = core::refine_integerized_param(w, wmtype, nr, re, tr, f);
    if chk {
        core::assert_shear_valid(av1_get_shear_params(w) != 0);
    }
    best
}

// SAFETY: caller guarantees `width >= 0`, `height >= 0`, `segment_map` points
// to `width * height` writable (possibly uninitialized) `u8` entries, and when
// `num_inliers > 0`, `inliers` points to `2 * num_inliers` initialized `i32`
// coordinates. They need not be inside the map.
pub unsafe extern "C-unwind" fn av1_compute_feature_segmentation_map(
    segment_map: *mut u8,
    width: i32,
    height: i32,
    inliers: *mut i32,
    num_inliers: i32,
) {
    let Some((w, h, len, n)) = core::seg_map_dims(width, height, num_inliers) else {
        return;
    };
    segment_map.write_bytes(0, len);
    let seg = ::core::slice::from_raw_parts_mut(segment_map, len);
    let inl = if n > 0 {
        ::core::slice::from_raw_parts(inliers, n)
    } else {
        &[]
    };
    core::compute_feature_segmentation_map(seg, w, h, inl);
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
    fn feature_segmentation_map_ignores_inliers_behind_it() {
        let (width, height) = (8, 8);
        // Three inliers in each of the segments 9 to 63, which are enough to keep the map.
        let three_in = |segment: i32| {
            let (x, y) = (segment % width * 32 + 31, segment / width * 32);
            [x, y, x, y, x, y]
        };
        let mut inliers = (9..64).flat_map(three_in).collect::<Vec<i32>>();
        // Right of the first row means the start of the second one, as in the original.
        inliers.extend([width * 32, 0].repeat(3));
        // Below the last row, and right of it.
        inliers.extend([0, height * 32].repeat(3));
        inliers.extend([width * 32, height * 32 - 1].repeat(3));
        let mut map = [u8::MAX; 64];
        core::compute_feature_segmentation_map(&mut map, 8, 8, &inliers);
        assert!(map[..8].iter().all(|&keep| keep == 0));
        assert!(map[8..].iter().all(|&keep| keep == 1));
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

    #[test]
    #[should_panic(expected = "ref_stride >= 0")]
    fn segmented_frame_dims_rejects_negative_stride() {
        let _ = core::segmented_frame_dims(32, 32, -1, 32, 1);
    }

    #[test]
    #[should_panic(expected = "warp_seg_len: seg_stride >= 0")]
    fn warp_seg_len_rejects_negative_stride() {
        let _ = core::warp_seg_len(0, 0, 64, 64, -1);
    }

    #[test]
    fn warp_seg_len_handles_large_i32_without_overflow() {
        let len = core::warp_seg_len(0, i32::MAX - 10, 64, 64, 1);
        assert!(len > 0);
    }
}
