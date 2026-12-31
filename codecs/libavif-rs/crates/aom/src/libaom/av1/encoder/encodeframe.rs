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

// Ported from upstream/aom/av1/encoder/encodeframe.c.

use ::core::ffi::{c_char, c_void};
use ::core::mem::MaybeUninit;
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{
    av1_init_above_context, av1_num_planes, av1_zero_above_context, av1_zero_left_context,
    frame_is_intra_only, get_alloc_mi_idx, get_mi_grid_idx, get_ref_frame_buf, is_coded_lossless,
    set_mi_offsets,
};
use crate::av1::common::blockd::{
    av1_reset_loop_filter_delta, av1_setup_block_planes, get_plane_block_size, is_cur_buf_hbd,
};
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_wide,
};
use crate::av1::common::entropymode::{av1_set_default_mode_deltas, av1_set_default_ref_deltas};
use crate::av1::common::mv::{gm_get_motion_vector, kZeroMv};
use crate::av1::common::mvref_common::{
    av1_calculate_ref_frame_side, av1_get_mv_projection, av1_set_ref_frame,
    av1_setup_frame_buf_refs, av1_setup_frame_sign_bias, av1_setup_motion_field,
    av1_setup_skip_mode_allowed, get_relative_dist, lower_mv_precision,
};
use crate::av1::common::pred_common::get_segment_id;
use crate::av1::common::quant_common::av1_get_qindex;
use crate::av1::common::reconinter::setup_pred_plane;
use crate::av1::common::resize::av1_superres_scaled;
use crate::av1::common::seg_common::segfeature_active;
use crate::av1::common::tile_common::{
    av1_get_sb_cols_in_tile, av1_get_sb_rows_in_tile, av1_tile_init,
};
use crate::av1::encoder::allintra_vis::{
    av1_get_sbq_perceptual_ai, av1_get_sbq_user_rating_based, av1_get_sbq_variance_boost,
};
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_accumulate_cyclic_refresh_counters, av1_init_cyclic_refresh_counters,
};
use crate::av1::encoder::aq_variance::{
    av1_block_wavelet_energy_level, av1_compute_q_from_energy_level_deltaq_mode, av1_log_block_var,
};
use crate::av1::encoder::av1_quantize::{av1_frame_init_quantizer, av1_init_plane_quantizers};
use crate::av1::encoder::context_tree::{av1_alloc_pc_tree_node, av1_free_pc_tree_recursive};
use crate::av1::encoder::encodeframe_utils::{
    av1_alloc_mb_data, av1_avg_cdf_symbols, av1_backup_sb_state, av1_dealloc_mb_data,
    av1_get_q_for_deltaq_objective, av1_get_q_for_hdr, av1_get_tpl_stats_sb, av1_reset_mbmi,
    av1_reset_simple_motion_tree_partition, av1_restore_sb_state, av1_set_cost_upd_freq,
    av1_set_fixed_partitioning, av1_source_content_sb, enforce_max_ref_frames,
};
use crate::av1::encoder::encoder::{
    av1_ref_frame_flag_list, av1_use_hash_me, get_frame_update_type, has_no_stats_stage,
    is_frame_tpl_eligible, is_stat_consumption_stage_twopass, is_stat_generation_stage,
    is_switchable_motion_mode_allowed,
};
use crate::av1::encoder::encodetxb::av1_get_cb_coeff_buffer;
use crate::av1::encoder::ethread::{
    av1_encode_tiles_mt, av1_encode_tiles_row_mt, av1_row_mt_mem_dealloc, av1_row_mt_sync_read,
    av1_row_mt_sync_read_dummy, av1_row_mt_sync_write, av1_row_mt_sync_write_dummy,
};
use crate::av1::encoder::global_motion_facade::av1_compute_global_motion_facade;
use crate::av1::encoder::hash::av1_crc32c_calculator_init;
use crate::av1::encoder::hash_motion::{
    av1_add_to_hash_map_by_row_with_precal_data, av1_generate_block_2x2_hash_value,
    av1_generate_block_hash_value, av1_hash_table_create, av1_hash_table_destroy,
    av1_hash_table_init,
};
use crate::av1::encoder::intra_mode_search_utils::{
    get_hist_bin_idx, is_gradient_caching_for_hog_enabled,
    is_src_var_for_4x4_sub_blocks_caching_enabled,
};
use crate::av1::encoder::partition_search::{
    av1_nonrd_use_partition, av1_rd_pick_partition, av1_rd_use_partition, av1_set_offsets,
    set_cb_offsets,
};
use crate::av1::encoder::partition_strategy::{
    av1_get_max_min_partition_features, av1_init_simple_motion_search_mvs_for_sb,
    av1_predict_max_partition,
};
use crate::av1::encoder::rd::{
    av1_adjust_q_from_delta_q_res, av1_initialize_rd_consts, av1_invalid_rd_stats,
    av1_set_sad_per_bit, reset_mb_rd_record,
};
use crate::av1::encoder::rdopt::{av1_inter_mode_data_fit, av1_inter_mode_data_init};
use crate::av1::encoder::rdopt_utils::select_tx_mode;
use crate::av1::encoder::tokenize::{free_token_info, is_token_info_allocated};
use crate::av1::encoder::tpl_model::{
    av1_tpl_ptr_pos, av1_tpl_rdmult_setup_sb, av1_tpl_stats_ready, convert_length_to_bsize,
};
use crate::av1::encoder::types::*;
use crate::av1::encoder::var_based_part::av1_choose_var_based_partitioning;
use crate::platform::c_assert;
use crate::types::*;

pub const AVG_CDF_WEIGHT_LEFT: i32 = 3;
pub const AVG_CDF_WEIGHT_TOP_RIGHT: i32 = 1;
pub const FORCE_ZMV_SKIP_128X128_BLK_DIFF: i32 = 10000;

