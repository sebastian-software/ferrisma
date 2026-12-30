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

// Ported from upstream/aom/av1/encoder/picklpf.c.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::psnr::aom_get_sse_plane;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_copy_u_c, aom_yv12_copy_v_c, aom_yv12_copy_y_c,
};
use crate::av1::common::av1_common_int::{av1_num_planes, frame_is_intra_only, get_ref_frame_buf};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::thread_common::av1_loop_filter_frame_mt;
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_disable_lf_cdef;
use crate::av1::encoder::encoder::{
    is_inter_tx_size_search_level_one, is_stat_consumption_stage_twopass,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

static MIN_FILTER_STEP_LOOKUP: [i32; 2] = [0, 2];

#[inline]
fn max_filter_level_for(twopass_consumption: bool, section_intra_rating: u32) -> i32 {
    if twopass_consumption && section_intra_rating > 8 {
        MAX_LOOP_FILTER * 3 / 4
    } else {
        MAX_LOOP_FILTER
    }
}

#[inline]
fn apply_trial_filter_level(lf: &mut loopfilter, plane: i32, dir: i32, filt_level: i32) {
    c_assert!(
        (0..=2).contains(&plane),
        c"plane >= 0 && plane <= 2",
        c"upstream/aom/av1/encoder/picklpf.c",
        70,
        c"try_filter_frame"
    );
    let mut filter_level = [filt_level, filt_level];
    if plane == 0 && dir == 0 {
        filter_level[1] = lf.filter_level[1];
    }
    if plane == 0 && dir == 1 {
        filter_level[0] = lf.filter_level[0];
    }
    match plane {
        0 => {
            lf.filter_level[0] = filter_level[0];
            lf.filter_level[1] = filter_level[1];
        }
        1 => {
            lf.filter_level_u = filter_level[0];
        }
        2 => {
            lf.filter_level_v = filter_level[0];
        }
        _ => {}
    }
}

#[inline]
fn initial_filter_level(last_frame_filter_level: &[i32; 4], plane: i32, dir: i32) -> Option<i32> {
    match plane {
        0 => match dir {
            2 => Some((last_frame_filter_level[0] + last_frame_filter_level[1] + 1) >> 1),
            0 | 1 => Some(last_frame_filter_level[dir as usize]),
            _ => {
                c_assert!(
                    (0..=2).contains(&dir),
                    c"dir >= 0 && dir <= 2",
                    c"upstream/aom/av1/encoder/picklpf.c",
                    125,
                    c"search_filter_level"
                );
                None
            }
        },
        1 => Some(last_frame_filter_level[2]),
        2 => Some(last_frame_filter_level[3]),
        _ => {
            c_assert!(
                (0..=2).contains(&plane),
                c"plane >= 0 && plane <= 2",
                c"upstream/aom/av1/encoder/picklpf.c",
                130,
                c"search_filter_level"
            );
            None
        }
    }
}

/// Safe binary/coordinate search for the best loop-filter level for a plane/direction.
pub(crate) fn search_filter_level_core(
    init_level: i32,
    max_filter_level: i32,
    use_coarse_search: i32,
    twopass_section_intra_rating: Option<u32>,
    tx_mode: TX_MODE,
    mut try_level: impl FnMut(i32) -> i64,
) -> (i32, i64) {
    let min_filter_level = 0;
    let mut filt_mid = clamp(init_level, min_filter_level, max_filter_level);
    let mut filter_step = if filt_mid < 16 { 4 } else { filt_mid / 4 };
    c_assert!(
        use_coarse_search <= 1,
        c"use_coarse_search <= 1",
        c"upstream/aom/av1/encoder/picklpf.c",
        138,
        c"search_filter_level"
    );
    let min_filter_step_thresh = MIN_FILTER_STEP_LOOKUP[use_coarse_search as usize];
    let mut ss_err = [-1_i64; 64];

    let mut best_err = try_level(filt_mid);
    let mut filt_best = filt_mid;
    let mut filt_direction = 0;
    ss_err[filt_mid as usize] = best_err;

    while filter_step > min_filter_step_thresh {
        let filt_high = (filt_mid + filter_step).min(max_filter_level);
        let filt_low = (filt_mid - filter_step).max(min_filter_level);

        let mut bias = (best_err >> (15 - filt_mid / 8)) * filter_step as i64;
        if let Some(rating) = twopass_section_intra_rating {
            if rating < 20 {
                bias = bias * rating as i64 / 20;
            }
        }
        if u32::from(tx_mode) != ONLY_4X4 {
            bias >>= 1;
        }

        if filt_direction <= 0 && filt_low != filt_mid {
            if ss_err[filt_low as usize] < 0 {
                ss_err[filt_low as usize] = try_level(filt_low);
            }
            if ss_err[filt_low as usize] < best_err + bias {
                if ss_err[filt_low as usize] < best_err {
                    best_err = ss_err[filt_low as usize];
                }
                filt_best = filt_low;
            }
        }

        if filt_direction >= 0 && filt_high != filt_mid {
            if ss_err[filt_high as usize] < 0 {
                ss_err[filt_high as usize] = try_level(filt_high);
            }
            if ss_err[filt_high as usize] < best_err - bias {
                best_err = ss_err[filt_high as usize];
                filt_best = filt_high;
            }
        }

        if filt_best == filt_mid {
            filter_step /= 2;
            filt_direction = 0;
        } else {
            filt_direction = if filt_best < filt_mid { -1 } else { 1 };
            filt_mid = filt_best;
        }
    }

    (filt_best, ss_err[filt_best as usize])
}

#[inline]
pub(crate) fn compute_sharpness_level(
    mode: MODE,
    tuning: aom_tune_metric,
    sharpness: i32,
    enable_adaptive_sharpness: bool,
    base_qindex: i32,
) -> i32 {
    let mut level =
        if u32::from(mode) == ALLINTRA || tuning == AOM_TUNE_IQ || tuning == AOM_TUNE_SSIMULACRA2 {
            sharpness
        } else {
            0
        };
    if enable_adaptive_sharpness {
        let max_lf_sharpness = if base_qindex <= 112 {
            7
        } else if base_qindex <= 160 {
            1
        } else {
            0
        };
        level = level.min(max_lf_sharpness);
    }
    level
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn guess_filter_level_from_q(
    q: i32,
    bit_depth: aom_bit_depth_t,
    frame_type: FRAME_TYPE,
    width: i32,
    height: i32,
    use_nonrd_pick_mode: bool,
    use_fast_fixed_part: bool,
    number_temporal_layers: i32,
    temporal_layer_id: i32,
    frame_source_sad: u64,
    max_filter_level: i32,
) -> Option<i32> {
    let strength_boost_q_threshold = 0;
    let mut inter_frame_multiplier =
        if q > strength_boost_q_threshold || (use_nonrd_pick_mode && width * height > 352 * 288) {
            12034
        } else {
            6017
        };
    if number_temporal_layers > 1
        && temporal_layer_id == 0
        && width * height <= 352 * 288
        && use_nonrd_pick_mode
    {
        if frame_source_sad > 100000 {
            inter_frame_multiplier <<= 1;
        } else if frame_source_sad > 50000 {
            inter_frame_multiplier = 3 * (inter_frame_multiplier >> 1);
        }
    } else if use_fast_fixed_part {
        inter_frame_multiplier <<= 1;
    }

    let mut filt_guess = match bit_depth {
        AOM_BITS_8 => {
            if u32::from(frame_type) == KEY_FRAME {
                (q * 17563 - 421574 + (1 << 18 >> 1)) >> 18
            } else {
                (q * inter_frame_multiplier + 650707 + (1 << 18 >> 1)) >> 18
            }
        }
        AOM_BITS_10 => (q * 20723 + 4060632 + (1 << 20 >> 1)) >> 20,
        AOM_BITS_12 => (q * 20723 + 16242526 + (1 << 22 >> 1)) >> 22,
        _ => {
            c_assert!(
                false,
                c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 \" \"or AOM_BITS_12\"",
                c"upstream/aom/av1/encoder/picklpf.c",
                320,
                c"av1_pick_filter_level"
            );
            return None;
        }
    };
    if bit_depth != AOM_BITS_8 && u32::from(frame_type) == KEY_FRAME {
        filt_guess -= 4;
    }
    Some(clamp(filt_guess, 0, max_filter_level))
}

#[inline]
fn should_zero_lpf_selectively(
    content: aom_tune_content,
    width: i32,
    height: i32,
    newmv_or_intra_blocks: i32,
    frames_since_key: i32,
) -> bool {
    if content == AOM_CONTENT_SCREEN {
        return true;
    }
    let num4x4 = (width >> 2) * (height >> 2);
    let newmv_thresh = 7;
    let distance_since_key_thresh = 5;
    newmv_or_intra_blocks * 100 / num4x4 < newmv_thresh
        && frames_since_key > distance_since_key_thresh
}

#[inline]
fn should_reset_luma_lpf_by_pyramid(
    lf: &loopfilter,
    pyramid_level: u32,
    min_ref_filter_level: [i32; 2],
) -> bool {
    if pyramid_level <= 1 {
        return false;
    }
    let filter_threshold = if pyramid_level >= 4 { 16 } else { 8 };
    lf.filter_level[0] < filter_threshold
        && lf.filter_level[1] < filter_threshold
        && lf.filter_level_u < filter_threshold
        && lf.filter_level_v < filter_threshold
        && min_ref_filter_level[0] == 0
        && min_ref_filter_level[1] == 0
}

#[inline]
fn should_reset_luma_lpf_by_error(
    num_planes: usize,
    zero_filter_sse: &[i64; 3],
    best_filter_sse: &[i64; 3],
) -> bool {
    let pct_improvement_thresh = 2.0_f64;
    let mut reset_filter_level_y = true;
    for plane in 0..num_planes {
        let pct_improvement_sse = (zero_filter_sse[plane] - best_filter_sse[plane]) as f64
            * 100.0_f64
            / zero_filter_sse[plane] as f64;
        reset_filter_level_y &= pct_improvement_sse < pct_improvement_thresh;
    }
    reset_filter_level_y
}

// SAFETY: `src_bc` and `dst_bc` must point to valid, allocated frame buffers
// with compatible dimensions and bit depth for `plane` in `0..=2`.
unsafe fn yv12_copy_plane(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    plane: i32,
) {
    match plane {
        0 => {
            aom_yv12_copy_y_c(src_bc, dst_bc, 0);
        }
        1 => {
            aom_yv12_copy_u_c(src_bc, dst_bc, 0);
        }
        2 => {
            aom_yv12_copy_v_c(src_bc, dst_bc, 0);
        }
        _ => {
            c_assert!(
                (0..=2).contains(&plane),
                c"plane >= 0 && plane <= 2",
                c"upstream/aom/av1/encoder/picklpf.c",
                49,
                c"yv12_copy_plane"
            );
        }
    }
}

// SAFETY: `sd` and `cpi` must point to valid, initialized encoder/frame state
// with `(*cpi).common.cur_frame`, `(*cpi).last_frame_uf`, and worker arrays
// properly allocated for `plane` in `0..=2`.
unsafe fn try_filter_frame(
    sd: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
    filt_level: i32,
    partial_frame: i32,
    plane: i32,
    dir: i32,
) -> i64 {
    let mt_info = &raw mut (*cpi).mt_info;
    let num_workers = (*mt_info).num_mod_workers[MOD_LPF as usize];
    let cm = &raw mut (*cpi).common;
    apply_trial_filter_level(&mut (*cm).lf, plane, dir, filt_level);

    let lpf_opt_level = is_inter_tx_size_search_level_one(&raw mut (*cpi).sf.tx_sf);
    av1_loop_filter_frame_mt(
        &raw mut (*(*cm).cur_frame).buf,
        cm as *mut AV1Common,
        &raw mut (*cpi).td.mb.e_mbd,
        plane,
        plane + 1,
        partial_frame,
        (*mt_info).workers,
        num_workers,
        &raw mut (*mt_info).lf_row_sync,
        lpf_opt_level,
    );
    let filt_err = aom_get_sse_plane(
        sd,
        &raw mut (*(*cm).cur_frame).buf,
        plane,
        (*(*cm).seq_params).use_highbitdepth as i32,
    );
    yv12_copy_plane(
        &raw mut (*cpi).last_frame_uf,
        &raw mut (*(*cm).cur_frame).buf,
        plane,
    );
    filt_err
}

// SAFETY: `sd`, `cpi`, and `best_filter_sse` must be valid for the search;
// `cpi` and its frame/worker buffers must be fully initialized.
unsafe fn search_filter_level(
    sd: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
    partial_frame: i32,
    last_frame_filter_level: &[i32; 4],
    plane: i32,
    dir: i32,
    best_filter_sse: &mut i64,
) -> i32 {
    let Some(init_level) = initial_filter_level(last_frame_filter_level, plane, dir) else {
        return 0;
    };
    let twopass = is_stat_consumption_stage_twopass(cpi) != 0;
    let section_intra_rating = (*(*cpi).ppi).twopass.section_intra_rating;
    let max_filter_level = max_filter_level_for(twopass, section_intra_rating);
    let use_coarse_search = (*cpi).sf.lpf_sf.use_coarse_filter_level_search;
    let tx_mode = (*cpi).common.features.tx_mode;

    yv12_copy_plane(
        &raw mut (*(*cpi).common.cur_frame).buf,
        &raw mut (*cpi).last_frame_uf,
        plane,
    );
    let (filt_best, best_sse) = search_filter_level_core(
        init_level,
        max_filter_level,
        use_coarse_search,
        twopass.then_some(section_intra_rating),
        tx_mode,
        |level| try_filter_frame(sd, cpi, level, partial_frame, plane, dir),
    );
    *best_filter_sse = best_sse;
    filt_best
}

// SAFETY: `sd` and `cpi` must point to valid, initialized source buffer and
// compressor state (`cpi->common.seq_params`, `cpi->common.cur_frame`,
// `cpi->ppi`, and `cpi->common.error` must be non-null and valid).
pub unsafe extern "C-unwind" fn av1_pick_filter_level(
    sd: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
    method: LPF_PICK_METHOD,
) {
    let cm = &raw mut (*cpi).common;
    let seq_params = (*cm).seq_params;
    let num_planes = av1_num_planes(cm);
    let lf = &raw mut (*cm).lf;

    (*lf).sharpness_level = compute_sharpness_level(
        (*cpi).oxcf.mode,
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.algo_cfg.sharpness,
        (*cpi).oxcf.algo_cfg.enable_adaptive_sharpness,
        (*cm).quant_params.base_qindex,
    );

    let mut disable_filter_rt_screen = 0;
    if (*cpi).oxcf.tune_cfg.content == AOM_CONTENT_SCREEN
        && u32::from((*cpi).oxcf.q_cfg.aq_mode) == CYCLIC_REFRESH_AQ
        && (*cpi).sf.rt_sf.skip_lf_screen != 0
    {
        disable_filter_rt_screen = av1_cyclic_refresh_disable_lf_cdef(cpi);
    }

    if disable_filter_rt_screen != 0
        || (*cpi).oxcf.algo_cfg.loopfilter_control == LOOPFILTER_NONE
        || ((*cpi).oxcf.algo_cfg.loopfilter_control == LOOPFILTER_REFERENCE
            && (*(*cpi).ppi).rtc_ref.non_reference_frame != 0)
    {
        (*lf).filter_level[0] = 0;
        (*lf).filter_level[1] = 0;
        return;
    }

    if u32::from(method) == LPF_PICK_MINIMAL_LPF {
        (*lf).filter_level[0] = 0;
        (*lf).filter_level[1] = 0;
    } else if u32::from(method) >= LPF_PICK_FROM_Q {
        let twopass = is_stat_consumption_stage_twopass(cpi) != 0;
        let max_filter_level =
            max_filter_level_for(twopass, (*(*cpi).ppi).twopass.section_intra_rating);
        let bit_depth = (*seq_params).bit_depth;
        let q = av1_ac_quant_QTX((*cm).quant_params.base_qindex, 0, bit_depth) as i32;
        let Some(clamped_guess) = guess_filter_level_from_q(
            q,
            bit_depth,
            (*cm).current_frame.frame_type,
            (*cpi).common.width,
            (*cpi).common.height,
            (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0,
            (*cpi).sf.rt_sf.use_fast_fixed_part != 0,
            (*cpi).svc.number_temporal_layers,
            (*cpi).svc.temporal_layer_id,
            (*cpi).rc.frame_source_sad,
            max_filter_level,
        ) else {
            return;
        };
        (*lf).filter_level[0] = clamped_guess;
        (*lf).filter_level[1] = clamped_guess;
        (*lf).filter_level_u = clamped_guess;
        (*lf).filter_level_v = clamped_guess;

        if (*cpi).oxcf.algo_cfg.loopfilter_control == LOOPFILTER_SELECTIVELY
            && frame_is_intra_only(cm) == 0
            && (*cpi).rc.high_source_sad == 0
            && should_zero_lpf_selectively(
                (*cpi).oxcf.tune_cfg.content,
                (*cm).width,
                (*cm).height,
                (*cpi).td.rd_counts.newmv_or_intra_blocks,
                (*cpi).rc.frames_since_key,
            )
        {
            (*lf).filter_level[0] = 0;
            (*lf).filter_level[1] = 0;
        }
    } else {
        let last_frame_filter_level = if frame_is_intra_only(cm) == 0 {
            let ppi = (*cpi).ppi;
            [
                (*ppi).filter_level[0],
                (*ppi).filter_level[1],
                (*ppi).filter_level_u,
                (*ppi).filter_level_v,
            ]
        } else {
            [0; 4]
        };

        if aom_realloc_frame_buffer(
            &raw mut (*cpi).last_frame_uf,
            (*cm).width,
            (*cm).height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            (*seq_params).use_highbitdepth as i32,
            (*cpi).oxcf.border_in_pixels,
            (*cm).features.byte_alignment,
            core::ptr::null_mut(),
            None,
            core::ptr::null_mut(),
            false,
            0,
        ) != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate last frame buffer\0".as_ptr().cast(),
            );
        }

        let mut zero_filter_sse = [0_i64; 3];
        let mut best_filter_sse = [0_i64; 3];
        if (*cpi).sf.lpf_sf.skip_loop_filter_using_filt_error >= 1 {
            let use_hbd = (*(*cm).seq_params).use_highbitdepth as i32;
            for (plane, slot) in zero_filter_sse
                .iter_mut()
                .enumerate()
                .take(num_planes as usize)
            {
                *slot =
                    aom_get_sse_plane(sd, &raw mut (*(*cm).cur_frame).buf, plane as i32, use_hbd);
            }
        }

        let partial = i32::from(u32::from(method) == LPF_PICK_FROM_SUBIMAGE);
        (*lf).filter_level[1] = search_filter_level(
            sd,
            cpi,
            partial,
            &last_frame_filter_level,
            0,
            2,
            &mut best_filter_sse[0],
        );
        (*lf).filter_level[0] = (*lf).filter_level[1];

        if u32::from(method) != LPF_PICK_FROM_FULL_IMAGE_NON_DUAL {
            (*lf).filter_level[0] = search_filter_level(
                sd,
                cpi,
                partial,
                &last_frame_filter_level,
                0,
                0,
                &mut best_filter_sse[0],
            );
            (*lf).filter_level[1] = search_filter_level(
                sd,
                cpi,
                partial,
                &last_frame_filter_level,
                0,
                1,
                &mut best_filter_sse[0],
            );
        }

        if num_planes > 1 {
            (*lf).filter_level_u = search_filter_level(
                sd,
                cpi,
                partial,
                &last_frame_filter_level,
                1,
                0,
                &mut best_filter_sse[1],
            );
            (*lf).filter_level_v = search_filter_level(
                sd,
                cpi,
                partial,
                &last_frame_filter_level,
                2,
                0,
                &mut best_filter_sse[2],
            );
        }

        (*lf).backup_filter_level[0] = (*lf).filter_level[0];
        (*lf).backup_filter_level[1] = (*lf).filter_level[1];
        (*lf).backup_filter_level_u = (*lf).filter_level_u;
        (*lf).backup_filter_level_v = (*lf).filter_level_v;

        if (*cpi).sf.lpf_sf.adaptive_luma_loop_filter_skip >= 1 {
            let mut min_ref_filter_level = [MAX_LOOP_FILTER, MAX_LOOP_FILTER];
            for ref_idx in LAST_FRAME..=ALTREF_FRAME {
                let buf = get_ref_frame_buf(cm, ref_idx as MV_REFERENCE_FRAME);
                if !buf.is_null() {
                    if (*buf).filter_level[0] != -1 {
                        min_ref_filter_level[0] =
                            min_ref_filter_level[0].min((*buf).filter_level[0]);
                    }
                    if (*buf).filter_level[1] != -1 {
                        min_ref_filter_level[1] =
                            min_ref_filter_level[1].min((*buf).filter_level[1]);
                    }
                }
            }
            if should_reset_luma_lpf_by_pyramid(
                &*lf,
                (*cm).current_frame.pyramid_level,
                min_ref_filter_level,
            ) {
                (*lf).filter_level[0] = 0;
                (*lf).filter_level[1] = 0;
            }
        }

        if (*lf).filter_level[0] != 0
            && (*lf).filter_level[1] != 0
            && (*cpi).sf.lpf_sf.skip_loop_filter_using_filt_error >= 1
            && should_reset_luma_lpf_by_error(
                num_planes as usize,
                &zero_filter_sse,
                &best_filter_sse,
            )
        {
            (*lf).filter_level[0] = 0;
            (*lf).filter_level[1] = 0;
        }

        (*(*cm).cur_frame).filter_level[0] = (*lf).filter_level[0];
        (*(*cm).cur_frame).filter_level[1] = (*lf).filter_level[1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_sharpness_level_respects_mode_and_adaptive_caps() {
        assert_eq!(
            compute_sharpness_level(ALLINTRA as MODE, AOM_TUNE_PSNR, 5, false, 200),
            5
        );
        assert_eq!(
            compute_sharpness_level(GOOD as MODE, AOM_TUNE_PSNR, 5, false, 50),
            0
        );
        assert_eq!(
            compute_sharpness_level(GOOD as MODE, AOM_TUNE_SSIMULACRA2, 6, true, 112),
            6
        );
        assert_eq!(
            compute_sharpness_level(ALLINTRA as MODE, AOM_TUNE_PSNR, 6, true, 140),
            1
        );
        assert_eq!(
            compute_sharpness_level(ALLINTRA as MODE, AOM_TUNE_PSNR, 6, true, 180),
            0
        );
    }

    #[test]
    fn guess_filter_level_from_q_matches_bit_depths() {
        let l8_kf = guess_filter_level_from_q(
            128,
            AOM_BITS_8,
            KEY_FRAME as FRAME_TYPE,
            640,
            480,
            false,
            false,
            1,
            0,
            0,
            MAX_LOOP_FILTER,
        )
        .unwrap();
        assert_eq!(
            l8_kf,
            ((128 * 17563 - 421574 + (1 << 17)) >> 18).clamp(0, 63)
        );

        let l10_kf = guess_filter_level_from_q(
            400,
            AOM_BITS_10,
            KEY_FRAME as FRAME_TYPE,
            640,
            480,
            false,
            false,
            1,
            0,
            0,
            MAX_LOOP_FILTER,
        )
        .unwrap();
        assert_eq!(
            l10_kf,
            (((400 * 20723 + 4060632 + (1 << 19)) >> 20) - 4).clamp(0, 63)
        );

        let l12_inter = guess_filter_level_from_q(
            1600,
            AOM_BITS_12,
            INTER_FRAME as FRAME_TYPE,
            640,
            480,
            false,
            false,
            1,
            0,
            0,
            MAX_LOOP_FILTER,
        )
        .unwrap();
        assert_eq!(
            l12_inter,
            ((1600 * 20723 + 16242526 + (1 << 21)) >> 22).clamp(0, 63)
        );
    }

    #[test]
    fn search_filter_level_core_finds_minimum_without_redundant_evals() {
        let target = 23_i32;
        let mut eval_counts = [0_u32; 64];
        let (best_lvl, best_sse) = search_filter_level_core(
            10,
            MAX_LOOP_FILTER,
            0,
            None,
            TX_MODE_SELECT as TX_MODE,
            |lvl| {
                eval_counts[lvl as usize] += 1;
                let d = i64::from(lvl - target);
                1000 + d * d * 100
            },
        );
        assert_eq!(best_lvl, target);
        assert_eq!(best_sse, 1000);
        // Cached `ss_err` ensures no filter level is evaluated more than once.
        assert!(eval_counts.iter().all(|&c| c <= 1));

        // Coarse search stops at step > 2 (step == 4).
        let (coarse_lvl, _) = search_filter_level_core(
            0,
            MAX_LOOP_FILTER,
            1,
            Some(10),
            ONLY_4X4 as TX_MODE,
            |lvl| {
                let d = i64::from(lvl - 12);
                500 + d * d * 50
            },
        );
        assert_eq!(coarse_lvl, 12);
    }

    #[test]
    fn error_and_pyramid_skip_helpers_match_thresholds() {
        assert!(should_reset_luma_lpf_by_error(
            3,
            &[1000, 1000, 1000],
            &[990, 995, 985]
        ));
        assert!(!should_reset_luma_lpf_by_error(
            3,
            &[1000, 1000, 1000],
            &[970, 995, 985]
        ));

        let mut lf: loopfilter = unsafe { core::mem::zeroed() };
        lf.filter_level = [6, 7];
        lf.filter_level_u = 4;
        lf.filter_level_v = 5;
        assert!(should_reset_luma_lpf_by_pyramid(&lf, 2, [0, 0]));
        assert!(!should_reset_luma_lpf_by_pyramid(&lf, 1, [0, 0]));
        assert!(!should_reset_luma_lpf_by_pyramid(&lf, 2, [1, 0]));
    }
}
