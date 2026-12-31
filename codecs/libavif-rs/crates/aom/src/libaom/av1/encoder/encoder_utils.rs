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

use ::core::ffi::c_char;
use ::core::marker::PhantomData;
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::grain_table::{aom_film_grain_table_free, aom_film_grain_table_read};
use crate::aom_dsp::psnr::aom_calc_highbd_psnr;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_yv12_realloc_with_new_border_c;
use crate::av1::common::av1_common_int::{
    assign_frame_buffer_p, get_free_fb, get_primary_ref_frame_buf, get_ref_frame_buf,
    is_intra_only_frame, set_sb_size_ref,
};
use crate::av1::common::entropymode::av1_setup_past_independence;
use crate::av1::common::resize::{
    av1_realloc_and_scale_if_required, av1_resize_and_extend_frame_c,
    av1_resize_and_extend_frame_nonnormative,
};
use crate::av1::common::seg_common::{calculate_segdata, copy_segfeatures};
use crate::av1::encoder::av1_quantize::{av1_init_quantizer, av1_set_quantizer};
use crate::av1::encoder::encodeframe::{av1_encode_frame, av1_get_perpixel_variance_facade};
use crate::av1::encoder::encoder::{
    alloc_frame_mvs, encode_show_existing_frame, get_ref_frame_yv12_buf, has_no_stats_stage,
    is_frame_tpl_eligible, is_one_pass_rt_params, is_stat_consumption_stage,
    is_stat_consumption_stage_twopass,
};
use crate::av1::encoder::hash_motion::{
    av1_hash_is_horizontal_perfect, av1_hash_is_vertical_perfect,
};
use crate::av1::encoder::pass2_strategy::{av1_gop_bit_allocation, av1_setup_target_rate};
use crate::av1::encoder::ratectrl::{av1_compute_qdelta, av1_rc_pick_q_and_bounds};
use crate::av1::encoder::rd::av1_compute_rd_mult;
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
use crate::types::*;

pub const MIN_BOOST_COMBINE_FACTOR: f64 = 4.0_f64;
pub const MAX_BOOST_COMBINE_FACTOR: f64 = 12.0_f64;
pub const STRICT_PSNR_DIFF_THRESH: f64 = 0.9_f64;

#[forbid(unsafe_code)]
mod core {
    use super::{
        film_grain_test_vectors, MAX_BOOST_COMBINE_FACTOR, MIN_BOOST_COMBINE_FACTOR,
        STRICT_PSNR_DIFF_THRESH,
    };
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::av1_common_int::{is_intra_only_frame, is_sframe, num_planes_from_seq};
    use crate::av1::common::common_data::{block_size_wide, mi_size_high, mi_size_wide};
    use crate::av1::common::resize::av1_has_optimized_scaler;
    use crate::av1::common::seg_common::{clearall_segfeatures, enable_segfeature, set_segdata};
    use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
    use crate::av1::encoder::encoder::{av1_pixels_to_mi, av1_ref_frame_flag_list};
    use crate::av1::encoder::rc_utils::av1_get_gfu_boost_projection_factor;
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

    #[inline]
    pub(super) fn select_sb_size_from(
        oxcf: &AV1EncoderConfig,
        width: i32,
        height: i32,
        number_spatial_layers: i32,
    ) -> BLOCK_SIZE {
        select_sb_size(
            oxcf.tool_cfg.superblock_size,
            oxcf.mode,
            oxcf.q_cfg.deltaq_mode,
            oxcf.resize_cfg.resize_mode,
            oxcf.superres_cfg.superres_mode,
            oxcf.frm_dim_cfg.width,
            oxcf.frm_dim_cfg.height,
            oxcf.tune_cfg.content,
            oxcf.tile_cfg.tile_columns,
            oxcf.tile_cfg.tile_rows,
            oxcf.row_mt,
            oxcf.max_threads,
            oxcf.speed,
            width,
            height,
            number_spatial_layers,
        )
    }

    #[derive(Copy, Clone)]
    pub(super) struct PpiSnap {
        pub use_svc: i32,
        pub avg_q: f64,
        pub bit_depth: aom_bit_depth_t,
        pub color_range: i32,
        pub num_planes: i32,
        pub gf_size: i32,
        pub gf_update_type: FRAME_UPDATE_TYPE,
        pub gf_arf_index: i32,
        pub gf_layer_depth: i32,
        pub gf_max_layer_depth: i32,
        pub lap_enabled: i32,
        pub baseline_gf_interval: i32,
        pub num_stats_req_gfu: i32,
        pub num_stats_used_gfu: i32,
        pub gfu_boost: i32,
        pub gf_group_bits: i64,
        pub arf_q: i32,
        pub r0_adjust_factor: f64,
        pub rtc_set_ref_cfg: i32,
        pub seq_params_locked: i32,
        pub number_spatial_layers: u32,
        pub reduced_still_hdr: u8,
        pub fg_params_present: u8,
    }

    #[inline]
    fn is_lossless_rc(rc_cfg: &RateControlCfg) -> bool {
        rc_cfg.best_allowed_q == 0 && rc_cfg.worst_allowed_q == 0
    }

    #[inline]
    fn enable_seg(seg: &mut segmentation) {
        seg.enabled = 1;
        seg.update_map = 1;
        seg.update_data = 1;
        seg.temporal_update = 0;
    }

    #[inline]
    fn disable_seg(seg: &mut segmentation) {
        seg.enabled = 0;
        seg.update_map = 0;
        seg.update_data = 0;
        seg.temporal_update = 0;
    }

    #[inline]
    fn disable_segfeature(seg: &mut segmentation, seg_id: i32, feat: SEG_LVL_FEATURES) {
        seg.feature_mask[seg_id as usize] &= !(1u32 << feat as i32);
    }

    #[inline]
    fn clear_segdata(seg: &mut segmentation, seg_id: i32, feat: SEG_LVL_FEATURES) {
        seg.feature_data[seg_id as usize][feat as usize] = 0;
    }

    #[inline]
    pub(super) fn zero_psnr_stats() -> PSNR_STATS {
        PSNR_STATS {
            psnr: [0.0; 4],
            sse: [0; 4],
            samples: [0; 4],
            psnr_hbd: [0.0; 4],
            sse_hbd: [0; 4],
            samples_hbd: [0; 4],
        }
    }

    #[inline]
    pub(super) fn restore_cdef_coding_context(dst: &mut CdefInfo, src: &CdefInfo) {
        dst.cdef_bits = src.cdef_bits;
        dst.cdef_damping = src.cdef_damping;
        dst.cdef_strengths = src.cdef_strengths;
        dst.cdef_uv_strengths = src.cdef_uv_strengths;
        dst.nb_cdef_strengths = src.nb_cdef_strengths;
    }

    #[inline]
    pub(super) fn save_coding_context(cpi: &mut AV1_COMP, mv_stats: MV_STATS) -> bool {
        let cc = &mut cpi.coding_context;
        let cm = &cpi.common;
        cc.lf = cm.lf;
        cc.cdef_info = cm.cdef_info;
        cc.rc = cpi.rc;
        cc.mv_stats = mv_stats;
        cc.frame_number = cm.current_frame.frame_number;
        cc.frame_index_set = cpi.frame_index_set;
        !is_intra_only_frame(cm)
    }

    #[inline]
    pub(super) fn restore_extra_coding_context(cpi: &mut AV1_COMP) -> MV_STATS {
        let cc = cpi.coding_context;
        cpi.common.lf = cc.lf;
        restore_cdef_coding_context(&mut cpi.common.cdef_info, &cc.cdef_info);
        cpi.rc = cc.rc;
        cpi.common.current_frame.frame_number = cc.frame_number;
        cpi.frame_index_set = cc.frame_index_set;
        cc.mv_stats
    }

    #[derive(Copy, Clone)]
    pub(super) struct FilmGrainCfgSnapshot {
        pub test_vector: i32,
        pub has_table_filename: bool,
        pub content: aom_tune_content,
        pub enable_monochrome: bool,
    }

    #[derive(Copy, Clone)]
    pub(super) struct RefBufInfo {
        pub y_w: i32,
        pub y_h: i32,
        pub uv_w: i32,
        pub uv_h: i32,
        pub border: i32,
    }

    pub(super) enum UtilsOp {
        PpiSnap,
        SetPpiGfuBoost(i32),
        SetPpiArfQ(i32),
        IsOnePassRtParams,
        HasNoStatsStage,
        IsStatConsumptionStage,
        IsStatConsumptionStageTwopass,
        ReleaseScaledRef(usize, bool),
        ZeroSegMap,
        CopyRoiMapToSegMap,
        CopyActiveMapToSegMap,
        ComputeQDelta(f64, f64, aom_bit_depth_t),
        ComputeRdMult(
            i32,
            aom_bit_depth_t,
            FRAME_UPDATE_TYPE,
            i32,
            i32,
            aom_tune_content,
            MODE,
        ),
        ComputeTplFrameR0,
        IsFrameTplEligible,
        GopBitAllocAndTargetRate(i32, i32, i64),
        SetSpeedFeaturesFramesize(i32),
        TplStatsReady,
        TplRdmultSetup,
        RcPickQAndBounds(i32, i32),
        TplFrameIsValid,
        TplGetQIndex(i32, aom_bit_depth_t),
        GetQIndexFromQstepRatio(i32, f64, aom_bit_depth_t),
        FreeFilmGrainTable,
        ErrorSetjmp,
        AllocAndReadFilmGrainTable,
        InspectRefBuf(MV_REFERENCE_FRAME),
        ReallocRefBorder(MV_REFERENCE_FRAME, i32),
        PrepareScaledFb(usize),
        ReallocNewFb(bool),
        ResizeNewFb(bool, InterpFilter, i32, i32, i32),
        CommitScaledFb(usize),
        BindUnscaledRef(MV_REFERENCE_FRAME, usize, i32, i32),
        SetupPastIndependence,
        SetSeqSbSize(BLOCK_SIZE),
        LoadPrimaryRefContext,
        ResetCurFrameAndPrevRef,
        CollectRefInterpSelected,
        ScaleSourcesForScTools(InterpFilter, i32, bool),
        PrepareSegForScTools,
        RunScToolsPass(i32, u32),
        FreeTokenInfo,
        EncodeShowExistingFrame,
        ExistingFbRefCount,
        AssignExistingFrameToShow,
        WriteCurFrameFgParams(bool),
        BroadcastFcToTiles,
        ReadSwitchableInterpCounts,
    }