pub(crate) static AV1_VAR_OFFS: [u8; 128] = [128; 128];
static AV1_HIGH_VAR_OFFS_8: [u16; 128] = [128; 128];
static AV1_HIGH_VAR_OFFS_10: [u16; 128] = [128 * 4; 128];
static AV1_HIGH_VAR_OFFS_12: [u16; 128] = [128 * 16; 128];

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RefScoreData {
    pub score: i32,
    pub index: i32,
}

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use super::{RefScoreData, FORCE_ZMV_SKIP_128X128_BLK_DIFF};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide, num_pels_log2_lookup,
    };
    use crate::av1::encoder::encoder::{av1_pixels_to_mi, av1_ref_frame_flag_list};
    use crate::av1::encoder::rdopt::{av1_encoder_get_relative_dist, coded_to_superres_mi};
    use crate::av1::encoder::tpl_model::av1_tpl_ptr_pos;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct NonrdFixedPartChoice {
        pub bsize: BLOCK_SIZE,
        pub force_zeromv_skip_for_sb: bool,
        pub force_color_check_block_level: bool,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct SrcContentDecision {
        pub calc_src_content: bool,
        pub set_source_sad_nonrd: Option<u32>,
        pub set_source_sad_rd: Option<u32>,
    }

    #[inline]
    pub(super) fn get_token_alloc(
        mb_rows: i32,
        mb_cols: i32,
        sb_size_log2: i32,
        num_planes: i32,
    ) -> u32 {
        let shift = sb_size_log2 - 4;
        let sb_size = 1 << sb_size_log2;
        let sb_size_square = sb_size * sb_size;
        let sb_rows = (mb_rows + (1 << shift) - 1) >> shift;
        let sb_cols = (mb_cols + (1 << shift) - 1) >> shift;
        let sb_palette_toks = num_planes.min(2) * sb_size_square;
        (sb_rows * sb_cols * sb_palette_toks) as u32
    }

    #[inline]
    pub(super) fn allocated_tokens(
        mi_row_start: i32,
        mi_row_end: i32,
        mi_col_start: i32,
        mi_col_end: i32,
        sb_size_log2: i32,
        num_planes: i32,
    ) -> u32 {
        let tile_mb_rows = (mi_row_end - mi_row_start + 2) >> 2;
        let tile_mb_cols = (mi_col_end - mi_col_start + 2) >> 2;
        get_token_alloc(tile_mb_rows, tile_mb_cols, sb_size_log2, num_planes)
    }

    #[inline]
    pub(super) fn sb_row_token_offset(
        mi_row: i32,
        mi_row_start: i32,
        mi_col_start: i32,
        mi_col_end: i32,
        sb_size_log2: i32,
        num_planes: i32,
    ) -> isize {
        let tile_mb_cols = (mi_col_end - mi_col_start + 2) >> 2;
        let tile_mb_row = (mi_row - mi_row_start + 2) >> 2;
        get_token_alloc(tile_mb_row, tile_mb_cols, sb_size_log2, num_planes) as isize
    }

    #[inline]
    pub(super) fn reset_thresh_freq_fact(table: &mut [[i32; 169]; 22]) {
        for row in table.iter_mut() {
            row.fill(RD_THRESH_FAC_FRAC_VAL);
        }
    }

    #[inline]
    pub(super) fn init_src_var_info_4x4(
        dst: &mut [MaybeUninit<Block4x4VarInfo>],
        sb_size: BLOCK_SIZE,
    ) {
        let mi_count_in_sb = usize::from(mi_size_wide[sb_size as usize])
            * usize::from(mi_size_high[sb_size as usize]);
        for slot in &mut dst[..mi_count_in_sb] {
            slot.write(Block4x4VarInfo {
                var: -1,
                log_var: -1.0_f64,
            });
        }
    }

    #[inline]
    pub(super) fn is_full_sb(
        mi_rows: i32,
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
        sb_size: BLOCK_SIZE,
    ) -> bool {
        let sb_mi_wide = i32::from(mi_size_wide[sb_size as usize]);
        let sb_mi_high = i32::from(mi_size_high[sb_size as usize]);
        mi_row + sb_mi_high <= mi_rows && mi_col + sb_mi_wide <= mi_cols
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) fn use_auto_max_partition(
        is_intra_only: bool,
        use_screen_content_tools: i32,
        auto_max_part_mode: MAX_PART_PRED_MODE,
        sb_size: BLOCK_SIZE,
        mi_rows: i32,
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
        update_type: FRAME_UPDATE_TYPE,
    ) -> bool {
        !is_intra_only
            && use_screen_content_tools == 0
            && auto_max_part_mode as i32 != NOT_IN_USE as i32
            && sb_size as i32 == BLOCK_128X128 as i32
            && is_full_sb(mi_rows, mi_cols, mi_row, mi_col, sb_size)
            && update_type as i32 != OVERLAY_UPDATE as i32
            && update_type as i32 != INTNL_OVERLAY_UPDATE as i32
    }

    #[inline]
    pub(super) fn dim_to_size(dim: i32) -> BLOCK_SIZE {
        match dim {
            4 => BLOCK_4X4,
            8 => BLOCK_8X8,
            16 => BLOCK_16X16,
            32 => BLOCK_32X32,
            64 => BLOCK_64X64,
            128 => BLOCK_128X128,
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/partition_strategy.h",
                    210,
                    c"dim_to_size"
                );
                BLOCK_4X4
            }
        }
    }

    #[inline]
    pub(super) fn initial_max_min_partition_size(
        default_max: BLOCK_SIZE,
        default_min: BLOCK_SIZE,
        cfg_max_dim: i32,
        cfg_min_dim: i32,
        sb_size: BLOCK_SIZE,
    ) -> (BLOCK_SIZE, BLOCK_SIZE) {
        let mut max_p = (default_max as i32).min(dim_to_size(cfg_max_dim) as i32);
        let mut min_p = (default_min as i32).max(dim_to_size(cfg_min_dim) as i32);
        max_p = max_p.min(sb_size as i32);
        min_p = min_p.min(sb_size as i32);
        (max_p as BLOCK_SIZE, min_p as BLOCK_SIZE)
    }

    #[inline]
    pub(super) fn clamp_predicted_max_partition(
        predicted: BLOCK_SIZE,
        max_p: BLOCK_SIZE,
        min_p: BLOCK_SIZE,
    ) -> BLOCK_SIZE {
        (predicted as i32).min(max_p as i32).max(min_p as i32) as BLOCK_SIZE
    }

    #[inline]
    pub(super) fn perpixel_variance_from_total(var: u32, plane_bsize: BLOCK_SIZE) -> u32 {
        let shift = i32::from(num_pels_log2_lookup[plane_bsize as usize]);
        var.wrapping_add((1_u32 << shift) >> 1) >> shift
    }

    #[inline]
    pub(super) fn sb_index_in_frame(
        mi_row: i32,
        mi_col: i32,
        mi_cols: i32,
        mib_size_log2: i32,
    ) -> isize {
        let sb_row = mi_row >> mib_size_log2;
        let sb_col = mi_col >> mib_size_log2;
        let sb_cols = (mi_cols + (1 << mib_size_log2) - 1) >> mib_size_log2;
        (sb_row * sb_cols + sb_col) as isize
    }

    #[inline]
    pub(super) fn compute_sb_delta_lf(delta_qindex: i32, delta_lf_res: i32) -> i8 {
        let lfmask = !(delta_lf_res - 1);
        let delta_lf_from_base = (delta_qindex / 4 + delta_lf_res / 2) & lfmask;
        clamp(delta_lf_from_base, -MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_tpl_keep_ref_frame(
        sb_size: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        superres_upscaled_width: i32,
        superres_scale_denominator: u8,
        tpl_stride: i32,
        block_mis_log2: u8,
        mut fetch_pred_error: impl FnMut(i32) -> [i64; 7],
    ) -> [u8; 8] {
        let mut inter_cost = [0_i64; 7];
        let step = 1_i32 << i32::from(block_mis_log2);
        let mi_row_end = (i32::from(mi_size_high[sb_size as usize]) + mi_row).min(mi_rows);
        let mi_cols_sr = av1_pixels_to_mi(superres_upscaled_width);
        let mi_col_sr = coded_to_superres_mi(mi_col, i32::from(superres_scale_denominator));
        let mi_col_end_sr = coded_to_superres_mi(
            mi_col + i32::from(mi_size_wide[sb_size as usize]),
            i32::from(superres_scale_denominator),
        )
        .min(mi_cols_sr);
        let col_step_sr = coded_to_superres_mi(step, i32::from(superres_scale_denominator));

        let mut row = mi_row;
        while row < mi_row_end {
            let mut col = mi_col_sr;
            while col < mi_col_end_sr {
                let pos = av1_tpl_ptr_pos(row, col, tpl_stride, block_mis_log2);
                let pred_error = fetch_pred_error(pos);
                let mut best_inter_cost = pred_error[0];
                let mut best_rf_idx = 0_usize;
                for (idx, &pe) in pred_error.iter().enumerate().skip(1) {
                    if pe < best_inter_cost && pe != 0 {
                        best_inter_cost = pe;
                        best_rf_idx = idx;
                    }
                }
                if best_rf_idx > 0 {
                    inter_cost[best_rf_idx] +=
                        pred_error[best_rf_idx] - pred_error[(LAST_FRAME as i32 - 1) as usize];
                }
                col += col_step_sr;
            }
            row += step;
        }

        let mut rank_index = [0_usize; 6];
        for idx in 0..6 {
            rank_index[idx] = idx + 1;
            let mut i = idx;
            while i > 0 {
                if inter_cost[rank_index[i - 1]] > inter_cost[rank_index[i]] {
                    rank_index.swap(i - 1, i);
                }
                i -= 1;
            }
        }

        let mut keep = [0_u8; 8];
        keep[INTRA_FRAME as usize] = 1;
        keep[LAST_FRAME as usize] = 1;
        let mut cutoff_ref = false;
        for idx in 0..6 {
            let rf_slot = rank_index[idx] + LAST_FRAME as usize;
            keep[rf_slot] = 1;
            if idx > 2 {
                if !cutoff_ref {
                    let cur_cost = inter_cost[rank_index[idx]];
                    let prev_cost = inter_cost[rank_index[idx - 1]];
                    if cur_cost.wrapping_abs() < prev_cost.wrapping_abs() / 8 || cur_cost == 0 {
                        cutoff_ref = true;
                    }
                }
                if cutoff_ref {
                    keep[rf_slot] = 0;
                }
            }
        }
        keep
    }

    #[inline]
    pub(super) fn should_use_simple_motion_search(
        split: i32,
        prune_rect: i32,
        early_term_none: i32,
        ml_early_term: i32,
        is_intra_only: bool,
    ) -> bool {
        (split != 0 || prune_rect != 0 || early_term_none != 0 || ml_early_term != 0)
            && !is_intra_only
    }

    #[inline]
    pub(super) fn select_nonrd_fixed_bsize(
        fixed_partition_size: BLOCK_SIZE,
        sb_size: BLOCK_SIZE,
        use_fast_fixed_part: bool,
        source_sad_nonrd: u32,
        skip_non_ref_slide_change: bool,
        high_source_sad: bool,
        non_reference_frame: bool,
        seg_skip: bool,
    ) -> NonrdFixedPartChoice {
        let mut bsize_select = fixed_partition_size;
        if use_fast_fixed_part && source_sad_nonrd < kLowSad {
            bsize_select = sb_size;
        }
        let mut force_zeromv_skip_for_sb = false;
        if skip_non_ref_slide_change && high_source_sad && non_reference_frame {
            bsize_select = sb_size;
            force_zeromv_skip_for_sb = true;
        }
        let bsize = if seg_skip { sb_size } else { bsize_select };
        NonrdFixedPartChoice {
            bsize,
            force_zeromv_skip_for_sb,
            force_color_check_block_level: source_sad_nonrd > kZeroSad,
        }
    }

    #[inline]
    pub(super) fn sb_qp_sweep_range(frame_type: FRAME_TYPE) -> (i32, i32) {
        if frame_type as i32 == KEY_FRAME as i32 {
            (-20, 20)
        } else {
            (-12, 12)
        }
    }

    #[inline]
    pub(super) fn should_update_qp_sweep_winner(
        winner_rdcost: i64,
        cur_rdcost: i64,
        sweep_qp_delta: i32,
        best_qindex: i32,
        rdmult_delta_qindex: i32,
    ) -> bool {
        winner_rdcost > cur_rdcost
            || (sweep_qp_delta.wrapping_abs() < (best_qindex - rdmult_delta_qindex).wrapping_abs()
                && winner_rdcost == cur_rdcost)
    }

    #[inline]
    pub(super) fn delay_wait_for_top_right_sb(
        mode: MODE,
        coeff_lvl: INTERNAL_COST_UPDATE_TYPE,
        mode_lvl: INTERNAL_COST_UPDATE_TYPE,
        dv_lvl: INTERNAL_COST_UPDATE_TYPE,
        mv_lvl: INTERNAL_COST_UPDATE_TYPE,
    ) -> i32 {
        let mode_coeff_dv_tile_or_off = coeff_lvl as u32 <= INTERNAL_COST_UPD_TILE as u32
            && mode_lvl as u32 <= INTERNAL_COST_UPD_TILE as u32
            && dv_lvl as u32 <= INTERNAL_COST_UPD_TILE as u32;
        if mode as i32 == GOOD as i32 {
            0
        } else if mode as i32 == ALLINTRA as i32 {
            i32::from(mode_coeff_dv_tile_or_off)
        } else if mode as i32 == REALTIME as i32 {
            i32::from(mode_coeff_dv_tile_or_off && mv_lvl as u32 <= INTERNAL_COST_UPD_TILE as u32)
        } else {
            0
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn decide_calc_src_content(
        spatial_layer_id: i32,
        number_spatial_layers: i32,
        curr_sb_sad: u64,
        speed: i32,
        width: i32,
        height: i32,
        sb_size: BLOCK_SIZE,
        increase_source_sad_thresh: bool,
    ) -> SrcContentDecision {
        if spatial_layer_id < number_spatial_layers - 1 || curr_sb_sad == u64::MAX {
            return SrcContentDecision {
                calc_src_content: true,
                set_source_sad_nonrd: None,
                set_source_sad_rd: None,
            };
        }
        if curr_sb_sad == 0 {
            return SrcContentDecision {
                calc_src_content: false,
                set_source_sad_nonrd: Some(kZeroSad),
                set_source_sad_rd: None,
            };
        }
        if speed < 9 {
            return SrcContentDecision {
                calc_src_content: true,
                set_source_sad_nonrd: None,
                set_source_sad_rd: None,
            };
        }
        if width.min(height) < 360 {
            let avg_64x64_blk_sad = if sb_size as i32 == BLOCK_128X128 as i32 {
                curr_sb_sad.wrapping_add(2) >> 2
            } else {
                curr_sb_sad
            };
            let mut thresh_low = 15000_u64;
            let mut thresh_high = 40000_u64;
            if increase_source_sad_thresh {
                thresh_low <<= 1;
                thresh_high <<= 1;
            }
            if avg_64x64_blk_sad > thresh_low && avg_64x64_blk_sad < thresh_high {
                return SrcContentDecision {
                    calc_src_content: false,
                    set_source_sad_nonrd: Some(kMedSad),
                    set_source_sad_rd: None,
                };
            }
        }
        SrcContentDecision {
            calc_src_content: true,
            set_source_sad_nonrd: None,
            set_source_sad_rd: None,
        }
    }

    pub(super) fn compute_rel_frame_dist(
        ref_display_order_hint: &[u32; 7],
        cur_display_order_hint: u32,
        ref_frame_flags: i32,
    ) -> RefFrameDistanceInfo {
        let mut info = RefFrameDistanceInfo {
            nearest_past_ref: NONE_FRAME as i8,
            nearest_future_ref: NONE_FRAME as i8,
            ref_relative_dist: [0; 7],
        };
        let mut min_past_dist = i32::MAX;
        let mut min_future_dist = i32::MAX;
        for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
            let slot = (rf - LAST_FRAME as i32) as usize;
            if (ref_frame_flags & av1_ref_frame_flag_list[rf as usize] as i32) != 0 {
                let dist = av1_encoder_get_relative_dist(
                    ref_display_order_hint[slot] as i32,
                    cur_display_order_hint as i32,
                );
                info.ref_relative_dist[slot] = dist;
                if dist < 0 && dist.wrapping_abs() < min_past_dist {
                    info.nearest_past_ref = rf as i8;
                    min_past_dist = dist.wrapping_abs();
                }
                if dist > 0 && dist < min_future_dist {
                    info.nearest_future_ref = rf as i8;
                    min_future_dist = dist;
                }
            }
        }
        info
    }

    #[inline]
    pub(super) fn refs_are_one_sided(
        ref_display_order_hints: &[Option<u32>; 7],
        cur_display_order_hint: u32,
    ) -> i32 {
        for hint in ref_display_order_hints.iter().flatten() {
            if av1_encoder_get_relative_dist(*hint as i32, cur_display_order_hint as i32) > 0 {
                return 0;
            }
        }
        1
    }

    #[inline]
    pub(super) fn check_skip_mode_conditions(
        cur_to_ref0: i32,
        cur_to_ref1: i32,
        all_one_sided_refs: i32,
        lag_in_frames: i32,
        ref_frame_flags: i32,
        ref_frame_0: i32,
        ref_frame_1: i32,
    ) -> i32 {
        if (cur_to_ref0 - cur_to_ref1.wrapping_abs()).wrapping_abs() > 1 {
            return 0;
        }
        if all_one_sided_refs != 0 && lag_in_frames > 0 {
            return 0;
        }
        if (ref_frame_flags & av1_ref_frame_flag_list[ref_frame_0 as usize] as i32) == 0
            || (ref_frame_flags & av1_ref_frame_flag_list[ref_frame_1 as usize] as i32) == 0
        {
            return 0;
        }
        1
    }

    #[inline]
    pub(super) fn default_interp_skip_flags(num_planes: i32) -> i32 {
        if num_planes == 1 {
            INTERP_SKIP_LUMA_EVAL_CHROMA as i32
        } else {
            INTERP_SKIP_LUMA_SKIP_CHROMA as i32
        }
    }

    pub(super) fn compute_keep_ref_frame_masks(
        is_intra_only: bool,
        prune_single_ref: i32,
        prune_comp_ref_frames: i32,
        ref_frame_flags: i32,
        ref_relative_dist: &[i32; 7],
        ref_base_qindex: &[i32; 7],
    ) -> (i32, i32) {
        if is_intra_only {
            return (0, 0);
        }
        let mut ref_score_data = [RefScoreData {
            score: i32::MAX,
            index: 0,
        }; 7];
        for (i, slot) in ref_score_data.iter_mut().enumerate() {
            slot.index = i as i32;
            let rf = LAST_FRAME as usize + i;
            if (ref_frame_flags & av1_ref_frame_flag_list[rf] as i32) != 0 {
                slot.score = ref_relative_dist[i].wrapping_abs() + ref_base_qindex[i];
            }
        }
        ref_score_data.sort_by_key(|d| (d.score, d.index));

        const NUM_SINGLE_REF_TO_KEEP: [i32; 5] = [INTER_REFS_PER_FRAME as i32, 5, 3, 0, 0];
        c_assert!(
            (0..=4).contains(&prune_single_ref),
            c"prune_single_ref >= 0 && prune_single_ref <= 4",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1774,
            c"setup_keep_ref_frame_mask"
        );
        let mut keep_single = 0_i32;
        for entry in &ref_score_data[..NUM_SINGLE_REF_TO_KEEP[prune_single_ref as usize] as usize] {
            keep_single |= 1 << entry.index;
        }

        const NUM_COMP_REF_TO_KEEP: [i32; 4] = [INTER_REFS_PER_FRAME as i32, 3, 0, 0];
        c_assert!(
            (0..=3).contains(&prune_comp_ref_frames),
            c"prune_comp_ref_frames >= 0 && prune_comp_ref_frames <= 3",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1794,
            c"setup_keep_ref_frame_mask"
        );
        let mut keep_comp = 0_i32;
        for entry in
            &ref_score_data[..NUM_COMP_REF_TO_KEEP[prune_comp_ref_frames as usize] as usize]
        {
            keep_comp |= 1 << entry.index;
        }
        (keep_single, keep_comp)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_prune_ref_frame_mask(
        enable_onesided_comp: bool,
        disable_onesided_comp: i32,
        all_one_sided_refs: i32,
        use_nonrd_pick_mode: i32,
        selective_ref_frame: i32,
        cur_frame_display_order_hint: i32,
        ref_display_order_hint: &[u32; 7],
        ref_frame_flags: i32,
        mut comp_ref_pair: impl FnMut(i32) -> [MV_REFERENCE_FRAME; 2],
    ) -> i32 {
        let total_refs =
            REF_FRAMES as i32 + (FWD_REFS as i32 * BWD_REFS as i32 + TOTAL_UNIDIR_COMP_REFS as i32);
        if (!enable_onesided_comp || disable_onesided_comp != 0) && all_one_sided_refs != 0 {
            return (1 << total_refs) - (1 << REF_FRAMES as i32);
        }
        let mut mask = 0_i32;
        if use_nonrd_pick_mode == 0 && selective_ref_frame >= 1 {
            let arf2_dist = av1_encoder_get_relative_dist(
                ref_display_order_hint[(ALTREF2_FRAME - LAST_FRAME) as usize] as i32,
                cur_frame_display_order_hint,
            );
            let bwd_dist = av1_encoder_get_relative_dist(
                ref_display_order_hint[(BWDREF_FRAME - LAST_FRAME) as usize] as i32,
                cur_frame_display_order_hint,
            );
            for ref_idx in REF_FRAMES as i32..total_refs {
                let rf = comp_ref_pair(ref_idx);
                if (ref_frame_flags & av1_ref_frame_flag_list[rf[0] as usize] as i32) == 0
                    || (ref_frame_flags & av1_ref_frame_flag_list[rf[1] as usize] as i32) == 0
                {
                    continue;
                }
                if all_one_sided_refs == 0 {
                    let d0 = av1_encoder_get_relative_dist(
                        ref_display_order_hint[(rf[0] as i32 - LAST_FRAME as i32) as usize] as i32,
                        cur_frame_display_order_hint,
                    );
                    let d1 = av1_encoder_get_relative_dist(
                        ref_display_order_hint[(rf[1] as i32 - LAST_FRAME as i32) as usize] as i32,
                        cur_frame_display_order_hint,
                    );
                    if (d0 > 0) == (d1 > 0) {
                        mask |= 1 << ref_idx;
                    }
                }
                if selective_ref_frame >= 4
                    && (rf[0] as i32 == ALTREF2_FRAME as i32
                        || rf[1] as i32 == ALTREF2_FRAME as i32)
                    && (ref_frame_flags & av1_ref_frame_flag_list[BWDREF_FRAME as usize] as i32)
                        != 0
                    && arf2_dist > 0
                    && bwd_dist > 0
                    && bwd_dist <= arf2_dist
                {
                    mask |= 1 << ref_idx;
                }
            }
        }
        mask
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) fn disable_deltaq_for_intl_arfs(
        mode: MODE,
        is_twopass_consumption: bool,
        deltaq_mode: DELTAQ_MODE,
        enable_tpl_model: bool,
        aq_mode: AQ_MODE,
        seg_enabled: u8,
        roi_enabled: u8,
        sb_qp_sweep: i32,
        use_ducky_encode: i32,
    ) -> bool {
        mode as i32 == GOOD as i32
            && is_twopass_consumption
            && deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
            && enable_tpl_model
            && aq_mode as i32 == NO_AQ as i32
            && seg_enabled == 0
            && roi_enabled == 0
            && sb_qp_sweep == 0
            && use_ducky_encode == 0
    }

    #[inline]
    pub(super) fn populate_thresh_to_force_zeromv_skip(dst: &mut [u32; 22]) {
        let thresh_exit_128x128 = FORCE_ZMV_SKIP_128X128_BLK_DIFF as u32;
        let num_128x128_pix = i32::from(block_size_wide[BLOCK_128X128 as usize])
            * i32::from(block_size_high[BLOCK_128X128 as usize]);
        for (bsize, slot) in dst.iter_mut().enumerate().take(BLOCK_SIZES_ALL as usize) {
            let num_block_pix =
                i32::from(block_size_wide[bsize]) * i32::from(block_size_high[bsize]);
            let thresh = (thresh_exit_128x128 as f64
                * (num_block_pix as f64 / num_128x128_pix as f64).sqrt()
                + 0.5_f64) as u32;
            *slot = thresh.min((4 * num_block_pix) as u32);
        }
    }

    #[inline]
    pub(super) fn variance_boost_delta_q_res(qindex: i32) -> i32 {
        if qindex >= 160 {
            8
        } else if qindex >= 120 {
            4
        } else if qindex >= 80 {
            2
        } else {
            1
        }
    }

    #[inline]
    pub(super) fn select_delta_q_res(deltaq_mode: DELTAQ_MODE, base_qindex: i32) -> i32 {
        match deltaq_mode as i32 {
            x if x == DELTA_Q_OBJECTIVE as i32 => DEFAULT_DELTA_Q_RES_OBJECTIVE,
            x if x == DELTA_Q_PERCEPTUAL as i32
                || x == DELTA_Q_PERCEPTUAL_AI as i32
                || x == DELTA_Q_USER_RATING_BASED as i32
                || x == DELTA_Q_HDR as i32 =>
            {
                DEFAULT_DELTA_Q_RES_PERCEPTUAL
            }
            x if x == DELTA_Q_VARIANCE_BOOST as i32 => variance_boost_delta_q_res(base_qindex),
            _ => 0,
        }
    }

    #[inline]
    pub(super) fn get_thresh_based_on_q(qindex: i32, speed: i32) -> f32 {
        const MIN_THRESHOLD_ARR: [f32; 3] = [0.084_f32, 0.087_f32, 0.126_f32];
        const MAX_THRESHOLD_ARR: [f32; 3] = [0.140_f32, 0.150_f32, 0.182_f32];
        let idx = if speed >= 3 { 2 } else { (speed - 1) as usize };
        let min_thresh = MIN_THRESHOLD_ARR[idx];
        let max_thresh = MAX_THRESHOLD_ARR[idx];
        min_thresh
            + (max_thresh - min_thresh) * (MAXQ as f32 - qindex as f32) / (MAXQ - MINQ) as f32
    }

    #[inline]
    pub(super) fn get_mv_err(cur_mv: MV, ref_mv: MV) -> i32 {
        let diff_row = (i32::from(cur_mv.row) - i32::from(ref_mv.row)) as i16;
        let diff_col = (i32::from(cur_mv.col) - i32::from(ref_mv.col)) as i16;
        let abs_row = i32::from(diff_row).wrapping_abs() as i16;
        let abs_col = i32::from(diff_col).wrapping_abs() as i16;
        i32::from(abs_row) + i32::from(abs_col)
    }

    #[inline]
    pub(super) fn is_inside_frame_border(
        mi_row: i32,
        mi_col: i32,
        row_offset: i32,
        col_offset: i32,
        num_mi_rows: i32,
        num_mi_cols: i32,
    ) -> bool {
        let r = mi_row + row_offset;
        let c = mi_col + col_offset;
        r >= 0 && r < num_mi_rows && c >= 0 && c < num_mi_cols
    }

    #[inline]
    pub(super) fn should_disable_ref_frame_mvs(
        accum_spatial_mvpred_err: u64,
        accum_best_err: u64,
        base_qindex: i32,
        speed: i32,
    ) -> bool {
        let threshold = get_thresh_based_on_q(base_qindex, speed);
        let mv_err_reduction = accum_spatial_mvpred_err.wrapping_sub(accum_best_err) as f32;
        mv_err_reduction <= threshold * accum_spatial_mvpred_err as f32
    }

    pub(super) fn update_tx_type_frame_probs(
        tx_type_used: &[[i32; 16]; 19],
        frame_probs: &mut [[i32; 16]; 19],
        new_probs_parallel: Option<&mut [[i32; 16]; 19]>,
    ) {
        let mut parallel_out = new_probs_parallel;
        for i in 0..TX_SIZES_ALL as usize {
            let sum: i32 = tx_type_used[i][..TX_TYPES as usize].iter().sum();
            let mut left = MAX_TX_TYPE_PROB;
            for j in (0..TX_TYPES as usize).rev() {
                let new_prob = if sum != 0 {
                    (i64::from(MAX_TX_TYPE_PROB) * i64::from(tx_type_used[i][j]) / i64::from(sum))
                        as i32
                } else if j != 0 {
                    0
                } else {
                    MAX_TX_TYPE_PROB
                };
                if let Some(ref mut par) = parallel_out {
                    par[i][j] = new_prob;
                } else {
                    let mut prob = (frame_probs[i][j] + new_prob) >> 1;
                    left -= prob;
                    if j == 0 {
                        prob += left;
                    }
                    frame_probs[i][j] = prob;
                }
            }
        }
    }

    pub(super) fn update_obmc_frame_probs(
        obmc_used: &[[i32; 2]; 22],
        frame_probs: &mut [i32; 22],
        new_probs_parallel: Option<&mut [i32; 22]>,
    ) {
        let mut parallel_out = new_probs_parallel;
        for i in 0..BLOCK_SIZES_ALL as usize {
            let sum = obmc_used[i][0] + obmc_used[i][1];
            let new_prob = if sum != 0 {
                128 * obmc_used[i][1] / sum
            } else {
                0
            };
            if let Some(ref mut par) = parallel_out {
                par[i] = new_prob;
            } else {
                frame_probs[i] = (frame_probs[i] + new_prob) >> 1;
            }
        }
    }

    pub(super) fn update_warped_frame_probs(
        warped_used: &[i32; 2],
        frame_prob: &mut i32,
        new_prob_parallel: Option<&mut i32>,
    ) {
        let sum = warped_used[0] + warped_used[1];
        let new_prob = if sum != 0 {
            128 * warped_used[1] / sum
        } else {
            0
        };
        if let Some(par) = new_prob_parallel {
            *par = new_prob;
        } else {
            *frame_prob = (*frame_prob + new_prob) >> 1;
        }
    }

    pub(super) fn update_switchable_interp_frame_probs(
        switchable_interp: &[[u32; 3]; 16],
        frame_probs: &mut [[i32; 3]; 16],
        new_probs_parallel: Option<&mut [[i32; 3]; 16]>,
    ) {
        let mut parallel_out = new_probs_parallel;
        let num_ctxs = (SWITCHABLE_FILTERS as usize + 1) * 4;
        for i in 0..num_ctxs {
            let mut sum = 0_u32;
            for j in 0..SWITCHABLE_FILTERS as usize {
                sum = sum.wrapping_add(switchable_interp[i][j]);
            }
            let mut left = 1536_i32;
            for j in (0..SWITCHABLE_FILTERS as usize).rev() {
                let new_prob = if sum != 0 {
                    1536_u32
                        .wrapping_mul(switchable_interp[i][j])
                        .wrapping_div(sum) as i32
                } else if j != 0 {
                    0
                } else {
                    1536
                };
                if let Some(ref mut par) = parallel_out {
                    par[i][j] = new_prob;
                } else {
                    let mut prob = (frame_probs[i][j] + new_prob) >> 1;
                    left -= prob;
                    if j == 0 {
                        prob += left;
                    }
                    frame_probs[i][j] = prob;
                }
            }
        }
    }

    #[inline]
    pub(super) fn clamp_seg_map(map: &mut [u8], last_active_segid: i32) {
        let cap = last_active_segid as u8;
        for entry in map {
            if i32::from(*entry) >= last_active_segid {
                *entry = cap;
            }
        }
    }

    #[inline]
    pub(super) fn compute_gradient_info_fallback_u8(
        src_row_fn: impl Fn(i32, i32) -> u8,
        sb_width: i32,
        sb_height: i32,
        mut write_grad: impl FnMut(usize, bool, u16, i8),
        hist_bin_fn: impl Fn(i32, i32) -> i32,
    ) {
        for r in 1..sb_height - 1 {
            for c in 1..sb_width - 1 {
                let dx = i32::from(src_row_fn(r - 1, c + 1))
                    + 2 * i32::from(src_row_fn(r, c + 1))
                    + i32::from(src_row_fn(r + 1, c + 1))
                    - (i32::from(src_row_fn(r - 1, c - 1))
                        + 2 * i32::from(src_row_fn(r, c - 1))
                        + i32::from(src_row_fn(r + 1, c - 1)));
                let dy = i32::from(src_row_fn(r + 1, c - 1))
                    + 2 * i32::from(src_row_fn(r + 1, c))
                    + i32::from(src_row_fn(r + 1, c + 1))
                    - (i32::from(src_row_fn(r - 1, c - 1))
                        + 2 * i32::from(src_row_fn(r - 1, c))
                        + i32::from(src_row_fn(r - 1, c + 1)));
                let bin = if dx != 0 { hist_bin_fn(dx, dy) } else { -1 } as i8;
                write_grad(
                    (r * sb_width + c) as usize,
                    dx == 0,
                    (dx.wrapping_abs() + dy.wrapping_abs()) as u16,
                    bin,
                );
            }
        }
    }

    #[inline]
    pub(super) fn compute_gradient_info_fallback_u16(
        src_row_fn: impl Fn(i32, i32) -> u16,
        sb_width: i32,
        sb_height: i32,
        mut write_grad: impl FnMut(usize, bool, u16, i8),
        hist_bin_fn: impl Fn(i32, i32) -> i32,
    ) {
        for r in 1..sb_height - 1 {
            for c in 1..sb_width - 1 {
                let dx = i32::from(src_row_fn(r - 1, c + 1))
                    + 2 * i32::from(src_row_fn(r, c + 1))
                    + i32::from(src_row_fn(r + 1, c + 1))
                    - (i32::from(src_row_fn(r - 1, c - 1))
                        + 2 * i32::from(src_row_fn(r, c - 1))
                        + i32::from(src_row_fn(r + 1, c - 1)));
                let dy = i32::from(src_row_fn(r + 1, c - 1))
                    + 2 * i32::from(src_row_fn(r + 1, c))
                    + i32::from(src_row_fn(r + 1, c + 1))
                    - (i32::from(src_row_fn(r - 1, c - 1))
                        + 2 * i32::from(src_row_fn(r - 1, c))
                        + i32::from(src_row_fn(r - 1, c + 1)));
                let bin = if dx != 0 { hist_bin_fn(dx, dy) } else { -1 } as i8;
                write_grad(
                    (r * sb_width + c) as usize,
                    dx == 0,
                    (dx.wrapping_abs() + dy.wrapping_abs()) as u16,
                    bin,
                );
            }
        }
    }
}

// SAFETY: `cm` (`(*cm).error` with active setjmp, `(*cm).seq_params`) and
// `token_info` must point to valid initialized structs.
#[inline]
unsafe fn alloc_token_info(cm: *mut AV1_COMMON, token_info: *mut TokenInfo, tokens_required: u32) {
    let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
    let sb_rows = ((*cm).mi_params.mi_rows + (1 << mib_size_log2) - 1) >> mib_size_log2;
    (*token_info).tokens_allocated = tokens_required;
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/tokenize.h",
        130,
        c"alloc_token_info"
    );
    let tile_tok = aom_calloc(
        tokens_required as usize,
        ::core::mem::size_of::<TokenExtra>(),
    ) as *mut TokenExtra;
    (*token_info).tile_tok[0][0] = tile_tok;
    if tile_tok.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tile_tok[0][0] at %s:%d\0" as *const u8
                    as *const c_char,
                b"upstream/aom/av1/encoder/tokenize.h\0" as *const u8 as *const c_char,
                130,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tile_tok[0][0]\0" as *const u8 as *const c_char,
            );
        }
    }
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/tokenize.h",
        135,
        c"alloc_token_info"
    );
    let tplist = aom_calloc(
        (sb_rows * 64 * 64) as usize,
        ::core::mem::size_of::<TokenList>(),
    ) as *mut TokenList;
    (*token_info).tplist[0][0] = tplist;
    if tplist.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tplist[0][0] at %s:%d\0" as *const u8
                    as *const c_char,
                b"upstream/aom/av1/encoder/tokenize.h\0" as *const u8 as *const c_char,
                135,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate token_info->tplist[0][0]\0" as *const u8 as *const c_char,
            );
        }
    }
}

