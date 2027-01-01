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

use ::core::ffi::CStr;
use ::core::marker::PhantomData;
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{
    av1_init_above_context, av1_num_planes, av1_zero_above_context, frame_is_intra_only,
    get_ref_frame_buf, is_coded_lossless, num_planes_from_seq, set_mi_offsets,
};
use crate::av1::common::blockd::{
    get_plane_block_size, is_cur_buf_hbd, reset_loop_filter_delta_fields, setup_block_planes_arr,
};
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::mv::{gm_get_motion_vector, kZeroMv};
use crate::av1::common::mvref_common::{
    av1_calculate_ref_frame_side, av1_get_mv_projection, av1_set_ref_frame,
    av1_setup_frame_buf_refs, av1_setup_frame_sign_bias, av1_setup_motion_field,
    av1_setup_skip_mode_allowed, get_relative_dist, lower_mv_precision,
};
use crate::av1::common::pred_common::get_segment_id;
use crate::av1::common::reconinter::setup_pred_plane;
use crate::av1::common::seg_common::is_segfeature_active;
use crate::av1::common::tile_common::{av1_tile_init, sb_cols_in_tile, sb_rows_in_tile};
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
    alloc_mi_idx, av1_alloc_mb_data, av1_avg_cdf_symbols, av1_backup_sb_state, av1_dealloc_mb_data,
    av1_get_q_for_deltaq_objective, av1_get_q_for_hdr, av1_get_tpl_stats_sb, av1_reset_mbmi,
    av1_reset_simple_motion_tree_partition, av1_restore_sb_state, av1_set_cost_upd_freq,
    av1_set_fixed_partitioning, av1_source_content_sb, enforce_max_ref_frames, mi_grid_idx,
};
use crate::av1::encoder::encoder::{
    get_frame_update_type, has_no_stats_stage, is_frame_tpl_eligible,
    is_stat_consumption_stage_twopass, is_stat_generation_stage,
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
    is_gradient_caching_for_hog_enabled, is_src_var_for_4x4_sub_blocks_caching_enabled,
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
use crate::av1::encoder::tokenize::free_token_info;
use crate::av1::encoder::tpl_model::{av1_tpl_rdmult_setup_sb, av1_tpl_stats_ready};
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

    use super::env::{
        AllocSpec, DeltaQKind, FrameEnv, FrameOp, FrameOut, RowEnv, RowOp, RowOut, SbBufKind,
    };
    use super::{RefScoreData, FORCE_ZMV_SKIP_128X128_BLK_DIFF};
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide, num_pels_log2_lookup,
    };
    use crate::av1::common::entropymode::{
        av1_set_default_mode_deltas, av1_set_default_ref_deltas,
    };
    use crate::av1::encoder::encoder::{
        av1_pixels_to_mi, av1_ref_frame_flag_list, is_switchable_motion_mode_allowed,
    };
    use crate::av1::encoder::intra_mode_search_utils::get_hist_bin_idx;
    use crate::av1::encoder::rdopt::{av1_encoder_get_relative_dist, coded_to_superres_mi};
    use crate::av1::encoder::tpl_model::{av1_tpl_ptr_pos, convert_length_to_bsize};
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

    pub(super) enum ProbDest<'a, T> {
        Direct(&'a mut T),
        Parallel(&'a mut T),
    }

    pub(super) fn apply_tx_type_frame_probs(
        tx_type_used: &[[i32; 16]; 19],
        mut dest: ProbDest<'_, [[i32; 16]; 19]>,
    ) {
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
                match dest {
                    ProbDest::Parallel(ref mut par) => par[i][j] = new_prob,
                    ProbDest::Direct(ref mut fp) => {
                        let mut prob = (fp[i][j] + new_prob) >> 1;
                        left -= prob;
                        if j == 0 {
                            prob += left;
                        }
                        fp[i][j] = prob;
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub(super) fn update_tx_type_frame_probs(
        tx_type_used: &[[i32; 16]; 19],
        frame_probs: &mut [[i32; 16]; 19],
        new_probs_parallel: Option<&mut [[i32; 16]; 19]>,
    ) {
        match new_probs_parallel {
            Some(p) => apply_tx_type_frame_probs(tx_type_used, ProbDest::Parallel(p)),
            None => apply_tx_type_frame_probs(tx_type_used, ProbDest::Direct(frame_probs)),
        }
    }

    pub(super) fn apply_obmc_frame_probs(
        obmc_used: &[[i32; 2]; 22],
        mut dest: ProbDest<'_, [i32; 22]>,
    ) {
        for i in 0..BLOCK_SIZES_ALL as usize {
            let sum = obmc_used[i][0] + obmc_used[i][1];
            let new_prob = if sum != 0 {
                128 * obmc_used[i][1] / sum
            } else {
                0
            };
            match dest {
                ProbDest::Parallel(ref mut par) => par[i] = new_prob,
                ProbDest::Direct(ref mut fp) => fp[i] = (fp[i] + new_prob) >> 1,
            }
        }
    }

    #[cfg(test)]
    pub(super) fn update_obmc_frame_probs(
        obmc_used: &[[i32; 2]; 22],
        frame_probs: &mut [i32; 22],
        new_probs_parallel: Option<&mut [i32; 22]>,
    ) {
        match new_probs_parallel {
            Some(p) => apply_obmc_frame_probs(obmc_used, ProbDest::Parallel(p)),
            None => apply_obmc_frame_probs(obmc_used, ProbDest::Direct(frame_probs)),
        }
    }

    pub(super) fn apply_warped_frame_probs(warped_used: &[i32; 2], dest: ProbDest<'_, i32>) {
        let sum = warped_used[0] + warped_used[1];
        let new_prob = if sum != 0 {
            128 * warped_used[1] / sum
        } else {
            0
        };
        match dest {
            ProbDest::Parallel(par) => *par = new_prob,
            ProbDest::Direct(fp) => *fp = (*fp + new_prob) >> 1,
        }
    }

    #[cfg(test)]
    pub(super) fn update_warped_frame_probs(
        warped_used: &[i32; 2],
        frame_prob: &mut i32,
        new_prob_parallel: Option<&mut i32>,
    ) {
        match new_prob_parallel {
            Some(p) => apply_warped_frame_probs(warped_used, ProbDest::Parallel(p)),
            None => apply_warped_frame_probs(warped_used, ProbDest::Direct(frame_prob)),
        }
    }

    pub(super) fn apply_switchable_interp_frame_probs(
        switchable_interp: &[[u32; 3]; 16],
        mut dest: ProbDest<'_, [[i32; 3]; 16]>,
    ) {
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
                match dest {
                    ProbDest::Parallel(ref mut par) => par[i][j] = new_prob,
                    ProbDest::Direct(ref mut fp) => {
                        let mut prob = (fp[i][j] + new_prob) >> 1;
                        left -= prob;
                        if j == 0 {
                            prob += left;
                        }
                        fp[i][j] = prob;
                    }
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
    pub(super) fn compute_gradient_info_fallback<C: ?Sized, T: Into<i32>>(
        ctx: &mut C,
        src_row_fn: impl Fn(&mut C, i32, i32) -> T,
        sb_width: i32,
        sb_height: i32,
        write_grad: impl Fn(&mut C, usize, bool, u16, i8),
        hist_bin_fn: impl Fn(i32, i32) -> i32,
    ) {
        for r in 1..sb_height - 1 {
            for c in 1..sb_width - 1 {
                let dx = src_row_fn(ctx, r - 1, c + 1).into()
                    + 2 * src_row_fn(ctx, r, c + 1).into()
                    + src_row_fn(ctx, r + 1, c + 1).into()
                    - (src_row_fn(ctx, r - 1, c - 1).into()
                        + 2 * src_row_fn(ctx, r, c - 1).into()
                        + src_row_fn(ctx, r + 1, c - 1).into());
                let dy = src_row_fn(ctx, r + 1, c - 1).into()
                    + 2 * src_row_fn(ctx, r + 1, c).into()
                    + src_row_fn(ctx, r + 1, c + 1).into()
                    - (src_row_fn(ctx, r - 1, c - 1).into()
                        + 2 * src_row_fn(ctx, r - 1, c).into()
                        + src_row_fn(ctx, r - 1, c + 1).into());
                let bin = if dx != 0 { hist_bin_fn(dx, dy) } else { -1 } as i8;
                write_grad(
                    ctx,
                    (r * sb_width + c) as usize,
                    dx == 0,
                    (dx.wrapping_abs() + dy.wrapping_abs()) as u16,
                    bin,
                );
            }
        }
    }

    pub(super) const SPEC_TILE_TOK: AllocSpec = AllocSpec {
        expr: c"((cm)->error)->setjmp",
        file: c"upstream/aom/av1/encoder/tokenize.h",
        line: 130,
        func: c"alloc_token_info",
        dbg: b"Failed to allocate token_info->tile_tok[0][0] at %s:%d\0",
        rel: c"Failed to allocate token_info->tile_tok[0][0]",
    };
    pub(super) const SPEC_TPLIST: AllocSpec = AllocSpec {
        expr: c"((cm)->error)->setjmp",
        file: c"upstream/aom/av1/encoder/tokenize.h",
        line: 135,
        func: c"alloc_token_info",
        dbg: b"Failed to allocate token_info->tplist[0][0] at %s:%d\0",
        rel: c"Failed to allocate token_info->tplist[0][0]",
    };
    pub(super) const SPEC_TILE_DATA: AllocSpec = AllocSpec {
        expr: c"((cm)->error)->setjmp",
        file: c"upstream/aom/av1/encoder/encodeframe.c",
        line: 1388,
        func: c"av1_alloc_tile_data",
        dbg: b"Failed to allocate cpi->tile_data at %s:%d\0",
        rel: c"Failed to allocate cpi->tile_data",
    };
    pub(super) const SPEC_SB_CACHE: AllocSpec = AllocSpec {
        expr: c"(x->e_mbd.error_info)->setjmp",
        file: c"upstream/aom/av1/encoder/encodeframe.c",
        line: 948,
        func: c"encode_rd_sb",
        dbg: b"Failed to allocate td->mb.sb_stats_cache at %s:%d\0",
        rel: c"Failed to allocate td->mb.sb_stats_cache",
    };
    pub(super) const SPEC_SB_FP: AllocSpec = AllocSpec {
        expr: c"(x->e_mbd.error_info)->setjmp",
        file: c"upstream/aom/av1/encoder/encodeframe.c",
        line: 1004,
        func: c"encode_rd_sb",
        dbg: b"Failed to allocate td->mb.sb_fp_stats at %s:%d\0",
        rel: c"Failed to allocate td->mb.sb_fp_stats",
    };

    #[inline]
    pub(super) fn run_grad_u8(
        src: &[u8],
        st: i32,
        sw: i32,
        sh: i32,
        grad: &mut [MaybeUninit<PixelLevelGradientInfo>],
    ) {
        if sw >= 3 && sh >= 3 {
            crate::fast_paths::compute_gradient_info_sb_u8(
                src,
                st as usize,
                sw as usize,
                sh as usize,
                grad,
            );
        } else {
            compute_gradient_info_fallback(
                &mut *grad,
                |_, r, c| src[(r * st + c) as usize],
                sw,
                sh,
                |g, i, z, a, b| {
                    g[i].write(PixelLevelGradientInfo {
                        is_dx_zero: z,
                        abs_dx_abs_dy_sum: a,
                        hist_bin_idx: b,
                    });
                },
                |dx, dy| get_hist_bin_idx(dx, dy),
            );
        }
    }

    #[inline]
    pub(super) fn run_grad_u16(
        src: &[u16],
        st: i32,
        sw: i32,
        sh: i32,
        grad: &mut [MaybeUninit<PixelLevelGradientInfo>],
    ) {
        if sw >= 3 && sh >= 3 {
            crate::fast_paths::compute_gradient_info_sb_u16(
                src,
                st as usize,
                sw as usize,
                sh as usize,
                grad,
            );
        } else {
            compute_gradient_info_fallback(
                &mut *grad,
                |_, r, c| src[(r * st + c) as usize],
                sw,
                sh,
                |g, i, z, a, b| {
                    g[i].write(PixelLevelGradientInfo {
                        is_dx_zero: z,
                        abs_dx_abs_dy_sum: a,
                        hist_bin_idx: b,
                    });
                },
                |dx, dy| get_hist_bin_idx(dx, dy),
            );
        }
    }

    pub(super) const ZERO_RD_STATS: RD_STATS = RD_STATS {
        rate: 0,
        zero_rate: 0,
        dist: 0,
        rdcost: 0,
        sse: 0,
        skip_txfm: 0,
    };

    /// Whether another row worker failed and this one has to stop.
    pub(super) fn must_exit(env: &mut RowEnv<'_>) -> bool {
        let RowOut::Bool(exit) = env.op(RowOp::MtExit) else {
            unreachable!()
        };
        exit
    }

    /// Level and count of the loop-filter deltas that a superblock takes from its quantizer.
    pub(super) type LfFill = Option<(i8, usize)>;

    fn sb_delta_lf(env: &mut RowEnv<'_>, dq: i32, dlf_res: i32) -> (i8, usize) {
        let np = env.with_row(|_, r| r.num_planes);
        let lfc = if np > 1 {
            FRAME_LF_COUNT
        } else {
            FRAME_LF_COUNT - 2
        };
        (compute_sb_delta_lf(dq, dlf_res), lfc as usize)
    }

    fn setup_delta_q_nonrd(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32) {
        let (dqp, sb_size, dqm, base_q, dq_res) = env.with_row(|_, r| {
            (
                r.dq.delta_q_present_flag != 0,
                r.sp.sb_size,
                r.oxcf.q_cfg.deltaq_mode,
                r.qp.base_qindex,
                r.dq.delta_q_res,
            )
        });
        c_assert!(
            dqp,
            c"delta_q_info->delta_q_present_flag",
            c"upstream/aom/av1/encoder/encodeframe.c",
            252,
            c"setup_delta_q_nonrd"
        );
        env.op(RowOp::SetupSrcPlanes(sb_size, mi_row, mi_col));
        let cur_q = if dqm as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
            let RowOut::I32(q) = env.op(RowOp::QueryDeltaQ(DeltaQKind::VarBoost, mi_row, mi_col))
            else {
                unreachable!()
            };
            q
        } else {
            base_q
        };
        let cur_base_q = env.with_row(|td, _| {
            td.mb.rdmult_cur_qindex = cur_q;
            td.mb.e_mbd.current_base_qindex
        });
        let RowOut::I32(adj) = env.op(RowOp::AdjustQ(dq_res, cur_base_q, cur_q)) else {
            unreachable!()
        };
        env.with_row(|td, _| {
            td.mb.delta_qindex = adj - base_q;
            td.mb.rdmult_delta_qindex = td.mb.delta_qindex;
            td.deltaq_used |= i32::from(td.mb.delta_qindex != 0);
        });
        env.op(RowOp::SetOffsetsAndQuant(mi_row, mi_col, adj));
    }

    fn setup_delta_q(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32) -> LfFill {
        let (
            sb_size,
            base_q,
            mib_l2,
            dqp,
            dq_res,
            dlf_res,
            dqm,
            en_tpl,
            en_hdr,
            en_dlf,
            mi_cols,
            use_ducky,
            use_ducky_q,
        ) = env.with_row(|_, r| {
            (
                r.sp.sb_size,
                r.qp.base_qindex,
                r.sp.mib_size_log2,
                r.dq.delta_q_present_flag != 0,
                r.dq.delta_q_res,
                r.dq.delta_lf_res,
                r.oxcf.q_cfg.deltaq_mode,
                r.oxcf.algo_cfg.enable_tpl_model,
                r.oxcf.q_cfg.enable_hdr_deltaq,
                r.oxcf.tool_cfg.enable_deltalf_mode,
                r.mp.mi_cols,
                r.use_ducky,
                r.use_ducky_q,
            )
        });
        env.op(RowOp::SetupSrcPlanes(sb_size, mi_row, mi_col));
        let sb_index = sb_index_in_frame(mi_row, mi_col, mi_cols, mib_l2);
        let kind = if use_ducky_q {
            Some(DeltaQKind::Ducky(sb_index))
        } else if dqm as i32 == DELTA_Q_PERCEPTUAL as i32 {
            Some(DeltaQKind::Perceptual)
        } else if dqm as i32 == DELTA_Q_OBJECTIVE as i32 && en_tpl {
            Some(DeltaQKind::Objective)
        } else if dqm as i32 == DELTA_Q_PERCEPTUAL_AI as i32 {
            Some(DeltaQKind::PerceptualAi)
        } else if dqm as i32 == DELTA_Q_USER_RATING_BASED as i32 {
            Some(DeltaQKind::UserRating)
        } else if en_hdr {
            Some(DeltaQKind::Hdr)
        } else if dqm as i32 == DELTA_Q_VARIANCE_BOOST as i32 {
            Some(DeltaQKind::VarBoost)
        } else {
            None
        };
        let cur_q = match kind {
            Some(k) => {
                let RowOut::I32(q) = env.op(RowOp::QueryDeltaQ(k, mi_row, mi_col)) else {
                    unreachable!()
                };
                q
            }
            None => base_q,
        };
        let cur_base_q = env.with_row(|td, _| {
            td.mb.rdmult_cur_qindex = cur_q;
            td.mb.e_mbd.current_base_qindex
        });
        let RowOut::I32(adj) = env.op(RowOp::AdjustQ(dq_res, cur_base_q, cur_q)) else {
            unreachable!()
        };
        if use_ducky {
            c_assert!(
                adj == cur_q,
                c"adjusted_qindex == current_qindex",
                c"upstream/aom/av1/encoder/encodeframe.c",
                366,
                c"setup_delta_q"
            );
        }
        let dq = env.with_row(|td, _| {
            td.mb.delta_qindex = if dqp { adj - base_q } else { 0 };
            td.mb.rdmult_delta_qindex = adj - base_q;
            td.deltaq_used |= i32::from(td.mb.delta_qindex != 0);
            td.mb.delta_qindex
        });
        env.op(RowOp::SetOffsetsAndQuant(
            mi_row,
            mi_col,
            if dqp { adj } else { base_q },
        ));
        (en_dlf && dqp).then(|| sb_delta_lf(env, dq, dlf_res))
    }

    /// Whether the superblock starts with the simple motion search of its neighborhood.
    pub(super) fn wants_simple_motion_search(env: &mut RowEnv<'_>) -> bool {
        env.with_row(|_, r| {
            let p = &r.sf.part_sf;
            should_use_simple_motion_search(
                p.simple_motion_search_split,
                p.simple_motion_search_prune_rect,
                p.simple_motion_search_early_term_none,
                p.ml_early_term_after_part_split_level,
                r.intra_only,
            )
        })
    }

    pub(super) fn init_encode_rd_sb(
        env: &mut RowEnv<'_>,
        rd_cost: &mut RD_STATS,
        mi_row: i32,
        mi_col: i32,
        gather_tpl_data: bool,
    ) -> LfFill {
        let (is_rt_lag0, is_no_aq, no_stats, cb_delta, is_ov) = env.with_row(|_, r| {
            (
                r.oxcf.mode as i32 == REALTIME as i32 && r.oxcf.gf_cfg.lag_in_frames == 0,
                r.oxcf.q_cfg.aq_mode as i32 == NO_AQ as i32,
                r.no_stats,
                r.cb_delta_rdmult,
                r.gf_update_type as i32 == OVERLAY_UPDATE as i32,
            )
        });
        let mut lf = None;
        if !(no_stats && is_rt_lag0) {
            env.with_row(|td, _| {
                td.mb.tpl_keep_ref_frame = [0; 8];
                td.mb.sb_energy_level = 0;
                td.mb.part_search_info.cnn_output_valid = 0;
            });
            if is_no_aq {
                env.op(RowOp::InitRefFrameSpace(mi_row, mi_col, is_ov));
            }
            if gather_tpl_data && cb_delta {
                lf = setup_delta_q(env, mi_row, mi_col);
                env.op(RowOp::TplRdmultSetupSb(mi_row, mi_col));
            }
        }
        env.with_row(|td, _| {
            td.mb.reuse_inter_pred = false;
            td.mb.txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
            td.mb.picked_ref_frames_mask.fill(0);
        });
        env.op(RowOp::ResetRdRecAndStats(rd_cost));
        lf
    }

    pub(super) fn sb_qp_sweep_init_quantizers(
        env: &mut RowEnv<'_>,
        rd_cost: &mut RD_STATS,
        mi_row: i32,
        mi_col: i32,
        delta_qp_ofs: i32,
    ) -> LfFill {
        let (dqp, dq_res, dlf_res, base_q, en_dlf, cbq, rcq) = env.with_row(|td, r| {
            (
                r.dq.delta_q_present_flag != 0,
                r.dq.delta_q_res,
                r.dq.delta_lf_res,
                r.qp.base_qindex,
                r.oxcf.tool_cfg.enable_deltalf_mode,
                td.mb.e_mbd.current_base_qindex,
                td.mb.rdmult_cur_qindex,
            )
        });
        c_assert!(
            dqp,
            c"delta_q_info->delta_q_present_flag",
            c"upstream/aom/av1/encoder/encodeframe.c",
            741,
            c"sb_qp_sweep_init_quantizers"
        );
        let RowOut::I32(cur_q) = env.op(RowOp::AdjustQ(dq_res, cbq, rcq + delta_qp_ofs)) else {
            unreachable!()
        };
        let dq = env.with_row(|td, _| {
            td.mb.delta_qindex = cur_q - base_q;
            td.deltaq_used |= i32::from(td.mb.delta_qindex != 0);
            td.mb.delta_qindex
        });
        env.op(RowOp::SetOffsetsAndQuant(mi_row, mi_col, cur_q));
        let lf = en_dlf.then(|| sb_delta_lf(env, dq, dlf_res));
        env.with_row(|td, _| {
            td.mb.reuse_inter_pred = false;
            td.mb.txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
            td.mb.picked_ref_frames_mask.fill(0);
        });
        env.op(RowOp::ResetRdRecAndStats(rd_cost));
        lf
    }

    /// Sets up a superblock for the non-RD path. Returns the fixed partition size, or `None` for
    /// the variance-based partitioning.
    pub(super) fn prepare_nonrd_sb(
        env: &mut RowEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        seg_skip: i32,
    ) -> Option<BLOCK_SIZE> {
        let (
            dqp,
            pt,
            fixed_sz,
            sb_sz,
            fast_fp,
            force_fp,
            sad_nr,
            skip_slide,
            intra,
            svc_key,
            high_sad,
            non_ref,
        ) = env.with_row(|td, r| {
            (
                r.dq.delta_q_present_flag != 0,
                r.sf.part_sf.partition_search_type,
                r.sf.part_sf.fixed_partition_size,
                r.sp.sb_size,
                r.sf.rt_sf.use_fast_fixed_part != 0,
                td.mb.sb_force_fixed_part,
                td.mb.content_state_sb.source_sad_nonrd,
                r.sf.rt_sf.skip_encoding_non_reference_slide_change != 0,
                r.intra_only,
                r.svc_key,
                r.rc.high_source_sad != 0,
                r.rtc_non_ref != 0,
            )
        });
        if dqp {
            setup_delta_q_nonrd(env, mi_row, mi_col);
        }
        let use_fixed = pt as i32 == FIXED_PARTITION as i32
            || seg_skip != 0
            || (fast_fp && force_fp == 1 && !intra && !svc_key);
        if use_fixed {
            let choice = select_nonrd_fixed_bsize(
                fixed_sz,
                sb_sz,
                fast_fp,
                sad_nr,
                skip_slide,
                high_sad,
                non_ref,
                seg_skip != 0,
            );
            env.with_row(|td, _| {
                if choice.force_zeromv_skip_for_sb {
                    td.mb.force_zeromv_skip_for_sb = 1;
                }
                if choice.force_color_check_block_level {
                    td.mb.force_color_check_block_level = 1;
                }
            });
            env.op(RowOp::SetOffsets(mi_row, mi_col));
            return Some(choice.bsize);
        }
        c_assert!(
            pt as i32 == FIXED_PARTITION as i32
                || seg_skip != 0
                || pt as i32 == VAR_BASED_PARTITION as i32,
            c"sf->part_sf.partition_search_type == FIXED_PARTITION || seg_skip || sf->part_sf.partition_search_type == VAR_BASED_PARTITION",
            c"upstream/aom/av1/encoder/encodeframe.c",
            646,
            c"encode_nonrd_sb"
        );
        env.op(RowOp::SetOffsets(mi_row, mi_col));
        None
    }

    pub(super) fn finish_nonrd_sb_setup(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32) {
        let (skip_cdef, sb_sz) = env.with_row(|_, r| (r.sf.rt_sf.skip_cdef_sb != 0, r.sp.sb_size));
        if skip_cdef {
            let b64 = if sb_sz as i32 == BLOCK_128X128 as i32 {
                2
            } else {
                1
            };
            for r in 0..b64 {
                for c in 0..b64 {
                    env.op(RowOp::SetCdefStrength(mi_row, mi_col, r, c));
                }
            }
        }
        env.op(RowOp::ResetCbOffsets);
    }

    /// Allocates the uninitialized state buffer of kind `k`.
    pub(super) fn alloc_sb_buf(env: &mut RowEnv<'_>, k: SbBufKind) {
        let sp = match k {
            SbBufKind::Cache => &SPEC_SB_CACHE,
            SbBufKind::FpStats => &SPEC_SB_FP,
        };
        let RowOut::Bool(sj) = env.op(RowOp::XdErrorSetjmp) else {
            unreachable!()
        };
        c_assert!(sj, sp.expr, sp.file, sp.line, sp.func);
        let p = super::aom_malloc(::core::mem::size_of::<SB_FIRST_PASS_STATS>());
        if p.is_null() {
            env.op(RowOp::XdMemError(sp));
        }
        env.with_row(|td, _| match k {
            SbBufKind::Cache => td.mb.sb_stats_cache = p.cast(),
            SbBufKind::FpStats => td.mb.sb_fp_stats = p.cast(),
        });
    }

    /// How the RD path partitions a superblock.
    pub(super) enum RdPart {
        VarBased,
        Fixed(BLOCK_SIZE),
        Search(RdSearch),
    }

    pub(super) struct RdSearch {
        /// Partition size limits `(max, min)` when a model predicts the maximum.
        pub predict_max: Option<(BLOCK_SIZE, BLOCK_SIZE)>,
        /// Frame type, quantizer step and starting delta of the quantizer sweep.
        pub sweep: Option<(FRAME_TYPE, i32, i32)>,
        pub multipass: bool,
    }

    /// Plans the partitioning, and whether to fit the inter mode model afterwards.
    pub(super) fn plan_rd_sb(
        env: &mut RowEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        seg_skip: i32,
    ) -> (RdPart, bool) {
        let (
            pt,
            sb_sz,
            fixed_sz,
            def_max,
            def_min,
            cfg_max,
            cfg_min,
            auto_max_m,
            mp_ut,
            dq_res,
            rd_dq,
            dq,
            fit_en,
            sb_qp_sw,
            is_rt_lag0,
            dqp,
            gf_sz,
            gf_idx,
            ut,
            intra,
            sc,
            mi_rows,
            mi_cols,
            no_stats,
            ftype,
            one_tile,
        ) = env.with_row(|td, r| {
            (
                r.sf.part_sf.partition_search_type as i32,
                r.sp.sb_size,
                r.sf.part_sf.fixed_partition_size,
                r.sf.part_sf.default_max_partition_size,
                r.sf.part_sf.default_min_partition_size,
                r.oxcf.part_cfg.max_partition_size as i32,
                r.oxcf.part_cfg.min_partition_size as i32,
                r.sf.part_sf.auto_max_partition_based_on_simple_motion,
                r.oxcf.unit_test_cfg.sb_multipass_unit_test != 0,
                r.dq.delta_q_res,
                td.mb.rdmult_delta_qindex,
                td.mb.delta_qindex,
                r.sf.inter_sf.inter_mode_rd_model_estimation == 1,
                r.oxcf.sb_qp_sweep != 0,
                r.oxcf.mode as i32 == REALTIME as i32 && r.oxcf.gf_cfg.lag_in_frames == 0,
                r.dq.delta_q_present_flag != 0,
                r.gf_size,
                r.gf_idx,
                r.gf_update_type,
                r.intra_only,
                r.use_sc_tools,
                r.mp.mi_rows,
                r.mp.mi_cols,
                r.no_stats,
                r.cf.frame_type,
                r.tiles.cols == 1 && r.tiles.rows == 1,
            )
        });
        if pt == VAR_BASED_PARTITION as i32 || pt == FIXED_PARTITION as i32 || seg_skip != 0 {
            let part = if pt == VAR_BASED_PARTITION as i32 {
                RdPart::VarBased
            } else {
                RdPart::Fixed(if seg_skip != 0 { sb_sz } else { fixed_sz })
            };
            env.op(RowOp::SetOffsets(mi_row, mi_col));
            (part, fit_en && one_tile)
        } else {
            let (max_p, min_p) =
                initial_max_min_partition_size(def_max, def_min, cfg_max, cfg_min, sb_sz);
            c_assert!(
                !(gf_sz > 0) || gf_idx < gf_sz,
                c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
                c"upstream/aom/av1/encoder/partition_strategy.h",
                189,
                c"use_auto_max_partition"
            );
            env.with_row(|td, _| {
                td.mb.sb_enc.max_partition_size = max_p;
                td.mb.sb_enc.min_partition_size = min_p;
            });
            let predict = use_auto_max_partition(
                intra, sc, auto_max_m, sb_sz, mi_rows, mi_cols, mi_row, mi_col, ut,
            );
            let sweep = (sb_qp_sw && !(no_stats && is_rt_lag0) && dqp).then(|| {
                c_assert!(
                    rd_dq == dq,
                    c"x->rdmult_delta_qindex == x->delta_qindex",
                    c"upstream/aom/av1/encoder/encodeframe.c",
                    951,
                    c"encode_rd_sb"
                );
                (ftype, dq_res, rd_dq)
            });
            let search = RdSearch {
                predict_max: predict.then_some((max_p, min_p)),
                sweep,
                multipass: mp_ut,
            };
            (RdPart::Search(search), fit_en && one_tile)
        }
    }

    /// Clamps the predicted maximum partition size to the limits and stores it.
    pub(super) fn set_predicted_max_partition(
        env: &mut RowEnv<'_>,
        pred: BLOCK_SIZE,
        (max_p, min_p): (BLOCK_SIZE, BLOCK_SIZE),
    ) {
        let clamped = clamp_predicted_max_partition(pred, max_p, min_p);
        env.with_row(|td, _| td.mb.sb_enc.max_partition_size = clamped);
    }

    /// Grades the source change of a superblock. Returns whether its samples must be compared
    /// with the previous source.
    pub(super) fn grade_source_content_sb(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32) -> bool {
        let (
            sad_nr,
            sad_rd,
            src_m,
            chk_sc,
            speed,
            sb_sz,
            mib_sz,
            inc_th,
            vp_q,
            is_key,
            frame_sad,
            sp_id,
            n_sp,
            w,
            h,
            mi_rows,
            mi_cols,
            has_sad_buf,
        ) = env.with_row(|td, r| {
            (
                td.mb.content_state_sb.source_sad_nonrd,
                td.mb.content_state_sb.source_sad_rd,
                r.sf.rt_sf.source_metrics_sb_nonrd != 0,
                r.sf.rt_sf.check_scene_detection != 0,
                r.oxcf.speed,
                r.sp.sb_size,
                r.sp.mib_size,
                r.sf.rt_sf.increase_source_sad_thresh != 0,
                r.sf.rt_sf.var_part_based_on_qidx,
                r.cf.frame_type as i32 == KEY_FRAME as i32 || r.svc_key,
                r.rc.frame_source_sad,
                r.svc.spatial_layer_id,
                r.svc.number_spatial_layers,
                r.width,
                r.height,
                r.mp.mi_rows,
                r.mp.mi_cols,
                r.has_sad64,
            )
        });
        if is_key {
            c_assert!(
                sad_nr == kMedSad,
                c"x->content_state_sb.source_sad_nonrd == kMedSad",
                c"upstream/aom/av1/encoder/encodeframe.c",
                1184,
                c"grade_source_content_sb"
            );
            c_assert!(
                sad_rd == kMedSad,
                c"x->content_state_sb.source_sad_rd == kMedSad",
                c"upstream/aom/av1/encoder/encodeframe.c",
                1185,
                c"grade_source_content_sb"
            );
            return false;
        }
        let mut calc = false;
        let mut set_nr = None;
        let mut set_r = None;
        if src_m {
            if !chk_sc || frame_sad > 0 {
                let curr_sad = if sp_id < n_sp - 1 || !has_sad_buf {
                    u64::MAX
                } else {
                    let b64 = if sb_sz as i32 == BLOCK_128X128 as i32 {
                        mib_sz >> 1
                    } else {
                        mib_sz
                    };
                    let (nc, nr) = ((mi_cols + b64 - 1) / b64, (mi_rows + b64 - 1) / b64);
                    let (ci, ri) = (mi_col / b64, mi_row / b64);
                    if ri >= nr - 1 || ci >= nc - 1 {
                        u64::MAX
                    } else if sb_sz as i32 == BLOCK_128X128 as i32
                        || sb_sz as i32 == BLOCK_64X64 as i32
                    {
                        let RowOut::U64(v) = env.op(RowOp::ReadSad64(
                            (ci + ri * nc) as isize,
                            nc as isize,
                            sb_sz as i32 == BLOCK_128X128 as i32,
                        )) else {
                            unreachable!()
                        };
                        v
                    } else {
                        u64::MAX
                    }
                };
                let dec =
                    decide_calc_src_content(sp_id, n_sp, curr_sad, speed, w, h, sb_sz, inc_th);
                calc = dec.calc_src_content;
                set_nr = dec.set_source_sad_nonrd;
                set_r = dec.set_source_sad_rd;
            } else {
                set_nr = Some(kZeroSad);
            }
        } else if vp_q >= 1 && w * h <= 352 * 288 {
            if frame_sad > 0 {
                calc = true;
            } else {
                set_r = Some(kZeroSad);
            }
        }
        if set_nr.is_some() || set_r.is_some() {
            env.with_row(|td, _| {
                if let Some(v) = set_nr {
                    td.mb.content_state_sb.source_sad_nonrd = v;
                }
                if let Some(v) = set_r {
                    td.mb.content_state_sb.source_sad_rd = v;
                }
            });
        }
        calc
    }

    /// What the superblock loop of one row needs to know up front.
    #[derive(Copy, Clone)]
    pub(super) struct RowPlan {
        pub mi_row: i32,
        pub sb_row: i32,
        pub mi_col_start: i32,
        pub mi_col_end: i32,
        pub mib_size: i32,
        pub sb_cols: i32,
        /// Superblocks the row above must be ahead.
        pub delay_wait: i32,
        /// Load the contexts that the row above saved.
        pub load_ctx: bool,
        /// Save contexts for the row below.
        pub save_ctx: bool,
        pub use_nonrd: bool,
        sb_sz: BLOCK_SIZE,
        mib_l2: i32,
        nonrd_prune: i32,
        is_allintra: bool,
        hog_y: bool,
        hog_uv: bool,
        force_int_mv: i32,
        has_tok: bool,
        np: i32,
    }

    pub(super) fn begin_sb_row(env: &mut RowEnv<'_>, mi_row: i32) -> RowPlan {
        let (
            mi_row_start,
            mi_row_end,
            mi_col_start,
            mi_col_end,
            mib_size,
            mib_l2,
            sb_sz,
            sb_row,
            use_nonrd,
            delay_wait,
            dlf_present,
            nonrd_prune,
            is_allintra,
            hog_y,
            hog_uv,
            sb_cols,
            update_cdf,
            row_mt,
            cb_delta,
            force_int_mv,
            has_tok,
            np,
        ) = env.with_row(|td, r| {
            reset_thresh_freq_fact(&mut td.mb.thresh_freq_fact);
            (
                r.ti.mi_row_start,
                r.ti.mi_row_end,
                r.ti.mi_col_start,
                r.ti.mi_col_end,
                r.sp.mib_size,
                r.sp.mib_size_log2,
                r.sp.sb_size,
                (mi_row - r.ti.mi_row_start) >> r.sp.mib_size_log2,
                r.sf.rt_sf.use_nonrd_pick_mode != 0,
                delay_wait_for_top_right_sb(
                    r.oxcf.mode,
                    r.sf.inter_sf.coeff_cost_upd_level,
                    r.sf.inter_sf.mode_cost_upd_level,
                    r.sf.intra_sf.dv_cost_upd_level,
                    r.sf.inter_sf.mv_cost_upd_level,
                ),
                r.dq.delta_lf_present_flag != 0,
                r.sf.rt_sf.nonrd_prune_ref_frame_search,
                r.oxcf.mode as i32 == ALLINTRA as i32,
                r.sf.intra_sf.intra_pruning_with_hog != 0,
                r.sf.intra_sf.chroma_intra_pruning_with_hog != 0,
                r.sb_cols,
                r.allow_update_cdf && r.row_mt,
                r.row_mt,
                r.cb_delta_rdmult,
                i32::from(r.feat.cur_frame_force_integer_mv),
                r.tok_alloc,
                r.num_planes,
            )
        });
        if has_tok {
            let off = sb_row_token_offset(
                mi_row,
                mi_row_start,
                mi_col_start,
                mi_col_end,
                mib_l2 + MI_SIZE_LOG2,
                np,
            );
            let RowOut::Bool(non_null) = env.op(RowOp::SetTokStart(sb_row, off)) else {
                unreachable!()
            };
            c_assert!(
                non_null,
                c"tplist != NULL",
                c"upstream/aom/av1/encoder/encodeframe.c",
                1476,
                c"get_token_start"
            );
        }
        env.op(RowOp::ZeroLeftCtx);
        if mi_row == mi_row_start || row_mt {
            if cb_delta {
                env.with_row(|td, r| td.mb.e_mbd.current_base_qindex = r.qp.base_qindex);
            }
            if dlf_present {
                env.op(RowOp::ResetLfDelta);
            }
        }
        RowPlan {
            mi_row,
            sb_row,
            mi_col_start,
            mi_col_end,
            mib_size,
            sb_cols,
            delay_wait,
            load_ctx: update_cdf && mi_row_start != mi_row,
            save_ctx: update_cdf && mi_row_end > mi_row + mib_size,
            use_nonrd,
            sb_sz,
            mib_l2,
            nonrd_prune,
            is_allintra,
            hog_y,
            hog_uv,
            force_int_mv,
            has_tok,
            np,
        }
    }

    /// Resets the per-superblock state. Returns whether the segment skips its residual.
    pub(super) fn prepare_sb(env: &mut RowEnv<'_>, p: &RowPlan, mi_col: i32) -> i32 {
        let RowPlan {
            mi_row,
            sb_sz,
            nonrd_prune,
            is_allintra,
            hog_y,
            hog_uv,
            force_int_mv,
            np,
            ..
        } = *p;
        env.with_row(|td, _| {
            let x = &mut td.mb;
            x.color_sensitivity_sb = [0; 2];
            x.color_sensitivity_sb_g = [0; 2];
            x.color_sensitivity_sb_alt = [0; 2];
            x.color_sensitivity = [0; 2];
            x.content_state_sb.source_sad_nonrd = kMedSad;
            x.content_state_sb.source_sad_rd = kMedSad;
            x.content_state_sb.lighting_change = 0;
            x.content_state_sb.low_sumdiff = 0;
            x.force_zeromv_skip_for_sb = 0;
            x.sb_me_block = 0;
            x.sb_me_partition = 0;
            x.sb_me_mv.as_int = 0;
            x.sb_force_fixed_part = 1;
            x.color_palette_thresh = 64;
            x.force_color_check_block_level = 0;
            x.nonrd_prune_ref_frame_search = nonrd_prune;
            if is_allintra {
                x.intra_sb_rdmult_modifier = 128;
            }
            x.e_mbd.cur_frame_force_integer_mv = force_int_mv;
            x.source_variance = u32::MAX;
            x.is_sb_gradient_cached = [false; 2];
        });
        let RowOut::SbPrepOut(seg_skip, hog_en, var4_en) = env.op(RowOp::SbPrep(mi_row, mi_col))
        else {
            unreachable!()
        };
        if hog_en {
            env.op(RowOp::SetupSrcPlanes(sb_sz, mi_row, mi_col));
            for (en, pl) in [(hog_y, PLANE_TYPE_Y), (hog_uv && np > 1, PLANE_TYPE_UV)] {
                if en {
                    env.op(RowOp::ComputeGrad(pl as PLANE_TYPE));
                    env.with_row(|td, _| td.mb.is_sb_gradient_cached[pl as usize] = true);
                }
            }
        }
        if var4_en {
            env.op(RowOp::InitSrcVar4x4);
        }
        seg_skip
    }

    pub(super) fn finish_sb_row(env: &mut RowEnv<'_>, p: &RowPlan) {
        let RowPlan {
            sb_row,
            mi_col_start,
            mi_col_end,
            mib_l2,
            has_tok,
            np,
            ..
        } = *p;
        if has_tok {
            let RowOut::U32(cnt) = env.op(RowOp::SetTokEnd(sb_row)) else {
                unreachable!()
            };
            let cols = (mi_col_end - mi_col_start + 2) >> 2;
            let rows = ((1 << (mib_l2 + MI_SIZE_LOG2)) + 8) >> 4;
            c_assert!(
                cnt <= get_token_alloc(rows, cols, mib_l2 + 2, np),
                c"(unsigned int)(tok - tplist[sb_row_in_tile].start) <= get_token_alloc(num_mb_rows_in_sb, tile_mb_cols, cm->seq_params->mib_size_log2 + MI_SIZE_LOG2, num_planes)",
                c"upstream/aom/av1/encoder/encodeframe.c",
                1503,
                c"populate_token_count"
            );
        }
    }

    fn assert_cm_setjmp(env: &mut FrameEnv<'_>, sp: &'static AllocSpec) {
        let FrameOut::Bool(sj) = env.op(FrameOp::CmErrorSetjmp) else {
            unreachable!()
        };
        c_assert!(sj, sp.expr, sp.file, sp.line, sp.func);
    }

    fn checked_alloc(env: &mut FrameEnv<'_>, op: FrameOp, sp: &'static AllocSpec) {
        assert_cm_setjmp(env, sp);
        let FrameOut::Bool(ok) = env.op(op) else {
            unreachable!()
        };
        if !ok {
            env.op(FrameOp::CmMemError(sp));
        }
    }

    pub(super) fn alloc_tile_data(env: &mut FrameEnv<'_>) {
        let total = env.with_cpi(|cpi| cpi.common.tiles.cols * cpi.common.tiles.rows);
        env.op(FrameOp::FreeTileData);
        checked_alloc(env, FrameOp::NewTiles(total), &SPEC_TILE_DATA);
    }

    pub(super) fn init_tile_data(env: &mut FrameEnv<'_>) {
        let (
            stat_gen,
            num_planes,
            mib_l2,
            allow_sc,
            mb_rows,
            mb_cols,
            mi_rows,
            tok_alloc,
            delay_wait,
            large_scale,
            dis_cdf,
            tr,
            tc,
        ) = env.with_frame(|cpi, f| {
            let cm = &cpi.common;
            (
                f.stat_gen,
                f.num_planes,
                f.sp.mib_size_log2,
                cm.features.allow_screen_content_tools,
                cm.mi_params.mb_rows,
                cm.mi_params.mb_cols,
                cm.mi_params.mi_rows,
                cpi.token_info.tokens_allocated,
                delay_wait_for_top_right_sb(
                    cpi.oxcf.mode,
                    cpi.sf.inter_sf.coeff_cost_upd_level,
                    cpi.sf.inter_sf.mode_cost_upd_level,
                    cpi.sf.intra_sf.dv_cost_upd_level,
                    cpi.sf.inter_sf.mv_cost_upd_level,
                ),
                cm.tiles.large_scale != 0,
                cm.features.disable_cdf_update,
                cm.tiles.rows,
                cm.tiles.cols,
            )
        });
        if !stat_gen && allow_sc {
            let req = get_token_alloc(mb_rows, mb_cols, MAX_SB_SIZE_LOG2, num_planes);
            if req > tok_alloc {
                env.op(FrameOp::FreeTokenInfo);
                checked_alloc(env, FrameOp::NewTokens(req), &SPEC_TILE_TOK);
                checked_alloc(env, FrameOp::NewTokenLists, &SPEC_TPLIST);
            }
        }
        let allow_cdf = !large_scale && !dis_cdf && delay_wait == 0;
        let sb_size_log2 = mib_l2 + MI_SIZE_LOG2;
        env.op(FrameOp::ResetTileTokCursors);
        let mut tile_tok = 0_u32;
        let mut tplist_count = 0_i32;
        for r in 0..tr {
            for c in 0..tc {
                let FrameOut::TileBounds(rs, re, cs, ce, sbr) = env.op(FrameOp::InitOneTile(
                    r,
                    c,
                    tile_tok,
                    tplist_count,
                    allow_cdf,
                )) else {
                    unreachable!()
                };
                if sbr >= 0 {
                    tile_tok = allocated_tokens(rs, re, cs, ce, sb_size_log2, num_planes);
                    tplist_count = sbr;
                }
            }
        }
    }

    /// Allocates and initializes the tile data. Returns the tile rows and columns.
    pub(super) fn prepare_tiles(env: &mut FrameEnv<'_>) -> (i32, i32) {
        let (tc, tr, alloc, td_null) = env.with_cpi(|cpi| {
            (
                cpi.common.tiles.cols,
                cpi.common.tiles.rows,
                cpi.allocated_tiles,
                cpi.tile_data.is_null(),
            )
        });
        c_assert!(
            !td_null || alloc == 0,
            c"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1577,
            c"encode_tiles"
        );
        if alloc != tc * tr {
            alloc_tile_data(env);
        }
        init_tile_data(env);
        (tr, tc)
    }

    pub(super) fn begin_tile(env: &mut FrameEnv<'_>) {
        env.with_cpi(|cpi| {
            cpi.td.intrabc_used = 0;
            cpi.td.deltaq_used = 0;
            cpi.td.abs_sum_level = 0;
            cpi.td.rd_counts.seg_tmp_pred_cost = [0; 2];
            cpi.td.mb.palette_pixels = 0;
        });
    }

    pub(super) fn finish_tile(env: &mut FrameEnv<'_>) {
        env.with_cpi(|cpi| {
            cpi.palette_pixel_num += cpi.td.mb.palette_pixels;
            cpi.intrabc_used |= cpi.td.intrabc_used;
            cpi.deltaq_used |= cpi.td.deltaq_used;
        });
    }

    fn check_skip_mode_enabled(env: &mut FrameEnv<'_>) -> i32 {
        env.op(FrameOp::SetupSkipModeAllowed);
        let (allowed, r0, r1, one_sided, lag, flags) = env.with_cpi(|cpi| {
            let si = &cpi.common.current_frame.skip_mode_info;
            (
                si.skip_mode_allowed != 0,
                LAST_FRAME as i32 + si.ref_frame_idx_0,
                LAST_FRAME as i32 + si.ref_frame_idx_1,
                cpi.all_one_sided_refs,
                cpi.oxcf.gf_cfg.lag_in_frames,
                cpi.ref_frame_flags,
            )
        });
        if !allowed {
            return 0;
        }
        let FrameOut::SkipDists(non_null, d0, d1) = env.op(FrameOp::ReadSkipDists(r0, r1)) else {
            unreachable!()
        };
        c_assert!(
            non_null,
            c"buf_0 != NULL && buf_1 != NULL",
            c"upstream/aom/av1/encoder/encodeframe.c",
            1664,
            c"get_skip_mode_ref_offsets"
        );
        check_skip_mode_conditions(d0, d1, one_sided, lag, flags, r0, r1)
    }

    fn check_to_disable_ref_frame_mvs(env: &mut FrameEnv<'_>) {
        let (allow_rfm, lvl, sp, allow_hp_f, force_int, base_q, speed) = env.with_cpi(|cpi| {
            (
                cpi.common.features.allow_ref_frame_mvs,
                cpi.sf.hl_sf.ref_frame_mvs_lvl,
                cpi.sf.tpl_sf.subpel_force_stop,
                cpi.common.features.allow_high_precision_mv,
                cpi.common.features.cur_frame_force_integer_mv,
                cpi.common.quant_params.base_qindex,
                cpi.oxcf.speed,
            )
        });
        if !allow_rfm || lvl != 1 {
            return;
        }
        let FrameOut::OptTplMeta(opt) = env.op(FrameOp::ReadTplMeta) else {
            unreachable!()
        };
        let Some((block_mis_log2, num_mi_rows, num_mi_cols, tpl_stride, tpl_bsize_1d)) = opt else {
            return;
        };
        let allow_hp = i32::from(sp as i32 == EIGHTH_PEL as i32 && allow_hp_f);
        let is_integer = i32::from(sp as i32 == FULL_PEL as i32 || force_int);
        let step = 1_i32 << i32::from(block_mis_log2);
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
        let gm_bsize = convert_length_to_bsize(i32::from(tpl_bsize_1d));

        let mut accum_spatial = 0_u64;
        let mut accum_best = 0_u64;
        let mut mi_row = 0;
        while mi_row < num_mi_rows {
            let mut mi_col = 0;
            while mi_col < num_mi_cols {
                let pos = av1_tpl_ptr_pos(mi_row, mi_col, tpl_stride, block_mis_log2);
                let FrameOut::TplCur(ref_idx, cur_mv) =
                    env.op(FrameOp::ReadTplCur(pos, allow_hp, is_integer))
                else {
                    unreachable!()
                };
                if ref_idx != NONE_FRAME as i32 {
                    let mut spatial_err = i32::MAX;
                    for [ro, co] in spatial_offsets {
                        if is_inside_frame_border(mi_row, mi_col, ro, co, num_mi_rows, num_mi_cols)
                        {
                            let npos = av1_tpl_ptr_pos(
                                mi_row + ro,
                                mi_col + co,
                                tpl_stride,
                                block_mis_log2,
                            );
                            let FrameOut::Mv(nb) =
                                env.op(FrameOp::ReadTplNbMv(npos, ref_idx, allow_hp, is_integer))
                            else {
                                unreachable!()
                            };
                            spatial_err = spatial_err.min(get_mv_err(cur_mv, nb));
                        }
                    }
                    let gm_slot = (ref_idx + LAST_FRAME as i32) as usize;
                    let FrameOut::Mv(gm_mv) = env.op(FrameOp::ReadGmMv(
                        gm_slot, allow_hp, gm_bsize, mi_col, mi_row, is_integer,
                    )) else {
                        unreachable!()
                    };
                    spatial_err = spatial_err.min(get_mv_err(cur_mv, gm_mv));

                    let mut temporal_err = i32::MAX;
                    let FrameOut::OptI32(dist_opt) = env.op(FrameOp::ReadRefDist(gm_slot)) else {
                        unreachable!()
                    };
                    if let Some(dist) = dist_opt {
                        for [ro, co] in temporal_offsets {
                            if is_inside_frame_border(
                                mi_row,
                                mi_col,
                                ro,
                                co,
                                num_mi_rows,
                                num_mi_cols,
                            ) {
                                let FrameOut::OptMv(mv_opt) = env.op(FrameOp::ReadTemporalMv(
                                    (mi_row + ro) >> 1,
                                    (mi_col + co) >> 1,
                                    dist,
                                    allow_hp,
                                    is_integer,
                                )) else {
                                    unreachable!()
                                };
                                if let Some(tmv) = mv_opt {
                                    temporal_err = temporal_err.min(get_mv_err(cur_mv, tmv));
                                }
                            }
                        }
                    }
                    let cur_best = spatial_err.min(temporal_err);
                    accum_spatial = accum_spatial.wrapping_add(spatial_err as u64);
                    accum_best = accum_best.wrapping_add(cur_best as u64);
                }
                mi_col += step;
            }
            mi_row += step;
        }
        if should_disable_ref_frame_mvs(accum_spatial, accum_best, base_q, speed) {
            env.with_cpi(|cpi| cpi.common.features.allow_ref_frame_mvs = false);
        }
    }

    #[inline]
    pub(super) fn should_build_intrabc_hash_table(
        stat_gen: bool,
        allow_screen_content_tools: bool,
        allow_intrabc: bool,
        intra_only: bool,
        use_nonrd_pick_mode: i32,
        rt_use_intrabc: i32,
    ) -> bool {
        !stat_gen
            && allow_screen_content_tools
            && allow_intrabc
            && intra_only
            && (use_nonrd_pick_mode == 0 || rt_use_intrabc != 0)
    }

    fn build_hash_table(env: &mut FrameEnv<'_>, min_alloc_size: i32, max_sb_size: i32) {
        env.op(FrameOp::HashAllocAndInit);
        let mut si = 0_usize;
        let mut blk = 4_i32;
        let mut err = false;
        while blk <= max_sb_size {
            let FrameOut::Bool(ok) = env.op(FrameOp::HashStep(blk, blk >= min_alloc_size, si))
            else {
                unreachable!()
            };
            if !ok {
                err = true;
                break;
            }
            blk *= 2;
            si = 1 - si;
        }
        env.op(FrameOp::HashFree(err));
    }

    /// Sets up the frame tools, the segment quantizers, the hash table and the delta quantizer.
    /// Returns whether the loop-filter deltas take their defaults and whether the hash table of
    /// the intra block copy exists.
    pub(super) fn setup_frame_tools(env: &mut FrameEnv<'_>) -> (bool, bool) {
        env.op(FrameOp::ZeroCounts);
        let (
            superres,
            num_planes,
            do_hash,
            min_alloc,
            max_sb,
            dis_intl_arf,
            dq_res,
            base_q,
            dqm,
            aq_m,
            roi_en,
            ducky,
            en_dlf,
            pyr_lvl,
            cur_ut,
            sb_sz,
            mi_rows,
            mi_cols,
        ) = env.with_frame(|cpi, f| {
            let rdc = &mut cpi.td.rd_counts;
            rdc.tx_type_used = [[0; 16]; 19];
            rdc.obmc_used = [[0; 2]; 22];
            rdc.warped_used = [0; 2];
            rdc.seg_tmp_pred_cost = [0; 2];
            cpi.intrabc_used = 0;
            let cm = &mut cpi.common;
            if f.superres {
                cm.features.allow_intrabc = false;
            }
            cm.features.allow_intrabc &= cpi.oxcf.kf_cfg.enable_intrabc;
            if cm.features.allow_warped_motion
                && cpi.sf.inter_sf.prune_warped_prob_thresh > 0
                && f.warped_prob < cpi.sf.inter_sf.prune_warped_prob_thresh
            {
                cm.features.allow_warped_motion = false;
            }
            let do_hash = should_build_intrabc_hash_table(
                f.stat_gen,
                cm.features.allow_screen_content_tools,
                cm.features.allow_intrabc,
                f.intra_only,
                cpi.sf.rt_sf.use_nonrd_pick_mode,
                cpi.sf.rt_sf.rt_use_intrabc,
            );
            let mut max_sb = 1_i32 << (f.sp.mib_size_log2 + MI_SIZE_LOG2);
            if cpi.sf.mv_sf.hash_max_8x8_intrabc_blocks != 0 {
                max_sb = max_sb.min(8);
            }
            let dis = disable_deltaq_for_intl_arfs(
                cpi.oxcf.mode,
                f.stat_2p,
                cpi.oxcf.q_cfg.deltaq_mode,
                cpi.oxcf.algo_cfg.enable_tpl_model,
                cpi.oxcf.q_cfg.aq_mode,
                cm.seg.enabled,
                cpi.roi.enabled,
                cpi.oxcf.sb_qp_sweep,
                cpi.use_ducky_encode,
            );
            let bq = cm.quant_params.base_qindex;
            let qp = &cm.quant_params;
            let zd = qp.y_dc_delta_q == 0
                && qp.u_dc_delta_q == 0
                && qp.u_ac_delta_q == 0
                && qp.v_dc_delta_q == 0
                && qp.v_ac_delta_q == 0;
            for i in 0..MAX_SEGMENTS as usize {
                let q = if cm.seg.enabled != 0 {
                    crate::av1::common::quant_common::get_qindex(&cm.seg, i as i32, bq)
                } else {
                    bq
                };
                let ll = q == 0 && zd;
                cpi.td.mb.e_mbd.lossless[i] = i32::from(ll);
                if ll {
                    cpi.enc_seg.has_lossless_segment = true;
                    cpi.optimize_seg_arr[i] = NO_TRELLIS_OPT as TRELLIS_OPT_TYPE;
                } else {
                    cpi.optimize_seg_arr[i] = cpi.sf.rd_sf.optimize_coefficients;
                }
                cpi.td.mb.e_mbd.qindex[i] = q;
            }
            (
                f.superres,
                f.num_planes,
                do_hash,
                i32::from(block_size_wide[cm.mi_params.mi_alloc_bsize as usize]),
                max_sb,
                dis,
                select_delta_q_res(cpi.oxcf.q_cfg.deltaq_mode, bq),
                bq,
                cpi.oxcf.q_cfg.deltaq_mode,
                cpi.oxcf.q_cfg.aq_mode,
                cpi.roi.enabled,
                cpi.use_ducky_encode,
                cpi.oxcf.tool_cfg.enable_deltalf_mode,
                cm.current_frame.pyramid_level,
                f.gf_update_type,
                f.sp.sb_size,
                cm.mi_params.mi_rows,
                cm.mi_params.mi_cols,
            )
        });
        if do_hash {
            build_hash_table(env, min_alloc, max_sb);
        }

        let FrameOut::Bool(coded_ll) = env.op(FrameOp::CheckCodedLossless) else {
            unreachable!()
        };
        let mut need_obj_sum = false;
        let mut zero_cr = false;
        env.with_cpi(|cpi| {
            let cm = &mut cpi.common;
            cm.features.coded_lossless = coded_ll;
            cm.features.all_lossless = coded_ll && !superres;
            cm.delta_q_info.delta_q_res = 0;
            if ducky != 0 {
                cm.delta_q_info.delta_q_res = DEFAULT_DELTA_Q_RES_DUCKY_ENCODE;
            } else if aq_m as i32 != CYCLIC_REFRESH_AQ as i32 && roi_en == 0 {
                cm.delta_q_info.delta_q_res = dq_res;
                cm.delta_q_info.delta_lf_res = DEFAULT_DELTA_LF_RES;
                cm.delta_q_info.delta_q_present_flag = i32::from(dqm as i32 != NO_DELTA_Q as i32);
                if cm.delta_q_info.delta_q_present_flag != 0
                    && dqm as i32 == DELTA_Q_OBJECTIVE as i32
                {
                    let en = if !dis_intl_arf {
                        cur_ut as i32 != LF_UPDATE as i32
                    } else {
                        pyr_lvl <= 1
                    };
                    if !en {
                        cm.delta_q_info.delta_q_present_flag = 0;
                    } else {
                        need_obj_sum = true;
                    }
                }
            } else {
                zero_cr = true;
            }
        });
        if need_obj_sum {
            let (sw, sh, mut tot, mut r) = (
                i32::from(mi_size_wide[sb_sz as usize]),
                i32::from(mi_size_high[sb_sz as usize]),
                0_i64,
                0,
            );
            while r < mi_rows {
                let mut c = 0;
                while c < mi_cols {
                    let FrameOut::I64(d) = env.op(FrameOp::DeltaQObjSb(r, c)) else {
                        unreachable!()
                    };
                    tot += d;
                    c += sw;
                }
                r += sh;
            }
            env.with_cpi(|cpi| cpi.common.delta_q_info.delta_q_present_flag &= i32::from(tot < 0));
        }
        if ducky == 0 && aq_m as i32 != CYCLIC_REFRESH_AQ as i32 && roi_en == 0 {
            env.with_cpi(|cpi| {
                let dqi = &mut cpi.common.delta_q_info;
                cpi.deltaq_used = 0;
                dqi.delta_lf_present_flag = i32::from(dqi.delta_q_present_flag != 0 && en_dlf);
                dqi.delta_lf_multi = DEFAULT_DELTA_LF_MULTI;
                let pos = i32::from(base_q > 0);
                dqi.delta_q_present_flag &= pos;
                dqi.delta_lf_present_flag &= pos;
            });
        } else if zero_cr {
            env.op(FrameOp::ZeroCyclicRefresh);
        }
        let default_lf = env.with_cpi(|cpi| {
            cpi.rc.cnt_zeromv = 0;
            cpi.cb_delta_rdmult_enabled = if !dis_intl_arf {
                cpi.common.delta_q_info.delta_q_present_flag
            } else {
                i32::from(cur_ut as i32 != LF_UPDATE as i32)
            };
            cpi.interp_search_flags.default_interp_skip_flags =
                default_interp_skip_flags(num_planes);
            cpi.common.lf.mode_ref_delta_enabled = cpi.oxcf.algo_cfg.mode_ref_delta_enabled as u8;
            let def = cpi.common.features.allow_intrabc || cpi.common.features.coded_lossless;
            if def {
                av1_set_default_ref_deltas(&mut cpi.common.lf.ref_deltas);
                av1_set_default_mode_deltas(&mut cpi.common.lf.mode_deltas);
            }
            def
        });
        (default_lf, do_hash)
    }

    /// Derives the reference masks. Returns whether the motion field is projected.
    pub(super) fn setup_reference_masks(env: &mut FrameEnv<'_>, default_lf: bool) -> bool {
        env.op(FrameOp::InitPlanesAndLf(default_lf));
        let (intra, rff) = env.with_frame(|cpi, f| (f.intra_only, cpi.ref_frame_flags));
        let (mut hints, mut rq) = ([None; 7], [0_i32; 7]);
        if !intra {
            for i in 0..7 {
                let rf = LAST_FRAME as usize + i;
                let want_q = (rff & av1_ref_frame_flag_list[rf] as i32) != 0;
                let FrameOut::RefBufInfo(h, q) = env.op(FrameOp::ReadRefBufInfo(rf, want_q)) else {
                    unreachable!()
                };
                hints[i] = h;
                rq[i] = q;
            }
        }
        env.with_cpi(|cpi| {
            cpi.all_one_sided_refs = if intra {
                0
            } else {
                refs_are_one_sided(&hints, cpi.common.current_frame.display_order_hint)
            };
            let (ks, kc) = compute_keep_ref_frame_masks(
                intra,
                cpi.sf.inter_sf.prune_single_ref,
                cpi.sf.inter_sf.prune_comp_ref_frames,
                cpi.ref_frame_flags,
                &cpi.ref_frame_dist_info.ref_relative_dist,
                &rq,
            );
            cpi.keep_single_ref_frame_mask = ks;
            cpi.keep_comp_ref_frame_mask = kc;
            cpi.td.mb.txfm_search_info.txb_split_count = 0;
            cpi.common.features.allow_ref_frame_mvs &= cpi.sf.hl_sf.ref_frame_mvs_lvl != 2;
        });
        let FrameOut::Bool(allow_mfmv) = env.op(FrameOp::SetupPrune) else {
            unreachable!()
        };
        allow_mfmv
    }

    /// How the tiles of a frame are encoded.
    #[derive(Copy, Clone, PartialEq, Eq)]
    pub(super) enum TileMode {
        /// On this thread; the flag selects the non-RD path.
        Single(bool),
        RowMt,
        TileMt,
    }

    pub(super) fn select_tile_mode(env: &mut FrameEnv<'_>) -> TileMode {
        check_to_disable_ref_frame_mvs(env);
        let skip_flag = check_skip_mode_enabled(env);
        let mode = env.with_cpi(|cpi| {
            cpi.common.current_frame.skip_mode_info.skip_mode_flag = skip_flag;
            if cpi.sf.rt_sf.part_early_exit_zeromv != 0 {
                populate_thresh_to_force_zeromv_skip(&mut cpi.zeromv_skip_thresh_exit_part);
            }
            let tot = cpi.common.tiles.cols * cpi.common.tiles.rows;
            cpi.mt_info.row_mt_enabled = false;
            cpi.mt_info.pack_bs_mt_enabled =
                cpi.mt_info.num_mod_workers[MOD_PACK_BS as usize].min(tot) > 1;
            if cpi.oxcf.row_mt && cpi.mt_info.num_workers > 1 {
                cpi.mt_info.row_mt_enabled = true;
                TileMode::RowMt
            } else if cpi.mt_info.num_workers.min(tot) > 1 {
                TileMode::TileMt
            } else {
                TileMode::Single(cpi.sf.rt_sf.use_nonrd_pick_mode != 0)
            }
        });
        env.op(FrameOp::SetSyncFns(mode == TileMode::RowMt));
        mode
    }

    pub(super) fn finish_frame(env: &mut FrameEnv<'_>, do_hash: bool) {
        let (en_tx64, tx_search, obmc_en, warp_en, interp_en, tx_en, seg_en2, rc, par, ut) = env
            .with_frame(|cpi, f| {
                let cm = &mut cpi.common;
                if cm.features.allow_intrabc && cpi.intrabc_used == 0 {
                    cm.features.allow_intrabc = false;
                }
                if cm.features.allow_intrabc {
                    cm.delta_q_info.delta_lf_present_flag = 0;
                }
                if cm.delta_q_info.delta_q_present_flag != 0 && cpi.deltaq_used == 0 {
                    cm.delta_q_info.delta_q_present_flag = 0;
                }
                let ev = if cpi.sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch != 0 {
                    WINNER_MODE_EVAL as usize
                } else {
                    DEFAULT_EVAL as usize
                };
                let obmc = cpi.sf.inter_sf.prune_obmc_prob_thresh > 0
                    && cpi.sf.inter_sf.prune_obmc_prob_thresh < i32::MAX;
                let warp =
                    cm.features.allow_warped_motion && cpi.sf.inter_sf.prune_warped_prob_thresh > 0;
                let interp = cm.current_frame.frame_type as i32 != KEY_FRAME as i32
                    && cpi.sf.interp_sf.adaptive_interp_filter_search == 2
                    && cm.features.interp_filter as i32 == SWITCHABLE as i32;
                let tx = cpi.sf.tx_sf.tx_type_search.prune_tx_type_using_stats != 0
                    || (cpi.sf.tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh != i32::MAX
                        && cpi.sf.tx_sf.tx_type_search.fast_inter_tx_type_prob_thresh != 0);
                (
                    cpi.oxcf.txfm_cfg.enable_tx64,
                    cpi.winner_mode_params.tx_size_search_methods[ev],
                    obmc,
                    warp,
                    interp,
                    tx,
                    cm.seg.enabled != 0,
                    cpi.num_frame_recode as usize,
                    f.gf_parallel,
                    f.ut_idx,
                )
            });
        c_assert!(
            en_tx64 || tx_search as i32 != USE_LARGESTALL as i32,
            c"oxcf->txfm_cfg.enable_tx64 || tx_search_type != USE_LARGESTALL",
            c"upstream/aom/av1/encoder/encodeframe.c",
            2496,
            c"encode_frame_internal"
        );
        env.op(FrameOp::SelectTxMode(tx_search));
        env.with_cpi(|cpi| {
            if par {
                cpi.do_update_frame_probs_txtype[rc] =
                    cpi.sf.tx_sf.tx_type_search.prune_tx_type_using_stats;
                cpi.do_update_frame_probs_obmc[rc] = i32::from(obmc_en);
                cpi.do_update_frame_probs_warp[rc] = i32::from(warp_en);
                cpi.do_update_frame_probs_interpfilter[rc] = i32::from(interp_en);
                if tx_en {
                    apply_tx_type_frame_probs(
                        &cpi.td.rd_counts.tx_type_used,
                        ProbDest::Parallel(&mut cpi.frame_new_probs[rc].tx_type_probs[ut]),
                    );
                }
                if obmc_en {
                    apply_obmc_frame_probs(
                        &cpi.td.rd_counts.obmc_used,
                        ProbDest::Parallel(&mut cpi.frame_new_probs[rc].obmc_probs[ut]),
                    );
                }
                if warp_en {
                    apply_warped_frame_probs(
                        &cpi.td.rd_counts.warped_used,
                        ProbDest::Parallel(&mut cpi.frame_new_probs[rc].warped_probs[ut]),
                    );
                }
            }
            if seg_en2 {
                cpi.common.seg.temporal_update = u8::from(
                    cpi.td.rd_counts.seg_tmp_pred_cost[0] >= cpi.td.rd_counts.seg_tmp_pred_cost[1],
                );
            }
        });
        if (!par && (tx_en || obmc_en || warp_en)) || interp_en {
            env.op(FrameOp::ApplyPpiOrInterpProbs(
                par,
                rc,
                ut,
                !par && tx_en,
                !par && obmc_en,
                !par && warp_en,
                interp_en,
            ));
        }
        if do_hash {
            env.op(FrameOp::DestroyHashTable);
        }
    }

    /// Sets up the references. Returns whether the header fields are updated after encoding.
    pub(super) fn begin_frame(env: &mut FrameEnv<'_>) -> bool {
        let (do_seg_clamp, last_seg, alloc_pyr) = env.with_cpi(|cpi| {
            cpi.common.features.reduced_tx_set_used = cpi.oxcf.txfm_cfg.reduced_tx_type_set;
            let clamp = cpi.common.seg.enabled != 0
                && cpi.common.seg.update_map != 0
                && cpi.common.mi_params.mi_rows > 0
                && cpi.common.mi_params.mi_cols > 0;
            (clamp, cpi.common.seg.last_active_segid, cpi.alloc_pyramid)
        });
        if do_seg_clamp {
            env.op(FrameOp::ClampSegMap(last_seg));
        }
        let FrameOut::FrameRefsOut(intra, ref_hints) = env.op(FrameOp::SetupFrameRefs) else {
            unreachable!()
        };
        #[cfg(debug_assertions)]
        if alloc_pyr {
            let FrameOut::Bool(src_ok) = env.op(FrameOp::CheckPyramid(0)) else {
                unreachable!()
            };
            c_assert!(
                src_ok,
                c"cpi->source->y_pyramid",
                c"upstream/aom/av1/encoder/encodeframe.c",
                2776,
                c"av1_encode_frame"
            );
            for rf in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
                let FrameOut::Bool(ok) = env.op(FrameOp::CheckPyramid(rf)) else {
                    unreachable!()
                };
                c_assert!(
                    ok,
                    c"buf->buf.y_pyramid",
                    c"upstream/aom/av1/encoder/encodeframe.c",
                    2780,
                    c"av1_encode_frame"
                );
            }
        }
        let _ = alloc_pyr;
        let update_params = env.with_cpi(|cpi| {
            cpi.ref_frame_dist_info = compute_rel_frame_dist(
                &ref_hints,
                cpi.common.current_frame.display_order_hint,
                cpi.ref_frame_flags,
            );
            cpi.td.rd_counts.newmv_or_intra_blocks = 0;
            cpi.palette_pixel_num = 0;
            let upd =
                cpi.sf.hl_sf.frame_parameter_update != 0 || cpi.sf.rt_sf.use_comp_ref_nonrd != 0;
            if upd {
                let cm = &mut cpi.common;
                cm.current_frame.reference_mode = if intra {
                    SINGLE_REFERENCE as REFERENCE_MODE
                } else {
                    REFERENCE_MODE_SELECT as REFERENCE_MODE
                };
                cm.features.interp_filter = if cm.tiles.large_scale != 0 {
                    EIGHTTAP_REGULAR
                } else {
                    SWITCHABLE
                };
                cm.features.switchable_motion_mode = is_switchable_motion_mode_allowed(
                    cm.features.allow_warped_motion,
                    cpi.oxcf.motion_mode_cfg.enable_obmc,
                );
                cpi.td.rd_counts.compound_ref_used_flag = 0;
                cpi.td.rd_counts.skip_mode_used_flag = 0;
            } else if cpi.common.current_frame.reference_mode as i32 == REFERENCE_MODE_SELECT as i32
            {
                cpi.common.current_frame.reference_mode = SINGLE_REFERENCE as REFERENCE_MODE;
            }
            upd
        });
        update_params
    }

    /// Settles the frame header fields that depend on what the blocks used.
    pub(super) fn update_frame_params(env: &mut FrameEnv<'_>, update_params: bool) {
        if update_params {
            env.with_frame(|cpi, f| {
                let cf = &mut cpi.common.current_frame;
                if cf.reference_mode as i32 == REFERENCE_MODE_SELECT as i32
                    && cpi.td.rd_counts.compound_ref_used_flag == 0
                {
                    cf.reference_mode = SINGLE_REFERENCE as REFERENCE_MODE;
                }
                if f.intra_only || cf.reference_mode as i32 == SINGLE_REFERENCE as i32 {
                    cf.skip_mode_info.skip_mode_allowed = 0;
                    cf.skip_mode_info.skip_mode_flag = 0;
                }
                if cf.skip_mode_info.skip_mode_flag != 0
                    && cpi.td.rd_counts.skip_mode_used_flag == 0
                {
                    cf.skip_mode_info.skip_mode_flag = 0;
                }
                if cpi.common.tiles.large_scale == 0
                    && cpi.common.features.tx_mode as i32 == TX_MODE_SELECT as i32
                    && cpi.td.mb.txfm_search_info.txb_split_count == 0
                {
                    cpi.common.features.tx_mode = TX_MODE_LARGEST as TX_MODE;
                }
            });
        }
    }
}

mod env {
    use super::core::{self, ProbDest};
    use super::*;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide,
    };
    use crate::av1::encoder::intra_mode_search_utils::core_impl::get_hist_bin_idx;

    pub(super) struct AllocSpec {
        pub expr: &'static CStr,
        pub file: &'static CStr,
        pub line: u32,
        pub func: &'static CStr,
        pub dbg: &'static [u8],
        pub rel: &'static CStr,
    }

    impl AllocSpec {
        /// Error detail text; debug builds add the upstream source location.
        #[cold]
        fn message(&self) -> Vec<u8> {
            if !cfg!(debug_assertions) {
                return self.rel.to_bytes().to_vec();
            }
            let dbg = self.dbg.strip_suffix(b"\0").unwrap_or(self.dbg);
            String::from_utf8_lossy(dbg)
                .replace("%s", &self.file.to_string_lossy())
                .replace("%d", &self.line.to_string())
                .into_bytes()
        }
    }

    #[derive(Copy, Clone)]
    pub(super) enum DeltaQKind {
        Ducky(isize),
        Perceptual,
        Objective,
        PerceptualAi,
        UserRating,
        Hdr,
        VarBoost,
    }

    #[derive(Copy, Clone)]
    pub(super) enum SbBufKind {
        Cache,
        FpStats,
    }

    pub(super) struct RowRo<'a> {
        pub oxcf: &'a AV1EncoderConfig,
        pub sf: &'a SPEED_FEATURES,
        pub sp: &'a SequenceHeader,
        pub ti: &'a TileInfo,
        pub qp: &'a CommonQuantParams,
        pub dq: &'a DeltaQInfo,
        pub mp: &'a CommonModeInfoParams,
        pub cf: &'a CurrentFrame,
        pub feat: &'a FeatureFlags,
        pub tiles: &'a CommonTileParams,
        pub rc: &'a RATE_CONTROL,
        pub svc: &'a SVC,
        pub gf_size: i32,
        pub gf_update_type: FRAME_UPDATE_TYPE,
        pub row_mt: bool,
        pub allow_update_cdf: bool,
        pub cb_delta_rdmult: bool,
        pub use_ducky: bool,
        pub use_ducky_q: bool,
        pub use_sc_tools: i32,
        pub has_sad64: bool,
        pub gf_idx: i32,
        pub rtc_non_ref: i32,
        pub num_planes: i32,
        pub intra_only: bool,
        pub no_stats: bool,
        pub tok_alloc: bool,
        pub sb_cols: i32,
        pub svc_key: bool,
        pub width: i32,
        pub height: i32,
    }

    pub(super) struct FrameRo<'a> {
        pub sp: &'a SequenceHeader,
        pub gf_update_type: FRAME_UPDATE_TYPE,
        pub gf_parallel: bool,
        pub superres: bool,
        pub stat_gen: bool,
        pub stat_2p: bool,
        pub intra_only: bool,
        pub num_planes: i32,
        pub warped_prob: i32,
        pub ut_idx: usize,
    }

    pub(super) enum RowOp<'b> {
        SetTokStart(i32, isize),
        SetTokEnd(i32),
        ZeroLeftCtx,
        ResetLfDelta,
        MtExit,
        SbPrep(i32, i32),
        ComputeGrad(PLANE_TYPE),
        InitSrcVar4x4,
        SetupSrcPlanes(BLOCK_SIZE, i32, i32),
        QueryDeltaQ(DeltaQKind, i32, i32),
        AdjustQ(i32, i32, i32),
        SetOffsetsAndQuant(i32, i32, i32),
        SetOffsets(i32, i32),
        InitRefFrameSpace(i32, i32, bool),
        TplRdmultSetupSb(i32, i32),
        ResetRdRecAndStats(&'b mut RD_STATS),
        InvalidRdStats(&'b mut RD_STATS),
        SetCdefStrength(i32, i32, i32, i32),
        ResetCbOffsets,
        AllocPcRoot,
        FreePcRoot,
        XdErrorSetjmp,
        XdMemError(&'static AllocSpec),
        FreeSbBuf(SbBufKind),
        ReadSad64(isize, isize, bool),
    }

    pub(super) enum RowOut {
        Unit,
        Bool(bool),
        I32(i32),
        U32(u32),
        U64(u64),
        SbPrepOut(i32, bool, bool),
    }

    pub(super) enum FrameOp {
        CmErrorSetjmp,
        CmMemError(&'static AllocSpec),
        FreeTileData,
        NewTiles(i32),
        FreeTokenInfo,
        NewTokens(u32),
        NewTokenLists,
        ResetTileTokCursors,
        InitOneTile(i32, i32, u32, i32, bool),
        SetupSkipModeAllowed,
        ReadSkipDists(i32, i32),
        ReadTplMeta,
        ReadTplCur(i32, i32, i32),
        ReadTplNbMv(i32, i32, i32, i32),
        ReadGmMv(usize, i32, BLOCK_SIZE, i32, i32, i32),
        ReadRefDist(usize),
        ReadTemporalMv(i32, i32, i32, i32, i32),
        ZeroCounts,
        HashAllocAndInit,
        HashStep(i32, bool, usize),
        HashFree(bool),
        DestroyHashTable,
        CheckCodedLossless,
        DeltaQObjSb(i32, i32),
        ZeroCyclicRefresh,
        InitPlanesAndLf(bool),
        ReadRefBufInfo(usize, bool),
        SetupPrune,
        SetSyncFns(bool),
        InitPcRoot(bool),
        FreeFramePcRoot,
        SelectTxMode(TX_SIZE_SEARCH_METHOD),
        ApplyPpiOrInterpProbs(bool, usize, usize, bool, bool, bool, bool),
        ClampSegMap(i32),
        SetupFrameRefs,
        #[cfg(debug_assertions)]
        CheckPyramid(i32),
    }

    pub(super) enum FrameOut {
        Unit,
        Bool(bool),
        I64(i64),
        OptI32(Option<i32>),
        Mv(MV),
        OptMv(Option<MV>),
        TileBounds(i32, i32, i32, i32, i32),
        SkipDists(bool, i32, i32),
        OptTplMeta(Option<(u8, i32, i32, i32, u8)>),
        TplCur(i32, MV),
        RefBufInfo(Option<u32>, i32),
        FrameRefsOut(bool, [u32; 7]),
    }

    #[cold]
    #[inline(never)]
    pub(super) fn fail_ef(msg: &str) -> ! {
        panic!("encodeframe: {msg}")
    }

    /// Class A and B requests: sound whenever `RowEnv::new` was.
    pub(super) enum RB<'b> {
        F(RF<'b>),
        Td,
        RA0,
        RA1,
        RB0,
        Dfi,
        RB1,
        RB1b,
        RB2,
        RB2b,
        RB3,
        RB3b,
        RB4,
        RB5,
        Pr0(usize),
        Pr1,
        SvcK(isize),
        TokStart(i32, isize),
        TokEnd(i32),
        Seg,
        GradU8(usize, usize, usize),
        GradU16(usize, usize, usize),
        PxU8(usize, i32, i32),
        PxU16(usize, i32, i32),
        GSet(usize, usize, PixelLevelGradientInfo),
        SrcVar(usize),
        Dq(usize),
        TplD,
        SrW,
        SrD,
        TplF(usize),
        TplSl(usize, usize),
        Cdef(i32, i32, i32, i32),
        XdSj,
        Sad64(usize),
        SadLen,
        CurMi,
        Hbd,
    }

    pub(super) enum RBO<'a> {
        F(RFO),
        S(()),
        B(bool),
        B2(bool, bool),
        I32(i32),
        I2(i32, i32),
        I3(i32, i32, i32),
        U8(u8),
        U16(u16),
        Td(&'a mut ThreadData),
        RA0(
            (
                &'a mut ThreadData,
                &'a AV1EncoderConfig,
                &'a SPEED_FEATURES,
                &'a SequenceHeader,
                &'a TileInfo,
            ),
            (
                &'a CommonQuantParams,
                &'a DeltaQInfo,
                &'a CommonModeInfoParams,
            ),
            (&'a CurrentFrame, &'a FeatureFlags, &'a CommonTileParams),
            (&'a RATE_CONTROL, &'a SVC),
        ),
        RA1(&'a CommonModeInfoParams),
        RB0(&'a TokenInfo),
        Dfi(&'a DuckyEncodeFrameInfo),
        Pr0(i32, FRAME_UPDATE_TYPE),
        Pr1(i32, bool),
        Seg(&'a segmentation, bool, bool),
        GU8(
            (
                &'a [u8],
                &'a mut [::core::mem::MaybeUninit<PixelLevelGradientInfo>],
            ),
        ),
        GU16(
            (
                &'a [u16],
                &'a mut [::core::mem::MaybeUninit<PixelLevelGradientInfo>],
            ),
        ),
        SV(&'a mut [::core::mem::MaybeUninit<Block4x4VarInfo>]),
        MiA(&'a mut MB_MODE_INFO),
        Cdef(Option<&'a mut MB_MODE_INFO>),
        TplD(&'a TplParams, i32),
        TplF(&'a TplDepFrame),
        TplS(&'a [TplDepStats]),
        Sad(&'a [u64]),
    }

    pub(super) enum RF<'b> {
        NoStats,
        MtExit,
        Scuf(i32, i32),
        Gcb(i32, i32),
        Gseg(bool, i32, i32),
        Ghog,
        Sv4,
        Ssp(BLOCK_SIZE, i32, i32),
        Bwel,
        Lbv,
        Cqel(i32),
        Qobj(i32, i32),
        Qai(i32, i32),
        Qusr(i32, i32),
        Qhdr(i32, i32),
        Qvb,
        Adjq(i32, i32, i32),
        So(i32, i32),
        Ipq(i32),
        Tsr(i32),
        Tple(i32),
        Trsb(i32, i32),
        Rmrr,
        Irds(&'b mut RD_STATS),
        CbOff,
        Apc,
        XdErr(&'b [u8]),
        Fpc,
        FreeSb(SbBufKind),
    }

    /// Requests that rely on an earlier step or on other workers, only reachable through the
    /// `unsafe` interpreter `row_c`.
    pub(super) enum RC<'b> {
        SyncRd(i32, i32),
        SyncWr(i32, i32, i32),
        CtxLoad(i32),
        CtxAvg(i32),
        CtxSave(i32),
        FillLf(i32, i32, i8, usize),
        Isms(i32, i32),
        Scs(i32, i32),
        Sfp(i32, i32, BLOCK_SIZE),
        Vbp(i32, i32),
        Nrup(i32, i32),
        Rup(i32, i32),
        Rpp(i32, i32, &'b mut RD_STATS, SB_MULTI_PASS_MODE),
        Gtpl(i32, i32),
        Rsms,
        Gpf(i32, i32),
        Bsb(SbBufKind, i32, i32),
        Restore(SbBufKind, i32, i32),
        RestoreKeepQ(SbBufKind, i32, i32),
        Imf,
    }

    pub(super) struct RFO {
        pub(super) b: bool,
        pub(super) i: i32,
        pub(super) u: u8,
    }

    /// Class A and B requests: sound whenever `FrameEnv::new` was.
    pub(super) enum FB<'b> {
        F(FF<'b>),
        Cpi,
        Seq,
        TileFc(usize),
        CurPrev,
        Cyc,
        Cnt,
        CmSj,
        PpiU(usize),
        PpiG(usize),
        PpiP(usize),
        WpVal(usize),
        TplD,
        TplF(usize),
        TplS(usize, usize),
        Mv(int_mv),
        RmI(usize),
        RmM(usize),
        RmO(usize),
        PTx(usize),
        POb(usize),
        PWp(usize),
        PIn(usize),
        SegMap(usize),
        AdvTileTok(i32, i32, u32, i32),
        NewTiles(i32),
        NewToks(u32),
        NewTplist,
        ZeroCnt,
        #[cfg(debug_assertions)]
        SrcPyr,
    }

    pub(super) enum FBO<'a> {
        F(FFO),
        S(()),
        B(bool),
        I(i32),
        U8(u8),
        U32(u32),
        Mv(MV),
        Cpi(&'a mut AV1_COMP),
        Seq(&'a SequenceHeader),
        TileFc(&'a mut TileDataEnc, &'a FRAME_CONTEXT),
        CurPrev(&'a mut RefCntBuffer, Option<&'a RefCntBuffer>),
        Cyc(&'a mut CYCLIC_REFRESH),
        Cnt(&'a mut FRAME_COUNTS),
        TplD(&'a TplParams),
        TplF(&'a TplDepFrame),
        TplS(&'a TplDepStats),
        PTx(&'a mut [[i32; 16]; 19]),
        POb(&'a mut [i32; 22]),
        PWp(&'a mut i32),
        PIn(&'a mut [[i32; 3]; 16]),
        Seg(&'a mut [u8]),
    }

    pub(super) enum FF<'b> {
        Sgs,
        Sc2p,
        CmErr(&'b [u8]),
        XdErr(&'b [u8]),
        FreeTileData,
        FreeTok,
        Ti(i32, i32),
        Ssma,
        RefInfo(usize),
        #[cfg(debug_assertions)]
        RefPyr(usize),
        Grd(i32, i32),
        Tsr(i32),
        Lmp(MV, i32, i32),
        Gm(usize, (i32, BLOCK_SIZE, i32, i32, i32)),
        Mvp(MV, i32, i32),
        HashAlloc,
        HashStep(i32, bool, usize),
        HashFree,
        Htd,
        Icl,
        Qobj(i32, i32),
        Srf(i32),
        Apc,
        Fpc,
        SelTx(TX_SIZE_SEARCH_METHOD),
        Sfbr,
        Emrf(&'b [u32; 7], u32),
        Sfsb,
    }

    /// Requests that rely on the order of the frame, only reachable through the `unsafe`
    /// interpreter `frm_c`.
    pub(super) enum FC {
        SetupMi,
        SetMiOff,
        Fiq,
        Ssp,
        Cgmf,
        Crfs,
        Smf,
        Irc,
        Spb,
        Etrmt,
        Etmt,
        Amb,
        Dmb,
        EncTile(i32, i32),
    }

    pub(super) struct FFO {
        pub(super) b: bool,
        pub(super) i: i32,
        pub(super) d: i64,
        pub(super) mv: MV,
        pub(super) rf: [MV_REFERENCE_FRAME; 2],
        pub(super) u: u32,
        pub(super) u2: u32,
    }

    #[inline(always)]
    fn ef_chk(ok: bool, msg: &str) {
        if !ok {
            fail_ef(msg);
        }
    }

    /// Every entry names a slot of `ref_frame_map` or none.
    fn ef_map_ok(map: &[i32]) {
        ef_chk(
            map.iter().all(|i| (-1..REF_FRAMES as i32).contains(i)),
            "ref map OOB",
        );
    }

    #[inline(always)]
    fn ef_mul(a: i32, b: i32) -> usize {
        usize::try_from(a)
            .ok()
            .and_then(|x| usize::try_from(b).ok().and_then(|y| x.checked_mul(y)))
            .unwrap_or(0)
    }

    #[inline(always)]
    fn ef_nn<T>(p: *mut T) -> *mut T {
        if p.is_null() {
            fail_ef("null");
        }
        p
    }

    #[inline(always)]
    fn ef_nnc<T>(p: *const T) -> *const T {
        if p.is_null() {
            fail_ef("null");
        }
        p
    }

    #[inline(always)]
    fn ef_idx(i: usize, cap: i32) -> usize {
        if i >= usize::try_from(cap).unwrap_or(0) {
            fail_ef("idx");
        }
        i
    }

    #[inline(always)]
    fn ef_idx_u(i: usize, cap: usize) -> usize {
        if i >= cap {
            fail_ef("idx");
        }
        i
    }

    #[inline(always)]
    fn ef_len(n: usize, cap: usize) -> usize {
        if n > cap {
            fail_ef("len");
        }
        n
    }

    #[inline(always)]
    fn ef_len_i(n: usize, cap: i32) -> usize {
        if n > usize::try_from(cap).unwrap_or(0) {
            fail_ef("len");
        }
        n
    }

    #[inline(always)]
    fn ef_sbr_ok(sbr: i32, sbr_n: i32) -> isize {
        ef_chk((0..sbr_n).contains(&sbr), "sbr");
        sbr as isize
    }

    #[inline(always)]
    fn ef_tok_chk(sc: bool, off: isize, add: isize, cap: isize) {
        if sc {
            ef_chk(
                off >= 0 && add >= 0 && off.checked_add(add).is_some_and(|n| n <= cap),
                "tok OOB",
            );
        }
    }

    #[inline(always)]
    fn ef_tp_chk(tpo: isize, tpc: i32, mr: i32, mib_l2: i32) -> isize {
        ef_chk(tpc >= 0 && (0..=30).contains(&mib_l2), "tp");
        let tp_cap = isize::try_from(
            ((i64::from(mr) + (1_i64 << mib_l2) - 1) >> mib_l2)
                .checked_mul(4096)
                .unwrap_or(-1),
        )
        .unwrap_or(-1);
        let tpc_i = isize::try_from(tpc).unwrap_or(-1);
        ef_chk(
            tpo >= 0
                && tpc_i >= 0
                && tp_cap >= 0
                && tpo.checked_add(tpc_i).is_some_and(|n| n <= tp_cap),
            "tp OOB",
        );
        tpc_i
    }

    #[inline(always)]
    fn ef_tok_diff(sc: bool, diff: isize, cap: isize) -> i32 {
        ef_chk(diff >= 0 && (!sc || diff <= cap), "TokEnd diff");
        diff as i32
    }

    #[inline(always)]
    fn ef_grid_ok(r: i32, k: i32, mr: i32, mc: i32, g: i32, gs: i32) -> isize {
        ef_chk(
            r >= 0 && k >= 0 && r < mr && k < mc && g >= 0 && g < gs,
            "g_at",
        );
        g as isize
    }

    #[inline(always)]
    fn ef_grad_dims(sb: BLOCK_SIZE, ssx: i32, ssy: i32) -> (i32, i32) {
        use crate::av1::common::common_data::{block_size_high, block_size_wide};
        let i = sb as usize;
        if i >= BLOCK_SIZES_ALL as usize || !(0..=1).contains(&ssx) || !(0..=1).contains(&ssy) {
            fail_ef("grad sb/ss");
        }
        (
            i32::from(block_size_wide[i]) >> ssx,
            i32::from(block_size_high[i]) >> ssy,
        )
    }

    #[inline(always)]
    fn ef_grad_cap(sb: BLOCK_SIZE, ssx: i32, ssy: i32, st: i32) -> (usize, usize) {
        let (sw, sh) = ef_grad_dims(sb, ssx, ssy);
        let glen = ef_mul(sw, sh);
        let slen = if sh > 0 && st >= sw {
            usize::try_from(sh - 1)
                .ok()
                .and_then(|r| usize::try_from(st).ok().and_then(|s| r.checked_mul(s)))
                .and_then(|v| v.checked_add(sw as usize))
                .unwrap_or(0)
        } else {
            0
        };
        (slen, glen)
    }

    #[inline(always)]
    fn ef_px_off(sb: BLOCK_SIZE, ssx: i32, ssy: i32, st: i32, r: i32, c: i32) -> isize {
        let (sw, sh) = ef_grad_dims(sb, ssx, ssy);
        ef_chk(
            (0..sh).contains(&r) && (0..sw).contains(&c) && st >= sw,
            "px oob",
        );
        i64::from(r)
            .checked_mul(i64::from(st))
            .and_then(|v| v.checked_add(i64::from(c)))
            .and_then(|v| isize::try_from(v).ok())
            .unwrap_or_else(|| fail_ef("px off"))
    }

    #[inline(always)]
    fn ef_ducky_cap(mr: i32, mc: i32, ms: i32, l2: i32) -> usize {
        if !(0..=30).contains(&l2) {
            return 0;
        }
        let sbr = (i64::from(mr) + i64::from(ms) - 1) >> l2;
        let sbc = (i64::from(mc) + i64::from(ms) - 1) >> l2;
        usize::try_from(sbr)
            .ok()
            .and_then(|a| usize::try_from(sbc).ok().and_then(|b| a.checked_mul(b)))
            .unwrap_or(0)
    }

    /// `(r, k)` is the origin of a superblock in row `row` of the tile and in the frame.
    #[inline(always)]
    fn ef_sb_ok(mib: i32, row: i32, ti: &TileInfo, mp: &CommonModeInfoParams, r: i32, k: i32) {
        ef_chk(
            r == row
                && (ti.mi_row_start.max(0)..ti.mi_row_end.min(mp.mi_rows)).contains(&r)
                && (ti.mi_col_start.max(0)..ti.mi_col_end.min(mp.mi_cols)).contains(&k)
                && (r | k) & (mib - 1) == 0,
            "SB OOB",
        );
    }

    /// Checked index of cell `(r, k)` in the mode-info grid.
    #[inline(always)]
    fn ef_cell(mp: &CommonModeInfoParams, r: i32, k: i32) -> isize {
        let g = mi_grid_idx(mp, r, k);
        ef_grid_ok(r, k, mp.mi_rows, mp.mi_cols, g, mp.mi_grid_size)
    }

    /// Checked index of tile `(r, k)` in `tile_data`.
    #[inline(always)]
    fn ef_tile_idx(ts: &CommonTileParams, allocated: i32, r: i32, k: i32) -> usize {
        ef_chk(
            (0..ts.rows).contains(&r) && (0..ts.cols).contains(&k),
            "tile OOB",
        );
        ef_idx(r as usize * ts.cols as usize + k as usize, allocated)
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn row_brw<'a>(e: &'a mut RowEnv<'_>, req: RB<'_>) -> RBO<'a> {
        use crate::platform::{sync_op as sop, SyncOp};
        use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
        use aom_internal_error as ierr;
        use av1_adjust_q_from_delta_q_res as adjq;
        use av1_alloc_pc_tree_node as apc;
        use av1_block_wavelet_energy_level as bwel;
        use av1_compute_q_from_energy_level_deltaq_mode as cqel;
        use av1_free_pc_tree_recursive as fpc;
        use av1_get_cb_coeff_buffer as gcb;
        use av1_get_q_for_deltaq_objective as qobj;
        use av1_get_q_for_hdr as qhdr;
        use av1_get_sbq_perceptual_ai as qai;
        use av1_get_sbq_user_rating_based as qusr;
        use av1_get_sbq_variance_boost as qvb;
        use av1_init_plane_quantizers as ipq;
        use av1_invalid_rd_stats as irds;
        use av1_log_block_var as lbv;
        use av1_set_cost_upd_freq as scuf;
        use av1_set_offsets as so;
        use av1_setup_src_planes as ssp;
        use av1_tpl_rdmult_setup_sb as trsb;
        use av1_tpl_stats_ready as tsr;
        use is_frame_tpl_eligible as tple;
        use is_gradient_caching_for_hog_enabled as ghog;
        use is_src_var_for_4x4_sub_blocks_caching_enabled as sv4;
        use ptr::null_mut as nm;
        use reset_mb_rd_record as rmrr;
        use CONVERT_TO_SHORTPTR as c2s;
        use RB as R;
        use RBO as O;
        use RF as F;
        const K: usize = 16384;
        const ME: aom_codec_err_t = AOM_CODEC_MEM_ERROR;
        let (c, td, t, tr_i, tc_i) = (e.p.cpi, e.p.td, e.p.tile, e.p.tr, e.p.tc);
        let e_row = e.p.mi_row;
        match &req {
            R::Pr0(g) => ef_chk(*g < MAX_STATIC_GF_GROUP_LENGTH as usize, "Pr0 OOB"),
            R::SvcK(tl) => ef_chk(
                *tl >= 0 && *tl < MAX_NUM_OPERATING_POINTS as isize,
                "SvcK OOB",
            ),
            R::TokStart(_, off) => ef_chk(
                (0..MAX_TILE_ROWS as i32).contains(&tr_i)
                    && (0..MAX_TILE_COLS as i32).contains(&tc_i)
                    && *off >= 0,
                "TokStart",
            ),
            R::TokEnd(_) => ef_chk(
                (0..MAX_TILE_ROWS as i32).contains(&tr_i)
                    && (0..MAX_TILE_COLS as i32).contains(&tc_i),
                "TokEnd",
            ),
            R::GradU8(i, _, g) | R::GradU16(i, _, g) => ef_chk(*i < 2 && *g <= K, "Grad OOB"),
            R::PxU8(i, r, c) | R::PxU16(i, r, c) => ef_chk(*i < 2 && *r >= 0 && *c >= 0, "Px OOB"),
            R::GSet(i, k, _) => ef_chk(*i < 2 && *k < K, "GSet OOB"),
            R::TplF(f) | R::TplSl(f, _) => ef_chk(*f < MAX_TPL_FRAME_IDX as usize, "Tpl OOB"),
            _ => {}
        }
        // SAFETY: `RowEnv::new` guarantees valid `cpi`, thread-local `td`, and tile `t` for `'a`;
        // shared parents (`cpi`, `common`, `tile`, `ppi`, `gf_group`) are never whole-struct borrowed;
        // every index, slice length, offset, and nullable sub-pointer is validated via `ef_nn`/`ef_idx`/`ef_len`.
        unsafe {
            let (cm, x) = (&raw mut (*c).common, &raw mut (*td).mb);
            let (ti, mi) = (&raw const (*t).tile_info, &raw const (*cm).mi_params);
            let (xd, sp, p) = (&raw mut (*x).e_mbd, ef_nn((*cm).seq_params), (*c).ppi);
            // Monochrome gradient buffers have no chroma part, and samples are read
            // at the width the current buffer stores them in.
            // The source planes point at this superblock only between the request that
            // set them up and the next class C request.
            let src_set = e.src_set;
            let src_ok = || {
                ef_chk(src_set, "source planes not set up");
                ef_nn((*x).plane[0].src.buf);
            };
            let sb_ok = |r: i32, k: i32| ef_sb_ok((*sp).mib_size, e_row, &*ti, &*mi, r, k);
            let g_at = |r: i32, k: i32| ef_cell(&*mi, r, k);
            let gpl = |i: usize, hbd: bool| {
                src_ok();
                ef_chk(i == 0 || (*sp).monochrome == 0, "grad plane");
                ef_chk((is_cur_buf_hbd(xd) != 0) == hbd, "sample size");
            };
            let (pl, g0) = (&(*x).plane, (*x).pixel_gradient_info);
            let dq = (*c).ducky_encode_info.frame_info.superblock_encode_qindex;
            let gcap = |i: usize| {
                ef_grad_cap(
                    (*sp).sb_size,
                    (*xd).plane[i].subsampling_x,
                    (*xd).plane[i].subsampling_y,
                    pl[i].src.stride,
                )
            };
            let pxo = |i: usize, r, k| {
                ef_px_off(
                    (*sp).sb_size,
                    (*xd).plane[i].subsampling_x,
                    (*xd).plane[i].subsampling_y,
                    pl[i].src.stride,
                    r,
                    k,
                )
            };
            let sb_buf = |k: SbBufKind| match k {
                SbBufKind::Cache => &raw mut (*x).sb_stats_cache,
                SbBufKind::FpStats => &raw mut (*x).sb_fp_stats,
            };
            match req {
                R::Td => O::Td(&mut *td),
                R::RA0 => O::RA0(
                    (&mut *td, &(*c).oxcf, &(*c).sf, &*sp, &*ti),
                    (&(*cm).quant_params, &(*cm).delta_q_info, &(*cm).mi_params),
                    (&(*cm).current_frame, &(*cm).features, &(*cm).tiles),
                    (&(*c).rc, &(*c).svc),
                ),
                R::RA1 => O::RA1(&(*cm).mi_params),
                R::RB0 => O::RB0(&(*c).token_info),
                R::Dfi => O::Dfi(&(*c).ducky_encode_info.frame_info),
                R::RB1 => O::B2((*c).mt_info.row_mt_enabled, (*t).allow_update_cdf != 0),
                R::RB1b => O::B(!p.is_null()),
                R::RB2 => O::B((*c).cb_delta_rdmult_enabled != 0),
                R::RB2b => O::B((*c).use_ducky_encode != 0),
                R::RB3 => O::B(!(*c).src_sad_blk_64x64.is_null()),
                R::RB3b => O::B(!(*c).svc.layer_context.is_null()),
                R::RB4 => O::I2((*c).use_screen_content_tools, (*c).gf_frame_index as i32),
                R::RB5 => O::I3((*cm).width, (*cm).height, (*c).svc.temporal_layer_id),
                R::Pr0(g) => O::Pr0((*ef_nn(p)).gf_group.size, (*p).gf_group.update_type[g]),
                R::Pr1 => O::Pr1((*ef_nn(p)).rtc_ref.non_reference_frame, (*p).use_svc != 0),
                R::SvcK(tl) => O::B(
                    (*ef_nn((*c).svc.layer_context)
                        .add(ef_idx(tl as usize, (*c).svc.num_allocated_layers)))
                    .is_key_frame
                        != 0,
                ),
                R::TokStart(sbr, off) => {
                    let (tk, sc, sbr_n) = (
                        &(*c).token_info,
                        (*cm).features.allow_screen_content_tools,
                        sb_rows_in_tile((*sp).mib_size_log2, &*ti),
                    );
                    let (rt, bs, tp) = (
                        ef_nn(tk.tile_tok[0][0]),
                        ef_nn(tk.tile_tok[tr_i as usize][tc_i as usize]),
                        tk.tplist[tr_i as usize][tc_i as usize],
                    );
                    ef_chk(
                        i64::from(sbr) << (*sp).mib_size_log2
                            == i64::from(e_row - (*ti).mi_row_start),
                        "token row",
                    );
                    ef_tok_chk(
                        sc,
                        if sc { bs.offset_from(rt) } else { 0 },
                        off,
                        tk.tokens_allocated as isize,
                    );
                    (e.tok, e.tok_row) = (if sc { bs.offset(off) } else { rt }, Some(sbr));
                    if !tp.is_null() {
                        (*tp.offset(ef_sbr_ok(sbr, sbr_n))).start = e.tok;
                    }
                    O::B(!tp.is_null())
                }
                R::TokEnd(sbr) => {
                    // Any other row may hold a start from an older token buffer.
                    ef_chk(e.tok_row == Some(sbr), "TokEnd without TokStart");
                    let (tk, sc, sbr_n) = (
                        &(*c).token_info,
                        (*cm).features.allow_screen_content_tools,
                        sb_rows_in_tile((*sp).mib_size_log2, &*ti),
                    );
                    let slot = &mut *ef_nn(tk.tplist[tr_i as usize][tc_i as usize])
                        .offset(ef_sbr_ok(sbr, sbr_n));
                    let (cur, st) = (ef_nn(e.tok), ef_nn(slot.start));
                    let d = if !sc && cur == st {
                        0
                    } else {
                        ef_tok_diff(sc, cur.offset_from(st), tk.tokens_allocated as isize)
                    };
                    (slot.count = d as u32, O::I32(d)).1
                }
                R::Seg => O::Seg(
                    &(*cm).seg,
                    !(*c).enc_seg.map.is_null(),
                    !(*cm).last_frame_seg_map.is_null(),
                ),
                R::GradU8(i, n, g) => {
                    gpl(i, false);
                    let (sc, gc) = gcap(i);
                    O::GU8((
                        sl(ef_nnc(pl[i].src.buf), ef_len(n, sc)),
                        slm(ef_nn(g0).add(i * K).cast(), ef_len(g, gc)),
                    ))
                }
                R::GradU16(i, n, g) => {
                    gpl(i, true);
                    let (sc, gc) = gcap(i);
                    O::GU16((
                        sl(c2s(ef_nn(pl[i].src.buf)), ef_len(n, sc)),
                        slm(ef_nn(g0).add(i * K).cast(), ef_len(g, gc)),
                    ))
                }
                R::PxU8(i, r, k) => {
                    gpl(i, false);
                    O::U8(*ef_nnc(pl[i].src.buf).offset(pxo(i, r, k)))
                }
                R::PxU16(i, r, k) => {
                    gpl(i, true);
                    O::U16(*c2s(ef_nn(pl[i].src.buf)).offset(pxo(i, r, k)))
                }
                R::GSet(i, k, v) => {
                    ef_chk(i == 0 || (*sp).monochrome == 0, "grad plane");
                    O::S(ef_nn(g0).add(i * K + k).write(v))
                }
                R::SrcVar(n) => {
                    let (w, h) = ef_grad_dims((*sp).sb_size, 0, 0);
                    let cells = ef_mul(w, h) / 16;
                    O::SV(slm(
                        ef_nn((*x).src_var_info_of_4x4_sub_blocks).cast(),
                        ef_len(n, cells),
                    ))
                }
                R::Dq(i) => O::I32(*ef_nnc(dq).add(ef_idx_u(
                    i,
                    ef_ducky_cap(
                        (*mi).mi_rows,
                        (*mi).mi_cols,
                        (*sp).mib_size,
                        (*sp).mib_size_log2,
                    ),
                ))),
                R::TplD => O::TplD(&(*ef_nn(p)).tpl_data, (*c).gf_frame_index as i32),
                R::SrW => O::I32((*cm).superres_upscaled_width),
                R::SrD => O::U8((*cm).superres_scale_denominator),
                R::TplF(f) => O::TplF(&*ef_nn((*ef_nn(p)).tpl_data.tpl_frame).add(f)),
                R::TplSl(f, n) => {
                    let tf = &*ef_nn((*ef_nn(p)).tpl_data.tpl_frame).add(f);
                    O::TplS(sl(
                        ef_nnc(tf.tpl_stats_ptr),
                        ef_len(n, ef_mul(tf.width, tf.height)),
                    ))
                }
                R::Cdef(mr, mc, r, k) => {
                    sb_ok(mr, mc);
                    let n = ((*sp).mib_size / MI_SIZE_64X64).max(1);
                    ef_chk((0..n).contains(&r) && (0..n).contains(&k), "cdef cell");
                    let g = i64::from(mi_grid_idx(&*mi, mr, mc))
                        + i64::from(r * MI_SIZE_64X64) * i64::from((*mi).mi_stride)
                        + i64::from(k * MI_SIZE_64X64);
                    let i = usize::try_from(g).unwrap_or(usize::MAX);
                    O::Cdef(
                        (*ef_nn((*mi).mi_grid_base).add(ef_idx(i, (*mi).mi_grid_size))).as_mut(),
                    )
                }
                R::XdSj => {
                    O::B((*ef_nn((*xd).error_info as *mut aom_internal_error_info)).setjmp != 0)
                }
                R::Sad64(n) => O::Sad(sl(
                    ef_nnc((*c).src_sad_blk_64x64),
                    ef_len_i(n, (*c).src_sad_blk_alloc_size),
                )),
                R::SadLen => O::I32((*c).src_sad_blk_alloc_size),
                R::CurMi => {
                    ef_chk(e.mi_set, "mode info not set up");
                    O::MiA(&mut *ef_nn(*ef_nn((*xd).mi)))
                }
                R::Hbd => {
                    src_ok();
                    O::B(is_cur_buf_hbd(xd) != 0)
                }
                R::F(call) => {
                    let (mut b, mut i, mut u) = (false, 0i32, 0u8);
                    let (sb, mp, rmt) = (
                        (*sp).sb_size,
                        &raw mut (*cm).mi_params,
                        &raw const (*c).mt_info.enc_row_mt,
                    );
                    let (mrd, pst) = (
                        (*x).txfm_search_info.mb_rd_record,
                        (*c).sf.part_sf.partition_search_type,
                    );
                    // Superblock requests take the origin of a superblock inside this row of
                    // the tile: every callee indexes frame-sized maps from it.
                    match &call {
                        F::Scuf(r, k)
                        | F::Gcb(r, k)
                        | F::Gseg(_, r, k)
                        | F::Ssp(_, r, k)
                        | F::Qobj(r, k)
                        | F::Qai(r, k)
                        | F::Qusr(r, k)
                        | F::Qhdr(r, k)
                        | F::So(r, k)
                        | F::Trsb(r, k) => sb_ok(*r, *k),
                        _ => {}
                    }
                    if let F::Ssp(b2, ..) = &call {
                        ef_chk(usize::from(*b2) < BLOCK_SIZES_ALL as usize, "bsize OOB");
                    }
                    match call {
                        F::NoStats => b = has_no_stats_stage(c) != 0,
                        F::MtExit => {
                            let mtx = ef_nn((*rmt).mutex_);
                            sop(SyncOp::MutexLock(mtx));
                            b = (*rmt).row_mt_exit;
                            sop(SyncOp::MutexUnlock(mtx));
                        }
                        F::Scuf(r, col) => scuf(c, td, ti, r, col),
                        F::Gcb(r, col) => {
                            ef_nn((*c).coeff_buffer_base);
                            (*x).cb_coef_buff = gcb(c, r, col);
                        }
                        F::Gseg(enc, r, col) => {
                            ef_chk(
                                r >= 0 && col >= 0 && r < (*mp).mi_rows && col < (*mp).mi_cols,
                                "gseg",
                            );
                            // The map of the previous frame keeps the size of that frame.
                            let map = if enc {
                                (*c).enc_seg.map
                            } else {
                                let pf = ef_nnc((*cm).prev_frame);
                                ef_chk(
                                    (*pf).seg_map == (*cm).last_frame_seg_map
                                        && ef_mul((*pf).mi_rows, (*pf).mi_cols)
                                            >= ef_mul((*mp).mi_rows, (*mp).mi_cols),
                                    "previous segment map",
                                );
                                (*cm).last_frame_seg_map
                            };
                            u = get_segment_id(mp, ef_nnc(map), sb, r, col);
                        }
                        F::Ghog => b = ghog(c),
                        F::Sv4 => b = sv4(c),
                        F::Ssp(bs2, r, col) => {
                            ssp(x, ef_nnc((*c).source), r, col, av1_num_planes(cm), bs2);
                            e.src_set = true;
                        }
                        F::Bwel => i = (src_ok(), bwel(c, x, sb)).1,
                        F::Lbv => i = (src_ok(), lbv(c, x, sb)).1,
                        F::Cqel(en) => i = cqel(c, en),
                        F::Qobj(r, col) => i = qobj(c, td, ptr::null_mut(), sb, r, col),
                        F::Qai(r, col) => i = qai(c, sb, r, col),
                        F::Qusr(r, col) => i = qusr(c, r, col),
                        F::Qhdr(r, col) => i = qhdr(c, x, sb, r, col),
                        F::Qvb => i = (src_ok(), qvb(c, x)).1,
                        F::Adjq(res, cbq, q) => i = adjq(res, cbq, q),
                        F::So(r, col) => {
                            (ef_nnc((*c).source), ef_nn((*cm).cur_frame));
                            (ef_nn((*mp).mi_alloc), ef_nn((*mp).tx_type_map));
                            ef_nn((*c).mbmi_ext_info.frame_base);
                            g_at(r, col);
                            so(c, ti, x, r, col, sb);
                            (e.src_set, e.mi_set) = (true, true);
                        }
                        F::Ipq(sid) => {
                            ef_chk((0..MAX_SEGMENTS as i32).contains(&sid), "Ipq OOB");
                            ipq(c, x, sid, 0)
                        }
                        F::Tsr(fi) => {
                            let fi = ef_idx(fi as usize, MAX_TPL_FRAME_IDX) as i32;
                            let tpl = &raw const (*ef_nn(p)).tpl_data;
                            ef_chk(
                                (*tpl).ready == 0 || !(*tpl).tpl_frame.is_null(),
                                "null tpl_frame",
                            );
                            b = tsr(tpl, fi) != 0
                        }
                        F::Tple(fi) => {
                            b = tple(
                                &raw const (*ef_nn(p)).gf_group,
                                ef_idx(fi as usize, MAX_STATIC_GF_GROUP_LENGTH) as u8,
                            ) != 0
                        }
                        F::Trsb(r, col) => {
                            let gi = i32::from((*c).gf_frame_index);
                            if gi < MAX_TPL_FRAME_IDX {
                                let tf = ef_nn((*ef_nn(p)).tpl_data.tpl_frame);
                                if (*tf.add(gi as usize)).is_valid != 0 {
                                    ef_nn((*c).tpl_rdmult_scaling_factors);
                                    ef_nn((*p).tpl_sb_rdmult_scaling_factors);
                                }
                            }
                            trsb(c, x, sb, r, col);
                        }
                        F::Rmrr => {
                            if !mrd.is_null() {
                                rmrr(mrd);
                            }
                        }
                        F::Irds(rc) => irds(rc),
                        F::CbOff => set_cb_offsets((&raw mut (*x).cb_offset).cast(), 0, 0),
                        F::Apc => (*td).pc_root = apc(sb),
                        F::XdErr(m) => ierr(
                            ef_nn((*xd).error_info as *mut _),
                            ME,
                            c"%.*s".as_ptr(),
                            m.len() as i32,
                            m.as_ptr(),
                        ),
                        F::Fpc => {
                            let root = ::core::mem::replace(&mut (*td).pc_root, nm());
                            if !root.is_null() {
                                fpc(root, av1_num_planes(cm), 0, 0, pst);
                            }
                        }
                        F::FreeSb(kind) => aom_free(sb_buf(kind).replace(nm()).cast()),
                    }
                    O::F(RFO { b, i, u })
                }
            }
        }
    }

    /// Requests that are only sound at the right point of the superblock loop.
    ///
    /// # Safety
    ///
    /// On top of the contract of `RowEnv::new`, `(r, k)` is the origin of the superblock being
    /// encoded, and the superblocks above, above right and left of it in the tile are finished:
    /// this worker encoded them or waited for them with `SyncRd`. Per request:
    ///
    /// - `SyncRd(row, col)`, `SyncWr(row, col, cols)`: `row` is this superblock row of the tile.
    ///   `SyncWr` comes after the last access to superblock `col`, which other workers read then.
    /// - `CtxLoad`, `CtxAvg`, `CtxSave`: the row above saved this entry and its worker is past it,
    ///   or for `CtxSave` no other worker reads the entry before the next `SyncWr`.
    /// - `FillLf`: no other worker uses the cells. Like the original it indexes `mi_alloc` with
    ///   grid positions.
    /// - `Sfp`, `Vbp`: `RowOp::SetOffsets` ran for this superblock.
    /// - `Nrup`, `Rup`: the partitioning of this superblock is set, `td.pc_root` is a tree for its
    ///   size, and the quantizers are set up for its segment.
    /// - `Rpp`: `td.pc_root` is an unused tree for its size, `td.sms_root` is a live tree for the
    ///   superblock size, and the quantizers and the partition size limits in `td.mb.sb_enc` are
    ///   set. `td.sms_root` may hold the results of an earlier search, and the QP sweep relies
    ///   on that: they are valid partition types or `PARTITION_INVALID`, and the search takes them
    ///   as hints.
    /// - `Gtpl`, `Gpf`, `Isms`, `Scs`: nothing beyond the superblock.
    /// - `Rsms`: no reference into the motion-search tree is live.
    /// - `Bsb`: the buffer of that kind is allocated.
    /// - `Restore`, `RestoreKeepQ`: `Bsb` filled the buffer of that kind for this superblock.
    /// - `Imf`: no other worker uses the tile.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) unsafe fn row_c(e: &mut RowEnv<'_>, call: RC<'_>) -> BLOCK_SIZE {
        use av1_avg_cdf_symbols as acdf;
        use av1_backup_sb_state as bsb;
        use av1_choose_var_based_partitioning as vbp;
        use av1_get_max_min_partition_features as gpf;
        use av1_get_tpl_stats_sb as gtpl;
        use av1_init_simple_motion_search_mvs_for_sb as isms;
        use av1_inter_mode_data_fit as imf;
        use av1_nonrd_use_partition as nrup;
        use av1_predict_max_partition as pmp;
        use av1_rd_pick_partition as rpp;
        use av1_rd_use_partition as rup;
        use av1_reset_mbmi as rmi;
        use av1_reset_simple_motion_tree_partition as rsms;
        use av1_restore_sb_state as rsb;
        use av1_set_fixed_partitioning as sfp;
        use av1_source_content_sb as scs;
        use RC as C;
        // These move the plane and mode-info pointers of the thread data to other blocks.
        (e.src_set, e.mi_set) = (false, false);
        // SAFETY: `RowEnv::new` and the caller guarantee the state named above; indices and
        // pointers that can be checked here still are.
        unsafe {
            let (c, td, t, tok) = (e.p.cpi, e.p.td, e.p.tile, &raw mut e.tok);
            let (cm, x) = (&raw mut (*c).common, &raw mut (*td).mb);
            let (ti, sr) = (&raw const (*t).tile_info, &raw mut (*t).row_mt_sync);
            let (xd, sp, mp) = (
                &raw mut (*x).e_mbd,
                ef_nn((*cm).seq_params),
                &raw mut (*cm).mi_params,
            );
            let (sb, pc, sms, rmt) = (
                (*sp).sb_size,
                (*td).pc_root,
                (*td).sms_root,
                &raw const (*c).mt_info.enc_row_mt,
            );
            let g_at = |r: i32, k: i32| ef_nn((*mp).mi_grid_base).offset(ef_cell(&*mp, r, k));
            let ctx = |i: i32, msg: &str| {
                ef_chk(
                    (0..sb_cols_in_tile((*sp).mib_size_log2, &*ti)).contains(&i),
                    msg,
                );
                (ef_nn((*xd).tile_ctx), ef_nn((*x).row_ctx).add(i as usize))
            };
            // One superblock can emit `min(planes, 2)` tokens per luma sample.
            let tok_ok = || {
                ef_nn(pc);
                if (*cm).features.allow_screen_content_tools {
                    let tk = &raw const (*c).token_info;
                    let need = ef_mul((*sp).mib_size * 4, (*sp).mib_size * 4)
                        * av1_num_planes(cm).clamp(1, 2) as usize;
                    ef_tok_chk(
                        true,
                        ef_nn(*tok).offset_from(ef_nn((*tk).tile_tok[0][0])),
                        need as isize,
                        (*tk).tokens_allocated as isize,
                    );
                }
            };
            let sb_buf = |k: SbBufKind| match k {
                SbBufKind::Cache => &raw mut (*x).sb_stats_cache,
                SbBufKind::FpStats => &raw mut (*x).sb_fp_stats,
            };
            let restore = |kind: SbBufKind, r: i32, k: i32| {
                rmi(mp, sb, r, k);
                rsb(ef_nn(*sb_buf(kind)), c, td, t, r, k);
            };
            match call {
                C::SyncRd(r, cw) => (*rmt).sync_read_ptr.expect("nn")(sr, r, cw),
                C::SyncWr(r, col, cols) => (*rmt).sync_write_ptr.expect("nn")(sr, r, col, cols),
                C::CtxLoad(i) => {
                    let (tc, rc) = ctx(i, "CopyRowCtx0: invalid");
                    tc.copy_from(rc, 1)
                }
                C::CtxSave(i) => {
                    let (tc, rc) = ctx(i, "SaveRowCtx: OOB");
                    rc.copy_from(tc, 1)
                }
                C::CtxAvg(i) => {
                    let (tc, rc) = ctx(i, "AvgRowCtx: OOB");
                    acdf(tc, rc, AVG_CDF_WEIGHT_LEFT, AVG_CDF_WEIGHT_TOP_RIGHT)
                }
                C::FillLf(r, k, dlf, n) => {
                    let m = (*sp).mib_size;
                    for y in r..(r + m).min((*mp).mi_rows) {
                        for z in k..(k + m).min((*mp).mi_cols) {
                            let g = ef_idx(mi_grid_idx(&*mp, y, z) as usize, (*mp).mi_alloc_size);
                            let cell = &mut *ef_nn((*mp).mi_alloc).add(g);
                            cell.delta_lf_from_base = dlf;
                            cell.delta_lf[..n].fill(dlf);
                        }
                    }
                }
                C::Isms(r, k) => isms(c, ti, x, sms, r, k),
                C::Scs(r, k) => scs(c, x, t, r, k),
                C::Sfp(r, k, bs) => sfp(c, ti, g_at(r, k), r, k, bs),
                C::Vbp(r, k) => _ = vbp(c, ti, td, x, r, k),
                C::Nrup(r, k) => (tok_ok(), nrup(c, td, t, g_at(r, k), tok, r, k, sb, pc)).1,
                C::Rup(r, k) => {
                    let (mut dr, mut dd) = (0i32, 0i64);
                    tok_ok();
                    rup(c, td, t, g_at(r, k), tok, r, k, sb, &mut dr, &mut dd, 1, pc)
                }
                C::Gtpl(r, k) => gtpl(c, sb, r, k, &raw mut (*x).sb_enc),
                C::Rsms => rsms(sms, sb),
                C::Gpf(r, k) => {
                    let mut f = [0.0f32; 13];
                    gpf(c, x, r, k, f.as_mut_ptr());
                    return pmp(c, x, f.as_ptr());
                }
                C::Bsb(kind, r, k) => bsb(ef_nn(*sb_buf(kind)), c, td, t, r, k),
                C::Restore(kind, r, k) => restore(kind, r, k),
                C::RestoreKeepQ(kind, r, k) => {
                    let i = ef_idx(alloc_mi_idx(&*mp, r, k) as usize, (*mp).mi_alloc_size);
                    let mi = ef_nn((*mp).mi_alloc).add(i);
                    let q = (*mi).current_qindex;
                    restore(kind, r, k);
                    (*mi).current_qindex = q;
                }
                C::Rpp(r, k, d, m) => {
                    tok_ok();
                    let (z, n) = (ptr::null_mut(), ptr::null_mut());
                    _ = rpp(c, td, t, tok, r, k, sb, d, *d, pc, sms, z, m, n)
                }
                C::Imf => imf(t, (*x).rdmult),
            }
        }
        BLOCK_INVALID
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn row_ffi(e: &mut RowEnv<'_>, call: RF<'_>) -> RFO {
        let RBO::F(o) = row_brw(e, RB::F(call)) else {
            unreachable!()
        };
        o
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn frm_brw<'a>(e: &'a mut FrameEnv<'_>, req: FB<'_>) -> FBO<'a> {
        use ::core::slice::from_raw_parts_mut as slm;
        use aom_internal_error as ierr;
        use av1_add_to_hash_map_by_row_with_precal_data as addh;
        use av1_alloc_pc_tree_node as apc;
        use av1_free_pc_tree_recursive as fpc;
        use av1_generate_block_2x2_hash_value as gh2;
        use av1_generate_block_hash_value as ghv;
        use av1_get_mv_projection as mvp;
        use av1_get_q_for_deltaq_objective as qobj;
        use av1_hash_table_create as htc;
        use av1_hash_table_destroy as htd;
        use av1_hash_table_init as hti;
        use av1_row_mt_mem_dealloc as rmd;
        use av1_set_ref_frame as srf;
        use av1_setup_frame_buf_refs as sfbr;
        use av1_setup_frame_sign_bias as sfsb;
        use av1_setup_skip_mode_allowed as ssma;
        use av1_tile_init as ti;
        use av1_tpl_stats_ready as tsr;
        use enforce_max_ref_frames as emrf;
        use get_ref_frame_buf as grfb;
        use get_relative_dist as grd;
        use gm_get_motion_vector as gmmv;
        use is_coded_lossless as icl;
        use is_stat_consumption_stage_twopass as sc2p;
        use is_stat_generation_stage as sgs;
        use lower_mv_precision as lmp;
        use ptr::write_bytes as wb;
        use FB as B;
        use FBO as O;
        use FF as F;
        const ME: aom_codec_err_t = AOM_CODEC_MEM_ERROR;
        let c = e.cpi;
        match &req {
            B::PpiU(i) | B::PpiG(i) | B::PpiP(i) => {
                ef_chk(*i < MAX_STATIC_GF_GROUP_LENGTH as usize, "gf OOB")
            }
            B::WpVal(u) | B::PTx(u) | B::POb(u) | B::PWp(u) | B::PIn(u) => {
                ef_chk(*u < 7, "prob OOB")
            }
            B::TplF(f) | B::TplS(f, _) => ef_chk(*f < MAX_TPL_FRAME_IDX as usize, "tpl OOB"),
            _ => {}
        }
        // SAFETY: `FrameEnv::new` guarantees exclusive valid `cpi` for `'a` outside tile-MT workers;
        // shared `ppi` is never whole-struct borrowed (disjoint leaf access only); every index and nullable ptr is checked via `ef_nn`/`ef_idx`/`ef_len`.
        unsafe {
            let (cm, p, td) = (&raw mut (*c).common, (*c).ppi, &raw mut (*c).td);
            let mp = &raw const (*cm).mi_params;
            match req {
                B::Cpi => O::Cpi(&mut *c),
                B::Seq => O::Seq(&*ef_nnc((*cm).seq_params)),
                B::TileFc(i) => O::TileFc(
                    &mut *ef_nn((*c).tile_data).add(ef_idx(i, (*c).allocated_tiles)),
                    &*ef_nnc((*cm).fc),
                ),
                B::CurPrev => {
                    let (cf, pf) = (ef_nn((*cm).cur_frame), (*cm).prev_frame);
                    ef_chk(cf != pf, "current frame is its own predecessor");
                    O::CurPrev(&mut *cf, pf.as_ref())
                }
                B::Cyc => O::Cyc(&mut *ef_nn((*c).cyclic_refresh)),
                B::Cnt => O::Cnt(&mut *ef_nn((*td).counts)),
                B::CmSj => O::B((*ef_nn((*cm).error)).setjmp != 0),
                B::PpiU(i) => {
                    O::I(get_frame_update_type(&raw const (*ef_nn(p)).gf_group, i as i32) as i32)
                }
                B::PpiG(i) => O::U8((*ef_nn(p)).gf_group.update_type[i]),
                B::PpiP(i) => O::B((*ef_nn(p)).gf_group.frame_parallel_level[i] > 0),
                B::WpVal(ut) => O::I((*ef_nn(p)).frame_probs.warped_probs[ut]),
                B::TplD => O::TplD(&(*ef_nn(p)).tpl_data),
                B::TplF(f) => O::TplF(&*ef_nn((*ef_nn(p)).tpl_data.tpl_frame).add(f)),
                B::TplS(f, i) => {
                    let tf = &*ef_nn((*ef_nn(p)).tpl_data.tpl_frame).add(f);
                    O::TplS(
                        &*ef_nnc(tf.tpl_stats_ptr).add(ef_idx_u(i, ef_mul(tf.width, tf.height))),
                    )
                }
                B::Mv(v) => O::Mv(v.as_mv),
                B::RmI(i) => O::U32(
                    (*ef_nnc((*cm).tpl_mvs).add(ef_idx(i, (*cm).tpl_mvs_mem_size)))
                        .mfmv0
                        .as_int,
                ),
                B::RmM(i) => O::Mv(
                    (*ef_nnc((*cm).tpl_mvs).add(ef_idx(i, (*cm).tpl_mvs_mem_size)))
                        .mfmv0
                        .as_mv,
                ),
                B::RmO(i) => O::I(i32::from(
                    (*ef_nnc((*cm).tpl_mvs).add(ef_idx(i, (*cm).tpl_mvs_mem_size)))
                        .ref_frame_offset,
                )),
                B::PTx(u) => O::PTx(&mut (*ef_nn(p)).frame_probs.tx_type_probs[u]),
                B::POb(u) => O::POb(&mut (*ef_nn(p)).frame_probs.obmc_probs[u]),
                B::PWp(u) => O::PWp(&mut (*ef_nn(p)).frame_probs.warped_probs[u]),
                B::PIn(u) => O::PIn(&mut (*ef_nn(p)).frame_probs.switchable_interp_probs[u]),
                B::SegMap(n) => O::Seg(slm(
                    ef_nn((*c).enc_seg.map),
                    ef_len(n, ef_mul((*mp).mi_rows, (*mp).mi_cols)),
                )),
                B::AdvTileTok(r, cl, ttok, tpc) => {
                    let (tk, sc) = (
                        &mut (*c).token_info,
                        (*cm).features.allow_screen_content_tools,
                    );
                    let (tr, tpr) = (tk.tile_tok[0][0], tk.tplist[0][0]);
                    ef_chk(
                        (0..MAX_TILE_ROWS as i32).contains(&r)
                            && (0..MAX_TILE_COLS as i32).contains(&cl),
                        "tile",
                    );
                    if tr.is_null() || tpr.is_null() {
                        return O::B(false);
                    }
                    let (pt, pl_) = (ef_nn(e.st.pre_tok), ef_nn(e.st.tplist));
                    let ttok_i = isize::try_from(ttok).unwrap_or(-1);
                    // The token list may have been allocated for a smaller frame, so its size is not
                    // known here: compute the positions without claiming that they are in bounds.
                    // `RowEnv::new` asks for that.
                    let n = |a: usize, b: usize, size| (a.wrapping_sub(b) / size) as isize;
                    ef_tok_chk(
                        sc,
                        if sc {
                            n(pt.addr(), tr.addr(), size_of::<TokenExtra>())
                        } else {
                            0
                        },
                        ttok_i,
                        tk.tokens_allocated as isize,
                    );
                    let tpc_i = ef_tp_chk(
                        n(pl_.addr(), tpr.addr(), size_of::<TokenList>()),
                        tpc,
                        (*mp).mi_rows,
                        (*(*cm).seq_params).mib_size_log2,
                    );
                    (e.st.pre_tok, e.st.tplist) = (
                        if sc { pt.wrapping_offset(ttok_i) } else { tr },
                        pl_.wrapping_offset(tpc_i),
                    );
                    // The first tile owns both allocations.
                    ef_chk(
                        (r, cl) != (0, 0) || (e.st.pre_tok, e.st.tplist) == (tr, tpr),
                        "first tile",
                    );
                    (
                        tk.tile_tok[r as usize][cl as usize],
                        tk.tplist[r as usize][cl as usize],
                    ) = (e.st.pre_tok, e.st.tplist);
                    O::B(true)
                }
                B::NewTiles(n) => {
                    // `FreeTileData` walks the entries and `TileFc` lends them, so they are valid
                    // before this returns.
                    ef_chk((*c).tile_data.is_null() && n >= 0, "NewTiles");
                    let sz = (n as usize).wrapping_mul(::core::mem::size_of::<TileDataEnc>());
                    let t = aom_memalign(32, sz).cast::<TileDataEnc>();
                    if t.is_null() {
                        return O::B(false);
                    }
                    wb(t, 0, n as usize);
                    ((*c).tile_data, (*c).allocated_tiles) = (t, n);
                    O::B(true)
                }
                B::NewToks(n) => {
                    let tk = &mut (*c).token_info;
                    ef_chk(tk.tile_tok[0][0].is_null(), "NewToks");
                    tk.tokens_allocated = n;
                    let sz = ::core::mem::size_of::<TokenExtra>();
                    tk.tile_tok[0][0] = aom_calloc(n as usize, sz).cast();
                    O::B(!tk.tile_tok[0][0].is_null())
                }
                B::NewTplist => {
                    let tk = &mut (*c).token_info;
                    ef_chk(tk.tplist[0][0].is_null(), "NewTplist");
                    let l2 = (*ef_nn((*cm).seq_params)).mib_size_log2;
                    let rows = ((*mp).mi_rows + (1 << l2) - 1) >> l2;
                    let sz = ::core::mem::size_of::<TokenList>();
                    tk.tplist[0][0] = aom_calloc((rows * 64 * 64) as usize, sz).cast();
                    O::B(!tk.tplist[0][0].is_null())
                }
                B::ZeroCnt => O::S(wb(ef_nn((*td).counts), 0, 1)),
                #[cfg(debug_assertions)]
                B::SrcPyr => O::B(!(*ef_nnc((*c).source)).y_pyramid.is_null()),
                B::F(call) => {
                    match &call {
                        F::Gm(s, a) => ef_chk(
                            *s < 8 && usize::from(a.1) < BLOCK_SIZES_ALL as usize,
                            "Gm OOB",
                        ),
                        F::Tsr(fi) => ef_chk((0..MAX_TPL_FRAME_IDX).contains(fi), "Tsr OOB"),
                        F::RefInfo(_) | F::Ssma | F::Sfsb | F::Emrf(..) => {
                            ef_map_ok(&(*cm).remapped_ref_idx)
                        }
                        #[cfg(debug_assertions)]
                        F::RefPyr(_) => ef_map_ok(&(*cm).remapped_ref_idx),
                        // Each step reads the plane the previous one wrote, so order matters.
                        F::HashStep(sz, _, si) => ef_chk(
                            !e.st.hash_bufs[0].is_null()
                                && !e.st.hash_bufs[1].is_null()
                                && *sz <= 128
                                && (*sz, *si) == e.st.hash_next,
                            "HashStep",
                        ),
                        _ => {}
                    }
                    let (mut b, mut i, mut d, mut mv, mut rf, mut u, mut u2) = (
                        false,
                        0i32,
                        0i64,
                        MV { row: 0, col: 0 },
                        [0 as MV_REFERENCE_FRAME; 2],
                        0u32,
                        0u32,
                    );
                    let (x, xd) = (&raw mut (*td).mb, &raw mut (*td).mb.e_mbd);
                    let (sb, pst) = (
                        (*ef_nn((*cm).seq_params)).sb_size,
                        (*c).sf.part_sf.partition_search_type,
                    );
                    // Entry of tile `(r, k)` in `tile_data`.
                    let tile_at = |r: i32, k: i32| {
                        ef_nn((*c).tile_data).add(ef_tile_idx(
                            &(*cm).tiles,
                            (*c).allocated_tiles,
                            r,
                            k,
                        ))
                    };
                    let (hi, gm) = (
                        &raw mut (*x).intrabc_hash_info,
                        &raw const (*cm).global_motion,
                    );
                    let ht = &raw mut (*hi).intrabc_hash_table;
                    match call {
                        F::Sgs => b = sgs(c) != 0,
                        F::Sc2p => b = sc2p(c) != 0,
                        F::CmErr(m) => ierr(
                            ef_nn((*cm).error),
                            ME,
                            c"%.*s".as_ptr(),
                            m.len() as i32,
                            m.as_ptr(),
                        ),
                        F::XdErr(m) => ierr(
                            ef_nn((*xd).error_info as *mut _),
                            ME,
                            c"%.*s".as_ptr(),
                            m.len() as i32,
                            m.as_ptr(),
                        ),
                        F::FreeTileData => {
                            let old = (rmd(c), (*c).tile_data).1;
                            (
                                ((*c).tile_data, (*c).allocated_tiles) = (ptr::null_mut(), 0),
                                aom_free(old.cast()),
                            );
                        }
                        F::FreeTok => {
                            (e.st.pre_tok, e.st.tplist) = (ptr::null_mut(), ptr::null_mut());
                            free_token_info(&raw mut (*c).token_info)
                        }
                        F::Ti(r, k) => ti(&raw mut (*tile_at(r, k)).tile_info, cm, r, k),
                        F::Ssma => ssma(cm),
                        F::RefInfo(r) => {
                            if let Some(rb) = grfb(cm, r as _).as_ref() {
                                (b, u, u2, i) =
                                    (true, rb.order_hint, rb.display_order_hint, rb.base_qindex);
                            }
                        }
                        #[cfg(debug_assertions)]
                        F::RefPyr(r) => {
                            b = grfb(cm, r as _)
                                .as_ref()
                                .is_none_or(|x| !x.buf.y_pyramid.is_null())
                        }
                        F::Grd(a, b2) => {
                            i = grd(&raw const (*(*cm).seq_params).order_hint_info, a, b2)
                        }
                        F::Tsr(fi) => {
                            let tpl = &raw const (*ef_nn(p)).tpl_data;
                            ef_chk(
                                (*tpl).ready == 0 || !(*tpl).tpl_frame.is_null(),
                                "null tpl_frame",
                            );
                            b = tsr(tpl, fi) != 0
                        }
                        F::Lmp(m, hp, int) => _ = (mv = m, lmp(&raw mut mv, hp, int)),
                        F::Gm(s, a) => {
                            mv = gmmv(&raw const (*gm)[s], a.0, a.1, a.2, a.3, a.4).as_mv
                        }
                        F::Mvp(src, dist, off) => mvp(&raw mut mv, src, dist, off),
                        F::HashAlloc => {
                            let src = ef_nnc((*c).source);
                            let (pw, ph) = (
                                (*src).c2rust_unnamed_1.crop_widths[0],
                                (*src).c2rust_unnamed_2.crop_heights[0],
                            );
                            let cells = ef_mul(pw, ph);
                            ef_chk(cells != 0, "HashAlloc dims");
                            ef_nnc((*src).c2rust_unnamed_4.buffers[0]);
                            let sz = cells
                                .checked_mul(::core::mem::size_of::<u32>())
                                .unwrap_or_else(|| fail_ef("HashAlloc: overflow"));
                            let b0 = aom_malloc(sz).cast::<u32>();
                            let b1 = if b0.is_null() {
                                ptr::null_mut()
                            } else {
                                aom_malloc(sz).cast::<u32>()
                            };
                            (
                                (e.st.hash_bufs, e.st.hash_dims) = ([b0, b1], (pw, ph)),
                                e.st.hash_next = (4, 0),
                                hti(hi),
                            );
                            b = !b0.is_null() && !b1.is_null() && htc(ht);
                            if b {
                                gh2(src, b0);
                            }
                        }
                        F::HashStep(sz, add, si) => {
                            let (b0, b1) = (e.st.hash_bufs[si], e.st.hash_bufs[1 - si]);
                            let ((pw, ph), src) = (e.st.hash_dims, ef_nnc((*c).source));
                            ef_chk(
                                (*src).c2rust_unnamed_1.crop_widths[0] == pw
                                    && (*src).c2rust_unnamed_2.crop_heights[0] == ph
                                    && !(*ht).p_lookup_table.is_null(),
                                "HashStep state",
                            );
                            (
                                e.st.hash_next = (sz * 2, 1 - si),
                                ghv(hi, src, sz, b0, b1),
                                b = !add || addh(ht, b1, pw, ph, sz),
                            );
                        }
                        F::HashFree => {
                            let bs = e.st.hash_bufs;
                            (
                                (e.st.hash_bufs, e.st.hash_dims) = ([ptr::null_mut(); 2], (0, 0)),
                                aom_free(bs[0].cast()),
                                aom_free(bs[1].cast()),
                            );
                        }
                        F::Htd => htd(ht),
                        F::Icl => b = icl(cm, xd) != 0,
                        F::Qobj(r, k) => {
                            let mp = &raw const (*cm).mi_params;
                            ef_chk(
                                (0..(*mp).mi_rows).contains(&r) && (0..(*mp).mi_cols).contains(&k),
                                "SB OOB",
                            );
                            _ = qobj(c, td, &raw mut d, sb, r, k)
                        }
                        F::Srf(ri) => srf(rf.as_mut_ptr(), ri as _),
                        F::Apc => (*td).pc_root = apc(sb),
                        F::Fpc => {
                            let root = (&raw mut (*td).pc_root).replace(ptr::null_mut());
                            if !root.is_null() {
                                fpc(root, av1_num_planes(cm), 0, 0, pst);
                            }
                        }
                        F::SelTx(ts) => (*cm).features.tx_mode = select_tx_mode(cm, ts),
                        F::Sfbr => (ef_nn((*cm).cur_frame), sfbr(cm)).1,
                        F::Emrf(h, doh) => emrf(c, &raw mut (*c).ref_frame_flags, h.as_ptr(), doh),
                        F::Sfsb => sfsb(cm),
                    }
                    O::F(FFO {
                        b,
                        i,
                        d,
                        mv,
                        rf,
                        u,
                        u2,
                    })
                }
            }
        }
    }

    /// Requests that are only sound at the right point of the frame.
    ///
    /// # Safety
    ///
    /// On top of the contract of `FrameEnv::new`, the caller follows the order of `av1_encode_frame`:
    ///
    /// - `SetupMi`, `SetMiOff`: no tile worker runs and no reference into the mode info is live.
    /// - `Fiq`, `Ssp`, `Irc`, `Spb`: the source picture, the quantizer parameters, the frame contexts
    ///   and the speed features of this frame are set.
    /// - `Cgmf`, `Crfs`, `Smf`: additionally `av1_setup_frame_buf_refs` ran for this frame, and every
    ///   reference in `ref_frame_flags` has a picture with the borders that motion search reads.
    /// - `Etrmt`, `Etmt`: everything `EncTile` needs except the tile and block data, which they
    ///   allocate; the workers and their thread data exist.
    /// - `Amb`: the block data is not allocated. `Dmb`: `Amb` ran and no tile is being encoded.
    /// - `EncTile`: `av1_init_tile_data` and all requests above except the workers ran for this
    ///   frame, and `Amb` ran after the last `Dmb`.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) unsafe fn frm_c(e: &mut FrameEnv<'_>, call: FC) {
        use av1_alloc_mb_data as amb;
        use av1_calculate_ref_frame_side as crfs;
        use av1_compute_global_motion_facade as cgmf;
        use av1_dealloc_mb_data as dmb;
        use av1_encode_tiles_mt as etmt;
        use av1_encode_tiles_row_mt as etrmt;
        use av1_frame_init_quantizer as fiq;
        use av1_initialize_rd_consts as irc;
        use av1_set_sad_per_bit as spb;
        use av1_setup_motion_field as smf;
        use av1_setup_src_planes as ssp;
        use FC as C;
        let c = e.cpi;
        // SAFETY: `FrameEnv::new` and the caller guarantee the state named above.
        unsafe {
            let (cm, td) = (&raw mut (*c).common, &raw mut (*c).td);
            let (x, xd) = (&raw mut (*td).mb, &raw mut (*td).mb.e_mbd);
            match call {
                C::SetupMi => (*cm).mi_params.setup_mi.expect("nn")(&raw mut (*cm).mi_params),
                C::SetMiOff => {
                    let mp = &raw const (*cm).mi_params;
                    ef_chk(
                        (*mp).mi_grid_size > 0 && (*mp).mi_alloc_size > 0,
                        "SetMiOff",
                    );
                    (ef_nn((*mp).mi_grid_base), ef_nn((*mp).mi_alloc));
                    (ef_nn((*mp).tx_type_map), set_mi_offsets(mp, xd, 0, 0)).1
                }
                C::Fiq => fiq(c),
                C::Ssp => {
                    let sb = (*ef_nn((*cm).seq_params)).sb_size;
                    ssp(x, ef_nnc((*c).source), 0, 0, av1_num_planes(cm), sb)
                }
                C::Cgmf => cgmf(c),
                C::Crfs => crfs(cm),
                C::Smf => smf(cm),
                C::Irc => irc(c),
                C::Spb => spb(c, &raw mut (*x).sadperbit, (*cm).quant_params.base_qindex),
                C::Etrmt => etrmt(c),
                C::Etmt => etmt(c),
                C::Amb => amb(c, x.cast()),
                C::Dmb => dmb(x.cast(), av1_num_planes(cm)),
                C::EncTile(r, k) => {
                    let i = ef_tile_idx(&(*cm).tiles, (*c).allocated_tiles, r, k);
                    let tctx = &raw mut (*ef_nn((*c).tile_data).add(i)).tctx;
                    ((*xd).tile_ctx, (*x).tile_pb_ctx) = (tctx, tctx);
                    let intra = frame_is_intra_only(cm) != 0;
                    av1_init_rtc_counters(x);
                    av1_encode_tile(c, td, r, k);
                    if !intra {
                        av1_accumulate_rtc_counters(c, x);
                    }
                }
            }
        }
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn frm_ffi(e: &mut FrameEnv<'_>, call: FF<'_>) -> FFO {
        let FBO::F(o) = frm_brw(e, FB::F(call)) else {
            unreachable!()
        };
        o
    }

    fn dispatch_row(e: &mut RowEnv<'_>, op: RowOp<'_>) -> RowOut {
        const PC_ERR: &::core::ffi::CStr = c"Failed to allocate PC_TREE";
        match op {
            RowOp::SetTokStart(sbr, off) => {
                let RBO::B(tp_ok) = row_brw(e, RB::TokStart(sbr, off)) else {
                    unreachable!()
                };
                RowOut::Bool(tp_ok)
            }
            RowOp::SetTokEnd(sbr) => {
                let RBO::I32(d) = row_brw(e, RB::TokEnd(sbr)) else {
                    unreachable!()
                };
                RowOut::U32(d as u32)
            }
            RowOp::ZeroLeftCtx => {
                let clear = {
                    let RBO::RB0(tk) = row_brw(e, RB::RB0) else {
                        unreachable!()
                    };
                    tk.tile_tok[0][0].is_null() || tk.tplist[0][0].is_null()
                };
                if clear {
                    e.tok = ptr::null_mut();
                }
                let RBO::Td(td) = row_brw(e, RB::Td) else {
                    unreachable!()
                };
                let xd = &mut td.mb.e_mbd;
                xd.left_entropy_context = [[0; 32]; 3];
                xd.left_partition_context = [0; 32];
                xd.left_txfm_context_buffer.fill(
                    crate::av1::common::common_data::tx_size_high[TX_SIZES_LARGEST as usize]
                        as TXFM_CONTEXT,
                );
                RowOut::Unit
            }
            RowOp::ResetLfDelta => {
                let np = e.with_row(|_, ro| ro.num_planes);
                let RBO::Td(td) = row_brw(e, RB::Td) else {
                    unreachable!()
                };
                let xd = &mut td.mb.e_mbd;
                reset_loop_filter_delta_fields(&mut xd.delta_lf_from_base, &mut xd.delta_lf, np);
                RowOut::Unit
            }
            RowOp::MtExit => {
                let RBO::B2(rmt, _) = row_brw(e, RB::RB1) else {
                    unreachable!()
                };
                let ex = if rmt { row_ffi(e, RF::MtExit).b } else { false };
                RowOut::Bool(ex)
            }
            RowOp::SbPrep(r, c) => {
                let (mr, mc) = {
                    let RBO::RA1(mp) = row_brw(e, RB::RA1) else {
                        unreachable!()
                    };
                    (mp.mi_rows, mp.mi_cols)
                };
                if r < 0 || c < 0 || r >= mr || c >= mc {
                    fail_ef("SbPrep: OOB");
                }
                row_ffi(e, RF::Scuf(r, c));
                row_ffi(e, RF::Gcb(r, c));
                let (seg_en, use_enc, has_map) = {
                    let RBO::Seg(s, em, lm) = row_brw(e, RB::Seg) else {
                        unreachable!()
                    };
                    let u = s.update_map != 0;
                    (s.enabled != 0, u, if u { em } else { lm })
                };
                let sid = if seg_en && has_map {
                    row_ffi(e, RF::Gseg(use_enc, r, c)).u
                } else {
                    0
                };
                let sk = if seg_en {
                    let RBO::Seg(s, ..) = row_brw(e, RB::Seg) else {
                        unreachable!()
                    };
                    i32::from(is_segfeature_active(
                        s,
                        sid,
                        SEG_LVL_SKIP as SEG_LVL_FEATURES,
                    ))
                } else {
                    0
                };
                RowOut::SbPrepOut(sk, row_ffi(e, RF::Ghog).b, row_ffi(e, RF::Sv4).b)
            }
            RowOp::ComputeGrad(pl) => {
                let pi = pl as usize;
                if pi >= 2 {
                    fail_ef("ComputeGrad: plane OOB");
                }
                let RBO::B(hbd) = row_brw(e, RB::Hbd) else {
                    unreachable!()
                };
                let (ok, sb, ssx, ssy, st) = {
                    let RBO::RA0((td, _, _, sp, _), ..) = row_brw(e, RB::RA0) else {
                        unreachable!()
                    };
                    let xd = &td.mb.e_mbd;
                    (
                        !td.mb.pixel_gradient_info.is_null(),
                        sp.sb_size,
                        xd.plane[pi].subsampling_x,
                        xd.plane[pi].subsampling_y,
                        td.mb.plane[pi].src.stride,
                    )
                };
                if !ok {
                    fail_ef("ComputeGrad: null pixel_gradient_info");
                }
                let (sw, sh) = (
                    i32::from(block_size_wide[sb as usize]) >> ssx,
                    i32::from(block_size_high[sb as usize]) >> ssy,
                );
                let area = sw.checked_mul(sh).unwrap_or(-1);
                if sw < 0 || sh < 0 || area < 0 || area > MAX_SB_SQUARE {
                    fail_ef("ComputeGrad: bad dims");
                }
                if sw >= 3 && sh >= 3 && st >= sw {
                    let slen = usize::try_from(sh - 1)
                        .ok()
                        .and_then(|r| usize::try_from(st).ok().and_then(|s| r.checked_mul(s)))
                        .and_then(|v| v.checked_add(sw as usize))
                        .unwrap_or_else(|| fail_ef("ComputeGrad: len overflow"));
                    let glen = area as usize;
                    #[cfg(target_arch = "x86_64")]
                    let avx2 = crate::fast_paths::avx2_enabled();
                    let req = if hbd {
                        RB::GradU16(pi, slen, glen)
                    } else {
                        RB::GradU8(pi, slen, glen)
                    };
                    match row_brw(e, req) {
                        #[cfg(target_arch = "x86_64")]
                        g @ (RBO::GU8(_) | RBO::GU16(_)) if avx2 => {
                            use crate::fast_paths::{
                                compute_gradient_info_sb_u16_avx2 as g16,
                                compute_gradient_info_sb_u8_avx2 as g8,
                            };
                            let (st, w, h) = (st as usize, sw as usize, sh as usize);
                            // SAFETY: `avx2_enabled()` verified AVX2 support, and the source and
                            // gradient slices cover `h` rows of `w` samples at stride `st`.
                            unsafe {
                                match g {
                                    RBO::GU16((s, gd)) => g16(s, st, w, h, gd),
                                    RBO::GU8((s, gd)) => g8(s, st, w, h, gd),
                                    _ => unreachable!(),
                                }
                            }
                        }
                        RBO::GU16((s, gd)) => core::run_grad_u16(s, st, sw, sh, gd),
                        RBO::GU8((s, gd)) => core::run_grad_u8(s, st, sw, sh, gd),
                        _ => unreachable!(),
                    }
                } else {
                    let set = |e: &mut RowEnv<'_>, idx: usize, z, a, b| {
                        let v = PixelLevelGradientInfo {
                            abs_dx_abs_dy_sum: a,
                            hist_bin_idx: b,
                            is_dx_zero: z,
                        };
                        row_brw(e, RB::GSet(pi, idx, v));
                    };
                    if hbd {
                        core::compute_gradient_info_fallback(
                            e,
                            |e, r, c| {
                                let RBO::U16(v) = row_brw(e, RB::PxU16(pi, r, c)) else {
                                    unreachable!()
                                };
                                v
                            },
                            sw,
                            sh,
                            set,
                            get_hist_bin_idx,
                        );
                    } else {
                        core::compute_gradient_info_fallback(
                            e,
                            |e, r, c| {
                                let RBO::U8(v) = row_brw(e, RB::PxU8(pi, r, c)) else {
                                    unreachable!()
                                };
                                v
                            },
                            sw,
                            sh,
                            set,
                            get_hist_bin_idx,
                        );
                    }
                }
                RowOut::Unit
            }
            RowOp::InitSrcVar4x4 => {
                let (sb, ok) = {
                    let RBO::RA0((td, _, _, sp, _), ..) = row_brw(e, RB::RA0) else {
                        unreachable!()
                    };
                    (sp.sb_size, !td.mb.src_var_info_of_4x4_sub_blocks.is_null())
                };
                let n =
                    usize::from(mi_size_wide[sb as usize]) * usize::from(mi_size_high[sb as usize]);
                if !ok || n > 1024 {
                    fail_ef("InitSrcVar4x4: invalid");
                }
                let RBO::SV(buf) = row_brw(e, RB::SrcVar(n)) else {
                    unreachable!()
                };
                core::init_src_var_info_4x4(buf, sb);
                RowOut::Unit
            }
            RowOp::SetupSrcPlanes(bs, r, c) => {
                row_ffi(e, RF::Ssp(bs, r, c));
                RowOut::Unit
            }
            RowOp::QueryDeltaQ(k, r, c) => {
                let v = match k {
                    DeltaQKind::Ducky(i) => {
                        let (ms, l2) = {
                            let RBO::RA0((_, _, _, sp, _), ..) = row_brw(e, RB::RA0) else {
                                unreachable!()
                            };
                            (sp.mib_size, sp.mib_size_log2)
                        };
                        let (mr, mc) = {
                            let RBO::RA1(mp) = row_brw(e, RB::RA1) else {
                                unreachable!()
                            };
                            (mp.mi_rows, mp.mi_cols)
                        };
                        let ok = {
                            let RBO::Dfi(dfi) = row_brw(e, RB::Dfi) else {
                                unreachable!()
                            };
                            !dfi.superblock_encode_qindex.is_null()
                        };
                        if !ok || i < 0 || !(0..=30).contains(&l2) {
                            fail_ef("Ducky: invalid");
                        }
                        let sbr = (i64::from(mr) + i64::from(ms) - 1) >> l2;
                        let sbc = (i64::from(mc) + i64::from(ms) - 1) >> l2;
                        let cap = usize::try_from(sbr)
                            .ok()
                            .and_then(|a| usize::try_from(sbc).ok().and_then(|b| a.checked_mul(b)))
                            .unwrap_or(0);
                        if (i as usize) >= cap {
                            fail_ef("Ducky: idx OOB");
                        }
                        let RBO::I32(v) = row_brw(e, RB::Dq(i as usize)) else {
                            unreachable!()
                        };
                        v
                    }
                    DeltaQKind::Perceptual => {
                        let en = if DELTA_Q_PERCEPTUAL_MODULATION == 1 {
                            row_ffi(e, RF::Bwel).i
                        } else {
                            row_ffi(e, RF::Lbv).i
                        };
                        let RBO::Td(td) = row_brw(e, RB::Td) else {
                            unreachable!()
                        };
                        td.mb.sb_energy_level = en;
                        row_ffi(e, RF::Cqel(en)).i
                    }
                    DeltaQKind::Objective => row_ffi(e, RF::Qobj(r, c)).i,
                    DeltaQKind::PerceptualAi => row_ffi(e, RF::Qai(r, c)).i,
                    DeltaQKind::UserRating => row_ffi(e, RF::Qusr(r, c)).i,
                    DeltaQKind::Hdr => row_ffi(e, RF::Qhdr(r, c)).i,
                    DeltaQKind::VarBoost => row_ffi(e, RF::Qvb).i,
                };
                RowOut::I32(v)
            }
            RowOp::AdjustQ(res, cbq, q) => RowOut::I32(row_ffi(e, RF::Adjq(res, cbq, q)).i),
            RowOp::SetOffsetsAndQuant(r, c, q) => {
                row_ffi(e, RF::So(r, c));
                let sid = {
                    let RBO::MiA(mi) = row_brw(e, RB::CurMi) else {
                        unreachable!()
                    };
                    mi.current_qindex = q;
                    i32::from(mi.segment_id())
                };
                row_ffi(e, RF::Ipq(sid));
                RowOut::Unit
            }
            RowOp::SetOffsets(r, c) => {
                row_ffi(e, RF::So(r, c));
                RowOut::Unit
            }
            RowOp::InitRefFrameSpace(r, c, ov) => {
                let RBO::B(has_p) = row_brw(e, RB::RB1b) else {
                    unreachable!()
                };
                let sb = {
                    let RBO::RA0((_, _, _, sp, _), ..) = row_brw(e, RB::RA0) else {
                        unreachable!()
                    };
                    sp.sb_size
                };
                let mr = {
                    let RBO::RA1(mp) = row_brw(e, RB::RA1) else {
                        unreachable!()
                    };
                    mp.mi_rows
                };
                if !has_p {
                    fail_ef("InitRefFrameSpace: null ppi");
                }
                let RBO::I32(suw) = row_brw(e, RB::SrW) else {
                    unreachable!()
                };
                let RBO::U8(ssd) = row_brw(e, RB::SrD) else {
                    unreachable!()
                };
                let (rdy, tf_ok, fi, l2) = {
                    let RBO::TplD(tpl, fi) = row_brw(e, RB::TplD) else {
                        unreachable!()
                    };
                    (
                        tpl.ready != 0,
                        !tpl.tpl_frame.is_null(),
                        fi,
                        tpl.tpl_stats_block_mis_log2,
                    )
                };
                let elig = if rdy && (0..MAX_TPL_FRAME_IDX).contains(&fi) {
                    if !tf_ok {
                        fail_ef("InitRefFrameSpace: null tpl_frame");
                    }
                    row_ffi(e, RF::Tsr(fi)).b && row_ffi(e, RF::Tple(fi)).b
                } else {
                    false
                };
                if elig {
                    let keep = if ov {
                        [1; 8]
                    } else {
                        let (w, h, st, ptr_ok) = {
                            let RBO::TplF(tf) = row_brw(e, RB::TplF(fi as usize)) else {
                                unreachable!()
                            };
                            (tf.width, tf.height, tf.stride, !tf.tpl_stats_ptr.is_null())
                        };
                        if !ptr_ok {
                            fail_ef("InitRefFrameSpace: null tpl_stats_ptr");
                        }
                        let cap = usize::try_from(w)
                            .ok()
                            .and_then(|a| usize::try_from(h).ok().and_then(|b| a.checked_mul(b)))
                            .unwrap_or(0);
                        let RBO::TplS(ts) = row_brw(e, RB::TplSl(fi as usize, cap)) else {
                            unreachable!()
                        };
                        core::compute_tpl_keep_ref_frame(sb, r, c, mr, suw, ssd, st, l2, |p| {
                            ts[usize::try_from(p).unwrap_or_else(|_| fail_ef("tpl pos OOB"))]
                                .pred_error
                        })
                    };
                    let RBO::Td(td) = row_brw(e, RB::Td) else {
                        unreachable!()
                    };
                    td.mb.tpl_keep_ref_frame = keep;
                }
                RowOut::Unit
            }
            RowOp::TplRdmultSetupSb(r, c) => {
                row_ffi(e, RF::Trsb(r, c));
                RowOut::Unit
            }
            RowOp::ResetRdRecAndStats(rc) => {
                row_ffi(e, RF::Rmrr);
                row_ffi(e, RF::Irds(rc));
                RowOut::Unit
            }
            RowOp::InvalidRdStats(rc) => {
                row_ffi(e, RF::Irds(rc));
                RowOut::Unit
            }
            RowOp::SetCdefStrength(mr, mc, r, c) => {
                if let RBO::Cdef(Some(m)) = row_brw(e, RB::Cdef(mr, mc, r, c)) {
                    m.set_cdef_strength(1);
                }
                RowOut::Unit
            }
            RowOp::ResetCbOffsets => {
                row_ffi(e, RF::CbOff);
                RowOut::Unit
            }
            RowOp::AllocPcRoot => {
                row_ffi(e, RF::Apc);
                let null = {
                    let RBO::Td(td) = row_brw(e, RB::Td) else {
                        unreachable!()
                    };
                    td.pc_root.is_null()
                };
                if null {
                    row_ffi(e, RF::XdErr(PC_ERR.to_bytes()));
                }
                RowOut::Unit
            }
            RowOp::FreePcRoot => {
                row_ffi(e, RF::Fpc);
                RowOut::Unit
            }
            RowOp::XdErrorSetjmp => {
                let RBO::B(v) = row_brw(e, RB::XdSj) else {
                    unreachable!()
                };
                RowOut::Bool(v)
            }
            RowOp::XdMemError(sp) => {
                row_ffi(e, RF::XdErr(&sp.message()));
                RowOut::Unit
            }
            RowOp::FreeSbBuf(k) => {
                row_ffi(e, RF::FreeSb(k));
                RowOut::Unit
            }
            RowOp::ReadSad64(idx, nc, is_128) => {
                let RBO::B(has_sad) = row_brw(e, RB::RB3) else {
                    unreachable!()
                };
                let RBO::I32(raw_len) = row_brw(e, RB::SadLen) else {
                    unreachable!()
                };
                if !has_sad || raw_len < 0 {
                    fail_ef("ReadSad64: null");
                }
                let RBO::Sad(s) = row_brw(e, RB::Sad64(raw_len as usize)) else {
                    unreachable!()
                };
                let (i, n) = (
                    usize::try_from(idx).unwrap_or(usize::MAX),
                    usize::try_from(nc).unwrap_or(usize::MAX),
                );
                let v = if is_128 {
                    let max_i = i
                        .checked_add(n)
                        .and_then(|v| v.checked_add(1))
                        .unwrap_or(usize::MAX);
                    if max_i >= s.len() {
                        fail_ef("ReadSad64: 128 OOB");
                    }
                    s[i].wrapping_add(s[i + 1])
                        .wrapping_add(s[i + n])
                        .wrapping_add(s[i + n + 1])
                } else {
                    if i >= s.len() {
                        fail_ef("ReadSad64: OOB");
                    }
                    s[i]
                };
                RowOut::U64(v)
            }
        }
    }

    fn new_out(o: FBO<'_>) -> FrameOut {
        let FBO::B(ok) = o else { unreachable!() };
        FrameOut::Bool(ok)
    }

    fn dispatch_frame(e: &mut FrameEnv<'_>, op: FrameOp) -> FrameOut {
        const PC_ERR: &::core::ffi::CStr = c"Failed to allocate PC_TREE";
        const HA_ERR: &::core::ffi::CStr = c"Error allocating intrabc_hash_table and buffers";
        const HD_ERR: &::core::ffi::CStr = c"Error adding data to intrabc_hash_table";
        match op {
            FrameOp::CmErrorSetjmp => {
                let FBO::B(v) = frm_brw(e, FB::CmSj) else {
                    unreachable!()
                };
                FrameOut::Bool(v)
            }
            FrameOp::CmMemError(sp) => {
                frm_ffi(e, FF::CmErr(&sp.message()));
                FrameOut::Unit
            }
            FrameOp::FreeTileData => {
                frm_ffi(e, FF::FreeTileData);
                FrameOut::Unit
            }
            FrameOp::NewTiles(n) => new_out(frm_brw(e, FB::NewTiles(n))),
            FrameOp::NewTokens(n) => new_out(frm_brw(e, FB::NewToks(n))),
            FrameOp::NewTokenLists => new_out(frm_brw(e, FB::NewTplist)),
            FrameOp::FreeTokenInfo => {
                frm_ffi(e, FF::FreeTok);
                FrameOut::Unit
            }
            FrameOp::ResetTileTokCursors => {
                (e.st.pre_tok, e.st.tplist) =
                    e.with_cpi(|c| (c.token_info.tile_tok[0][0], c.token_info.tplist[0][0]));
                FrameOut::Unit
            }
            FrameOp::InitOneTile(r, c, ttok, tpc, allow_cdf) => {
                let tidx = e.with_cpi(|st| {
                    let (tr, tc) = (st.common.tiles.rows, st.common.tiles.cols);
                    let cap = usize::try_from(st.allocated_tiles).unwrap_or(0);
                    if st.tile_data.is_null()
                        || !(0..tr).contains(&r)
                        || !(0..tc).contains(&c)
                        || !(0..MAX_TILE_ROWS as i32).contains(&r)
                        || !(0..MAX_TILE_COLS as i32).contains(&c)
                    {
                        fail_ef("InitOneTile: bad tile");
                    }
                    let idx = (r as usize)
                        .checked_mul(tc as usize)
                        .and_then(|v| v.checked_add(c as usize))
                        .unwrap_or(usize::MAX);
                    if idx >= cap {
                        fail_ef("InitOneTile: tile idx OOB");
                    }
                    idx
                });
                frm_ffi(e, FF::Ti(r, c));
                let info = {
                    let FBO::TileFc(d, fc) = frm_brw(e, FB::TileFc(tidx)) else {
                        unreachable!()
                    };
                    (d.firstpass_top_mv, d.abs_sum_level, d.allow_update_cdf) =
                        (kZeroMv, 0, u8::from(allow_cdf));
                    ::core::slice::from_mut(&mut d.tctx)
                        .copy_from_slice(::core::slice::from_ref(fc));
                    d.tile_info
                };
                let mib_l2 = {
                    let FBO::Seq(sp) = frm_brw(e, FB::Seq) else {
                        unreachable!()
                    };
                    sp.mib_size_log2
                };
                let FBO::B(has_tok) = frm_brw(e, FB::AdvTileTok(r, c, ttok, tpc)) else {
                    unreachable!()
                };
                let sbr = if has_tok {
                    sb_rows_in_tile(mib_l2, &info)
                } else {
                    -1
                };
                FrameOut::TileBounds(
                    info.mi_row_start,
                    info.mi_row_end,
                    info.mi_col_start,
                    info.mi_col_end,
                    sbr,
                )
            }
            FrameOp::SetupSkipModeAllowed => {
                frm_ffi(e, FF::Ssma);
                FrameOut::Unit
            }
            FrameOp::ReadSkipDists(r0, r1) => {
                let cur = e.with_cpi(|c| c.common.current_frame.order_hint as i32);
                let o0 = frm_ffi(e, FF::RefInfo(r0 as usize));
                let o1 = frm_ffi(e, FF::RefInfo(r1 as usize));
                if o0.b && o1.b {
                    FrameOut::SkipDists(
                        true,
                        frm_ffi(e, FF::Grd(cur, o0.u as i32)).i,
                        frm_ffi(e, FF::Grd(cur, o1.u as i32)).i,
                    )
                } else {
                    FrameOut::SkipDists(false, 0, 0)
                }
            }
            FrameOp::ReadTplMeta => {
                let (has_p, fi) = e.with_cpi(|c| (!c.ppi.is_null(), c.gf_frame_index as i32));
                if !has_p {
                    fail_ef("TplFrameMeta: null ppi");
                }
                let (rdy, tf_ok, l2, bs1d) = {
                    let FBO::TplD(t) = frm_brw(e, FB::TplD) else {
                        unreachable!()
                    };
                    (
                        t.ready != 0,
                        !t.tpl_frame.is_null(),
                        t.tpl_stats_block_mis_log2,
                        t.tpl_bsize_1d,
                    )
                };
                let ok = if rdy && (0..MAX_TPL_FRAME_IDX).contains(&fi) {
                    if !tf_ok {
                        fail_ef("ReadTplMeta: null tpl_frame");
                    }
                    frm_ffi(e, FF::Tsr(fi)).b
                } else {
                    false
                };
                if !ok {
                    return FrameOut::OptTplMeta(None);
                }
                let (mr, mc, st) = {
                    let FBO::TplF(tf) = frm_brw(e, FB::TplF(fi as usize)) else {
                        unreachable!()
                    };
                    (tf.mi_rows, tf.mi_cols, tf.stride)
                };
                FrameOut::OptTplMeta(Some((l2, mr, mc, st, bs1d)))
            }
            FrameOp::ReadTplCur(pos, hp, int) => {
                let (has_p, fi) = e.with_cpi(|c| (!c.ppi.is_null(), c.gf_frame_index as i32));
                if !has_p {
                    fail_ef("ReadTplCur: null ppi");
                }
                let tf_ok = {
                    let FBO::TplD(t) = frm_brw(e, FB::TplD) else {
                        unreachable!()
                    };
                    !t.tpl_frame.is_null()
                };
                if !tf_ok || !(0..MAX_TPL_FRAME_IDX).contains(&fi) {
                    fail_ef("ReadTplCur: OOB");
                }
                let (w, h, ptr_ok) = {
                    let FBO::TplF(tf) = frm_brw(e, FB::TplF(fi as usize)) else {
                        unreachable!()
                    };
                    (tf.width, tf.height, !tf.tpl_stats_ptr.is_null())
                };
                let cap = usize::try_from(w)
                    .ok()
                    .and_then(|a| usize::try_from(h).ok().and_then(|b| a.checked_mul(b)))
                    .unwrap_or(0);
                let pu = usize::try_from(pos).unwrap_or(usize::MAX);
                if !ptr_ok || pu >= cap {
                    fail_ef("ReadTplCur: OOB");
                }
                let (ri, mv_raw) = {
                    let FBO::TplS(s) = frm_brw(e, FB::TplS(fi as usize, pu)) else {
                        unreachable!()
                    };
                    let ri = i32::from(s.ref_frame_index[0]);
                    (ri, (0..7).contains(&ri).then(|| s.mv[ri as usize]))
                };
                let m = if ri != NONE_FRAME as i32 {
                    let Some(raw) = mv_raw else {
                        fail_ef("ReadTplCur: ri OOB");
                    };
                    let FBO::Mv(mv) = frm_brw(e, FB::Mv(raw)) else {
                        unreachable!()
                    };
                    frm_ffi(e, FF::Lmp(mv, hp, int)).mv
                } else {
                    MV { row: 0, col: 0 }
                };
                FrameOut::TplCur(ri, m)
            }
            FrameOp::ReadTplNbMv(pos, ri, hp, int) => {
                let (has_p, fi) = e.with_cpi(|c| (!c.ppi.is_null(), c.gf_frame_index as i32));
                if !has_p {
                    fail_ef("ReadTplNbMv: null ppi");
                }
                let tf_ok = {
                    let FBO::TplD(t) = frm_brw(e, FB::TplD) else {
                        unreachable!()
                    };
                    !t.tpl_frame.is_null()
                };
                if !tf_ok || !(0..MAX_TPL_FRAME_IDX).contains(&fi) || !(0..7).contains(&ri) {
                    fail_ef("ReadTplNbMv: OOB");
                }
                let (w, h, ptr_ok) = {
                    let FBO::TplF(tf) = frm_brw(e, FB::TplF(fi as usize)) else {
                        unreachable!()
                    };
                    (tf.width, tf.height, !tf.tpl_stats_ptr.is_null())
                };
                let cap = usize::try_from(w)
                    .ok()
                    .and_then(|a| usize::try_from(h).ok().and_then(|b| a.checked_mul(b)))
                    .unwrap_or(0);
                let pu = usize::try_from(pos).unwrap_or(usize::MAX);
                if !ptr_ok || pu >= cap {
                    fail_ef("ReadTplNbMv: OOB");
                }
                let raw = {
                    let FBO::TplS(s) = frm_brw(e, FB::TplS(fi as usize, pu)) else {
                        unreachable!()
                    };
                    s.mv[ri as usize]
                };
                let FBO::Mv(mv) = frm_brw(e, FB::Mv(raw)) else {
                    unreachable!()
                };
                FrameOut::Mv(frm_ffi(e, FF::Lmp(mv, hp, int)).mv)
            }
            FrameOp::ReadGmMv(slot, hp, bs, mc, mr, int) => {
                if slot >= 8 {
                    fail_ef("ReadGmMv: slot OOB");
                }
                let ok =
                    e.with_cpi(|c| c.common.global_motion[slot].wmtype as i32 > TRANSLATION as i32);
                FrameOut::Mv(if ok {
                    frm_ffi(e, FF::Gm(slot, (hp, bs, mc, mr, int))).mv
                } else {
                    MV { row: 0, col: 0 }
                })
            }
            FrameOp::ReadRefDist(slot) => {
                let r = frm_ffi(e, FF::RefInfo(slot));
                FrameOut::OptI32(r.b.then(|| {
                    let cur = {
                        let FBO::CurPrev(cf, _) = frm_brw(e, FB::CurPrev) else {
                            unreachable!()
                        };
                        cf.order_hint as i32
                    };
                    frm_ffi(e, FF::Grd(cur, r.u as i32)).i
                }))
            }
            FrameOp::ReadTemporalMv(rh, ch, dist, hp, int) => {
                let idx = e.with_cpi(|c| {
                    let cm = &c.common;
                    if cm.tpl_mvs.is_null() || rh < 0 || ch < 0 {
                        fail_ef("ReadTemporalMv: invalid");
                    }
                    let idx = i64::from(rh)
                        .checked_mul(i64::from(cm.mi_params.mi_stride >> 1))
                        .and_then(|v| v.checked_add(i64::from(ch)))
                        .unwrap_or(-1);
                    if idx < 0 || idx >= i64::from(cm.tpl_mvs_mem_size) {
                        fail_ef("ReadTemporalMv: OOB");
                    }
                    idx as usize
                });
                let FBO::U32(raw_mv) = frm_brw(e, FB::RmI(idx)) else {
                    unreachable!()
                };
                FrameOut::OptMv((raw_mv != INVALID_MV as u32).then(|| {
                    let FBO::Mv(m) = frm_brw(e, FB::RmM(idx)) else {
                        unreachable!()
                    };
                    let FBO::I(off) = frm_brw(e, FB::RmO(idx)) else {
                        unreachable!()
                    };
                    let pm = frm_ffi(e, FF::Mvp(m, dist, off)).mv;
                    frm_ffi(e, FF::Lmp(pm, hp, int)).mv
                }))
            }
            FrameOp::ZeroCounts => {
                frm_brw(e, FB::ZeroCnt);
                FrameOut::Unit
            }
            FrameOp::HashAllocAndInit => {
                if !frm_ffi(e, FF::HashAlloc).b {
                    frm_ffi(e, FF::HashFree);
                    frm_ffi(e, FF::CmErr(HA_ERR.to_bytes()));
                }
                FrameOut::Unit
            }
            FrameOp::HashStep(sz, add, si) => {
                FrameOut::Bool(frm_ffi(e, FF::HashStep(sz, add, si)).b)
            }
            FrameOp::HashFree(err) => {
                frm_ffi(e, FF::HashFree);
                if err {
                    frm_ffi(e, FF::CmErr(HD_ERR.to_bytes()));
                }
                FrameOut::Unit
            }
            FrameOp::DestroyHashTable => {
                frm_ffi(e, FF::Htd);
                FrameOut::Unit
            }
            FrameOp::CheckCodedLossless => FrameOut::Bool(frm_ffi(e, FF::Icl).b),
            FrameOp::DeltaQObjSb(r, c) => FrameOut::I64(frm_ffi(e, FF::Qobj(r, c)).d),
            FrameOp::ZeroCyclicRefresh => {
                let tl1 = e.with_cpi(|c| c.svc.number_temporal_layers == 1);
                let FBO::Cyc(cr) = frm_brw(e, FB::Cyc) else {
                    unreachable!()
                };
                if cr.apply_cyclic_refresh != 0 || tl1 {
                    (cr.actual_num_seg1_blocks, cr.actual_num_seg2_blocks) = (0, 0);
                }
                FrameOut::Unit
            }
            FrameOp::InitPlanesAndLf(def_lf) => {
                let (ssx, ssy, np) = {
                    let FBO::Seq(sp) = frm_brw(e, FB::Seq) else {
                        unreachable!()
                    };
                    (sp.subsampling_x, sp.subsampling_y, num_planes_from_seq(sp))
                };
                let (nsl, new_map, lf_rd, lf_md) = e.with_cpi(|c| {
                    setup_block_planes_arr(&mut c.td.mb.e_mbd.plane, ssx, ssy, np);
                    (
                        c.svc.number_spatial_layers,
                        c.common.seg.update_map != 0,
                        c.common.lf.ref_deltas,
                        c.common.lf.mode_deltas,
                    )
                });
                let (seg_m, new_lf) = {
                    let FBO::CurPrev(cf, pf) = frm_brw(e, FB::CurPrev) else {
                        unreachable!()
                    };
                    // Without a new map, libaom copies the whole map and reads past the end of one for
                    // a smaller frame. With a new map it only predicts from single blocks, and
                    // `SegL` checks each of them.
                    let covers = |p: &RefCntBuffer| {
                        new_map || ef_mul(p.mi_rows, p.mi_cols) >= ef_mul(cf.mi_rows, cf.mi_cols)
                    };
                    let sm = pf
                        .filter(|p| p.seg.enabled != 0 && nsl == 1 && covers(p))
                        .map_or(ptr::null_mut(), |p| p.seg_map);
                    let lf_pair = if !def_lf {
                        pf.map_or((lf_rd, lf_md), |p| (p.ref_deltas, p.mode_deltas))
                    } else {
                        (lf_rd, lf_md)
                    };
                    (cf.ref_deltas, cf.mode_deltas) = lf_pair;
                    (sm, lf_pair)
                };
                e.with_cpi(|c| {
                    c.common.last_frame_seg_map = seg_m;
                    (c.common.lf.ref_deltas, c.common.lf.mode_deltas) = new_lf;
                });
                FrameOut::Unit
            }
            FrameOp::ReadRefBufInfo(rf, want_q) => {
                let r = frm_ffi(e, FF::RefInfo(rf));
                if want_q && !r.b {
                    fail_ef("ReadRefBufInfo: null ref");
                }
                FrameOut::RefBufInfo(r.b.then_some(r.u2), if want_q { r.i } else { 0 })
            }
            FrameOp::SetupPrune => {
                let hints = {
                    let FBO::CurPrev(cf, _) = frm_brw(e, FB::CurPrev) else {
                        unreachable!()
                    };
                    cf.ref_display_order_hint
                };
                let (eoc, doc, aos, nrd, srf, doh, rff) = e.with_cpi(|c| {
                    (
                        c.oxcf.ref_frm_cfg.enable_onesided_comp,
                        c.sf.inter_sf.disable_onesided_comp,
                        c.all_one_sided_refs,
                        c.sf.rt_sf.use_nonrd_pick_mode,
                        c.sf.inter_sf.selective_ref_frame,
                        c.common.current_frame.display_order_hint as i32,
                        c.ref_frame_flags,
                    )
                });
                let mask = core::compute_prune_ref_frame_mask(
                    eoc,
                    doc,
                    aos,
                    nrd,
                    srf,
                    doh,
                    &hints,
                    rff,
                    |ri| frm_ffi(e, FF::Srf(ri)).rf,
                );
                let allow_mfmv = e.with_cpi(|c| {
                    c.prune_ref_frame_mask = mask;
                    c.common.features.allow_ref_frame_mvs
                });
                FrameOut::Bool(allow_mfmv)
            }
            FrameOp::SetSyncFns(row_mt) => {
                e.with_cpi(|c| {
                    let emt = &mut c.mt_info.enc_row_mt;
                    emt.sync_read_ptr = Some(if row_mt {
                        av1_row_mt_sync_read
                    } else {
                        av1_row_mt_sync_read_dummy
                    });
                    emt.sync_write_ptr = Some(if row_mt {
                        av1_row_mt_sync_write
                    } else {
                        av1_row_mt_sync_write_dummy
                    });
                });
                FrameOut::Unit
            }
            FrameOp::InitPcRoot(use_nonrd) => {
                if use_nonrd {
                    frm_ffi(e, FF::Apc);
                    if e.with_cpi(|c| c.td.pc_root.is_null()) {
                        frm_ffi(e, FF::XdErr(PC_ERR.to_bytes()));
                    }
                } else {
                    e.with_cpi(|c| c.td.pc_root = ptr::null_mut());
                }
                FrameOut::Unit
            }
            FrameOp::FreeFramePcRoot => {
                frm_ffi(e, FF::Fpc);
                FrameOut::Unit
            }
            FrameOp::SelectTxMode(ts) => {
                frm_ffi(e, FF::SelTx(ts));
                FrameOut::Unit
            }
            FrameOp::ApplyPpiOrInterpProbs(par, rc, ut, tx, ob, wp, ip) => {
                if ut >= 7 || (par && rc >= 10) {
                    fail_ef("ApplyProbs: OOB");
                }
                let (has_p, has_cnt, tx_u, ob_u, wp_u) = e.with_cpi(|c| {
                    (
                        !c.ppi.is_null(),
                        !c.td.counts.is_null(),
                        c.td.rd_counts.tx_type_used,
                        c.td.rd_counts.obmc_used,
                        c.td.rd_counts.warped_used,
                    )
                });
                if (!par || tx || ob || wp) && !has_p {
                    fail_ef("ApplyProbs: null ppi");
                }
                if ip && !has_cnt {
                    fail_ef("ApplyProbs: null counts");
                }
                let ip_u = if ip {
                    let FBO::Cnt(cnt) = frm_brw(e, FB::Cnt) else {
                        unreachable!()
                    };
                    cnt.switchable_interp
                } else {
                    [[0; 3]; 16]
                };
                if tx {
                    let FBO::PTx(dt) = frm_brw(e, FB::PTx(ut)) else {
                        unreachable!()
                    };
                    core::apply_tx_type_frame_probs(&tx_u, ProbDest::Direct(dt));
                }
                if ob {
                    let FBO::POb(dob) = frm_brw(e, FB::POb(ut)) else {
                        unreachable!()
                    };
                    core::apply_obmc_frame_probs(&ob_u, ProbDest::Direct(dob));
                }
                if wp {
                    let FBO::PWp(dw) = frm_brw(e, FB::PWp(ut)) else {
                        unreachable!()
                    };
                    core::apply_warped_frame_probs(&wp_u, ProbDest::Direct(dw));
                }
                if ip && !par {
                    let FBO::PIn(dip) = frm_brw(e, FB::PIn(ut)) else {
                        unreachable!()
                    };
                    core::apply_switchable_interp_frame_probs(&ip_u, ProbDest::Direct(dip));
                }
                if ip && par {
                    e.with_cpi(|c| {
                        core::apply_switchable_interp_frame_probs(
                            &ip_u,
                            ProbDest::Parallel(
                                &mut c.frame_new_probs[rc].switchable_interp_probs[ut],
                            ),
                        );
                    });
                }
                FrameOut::Unit
            }
            FrameOp::ClampSegMap(last) => {
                let n = e.with_cpi(|c| {
                    if c.enc_seg.map.is_null() {
                        fail_ef("ClampSegMap: null map");
                    }
                    let mp = &c.common.mi_params;
                    if mp.mi_rows < 0 || mp.mi_cols < 0 {
                        fail_ef("ClampSegMap: negative dims");
                    }
                    mp.mi_rows
                        .checked_mul(mp.mi_cols)
                        .and_then(|v| usize::try_from(v).ok())
                        .unwrap_or_else(|| fail_ef("ClampSegMap: overflow"))
                });
                let FBO::Seg(m) = frm_brw(e, FB::SegMap(n)) else {
                    unreachable!()
                };
                core::clamp_seg_map(m, last);
                FrameOut::Unit
            }
            FrameOp::SetupFrameRefs => {
                frm_ffi(e, FF::Sfbr);
                let hints = {
                    let FBO::CurPrev(cf, _) = frm_brw(e, FB::CurPrev) else {
                        unreachable!()
                    };
                    cf.ref_display_order_hint
                };
                let (doh, intra) = e.with_cpi(|c| {
                    (
                        c.common.current_frame.display_order_hint,
                        matches!(
                            u32::from(c.common.current_frame.frame_type),
                            KEY_FRAME | INTRA_ONLY_FRAME
                        ),
                    )
                });
                frm_ffi(e, FF::Emrf(&hints, doh));
                frm_ffi(e, FF::Sfsb);
                FrameOut::FrameRefsOut(intra, hints)
            }
            #[cfg(debug_assertions)]
            FrameOp::CheckPyramid(rf) => {
                let ok = if rf == 0 {
                    let FBO::B(v) = frm_brw(e, FB::SrcPyr) else {
                        unreachable!()
                    };
                    v
                } else {
                    frm_ffi(e, FF::RefPyr(rf as usize)).b
                };
                FrameOut::Bool(ok)
            }
        }
    }

    #[derive(Copy, Clone)]
    struct RowPtrs {
        cpi: *mut AV1_COMP,
        td: *mut ThreadData,
        tile: *mut TileDataEnc,
        tr: i32,
        tc: i32,
        /// First mode-info row of the superblock row this environment encodes.
        mi_row: i32,
    }

    /// Access to one superblock row of one tile. All fields are private, so only the
    /// interpreters change the state their checks rely on.
    pub(super) struct RowEnv<'a> {
        p: RowPtrs,
        tok: *mut TokenExtra,
        /// Superblock row whose token list `tok` belongs to.
        tok_row: Option<i32>,
        /// The source planes in `td` belong to a superblock of this row.
        src_set: bool,
        /// The mode-info pointers in `td` belong to a superblock of this row.
        mi_set: bool,
        _m: PhantomData<&'a ()>,
    }

    impl<'a> RowEnv<'a> {
        // SAFETY: `cpi`, `td`, and `(*cpi).tile_data` entry `(r, col)` must be valid for `'a` and
        // in the state the encoder keeps while it encodes this tile: every buffer they name is
        // null or as large as its size fields say, every mode-info grid entry is null or points
        // into `mi_alloc`, the source picture has the size of the frame plus its borders,
        // `gf_frame_index` is inside the group, `td.sms_root` heads a full motion-search tree,
        // `td.pc_root` is null or a tree, and `error_info` is armed when `setjmp` is set.
        // `td` belongs to this thread and is bound to the tile: `tile_ctx` is the tile's context,
        // the above contexts of the tile are set up and the plane buffers of `td` are allocated.
        // The tile's token buffer and token list are null or hold the tokens of the tile and one
        // entry per superblock row.
        // `mi_row` starts a superblock row of the tile, and no other thread encodes that row.
        // All `RowRo` leaf fields are read-only during tile encoding; shared parents (`cpi`,
        // `common`, `tile`, `ppi`) are never whole-struct borrowed.
        #[inline]
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            td: *mut ThreadData,
            (tr, tc): (i32, i32),
            mi_row: i32,
        ) -> Self {
            let tile = (*cpi)
                .tile_data
                .offset((tr * (*cpi).common.tiles.cols + tc) as isize);
            Self {
                p: RowPtrs {
                    cpi,
                    td,
                    tile,
                    tr,
                    tc,
                    mi_row,
                },
                tok: ptr::null_mut(),
                tok_row: None,
                src_set: false,
                mi_set: false,
                _m: PhantomData,
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        pub(super) fn with_row<R>(
            &mut self,
            f: impl FnOnce(&mut ThreadData, &RowRo<'_>) -> R,
        ) -> R {
            let no_stats = row_ffi(self, RF::NoStats).b;
            let RBO::B2(row_mt, allow_update_cdf) = row_brw(self, RB::RB1) else {
                unreachable!()
            };
            let RBO::B(has_p) = row_brw(self, RB::RB1b) else {
                unreachable!()
            };
            let RBO::B(cb_delta_rdmult) = row_brw(self, RB::RB2) else {
                unreachable!()
            };
            let RBO::B(use_ducky) = row_brw(self, RB::RB2b) else {
                unreachable!()
            };
            let RBO::B(has_sad64) = row_brw(self, RB::RB3) else {
                unreachable!()
            };
            let RBO::B(has_svc_lc) = row_brw(self, RB::RB3b) else {
                unreachable!()
            };
            let RBO::I2(use_sc_tools, gf_idx) = row_brw(self, RB::RB4) else {
                unreachable!()
            };
            let RBO::I3(width, height, svc_tl) = row_brw(self, RB::RB5) else {
                unreachable!()
            };
            let tok_alloc = {
                let RBO::RB0(tk) = row_brw(self, RB::RB0) else {
                    unreachable!()
                };
                !tk.tile_tok[0][0].is_null() && !tk.tplist[0][0].is_null()
            };
            let use_ducky_q = use_ducky && {
                let RBO::Dfi(dfi) = row_brw(self, RB::Dfi) else {
                    unreachable!()
                };
                dfi.qp_mode as i32 == DUCKY_ENCODE_FRAME_MODE_QINDEX as i32
            };
            let giu = usize::try_from(gf_idx).unwrap_or(usize::MAX);
            if !has_p || giu >= MAX_STATIC_GF_GROUP_LENGTH as usize {
                fail_ef("WithRow: invalid ppi/gf_idx");
            }
            let RBO::Pr0(gf_size, gf_update_type) = row_brw(self, RB::Pr0(giu)) else {
                unreachable!()
            };
            let RBO::Pr1(rtc_non_ref, use_svc) = row_brw(self, RB::Pr1) else {
                unreachable!()
            };
            let svc_key = if use_svc {
                if !has_svc_lc || svc_tl < 0 {
                    fail_ef("WithRow: invalid svc");
                }
                let RBO::B(v) = row_brw(self, RB::SvcK(svc_tl as isize)) else {
                    unreachable!()
                };
                v
            } else {
                false
            };
            let RBO::RA0((td, oxcf, sf, sp, ti), (qp, dq, mp), (cf, feat, tiles), (rc, svc)) =
                row_brw(self, RB::RA0)
            else {
                unreachable!()
            };
            let ro = RowRo {
                oxcf,
                sf,
                sp,
                ti,
                qp,
                dq,
                mp,
                cf,
                feat,
                tiles,
                rc,
                svc,
                gf_size,
                gf_update_type,
                row_mt,
                allow_update_cdf,
                cb_delta_rdmult,
                use_ducky,
                use_ducky_q,
                use_sc_tools,
                has_sad64,
                gf_idx,
                rtc_non_ref,
                num_planes: num_planes_from_seq(sp),
                intra_only: matches!(u32::from(cf.frame_type), KEY_FRAME | INTRA_ONLY_FRAME),
                no_stats,
                tok_alloc,
                sb_cols: sb_cols_in_tile(sp.mib_size_log2, ti),
                svc_key,
                width,
                height,
            };
            f(td, &ro)
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        pub(super) fn op(&mut self, op: RowOp<'_>) -> RowOut {
            dispatch_row(self, op)
        }
    }

    struct FrameScratch {
        pre_tok: *mut TokenExtra,
        tplist: *mut TokenList,
        hash_bufs: [*mut u32; 2],
        hash_dims: (i32, i32),
        /// Block size and source buffer the next `HashStep` must use.
        hash_next: (i32, usize),
    }

    impl FrameScratch {
        #[inline(always)]
        fn zero() -> Self {
            Self {
                pre_tok: ptr::null_mut(),
                tplist: ptr::null_mut(),
                hash_bufs: [ptr::null_mut(); 2],
                hash_dims: (0, 0),
                hash_next: (0, 0),
            }
        }
    }

    /// Access to the compressor between tiles. All fields are private, so only the
    /// interpreters change the state their checks rely on.
    pub(super) struct FrameEnv<'a> {
        cpi: *mut AV1_COMP,
        st: FrameScratch,
        _m: PhantomData<&'a ()>,
    }

    impl<'a> FrameEnv<'a> {
        // SAFETY: `cpi` must point to a valid, exclusively owned `AV1_COMP` for `'a`, in the
        // state the encoder keeps between frames: every buffer it names is null or as large as
        // its size fields say, and `error` is armed when `setjmp` is set (no
        // tile/row-MT workers active across `with_cpi`/`with_frame`; shared `(*cpi).ppi` is never
        // whole-struct borrowed and `&mut (*ppi).frame_probs` is skipped when `frame_parallel_level > 0`).
        #[inline]
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            let (st, _m) = (FrameScratch::zero(), PhantomData);
            Self { cpi, st, _m }
        }

        #[inline(always)]
        pub(super) fn with_cpi<R>(&mut self, f: impl FnOnce(&mut AV1_COMP) -> R) -> R {
            let FBO::Cpi(c) = frm_brw(self, FB::Cpi) else {
                unreachable!()
            };
            f(c)
        }

        #[inline(always)]
        pub(super) fn with_frame<R>(
            &mut self,
            f: impl FnOnce(&mut AV1_COMP, &FrameRo<'_>) -> R,
        ) -> R {
            let (stat_gen, stat_2p) = (frm_ffi(self, FF::Sgs).b, frm_ffi(self, FF::Sc2p).b);
            let (has_p, gi) = self.with_cpi(|c| (!c.ppi.is_null(), c.gf_frame_index as usize));
            if !has_p || gi >= MAX_STATIC_GF_GROUP_LENGTH as usize {
                fail_ef("WithFrame: invalid ppi/gf_idx");
            }
            let FBO::I(ut_i) = frm_brw(self, FB::PpiU(gi)) else {
                unreachable!()
            };
            let FBO::U8(gf_update_type) = frm_brw(self, FB::PpiG(gi)) else {
                unreachable!()
            };
            let FBO::B(gf_parallel) = frm_brw(self, FB::PpiP(gi)) else {
                unreachable!()
            };
            let ut_idx = ut_i as usize;
            if ut_idx >= 7 {
                fail_ef("WithFrame: ut OOB");
            }
            let FBO::I(warped_prob) = frm_brw(self, FB::WpVal(ut_idx)) else {
                unreachable!()
            };
            let sp_val = {
                let FBO::Seq(sp) = frm_brw(self, FB::Seq) else {
                    unreachable!()
                };
                *sp
            };
            let num_planes = num_planes_from_seq(&sp_val);
            let FBO::Cpi(c) = frm_brw(self, FB::Cpi) else {
                unreachable!()
            };
            let ro = FrameRo {
                sp: &sp_val,
                gf_update_type,
                gf_parallel,
                superres: c.common.width != c.common.superres_upscaled_width,
                stat_gen,
                stat_2p,
                intra_only: matches!(
                    u32::from(c.common.current_frame.frame_type),
                    KEY_FRAME | INTRA_ONLY_FRAME
                ),
                num_planes,
                warped_prob,
                ut_idx,
            };
            f(c, &ro)
        }

        #[inline(always)]
        pub(super) fn op(&mut self, op: FrameOp) -> FrameOut {
            dispatch_frame(self, op)
        }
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
    ((*x).cnt_zeromv, (*x).sb_col_scroll, (*x).sb_row_scroll) = (0, 0, 0);
}

fn acc_rtc_safe(r: &mut RATE_CONTROL, m: &MACROBLOCK) {
    r.cnt_zeromv += m.cnt_zeromv;
    r.num_col_blscroll_last_tl0 += m.sb_col_scroll;
    r.num_row_blscroll_last_tl0 += m.sb_row_scroll;
}

// SAFETY: `cpi` and `x` must point to valid, initialized structs.
pub unsafe extern "C-unwind" fn av1_accumulate_rtc_counters(
    c: *mut AV1_COMP,
    x: *const MACROBLOCK,
) {
    if (*c).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        av1_accumulate_cyclic_refresh_counters((*c).cyclic_refresh, x);
    }
    acc_rtc_safe(&mut (*c).rc, &*x);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `xd`, and `ref_0` must be valid, with `(*ref_0).buf`
// readable for the `plane_bsize` block at `(*ref_0).stride` (and properly
// `CONVERT_TO_BYTEPTR`-encoded when `use_hbd != 0`).
pub unsafe extern "C-unwind" fn av1_get_perpixel_variance(
    c: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    r: *const buf_2d,
    bs: BLOCK_SIZE,
    pl: i32,
    hbd: i32,
) -> u32 {
    let (p, mut sse) = (&(*xd).plane[pl as usize], 0u32);
    let pbs = get_plane_block_size(bs, p.subsampling_x, p.subsampling_y);
    let f = (*(*c).ppi).fn_ptr[pbs as usize].vf.expect("v");
    let o = get_var_offs(hbd, (*xd).bd);
    core::perpixel_variance_from_total(f((*r).buf, (*r).stride, o, 0, &mut sse), pbs)
}

// SAFETY: `cpi`, `xd`, and `ref_0` must satisfy `av1_get_perpixel_variance`.
pub unsafe extern "C-unwind" fn av1_get_perpixel_variance_facade(
    c: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    r: *const buf_2d,
    bs: BLOCK_SIZE,
    pl: i32,
) -> u32 {
    av1_get_perpixel_variance(c, xd, r, bs, pl, is_cur_buf_hbd(xd))
}

type PlaneStep<'a> = (
    &'a mut buf_2d,
    BLOCK_SIZE,
    *mut u8,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
);

#[inline]
fn setup_src_planes_safe(
    x: &mut MACROBLOCK,
    s: *const YV12_BUFFER_CONFIG,
    p: ([*mut u8; 3], [i32; 2], [i32; 2], [i32; 2]),
    rcnb: (i32, i32, i32, BLOCK_SIZE),
    mut step: impl FnMut(PlaneStep<'_>),
) {
    x.e_mbd.cur_buf = s;
    for i in 0..rcnb.2.min(3) as usize {
        let u = usize::from(i > 0);
        let (sx, sy) = (
            x.e_mbd.plane[i].subsampling_x,
            x.e_mbd.plane[i].subsampling_y,
        );
        step((
            &mut x.plane[i].src,
            rcnb.3,
            p.0[i],
            p.1[u],
            p.2[u],
            p.3[u],
            rcnb.0,
            rcnb.1,
            sx,
            sy,
        ));
    }
}

// SAFETY: `x` and `src` must point to valid initialized structs with plane
// buffers covering `(mi_row, mi_col)` for `bsize` and `num_planes`.
pub unsafe extern "C-unwind" fn av1_setup_src_planes(
    x: *mut MACROBLOCK,
    s: *const YV12_BUFFER_CONFIG,
    r: i32,
    c: i32,
    np: i32,
    bs: BLOCK_SIZE,
) {
    let b = (*s).c2rust_unnamed_4.buffers;
    let w = (*s).c2rust_unnamed_1.crop_widths;
    let h = (*s).c2rust_unnamed_2.crop_heights;
    let t = (*s).c2rust_unnamed_3.strides;
    let (f, z) = (setup_pred_plane, ptr::null());
    setup_src_planes_safe(&mut *x, s, (b, w, h, t), (r, c, np, bs), |a| {
        f(a.0, a.1, a.2, a.3, a.4, a.5, a.6, a.7, z, a.8, a.9);
    });
}

// SAFETY: `cpi` (`(*cpi).common.error` with active setjmp) must be valid.
pub unsafe extern "C-unwind" fn av1_alloc_tile_data(cpi: *mut AV1_COMP) {
    core::alloc_tile_data(&mut env::FrameEnv::new(cpi));
}

// SAFETY: `cpi`, `(*cpi).tile_data` (sized for `tiles.cols * tiles.rows`),
// `(*cpi).common.fc`, and `(*cpi).common.seq_params` must be valid.
pub unsafe extern "C-unwind" fn av1_init_tile_data(cpi: *mut AV1_COMP) {
    core::init_tile_data(&mut env::FrameEnv::new(cpi));
}

// SAFETY: as for `RowEnv::new`, and `(r, c)` is the next superblock of that row: the superblocks it
// predicts from are finished. `td.pc_root` is a tree for the superblock size.
unsafe fn encode_nonrd_sb(env: &mut env::RowEnv<'_>, r: i32, c: i32, seg_skip: i32) {
    use env::{row_c, RC as C};
    let fixed = core::prepare_nonrd_sb(env, r, c, seg_skip);
    // SAFETY: the offsets of this superblock were set last, and the caller guarantees that its
    // neighbors are finished.
    unsafe { row_c(env, fixed.map_or(C::Vbp(r, c), |bsize| C::Sfp(r, c, bsize))) };
    core::finish_nonrd_sb_setup(env, r, c);
    // SAFETY: the partitioning and the quantizers were just set, the caller owns the tree.
    unsafe { row_c(env, C::Nrup(r, c)) };
}

// SAFETY: as for `encode_nonrd_sb`, but `td.pc_root` is null or an unused tree.
unsafe fn encode_rd_sb(env: &mut env::RowEnv<'_>, r: i32, c: i32, seg_skip: i32) {
    use core::{LfFill, RdPart};
    use env::{row_c, RowOp, SbBufKind, RC as C};
    const DRY: SB_MULTI_PASS_MODE = SB_DRY_PASS as SB_MULTI_PASS_MODE;
    // SAFETY: the superblock is the current one and its neighbors are finished.
    let sms = |env: &mut env::RowEnv<'_>| unsafe {
        if core::wants_simple_motion_search(env) {
            row_c(env, C::Isms(r, c));
        }
    };
    // SAFETY: the cells belong to this superblock, or with 8x8 mode info, like in the original,
    // to the superblocks the caller encodes.
    let fill_lf = |env: &mut env::RowEnv<'_>, lf: LfFill| unsafe {
        if let Some((level, n)) = lf {
            row_c(env, C::FillLf(r, c, level, n));
        }
    };
    // SAFETY: the callers set up the quantizers and limits; the tree is new.
    let pick = |env: &mut env::RowEnv<'_>, rdc: &mut RD_STATS, pass| unsafe {
        env.op(RowOp::AllocPcRoot);
        row_c(env, C::Rpp(r, c, rdc, pass));
    };
    let mut rdc = core::ZERO_RD_STATS;
    sms(env);
    let lf = core::init_encode_rd_sb(env, &mut rdc, r, c, true);
    fill_lf(env, lf);
    let (part, fit) = core::plan_rd_sb(env, r, c, seg_skip);
    let search = match part {
        RdPart::Search(s) => s,
        part => {
            let set = match part {
                RdPart::Fixed(bsize) => C::Sfp(r, c, bsize),
                _ => C::Vbp(r, c),
            };
            // SAFETY: the offsets of this superblock were set last.
            unsafe { row_c(env, set) };
            env.op(RowOp::AllocPcRoot);
            // SAFETY: the partitioning was just set and the tree is new.
            unsafe { row_c(env, C::Rup(r, c)) };
            env.op(RowOp::FreePcRoot);
            if fit {
                // SAFETY: as for `Imf` below.
                unsafe { row_c(env, C::Imf) };
            }
            return;
        }
    };
    // SAFETY: no reference into the motion-search tree is live.
    unsafe {
        row_c(env, C::Gtpl(r, c));
        row_c(env, C::Rsms);
    }
    if let Some(limits) = search.predict_max {
        // SAFETY: the motion-search tree was reset for this superblock.
        let pred = unsafe { row_c(env, C::Gpf(r, c)) };
        core::set_predicted_max_partition(env, pred, limits);
    }
    if let Some((frame_type, res, start)) = search.sweep {
        let kind = SbBufKind::Cache;
        core::alloc_sb_buf(env, kind);
        // SAFETY: the buffer was just allocated.
        unsafe { row_c(env, C::Bsb(kind, r, c)) };
        let requantize = |env: &mut env::RowEnv<'_>, rdc: &mut RD_STATS, delta| {
            sms(env);
            let lf = core::sb_qp_sweep_init_quantizers(env, rdc, r, c, delta);
            fill_lf(env, lf);
            // SAFETY: the backup above holds the state of this superblock.
            unsafe { row_c(env, C::RestoreKeepQ(kind, r, c)) };
        };
        let (mut winner, mut cur) = (core::ZERO_RD_STATS, core::ZERO_RD_STATS);
        env.op(RowOp::InvalidRdStats(&mut winner));
        let mut best = start;
        let (mut delta, end) = core::sb_qp_sweep_range(frame_type);
        while delta <= end {
            requantize(env, &mut cur, delta);
            pick(env, &mut cur, DRY);
            if core::should_update_qp_sweep_winner(winner.rdcost, cur.rdcost, delta, best, start) {
                winner = cur;
                best = start + delta;
            }
            delta += res;
        }
        requantize(env, &mut rdc, best - start);
        env.op(RowOp::FreeSbBuf(kind));
    }
    if search.multipass {
        let kind = SbBufKind::FpStats;
        core::alloc_sb_buf(env, kind);
        // SAFETY: the buffer was just allocated.
        unsafe { row_c(env, C::Bsb(kind, r, c)) };
        pick(env, &mut rdc, DRY);
        sms(env);
        let lf = core::init_encode_rd_sb(env, &mut rdc, r, c, false);
        fill_lf(env, lf);
        // SAFETY: the backup above holds the state of this superblock, and no reference into the
        // motion-search tree is live.
        unsafe {
            row_c(env, C::Rsms);
            row_c(env, C::Restore(kind, r, c));
        }
        pick(env, &mut rdc, SB_WET_PASS as SB_MULTI_PASS_MODE);
        env.op(RowOp::FreeSbBuf(kind));
    } else {
        pick(env, &mut rdc, SB_SINGLE_PASS as SB_MULTI_PASS_MODE);
    }
    env.with_row(|td, _| td.mb.sb_enc.tpl_data_count = 0);
    if fit {
        // SAFETY: the plan asks for the fit only in a frame with one tile, and the speed features
        // turn this model off with row multithreading, so no other worker uses the tile.
        unsafe { row_c(env, C::Imf) };
    }
}

// SAFETY: `cpi`, `td`, and tile `(tr, tc)` must be as `RowEnv::new` requires for the superblock row
// at `mr`. With row multithreading, every other row of the tile is encoded through this function too.
pub unsafe extern "C-unwind" fn av1_encode_sb_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tr: i32,
    tc: i32,
    mr: i32,
) {
    use env::{row_c, RC as C};
    let env = &mut env::RowEnv::new(cpi, td, (tr, tc), mr);
    let p = core::begin_sb_row(env, mr);
    let (mut c, mut sb_col) = (p.mi_col_start, 0);
    while c < p.mi_col_end {
        // SAFETY: `sb_row` is this row; the wait covers the superblocks this one predicts from.
        unsafe { row_c(env, C::SyncRd(p.sb_row, sb_col - p.delay_wait)) };
        if core::must_exit(env) {
            break;
        }
        if p.load_ctx {
            let last = p.mi_col_end <= c + p.mib_size;
            let load = if sb_col == 0 {
                C::CtxLoad(0)
            } else {
                C::CtxAvg(sb_col - i32::from(last))
            };
            // SAFETY: `SyncRd` waited until the row above saved this entry.
            unsafe { row_c(env, load) };
        }
        let seg_skip = core::prepare_sb(env, &p, c);
        if seg_skip == 0 && core::grade_source_content_sb(env, mr, c) {
            // SAFETY: the superblock is the current one.
            unsafe { row_c(env, C::Scs(mr, c)) };
        }
        // SAFETY: the rows above are far enough ahead, and this loop encoded the superblocks to
        // the left. The non-RD path runs on the tree its caller allocated for the frame.
        unsafe {
            if p.use_nonrd {
                encode_nonrd_sb(env, mr, c, seg_skip);
            } else {
                encode_rd_sb(env, mr, c, seg_skip);
            }
        }
        if p.save_ctx && (p.sb_cols == 1 || sb_col >= 1) {
            // SAFETY: the row below waits for the `SyncWr` that follows before it loads this entry.
            unsafe { row_c(env, C::CtxSave((sb_col - 1).max(0))) };
        }
        // SAFETY: superblock `sb_col` is finished.
        unsafe { row_c(env, C::SyncWr(p.sb_row, sb_col, p.sb_cols)) };
        c += p.mib_size;
        sb_col += 1;
    }
    core::finish_sb_row(env, &p);
}

// SAFETY: `cpi`, `td`, and tile `(tr, tc)` must be as `RowEnv::new` requires, except that this
// function sets up the above contexts of the tile. No other thread encodes the tile.
pub unsafe extern "C-unwind" fn av1_encode_tile(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tr: i32,
    tc: i32,
) {
    let (cm, x) = (&raw mut (*cpi).common, &raw mut (*td).mb);
    let (xd, sp) = (&raw mut (*x).e_mbd, (*cm).seq_params);
    let t = (*cpi)
        .tile_data
        .offset((tr * (*cm).tiles.cols + tc) as isize);
    let ti = (*t).tile_info;
    if (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
        av1_inter_mode_data_init(t);
    }
    av1_zero_above_context(cm, xd, ti.mi_col_start, ti.mi_col_end, tr);
    av1_init_above_context(&raw mut (*cm).above_contexts, av1_num_planes(cm), tr, xd);
    if (*cpi).oxcf.intra_mode_cfg.enable_cfl_intra {
        cfl_init(&raw mut (*xd).cfl, sp);
    }
    if let Some(rec) = (*x).txfm_search_info.mb_rd_record.as_mut() {
        av1_crc32c_calculator_init(&raw mut rec.crc_calculator);
    }
    let mut mi_row = ti.mi_row_start;
    while mi_row < ti.mi_row_end {
        av1_encode_sb_row(cpi, td, tr, tc, mi_row);
        mi_row += (*sp).mib_size;
    }
    (*t).abs_sum_level = (*td).abs_sum_level;
}

// SAFETY: as for `FrameEnv::new`, and `core::begin_frame` ran for this frame.
unsafe fn encode_frame_internal(env: &mut env::FrameEnv<'_>) {
    use core::TileMode;
    use env::{frm_c, FrameOp, FC as C};
    // SAFETY: no tile worker runs before the tile stage, and no reference into the mode info or
    // the block data is live between the requests. Each group below follows the setup that the
    // contract of `frm_c` names.
    unsafe {
        if env.with_cpi(|c| c.sf.rt_sf.use_nonrd_pick_mode == 0) {
            frm_c(env, C::SetupMi);
        }
        frm_c(env, C::SetMiOff);
        let (default_lf, do_hash) = core::setup_frame_tools(env);
        frm_c(env, C::Fiq);
        frm_c(env, C::Ssp);
        let allow_mfmv = core::setup_reference_masks(env, default_lf);
        frm_c(env, C::Cgmf);
        frm_c(env, C::Crfs);
        if allow_mfmv {
            frm_c(env, C::Smf);
        }
        let mode = core::select_tile_mode(env);
        frm_c(env, C::Irc);
        frm_c(env, C::Spb);
        match mode {
            TileMode::RowMt => frm_c(env, C::Etrmt),
            TileMode::TileMt => frm_c(env, C::Etmt),
            TileMode::Single(nonrd) => {
                env.op(FrameOp::InitPcRoot(nonrd));
                let (rows, cols) = core::prepare_tiles(env);
                frm_c(env, C::Amb);
                for r in 0..rows {
                    for c in 0..cols {
                        core::begin_tile(env);
                        frm_c(env, C::EncTile(r, c));
                        core::finish_tile(env);
                    }
                }
                frm_c(env, C::Dmb);
                env.op(FrameOp::FreeFramePcRoot);
            }
        }
        core::finish_frame(env, do_hash);
    }
}

// SAFETY: `cpi` and all initialized frame/reference/tile buffers must be valid.
pub unsafe extern "C-unwind" fn av1_encode_frame(cpi: *mut AV1_COMP) {
    let env = &mut env::FrameEnv::new(cpi);
    let update_params = core::begin_frame(env);
    encode_frame_internal(env);
    core::update_frame_params(env, update_params);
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

    #[test]
    fn should_build_intrabc_hash_table_respects_disabled_intrabc() {
        // N1 regression: `do_hash` must reflect `allow_intrabc` AFTER superres
        // and `enable_intrabc = 0` clear it.
        assert!(should_build_intrabc_hash_table(
            false, true, true, true, 0, 0
        ));
        assert!(!should_build_intrabc_hash_table(
            false, true, false, true, 0, 0
        ));
        assert!(!should_build_intrabc_hash_table(
            false, false, true, true, 0, 0
        ));
        assert!(!should_build_intrabc_hash_table(
            false, true, true, false, 0, 0
        ));
        assert!(!should_build_intrabc_hash_table(
            true, true, true, true, 0, 0
        ));
        assert!(!should_build_intrabc_hash_table(
            false, true, true, true, 1, 0
        ));
        assert!(should_build_intrabc_hash_table(
            false, true, true, true, 1, 1
        ));
    }

    #[test]
    #[should_panic(expected = "encodeframe: SaveRowCtx: OOB")]
    fn save_row_ctx_rejects_out_of_bounds_index() {
        // B5 Rule A Miri regression: out-of-bounds `SaveRowCtx(3)` on a 1-SB
        // tile with a 1-entry `row_ctx` must panic cleanly without UB.
        // SAFETY: All structs are zero-initialized and live for the duration of
        // the `RowEnv` call (and dropped automatically on unwind).
        unsafe {
            let mut seq: SequenceHeader = ::core::mem::zeroed();
            seq.mib_size_log2 = 4; // 64x64 SB = 16 MI units
            seq.sb_size = BLOCK_64X64;

            let mut tile_ctx: FRAME_CONTEXT = ::core::mem::zeroed();
            let mut row_ctx = [::core::mem::zeroed::<FRAME_CONTEXT>(); 1];

            let mut tile: TileDataEnc = ::core::mem::zeroed();
            tile.tile_info.mi_col_start = 0;
            tile.tile_info.mi_col_end = 16; // 1 SB column

            let mut cpi = box_zeroed::<AV1_COMP>();
            cpi.common.seq_params = &raw mut seq;
            cpi.common.tiles.cols = 1;
            cpi.common.tiles.rows = 1;
            cpi.tile_data = &raw mut tile;
            cpi.allocated_tiles = 1;

            let mut td = box_zeroed::<ThreadData>();
            td.mb.row_ctx = row_ctx.as_mut_ptr();
            td.mb.e_mbd.tile_ctx = &raw mut tile_ctx;

            let mut env = super::env::RowEnv::new(&raw mut *cpi, &raw mut *td, (0, 0), 0);
            super::env::row_c(&mut env, super::env::RC::CtxSave(3));
        }
    }

    #[test]
    #[should_panic(expected = "encodeframe: ReadTplCur: OOB")]
    fn read_tpl_cur_panics_on_null_tpl_frame() {
        // B5 Rule A Miri regression: `ReadTplCur` must panic cleanly when
        // `ppi.tpl_data.tpl_frame` is null instead of offsetting a null pointer.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi = box_zeroed::<AV1_PRIMARY>();
            let mut cpi = box_zeroed::<AV1_COMP>();
            cpi.ppi = &raw mut *ppi;
            let mut env = super::env::FrameEnv::new(&raw mut *cpi);
            env.op(super::env::FrameOp::ReadTplCur(0, 0, 0));
        }
    }

    #[test]
    #[should_panic(expected = "encodeframe: ReadTplMeta: null tpl_frame")]
    fn read_tpl_meta_panics_on_null_tpl_frame_when_ready() {
        // B5 Rule A Miri regression: `ReadTplMeta` must panic cleanly when
        // `tpl_data.ready != 0` and `tpl_frame` is null.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi = box_zeroed::<AV1_PRIMARY>();
            ppi.tpl_data.ready = 1;
            let mut cpi = box_zeroed::<AV1_COMP>();
            cpi.ppi = &raw mut *ppi;
            let mut env = super::env::FrameEnv::new(&raw mut *cpi);
            env.op(super::env::FrameOp::ReadTplMeta);
        }
    }

    #[test]
    #[should_panic(expected = "encodeframe: InitRefFrameSpace: null ppi")]
    fn init_ref_frame_space_panics_on_null_ppi() {
        // B5 Rule A Miri regression: `InitRefFrameSpace` must panic cleanly
        // when `cpi.ppi` is null instead of dereferencing a null pointer.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut seq: SequenceHeader = ::core::mem::zeroed();
            seq.sb_size = BLOCK_64X64;
            let mut tile: TileDataEnc = ::core::mem::zeroed();
            let mut cpi = box_zeroed::<AV1_COMP>();
            cpi.common.seq_params = &raw mut seq;
            cpi.common.tiles.cols = 1;
            cpi.common.tiles.rows = 1;
            cpi.tile_data = &raw mut tile;
            cpi.allocated_tiles = 1;
            let mut td = box_zeroed::<ThreadData>();

            let mut env = super::env::RowEnv::new(&raw mut *cpi, &raw mut *td, (0, 0), 0);
            env.op(super::env::RowOp::InitRefFrameSpace(0, 0, false));
        }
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
    #[should_panic(expected = "encodeframe: ReadTemporalMv: OOB")]
    fn read_temporal_mv_rejects_overflow_coords() {
        let mut mv_slot: TPL_MV_REF = unsafe { ::core::mem::zeroed() };
        let mut cpi = box_zeroed::<AV1_COMP>();
        cpi.common.tpl_mvs = &raw mut mv_slot;
        cpi.common.tpl_mvs_mem_size = 1;
        cpi.common.mi_params.mi_stride = i32::MAX;
        // SAFETY: `cpi` is valid and exclusively owned for the call.
        let mut env = unsafe { super::env::FrameEnv::new(&raw mut *cpi) };
        env.op(super::env::FrameOp::ReadTemporalMv(i32::MAX, 0, 1, 0, 0));
    }

    #[test]
    #[should_panic(expected = "encodeframe: ClampSegMap: overflow")]
    fn clamp_seg_map_rejects_overflow_dims() {
        let mut byte = 0u8;
        let mut cpi = box_zeroed::<AV1_COMP>();
        cpi.enc_seg.map = &raw mut byte;
        cpi.common.mi_params.mi_rows = i32::MAX;
        cpi.common.mi_params.mi_cols = i32::MAX;
        // SAFETY: `cpi` is valid and exclusively owned for the call.
        let mut env = unsafe { super::env::FrameEnv::new(&raw mut *cpi) };
        env.op(super::env::FrameOp::ClampSegMap(1));
    }

    #[test]
    #[should_panic(expected = "encodeframe: Ducky: idx OOB")]
    fn ducky_deltaq_rejects_oob_index() {
        let mut seq: SequenceHeader = unsafe { ::core::mem::zeroed() };
        seq.sb_size = BLOCK_64X64;
        seq.mib_size = 16;
        seq.mib_size_log2 = 4;
        let mut tile: TileDataEnc = unsafe { ::core::mem::zeroed() };
        let mut q = 10i32;
        let mut cpi = box_zeroed::<AV1_COMP>();
        cpi.common.seq_params = &raw mut seq;
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        cpi.common.tiles.cols = 1;
        cpi.common.tiles.rows = 1;
        cpi.tile_data = &raw mut tile;
        cpi.allocated_tiles = 1;
        cpi.ducky_encode_info.frame_info.superblock_encode_qindex = &raw mut q;
        let mut td = box_zeroed::<ThreadData>();
        // SAFETY: pointers are valid for the call.
        let mut env = unsafe { super::env::RowEnv::new(&raw mut *cpi, &raw mut *td, (0, 0), 0) };
        env.op(super::env::RowOp::QueryDeltaQ(
            super::env::DeltaQKind::Ducky(1),
            0,
            0,
        ));
    }

    #[cfg(not(miri))]
    #[test]
    fn non_screen_frame_after_smaller_screen_frame_encodes_without_token_panic() {
        // Regression test: encoding 512x512 default -> 256x256 screen (allocating
        // `token_info` for 256x256) -> 512x512 default must NOT panic in
        // `InitOneTile`, `SetTokStart`, or `SetTokEnd` for either 1 tile or 2 tile
        // columns.
        use crate::aom::aom_codec::aom_codec_control;
        use crate::aom::aom_encoder::{enc_config_default, enc_encode, enc_open, enc_set_config};
        use crate::aom::aom_image::{aom_img_alloc_with_cb, aom_img_free};

        for tile_cols_log2 in [0_i32, 1_i32] {
            let mut raw_cfg = enc_config_default(AOM_USAGE_ALL_INTRA).expect("default cfg");
            raw_cfg.0.g_w = 512;
            raw_cfg.0.g_h = 512;
            raw_cfg.0.g_threads = 1;
            raw_cfg.0.g_lag_in_frames = 0;

            let mut ctx = enc_open(&raw_cfg.0, 0).expect("open encoder");
            // SAFETY: Standard libaom encoder sequence across 3 frames with dynamic
            // resolution and content-type changes.
            unsafe {
                assert_eq!(
                    aom_codec_control(&raw mut ctx.ctx, AOME_SET_CPUUSED as i32, 6_i32),
                    AOM_CODEC_OK
                );
                assert_eq!(
                    aom_codec_control(
                        &raw mut ctx.ctx,
                        AV1E_SET_TILE_COLUMNS as i32,
                        tile_cols_log2,
                    ),
                    AOM_CODEC_OK
                );

                let img512 = aom_img_alloc_with_cb(
                    ::core::ptr::null_mut(),
                    AOM_IMG_FMT_I420,
                    512,
                    512,
                    1,
                    None,
                    ::core::ptr::null_mut(),
                );
                let img256 = aom_img_alloc_with_cb(
                    ::core::ptr::null_mut(),
                    AOM_IMG_FMT_I420,
                    256,
                    256,
                    1,
                    None,
                    ::core::ptr::null_mut(),
                );
                assert!(!img512.is_null() && !img256.is_null());

                // Frame 0: 512x512 default
                assert_eq!(
                    aom_codec_control(
                        &raw mut ctx.ctx,
                        AV1E_SET_TUNE_CONTENT as i32,
                        AOM_CONTENT_DEFAULT as i32,
                    ),
                    AOM_CODEC_OK
                );
                enc_encode(&mut ctx, Some(&*img512), 0, 1, AOM_EFLAG_FORCE_KF as u32)
                    .expect("encode 512x512 default #1");

                // Frame 1: 256x256 screen (allocates token_info for 256x256)
                raw_cfg.0.g_w = 256;
                raw_cfg.0.g_h = 256;
                enc_set_config(&mut ctx, &raw_cfg.0).expect("resize cfg to 256x256");
                assert_eq!(
                    aom_codec_control(
                        &raw mut ctx.ctx,
                        AV1E_SET_TUNE_CONTENT as i32,
                        AOM_CONTENT_SCREEN as i32,
                    ),
                    AOM_CODEC_OK
                );
                enc_encode(&mut ctx, Some(&*img256), 1, 1, AOM_EFLAG_FORCE_KF as u32)
                    .expect("encode 256x256 screen");

                // Frame 2: 512x512 default (tokens_allocated stays at 256x256 size)
                raw_cfg.0.g_w = 512;
                raw_cfg.0.g_h = 512;
                enc_set_config(&mut ctx, &raw_cfg.0).expect("resize cfg back to 512x512");
                assert_eq!(
                    aom_codec_control(
                        &raw mut ctx.ctx,
                        AV1E_SET_TUNE_CONTENT as i32,
                        AOM_CONTENT_DEFAULT as i32,
                    ),
                    AOM_CODEC_OK
                );
                enc_encode(&mut ctx, Some(&*img512), 2, 1, AOM_EFLAG_FORCE_KF as u32)
                    .expect("encode 512x512 default #2");

                aom_img_free(img256);
                aom_img_free(img512);
            }
        }
    }

    #[cfg(not(miri))]
    #[test]
    fn screen_content_intra_with_intrabc_disabled_skips_hash_table() {
        // End-to-end N1 regression: encoding a screen-content intra frame with
        // `AV1E_SET_ENABLE_INTRABC = 0` must NOT build `intrabc_hash_table`
        // (leaving `crc_initialized == 0` and `p_lookup_table.is_null()`), while
        // `AV1E_SET_ENABLE_INTRABC = 1` does initialize it (`crc_initialized == 1`).
        use crate::aom::aom_codec::aom_codec_control;
        use crate::aom::aom_encoder::{enc_config_default, enc_encode, enc_open};
        use crate::aom::aom_image::{aom_img_alloc_with_cb, aom_img_free};

        let run_case = |enable_intrabc: i32| -> (i32, bool) {
            let mut raw_cfg = enc_config_default(AOM_USAGE_ALL_INTRA).expect("default cfg");
            raw_cfg.0.g_w = 64;
            raw_cfg.0.g_h = 64;
            raw_cfg.0.g_threads = 1;
            raw_cfg.0.g_lag_in_frames = 0;

            let mut ctx = enc_open(&raw_cfg.0, 0).expect("open encoder");
            // SAFETY: Standard libaom encoder control/image/encode sequence on a
            // valid 64x64 I420 frame.
            unsafe {
                assert_eq!(
                    aom_codec_control(
                        &raw mut ctx.ctx,
                        AV1E_SET_TUNE_CONTENT as i32,
                        AOM_CONTENT_SCREEN as i32
                    ),
                    AOM_CODEC_OK
                );
                assert_eq!(
                    aom_codec_control(
                        &raw mut ctx.ctx,
                        AV1E_SET_ENABLE_INTRABC as i32,
                        enable_intrabc
                    ),
                    AOM_CODEC_OK
                );
                assert_eq!(
                    aom_codec_control(&raw mut ctx.ctx, AOME_SET_CPUUSED as i32, 6_i32),
                    AOM_CODEC_OK
                );

                let img = aom_img_alloc_with_cb(
                    ::core::ptr::null_mut(),
                    AOM_IMG_FMT_I420,
                    64,
                    64,
                    1,
                    None,
                    ::core::ptr::null_mut(),
                );
                assert!(!img.is_null());
                // Fill with sharp screen-like step pattern.
                for r in 0..64 {
                    let row = (*img).planes[0].offset((r * (*img).stride[0]) as isize);
                    for c in 0..64 {
                        *row.offset(c as isize) = if (r / 8 + c / 8) % 2 == 0 { 20 } else { 235 };
                    }
                }
                enc_encode(&mut ctx, Some(&*img), 0, 1, 0).expect("encode frame");

                let priv_ctx =
                    ctx.ctx.priv_0 as *const crate::av1::av1_cx_iface::aom_codec_alg_priv;
                let cpi = (*(*priv_ctx).ppi).cpi;
                let hi = &(*cpi).td.mb.intrabc_hash_info;
                let res = (
                    hi.crc_initialized,
                    hi.intrabc_hash_table.p_lookup_table.is_null(),
                );

                aom_img_free(img);
                res
            }
        };

        let (crc_off, table_null_off) = run_case(0);
        assert_eq!(
            crc_off, 0,
            "hash table must not be initialized when enable_intrabc=0"
        );
        assert!(table_null_off);

        let (crc_on, table_null_on) = run_case(1);
        assert_eq!(
            crc_on, 1,
            "hash table should initialize when screen-content intrabc is enabled"
        );
        assert!(table_null_on, "hash table is cleaned up after frame encode");
    }
}

#[cfg(test)]
mod bad_arguments {
    use super::env::{
        frm_brw, frm_c, frm_ffi, row_brw, row_c, row_ffi, FrameEnv, FrameOp, RowEnv, RowOp, FB, FC,
        FF, RB, RC, RF,
    };
    use super::*;
    use crate::av1::encoder::encodeframe_utils::Arena;

    /// A 128x128 monochrome frame with 64x64 superblocks, one tile and a 64x64 source.
    fn fx(a: &Arena) -> (*mut AV1_COMP, *mut ThreadData) {
        let (seq, cpi, td) = (a.zeroed::<SequenceHeader>(1), a.zeroed(1), a.zeroed(1));
        let (tile, ppi) = (a.zeroed::<TileDataEnc>(1), a.zeroed::<AV1_PRIMARY>(1));
        // SAFETY: all pointers come from the arena and are valid when zeroed.
        unsafe {
            let (cpi, td): (*mut AV1_COMP, *mut ThreadData) = (cpi, td);
            ((*seq).sb_size, (*seq).mib_size) = (BLOCK_64X64, 16);
            ((*seq).mib_size_log2, (*seq).monochrome) = (4, 1);
            ((*tile).tile_info.mi_col_end, (*tile).tile_info.mi_row_end) = (32, 32);
            let cm = &raw mut (*cpi).common;
            ((*cpi).ppi, (*ppi).cpi) = (ppi, cpi);
            ((*cpi).tile_data, (*cpi).allocated_tiles) = (tile, 1);
            ((*cm).tiles.cols, (*cm).tiles.rows, (*cm).seq_params) = (1, 1, seq);
            let row = || {
                let r = a.zeroed::<*mut u8>(1);
                *r = a.zeroed(64);
                r
            };
            // Monochrome frames have no chroma rows, like in the encoder.
            (*cm).above_contexts.entropy[0] = row().cast();
            (*cm).above_contexts.partition = row().cast();
            (*cm).above_contexts.txfm = row().cast();
            (
                (*cm).above_contexts.num_tile_rows,
                (*cm).above_contexts.num_mi_cols,
            ) = (1, 64);
            let mp = &raw mut (*cm).mi_params;
            ((*mp).mi_rows, (*mp).mi_cols) = (32, 32);
            ((*mp).mi_stride, (*mp).mi_alloc_stride) = (32, 32);
            ((*mp).mi_grid_size, (*mp).mi_alloc_size) = (1024, 1024);
            (*mp).mi_alloc_bsize = BLOCK_4X4;
            (*mp).mi_alloc = a.zeroed(1024);
            (*mp).mi_grid_base = a.zeroed(1024);
            (*mp).tx_type_map = a.zeroed(1024);
            let yv = a.zeroed::<YV12_BUFFER_CONFIG>(1);
            (*yv).c2rust_unnamed.widths = [64, 32];
            (*yv).c2rust_unnamed_0.heights = [64, 32];
            (*yv).c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 64;
            (*yv).c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 64;
            (*yv).c2rust_unnamed_3.strides = [64, 32];
            (*yv).c2rust_unnamed_4.buffers[0] = a.zeroed(4096);
            (*cpi).source = yv;
            (*cm).cur_frame = a.zeroed(1);
            (*td).mb.e_mbd.above_txfm_context = a.zeroed(64);
            (cpi, td)
        }
    }

    fn row_env(a: &Arena) -> RowEnv<'_> {
        let (c, td) = fx(a);
        // SAFETY: `fx` builds a valid compressor and thread data in the arena.
        unsafe { RowEnv::new(c, td, (0, 0), 0) }
    }

    fn frame_env(a: &Arena) -> FrameEnv<'_> {
        // SAFETY: `fx` builds a valid compressor in the arena.
        unsafe { FrameEnv::new(fx(a).0) }
    }

    #[test]
    fn frame_requests_refuse_a_reference_map_out_of_range() {
        let a = Arena::default();
        let (c, _) = fx(&a);
        for bad in [-2, REF_FRAMES as i32, 1000] {
            // SAFETY: `fx` builds a valid compressor in the arena.
            let mut e = unsafe {
                (*c).common.remapped_ref_idx[2] = bad;
                FrameEnv::new(c)
            };
            let hints = [0; 7];
            #[cfg_attr(not(debug_assertions), allow(unused_mut))]
            let mut calls = vec![FF::RefInfo(1), FF::Ssma, FF::Sfsb, FF::Emrf(&hints, 0)];
            #[cfg(debug_assertions)]
            calls.push(FF::RefPyr(1));
            for call in calls {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    frm_ffi(&mut e, call);
                }));
                let msg = r.expect_err("must refuse");
                assert!(msg
                    .downcast_ref::<String>()
                    .unwrap()
                    .contains("ref map OOB"));
            }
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
                unsafe { ($body)(&a) };
            }
        )*};
    }

    rejects! {
        pixel_outside_superblock, "px oob", |a| {
            let mut e = row_env(a);
            e.op(RowOp::SetupSrcPlanes(BLOCK_64X64, 0, 0));
            row_brw(&mut e, RB::PxU8(0, i32::MAX, 0));
        };
        set_offsets_outside_tile, "SB OOB", |a| {
            row_env(a).op(RowOp::SetOffsetsAndQuant(1000, 0, 0));
        };
        set_offsets_in_another_row, "SB OOB", |a| {
            row_env(a).op(RowOp::SetOffsetsAndQuant(16, 0, 0));
        };
        offsets_without_mode_info_extension, "null", |a| {
            row_env(a).op(RowOp::SetOffsets(0, 0));
        };
        source_planes_without_source, "null", |a| {
            let (c, td) = fx(a);
            (*c).source = ptr::null_mut();
            RowEnv::new(c, td, (0, 0), 0).op(RowOp::SetupSrcPlanes(BLOCK_64X64, 0, 0));
        };
        gradient_without_source_planes, "source planes not set up", |a| {
            row_brw(&mut row_env(a), RB::GradU8(0, 1, 1));
        };
        gradient_after_a_block_search, "source planes not set up", |a| {
            let mut e = row_env(a);
            e.op(RowOp::SetupSrcPlanes(BLOCK_64X64, 0, 0));
            row_c(&mut e, RC::Rsms);
            row_brw(&mut e, RB::GradU8(0, 1, 1));
        };
        variance_without_source_planes, "source planes not set up", |a| {
            row_ffi(&mut row_env(a), RF::Qvb);
        };
        mode_info_without_offsets, "mode info not set up", |a| {
            row_brw(&mut row_env(a), RB::CurMi);
        };
        cdef_cell_outside_superblock, "cdef cell", |a| {
            row_brw(&mut row_env(a), RB::Cdef(0, 0, 1, 0));
        };
        coefficient_buffer_missing, "null", |a| {
            row_ffi(&mut row_env(a), RF::Gcb(0, 0));
        };
        token_start_of_another_row, "token row", |a| {
            let (c, td) = fx(a);
            let tk = &raw mut (*c).token_info;
            (*tk).tile_tok[0][0] = a.zeroed(1);
            (*tk).tplist[0][0] = a.zeroed(4);
            RowEnv::new(c, td, (0, 0), 0).op(RowOp::SetTokStart(1, 0));
        };
        first_tile_off_its_token_buffer, "first tile", |a| {
            let (c, _) = fx(a);
            (*c).common.features.allow_screen_content_tools = true;
            let tk = &raw mut (*c).token_info;
            (*tk).tile_tok[0][0] = a.zeroed(64);
            (*tk).tokens_allocated = 64;
            (*tk).tplist[0][0] = a.zeroed(4096);
            let mut e = FrameEnv::new(c);
            e.op(FrameOp::ResetTileTokCursors);
            frm_brw(&mut e, FB::AdvTileTok(0, 0, 1, 0));
        };
        second_tile_array, "NewTiles", |a| {
            frm_brw(&mut frame_env(a), FB::NewTiles(1));
        };
        ready_tpl_model_without_frames, "null tpl_frame", |a| {
            let (c, _) = fx(a);
            (*(*c).ppi).tpl_data.ready = 1;
            frm_ffi(&mut FrameEnv::new(c), FF::Tsr(0));
        };
        source_planes_block_size, "bsize OOB", |a| {
            row_env(a).op(RowOp::SetupSrcPlanes(250, 0, 0));
        };
        token_end_without_start, "TokEnd", |a| {
            row_env(a).op(RowOp::SetTokEnd(0));
        };
        row_context_past_end, "SaveRowCtx: OOB", |a| {
            row_c(&mut row_env(a), RC::CtxSave(1000));
        };
        quant_plane_segment, "Ipq OOB", |a| {
            row_ffi(&mut row_env(a), RF::Ipq(99));
        };
        encode_missing_tile, "tile OOB", |a| {
            frm_c(&mut frame_env(a), FC::EncTile(50, 50));
        };
        init_missing_tile, "tile OOB", |a| {
            frm_ffi(&mut frame_env(a), FF::Ti(50, 0));
        };
        hash_step_before_alloc, "HashStep", |a| {
            frm_ffi(&mut frame_env(a), FF::HashStep(8, true, 0));
        };
        tpl_frame_past_group, "Tsr OOB", |a| {
            frm_ffi(&mut frame_env(a), FF::Tsr(-1));
        };
        gm_reference_past_end, "Gm OOB", |a| {
            frm_ffi(&mut frame_env(a), FF::Gm(99, (0, BLOCK_16X16, 0, 0, 0)));
        };
    }

    #[test]
    fn free_frame_pc_root_twice_is_a_no_op() {
        let a = Arena::default();
        let mut e = frame_env(&a);
        frm_ffi(&mut e, FF::Apc);
        frm_ffi(&mut e, FF::Fpc);
        frm_ffi(&mut e, FF::Fpc);
    }
}
