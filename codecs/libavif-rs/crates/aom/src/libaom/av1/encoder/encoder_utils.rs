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

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::av1::common::av1_common_int::is_sframe;
use crate::av1::common::resize::av1_has_optimized_scaler;
use crate::av1::encoder::encoder::av1_ref_frame_flag_list;

pub const MIN_BOOST_COMBINE_FACTOR: f64 = 4.0_f64;
pub const MAX_BOOST_COMBINE_FACTOR: f64 = 12.0_f64;
pub const STRICT_PSNR_DIFF_THRESH: f64 = 0.9_f64;

#[forbid(unsafe_code)]
mod core {
    use super::{
        film_grain_test_vectors, MAX_BOOST_COMBINE_FACTOR, MIN_BOOST_COMBINE_FACTOR,
        STRICT_PSNR_DIFF_THRESH,
    };
    use crate::av1::common::av1_common_int::{is_intra_only_frame, num_planes_from_seq};
    use crate::av1::common::common_data::{block_size_wide, mi_size_high, mi_size_wide};
    use crate::av1::common::seg_common::{clearall_segfeatures, enable_segfeature, set_segdata};
    use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
    use crate::av1::encoder::encoder::av1_pixels_to_mi;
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
    pub(super) fn is_lossless_rc(rc_cfg: &RateControlCfg) -> bool {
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
        RefuseRoiMapSize,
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
        TplStatsReady,
        TplFrameIsValid,
        GetQIndexFromQstepRatio(i32, f64, aom_bit_depth_t),
        FreeFilmGrainTable,
        ErrorSetjmp,
        AllocAndReadFilmGrainTable,
        InspectRefBuf(MV_REFERENCE_FRAME),
        PrepareScaledFb(usize),
        BindUnscaledRef(MV_REFERENCE_FRAME, usize),
        SetSeqSbSize(BLOCK_SIZE),
        ResetCurFrameAndPrevRef,
        CollectRefInterpSelected,
        PrepareSegForScTools,
        FreeTokenInfo,
        EncodeShowExistingFrame,
        ExistingFbRefCount,
        AssignExistingFrameToShow,
        WriteCurFrameFgParams(bool),
        BroadcastFcToTiles,
        ReadSwitchableInterpCounts,
    }

    /// Requests whose callee relies on encoder state that `exec_c` can't check.
    pub(super) enum UtilsOpC {
        GopBitAllocAndTargetRate(i32, i32, i64),
        SetSpeedFeaturesFramesize(i32),
        TplRdmultSetup,
        RcPickQAndBounds(i32, i32),
        TplGetQIndex(i32, aom_bit_depth_t),
        ReallocRefBorder(MV_REFERENCE_FRAME, i32),
        ReallocNewFb(bool),
        ResizeNewFb(bool, InterpFilter, i32, i32, i32),
        CommitScaledFb(usize),
        SetupPastIndependence,
        LoadPrimaryRefContext,
        ScaleSourcesForScTools(InterpFilter, i32, bool),
        RunScToolsPass(i32, u32),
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
    pub(super) fn u_ppi(env: &mut super::env::UtilsEnv<'_>) -> PpiSnap {
        match env.exec(UtilsOp::PpiSnap) {
            UtilsOut::PpiSnap(p) => p,
            _ => unreachable!(),
        }
    }