// SAFETY: `x` must point to a valid `MACROBLOCK` with `pixel_gradient_info`
// allocated for `(plane + 1) * MAX_SB_SQUARE` elements and `plane[plane].src`
// covering the superblock's low-bitdepth samples.
#[inline]
unsafe fn lowbd_compute_gradient_info_sb(
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    plane: PLANE_TYPE,
) {
    let grad_info_sb = (*x)
        .pixel_gradient_info
        .offset((plane as i32 * MAX_SB_SQUARE) as isize);
    let src = (*x).plane[plane as usize].src.buf;
    let stride = (*x).plane[plane as usize].src.stride;
    let ss_x = (*x).e_mbd.plane[plane as usize].subsampling_x;
    let ss_y = (*x).e_mbd.plane[plane as usize].subsampling_y;
    let sb_height = i32::from(block_size_high[sb_size as usize]) >> ss_y;
    let sb_width = i32::from(block_size_wide[sb_size as usize]) >> ss_x;
    if sb_width >= 3 && sb_height >= 3 && stride >= sb_width {
        let sw = sb_width as usize;
        let sh = sb_height as usize;
        let st = stride as usize;
        let src_slice = ::core::slice::from_raw_parts(src, (sh - 1) * st + sw);
        let grad_slice = ::core::slice::from_raw_parts_mut(grad_info_sb.cast(), sh * sw);
        #[cfg(target_arch = "x86_64")]
        if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::compute_gradient_info_sb_u8_avx2(src_slice, st, sw, sh, grad_slice);
        } else {
            crate::fast_paths::compute_gradient_info_sb_u8(src_slice, st, sw, sh, grad_slice);
        }
        #[cfg(not(target_arch = "x86_64"))]
        crate::fast_paths::compute_gradient_info_sb_u8(src_slice, st, sw, sh, grad_slice);
        return;
    }
    core::compute_gradient_info_fallback_u8(
        |r, c| *src.offset((r * stride + c) as isize),
        sb_width,
        sb_height,
        |idx, is_dx_zero, abs_sum, hist_bin_idx| {
            let slot = grad_info_sb.add(idx);
            (*slot).is_dx_zero = is_dx_zero;
            (*slot).abs_dx_abs_dy_sum = abs_sum;
            (*slot).hist_bin_idx = hist_bin_idx;
        },
        |dx, dy| get_hist_bin_idx(dx, dy),
    );
}

// SAFETY: `x` must point to a valid `MACROBLOCK` with `pixel_gradient_info`
// allocated for `(plane + 1) * MAX_SB_SQUARE` elements and `plane[plane].src`
// holding a `CONVERT_TO_BYTEPTR`-encoded pointer to the superblock's 16-bit samples.
#[inline]
unsafe fn highbd_compute_gradient_info_sb(
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    plane: PLANE_TYPE,
) {
    let grad_info_sb = (*x)
        .pixel_gradient_info
        .offset((plane as i32 * MAX_SB_SQUARE) as isize);
    let src = CONVERT_TO_SHORTPTR((*x).plane[plane as usize].src.buf);
    let stride = (*x).plane[plane as usize].src.stride;
    let ss_x = (*x).e_mbd.plane[plane as usize].subsampling_x;
    let ss_y = (*x).e_mbd.plane[plane as usize].subsampling_y;
    let sb_height = i32::from(block_size_high[sb_size as usize]) >> ss_y;
    let sb_width = i32::from(block_size_wide[sb_size as usize]) >> ss_x;
    if sb_width >= 3 && sb_height >= 3 && stride >= sb_width {
        let sw = sb_width as usize;
        let sh = sb_height as usize;
        let st = stride as usize;
        let src_slice = ::core::slice::from_raw_parts(src, (sh - 1) * st + sw);
        let grad_slice = ::core::slice::from_raw_parts_mut(grad_info_sb.cast(), sh * sw);
        #[cfg(target_arch = "x86_64")]
        if crate::fast_paths::avx2_enabled() {
            crate::fast_paths::compute_gradient_info_sb_u16_avx2(src_slice, st, sw, sh, grad_slice);
        } else {
            crate::fast_paths::compute_gradient_info_sb_u16(src_slice, st, sw, sh, grad_slice);
        }
        #[cfg(not(target_arch = "x86_64"))]
        crate::fast_paths::compute_gradient_info_sb_u16(src_slice, st, sw, sh, grad_slice);
        return;
    }
    core::compute_gradient_info_fallback_u16(
        |r, c| *src.offset((r * stride + c) as isize),
        sb_width,
        sb_height,
        |idx, is_dx_zero, abs_sum, hist_bin_idx| {
            let slot = grad_info_sb.add(idx);
            (*slot).is_dx_zero = is_dx_zero;
            (*slot).abs_dx_abs_dy_sum = abs_sum;
            (*slot).hist_bin_idx = hist_bin_idx;
        },
        |dx, dy| get_hist_bin_idx(dx, dy),
    );
}

// SAFETY: `cpi`, `(*cpi).source`, and `x` must be valid for the superblock at `(mi_row, mi_col)`.
#[inline]
unsafe fn produce_gradients_for_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    (*x).is_sb_gradient_cached[PLANE_TYPE_Y as usize] = false;
    (*x).is_sb_gradient_cached[PLANE_TYPE_UV as usize] = false;
    if !is_gradient_caching_for_hog_enabled(cpi) {
        return;
    }
    let sf = &raw const (*cpi).sf;
    let num_planes = av1_num_planes(&raw const (*cpi).common);
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, sb_size);
    let is_hbd = is_cur_buf_hbd(&raw const (*x).e_mbd) != 0;
    if (*sf).intra_sf.intra_pruning_with_hog != 0 {
        if is_hbd {
            highbd_compute_gradient_info_sb(x, sb_size, PLANE_TYPE_Y as PLANE_TYPE);
        } else {
            lowbd_compute_gradient_info_sb(x, sb_size, PLANE_TYPE_Y as PLANE_TYPE);
        }
        (*x).is_sb_gradient_cached[PLANE_TYPE_Y as usize] = true;
    }
    if (*sf).intra_sf.chroma_intra_pruning_with_hog != 0 && num_planes > 1 {
        if is_hbd {
            highbd_compute_gradient_info_sb(x, sb_size, PLANE_TYPE_UV as PLANE_TYPE);
        } else {
            lowbd_compute_gradient_info_sb(x, sb_size, PLANE_TYPE_UV as PLANE_TYPE);
        }
        (*x).is_sb_gradient_cached[PLANE_TYPE_UV as usize] = true;
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, `sb_enc`, `x`, and `sf` must be valid initialized structs.
#[inline]
unsafe fn set_max_min_partition_size(
    sb_enc: *mut SuperBlockEnc,
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sf: *const SPEED_FEATURES,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    let cm = &raw const (*cpi).common;
    let (max_p, min_p) = core::initial_max_min_partition_size(
        (*sf).part_sf.default_max_partition_size,
        (*sf).part_sf.default_min_partition_size,
        (*cpi).oxcf.part_cfg.max_partition_size as i32,
        (*cpi).oxcf.part_cfg.min_partition_size as i32,
        (*(*cm).seq_params).sb_size,
    );
    (*sb_enc).max_partition_size = max_p;
    (*sb_enc).min_partition_size = min_p;

    let gf_group = &raw const (*(*cpi).ppi).gf_group;
    c_assert!(
        !((*gf_group).size > 0) || ((*cpi).gf_frame_index as i32) < (*gf_group).size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/partition_strategy.h",
        189,
        c"use_auto_max_partition"
    );
    let update_type = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    if core::use_auto_max_partition(
        frame_is_intra_only(cm) != 0,
        (*cpi).use_screen_content_tools,
        (*sf).part_sf.auto_max_partition_based_on_simple_motion,
        sb_size,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        mi_row,
        mi_col,
        update_type,
    ) {
        let mut features = [0.0_f32; 13];
        av1_get_max_min_partition_features(cpi, x, mi_row, mi_col, features.as_mut_ptr());
        let predicted = av1_predict_max_partition(cpi, x, features.as_ptr());
        (*sb_enc).max_partition_size = core::clamp_predicted_max_partition(predicted, max_p, min_p);
    }
}

#[inline]
fn get_var_offs(use_hbd: i32, bd: i32) -> *const u8 {
    if use_hbd != 0 {
        c_assert!(
            bd == 8 || bd == 10 || bd == 12,
            c"bd == 8 || bd == 10 || bd == 12",
            c"upstream/aom/av1/encoder/encodeframe.c",
            159,
            c"get_var_offs"
        );
        let tbl: *const u16 = match bd {
            8 => AV1_HIGH_VAR_OFFS_8.as_ptr(),
            10 => AV1_HIGH_VAR_OFFS_10.as_ptr(),
            _ => AV1_HIGH_VAR_OFFS_12.as_ptr(),
        };
        return (tbl as usize >> 1) as *const u8;
    }
    c_assert!(
        bd == 8,
        c"bd == 8",
        c"upstream/aom/av1/encoder/encodeframe.c",
        171,
        c"get_var_offs"
    );
    AV1_VAR_OFFS.as_ptr()
}

// SAFETY: `x` must point to a valid, initialized `MACROBLOCK`.
pub unsafe extern "C-unwind" fn av1_init_rtc_counters(x: *mut MACROBLOCK) {
    av1_init_cyclic_refresh_counters(x);
    (*x).cnt_zeromv = 0;
    (*x).sb_col_scroll = 0;
    (*x).sb_row_scroll = 0;
}

// SAFETY: `cpi` and `x` must point to valid, initialized structs.
pub unsafe extern "C-unwind" fn av1_accumulate_rtc_counters(
    cpi: *mut AV1_COMP,
    x: *const MACROBLOCK,
) {
    if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        av1_accumulate_cyclic_refresh_counters((*cpi).cyclic_refresh, x);
    }
    (*cpi).rc.cnt_zeromv += (*x).cnt_zeromv;
    (*cpi).rc.num_col_blscroll_last_tl0 += (*x).sb_col_scroll;
    (*cpi).rc.num_row_blscroll_last_tl0 += (*x).sb_row_scroll;
}

// SAFETY: `cpi`, `(*cpi).ppi`, `xd`, and `ref_0` must be valid, with `(*ref_0).buf`
// readable for the `plane_bsize` block at `(*ref_0).stride` (and properly
// `CONVERT_TO_BYTEPTR`-encoded when `use_hbd != 0`).
pub unsafe extern "C-unwind" fn av1_get_perpixel_variance(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ref_0: *const buf_2d,
    bsize: BLOCK_SIZE,
    plane: i32,
    use_hbd: i32,
) -> u32 {
    let subsampling_x = (*xd).plane[plane as usize].subsampling_x;
    let subsampling_y = (*xd).plane[plane as usize].subsampling_y;
    let plane_bsize = get_plane_block_size(bsize, subsampling_x, subsampling_y);
    let mut sse = 0_u32;
    let var = (*(*cpi).ppi).fn_ptr[plane_bsize as usize]
        .vf
        .expect("non-null function pointer")(
        (*ref_0).buf,
        (*ref_0).stride,
        get_var_offs(use_hbd, (*xd).bd),
        0,
        &raw mut sse,
    );
    core::perpixel_variance_from_total(var, plane_bsize)
}

