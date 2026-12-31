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
    av1_init_above_context, av1_num_planes, av1_zero_above_context, av1_zero_left_context,
    frame_is_intra_only, get_alloc_mi_idx, get_mi_grid_idx, get_ref_frame_buf, is_coded_lossless,
    set_mi_offsets,
};
use crate::av1::common::blockd::{
    av1_reset_loop_filter_delta, av1_setup_block_planes, get_plane_block_size, is_cur_buf_hbd,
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
use crate::av1::encoder::tokenize::{free_token_info, is_token_info_allocated};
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

    pub(super) const SPEC_TILE_TOK: AllocSpec = AllocSpec {
        expr: c"((cm)->error)->setjmp",
        file: c"upstream/aom/av1/encoder/tokenize.h",
        line: 130,
        func: c"alloc_token_info",
        dbg: b"Failed to allocate token_info->tile_tok[0][0] at %s:%d\0",
        rel: b"Failed to allocate token_info->tile_tok[0][0]\0",
    };
    pub(super) const SPEC_TPLIST: AllocSpec = AllocSpec {
        expr: c"((cm)->error)->setjmp",
        file: c"upstream/aom/av1/encoder/tokenize.h",
        line: 135,
        func: c"alloc_token_info",
        dbg: b"Failed to allocate token_info->tplist[0][0] at %s:%d\0",
        rel: b"Failed to allocate token_info->tplist[0][0]\0",
    };
    pub(super) const SPEC_TILE_DATA: AllocSpec = AllocSpec {
        expr: c"((cm)->error)->setjmp",
        file: c"upstream/aom/av1/encoder/encodeframe.c",
        line: 1388,
        func: c"av1_alloc_tile_data",
        dbg: b"Failed to allocate cpi->tile_data at %s:%d\0",
        rel: b"Failed to allocate cpi->tile_data\0",
    };
    pub(super) const SPEC_SB_CACHE: AllocSpec = AllocSpec {
        expr: c"(x->e_mbd.error_info)->setjmp",
        file: c"upstream/aom/av1/encoder/encodeframe.c",
        line: 948,
        func: c"encode_rd_sb",
        dbg: b"Failed to allocate td->mb.sb_stats_cache at %s:%d\0",
        rel: b"Failed to allocate td->mb.sb_stats_cache\0",
    };
    pub(super) const SPEC_SB_FP: AllocSpec = AllocSpec {
        expr: c"(x->e_mbd.error_info)->setjmp",
        file: c"upstream/aom/av1/encoder/encodeframe.c",
        line: 1004,
        func: c"encode_rd_sb",
        dbg: b"Failed to allocate td->mb.sb_fp_stats at %s:%d\0",
        rel: b"Failed to allocate td->mb.sb_fp_stats\0",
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
            compute_gradient_info_fallback_u8(
                |r, c| src[(r * st + c) as usize],
                sw,
                sh,
                |i, z, a, b| {
                    grad[i].write(PixelLevelGradientInfo {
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
            compute_gradient_info_fallback_u16(
                |r, c| src[(r * st + c) as usize],
                sw,
                sh,
                |i, z, a, b| {
                    grad[i].write(PixelLevelGradientInfo {
                        is_dx_zero: z,
                        abs_dx_abs_dy_sum: a,
                        hist_bin_idx: b,
                    });
                },
                |dx, dy| get_hist_bin_idx(dx, dy),
            );
        }
    }

    fn fill_sb_delta_lf(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32, dq: i32, dlf_res: i32) {
        let dlf = compute_sb_delta_lf(dq, dlf_res);
        let (rows, cols, np) = env.with_row(|_, r| {
            let m = r.sp.mib_size;
            (
                m.min(r.mp.mi_rows - mi_row),
                m.min(r.mp.mi_cols - mi_col),
                r.num_planes,
            )
        });
        let lfc = if np > 1 {
            FRAME_LF_COUNT as usize
        } else {
            (FRAME_LF_COUNT - 2) as usize
        };
        for j in 0..rows {
            for k in 0..cols {
                env.op(RowOp::SetCellDeltaLf(mi_row + j, mi_col + k, dlf, lfc));
            }
        }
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

    fn setup_delta_q(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32) {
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
        if en_dlf && dqp {
            fill_sb_delta_lf(env, mi_row, mi_col, dq, dlf_res);
        }
    }

    fn init_encode_rd_sb(
        env: &mut RowEnv<'_>,
        rd_cost: &mut RD_STATS,
        mi_row: i32,
        mi_col: i32,
        gather_tpl_data: bool,
    ) {
        let (sms_s, sms_p, sms_e, ml_e, is_rt_lag0, is_no_aq, intra, no_stats, cb_delta, is_ov) =
            env.with_row(|_, r| {
                (
                    r.sf.part_sf.simple_motion_search_split,
                    r.sf.part_sf.simple_motion_search_prune_rect,
                    r.sf.part_sf.simple_motion_search_early_term_none,
                    r.sf.part_sf.ml_early_term_after_part_split_level,
                    r.oxcf.mode as i32 == REALTIME as i32 && r.oxcf.gf_cfg.lag_in_frames == 0,
                    r.oxcf.q_cfg.aq_mode as i32 == NO_AQ as i32,
                    r.intra_only,
                    r.no_stats,
                    r.cb_delta_rdmult,
                    r.gf_update_type as i32 == OVERLAY_UPDATE as i32,
                )
            });
        if should_use_simple_motion_search(sms_s, sms_p, sms_e, ml_e, intra) {
            env.op(RowOp::InitSms(mi_row, mi_col));
        }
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
                setup_delta_q(env, mi_row, mi_col);
                env.op(RowOp::TplRdmultSetupSb(mi_row, mi_col));
            }
        }
        env.with_row(|td, _| {
            td.mb.reuse_inter_pred = false;
            td.mb.txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
            td.mb.picked_ref_frames_mask.fill(0);
        });
        env.op(RowOp::ResetRdRecAndStats(rd_cost));
    }

    fn sb_qp_sweep_init_quantizers(
        env: &mut RowEnv<'_>,
        rd_cost: &mut RD_STATS,
        mi_row: i32,
        mi_col: i32,
        delta_qp_ofs: i32,
    ) {
        let (dqp, dq_res, dlf_res, base_q, en_dlf, sms_s, sms_p, sms_e, ml_e, intra, cbq, rcq) =
            env.with_row(|td, r| {
                (
                    r.dq.delta_q_present_flag != 0,
                    r.dq.delta_q_res,
                    r.dq.delta_lf_res,
                    r.qp.base_qindex,
                    r.oxcf.tool_cfg.enable_deltalf_mode,
                    r.sf.part_sf.simple_motion_search_split,
                    r.sf.part_sf.simple_motion_search_prune_rect,
                    r.sf.part_sf.simple_motion_search_early_term_none,
                    r.sf.part_sf.ml_early_term_after_part_split_level,
                    r.intra_only,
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
        if should_use_simple_motion_search(sms_s, sms_p, sms_e, ml_e, intra) {
            env.op(RowOp::InitSms(mi_row, mi_col));
        }
        let RowOut::I32(cur_q) = env.op(RowOp::AdjustQ(dq_res, cbq, rcq + delta_qp_ofs)) else {
            unreachable!()
        };
        let dq = env.with_row(|td, _| {
            td.mb.delta_qindex = cur_q - base_q;
            td.deltaq_used |= i32::from(td.mb.delta_qindex != 0);
            td.mb.delta_qindex
        });
        env.op(RowOp::SetOffsetsAndQuant(mi_row, mi_col, cur_q));
        if en_dlf {
            fill_sb_delta_lf(env, mi_row, mi_col, dq, dlf_res);
        }
        env.with_row(|td, _| {
            td.mb.reuse_inter_pred = false;
            td.mb.txfm_search_params.mode_eval_type = DEFAULT_EVAL as i32;
            td.mb.picked_ref_frames_mask.fill(0);
        });
        env.op(RowOp::ResetRdRecAndStats(rd_cost));
    }

    fn sb_qp_sweep(
        env: &mut RowEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        frame_type: FRAME_TYPE,
        delta_q_res: i32,
        rdmult_delta_qindex: i32,
    ) -> i32 {
        let mut rdc_winner = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        let mut cur_rdc = rdc_winner;
        env.op(RowOp::InvalidRdStats(&mut rdc_winner));
        let mut best_qindex = rdmult_delta_qindex;
        let (start, end) = sb_qp_sweep_range(frame_type);
        let mut sweep_qp_delta = start;
        while sweep_qp_delta <= end {
            sb_qp_sweep_init_quantizers(env, &mut cur_rdc, mi_row, mi_col, sweep_qp_delta);
            env.op(RowOp::RestoreSbKeepQ(SbBufKind::Cache, mi_row, mi_col));
            env.op(RowOp::AllocPcRoot);
            env.op(RowOp::RdPickPart(
                mi_row,
                mi_col,
                &mut cur_rdc,
                SB_DRY_PASS as SB_MULTI_PASS_MODE,
            ));
            if should_update_qp_sweep_winner(
                rdc_winner.rdcost,
                cur_rdc.rdcost,
                sweep_qp_delta,
                best_qindex,
                rdmult_delta_qindex,
            ) {
                rdc_winner = cur_rdc;
                best_qindex = rdmult_delta_qindex + sweep_qp_delta;
            }
            sweep_qp_delta += delta_q_res;
        }
        best_qindex
    }

    fn encode_nonrd_sb(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32, seg_skip: i32) {
        let (
            dqp,
            pt,
            fixed_sz,
            sb_sz,
            fast_fp,
            force_fp,
            sad_nr,
            skip_slide,
            skip_cdef,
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
                r.sf.rt_sf.skip_cdef_sb != 0,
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
            env.op(RowOp::SetFixedPart(mi_row, mi_col, choice.bsize));
        } else if pt as i32 == VAR_BASED_PARTITION as i32 {
            env.op(RowOp::VarBasedPart(mi_row, mi_col));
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
        env.op(RowOp::NonRdUsePart(mi_row, mi_col));
    }

    fn alloc_backup_sb_checked(env: &mut RowEnv<'_>, k: SbBufKind, r: i32, c: i32) {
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
        env.op(RowOp::BackupSb(k, r, c));
    }

    fn encode_rd_sb(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32, seg_skip: i32) {
        let mut dummy_rdc = RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 0,
        };
        init_encode_rd_sb(env, &mut dummy_rdc, mi_row, mi_col, true);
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
            if pt == VAR_BASED_PARTITION as i32 {
                env.op(RowOp::VarBasedPart(mi_row, mi_col));
            } else {
                let bs = if seg_skip != 0 { sb_sz } else { fixed_sz };
                env.op(RowOp::SetFixedPart(mi_row, mi_col, bs));
            }
            env.op(RowOp::AllocPcRoot);
            env.op(RowOp::RdUsePart(mi_row, mi_col));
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
            env.op(RowOp::GetTplAndResetSms(mi_row, mi_col));
            if use_auto_max_partition(
                intra, sc, auto_max_m, sb_sz, mi_rows, mi_cols, mi_row, mi_col, ut,
            ) {
                let RowOut::BlockSize(pred) = env.op(RowOp::PredictMaxPart(mi_row, mi_col)) else {
                    unreachable!()
                };
                let clamped = clamp_predicted_max_partition(pred, max_p, min_p);
                env.with_row(|td, _| td.mb.sb_enc.max_partition_size = clamped);
            }
            if sb_qp_sw && !(no_stats && is_rt_lag0) && dqp {
                alloc_backup_sb_checked(env, SbBufKind::Cache, mi_row, mi_col);
                c_assert!(
                    rd_dq == dq,
                    c"x->rdmult_delta_qindex == x->delta_qindex",
                    c"upstream/aom/av1/encoder/encodeframe.c",
                    951,
                    c"encode_rd_sb"
                );
                let diff = sb_qp_sweep(env, mi_row, mi_col, ftype, dq_res, rd_dq) - rd_dq;
                sb_qp_sweep_init_quantizers(env, &mut dummy_rdc, mi_row, mi_col, diff);
                env.op(RowOp::RestoreSbKeepQ(SbBufKind::Cache, mi_row, mi_col));
                env.op(RowOp::FreeSbBuf(SbBufKind::Cache));
            }
            if !mp_ut {
                env.op(RowOp::AllocPcRoot);
                env.op(RowOp::RdPickPart(
                    mi_row,
                    mi_col,
                    &mut dummy_rdc,
                    SB_SINGLE_PASS as SB_MULTI_PASS_MODE,
                ));
            } else {
                alloc_backup_sb_checked(env, SbBufKind::FpStats, mi_row, mi_col);
                env.op(RowOp::AllocPcRoot);
                env.op(RowOp::RdPickPart(
                    mi_row,
                    mi_col,
                    &mut dummy_rdc,
                    SB_DRY_PASS as SB_MULTI_PASS_MODE,
                ));
                init_encode_rd_sb(env, &mut dummy_rdc, mi_row, mi_col, false);
                env.op(RowOp::RestoreSbMultipass(mi_row, mi_col));
                env.op(RowOp::AllocPcRoot);
                env.op(RowOp::RdPickPart(
                    mi_row,
                    mi_col,
                    &mut dummy_rdc,
                    SB_WET_PASS as SB_MULTI_PASS_MODE,
                ));
                env.op(RowOp::FreeSbBuf(SbBufKind::FpStats));
            }
            env.with_row(|td, _| td.mb.sb_enc.tpl_data_count = 0);
        }
        if fit_en && one_tile {
            env.op(RowOp::InterModeDataFit);
        }
    }

    fn grade_source_content_sb(env: &mut RowEnv<'_>, mi_row: i32, mi_col: i32) {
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
            return;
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
        if calc {
            env.op(RowOp::SourceContentSb(mi_row, mi_col));
        }
    }

    pub(super) fn encode_sb_row_entry(env: &mut RowEnv<'_>, mi_row: i32) {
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
        let mut mi_col = mi_col_start;
        let mut sb_col = 0_i32;
        while mi_col < mi_col_end {
            let RowOut::Bool(exit) = env.op(RowOp::SyncRead(sb_row, sb_col - delay_wait)) else {
                unreachable!()
            };
            if exit {
                break;
            }
            if update_cdf && mi_row_start != mi_row {
                if mi_col_start == mi_col {
                    env.op(RowOp::CopyRowCtx0);
                } else {
                    let tr = if mi_col_end > mi_col + mib_size {
                        sb_col
                    } else {
                        sb_col - 1
                    };
                    env.op(RowOp::AvgRowCtx(tr));
                }
            }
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
            let RowOut::SbPrepOut(seg_skip, hog_en, var4_en) =
                env.op(RowOp::SbPrep(mi_row, mi_col))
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
            if seg_skip == 0 {
                grade_source_content_sb(env, mi_row, mi_col);
            }
            if use_nonrd {
                encode_nonrd_sb(env, mi_row, mi_col, seg_skip);
            } else {
                encode_rd_sb(env, mi_row, mi_col, seg_skip);
            }
            if update_cdf && mi_row_end > mi_row + mib_size {
                if sb_cols == 1 {
                    env.op(RowOp::SaveRowCtx(0));
                } else if sb_col >= 1 {
                    env.op(RowOp::SaveRowCtx(sb_col - 1));
                }
            }
            env.op(RowOp::SyncWrite(sb_row, sb_col, sb_cols));
            mi_col += mib_size;
            sb_col += 1;
        }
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

    pub(super) fn encode_tile(env: &mut RowEnv<'_>) {
        let (use_nonrd, en_cfl, has_rd_rec, start, end, mib_size, col_s, col_e) =
            env.with_row(|td, r| {
                (
                    r.sf.rt_sf.use_nonrd_pick_mode != 0,
                    r.oxcf.intra_mode_cfg.enable_cfl_intra,
                    !td.mb.txfm_search_info.mb_rd_record.is_null(),
                    r.ti.mi_row_start,
                    r.ti.mi_row_end,
                    r.sp.mib_size,
                    r.ti.mi_col_start,
                    r.ti.mi_col_end,
                )
            });
        env.op(RowOp::TileInit(
            !use_nonrd, en_cfl, has_rd_rec, col_s, col_e,
        ));
        let mut mi_row = start;
        while mi_row < end {
            encode_sb_row_entry(env, mi_row);
            mi_row += mib_size;
        }
        env.op(RowOp::TileFinish);
    }

    fn frame_checked_alloc(
        env: &mut FrameEnv<'_>,
        p: *mut ::core::ffi::c_void,
        sp: &'static AllocSpec,
    ) -> *mut ::core::ffi::c_void {
        if p.is_null() {
            env.op(FrameOp::CmMemError(sp));
        }
        p
    }

    fn assert_cm_setjmp(env: &mut FrameEnv<'_>, sp: &'static AllocSpec) {
        let FrameOut::Bool(sj) = env.op(FrameOp::CmErrorSetjmp) else {
            unreachable!()
        };
        c_assert!(sj, sp.expr, sp.file, sp.line, sp.func);
    }

    pub(super) fn alloc_tile_data(env: &mut FrameEnv<'_>) {
        let total = env.with_cpi(|cpi| cpi.common.tiles.cols * cpi.common.tiles.rows);
        env.op(FrameOp::FreeTileData);
        assert_cm_setjmp(env, &SPEC_TILE_DATA);
        let p = super::aom_memalign(
            32,
            (total as usize).wrapping_mul(::core::mem::size_of::<TileDataEnc>()),
        );
        let p = frame_checked_alloc(env, p, &SPEC_TILE_DATA);
        env.with_cpi(|cpi| {
            cpi.tile_data = p.cast();
            cpi.allocated_tiles = total;
        });
        for i in 0..total as isize {
            env.op(FrameOp::ZeroTileEntry(i));
        }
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
                let sb_rows = (mi_rows + (1 << mib_l2) - 1) >> mib_l2;
                env.op(FrameOp::FreeTokenInfo);
                env.with_cpi(|cpi| cpi.token_info.tokens_allocated = req);
                assert_cm_setjmp(env, &SPEC_TILE_TOK);
                let pt = super::aom_calloc(req as usize, ::core::mem::size_of::<TokenExtra>());
                env.with_cpi(|cpi| cpi.token_info.tile_tok[0][0] = pt.cast());
                frame_checked_alloc(env, pt, &SPEC_TILE_TOK);
                assert_cm_setjmp(env, &SPEC_TPLIST);
                let pl = super::aom_calloc(
                    (sb_rows * 64 * 64) as usize,
                    ::core::mem::size_of::<TokenList>(),
                );
                env.with_cpi(|cpi| cpi.token_info.tplist[0][0] = pl.cast());
                frame_checked_alloc(env, pl, &SPEC_TPLIST);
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

    fn encode_tiles(env: &mut FrameEnv<'_>) {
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
        env.op(FrameOp::AllocMbData);
        for tile_row in 0..tr {
            for tile_col in 0..tc {
                env.with_cpi(|cpi| {
                    cpi.td.intrabc_used = 0;
                    cpi.td.deltaq_used = 0;
                    cpi.td.abs_sum_level = 0;
                    cpi.td.rd_counts.seg_tmp_pred_cost = [0; 2];
                    cpi.td.mb.palette_pixels = 0;
                });
                env.op(FrameOp::EncodeSingleTile(tile_row, tile_col));
                env.with_cpi(|cpi| {
                    cpi.palette_pixel_num += cpi.td.mb.palette_pixels;
                    cpi.intrabc_used |= cpi.td.intrabc_used;
                    cpi.deltaq_used |= cpi.td.deltaq_used;
                });
            }
        }
        env.op(FrameOp::DeallocMbData);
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
        let FrameOut::I32Pair(pw, ph) = env.op(FrameOp::HashAllocAndInit) else {
            unreachable!()
        };
        let mut si = 0_usize;
        let mut blk = 4_i32;
        let mut err = false;
        while blk <= max_sb_size {
            let FrameOut::Bool(ok) =
                env.op(FrameOp::HashStep(blk, blk >= min_alloc_size, si, pw, ph))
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

    fn encode_frame_internal(env: &mut FrameEnv<'_>) {
        env.op(FrameOp::FrameInternalSetup);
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
        env.op(FrameOp::InitQuantPlanesAndLf(default_lf));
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
        env.op(FrameOp::SetupPruneGmAndMfmv);
        check_to_disable_ref_frame_mvs(env);
        let skip_flag = check_skip_mode_enabled(env);
        let (mt_mode, use_nonrd) = env.with_cpi(|cpi| {
            cpi.common.current_frame.skip_mode_info.skip_mode_flag = skip_flag;
            if cpi.sf.rt_sf.part_early_exit_zeromv != 0 {
                populate_thresh_to_force_zeromv_skip(&mut cpi.zeromv_skip_thresh_exit_part);
            }
            let tot = cpi.common.tiles.cols * cpi.common.tiles.rows;
            cpi.mt_info.row_mt_enabled = false;
            cpi.mt_info.pack_bs_mt_enabled =
                cpi.mt_info.num_mod_workers[MOD_PACK_BS as usize].min(tot) > 1;
            let mode = if cpi.oxcf.row_mt && cpi.mt_info.num_workers > 1 {
                cpi.mt_info.row_mt_enabled = true;
                1
            } else if cpi.mt_info.num_workers.min(tot) > 1 {
                2
            } else {
                0
            };
            (mode, cpi.sf.rt_sf.use_nonrd_pick_mode != 0)
        });
        env.op(FrameOp::PrepRdConstsAndRunTiles(mt_mode, use_nonrd));
        if mt_mode == 0 {
            encode_tiles(env);
            env.op(FrameOp::FreeFramePcRoot);
        }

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

    pub(super) fn encode_frame(env: &mut FrameEnv<'_>) {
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
        encode_frame_internal(env);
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
        pub rel: &'static [u8],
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
        TileInit(bool, bool, bool, i32, i32),
        TileFinish,
        SetTokStart(i32, isize),
        SetTokEnd(i32),
        ZeroLeftCtx,
        ResetLfDelta,
        SyncRead(i32, i32),
        CopyRowCtx0,
        AvgRowCtx(i32),
        SaveRowCtx(i32),
        SyncWrite(i32, i32, i32),
        SbPrep(i32, i32),
        ComputeGrad(PLANE_TYPE),
        InitSrcVar4x4,
        SetCellDeltaLf(i32, i32, i8, usize),
        SetupSrcPlanes(BLOCK_SIZE, i32, i32),
        QueryDeltaQ(DeltaQKind, i32, i32),
        AdjustQ(i32, i32, i32),
        SetOffsetsAndQuant(i32, i32, i32),
        InitSms(i32, i32),
        InitRefFrameSpace(i32, i32, bool),
        TplRdmultSetupSb(i32, i32),
        ResetRdRecAndStats(&'b mut RD_STATS),
        InvalidRdStats(&'b mut RD_STATS),
        SetFixedPart(i32, i32, BLOCK_SIZE),
        VarBasedPart(i32, i32),
        SetCdefStrength(i32, i32, i32, i32),
        NonRdUsePart(i32, i32),
        AllocPcRoot,
        RdUsePart(i32, i32),
        GetTplAndResetSms(i32, i32),
        PredictMaxPart(i32, i32),
        XdErrorSetjmp,
        XdMemError(&'static AllocSpec),
        BackupSb(SbBufKind, i32, i32),
        RestoreSbKeepQ(SbBufKind, i32, i32),
        RestoreSbMultipass(i32, i32),
        FreeSbBuf(SbBufKind),
        RdPickPart(i32, i32, &'b mut RD_STATS, SB_MULTI_PASS_MODE),
        InterModeDataFit,
        ReadSad64(isize, isize, bool),
        SourceContentSb(i32, i32),
    }

    pub(super) enum RowOut {
        Unit,
        Bool(bool),
        I32(i32),
        U32(u32),
        U64(u64),
        BlockSize(BLOCK_SIZE),
        SbPrepOut(i32, bool, bool),
    }

    pub(super) enum FrameOp {
        CmErrorSetjmp,
        CmMemError(&'static AllocSpec),
        FreeTileData,
        ZeroTileEntry(isize),
        FreeTokenInfo,
        ResetTileTokCursors,
        InitOneTile(i32, i32, u32, i32, bool),
        AllocMbData,
        EncodeSingleTile(i32, i32),
        DeallocMbData,
        SetupSkipModeAllowed,
        ReadSkipDists(i32, i32),
        ReadTplMeta,
        ReadTplCur(i32, i32, i32),
        ReadTplNbMv(i32, i32, i32, i32),
        ReadGmMv(usize, i32, BLOCK_SIZE, i32, i32, i32),
        ReadRefDist(usize),
        ReadTemporalMv(i32, i32, i32, i32, i32),
        FrameInternalSetup,
        HashAllocAndInit,
        HashStep(i32, bool, usize, i32, i32),
        HashFree(bool),
        DestroyHashTable,
        CheckCodedLossless,
        DeltaQObjSb(i32, i32),
        ZeroCyclicRefresh,
        InitQuantPlanesAndLf(bool),
        ReadRefBufInfo(usize, bool),
        SetupPruneGmAndMfmv,
        PrepRdConstsAndRunTiles(u8, bool),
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
        I32Pair(i32, i32),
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

    // SAFETY: `err` must point to a valid `aom_internal_error_info` with active setjmp.
    #[inline]
    unsafe fn report_mem_err(err: *mut aom_internal_error_info, sp: &AllocSpec) {
        if cfg!(debug_assertions) {
            aom_internal_error(
                err,
                AOM_CODEC_MEM_ERROR,
                sp.dbg.as_ptr().cast(),
                sp.file.as_ptr(),
                sp.line as i32,
            );
        } else {
            aom_internal_error(err, AOM_CODEC_MEM_ERROR, sp.rel.as_ptr().cast());
        }
    }

    // SAFETY: Caller holds a valid `RowEnv` constructed by `RowEnv::new`.
    #[inline]
    unsafe fn dispatch_row(e: &mut RowEnv<'_>, op: RowOp<'_>) -> RowOut {
        let (cpi, td, tile) = (e.cpi, e.td, e.tile);
        let (cm, x, ti) = (
            &raw mut (*cpi).common,
            &raw mut (*td).mb,
            &raw const (*tile).tile_info,
        );
        let (xd, sb) = (&raw mut (*x).e_mbd, (*(*cm).seq_params).sb_size);
        let mi_at = |r, c| {
            (*cm)
                .mi_params
                .mi_grid_base
                .offset(get_mi_grid_idx(&raw const (*cm).mi_params, r, c) as isize)
        };
        let mut out = RowOut::Unit;
        match op {
            RowOp::TileInit(rd, cfl, rec, cs, ce) => {
                if rd {
                    av1_inter_mode_data_init(tile);
                }
                av1_zero_above_context(cm, xd, cs, ce, e.tile_row);
                av1_init_above_context(
                    &raw mut (*cm).above_contexts,
                    av1_num_planes(cm),
                    e.tile_row,
                    xd,
                );
                if cfl {
                    cfl_init(&raw mut (*xd).cfl, (*cm).seq_params);
                }
                if rec {
                    av1_crc32c_calculator_init(
                        &raw mut (*(*x).txfm_search_info.mb_rd_record).crc_calculator,
                    );
                }
            }
            RowOp::TileFinish => (*tile).abs_sum_level = (*td).abs_sum_level,
            RowOp::SetTokStart(sbr, off) => {
                assert!(
                    (0..MAX_TILE_ROWS as i32).contains(&e.tile_row)
                        && (0..MAX_TILE_COLS as i32).contains(&e.tile_col)
                );
                let tk = &raw const (*cpi).token_info;
                let root = (*tk).tile_tok[0][0];
                let base = (*tk).tile_tok[e.tile_row as usize][e.tile_col as usize];
                assert!(!root.is_null() && !base.is_null() && off >= 0);
                if (*cm).features.allow_screen_content_tools {
                    let base_off = base.offset_from(root);
                    assert!(
                        base_off >= 0
                            && base_off
                                .checked_add(off)
                                .is_some_and(|n| n <= (*tk).tokens_allocated as isize)
                    );
                    e.tok = base.offset(off);
                } else {
                    // Palette tokens are unused when screen-content tools are off; keep `e.tok`
                    // anchored at the live allocation base so `SetTokEnd` and bitstream setup
                    // never form or offset an out-of-bounds pointer even if `token_info` was
                    // sized for a smaller earlier screen-content frame.
                    e.tok = root;
                }
                let tp = (*tk).tplist[e.tile_row as usize][e.tile_col as usize];
                if !tp.is_null() {
                    let sb_rows = av1_get_sb_rows_in_tile(cm, ti);
                    assert!(sbr >= 0 && sbr < sb_rows);
                    (*tp.offset(sbr as isize)).start = e.tok;
                }
                out = RowOut::Bool(!tp.is_null());
            }
            RowOp::SetTokEnd(sbr) => {
                assert!(
                    (0..MAX_TILE_ROWS as i32).contains(&e.tile_row)
                        && (0..MAX_TILE_COLS as i32).contains(&e.tile_col)
                );
                let tp = (*cpi).token_info.tplist[e.tile_row as usize][e.tile_col as usize];
                let sb_rows = av1_get_sb_rows_in_tile(cm, ti);
                assert!(!tp.is_null() && sbr >= 0 && sbr < sb_rows);
                let ent = tp.offset(sbr as isize);
                assert!(!e.tok.is_null() && !(*ent).start.is_null());
                let diff = if (*cm).features.allow_screen_content_tools {
                    let d = e.tok.offset_from((*ent).start);
                    assert!(d >= 0 && d <= (*cpi).token_info.tokens_allocated as isize);
                    d
                } else if e.tok == (*ent).start {
                    0
                } else {
                    let d = e.tok.offset_from((*ent).start);
                    assert!(d >= 0);
                    d
                };
                (*ent).count = diff as u32;
                out = RowOut::U32((*ent).count);
            }
            RowOp::ZeroLeftCtx => {
                if !is_token_info_allocated(&raw const (*cpi).token_info) {
                    e.tok = ptr::null_mut();
                }
                av1_zero_left_context(xd);
            }
            RowOp::ResetLfDelta => av1_reset_loop_filter_delta(xd, av1_num_planes(cm)),
            RowOp::SyncRead(r, cw) => {
                let emt = &raw mut (*cpi).mt_info.enc_row_mt;
                (*emt).sync_read_ptr.expect("non-null")(&raw mut (*tile).row_mt_sync, r, cw);
                let mut ex = false;
                if (*cpi).mt_info.row_mt_enabled {
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*emt).mutex_));
                    ex = (*emt).row_mt_exit;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*emt).mutex_));
                }
                out = RowOut::Bool(ex);
            }
            RowOp::CopyRowCtx0 => {
                let sb_cols = av1_get_sb_cols_in_tile(cm, ti);
                assert!(!(*xd).tile_ctx.is_null() && !(*x).row_ctx.is_null() && sb_cols > 0);
                *(*xd).tile_ctx = *(*x).row_ctx;
            }
            RowOp::AvgRowCtx(tr) => {
                let sb_cols = av1_get_sb_cols_in_tile(cm, ti);
                assert!(
                    !(*xd).tile_ctx.is_null() && !(*x).row_ctx.is_null() && tr >= 0 && tr < sb_cols
                );
                av1_avg_cdf_symbols(
                    (*xd).tile_ctx,
                    (*x).row_ctx.offset(tr as isize),
                    AVG_CDF_WEIGHT_LEFT,
                    AVG_CDF_WEIGHT_TOP_RIGHT,
                );
            }
            RowOp::SaveRowCtx(c) => {
                let sb_cols = av1_get_sb_cols_in_tile(cm, ti);
                assert!(
                    !(*xd).tile_ctx.is_null() && !(*x).row_ctx.is_null() && c >= 0 && c < sb_cols
                );
                *(*x).row_ctx.offset(c as isize) = *(*xd).tile_ctx;
            }
            RowOp::SyncWrite(r, c, cols) => (*cpi)
                .mt_info
                .enc_row_mt
                .sync_write_ptr
                .expect("non-null")(
                &raw mut (*tile).row_mt_sync, r, c, cols
            ),
            RowOp::SbPrep(r, c) => {
                let mp = &raw const (*cm).mi_params;
                assert!(r >= 0 && c >= 0 && r < (*mp).mi_rows && c < (*mp).mi_cols);
                av1_set_cost_upd_freq(cpi, td, ti, r, c);
                (*x).cb_coef_buff = av1_get_cb_coeff_buffer(cpi, r, c);
                let seg = &raw const (*cm).seg;
                let sk = if (*seg).enabled != 0 {
                    let m = if (*seg).update_map != 0 {
                        (*cpi).enc_seg.map
                    } else {
                        (*cm).last_frame_seg_map
                    };
                    segfeature_active(
                        seg,
                        if !m.is_null() {
                            get_segment_id(mp, m, sb, r, c)
                        } else {
                            0
                        },
                        SEG_LVL_SKIP as SEG_LVL_FEATURES,
                    )
                } else {
                    0
                };
                let hog = is_gradient_caching_for_hog_enabled(cpi);
                out =
                    RowOut::SbPrepOut(sk, hog, is_src_var_for_4x4_sub_blocks_caching_enabled(cpi));
            }
            RowOp::ComputeGrad(pl) => {
                let pi = pl as usize;
                assert!(pi < 2 && !(*x).pixel_gradient_info.is_null());
                let (g, st, hbd) = (
                    (*x).pixel_gradient_info
                        .offset((pl as i32 * MAX_SB_SQUARE) as isize),
                    (*x).plane[pi].src.stride,
                    is_cur_buf_hbd(xd) != 0,
                );
                let (sw, sh) = (
                    i32::from(block_size_wide[sb as usize]) >> (*xd).plane[pi].subsampling_x,
                    i32::from(block_size_high[sb as usize]) >> (*xd).plane[pi].subsampling_y,
                );
                assert!(sw >= 0 && sh >= 0 && (sw * sh) <= MAX_SB_SQUARE);
                if sw >= 3 && sh >= 3 && st >= sw {
                    let sl = (sh - 1) as usize * st as usize + sw as usize;
                    let gd = ::core::slice::from_raw_parts_mut(g.cast(), (sh * sw) as usize);
                    if hbd {
                        let s = ::core::slice::from_raw_parts(
                            CONVERT_TO_SHORTPTR((*x).plane[pi].src.buf),
                            sl,
                        );
                        #[cfg(target_arch = "x86_64")]
                        if crate::fast_paths::avx2_enabled() {
                            crate::fast_paths::compute_gradient_info_sb_u16_avx2(
                                s,
                                st as usize,
                                sw as usize,
                                sh as usize,
                                gd,
                            );
                            return RowOut::Unit;
                        }
                        core::run_grad_u16(s, st, sw, sh, gd);
                    } else {
                        let s = ::core::slice::from_raw_parts((*x).plane[pi].src.buf, sl);
                        #[cfg(target_arch = "x86_64")]
                        if crate::fast_paths::avx2_enabled() {
                            crate::fast_paths::compute_gradient_info_sb_u8_avx2(
                                s,
                                st as usize,
                                sw as usize,
                                sh as usize,
                                gd,
                            );
                            return RowOut::Unit;
                        }
                        core::run_grad_u8(s, st, sw, sh, gd);
                    }
                } else if hbd {
                    let s = CONVERT_TO_SHORTPTR((*x).plane[pi].src.buf);
                    core::compute_gradient_info_fallback_u16(
                        |r, c| *s.offset((r * st + c) as isize),
                        sw,
                        sh,
                        |idx, z, a, b| {
                            let slot = g.add(idx);
                            (
                                (*slot).is_dx_zero,
                                (*slot).abs_dx_abs_dy_sum,
                                (*slot).hist_bin_idx,
                            ) = (z, a, b);
                        },
                        |dx, dy| get_hist_bin_idx(dx, dy),
                    );
                } else {
                    let s = (*x).plane[pi].src.buf;
                    core::compute_gradient_info_fallback_u8(
                        |r, c| *s.offset((r * st + c) as isize),
                        sw,
                        sh,
                        |idx, z, a, b| {
                            let slot = g.add(idx);
                            (
                                (*slot).is_dx_zero,
                                (*slot).abs_dx_abs_dy_sum,
                                (*slot).hist_bin_idx,
                            ) = (z, a, b);
                        },
                        |dx, dy| get_hist_bin_idx(dx, dy),
                    );
                }
            }
            RowOp::InitSrcVar4x4 => {
                let n =
                    usize::from(mi_size_wide[sb as usize]) * usize::from(mi_size_high[sb as usize]);
                assert!(!(*x).src_var_info_of_4x4_sub_blocks.is_null() && n <= 1024);
                core::init_src_var_info_4x4(
                    ::core::slice::from_raw_parts_mut(
                        (*x).src_var_info_of_4x4_sub_blocks.cast(),
                        n,
                    ),
                    sb,
                );
            }
            RowOp::SetCellDeltaLf(r, c, dlf, lfc) => {
                let mp = &raw const (*cm).mi_params;
                assert!(
                    !(*mp).mi_alloc.is_null()
                        && r >= 0
                        && c >= 0
                        && r < (*mp).mi_rows
                        && c < (*mp).mi_cols
                        && lfc <= FRAME_LF_COUNT as usize
                );
                let idx = get_mi_grid_idx(mp, r, c);
                assert!(idx >= 0 && idx < (*mp).mi_alloc_size);
                let cell = (*mp).mi_alloc.offset(idx as isize);
                (*cell).delta_lf_from_base = dlf;
                (&mut (*cell).delta_lf)[..lfc].fill(dlf);
            }
            RowOp::SetupSrcPlanes(bs, r, c) => {
                av1_setup_src_planes(x, (*cpi).source, r, c, av1_num_planes(cm), bs)
            }
            RowOp::QueryDeltaQ(k, r, c) => {
                out = RowOut::I32(match k {
                    DeltaQKind::Ducky(i) => {
                        let q_ptr = (*cpi).ducky_encode_info.frame_info.superblock_encode_qindex;
                        let sp = (*cm).seq_params;
                        let sb_rows =
                            ((*cm).mi_params.mi_rows + (*sp).mib_size - 1) >> (*sp).mib_size_log2;
                        let sb_cols =
                            ((*cm).mi_params.mi_cols + (*sp).mib_size - 1) >> (*sp).mib_size_log2;
                        assert!(!q_ptr.is_null() && i >= 0 && i < (sb_rows * sb_cols) as isize);
                        *q_ptr.offset(i)
                    }
                    DeltaQKind::Perceptual => {
                        let en = if DELTA_Q_PERCEPTUAL_MODULATION == 1 {
                            av1_block_wavelet_energy_level(cpi, x, sb)
                        } else {
                            av1_log_block_var(cpi, x, sb)
                        };
                        (*x).sb_energy_level = en;
                        av1_compute_q_from_energy_level_deltaq_mode(cpi, en)
                    }
                    DeltaQKind::Objective => {
                        av1_get_q_for_deltaq_objective(cpi, td, ptr::null_mut(), sb, r, c)
                    }
                    DeltaQKind::PerceptualAi => av1_get_sbq_perceptual_ai(cpi, sb, r, c),
                    DeltaQKind::UserRating => av1_get_sbq_user_rating_based(cpi, r, c),
                    DeltaQKind::Hdr => av1_get_q_for_hdr(cpi, x, sb, r, c),
                    DeltaQKind::VarBoost => av1_get_sbq_variance_boost(cpi, x),
                });
            }
            RowOp::AdjustQ(res, cbq, q) => {
                out = RowOut::I32(av1_adjust_q_from_delta_q_res(res, cbq, q))
            }
            RowOp::SetOffsetsAndQuant(r, c, q) => {
                av1_set_offsets(cpi, ti, x, r, c, sb);
                (**(*xd).mi).current_qindex = q;
                av1_init_plane_quantizers(cpi, x, i32::from((**(*xd).mi).segment_id()), 0);
            }
            RowOp::InitSms(r, c) => {
                av1_init_simple_motion_search_mvs_for_sb(cpi, ti, x, (*td).sms_root, r, c)
            }
            RowOp::InitRefFrameSpace(r, c, ov) => {
                let ppi = (*cpi).ppi;
                assert!(!ppi.is_null());
                let (tpl, fi) = (&raw mut (*ppi).tpl_data, (*cpi).gf_frame_index as i32);
                let ready = if (*tpl).ready != 0 && (0..MAX_TPL_FRAME_IDX).contains(&fi) {
                    assert!(!(*tpl).tpl_frame.is_null());
                    av1_tpl_stats_ready(tpl, fi) != 0
                } else {
                    false
                };
                if ready && is_frame_tpl_eligible(&raw const (*ppi).gf_group, fi as u8) != 0 {
                    (*x).tpl_keep_ref_frame = if ov {
                        [1; 8]
                    } else {
                        let tf = (*tpl).tpl_frame.offset(fi as isize);
                        let ts = (*tf).tpl_stats_ptr;
                        core::compute_tpl_keep_ref_frame(
                            sb,
                            r,
                            c,
                            (*cm).mi_params.mi_rows,
                            (*cm).superres_upscaled_width,
                            (*cm).superres_scale_denominator,
                            (*tf).stride,
                            (*tpl).tpl_stats_block_mis_log2,
                            |p| (*ts.offset(p as isize)).pred_error,
                        )
                    };
                }
            }
            RowOp::TplRdmultSetupSb(r, c) => av1_tpl_rdmult_setup_sb(cpi, x, sb, r, c),
            RowOp::ResetRdRecAndStats(rc) => {
                reset_mb_rd_record((*x).txfm_search_info.mb_rd_record);
                av1_invalid_rd_stats(rc);
            }
            RowOp::InvalidRdStats(rc) => av1_invalid_rd_stats(rc),
            RowOp::SetFixedPart(r, c, bs) => {
                av1_set_offsets(cpi, ti, x, r, c, sb);
                av1_set_fixed_partitioning(cpi, ti, mi_at(r, c), r, c, bs);
            }
            RowOp::VarBasedPart(r, c) => {
                av1_set_offsets(cpi, ti, x, r, c, sb);
                av1_choose_var_based_partitioning(cpi, ti, td, x, r, c);
            }
            RowOp::SetCdefStrength(mr, mc, r, c) => {
                let mp = &raw const (*cm).mi_params;
                assert!(!(*mp).mi_grid_base.is_null() && mr >= 0 && mc >= 0 && r >= 0 && c >= 0);
                let gidx = get_mi_grid_idx(mp, mr, mc)
                    + r * MI_SIZE_64X64 * (*mp).mi_stride
                    + c * MI_SIZE_64X64;
                assert!(gidx >= 0 && gidx < (*mp).mi_grid_size);
                let cell = *(*mp).mi_grid_base.offset(gidx as isize);
                if !cell.is_null() {
                    (*cell).set_cdef_strength(1);
                }
            }
            RowOp::NonRdUsePart(r, c) => {
                set_cb_offsets((&raw mut (*x).cb_offset).cast(), 0, 0);
                av1_nonrd_use_partition(
                    cpi,
                    td,
                    tile,
                    mi_at(r, c),
                    &raw mut e.tok,
                    r,
                    c,
                    sb,
                    (*td).pc_root,
                );
            }
            RowOp::AllocPcRoot => {
                (*td).pc_root = av1_alloc_pc_tree_node(sb);
                if (*td).pc_root.is_null() {
                    aom_internal_error(
                        (*xd).error_info as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PC_TREE\0".as_ptr().cast(),
                    );
                }
            }
            RowOp::RdUsePart(r, c) => {
                let (mut dr, mut dd) = (0, 0_i64);
                av1_rd_use_partition(
                    cpi,
                    td,
                    tile,
                    mi_at(r, c),
                    &raw mut e.tok,
                    r,
                    c,
                    sb,
                    &raw mut dr,
                    &raw mut dd,
                    1,
                    (*td).pc_root,
                );
                av1_free_pc_tree_recursive(
                    (*td).pc_root,
                    av1_num_planes(cm),
                    0,
                    0,
                    (*cpi).sf.part_sf.partition_search_type,
                );
                (*td).pc_root = ptr::null_mut();
            }
            RowOp::GetTplAndResetSms(r, c) => {
                av1_get_tpl_stats_sb(cpi, sb, r, c, &raw mut (*x).sb_enc);
                av1_reset_simple_motion_tree_partition((*td).sms_root, sb);
            }
            RowOp::PredictMaxPart(r, c) => {
                let mut f = [0.0_f32; 13];
                av1_get_max_min_partition_features(cpi, x, r, c, f.as_mut_ptr());
                out = RowOut::BlockSize(av1_predict_max_partition(cpi, x, f.as_ptr()));
            }
            RowOp::XdErrorSetjmp => {
                out =
                    RowOut::Bool((*((*xd).error_info as *mut aom_internal_error_info)).setjmp != 0)
            }
            RowOp::XdMemError(sp) => {
                report_mem_err((*xd).error_info as *mut aom_internal_error_info, sp)
            }
            RowOp::BackupSb(k, r, c) => av1_backup_sb_state(
                match k {
                    SbBufKind::Cache => (*x).sb_stats_cache,
                    SbBufKind::FpStats => (*x).sb_fp_stats,
                },
                cpi,
                td,
                tile,
                r,
                c,
            ),
            RowOp::RestoreSbKeepQ(k, r, c) => {
                let (p, idx) = (
                    match k {
                        SbBufKind::Cache => (*x).sb_stats_cache,
                        SbBufKind::FpStats => (*x).sb_fp_stats,
                    },
                    get_alloc_mi_idx(&raw const (*cm).mi_params, r, c) as isize,
                );
                let bq = (*(*cm).mi_params.mi_alloc.offset(idx)).current_qindex;
                av1_reset_mbmi(&raw mut (*cm).mi_params, sb, r, c);
                av1_restore_sb_state(p, cpi, td, tile, r, c);
                (*(*cm).mi_params.mi_alloc.offset(idx)).current_qindex = bq;
            }
            RowOp::RestoreSbMultipass(r, c) => {
                av1_reset_mbmi(&raw mut (*cm).mi_params, sb, r, c);
                av1_reset_simple_motion_tree_partition((*td).sms_root, sb);
                av1_restore_sb_state((*x).sb_fp_stats, cpi, td, tile, r, c);
            }
            RowOp::FreeSbBuf(k) => {
                let d = match k {
                    SbBufKind::Cache => &raw mut (*x).sb_stats_cache,
                    SbBufKind::FpStats => &raw mut (*x).sb_fp_stats,
                };
                aom_free((*d).cast());
                *d = ptr::null_mut();
            }
            RowOp::RdPickPart(r, c, rdc, m) => {
                let v = *rdc;
                av1_rd_pick_partition(
                    cpi,
                    td,
                    tile,
                    &raw mut e.tok,
                    r,
                    c,
                    sb,
                    rdc,
                    v,
                    (*td).pc_root,
                    (*td).sms_root,
                    ptr::null_mut(),
                    m,
                    ptr::null_mut(),
                );
            }
            RowOp::InterModeDataFit => av1_inter_mode_data_fit(tile, (*x).rdmult),
            RowOp::ReadSad64(idx, nc, is_128) => {
                let len = (*cpi).src_sad_blk_alloc_size as isize;
                assert!(!(*cpi).src_sad_blk_64x64.is_null() && idx >= 0 && nc >= 0);
                if is_128 {
                    assert!(idx
                        .checked_add(nc)
                        .and_then(|v| v.checked_add(1))
                        .is_some_and(|m| m < len));
                } else {
                    assert!(idx < len);
                }
                let d = (*cpi).src_sad_blk_64x64.offset(idx);
                out = RowOut::U64(if is_128 {
                    (*d).wrapping_add(*d.offset(1))
                        .wrapping_add(*d.offset(nc))
                        .wrapping_add(*d.offset(nc + 1))
                } else {
                    *d
                });
            }
            RowOp::SourceContentSb(r, c) => av1_source_content_sb(cpi, x, tile, r, c),
        }
        out
    }

    // SAFETY: Caller holds a valid `FrameEnv` constructed by `FrameEnv::new`.
    #[inline]
    unsafe fn dispatch_frame(e: &mut FrameEnv<'_>, op: FrameOp) -> FrameOut {
        let cpi = e.cpi;
        let (cm, ppi, td) = (&raw mut (*cpi).common, (*cpi).ppi, &raw mut (*cpi).td);
        let (x, xd) = (&raw mut (*td).mb, &raw mut (*td).mb.e_mbd);
        let mut out = FrameOut::Unit;
        match op {
            FrameOp::CmErrorSetjmp => out = FrameOut::Bool((*(*cm).error).setjmp != 0),
            FrameOp::CmMemError(sp) => report_mem_err((*cm).error, sp),
            FrameOp::FreeTileData => {
                av1_row_mt_mem_dealloc(cpi);
                aom_free((*cpi).tile_data.cast());
                (*cpi).tile_data = ptr::null_mut();
                (*cpi).allocated_tiles = 0;
            }
            FrameOp::ZeroTileEntry(i) => {
                assert!(
                    i >= 0 && (i as i32) < (*cpi).allocated_tiles && !(*cpi).tile_data.is_null()
                );
                let t = (*cpi).tile_data.offset(i);
                ptr::write_bytes(&raw mut (*t).row_mt_sync, 0, 1);
                (*t).row_ctx = ptr::null_mut();
            }
            FrameOp::FreeTokenInfo => free_token_info(&raw mut (*cpi).token_info),
            FrameOp::ResetTileTokCursors => {
                (e.pre_tok, e.tplist) = (
                    (*cpi).token_info.tile_tok[0][0],
                    (*cpi).token_info.tplist[0][0],
                )
            }
            FrameOp::InitOneTile(r, c, ttok, tpc, allow_cdf) => {
                let tc = (*cm).tiles.cols;
                assert!(
                    (0..(*cm).tiles.rows).contains(&r)
                        && (0..tc).contains(&c)
                        && (0..MAX_TILE_ROWS as i32).contains(&r)
                        && (0..MAX_TILE_COLS as i32).contains(&c)
                        && (r * tc + c) < (*cpi).allocated_tiles
                        && !(*cpi).tile_data.is_null()
                );
                let (d, tk) = (
                    (*cpi).tile_data.offset((r * tc + c) as isize),
                    &raw mut (*cpi).token_info,
                );
                let info = &raw mut (*d).tile_info;
                av1_tile_init(info, cm, r, c);
                (
                    (*d).firstpass_top_mv,
                    (*d).abs_sum_level,
                    (*d).allow_update_cdf,
                    (*d).tctx,
                ) = (kZeroMv, 0, u8::from(allow_cdf), *(*cm).fc);
                let sbr = if is_token_info_allocated(tk) {
                    let tok_root = (*tk).tile_tok[0][0];
                    let tp_root = (*tk).tplist[0][0];
                    let mib_l2 = (*(*cm).seq_params).mib_size_log2;
                    let sb_rows_frame = ((*cm).mi_params.mi_rows + (1 << mib_l2) - 1) >> mib_l2;
                    let tp_cap = (sb_rows_frame as isize) * 64 * 64;
                    assert!(
                        !tok_root.is_null()
                            && !tp_root.is_null()
                            && !e.pre_tok.is_null()
                            && !e.tplist.is_null()
                            && tpc >= 0
                    );
                    if (*cm).features.allow_screen_content_tools {
                        let tok_off = e.pre_tok.offset_from(tok_root);
                        assert!(
                            tok_off >= 0
                                && tok_off
                                    .checked_add(ttok as isize)
                                    .is_some_and(|n| n <= (*tk).tokens_allocated as isize)
                        );
                        e.pre_tok = e.pre_tok.offset(ttok as isize);
                    } else {
                        // `realloc_tokens` only grows `tokens_allocated` when screen-content
                        // tools are enabled; keep unused per-tile token pointers in-bounds at
                        // `tok_root` instead of offsetting past a smaller prior allocation.
                        e.pre_tok = tok_root;
                    }
                    (*tk).tile_tok[r as usize][c as usize] = e.pre_tok;
                    let tp_off = e.tplist.offset_from(tp_root);
                    assert!(
                        tp_off >= 0
                            && tp_off
                                .checked_add(tpc as isize)
                                .is_some_and(|n| n <= tp_cap)
                    );
                    e.tplist = e.tplist.offset(tpc as isize);
                    (*tk).tplist[r as usize][c as usize] = e.tplist;
                    av1_get_sb_rows_in_tile(cm, info)
                } else {
                    -1
                };
                out = FrameOut::TileBounds(
                    (*info).mi_row_start,
                    (*info).mi_row_end,
                    (*info).mi_col_start,
                    (*info).mi_col_end,
                    sbr,
                );
            }
            FrameOp::AllocMbData => av1_alloc_mb_data(cpi, x.cast()),
            FrameOp::EncodeSingleTile(r, c) => {
                let tc = (*cm).tiles.cols;
                assert!(
                    !(*cpi).tile_data.is_null()
                        && (0..(*cm).tiles.rows).contains(&r)
                        && (0..tc).contains(&c)
                        && (r * tc + c) < (*cpi).allocated_tiles
                );
                let d = (*cpi).tile_data.offset((r * tc + c) as isize);
                ((*xd).tile_ctx, (*x).tile_pb_ctx) = (&raw mut (*d).tctx, &raw mut (*d).tctx);
                av1_init_rtc_counters(x);
                av1_encode_tile(cpi, td, r, c);
                if frame_is_intra_only(cm) == 0 {
                    av1_accumulate_rtc_counters(cpi, x);
                }
            }
            FrameOp::DeallocMbData => av1_dealloc_mb_data(x.cast(), av1_num_planes(cm)),
            FrameOp::SetupSkipModeAllowed => av1_setup_skip_mode_allowed(cm),
            FrameOp::ReadSkipDists(r0, r1) => {
                let (b0, b1, ohi, cur) = (
                    get_ref_frame_buf(cm, r0 as MV_REFERENCE_FRAME),
                    get_ref_frame_buf(cm, r1 as MV_REFERENCE_FRAME),
                    &raw const (*(*cm).seq_params).order_hint_info,
                    (*cm).current_frame.order_hint as i32,
                );
                let ok = !b0.is_null() && !b1.is_null();
                out = FrameOut::SkipDists(
                    ok,
                    if ok {
                        get_relative_dist(ohi, cur, (*b0).order_hint as i32)
                    } else {
                        0
                    },
                    if ok {
                        get_relative_dist(ohi, cur, (*b1).order_hint as i32)
                    } else {
                        0
                    },
                );
            }
            FrameOp::ReadTplMeta => {
                assert!(!ppi.is_null());
                let (fi, tpl) = ((*cpi).gf_frame_index as i32, &raw mut (*ppi).tpl_data);
                let ready = if (*tpl).ready != 0 && (0..MAX_TPL_FRAME_IDX).contains(&fi) {
                    assert!(!(*tpl).tpl_frame.is_null());
                    av1_tpl_stats_ready(tpl, fi) != 0
                } else {
                    false
                };
                out = FrameOut::OptTplMeta(ready.then(|| {
                    let tf = (*tpl).tpl_frame.offset(fi as isize);
                    (
                        (*tpl).tpl_stats_block_mis_log2,
                        (*tf).mi_rows,
                        (*tf).mi_cols,
                        (*tf).stride,
                        (*tpl).tpl_bsize_1d,
                    )
                }));
            }
            FrameOp::ReadTplCur(pos, hp, int) => {
                let fi = (*cpi).gf_frame_index as usize;
                assert!(
                    !ppi.is_null()
                        && !(*ppi).tpl_data.tpl_frame.is_null()
                        && fi < MAX_TPL_FRAME_IDX as usize
                );
                let tf = (*ppi).tpl_data.tpl_frame.add(fi);
                assert!(
                    !(*tf).tpl_stats_ptr.is_null()
                        && pos >= 0
                        && (pos as usize) < ((*tf).width * (*tf).height) as usize
                );
                let s = (*tf).tpl_stats_ptr.offset(pos as isize);
                let ri = i32::from((*s).ref_frame_index[0]);
                let mut mv = if ri != NONE_FRAME as i32 {
                    (*s).mv[ri as usize]
                } else {
                    int_mv { as_int: 0 }
                };
                if ri != NONE_FRAME as i32 {
                    lower_mv_precision(&raw mut mv.as_mv, hp, int);
                }
                out = FrameOut::TplCur(ri, mv.as_mv);
            }
            FrameOp::ReadTplNbMv(pos, ri, hp, int) => {
                let fi = (*cpi).gf_frame_index as usize;
                assert!(
                    !ppi.is_null()
                        && !(*ppi).tpl_data.tpl_frame.is_null()
                        && fi < MAX_TPL_FRAME_IDX as usize
                );
                let tf = (*ppi).tpl_data.tpl_frame.add(fi);
                assert!(
                    !(*tf).tpl_stats_ptr.is_null()
                        && pos >= 0
                        && (pos as usize) < ((*tf).width * (*tf).height) as usize
                        && (0..7).contains(&ri)
                );
                let mut mv = (*(*tf).tpl_stats_ptr.offset(pos as isize)).mv[ri as usize];
                lower_mv_precision(&raw mut mv.as_mv, hp, int);
                out = FrameOut::Mv(mv.as_mv);
            }
            FrameOp::ReadGmMv(slot, hp, bs, mc, mr, int) => {
                let gm = &raw const (*cm).global_motion[slot];
                out = FrameOut::Mv(
                    if (*gm).wmtype as i32 > TRANSLATION as i32 {
                        gm_get_motion_vector(gm, hp, bs, mc, mr, int)
                    } else {
                        int_mv { as_int: 0 }
                    }
                    .as_mv,
                );
            }
            FrameOp::ReadRefDist(slot) => {
                let rb = get_ref_frame_buf(cm, slot as MV_REFERENCE_FRAME);
                out = FrameOut::OptI32((!rb.is_null()).then(|| {
                    get_relative_dist(
                        &raw const (*(*cm).seq_params).order_hint_info,
                        (*(*cm).cur_frame).order_hint as i32,
                        (*rb).order_hint as i32,
                    )
                }));
            }
            FrameOp::ReadTemporalMv(rh, ch, dist, hp, int) => {
                let idx = rh * ((*cm).mi_params.mi_stride >> 1) + ch;
                assert!(
                    !(*cm).tpl_mvs.is_null()
                        && rh >= 0
                        && ch >= 0
                        && idx >= 0
                        && idx < (*cm).tpl_mvs_mem_size
                );
                let rm = (*cm).tpl_mvs.offset(idx as isize);
                out = FrameOut::OptMv(((*rm).mfmv0.as_int != INVALID_MV as u32).then(|| {
                    let mut mv = int_mv { as_int: 0 };
                    av1_get_mv_projection(
                        &raw mut mv.as_mv,
                        (*rm).mfmv0.as_mv,
                        dist,
                        i32::from((*rm).ref_frame_offset),
                    );
                    lower_mv_precision(&raw mut mv.as_mv, hp, int);
                    mv.as_mv
                }));
            }
            FrameOp::FrameInternalSetup => {
                if (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
                    (*cm).mi_params.setup_mi.expect("non-null")(&raw mut (*cm).mi_params);
                }
                set_mi_offsets(&raw const (*cm).mi_params, xd, 0, 0);
                ptr::write_bytes((*td).counts, 0, 1);
            }
            FrameOp::HashAllocAndInit => {
                let (pw, ph) = (
                    (*(*cpi).source)
                        .c2rust_unnamed_1
                        .c2rust_unnamed
                        .y_crop_width,
                    (*(*cpi).source)
                        .c2rust_unnamed_2
                        .c2rust_unnamed
                        .y_crop_height,
                );
                let sz = ::core::mem::size_of::<u32>()
                    .wrapping_mul(pw as usize)
                    .wrapping_mul(ph as usize);
                let b0: *mut u32 = aom_malloc(sz).cast();
                let b1 = if b0.is_null() {
                    ptr::null_mut()
                } else {
                    aom_malloc(sz).cast()
                };
                e.hash_bufs = [b0, b1];
                let hi = &raw mut (*x).intrabc_hash_info;
                av1_hash_table_init(hi);
                if b0.is_null()
                    || b1.is_null()
                    || !av1_hash_table_create(&raw mut (*hi).intrabc_hash_table)
                {
                    for b in e.hash_bufs {
                        aom_free(b.cast());
                    }
                    e.hash_bufs = [ptr::null_mut(); 2];
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Error allocating intrabc_hash_table and buffers\0"
                            .as_ptr()
                            .cast(),
                    );
                }
                av1_generate_block_2x2_hash_value((*cpi).source, b0);
                e.hash_dims = (pw, ph);
                out = FrameOut::I32Pair(pw, ph);
            }
            FrameOp::HashStep(sz, add, si, pw, ph) => {
                assert!(
                    si < 2
                        && !e.hash_bufs[0].is_null()
                        && !e.hash_bufs[1].is_null()
                        && !(*cpi).source.is_null()
                        && pw == e.hash_dims.0
                        && ph == e.hash_dims.1
                        && pw > 0
                        && ph > 0
                        && sz >= 4
                        && sz <= 128
                        && (sz as u32).is_power_of_two()
                );
                let hi = &raw mut (*x).intrabc_hash_info;
                av1_generate_block_hash_value(
                    hi,
                    (*cpi).source,
                    sz,
                    e.hash_bufs[si],
                    e.hash_bufs[1 - si],
                );
                out = FrameOut::Bool(
                    !add || av1_add_to_hash_map_by_row_with_precal_data(
                        &raw mut (*hi).intrabc_hash_table,
                        e.hash_bufs[1 - si],
                        pw,
                        ph,
                        sz,
                    ),
                );
            }
            FrameOp::HashFree(err) => {
                for b in e.hash_bufs {
                    aom_free(b.cast());
                }
                e.hash_bufs = [ptr::null_mut(); 2];
                e.hash_dims = (0, 0);
                if err {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Error adding data to intrabc_hash_table\0".as_ptr().cast(),
                    );
                }
            }
            FrameOp::DestroyHashTable => {
                av1_hash_table_destroy(&raw mut (*x).intrabc_hash_info.intrabc_hash_table)
            }
            FrameOp::CheckCodedLossless => out = FrameOut::Bool(is_coded_lossless(cm, xd) != 0),
            FrameOp::DeltaQObjSb(r, c) => {
                let mut d = 0_i64;
                av1_get_q_for_deltaq_objective(
                    cpi,
                    td,
                    &raw mut d,
                    (*(*cm).seq_params).sb_size,
                    r,
                    c,
                );
                out = FrameOut::I64(d);
            }
            FrameOp::ZeroCyclicRefresh => {
                let cr = (*cpi).cyclic_refresh;
                if (*cr).apply_cyclic_refresh != 0 || (*cpi).svc.number_temporal_layers == 1 {
                    ((*cr).actual_num_seg1_blocks, (*cr).actual_num_seg2_blocks) = (0, 0);
                }
            }
            FrameOp::InitQuantPlanesAndLf(def_lf) => {
                av1_frame_init_quantizer(cpi);
                let (np, sp) = (av1_num_planes(cm), (*cm).seq_params);
                av1_setup_src_planes(x, (*cpi).source, 0, 0, np, (*sp).sb_size);
                av1_setup_block_planes(xd, (*sp).subsampling_x, (*sp).subsampling_y, np);
                let pf = (*cm).prev_frame;
                (*cm).last_frame_seg_map = if !pf.is_null()
                    && (*pf).seg.enabled != 0
                    && (*cpi).svc.number_spatial_layers == 1
                {
                    (*pf).seg_map
                } else {
                    ptr::null_mut()
                };
                if !def_lf && !pf.is_null() {
                    ((*cm).lf.ref_deltas, (*cm).lf.mode_deltas) =
                        ((*pf).ref_deltas, (*pf).mode_deltas);
                }
                (
                    (*(*cm).cur_frame).ref_deltas,
                    (*(*cm).cur_frame).mode_deltas,
                ) = ((*cm).lf.ref_deltas, (*cm).lf.mode_deltas);
            }
            FrameOp::ReadRefBufInfo(rf, want_q) => {
                let b = get_ref_frame_buf(cm, rf as MV_REFERENCE_FRAME);
                out = FrameOut::RefBufInfo(
                    (!b.is_null()).then(|| (*b).display_order_hint),
                    if want_q { (*b).base_qindex } else { 0 },
                );
            }
            FrameOp::SetupPruneGmAndMfmv => {
                (*cpi).prune_ref_frame_mask = core::compute_prune_ref_frame_mask(
                    (*cpi).oxcf.ref_frm_cfg.enable_onesided_comp,
                    (*cpi).sf.inter_sf.disable_onesided_comp,
                    (*cpi).all_one_sided_refs,
                    (*cpi).sf.rt_sf.use_nonrd_pick_mode,
                    (*cpi).sf.inter_sf.selective_ref_frame,
                    (*cm).current_frame.display_order_hint as i32,
                    &(*(*cm).cur_frame).ref_display_order_hint,
                    (*cpi).ref_frame_flags,
                    |ri| {
                        let mut rf = [0 as MV_REFERENCE_FRAME; 2];
                        av1_set_ref_frame(rf.as_mut_ptr(), ri as MV_REFERENCE_FRAME);
                        rf
                    },
                );
                av1_compute_global_motion_facade(cpi);
                av1_calculate_ref_frame_side(cm);
                if (*cm).features.allow_ref_frame_mvs {
                    av1_setup_motion_field(cm);
                }
            }
            FrameOp::PrepRdConstsAndRunTiles(mode, use_nonrd) => {
                av1_initialize_rd_consts(cpi);
                av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, (*cm).quant_params.base_qindex);
                let emt = &raw mut (*cpi).mt_info.enc_row_mt;
                (*emt).sync_read_ptr = Some(if mode == 1 {
                    av1_row_mt_sync_read
                } else {
                    av1_row_mt_sync_read_dummy
                });
                (*emt).sync_write_ptr = Some(if mode == 1 {
                    av1_row_mt_sync_write
                } else {
                    av1_row_mt_sync_write_dummy
                });
                if mode == 1 {
                    av1_encode_tiles_row_mt(cpi);
                } else if mode == 2 {
                    av1_encode_tiles_mt(cpi);
                } else if use_nonrd {
                    (*td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
                    if (*td).pc_root.is_null() {
                        aom_internal_error(
                            (*xd).error_info as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate PC_TREE\0".as_ptr().cast(),
                        );
                    }
                } else {
                    (*td).pc_root = ptr::null_mut();
                }
            }
            FrameOp::FreeFramePcRoot => {
                av1_free_pc_tree_recursive(
                    (*td).pc_root,
                    av1_num_planes(cm),
                    0,
                    0,
                    (*cpi).sf.part_sf.partition_search_type,
                );
                (*td).pc_root = ptr::null_mut();
            }
            FrameOp::SelectTxMode(ts) => (*cm).features.tx_mode = select_tx_mode(cm, ts),
            FrameOp::ApplyPpiOrInterpProbs(par, rc, ut, tx, ob, wp, ip) => {
                let rdc = &raw const (*td).rd_counts;
                if tx {
                    core::apply_tx_type_frame_probs(
                        &(*rdc).tx_type_used,
                        ProbDest::Direct(&mut (*ppi).frame_probs.tx_type_probs[ut]),
                    );
                }
                if ob {
                    core::apply_obmc_frame_probs(
                        &(*rdc).obmc_used,
                        ProbDest::Direct(&mut (*ppi).frame_probs.obmc_probs[ut]),
                    );
                }
                if wp {
                    core::apply_warped_frame_probs(
                        &(*rdc).warped_used,
                        ProbDest::Direct(&mut (*ppi).frame_probs.warped_probs[ut]),
                    );
                }
                if ip {
                    core::apply_switchable_interp_frame_probs(
                        &(*(*td).counts).switchable_interp,
                        if par {
                            ProbDest::Parallel(
                                &mut (*cpi).frame_new_probs[rc].switchable_interp_probs[ut],
                            )
                        } else {
                            ProbDest::Direct(&mut (*ppi).frame_probs.switchable_interp_probs[ut])
                        },
                    );
                }
            }
            FrameOp::ClampSegMap(last) => {
                let n = ((*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols) as usize;
                assert!(!(*cpi).enc_seg.map.is_null());
                core::clamp_seg_map(
                    ::core::slice::from_raw_parts_mut((*cpi).enc_seg.map, n),
                    last,
                );
            }
            FrameOp::SetupFrameRefs => {
                av1_setup_frame_buf_refs(cm);
                enforce_max_ref_frames(
                    cpi,
                    &raw mut (*cpi).ref_frame_flags,
                    (&raw const (*(*cm).cur_frame).ref_display_order_hint).cast(),
                    (*cm).current_frame.display_order_hint,
                );
                av1_setup_frame_sign_bias(cm);
                out = FrameOut::FrameRefsOut(
                    frame_is_intra_only(cm) != 0,
                    (*(*cm).cur_frame).ref_display_order_hint,
                );
            }
            #[cfg(debug_assertions)]
            FrameOp::CheckPyramid(rf) => {
                out = FrameOut::Bool(if rf == 0 {
                    !(*(*cpi).source).y_pyramid.is_null()
                } else {
                    let b = get_ref_frame_buf(cm, rf as MV_REFERENCE_FRAME);
                    b.is_null() || !(*b).buf.y_pyramid.is_null()
                })
            }
        }
        out
    }

    pub(super) struct RowEnv<'a> {
        cpi: *mut AV1_COMP,
        td: *mut ThreadData,
        tile: *mut TileDataEnc,
        tile_row: i32,
        tile_col: i32,
        tok: *mut TokenExtra,
        _m: PhantomData<&'a ()>,
    }

    impl<'a> RowEnv<'a> {
        // SAFETY: `cpi`, `td`, and `(*cpi).tile_data` entry `(tile_row, tile_col)` must be
        // valid for `'a`. `td` is thread-local; all `RowRo` leaf fields are read-only during
        // tile/row encoding; shared parents (`cpi`, `common`, `tile`, `ppi`) are never whole-struct borrowed.
        #[inline]
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            td: *mut ThreadData,
            tile_row: i32,
            tile_col: i32,
        ) -> Self {
            let tile = (*cpi)
                .tile_data
                .offset((tile_row * (*cpi).common.tiles.cols + tile_col) as isize);
            Self {
                cpi,
                td,
                tile,
                tile_row,
                tile_col,
                tok: ptr::null_mut(),
                _m: PhantomData,
            }
        }

        #[inline(always)]
        pub(super) fn with_row<R>(
            &mut self,
            f: impl FnOnce(&mut ThreadData, &RowRo<'_>) -> R,
        ) -> R {
            // SAFETY: `td` is thread-local; all projected `RowRo` fields are read-only during
            // tile/row encoding and disjoint from `td`, `row_mt_sync`, and mutable `ppi` fields.
            // `gf_group` leaf scalars (`size`, `update_type[gf_idx]`) are copied through raw
            // pointers without forming whole-struct `&(*ppi).gf_group` (avoiding FPMT races on
            // `gf_group.src_offset`).
            unsafe {
                let (c, cm, p, t) = (
                    self.cpi,
                    &raw const (*self.cpi).common,
                    (*self.cpi).ppi,
                    self.tile,
                );
                let svc_key = (*p).use_svc != 0
                    && (*(*c)
                        .svc
                        .layer_context
                        .offset((*c).svc.temporal_layer_id as isize))
                    .is_key_frame
                        != 0;
                let gf_idx = (*c).gf_frame_index as usize;
                let ro = RowRo {
                    oxcf: &(*c).oxcf,
                    sf: &(*c).sf,
                    sp: &*(*cm).seq_params,
                    ti: &(*t).tile_info,
                    qp: &(*cm).quant_params,
                    dq: &(*cm).delta_q_info,
                    mp: &(*cm).mi_params,
                    cf: &(*cm).current_frame,
                    feat: &(*cm).features,
                    tiles: &(*cm).tiles,
                    rc: &(*c).rc,
                    svc: &(*c).svc,
                    gf_size: (*p).gf_group.size,
                    gf_update_type: (*p).gf_group.update_type[gf_idx],
                    row_mt: (*c).mt_info.row_mt_enabled,
                    allow_update_cdf: (*t).allow_update_cdf != 0,
                    cb_delta_rdmult: (*c).cb_delta_rdmult_enabled != 0,
                    use_ducky: (*c).use_ducky_encode != 0,
                    use_ducky_q: (*c).use_ducky_encode != 0
                        && (*c).ducky_encode_info.frame_info.qp_mode as i32
                            == DUCKY_ENCODE_FRAME_MODE_QINDEX as i32,
                    use_sc_tools: (*c).use_screen_content_tools,
                    has_sad64: !(*c).src_sad_blk_64x64.is_null(),
                    gf_idx: (*c).gf_frame_index as i32,
                    rtc_non_ref: (*p).rtc_ref.non_reference_frame,
                    num_planes: av1_num_planes(cm),
                    intra_only: frame_is_intra_only(cm) != 0,
                    no_stats: has_no_stats_stage(c) != 0,
                    tok_alloc: is_token_info_allocated(&raw const (*c).token_info),
                    sb_cols: av1_get_sb_cols_in_tile(cm, &raw const (*t).tile_info),
                    svc_key,
                    width: (*cm).width,
                    height: (*cm).height,
                };
                f(&mut *self.td, &ro)
            }
        }

        #[inline(always)]
        pub(super) fn op(&mut self, op: RowOp<'_>) -> RowOut {
            // SAFETY: `RowEnv::new` guarantees pointer validity for `'a`.
            unsafe { dispatch_row(self, op) }
        }
    }

    pub(super) struct FrameEnv<'a> {
        cpi: *mut AV1_COMP,
        pre_tok: *mut TokenExtra,
        tplist: *mut TokenList,
        hash_bufs: [*mut u32; 2],
        hash_dims: (i32, i32),
        _m: PhantomData<&'a ()>,
    }

    impl<'a> FrameEnv<'a> {
        // SAFETY: `cpi` must point to a valid, exclusively owned `AV1_COMP` for `'a` (no
        // tile/row-MT workers active across `with_cpi`/`with_frame`; shared `(*cpi).ppi` is never
        // whole-struct borrowed and `&mut (*ppi).frame_probs` is skipped when `frame_parallel_level > 0`).
        #[inline]
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            Self {
                cpi,
                pre_tok: ptr::null_mut(),
                tplist: ptr::null_mut(),
                hash_bufs: [ptr::null_mut(); 2],
                hash_dims: (0, 0),
                _m: PhantomData,
            }
        }

        #[inline(always)]
        pub(super) fn with_cpi<R>(&mut self, f: impl FnOnce(&mut AV1_COMP) -> R) -> R {
            // SAFETY: `cpi` is exclusively owned by this thread outside `av1_encode_tiles_*`,
            // `f` is safe code (cannot dereference `cpi.ppi`), and `&mut AV1_COMP` ends on return.
            unsafe { f(&mut *self.cpi) }
        }

        #[inline(always)]
        pub(super) fn with_frame<R>(
            &mut self,
            f: impl FnOnce(&mut AV1_COMP, &FrameRo<'_>) -> R,
        ) -> R {
            // SAFETY: `cpi` is exclusively owned by this thread; `(*cm).seq_params` is a
            // read-only struct in `ppi`; `gf_group` leaf scalars (`update_type[gi]`,
            // `frame_parallel_level[gi]`) are copied through raw pointers without forming
            // whole-struct `&(*ppi).gf_group` (avoiding FPMT data races on `gf_group.src_offset`).
            unsafe {
                let (c, cm, p) = (self.cpi, &raw const (*self.cpi).common, (*self.cpi).ppi);
                let gi = (*c).gf_frame_index as usize;
                let ut_idx = get_frame_update_type(&raw const (*p).gf_group, gi as i32) as usize;
                let ro = FrameRo {
                    sp: &*(*cm).seq_params,
                    gf_update_type: (*p).gf_group.update_type[gi],
                    gf_parallel: (*p).gf_group.frame_parallel_level[gi] > 0,
                    superres: av1_superres_scaled(cm) != 0,
                    stat_gen: is_stat_generation_stage(c) != 0,
                    stat_2p: is_stat_consumption_stage_twopass(c) != 0,
                    intra_only: frame_is_intra_only(cm) != 0,
                    num_planes: av1_num_planes(cm),
                    warped_prob: (*p).frame_probs.warped_probs[ut_idx],
                    ut_idx,
                };
                f(&mut *self.cpi, &ro)
            }
        }

        #[inline(always)]
        pub(super) fn op(&mut self, op: FrameOp) -> FrameOut {
            // SAFETY: `FrameEnv::new` guarantees pointer validity for `'a`.
            unsafe { dispatch_frame(self, op) }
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
    let p = &raw const (*xd).plane[plane as usize];
    let pbs = get_plane_block_size(bsize, (*p).subsampling_x, (*p).subsampling_y);
    let mut sse = 0_u32;
    let var = (*(*cpi).ppi).fn_ptr[pbs as usize]
        .vf
        .expect("non-null function pointer")(
        (*ref_0).buf,
        (*ref_0).stride,
        get_var_offs(use_hbd, (*xd).bd),
        0,
        &raw mut sse,
    );
    core::perpixel_variance_from_total(var, pbs)
}

// SAFETY: `cpi`, `xd`, and `ref_0` must satisfy `av1_get_perpixel_variance`.
pub unsafe extern "C-unwind" fn av1_get_perpixel_variance_facade(
    cpi: *const AV1_COMP,
    xd: *const MACROBLOCKD,
    ref_0: *const buf_2d,
    bsize: BLOCK_SIZE,
    plane: i32,
) -> u32 {
    av1_get_perpixel_variance(cpi, xd, ref_0, bsize, plane, is_cur_buf_hbd(xd))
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
        let uv = usize::from(i > 0);
        let p = &raw const (*x).e_mbd.plane[i];
        setup_pred_plane(
            &raw mut (*x).plane[i].src,
            bsize,
            (*src).c2rust_unnamed_4.buffers[i],
            (*src).c2rust_unnamed_1.crop_widths[uv],
            (*src).c2rust_unnamed_2.crop_heights[uv],
            (*src).c2rust_unnamed_3.strides[uv],
            mi_row,
            mi_col,
            ptr::null(),
            (*p).subsampling_x,
            (*p).subsampling_y,
        );
    }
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

// SAFETY: `cpi`, `td`, and tile `(tile_row, tile_col)` must be valid for `mi_row`.
pub unsafe extern "C-unwind" fn av1_encode_sb_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_row: i32,
    tile_col: i32,
    mi_row: i32,
) {
    core::encode_sb_row_entry(&mut env::RowEnv::new(cpi, td, tile_row, tile_col), mi_row);
}

// SAFETY: `cpi`, `td`, and tile `(tile_row, tile_col)` must be valid.
pub unsafe extern "C-unwind" fn av1_encode_tile(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_row: i32,
    tile_col: i32,
) {
    core::encode_tile(&mut env::RowEnv::new(cpi, td, tile_row, tile_col));
}

// SAFETY: `cpi` and all initialized frame/reference/tile buffers must be valid.
pub unsafe extern "C-unwind" fn av1_encode_frame(cpi: *mut AV1_COMP) {
    core::encode_frame(&mut env::FrameEnv::new(cpi));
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
    #[should_panic]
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

            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.common.seq_params = &raw mut seq;
            cpi.common.tiles.cols = 1;
            cpi.common.tiles.rows = 1;
            cpi.tile_data = &raw mut tile;
            cpi.allocated_tiles = 1;

            let mut td: Box<ThreadData> = Box::new(::core::mem::zeroed());
            td.mb.row_ctx = row_ctx.as_mut_ptr();
            td.mb.e_mbd.tile_ctx = &raw mut tile_ctx;

            let mut env = super::env::RowEnv::new(&raw mut *cpi, &raw mut *td, 0, 0);
            env.op(super::env::RowOp::SaveRowCtx(3));
        }
    }

    #[test]
    #[should_panic]
    fn read_tpl_cur_panics_on_null_tpl_frame() {
        // B5 Rule A Miri regression: `ReadTplCur` must panic cleanly when
        // `ppi.tpl_data.tpl_frame` is null instead of offsetting a null pointer.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi: Box<AV1_PRIMARY> = Box::new(::core::mem::zeroed());
            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.ppi = &raw mut *ppi;
            let mut env = super::env::FrameEnv::new(&raw mut *cpi);
            env.op(super::env::FrameOp::ReadTplCur(0, 0, 0));
        }
    }

    #[test]
    #[should_panic]
    fn read_tpl_meta_panics_on_null_tpl_frame_when_ready() {
        // B5 Rule A Miri regression: `ReadTplMeta` must panic cleanly when
        // `tpl_data.ready != 0` and `tpl_frame` is null.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut ppi: Box<AV1_PRIMARY> = Box::new(::core::mem::zeroed());
            ppi.tpl_data.ready = 1;
            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.ppi = &raw mut *ppi;
            let mut env = super::env::FrameEnv::new(&raw mut *cpi);
            env.op(super::env::FrameOp::ReadTplMeta);
        }
    }

    #[test]
    #[should_panic]
    fn init_ref_frame_space_panics_on_null_ppi() {
        // B5 Rule A Miri regression: `InitRefFrameSpace` must panic cleanly
        // when `cpi.ppi` is null instead of dereferencing a null pointer.
        // SAFETY: All structs are zero-initialized and dropped on unwind.
        unsafe {
            let mut seq: SequenceHeader = ::core::mem::zeroed();
            seq.sb_size = BLOCK_64X64;
            let mut tile: TileDataEnc = ::core::mem::zeroed();
            let mut cpi: Box<AV1_COMP> = Box::new(::core::mem::zeroed());
            cpi.common.seq_params = &raw mut seq;
            cpi.common.tiles.cols = 1;
            cpi.common.tiles.rows = 1;
            cpi.tile_data = &raw mut tile;
            cpi.allocated_tiles = 1;
            let mut td: Box<ThreadData> = Box::new(::core::mem::zeroed());

            let mut env = super::env::RowEnv::new(&raw mut *cpi, &raw mut *td, 0, 0);
            env.op(super::env::RowOp::InitRefFrameSpace(0, 0, false));
        }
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