    #[inline]
    pub(super) fn u_bool(env: &mut super::env::UtilsEnv<'_>, op: UtilsOp) -> bool {
        match env.exec(op) {
            UtilsOut::Bool(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline]
    pub(super) fn u_int(env: &mut super::env::UtilsEnv<'_>, op: UtilsOp) -> i32 {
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

    pub(super) fn configure_static_seg_features(env: &mut super::env::UtilsEnv<'_>) {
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

    /// Whether a ROI map of `map` cells can be used for a frame of `frame` cells, both as rows and
    /// columns. libaom copies as many cells as the frame has, in order, whatever the shape of the
    /// map. It stays inside the map as long as the map has that many cells.
    pub(super) fn roi_map_fits(map: (u32, u32), frame: (i32, i32)) -> bool {
        u64::from(map.0) * u64::from(map.1) >= super::env::eu_mul(frame.0, frame.1) as u64
    }

    /// Whether the encoder has to refuse a frame because its ROI map is too small. Maps that the
    /// original ignores in this configuration don't count.
    pub(super) fn roi_map_refused(cpi: &AV1_COMP) -> bool {
        let mp = &cpi.common.mi_params;
        !should_skip_roi_map(
            cpi.roi.enabled,
            cpi.active_map.enabled,
            cpi.oxcf.speed,
            cpi.oxcf.mode,
        ) && !roi_map_fits((cpi.roi.rows, cpi.roi.cols), (mp.mi_rows, mp.mi_cols))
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
            // Most maps that are too small were refused before the frame was queued. One that was set
            // while the encoder had scaled the frame down is seen here.
            if roi_map_refused(cpi) {
                env.exec(UtilsOp::RefuseRoiMapSize);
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

    /// Updates the GF boost from the TPL statistics of this frame. Returns the arguments of the
    /// bit allocation that has to be repeated with the new boost.
    pub(super) fn process_tpl_stats_frame(
        env: &mut super::env::UtilsEnv<'_>,
    ) -> Option<(i32, i32, i64)> {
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
            UtilsOut::OptF64(None) => return None,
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
            gop_alloc
        } else {
            None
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

    #[inline]
    pub(super) fn seq_fg_present_from(o: &AV1EncoderConfig) -> u8 {
        seq_film_grain_present(
            o.tune_cfg.film_grain_test_vector,
            !o.tune_cfg.film_grain_table_filename.is_null(),
            o.tune_cfg.content,
            o.noise_level,
        )
    }

    pub(super) fn set_mb_ssim_rdmult_scaling(env: &mut super::env::UtilsEnv<'_>) {
        let (mi_rows, mi_cols) = env.ssim_meta();
        let n = ssim_grid_len(mi_rows, mi_cols);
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
                        var += env.perpixel_var(mi_row, mi_col);
                        num_of_var += 1.0_f64;
                        mi_col += 2;
                    }
                    mi_row += 2;
                }
                let scale = ssim_var_to_rdmult_scale(var / num_of_var);
                env.set_ssim_factor(n, index, scale);
                log_sum += scale.ln();
            }
        }
        if n > 0 {
            env.normalize_ssim(n, log_sum);
        }
    }
}

mod env {
    use super::*;

    #[derive(Copy, Clone)]
    pub(super) struct EuPtrs {
        cpi: *mut AV1_COMP,
        fg_table_filename: *const c_char,
        y0: *const YV12_BUFFER_CONFIG,
        y1: *const YV12_BUFFER_CONFIG,
    }

    struct EuScratch {
        ref_yv12: *const YV12_BUFFER_CONFIG,
        ref_fb: *mut RefCntBuffer,
        new_fb: *mut RefCntBuffer,
        prim_ref: *mut RefCntBuffer,
        rasr_out: *mut YV12_BUFFER_CONFIG,
    }

    impl EuScratch {
        #[inline(always)]
        fn zero() -> Self {
            Self {
                ref_yv12: ptr::null(),
                ref_fb: ptr::null_mut(),
                new_fb: ptr::null_mut(),
                prim_ref: ptr::null_mut(),
                rasr_out: ptr::null_mut(),
            }
        }
    }

    #[inline(always)]
    pub(super) fn p_cpi(cpi: *mut AV1_COMP) -> EuPtrs {
        EuPtrs {
            cpi,
            fg_table_filename: ptr::null(),
            y0: ptr::null(),
            y1: ptr::null(),
        }
    }

    #[inline(always)]
    pub(super) fn p_fg(cpi: *mut AV1_COMP, fg_table_filename: *const c_char) -> EuPtrs {
        EuPtrs {
            fg_table_filename,
            ..p_cpi(cpi)
        }
    }

    #[inline(always)]
    pub(super) fn p_y(y0: *const YV12_BUFFER_CONFIG, y1: *const YV12_BUFFER_CONFIG) -> EuPtrs {
        EuPtrs {
            y0,
            y1,
            ..p_cpi(ptr::null_mut())
        }
    }

    pub(super) enum EuB<'b> {
        Cpi,
        PpiA,
        PpiA2,
        R0Adj,
        SetRf,
        PpiB1,
        PpiRc,
        GfA0(usize),
        GfA1(usize),
        MaxLd,
        TplL2,
        HasTf,
        Seg(u8, usize),
        TplF(usize),
        TplS(usize, usize),
        Fb(u8, usize),
        BindFb(isize),
        Seq,
        PrimFc,
        Setjmp,
        TilesFc(usize),
        SwCounts,
        Ssim(usize),
        ZeroSeg,
        Yv(u8, usize),
        YWh(&'b YV12_BUFFER_CONFIG),
        YCw(&'b YV12_BUFFER_CONFIG),
        YCh(&'b YV12_BUFFER_CONFIG),
        YSt(&'b YV12_BUFFER_CONFIG),
        U80(usize),
        U81(usize),
        U160(usize),
        U161(usize),
        Pred(u8),
        Err(aom_codec_err_t, &'static ::core::ffi::CStr),
        RefFb(MV_REFERENCE_FRAME),
        RefYv12(MV_REFERENCE_FRAME),
        PrimRef,
        QDelta(f64, f64, aom_bit_depth_t),
        RdMult(
            i32,
            aom_bit_depth_t,
            FRAME_UPDATE_TYPE,
            i32,
            i32,
            aom_tune_metric,
            MODE,
        ),
        TplElig(u8),
        TplReady(i32),
        QFromRatio(i32, f64, aom_bit_depth_t),
        FgFree,
        FgLoad,
        GetFreeFb,
        FreeTokens,
        AssignShow(usize),
        Ppv(i32, i32),
        HashPerf(i32, i32),
    }

    pub(super) type YvTup = ([i32; 2], [i32; 2], [i32; 2], [i32; 2], [i32; 2], i32, bool);

    pub(super) enum EuBO<'a> {
        S(()),
        Cpi(&'a mut AV1_COMP),
        PpiA(Option<(&'a SequenceHeader, &'a PRIMARY_RATE_CONTROL)>),
        I(i32),
        I2(i32, i32),
        F64(f64),
        U8V(u8),
        I32U(i32, u32),
        PpiRc(&'a mut PRIMARY_RATE_CONTROL, &'a mut MV_STATS),
        GfA0(i32, u8),
        Seg(&'a mut [u8], &'a [u8]),
        TplF(&'a mut TplDepFrame),
        TplS(&'a [TplDepStats]),
        Fb(Option<&'a mut RefCntBuffer>),
        Seq(&'a mut SequenceHeader),
        PrimFc(Option<&'a FRAME_CONTEXT>, &'a mut FRAME_CONTEXT),
        Bool(bool),
        TilesFc(&'a FRAME_CONTEXT, &'a mut [TileDataEnc]),
        SwCounts([[u32; 3]; 16]),
        Ssim(&'a mut [f64]),
        Yv(Option<&'a YV12_BUFFER_CONFIG>),
        Pair2([i32; 2], [i32; 2]),
        Arr2([i32; 2]),
        U8(&'a [u8]),
        U16(&'a [u16]),
    }

    /// Requests whose callee relies on encoder state that an interpreter can't check cheaply
    /// and completely. They are only reachable through the `unsafe` [`eu_ffi`].
    enum EuF {
        GopAlloc(i32, i32, i64),
        TargetRate,
        SfFramesize(i32),
        TplRdSetup,
        PickQ(i32, i32, i32),
        TplGetQ(i32, i32, aom_bit_depth_t),
        Reb(MV_REFERENCE_FRAME, i32, i32, bool),
        Rnfb((i32, i32, i32, i32, i32, i32)),
        Rsc(InterpFilter, i32, i32),
        Rsnn(i32, i32),
        AllocMvs,
        PastIndep,
        Rasr(bool, InterpFilter, i32, bool),
        SetQ(i32, i32, i32, i32, i32, bool, aom_tune_metric),
        Sfqd(i32),
        InitQ(aom_bit_depth_t, i32),
        Svpt(i32),
        EncFrm,
        Psnr(u32),
    }

    enum EuFO {
        U,
        B(bool),
        I(i32),
        F64(f64),
        Q3(i32, i32, i32),
    }

    #[inline(always)]
    pub(super) fn eu_chk(ok: bool, msg: &str) {
        if !ok {
            fail_eu(msg);
        }
    }

    #[inline(always)]
    pub(super) fn eu_mul(a: i32, b: i32) -> usize {
        usize::try_from(a)
            .ok()
            .and_then(|x| usize::try_from(b).ok().and_then(|y| x.checked_mul(y)))
            .unwrap_or(0)
    }

    #[inline(always)]
    pub(super) fn eu_yv_len(w: i32, h: i32, st: i32) -> usize {
        if w <= 0 || h <= 0 || st < w {
            return 0;
        }
        usize::try_from(h - 1)
            .ok()
            .and_then(|r| usize::try_from(st).ok().and_then(|s| r.checked_mul(s)))
            .and_then(|v| v.checked_add(w as usize))
            .unwrap_or(0)
    }

    #[inline(always)]
    pub(super) fn eu_nn<T>(p: *mut T) -> *mut T {
        if p.is_null() {
            fail_eu("null");
        }
        p
    }

    #[inline(always)]
    pub(super) fn eu_nnc<T>(p: *const T) -> *const T {
        if p.is_null() {
            fail_eu("null");
        }
        p
    }

    #[inline(always)]
    pub(super) fn eu_len(n: usize, cap: usize) -> usize {
        if n > cap {
            fail_eu("len");
        }
        n
    }

    #[inline(always)]
    pub(super) fn eu_idx(i: isize, cap: isize) -> isize {
        if i < 0 || i >= cap {
            fail_eu("idx");
        }
        i
    }

    /// Sample position of the block of `bs` luma samples at `(x, y)` when it lies
    /// inside a plane of `(width, height, stride)`, extended by `border` samples to the right and bottom.
    #[inline(always)]
    pub(super) fn eu_block_off(
        (w, h, st): (i32, i32, i32),
        (px, py): (i32, i32),
        bs: i32,
        border: i32,
    ) -> isize {
        let fits = |p: i32, n: i32| {
            p >= 0 && i64::from(p) + i64::from(bs) <= i64::from(n) + i64::from(border)
        };
        eu_chk(st >= w && fits(px, w) && fits(py, h), "block OOB");
        py as isize * st as isize + px as isize
    }

    #[inline(always)]
    pub(super) fn eu_is_hbd(y: &YV12_BUFFER_CONFIG) -> bool {
        (y.flags & YV12_FLAG_HIGHBITDEPTH) != 0
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn eu_brw<'a, 'b>(e: &'a mut UtilsEnv<'_>, req: EuB<'b>) -> EuBO<'a> {
        use ::core::ptr::null_mut as nm;
        use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
        use EuB as B;
        use EuBO as O;
        use CONVERT_TO_SHORTPTR as c2s;
        let (c, y0, y1, fb, rf, pr) = (
            e.p.cpi,
            e.p.y0,
            e.p.y1,
            e.s.new_fb,
            e.s.ref_fb,
            e.s.prim_ref,
        );
        let zc = c.is_null();
        match &req {
            B::YWh(_) | B::YCw(_) | B::YCh(_) | B::YSt(_) => {}
            B::Yv(0 | 1 | 3 | 5 | 6.., _) | B::Fb(1..=3, _) => {}
            B::U80(_) | B::U160(_) => eu_chk(!y0.is_null(), "eu_brw null y0"),
            B::HashPerf(..) => eu_chk(!y0.is_null(), "HashPerf null y0"),
            B::AssignShow(i) => eu_chk(!zc && *i < REF_FRAMES as usize, "AssignShow OOB"),
            B::TplElig(gi) => eu_chk(
                !zc && usize::from(*gi) < MAX_STATIC_GF_GROUP_LENGTH as usize,
                "TplElig OOB",
            ),
            B::TplReady(gi) => eu_chk(!zc && (0..MAX_TPL_FRAME_IDX).contains(gi), "TplIdx OOB"),
            B::U81(_) | B::U161(_) => eu_chk(!y1.is_null(), "eu_brw null y1"),
            B::GfA0(i) | B::GfA1(i) => {
                eu_chk(!zc && *i < MAX_STATIC_GF_GROUP_LENGTH as usize, "gf OOB")
            }
            B::TplF(i) | B::TplS(i, _) => eu_chk(!zc && *i < MAX_TPL_FRAME_IDX as usize, "tpl OOB"),
            B::Fb(4 | 5, i) | B::Yv(4, i) => eu_chk(!zc && *i < REF_FRAMES as usize, "ref OOB"),
            B::BindFb(i) => eu_chk(!zc && *i >= 0, "fb OOB"),
            _ => eu_chk(!zc, "eu_brw null cpi"),
        }
        // SAFETY: `UtilsEnv::new` guarantees exclusive valid `cpi` (or valid `y0`/`y1`) for `'a`;
        // `ppi`, `gf_group`, and `p_rc` are accessed strictly via disjoint leaf raw pointers;
        // every index, slice length, and nullable sub-pointer is validated via `eu_nn`/`eu_len`/`eu_idx`.
        unsafe {
            let p = if zc { nm() } else { (*c).ppi };
            let m = if zc { nm() } else { &raw mut (*c).common };
            let mp = if zc { nm() } else { &raw const (*m).mi_params };
            let yv_cap = |y: *const YV12_BUFFER_CONFIG, hbd: bool| {
                eu_chk(eu_is_hbd(&*y) == hbd, "sample size");
                eu_yv_len(
                    (*y).c2rust_unnamed.widths[0],
                    (*y).c2rust_unnamed_0.heights[0],
                    (*y).c2rust_unnamed_3.strides[0],
                )
            };
            // Bytes from the luma origin to the end of the allocation. The previous picture is
            // compared over the size of the current one: after the frame has grown, the rows
            // continue in the chroma planes, as they do in C. Zero for an external buffer,
            // whose size is not recorded.
            let yv_rest = |y: *const YV12_BUFFER_CONFIG| {
                let b = (*y).c2rust_unnamed_4.buffers[0];
                let b = if eu_is_hbd(&*y) { c2s(b).cast() } else { b };
                let start = (*y).buffer_alloc.addr();
                if b.addr() < start {
                    return 0;
                }
                (start + (*y).buffer_alloc_sz).saturating_sub(b.addr())
            };
            // Every entry of the reference map that a lookup can reach must lie inside the map.
            let map_ok = || {
                let idx = &(*m).remapped_ref_idx;
                eu_chk(
                    idx.iter().all(|i| (-1..REF_FRAMES).contains(i)),
                    "ref map OOB",
                );
            };
            // Aligned luma width, height, and stride.
            let luma = |y: *const YV12_BUFFER_CONFIG| {
                (
                    (*y).c2rust_unnamed.widths[0],
                    (*y).c2rust_unnamed_0.heights[0],
                    (*y).c2rust_unnamed_3.strides[0],
                )
            };
            match req {
                B::Pred(0) => O::Bool((eu_nn(p), is_one_pass_rt_params(c) != 0).1),
                B::Pred(1) => O::Bool((eu_nn(p), has_no_stats_stage(c) != 0).1),
                B::Pred(2) => O::I((eu_nn(p), is_stat_consumption_stage(c)).1),
                B::Pred(3) => O::Bool(is_stat_consumption_stage_twopass(c) != 0),
                B::Pred(_) => O::Bool(encode_show_existing_frame(m) != 0),
                B::Err(k, msg) => O::S(aom_internal_error(
                    eu_nn((*m).error),
                    k,
                    c"%s".as_ptr(),
                    msg.as_ptr(),
                )),
                B::RefFb(r) => {
                    map_ok();
                    e.s.ref_fb = get_ref_frame_buf(m, r);
                    O::Bool(!e.s.ref_fb.is_null())
                }
                B::RefYv12(r) => {
                    map_ok();
                    e.s.ref_yv12 = get_ref_frame_yv12_buf(m, r);
                    O::Bool(!e.s.ref_yv12.is_null())
                }
                B::PrimRef => {
                    map_ok();
                    e.s.prim_ref = get_primary_ref_frame_buf(m);
                    O::Bool(!e.s.prim_ref.is_null())
                }
                B::QDelta(q1, q2, bd) => O::I(av1_compute_qdelta(&raw const (*c).rc, q1, q2, bd)),
                B::RdMult(q, bd, ut, fq, sc, tn, md) => O::I(av1_compute_rd_mult(
                    q,
                    bd,
                    ut,
                    0,
                    15,
                    INTER_FRAME as FRAME_TYPE,
                    fq,
                    sc,
                    tn,
                    md,
                )),
                B::TplElig(gi) => {
                    O::Bool(is_frame_tpl_eligible(&raw const (*eu_nn(p)).gf_group, gi) != 0)
                }
                B::TplReady(gi) => {
                    let td = &raw mut (*eu_nn(p)).tpl_data;
                    eu_chk(
                        (*td).ready == 0 || !(*td).tpl_frame.is_null(),
                        "null tpl_frame",
                    );
                    O::Bool(av1_tpl_stats_ready(td, gi) != 0)
                }
                B::QFromRatio(awq, r, bd) => O::I(av1_get_q_index_from_qstep_ratio(awq, r, bd)),
                B::FgFree => {
                    let fg = eu_nn((*c).film_grain_table);
                    (*c).film_grain_table = nm();
                    aom_film_grain_table_free(fg);
                    O::S(aom_free(fg.cast()))
                }
                // The table that is read into is the one allocated right here.
                B::FgLoad => {
                    let (name, err) = (eu_nnc(e.p.fg_table_filename), eu_nn((*m).error));
                    let fg: *mut aom_film_grain_table_t =
                        aom_calloc(1, ::core::mem::size_of::<aom_film_grain_table_t>()).cast();
                    (*c).film_grain_table = fg;
                    if !fg.is_null() {
                        aom_film_grain_table_read(fg, name, err);
                    }
                    O::Bool(!fg.is_null())
                }
                B::GetFreeFb => {
                    let bp = eu_nn((*m).buffer_pool);
                    eu_chk(
                        (*bp).num_frame_bufs == 0 || !(*bp).frame_bufs.is_null(),
                        "null bufs",
                    );
                    O::I(get_free_fb(m))
                }
                B::FreeTokens => O::S(free_token_info(&raw mut (*c).token_info)),
                B::AssignShow(i) => O::S(assign_frame_buffer_p(
                    &raw mut (*m).cur_frame,
                    eu_nn((*m).ref_frame_map[i]),
                )),
                B::Ppv(r, col) => {
                    let (s, xd) = (&*eu_nnc((*c).source), &raw const (*c).td.mb.e_mbd);
                    let inside =
                        (0..(*mp).mi_rows).contains(&r) && (0..(*mp).mi_cols).contains(&col);
                    eu_chk(inside, "ppv");
                    eu_chk(
                        eu_is_hbd(&*eu_nnc((*xd).cur_buf)) == eu_is_hbd(s),
                        "sample size",
                    );
                    eu_nn(p);
                    let pos = (col.saturating_mul(4), r.saturating_mul(4));
                    let off = eu_block_off(luma(s), pos, 8, s.border);
                    let bf = buf_2d {
                        buf: eu_nn(s.c2rust_unnamed_4.buffers[0]).offset(off),
                        buf0: nm(),
                        width: 0,
                        height: 0,
                        stride: s.c2rust_unnamed_3.strides[0],
                    };
                    let v = av1_get_perpixel_variance_facade(c, xd, &raw const bf, BLOCK_8X8, 0);
                    O::F64(v as f64)
                }
                B::HashPerf(x, y) => {
                    const BS: i32 = FORCE_INT_MV_DECISION_BLOCK_SIZE;
                    eu_block_off(luma(y0), (x, y), BS, 0);
                    eu_nn((*y0).c2rust_unnamed_4.buffers[0]);
                    O::Bool(
                        av1_hash_is_horizontal_perfect(y0, BS, x, y) != 0
                            || av1_hash_is_vertical_perfect(y0, BS, x, y) != 0,
                    )
                }
                B::Cpi => O::Cpi(&mut *c),
                B::PpiA => O::PpiA((!p.is_null()).then(|| (&(*p).seq_params, &(*p).p_rc))),
                B::PpiA2 => O::I2((*eu_nn(p)).use_svc, (*p).lap_enabled),
                B::R0Adj => O::F64((*eu_nn(p)).tpl_data.r0_adjust_factor),
                B::SetRf => O::I((*eu_nn(p)).rtc_ref.set_ref_frame_config),
                B::PpiB1 => O::I32U((*eu_nn(p)).seq_params_locked, (*p).number_spatial_layers),
                B::PpiRc => O::PpiRc(&mut (*eu_nn(p)).p_rc, &mut (*p).mv_stats),
                B::GfA0(i) => O::GfA0((*eu_nn(p)).gf_group.size, (*p).gf_group.update_type[i]),
                B::GfA1(i) => O::I2((*eu_nn(p)).gf_group.arf_index, (*p).gf_group.layer_depth[i]),
                B::MaxLd => O::I((*eu_nn(p)).gf_group.max_layer_depth),
                B::TplL2 => O::U8V((*eu_nn(p)).tpl_data.tpl_stats_block_mis_log2),
                B::HasTf => O::Bool(!(*eu_nn(p)).tpl_data.tpl_frame.is_null()),
                B::Seg(0, n) => O::Seg(
                    slm(
                        eu_nn((*c).enc_seg.map),
                        eu_len(n, eu_mul((*mp).mi_rows, (*mp).mi_cols)),
                    ),
                    &[],
                ),
                B::Seg(1, n) => {
                    // The ROI map keeps the size of the frame that it was set for.
                    let roi = ((*c).roi.rows as usize).saturating_mul((*c).roi.cols as usize);
                    let k = eu_len(n, roi.min(eu_mul((*mp).mi_rows, (*mp).mi_cols)));
                    O::Seg(
                        slm(eu_nn((*c).enc_seg.map), k),
                        sl(eu_nnc((*c).roi.roi_map), k),
                    )
                }
                B::Seg(_, n) => {
                    let k = eu_len(n, eu_mul((*mp).mi_rows, (*mp).mi_cols));
                    O::Seg(
                        slm(eu_nn((*c).enc_seg.map), k),
                        sl(eu_nnc((*c).active_map.map), k),
                    )
                }
                B::TplF(i) => O::TplF(&mut *eu_nn((*eu_nn(p)).tpl_data.tpl_frame).add(i)),
                B::TplS(i, n) => {
                    let tf = &*eu_nn((*eu_nn(p)).tpl_data.tpl_frame).add(i);
                    O::TplS(sl(
                        eu_nnc(tf.tpl_stats_ptr),
                        eu_len(n, eu_mul(tf.width, tf.height)),
                    ))
                }
                B::Fb(0, _) => O::Fb((*m).cur_frame.as_mut()),
                B::Fb(1, _) => O::Fb(fb.as_mut()),
                B::Fb(2, _) => O::Fb(rf.as_mut()),
                B::Fb(3, _) => O::Fb(e.s.prim_ref.as_mut()),
                B::Fb(4, i) => O::Fb((*c).scaled_ref_buf[i].as_mut()),
                B::Fb(5, i) => O::Fb((*m).ref_frame_map[i].as_mut()),
                B::Fb(_, _) => O::Fb((*m).prev_frame.as_mut()),
                B::BindFb(i) => {
                    let bp = eu_nn((*m).buffer_pool);
                    O::S(
                        e.s.new_fb = eu_nn((*bp).frame_bufs)
                            .offset(eu_idx(i, (*bp).num_frame_bufs as isize)),
                    )
                }
                B::Seq => O::Seq(&mut *eu_nn((*m).seq_params)),
                B::PrimFc => O::PrimFc(pr.as_ref().map(|r| &r.frame_context), &mut *eu_nn((*m).fc)),
                B::Setjmp => O::Bool((*eu_nn((*m).error)).setjmp != 0),
                B::ZeroSeg => O::S(ptr::write_bytes(&raw mut (*m).seg, 0, 1)),
                B::TilesFc(n) => O::TilesFc(
                    &*eu_nnc((*m).fc),
                    slm(
                        eu_nn((*c).tile_data),
                        eu_len(n, usize::try_from((*c).allocated_tiles).unwrap_or(0)),
                    ),
                ),
                B::SwCounts => O::SwCounts((*eu_nn((*c).td.counts)).switchable_interp),
                B::Ssim(n) => O::Ssim(slm(
                    eu_nn((*c).ssim_rdmult_scaling_factors),
                    eu_len(n, (*c).ssim_rdmult_alloc_len),
                )),
                B::Yv(0, _) => O::Yv(y0.as_ref()),
                B::Yv(1, _) => O::Yv(y1.as_ref()),
                B::Yv(2, _) => O::Yv((*c).source.as_ref()),
                B::Yv(3, _) => O::Yv(fb.as_ref().map(|b| &b.buf)),
                B::Yv(4, i) => O::Yv((*c).scaled_ref_buf[i].as_ref().map(|b| &b.buf)),
                B::Yv(5, _) => O::Yv(e.s.ref_yv12.as_ref()),
                B::Yv(_, _) => O::Yv(rf.as_ref().map(|b| &b.buf)),
                B::YWh(y) => O::Pair2(y.c2rust_unnamed.widths, y.c2rust_unnamed_0.heights),
                B::YCw(y) => O::Arr2(y.c2rust_unnamed_1.crop_widths),
                B::YCh(y) => O::Arr2(y.c2rust_unnamed_2.crop_heights),
                B::YSt(y) => O::Arr2(y.c2rust_unnamed_3.strides),
                B::U80(n) => O::U8(sl(
                    eu_nnc((*y0).c2rust_unnamed_4.buffers[0]),
                    eu_len(n, yv_cap(y0, false)),
                )),
                B::U81(n) => {
                    let n = n.min(yv_cap(y1, false).max(yv_rest(y1)));
                    O::U8(sl(eu_nnc((*y1).c2rust_unnamed_4.buffers[0]), n))
                }
                B::U160(n) => {
                    let n = eu_len(n, yv_cap(y0, true));
                    O::U16(sl(c2s(eu_nn((*y0).c2rust_unnamed_4.buffers[0])), n))
                }
                B::U161(n) => {
                    let n = n.min(yv_cap(y1, true).max(yv_rest(y1) / 2));
                    O::U16(sl(c2s(eu_nn((*y1).c2rust_unnamed_4.buffers[0])), n))
                }
            }
        }
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    /// Calls that depend on encoder state set up by earlier calls.
    ///
    /// # Safety
    ///
    /// `e` must belong to an opened compressor, and the state named here must hold:
    /// - `SfFramesize`, `Sfqd`: `ppi` and `common.seq_params` are set and `oxcf` is applied.
    /// - `GopAlloc`, `TargetRate`, `PickQ`: the rate control state, the GF group and, in the second
    ///   pass or with look-ahead statistics, `ppi.twopass` were set up for the current frame;
    ///   `gf_frame_index` lies inside the GF group.
    /// - `TplRdSetup`, `TplGetQ`: the TPL statistics of frame `gf_frame_index` are complete for the
    ///   current frame size. `tpl_rdmult_scaling_factors` keeps the size from the creation of the
    ///   compressor, so the frame must not have grown since then.
    /// - `Reb`: the reference is present and the plane count is that of the sequence.
    /// - `Rnfb`: `new_fb` is bound to a slot that nobody else reads, and the size, subsampling and
    ///   bit depth are those of the sequence.
    /// - `Rsc`, `Rsnn`: `ref_yv12` and `new_fb` are bound to different live pictures with the planes,
    ///   subsampling and bit depth of the sequence and borders that the scaler may read.
    /// - `AllocMvs`: `new_fb` is bound and `mi_params` describes the current frame.
    /// - `PastIndep`: `cur_frame`, `fc`, `seq_params` and the default contexts can be written.
    /// - `Rasr`: the unscaled source and the scaled buffer are valid pictures of the sequence format.
    /// - `SetQ`, `InitQ`: the quantizer tables are allocated, the arguments come from `oxcf`.
    /// - `Svpt`, `EncFrm`: the frame is set up completely (size, tiles, `source`, `cur_frame`,
    ///   references, segmentation, quantizer, speed features), as `av1_encode_frame` demands.
    /// - `Psnr`: `EncFrm` has finished, so `cur_frame` holds a picture of the size of `source`.
    unsafe fn eu_ffi(e: &mut UtilsEnv<'_>, call: EuF) -> EuFO {
        use EuF as F;
        use EuFO as O;
        const BDR: i32 = AOM_BORDER_IN_PIXELS;
        // SAFETY: the caller guarantees the state named above for this request; the pointers
        // come from the constructor contract.
        let (nm, c, ry) = (ptr::null_mut, eu_nn(e.p.cpi), e.s.ref_yv12);
        let (p, m) = (eu_nn((*c).ppi), &raw mut (*c).common);
        let new_buf = || &raw mut (*eu_nn(e.s.new_fb)).buf;
        match call {
            F::GopAlloc(k, a, bi) => {
                av1_gop_bit_allocation(c, &raw mut (*c).rc, &raw mut (*p).gf_group, k, a, bi);
            }
            F::TargetRate => av1_setup_target_rate(c),
            F::SfFramesize(s) => av1_set_speed_features_framesize_dependent(c, s),
            F::TplRdSetup => av1_tpl_rdmult_setup(c),
            F::PickQ(w, h, gi) => {
                let (mut b, mut t) = (0i32, 0i32);
                let q = av1_rc_pick_q_and_bounds(c, w, h, gi, &raw mut b, &raw mut t);
                return O::Q3(q, b, t);
            }
            F::TplGetQ(gi, awq, bd) => {
                return O::I(av1_tpl_get_q_index(&raw mut (*p).tpl_data, gi, awq, bd));
            }
            F::Reb(r, a, n, ap) => {
                let b = &raw mut (*eu_nn(get_ref_frame_buf(m, r))).buf;
                return O::B(aom_yv12_realloc_with_new_border_c(b, BDR, a, ap, n) == 0);
            }
            F::Rnfb((w, h, sx, sy, hb, ba)) => {
                let (d, z, zv) = (new_buf(), nm(), ptr::null_mut());
                let r =
                    aom_realloc_frame_buffer(d, w, h, sx, sy, hb, BDR, ba, z, None, zv, false, 0);
                return O::B(r == 0);
            }
            F::Rsc(flt, ph, np) => av1_resize_and_extend_frame_c(ry, new_buf(), flt, ph, np),
            F::Rsnn(bd, np) => {
                return O::B(av1_resize_and_extend_frame_nonnormative(
                    ry,
                    new_buf(),
                    bd,
                    np,
                ));
            }
            F::AllocMvs => alloc_frame_mvs(m, eu_nn(e.s.new_fb)),
            F::PastIndep => av1_setup_past_independence(m),
            F::Rasr(last, f, b, a) => {
                let (u, s) = if last {
                    ((*c).unscaled_last_source, &raw mut (*c).scaled_last_source)
                } else {
                    ((*c).unscaled_source, &raw mut (*c).scaled_source)
                };
                e.s.rasr_out =
                    av1_realloc_and_scale_if_required(m, eu_nn(u), s, f, 0, false, false, b, a);
            }
            F::SetQ(q, mn, mx, cd, hd, ai, tn) => av1_set_quantizer(m, mn, mx, q, cd, hd, ai, tn),
            F::Sfqd(sp) => av1_set_speed_features_qindex_dependent(c, sp),
            F::InitQ(bd, sh) => av1_init_quantizer(
                &raw mut (*c).enc_quant_dequant_params,
                &raw mut (*m).quant_params,
                bd,
                sh,
            ),
            F::Svpt(q) => av1_set_variance_partition_thresholds(c, q, 0),
            F::EncFrm => av1_encode_frame(c),
            F::Psnr(bd) => {
                let mut st = core::zero_psnr_stats();
                let rec = &raw const (*eu_nn((*m).cur_frame)).buf;
                aom_calc_highbd_psnr(eu_nn((*c).source), rec, &raw mut st, bd, bd);
                return O::F64(st.psnr[0]);
            }
        }
        O::U
    }

    /// Exclusive lifetime-bound boundary around `AV1_COMP` for `encoder_utils`
    /// orchestration. All fields are private and construction is `unsafe`;
    /// safe methods enforce non-aliasing via `&mut self` and compute buffer
    /// extents from `cpi` rather than trusting caller-supplied lengths.
    pub(super) struct UtilsEnv<'a> {
        p: EuPtrs,
        s: EuScratch,
        _marker: PhantomData<&'a mut AV1_COMP>,
    }

    #[cold]
    #[inline(never)]
    pub(super) fn fail_eu(msg: &str) -> ! {
        panic!("encoder_utils: {msg}")
    }

    #[inline(always)]
    fn yv_meta(e: &mut UtilsEnv<'_>, k: u8, i: usize) -> Option<YvTup> {
        let r = {
            let EuBO::Yv(opt) = eu_brw(e, EuB::Yv(k, i)) else {
                unreachable!()
            };
            let y = opt?;
            *y
        };
        let EuBO::Pair2(w, h) = eu_brw(e, EuB::YWh(&r)) else {
            unreachable!()
        };
        let EuBO::Arr2(cw) = eu_brw(e, EuB::YCw(&r)) else {
            unreachable!()
        };
        let EuBO::Arr2(ch) = eu_brw(e, EuB::YCh(&r)) else {
            unreachable!()
        };
        let EuBO::Arr2(st) = eu_brw(e, EuB::YSt(&r)) else {
            unreachable!()
        };
        Some((
            w,
            h,
            cw,
            ch,
            st,
            r.border,
            (r.flags & YV12_FLAG_HIGHBITDEPTH) != 0,
        ))
    }

    #[inline(always)]
    fn ref_info(t: YvTup) -> super::core::RefBufInfo {
        super::core::RefBufInfo {
            y_w: t.2[0],
            y_h: t.3[0],
            uv_w: t.2[1],
            uv_h: t.3[1],
            border: t.5,
        }
    }

    impl UtilsEnv<'_> {
        // SAFETY: Any non-null pointers in `p` must be valid, initialized, and
        // exclusively accessible (`cpi`) or readable (`fg_table_filename`, a C string; `y0`, `y1`)
        // for `'a`. Every non-null pointer inside `*cpi`, `*(*cpi).ppi` and the frame buffers must
        // point to live storage of the size that the encoder allocates for the current frame
        // dimensions; the compressor-wide requests (`EncFrm`, `GopAlloc`, `PickQ`, ...) also need
        // `ppi`, `common.seq_params`, `common.fc` and `common.error` to be set, with
        // `common.error.jmp` armed while `setjmp` is nonzero. `width`, `height` and `stride` of a
        // frame buffer must describe its allocation, and so must `buffer_alloc` and
        // `buffer_alloc_sz` unless the size is zero.
        #[inline(always)]
        pub(super) unsafe fn new(p: EuPtrs) -> Self {
            Self {
                p,
                s: EuScratch::zero(),
                _marker: PhantomData,
            }
        }

        pub(super) fn is_integer_mv(&mut self, info: &mut ForceIntegerMVInfo) -> i32 {
            let (Some(a), Some(b)) = (yv_meta(self, 0, 0), yv_meta(self, 1, 0)) else {
                fail_eu("is_integer_mv: null yv12");
            };
            let (w, h, sc, sr, hbd) = (a.0[0], a.1[0], a.4[0] as usize, b.4[0] as usize, a.6);
            let (cl, rl) = core::int_mv_plane_lens(w, h, sc, sr);
            let mut e2 = UtilsEnv {
                p: self.p,
                s: EuScratch::zero(),
                _marker: PhantomData,
            };
            let mut e3 = UtilsEnv {
                p: self.p,
                s: EuScratch::zero(),
                _marker: PhantomData,
            };
            let mut pf = |x, y| {
                let EuBO::Bool(v) = eu_brw(&mut e3, EuB::HashPerf(x, y)) else {
                    unreachable!()
                };
                v
            };
            if cl == 0 || rl == 0 {
                if hbd {
                    core::is_integer_mv_plane(&[] as &[u16], &[], w, h, sc, sr, info, &mut pf)
                } else {
                    core::is_integer_mv_plane(&[] as &[u8], &[], w, h, sc, sr, info, &mut pf)
                }
            } else if hbd {
                let EuBO::U16(c) = eu_brw(self, EuB::U160(cl)) else {
                    unreachable!()
                };
                let EuBO::U16(r) = eu_brw(&mut e2, EuB::U161(rl)) else {
                    unreachable!()
                };
                core::is_integer_mv_plane(c, r, w, h, sc, sr, info, &mut pf)
            } else {
                let EuBO::U8(c) = eu_brw(self, EuB::U80(cl)) else {
                    unreachable!()
                };
                let EuBO::U8(r) = eu_brw(&mut e2, EuB::U81(rl)) else {
                    unreachable!()
                };
                core::is_integer_mv_plane(c, r, w, h, sc, sr, info, &mut pf)
            }
        }

        #[inline(always)]
        pub(super) fn state_mut(&mut self) -> &mut AV1_COMP {
            if self.p.cpi.is_null() {
                fail_eu("null cpi");
            }
            let EuBO::Cpi(c) = eu_brw(self, EuB::Cpi) else {
                unreachable!()
            };
            c
        }

        fn seg_len(&mut self) -> usize {
            let mp = &self.state_mut().common.mi_params;
            if mp.mi_rows < 0 || mp.mi_cols < 0 {
                fail_eu("seg_len negative");
            }
            mp.mi_rows
                .checked_mul(mp.mi_cols)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or_else(|| fail_eu("seg_len overflow"))
        }

        fn checked_gi(&mut self) -> usize {
            let gi = self.state_mut().gf_frame_index as usize;
            if gi >= MAX_STATIC_GF_GROUP_LENGTH as usize {
                fail_eu("gf_frame_index OOB");
            }
            gi
        }

        pub(super) fn equal_dims(&mut self) -> i32 {
            let (Some(a), Some(b)) = (yv_meta(self, 0, 0), yv_meta(self, 1, 0)) else {
                fail_eu("equal_dims: null yv12");
            };
            let to_dim = |t: YvTup| core::FrameDimSummary {
                y_height: t.1[0],
                y_width: t.0[0],
                uv_height: t.1[1],
                uv_width: t.0[1],
                y_stride: t.4[0],
                uv_stride: t.4[1],
                border: t.5,
                highbitdepth: t.6,
            };
            core::equal_dimensions_and_border(to_dim(a), to_dim(b))
        }

        pub(super) fn save_coding_ctx(&mut self) {
            if self.state_mut().ppi.is_null() {
                fail_eu("save_coding_ctx: null ppi");
            }
            let ms = {
                let EuBO::PpiRc(_, m) = eu_brw(self, EuB::PpiRc) else {
                    unreachable!()
                };
                *m
            };
            if core::save_coding_context(self.state_mut(), ms) {
                core::release_scaled_references(self);
            }
        }

        pub(super) fn restore_coding_ctx(&mut self) {
            if self.state_mut().ppi.is_null() {
                fail_eu("restore_coding_ctx: null ppi");
            }
            let ms = core::restore_extra_coding_context(self.state_mut());
            let EuBO::PpiRc(_, m) = eu_brw(self, EuB::PpiRc) else {
                unreachable!()
            };
            *m = ms;
            let c = self.state_mut();
            let src = c.coding_context.cdef_info;
            core::restore_cdef_coding_context(&mut c.common.cdef_info, &src);
            if !is_intra_only_frame(&c.common) {
                core::release_scaled_references(self);
            }
        }

        pub(super) fn ssim_meta(&mut self) -> (i32, i32) {
            let mp = &self.state_mut().common.mi_params;
            (mp.mi_rows, mp.mi_cols)
        }

        #[inline]
        pub(super) fn perpixel_var(&mut self, r: i32, col: i32) -> f64 {
            let EuBO::F64(v) = eu_brw(self, EuB::Ppv(r, col)) else {
                unreachable!()
            };
            v
        }

        #[inline]
        pub(super) fn set_ssim_factor(&mut self, n: usize, idx: usize, val: f64) {
            if self.state_mut().ssim_rdmult_scaling_factors.is_null() {
                fail_eu("set_ssim_factor: null factors");
            }
            let EuBO::Ssim(f) = eu_brw(self, EuB::Ssim(n)) else {
                unreachable!()
            };
            f[idx] = val;
        }

        #[inline]
        pub(super) fn normalize_ssim(&mut self, n: usize, log_sum: f64) {
            if self.state_mut().ssim_rdmult_scaling_factors.is_null() {
                fail_eu("normalize_ssim: null factors");
            }
            let EuBO::Ssim(f) = eu_brw(self, EuB::Ssim(n)) else {
                unreachable!()
            };
            core::normalize_ssim_rdmult_scales(f, log_sum);
        }

        pub(super) fn set_mb_ssim_scaling(&mut self) {
            core::set_mb_ssim_rdmult_scaling(self);
        }

        pub(super) fn exec(&mut self, op: core::UtilsOp) -> core::UtilsOut {
            use super::core::{TplBlockSample, UtilsOp as Op, UtilsOut as Out};
            match op {
                Op::PpiSnap => {
                    let gi = self.checked_gi();
                    let EuBO::PpiA(opt) = eu_brw(self, EuB::PpiA) else {
                        unreachable!()
                    };
                    let Some((sq, pr)) = opt else {
                        return Out::PpiSnap(core::PpiSnap {
                            use_svc: 0,
                            avg_q: 0.0,
                            bit_depth: 0,
                            color_range: 0,
                            num_planes: 0,
                            gf_size: 0,
                            gf_update_type: 0,
                            gf_arf_index: 0,
                            gf_layer_depth: 0,
                            gf_max_layer_depth: 0,
                            lap_enabled: 0,
                            baseline_gf_interval: 0,
                            num_stats_req_gfu: 0,
                            num_stats_used_gfu: 0,
                            gfu_boost: 0,
                            gf_group_bits: 0,
                            arf_q: 0,
                            r0_adjust_factor: 0.0,
                            rtc_set_ref_cfg: 0,
                            seq_params_locked: 0,
                            number_spatial_layers: 0,
                            reduced_still_hdr: 0,
                            fg_params_present: 0,
                        });
                    };
                    let (sq_c, avg_q, bgi, nsr, nsu, gb, ggb, aq) = (
                        *sq,
                        pr.avg_q,
                        pr.baseline_gf_interval,
                        pr.num_stats_required_for_gfu_boost,
                        pr.num_stats_used_for_gfu_boost,
                        pr.gfu_boost,
                        pr.gf_group_bits,
                        pr.arf_q,
                    );
                    let EuBO::I2(usvc, lap) = eu_brw(self, EuB::PpiA2) else {
                        unreachable!()
                    };
                    let EuBO::F64(r0a) = eu_brw(self, EuB::R0Adj) else {
                        unreachable!()
                    };
                    let EuBO::I(rsc) = eu_brw(self, EuB::SetRf) else {
                        unreachable!()
                    };
                    let EuBO::I32U(spl, nsl) = eu_brw(self, EuB::PpiB1) else {
                        unreachable!()
                    };
                    let EuBO::GfA0(gs, ut) = eu_brw(self, EuB::GfA0(gi)) else {
                        unreachable!()
                    };
                    let EuBO::I2(ai, ld) = eu_brw(self, EuB::GfA1(gi)) else {
                        unreachable!()
                    };
                    let EuBO::I(mld) = eu_brw(self, EuB::MaxLd) else {
                        unreachable!()
                    };
                    Out::PpiSnap(core::build_ppi_snap(
                        gs, ut, ai, ld, mld, avg_q, bgi, nsr, nsu, gb, ggb, aq, &sq_c, usvc, lap,
                        r0a, rsc, spl, nsl,
                    ))
                }
                Op::SetPpiGfuBoost(v) => {
                    if self.state_mut().ppi.is_null() {
                        fail_eu("SetPpiGfuBoost: null ppi");
                    }
                    let EuBO::PpiRc(pr, _) = eu_brw(self, EuB::PpiRc) else {
                        unreachable!()
                    };
                    pr.gfu_boost = v;
                    Out::Unit
                }
                Op::SetPpiArfQ(v) => {
                    if self.state_mut().ppi.is_null() {
                        fail_eu("SetPpiArfQ: null ppi");
                    }
                    let EuBO::PpiRc(pr, _) = eu_brw(self, EuB::PpiRc) else {
                        unreachable!()
                    };
                    pr.arf_q = v;
                    Out::Unit
                }
                Op::IsOnePassRtParams => {
                    let EuBO::Bool(v) = eu_brw(self, EuB::Pred(0)) else {
                        unreachable!()
                    };
                    Out::Bool(v)
                }
                Op::HasNoStatsStage => {
                    let EuBO::Bool(v) = eu_brw(self, EuB::Pred(1)) else {
                        unreachable!()
                    };
                    Out::Bool(v)
                }
                Op::IsStatConsumptionStage => {
                    let EuBO::I(v) = eu_brw(self, EuB::Pred(2)) else {
                        unreachable!()
                    };
                    Out::Int(v)
                }
                Op::IsStatConsumptionStageTwopass => {
                    let EuBO::Bool(v) = eu_brw(self, EuB::Pred(3)) else {
                        unreachable!()
                    };
                    Out::Bool(v)
                }
                Op::ReleaseScaledRef(i, chk) => {
                    if i >= INTER_REFS_PER_FRAME as usize {
                        fail_eu("ReleaseScaledRef: slot OOB");
                    }
                    if let Some(t) = yv_meta(self, 4, i) {
                        let ok = !chk || {
                            let EuBO::Bool(has) =
                                eu_brw(self, EuB::RefFb(GOLDEN_FRAME as MV_REFERENCE_FRAME))
                            else {
                                unreachable!()
                            };
                            let Some(g) = has.then(|| yv_meta(self, 6, 0)).flatten() else {
                                fail_eu("ReleaseScaledRef: null golden")
                            };
                            t.2[0] == g.2[0] && t.3[0] == g.3[0]
                        };
                        if ok {
                            if let EuBO::Fb(Some(b)) = eu_brw(self, EuB::Fb(4, i)) {
                                b.ref_count -= 1;
                            }
                            self.state_mut().scaled_ref_buf[i] = ptr::null_mut();
                        }
                    }
                    Out::Unit
                }
                Op::ZeroSegMap => {
                    let n = self.seg_len();
                    if n > 0 {
                        if self.state_mut().enc_seg.map.is_null() {
                            fail_eu("ZeroSegMap: null map");
                        }
                        let EuBO::Seg(m, _) = eu_brw(self, EuB::Seg(0, n)) else {
                            unreachable!()
                        };
                        m.fill(0);
                    }
                    Out::Unit
                }
                Op::RefuseRoiMapSize => {
                    eu_brw(self, EuB::Err(AOM_CODEC_INVALID_PARAM, ROI_MAP_SIZE));
                    Out::Unit
                }
                Op::CopyRoiMapToSegMap => {
                    let n = self.seg_len();
                    if n > 0 {
                        let c = self.state_mut();
                        if c.enc_seg.map.is_null() || c.roi.roi_map.is_null() {
                            fail_eu("CopyRoiMap: null");
                        }
                        let EuBO::Seg(d, s) = eu_brw(self, EuB::Seg(1, n)) else {
                            unreachable!()
                        };
                        d.copy_from_slice(s);
                    }
                    Out::Unit
                }
                Op::CopyActiveMapToSegMap => {
                    let n = self.seg_len();
                    if n > 0 {
                        let c = self.state_mut();
                        if c.enc_seg.map.is_null() || c.active_map.map.is_null() {
                            fail_eu("CopyActiveMap: null");
                        }
                        let EuBO::Seg(d, s) = eu_brw(self, EuB::Seg(2, n)) else {
                            unreachable!()
                        };
                        d.copy_from_slice(s);
                    }
                    Out::Unit
                }
                Op::ComputeQDelta(q1, q2, bd) => {
                    let EuBO::I(v) = eu_brw(self, EuB::QDelta(q1, q2, bd)) else {
                        unreachable!()
                    };
                    Out::Int(v)
                }
                Op::ComputeRdMult(q, bd, ut, fq, sc, t, m) => {
                    let EuBO::I(v) = eu_brw(self, EuB::RdMult(q, bd, ut, fq, sc, t, m)) else {
                        unreachable!()
                    };
                    Out::Int(v)
                }
                Op::ComputeTplFrameR0 => {
                    let gi = self.checked_gi();
                    if gi >= MAX_TPL_FRAME_IDX as usize {
                        fail_eu("ComputeTplFrameR0: gi OOB");
                    }
                    let EuBO::U8V(log2) = eu_brw(self, EuB::TplL2) else {
                        unreachable!()
                    };
                    let EuBO::Bool(tf_ok) = eu_brw(self, EuB::HasTf) else {
                        unreachable!()
                    };
                    if !tf_ok {
                        return Out::OptF64(None);
                    }
                    let (valid, w, h, stride, base_rdmult, ptr_ok) = {
                        let EuBO::TplF(tf) = eu_brw(self, EuB::TplF(gi)) else {
                            unreachable!()
                        };
                        (
                            tf.is_valid != 0,
                            tf.width,
                            tf.height,
                            tf.stride,
                            tf.base_rdmult,
                            !tf.tpl_stats_ptr.is_null(),
                        )
                    };
                    if !valid {
                        return Out::OptF64(None);
                    }
                    let cap = usize::try_from(w)
                        .ok()
                        .and_then(|w| usize::try_from(h).ok().and_then(|h| w.checked_mul(h)))
                        .unwrap_or(0);
                    if !ptr_ok {
                        fail_eu("ComputeTplFrameR0: null tpl_stats_ptr");
                    }
                    let (mr, suw, ssd) = {
                        let cm = &self.state_mut().common;
                        (
                            cm.mi_params.mi_rows,
                            cm.superres_upscaled_width,
                            cm.superres_scale_denominator,
                        )
                    };
                    let EuBO::TplS(stats) = eu_brw(self, EuB::TplS(gi, cap)) else {
                        unreachable!()
                    };
                    let r0 = core::compute_tpl_frame_r0(
                        mr,
                        suw,
                        ssd,
                        stride,
                        log2,
                        base_rdmult,
                        |pos| {
                            let s = &stats
                                [usize::try_from(pos).unwrap_or_else(|_| fail_eu("tpl pos OOB"))];
                            TplBlockSample {
                                srcrf_dist: s.srcrf_dist,
                                recrf_dist: s.recrf_dist,
                                mc_dep_rate: s.mc_dep_rate,
                                mc_dep_dist: s.mc_dep_dist,
                            }
                        },
                    );
                    if r0.is_none() {
                        let EuBO::TplF(tf) = eu_brw(self, EuB::TplF(gi)) else {
                            unreachable!()
                        };
                        tf.is_valid = 0;
                    }
                    Out::OptF64(r0)
                }
                Op::IsFrameTplEligible => {
                    let gi = self.checked_gi() as u8;
                    let EuBO::Bool(v) = eu_brw(self, EuB::TplElig(gi)) else {
                        unreachable!()
                    };
                    Out::Bool(v)
                }
                Op::TplStatsReady => {
                    let gi = self.checked_gi() as i32;
                    let EuBO::Bool(v) = eu_brw(self, EuB::TplReady(gi)) else {
                        unreachable!()
                    };
                    Out::Bool(v)
                }
                Op::TplFrameIsValid => {
                    let gi = self.checked_gi();
                    let EuBO::TplF(tf) = eu_brw(self, EuB::TplF(gi)) else {
                        unreachable!()
                    };
                    Out::Bool(tf.is_valid != 0)
                }
                Op::GetQIndexFromQstepRatio(awq, r, bd) => {
                    let EuBO::I(v) = eu_brw(self, EuB::QFromRatio(awq, r, bd)) else {
                        unreachable!()
                    };
                    Out::Int(v)
                }
                Op::FreeFilmGrainTable => {
                    eu_brw(self, EuB::FgFree);
                    Out::Unit
                }
                Op::ErrorSetjmp => {
                    let EuBO::Bool(v) = eu_brw(self, EuB::Setjmp) else {
                        unreachable!()
                    };
                    Out::Bool(v)
                }
                Op::AllocAndReadFilmGrainTable => {
                    let EuBO::Bool(ok) = eu_brw(self, EuB::FgLoad) else {
                        unreachable!()
                    };
                    if !ok {
                        eu_brw(
                            self,
                            EuB::Err(
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate cpi->film_grain_table",
                            ),
                        );
                    }
                    Out::Unit
                }
                Op::InspectRefBuf(rf) => {
                    let EuBO::Bool(ok) = eu_brw(self, EuB::RefYv12(rf)) else {
                        unreachable!()
                    };
                    Out::OptRefInfo(ok.then(|| yv_meta(self, 5, 0)).flatten().map(ref_info))
                }
                Op::PrepareScaledFb(slot) => {
                    if slot >= INTER_REFS_PER_FRAME as usize {
                        fail_eu("PrepareScaledFb: slot OOB");
                    }
                    let existing = self.state_mut().scaled_ref_buf[slot];
                    let force = existing.is_null();
                    if force {
                        let EuBO::I(idx) = eu_brw(self, EuB::GetFreeFb) else {
                            unreachable!()
                        };
                        if idx == INVALID_IDX
                            || idx < 0
                            || self.state_mut().common.buffer_pool.is_null()
                        {
                            eu_brw(
                                self,
                                EuB::Err(AOM_CODEC_MEM_ERROR, c"Unable to find free frame buffer"),
                            );
                        } else {
                            eu_brw(self, EuB::BindFb(idx as isize));
                        }
                    } else {
                        self.s.new_fb = existing;
                    }
                    let Some(info) = yv_meta(self, 3, 0).map(ref_info) else {
                        fail_eu("PrepareScaledFb: null cur_new_fb");
                    };
                    Out::ScaledFbState(force, info.y_w, info.y_h)
                }
                Op::BindUnscaledRef(rf, slot) => {
                    if slot >= INTER_REFS_PER_FRAME as usize {
                        fail_eu("BindUnscaledRef: slot OOB");
                    }
                    let EuBO::Bool(ok) = eu_brw(self, EuB::RefFb(rf)) else {
                        unreachable!()
                    };
                    if !ok {
                        fail_eu("BindUnscaledRef: null ref_buf");
                    }
                    if let EuBO::Fb(Some(b)) = eu_brw(self, EuB::Fb(2, 0)) {
                        b.ref_count += 1;
                    }
                    let rfb = self.s.ref_fb;
                    self.state_mut().scaled_ref_buf[slot] = rfb;
                    Out::Unit
                }
                Op::SetSeqSbSize(sb) => {
                    let EuBO::Seq(sp) = eu_brw(self, EuB::Seq) else {
                        unreachable!()
                    };
                    set_sb_size_ref(sp, sb);
                    Out::Unit
                }
                Op::ResetCurFrameAndPrevRef => {
                    if let EuBO::Fb(Some(cf)) = eu_brw(self, EuB::Fb(0, 0)) {
                        cf.interp_filter_selected = [0; 4];
                    }
                    eu_brw(self, EuB::PrimRef);
                    let pr = self.s.prim_ref;
                    self.state_mut().common.prev_frame = pr;
                    Out::Unit
                }
                Op::CollectRefInterpSelected => {
                    let mut s_arr = [[0i32; 3]; 8];
                    for (r, d) in s_arr.iter_mut().enumerate().skip(LAST_FRAME as usize) {
                        let EuBO::Bool(ok) = eu_brw(self, EuB::RefFb(r as MV_REFERENCE_FRAME))
                        else {
                            unreachable!()
                        };
                        if ok {
                            if let EuBO::Fb(Some(rb)) = eu_brw(self, EuB::Fb(2, 0)) {
                                d.copy_from_slice(&rb.interp_filter_selected[..3]);
                            }
                        }
                    }
                    Out::InterpSelected(s_arr)
                }
                Op::PrepareSegForScTools => {
                    let prev = match eu_brw(self, EuB::Fb(6, 0)) {
                        EuBO::Fb(opt) => opt.map(|f| f.seg),
                        _ => unreachable!(),
                    };
                    let enabled = self.state_mut().common.seg.enabled != 0;
                    if !enabled {
                        eu_brw(self, EuB::ZeroSeg);
                    } else {
                        let s = &mut self.state_mut().common.seg;
                        if s.update_data == 0 {
                            if let Some(ps) = prev {
                                copy_segfeatures(s, &ps);
                                s.enabled = ps.enabled;
                            } else {
                                calculate_segdata(s);
                            }
                        } else {
                            calculate_segdata(s);
                        }
                    }
                    let s_copy = self.state_mut().common.seg;
                    if let EuBO::Fb(Some(cf)) = eu_brw(self, EuB::Fb(0, 0)) {
                        copy_segfeatures(&mut cf.seg, &s_copy);
                        cf.seg.enabled = s_copy.enabled;
                    }
                    Out::Unit
                }
                Op::FreeTokenInfo => {
                    eu_brw(self, EuB::FreeTokens);
                    Out::Unit
                }
                Op::EncodeShowExistingFrame => {
                    let EuBO::Bool(v) = eu_brw(self, EuB::Pred(4)) else {
                        unreachable!()
                    };
                    Out::Bool(v)
                }
                Op::ExistingFbRefCount => {
                    let idx = usize::try_from(self.state_mut().existing_fb_idx_to_show)
                        .unwrap_or(usize::MAX);
                    if idx >= REF_FRAMES as usize {
                        fail_eu("ExistingFbRefCount: idx OOB");
                    }
                    let rc = match eu_brw(self, EuB::Fb(5, idx)) {
                        EuBO::Fb(opt) => opt.map(|f| f.ref_count),
                        _ => unreachable!(),
                    };
                    let Some(rc) = rc else {
                        eu_brw(
                            self,
                            EuB::Err(
                                AOM_CODEC_UNSUP_BITSTREAM,
                                c"Buffer does not contain a reconstructed frame",
                            ),
                        );
                        unreachable!()
                    };
                    Out::Int(rc)
                }
                Op::AssignExistingFrameToShow => {
                    let idx = usize::try_from(self.state_mut().existing_fb_idx_to_show)
                        .unwrap_or(usize::MAX);
                    if idx >= REF_FRAMES as usize {
                        fail_eu("AssignExistingFrameToShow: idx OOB");
                    }
                    eu_brw(self, EuB::AssignShow(idx));
                    Out::Unit
                }
                Op::WriteCurFrameFgParams(u) => {
                    let src = self.state_mut().common.film_grain_params;
                    if let EuBO::Fb(Some(cf)) = eu_brw(self, EuB::Fb(0, 0)) {
                        cf.film_grain_params = src;
                        if u {
                            cf.film_grain_params.update_parameters = 1;
                        }
                    }
                    Out::Unit
                }
                Op::BroadcastFcToTiles => {
                    let (rows, cols, alloc, has_td) = {
                        let c = self.state_mut();
                        (
                            c.common.tiles.rows,
                            c.common.tiles.cols,
                            c.allocated_tiles,
                            !c.tile_data.is_null(),
                        )
                    };
                    let n = usize::try_from(rows)
                        .ok()
                        .and_then(|r| usize::try_from(cols).ok().and_then(|c| r.checked_mul(c)))
                        .unwrap_or_else(|| fail_eu("BroadcastFcToTiles: overflow"));
                    if n > 0 {
                        let cap = usize::try_from(alloc).unwrap_or(0);
                        if !has_td || n > cap {
                            fail_eu("BroadcastFcToTiles: invalid tile_data");
                        }
                        let EuBO::TilesFc(fc, tiles) = eu_brw(self, EuB::TilesFc(n)) else {
                            unreachable!()
                        };
                        let src = ::core::slice::from_ref(fc);
                        for t in tiles {
                            ::core::slice::from_mut(&mut t.tctx).copy_from_slice(src);
                        }
                    }
                    Out::Unit
                }
                Op::ReadSwitchableInterpCounts => {
                    let EuBO::SwCounts(c) = eu_brw(self, EuB::SwCounts) else {
                        unreachable!()
                    };
                    Out::SwitchableCounts(c)
                }
            }
        }

        /// Requests whose callee relies on encoder state that is not checked here.
        ///
        /// # Safety
        ///
        /// The state that [`eu_ffi`] names for the calls of a request must hold:
        /// - `GopBitAllocAndTargetRate`, `RcPickQAndBounds`: `GopAlloc`, `TargetRate`, `PickQ`.
        /// - `SetSpeedFeaturesFramesize`: `SfFramesize`.
        /// - `TplRdmultSetup`, `TplGetQIndex`: `TplRdSetup`, `TplGetQ`.
        /// - `ReallocRefBorder`: `Reb`. `ReallocNewFb`: `Rnfb`, after `PrepareScaledFb`.
        /// - `ResizeNewFb`: `Rsc`, `Rsnn`, after `InspectRefBuf` and `ReallocNewFb` succeeded.
        /// - `CommitScaledFb`: `AllocMvs`, after `ResizeNewFb` on the same slot.
        /// - `SetupPastIndependence`, `LoadPrimaryRefContext`: `PastIndep`.
        /// - `ScaleSourcesForScTools`: `Rasr` for both sources.
        /// - `RunScToolsPass`: `SetQ`, `Sfqd`, `InitQ`, `Svpt`, `EncFrm`, `Psnr` in this order.
        pub(super) unsafe fn exec_c(&mut self, op: core::UtilsOpC) -> core::UtilsOut {
            // SAFETY: each arm issues only the calls that the contract above maps it to.
            use super::core::{UtilsOpC as C, UtilsOut as Out};
            match op {
                C::GopBitAllocAndTargetRate(kf, arf, bits) => {
                    eu_ffi(self, EuF::GopAlloc(kf, arf, bits));
                    eu_ffi(self, EuF::TargetRate);
                    Out::Unit
                }
                C::SetSpeedFeaturesFramesize(s) => {
                    eu_ffi(self, EuF::SfFramesize(s));
                    Out::Unit
                }
                C::TplRdmultSetup => {
                    eu_ffi(self, EuF::TplRdSetup);
                    Out::Unit
                }
                C::RcPickQAndBounds(w, h) => {
                    let gi = self.checked_gi() as i32;
                    let EuFO::Q3(q, b, t) = eu_ffi(self, EuF::PickQ(w, h, gi)) else {
                        unreachable!()
                    };
                    Out::QAndBounds(q, b, t)
                }
                C::TplGetQIndex(awq, bd) => {
                    let gi = self.checked_gi() as i32;
                    let EuFO::I(v) = eu_ffi(self, EuF::TplGetQ(gi, awq, bd)) else {
                        unreachable!()
                    };
                    Out::Int(v)
                }
                C::ReallocRefBorder(rf, np) => {
                    let (ba, ap) = {
                        let c = self.state_mut();
                        (c.common.features.byte_alignment, c.alloc_pyramid)
                    };
                    let EuFO::B(ok) = eu_ffi(self, EuF::Reb(rf, ba, np, ap)) else {
                        unreachable!()
                    };
                    if !ok {
                        eu_brw(
                            self,
                            EuB::Err(AOM_CODEC_MEM_ERROR, c"Failed to allocate frame buffer"),
                        );
                    }
                    Out::Unit
                }
                C::ReallocNewFb(force) => {
                    if self.s.new_fb.is_null() {
                        fail_eu("ReallocNewFb: null cur_new_fb");
                    }
                    let (w, h, ba) = {
                        let cm = &self.state_mut().common;
                        (cm.width, cm.height, cm.features.byte_alignment)
                    };
                    let EuBO::PpiA(Some((sq, _))) = eu_brw(self, EuB::PpiA) else {
                        fail_eu("ReallocNewFb: null ppi")
                    };
                    let (sx, sy, hb) = (
                        sq.subsampling_x,
                        sq.subsampling_y,
                        sq.use_highbitdepth as i32,
                    );
                    let EuFO::B(ok) = eu_ffi(self, EuF::Rnfb((w, h, sx, sy, hb, ba))) else {
                        unreachable!()
                    };
                    if !ok {
                        if force {
                            if let EuBO::Fb(Some(fb)) = eu_brw(self, EuB::Fb(1, 0)) {
                                fb.ref_count -= 1;
                            }
                        }
                        eu_brw(
                            self,
                            EuB::Err(AOM_CODEC_MEM_ERROR, c"Failed to allocate frame buffer"),
                        );
                    }
                    let Some(i) = yv_meta(self, 3, 0).map(ref_info) else {
                        fail_eu("ReallocNewFb: null cur_new_fb");
                    };
                    Out::Dims4(i.y_w, i.y_h, i.uv_w, i.uv_h)
                }
                C::ResizeNewFb(opt, flt, ph, bd, np) => {
                    if self.s.new_fb.is_null() || self.s.ref_yv12.is_null() {
                        fail_eu("ResizeNewFb: null");
                    }
                    let ok = if opt {
                        eu_ffi(self, EuF::Rsc(flt, ph, np));
                        true
                    } else {
                        let EuFO::B(v) = eu_ffi(self, EuF::Rsnn(bd, np)) else {
                            unreachable!()
                        };
                        v
                    };
                    if !ok {
                        eu_brw(
                            self,
                            EuB::Err(
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate buffer during resize",
                            ),
                        );
                    }
                    Out::Unit
                }
                C::CommitScaledFb(slot) => {
                    if slot >= INTER_REFS_PER_FRAME as usize || self.s.new_fb.is_null() {
                        fail_eu("CommitScaledFb: invalid");
                    }
                    let nf = self.s.new_fb;
                    self.state_mut().scaled_ref_buf[slot] = nf;
                    eu_ffi(self, EuF::AllocMvs);
                    Out::Unit
                }
                C::SetupPastIndependence => {
                    eu_ffi(self, EuF::PastIndep);
                    Out::Unit
                }
                C::LoadPrimaryRefContext => {
                    let EuBO::Bool(has) = eu_brw(self, EuB::PrimRef) else {
                        unreachable!()
                    };
                    if !has {
                        eu_ffi(self, EuF::PastIndep);
                        let seg = &mut self.state_mut().common.seg;
                        (seg.update_map, seg.update_data) = (1, 1);
                    } else {
                        let EuBO::PrimFc(Some(src), dst) = eu_brw(self, EuB::PrimFc) else {
                            fail_eu("LoadPrimaryRefContext: null")
                        };
                        ::core::slice::from_mut(dst).copy_from_slice(::core::slice::from_ref(src));
                        // The segment map of a smaller reference can't be kept, so the frame sends its
                        // own map, as without a reference.
                        let EuBO::Fb(Some(pr)) = eu_brw(self, EuB::Fb(3, 0)) else {
                            unreachable!()
                        };
                        let cells = eu_mul(pr.mi_rows, pr.mi_cols);
                        // Without these two, libaom has no previous map and copies nothing.
                        let follows =
                            pr.seg.enabled != 0 && self.state_mut().svc.number_spatial_layers == 1;
                        let cm = &mut self.state_mut().common;
                        if follows
                            && cm.seg.enabled != 0
                            && cells < eu_mul(cm.mi_params.mi_rows, cm.mi_params.mi_cols)
                        {
                            cm.seg.update_map = 1;
                        }
                    }
                    Out::Unit
                }
                C::ScaleSourcesForScTools(flt, bp, ap) => {
                    let has_last = !self.state_mut().unscaled_last_source.is_null();
                    eu_ffi(self, EuF::Rasr(false, flt, bp, ap));
                    let out0 = self.s.rasr_out;
                    self.state_mut().source = out0;
                    if has_last {
                        eu_ffi(self, EuF::Rasr(true, flt, bp, ap));
                        let out1 = self.s.rasr_out;
                        self.state_mut().last_source = out1;
                    }
                    Out::Unit
                }
                C::RunScToolsPass(qq, bd) => {
                    let (qmn, qmx, cdq, hdq, ai, tn, sp, sh) = {
                        let ox = &self.state_mut().oxcf;
                        let qc = &ox.q_cfg;
                        (
                            qc.qm_minlevel,
                            qc.qm_maxlevel,
                            i32::from(qc.enable_chroma_deltaq),
                            i32::from(qc.enable_hdr_deltaq),
                            ox.mode as i32 == ALLINTRA as i32,
                            ox.tune_cfg.tuning,
                            ox.speed,
                            ox.algo_cfg.sharpness,
                        )
                    };
                    let seq_bd = {
                        let EuBO::Seq(sq) = eu_brw(self, EuB::Seq) else {
                            unreachable!()
                        };
                        sq.bit_depth
                    };
                    eu_ffi(self, EuF::SetQ(qq, qmn, qmx, cdq, hdq, ai, tn));
                    eu_ffi(self, EuF::Sfqd(sp));
                    eu_ffi(self, EuF::InitQ(seq_bd, sh));
                    eu_ffi(self, EuF::Svpt(qq));
                    eu_ffi(self, EuF::EncFrm);
                    let EuFO::F64(v) = eu_ffi(self, EuF::Psnr(bd)) else {
                        unreachable!()
                    };
                    Out::F64(v)
                }
            }
        }
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, and any non-null entry in `(*cpi).scaled_ref_buf`
// must point to valid frame buffers and encoder state.
#[inline]
pub(crate) unsafe extern "C-unwind" fn release_scaled_references(c: *mut AV1_COMP) {
    core::release_scaled_references(&mut env::UtilsEnv::new(env::p_cpi(c)));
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
pub(crate) const ROI_MAP_SIZE: &::core::ffi::CStr = c"ROI map must not be smaller than the frame";

/// See [`core::roi_map_refused`].
pub(crate) fn av1_roi_map_refused(cpi: &AV1_COMP) -> bool {
    core::roi_map_refused(cpi)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid; when ROI is enabled and active,
// `(*cpi).enc_seg.map` must be valid for `mi_rows * mi_cols` bytes and `(*cpi).roi.roi_map` for
// `roi.rows * roi.cols` bytes, and they must not overlap. A map with fewer cells than the frame
// raises `AOM_CODEC_INVALID_PARAM`.
pub unsafe extern "C-unwind" fn av1_apply_roi_map(c: *mut AV1_COMP) {
    core::apply_roi_map(&mut env::UtilsEnv::new(env::p_cpi(c)));
}

// SAFETY: `cpi` must be valid; when `active_map.update != 0 && active_map.enabled != 0`,
// `enc_seg.map` and `active_map.map` must be valid non-overlapping buffers of
// `mi_rows * mi_cols` bytes.
pub unsafe extern "C-unwind" fn av1_apply_active_map(c: *mut AV1_COMP) {
    core::apply_active_map(&mut env::UtilsEnv::new(env::p_cpi(c)));
}

// SAFETY: `cpi`, `(*cpi).ppi`, `q`, `bottom_index`, and `top_index` must be
// valid writable pointers.
pub unsafe extern "C-unwind" fn av1_set_size_dependent_vars(
    c: *mut AV1_COMP,
    q: *mut i32,
    b: *mut i32,
    t: *mut i32,
) {
    use core::{
        compute_fixed_qp_offset_qstep_ratio, compute_layer_arf_q, configure_static_seg_features,
        is_lossless_rc, process_tpl_stats_frame, u_bool, u_int, u_ppi, UtilsOp, UtilsOpC, UtilsOut,
    };
    let env = &mut env::UtilsEnv::new(env::p_cpi(c));
    let (q, bottom_index, top_index) = (&mut *q, &mut *b, &mut *t);
    let (speed, enable_tpl) = {
        let cpi = env.state_mut();
        (cpi.speed, cpi.oxcf.algo_cfg.enable_tpl_model)
    };
    // SAFETY: the caller hands over an opened compressor whose configuration is applied.
    unsafe {
        env.exec_c(UtilsOpC::SetSpeedFeaturesFramesize(speed));
    }
    if enable_tpl && u_bool(env, UtilsOp::TplStatsReady) {
        if let Some((is_kf, has_arf, gf_bits)) = process_tpl_stats_frame(env) {
            // SAFETY: the GF group is the one `gf_frame_index` points into, and rate control has
            // been set up for it by the caller.
            unsafe {
                env.exec_c(UtilsOpC::GopBitAllocAndTargetRate(is_kf, has_arf, gf_bits));
            }
        }
        // SAFETY: `TplStatsReady` holds for this frame, and its statistics are kept until the GF
        // group ends. TPL statistics exist only with a look-ahead of more than one frame or in two
        // passes, and then the settings refuse another frame size or a shorter look-ahead. So the
        // factors, which are allocated with the compressor, still fit the frame.
        unsafe {
            env.exec_c(UtilsOpC::TplRdmultSetup);
        }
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
        // SAFETY: the caller set up rate control, the GF group and the frame size for this frame.
        match unsafe { env.exec_c(UtilsOpC::RcPickQAndBounds(cm_w, cm_h)) } {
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
            // SAFETY: `TplFrameIsValid` holds, so the statistics of this frame are complete.
            let tpl_q =
                match unsafe { env.exec_c(UtilsOpC::TplGetQIndex(active_worst, p.bit_depth)) } {
                    UtilsOut::Int(v) => v,
                    _ => unreachable!(),
                };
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

// SAFETY: `ppi` and `oxcf` must point to valid, initialized structs.
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters_seq(
    p: *mut AV1_PRIMARY,
    o: *const AV1EncoderConfig,
) {
    *(&raw mut (*p).seq_params.film_grain_params_present) = core::seq_fg_present_from(&*o);
}

// SAFETY: `cpi`, `(*cpi).common.seq_params`, `(*cpi).common.error`, and `oxcf`
// must point to valid initialized structs.
pub unsafe extern "C-unwind" fn av1_update_film_grain_parameters(
    c: *mut AV1_COMP,
    o: *const AV1EncoderConfig,
) {
    let mut e = env::UtilsEnv::new(env::p_fg(c, (*o).tune_cfg.film_grain_table_filename));
    core::update_film_grain_parameters(&mut e, core::film_grain_cfg_from(&*o));
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.buffer_pool`, `seq_params`, and
// `error` must point to valid, initialized encoder state.
pub unsafe extern "C-unwind" fn av1_scale_references(
    c: *mut AV1_COMP,
    filter: InterpFilter,
    phase: i32,
    use_optimized_scaler: i32,
) {
    use core::{
        should_skip_rt_superres_gf, should_skip_svc_ref_scaling, u_bool, u_ppi, UtilsOp, UtilsOpC,
        UtilsOut,
    };
    let env = &mut env::UtilsEnv::new(env::p_cpi(c));
    let use_optimized_scaler = use_optimized_scaler != 0;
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
                // SAFETY: `InspectRefBuf` found the reference; the plane count is that of the sequence.
                unsafe {
                    env.exec_c(UtilsOpC::ReallocRefBorder(ref_frame, num_planes));
                }
            }
            let (force_scaling, new_w, new_h) = match env.exec(UtilsOp::PrepareScaledFb(slot)) {
                UtilsOut::ScaledFbState(f, w, h) => (f, w, h),
                _ => unreachable!(),
            };
            if force_scaling || new_w != cm_w || new_h != cm_h {
                let (ny_w, ny_h, nuv_w, nuv_h) =
                    // SAFETY: `PrepareScaledFb` bound a slot that holds only the scaled copy for this reference.
                    match unsafe { env.exec_c(UtilsOpC::ReallocNewFb(force_scaling)) } {
                        UtilsOut::Dims4(a, b, c, d) => (a, b, c, d),
                        _ => unreachable!(),
                    };
                let mut has_opt = av1_has_optimized_scaler(ref_info.y_w, ref_info.y_h, ny_w, ny_h);
                if num_planes > 1 {
                    has_opt = has_opt
                        && av1_has_optimized_scaler(ref_info.uv_w, ref_info.uv_h, nuv_w, nuv_h);
                }
                let opt =
                    use_optimized_scaler && has_opt && p.bit_depth as u32 == AOM_BITS_8 as u32;
                // SAFETY: `InspectRefBuf` and `ReallocNewFb` bound the two pictures, which have the format
                // of the sequence; scaled slots are released after a frame, so none still is the reference itself.
                unsafe {
                    env.exec_c(UtilsOpC::ResizeNewFb(
                        opt,
                        filter,
                        phase,
                        p.bit_depth as i32,
                        num_planes,
                    ));
                }
                // SAFETY: the slot was bound and resized just above, `mi_params` is set for this frame.
                unsafe {
                    env.exec_c(UtilsOpC::CommitScaledFb(slot));
                }
            }
        } else {
            env.exec(UtilsOp::BindUnscaledRef(ref_frame, slot));
        }
    }
}

// SAFETY: `oxcf` must point to a valid, initialized `AV1EncoderConfig`.
pub unsafe extern "C-unwind" fn av1_select_sb_size(
    o: *const AV1EncoderConfig,
    w: i32,
    h: i32,
    n: i32,
) -> BLOCK_SIZE {
    core::select_sb_size_from(&*o, w, h, n)
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).common.seq_params`, `(*cpi).common.cur_frame`,
// and `(*cpi).common.fc` must be valid initialized pointers.
pub unsafe extern "C-unwind" fn av1_setup_frame(c: *mut AV1_COMP) {
    use core::{select_sb_size_from, u_ppi, UtilsOp, UtilsOpC};
    let env = &mut env::UtilsEnv::new(env::p_cpi(c));
    let p = u_ppi(env);
    let (setup_indep, is_kf_or_sf, sb_choice) = {
        let cpi = env.state_mut();
        let cm = &cpi.common;
        let indep = is_intra_only_frame(cm)
            || cm.features.error_resilient_mode
            || cpi.ext_flags.use_primary_ref_none;
        let kf_sf = (cm.current_frame.frame_type as i32 == KEY_FRAME as i32 && cm.show_frame != 0)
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
        // SAFETY: the caller guarantees `cur_frame`, `fc` and `seq_params`.
        unsafe {
            env.exec_c(UtilsOpC::SetupPastIndependence);
        }
    }
    if is_kf_or_sf {
        if let Some(sb) = sb_choice {
            env.exec(UtilsOp::SetSeqSbSize(sb));
        }
    } else {
        // SAFETY: as above; without a primary reference the contexts are reset.
        unsafe {
            env.exec_c(UtilsOpC::LoadPrimaryRefContext);
        }
    }
    env.exec(UtilsOp::ResetCurFrameAndPrevRef);
    env.state_mut().vaq_refresh = 0;
}

// SAFETY: `cpi` and its active reference frame buffers must be valid.
pub unsafe extern "C-unwind" fn av1_setup_interp_filter_search_mask(c: *mut AV1_COMP) -> u16 {
    core::setup_interp_filter_search_mask(&mut env::UtilsEnv::new(env::p_cpi(c)))
}

// SAFETY: `cpi`, `(*cpi).common.cur_frame`, `(*cpi).common.seq_params`,
// `(*cpi).unscaled_source`, and encoder buffers must be valid for trial encodes.
pub unsafe extern "C-unwind" fn av1_determine_sc_tools_with_encoding(
    c: *mut AV1_COMP,
    q_orig: i32,
) {
    use core::{
        is_lossless_rc, quick_run_q_for_sc, resolve_sc_tools_decision,
        should_skip_sc_tools_encoding, ScToolsOrigDecision, UtilsOp, UtilsOpC, UtilsOut,
    };
    let env = &mut env::UtilsEnv::new(env::p_cpi(c));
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
    // SAFETY: the caller provides both unscaled sources and sets the frame size before.
    unsafe {
        env.exec_c(UtilsOpC::ScaleSourcesForScTools(
            interp_filter,
            border,
            alloc_pyr,
        ));
    }
    // SAFETY: forwarded from the caller, the frame size and the source are set.
    unsafe { av1_setup_frame(c) };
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
        // SAFETY: the sources are scaled, `av1_setup_frame` has run and the segmentation is
        // prepared, which completes the setup that `av1_encode_frame` needs.
        *slot = match unsafe { env.exec_c(UtilsOpC::RunScToolsPass(q_quick, bd)) } {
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

// SAFETY: `cpi`, `(*cpi).common.seq_params`, `(*cpi).common.fc`,
// `(*cpi).tile_data` (with `tiles.cols * tiles.rows` entries), and
// `(*cpi).td.counts` (when non-intra) must be valid.
pub unsafe extern "C-unwind" fn av1_finalize_encoded_frame(c: *mut AV1_COMP) {
    core::finalize_encoded_frame(&mut env::UtilsEnv::new(env::p_cpi(c)));
}

// SAFETY: `cur_picture` and `last_picture` must point to valid frame buffers
// with readable luma planes of at least `y_width` x `y_height` samples (8-bit
// or `CONVERT_TO_BYTEPTR`-encoded 16-bit when `YV12_FLAG_HIGHBITDEPTH` is set),
// and `force_intpel_info` must point to an initialized `ForceIntegerMVInfo`.
pub unsafe extern "C-unwind" fn av1_is_integer_mv(
    c: *const YV12_BUFFER_CONFIG,
    l: *const YV12_BUFFER_CONFIG,
    i: *mut ForceIntegerMVInfo,
) -> i32 {
    env::UtilsEnv::new(env::p_y(c, l)).is_integer_mv(&mut *i)
}

// SAFETY: `cpi`, `(*cpi).source`, and `(*cpi).ssim_rdmult_scaling_factors`
// (writable for `num_rows * num_cols` `f64` elements) must be valid.
pub unsafe extern "C-unwind" fn av1_set_mb_ssim_rdmult_scaling(c: *mut AV1_COMP) {
    env::UtilsEnv::new(env::p_cpi(c)).set_mb_ssim_scaling();
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized structs.
pub unsafe extern "C-unwind" fn av1_save_all_coding_context(c: *mut AV1_COMP) {
    env::UtilsEnv::new(env::p_cpi(c)).save_coding_ctx();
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
pub(crate) unsafe extern "C-unwind" fn av1_is_resize_needed(o: *const AV1EncoderConfig) -> bool {
    core::is_resize_needed((*o).resize_cfg.resize_mode, (*o).superres_cfg.superres_mode)
}

// SAFETY: `a` and `b` must point to valid, initialized `YV12_BUFFER_CONFIG` structs.
pub(crate) unsafe extern "C-unwind" fn equal_dimensions_and_border(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i32 {
    env::UtilsEnv::new(env::p_y(a, b)).equal_dims()
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid initialized structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn restore_all_coding_context(c: *mut AV1_COMP) {
    env::UtilsEnv::new(env::p_cpi(c)).restore_coding_ctx();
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
        super::core::restore_cdef_coding_context(&mut dst_cdef, &src_cdef);
        assert_eq!(dst_cdef.cdef_bits, 2);
        assert_eq!(dst_cdef.cdef_strengths[0], 17);
        assert_eq!(dst_cdef.nb_cdef_strengths, 4);
    }

    fn box_zeroed<T>() -> Box<T> {
        let layout = std::alloc::Layout::new::<T>();
        // SAFETY: `T` is plain C data valid when zeroed; layout matches `Box<T>`.
        unsafe {
            let p = std::alloc::alloc_zeroed(layout).cast::<T>();
            assert!(!p.is_null());
            Box::from_raw(p)
        }
    }

    #[test]
    #[should_panic(expected = "encoder_utils: seg_len overflow")]
    fn zero_seg_map_rejects_overflow_dims() {
        let mut cpi = box_zeroed::<AV1_COMP>();
        cpi.common.mi_params.mi_rows = i32::MAX;
        cpi.common.mi_params.mi_cols = i32::MAX;
        // SAFETY: `cpi` is valid and exclusively owned for the call.
        let mut env = unsafe { super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi)) };
        env.exec(UtilsOp::ZeroSegMap);
    }

    #[test]
    #[should_panic(expected = "encoder_utils: ReleaseScaledRef: slot OOB")]
    fn release_scaled_ref_rejects_oob_slot() {
        let mut cpi = box_zeroed::<AV1_COMP>();
        // SAFETY: `cpi` is valid and exclusively owned for the call.
        let mut env = unsafe { super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi)) };
        env.exec(UtilsOp::ReleaseScaledRef(
            INTER_REFS_PER_FRAME as usize,
            false,
        ));
    }

    #[test]
    #[should_panic(expected = "encoder_utils: BroadcastFcToTiles: invalid tile_data")]
    fn broadcast_fc_to_tiles_rejects_overflow_and_null_tile_data() {
        let mut cpi = box_zeroed::<AV1_COMP>();
        cpi.common.tiles.rows = 2;
        cpi.common.tiles.cols = 2;
        cpi.allocated_tiles = 4;
        // SAFETY: `cpi` is valid and exclusively owned for the call.
        let mut env = unsafe { super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi)) };
        env.exec(UtilsOp::BroadcastFcToTiles);
    }

    #[test]
    #[should_panic(expected = "encoder_utils: ExistingFbRefCount: idx OOB")]
    fn existing_fb_ref_count_rejects_negative_idx() {
        let mut cpi = box_zeroed::<AV1_COMP>();
        cpi.existing_fb_idx_to_show = -1;
        // SAFETY: `cpi` is valid and exclusively owned for the call.
        let mut env = unsafe { super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi)) };
        env.exec(UtilsOp::ExistingFbRefCount);
    }

    #[test]
    #[should_panic(expected = "encoder_utils: idx")]
    fn eu_brw_bind_fb_oob_panics() {
        // Blocker #5 Rule A direct interpreter probe under `overflow-checks = false`.
        // SAFETY: Zeroed POD structs live until unwind.
        unsafe {
            let mut fb: RefCntBuffer = ::core::mem::zeroed();
            let mut bp: BufferPool = ::core::mem::zeroed();
            bp.frame_bufs = &raw mut fb;
            bp.num_frame_bufs = 1;
            let mut cpi = box_zeroed::<AV1_COMP>();
            cpi.common.buffer_pool = &raw mut bp;
            let mut env = super::env::UtilsEnv::new(super::env::p_cpi(&raw mut *cpi));
            let _ = super::env::eu_brw(&mut env, super::env::EuB::BindFb(isize::MAX));
        }
    }
}

#[cfg(test)]
mod bad_arguments {
    use super::env::{eu_brw, EuB};
    use super::*;
    use crate::av1::encoder::encodeframe_utils::Arena;

    fn yv(a: &Arena) -> *mut YV12_BUFFER_CONFIG {
        let y = a.zeroed::<YV12_BUFFER_CONFIG>(1);
        // SAFETY: fresh zeroed arena allocation.
        unsafe {
            (*y).c2rust_unnamed.widths = [64, 32];
            (*y).c2rust_unnamed_0.heights = [64, 32];
            (*y).c2rust_unnamed_3.strides = [64, 32];
            (*y).c2rust_unnamed_4.buffers[0] = a.zeroed(4096);
        }
        y
    }

    fn cpi_env(a: &Arena) -> env::UtilsEnv<'_> {
        let (c, p) = (a.zeroed::<AV1_COMP>(1), a.zeroed::<AV1_PRIMARY>(1));
        // SAFETY: arena allocations, valid when zeroed.
        unsafe {
            ((*c).ppi, (*c).source) = (p, yv(a));
            (*c).common.seq_params = &raw mut (*p).seq_params;
            ((*c).common.mi_params.mi_rows, (*c).common.mi_params.mi_cols) = (16, 16);
            (*c).common.cur_frame = a.zeroed(1);
            env::UtilsEnv::new(env::p_cpi(c))
        }
    }

    fn y_env(a: &Arena, flags: i32) -> env::UtilsEnv<'_> {
        let y = yv(a);
        // SAFETY: arena allocations, valid when zeroed.
        unsafe {
            (*y).flags = flags;
            env::UtilsEnv::new(env::p_y(y, y))
        }
    }

    #[test]
    fn segment_map_is_sent_again_after_a_smaller_reference() {
        for (reference, enabled, had_map, layers, sent) in [
            (8, 1, 1, 1, 1),
            (16, 1, 1, 1, 0),
            (32, 1, 1, 1, 0),
            (8, 0, 1, 1, 0),
            // The original has no previous map here.
            (8, 1, 0, 1, 0),
            (8, 1, 1, 2, 0),
        ] {
            let a = Arena::default();
            let mut e = cpi_env(&a);
            let r = a.zeroed::<RefCntBuffer>(1);
            e.state_mut().svc.number_spatial_layers = layers;
            let cm = &mut e.state_mut().common;
            (cm.fc, cm.ref_frame_map[0]) = (a.zeroed(1), r);
            cm.seg.enabled = enabled;
            // SAFETY: a live arena allocation. Reference, contexts and sequence header are valid, as
            // `LoadPrimaryRefContext` asks for.
            unsafe {
                ((*r).mi_rows, (*r).mi_cols) = (reference, reference);
                (*r).seg.enabled = had_map;
                e.exec_c(core::UtilsOpC::LoadPrimaryRefContext);
            }
            assert_eq!(e.state_mut().common.seg.update_map, sent, "{reference}");
        }
    }

    /// Each request is sent straight to the interpreter: the check must be there, not in the caller.
    macro_rules! rejects {
        ($($name:ident, $msg:literal, $body:expr;)*) => {$(
            #[test]
            #[should_panic(expected = $msg)]
            #[allow(unused_unsafe)] // Only some bodies dereference raw pointers.
            fn $name() {
                let a = Arena::default();
                // SAFETY: the arena outlives the environment built over it.
                unsafe {
                    let body: fn(&Arena) = $body;
                    body(&a);
                };
            }
        )*};
    }

    rejects! {
        perpixel_variance_outside_source, "ppv", |a| {
            eu_brw(&mut cpi_env(a), EuB::Ppv(0, 100_000));
        };
        perpixel_variance_negative_row, "ppv", |a| {
            eu_brw(&mut cpi_env(a), EuB::Ppv(-1, 0));
        };
        hash_block_outside_source, "block OOB", |a| {
            eu_brw(&mut y_env(a, 0), EuB::HashPerf(100_000, 0));
        };
        hash_block_negative, "block OOB", |a| {
            eu_brw(&mut y_env(a, 0), EuB::HashPerf(-1, 0));
        };
        low_bitdepth_row_of_high_bitdepth_source, "sample size", |a| {
            eu_brw(&mut y_env(a, YV12_FLAG_HIGHBITDEPTH), EuB::U80(0));
        };
        high_bitdepth_row_of_low_bitdepth_source, "sample size", |a| {
            eu_brw(&mut y_env(a, 0), EuB::U160(0));
        };
        assign_shown_slot_past_map, "AssignShow OOB", |a| {
            eu_brw(&mut cpi_env(a), EuB::AssignShow(8));
        };
        assign_empty_slot, "null", |a| {
            eu_brw(&mut cpi_env(a), EuB::AssignShow(0));
        };
        free_missing_film_grain_table, "null", |a| {
            eu_brw(&mut cpi_env(a), EuB::FgFree);
        };
        reference_past_map, "ref map OOB", |a| {
            let mut e = cpi_env(a);
            e.state_mut().common.remapped_ref_idx[0] = 1000;
            eu_brw(&mut e, EuB::RefFb(LAST_FRAME as MV_REFERENCE_FRAME));
        };
        primary_reference_past_map, "ref map OOB", |a| {
            let mut e = cpi_env(a);
            e.state_mut().common.remapped_ref_idx[3] = -2;
            eu_brw(&mut e, EuB::PrimRef);
        };
        tpl_ready_without_frames, "null tpl_frame", |a| {
            let c = a.zeroed::<AV1_COMP>(1);
            let p: *mut AV1_PRIMARY = a.zeroed(1);
            ((*p).tpl_data.ready, (*c).ppi) = (1, p);
            eu_brw(&mut env::UtilsEnv::new(env::p_cpi(c)), EuB::TplReady(0));
        };
        gf_index_past_group, "gf OOB", |a| {
            eu_brw(&mut cpi_env(a), EuB::GfA0(250));
        };
        ssim_factors_past_allocation, "len", |a: &Arena| {
            let mut e = cpi_env(a);
            let c = e.state_mut();
            (c.ssim_rdmult_scaling_factors, c.ssim_rdmult_alloc_len) = (a.zeroed(4), 4);
            eu_brw(&mut e, EuB::Ssim(16));
        };
        roi_map_smaller_than_frame, "len", |a: &Arena| {
            let mut e = cpi_env(a);
            let c = e.state_mut();
            (c.enc_seg.map, c.roi.roi_map) = (a.zeroed(256), a.zeroed(64));
            (c.roi.rows, c.roi.cols) = (8, 8);
            eu_brw(&mut e, EuB::Seg(1, 256));
        };
        tpl_frame_past_group, "tpl OOB", |a| {
            eu_brw(&mut cpi_env(a), EuB::TplF(usize::MAX));
        };
    }
}

#[cfg(test)]
mod growing_frame {
    use super::*;
    use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;

    /// The previous picture is compared over the size of the current one. After a frame has
    /// grown, the rows past the previous picture continue in its border and chroma planes.
    fn compare(hbd: bool) {
        // SAFETY: both pictures are allocated below and freed at the end; every raw read stays
        // inside the allocation of the previous picture, whose end the last assertion checks.
        unsafe {
            let (mut last, mut cur): (YV12_BUFFER_CONFIG, YV12_BUFFER_CONFIG) =
                (::core::mem::zeroed(), ::core::mem::zeroed());
            let new = |y: *mut YV12_BUFFER_CONFIG, h| {
                let r = aom_realloc_frame_buffer(
                    y,
                    64,
                    h,
                    1,
                    1,
                    i32::from(hbd),
                    32,
                    0,
                    ptr::null_mut(),
                    None,
                    ptr::null_mut(),
                    false,
                    0,
                );
                assert_eq!(r, 0);
            };
            new(&raw mut last, 64);
            new(&raw mut cur, 112);
            let unit = if hbd { 2 } else { 1 };
            let origin = |y: &YV12_BUFFER_CONFIG| {
                let b = y.c2rust_unnamed_4.buffers[0];
                if hbd {
                    CONVERT_TO_SHORTPTR(b).cast::<u8>()
                } else {
                    b
                }
            };
            let (lo, co) = (origin(&last), origin(&cur));
            let (ls, cs) = (
                last.c2rust_unnamed_3.strides[0] as usize * unit,
                cur.c2rust_unnamed_3.strides[0] as usize * unit,
            );
            for i in 0..last.buffer_alloc_sz {
                last.buffer_alloc.add(i).write((i * 7 + i / 251) as u8);
            }
            for y in 0..112 {
                ptr::copy_nonoverlapping(lo.add(y * ls), co.add(y * cs), 64 * unit);
            }
            let end = last.buffer_alloc.add(last.buffer_alloc_sz);
            assert!(lo.add(111 * ls + 64 * unit) <= end);
            // The last rows lie below the bottom border, in the chroma planes.
            assert!(111 > last.c2rust_unnamed_0.heights[0] + last.border);

            let mut info: ForceIntegerMVInfo = ::core::mem::zeroed();
            assert_eq!(av1_is_integer_mv(&cur, &last, &raw mut info), 1);
            // One changed block in the last row is seen.
            *co.add(106 * cs) ^= 1;
            let mut one: ForceIntegerMVInfo = ::core::mem::zeroed();
            av1_is_integer_mv(&cur, &last, &raw mut one);
            assert_ne!(info.cs_rate_array, one.cs_rate_array);
            (
                aom_free_frame_buffer(&raw mut last),
                aom_free_frame_buffer(&raw mut cur),
            );
        }
    }

    #[test]
    fn integer_mv_search_reads_past_a_smaller_previous_picture() {
        compare(false);
        compare(true);
    }

    #[cfg(not(miri))]
    mod through_the_encoder {
        use super::*;
        use crate::aom::aom_codec::aom_codec_control;
        use crate::aom::aom_encoder::{
            enc_config_default, enc_encode, enc_next_packet, enc_open, enc_set_config,
        };
        use crate::aom::aom_image::{aom_img_alloc_with_cb, aom_img_free};
        use crate::av1::av1_cx_iface::aom_codec_alg_priv;
        use crate::Packet;

        struct Enc {
            ctx: crate::aom::aom_codec::CodecContext,
            cfg: aom_codec_enc_cfg_t,
            pts: i64,
            flags: u32,
            /// Every plane has a single value.
            flat: bool,
        }

        impl Enc {
            fn new(usage: u32, cpu: i32, size: u32, max: u32) -> Self {
                Self::with_size(usage, cpu, (size, size), max)
            }

            fn with_size(usage: u32, cpu: i32, (w, h): (u32, u32), max: u32) -> Self {
                let mut cfg = enc_config_default(usage).expect("default config").0;
                (cfg.g_w, cfg.g_h, cfg.g_threads, cfg.g_lag_in_frames) = (w, h, 1, 0);
                cfg.rc_end_usage = AOM_Q;
                (cfg.g_forced_max_frame_width, cfg.g_forced_max_frame_height) = (max, max);
                let ctx = enc_open(&cfg, 0).expect("open encoder");
                let mut e = Self {
                    ctx,
                    cfg,
                    pts: 0,
                    flags: 0,
                    flat: false,
                };
                e.control(AOME_SET_CPUUSED as i32, cpu);
                e.control(AOME_SET_CQ_LEVEL as i32, 30);
                e
            }

            fn control(&mut self, id: i32, v: i32) {
                // SAFETY: the context is open and both controls take an integer.
                let r = unsafe { aom_codec_control(&raw mut self.ctx.ctx, id, v) };
                assert_eq!(r, AOM_CODEC_OK);
            }

            fn resize(&mut self, size: u32) {
                self.resize_to((size, size));
            }

            fn resize_to(&mut self, size: (u32, u32)) {
                (self.cfg.g_w, self.cfg.g_h) = size;
                enc_set_config(&mut self.ctx, &self.cfg).expect("change the frame size");
            }

            /// A ROI map for `size`, with two segments of another quantizer.
            fn set_roi(&mut self, size: (u32, u32)) -> aom_codec_err_t {
                let (cols, rows) = (size.0.div_ceil(8) * 2, size.1.div_ceil(8) * 2);
                let mut cells: Vec<u8> = (0..cols * rows).map(|i| (i / 7 % 3) as u8).collect();
                // SAFETY: plain data, valid when zeroed.
                let mut roi: aom_roi_map_t = unsafe { ::core::mem::zeroed() };
                (roi.enabled, roi.roi_map) = (1, cells.as_mut_ptr());
                (roi.rows, roi.cols) = (rows, cols);
                (roi.delta_q[1], roi.delta_q[2], roi.ref_frame) = (10, -10, [-1; 8]);
                // SAFETY: the context is open; the encoder copies the map before it returns.
                unsafe {
                    aom_codec_control(
                        &raw mut self.ctx.ctx,
                        AOME_SET_ROI_MAP as i32,
                        (&raw mut roi).cast::<::core::ffi::c_void>(),
                    )
                }
            }

            /// An active map for the current size. `active` gets the column and the row of a block.
            fn set_active_map(&mut self, active: fn(u32, u32) -> bool) {
                let [cols, rows] = [self.cfg.g_w, self.cfg.g_h].map(|size| size.div_ceil(16));
                let mut cells: Vec<u8> = (0..cols * rows)
                    .map(|i| u8::from(active(i % cols, i / cols)))
                    .collect();
                let mut map = aom_active_map_t {
                    active_map: cells.as_mut_ptr(),
                    rows,
                    cols,
                };
                // SAFETY: the context is open; the encoder copies the map before it returns.
                let r = unsafe {
                    aom_codec_control(
                        &raw mut self.ctx.ctx,
                        AOME_SET_ACTIVEMAP as i32,
                        (&raw mut map).cast::<::core::ffi::c_void>(),
                    )
                };
                assert_eq!(r, AOM_CODEC_OK);
            }

            /// Luma samples of the last frame as the encoder reconstructed them.
            #[cfg(feature = "decode")]
            fn reconstructed_luma(&mut self) -> Vec<u16> {
                let img = self.ctx.new_frame_image().expect("new frame");
                assert_eq!(img.fmt, AOM_IMG_FMT_I420);
                let (w, h) = (img.d_w as usize, img.d_h as usize);
                let mut out = Vec::with_capacity(w * h);
                for y in 0..h {
                    // SAFETY: the image describes a live frame buffer of this size.
                    let row = unsafe {
                        ::core::slice::from_raw_parts(
                            img.planes[0].offset(y as isize * img.stride[0] as isize),
                            w,
                        )
                    };
                    out.extend(row.iter().map(|&v| u16::from(v)));
                }
                out
            }

            /// Rows of the last coded frame, which is smaller than configured after scaling.
            fn coded_mi_rows(&self) -> i32 {
                let ctx = self.ctx.ctx.priv_0.cast::<aom_codec_alg_priv>();
                // SAFETY: the context is open, so both compressors exist.
                unsafe { (*(*(*ctx).ppi).cpi).common.mi_params.mi_rows }
            }

            /// Encodes one frame of the current size and returns its bytes.
            fn encode(&mut self) -> Result<Vec<u8>, aom_codec_err_t> {
                let (w, h) = (self.cfg.g_w, self.cfg.g_h);
                // SAFETY: the picture is allocated here, filled inside its planes and freed.
                unsafe {
                    let img = aom_img_alloc_with_cb(
                        ptr::null_mut(),
                        AOM_IMG_FMT_I420,
                        w,
                        h,
                        1,
                        None,
                        ptr::null_mut(),
                    );
                    assert!(!img.is_null());
                    for p in 0..3 {
                        let [w, h] =
                            [w, h].map(|n| if p == 0 { n } else { n.div_ceil(2) } as usize);
                        for y in 0..h {
                            let row =
                                (*img).planes[p].offset(y as isize * (*img).stride[p] as isize);
                            for x in 0..w {
                                row.add(x).write(if self.flat {
                                    100 + p as u8 * 10
                                } else {
                                    (x * 3 + y * 5 + p * 40 + ((x * y) >> 3)) as u8
                                });
                            }
                        }
                    }
                    let r = enc_encode(&mut self.ctx, Some(&*img), self.pts, 1, self.flags);
                    aom_img_free(img);
                    self.pts += 1;
                    r.map_err(|_| self.ctx.ctx.err)?;
                }
                let mut out = Vec::new();
                while let Some(pkt) = enc_next_packet(&mut self.ctx) {
                    if let Packet::Frame(f) = pkt {
                        out.extend_from_slice(f.data);
                    }
                }
                Ok(out)
            }

            /// Encodes frames and returns the size and the FNV-1a hash of each.
            fn encode_all(&mut self, frames: usize) -> Vec<(usize, u32)> {
                let hash = |data: &[u8]| {
                    data.iter().fold(0xcbf2_9ce4_8422_2325, |h: u64, &b| {
                        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
                    }) as u32
                };
                (0..frames)
                    .map(|_| self.encode().expect("encode"))
                    .map(|data| (data.len(), hash(&data)))
                    .collect()
            }
        }

        #[test]
        fn ssim_factors_grow_with_the_frame() {
            for (usage, cpu, tune) in [
                (AOM_USAGE_REALTIME, 7, AOM_TUNE_SSIM),
                (AOM_USAGE_GOOD_QUALITY, 6, AOM_TUNE_SSIM),
                (AOM_USAGE_ALL_INTRA, 8, AOM_TUNE_IQ),
                (AOM_USAGE_ALL_INTRA, 8, AOM_TUNE_SSIMULACRA2),
            ] {
                let mut e = Enc::new(usage, cpu, 64, 0);
                e.control(AOME_SET_TUNING as i32, tune as i32);
                // The size isn't fixed before the first frame, so the larger one encodes.
                e.resize(512);
                assert!(!e.encode().expect("first frame after growth").is_empty());
                e.resize(64);
                assert!(!e.encode().expect("smaller frame").is_empty());
                e.resize(512);
                assert!(!e.encode().expect("grown again").is_empty());
            }
        }

        #[test]
        fn roi_map_smaller_than_the_frame_is_refused() {
            let mut e = Enc::new(AOM_USAGE_REALTIME, 7, 64, 200);
            let wrong_size = e.set_roi((128, 128));
            assert_eq!(wrong_size, AOM_CODEC_INVALID_PARAM);
            assert_eq!(e.set_roi((64, 64)), AOM_CODEC_OK);
            e.encode().expect("map of this size");
            // The frame outgrows the map: the same error, for every frame until the map changes.
            e.resize(200);
            assert_eq!(e.encode(), Err(wrong_size));
            assert_eq!(e.encode(), Err(wrong_size));
            assert_eq!(e.set_roi((200, 200)), AOM_CODEC_OK);
            assert!(!e.encode().expect("new map").is_empty());
        }

        /// The original copies as many cells as the frame has, so the map doesn't have to have the
        /// shape of the frame. The expected streams are those of the original.
        #[test]
        fn roi_map_larger_than_the_frame_stays_in_use() {
            let square = [(24402, 0x33e8_158c), (64, 0x21b1_198a), (43, 0x04ad_bf37)];
            let wide = [(13121, 0x4851_cfd6), (41, 0x1c0d_a37c), (38, 0x3f0e_9416)];
            for (size, before, new_size, after) in [
                (
                    (200, 200),
                    square,
                    (64, 64),
                    [(1651, 0x309d_0a36), (33, 0xb65d_348f), (33, 0xab49_a4e4)],
                ),
                (
                    (200, 200),
                    square,
                    (200, 100),
                    [(9537, 0x94fe_8a75), (1210, 0x7ff7_d810), (136, 0xf9cf_260a)],
                ),
                (
                    (200, 120),
                    wide,
                    (120, 200),
                    [(8683, 0x2be0_1ff7), (689, 0x4e57_5e6b), (101, 0xd972_8e28)],
                ),
            ] {
                let mut e = Enc::with_size(AOM_USAGE_REALTIME, 7, size, 200);
                assert_eq!(e.set_roi(size), AOM_CODEC_OK);
                assert_eq!(e.encode_all(3), before, "{size:?}");
                e.resize_to(new_size);
                assert_eq!(e.encode_all(3), after, "{size:?} to {new_size:?}");
            }
        }

        /// A frame that sends a new segment map predicts it from the map of a smaller reference, as
        /// long as the blocks it looks at are inside that map. The expected streams are those of the
        /// original.
        #[test]
        fn segment_map_of_a_smaller_reference_predicts_a_new_one() {
            let mut e = Enc::with_size(AOM_USAGE_GOOD_QUALITY, 5, (200, 184), 200);
            e.flat = true;
            let first = [(46, 0x7f4b_443a)];
            assert_eq!(e.encode_all(1), first);
            e.set_active_map(|_, row| row > 0);
            let small = [(48, 0x824e_b956), (29, 0x726d_849f), (27, 0xc466_e151)];
            assert_eq!(e.encode_all(3), small);
            e.resize(200);
            e.set_active_map(|_, row| row > 0);
            let grown = [(45, 0xe606_d59a), (27, 0xb2ec_792b), (27, 0x9f5c_ba2f)];
            assert_eq!(e.encode_all(3), grown);
        }

        /// The frame after the growth isn't kept as a reference. So the next ones still follow the
        /// small frame, whose segment map doesn't cover them.
        #[cfg(feature = "decode")]
        #[test]
        fn segment_map_of_a_smaller_reference_is_not_kept() {
            use crate::{DecodeConfig, Decoder};
            let mut e = Enc::new(AOM_USAGE_GOOD_QUALITY, 5, 64, 200);
            let mut dec = Decoder::open(DecodeConfig::default()).expect("open decoder");
            let mut frame = |e: &mut Enc| {
                let data = e.encode().expect("encode");
                dec.decode(&data).expect("decode");
                while dec.next_picture().expect("picture").is_some() {}
                let want = e.reconstructed_luma();
                assert!(dec.reconstructed_samples(1).expect("samples") == want);
            };
            frame(&mut e);
            e.set_active_map(|col, row| (row * 4 + col) % 3 != 0);
            (0..5).for_each(|_| frame(&mut e));
            e.resize(200);
            e.flags = (AOM_EFLAG_NO_UPD_LAST | AOM_EFLAG_NO_UPD_GF | AOM_EFLAG_NO_UPD_ARF) as u32;
            frame(&mut e);
            e.set_active_map(|col, row| (row * 13 + col) % 3 != 0);
            (0..2).for_each(|_| frame(&mut e));
            e.flags = 0;
            (0..3).for_each(|_| frame(&mut e));
        }

        /// The configured size doesn't change here, so the map stays in use as in libaom.
        #[test]
        fn roi_map_survives_scaling_by_the_encoder() {
            let mut e = Enc::new(AOM_USAGE_REALTIME, 7, 200, 200);
            assert_eq!(e.set_roi((200, 200)), AOM_CODEC_OK);
            (e.cfg.rc_resize_mode, e.cfg.rc_resize_denominator) = (RESIZE_FIXED as u32, 16);
            (e.cfg.rc_resize_kf_denominator, e.cfg.kf_max_dist) = (16, 2);
            e.resize(200);
            for _ in 0..5 {
                assert!(!e.encode().expect("scaled frame").is_empty());
            }
            assert_eq!(e.coded_mi_rows(), 26);
        }
    }

    #[test]
    fn roi_map_needs_as_many_cells_as_the_frame() {
        use super::core::roi_map_fits;
        for (map, frame, fits) in [
            ((16, 16), (16, 16), true),
            ((16, 16), (8, 12), true),
            ((8, 32), (16, 16), true),
            ((50, 30), (30, 50), true),
            ((16, 16), (16, 18), false),
            ((8, 12), (16, 16), false),
            ((0, 0), (2, 2), false),
            ((u32::MAX, u32::MAX), (i32::MAX, i32::MAX), true),
        ] {
            assert_eq!(roi_map_fits(map, frame), fits, "{map:?} for {frame:?}");
        }
    }
}