// SAFETY: `cpi`, `xd`, and `ref_0` must satisfy `av1_get_perpixel_variance`.
pub unsafe extern "C-unwind" fn av1_get_perpixel_variance_facade(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ref_0: *const buf_2d,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> u32 {
    let use_hbd = is_cur_buf_hbd(xd);
    av1_get_perpixel_variance(cpi, xd, ref_0, bsize, plane, use_hbd)
}

// SAFETY: `x` and `src` must point to valid initialized structs with plane
// buffers covering `(mi_row, mi_col)` for `bsize` and `num_planes`.
pub unsafe extern "C-unwind" fn av1_setup_src_planes(
    x: *mut MACROBLOCK,
    src: *const YV12_BUFFER_CONFIG,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
    bsize: BLOCK_SIZE,
) {
    (*x).e_mbd.cur_buf = src;
    for i in 0..num_planes.min(3) as usize {
        let is_uv = usize::from(i > 0);
        setup_pred_plane(
            &raw mut (*x).plane[i].src,
            bsize,
            (*src).c2rust_unnamed_4.buffers[i],
            (*src).c2rust_unnamed_1.crop_widths[is_uv],
            (*src).c2rust_unnamed_2.crop_heights[is_uv],
            (*src).c2rust_unnamed_3.strides[is_uv],
            mi_row,
            mi_col,
            ptr::null(),
            (*x).e_mbd.plane[i].subsampling_x,
            (*x).e_mbd.plane[i].subsampling_y,
        );
    }
}

// SAFETY: `cm` (`mi_params.mi_alloc`, `seq_params`) must be valid for the SB at `(mi_row, mi_col)`.
#[inline]
unsafe fn fill_sb_delta_lf(
    cm: *const AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    delta_qindex: i32,
    delta_lf_res: i32,
) {
    let mi_params = &raw const (*cm).mi_params;
    let delta_lf = core::compute_sb_delta_lf(delta_qindex, delta_lf_res);
    let frame_lf_count = if av1_num_planes(cm) > 1 {
        FRAME_LF_COUNT as usize
    } else {
        (FRAME_LF_COUNT - 2) as usize
    };
    let mib_size = (*(*cm).seq_params).mib_size;
    let rows = mib_size.min((*mi_params).mi_rows - mi_row);
    let cols = mib_size.min((*mi_params).mi_cols - mi_col);
    for j in 0..rows {
        for k in 0..cols {
            let grid_idx = get_mi_grid_idx(mi_params, mi_row + j, mi_col + k) as isize;
            let cell = (*mi_params).mi_alloc.offset(grid_idx);
            (*cell).delta_lf_from_base = delta_lf;
            for lf_id in 0..frame_lf_count {
                (*cell).delta_lf[lf_id] = delta_lf;
            }
        }
    }
}

// SAFETY: `cpi`, `td`, `x`, and `tile_info` must be valid initialized structs.
#[inline]
unsafe fn setup_delta_q_nonrd(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    x: *mut MACROBLOCK,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let cm = &raw mut (*cpi).common;
    let delta_q_info = &raw const (*cm).delta_q_info;
    c_assert!(
        (*delta_q_info).delta_q_present_flag != 0,
        c"delta_q_info->delta_q_present_flag",
        c"upstream/aom/av1/encoder/encodeframe.c",
        252,
        c"setup_delta_q_nonrd"
    );
    let sb_size = (*(*cm).seq_params).sb_size;
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, sb_size);
    let delta_q_res = (*delta_q_info).delta_q_res;
    let mut current_qindex = (*cm).quant_params.base_qindex;
    if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
        current_qindex = av1_get_sbq_variance_boost(cpi, x);
    }
    (*x).rdmult_cur_qindex = current_qindex;
    let xd = &raw mut (*x).e_mbd;
    current_qindex =
        av1_adjust_q_from_delta_q_res(delta_q_res, (*xd).current_base_qindex, current_qindex);
    (*x).delta_qindex = current_qindex - (*cm).quant_params.base_qindex;
    (*x).rdmult_delta_qindex = (*x).delta_qindex;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
    (**(*xd).mi).current_qindex = current_qindex;
    av1_init_plane_quantizers(cpi, x, i32::from((**(*xd).mi).segment_id()), 0);
    (*td).deltaq_used |= i32::from((*x).delta_qindex != 0);
}

