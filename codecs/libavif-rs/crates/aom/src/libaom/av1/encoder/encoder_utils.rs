/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/encoder_utils.c.

use ::core::ffi::{c_char, c_void};
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::grain_table::{aom_film_grain_table_free, aom_film_grain_table_read};
use crate::aom_dsp::psnr::aom_calc_highbd_psnr;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_yv12_realloc_with_new_border_c;
use crate::av1::common::av1_common_int::{
    assign_frame_buffer_p, av1_num_planes, frame_is_intra_only, frame_is_sframe, get_free_fb,
    get_primary_ref_frame_buf, get_ref_frame_buf, set_sb_size,
};
use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
use crate::av1::common::entropymode::av1_setup_past_independence;
use crate::av1::common::resize::{
    av1_has_optimized_scaler, av1_realloc_and_scale_if_required, av1_resize_and_extend_frame_c,
    av1_resize_and_extend_frame_nonnormative,
};
use crate::av1::common::seg_common::{
    av1_calculate_segdata, av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
    segfeatures_copy,
};
use crate::av1::encoder::av1_quantize::{av1_init_quantizer, av1_set_quantizer};
use crate::av1::encoder::encodeframe::{av1_encode_frame, av1_get_perpixel_variance_facade};
use crate::av1::encoder::encoder::{
    alloc_frame_mvs, av1_ref_frame_flag_list, encode_show_existing_frame, get_ref_frame_yv12_buf,
    has_no_stats_stage, is_frame_tpl_eligible, is_lossless_requested, is_one_pass_rt_params,
    is_stat_consumption_stage, is_stat_consumption_stage_twopass,
};
use crate::av1::encoder::hash_motion::{
    av1_hash_is_horizontal_perfect, av1_hash_is_vertical_perfect,
};
use crate::av1::encoder::pass2_strategy::{av1_gop_bit_allocation, av1_setup_target_rate};
use crate::av1::encoder::ratectrl::{av1_compute_qdelta, av1_rc_pick_q_and_bounds};
use crate::av1::encoder::rc_utils::av1_get_gfu_boost_projection_factor;
use crate::av1::encoder::rd::av1_compute_rd_mult;
use crate::av1::encoder::segmentation::{
    av1_clear_segdata, av1_disable_segfeature, av1_disable_segmentation, av1_enable_segmentation,
};
use crate::av1::encoder::speed_features::{
    av1_set_speed_features_framesize_dependent, av1_set_speed_features_qindex_dependent,
};
use crate::av1::encoder::tokenize::free_token_info;
use crate::av1::encoder::tpl_model::{
    av1_get_q_index_from_qstep_ratio, av1_tpl_get_q_index, av1_tpl_rdmult_setup,
    av1_tpl_stats_ready,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::av1_set_variance_partition_thresholds;
use crate::platform::c_assert;
use crate::types::*;

pub const MIN_BOOST_COMBINE_FACTOR: f64 = 4.0_f64;
pub const MAX_BOOST_COMBINE_FACTOR: f64 = 12.0_f64;
pub const STRICT_PSNR_DIFF_THRESH: f64 = 0.9_f64;

#[forbid(unsafe_code)]
mod core {
    use super::STRICT_PSNR_DIFF_THRESH;
    use crate::av1::common::common_data::block_size_wide;
    use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
    use crate::av1::encoder::encoder::av1_pixels_to_mi;
    use crate::av1::encoder::rdopt::coded_to_superres_mi;
    use crate::av1::encoder::tpl_model::av1_tpl_ptr_pos;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct TplBlockSample {
        pub srcrf_dist: i64,
        pub recrf_dist: i64,
        pub mc_dep_rate: i64,
        pub mc_dep_dist: i64,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct RoiSegAction {
        pub delta_q: i32,
        pub early_return_delta_lf: bool,
        pub enable_skip: bool,
        pub ref_frame: Option<i32>,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct FrameDimSummary {
        pub y_height: i32,
        pub y_width: i32,
        pub uv_height: i32,
        pub uv_width: i32,
        pub y_stride: i32,
        pub uv_stride: i32,
        pub border: i32,
        pub highbitdepth: bool,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct ScToolsOrigDecision {
        pub allow_screen_content_tools: bool,
        pub allow_intrabc: bool,
        pub use_screen_content_tools: i32,
        pub is_screen_content_type: i32,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct ScToolsFinalDecision {
        pub allow_screen_content_tools: bool,
        pub allow_intrabc: bool,
        pub use_screen_content_tools: i32,
        pub is_screen_content_type: i32,
    }

    #[inline]
    pub(super) fn combine_prior_with_tpl_boost(
        min_factor: f64,
        max_factor: f64,
        prior_boost: i32,
        tpl_boost: i32,
        frames_to_key: i32,
    ) -> i32 {
        let mut factor = (frames_to_key as f64).sqrt();
        let range = max_factor - min_factor;
        factor = if factor < max_factor {
            factor
        } else {
            max_factor
        };
        factor = if factor > min_factor {
            factor
        } else {
            min_factor
        };
        factor -= min_factor;
        ((factor * prior_boost as f64 + (range - factor) * tpl_boost as f64) / range) as i32
    }

    #[inline]
    pub(super) fn boost_from_projection_factor(factor: f64, r0: f64) -> i32 {
        (factor / r0).round_ties_even() as i32
    }

    #[inline]
    pub(super) fn should_skip_roi_map(
        roi_enabled: u8,
        active_map_enabled: i32,
        speed: i32,
        mode: MODE,
    ) -> bool {
        roi_enabled == 0 || active_map_enabled != 0 || speed < 7 || mode as i32 != REALTIME as i32
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn evaluate_roi_segment(
        delta_q_in: i32,
        delta_lf_in: i32,
        skip_in: i32,
        ref_frame_in: i32,
        base_qindex: i32,
        qindex: &mut i32,
        best_quality: i32,
        worst_quality: i32,
        is_intra_only: bool,
        ref_frame_flags: i32,
    ) -> RoiSegAction {
        let mut internal_delta_q = av1_quantizer_to_qindex(delta_q_in.wrapping_abs());
        if delta_q_in < 0 {
            internal_delta_q = -internal_delta_q;
        }
        if *qindex + internal_delta_q <= best_quality {
            internal_delta_q = best_quality.max(1) - *qindex;
        }
        if *qindex + internal_delta_q > worst_quality {
            internal_delta_q = worst_quality - base_qindex;
        }
        if internal_delta_q != 0 {
            *qindex = base_qindex + internal_delta_q;
        }
        if delta_lf_in != 0 {
            return RoiSegAction {
                delta_q: internal_delta_q,
                early_return_delta_lf: true,
                enable_skip: false,
                ref_frame: None,
            };
        }
        let enable_skip = skip_in != 0 && !is_intra_only;
        let ref_frame = if ref_frame_in >= 0
            && !is_intra_only
            && ((ref_frame_in == LAST_FRAME as i32
                && (ref_frame_flags & AOM_LAST_FLAG as i32) != 0)
                || (ref_frame_in == GOLDEN_FRAME as i32
                    && (ref_frame_flags & AOM_GOLD_FLAG as i32) != 0)
                || (ref_frame_in == ALTREF_FRAME as i32
                    && (ref_frame_flags & AOM_ALT_FLAG as i32) != 0))
        {
            Some(ref_frame_in)
        } else {
            None
        };
        RoiSegAction {
            delta_q: internal_delta_q,
            early_return_delta_lf: false,
            enable_skip,
            ref_frame,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_tpl_frame_r0(
        mi_rows: i32,
        superres_upscaled_width: i32,
        superres_scale_denominator: u8,
        tpl_stride: i32,
        block_mis_log2: u8,
        base_rdmult: i32,
        mut fetch_sample: impl FnMut(i32) -> TplBlockSample,
    ) -> Option<f64> {
        let mut intra_cost_base = 0.0_f64;
        let mut mc_dep_cost_base = 0.0_f64;
        let mut cbcmp_base = 1.0_f64;
        let step = 1_i32 << i32::from(block_mis_log2);
        let row_step = step;
        let col_step_sr = coded_to_superres_mi(step, i32::from(superres_scale_denominator));
        let mi_cols_sr = av1_pixels_to_mi(superres_upscaled_width);

        let mut row = 0_i32;
        while row < mi_rows {
            let mut col = 0_i32;
            while col < mi_cols_sr {
                let pos = av1_tpl_ptr_pos(row, col, tpl_stride, block_mis_log2);
                let stats = fetch_sample(pos);
                let cbcmp = stats.srcrf_dist as f64;
                let mc_dep_delta = ((stats.mc_dep_rate * i64::from(base_rdmult) + (1_i64 << 8))
                    >> 9)
                    + stats.mc_dep_dist * (1_i64 << RDDIV_BITS);
                let dist_scaled = (stats.recrf_dist << RDDIV_BITS) as f64;
                intra_cost_base += dist_scaled.ln() * cbcmp;
                mc_dep_cost_base += (dist_scaled + mc_dep_delta as f64).ln() * cbcmp;
                cbcmp_base += cbcmp;
                col += col_step_sr;
            }
            row += row_step;
        }

        if mc_dep_cost_base == 0.0_f64 {
            None
        } else {
            Some(((intra_cost_base - mc_dep_cost_base) / cbcmp_base).exp())
        }
    }

    #[inline]
    pub(super) fn compute_fixed_qp_offset_qstep_ratio(
        baseline_gf_interval: i32,
        active_worst_quality: i32,
    ) -> f64 {
        let qratio_grad = if baseline_gf_interval > 20 {
            0.2_f64
        } else {
            0.3_f64
        };
        0.2_f64 + (1.0_f64 - active_worst_quality as f64 / MAXQ as f64) * qratio_grad
    }

    #[inline]
    pub(super) fn compute_layer_arf_q(mut arf_q: i32, mut this_height: i32, cq_level: i32) -> i32 {
        while this_height > 1 {
            arf_q = (arf_q + cq_level + 1) / 2;
            this_height -= 1;
        }
        arf_q
    }

    #[inline]
    pub(super) fn reset_film_grain_chroma_params(pars: &mut aom_film_grain_t) {
        pars.num_cr_points = 0;
        pars.cr_mult = 0;
        pars.cr_luma_mult = 0;
        pars.scaling_points_cr = [[0; 2]; 10];
        pars.ar_coeffs_cr = [0; 25];
        pars.num_cb_points = 0;
        pars.cb_mult = 0;
        pars.cb_luma_mult = 0;
        pars.chroma_scaling_from_luma = 0;
        pars.scaling_points_cb = [[0; 2]; 10];
        pars.ar_coeffs_cb = [0; 25];
    }

    #[inline]
    pub(super) fn zero_film_grain_params() -> aom_film_grain_t {
        aom_film_grain_t {
            apply_grain: 0,
            update_parameters: 0,
            scaling_points_y: [[0; 2]; 14],
            num_y_points: 0,
            scaling_points_cb: [[0; 2]; 10],
            num_cb_points: 0,
            scaling_points_cr: [[0; 2]; 10],
            num_cr_points: 0,
            scaling_shift: 0,
            ar_coeff_lag: 0,
            ar_coeffs_y: [0; 24],
            ar_coeffs_cb: [0; 25],
            ar_coeffs_cr: [0; 25],
            ar_coeff_shift: 0,
            cb_mult: 0,
            cb_luma_mult: 0,
            cb_offset: 0,
            cr_mult: 0,
            cr_luma_mult: 0,
            cr_offset: 0,
            overlap_flag: 0,
            clip_to_restricted_range: 0,
            bit_depth: 0,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 0,
        }
    }

    #[inline]
    pub(super) fn seq_film_grain_present(
        film_grain_test_vector: i32,
        has_table_filename: bool,
        content: aom_tune_content,
        noise_level: f32,
    ) -> u8 {
        if film_grain_test_vector != 0
            || has_table_filename
            || content as u32 == AOM_CONTENT_FILM as u32
        {
            1
        } else {
            u8::from(noise_level > 0.0_f32)
        }
    }

    #[inline]
    pub(super) fn should_skip_svc_ref_scaling(
        use_svc: bool,
        force_zero_mode_spatial_ref: bool,
        set_ref_frame_config: bool,
        ref_frame: MV_REFERENCE_FRAME,
        skip_mvsearch_last: bool,
        skip_mvsearch_gf: bool,
        skip_mvsearch_altref: bool,
    ) -> bool {
        if !(use_svc && force_zero_mode_spatial_ref && set_ref_frame_config) {
            return false;
        }
        (ref_frame as i32 == LAST_FRAME as i32 && skip_mvsearch_last)
            || (ref_frame as i32 == GOLDEN_FRAME as i32 && skip_mvsearch_gf)
            || (ref_frame as i32 == ALTREF_FRAME as i32 && skip_mvsearch_altref)
    }

    #[inline]
    pub(super) fn should_skip_rt_superres_gf(
        is_one_pass_rt: bool,
        enable_superres: bool,
        ref_frame: MV_REFERENCE_FRAME,
        frame_num_last_gf_refresh: i32,
        current_frame_number: u32,
    ) -> bool {
        is_one_pass_rt
            && enable_superres
            && ref_frame as i32 == GOLDEN_FRAME as i32
            && frame_num_last_gf_refresh < current_frame_number as i32 - 1
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn select_sb_size(
        superblock_size: aom_superblock_size_t,
        mode: MODE,
        deltaq_mode: DELTAQ_MODE,
        resize_mode: RESIZE_MODE,
        superres_mode: aom_superres_mode,
        cfg_width: i32,
        cfg_height: i32,
        content: aom_tune_content,
        tile_columns: i32,
        tile_rows: i32,
        row_mt: bool,
        max_threads: i32,
        speed: i32,
        width: i32,
        height: i32,
        number_spatial_layers: i32,
    ) -> BLOCK_SIZE {
        if superblock_size as u32 == AOM_SUPERBLOCK_SIZE_64X64 as u32 {
            return BLOCK_64X64;
        }
        if superblock_size as u32 == AOM_SUPERBLOCK_SIZE_128X128 as u32 {
            return BLOCK_128X128;
        }
        if mode as i32 == ALLINTRA as i32
            && (deltaq_mode as i32 == DELTA_Q_PERCEPTUAL_AI as i32
                || deltaq_mode as i32 == DELTA_Q_USER_RATING_BASED as i32)
        {
            return BLOCK_64X64;
        }
        if deltaq_mode as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
            return BLOCK_64X64;
        }
        c_assert!(
            superblock_size as u32 == AOM_SUPERBLOCK_SIZE_DYNAMIC as u32,
            c"oxcf->tool_cfg.superblock_size == AOM_SUPERBLOCK_SIZE_DYNAMIC",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            982,
            c"av1_select_sb_size"
        );
        if number_spatial_layers > 1 {
            return BLOCK_64X64;
        }
        if resize_mode as i32 != RESIZE_NONE as i32 {
            return if cfg_width.min(cfg_height) > 720 {
                BLOCK_128X128
            } else {
                BLOCK_64X64
            };
        }
        let min_dim = width.min(height);
        if mode as i32 == REALTIME as i32 {
            if content as u32 == AOM_CONTENT_SCREEN as u32 {
                let num_tiles = (1 << tile_columns) * (1 << tile_rows);
                if row_mt
                    && max_threads >= 4
                    && max_threads >= num_tiles
                    && min_dim >= 720
                    && width * height / (128 * 128 * num_tiles) < 40
                {
                    return BLOCK_64X64;
                }
                return if min_dim >= 720 {
                    BLOCK_128X128
                } else {
                    BLOCK_64X64
                };
            }
            return if min_dim > 720 {
                BLOCK_128X128
            } else {
                BLOCK_64X64
            };
        }
        if superres_mode as u32 == AOM_SUPERRES_NONE as u32
            && resize_mode as i32 == RESIZE_NONE as i32
        {
            let is_480p_or_lesser = min_dim <= 480;
            if speed >= 1 && is_480p_or_lesser {
                return BLOCK_64X64;
            }
            let is_1080p_or_lesser = min_dim <= 1080;
            if !is_480p_or_lesser
                && is_1080p_or_lesser
                && mode as i32 == GOOD as i32
                && row_mt
                && max_threads > 1
                && speed >= 5
            {
                return BLOCK_64X64;
            }
            let is_4k_or_larger = min_dim >= 2160;
            if mode as i32 == ALLINTRA as i32 && speed >= 9 && !is_4k_or_larger {
                return BLOCK_64X64;
            }
        }
        BLOCK_128X128
    }

    pub(super) fn compute_interp_filter_search_mask(
        last_frame_type: FRAME_TYPE,
        refresh_alt_ref: bool,
        selected: &[[i32; 3]; 8],
    ) -> u16 {
        let mut mask = ALLOW_ALL_INTERP_FILT_MASK as u16;
        if last_frame_type as i32 == KEY_FRAME as i32 || refresh_alt_ref {
            return mask;
        }
        let mut ref_total = [0_i32; 8];
        for r in LAST_FRAME as usize..=ALTREF_FRAME as usize {
            ref_total[r] = selected[r][0] + selected[r][1] + selected[r][2];
        }
        let ref_total_total = ref_total[LAST2_FRAME as usize]
            + ref_total[LAST3_FRAME as usize]
            + ref_total[GOLDEN_FRAME as usize]
            + ref_total[BWDREF_FRAME as usize]
            + ref_total[ALTREF2_FRAME as usize]
            + ref_total[ALTREF_FRAME as usize];

        for ifilter in 0..=MULTITAP_SHARP as usize {
            let last_score = selected[LAST_FRAME as usize][ifilter] * 30;
            if ref_total[LAST_FRAME as usize] != 0 && last_score <= ref_total[LAST_FRAME as usize] {
                let filter_score = selected[LAST2_FRAME as usize][ifilter] * 20
                    + selected[LAST3_FRAME as usize][ifilter] * 20
                    + selected[GOLDEN_FRAME as usize][ifilter] * 20
                    + selected[BWDREF_FRAME as usize][ifilter] * 10
                    + selected[ALTREF2_FRAME as usize][ifilter] * 10
                    + selected[ALTREF_FRAME as usize][ifilter] * 10;
                if filter_score < ref_total_total {
                    let filt_type = ifilter as i32 + SWITCHABLE_FILTERS as i32 * ifilter as i32;
                    let tmp = (!(1_i32 << filt_type) & 0xffff) as u16;
                    mask = (i32::from(mask) & (i32::from(tmp) & ALLOW_ALL_INTERP_FILT_MASK)) as u16;
                }
            }
        }
        mask
    }

    pub(super) fn resolve_sc_tools_decision(
        psnr0: f64,
        psnr1: f64,
        palette_pixel_num: i32,
        width: i32,
        height: i32,
        intrabc_used: bool,
        orig: ScToolsOrigDecision,
    ) -> ScToolsFinalDecision {
        let psnr_diff = psnr1 - psnr0;
        let palette_ratio = palette_pixel_num as f64 / (height * width) as f64;
        let psnr_diff_is_large = psnr_diff > STRICT_PSNR_DIFF_THRESH;
        let ratio_is_large = palette_ratio >= 0.0001_f64 && psnr_diff / palette_ratio > 4.0_f64;
        let ratio_is_large_2 =
            psnr_diff > 0.1_f64 && palette_ratio >= 0.05_f64 && psnr_diff / palette_ratio > 2.0_f64;
        if psnr_diff_is_large || ratio_is_large || ratio_is_large_2 {
            ScToolsFinalDecision {
                allow_screen_content_tools: true,
                allow_intrabc: orig.allow_intrabc || intrabc_used,
                use_screen_content_tools: 1,
                is_screen_content_type: 1,
            }
        } else {
            ScToolsFinalDecision {
                allow_screen_content_tools: orig.allow_screen_content_tools,
                allow_intrabc: orig.allow_intrabc,
                use_screen_content_tools: orig.use_screen_content_tools,
                is_screen_content_type: orig.is_screen_content_type,
            }
        }
    }

    #[inline]
    pub(super) fn should_skip_sc_tools_encoding(
        use_nonrd_pick_mode: bool,
        fwd_kf_enabled: bool,
        superres_mode: aom_superres_mode,
        mode: MODE,
        use_screen_content_tools_orig: i32,
        frame_type: FRAME_TYPE,
    ) -> bool {
        use_nonrd_pick_mode
            || fwd_kf_enabled
            || superres_mode as u32 != AOM_SUPERRES_NONE as u32
            || mode as i32 == REALTIME as i32
            || use_screen_content_tools_orig != 0
            || frame_type as i32 != KEY_FRAME as i32
    }

    #[inline]
    pub(super) fn quick_run_q_for_sc(is_lossless: bool, q_orig: i32) -> i32 {
        if is_lossless {
            q_orig
        } else {
            q_orig.max(244)
        }
    }

    pub(super) fn fix_interp_filter(
        interp_filter: InterpFilter,
        switchable_interp: &[[u32; 3]; 16],
    ) -> InterpFilter {
        if interp_filter as i32 != SWITCHABLE as i32 {
            return interp_filter;
        }
        let mut count = [0_i32; 3];
        let mut num_filters_used = 0_i32;
        for i in 0..SWITCHABLE_FILTERS as usize {
            for row in switchable_interp
                .iter()
                .take((SWITCHABLE_FILTERS as usize + 1) * 4)
            {
                count[i] = (count[i] as u32).wrapping_add(row[i]) as i32;
            }
            num_filters_used += i32::from(count[i] > 0);
        }
        if num_filters_used == 1 {
            for (i, &c) in count.iter().enumerate() {
                if c != 0 {
                    return i as InterpFilter;
                }
            }
        }
        interp_filter
    }

    #[inline]
    pub(super) fn advance_film_grain_random_seed(seed: u16) -> u16 {
        let next = (i32::from(seed) + 3381) as u16;
        if next == 0 {
            7391
        } else {
            next
        }
    }

    pub(super) fn update_and_decide_integer_mv(
        info: &mut ForceIntegerMVInfo,
        total_blocks: i32,
        matched_blocks: i32,
        perfect_blocks: i32,
    ) -> i32 {
        const THRESHOLD_CURRENT: f64 = 0.8_f64;
        const THRESHOLD_AVERAGE: f64 = 0.95_f64;
        const MAX_HISTORY_SIZE: i32 = 32;

        c_assert!(
            total_blocks > 0,
            c"T > 0",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            1442,
            c"av1_is_integer_mv"
        );
        let cs_rate = (matched_blocks + perfect_blocks) as f64 / total_blocks as f64;
        info.cs_rate_array[info.rate_index as usize] = cs_rate;
        info.rate_index = (info.rate_index + 1) % MAX_HISTORY_SIZE;
        info.rate_size = (info.rate_size + 1).min(MAX_HISTORY_SIZE);

        if cs_rate < THRESHOLD_CURRENT {
            return 0;
        }
        if matched_blocks == total_blocks {
            return 1;
        }
        let mut cs_average = 0.0_f64;
        for &rate in &info.cs_rate_array[..info.rate_size as usize] {
            cs_average += rate;
        }
        cs_average /= info.rate_size as f64;
        if cs_average < THRESHOLD_AVERAGE {
            return 0;
        }
        if total_blocks - matched_blocks - perfect_blocks < 0 {
            return 1;
        }
        if cs_average > 1.01_f64 {
            return 1;
        }
        0
    }

    #[inline]
    pub(super) fn ssim_var_to_rdmult_scale(mean_var: f64) -> f64 {
        let var = 67.035434_f64 * (1.0_f64 - (-0.0021489_f64 * mean_var).exp()) + 17.492222_f64;
        c_assert!(
            var > 17.0_f64 && var < 85.0_f64,
            c"var > 17.0 && var < 85.0",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            1532,
            c"av1_set_mb_ssim_rdmult_scaling"
        );
        var
    }

    #[inline]
    pub(super) fn normalize_ssim_rdmult_scales(factors: &mut [f64], log_sum: f64) {
        let mean_scale = (log_sum / factors.len() as f64).exp();
        for factor in factors {
            *factor /= mean_scale;
        }
    }

    #[inline]
    pub(super) fn get_enc_border_size(resize: bool, all_intra: bool, sb_size: BLOCK_SIZE) -> i32 {
        if resize {
            return AOM_BORDER_IN_PIXELS;
        }
        if all_intra {
            return AOM_ENC_ALLINTRA_BORDER;
        }
        i32::from(block_size_wide[sb_size as usize]) + 32
    }

    #[inline]
    pub(super) fn is_resize_needed(
        resize_mode: RESIZE_MODE,
        superres_mode: aom_superres_mode,
    ) -> bool {
        resize_mode as i32 != 0 || superres_mode as u32 != 0
    }

    #[inline]
    pub(super) fn equal_dimensions_and_border(a: FrameDimSummary, b: FrameDimSummary) -> i32 {
        i32::from(a == b)
    }

    #[inline]
    pub(super) fn size_in_mi(size: i32) -> i32 {
        let aligned_size = (size + ((1 << 3) - 1)) & !((1 << 3) - 1);
        aligned_size >> MI_SIZE_LOG2
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, and any non-null entry in `(*cpi).scaled_ref_buf`
// must point to valid frame buffers and encoder state.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_scaled_references(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let refresh_golden = (*cpi).refresh_frame.golden_frame;
    let mut release_golden = true;
    for i in 0..INTER_REFS_PER_FRAME as i32 {
        let buf = (*cpi).scaled_ref_buf[i as usize];
        let golden_ref = i == GOLDEN_FRAME as i32 - 1;
        if golden_ref
            && is_one_pass_rt_params(cpi) != 0
            && (*(*cpi).ppi).use_svc == 0
            && !buf.is_null()
        {
            let ref_0 = get_ref_frame_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
            let same_resoln = (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                == (*ref_0).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                && (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    == (*ref_0).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
            release_golden = refresh_golden || same_resoln;
        }
        if !buf.is_null() && (!golden_ref || release_golden) {
            (*buf).ref_count -= 1;
            (*cpi).scaled_ref_buf[i as usize] = ptr::null_mut();
        }
    }
}
static film_grain_test_vectors: [aom_film_grain_t; 16] = [
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [25, 136],
                [33, 144],
                [41, 160],
                [48, 168],
                [56, 136],
                [67, 128],
                [82, 144],
                [97, 152],
                [113, 144],
                [128, 176],
                [143, 168],
                [158, 176],
                [178, 184],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [16, 0],
                [20, 64],
                [28, 88],
                [60, 104],
                [90, 136],
                [105, 160],
                [134, 168],
                [168, 208],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 8,
            scaling_points_cr: [
                [16, 0],
                [28, 96],
                [56, 80],
                [66, 96],
                [80, 104],
                [108, 96],
                [122, 112],
                [137, 112],
                [169, 176],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 11,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                0, 0, -58, 0, 0, 0, -76, 100, -43, 0, -51, 82, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, -49, 0, 0, 0, -36, 22, -30, 0, -38, 7, 39, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, -47, 0, 0, 0, -31, 31, -25, 0, -32, 13, -100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 247,
            cb_luma_mult: 192,
            cb_offset: 18,
            cr_mult: 229,
            cr_luma_mult: 192,
            cr_offset: 54,
            overlap_flag: 0,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 64],
                [255, 64],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 64],
                [255, 64],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 192],
                [255, 192],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 128],
                [255, 128],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 128],
                [255, 128],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                4, -7, 2, 4, 12, -12, 5, -8, 6, 8, -19, -16, 19, -10, -2, 17, -42, 58, -2, -13, 9,
                14, -36, 67, 0,
            ],
            ar_coeffs_cr: [
                4, -7, 2, 4, 12, -12, 5, -8, 6, 8, -19, -16, 19, -10, -2, 17, -42, 58, -2, -13, 9,
                14, -36, 67, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 1,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [24, 137],
                [53, 146],
                [63, 155],
                [78, 155],
                [107, 150],
                [122, 147],
                [136, 147],
                [166, 153],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 9,
            scaling_points_cb: [
                [16, 0],
                [20, 72],
                [27, 82],
                [33, 91],
                [69, 121],
                [95, 143],
                [108, 154],
                [134, 169],
                [147, 177],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [16, 0],
                [24, 95],
                [54, 93],
                [65, 94],
                [79, 98],
                [109, 107],
                [124, 119],
                [139, 136],
                [169, 170],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                7, -9, 2, 4, 7, -12, 7, -18, 18, -30, -27, -42, 13, -20, 7, -18, 6, 107, 55, -2,
                -4, -9, -22, 113,
            ],
            ar_coeffs_cb: [
                -3, -1, -4, 3, -6, -2, 3, 1, -4, -10, -10, -5, -5, -3, -1, -13, -28, -25, -31, -6,
                -4, 14, -64, 66, 0,
            ],
            ar_coeffs_cr: [
                0, 4, -3, 13, 0, 1, -3, 0, -3, -10, -68, -4, -2, -5, 2, -3, -20, 62, -31, 0, -4,
                -1, -8, -29, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 0,
            scaling_points_y: [
                [0, 64],
                [255, 64],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 96],
                [32, 90],
                [64, 83],
                [96, 76],
                [128, 68],
                [159, 59],
                [191, 48],
                [223, 34],
                [255, 0],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [0, 0],
                [32, 34],
                [64, 48],
                [96, 59],
                [128, 68],
                [159, 76],
                [191, 83],
                [223, 90],
                [255, 96],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                -2, 2, -5, 7, -6, 4, -2, -1, 1, -2, 0, -2, 2, -3, -5, 13, -13, 6, -14, 8, -1, 18,
                -36, 58, 0,
            ],
            ar_coeffs_cr: [
                -2, -1, -3, 14, -4, -1, -3, 0, -1, 7, -31, 7, 2, 0, 1, 0, -7, 50, -8, -2, 2, 2, 2,
                -4, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 1063,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [20, 92],
                [39, 88],
                [59, 84],
                [78, 80],
                [98, 75],
                [118, 70],
                [137, 65],
                [157, 60],
                [177, 53],
                [196, 46],
                [216, 38],
                [235, 27],
                [255, 0],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 2754,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 0],
                [20, 27],
                [39, 38],
                [59, 46],
                [78, 53],
                [98, 60],
                [118, 65],
                [137, 70],
                [157, 75],
                [177, 80],
                [196, 84],
                [216, 88],
                [235, 92],
                [255, 96],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 62],
                [255, 62],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 62],
                [255, 62],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 11,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, -2, -2, 8, 5, -1, 1, -1, 5, 16, -33, -9, 6, -1, -3, 10, -47, 63, 0, -15, 3, 11,
                -42, 75, -69,
            ],
            ar_coeffs_cr: [
                1, -1, -1, 9, 5, 0, 1, -1, 5, 15, -32, -10, 8, -2, -4, 11, -46, 62, 1, -16, 3, 13,
                -43, 75, -55,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 0,
            scaling_points_y: [
                [0, 48],
                [255, 48],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 127, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 48],
                [255, 48],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 2,
            scaling_points_cr: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 2,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                -7, -6, -48, -22, 2, -3, -45, 73, -11, -26, -52, 76, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0,
            ],
            ar_coeffs_cr: [
                -7, -6, -48, -22, 2, -3, -45, 73, -11, -26, -52, 76, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 0,
            scaling_points_y: [
                [0, 32],
                [255, 32],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 2,
            scaling_points_cb: [
                [0, 48],
                [32, 45],
                [64, 42],
                [96, 38],
                [128, 34],
                [159, 29],
                [191, 24],
                [223, 17],
                [255, 0],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [0, 0],
                [32, 17],
                [64, 24],
                [96, 29],
                [128, 34],
                [159, 38],
                [191, 42],
                [223, 45],
                [255, 48],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 10,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                7, -9, 2, 4, 7, -12, 7, -18, 18, -30, -27, -42, 13, -20, 7, -18, 6, 107, 55, -2,
                -4, -9, -22, 113,
            ],
            ar_coeffs_cb: [
                -3, -1, -4, 3, -6, -2, 3, 1, -4, -10, -10, -5, -5, -3, -1, -13, -28, -25, -31, -6,
                -4, 14, -64, 66, 0,
            ],
            ar_coeffs_cr: [
                0, 4, -3, 13, 0, 1, -3, 0, -3, -10, -68, -4, -2, -5, 2, -3, -20, 62, -31, 0, -4,
                -1, -8, -29, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 1357,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [24, 49],
                [39, 69],
                [46, 84],
                [53, 91],
                [63, 100],
                [78, 114],
                [92, 134],
                [164, 139],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 9,
            scaling_points_cb: [
                [16, 0],
                [20, 31],
                [26, 42],
                [33, 54],
                [40, 65],
                [47, 72],
                [56, 85],
                [84, 123],
                [152, 157],
                [0; 2],
            ],
            num_cb_points: 9,
            scaling_points_cr: [
                [16, 0],
                [25, 14],
                [39, 33],
                [47, 40],
                [54, 47],
                [64, 62],
                [79, 76],
                [94, 83],
                [167, 101],
                [0; 2],
            ],
            num_cr_points: 9,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                0, 0, -58, 0, 0, 0, -76, 100, -43, 0, -51, 82, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, -49, 0, 0, 0, -36, 22, -30, 0, -38, 7, 39, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, -47, 0, 0, 0, -31, 31, -25, 0, -32, 13, -100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 0,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 48],
                [20, 46],
                [39, 44],
                [59, 42],
                [78, 40],
                [98, 38],
                [118, 35],
                [137, 33],
                [157, 30],
                [177, 27],
                [196, 23],
                [216, 19],
                [235, 13],
                [255, 0],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 0],
                [20, 13],
                [39, 19],
                [59, 23],
                [78, 27],
                [98, 30],
                [118, 33],
                [137, 35],
                [157, 38],
                [177, 40],
                [196, 42],
                [216, 44],
                [235, 46],
                [255, 48],
            ],
            num_y_points: 14,
            scaling_points_cb: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 0],
                [255, 0],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 10,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                10, -30, -20, -39, 1, -24, 12, 103, 60, -9, -24, 113, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeffs_cb: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeffs_cr: [
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            ar_coeff_shift: 8,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 1,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 1,
            scaling_points_cb: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 0,
            scaling_points_cr: [
                [0, 96],
                [255, 96],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 0,
            scaling_shift: 11,
            ar_coeff_lag: 2,
            ar_coeffs_y: [
                5, -15, -10, -19, 0, -12, 6, 51, 30, -5, -12, 56, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0,
            ],
            ar_coeffs_cb: [
                2, 2, -24, -5, 1, 1, -18, 37, -2, 0, -15, 39, -70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0,
            ],
            ar_coeffs_cr: [
                2, 3, -24, -5, -1, 0, -18, 38, -2, 0, -15, 39, -55, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 1,
            grain_scale_shift: 0,
            random_seed: 45231,
        };
        init
    },
    {
        let init = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [
                [16, 0],
                [58, 126],
                [87, 120],
                [97, 122],
                [112, 125],
                [126, 131],
                [141, 139],
                [199, 153],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
                [0; 2],
            ],
            num_y_points: 8,
            scaling_points_cb: [
                [16, 0],
                [59, 68],
                [66, 76],
                [73, 82],
                [79, 85],
                [86, 86],
                [151, 95],
                [192, 101],
                [0; 2],
                [0; 2],
            ],
            num_cb_points: 8,
            scaling_points_cr: [
                [16, 0],
                [59, 64],
                [89, 80],
                [99, 86],
                [114, 90],
                [129, 93],
                [144, 97],
                [203, 85],
                [0; 2],
                [0; 2],
            ],
            num_cr_points: 8,
            scaling_shift: 10,
            ar_coeff_lag: 3,
            ar_coeffs_y: [
                4, 1, 3, 0, 1, -3, 8, -3, 7, -23, 1, -25, 0, -10, 6, -17, -4, 53, 36, 5, -5, -17,
                8, 66,
            ],
            ar_coeffs_cb: [
                0, -2, -2, 8, 5, -1, 1, -1, 5, 16, -33, -9, 6, -1, -3, 10, -47, 63, 0, -15, 3, 11,
                -42, 75, -69,
            ],
            ar_coeffs_cr: [
                1, -1, -1, 9, 5, 0, 1, -1, 5, 15, -32, -10, 8, -2, -4, 11, -46, 62, 1, -16, 3, 13,
                -43, 75, -55,
            ],
            ar_coeff_shift: 7,
            cb_mult: 128,
            cb_luma_mult: 192,
            cb_offset: 256,
            cr_mult: 128,
            cr_luma_mult: 192,
            cr_offset: 256,
            overlap_flag: 1,
            clip_to_restricted_range: 0,
            bit_depth: 8,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 2,
            random_seed: 45231,
        };
        init
    },
];
pub static default_tx_type_probs: [[[i32; 16]; 19]; 7] = [
    [
        [221, 189, 214, 292, 0, 0, 0, 0, 0, 2, 38, 68, 0, 0, 0, 0],
        [262, 203, 216, 239, 0, 0, 0, 0, 0, 1, 37, 66, 0, 0, 0, 0],
        [315, 231, 239, 226, 0, 0, 0, 0, 0, 13, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [222, 188, 214, 287, 0, 0, 0, 0, 0, 2, 50, 61, 0, 0, 0, 0],
        [256, 182, 205, 282, 0, 0, 0, 0, 0, 2, 21, 76, 0, 0, 0, 0],
        [281, 214, 217, 222, 0, 0, 0, 0, 0, 1, 48, 41, 0, 0, 0, 0],
        [263, 194, 225, 225, 0, 0, 0, 0, 0, 2, 15, 100, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [170, 192, 242, 293, 0, 0, 0, 0, 0, 1, 68, 58, 0, 0, 0, 0],
        [199, 210, 213, 291, 0, 0, 0, 0, 0, 1, 14, 96, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            106, 69, 107, 278, 9, 15, 20, 45, 49, 23, 23, 88, 36, 74, 25, 57,
        ],
        [
            105, 72, 81, 98, 45, 49, 47, 50, 56, 72, 30, 81, 33, 95, 27, 83,
        ],
        [
            211, 105, 109, 120, 57, 62, 43, 49, 52, 58, 42, 116, 0, 0, 0, 0,
        ],
        [1008, 0, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            131, 57, 98, 172, 19, 40, 37, 64, 69, 22, 41, 52, 51, 77, 35, 59,
        ],
        [
            176, 83, 93, 202, 22, 24, 28, 47, 50, 16, 12, 93, 26, 76, 17, 59,
        ],
        [
            136, 72, 89, 95, 46, 59, 47, 56, 61, 68, 35, 51, 32, 82, 26, 69,
        ],
        [
            122, 80, 87, 105, 49, 47, 46, 46, 57, 52, 13, 90, 19, 103, 15, 93,
        ],
        [1009, 0, 0, 0, 0, 0, 0, 0, 0, 15, 0, 0, 0, 0, 0, 0],
        [1011, 0, 0, 0, 0, 0, 0, 0, 0, 13, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            202, 20, 84, 114, 14, 60, 41, 79, 99, 21, 41, 15, 50, 84, 34, 66,
        ],
        [
            196, 44, 23, 72, 30, 22, 28, 57, 67, 13, 4, 165, 15, 148, 9, 131,
        ],
        [882, 0, 0, 0, 0, 0, 0, 0, 0, 142, 0, 0, 0, 0, 0, 0],
        [840, 0, 0, 0, 0, 0, 0, 0, 0, 184, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
    ],
    [
        [
            213, 110, 141, 269, 12, 16, 15, 19, 21, 11, 38, 68, 22, 29, 16, 24,
        ],
        [
            216, 119, 128, 143, 38, 41, 26, 30, 31, 30, 42, 70, 23, 36, 19, 32,
        ],
        [
            367, 149, 154, 154, 38, 35, 17, 21, 21, 10, 22, 36, 0, 0, 0, 0,
        ],
        [1022, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            219, 96, 127, 191, 21, 40, 25, 32, 34, 18, 45, 45, 33, 39, 26, 33,
        ],
        [
            296, 99, 122, 198, 23, 21, 19, 24, 25, 13, 20, 64, 23, 32, 18, 27,
        ],
        [
            275, 128, 142, 143, 35, 48, 23, 30, 29, 18, 42, 36, 18, 23, 14, 20,
        ],
        [
            239, 132, 166, 175, 36, 27, 19, 21, 24, 14, 13, 85, 9, 31, 8, 25,
        ],
        [1022, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0],
        [1022, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            309, 25, 79, 59, 25, 80, 34, 53, 61, 25, 49, 23, 43, 64, 36, 59,
        ],
        [
            270, 57, 40, 54, 50, 42, 41, 53, 56, 28, 17, 81, 45, 86, 34, 70,
        ],
        [1005, 0, 0, 0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0],
        [992, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            133, 63, 55, 83, 57, 87, 58, 72, 68, 16, 24, 35, 29, 105, 25, 114,
        ],
        [
            131, 75, 74, 60, 71, 77, 65, 66, 73, 33, 21, 79, 20, 83, 18, 78,
        ],
        [276, 95, 82, 58, 86, 93, 63, 60, 64, 17, 38, 92, 0, 0, 0, 0],
        [1006, 0, 0, 0, 0, 0, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            147, 49, 75, 78, 50, 97, 60, 67, 76, 17, 42, 35, 31, 93, 27, 80,
        ],
        [
            157, 49, 58, 75, 61, 52, 56, 67, 69, 12, 15, 79, 24, 119, 11, 120,
        ],
        [
            178, 69, 83, 77, 69, 85, 72, 77, 77, 20, 35, 40, 25, 48, 23, 46,
        ],
        [
            174, 55, 64, 57, 73, 68, 62, 61, 75, 15, 12, 90, 17, 99, 16, 86,
        ],
        [1008, 0, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0],
        [1018, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            266, 31, 63, 64, 21, 52, 39, 54, 63, 30, 52, 31, 48, 89, 46, 75,
        ],
        [
            272, 26, 32, 44, 29, 31, 32, 53, 51, 13, 13, 88, 22, 153, 16, 149,
        ],
        [923, 0, 0, 0, 0, 0, 0, 0, 0, 101, 0, 0, 0, 0, 0, 0],
        [969, 0, 0, 0, 0, 0, 0, 0, 0, 55, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
    [
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
        [
            64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
        ],
    ],
    [
        [
            158, 92, 125, 298, 12, 15, 20, 29, 31, 12, 29, 67, 34, 44, 23, 35,
        ],
        [
            147, 94, 103, 123, 45, 48, 38, 41, 46, 48, 37, 78, 33, 63, 27, 53,
        ],
        [
            268, 126, 125, 136, 54, 53, 31, 38, 38, 33, 35, 87, 0, 0, 0, 0,
        ],
        [1018, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            159, 72, 103, 194, 20, 35, 37, 50, 56, 21, 39, 40, 51, 61, 38, 48,
        ],
        [
            259, 86, 95, 188, 32, 20, 25, 34, 37, 13, 12, 85, 25, 53, 17, 43,
        ],
        [
            189, 99, 113, 123, 45, 59, 37, 46, 48, 44, 39, 41, 31, 47, 26, 37,
        ],
        [
            175, 110, 113, 128, 58, 38, 33, 33, 43, 29, 13, 100, 14, 68, 12, 57,
        ],
        [1017, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0],
        [1019, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [
            208, 22, 84, 101, 21, 59, 44, 70, 90, 25, 59, 13, 64, 67, 49, 48,
        ],
        [
            277, 52, 32, 63, 43, 26, 33, 48, 54, 11, 6, 130, 18, 119, 11, 101,
        ],
        [963, 0, 0, 0, 0, 0, 0, 0, 0, 61, 0, 0, 0, 0, 0, 0],
        [979, 0, 0, 0, 0, 0, 0, 0, 0, 45, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        [1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ],
];
pub static default_obmc_probs: [[i32; 22]; 7] = [
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0, 0, 0, 106, 90, 90, 97, 67, 59, 70, 28, 30, 38, 16, 16, 16, 0, 0, 44, 50, 26, 25,
    ],
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0, 0, 0, 98, 93, 97, 68, 82, 85, 33, 30, 33, 16, 16, 16, 16, 0, 0, 43, 37, 26, 16,
    ],
    [
        0, 0, 0, 91, 80, 76, 78, 55, 49, 24, 16, 16, 16, 16, 16, 16, 0, 0, 29, 45, 16, 38,
    ],
    [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ],
    [
        0, 0, 0, 103, 89, 89, 89, 62, 63, 76, 34, 35, 32, 19, 16, 16, 0, 0, 49, 55, 29, 19,
    ],
];
pub static default_warped_probs: [i32; 7] = [64, 64, 64, 64, 64, 64, 64];
pub static default_switchable_interp_probs: [[[i32; 3]; 16]; 7] = [
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
    [
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
        [512, 512, 512],
    ],
];
// SAFETY: `cpi` and `(*cpi).ppi` must be valid and initialized; `(*cpi).enc_seg.map`
// must be writable for `mi_rows * mi_cols` bytes when segmentation is reset.
unsafe fn configure_static_seg_features(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let rc = &raw const (*cpi).rc;
    let seg = &raw mut (*cm).seg;
    let avg_q = (*(*cpi).ppi).p_rc.avg_q;
    let high_q = avg_q > 48.0_f64;
    let seg_map_len = ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize;

    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
        ptr::write_bytes((*cpi).enc_seg.map, 0, seg_map_len);
        (*seg).update_map = 0;
        (*seg).update_data = 0;
        av1_disable_segmentation(seg);
        av1_clearall_segfeatures(seg);
    } else if (*cpi).refresh_frame.alt_ref_frame {
        ptr::write_bytes((*cpi).enc_seg.map, 0, seg_map_len);
        (*seg).update_map = 0;
        (*seg).update_data = 0;
        av1_disable_segmentation(seg);
        av1_clearall_segfeatures(seg);
        if (*seg).enabled != 0 {
            (*seg).update_map = 1;
            (*seg).update_data = 1;
            let qi_delta =
                av1_compute_qdelta(rc, avg_q, avg_q * 0.875_f64, (*(*cm).seq_params).bit_depth);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_Q as SEG_LVL_FEATURES, qi_delta - 2);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES, -2);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES, -2);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES, -2);
            av1_set_segdata(seg, 1, SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES, -2);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
        }
    } else if (*seg).enabled != 0 {
        if (*rc).frames_since_golden == 0 {
            av1_disable_segmentation(seg);
            ptr::write_bytes((*cpi).enc_seg.map, 0, seg_map_len);
            (*seg).update_map = 0;
            (*seg).update_data = 0;
            av1_clearall_segfeatures(seg);
        } else if (*rc).is_src_frame_alt_ref != 0 {
            av1_enable_segfeature(seg, 0, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, 1, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
            av1_clear_segdata(seg, 0, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
            av1_set_segdata(
                seg,
                0,
                SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
                ALTREF_FRAME as i32,
            );
            av1_clear_segdata(seg, 1, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
            av1_set_segdata(
                seg,
                1,
                SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
                ALTREF_FRAME as i32,
            );
            if high_q {
                av1_enable_segfeature(seg, 0, SEG_LVL_SKIP as SEG_LVL_FEATURES);
                av1_enable_segfeature(seg, 1, SEG_LVL_SKIP as SEG_LVL_FEATURES);
            }
            (*seg).update_data = 1;
        } else {
            (*seg).update_map = 0;
            (*seg).update_data = 0;
        }
    }
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid; when ROI is enabled and active,
// `(*cpi).enc_seg.map` and `(*cpi).roi.roi_map` must be valid for
// `mi_rows * mi_cols` bytes and non-overlapping.
pub unsafe extern "C-unwind" fn av1_apply_roi_map(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let seg = &raw mut (*cm).seg;
    let roi = &raw mut (*cpi).roi;
    if core::should_skip_roi_map(
        (*roi).enabled,
        (*cpi).active_map.enabled,
        (*cpi).oxcf.speed,
        (*cpi).oxcf.mode,
    ) {
        (*roi).enabled = 0;
        (*roi).delta_qp_enabled = 0;
        (*roi).reference_enabled = 0;
        return;
    }

    let delta_q = (*roi).delta_q;
    let delta_lf = (*roi).delta_lf;
    let skip = (*roi).skip;
    let ref_frame = (*roi).ref_frame;
    let base_qindex = (*cm).quant_params.base_qindex;
    let mut qindex = base_qindex;
    let mut skip_enabled = false;
    let is_intra_only = frame_is_intra_only(cm) != 0;

    (*roi).reference_enabled = 0;
    (*roi).delta_qp_enabled = 0;
    av1_enable_segmentation(seg);
    av1_clearall_segfeatures(seg);
    let seg_map_len = ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize;
    ptr::copy_nonoverlapping((*roi).roi_map, (*cpi).enc_seg.map, seg_map_len);

    for i in 0..MAX_SEGMENTS {
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_SKIP as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES);
        av1_disable_segfeature(seg, i, SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES);

        let idx = i as usize;
        let action = core::evaluate_roi_segment(
            delta_q[idx],
            delta_lf[idx],
            skip[idx],
            ref_frame[idx],
            base_qindex,
            &mut qindex,
            (*cpi).rc.best_quality,
            (*cpi).rc.worst_quality,
            is_intra_only,
            (*cpi).ref_frame_flags,
        );
        if action.delta_q != 0 {
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
            av1_set_segdata(seg, i, SEG_LVL_ALT_Q as SEG_LVL_FEATURES, action.delta_q);
            (*roi).delta_qp_enabled = 1;
        }
        if action.early_return_delta_lf {
            return;
        }
        if action.enable_skip {
            av1_enable_segfeature(seg, i, SEG_LVL_SKIP as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES);
            av1_enable_segfeature(seg, i, SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES);
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                i,
                SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            skip_enabled = true;
        }
        if let Some(rf) = action.ref_frame {
            av1_enable_segfeature(seg, i, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
            av1_set_segdata(seg, i, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES, rf);
            (*roi).reference_enabled = 1;
        }
    }

    if (*roi).delta_qp_enabled != 0 || skip_enabled || (*roi).reference_enabled != 0 {
        (*roi).enabled = 1;
        if (*roi).delta_qp_enabled != 0 {
            (*roi).rdmult_delta_qp = av1_compute_rd_mult(
                qindex,
                (*(*cm).seq_params).bit_depth,
                (*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize],
                0,
                15,
                INTER_FRAME as FRAME_TYPE,
                (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
                is_stat_consumption_stage(cpi),
                (*cpi).oxcf.tune_cfg.tuning,
                (*cpi).oxcf.mode,
            );
        }
    } else {
        av1_disable_segmentation(seg);
        (*roi).enabled = 0;
    }
}

// SAFETY: `cpi` must be valid; when `active_map.update != 0 && active_map.enabled != 0`,
// `enc_seg.map` and `active_map.map` must be valid non-overlapping buffers of
// `mi_rows * mi_cols` bytes.
pub unsafe extern "C-unwind" fn av1_apply_active_map(cpi: *mut AV1_COMP) {
    let seg = &raw mut (*cpi).common.seg;
    c_assert!(
        0 == 0,
        c"AM_SEGMENT_ID_ACTIVE == CR_SEGMENT_ID_BASE",
        c"upstream/aom/av1/encoder/encoder_utils.c",
        543,
        c"av1_apply_active_map"
    );
    if frame_is_intra_only(&raw const (*cpi).common) != 0 || (*cpi).rc.percent_blocks_inactive == 0
    {
        (*cpi).active_map.enabled = 0;
        (*cpi).active_map.update = 1;
    }
    if (*cpi).active_map.update != 0 {
        if (*cpi).active_map.enabled != 0 {
            let num_mis =
                ((*cpi).common.mi_params.mi_rows * (*cpi).common.mi_params.mi_cols) as usize;
            ptr::copy_nonoverlapping((*cpi).active_map.map, (*cpi).enc_seg.map, num_mis);
            av1_enable_segmentation(seg);
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_SKIP as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES,
            );
            av1_enable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
            av1_set_segdata(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES,
                -MAX_LOOP_FILTER,
            );
        } else {
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_SKIP as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_H as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_Y_V as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_U as SEG_LVL_FEATURES,
            );
            av1_disable_segfeature(
                seg,
                AM_SEGMENT_ID_INACTIVE,
                SEG_LVL_ALT_LF_V as SEG_LVL_FEATURES,
            );
            if (*seg).enabled != 0 {
                (*seg).update_data = 1;
                (*seg).update_map = 1;
            }
        }
        (*cpi).active_map.update = 0;
    }
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid, with `tpl_frame[gf_frame_index]`
// and its `tpl_stats_ptr` valid for the frame's TPL grid when `is_valid != 0`.
unsafe fn process_tpl_stats_frame(cpi: *mut AV1_COMP) {
    let ppi = (*cpi).ppi;
    let gf_group = &raw mut (*ppi).gf_group;
    let cm = &raw mut (*cpi).common;
    c_assert!(
        !((*gf_group).size > 0) || ((*cpi).gf_frame_index as i32) < (*gf_group).size,
        c"IMPLIES(gf_group->size > 0, cpi->gf_frame_index < gf_group->size)",
        c"upstream/aom/av1/encoder/encoder_utils.c",
        593,
        c"process_tpl_stats_frame"
    );
    let tpl_idx = (*cpi).gf_frame_index as isize;
    let tpl_data = &raw mut (*ppi).tpl_data;
    let tpl_frame = (*tpl_data).tpl_frame.offset(tpl_idx);
    if (*tpl_frame).is_valid == 0 {
        return;
    }
    let tpl_stats = (*tpl_frame).tpl_stats_ptr;
    let r0_opt = core::compute_tpl_frame_r0(
        (*cm).mi_params.mi_rows,
        (*cm).superres_upscaled_width,
        (*cm).superres_scale_denominator,
        (*tpl_frame).stride,
        (*tpl_data).tpl_stats_block_mis_log2,
        (*tpl_frame).base_rdmult,
        |pos| {
            let s = tpl_stats.offset(pos as isize);
            core::TplBlockSample {
                srcrf_dist: (*s).srcrf_dist,
                recrf_dist: (*s).recrf_dist,
                mc_dep_rate: (*s).mc_dep_rate,
                mc_dep_dist: (*s).mc_dep_dist,
            }
        },
    );
    let Some(r0) = r0_opt else {
        (*tpl_frame).is_valid = 0;
        return;
    };
    (*cpi).rd.r0 = r0;
    if is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index as u8) != 0 {
        if (*ppi).lap_enabled != 0 {
            let min_boost_factor = ((*ppi).p_rc.baseline_gf_interval as f64).sqrt();
            let proj = av1_get_gfu_boost_projection_factor(
                min_boost_factor,
                MAX_GFUBOOST_FACTOR,
                (*ppi).p_rc.num_stats_required_for_gfu_boost,
            );
            let gfu_boost = core::boost_from_projection_factor(proj, r0);
            (*ppi).p_rc.gfu_boost = core::combine_prior_with_tpl_boost(
                min_boost_factor,
                MAX_BOOST_COMBINE_FACTOR,
                (*ppi).p_rc.gfu_boost,
                gfu_boost,
                (*ppi).p_rc.num_stats_used_for_gfu_boost,
            );
        } else {
            let gfu_boost = (200.0_f64 * (*tpl_data).r0_adjust_factor / r0) as i32;
            if (*cpi).oxcf.algo_cfg.sharpness == 3
                && (*gf_group).update_type[(*cpi).gf_frame_index as usize] as i32
                    != KF_UPDATE as i32
            {
                (*ppi).p_rc.gfu_boost = gfu_boost;
                let rc = &raw mut (*cpi).rc;
                av1_gop_bit_allocation(
                    cpi,
                    rc,
                    gf_group,
                    i32::from((*rc).frames_since_key == 0),
                    i32::from((*gf_group).arf_index != -1),
                    (*ppi).p_rc.gf_group_bits,
                );
                av1_setup_target_rate(cpi);
            } else {
                (*ppi).p_rc.gfu_boost = core::combine_prior_with_tpl_boost(
                    MIN_BOOST_COMBINE_FACTOR,
                    MAX_BOOST_COMBINE_FACTOR,
                    (*ppi).p_rc.gfu_boost,
                    gfu_boost,
                    (*cpi).rc.frames_to_key,
                );
            }
        }
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, `q`, `bottom_index`, and `top_index` must be
// valid writable pointers.
pub unsafe extern "C-unwind" fn av1_set_size_dependent_vars(
    cpi: *mut AV1_COMP,
    q: *mut i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) {
    let cm = &raw mut (*cpi).common;
    let ppi = (*cpi).ppi;
    av1_set_speed_features_framesize_dependent(cpi, (*cpi).speed);
    let gf_group = &raw mut (*ppi).gf_group;
    let gf_idx = (*cpi).gf_frame_index as usize;
    if (*cpi).oxcf.algo_cfg.enable_tpl_model
        && av1_tpl_stats_ready(&raw mut (*ppi).tpl_data, gf_idx as i32) != 0
    {
        process_tpl_stats_frame(cpi);
        av1_tpl_rdmult_setup(cpi);
    }

    if (*cpi).oxcf.q_cfg.use_fixed_qp_offsets == 2 && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as u32
    {
        let cq = (*cpi).oxcf.rc_cfg.cq_level;
        *q = cq;
        *bottom_index = cq;
        *top_index = cq;
        (*ppi).p_rc.arf_q = cq;
    } else {
        *q = av1_rc_pick_q_and_bounds(
            cpi,
            (*cm).width,
            (*cm).height,
            gf_idx as i32,
            bottom_index,
            top_index,
        );
        if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CBR as u32 && (*cpi).rc.force_max_q != 0 {
            *q = (*cpi).rc.worst_quality;
            (*cpi).rc.force_max_q = 0;
        }
        if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as u32
            && (*(*ppi).tpl_data.tpl_frame.add(gf_idx)).is_valid != 0
            && is_lossless_requested(&raw mut (*cpi).oxcf.rc_cfg) == 0
        {
            let rc_cfg = &raw const (*cpi).oxcf.rc_cfg;
            let tpl_q = av1_tpl_get_q_index(
                &raw mut (*ppi).tpl_data,
                gf_idx as i32,
                (*cpi).rc.active_worst_quality,
                (*(*cm).seq_params).bit_depth,
            );
            let clamped = clamp(tpl_q, (*rc_cfg).best_allowed_q, (*rc_cfg).worst_allowed_q);
            *q = clamped;
            *bottom_index = clamped;
            *top_index = clamped;
            if (*gf_group).update_type[gf_idx] as i32 == ARF_UPDATE as i32 {
                (*ppi).p_rc.arf_q = clamped;
            }
        }
        if (*cpi).oxcf.q_cfg.use_fixed_qp_offsets == 1
            && (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as u32
        {
            if is_frame_tpl_eligible(gf_group, gf_idx as u8) != 0 {
                let qstep_ratio = core::compute_fixed_qp_offset_qstep_ratio(
                    (*ppi).p_rc.baseline_gf_interval,
                    (*cpi).rc.active_worst_quality,
                );
                let picked = av1_get_q_index_from_qstep_ratio(
                    (*cpi).rc.active_worst_quality,
                    qstep_ratio,
                    (*(*cm).seq_params).bit_depth,
                );
                *q = picked;
                *bottom_index = picked;
                *top_index = picked;
                let ut = (*gf_group).update_type[gf_idx] as i32;
                if ut == ARF_UPDATE as i32 || ut == KF_UPDATE as i32 || ut == GF_UPDATE as i32 {
                    (*ppi).p_rc.arf_q = picked;
                }
            } else if (*gf_group).layer_depth[gf_idx] < (*gf_group).max_layer_depth {
                let arf_q = core::compute_layer_arf_q(
                    (*ppi).p_rc.arf_q,
                    (*gf_group).layer_depth[gf_idx],
                    (*cpi).oxcf.rc_cfg.cq_level,
                );
                *q = arf_q;
                *bottom_index = arf_q;
                *top_index = arf_q;
            }
        }
    }

    if is_stat_consumption_stage_twopass(cpi) != 0 && (*cpi).sf.hl_sf.static_segmentation != 0 {
        configure_static_seg_features(cpi);
    }
    if (*cpi).oxcf.rc_cfg.force_max_q != 0 || (*cpi).oxcf.rc_cfg.over_shoot_pct == 0 {
        *top_index = MAXQ;
    }
    if (*cpi).oxcf.rc_cfg.under_shoot_pct == 0 {
        *bottom_index = MINQ;
    }
}

// SAFETY: `ppi` and `oxcf` must point to valid, initialized structs.
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters_seq(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) {
    let tune_cfg = &raw const (*oxcf).tune_cfg;
    (*ppi).seq_params.film_grain_params_present = core::seq_film_grain_present(
        (*tune_cfg).film_grain_test_vector,
        !(*tune_cfg).film_grain_table_filename.is_null(),
        (*tune_cfg).content,
        (*oxcf).noise_level,
    );
}

// SAFETY: `cpi`, `(*cpi).common.seq_params`, `(*cpi).common.error`, and `oxcf`
// must point to valid initialized structs.
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters(
    cpi: *mut AV1_COMP,
    oxcf: *const AV1EncoderConfig,
) {
    let cm = &raw mut (*cpi).common;
    let tune_cfg = &raw const (*oxcf).tune_cfg;
    if !(*cpi).film_grain_table.is_null() {
        aom_film_grain_table_free((*cpi).film_grain_table);
        aom_free((*cpi).film_grain_table as *mut c_void);
        (*cpi).film_grain_table = ptr::null_mut();
    }
    if (*tune_cfg).film_grain_test_vector != 0 {
        if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 {
            let mut params =
                film_grain_test_vectors[((*tune_cfg).film_grain_test_vector - 1) as usize];
            if (*oxcf).tool_cfg.enable_monochrome {
                core::reset_film_grain_chroma_params(&mut params);
            }
            params.bit_depth = (*(*cm).seq_params).bit_depth as u32;
            if (*(*cm).seq_params).color_range == AOM_CR_FULL_RANGE as i32 {
                params.clip_to_restricted_range = 0;
            }
            (*cm).film_grain_params = params;
        }
    } else if !(*tune_cfg).film_grain_table_filename.is_null() {
        c_assert!(
            (*(*cm).error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            816,
            c"av1_update_film_grain_parameters"
        );
        (*cpi).film_grain_table = aom_calloc(1, ::core::mem::size_of::<aom_film_grain_table_t>())
            as *mut aom_film_grain_table_t;
        if (*cpi).film_grain_table.is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->film_grain_table at %s:%d\0" as *const u8
                        as *const c_char,
                    b"upstream/aom/av1/encoder/encoder_utils.c\0" as *const u8 as *const c_char,
                    816,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cpi->film_grain_table\0" as *const u8 as *const c_char,
                );
            }
        }
        aom_film_grain_table_read(
            (*cpi).film_grain_table,
            (*tune_cfg).film_grain_table_filename,
            (*cm).error,
        );
    } else if (*tune_cfg).content as u32 == AOM_CONTENT_FILM as u32 {
        let mut params = (*cm).film_grain_params;
        params.bit_depth = (*(*cm).seq_params).bit_depth as u32;
        if (*oxcf).tool_cfg.enable_monochrome {
            core::reset_film_grain_chroma_params(&mut params);
        }
        if (*(*cm).seq_params).color_range == AOM_CR_FULL_RANGE as i32 {
            params.clip_to_restricted_range = 0;
        }
        (*cm).film_grain_params = params;
    } else {
        (*cm).film_grain_params = core::zero_film_grain_params();
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.buffer_pool`, `seq_params`, and
// `error` must point to valid, initialized encoder state.
pub unsafe extern "C-unwind" fn av1_scale_references(
    cpi: *mut AV1_COMP,
    filter: InterpFilter,
    phase: i32,
    use_optimized_scaler: i32,
) {
    let cm = &raw mut (*cpi).common;
    let ppi = (*cpi).ppi;
    let num_planes = av1_num_planes(cm);
    for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
        let ref_frame = rf as MV_REFERENCE_FRAME;
        let slot = (rf - 1) as usize;
        if (*cpi).ref_frame_flags & av1_ref_frame_flag_list[rf as usize] as i32 == 0 {
            if has_no_stats_stage(cpi) == 0 {
                (*cpi).scaled_ref_buf[slot] = ptr::null_mut();
            }
            continue;
        }

        let pool = (*cm).buffer_pool;
        let ref_0 = get_ref_frame_yv12_buf(cm, ref_frame) as *const YV12_BUFFER_CONFIG;
        if ref_0.is_null() {
            (*cpi).scaled_ref_buf[slot] = ptr::null_mut();
            continue;
        }
        if core::should_skip_svc_ref_scaling(
            (*ppi).use_svc != 0,
            (*cpi).svc.force_zero_mode_spatial_ref != 0,
            (*ppi).rtc_ref.set_ref_frame_config != 0,
            ref_frame,
            (*cpi).svc.skip_mvsearch_last != 0,
            (*cpi).svc.skip_mvsearch_gf != 0,
            (*cpi).svc.skip_mvsearch_altref != 0,
        ) {
            continue;
        }
        if core::should_skip_rt_superres_gf(
            is_one_pass_rt_params(cpi) != 0,
            (*cpi).oxcf.superres_cfg.enable_superres,
            ref_frame,
            (*cpi).rc.frame_num_last_gf_refresh,
            (*cm).current_frame.frame_number,
        ) {
            continue;
        }

        let ref_w = (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
        let ref_h = (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
        if ref_w != (*cm).width || ref_h != (*cm).height {
            if (ref_w > (*cm).width || ref_h > (*cm).height)
                && (*ref_0).border < AOM_BORDER_IN_PIXELS
            {
                let ref_fb = get_ref_frame_buf(cm, ref_frame);
                if aom_yv12_realloc_with_new_border_c(
                    &raw mut (*ref_fb).buf,
                    AOM_BORDER_IN_PIXELS,
                    (*cm).features.byte_alignment,
                    (*cpi).alloc_pyramid,
                    num_planes,
                ) != 0
                {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate frame buffer\0" as *const u8 as *const c_char,
                    );
                }
            }
            let mut force_scaling = false;
            let mut new_fb = (*cpi).scaled_ref_buf[slot];
            if new_fb.is_null() {
                let new_fb_idx = get_free_fb(cm);
                if new_fb_idx == INVALID_IDX {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Unable to find free frame buffer\0" as *const u8 as *const c_char,
                    );
                }
                force_scaling = true;
                new_fb = (*pool).frame_bufs.offset(new_fb_idx as isize);
            }
            if force_scaling
                || (*new_fb).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width != (*cm).width
                || (*new_fb).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height != (*cm).height
            {
                if aom_realloc_frame_buffer(
                    &raw mut (*new_fb).buf,
                    (*cm).width,
                    (*cm).height,
                    (*(*cm).seq_params).subsampling_x,
                    (*(*cm).seq_params).subsampling_y,
                    (*(*cm).seq_params).use_highbitdepth as i32,
                    AOM_BORDER_IN_PIXELS,
                    (*cm).features.byte_alignment,
                    ptr::null_mut(),
                    None,
                    ptr::null_mut(),
                    false,
                    0,
                ) != 0
                {
                    if force_scaling {
                        (*new_fb).ref_count -= 1;
                    }
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate frame buffer\0" as *const u8 as *const c_char,
                    );
                }
                let mut has_opt = av1_has_optimized_scaler(
                    (*ref_0).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                    (*ref_0).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                    (*new_fb).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                    (*new_fb).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                );
                if num_planes > 1 {
                    has_opt = has_opt
                        && av1_has_optimized_scaler(
                            (*ref_0).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                            (*ref_0).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                            (*new_fb).buf.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                            (*new_fb).buf.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                        );
                }
                if use_optimized_scaler != 0
                    && has_opt
                    && (*(*cm).seq_params).bit_depth as u32 == AOM_BITS_8 as u32
                {
                    av1_resize_and_extend_frame_c(
                        ref_0,
                        &raw mut (*new_fb).buf,
                        filter,
                        phase,
                        num_planes,
                    );
                } else if !av1_resize_and_extend_frame_nonnormative(
                    ref_0,
                    &raw mut (*new_fb).buf,
                    (*(*cm).seq_params).bit_depth as i32,
                    num_planes,
                ) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate buffer during resize\0" as *const u8 as *const c_char,
                    );
                }
                (*cpi).scaled_ref_buf[slot] = new_fb;
                alloc_frame_mvs(cm, new_fb);
            }
        } else {
            let buf = get_ref_frame_buf(cm, ref_frame);
            (*buf).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = ref_w;
            (*buf).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = ref_h;
            (*cpi).scaled_ref_buf[slot] = buf;
            (*buf).ref_count += 1;
        }
    }
}

// SAFETY: `oxcf` must point to a valid, initialized `AV1EncoderConfig`.
pub unsafe extern "C-unwind" fn av1_select_sb_size(
    oxcf: *const AV1EncoderConfig,
    width: i32,
    height: i32,
    number_spatial_layers: i32,
) -> BLOCK_SIZE {
    core::select_sb_size(
        (*oxcf).tool_cfg.superblock_size,
        (*oxcf).mode,
        (*oxcf).q_cfg.deltaq_mode,
        (*oxcf).resize_cfg.resize_mode,
        (*oxcf).superres_cfg.superres_mode,
        (*oxcf).frm_dim_cfg.width,
        (*oxcf).frm_dim_cfg.height,
        (*oxcf).tune_cfg.content,
        (*oxcf).tile_cfg.tile_columns,
        (*oxcf).tile_cfg.tile_rows,
        (*oxcf).row_mt,
        (*oxcf).max_threads,
        (*oxcf).speed,
        width,
        height,
        number_spatial_layers,
    )
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.seq_params`, `(*cpi).common.cur_frame`,
// and `(*cpi).common.fc` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_setup_frame(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    if frame_is_intra_only(cm) != 0
        || (*cm).features.error_resilient_mode
        || (*cpi).ext_flags.use_primary_ref_none
    {
        av1_setup_past_independence(cm as *mut AV1Common);
    }
    if ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 && (*cm).show_frame != 0)
        || frame_is_sframe(cm) != 0
    {
        if (*(*cpi).ppi).seq_params_locked == 0 {
            set_sb_size(
                (*cm).seq_params,
                av1_select_sb_size(
                    &raw const (*cpi).oxcf,
                    (*cm).width,
                    (*cm).height,
                    (*(*cpi).ppi).number_spatial_layers as i32,
                ),
            );
        }
    } else {
        let primary_ref_buf = get_primary_ref_frame_buf(cm);
        if primary_ref_buf.is_null() {
            av1_setup_past_independence(cm as *mut AV1Common);
            (*cm).seg.update_map = 1;
            (*cm).seg.update_data = 1;
        } else {
            *(*cm).fc = (*primary_ref_buf).frame_context;
        }
    }
    (*(*cm).cur_frame).interp_filter_selected = [0; 4];
    (*cm).prev_frame = get_primary_ref_frame_buf(cm);
    (*cpi).vaq_refresh = 0;
}

// SAFETY: `cpi` and its active reference frame buffers must be valid.
pub unsafe extern "C-unwind" fn av1_setup_interp_filter_search_mask(cpi: *mut AV1_COMP) -> u16 {
    let cm = &raw const (*cpi).common;
    let mut selected = [[0_i32; 3]; 8];
    if (*cpi).last_frame_type as i32 != KEY_FRAME as i32 && !(*cpi).refresh_frame.alt_ref_frame {
        for r in LAST_FRAME as usize..=ALTREF_FRAME as usize {
            let buf = get_ref_frame_buf(cm, r as MV_REFERENCE_FRAME);
            if !buf.is_null() {
                selected[r][0] = (*buf).interp_filter_selected[0];
                selected[r][1] = (*buf).interp_filter_selected[1];
                selected[r][2] = (*buf).interp_filter_selected[2];
            }
        }
    }
    core::compute_interp_filter_search_mask(
        (*cpi).last_frame_type,
        (*cpi).refresh_frame.alt_ref_frame,
        &selected,
    )
}

// SAFETY: `cpi`, `(*cpi).common.cur_frame`, `(*cpi).common.seq_params`,
// `(*cpi).unscaled_source`, and encoder buffers must be valid for trial encodes.
pub unsafe extern "C-unwind" fn av1_determine_sc_tools_with_encoding(
    cpi: *mut AV1_COMP,
    q_orig: i32,
) {
    let cm = &raw mut (*cpi).common;
    let oxcf = &raw const (*cpi).oxcf;
    let q_cfg = &raw const (*oxcf).q_cfg;
    let orig = core::ScToolsOrigDecision {
        allow_screen_content_tools: (*cm).features.allow_screen_content_tools,
        allow_intrabc: (*cm).features.allow_intrabc,
        use_screen_content_tools: (*cpi).use_screen_content_tools,
        is_screen_content_type: (*cpi).is_screen_content_type,
    };

    if core::should_skip_sc_tools_encoding(
        (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0,
        (*oxcf).kf_cfg.fwd_kf_enabled,
        (*cpi).superres_mode,
        (*oxcf).mode,
        orig.use_screen_content_tools,
        (*cm).current_frame.frame_type,
    ) {
        return;
    }

    let q_for_screen_content_quick_run = core::quick_run_q_for_sc(
        is_lossless_requested(&raw const (*oxcf).rc_cfg) != 0,
        q_orig,
    );
    let partition_search_type_orig = (*cpi).sf.part_sf.partition_search_type;
    let fixed_partition_block_size_orig = (*cpi).sf.part_sf.fixed_partition_size;

    (*cpi).source = av1_realloc_and_scale_if_required(
        cm,
        (*cpi).unscaled_source,
        &raw mut (*cpi).scaled_source,
        (*cm).features.interp_filter,
        0,
        false,
        false,
        (*oxcf).border_in_pixels,
        (*cpi).alloc_pyramid,
    );
    if !(*cpi).unscaled_last_source.is_null() {
        (*cpi).last_source = av1_realloc_and_scale_if_required(
            cm,
            (*cpi).unscaled_last_source,
            &raw mut (*cpi).scaled_last_source,
            (*cm).features.interp_filter,
            0,
            false,
            false,
            (*oxcf).border_in_pixels,
            (*cpi).alloc_pyramid,
        );
    }

    av1_setup_frame(cpi);
    if (*cm).seg.enabled != 0 {
        if (*cm).seg.update_data == 0 && !(*cm).prev_frame.is_null() {
            segfeatures_copy(&raw mut (*cm).seg, &raw mut (*(*cm).prev_frame).seg);
            (*cm).seg.enabled = (*(*cm).prev_frame).seg.enabled;
        } else {
            av1_calculate_segdata(&raw mut (*cm).seg);
        }
    } else {
        ptr::write_bytes(&raw mut (*cm).seg, 0, 1);
    }
    segfeatures_copy(&raw mut (*(*cm).cur_frame).seg, &raw mut (*cm).seg);
    (*(*cm).cur_frame).seg.enabled = (*cm).seg.enabled;

    let mut psnr = [PSNR_STATS {
        psnr: [0.0; 4],
        sse: [0; 4],
        samples: [0; 4],
        psnr_hbd: [0.0; 4],
        sse_hbd: [0; 4],
        samples_hbd: [0; 4],
    }; 2];

    for pass in 0..2 {
        if pass == 0 {
            (*cm).features.allow_screen_content_tools = false;
            (*cm).features.allow_intrabc = false;
            (*cpi).use_screen_content_tools = 0;
        } else {
            (*cm).features.allow_screen_content_tools = true;
            (*cpi).use_screen_content_tools = 1;
        }
        (*cpi).sf.part_sf.partition_search_type = FIXED_PARTITION as PARTITION_SEARCH_TYPE;
        (*cpi).sf.part_sf.fixed_partition_size = BLOCK_32X32;

        av1_set_quantizer(
            cm as *mut AV1Common,
            (*q_cfg).qm_minlevel,
            (*q_cfg).qm_maxlevel,
            q_for_screen_content_quick_run,
            i32::from((*q_cfg).enable_chroma_deltaq),
            i32::from((*q_cfg).enable_hdr_deltaq),
            (*oxcf).mode as i32 == ALLINTRA as i32,
            (*oxcf).tune_cfg.tuning,
        );
        av1_set_speed_features_qindex_dependent(cpi, (*oxcf).speed);
        av1_init_quantizer(
            &raw mut (*cpi).enc_quant_dequant_params,
            &raw mut (*cm).quant_params,
            (*(*cm).seq_params).bit_depth,
            (*oxcf).algo_cfg.sharpness,
        );
        av1_set_variance_partition_thresholds(cpi, q_for_screen_content_quick_run, 0);
        av1_encode_frame(cpi);

        let bit_depth = (*cpi).td.mb.e_mbd.bd as u32;
        aom_calc_highbd_psnr(
            (*cpi).source,
            &raw mut (*(*cm).cur_frame).buf,
            &raw mut psnr[pass],
            bit_depth,
            bit_depth,
        );
        if pass == 1 {
            let final_dec = core::resolve_sc_tools_decision(
                psnr[0].psnr[0],
                psnr[1].psnr[0],
                (*cpi).palette_pixel_num,
                (*cm).width,
                (*cm).height,
                (*cpi).intrabc_used != 0,
                orig,
            );
            (*cm).features.allow_screen_content_tools = final_dec.allow_screen_content_tools;
            (*cm).features.allow_intrabc = final_dec.allow_intrabc;
            (*cpi).use_screen_content_tools = final_dec.use_screen_content_tools;
            (*cpi).is_screen_content_type = final_dec.is_screen_content_type;
        }
    }

    (*cpi).sf.part_sf.partition_search_type = partition_search_type_orig;
    (*cpi).sf.part_sf.fixed_partition_size = fixed_partition_block_size_orig;
    if !(*cm).features.allow_screen_content_tools {
        free_token_info(&raw mut (*cpi).token_info);
    }
}

// SAFETY: `cpi`, `(*cpi).common.seq_params`, `(*cpi).common.fc`,
// `(*cpi).tile_data` (with `tiles.cols * tiles.rows` entries), and
// `(*cpi).td.counts` (when non-intra) must be valid.
pub unsafe extern "C-unwind" fn av1_finalize_encoded_frame(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let show_existing = encode_show_existing_frame(cm) != 0;
    if (*(*cm).seq_params).reduced_still_picture_hdr == 0 && show_existing {
        c_assert!(
            (*cpi).existing_fb_idx_to_show >= 0
                && (*cpi).existing_fb_idx_to_show < REF_FRAMES as i32,
            c"cpi->existing_fb_idx_to_show >= 0 && cpi->existing_fb_idx_to_show < REF_FRAMES",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            1332,
            c"av1_finalize_encoded_frame"
        );
        let frame_to_show = (*cm).ref_frame_map[(*cpi).existing_fb_idx_to_show as usize];
        if frame_to_show.is_null() {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_UNSUP_BITSTREAM,
                b"Buffer does not contain a reconstructed frame\0" as *const u8 as *const c_char,
            );
        }
        c_assert!(
            (*frame_to_show).ref_count > 0,
            c"frame_to_show->ref_count > 0",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            1340,
            c"av1_finalize_encoded_frame"
        );
        assign_frame_buffer_p(&raw mut (*cm).cur_frame, frame_to_show);
    }

    if !show_existing
        && (*(*cm).seq_params).film_grain_params_present != 0
        && ((*cm).show_frame != 0 || (*cm).showable_frame != 0)
    {
        (*(*cm).cur_frame).film_grain_params = (*cm).film_grain_params;
        if (*cm).current_frame.frame_type as i32 != INTER_FRAME as i32 {
            (*(*cm).cur_frame).film_grain_params.update_parameters = 1;
        }
        (*cm).film_grain_params.random_seed =
            core::advance_film_grain_random_seed((*cm).film_grain_params.random_seed);
    }

    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let fc = *(*cm).fc;
    for tile_col in 0..tile_cols {
        for tile_row in 0..tile_rows {
            let tile_idx = tile_row * tile_cols + tile_col;
            (*(*cpi).tile_data.offset(tile_idx as isize)).tctx = fc;
        }
    }

    if frame_is_intra_only(cm) == 0 {
        let counts = (*cpi).td.counts;
        (*cm).features.interp_filter =
            core::fix_interp_filter((*cm).features.interp_filter, &(*counts).switchable_interp);
    }
}

// SAFETY: `cur_picture` and `last_picture` must point to valid frame buffers
// with readable luma planes of at least `y_width` x `y_height` samples (8-bit
// or `CONVERT_TO_BYTEPTR`-encoded 16-bit when `YV12_FLAG_HIGHBITDEPTH` is set),
// and `force_intpel_info` must point to an initialized `ForceIntegerMVInfo`.
pub unsafe extern "C-unwind" fn av1_is_integer_mv(
    cur_picture: *const YV12_BUFFER_CONFIG,
    last_picture: *const YV12_BUFFER_CONFIG,
    force_intpel_info: *mut ForceIntegerMVInfo,
) -> i32 {
    let block_size = FORCE_INT_MV_DECISION_BLOCK_SIZE;
    let block_len = block_size as usize;
    let pic_width = (*cur_picture).c2rust_unnamed.c2rust_unnamed.y_width;
    let pic_height = (*cur_picture).c2rust_unnamed_0.c2rust_unnamed.y_height;
    let stride_cur = (*cur_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize;
    let stride_ref = (*last_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize;
    let y_cur = (*cur_picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let y_ref = (*last_picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let is_hbd = ((*cur_picture).flags & YV12_FLAG_HIGHBITDEPTH) != 0;

    let mut total_blocks = 0_i32;
    let mut matched_blocks = 0_i32;
    let mut perfect_blocks = 0_i32;

    let mut y_pos = 0_i32;
    while y_pos + block_size <= pic_height {
        let mut x_pos = 0_i32;
        while x_pos + block_size <= pic_width {
            total_blocks += 1;
            let mut blocks_match = true;
            if is_hbd {
                let base_cur = CONVERT_TO_SHORTPTR(y_cur);
                let base_ref = CONVERT_TO_SHORTPTR(y_ref);
                for dy in 0..block_size {
                    let cur_row = ::core::slice::from_raw_parts(
                        base_cur.offset((y_pos + dy) as isize * stride_cur + x_pos as isize),
                        block_len,
                    );
                    let ref_row = ::core::slice::from_raw_parts(
                        base_ref.offset((y_pos + dy) as isize * stride_ref + x_pos as isize),
                        block_len,
                    );
                    if cur_row != ref_row {
                        blocks_match = false;
                        break;
                    }
                }
            } else {
                for dy in 0..block_size {
                    let cur_row = ::core::slice::from_raw_parts(
                        y_cur.offset((y_pos + dy) as isize * stride_cur + x_pos as isize),
                        block_len,
                    );
                    let ref_row = ::core::slice::from_raw_parts(
                        y_ref.offset((y_pos + dy) as isize * stride_ref + x_pos as isize),
                        block_len,
                    );
                    if cur_row != ref_row {
                        blocks_match = false;
                        break;
                    }
                }
            }
            if blocks_match {
                matched_blocks += 1;
            } else if av1_hash_is_horizontal_perfect(cur_picture, block_size, x_pos, y_pos) != 0
                || av1_hash_is_vertical_perfect(cur_picture, block_size, x_pos, y_pos) != 0
            {
                perfect_blocks += 1;
            }
            x_pos += block_size;
        }
        y_pos += block_size;
    }

    core::update_and_decide_integer_mv(
        &mut *force_intpel_info,
        total_blocks,
        matched_blocks,
        perfect_blocks,
    )
}

// SAFETY: `cpi`, `(*cpi).source`, and `(*cpi).ssim_rdmult_scaling_factors`
// (writable for `num_rows * num_cols` `f64` elements) must be valid.
pub unsafe extern "C-unwind" fn av1_set_mb_ssim_rdmult_scaling(cpi: *mut AV1_COMP) {
    let mi_rows = (*cpi).common.mi_params.mi_rows;
    let mi_cols = (*cpi).common.mi_params.mi_cols;
    let xd = &raw const (*cpi).td.mb.e_mbd;
    let y_buffer = (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let y_stride = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let num_mi_w = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
    let num_mi_h = i32::from(mi_size_high[BLOCK_16X16 as usize]);
    let num_cols = (mi_cols + num_mi_w - 1) / num_mi_w;
    let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
    let total = (num_rows * num_cols) as usize;
    let factors_ptr = (*cpi).ssim_rdmult_scaling_factors;

    let mut log_sum = 0.0_f64;
    for row in 0..num_rows {
        for col in 0..num_cols {
            let mut var = 0.0_f64;
            let mut num_of_var = 0.0_f64;
            let index = (row * num_cols + col) as usize;
            let mut mi_row = row * num_mi_h;
            while mi_row < mi_rows && mi_row < (row + 1) * num_mi_h {
                let mut mi_col = col * num_mi_w;
                while mi_col < mi_cols && mi_col < (col + 1) * num_mi_w {
                    let row_offset_y = mi_row << 2;
                    let col_offset_y = mi_col << 2;
                    let mut buf = buf_2d {
                        buf: y_buffer
                            .wrapping_offset((row_offset_y * y_stride) as isize)
                            .wrapping_offset(col_offset_y as isize),
                        buf0: ptr::null_mut(),
                        width: 0,
                        height: 0,
                        stride: y_stride,
                    };
                    var += av1_get_perpixel_variance_facade(
                        cpi,
                        xd,
                        &raw mut buf,
                        BLOCK_8X8,
                        AOM_PLANE_Y,
                    ) as f64;
                    num_of_var += 1.0_f64;
                    mi_col += 2;
                }
                mi_row += 2;
            }
            let scale = core::ssim_var_to_rdmult_scale(var / num_of_var);
            factors_ptr.add(index).write(scale);
            log_sum += scale.ln();
        }
    }

    if total > 0 {
        let factors = ::core::slice::from_raw_parts_mut(factors_ptr, total);
        core::normalize_ssim_rdmult_scales(factors, log_sum);
    }
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized structs.
pub unsafe extern "C-unwind" fn av1_save_all_coding_context(cpi: *mut AV1_COMP) {
    let cc = &raw mut (*cpi).coding_context;
    let cm = &raw const (*cpi).common;
    (*cc).lf = (*cm).lf;
    (*cc).cdef_info = (*cm).cdef_info;
    (*cc).rc = (*cpi).rc;
    (*cc).mv_stats = (*(*cpi).ppi).mv_stats;
    (*cc).frame_number = (*cm).current_frame.frame_number;
    (*cc).frame_index_set = (*cpi).frame_index_set;
    if frame_is_intra_only(cm) == 0 {
        release_scaled_references(cpi);
    }
}

#[inline]
pub(crate) extern "C-unwind" fn av1_get_enc_border_size(
    resize: bool,
    all_intra: bool,
    sb_size: BLOCK_SIZE,
) -> i32 {
    core::get_enc_border_size(resize, all_intra, sb_size)
}

// SAFETY: `oxcf` must point to a valid, initialized `AV1EncoderConfig`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_is_resize_needed(oxcf: *const AV1EncoderConfig) -> bool {
    core::is_resize_needed(
        (*oxcf).resize_cfg.resize_mode,
        (*oxcf).superres_cfg.superres_mode,
    )
}

// SAFETY: `a` and `b` must point to valid, initialized `YV12_BUFFER_CONFIG` structs.
pub(crate) unsafe extern "C-unwind" fn equal_dimensions_and_border(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i32 {
    let read_summary = |buf: *const YV12_BUFFER_CONFIG| core::FrameDimSummary {
        y_height: (*buf).c2rust_unnamed_0.c2rust_unnamed.y_height,
        y_width: (*buf).c2rust_unnamed.c2rust_unnamed.y_width,
        uv_height: (*buf).c2rust_unnamed_0.c2rust_unnamed.uv_height,
        uv_width: (*buf).c2rust_unnamed.c2rust_unnamed.uv_width,
        y_stride: (*buf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        uv_stride: (*buf).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        border: (*buf).border,
        highbitdepth: ((*buf).flags & YV12_FLAG_HIGHBITDEPTH) != 0,
    };
    core::equal_dimensions_and_border(read_summary(a), read_summary(b))
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_all_coding_context(cpi: *mut AV1_COMP) {
    restore_extra_coding_context(cpi);
    if frame_is_intra_only(&raw const (*cpi).common) == 0 {
        release_scaled_references(cpi);
    }
}

// SAFETY: `dst` and `src` must point to valid `CdefInfo` structs (`dst` writable, `src` readable).
#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_cdef_coding_context(
    dst: *mut CdefInfo,
    src: *const CdefInfo,
) {
    (*dst).cdef_bits = (*src).cdef_bits;
    (*dst).cdef_damping = (*src).cdef_damping;
    (*dst).cdef_strengths = (*src).cdef_strengths;
    (*dst).cdef_uv_strengths = (*src).cdef_uv_strengths;
    (*dst).nb_cdef_strengths = (*src).nb_cdef_strengths;
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_extra_coding_context(cpi: *mut AV1_COMP) {
    let cc = &raw const (*cpi).coding_context;
    let cm = &raw mut (*cpi).common;
    (*cm).lf = (*cc).lf;
    restore_cdef_coding_context(&raw mut (*cm).cdef_info, &raw const (*cc).cdef_info);
    (*cpi).rc = (*cc).rc;
    (*(*cpi).ppi).mv_stats = (*cc).mv_stats;
    (*cm).current_frame.frame_number = (*cc).frame_number;
    (*cpi).frame_index_set = (*cc).frame_index_set;
}

#[inline]
pub(crate) extern "C-unwind" fn size_in_mi(size: i32) -> i32 {
    core::size_in_mi(size)
}

#[cfg(test)]
mod tests {
    use super::core::*;
    use super::{
        av1_get_enc_border_size, size_in_mi, MAX_BOOST_COMBINE_FACTOR, MIN_BOOST_COMBINE_FACTOR,
    };
    use crate::av1::encoder::types::*;
    use crate::types::*;

    #[test]
    fn boost_combine_and_sb_size_selection() {
        assert_eq!(
            combine_prior_with_tpl_boost(
                MIN_BOOST_COMBINE_FACTOR,
                MAX_BOOST_COMBINE_FACTOR,
                1000,
                500,
                16
            ),
            500
        );
        assert_eq!(
            combine_prior_with_tpl_boost(
                MIN_BOOST_COMBINE_FACTOR,
                MAX_BOOST_COMBINE_FACTOR,
                1000,
                500,
                144
            ),
            1000
        );
        assert_eq!(
            select_sb_size(
                AOM_SUPERBLOCK_SIZE_DYNAMIC,
                GOOD as MODE,
                NO_DELTA_Q as DELTAQ_MODE,
                RESIZE_NONE as RESIZE_MODE,
                AOM_SUPERRES_NONE,
                640,
                360,
                AOM_CONTENT_DEFAULT,
                0,
                0,
                true,
                2,
                4,
                640,
                360,
                1,
            ),
            BLOCK_64X64
        );
        assert_eq!(
            select_sb_size(
                AOM_SUPERBLOCK_SIZE_DYNAMIC,
                GOOD as MODE,
                NO_DELTA_Q as DELTAQ_MODE,
                RESIZE_NONE as RESIZE_MODE,
                AOM_SUPERRES_NONE,
                1920,
                1080,
                AOM_CONTENT_DEFAULT,
                0,
                0,
                true,
                4,
                5,
                1920,
                1080,
                1,
            ),
            BLOCK_64X64
        );
        assert_eq!(
            select_sb_size(
                AOM_SUPERBLOCK_SIZE_DYNAMIC,
                GOOD as MODE,
                NO_DELTA_Q as DELTAQ_MODE,
                RESIZE_NONE as RESIZE_MODE,
                AOM_SUPERRES_NONE,
                1920,
                1080,
                AOM_CONTENT_DEFAULT,
                0,
                0,
                true,
                1,
                4,
                1920,
                1080,
                1,
            ),
            BLOCK_128X128
        );
        assert_eq!(av1_get_enc_border_size(false, false, BLOCK_64X64), 96);
        assert_eq!(size_in_mi(17), 6);
    }

    #[test]
    fn interp_filter_mask_and_fix_logic() {
        let mut selected = [[0_i32; 3]; 8];
        selected[LAST_FRAME as usize] = [100, 1, 0];
        selected[LAST2_FRAME as usize] = [50, 0, 0];
        let mask = compute_interp_filter_search_mask(INTER_FRAME as FRAME_TYPE, false, &selected);
        assert_ne!(mask, ALLOW_ALL_INTERP_FILT_MASK as u16);

        let mut counts = [[0_u32; 3]; 16];
        counts[0][1] = 12;
        assert_eq!(fix_interp_filter(SWITCHABLE, &counts), EIGHTTAP_SMOOTH);
        counts[0][2] = 1;
        assert_eq!(fix_interp_filter(SWITCHABLE, &counts), SWITCHABLE);
    }

    #[test]
    fn film_grain_seed_integer_mv_and_ssim_scaling() {
        assert_eq!(advance_film_grain_random_seed(0), 3381);
        assert_eq!(
            advance_film_grain_random_seed((65536_u32 - 3381) as u16),
            7391
        );

        let mut fg = zero_film_grain_params();
        fg.num_cb_points = 4;
        fg.cb_mult = 128;
        fg.ar_coeffs_cr[0] = 9;
        reset_film_grain_chroma_params(&mut fg);
        assert_eq!(fg.num_cb_points, 0);
        assert_eq!(fg.cb_mult, 0);
        assert_eq!(fg.ar_coeffs_cr[0], 0);

        let mut mv_info = ForceIntegerMVInfo {
            cs_rate_array: [0.0; 32],
            rate_index: 0,
            rate_size: 0,
        };
        assert_eq!(update_and_decide_integer_mv(&mut mv_info, 10, 10, 0), 1);
        assert_eq!(update_and_decide_integer_mv(&mut mv_info, 10, 2, 0), 0);

        let mut scales = [
            ssim_var_to_rdmult_scale(10.0),
            ssim_var_to_rdmult_scale(500.0),
        ];
        let log_sum = scales[0].ln() + scales[1].ln();
        normalize_ssim_rdmult_scales(&mut scales, log_sum);
        assert!((scales[0] * scales[1] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn roi_and_sc_tools_decision_logic() {
        let mut qindex = 100;
        let act = evaluate_roi_segment(
            -10,
            0,
            1,
            LAST_FRAME as i32,
            100,
            &mut qindex,
            10,
            200,
            false,
            AOM_LAST_FLAG as i32,
        );
        assert!(act.delta_q < 0);
        assert!(!act.early_return_delta_lf);
        assert!(act.enable_skip);
        assert_eq!(act.ref_frame, Some(LAST_FRAME as i32));
        assert_eq!(qindex, 100 + act.delta_q);

        let orig = ScToolsOrigDecision {
            allow_screen_content_tools: false,
            allow_intrabc: false,
            use_screen_content_tools: 0,
            is_screen_content_type: 0,
        };
        let dec = resolve_sc_tools_decision(30.0, 31.5, 100, 128, 128, true, orig);
        assert!(dec.allow_screen_content_tools);
        assert!(dec.allow_intrabc);
        assert_eq!(dec.use_screen_content_tools, 1);

        // Verify raw-pointer shims for CdefInfo restore and YV12 dimension equality.
        // SAFETY: zeroed POD structs are valid.
        let mut src_cdef: CdefInfo = unsafe { ::core::mem::zeroed() };
        src_cdef.cdef_bits = 2;
        src_cdef.cdef_damping = 4;
        src_cdef.cdef_strengths[0] = 17;
        src_cdef.nb_cdef_strengths = 4;
        let mut dst_cdef: CdefInfo = unsafe { ::core::mem::zeroed() };
        // SAFETY: both structs are valid and non-overlapping.
        unsafe {
            super::restore_cdef_coding_context(&raw mut dst_cdef, &raw const src_cdef);
        }
        assert_eq!(dst_cdef.cdef_bits, 2);
        assert_eq!(dst_cdef.cdef_strengths[0], 17);
        assert_eq!(dst_cdef.nb_cdef_strengths, 4);
    }
}