    pub(super) enum UtilsOut {
        Unit,
        PpiSnap(PpiSnap),
        Bool(bool),
        Int(i32),
        F64(f64),
        OptF64(Option<f64>),
        QAndBounds(i32, i32, i32),
        OptRefInfo(Option<RefBufInfo>),
        ScaledFbState(bool, i32, i32),
        Dims4(i32, i32, i32, i32),
        InterpSelected([[i32; 3]; 8]),
        SwitchableCounts([[u32; 3]; 16]),
    }

    #[inline]
    fn u_ppi(env: &mut super::env::UtilsEnv<'_>) -> PpiSnap {
        match env.exec(UtilsOp::PpiSnap) {
            UtilsOut::PpiSnap(p) => p,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn u_bool(env: &mut super::env::UtilsEnv<'_>, op: UtilsOp) -> bool {
        match env.exec(op) {
            UtilsOut::Bool(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn u_int(env: &mut super::env::UtilsEnv<'_>, op: UtilsOp) -> i32 {
        match env.exec(op) {
            UtilsOut::Int(v) => v,
            _ => unreachable!(),
        }
    }

    pub(super) fn release_scaled_references(env: &mut super::env::UtilsEnv<'_>) {
        let is_rt = u_bool(env, UtilsOp::IsOnePassRtParams);
        let use_svc = u_ppi(env).use_svc;
        let refresh_golden = env.state_mut().refresh_frame.golden_frame;
        for i in 0..INTER_REFS_PER_FRAME as usize {
            let check_golden = i == (GOLDEN_FRAME as usize - 1) && is_rt && use_svc == 0;
            env.exec(UtilsOp::ReleaseScaledRef(
                i,
                check_golden && !refresh_golden,
            ));
        }
    }

    fn configure_static_seg_features(env: &mut super::env::UtilsEnv<'_>) {
        let p = u_ppi(env);
        let (frame_type, alt_ref, seg_enabled, fsg, is_src_alt) = {
            let cpi = env.state_mut();
            let cm = &cpi.common;
            (
                cm.current_frame.frame_type,
                cpi.refresh_frame.alt_ref_frame,
                cm.seg.enabled,
                cpi.rc.frames_since_golden,
                cpi.rc.is_src_frame_alt_ref,
            )
        };
        let (avg_q, bd) = (p.avg_q, p.bit_depth);
        let high_q = avg_q > 48.0_f64;

        if frame_type as i32 == KEY_FRAME as i32 {
            env.exec(UtilsOp::ZeroSegMap);
            let seg = &mut env.state_mut().common.seg;
            seg.update_map = 0;
            seg.update_data = 0;
            disable_seg(seg);
            clearall_segfeatures(seg);
        } else if alt_ref {
            env.exec(UtilsOp::ZeroSegMap);
            let seg_en = {
                let seg = &mut env.state_mut().common.seg;
                seg.update_map = 0;
                seg.update_data = 0;
                disable_seg(seg);
                clearall_segfeatures(seg);
                seg.enabled
            };
            if seg_en != 0 {
                let qi_delta = u_int(env, UtilsOp::ComputeQDelta(avg_q, avg_q * 0.875_f64, bd));
                let seg = &mut env.state_mut().common.seg;
                seg.update_map = 1;
                seg.update_data = 1;
                set_segdata(seg, 1, SEG_LVL_ALT_Q as SEG_LVL_FEATURES, qi_delta - 2);
                for f in [
                    SEG_LVL_ALT_LF_Y_H,
                    SEG_LVL_ALT_LF_Y_V,
                    SEG_LVL_ALT_LF_U,
                    SEG_LVL_ALT_LF_V,
                ] {
                    set_segdata(seg, 1, f as SEG_LVL_FEATURES, -2);
                    enable_segfeature(seg, 1, f as SEG_LVL_FEATURES);
                }
                enable_segfeature(seg, 1, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
            }
        } else if seg_enabled != 0 {
            if fsg == 0 {
                disable_seg(&mut env.state_mut().common.seg);
                env.exec(UtilsOp::ZeroSegMap);
                let seg = &mut env.state_mut().common.seg;
                seg.update_map = 0;
                seg.update_data = 0;
                clearall_segfeatures(seg);
            } else if is_src_alt != 0 {
                let seg = &mut env.state_mut().common.seg;
                for seg_id in [0, 1] {
                    enable_segfeature(seg, seg_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
                }
                for seg_id in [0, 1] {
                    clear_segdata(seg, seg_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
                    set_segdata(
                        seg,
                        seg_id,
                        SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
                        ALTREF_FRAME as i32,
                    );
                }
                if high_q {
                    enable_segfeature(seg, 0, SEG_LVL_SKIP as SEG_LVL_FEATURES);
                    enable_segfeature(seg, 1, SEG_LVL_SKIP as SEG_LVL_FEATURES);
                }
                seg.update_data = 1;
            } else {
                let seg = &mut env.state_mut().common.seg;
                seg.update_map = 0;
                seg.update_data = 0;
            }
        }
    }

    pub(super) fn apply_roi_map(env: &mut super::env::UtilsEnv<'_>) {
        let (
            delta_q,
            delta_lf,
            skip,
            ref_frame,
            base_qindex,
            best_q,
            worst_q,
            is_intra_only,
            ref_frame_flags,
        ) = {
            let cpi = env.state_mut();
            if should_skip_roi_map(
                cpi.roi.enabled,
                cpi.active_map.enabled,
                cpi.oxcf.speed,
                cpi.oxcf.mode,
            ) {
                cpi.roi.enabled = 0;
                cpi.roi.delta_qp_enabled = 0;
                cpi.roi.reference_enabled = 0;
                return;
            }
            cpi.roi.reference_enabled = 0;
            cpi.roi.delta_qp_enabled = 0;
            (
                cpi.roi.delta_q,
                cpi.roi.delta_lf,
                cpi.roi.skip,
                cpi.roi.ref_frame,
                cpi.common.quant_params.base_qindex,
                cpi.rc.best_quality,
                cpi.rc.worst_quality,
                is_intra_only_frame(&cpi.common),
                cpi.ref_frame_flags,
            )
        };

        let mut qindex = base_qindex;
        let mut skip_enabled = false;
        {
            let seg = &mut env.state_mut().common.seg;
            enable_seg(seg);
            clearall_segfeatures(seg);
        }
        env.exec(UtilsOp::CopyRoiMapToSegMap);

        {
            let cpi = env.state_mut();
            let seg = &mut cpi.common.seg;
            for i in 0..MAX_SEGMENTS {
                for f in [
                    SEG_LVL_ALT_Q,
                    SEG_LVL_SKIP,
                    SEG_LVL_REF_FRAME,
                    SEG_LVL_ALT_LF_Y_H,
                    SEG_LVL_ALT_LF_Y_V,
                    SEG_LVL_ALT_LF_U,
                    SEG_LVL_ALT_LF_V,
                ] {
                    disable_segfeature(seg, i, f as SEG_LVL_FEATURES);
                }
                let idx = i as usize;
                let action = evaluate_roi_segment(
                    delta_q[idx],
                    delta_lf[idx],
                    skip[idx],
                    ref_frame[idx],
                    base_qindex,
                    &mut qindex,
                    best_q,
                    worst_q,
                    is_intra_only,
                    ref_frame_flags,
                );
                if action.delta_q != 0 {
                    enable_segfeature(seg, i, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
                    set_segdata(seg, i, SEG_LVL_ALT_Q as SEG_LVL_FEATURES, action.delta_q);
                    cpi.roi.delta_qp_enabled = 1;
                }
                if action.early_return_delta_lf {
                    return;
                }
                if action.enable_skip {
                    enable_segfeature(seg, i, SEG_LVL_SKIP as SEG_LVL_FEATURES);
                    for f in [
                        SEG_LVL_ALT_LF_Y_H,
                        SEG_LVL_ALT_LF_Y_V,
                        SEG_LVL_ALT_LF_U,
                        SEG_LVL_ALT_LF_V,
                    ] {
                        enable_segfeature(seg, i, f as SEG_LVL_FEATURES);
                        set_segdata(seg, i, f as SEG_LVL_FEATURES, -MAX_LOOP_FILTER);
                    }
                    skip_enabled = true;
                }
                if let Some(rf) = action.ref_frame {
                    enable_segfeature(seg, i, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES);
                    set_segdata(seg, i, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES, rf);
                    cpi.roi.reference_enabled = 1;
                }
            }
        }

        let (delta_qp_en, ref_en) = {
            let cpi = env.state_mut();
            (cpi.roi.delta_qp_enabled, cpi.roi.reference_enabled)
        };
        if delta_qp_en != 0 || skip_enabled || ref_en != 0 {
            env.state_mut().roi.enabled = 1;
            if delta_qp_en != 0 {
                let is_stat_cons = u_int(env, UtilsOp::IsStatConsumptionStage);
                let p = u_ppi(env);
                let (fixed_qp, tuning, mode) = {
                    let cpi = env.state_mut();
                    (
                        cpi.oxcf.q_cfg.use_fixed_qp_offsets,
                        cpi.oxcf.tune_cfg.tuning,
                        cpi.oxcf.mode,
                    )
                };
                let rdmult = u_int(
                    env,
                    UtilsOp::ComputeRdMult(
                        qindex,
                        p.bit_depth,
                        p.gf_update_type,
                        fixed_qp,
                        is_stat_cons,
                        tuning,
                        mode,
                    ),
                );
                env.state_mut().roi.rdmult_delta_qp = rdmult;
            }
        } else {
            let cpi = env.state_mut();
            disable_seg(&mut cpi.common.seg);
            cpi.roi.enabled = 0;
        }
    }

    pub(super) fn apply_active_map(env: &mut super::env::UtilsEnv<'_>) {
        c_assert!(
            0 == 0,
            c"AM_SEGMENT_ID_ACTIVE == CR_SEGMENT_ID_BASE",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            543,
            c"av1_apply_active_map"
        );
        let (update, enabled) = {
            let cpi = env.state_mut();
            if is_intra_only_frame(&cpi.common) || cpi.rc.percent_blocks_inactive == 0 {
                cpi.active_map.enabled = 0;
                cpi.active_map.update = 1;
            }
            (cpi.active_map.update, cpi.active_map.enabled)
        };
        if update != 0 {
            if enabled != 0 {
                env.exec(UtilsOp::CopyActiveMapToSegMap);
                let seg = &mut env.state_mut().common.seg;
                enable_seg(seg);
                enable_segfeature(
                    seg,
                    AM_SEGMENT_ID_INACTIVE,
                    SEG_LVL_SKIP as SEG_LVL_FEATURES,
                );
                for f in [
                    SEG_LVL_ALT_LF_Y_H,
                    SEG_LVL_ALT_LF_Y_V,
                    SEG_LVL_ALT_LF_U,
                    SEG_LVL_ALT_LF_V,
                ] {
                    enable_segfeature(seg, AM_SEGMENT_ID_INACTIVE, f as SEG_LVL_FEATURES);
                    set_segdata(
                        seg,
                        AM_SEGMENT_ID_INACTIVE,
                        f as SEG_LVL_FEATURES,
                        -MAX_LOOP_FILTER,
                    );
                }
            } else {
                let seg = &mut env.state_mut().common.seg;
                for f in [
                    SEG_LVL_SKIP,
                    SEG_LVL_ALT_LF_Y_H,
                    SEG_LVL_ALT_LF_Y_V,
                    SEG_LVL_ALT_LF_U,
                    SEG_LVL_ALT_LF_V,
                ] {
                    disable_segfeature(seg, AM_SEGMENT_ID_INACTIVE, f as SEG_LVL_FEATURES);
                }
                if seg.enabled != 0 {
                    seg.update_data = 1;
                    seg.update_map = 1;
                }
            }
            env.state_mut().active_map.update = 0;
        }
    }

    fn process_tpl_stats_frame(env: &mut super::env::UtilsEnv<'_>) {
        let p = u_ppi(env);
        c_assert!(
            !(p.gf_size > 0) || (env.state_mut().gf_frame_index as i32) < p.gf_size,
            c"IMPLIES(gf_group->size > 0, cpi->gf_frame_index < gf_group->size)",
            c"upstream/aom/av1/encoder/encoder_utils.c",
            593,
            c"process_tpl_stats_frame"
        );
        let r0 = match env.exec(UtilsOp::ComputeTplFrameR0) {
            UtilsOut::OptF64(Some(r0)) => r0,
            UtilsOut::OptF64(None) => return,
            _ => unreachable!(),
        };
        env.state_mut().rd.r0 = r0;
        if u_bool(env, UtilsOp::IsFrameTplEligible) {
            let (sharpness, frames_since_key, frames_to_key) = {
                let cpi = env.state_mut();
                (
                    cpi.oxcf.algo_cfg.sharpness,
                    cpi.rc.frames_since_key,
                    cpi.rc.frames_to_key,
                )
            };
            let (new_boost, gop_alloc) = if p.lap_enabled != 0 {
                let min_boost_factor = (p.baseline_gf_interval as f64).sqrt();
                let proj = av1_get_gfu_boost_projection_factor(
                    min_boost_factor,
                    MAX_GFUBOOST_FACTOR,
                    p.num_stats_req_gfu,
                );
                let gfu_boost = boost_from_projection_factor(proj, r0);
                (
                    combine_prior_with_tpl_boost(
                        min_boost_factor,
                        MAX_BOOST_COMBINE_FACTOR,
                        p.gfu_boost,
                        gfu_boost,
                        p.num_stats_used_gfu,
                    ),
                    None,
                )
            } else {
                let gfu_boost = (200.0_f64 * p.r0_adjust_factor / r0) as i32;
                if sharpness == 3 && p.gf_update_type as i32 != KF_UPDATE as i32 {
                    (
                        gfu_boost,
                        Some((
                            i32::from(frames_since_key == 0),
                            i32::from(p.gf_arf_index != -1),
                            p.gf_group_bits,
                        )),
                    )
                } else {
                    (
                        combine_prior_with_tpl_boost(
                            MIN_BOOST_COMBINE_FACTOR,
                            MAX_BOOST_COMBINE_FACTOR,
                            p.gfu_boost,
                            gfu_boost,
                            frames_to_key,
                        ),
                        None,
                    )
                }
            };
            env.exec(UtilsOp::SetPpiGfuBoost(new_boost));
            if let Some((is_kf, has_arf, gf_bits)) = gop_alloc {
                env.exec(UtilsOp::GopBitAllocAndTargetRate(is_kf, has_arf, gf_bits));
            }
        }
    }

    pub(super) fn set_size_dependent_vars(
        env: &mut super::env::UtilsEnv<'_>,
        q: &mut i32,
        bottom_index: &mut i32,
        top_index: &mut i32,
    ) {
        let (speed, enable_tpl) = {
            let cpi = env.state_mut();
            (cpi.speed, cpi.oxcf.algo_cfg.enable_tpl_model)
        };
        env.exec(UtilsOp::SetSpeedFeaturesFramesize(speed));
        if enable_tpl && u_bool(env, UtilsOp::TplStatsReady) {
            process_tpl_stats_frame(env);
            env.exec(UtilsOp::TplRdmultSetup);
        }

        let (use_fixed, rc_mode, cq_level, cm_w, cm_h) = {
            let cpi = env.state_mut();
            (
                cpi.oxcf.q_cfg.use_fixed_qp_offsets,
                cpi.oxcf.rc_cfg.mode,
                cpi.oxcf.rc_cfg.cq_level,
                cpi.common.width,
                cpi.common.height,
            )
        };
        if use_fixed == 2 && rc_mode as u32 == AOM_Q as u32 {
            *q = cq_level;
            *bottom_index = cq_level;
            *top_index = cq_level;
            env.exec(UtilsOp::SetPpiArfQ(cq_level));
        } else {
            match env.exec(UtilsOp::RcPickQAndBounds(cm_w, cm_h)) {
                UtilsOut::QAndBounds(qv, bot, top) => {
                    *q = qv;
                    *bottom_index = bot;
                    *top_index = top;
                }
                _ => unreachable!(),
            }
            {
                let cpi = env.state_mut();
                if cpi.oxcf.rc_cfg.mode as u32 == AOM_CBR as u32 && cpi.rc.force_max_q != 0 {
                    *q = cpi.rc.worst_quality;
                    cpi.rc.force_max_q = 0;
                }
            }
            if rc_mode as u32 == AOM_Q as u32
                && u_bool(env, UtilsOp::TplFrameIsValid)
                && !is_lossless_rc(&env.state_mut().oxcf.rc_cfg)
            {
                let p = u_ppi(env);
                let (active_worst, best_q, worst_q) = {
                    let cpi = env.state_mut();
                    (
                        cpi.rc.active_worst_quality,
                        cpi.oxcf.rc_cfg.best_allowed_q,
                        cpi.oxcf.rc_cfg.worst_allowed_q,
                    )
                };
                let tpl_q = u_int(env, UtilsOp::TplGetQIndex(active_worst, p.bit_depth));
                let clamped = clamp(tpl_q, best_q, worst_q);
                *q = clamped;
                *bottom_index = clamped;
                *top_index = clamped;
                if p.gf_update_type as i32 == ARF_UPDATE as i32 {
                    env.exec(UtilsOp::SetPpiArfQ(clamped));
                }
            }
            if use_fixed == 1 && rc_mode as u32 == AOM_Q as u32 {
                let p = u_ppi(env);
                if u_bool(env, UtilsOp::IsFrameTplEligible) {
                    let active_worst = env.state_mut().rc.active_worst_quality;
                    let qstep_ratio =
                        compute_fixed_qp_offset_qstep_ratio(p.baseline_gf_interval, active_worst);
                    let picked = u_int(
                        env,
                        UtilsOp::GetQIndexFromQstepRatio(active_worst, qstep_ratio, p.bit_depth),
                    );
                    *q = picked;
                    *bottom_index = picked;
                    *top_index = picked;
                    let ut = p.gf_update_type as i32;
                    if ut == ARF_UPDATE as i32 || ut == KF_UPDATE as i32 || ut == GF_UPDATE as i32 {
                        env.exec(UtilsOp::SetPpiArfQ(picked));
                    }
                } else if p.gf_layer_depth < p.gf_max_layer_depth {
                    let arf_q = compute_layer_arf_q(p.arf_q, p.gf_layer_depth, cq_level);
                    *q = arf_q;
                    *bottom_index = arf_q;
                    *top_index = arf_q;
                }
            }
        }

        if u_bool(env, UtilsOp::IsStatConsumptionStageTwopass)
            && env.state_mut().sf.hl_sf.static_segmentation != 0
        {
            configure_static_seg_features(env);
        }
        let cpi = env.state_mut();
        if cpi.oxcf.rc_cfg.force_max_q != 0 || cpi.oxcf.rc_cfg.over_shoot_pct == 0 {
            *top_index = MAXQ;
        }
        if cpi.oxcf.rc_cfg.under_shoot_pct == 0 {
            *bottom_index = MINQ;
        }
    }

    pub(super) fn update_film_grain_parameters(
        env: &mut super::env::UtilsEnv<'_>,
        cfg: FilmGrainCfgSnapshot,
    ) {
        if !env.state_mut().film_grain_table.is_null() {
            env.exec(UtilsOp::FreeFilmGrainTable);
        }
        if cfg.test_vector != 0 {
            let p = u_ppi(env);
            let cpi = env.state_mut();
            if cpi.common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
                let mut params = film_grain_test_vectors[(cfg.test_vector - 1) as usize];
                if cfg.enable_monochrome {
                    reset_film_grain_chroma_params(&mut params);
                }
                params.bit_depth = p.bit_depth as u32;
                if p.color_range == AOM_CR_FULL_RANGE as i32 {
                    params.clip_to_restricted_range = 0;
                }
                cpi.common.film_grain_params = params;
            }
        } else if cfg.has_table_filename {
            c_assert!(
                u_bool(env, UtilsOp::ErrorSetjmp),
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/encoder/encoder_utils.c",
                816,
                c"av1_update_film_grain_parameters"
            );
            env.exec(UtilsOp::AllocAndReadFilmGrainTable);
        } else if cfg.content as u32 == AOM_CONTENT_FILM as u32 {
            let p = u_ppi(env);
            let cpi = env.state_mut();
            let mut params = cpi.common.film_grain_params;
            params.bit_depth = p.bit_depth as u32;
            if cfg.enable_monochrome {
                reset_film_grain_chroma_params(&mut params);
            }
            if p.color_range == AOM_CR_FULL_RANGE as i32 {
                params.clip_to_restricted_range = 0;
            }
            cpi.common.film_grain_params = params;
        } else {
            env.state_mut().common.film_grain_params = zero_film_grain_params();
        }
    }

    pub(super) fn scale_references(
        env: &mut super::env::UtilsEnv<'_>,
        filter: InterpFilter,
        phase: i32,
        use_optimized_scaler: bool,
    ) {
        let p = u_ppi(env);
        let num_planes = p.num_planes;
        for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
            let ref_frame = rf as MV_REFERENCE_FRAME;
            let slot = (rf - 1) as usize;
            if env.state_mut().ref_frame_flags & av1_ref_frame_flag_list[rf as usize] as i32 == 0 {
                if !u_bool(env, UtilsOp::HasNoStatsStage) {
                    env.state_mut().scaled_ref_buf[slot] = ::core::ptr::null_mut();
                }
                continue;
            }
            let Some(ref_info) = (match env.exec(UtilsOp::InspectRefBuf(ref_frame)) {
                UtilsOut::OptRefInfo(v) => v,
                _ => unreachable!(),
            }) else {
                env.state_mut().scaled_ref_buf[slot] = ::core::ptr::null_mut();
                continue;
            };
            let is_rt = u_bool(env, UtilsOp::IsOnePassRtParams);
            let (skip_svc, skip_rt, cm_w, cm_h) = {
                let cpi = env.state_mut();
                (
                    should_skip_svc_ref_scaling(
                        p.use_svc != 0,
                        cpi.svc.force_zero_mode_spatial_ref != 0,
                        p.rtc_set_ref_cfg != 0,
                        ref_frame,
                        cpi.svc.skip_mvsearch_last != 0,
                        cpi.svc.skip_mvsearch_gf != 0,
                        cpi.svc.skip_mvsearch_altref != 0,
                    ),
                    should_skip_rt_superres_gf(
                        is_rt,
                        cpi.oxcf.superres_cfg.enable_superres,
                        ref_frame,
                        cpi.rc.frame_num_last_gf_refresh,
                        cpi.common.current_frame.frame_number,
                    ),
                    cpi.common.width,
                    cpi.common.height,
                )
            };
            if skip_svc || skip_rt {
                continue;
            }
            if ref_info.y_w != cm_w || ref_info.y_h != cm_h {
                if (ref_info.y_w > cm_w || ref_info.y_h > cm_h)
                    && ref_info.border < AOM_BORDER_IN_PIXELS
                {
                    env.exec(UtilsOp::ReallocRefBorder(ref_frame, num_planes));
                }
                let (force_scaling, new_w, new_h) = match env.exec(UtilsOp::PrepareScaledFb(slot)) {
                    UtilsOut::ScaledFbState(f, w, h) => (f, w, h),
                    _ => unreachable!(),
                };
                if force_scaling || new_w != cm_w || new_h != cm_h {
                    let (ny_w, ny_h, nuv_w, nuv_h) =
                        match env.exec(UtilsOp::ReallocNewFb(force_scaling)) {
                            UtilsOut::Dims4(a, b, c, d) => (a, b, c, d),
                            _ => unreachable!(),
                        };
                    let mut has_opt =
                        av1_has_optimized_scaler(ref_info.y_w, ref_info.y_h, ny_w, ny_h);
                    if num_planes > 1 {
                        has_opt = has_opt
                            && av1_has_optimized_scaler(ref_info.uv_w, ref_info.uv_h, nuv_w, nuv_h);
                    }
                    let opt =
                        use_optimized_scaler && has_opt && p.bit_depth as u32 == AOM_BITS_8 as u32;
                    env.exec(UtilsOp::ResizeNewFb(
                        opt,
                        filter,
                        phase,
                        p.bit_depth as i32,
                        num_planes,
                    ));
                    env.exec(UtilsOp::CommitScaledFb(slot));
                }
            } else {
                env.exec(UtilsOp::BindUnscaledRef(
                    ref_frame,
                    slot,
                    ref_info.y_w,
                    ref_info.y_h,
                ));
            }
        }
    }

    pub(super) fn setup_frame(env: &mut super::env::UtilsEnv<'_>) {
        let p = u_ppi(env);
        let (setup_indep, is_kf_or_sf, sb_choice) = {
            let cpi = env.state_mut();
            let cm = &cpi.common;
            let indep = is_intra_only_frame(cm)
                || cm.features.error_resilient_mode
                || cpi.ext_flags.use_primary_ref_none;
            let kf_sf = (cm.current_frame.frame_type as i32 == KEY_FRAME as i32
                && cm.show_frame != 0)
                || is_sframe(cm);
            let sb = if kf_sf && p.seq_params_locked == 0 {
                Some(select_sb_size_from(
                    &cpi.oxcf,
                    cm.width,
                    cm.height,
                    p.number_spatial_layers as i32,
                ))
            } else {
                None
            };
            (indep, kf_sf, sb)
        };
        if setup_indep {
            env.exec(UtilsOp::SetupPastIndependence);
        }
        if is_kf_or_sf {
            if let Some(sb) = sb_choice {
                env.exec(UtilsOp::SetSeqSbSize(sb));
            }
        } else {
            env.exec(UtilsOp::LoadPrimaryRefContext);
        }
        env.exec(UtilsOp::ResetCurFrameAndPrevRef);
        env.state_mut().vaq_refresh = 0;
    }

    pub(super) fn setup_interp_filter_search_mask(env: &mut super::env::UtilsEnv<'_>) -> u16 {
        let (last_frame_type, alt_ref) = {
            let cpi = env.state_mut();
            (cpi.last_frame_type, cpi.refresh_frame.alt_ref_frame)
        };
        let selected = if last_frame_type as i32 != KEY_FRAME as i32 && !alt_ref {
            match env.exec(UtilsOp::CollectRefInterpSelected) {
                UtilsOut::InterpSelected(s) => s,
                _ => unreachable!(),
            }
        } else {
            [[0_i32; 3]; 8]
        };
        compute_interp_filter_search_mask(last_frame_type, alt_ref, &selected)
    }

    pub(super) fn determine_sc_tools_with_encoding(
        env: &mut super::env::UtilsEnv<'_>,
        q_orig: i32,
    ) {
        let (orig, skip, part_search_orig, fixed_part_orig, interp_filter, border, alloc_pyr, bd) = {
            let cpi = env.state_mut();
            let cm = &cpi.common;
            let oxcf = &cpi.oxcf;
            let orig = ScToolsOrigDecision {
                allow_screen_content_tools: cm.features.allow_screen_content_tools,
                allow_intrabc: cm.features.allow_intrabc,
                use_screen_content_tools: cpi.use_screen_content_tools,
                is_screen_content_type: cpi.is_screen_content_type,
            };
            let skip = should_skip_sc_tools_encoding(
                cpi.sf.rt_sf.use_nonrd_pick_mode != 0,
                oxcf.kf_cfg.fwd_kf_enabled,
                cpi.superres_mode,
                oxcf.mode,
                orig.use_screen_content_tools,
                cm.current_frame.frame_type,
            );
            (
                orig,
                skip,
                cpi.sf.part_sf.partition_search_type,
                cpi.sf.part_sf.fixed_partition_size,
                cm.features.interp_filter,
                oxcf.border_in_pixels,
                cpi.alloc_pyramid,
                cpi.td.mb.e_mbd.bd as u32,
            )
        };
        if skip {
            return;
        }
        let q_quick = quick_run_q_for_sc(is_lossless_rc(&env.state_mut().oxcf.rc_cfg), q_orig);
        env.exec(UtilsOp::ScaleSourcesForScTools(
            interp_filter,
            border,
            alloc_pyr,
        ));
        setup_frame(env);
        env.exec(UtilsOp::PrepareSegForScTools);

        let mut psnr_y = [0.0_f64; 2];
        for (pass, slot) in psnr_y.iter_mut().enumerate() {
            {
                let cpi = env.state_mut();
                if pass == 0 {
                    cpi.common.features.allow_screen_content_tools = false;
                    cpi.common.features.allow_intrabc = false;
                    cpi.use_screen_content_tools = 0;
                } else {
                    cpi.common.features.allow_screen_content_tools = true;
                    cpi.use_screen_content_tools = 1;
                }
                cpi.sf.part_sf.partition_search_type = FIXED_PARTITION as PARTITION_SEARCH_TYPE;
                cpi.sf.part_sf.fixed_partition_size = BLOCK_32X32;
            }
            *slot = match env.exec(UtilsOp::RunScToolsPass(q_quick, bd)) {
                UtilsOut::F64(v) => v,
                _ => unreachable!(),
            };
        }

        let free_tokens = {
            let cpi = env.state_mut();
            let final_dec = resolve_sc_tools_decision(
                psnr_y[0],
                psnr_y[1],
                cpi.palette_pixel_num,
                cpi.common.width,
                cpi.common.height,
                cpi.intrabc_used != 0,
                orig,
            );
            cpi.common.features.allow_screen_content_tools = final_dec.allow_screen_content_tools;
            cpi.common.features.allow_intrabc = final_dec.allow_intrabc;
            cpi.use_screen_content_tools = final_dec.use_screen_content_tools;
            cpi.is_screen_content_type = final_dec.is_screen_content_type;
            cpi.sf.part_sf.partition_search_type = part_search_orig;
            cpi.sf.part_sf.fixed_partition_size = fixed_part_orig;
            !cpi.common.features.allow_screen_content_tools
        };
        if free_tokens {
            env.exec(UtilsOp::FreeTokenInfo);
        }
    }

    pub(super) fn finalize_encoded_frame(env: &mut super::env::UtilsEnv<'_>) {
        let show_existing = u_bool(env, UtilsOp::EncodeShowExistingFrame);
        let p = u_ppi(env);
        let (fb_idx, intra_only, write_fg, is_non_inter) = {
            let cpi = env.state_mut();
            let cm = &cpi.common;
            let write_fg = !show_existing
                && p.fg_params_present != 0
                && (cm.show_frame != 0 || cm.showable_frame != 0);
            (
                cpi.existing_fb_idx_to_show,
                is_intra_only_frame(cm),
                write_fg,
                cm.current_frame.frame_type as i32 != INTER_FRAME as i32,
            )
        };
        if p.reduced_still_hdr == 0 && show_existing {
            c_assert!(
                fb_idx >= 0 && fb_idx < REF_FRAMES as i32,
                c"cpi->existing_fb_idx_to_show >= 0 && cpi->existing_fb_idx_to_show < REF_FRAMES",
                c"upstream/aom/av1/encoder/encoder_utils.c",
                1332,
                c"av1_finalize_encoded_frame"
            );
            let rc = u_int(env, UtilsOp::ExistingFbRefCount);
            c_assert!(
                rc > 0,
                c"frame_to_show->ref_count > 0",
                c"upstream/aom/av1/encoder/encoder_utils.c",
                1340,
                c"av1_finalize_encoded_frame"
            );
            env.exec(UtilsOp::AssignExistingFrameToShow);
        }
        if write_fg {
            env.exec(UtilsOp::WriteCurFrameFgParams(is_non_inter));
            let cpi = env.state_mut();
            cpi.common.film_grain_params.random_seed =
                advance_film_grain_random_seed(cpi.common.film_grain_params.random_seed);
        }
        env.exec(UtilsOp::BroadcastFcToTiles);
        if !intra_only {
            let counts = match env.exec(UtilsOp::ReadSwitchableInterpCounts) {
                UtilsOut::SwitchableCounts(c) => c,
                _ => unreachable!(),
            };
            let cpi = env.state_mut();
            cpi.common.features.interp_filter =
                fix_interp_filter(cpi.common.features.interp_filter, &counts);
        }
    }

    pub(super) fn is_integer_mv_plane<T: PartialEq>(
        cur: &[T],
        ref_buf: &[T],
        pic_width: i32,
        pic_height: i32,
        stride_cur: usize,
        stride_ref: usize,
        force_intpel_info: &mut ForceIntegerMVInfo,
        mut is_perfect: impl FnMut(i32, i32) -> bool,
    ) -> i32 {
        let block_size = FORCE_INT_MV_DECISION_BLOCK_SIZE;
        let block_len = block_size as usize;
        let mut total_blocks = 0_i32;
        let mut matched_blocks = 0_i32;
        let mut perfect_blocks = 0_i32;
        let mut y_pos = 0_i32;
        while y_pos + block_size <= pic_height {
            let mut x_pos = 0_i32;
            while x_pos + block_size <= pic_width {
                total_blocks += 1;
                let mut blocks_match = true;
                for dy in 0..block_size {
                    let cur_off = (y_pos + dy) as usize * stride_cur + x_pos as usize;
                    let ref_off = (y_pos + dy) as usize * stride_ref + x_pos as usize;
                    if cur[cur_off..cur_off + block_len] != ref_buf[ref_off..ref_off + block_len] {
                        blocks_match = false;
                        break;
                    }
                }
                if blocks_match {
                    matched_blocks += 1;
                } else if is_perfect(x_pos, y_pos) {
                    perfect_blocks += 1;
                }
                x_pos += block_size;
            }
            y_pos += block_size;
        }
        update_and_decide_integer_mv(
            force_intpel_info,
            total_blocks,
            matched_blocks,
            perfect_blocks,
        )
    }

    #[inline]
    pub(super) fn film_grain_cfg_from(oxcf: &AV1EncoderConfig) -> FilmGrainCfgSnapshot {
        FilmGrainCfgSnapshot {
            test_vector: oxcf.tune_cfg.film_grain_test_vector,
            has_table_filename: !oxcf.tune_cfg.film_grain_table_filename.is_null(),
            content: oxcf.tune_cfg.content,
            enable_monochrome: oxcf.tool_cfg.enable_monochrome,
        }
    }

    #[inline]
    pub(super) fn int_mv_plane_lens(w: i32, h: i32, sc: usize, sr: usize) -> (usize, usize) {
        if h >= FORCE_INT_MV_DECISION_BLOCK_SIZE && w >= FORCE_INT_MV_DECISION_BLOCK_SIZE {
            (
                (h - 1) as usize * sc + w as usize,
                (h - 1) as usize * sr + w as usize,
            )
        } else {
            (0, 0)
        }
    }

    #[inline]
    pub(super) fn ssim_grid_len(mi_rows: i32, mi_cols: i32) -> usize {
        let mw = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
        let mh = i32::from(mi_size_high[BLOCK_16X16 as usize]);
        (((mi_rows + mh - 1) / mh) * ((mi_cols + mw - 1) / mw)) as usize
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_ppi_snap(
        gf_size: i32,
        gf_update_type: FRAME_UPDATE_TYPE,
        gf_arf_index: i32,
        gf_layer_depth: i32,
        gf_max_layer_depth: i32,
        avg_q: f64,
        baseline_gf_interval: i32,
        num_stats_req_gfu: i32,
        num_stats_used_gfu: i32,
        gfu_boost: i32,
        gf_group_bits: i64,
        arf_q: i32,
        sq: &SequenceHeader,
        use_svc: i32,
        lap_enabled: i32,
        r0_adjust_factor: f64,
        rtc_set_ref_cfg: i32,
        seq_params_locked: i32,
        number_spatial_layers: u32,
    ) -> PpiSnap {
        PpiSnap {
            use_svc,
            avg_q,
            bit_depth: sq.bit_depth,
            color_range: sq.color_range,
            num_planes: num_planes_from_seq(sq),
            gf_size,
            gf_update_type,
            gf_arf_index,
            gf_layer_depth,
            gf_max_layer_depth,
            lap_enabled,
            baseline_gf_interval,
            num_stats_req_gfu,
            num_stats_used_gfu,
            gfu_boost,
            gf_group_bits,
            arf_q,
            r0_adjust_factor,
            rtc_set_ref_cfg,
            seq_params_locked,
            number_spatial_layers,
            reduced_still_hdr: sq.reduced_still_picture_hdr,
            fg_params_present: sq.film_grain_params_present,
        }
    }

    pub(super) fn set_mb_ssim_rdmult_scaling(
        mi_rows: i32,
        mi_cols: i32,
        factors: &mut [f64],
        mut block_var: impl FnMut(i32, i32) -> f64,
    ) {
        let num_mi_w = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
        let num_mi_h = i32::from(mi_size_high[BLOCK_16X16 as usize]);
        let num_cols = (mi_cols + num_mi_w - 1) / num_mi_w;
        let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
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
                        var += block_var(mi_row, mi_col);
                        num_of_var += 1.0_f64;
                        mi_col += 2;
                    }
                    mi_row += 2;
                }
                let scale = ssim_var_to_rdmult_scale(var / num_of_var);
                factors[index] = scale;
                log_sum += scale.ln();
            }
        }
        if !factors.is_empty() {
            normalize_ssim_rdmult_scales(factors, log_sum);
        }
    }
}

mod env {
    use super::*;

    /// Exclusive lifetime-bound boundary around `AV1_COMP` for `encoder_utils`
    /// orchestration. All fields are private and construction is `unsafe`;
    /// safe methods enforce non-aliasing via `&mut self` and compute buffer
    /// extents from `cpi` rather than trusting caller-supplied lengths.
    pub(super) struct UtilsEnv<'a> {
        cpi: *mut AV1_COMP,
        fg_table_filename: *const c_char,
        cur_ref_yv12: *const YV12_BUFFER_CONFIG,
        cur_new_fb: *mut RefCntBuffer,
        _marker: PhantomData<&'a mut AV1_COMP>,
    }

    enum Access<'a> {
        State(&'a mut AV1_COMP),
        Out(core::UtilsOut),
    }

    impl UtilsEnv<'_> {
        // SAFETY: `cpi` must be valid, initialized, and exclusively accessible
        // for `'a` (with `(*cpi).ppi`, when non-null, pointing to a valid
        // `AV1_PRIMARY` accessed strictly via disjoint leaf-field raw pointers).
        // When `fg_table_filename` is non-null it must point to a valid
        // NUL-terminated path string for `'a`.
        #[inline]
        pub(super) unsafe fn new(cpi: *mut AV1_COMP, fg_table_filename: *const c_char) -> Self {
            Self {
                cpi,
                fg_table_filename,
                cur_ref_yv12: ptr::null(),
                cur_new_fb: ptr::null_mut(),
                _marker: PhantomData,
            }
        }

        #[inline]
        fn enter(&mut self, op: Option<core::UtilsOp>) -> Access<'_> {
            // SAFETY: `self.cpi` and its internal pointers satisfy `Self::new`'s
            // invariants; `&mut self` guarantees no live Rust references alias
            // `cpi`, and `(*cpi).ppi` is only accessed via disjoint leaf-field
            // raw pointers (never `&*ppi` or `&mut *ppi`).
            unsafe { dispatch_eu(self, op) }
        }

        #[inline]
        pub(super) fn state_mut(&mut self) -> &mut AV1_COMP {
            match self.enter(None) {
                Access::State(cpi) => cpi,
                Access::Out(_) => unreachable!(),
            }
        }

        #[inline]
        pub(super) fn exec(&mut self, op: core::UtilsOp) -> core::UtilsOut {
            match self.enter(Some(op)) {
                Access::Out(out) => out,
                Access::State(_) => unreachable!(),
            }
        }
    }

    // SAFETY: caller holds `&mut UtilsEnv` created by `UtilsEnv::new`; never
    // forms whole-struct `&*ppi`, `&mut *ppi`, `&(*ppi).gf_group`, or
    // `&(*ppi).p_rc` (every `ppi`, `gf_group`, and `p_rc` access is a disjoint
    // leaf read/write through raw pointers).
    #[inline]
    unsafe fn dispatch_eu<'a>(e: &'a mut UtilsEnv<'_>, op: Option<core::UtilsOp>) -> Access<'a> {
        use super::core::{TplBlockSample, UtilsOp as Op, UtilsOut as Out};
        let c = e.cpi;
        let Some(op) = op else {
            return Access::State(&mut *c);
        };
        let (p, cm, seg) = ((*c).ppi, &raw mut (*c).common, &raw mut (*c).common.seg);
        let (seg_len, gi) = (
            ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize,
            (*c).gf_frame_index as usize,
        );
        let err = |k, m: &::core::ffi::CStr| aom_internal_error((*cm).error, k, m.as_ptr());
        let rinfo = |r: *const YV12_BUFFER_CONFIG| super::core::RefBufInfo {
            y_w: (*r).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            y_h: (*r).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            uv_w: (*r).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
            uv_h: (*r).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
            border: (*r).border,
        };
        let mut out = Out::Unit;
        match op {
            Op::PpiSnap => {
                out = Out::PpiSnap(if p.is_null() {
                    ::core::mem::zeroed()
                } else {
                    let (g, pr) = (&raw const (*p).gf_group, &raw const (*p).p_rc);
                    core::build_ppi_snap(
                        (*g).size,
                        (*g).update_type[gi],
                        (*g).arf_index,
                        (*g).layer_depth[gi],
                        (*g).max_layer_depth,
                        (*pr).avg_q,
                        (*pr).baseline_gf_interval,
                        (*pr).num_stats_required_for_gfu_boost,
                        (*pr).num_stats_used_for_gfu_boost,
                        (*pr).gfu_boost,
                        (*pr).gf_group_bits,
                        (*pr).arf_q,
                        &(*p).seq_params,
                        (*p).use_svc,
                        (*p).lap_enabled,
                        (*p).tpl_data.r0_adjust_factor,
                        (*p).rtc_ref.set_ref_frame_config,
                        (*p).seq_params_locked,
                        (*p).number_spatial_layers,
                    )
                })
            }
            Op::SetPpiGfuBoost(v) => (*p).p_rc.gfu_boost = v,
            Op::SetPpiArfQ(v) => (*p).p_rc.arf_q = v,
            Op::IsOnePassRtParams => out = Out::Bool(is_one_pass_rt_params(c) != 0),
            Op::HasNoStatsStage => out = Out::Bool(has_no_stats_stage(c) != 0),
            Op::IsStatConsumptionStage => out = Out::Int(is_stat_consumption_stage(c)),
            Op::IsStatConsumptionStageTwopass => {
                out = Out::Bool(is_stat_consumption_stage_twopass(c) != 0)
            }
            Op::ReleaseScaledRef(i, chk) => {
                assert!(i < INTER_REFS_PER_FRAME as usize);
                let b = (*c).scaled_ref_buf[i];
                if !b.is_null()
                    && (!chk || {
                        let r = get_ref_frame_buf(cm, GOLDEN_FRAME as i32 as MV_REFERENCE_FRAME);
                        (*b).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                            == (*r).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
                            && (*b).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                                == (*r).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
                    })
                {
                    (*b).ref_count -= 1;
                    (*c).scaled_ref_buf[i] = ptr::null_mut();
                }
            }
            Op::ZeroSegMap => ptr::write_bytes((*c).enc_seg.map, 0, seg_len),
            Op::CopyRoiMapToSegMap => {
                ptr::copy_nonoverlapping((*c).roi.roi_map, (*c).enc_seg.map, seg_len)
            }
            Op::CopyActiveMapToSegMap => {
                ptr::copy_nonoverlapping((*c).active_map.map, (*c).enc_seg.map, seg_len)
            }
            Op::ComputeQDelta(q1, q2, bd) => {
                out = Out::Int(av1_compute_qdelta(&raw const (*c).rc, q1, q2, bd))
            }
            Op::ComputeRdMult(q, bd, ut, fq, sc, t, m) => {
                out = Out::Int(av1_compute_rd_mult(
                    q,
                    bd,
                    ut,
                    0,
                    15,
                    INTER_FRAME as FRAME_TYPE,
                    fq,
                    sc,
                    t,
                    m,
                ))
            }
            Op::ComputeTplFrameR0 => {
                let td = &raw mut (*p).tpl_data;
                let tf = (*td).tpl_frame.add(gi);
                let r0 = ((*tf).is_valid != 0)
                    .then(|| {
                        let st = (*tf).tpl_stats_ptr;
                        let v = core::compute_tpl_frame_r0(
                            (*cm).mi_params.mi_rows,
                            (*cm).superres_upscaled_width,
                            (*cm).superres_scale_denominator,
                            (*tf).stride,
                            (*td).tpl_stats_block_mis_log2,
                            (*tf).base_rdmult,
                            |pos| {
                                let s = st.offset(pos as isize);
                                TplBlockSample {
                                    srcrf_dist: (*s).srcrf_dist,
                                    recrf_dist: (*s).recrf_dist,
                                    mc_dep_rate: (*s).mc_dep_rate,
                                    mc_dep_dist: (*s).mc_dep_dist,
                                }
                            },
                        );
                        if v.is_none() {
                            (*tf).is_valid = 0;
                        }
                        v
                    })
                    .flatten();
                out = Out::OptF64(r0);
            }
            Op::IsFrameTplEligible => {
                out = Out::Bool(is_frame_tpl_eligible(&raw const (*p).gf_group, gi as u8) != 0)
            }
            Op::GopBitAllocAndTargetRate(kf, arf, bits) => {
                av1_gop_bit_allocation(c, &raw mut (*c).rc, &raw mut (*p).gf_group, kf, arf, bits);
                av1_setup_target_rate(c);
            }
            Op::SetSpeedFeaturesFramesize(s) => av1_set_speed_features_framesize_dependent(c, s),
            Op::TplStatsReady => {
                out = Out::Bool(av1_tpl_stats_ready(&raw mut (*p).tpl_data, gi as i32) != 0)
            }
            Op::TplRdmultSetup => av1_tpl_rdmult_setup(c),
            Op::RcPickQAndBounds(w, h) => {
                let (mut b, mut t) = (0, 0);
                let q = av1_rc_pick_q_and_bounds(c, w, h, gi as i32, &raw mut b, &raw mut t);
                out = Out::QAndBounds(q, b, t);
            }
            Op::TplFrameIsValid => {
                out = Out::Bool((*(*p).tpl_data.tpl_frame.add(gi)).is_valid != 0)
            }
            Op::TplGetQIndex(awq, bd) => {
                out = Out::Int(av1_tpl_get_q_index(
                    &raw mut (*p).tpl_data,
                    gi as i32,
                    awq,
                    bd,
                ))
            }
            Op::GetQIndexFromQstepRatio(awq, r, bd) => {
                out = Out::Int(av1_get_q_index_from_qstep_ratio(awq, r, bd))
            }
            Op::FreeFilmGrainTable => {
                aom_film_grain_table_free((*c).film_grain_table);
                aom_free((*c).film_grain_table.cast());
                (*c).film_grain_table = ptr::null_mut();
            }
            Op::ErrorSetjmp => out = Out::Bool((*(*cm).error).setjmp != 0),
            Op::AllocAndReadFilmGrainTable => {
                let fg = aom_calloc(1, ::core::mem::size_of::<aom_film_grain_table_t>()).cast();
                (*c).film_grain_table = fg;
                if fg.is_null() {
                    err(
                        AOM_CODEC_MEM_ERROR,
                        c"Failed to allocate cpi->film_grain_table",
                    );
                }
                aom_film_grain_table_read(fg, e.fg_table_filename, (*cm).error);
            }
            Op::InspectRefBuf(rf) => {
                let r = get_ref_frame_yv12_buf(cm, rf) as *const YV12_BUFFER_CONFIG;
                e.cur_ref_yv12 = r;
                out = Out::OptRefInfo((!r.is_null()).then(|| rinfo(r)));
            }
            Op::ReallocRefBorder(rf, np) => {
                let fb = get_ref_frame_buf(cm, rf);
                if aom_yv12_realloc_with_new_border_c(
                    &raw mut (*fb).buf,
                    AOM_BORDER_IN_PIXELS,
                    (*cm).features.byte_alignment,
                    (*c).alloc_pyramid,
                    np,
                ) != 0
                {
                    err(AOM_CODEC_MEM_ERROR, c"Failed to allocate frame buffer");
                }
            }
            Op::PrepareScaledFb(slot) => {
                assert!(slot < INTER_REFS_PER_FRAME as usize);
                let mut fb = (*c).scaled_ref_buf[slot];
                let force = fb.is_null();
                if force {
                    let idx = get_free_fb(cm);
                    if idx == INVALID_IDX {
                        err(AOM_CODEC_MEM_ERROR, c"Unable to find free frame buffer");
                    }
                    fb = (*(*cm).buffer_pool).frame_bufs.offset(idx as isize);
                }
                e.cur_new_fb = fb;
                let info = rinfo(&raw const (*fb).buf);
                out = Out::ScaledFbState(force, info.y_w, info.y_h);
            }
            Op::ReallocNewFb(force) => {
                assert!(!e.cur_new_fb.is_null());
                let (fb, sp) = (e.cur_new_fb, (*cm).seq_params);
                if aom_realloc_frame_buffer(
                    &raw mut (*fb).buf,
                    (*cm).width,
                    (*cm).height,
                    (*sp).subsampling_x,
                    (*sp).subsampling_y,
                    (*sp).use_highbitdepth as i32,
                    AOM_BORDER_IN_PIXELS,
                    (*cm).features.byte_alignment,
                    ptr::null_mut(),
                    None,
                    ptr::null_mut(),
                    false,
                    0,
                ) != 0
                {
                    if force {
                        (*fb).ref_count -= 1;
                    }
                    err(AOM_CODEC_MEM_ERROR, c"Failed to allocate frame buffer");
                }
                let i = rinfo(&raw const (*fb).buf);
                out = Out::Dims4(i.y_w, i.y_h, i.uv_w, i.uv_h);
            }
            Op::ResizeNewFb(opt, flt, ph, bd, np) => {
                assert!(!e.cur_new_fb.is_null() && !e.cur_ref_yv12.is_null());
                let dst = &raw mut (*e.cur_new_fb).buf;
                if opt {
                    av1_resize_and_extend_frame_c(e.cur_ref_yv12, dst, flt, ph, np);
                } else if !av1_resize_and_extend_frame_nonnormative(e.cur_ref_yv12, dst, bd, np) {
                    err(
                        AOM_CODEC_MEM_ERROR,
                        c"Failed to allocate buffer during resize",
                    );
                }
            }
            Op::CommitScaledFb(slot) => {
                assert!(slot < INTER_REFS_PER_FRAME as usize && !e.cur_new_fb.is_null());
                (*c).scaled_ref_buf[slot] = e.cur_new_fb;
                alloc_frame_mvs(cm, e.cur_new_fb);
            }
            Op::BindUnscaledRef(rf, slot, w, h) => {
                assert!(slot < INTER_REFS_PER_FRAME as usize);
                let b = get_ref_frame_buf(cm, rf);
                (*b).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = w;
                (*b).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = h;
                (*c).scaled_ref_buf[slot] = b;
                (*b).ref_count += 1;
            }
            Op::SetupPastIndependence => av1_setup_past_independence(cm),
            Op::SetSeqSbSize(sb) => set_sb_size_ref(&mut *(*cm).seq_params, sb),
            Op::LoadPrimaryRefContext => {
                let pr = get_primary_ref_frame_buf(cm);
                if pr.is_null() {
                    av1_setup_past_independence(cm);
                    (*cm).seg.update_map = 1;
                    (*cm).seg.update_data = 1;
                } else {
                    *(*cm).fc = (*pr).frame_context;
                }
            }
            Op::ResetCurFrameAndPrevRef => {
                (*(*cm).cur_frame).interp_filter_selected = [0; 4];
                (*cm).prev_frame = get_primary_ref_frame_buf(cm);
            }
            Op::CollectRefInterpSelected => {
                let mut s = [[0_i32; 3]; 8];
                for (r, dst) in s.iter_mut().enumerate().skip(LAST_FRAME as usize) {
                    let b = get_ref_frame_buf(cm, r as MV_REFERENCE_FRAME);
                    if !b.is_null() {
                        dst.copy_from_slice(&(&(*b).interp_filter_selected)[..3]);
                    }
                }
                out = Out::InterpSelected(s);
            }
            Op::ScaleSourcesForScTools(flt, bp, ap) => {
                let scale = |src, dst| {
                    av1_realloc_and_scale_if_required(cm, src, dst, flt, 0, false, false, bp, ap)
                };
                (*c).source = scale((*c).unscaled_source, &raw mut (*c).scaled_source);
                if !(*c).unscaled_last_source.is_null() {
                    (*c).last_source =
                        scale((*c).unscaled_last_source, &raw mut (*c).scaled_last_source);
                }
            }
            Op::PrepareSegForScTools => {
                if (*cm).seg.enabled != 0 {
                    if (*cm).seg.update_data == 0 && !(*cm).prev_frame.is_null() {
                        copy_segfeatures(&mut *seg, &(*(*cm).prev_frame).seg);
                        (*cm).seg.enabled = (*(*cm).prev_frame).seg.enabled;
                    } else {
                        calculate_segdata(&mut *seg);
                    }
                } else {
                    ptr::write_bytes(seg, 0, 1);
                }
                copy_segfeatures(&mut (*(*cm).cur_frame).seg, &*seg);
                (*(*cm).cur_frame).seg.enabled = (*cm).seg.enabled;
            }
            Op::RunScToolsPass(q_quick, bd) => {
                let qc = &raw const (*c).oxcf.q_cfg;
                av1_set_quantizer(
                    cm,
                    (*qc).qm_minlevel,
                    (*qc).qm_maxlevel,
                    q_quick,
                    i32::from((*qc).enable_chroma_deltaq),
                    i32::from((*qc).enable_hdr_deltaq),
                    (*c).oxcf.mode as i32 == ALLINTRA as i32,
                    (*c).oxcf.tune_cfg.tuning,
                );
                av1_set_speed_features_qindex_dependent(c, (*c).oxcf.speed);
                av1_init_quantizer(
                    &raw mut (*c).enc_quant_dequant_params,
                    &raw mut (*cm).quant_params,
                    (*(*cm).seq_params).bit_depth,
                    (*c).oxcf.algo_cfg.sharpness,
                );
                av1_set_variance_partition_thresholds(c, q_quick, 0);
                av1_encode_frame(c);
                let mut st = core::zero_psnr_stats();
                aom_calc_highbd_psnr(
                    (*c).source,
                    &raw mut (*(*cm).cur_frame).buf,
                    &raw mut st,
                    bd,
                    bd,
                );
                out = Out::F64(st.psnr[0]);
            }
            Op::FreeTokenInfo => free_token_info(&raw mut (*c).token_info),
            Op::EncodeShowExistingFrame => out = Out::Bool(encode_show_existing_frame(cm) != 0),
            Op::ExistingFbRefCount => {
                let idx = (*c).existing_fb_idx_to_show as usize;
                assert!(idx < REF_FRAMES as usize);
                let f = (*cm).ref_frame_map[idx];
                if f.is_null() {
                    err(
                        AOM_CODEC_UNSUP_BITSTREAM,
                        c"Buffer does not contain a reconstructed frame",
                    );
                }
                out = Out::Int((*f).ref_count);
            }
            Op::AssignExistingFrameToShow => {
                let idx = (*c).existing_fb_idx_to_show as usize;
                assert!(idx < REF_FRAMES as usize);
                assign_frame_buffer_p(&raw mut (*cm).cur_frame, (*cm).ref_frame_map[idx]);
            }
            Op::WriteCurFrameFgParams(set_upd) => {
                (*(*cm).cur_frame).film_grain_params = (*cm).film_grain_params;
                if set_upd {
                    (*(*cm).cur_frame).film_grain_params.update_parameters = 1;
                }
            }
            Op::BroadcastFcToTiles => {
                let (n, fc) = (((*cm).tiles.rows * (*cm).tiles.cols) as isize, *(*cm).fc);
                for i in 0..n {
                    (*(*c).tile_data.offset(i)).tctx = fc;
                }
            }
            Op::ReadSwitchableInterpCounts => {
                out = Out::SwitchableCounts((*(*c).td.counts).switchable_interp)
            }
        }
        Access::Out(out)
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, and any non-null entry in `(*cpi).scaled_ref_buf`
// must point to valid frame buffers and encoder state.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_scaled_references(cpi: *mut AV1_COMP) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::release_scaled_references(&mut env);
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
// SAFETY: `cpi` and `(*cpi).ppi` must be valid; when ROI is enabled and active,
// `(*cpi).enc_seg.map` and `(*cpi).roi.roi_map` must be valid for
// `mi_rows * mi_cols` bytes and non-overlapping.
pub unsafe extern "C-unwind" fn av1_apply_roi_map(cpi: *mut AV1_COMP) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::apply_roi_map(&mut env);
}

// SAFETY: `cpi` must be valid; when `active_map.update != 0 && active_map.enabled != 0`,
// `enc_seg.map` and `active_map.map` must be valid non-overlapping buffers of
// `mi_rows * mi_cols` bytes.
pub unsafe extern "C-unwind" fn av1_apply_active_map(cpi: *mut AV1_COMP) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::apply_active_map(&mut env);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `q`, `bottom_index`, and `top_index` must be
// valid writable pointers.
pub unsafe extern "C-unwind" fn av1_set_size_dependent_vars(
    cpi: *mut AV1_COMP,
    q: *mut i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::set_size_dependent_vars(&mut env, &mut *q, &mut *bottom_index, &mut *top_index);
}

// SAFETY: `ppi` and `oxcf` must point to valid, initialized structs.
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters_seq(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) {
    let o = &*oxcf;
    *(&raw mut (*ppi).seq_params.film_grain_params_present) = core::seq_film_grain_present(
        o.tune_cfg.film_grain_test_vector,
        !o.tune_cfg.film_grain_table_filename.is_null(),
        o.tune_cfg.content,
        o.noise_level,
    );
}

// SAFETY: `cpi`, `(*cpi).common.seq_params`, `(*cpi).common.error`, and `oxcf`
// must point to valid initialized structs.
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters(
    cpi: *mut AV1_COMP,
    oxcf: *const AV1EncoderConfig,
) {
    let mut env = env::UtilsEnv::new(cpi, (*oxcf).tune_cfg.film_grain_table_filename);
    core::update_film_grain_parameters(&mut env, core::film_grain_cfg_from(&*oxcf));
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.buffer_pool`, `seq_params`, and
// `error` must point to valid, initialized encoder state.
pub unsafe extern "C-unwind" fn av1_scale_references(
    cpi: *mut AV1_COMP,
    filter: InterpFilter,
    phase: i32,
    use_optimized_scaler: i32,
) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::scale_references(&mut env, filter, phase, use_optimized_scaler != 0);
}

// SAFETY: `oxcf` must point to a valid, initialized `AV1EncoderConfig`.
pub unsafe extern "C-unwind" fn av1_select_sb_size(
    oxcf: *const AV1EncoderConfig,
    width: i32,
    height: i32,
    number_spatial_layers: i32,
) -> BLOCK_SIZE {
    core::select_sb_size_from(&*oxcf, width, height, number_spatial_layers)
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.seq_params`, `(*cpi).common.cur_frame`,
// and `(*cpi).common.fc` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_setup_frame(cpi: *mut AV1_COMP) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::setup_frame(&mut env);
}

// SAFETY: `cpi` and its active reference frame buffers must be valid.
pub unsafe extern "C-unwind" fn av1_setup_interp_filter_search_mask(cpi: *mut AV1_COMP) -> u16 {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::setup_interp_filter_search_mask(&mut env)
}

// SAFETY: `cpi`, `(*cpi).common.cur_frame`, `(*cpi).common.seq_params`,
// `(*cpi).unscaled_source`, and encoder buffers must be valid for trial encodes.
pub unsafe extern "C-unwind" fn av1_determine_sc_tools_with_encoding(
    cpi: *mut AV1_COMP,
    q_orig: i32,
) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::determine_sc_tools_with_encoding(&mut env, q_orig);
}

// SAFETY: `cpi`, `(*cpi).common.seq_params`, `(*cpi).common.fc`,
// `(*cpi).tile_data` (with `tiles.cols * tiles.rows` entries), and
// `(*cpi).td.counts` (when non-intra) must be valid.
pub unsafe extern "C-unwind" fn av1_finalize_encoded_frame(cpi: *mut AV1_COMP) {
    let mut env = env::UtilsEnv::new(cpi, ptr::null());
    core::finalize_encoded_frame(&mut env);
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
    let (w, h) = (
        (*cur_picture).c2rust_unnamed.c2rust_unnamed.y_width,
        (*cur_picture).c2rust_unnamed_0.c2rust_unnamed.y_height,
    );
    let (sc, sr) = (
        (*cur_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride as usize,
        (*last_picture).c2rust_unnamed_3.c2rust_unnamed.y_stride as usize,
    );
    let (yc, yr) = (
        (*cur_picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*last_picture).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
    );
    let (cl, rl) = core::int_mv_plane_lens(w, h, sc, sr);
    let mut perf = |x, y| {
        av1_hash_is_horizontal_perfect(cur_picture, FORCE_INT_MV_DECISION_BLOCK_SIZE, x, y) != 0
            || av1_hash_is_vertical_perfect(cur_picture, FORCE_INT_MV_DECISION_BLOCK_SIZE, x, y)
                != 0
    };
    if ((*cur_picture).flags & YV12_FLAG_HIGHBITDEPTH) != 0 {
        let c = if cl == 0 {
            &[]
        } else {
            ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(yc), cl)
        };
        let r = if rl == 0 {
            &[]
        } else {
            ::core::slice::from_raw_parts(CONVERT_TO_SHORTPTR(yr), rl)
        };
        core::is_integer_mv_plane(c, r, w, h, sc, sr, &mut *force_intpel_info, &mut perf)
    } else {
        let c = if cl == 0 {
            &[]
        } else {
            ::core::slice::from_raw_parts(yc, cl)
        };
        let r = if rl == 0 {
            &[]
        } else {
            ::core::slice::from_raw_parts(yr, rl)
        };
        core::is_integer_mv_plane(c, r, w, h, sc, sr, &mut *force_intpel_info, &mut perf)
    }
}

// SAFETY: `cpi`, `(*cpi).source`, and `(*cpi).ssim_rdmult_scaling_factors`
// (writable for `num_rows * num_cols` `f64` elements) must be valid.
pub unsafe extern "C-unwind" fn av1_set_mb_ssim_rdmult_scaling(cpi: *mut AV1_COMP) {
    let (mr, mc) = (
        (*cpi).common.mi_params.mi_rows,
        (*cpi).common.mi_params.mi_cols,
    );
    let (xd, yb, ys) = (
        &raw const (*cpi).td.mb.e_mbd,
        (*(*cpi).source).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride,
    );
    let n = core::ssim_grid_len(mr, mc);
    let f = if n == 0 {
        &mut []
    } else {
        ::core::slice::from_raw_parts_mut((*cpi).ssim_rdmult_scaling_factors, n)
    };
    core::set_mb_ssim_rdmult_scaling(mr, mc, f, |r, c| {
        let mut buf = buf_2d {
            buf: yb.wrapping_offset(((r << 2) * ys + (c << 2)) as isize),
            buf0: ptr::null_mut(),
            width: 0,
            height: 0,
            stride: ys,
        };
        av1_get_perpixel_variance_facade(cpi, xd, &raw mut buf, BLOCK_8X8, AOM_PLANE_Y) as f64
    });
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized structs.
pub unsafe extern "C-unwind" fn av1_save_all_coding_context(cpi: *mut AV1_COMP) {
    let mv_stats = *(&raw const (*(*(&raw const (*cpi).ppi))).mv_stats);
    if core::save_coding_context(&mut *cpi, mv_stats) {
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
    let rd = |x: *const YV12_BUFFER_CONFIG| core::FrameDimSummary {
        y_height: (*x).c2rust_unnamed_0.c2rust_unnamed.y_height,
        y_width: (*x).c2rust_unnamed.c2rust_unnamed.y_width,
        uv_height: (*x).c2rust_unnamed_0.c2rust_unnamed.uv_height,
        uv_width: (*x).c2rust_unnamed.c2rust_unnamed.uv_width,
        y_stride: (*x).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        uv_stride: (*x).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        border: (*x).border,
        highbitdepth: ((*x).flags & YV12_FLAG_HIGHBITDEPTH) != 0,
    };
    core::equal_dimensions_and_border(rd(a), rd(b))
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_all_coding_context(cpi: *mut AV1_COMP) {
    (*(*cpi).ppi).mv_stats = core::restore_extra_coding_context(&mut *cpi);
    restore_cdef_coding_context(
        &raw mut (*cpi).common.cdef_info,
        &raw const (*cpi).coding_context.cdef_info,
    );
    if !is_intra_only_frame(&(*cpi).common) {
        release_scaled_references(cpi);
    }
}

// SAFETY: `dst` and `src` must point to valid `CdefInfo` structs (`dst` writable, `src` readable).
#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_cdef_coding_context(
    dst: *mut CdefInfo,
    src: *const CdefInfo,
) {
    core::restore_cdef_coding_context(&mut *dst, &*src);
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