// SAFETY: `cpi`, `td`, `x`, and `tile_info` must be valid initialized structs.
#[inline]
unsafe fn setup_delta_q(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    x: *mut MACROBLOCK,
    tile_info: *const TileInfo,
    mi_row: i32,
    mi_col: i32,
    num_planes: i32,
) {
    let cm = &raw mut (*cpi).common;
    let delta_q_info = &raw const (*cm).delta_q_info;
    let sb_size = (*(*cm).seq_params).sb_size;
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, sb_size);
    let delta_q_res = (*delta_q_info).delta_q_res;
    let mut current_qindex = (*cm).quant_params.base_qindex;
    let sb_index = core::sb_index_in_frame(
        mi_row,
        mi_col,
        (*cm).mi_params.mi_cols,
        (*(*cm).seq_params).mib_size_log2,
    );

    if (*cpi).use_ducky_encode != 0
        && (*cpi).ducky_encode_info.frame_info.qp_mode as i32
            == DUCKY_ENCODE_FRAME_MODE_QINDEX as i32
    {
        current_qindex = *(*cpi)
            .ducky_encode_info
            .frame_info
            .superblock_encode_qindex
            .offset(sb_index);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL as i32 {
        let energy_level = if DELTA_Q_PERCEPTUAL_MODULATION == 1 {
            av1_block_wavelet_energy_level(cpi, x, sb_size)
        } else {
            av1_log_block_var(cpi, x, sb_size)
        };
        (*x).sb_energy_level = energy_level;
        current_qindex = av1_compute_q_from_energy_level_deltaq_mode(cpi, energy_level);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
        && (*cpi).oxcf.algo_cfg.enable_tpl_model
    {
        current_qindex =
            av1_get_q_for_deltaq_objective(cpi, td, ptr::null_mut(), sb_size, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_PERCEPTUAL_AI as i32 {
        current_qindex = av1_get_sbq_perceptual_ai(cpi, sb_size, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_USER_RATING_BASED as i32 {
        current_qindex = av1_get_sbq_user_rating_based(cpi, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.enable_hdr_deltaq {
        current_qindex = av1_get_q_for_hdr(cpi, x, sb_size, mi_row, mi_col);
    } else if (*cpi).oxcf.q_cfg.deltaq_mode as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
        current_qindex = av1_get_sbq_variance_boost(cpi, x);
    }

    (*x).rdmult_cur_qindex = current_qindex;
    let xd = &raw mut (*x).e_mbd;
    let adjusted_qindex =
        av1_adjust_q_from_delta_q_res(delta_q_res, (*xd).current_base_qindex, current_qindex);
    if (*cpi).use_ducky_encode != 0 {
        c_assert!(
            adjusted_qindex == current_qindex,
            c"adjusted_qindex == current_qindex",
            c"upstream/aom/av1/encoder/encodeframe.c",
            366,
            c"setup_delta_q"
        );
    }
    current_qindex = adjusted_qindex;
    let base_q = (*cm).quant_params.base_qindex;
    let delta_q_present = (*delta_q_info).delta_q_present_flag != 0;
    (*x).delta_qindex = if delta_q_present {
        current_qindex - base_q
    } else {
        0
    };
    (*x).rdmult_delta_qindex = current_qindex - base_q;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
    (**(*xd).mi).current_qindex = if delta_q_present {
        current_qindex
    } else {
        base_q
    };
    av1_init_plane_quantizers(cpi, x, i32::from((**(*xd).mi).segment_id()), 0);
    (*td).deltaq_used |= i32::from((*x).delta_qindex != 0);

    if (*cpi).oxcf.tool_cfg.enable_deltalf_mode && delta_q_present {
        fill_sb_delta_lf(
            cm,
            mi_row,
            mi_col,
            (*x).delta_qindex,
            (*delta_q_info).delta_lf_res,
        );
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, `td`, and active TPL stats buffers must be valid.
unsafe fn init_ref_frame_space(cpi: *mut AV1_COMP, td: *mut ThreadData, mi_row: i32, mi_col: i32) {
    let cm = &raw const (*cpi).common;
    let ppi = (*cpi).ppi;
    let gf_group = &raw const (*ppi).gf_group;
    let x = &raw mut (*td).mb;
    let frame_idx = (*cpi).gf_frame_index as i32;
    let tpl_data = &raw mut (*ppi).tpl_data;
    (*x).tpl_keep_ref_frame = [0; 8];

    if av1_tpl_stats_ready(tpl_data, frame_idx) == 0
        || is_frame_tpl_eligible(gf_group, frame_idx as u8) == 0
        || (*cpi).oxcf.q_cfg.aq_mode as i32 != NO_AQ as i32
    {
        return;
    }
    if (*gf_group).update_type[frame_idx as usize] as i32 == OVERLAY_UPDATE as i32 {
        (*x).tpl_keep_ref_frame = [1; 8];
        return;
    }

    let tpl_frame = (*tpl_data).tpl_frame.offset(frame_idx as isize);
    let tpl_stats = (*tpl_frame).tpl_stats_ptr;
    (*x).tpl_keep_ref_frame = core::compute_tpl_keep_ref_frame(
        (*(*cm).seq_params).sb_size,
        mi_row,
        mi_col,
        (*cm).mi_params.mi_rows,
        (*cm).superres_upscaled_width,
        (*cm).superres_scale_denominator,
        (*tpl_frame).stride,
        (*tpl_data).tpl_stats_block_mis_log2,
        |pos| (*tpl_stats.offset(pos as isize)).pred_error,
    );
}

// SAFETY: `cpi`, `td`, `tile_data`, and `tp` must be valid for the SB at `(mi_row, mi_col)`.
#[inline]
unsafe fn encode_nonrd_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    seg_skip: i32,
) {
    let cm = &raw mut (*cpi).common;
    let x = &raw mut (*td).mb;
    let sf = &raw const (*cpi).sf;
    let tile_info = &raw const (*tile_data).tile_info;
    let mi = (*cm).mi_params.mi_grid_base.offset(get_mi_grid_idx(
        &raw const (*cm).mi_params,
        mi_row,
        mi_col,
    ) as isize);
    let sb_size = (*(*cm).seq_params).sb_size;
    let pc_root = (*td).pc_root;

    if (*cm).delta_q_info.delta_q_present_flag != 0 {
        setup_delta_q_nonrd(cpi, td, x, tile_info, mi_row, mi_col, av1_num_planes(cm));
    }

    let is_svc_key = (*(*cpi).ppi).use_svc != 0
        && (*(*cpi)
            .svc
            .layer_context
            .offset((*cpi).svc.temporal_layer_id as isize))
        .is_key_frame
            != 0;
    let use_fixed = (*sf).part_sf.partition_search_type as i32 == FIXED_PARTITION as i32
        || seg_skip != 0
        || ((*sf).rt_sf.use_fast_fixed_part != 0
            && (*x).sb_force_fixed_part == 1
            && frame_is_intra_only(cm) == 0
            && !is_svc_key);

    if use_fixed {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
        let choice = core::select_nonrd_fixed_bsize(
            (*sf).part_sf.fixed_partition_size,
            sb_size,
            (*sf).rt_sf.use_fast_fixed_part != 0,
            (*x).content_state_sb.source_sad_nonrd,
            (*sf).rt_sf.skip_encoding_non_reference_slide_change != 0,
            (*cpi).rc.high_source_sad != 0,
            (*(*cpi).ppi).rtc_ref.non_reference_frame != 0,
            seg_skip != 0,
        );
        if choice.force_zeromv_skip_for_sb {
            (*x).force_zeromv_skip_for_sb = 1;
        }
        if choice.force_color_check_block_level {
            (*x).force_color_check_block_level = 1;
        }
        av1_set_fixed_partitioning(cpi, tile_info, mi, mi_row, mi_col, choice.bsize);
    } else if (*sf).part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32 {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
        av1_choose_var_based_partitioning(cpi, tile_info, td, x, mi_row, mi_col);
    }

    c_assert!(
        (*sf).part_sf.partition_search_type as i32 == FIXED_PARTITION as i32
            || seg_skip != 0
            || (*sf).part_sf.partition_search_type as i32 == VAR_BASED_PARTITION as i32,
        c"sf->part_sf.partition_search_type == FIXED_PARTITION || seg_skip || sf->part_sf.partition_search_type == VAR_BASED_PARTITION",
        c"upstream/aom/av1/encoder/encodeframe.c",
        646,
        c"encode_nonrd_sb"
    );

    set_cb_offsets((&raw mut (*td).mb.cb_offset).cast(), 0, 0);
    if (*sf).rt_sf.skip_cdef_sb != 0 {
        let block64_in_sb = if sb_size as i32 == BLOCK_128X128 as i32 {
            2
        } else {
            1
        };
        let mi_stride = (*cm).mi_params.mi_stride;
        for r in 0..block64_in_sb {
            for c in 0..block64_in_sb {
                let idx_in_sb = r * MI_SIZE_64X64 * mi_stride + c * MI_SIZE_64X64;
                let cell = *mi.offset(idx_in_sb as isize);
                if !cell.is_null() {
                    (*cell).set_cdef_strength(1);
                }
            }
        }
    }
    av1_nonrd_use_partition(cpi, td, tile_data, mi, tp, mi_row, mi_col, sb_size, pc_root);
}

// SAFETY: `cpi`, `td`, `tile_data`, `sms_root`, and `rd_cost` must be valid.
#[inline]
unsafe fn init_encode_rd_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *const TileDataEnc,
    sms_root: *mut SIMPLE_MOTION_DATA_TREE,
    rd_cost: *mut RD_STATS,
    mi_row: i32,
    mi_col: i32,
    gather_tpl_data: i32,
) {
    let cm = &raw const (*cpi).common;
    let tile_info = &raw const (*tile_data).tile_info;
    let x = &raw mut (*td).mb;
    let sf = &raw const (*cpi).sf;
    if core::should_use_simple_motion_search(
        (*sf).part_sf.simple_motion_search_split,
        (*sf).part_sf.simple_motion_search_prune_rect,
        (*sf).part_sf.simple_motion_search_early_term_none,
        (*sf).part_sf.ml_early_term_after_part_split_level,
        frame_is_intra_only(cm) != 0,
    ) {
        av1_init_simple_motion_search_mvs_for_sb(cpi, tile_info, x, sms_root, mi_row, mi_col);
    }
    if !(has_no_stats_stage(cpi) != 0
        && (*cpi).oxcf.mode as i32 == REALTIME as i32
        && (*cpi).oxcf.gf_cfg.lag_in_frames == 0)
    {
        init_ref_frame_space(cpi, td, mi_row, mi_col);
        (*x).sb_energy_level = 0;
        (*x).part_search_info.cnn_output_valid = 0;
        if gather_tpl_data != 0 && (*cpi).cb_delta_rdmult_enabled != 0 {
            let num_planes = av1_num_planes(cm);
            let sb_size = (*(*cm).seq_params).sb_size;
            setup_delta_q(cpi, td, x, tile_info, mi_row, mi_col, num_planes);
            av1_tpl_rdmult_setup_sb(cpi, x, sb_size, mi_row, mi_col);
        }
    }
    (*x).reuse_inter_pred = false;
    (*x).txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
    reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    ptr::write_bytes(&raw mut (*x).picked_ref_frames_mask, 0, 1);
    av1_invalid_rd_stats(rd_cost);
}

// SAFETY: `cpi`, `td`, `tile_data`, `sms_tree`, and `rd_cost` must be valid.
unsafe fn sb_qp_sweep_init_quantizers(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *const TileDataEnc,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    rd_cost: *mut RD_STATS,
    mi_row: i32,
    mi_col: i32,
    delta_qp_ofs: i32,
) {
    let cm = &raw const (*cpi).common;
    let x = &raw mut (*td).mb;
    let sb_size = (*(*cm).seq_params).sb_size;
    let tile_info = &raw const (*tile_data).tile_info;
    let delta_q_info = &raw const (*cm).delta_q_info;
    c_assert!(
        (*delta_q_info).delta_q_present_flag != 0,
        c"delta_q_info->delta_q_present_flag",
        c"upstream/aom/av1/encoder/encodeframe.c",
        741,
        c"sb_qp_sweep_init_quantizers"
    );
    let sf = &raw const (*cpi).sf;
    if core::should_use_simple_motion_search(
        (*sf).part_sf.simple_motion_search_split,
        (*sf).part_sf.simple_motion_search_prune_rect,
        (*sf).part_sf.simple_motion_search_early_term_none,
        (*sf).part_sf.ml_early_term_after_part_split_level,
        frame_is_intra_only(cm) != 0,
    ) {
        av1_init_simple_motion_search_mvs_for_sb(cpi, tile_info, x, sms_tree, mi_row, mi_col);
    }

    let xd = &raw mut (*x).e_mbd;
    let current_qindex = av1_adjust_q_from_delta_q_res(
        (*delta_q_info).delta_q_res,
        (*xd).current_base_qindex,
        (*x).rdmult_cur_qindex + delta_qp_ofs,
    );
    (*x).delta_qindex = current_qindex - (*cm).quant_params.base_qindex;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
    (**(*xd).mi).current_qindex = current_qindex;
    av1_init_plane_quantizers(cpi, x, i32::from((**(*xd).mi).segment_id()), 0);
    (*td).deltaq_used |= i32::from((*x).delta_qindex != 0);
    if (*cpi).oxcf.tool_cfg.enable_deltalf_mode {
        fill_sb_delta_lf(
            cm,
            mi_row,
            mi_col,
            (*x).delta_qindex,
            (*delta_q_info).delta_lf_res,
        );
    }
    (*x).reuse_inter_pred = false;
    (*x).txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
    reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
    ptr::write_bytes(&raw mut (*x).picked_ref_frames_mask, 0, 1);
    av1_invalid_rd_stats(rd_cost);
}

// SAFETY: `cpi`, `td`, `tile_data`, `tp`, `sms_tree`, and `sb_org_stats` must be valid.
unsafe fn sb_qp_sweep(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    sb_org_stats: *mut SB_FIRST_PASS_STATS,
) -> i32 {
    let cm = &raw mut (*cpi).common;
    let x = &raw mut (*td).mb;
    let mut rdc_winner = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let mut cur_rdc = rdc_winner;
    av1_invalid_rd_stats(&raw mut rdc_winner);

    let mut best_qindex = (*x).rdmult_delta_qindex;
    let (start, end) = core::sb_qp_sweep_range((*cm).current_frame.frame_type);
    let step = (*cm).delta_q_info.delta_q_res;
    let mut sweep_qp_delta = start;
    while sweep_qp_delta <= end {
        sb_qp_sweep_init_quantizers(
            cpi,
            td,
            tile_data,
            sms_tree,
            &raw mut cur_rdc,
            mi_row,
            mi_col,
            sweep_qp_delta,
        );
        let alloc_mi_idx = get_alloc_mi_idx(&raw const (*cm).mi_params, mi_row, mi_col) as isize;
        let backup_current_qindex = (*(*cm).mi_params.mi_alloc.offset(alloc_mi_idx)).current_qindex;
        av1_reset_mbmi(&raw mut (*cm).mi_params, bsize, mi_row, mi_col);
        av1_restore_sb_state(sb_org_stats, cpi, td, tile_data, mi_row, mi_col);
        (*(*cm).mi_params.mi_alloc.offset(alloc_mi_idx)).current_qindex = backup_current_qindex;

        (*td).pc_root = av1_alloc_pc_tree_node(bsize);
        if (*td).pc_root.is_null() {
            aom_internal_error(
                (*x).e_mbd.error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PC_TREE\0" as *const u8 as *const c_char,
            );
        }
        av1_rd_pick_partition(
            cpi,
            td,
            tile_data,
            tp,
            mi_row,
            mi_col,
            bsize,
            &raw mut cur_rdc,
            cur_rdc,
            (*td).pc_root,
            sms_tree,
            ptr::null_mut(),
            SB_DRY_PASS as SB_MULTI_PASS_MODE,
            ptr::null_mut(),
        );
        if core::should_update_qp_sweep_winner(
            rdc_winner.rdcost,
            cur_rdc.rdcost,
            sweep_qp_delta,
            best_qindex,
            (*x).rdmult_delta_qindex,
        ) {
            rdc_winner = cur_rdc;
            best_qindex = (*x).rdmult_delta_qindex + sweep_qp_delta;
        }
        sweep_qp_delta += step;
    }
    best_qindex
}

// SAFETY: `cpi`, `td`, `tile_data`, and `tp` must be valid for the SB at `(mi_row, mi_col)`.
#[inline]
unsafe fn encode_rd_sb(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    seg_skip: i32,
) {
    let cm = &raw mut (*cpi).common;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let sf = &raw const (*cpi).sf;
    let tile_info = &raw const (*tile_data).tile_info;
    let mi = (*cm).mi_params.mi_grid_base.offset(get_mi_grid_idx(
        &raw const (*cm).mi_params,
        mi_row,
        mi_col,
    ) as isize);
    let sb_size = (*(*cm).seq_params).sb_size;
    let num_planes = av1_num_planes(cm);
    let mut dummy_rate = 0;
    let mut dummy_dist = 0_i64;
    let mut dummy_rdc = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };
    let sms_root = (*td).sms_root;
    init_encode_rd_sb(
        cpi,
        td,
        tile_data,
        sms_root,
        &raw mut dummy_rdc,
        mi_row,
        mi_col,
        1,
    );

    let part_type = (*sf).part_sf.partition_search_type as i32;
    if part_type == VAR_BASED_PARTITION as i32
        || part_type == FIXED_PARTITION as i32
        || seg_skip != 0
    {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, sb_size);
        if part_type == VAR_BASED_PARTITION as i32 {
            av1_choose_var_based_partitioning(cpi, tile_info, td, x, mi_row, mi_col);
        } else {
            let bsize = if seg_skip != 0 {
                sb_size
            } else {
                (*sf).part_sf.fixed_partition_size
            };
            av1_set_fixed_partitioning(cpi, tile_info, mi, mi_row, mi_col, bsize);
        }
        (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
        if (*td).pc_root.is_null() {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate PC_TREE\0" as *const u8 as *const c_char,
            );
        }
        av1_rd_use_partition(
            cpi,
            td,
            tile_data,
            mi,
            tp,
            mi_row,
            mi_col,
            sb_size,
            &raw mut dummy_rate,
            &raw mut dummy_dist,
            1,
            (*td).pc_root,
        );
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            num_planes,
            0,
            0,
            (*sf).part_sf.partition_search_type,
        );
        (*td).pc_root = ptr::null_mut();
    } else {
        let sb_enc = &raw mut (*x).sb_enc;
        av1_get_tpl_stats_sb(cpi, sb_size, mi_row, mi_col, sb_enc);
        av1_reset_simple_motion_tree_partition(sms_root, sb_size);
        set_max_min_partition_size(sb_enc, cpi, x, sf, sb_size, mi_row, mi_col);

        let num_passes = if (*cpi).oxcf.unit_test_cfg.sb_multipass_unit_test != 0 {
            2
        } else {
            1
        };
        if (*cpi).oxcf.sb_qp_sweep != 0
            && !(has_no_stats_stage(cpi) != 0
                && (*cpi).oxcf.mode as i32 == REALTIME as i32
                && (*cpi).oxcf.gf_cfg.lag_in_frames == 0)
            && (*cm).delta_q_info.delta_q_present_flag != 0
        {
            c_assert!(
                (*(*xd).error_info).setjmp != 0,
                c"(x->e_mbd.error_info)->setjmp",
                c"upstream/aom/av1/encoder/encodeframe.c",
                948,
                c"encode_rd_sb"
            );
            let cache = aom_malloc(::core::mem::size_of::<SB_FIRST_PASS_STATS>())
                as *mut SB_FIRST_PASS_STATS;
            (*x).sb_stats_cache = cache;
            if cache.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_stats_cache at %s:%d\0" as *const u8
                            as *const c_char,
                        b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const c_char,
                        948,
                    );
                } else {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_stats_cache\0" as *const u8 as *const c_char,
                    );
                }
            }
            av1_backup_sb_state(cache, cpi, td, tile_data, mi_row, mi_col);
            c_assert!(
                (*x).rdmult_delta_qindex == (*x).delta_qindex,
                c"x->rdmult_delta_qindex == x->delta_qindex",
                c"upstream/aom/av1/encoder/encodeframe.c",
                951,
                c"encode_rd_sb"
            );
            let best_qp_diff = sb_qp_sweep(
                cpi, td, tile_data, tp, mi_row, mi_col, sb_size, sms_root, cache,
            ) - (*x).rdmult_delta_qindex;
            sb_qp_sweep_init_quantizers(
                cpi,
                td,
                tile_data,
                sms_root,
                &raw mut dummy_rdc,
                mi_row,
                mi_col,
                best_qp_diff,
            );
            let alloc_mi_idx =
                get_alloc_mi_idx(&raw const (*cm).mi_params, mi_row, mi_col) as isize;
            let backup_q = (*(*cm).mi_params.mi_alloc.offset(alloc_mi_idx)).current_qindex;
            av1_reset_mbmi(&raw mut (*cm).mi_params, sb_size, mi_row, mi_col);
            av1_restore_sb_state(cache, cpi, td, tile_data, mi_row, mi_col);
            (*(*cm).mi_params.mi_alloc.offset(alloc_mi_idx)).current_qindex = backup_q;
            aom_free(cache as *mut c_void);
            (*x).sb_stats_cache = ptr::null_mut();
        }

        if num_passes == 1 {
            (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
            if (*td).pc_root.is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const c_char,
                );
            }
            av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                sb_size,
                &raw mut dummy_rdc,
                dummy_rdc,
                (*td).pc_root,
                sms_root,
                ptr::null_mut(),
                SB_SINGLE_PASS as SB_MULTI_PASS_MODE,
                ptr::null_mut(),
            );
        } else {
            c_assert!(
                (*(*xd).error_info).setjmp != 0,
                c"(x->e_mbd.error_info)->setjmp",
                c"upstream/aom/av1/encoder/encodeframe.c",
                1004,
                c"encode_rd_sb"
            );
            let fp_stats = aom_malloc(::core::mem::size_of::<SB_FIRST_PASS_STATS>())
                as *mut SB_FIRST_PASS_STATS;
            (*x).sb_fp_stats = fp_stats;
            if fp_stats.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_fp_stats at %s:%d\0" as *const u8
                            as *const c_char,
                        b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const c_char,
                        1004,
                    );
                } else {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->mb.sb_fp_stats\0" as *const u8 as *const c_char,
                    );
                }
            }
            av1_backup_sb_state(fp_stats, cpi, td, tile_data, mi_row, mi_col);
            (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
            if (*td).pc_root.is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const c_char,
                );
            }
            av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                sb_size,
                &raw mut dummy_rdc,
                dummy_rdc,
                (*td).pc_root,
                sms_root,
                ptr::null_mut(),
                SB_DRY_PASS as SB_MULTI_PASS_MODE,
                ptr::null_mut(),
            );
            init_encode_rd_sb(
                cpi,
                td,
                tile_data,
                sms_root,
                &raw mut dummy_rdc,
                mi_row,
                mi_col,
                0,
            );
            av1_reset_mbmi(&raw mut (*cm).mi_params, sb_size, mi_row, mi_col);
            av1_reset_simple_motion_tree_partition(sms_root, sb_size);
            av1_restore_sb_state(fp_stats, cpi, td, tile_data, mi_row, mi_col);
            (*td).pc_root = av1_alloc_pc_tree_node(sb_size);
            if (*td).pc_root.is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const c_char,
                );
            }
            av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                sb_size,
                &raw mut dummy_rdc,
                dummy_rdc,
                (*td).pc_root,
                sms_root,
                ptr::null_mut(),
                SB_WET_PASS as SB_MULTI_PASS_MODE,
                ptr::null_mut(),
            );
            aom_free(fp_stats as *mut c_void);
            (*x).sb_fp_stats = ptr::null_mut();
        }
        (*sb_enc).tpl_data_count = 0;
    }

    if (*sf).inter_sf.inter_mode_rd_model_estimation == 1
        && (*cm).tiles.cols == 1
        && (*cm).tiles.rows == 1
    {
        av1_inter_mode_data_fit(tile_data, (*x).rdmult);
    }
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` with `src_sad_blk_64x64`
// either null or sized for the frame's 64x64 block grid.
#[inline]
unsafe fn get_sb_source_sad(cpi: *const AV1_COMP, mi_row: i32, mi_col: i32) -> u64 {
    if (*cpi).src_sad_blk_64x64.is_null() {
        return u64::MAX;
    }
    let cm = &raw const (*cpi).common;
    let sb_size = (*(*cm).seq_params).sb_size;
    let blk_64x64_in_mis = if sb_size as i32 == BLOCK_128X128 as i32 {
        (*(*cm).seq_params).mib_size >> 1
    } else {
        (*(*cm).seq_params).mib_size
    };
    let num_cols = ((*cm).mi_params.mi_cols + blk_64x64_in_mis - 1) / blk_64x64_in_mis;
    let num_rows = ((*cm).mi_params.mi_rows + blk_64x64_in_mis - 1) / blk_64x64_in_mis;
    let col_idx = mi_col / blk_64x64_in_mis;
    let row_idx = mi_row / blk_64x64_in_mis;
    if row_idx >= num_rows - 1 || col_idx >= num_cols - 1 {
        return u64::MAX;
    }
    let data = (*cpi)
        .src_sad_blk_64x64
        .offset((col_idx + row_idx * num_cols) as isize);
    if sb_size as i32 == BLOCK_128X128 as i32 {
        (*data)
            .wrapping_add(*data.offset(1))
            .wrapping_add(*data.offset(num_cols as isize))
            .wrapping_add(*data.offset((num_cols + 1) as isize))
    } else if sb_size as i32 == BLOCK_64X64 as i32 {
        *data
    } else {
        u64::MAX
    }
}

// SAFETY: `cpi`, `x`, and `tile_data` must be valid initialized structs.
#[inline]
unsafe fn grade_source_content_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    mi_col: i32,
) {
    let cm = &raw const (*cpi).common;
    let is_svc_key = (*(*cpi).ppi).use_svc != 0
        && (*(*cpi)
            .svc
            .layer_context
            .offset((*cpi).svc.temporal_layer_id as isize))
        .is_key_frame
            != 0;
    if (*cm).current_frame.frame_type as i32 == KEY_FRAME as i32 || is_svc_key {
        c_assert!(
            (*x).content_state_sb.source_sad_nonrd == kMedSad,
            c"x->content_state_sb.source_sad_nonrd == kMedSad",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1184,
            c"grade_source_content_sb"
        );
        c_assert!(
            (*x).content_state_sb.source_sad_rd == kMedSad,
            c"x->content_state_sb.source_sad_rd == kMedSad",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1185,
            c"grade_source_content_sb"
        );
        return;
    }

    let mut calc_src_content = false;
    if (*cpi).sf.rt_sf.source_metrics_sb_nonrd != 0 {
        if (*cpi).sf.rt_sf.check_scene_detection == 0 || (*cpi).rc.frame_source_sad > 0 {
            let curr_sb_sad = if (*cpi).svc.spatial_layer_id < (*cpi).svc.number_spatial_layers - 1
            {
                u64::MAX
            } else {
                get_sb_source_sad(cpi, mi_row, mi_col)
            };
            let dec = core::decide_calc_src_content(
                (*cpi).svc.spatial_layer_id,
                (*cpi).svc.number_spatial_layers,
                curr_sb_sad,
                (*cpi).oxcf.speed,
                (*cm).width,
                (*cm).height,
                (*(*cm).seq_params).sb_size,
                (*cpi).sf.rt_sf.increase_source_sad_thresh != 0,
            );
            calc_src_content = dec.calc_src_content;
            if let Some(v) = dec.set_source_sad_nonrd {
                (*x).content_state_sb.source_sad_nonrd = v;
            }
            if let Some(v) = dec.set_source_sad_rd {
                (*x).content_state_sb.source_sad_rd = v;
            }
        } else {
            (*x).content_state_sb.source_sad_nonrd = kZeroSad;
        }
    } else if (*cpi).sf.rt_sf.var_part_based_on_qidx >= 1 && (*cm).width * (*cm).height <= 352 * 288
    {
        if (*cpi).rc.frame_source_sad > 0 {
            calc_src_content = true;
        } else {
            (*x).content_state_sb.source_sad_rd = kZeroSad;
        }
    }

    if calc_src_content {
        av1_source_content_sb(cpi, x, tile_data, mi_row, mi_col);
    }
}

// SAFETY: `cpi`, `td`, `tile_data`, and `tp` must be valid for the tile row at `mi_row`;
// concurrent row-MT access is synchronized via `enc_row_mt` callbacks and mutex.
#[inline]
unsafe fn encode_sb_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mi_row: i32,
    tp: *mut *mut TokenExtra,
) {
    let cm = &raw const (*cpi).common;
    let tile_info = &raw const (*tile_data).tile_info;
    let mt_info = &raw mut (*cpi).mt_info;
    let enc_row_mt = &raw mut (*mt_info).enc_row_mt;
    let row_mt_sync = &raw mut (*tile_data).row_mt_sync;
    let row_mt_enabled = (*mt_info).row_mt_enabled;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let sb_cols_in_tile = av1_get_sb_cols_in_tile(cm, tile_info);
    let sb_size = (*(*cm).seq_params).sb_size;
    let mib_size = (*(*cm).seq_params).mib_size;
    let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
    let sb_row = (mi_row - (*tile_info).mi_row_start) >> mib_size_log2;
    let use_nonrd_mode = (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0;

    av1_zero_left_context(xd);
    if mi_row == (*tile_info).mi_row_start || row_mt_enabled {
        if (*cpi).cb_delta_rdmult_enabled != 0 {
            (*xd).current_base_qindex = (*cm).quant_params.base_qindex;
        }
        if (*cm).delta_q_info.delta_lf_present_flag != 0 {
            av1_reset_loop_filter_delta(xd, av1_num_planes(cm));
        }
    }
    core::reset_thresh_freq_fact(&mut (*x).thresh_freq_fact);

    let delay_wait = core::delay_wait_for_top_right_sb(
        (*cpi).oxcf.mode,
        (*cpi).sf.inter_sf.coeff_cost_upd_level,
        (*cpi).sf.inter_sf.mode_cost_upd_level,
        (*cpi).sf.intra_sf.dv_cost_upd_level,
        (*cpi).sf.inter_sf.mv_cost_upd_level,
    );

    let mut mi_col = (*tile_info).mi_col_start;
    let mut sb_col_in_tile = 0_i32;
    while mi_col < (*tile_info).mi_col_end {
        (*enc_row_mt)
            .sync_read_ptr
            .expect("non-null function pointer")(
            row_mt_sync, sb_row, sb_col_in_tile - delay_wait
        );
        if row_mt_enabled {
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*enc_row_mt).mutex_));
            let row_mt_exit = (*enc_row_mt).row_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*enc_row_mt).mutex_));
            if row_mt_exit {
                return;
            }
        }

        let update_cdf = (*tile_data).allow_update_cdf != 0 && row_mt_enabled;
        if update_cdf && (*tile_info).mi_row_start != mi_row {
            if (*tile_info).mi_col_start == mi_col {
                *(*xd).tile_ctx = *(*x).row_ctx;
            } else {
                let tr_col = if (*tile_info).mi_col_end > mi_col + mib_size {
                    sb_col_in_tile
                } else {
                    sb_col_in_tile - 1
                };
                av1_avg_cdf_symbols(
                    (*xd).tile_ctx,
                    (*x).row_ctx.offset(tr_col as isize),
                    AVG_CDF_WEIGHT_LEFT,
                    AVG_CDF_WEIGHT_TOP_RIGHT,
                );
            }
        }

        av1_set_cost_upd_freq(cpi, td, tile_info, mi_row, mi_col);
        (*x).color_sensitivity_sb = [0; 2];
        (*x).color_sensitivity_sb_g = [0; 2];
        (*x).color_sensitivity_sb_alt = [0; 2];
        (*x).color_sensitivity = [0; 2];
        (*x).content_state_sb.source_sad_nonrd = kMedSad;
        (*x).content_state_sb.source_sad_rd = kMedSad;
        (*x).content_state_sb.lighting_change = 0;
        (*x).content_state_sb.low_sumdiff = 0;
        (*x).force_zeromv_skip_for_sb = 0;
        (*x).sb_me_block = 0;
        (*x).sb_me_partition = 0;
        (*x).sb_me_mv.as_int = 0;
        (*x).sb_force_fixed_part = 1;
        (*x).color_palette_thresh = 64;
        (*x).force_color_check_block_level = 0;
        (*x).nonrd_prune_ref_frame_search = (*cpi).sf.rt_sf.nonrd_prune_ref_frame_search;
        if (*cpi).oxcf.mode as i32 == ALLINTRA as i32 {
            (*x).intra_sb_rdmult_modifier = 128;
        }
        (*xd).cur_frame_force_integer_mv = i32::from((*cm).features.cur_frame_force_integer_mv);
        (*x).source_variance = u32::MAX;
        (*x).cb_coef_buff = av1_get_cb_coeff_buffer(cpi, mi_row, mi_col);

        let seg = &raw const (*cm).seg;
        let mut seg_skip = 0;
        if (*seg).enabled != 0 {
            let map = if (*seg).update_map != 0 {
                (*cpi).enc_seg.map
            } else {
                (*cm).last_frame_seg_map
            };
            let segment_id = if !map.is_null() {
                get_segment_id(&raw const (*cm).mi_params, map, sb_size, mi_row, mi_col)
            } else {
                0
            };
            seg_skip = segfeature_active(seg, segment_id, SEG_LVL_SKIP as SEG_LVL_FEATURES);
        }

        produce_gradients_for_sb(cpi, x, sb_size, mi_row, mi_col);
        if is_src_var_for_4x4_sub_blocks_caching_enabled(cpi) {
            let mi_count = usize::from(mi_size_wide[sb_size as usize])
                * usize::from(mi_size_high[sb_size as usize]);
            let dst = ::core::slice::from_raw_parts_mut(
                (*x).src_var_info_of_4x4_sub_blocks
                    .cast::<MaybeUninit<Block4x4VarInfo>>(),
                mi_count,
            );
            core::init_src_var_info_4x4(dst, sb_size);
        }
        if seg_skip == 0 {
            grade_source_content_sb(cpi, x, tile_data, mi_row, mi_col);
        }
        if use_nonrd_mode {
            encode_nonrd_sb(cpi, td, tile_data, tp, mi_row, mi_col, seg_skip);
        } else {
            encode_rd_sb(cpi, td, tile_data, tp, mi_row, mi_col, seg_skip);
        }

        if update_cdf && (*tile_info).mi_row_end > mi_row + mib_size {
            if sb_cols_in_tile == 1 {
                *(*x).row_ctx = *(*xd).tile_ctx;
            } else if sb_col_in_tile >= 1 {
                *(*x).row_ctx.offset((sb_col_in_tile - 1) as isize) = *(*xd).tile_ctx;
            }
        }
        (*enc_row_mt)
            .sync_write_ptr
            .expect("non-null function pointer")(
            row_mt_sync,
            sb_row,
            sb_col_in_tile,
            sb_cols_in_tile,
        );
        mi_col += mib_size;
        sb_col_in_tile += 1;
    }
}

// SAFETY: `cpi` (`(*cpi).common.error` with active setjmp) must be valid.
pub unsafe extern "C-unwind" fn av1_alloc_tile_data(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    av1_row_mt_mem_dealloc(cpi);
    aom_free((*cpi).tile_data as *mut c_void);
    (*cpi).allocated_tiles = 0;
    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/encodeframe.c",
        1388,
        c"av1_alloc_tile_data"
    );
    let total_tiles = tile_cols * tile_rows;
    let tile_data = aom_memalign(
        32,
        (total_tiles as usize).wrapping_mul(::core::mem::size_of::<TileDataEnc>()),
    ) as *mut TileDataEnc;
    (*cpi).tile_data = tile_data;
    if tile_data.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->tile_data at %s:%d\0" as *const u8 as *const c_char,
                b"upstream/aom/av1/encoder/encodeframe.c\0" as *const u8 as *const c_char,
                1388,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate cpi->tile_data\0" as *const u8 as *const c_char,
            );
        }
    }
    (*cpi).allocated_tiles = total_tiles;
    for tile_index in 0..total_tiles as isize {
        let this_tile = tile_data.offset(tile_index);
        ptr::write_bytes(&raw mut (*this_tile).row_mt_sync, 0, 1);
        (*this_tile).row_ctx = ptr::null_mut();
    }
}

// SAFETY: `cpi`, `(*cpi).tile_data` (sized for `tiles.cols * tiles.rows`),
// `(*cpi).common.fc`, and `(*cpi).common.seq_params` must be valid.
pub unsafe extern "C-unwind" fn av1_init_tile_data(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let token_info = &raw mut (*cpi).token_info;
    let mut pre_tok = (*token_info).tile_tok[0][0];
    let mut tplist = (*token_info).tplist[0][0];
    let mut tile_tok = 0_u32;
    let mut tplist_count = 0_i32;

    if is_stat_generation_stage(cpi) == 0 && (*cm).features.allow_screen_content_tools {
        let tokens_required = core::get_token_alloc(
            (*cm).mi_params.mb_rows,
            (*cm).mi_params.mb_cols,
            MAX_SB_SIZE_LOG2,
            num_planes,
        );
        if tokens_required > (*token_info).tokens_allocated {
            free_token_info(token_info);
            alloc_token_info(cm, token_info, tokens_required);
            pre_tok = (*token_info).tile_tok[0][0];
            tplist = (*token_info).tplist[0][0];
        }
    }

    let delay_wait = core::delay_wait_for_top_right_sb(
        (*cpi).oxcf.mode,
        (*cpi).sf.inter_sf.coeff_cost_upd_level,
        (*cpi).sf.inter_sf.mode_cost_upd_level,
        (*cpi).sf.intra_sf.dv_cost_upd_level,
        (*cpi).sf.inter_sf.mv_cost_upd_level,
    );
    let allow_cdf =
        (*cm).tiles.large_scale == 0 && !(*cm).features.disable_cdf_update && delay_wait == 0;
    let sb_size_log2 = (*(*cm).seq_params).mib_size_log2 + MI_SIZE_LOG2;

    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let tile_data = (*cpi)
                .tile_data
                .offset((tile_row * tile_cols + tile_col) as isize);
            let tile_info = &raw mut (*tile_data).tile_info;
            av1_tile_init(tile_info, cm, tile_row, tile_col);
            (*tile_data).firstpass_top_mv = kZeroMv;
            (*tile_data).abs_sum_level = 0;
            if is_token_info_allocated(token_info) {
                let next_tok = pre_tok.offset(tile_tok as isize);
                (*token_info).tile_tok[tile_row as usize][tile_col as usize] = next_tok;
                pre_tok = next_tok;
                tile_tok = core::allocated_tokens(
                    (*tile_info).mi_row_start,
                    (*tile_info).mi_row_end,
                    (*tile_info).mi_col_start,
                    (*tile_info).mi_col_end,
                    sb_size_log2,
                    num_planes,
                );
                let next_tplist = tplist.offset(tplist_count as isize);
                (*token_info).tplist[tile_row as usize][tile_col as usize] = next_tplist;
                tplist = next_tplist;
                tplist_count = av1_get_sb_rows_in_tile(cm, tile_info);
            }
            (*tile_data).allow_update_cdf = u8::from(allow_cdf);
            (*tile_data).tctx = *(*cm).fc;
        }
    }
}

// SAFETY: `cpi`, `td`, and tile `(tile_row, tile_col)` must be valid for `mi_row`.
pub unsafe extern "C-unwind" fn av1_encode_sb_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_row: i32,
    tile_col: i32,
    mi_row: i32,
) {
    let cm = &raw const (*cpi).common;
    let tile_cols = (*cm).tiles.cols;
    let this_tile = (*cpi)
        .tile_data
        .offset((tile_row * tile_cols + tile_col) as isize);
    let tile_info = &raw const (*this_tile).tile_info;
    let token_info = &raw const (*cpi).token_info;
    let mut tok = ptr::null_mut();

    if is_token_info_allocated(token_info) {
        let num_planes = av1_num_planes(cm);
        let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
        let tplist = (*token_info).tplist[tile_row as usize][tile_col as usize];
        let sb_row_in_tile = (mi_row - (*tile_info).mi_row_start) >> mib_size_log2;
        let tok_off = core::sb_row_token_offset(
            mi_row,
            (*tile_info).mi_row_start,
            (*tile_info).mi_col_start,
            (*tile_info).mi_col_end,
            mib_size_log2 + MI_SIZE_LOG2,
            num_planes,
        );
        tok = (*token_info).tile_tok[tile_row as usize][tile_col as usize].offset(tok_off);
        c_assert!(
            !tplist.is_null(),
            c"tplist != NULL",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1476,
            c"get_token_start"
        );
        (*tplist.offset(sb_row_in_tile as isize)).start = tok;
    }

    encode_sb_row(cpi, td, this_tile, mi_row, &raw mut tok);

    if is_token_info_allocated(token_info) {
        let num_planes = av1_num_planes(cm);
        let mib_size_log2 = (*(*cm).seq_params).mib_size_log2;
        let tplist = (*token_info).tplist[tile_row as usize][tile_col as usize];
        let sb_row_in_tile = (mi_row - (*tile_info).mi_row_start) >> mib_size_log2;
        let entry = tplist.offset(sb_row_in_tile as isize);
        let count = tok.offset_from((*entry).start) as u32;
        (*entry).count = count;
        let tile_mb_cols = ((*tile_info).mi_col_end - (*tile_info).mi_col_start + 2) >> 2;
        let num_mb_rows_in_sb = ((1 << (mib_size_log2 + MI_SIZE_LOG2)) + 8) >> 4;
        c_assert!(
            count <= core::get_token_alloc(num_mb_rows_in_sb, tile_mb_cols, mib_size_log2 + 2, num_planes),
            c"(unsigned int)(tok - tplist[sb_row_in_tile].start) <= get_token_alloc(num_mb_rows_in_sb, tile_mb_cols, cm->seq_params->mib_size_log2 + MI_SIZE_LOG2, num_planes)",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1503,
            c"populate_token_count"
        );
    }
}

// SAFETY: `cpi`, `td`, and tile `(tile_row, tile_col)` must be valid.
pub unsafe extern "C-unwind" fn av1_encode_tile(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_row: i32,
    tile_col: i32,
) {
    let cm = &raw mut (*cpi).common;
    let this_tile = (*cpi)
        .tile_data
        .offset((tile_row * (*cm).tiles.cols + tile_col) as isize);
    let tile_info = &raw const (*this_tile).tile_info;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
        av1_inter_mode_data_init(this_tile);
    }
    av1_zero_above_context(
        cm,
        &raw mut (*td).mb.e_mbd,
        (*tile_info).mi_col_start,
        (*tile_info).mi_col_end,
        tile_row,
    );
    av1_init_above_context(
        &raw mut (*cm).above_contexts,
        av1_num_planes(cm),
        tile_row,
        &raw mut (*td).mb.e_mbd,
    );
    if (*cpi).oxcf.intra_mode_cfg.enable_cfl_intra {
        cfl_init(&raw mut (*td).mb.e_mbd.cfl, (*cm).seq_params);
    }
    if !(*td).mb.txfm_search_info.mb_rd_record.is_null() {
        av1_crc32c_calculator_init(
            &raw mut (*(*td).mb.txfm_search_info.mb_rd_record).crc_calculator,
        );
    }
    let mib_size = (*(*cm).seq_params).mib_size;
    let mut mi_row = (*tile_info).mi_row_start;
    while mi_row < (*tile_info).mi_row_end {
        av1_encode_sb_row(cpi, td, tile_row, tile_col, mi_row);
        mi_row += mib_size;
    }
    (*this_tile).abs_sum_level = (*td).abs_sum_level;
}

// SAFETY: `cpi` and its tile/thread buffers must be valid for single-threaded tile encoding.
#[inline]
unsafe fn encode_tiles(cpi: *mut AV1_COMP) {
    let cm = &raw const (*cpi).common;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    let mb = &raw mut (*cpi).td.mb;
    c_assert!(
        !(*cpi).tile_data.is_null() || (*cpi).allocated_tiles == 0,
        c"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)",
        c"upstream/aom/av1/encoder/encodeframe.c",
        1577,
        c"encode_tiles"
    );
    if (*cpi).allocated_tiles != tile_cols * tile_rows {
        av1_alloc_tile_data(cpi);
    }
    av1_init_tile_data(cpi);
    av1_alloc_mb_data(cpi, mb as *mut macroblock);

    for tile_row in 0..tile_rows {
        for tile_col in 0..tile_cols {
            let this_tile = (*cpi)
                .tile_data
                .offset((tile_row * tile_cols + tile_col) as isize);
            (*cpi).td.intrabc_used = 0;
            (*cpi).td.deltaq_used = 0;
            (*cpi).td.abs_sum_level = 0;
            (*cpi).td.rd_counts.seg_tmp_pred_cost = [0; 2];
            (*cpi).td.mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
            (*cpi).td.mb.tile_pb_ctx = &raw mut (*this_tile).tctx;
            av1_init_rtc_counters(&raw mut (*cpi).td.mb);
            (*cpi).td.mb.palette_pixels = 0;
            av1_encode_tile(cpi, &raw mut (*cpi).td, tile_row, tile_col);
            if frame_is_intra_only(&raw const (*cpi).common) == 0 {
                av1_accumulate_rtc_counters(cpi, &raw const (*cpi).td.mb);
            }
            (*cpi).palette_pixel_num += (*cpi).td.mb.palette_pixels;
            (*cpi).intrabc_used |= (*cpi).td.intrabc_used;
            (*cpi).deltaq_used |= (*cpi).td.deltaq_used;
        }
    }
    av1_dealloc_mb_data(mb as *mut macroblock, av1_num_planes(cm));
}

// SAFETY: `cpi` and its active reference frame buffers must be valid.
unsafe fn check_skip_mode_enabled(cpi: *mut AV1_COMP) -> i32 {
    let cm = &raw mut (*cpi).common;
    av1_setup_skip_mode_allowed(cm);
    let skip_info = &raw const (*cm).current_frame.skip_mode_info;
    if (*skip_info).skip_mode_allowed == 0 {
        return 0;
    }
    let rf0 = LAST_FRAME as i32 + (*skip_info).ref_frame_idx_0;
    let rf1 = LAST_FRAME as i32 + (*skip_info).ref_frame_idx_1;
    let buf_0 = get_ref_frame_buf(cm, rf0 as MV_REFERENCE_FRAME);
    let buf_1 = get_ref_frame_buf(cm, rf1 as MV_REFERENCE_FRAME);
    c_assert!(
        !buf_0.is_null() && !buf_1.is_null(),
        c"buf_0 != NULL && buf_1 != NULL",
        c"upstream/aom/av1/encoder/encodeframe.c",
        1664,
        c"get_skip_mode_ref_offsets"
    );
    let cur_offset = (*cm).current_frame.order_hint as i32;
    let ohi = &raw const (*(*cm).seq_params).order_hint_info;
    let cur_to_ref0 = get_relative_dist(ohi, cur_offset, (*buf_0).order_hint as i32);
    let cur_to_ref1 = get_relative_dist(ohi, cur_offset, (*buf_1).order_hint as i32);
    core::check_skip_mode_conditions(
        cur_to_ref0,
        cur_to_ref1,
        (*cpi).all_one_sided_refs,
        (*cpi).oxcf.gf_cfg.lag_in_frames,
        (*cpi).ref_frame_flags,
        rf0,
        rf1,
    )
}

// SAFETY: `cpi`, `(*cpi).ppi`, and active TPL/MV buffers must be valid.
unsafe fn check_to_disable_ref_frame_mvs(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    if !(*cm).features.allow_ref_frame_mvs || (*cpi).sf.hl_sf.ref_frame_mvs_lvl != 1 {
        return;
    }
    let tpl_idx = (*cpi).gf_frame_index as i32;
    let tpl_data = &raw mut (*(*cpi).ppi).tpl_data;
    if av1_tpl_stats_ready(tpl_data, tpl_idx) == 0 {
        return;
    }
    let tpl_subpel_precision = (*cpi).sf.tpl_sf.subpel_force_stop;
    let allow_hp = i32::from(
        tpl_subpel_precision as i32 == EIGHTH_PEL as i32 && (*cm).features.allow_high_precision_mv,
    );
    let is_integer = i32::from(
        tpl_subpel_precision as i32 == FULL_PEL as i32 || (*cm).features.cur_frame_force_integer_mv,
    );

    let tpl_frame = (*tpl_data).tpl_frame.offset(tpl_idx as isize);
    let tpl_ptr = (*tpl_frame).tpl_stats_ptr;
    let block_mis_log2 = (*tpl_data).tpl_stats_block_mis_log2;
    let step = 1_i32 << i32::from(block_mis_log2);
    let num_mi_rows = (*tpl_frame).mi_rows;
    let num_mi_cols = (*tpl_frame).mi_cols;
    let tpl_stride = (*tpl_frame).stride;
    let spatial_offsets = [
        [-step, 0],
        [0, -step],
        [-step, step],
        [-step, -step],
        [-2 * step, 0],
        [0, -2 * step],
        [-3 * step, 0],
        [0, -3 * step],
    ];
    let temporal_offsets = [[0, 0], [0, 2], [2, 0], [2, 2], [4, -2], [4, 4], [2, 4]];

    let mut accum_spatial_mvpred_err = 0_u64;
    let mut accum_best_err = 0_u64;
    let mut mi_row = 0;
    while mi_row < num_mi_rows {
        let mut mi_col = 0;
        while mi_col < num_mi_cols {
            let tpl_stats_ptr =
                tpl_ptr
                    .offset(av1_tpl_ptr_pos(mi_row, mi_col, tpl_stride, block_mis_log2) as isize);
            let ref_idx = i32::from((*tpl_stats_ptr).ref_frame_index[0]);
            if ref_idx != NONE_FRAME as i32 {
                let mut cur_mv = (*tpl_stats_ptr).mv[ref_idx as usize];
                lower_mv_precision(&raw mut cur_mv.as_mv, allow_hp, is_integer);

                // Spatial MV prediction error.
                let mut spatial_err = i32::MAX;
                for [row_off, col_off] in spatial_offsets {
                    if core::is_inside_frame_border(
                        mi_row,
                        mi_col,
                        row_off,
                        col_off,
                        num_mi_rows,
                        num_mi_cols,
                    ) {
                        let nb = tpl_ptr.offset(av1_tpl_ptr_pos(
                            mi_row + row_off,
                            mi_col + col_off,
                            tpl_stride,
                            block_mis_log2,
                        ) as isize);
                        let mut this_refmv = (*nb).mv[ref_idx as usize];
                        lower_mv_precision(&raw mut this_refmv.as_mv, allow_hp, is_integer);
                        spatial_err =
                            spatial_err.min(core::get_mv_err(cur_mv.as_mv, this_refmv.as_mv));
                    }
                }
                let gm_slot = (ref_idx + LAST_FRAME as i32) as usize;
                let gm_mv = if (*cm).global_motion[gm_slot].wmtype as i32 > TRANSLATION as i32 {
                    let bsize = convert_length_to_bsize(i32::from((*tpl_data).tpl_bsize_1d));
                    gm_get_motion_vector(
                        &raw const (*cm).global_motion[gm_slot],
                        allow_hp,
                        bsize,
                        mi_col,
                        mi_row,
                        is_integer,
                    )
                } else {
                    int_mv { as_int: 0 }
                };
                spatial_err = spatial_err.min(core::get_mv_err(cur_mv.as_mv, gm_mv.as_mv));

                // Temporal MV prediction error.
                let mut temporal_err = i32::MAX;
                let ref_buf = get_ref_frame_buf(cm, gm_slot as MV_REFERENCE_FRAME);
                if !ref_buf.is_null() {
                    let cur_to_ref_dist = get_relative_dist(
                        &raw const (*(*cm).seq_params).order_hint_info,
                        (*(*cm).cur_frame).order_hint as i32,
                        (*ref_buf).order_hint as i32,
                    );
                    let half_stride = (*cm).mi_params.mi_stride >> 1;
                    for [row_off, col_off] in temporal_offsets {
                        if core::is_inside_frame_border(
                            mi_row,
                            mi_col,
                            row_off,
                            col_off,
                            num_mi_rows,
                            num_mi_cols,
                        ) {
                            let ref_mvs = (*cm)
                                .tpl_mvs
                                .offset((((mi_row + row_off) >> 1) * half_stride) as isize)
                                .offset(((mi_col + col_off) >> 1) as isize);
                            if (*ref_mvs).mfmv0.as_int != INVALID_MV as u32 {
                                let mut this_refmv = int_mv { as_int: 0 };
                                av1_get_mv_projection(
                                    &raw mut this_refmv.as_mv,
                                    (*ref_mvs).mfmv0.as_mv,
                                    cur_to_ref_dist,
                                    i32::from((*ref_mvs).ref_frame_offset),
                                );
                                lower_mv_precision(&raw mut this_refmv.as_mv, allow_hp, is_integer);
                                temporal_err = temporal_err
                                    .min(core::get_mv_err(cur_mv.as_mv, this_refmv.as_mv));
                            }
                        }
                    }
                }

                let cur_best_err = spatial_err.min(temporal_err);
                accum_spatial_mvpred_err =
                    accum_spatial_mvpred_err.wrapping_add(spatial_err as u64);
                accum_best_err = accum_best_err.wrapping_add(cur_best_err as u64);
            }
            mi_col += step;
        }
        mi_row += step;
    }

    if core::should_disable_ref_frame_mvs(
        accum_spatial_mvpred_err,
        accum_best_err,
        (*cm).quant_params.base_qindex,
        (*cpi).oxcf.speed,
    ) {
        (*cm).features.allow_ref_frame_mvs = false;
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*cpi).source`, and all frame/thread buffers
// must be valid for encoding the current frame.
#[inline]
unsafe fn encode_frame_internal(cpi: *mut AV1_COMP) {
    let td = &raw mut (*cpi).td;
    let x = &raw mut (*td).mb;
    let cm = &raw mut (*cpi).common;
    let ppi = (*cpi).ppi;
    let mi_params = &raw mut (*cm).mi_params;
    let features = &raw mut (*cm).features;
    let xd = &raw mut (*x).e_mbd;
    let rdc = &raw mut (*td).rd_counts;
    let frame_probs = &raw mut (*ppi).frame_probs;
    let intrabc_hash_info = &raw mut (*x).intrabc_hash_info;
    let mt_info = &raw mut (*cpi).mt_info;
    let enc_row_mt = &raw mut (*mt_info).enc_row_mt;
    let oxcf = &raw const (*cpi).oxcf;
    let deltaq_mode = (*oxcf).q_cfg.deltaq_mode;

    if (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
        (*mi_params).setup_mi.expect("non-null function pointer")(mi_params);
    }
    set_mi_offsets(mi_params, xd, 0, 0);
    ptr::write_bytes((*td).counts, 0, 1);
    (*rdc).tx_type_used = [[0; 16]; 19];
    (*rdc).obmc_used = [[0; 2]; 22];
    (*rdc).warped_used = [0; 2];
    (*rdc).seg_tmp_pred_cost = [0; 2];
    (*cpi).intrabc_used = 0;

    if av1_superres_scaled(cm) != 0 {
        (*features).allow_intrabc = false;
    }
    (*features).allow_intrabc &= (*oxcf).kf_cfg.enable_intrabc;
    if (*features).allow_warped_motion && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0 {
        let update_type =
            get_frame_update_type(&raw const (*ppi).gf_group, (*cpi).gf_frame_index as i32);
        if (*frame_probs).warped_probs[update_type as usize]
            < (*cpi).sf.inter_sf.prune_warped_prob_thresh
        {
            (*features).allow_warped_motion = false;
        }
    }

    let mut hash_table_created = false;
    if is_stat_generation_stage(cpi) == 0
        && av1_use_hash_me(cpi) != 0
        && ((*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 || (*cpi).sf.rt_sf.rt_use_intrabc != 0)
    {
        let pic_width = (*(*cpi).source)
            .c2rust_unnamed_1
            .c2rust_unnamed
            .y_crop_width;
        let pic_height = (*(*cpi).source)
            .c2rust_unnamed_2
            .c2rust_unnamed
            .y_crop_height;
        let mut block_hash_values = [ptr::null_mut::<u32>(); 2];
        let mut error = false;
        for slot in &mut block_hash_values {
            let buf = aom_malloc(
                ::core::mem::size_of::<u32>()
                    .wrapping_mul(pic_width as usize)
                    .wrapping_mul(pic_height as usize),
            ) as *mut u32;
            *slot = buf;
            if buf.is_null() {
                error = true;
                break;
            }
        }
        av1_hash_table_init(intrabc_hash_info);
        if error || !av1_hash_table_create(&raw mut (*intrabc_hash_info).intrabc_hash_table) {
            for buf in block_hash_values {
                aom_free(buf as *mut c_void);
            }
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error allocating intrabc_hash_table and buffers\0" as *const u8 as *const c_char,
            );
        }
        hash_table_created = true;
        av1_generate_block_2x2_hash_value((*cpi).source, block_hash_values[0]);
        let min_alloc_size = i32::from(block_size_wide[(*mi_params).mi_alloc_bsize as usize]);
        let mut max_sb_size = 1_i32 << ((*(*cm).seq_params).mib_size_log2 + MI_SIZE_LOG2);
        if (*cpi).sf.mv_sf.hash_max_8x8_intrabc_blocks != 0 {
            max_sb_size = max_sb_size.min(8);
        }
        let mut src_idx = 0_usize;
        let mut size = 4_i32;
        while size <= max_sb_size {
            let dst_idx = 1 - src_idx;
            av1_generate_block_hash_value(
                intrabc_hash_info,
                (*cpi).source,
                size,
                block_hash_values[src_idx],
                block_hash_values[dst_idx],
            );
            if size >= min_alloc_size
                && !av1_add_to_hash_map_by_row_with_precal_data(
                    &raw mut (*intrabc_hash_info).intrabc_hash_table,
                    block_hash_values[dst_idx],
                    pic_width,
                    pic_height,
                    size,
                )
            {
                error = true;
                break;
            }
            size *= 2;
            src_idx = dst_idx;
        }
        for buf in block_hash_values {
            aom_free(buf as *mut c_void);
        }
        if error {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Error adding data to intrabc_hash_table\0" as *const u8 as *const c_char,
            );
        }
    }

    let quant_params = &raw const (*cm).quant_params;
    let zero_deltas = (*quant_params).y_dc_delta_q == 0
        && (*quant_params).u_dc_delta_q == 0
        && (*quant_params).u_ac_delta_q == 0
        && (*quant_params).v_dc_delta_q == 0
        && (*quant_params).v_ac_delta_q == 0;
    for i in 0..MAX_SEGMENTS {
        let qindex = if (*cm).seg.enabled != 0 {
            av1_get_qindex(&raw const (*cm).seg, i, (*quant_params).base_qindex)
        } else {
            (*quant_params).base_qindex
        };
        let is_lossless = qindex == 0 && zero_deltas;
        (*xd).lossless[i as usize] = i32::from(is_lossless);
        if is_lossless {
            (*cpi).enc_seg.has_lossless_segment = true;
            (*cpi).optimize_seg_arr[i as usize] = NO_TRELLIS_OPT as TRELLIS_OPT_TYPE;
        } else {
            (*cpi).optimize_seg_arr[i as usize] = (*cpi).sf.rd_sf.optimize_coefficients;
        }
        (*xd).qindex[i as usize] = qindex;
    }

    (*features).coded_lossless = is_coded_lossless(cm, xd) != 0;
    (*features).all_lossless = (*features).coded_lossless && av1_superres_scaled(cm) == 0;

    let disable_intl_arf_dq = core::disable_deltaq_for_intl_arfs(
        (*oxcf).mode,
        is_stat_consumption_stage_twopass(cpi) != 0,
        deltaq_mode,
        (*oxcf).algo_cfg.enable_tpl_model,
        (*oxcf).q_cfg.aq_mode,
        (*cm).seg.enabled,
        (*cpi).roi.enabled,
        (*oxcf).sb_qp_sweep,
        (*cpi).use_ducky_encode,
    );
    let gf_idx = (*cpi).gf_frame_index as usize;
    let cur_update_type = (*ppi).gf_group.update_type[gf_idx];

    (*cm).delta_q_info.delta_q_res = 0;
    if (*cpi).use_ducky_encode != 0 {
        (*cm).delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_DUCKY_ENCODE;
    } else if (*oxcf).q_cfg.aq_mode as i32 != CYCLIC_REFRESH_AQ as i32 && (*cpi).roi.enabled == 0 {
        (*cm).delta_q_info.delta_q_res =
            core::select_delta_q_res(deltaq_mode, (*quant_params).base_qindex);
        (*cm).delta_q_info.delta_lf_res = DEFAULT_DELTA_LF_RES;
        (*cm).delta_q_info.delta_q_present_flag =
            i32::from(deltaq_mode as i32 != NO_DELTA_Q as i32);
        if (*cm).delta_q_info.delta_q_present_flag != 0
            && deltaq_mode as i32 == DELTA_Q_OBJECTIVE as i32
        {
            let enable_dq = if !disable_intl_arf_dq {
                cur_update_type as i32 != LF_UPDATE as i32
            } else {
                (*cm).current_frame.pyramid_level <= 1
            };
            if !enable_dq {
                (*cm).delta_q_info.delta_q_present_flag = 0;
            } else {
                let sb_size = (*(*cm).seq_params).sb_size;
                let sbs_wide = i32::from(mi_size_wide[sb_size as usize]);
                let sbs_high = i32::from(mi_size_high[sb_size as usize]);
                let mut delta_rdcost = 0_i64;
                let mut mi_row = 0;
                while mi_row < (*mi_params).mi_rows {
                    let mut mi_col = 0;
                    while mi_col < (*mi_params).mi_cols {
                        let mut this_delta = 0_i64;
                        av1_get_q_for_deltaq_objective(
                            cpi,
                            td,
                            &raw mut this_delta,
                            sb_size,
                            mi_row,
                            mi_col,
                        );
                        delta_rdcost += this_delta;
                        mi_col += sbs_wide;
                    }
                    mi_row += sbs_high;
                }
                (*cm).delta_q_info.delta_q_present_flag &= i32::from(delta_rdcost < 0);
            }
        }
        (*cpi).deltaq_used = 0;
        (*cm).delta_q_info.delta_lf_present_flag = i32::from(
            (*cm).delta_q_info.delta_q_present_flag != 0 && (*oxcf).tool_cfg.enable_deltalf_mode,
        );
        (*cm).delta_q_info.delta_lf_multi = DEFAULT_DELTA_LF_MULTI;
        let base_q_pos = i32::from((*quant_params).base_qindex > 0);
        (*cm).delta_q_info.delta_q_present_flag &= base_q_pos;
        (*cm).delta_q_info.delta_lf_present_flag &= base_q_pos;
    } else if (*(*cpi).cyclic_refresh).apply_cyclic_refresh != 0
        || (*cpi).svc.number_temporal_layers == 1
    {
        (*(*cpi).cyclic_refresh).actual_num_seg1_blocks = 0;
        (*(*cpi).cyclic_refresh).actual_num_seg2_blocks = 0;
    }

    (*cpi).rc.cnt_zeromv = 0;
    (*cpi).cb_delta_rdmult_enabled = if !disable_intl_arf_dq {
        (*cm).delta_q_info.delta_q_present_flag
    } else {
        i32::from(cur_update_type as i32 != LF_UPDATE as i32)
    };

    av1_frame_init_quantizer(cpi);
    let num_planes = av1_num_planes(cm);
    av1_setup_src_planes(
        x,
        (*cpi).source,
        0,
        0,
        num_planes,
        (*(*cm).seq_params).sb_size,
    );
    av1_setup_block_planes(
        xd,
        (*(*cm).seq_params).subsampling_x,
        (*(*cm).seq_params).subsampling_y,
        num_planes,
    );
    (*cpi).interp_search_flags.default_interp_skip_flags =
        core::default_interp_skip_flags(num_planes);

    if !(*cm).prev_frame.is_null()
        && (*(*cm).prev_frame).seg.enabled != 0
        && (*cpi).svc.number_spatial_layers == 1
    {
        (*cm).last_frame_seg_map = (*(*cm).prev_frame).seg_map;
    } else {
        (*cm).last_frame_seg_map = ptr::null_mut();
    }

    if (*features).allow_intrabc || (*features).coded_lossless {
        av1_set_default_ref_deltas(&mut (*cm).lf.ref_deltas);
        av1_set_default_mode_deltas(&mut (*cm).lf.mode_deltas);
    } else if !(*cm).prev_frame.is_null() {
        (*cm).lf.ref_deltas = (*(*cm).prev_frame).ref_deltas;
        (*cm).lf.mode_deltas = (*(*cm).prev_frame).mode_deltas;
    }
    (*cm).lf.mode_ref_delta_enabled = (*oxcf).algo_cfg.mode_ref_delta_enabled as u8;
    (*(*cm).cur_frame).ref_deltas = (*cm).lf.ref_deltas;
    (*(*cm).cur_frame).mode_deltas = (*cm).lf.mode_deltas;

    let is_intra_only = frame_is_intra_only(cm) != 0;
    (*cpi).all_one_sided_refs = if is_intra_only {
        0
    } else {
        let mut hints = [None; 7];
        for (i, slot) in hints.iter_mut().enumerate() {
            let buf = get_ref_frame_buf(cm, (LAST_FRAME as usize + i) as MV_REFERENCE_FRAME);
            if !buf.is_null() {
                *slot = Some((*buf).display_order_hint);
            }
        }
        core::refs_are_one_sided(&hints, (*cm).current_frame.display_order_hint)
    };

    (*cpi).prune_ref_frame_mask = core::compute_prune_ref_frame_mask(
        (*oxcf).ref_frm_cfg.enable_onesided_comp,
        (*cpi).sf.inter_sf.disable_onesided_comp,
        (*cpi).all_one_sided_refs,
        (*cpi).sf.rt_sf.use_nonrd_pick_mode,
        (*cpi).sf.inter_sf.selective_ref_frame,
        (*cm).current_frame.display_order_hint as i32,
        &(*(*cm).cur_frame).ref_display_order_hint,
        (*cpi).ref_frame_flags,
        |ref_idx| {
            let mut rf = [0 as MV_REFERENCE_FRAME; 2];
            av1_set_ref_frame(rf.as_mut_ptr(), ref_idx as MV_REFERENCE_FRAME);
            rf
        },
    );

    let mut ref_base_qindex = [0_i32; 7];
    if !is_intra_only {
        for (i, slot) in ref_base_qindex.iter_mut().enumerate() {
            let rf = LAST_FRAME as usize + i;
            if ((*cpi).ref_frame_flags & av1_ref_frame_flag_list[rf] as i32) != 0 {
                let buf = get_ref_frame_buf(cm, rf as MV_REFERENCE_FRAME);
                *slot = (*buf).base_qindex;
            }
        }
    }
    let (keep_single, keep_comp) = core::compute_keep_ref_frame_masks(
        is_intra_only,
        (*cpi).sf.inter_sf.prune_single_ref,
        (*cpi).sf.inter_sf.prune_comp_ref_frames,
        (*cpi).ref_frame_flags,
        &(*cpi).ref_frame_dist_info.ref_relative_dist,
        &ref_base_qindex,
    );
    (*cpi).keep_single_ref_frame_mask = keep_single;
    (*cpi).keep_comp_ref_frame_mask = keep_comp;

    (*x).txfm_search_info.txb_split_count = 0;
    av1_compute_global_motion_facade(cpi);
    av1_calculate_ref_frame_side(cm);
    (*features).allow_ref_frame_mvs &= (*cpi).sf.hl_sf.ref_frame_mvs_lvl != 2;
    if (*features).allow_ref_frame_mvs {
        av1_setup_motion_field(cm);
    }
    check_to_disable_ref_frame_mvs(cpi);
    (*cm).current_frame.skip_mode_info.skip_mode_flag = check_skip_mode_enabled(cpi);
    av1_initialize_rd_consts(cpi);
    av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, (*quant_params).base_qindex);
    if (*cpi).sf.rt_sf.part_early_exit_zeromv != 0 {
        core::populate_thresh_to_force_zeromv_skip(&mut (*cpi).zeromv_skip_thresh_exit_part);
    }

    (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read_dummy);
    (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write_dummy);
    (*mt_info).row_mt_enabled = false;
    let total_tiles = (*cm).tiles.cols * (*cm).tiles.rows;
    (*mt_info).pack_bs_mt_enabled =
        (*mt_info).num_mod_workers[MOD_PACK_BS as usize].min(total_tiles) > 1;
    if (*oxcf).row_mt && (*mt_info).num_workers > 1 {
        (*mt_info).row_mt_enabled = true;
        (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read);
        (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write);
        av1_encode_tiles_row_mt(cpi);
    } else if (*mt_info).num_workers.min(total_tiles) > 1 {
        av1_encode_tiles_mt(cpi);
    } else {
        if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 {
            (*td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
            if (*td).pc_root.is_null() {
                aom_internal_error(
                    (*xd).error_info as *mut aom_internal_error_info,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate PC_TREE\0" as *const u8 as *const c_char,
                );
            }
        } else {
            (*td).pc_root = ptr::null_mut();
        }
        encode_tiles(cpi);
        av1_free_pc_tree_recursive(
            (*td).pc_root,
            av1_num_planes(cm),
            0,
            0,
            (*cpi).sf.part_sf.partition_search_type,
        );
        (*td).pc_root = ptr::null_mut();
    }

    if (*features).allow_intrabc && (*cpi).intrabc_used == 0 {
        (*features).allow_intrabc = false;
    }
    if (*features).allow_intrabc {
        (*cm).delta_q_info.delta_lf_present_flag = 0;
    }
    if (*cm).delta_q_info.delta_q_present_flag != 0 && (*cpi).deltaq_used == 0 {
        (*cm).delta_q_info.delta_q_present_flag = 0;
    }

    let eval_type = if (*cpi).sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch != 0 {
        WINNER_MODE_EVAL as usize
    } else {
        DEFAULT_EVAL as usize
    };
    let tx_search_type = (*cpi).winner_mode_params.tx_size_search_methods[eval_type];
    c_assert!(
        (*oxcf).txfm_cfg.enable_tx64 || tx_search_type as i32 != USE_LARGESTALL as i32,
        c"oxcf->txfm_cfg.enable_tx64 || tx_search_type != USE_LARGESTALL",
        c"upstream/aom/av1/encoder/encodeframe.c",
        2496,
        c"encode_frame_internal"
    );
    (*features).tx_mode = select_tx_mode(cm, tx_search_type);

    let is_parallel = (*ppi).gf_group.frame_parallel_level[gf_idx] > 0;
    let recode_idx = (*cpi).num_frame_recode as usize;
    if is_parallel {
        (*cpi).do_update_frame_probs_txtype[recode_idx] =
            (*cpi).sf.tx_sf.tx_type_search.prune_tx_type_using_stats;
        (*cpi).do_update_frame_probs_obmc[recode_idx] = i32::from(
            (*cpi).sf.inter_sf.prune_obmc_prob_thresh > 0
                && (*cpi).sf.inter_sf.prune_obmc_prob_thresh < i32::MAX,
        );
        (*cpi).do_update_frame_probs_warp[recode_idx] = i32::from(
            (*features).allow_warped_motion && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0,
        );
        (*cpi).do_update_frame_probs_interpfilter[recode_idx] = i32::from(
            (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32
                && (*cpi).sf.interp_sf.adaptive_interp_filter_search == 2
                && (*features).interp_filter as i32 == SWITCHABLE as i32,
        );
    }

    if (*cpi).sf.tx_sf.tx_type_search.prune_tx_type_using_stats != 0
        || ((*cpi)
            .sf
            .tx_sf
            .tx_type_search
            .fast_inter_tx_type_prob_thresh
            != i32::MAX
            && (*cpi)
                .sf
                .tx_sf
                .tx_type_search
                .fast_inter_tx_type_prob_thresh
                != 0)
    {
        let ut = get_frame_update_type(&raw const (*ppi).gf_group, gf_idx as i32) as usize;
        core::update_tx_type_frame_probs(
            &(*rdc).tx_type_used,
            &mut (*frame_probs).tx_type_probs[ut],
            if is_parallel {
                Some(&mut (*cpi).frame_new_probs[recode_idx].tx_type_probs[ut])
            } else {
                None
            },
        );
    }

    if (*cm).seg.enabled != 0 {
        (*cm).seg.temporal_update =
            u8::from((*rdc).seg_tmp_pred_cost[0] >= (*rdc).seg_tmp_pred_cost[1]);
    }

    if (*cpi).sf.inter_sf.prune_obmc_prob_thresh > 0
        && (*cpi).sf.inter_sf.prune_obmc_prob_thresh < i32::MAX
    {
        let ut = get_frame_update_type(&raw const (*ppi).gf_group, gf_idx as i32) as usize;
        core::update_obmc_frame_probs(
            &(*rdc).obmc_used,
            &mut (*frame_probs).obmc_probs[ut],
            if is_parallel {
                Some(&mut (*cpi).frame_new_probs[recode_idx].obmc_probs[ut])
            } else {
                None
            },
        );
    }

    if (*features).allow_warped_motion && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0 {
        let ut = get_frame_update_type(&raw const (*ppi).gf_group, gf_idx as i32) as usize;
        core::update_warped_frame_probs(
            &(*rdc).warped_used,
            &mut (*frame_probs).warped_probs[ut],
            if is_parallel {
                Some(&mut (*cpi).frame_new_probs[recode_idx].warped_probs[ut])
            } else {
                None
            },
        );
    }

    if (*cm).current_frame.frame_type as i32 != KEY_FRAME as i32
        && (*cpi).sf.interp_sf.adaptive_interp_filter_search == 2
        && (*features).interp_filter as i32 == SWITCHABLE as i32
    {
        let ut = get_frame_update_type(&raw const (*ppi).gf_group, gf_idx as i32) as usize;
        core::update_switchable_interp_frame_probs(
            &(*(*td).counts).switchable_interp,
            &mut (*frame_probs).switchable_interp_probs[ut],
            if is_parallel {
                Some(&mut (*cpi).frame_new_probs[recode_idx].switchable_interp_probs[ut])
            } else {
                None
            },
        );
    }

    if hash_table_created {
        av1_hash_table_destroy(&raw mut (*intrabc_hash_info).intrabc_hash_table);
    }
}

// SAFETY: `cpi` and all initialized frame/reference/tile buffers must be valid.
pub unsafe extern "C-unwind" fn av1_encode_frame(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let current_frame = &raw mut (*cm).current_frame;
    let features = &raw mut (*cm).features;
    let rdc = &raw mut (*cpi).td.rd_counts;
    let oxcf = &raw const (*cpi).oxcf;

    (*features).reduced_tx_set_used = (*oxcf).txfm_cfg.reduced_tx_type_set;
    if (*cm).seg.enabled != 0 && (*cm).seg.update_map != 0 {
        let map_len = ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize;
        if map_len > 0 {
            let map = ::core::slice::from_raw_parts_mut((*cpi).enc_seg.map, map_len);
            core::clamp_seg_map(map, (*cm).seg.last_active_segid);
        }
    }

    av1_setup_frame_buf_refs(cm);
    enforce_max_ref_frames(
        cpi,
        &raw mut (*cpi).ref_frame_flags,
        (&raw const (*(*cm).cur_frame).ref_display_order_hint).cast(),
        (*current_frame).display_order_hint,
    );
    (*cpi).ref_frame_dist_info = core::compute_rel_frame_dist(
        &(*(*cm).cur_frame).ref_display_order_hint,
        (*current_frame).display_order_hint,
        (*cpi).ref_frame_flags,
    );
    av1_setup_frame_sign_bias(cm);

    #[cfg(debug_assertions)]
    {
        if (*cpi).alloc_pyramid {
            c_assert!(
                !(*(*cpi).source).y_pyramid.is_null(),
                c"cpi->source->y_pyramid",
                c"upstream/aom/av1/encoder/encodeframe.c",
                2776,
                c"av1_encode_frame"
            );
            for ref_frame in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
                let buf = get_ref_frame_buf(cm, ref_frame as MV_REFERENCE_FRAME);
                if !buf.is_null() {
                    c_assert!(
                        !(*buf).buf.y_pyramid.is_null(),
                        c"buf->buf.y_pyramid",
                        c"upstream/aom/av1/encoder/encodeframe.c",
                        2780,
                        c"av1_encode_frame"
                    );
                }
            }
        }
    }

    (*rdc).newmv_or_intra_blocks = 0;
    (*cpi).palette_pixel_num = 0;
    if (*cpi).sf.hl_sf.frame_parameter_update != 0 || (*cpi).sf.rt_sf.use_comp_ref_nonrd != 0 {
        (*current_frame).reference_mode = if frame_is_intra_only(cm) != 0 {
            SINGLE_REFERENCE as REFERENCE_MODE
        } else {
            REFERENCE_MODE_SELECT as REFERENCE_MODE
        };
        (*features).interp_filter = if (*cm).tiles.large_scale != 0 {
            EIGHTTAP_REGULAR
        } else {
            SWITCHABLE
        };
        (*features).switchable_motion_mode = is_switchable_motion_mode_allowed(
            (*features).allow_warped_motion,
            (*oxcf).motion_mode_cfg.enable_obmc,
        );
        (*rdc).compound_ref_used_flag = 0;
        (*rdc).skip_mode_used_flag = 0;
        encode_frame_internal(cpi);

        if (*current_frame).reference_mode as i32 == REFERENCE_MODE_SELECT as i32
            && (*rdc).compound_ref_used_flag == 0
        {
            (*current_frame).reference_mode = SINGLE_REFERENCE as REFERENCE_MODE;
        }
        let skip_mode_info = &raw mut (*current_frame).skip_mode_info;
        if frame_is_intra_only(cm) != 0
            || (*current_frame).reference_mode as i32 == SINGLE_REFERENCE as i32
        {
            (*skip_mode_info).skip_mode_allowed = 0;
            (*skip_mode_info).skip_mode_flag = 0;
        }
        if (*skip_mode_info).skip_mode_flag != 0 && (*rdc).skip_mode_used_flag == 0 {
            (*skip_mode_info).skip_mode_flag = 0;
        }
        if (*cm).tiles.large_scale == 0
            && (*features).tx_mode as i32 == TX_MODE_SELECT as i32
            && (*cpi).td.mb.txfm_search_info.txb_split_count == 0
        {
            (*features).tx_mode = TX_MODE_LARGEST as TX_MODE;
        }
    } else {
        if (*current_frame).reference_mode as i32 == REFERENCE_MODE_SELECT as i32 {
            (*current_frame).reference_mode = SINGLE_REFERENCE as REFERENCE_MODE;
        }
        encode_frame_internal(cpi);
    }
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::core::*;
    use super::FORCE_ZMV_SKIP_128X128_BLK_DIFF;
    use crate::av1::encoder::types::*;
    use crate::types::*;

    #[test]
    fn token_alloc_and_partition_limits() {
        assert_eq!(get_token_alloc(8, 8, 6, 3), 2 * 2 * 2 * 4096);
        assert_eq!(allocated_tokens(0, 32, 0, 32, 6, 1), 2 * 2 * 4096);
        assert_eq!(dim_to_size(64), BLOCK_64X64);
        assert_eq!(
            initial_max_min_partition_size(BLOCK_128X128, BLOCK_8X8, 64, 16, BLOCK_64X64),
            (BLOCK_64X64, BLOCK_16X16)
        );
        assert_eq!(
            clamp_predicted_max_partition(BLOCK_128X128, BLOCK_64X64, BLOCK_16X16),
            BLOCK_64X64
        );
        assert_eq!(perpixel_variance_from_total(64 * 10 + 32, BLOCK_8X8), 11);
    }

    #[test]
    fn ref_frame_distance_and_keep_masks() {
        let hints = [10_u32, 8, 6, 2, 14, 12, 16];
        let all_flags = (AOM_LAST_FLAG
            | AOM_LAST2_FLAG
            | AOM_LAST3_FLAG
            | AOM_GOLD_FLAG
            | AOM_BWD_FLAG
            | AOM_ALT2_FLAG
            | AOM_ALT_FLAG) as i32;
        let dist = compute_rel_frame_dist(&hints, 11, all_flags);
        assert_eq!(dist.nearest_past_ref, LAST_FRAME as i8);
        assert_eq!(dist.nearest_future_ref, ALTREF2_FRAME as i8);

        let qindices = [100, 120, 140, 80, 110, 90, 130];
        let (single, comp) = compute_keep_ref_frame_masks(
            false,
            2,
            1,
            all_flags,
            &dist.ref_relative_dist,
            &qindices,
        );
        assert_eq!(single.count_ones(), 3);
        assert_eq!(comp.count_ones(), 3);
        assert_eq!(
            compute_keep_ref_frame_masks(true, 2, 1, all_flags, &dist.ref_relative_dist, &qindices),
            (0, 0)
        );
    }

    #[test]
    fn frame_prob_updates_and_seg_map_clamp() {
        let mut tx_used = [[0_i32; 16]; 19];
        tx_used[0][0] = 30;
        tx_used[0][1] = 10;
        let mut tx_probs = [[0_i32; 16]; 19];
        tx_probs[0][0] = MAX_TX_TYPE_PROB;
        update_tx_type_frame_probs(&tx_used, &mut tx_probs, None);
        assert_eq!(
            tx_probs[0][..TX_TYPES as usize].iter().sum::<i32>(),
            MAX_TX_TYPE_PROB
        );

        let mut obmc_used = [[0_i32; 2]; 22];
        obmc_used[0] = [1, 3];
        let mut obmc_probs = [64_i32; 22];
        update_obmc_frame_probs(&obmc_used, &mut obmc_probs, None);
        assert_eq!(obmc_probs[0], (64 + 96) >> 1);

        let mut warp_prob = 64;
        update_warped_frame_probs(&[1, 1], &mut warp_prob, None);
        assert_eq!(warp_prob, 64);

        let mut map = [0_u8, 1, 5, 7, 2];
        clamp_seg_map(&mut map, 3);
        assert_eq!(map, [0, 1, 3, 3, 2]);
    }

    #[test]
    fn mv_err_delta_lf_and_uninit_4x4_var_init() {
        let a = MV { row: 10, col: -6 };
        let b = MV { row: -2, col: 4 };
        assert_eq!(get_mv_err(a, b), 22);
        assert_eq!(compute_sb_delta_lf(16, 4), 4);
        assert_eq!(variance_boost_delta_q_res(160), 8);
        assert_eq!(variance_boost_delta_q_res(40), 1);

        let mut buf = [MaybeUninit::<Block4x4VarInfo>::uninit(); 256];
        init_src_var_info_4x4(&mut buf, BLOCK_64X64);
        // SAFETY: `init_src_var_info_4x4` initialized all 16*16 = 256 entries.
        let first = unsafe { buf[0].assume_init() };
        let last = unsafe { buf[255].assume_init() };
        assert_eq!(first.var, -1);
        assert_eq!(last.var, -1);

        let mut thresh = [0_u32; 22];
        populate_thresh_to_force_zeromv_skip(&mut thresh);
        assert_eq!(
            thresh[BLOCK_128X128 as usize],
            FORCE_ZMV_SKIP_128X128_BLK_DIFF as u32
        );
        assert!(thresh[BLOCK_4X4 as usize] <= 64);
    }
}
