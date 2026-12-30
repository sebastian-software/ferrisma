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

// Ported from upstream/aom/av1/encoder/partition_search.c.

use ::core::mem::MaybeUninit;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::prob::update_cdf;
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_mi_grid_idx, get_partition, get_ref_scale_factors,
    get_ref_scale_factors_const, max_block_high, max_block_wide, partition_cdf_length,
    partition_gather_horz_alike, partition_gather_vert_alike, partition_plane_context,
    set_entropy_context, set_mi_row_col, set_plane_n4, set_txfm_ctxs, txfm_partition_context,
    txfm_partition_update, update_ext_partition_context,
};
use crate::av1::common::blockd::{
    av1_allow_palette, av1_get_txb_size_index, av1_reset_entropy_context, block_signals_txsize,
    bsize_to_max_depth, bsize_to_tx_size_cat, get_partition_subsize, get_plane_block_size,
    get_vartx_max_txsize, has_second_ref, has_uni_comp_refs, have_nearmv_in_inter_mode,
    have_newmv_in_inter_mode, is_comp_ref_allowed, is_cur_buf_hbd, is_inter_block,
    is_inter_compound_mode, is_inter_mode, is_interintra_allowed, is_intrabc_block, is_rect_tx,
    motion_mode_allowed,
};
use crate::av1::common::cfl::{cfl_store_block, is_cfl_allowed, store_cfl_required};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, max_txsize_rect_lookup, mi_size_high, mi_size_wide,
    size_group_lookup, sub_tx_size_map, tx_size_high_unit, tx_size_wide_unit,
};
use crate::av1::common::filter::av1_extract_interp_filter;
use crate::av1::common::mvref_common::{
    av1_collect_neighbors_ref_counts, av1_drl_ctx, av1_findSamples, av1_mode_context_analyzer,
    av1_ref_frame_type,
};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_cdf, av1_get_intra_inter_context, av1_get_pred_cdf_comp_bwdref_p,
    av1_get_pred_cdf_comp_bwdref_p1, av1_get_pred_cdf_comp_ref_p, av1_get_pred_cdf_comp_ref_p1,
    av1_get_pred_cdf_comp_ref_p2, av1_get_pred_cdf_single_ref_p1, av1_get_pred_cdf_single_ref_p2,
    av1_get_pred_cdf_single_ref_p3, av1_get_pred_cdf_single_ref_p4, av1_get_pred_cdf_single_ref_p5,
    av1_get_pred_cdf_single_ref_p6, av1_get_pred_cdf_uni_comp_ref_p,
    av1_get_pred_cdf_uni_comp_ref_p1, av1_get_pred_cdf_uni_comp_ref_p2,
    av1_get_pred_context_switchable_interp, av1_get_reference_mode_cdf, av1_get_skip_mode_context,
    av1_get_skip_txfm_context, get_comp_group_idx_context, get_comp_index_context, get_segment_id,
    get_tx_size_context,
};
use crate::av1::common::reconinter::{
    av1_is_interp_needed, av1_is_wedge_used, av1_setup_dst_planes, av1_setup_pre_planes,
    is_any_masked_compound_used, is_interinter_compound_used, setup_pred_plane,
};
use crate::av1::common::reconintra::av1_allow_intrabc;
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::common::seg_common::segfeature_active;
use crate::av1::encoder::aq_complexity::av1_caq_select_segment;
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_cyclic_refresh_get_rdmult, av1_cyclic_reset_segment_skip, cyclic_refresh_segment_id_boosted,
};
use crate::av1::encoder::aq_variance::av1_log_block_var;
use crate::av1::encoder::av1_quantize::av1_init_plane_quantizers;
use crate::av1::encoder::block::{is_rect_tx_allowed, tx_size_to_depth};
use crate::av1::encoder::context_tree::{
    av1_alloc_pc_tree_node, av1_alloc_pmc, av1_copy_tree_context, av1_free_pc_tree_recursive,
    av1_reset_pmc,
};
use crate::av1::encoder::cost::{av1_cost_symbol, av1_cost_tokens_from_cdf};
use crate::av1::encoder::encodeframe::{av1_get_perpixel_variance_facade, av1_setup_src_planes};
use crate::av1::encoder::encodeframe_utils::{
    av1_active_h_edge, av1_active_v_edge, av1_get_cb_rdmult, av1_is_leaf_split_partition,
    av1_is_whole_blk_in_frame, av1_restore_context, av1_save_context, av1_set_ssim_rdmult,
    av1_sum_intra_stats, av1_update_inter_mode_stats, av1_update_picked_ref_frames_mask,
    av1_update_state, set_rdmult,
};
use crate::av1::encoder::encodemb::{av1_encode_intra_block_plane, av1_encode_sb};
use crate::av1::encoder::encodemv::{av1_get_ref_mv, av1_update_mv_stats};
use crate::av1::encoder::encoder::{
    av1_ref_frame_flag_list, get_ref_frame_yv12_buf, set_mode_info_offsets,
    set_pixels_to_frame_edge, set_ref_ptrs, warped_motion_update_num_proj_ref,
};
use crate::av1::encoder::encodetxb::av1_update_intra_mb_txb_context;
use crate::av1::encoder::intra_mode_search::av1_calc_normalized_variance;
use crate::av1::encoder::mcomp::av1_set_mv_limits;
use crate::av1::encoder::motion_search_facade::av1_simple_motion_search_sse_var;
use crate::av1::encoder::nonrd_opt::{find_predictors, get_model_rd_flag};
use crate::av1::encoder::nonrd_pickmode::{
    av1_nonrd_pick_inter_mode_sb, av1_nonrd_pick_intra_mode,
};
use crate::av1::encoder::partition_strategy::{
    av1_ml_early_term_after_split, av1_ml_predict_breakout, av1_ml_prune_4_partition,
    av1_ml_prune_rect_partition, av1_prune_ab_partitions, av1_prune_partitions_before_search,
    av1_prune_partitions_by_max_min_bsize, av1_simple_motion_search_early_term_none,
};
use crate::av1::encoder::rd::{av1_set_error_per_bit, av1_setup_pred_block};
use crate::av1::encoder::rdopt::{
    av1_copy_mbmi_ext_to_mbmi_ext_frame, av1_rd_pick_inter_mode,
    av1_rd_pick_inter_mode_sb_seg_skip, av1_rd_pick_intra_mode_sb,
};
use crate::av1::encoder::rdopt_utils::{set_mode_eval_params, set_tx_size_search_method};
use crate::av1::encoder::reconinter_enc::{
    av1_build_obmc_inter_predictors_sb, av1_enc_build_inter_predictor,
};
use crate::av1::encoder::tokenize::{
    av1_cost_color_map, av1_tokenize_color_map, av1_tokenize_sb_vartx,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub type active_edge_info = Option<unsafe extern "C-unwind" fn(*const AV1_COMP, i32, i32) -> i32>;

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::CStr;

    use crate::av1::common::blockd::{
        get_partition_subsize, get_plane_block_size, get_sqr_bsize_idx, tx_size_from_tx_mode,
    };
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
        mi_size_wide_log2, num_pels_log2_lookup,
    };
    use crate::av1::encoder::rd::av1_calculate_rd_cost;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) const fn blk_has_rows_and_cols(blk: &PartitionBlkParams) -> bool {
        blk.has_rows != 0 && blk.has_cols != 0
    }

    #[inline]
    pub(super) const fn init_rd_stats() -> RD_STATS {
        RD_STATS {
            rate: 0,
            zero_rate: 0,
            dist: 0,
            rdcost: 0,
            sse: 0,
            skip_txfm: 1,
        }
    }

    #[inline]
    pub(super) const fn invalid_rd_stats() -> RD_STATS {
        RD_STATS {
            rate: i32::MAX,
            zero_rate: 0,
            dist: i64::MAX,
            rdcost: i64::MAX,
            sse: i64::MAX,
            skip_txfm: 0,
        }
    }

    #[inline]
    pub(super) const fn rdcost(rdmult: i32, rate: i32, dist: i64) -> i64 {
        ((rate as i64 * rdmult as i64 + ((1 << 9) >> 1) as i64) >> 9)
            + dist * (1 << RDDIV_BITS) as i64
    }

    #[inline]
    pub(super) fn rd_stats_subtraction(mult: i32, left: &RD_STATS, right: &RD_STATS) -> RD_STATS {
        if left.rate == i32::MAX
            || right.rate == i32::MAX
            || left.dist == i64::MAX
            || right.dist == i64::MAX
            || left.rdcost == i64::MAX
            || right.rdcost == i64::MAX
        {
            invalid_rd_stats()
        } else {
            let rate = left.rate - right.rate;
            let dist = left.dist - right.dist;
            RD_STATS {
                rate,
                zero_rate: 0,
                dist,
                rdcost: av1_calculate_rd_cost(mult, rate, dist),
                sse: 0,
                skip_txfm: 0,
            }
        }
    }

    #[inline]
    pub(super) fn rd_cost_update(mult: i32, rd: &mut RD_STATS) {
        if rd.rate < i32::MAX && rd.dist < i64::MAX && rd.rdcost < i64::MAX {
            rd.rdcost = av1_calculate_rd_cost(mult, rd.rate, rd.dist);
        } else {
            *rd = invalid_rd_stats();
        }
    }

    #[inline]
    pub(super) fn advance_cb_offsets(
        cb_offset: &mut [u16; 2],
        bsize: BLOCK_SIZE,
        is_chroma_ref: bool,
        subsampling_x: i32,
        subsampling_y: i32,
    ) {
        let luma_pels =
            i32::from(block_size_wide[bsize as usize]) * i32::from(block_size_high[bsize as usize]);
        cb_offset[PLANE_TYPE_Y as usize] =
            (i32::from(cb_offset[PLANE_TYPE_Y as usize]) + luma_pels) as u16;
        if is_chroma_ref {
            let plane_bsize = get_plane_block_size(bsize, subsampling_x, subsampling_y);
            c_assert!(
                plane_bsize != BLOCK_INVALID,
                c"plane_bsize != BLOCK_INVALID",
                c"upstream/aom/av1/encoder/partition_search.h",
                77,
                c"update_cb_offsets"
            );
            let chroma_pels = i32::from(block_size_wide[plane_bsize as usize])
                * i32::from(block_size_high[plane_bsize as usize]);
            cb_offset[PLANE_TYPE_UV as usize] =
                (i32::from(cb_offset[PLANE_TYPE_UV as usize]) + chroma_pels) as u16;
        }
    }

    #[inline]
    pub(super) fn check_cb_offsets_in_sb(
        cb_offset: [u16; 2],
        sb_size: BLOCK_SIZE,
        subsampling_x: i32,
        subsampling_y: i32,
        line_y: u32,
        line_uv: u32,
        func: &CStr,
    ) {
        let sb_pels = 1i32 << i32::from(num_pels_log2_lookup[sb_size as usize]);
        c_assert!(
            i32::from(cb_offset[PLANE_TYPE_Y as usize]) < sb_pels,
            c"x->cb_offset[PLANE_TYPE_Y] < (1 << num_pels_log2_lookup[cpi->common.seq_params->sb_size])",
            c"upstream/aom/av1/encoder/partition_search.c",
            line_y,
            func
        );
        c_assert!(
            i32::from(cb_offset[PLANE_TYPE_UV as usize]) < (sb_pels >> (subsampling_x + subsampling_y)),
            c"x->cb_offset[PLANE_TYPE_UV] < ((1 << num_pels_log2_lookup[cpi->common.seq_params->sb_size]) >> (subsampling_x + subsampling_y))",
            c"upstream/aom/av1/encoder/partition_search.c",
            line_uv,
            func
        );
    }

    #[inline]
    pub(super) fn zeromv_block_bounds(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        mi_rows: i32,
        mi_cols: i32,
    ) -> (usize, usize, usize, usize) {
        let bw = i32::from(mi_size_wide[bsize as usize]) >> 1;
        let bh = i32::from(mi_size_high[bsize as usize]) >> 1;
        let xmis = ((mi_cols - mi_col) >> 1).min(bw).max(0) as usize;
        let ymis = ((mi_rows - mi_row) >> 1).min(bh).max(0) as usize;
        let row_stride = (mi_cols >> 1) as usize;
        let block_index = ((mi_row >> 1) * (mi_cols >> 1) + (mi_col >> 1)) as usize;
        (block_index, row_stride, xmis, ymis)
    }

    #[inline]
    pub(super) fn update_zeromv_row(row: &mut [u8], mv_row: i16, mv_col: i16) {
        if i32::from(mv_row).abs() < 10 && i32::from(mv_col).abs() < 10 {
            for cell in row.iter_mut() {
                if *cell < 255 {
                    *cell = cell.wrapping_add(1);
                }
            }
        } else {
            row.fill(0);
        }
    }

    #[inline]
    pub(super) fn should_update_zeromv_cnt(
        pass: aom_enc_pass,
        temporal_layer_id: i32,
        use_temporal_noise_estimate: i32,
        use_svc: i32,
        layer_is_key_frame: i32,
        spatial_layer_id: i32,
        num_spatial_layers: i32,
    ) -> bool {
        pass == AOM_RC_ONE_PASS
            && temporal_layer_id == 0
            && use_temporal_noise_estimate != 0
            && (use_svc == 0
                || (layer_is_key_frame == 0 && spatial_layer_id == num_spatial_layers - 1))
    }

    #[inline]
    pub(super) fn resolve_block_tx_size(
        is_inter: bool,
        is_lossless: bool,
        bsize: BLOCK_SIZE,
        mbmi_tx_size: TX_SIZE,
        tx_mode_search_type: TX_MODE,
        clamp_4x4_for_intra: bool,
    ) -> TX_SIZE {
        if is_inter {
            if is_lossless {
                TX_4X4 as TX_SIZE
            } else {
                tx_size_from_tx_mode(bsize, tx_mode_search_type)
            }
        } else if clamp_4x4_for_intra && bsize <= BLOCK_4X4 {
            TX_4X4 as TX_SIZE
        } else {
            mbmi_tx_size
        }
    }

    #[inline]
    pub(super) fn encode_superblock_tx_bounds(
        mi_cols: i32,
        mi_rows: i32,
        mi_col: i32,
        mi_row: i32,
        mi_width: i32,
        mi_height: i32,
    ) -> (i32, i32) {
        let cols = (mi_cols - mi_col).min(mi_width);
        let rows = (mi_rows - mi_row).min(mi_height);
        (rows, cols)
    }

    #[inline]
    pub(super) fn finalize_block_rdmult(
        mut rdmult: i32,
        is_allintra: bool,
        intra_sb_rdmult_modifier: i32,
    ) -> i32 {
        if is_allintra {
            rdmult = ((i64::from(rdmult) * i64::from(intra_sb_rdmult_modifier)) >> 7) as i32;
        }
        rdmult.max(1)
    }

    #[inline]
    pub(super) fn should_use_hybrid_rdopt(
        hybrid_intra_pickmode: i32,
        bsize: BLOCK_SIZE,
        source_variance: u32,
    ) -> bool {
        if hybrid_intra_pickmode != 0 && bsize < BLOCK_16X16 {
            const VAR_THRESH: [u32; 3] = [0, 101, 201];
            c_assert!(
                hybrid_intra_pickmode <= 3,
                c"hybrid_intra_pickmode <= 3",
                c"upstream/aom/av1/encoder/partition_search.c",
                766,
                c"hybrid_intra_mode_search"
            );
            source_variance >= VAR_THRESH[(hybrid_intra_pickmode - 1) as usize]
        } else {
            false
        }
    }

    #[inline]
    pub(super) fn top_right_sb_coords(
        sb_size: BLOCK_SIZE,
        sb_mi_size_log2: i32,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        tile_mi_row_start: i32,
        tile_mi_col_start: i32,
    ) -> Option<(i32, i32)> {
        let sb_size_in_mi = i32::from(mi_size_wide[sb_size as usize]);
        let bw_in_mi = i32::from(mi_size_wide[bsize as usize]);
        let blk_row_in_sb = mi_row & (sb_size_in_mi - 1);
        let blk_col_in_sb = mi_col & (sb_size_in_mi - 1);
        if blk_row_in_sb == 0 && blk_col_in_sb + bw_in_mi >= sb_size_in_mi {
            let sb_row_in_tile = (mi_row - tile_mi_row_start) >> sb_mi_size_log2;
            let sb_col_in_tile = (mi_col - tile_mi_col_start) >> sb_mi_size_log2;
            Some((sb_row_in_tile, sb_col_in_tile))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn compute_comp_group_idx(compound_idx: u8, interinter_type: COMPOUND_TYPE) -> u8 {
        if compound_idx == 0 || u32::from(interinter_type) == COMPOUND_AVERAGE {
            0
        } else {
            1
        }
    }

    #[inline]
    pub(super) fn is_adjust_var_based_part_enabled(
        partition_search_type: PARTITION_SEARCH_TYPE,
        adjust_level: i32,
        base_qindex: i32,
        width: i32,
        height: i32,
        bsize: BLOCK_SIZE,
    ) -> bool {
        if u32::from(partition_search_type) != VAR_BASED_PARTITION {
            return false;
        }
        if adjust_level == 0 || adjust_level > 2 {
            return false;
        }
        if bsize <= BLOCK_32X32 {
            return true;
        }
        if adjust_level == 2 {
            let is_larger_qindex = base_qindex > 190;
            let is_360p_or_larger = width.min(height) >= 360;
            return is_360p_or_larger && is_larger_qindex && bsize == BLOCK_64X64;
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_cdef_strength_for_sb(
        skip_cdef_sb: i32,
        prev_cdef_strength: i8,
        seg_skip: bool,
        frames_since_key: i32,
        high_source_sad: i32,
        color_sensitivity: [u8; 2],
        source_variance: u32,
        speed: i32,
        width: i32,
        height: i32,
        content: aom_tune_content,
        mode: PREDICTION_MODE,
    ) -> i8 {
        let allow_cdef_skipping = seg_skip
            || (frames_since_key > 10
                && high_source_sad == 0
                && color_sensitivity[0] == 0
                && color_sensitivity[1] == 0);
        let is_720p_or_larger = width.min(height) >= 720;
        let thresh_spatial_var =
            if speed >= 11 && !is_720p_or_larger && content != AOM_CONTENT_SCREEN {
                400u32
            } else {
                u32::MAX
            };
        let keep = if skip_cdef_sb >= 2 {
            prev_cdef_strength != 0 && (allow_cdef_skipping || source_variance == 0)
        } else {
            prev_cdef_strength != 0
                && allow_cdef_skipping
                && !(source_variance < thresh_spatial_var
                    && (u32::from(mode) < INTRA_MODES || u32::from(mode) == NEWMV))
        };
        i8::from(keep)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn calc_do_split_initial(
        merge_mode: i32,
        base_qindex: i32,
        bsize: BLOCK_SIZE,
        content: aom_tune_content,
        seg_boosted: bool,
        skip_txfm: u8,
        use_model_yrd_large: bool,
        none_mode: PREDICTION_MODE,
    ) -> Option<bool> {
        let is_larger_qindex = base_qindex > 100;
        let do_split = if merge_mode == 3 {
            bsize <= BLOCK_32X32 || (is_larger_qindex && bsize <= BLOCK_64X64)
        } else {
            true
        };
        if content == AOM_CONTENT_SCREEN || merge_mode < 2 || seg_boosted || skip_txfm == 0 {
            return Some(do_split);
        }
        if !use_model_yrd_large || !is_larger_qindex {
            return Some(false);
        }
        if u32::from(none_mode) == NEWMV && bsize == BLOCK_32X32 && do_split {
            None
        } else {
            Some(do_split)
        }
    }

    pub(super) fn calc_do_split_from_subblock_vars(subsize: BLOCK_SIZE, vars: &[u32; 4]) -> bool {
        let w = f64::from(block_size_wide[subsize as usize]);
        let h = f64::from(block_size_high[subsize as usize]);
        let mut min_err = f64::MAX;
        let mut max_err = 0.0f64;
        for &v in vars {
            let err = (f64::from(v) / w / h).sqrt();
            if err < min_err {
                min_err = err;
            }
            if err > max_err {
                max_err = err;
            }
        }
        max_err - min_err > 1.5f64
    }

    #[derive(Clone, Copy)]
    pub(super) struct DirectMergeSubblock {
        pub(super) bsize: BLOCK_SIZE,
        pub(super) skip_txfm: u8,
        pub(super) ref_frame: [MV_REFERENCE_FRAME; 2],
        pub(super) mode: PREDICTION_MODE,
        pub(super) mv0_as_int: u32,
        pub(super) motion_mode: MOTION_MODE,
        pub(super) interp_filters_as_int: u32,
        pub(super) segment_id: u8,
    }

    pub(super) fn check_direct_merge_eligible(
        subsize: BLOCK_SIZE,
        blocks: &[DirectMergeSubblock; 4],
    ) -> bool {
        let b0 = blocks[0];
        if blocks.iter().any(|b| b.bsize < subsize) {
            return false;
        }
        if blocks.iter().any(|b| b.skip_txfm == 0) {
            return false;
        }
        if blocks.iter().any(|b| b.ref_frame[1] != b0.ref_frame[1])
            || i32::from(b0.ref_frame[1]) > NONE_FRAME
        {
            return false;
        }
        if blocks.iter().any(|b| b.ref_frame[0] != b0.ref_frame[0])
            || i32::from(b0.ref_frame[0]) <= INTRA_FRAME
        {
            return false;
        }
        if blocks.iter().any(|b| b.mode != b0.mode) {
            return false;
        }
        if u32::from(b0.mode) != NEARESTMV && u32::from(b0.mode) != GLOBALMV {
            return false;
        }
        if blocks.iter().any(|b| b.mv0_as_int != b0.mv0_as_int) {
            return false;
        }
        if blocks.iter().any(|b| b.motion_mode != b0.motion_mode)
            || u32::from(b0.motion_mode) != SIMPLE_TRANSLATION
        {
            return false;
        }
        if blocks
            .iter()
            .any(|b| b.interp_filters_as_int != b0.interp_filters_as_int)
        {
            return false;
        }
        if blocks.iter().any(|b| b.segment_id != b0.segment_id) {
            return false;
        }
        true
    }

    #[inline]
    pub(super) fn direct_merge_inter_pred_start_plane(
        use_svc: i32,
        is_scaled: bool,
        mv_row: i16,
        mv_col: i16,
    ) -> Option<i32> {
        let is_y_subpel_mv = i32::from(mv_row).abs() % 8 != 0 || i32::from(mv_col).abs() % 8 != 0;
        let is_uv_subpel_mv =
            i32::from(mv_row).abs() % 16 != 0 || i32::from(mv_col).abs() % 16 != 0;
        if use_svc != 0 || is_scaled || is_y_subpel_mv || is_uv_subpel_mv {
            if use_svc == 0 && !is_scaled && !is_y_subpel_mv {
                c_assert!(
                    is_uv_subpel_mv,
                    c"is_uv_subpel_mv == 1",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    2884,
                    c"direct_partition_merging"
                );
                Some(1)
            } else {
                Some(0)
            }
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_partition_search_state(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        mi_rows: i32,
        mi_cols: i32,
        min_partition_size: BLOCK_SIZE,
        pl_ctx_idx: i32,
        ss_x: i32,
        ss_y: i32,
        enable_rect_partitions: bool,
        intra_part_info: *mut PartitionSearchInfo,
        partition_cost: *mut i32,
    ) -> PartitionSearchState {
        let mi_step = i32::from(mi_size_wide[bsize as usize]) / 2;
        let mi_row_edge = mi_row + mi_step;
        let mi_col_edge = mi_col + mi_step;
        let subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        let bsize_at_least_8x8 = i32::from(bsize >= BLOCK_8X8);
        let has_rows = i32::from(mi_row_edge < mi_rows);
        let has_cols = i32::from(mi_col_edge < mi_cols);
        let blk_params = PartitionBlkParams {
            mi_step,
            mi_row,
            mi_col,
            mi_row_edge,
            mi_col_edge,
            width: i32::from(block_size_wide[bsize as usize]),
            min_partition_size_1d: i32::from(block_size_wide[min_partition_size as usize]),
            bsize_at_least_8x8,
            has_rows,
            has_cols,
            bsize,
            subsize,
            split_bsize2: subsize,
        };
        let do_rectangular_split = i32::from(enable_rect_partitions && bsize_at_least_8x8 != 0);
        let horz_allowed = i32::from(
            do_rectangular_split != 0
                && has_cols != 0
                && get_plane_block_size(
                    get_partition_subsize(bsize, PARTITION_HORZ as PARTITION_TYPE),
                    ss_x,
                    ss_y,
                ) != BLOCK_INVALID,
        );
        let vert_allowed = i32::from(
            do_rectangular_split != 0
                && has_rows != 0
                && get_plane_block_size(
                    get_partition_subsize(bsize, PARTITION_VERT as PARTITION_TYPE),
                    ss_x,
                    ss_y,
                ) != BLOCK_INVALID,
        );
        PartitionSearchState {
            intra_part_info,
            part_blk_params: blk_params,
            split_part_rect_win: [RD_RECT_PART_WIN_INFO {
                rect_part_win: [1, 1],
            }; 4],
            this_rdc: init_rd_stats(),
            sum_rdc: RD_STATS {
                rate: 0,
                zero_rate: 0,
                dist: 0,
                rdcost: 0,
                sse: 0,
                skip_txfm: 0,
            },
            tmp_partition_cost: [0; 4],
            partition_cost,
            none_rd: 0,
            split_rd: [0; 4],
            rect_part_rd: [[0; 2]; 2],
            is_split_ctx_is_ready: [0; 2],
            is_rect_ctx_is_ready: [0; 2],
            terminate_partition_search: 0,
            partition_none_allowed: i32::from(blk_has_rows_and_cols(&blk_params)),
            partition_rect_allowed: [horz_allowed, vert_allowed],
            do_rectangular_split,
            do_square_split: bsize_at_least_8x8,
            prune_rect_part: [0; 2],
            ss_x,
            ss_y,
            pl_ctx_idx,
            found_best_partition: false,
        }
    }

    #[inline]
    pub(super) fn reset_part_limitations(
        enable_rect_partitions: bool,
        state: &mut PartitionSearchState,
    ) {
        let blk = state.part_blk_params;
        let rect_allowed = blk.bsize_at_least_8x8 != 0
            && enable_rect_partitions
            && blk.width > blk.min_partition_size_1d;
        state.do_square_split =
            i32::from(blk.bsize_at_least_8x8 != 0 && blk.width > blk.min_partition_size_1d);
        state.partition_none_allowed =
            i32::from(blk_has_rows_and_cols(&blk) && blk.width >= blk.min_partition_size_1d);
        state.partition_rect_allowed[HORZ as usize] = i32::from(
            blk.has_cols != 0
                && rect_allowed
                && get_plane_block_size(
                    get_partition_subsize(blk.bsize, PARTITION_HORZ as PARTITION_TYPE),
                    state.ss_x,
                    state.ss_y,
                ) != BLOCK_INVALID,
        );
        state.partition_rect_allowed[VERT as usize] = i32::from(
            blk.has_rows != 0
                && rect_allowed
                && get_plane_block_size(
                    get_partition_subsize(blk.bsize, PARTITION_VERT as PARTITION_TYPE),
                    state.ss_x,
                    state.ss_y,
                ) != BLOCK_INVALID,
        );
        state.terminate_partition_search = 0;
    }

    #[inline]
    pub(super) fn rect_partition_mi_positions(blk: &PartitionBlkParams) -> [[[i32; 2]; 2]; 2] {
        [
            [[blk.mi_row, blk.mi_col], [blk.mi_row_edge, blk.mi_col]],
            [[blk.mi_row, blk.mi_col], [blk.mi_row, blk.mi_col_edge]],
        ]
    }

    #[inline]
    pub(super) fn ctx_ready_for_reuse(palette_size: [u8; 2], uv_mode: UV_PREDICTION_MODE) -> bool {
        palette_size[PLANE_TYPE_Y as usize] == 0
            && palette_size[PLANE_TYPE_UV as usize] == 0
            && u32::from(uv_mode) != UV_CFL_PRED
    }

    #[inline]
    pub(super) fn ab_ctx_ready_matrix(
        is_split_ready: [i32; 2],
        is_rect_ready: [i32; 2],
    ) -> [[i32; 2]; 4] {
        [
            [is_split_ready[0], is_split_ready[1]],
            [is_rect_ready[HORZ as usize], 0],
            [is_split_ready[0], 0],
            [is_rect_ready[VERT as usize], 0],
        ]
    }

    #[inline]
    pub(super) fn ab_subsizes(bsize: BLOCK_SIZE, split_bsize2: BLOCK_SIZE) -> [[BLOCK_SIZE; 3]; 4] {
        [
            [
                split_bsize2,
                split_bsize2,
                get_partition_subsize(bsize, PARTITION_HORZ_A as PARTITION_TYPE),
            ],
            [
                get_partition_subsize(bsize, PARTITION_HORZ_B as PARTITION_TYPE),
                split_bsize2,
                split_bsize2,
            ],
            [
                split_bsize2,
                split_bsize2,
                get_partition_subsize(bsize, PARTITION_VERT_A as PARTITION_TYPE),
            ],
            [
                get_partition_subsize(bsize, PARTITION_VERT_B as PARTITION_TYPE),
                split_bsize2,
                split_bsize2,
            ],
        ]
    }

    #[inline]
    pub(super) fn ab_mi_positions(blk: &PartitionBlkParams) -> [[[i32; 2]; 3]; 4] {
        [
            [
                [blk.mi_row, blk.mi_col],
                [blk.mi_row, blk.mi_col_edge],
                [blk.mi_row_edge, blk.mi_col],
            ],
            [
                [blk.mi_row, blk.mi_col],
                [blk.mi_row_edge, blk.mi_col],
                [blk.mi_row_edge, blk.mi_col_edge],
            ],
            [
                [blk.mi_row, blk.mi_col],
                [blk.mi_row_edge, blk.mi_col],
                [blk.mi_row, blk.mi_col_edge],
            ],
            [
                [blk.mi_row, blk.mi_col],
                [blk.mi_row, blk.mi_col_edge],
                [blk.mi_row_edge, blk.mi_col_edge],
            ],
        ]
    }

    #[inline]
    pub(super) fn mi_pos_partition4(inc_step: [i32; 2], mi_row: i32, mi_col: i32) -> [[i32; 2]; 4] {
        let mut mi_pos = [[0i32; 2]; 4];
        for (i, pos) in mi_pos.iter_mut().enumerate() {
            let idx = i as i32;
            pos[0] = mi_row + idx * inc_step[HORZ4 as usize];
            pos[1] = mi_col + idx * inc_step[VERT4 as usize];
        }
        mi_pos
    }

    #[inline]
    pub(super) fn prune_ext_part_none_skippable(
        none_skippable: Option<i32>,
        must_find_valid_partition: i32,
        skip_non_sq_part_based_on_none: i32,
        bsize: BLOCK_SIZE,
    ) -> bool {
        if skip_non_sq_part_based_on_none >= 1 {
            if let Some(skippable) = none_skippable {
                return skippable != 0 && must_find_valid_partition == 0 && bsize >= BLOCK_16X16;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn allow_ab_partition_search(
        do_rectangular_split: i32,
        blk_params: &PartitionBlkParams,
        ext_partition_eval_thresh: BLOCK_SIZE,
        ext_part_eval_based_on_cur_best: i32,
        curr_best_part: PARTITION_TYPE,
        must_find_valid_partition: i32,
        prune_ext_part_state: bool,
        best_rdcost: i64,
    ) -> bool {
        let bsize = blk_params.bsize;
        if best_rdcost == i64::MAX {
            return true;
        }
        let mut ab_bsize_thresh = ext_partition_eval_thresh;
        if ext_part_eval_based_on_cur_best != 0
            && must_find_valid_partition == 0
            && u32::from(curr_best_part) != PARTITION_HORZ
            && u32::from(curr_best_part) != PARTITION_VERT
        {
            ab_bsize_thresh = BLOCK_128X128;
        }
        c_assert!(
            ab_bsize_thresh >= BLOCK_8X8,
            c"ab_bsize_thresh >= BLOCK_8X8",
            c"upstream/aom/av1/encoder/partition_search.c",
            4022,
            c"allow_ab_partition_search"
        );
        do_rectangular_split != 0
            && bsize > ab_bsize_thresh
            && blk_has_rows_and_cols(blk_params)
            && !prune_ext_part_state
    }

    pub(super) fn prune_4_partition_using_split_info(
        qindex: i32,
        prune_ext_part_using_split_info: i32,
        split_part_rect_win: &[RD_RECT_PART_WIN_INFO; 4],
        part4_search_allowed: &mut [i32; 2],
    ) {
        if prune_ext_part_using_split_info == 0 {
            return;
        }
        let num_win_thresh = (3 * (255 - qindex) / 255 + 1).min(3);
        const CUR_PART: [usize; 2] = [HORZ4 as usize, VERT4 as usize];
        for i in 0..NUM_RECT_PARTS as usize {
            if part4_search_allowed[CUR_PART[i]] != 0 {
                let mut wins = 0i32;
                for child in split_part_rect_win {
                    wins += i32::from(child.rect_part_win[i] != 0);
                }
                if wins < num_win_thresh {
                    part4_search_allowed[CUR_PART[i]] = 0;
                }
            }
        }
    }

    #[inline]
    pub(super) fn prune_part4_from_sms_sse(
        part_cost_h4: i32,
        part_cost_v4: i32,
        rdmult: i32,
        part4_h_sse_sum: i64,
        part4_v_sse_sum: i64,
        part4_search_allowed: &mut [i32; 2],
    ) {
        let part4_h_rd = rdcost(rdmult, part_cost_h4, part4_h_sse_sum);
        let part4_v_rd = rdcost(rdmult, part_cost_v4, part4_v_sse_sum);
        if part4_h_rd > part4_v_rd {
            part4_search_allowed[HORZ4 as usize] = 0;
        }
        if part4_v_rd > part4_h_rd {
            part4_search_allowed[VERT4 as usize] = 0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_initial_part4_allowed(
        blk_params: &PartitionBlkParams,
        do_rectangular_split: i32,
        partition_rect_allowed: [i32; 2],
        ss_x: i32,
        ss_y: i32,
        enable_1to4_partitions: bool,
        ext_partition_eval_thresh: BLOCK_SIZE,
        ext_part_eval_based_on_cur_best: i32,
        prune_part4_search: i32,
        prune_ext_partition_types_search_level: i32,
        must_find_valid_partition: i32,
        pc_partitioning: PARTITION_TYPE,
        prune_ext_part_state: bool,
        part4_search_allowed: &mut [i32; 2],
    ) -> Option<bool> {
        let bsize = blk_params.bsize;
        let mut part4_bsize_thresh = ext_partition_eval_thresh;
        if ext_part_eval_based_on_cur_best != 0
            && must_find_valid_partition == 0
            && u32::from(pc_partitioning) == PARTITION_NONE
        {
            part4_bsize_thresh = BLOCK_128X128;
        }
        c_assert!(
            part4_bsize_thresh >= BLOCK_8X8,
            c"part4_bsize_thresh >= BLOCK_8X8",
            c"upstream/aom/av1/encoder/partition_search.c",
            4155,
            c"prune_4_way_partition_search"
        );
        let mut partition4_allowed = do_rectangular_split != 0
            && bsize > part4_bsize_thresh
            && blk_has_rows_and_cols(blk_params)
            && !prune_ext_part_state;
        if blk_params.width < (blk_params.min_partition_size_1d << prune_part4_search) {
            *part4_search_allowed = [0, 0];
            return None;
        }
        const CUR_PART: [PARTITION_TYPE; 2] = [
            PARTITION_HORZ_4 as PARTITION_TYPE,
            PARTITION_VERT_4 as PARTITION_TYPE,
        ];
        partition4_allowed = partition4_allowed && enable_1to4_partitions && bsize != BLOCK_128X128;
        for i in 0..NUM_PART4_TYPES as usize {
            part4_search_allowed[i] = i32::from(
                partition4_allowed
                    && partition_rect_allowed[i] != 0
                    && get_plane_block_size(get_partition_subsize(bsize, CUR_PART[i]), ss_x, ss_y)
                        != BLOCK_INVALID,
            );
        }
        if prune_ext_partition_types_search_level == 2 {
            let p = u32::from(pc_partitioning);
            part4_search_allowed[HORZ4 as usize] &= i32::from(matches!(
                p,
                PARTITION_HORZ
                    | PARTITION_HORZ_A
                    | PARTITION_HORZ_B
                    | PARTITION_SPLIT
                    | PARTITION_NONE
            ));
            part4_search_allowed[VERT4 as usize] &= i32::from(matches!(
                p,
                PARTITION_VERT
                    | PARTITION_VERT_A
                    | PARTITION_VERT_B
                    | PARTITION_SPLIT
                    | PARTITION_NONE
            ));
        }
        Some(partition4_allowed)
    }

    #[inline]
    pub(super) fn check_rd_breakout(
        bsize: BLOCK_SIZE,
        best_dist: i64,
        best_rate: i32,
        dist_thr_base: i64,
        rate_thr_base: i32,
    ) -> bool {
        let shift = 2 * (MAX_SB_SIZE_LOG2 - 2)
            - (i32::from(mi_size_wide_log2[bsize as usize])
                + i32::from(mi_size_high_log2[bsize as usize]));
        let dist_breakout_thr = dist_thr_base >> shift;
        let rate_breakout_thr = rate_thr_base * i32::from(num_pels_log2_lookup[bsize as usize]);
        best_dist < dist_breakout_thr && best_rate < rate_breakout_thr
    }

    #[inline]
    pub(super) fn is_neighbor_blk_larger_than_cur_blk(
        bsize: BLOCK_SIZE,
        left_bsize: Option<BLOCK_SIZE>,
        above_bsize: Option<BLOCK_SIZE>,
    ) -> bool {
        let cur_area =
            i32::from(block_size_high[bsize as usize]) * i32::from(block_size_wide[bsize as usize]);
        if let Some(lb) = left_bsize {
            if i32::from(block_size_high[lb as usize]) * i32::from(block_size_wide[lb as usize])
                > cur_area
            {
                return true;
            }
        }
        if let Some(ab) = above_bsize {
            if i32::from(block_size_high[ab as usize]) * i32::from(block_size_wide[ab as usize])
                > cur_area
            {
                return true;
            }
        }
        false
    }

    #[inline]
    pub(super) fn prune_rect_part_using_none_pred_mode(
        mode: PREDICTION_MODE,
        bsize: BLOCK_SIZE,
        left_bsize: Option<BLOCK_SIZE>,
        above_bsize: Option<BLOCK_SIZE>,
        prune_rect_part: &mut [i32; 2],
    ) {
        match u32::from(mode) {
            DC_PRED | SMOOTH_PRED => {
                if is_neighbor_blk_larger_than_cur_blk(bsize, left_bsize, above_bsize) {
                    prune_rect_part[HORZ as usize] = 1;
                    prune_rect_part[VERT as usize] = 1;
                }
            }
            D67_PRED | V_PRED | D113_PRED => {
                prune_rect_part[HORZ as usize] = 1;
            }
            D157_PRED | H_PRED | D203_PRED => {
                prune_rect_part[VERT as usize] = 1;
            }
            _ => {}
        }
    }

    #[inline]
    pub(super) fn get_split_partition_penalty(
        bsize: BLOCK_SIZE,
        split_partition_penalty_level: i32,
    ) -> f64 {
        if split_partition_penalty_level == 0 {
            return 1.00f64;
        }
        const PENALTY_FACTORS: [[f64; 5]; 2] = [
            [1.080f64, 1.040f64, 1.020f64, 1.010f64, 1.000f64],
            [1.100f64, 1.075f64, 1.050f64, 1.025f64, 1.000f64],
        ];
        let sqr_bsize_idx = get_sqr_bsize_idx(bsize);
        c_assert!(
            sqr_bsize_idx > 0 && sqr_bsize_idx < 6,
            c"sqr_bsize_idx > 0 && sqr_bsize_idx < SQR_BLOCK_SIZES",
            c"upstream/aom/av1/encoder/partition_search.c",
            4516,
            c"get_split_partition_penalty"
        );
        PENALTY_FACTORS[(split_partition_penalty_level - 1) as usize][(sqr_bsize_idx - 1) as usize]
    }

    #[inline]
    pub(super) fn should_do_dry_run_encode_for_current_block(
        sb_size: BLOCK_SIZE,
        max_partition_size: BLOCK_SIZE,
        curr_block_index: i32,
        bsize: BLOCK_SIZE,
    ) -> bool {
        if bsize > max_partition_size {
            return false;
        }
        if curr_block_index != 3 {
            return true;
        }
        let sub_sb_size = get_partition_subsize(sb_size, PARTITION_SPLIT as PARTITION_TYPE);
        bsize == max_partition_size && sub_sb_size != max_partition_size
    }

    #[inline]
    pub(super) fn log_sub_block_var_bounds(
        bs: BLOCK_SIZE,
        mb_to_right_edge: i32,
        mb_to_bottom_edge: i32,
    ) -> (i32, i32) {
        let right_overflow = if mb_to_right_edge < 0 {
            -mb_to_right_edge >> 3
        } else {
            0
        };
        let bottom_overflow = if mb_to_bottom_edge < 0 {
            -mb_to_bottom_edge >> 3
        } else {
            0
        };
        let bw = MI_SIZE * i32::from(mi_size_wide[bs as usize]) - right_overflow;
        let bh = MI_SIZE * i32::from(mi_size_high[bs as usize]) - bottom_overflow;
        (bw, bh)
    }

    #[inline]
    pub(super) fn finalize_log_sub_block_var(min_var_4x4: f64, max_var_4x4: f64) -> (f64, f64) {
        (
            (min_var_4x4 / 16.0f64).ln_1p(),
            (max_var_4x4 / 16.0f64).ln_1p(),
        )
    }

    #[inline]
    pub(super) fn allintra_sb_rdmult_modifier(var_min: f64, var_max: f64) -> i32 {
        let mut modifier = 128i32;
        if var_min < 2.0f64 && var_max > 4.0f64 {
            if var_max - var_min > 8.0f64 {
                modifier -= 48;
            } else {
                modifier -= ((var_max - var_min) * 6.0f64) as i32;
            }
        }
        modifier
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) fn apply_allintra_var_pruning(
        bsize_at_least_16x16: bool,
        prune_rect_var_dev: bool,
        var_min: f64,
        var_max: f64,
        state: &mut PartitionSearchState,
    ) {
        if bsize_at_least_16x16 && var_min < 0.272f64 && var_max - var_min > 3.0f64 {
            state.partition_none_allowed = 0;
            state.terminate_partition_search = 0;
            state.do_square_split = 1;
        } else if prune_rect_var_dev && var_max - var_min < 3.0f64 {
            state.do_rectangular_split = 0;
        }
    }

    #[inline]
    pub(super) fn apply_less_rectangular_check(
        less_rect_level: i32,
        idx: i32,
        none_rd: i64,
        sum_rdcost: i64,
        do_rectangular_split: &mut i32,
    ) {
        if less_rect_level > 0 && (less_rect_level == 2 || idx <= 2) {
            let partition_none_valid = none_rd > 0;
            let partition_none_better = none_rd < sum_rdcost;
            *do_rectangular_split &= i32::from(!(partition_none_valid && partition_none_better));
        }
    }

    #[inline]
    pub(super) fn should_skip_non_sq_part_based_on_none(
        skip_non_sq_level: i32,
        qindex: i32,
        none_mode: PREDICTION_MODE,
        none_skippable: i32,
        must_find_valid_partition: i32,
        bsize: BLOCK_SIZE,
        is_inter_mode_flag: bool,
        has_newmv: bool,
    ) -> bool {
        skip_non_sq_level >= 2
            && qindex <= 200
            && is_inter_mode_flag
            && !has_newmv
            && none_skippable != 0
            && must_find_valid_partition == 0
            && bsize >= BLOCK_16X16
            && u32::from(none_mode) < MB_MODE_COUNT
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum SbSlot {
        None,
        Horz(usize),
        Vert(usize),
        Split(usize),
        HorzA(usize),
        HorzB(usize),
        VertA(usize),
        VertB(usize),
        Horz4(usize),
        Vert4(usize),
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct SbStep {
        pub(super) mi_row: i32,
        pub(super) mi_col: i32,
        pub(super) bsize: BLOCK_SIZE,
        pub(super) slot: SbSlot,
    }

    pub(super) fn plan_encode_sb(
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        partition: PARTITION_TYPE,
        subsize: BLOCK_SIZE,
        mi_rows: i32,
        mi_cols: i32,
    ) -> ([SbStep; 4], usize) {
        let dummy = SbStep {
            mi_row: 0,
            mi_col: 0,
            bsize: BLOCK_4X4,
            slot: SbSlot::None,
        };
        let mut steps = [dummy; 4];
        let mut len = 0usize;
        let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
        let quarter_step = i32::from(mi_size_wide[bsize as usize]) / 4;
        let bsize2 = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        let mut push = |r: i32, c: i32, sz: BLOCK_SIZE, slot: SbSlot| {
            steps[len] = SbStep {
                mi_row: r,
                mi_col: c,
                bsize: sz,
                slot,
            };
            len += 1;
        };
        match u32::from(partition) {
            PARTITION_NONE => push(mi_row, mi_col, subsize, SbSlot::None),
            PARTITION_VERT => {
                push(mi_row, mi_col, subsize, SbSlot::Vert(0));
                if mi_col + hbs < mi_cols {
                    push(mi_row, mi_col + hbs, subsize, SbSlot::Vert(1));
                }
            }
            PARTITION_HORZ => {
                push(mi_row, mi_col, subsize, SbSlot::Horz(0));
                if mi_row + hbs < mi_rows {
                    push(mi_row + hbs, mi_col, subsize, SbSlot::Horz(1));
                }
            }
            PARTITION_SPLIT => {
                push(mi_row, mi_col, subsize, SbSlot::Split(0));
                push(mi_row, mi_col + hbs, subsize, SbSlot::Split(1));
                push(mi_row + hbs, mi_col, subsize, SbSlot::Split(2));
                push(mi_row + hbs, mi_col + hbs, subsize, SbSlot::Split(3));
            }
            PARTITION_HORZ_A => {
                push(mi_row, mi_col, bsize2, SbSlot::HorzA(0));
                push(mi_row, mi_col + hbs, bsize2, SbSlot::HorzA(1));
                push(mi_row + hbs, mi_col, subsize, SbSlot::HorzA(2));
            }
            PARTITION_HORZ_B => {
                push(mi_row, mi_col, subsize, SbSlot::HorzB(0));
                push(mi_row + hbs, mi_col, bsize2, SbSlot::HorzB(1));
                push(mi_row + hbs, mi_col + hbs, bsize2, SbSlot::HorzB(2));
            }
            PARTITION_VERT_A => {
                push(mi_row, mi_col, bsize2, SbSlot::VertA(0));
                push(mi_row + hbs, mi_col, bsize2, SbSlot::VertA(1));
                push(mi_row, mi_col + hbs, subsize, SbSlot::VertA(2));
            }
            PARTITION_VERT_B => {
                push(mi_row, mi_col, subsize, SbSlot::VertB(0));
                push(mi_row, mi_col + hbs, bsize2, SbSlot::VertB(1));
                push(mi_row + hbs, mi_col + hbs, bsize2, SbSlot::VertB(2));
            }
            PARTITION_HORZ_4 => {
                for i in 0..SUB_PARTITIONS_PART4 {
                    let r = mi_row + i * quarter_step;
                    if i > 0 && r >= mi_rows {
                        break;
                    }
                    push(r, mi_col, subsize, SbSlot::Horz4(i as usize));
                }
            }
            PARTITION_VERT_4 => {
                for i in 0..SUB_PARTITIONS_PART4 {
                    let c = mi_col + i * quarter_step;
                    if i > 0 && c >= mi_cols {
                        break;
                    }
                    push(mi_row, c, subsize, SbSlot::Vert4(i as usize));
                }
            }
            _ => {
                c_assert!(
                    false,
                    c"0 && \"Invalid partition type.\"",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    1711,
                    c"encode_sb"
                );
            }
        }
        (steps, len)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum RefCdfKind {
        CompRefType,
        UniCompRefP,
        UniCompRefP1,
        UniCompRefP2,
        CompRefP,
        CompRefP1,
        CompRefP2,
        CompBwdRefP,
        CompBwdRefP1,
        SingleRefP1,
        SingleRefP2,
        SingleRefP3,
        SingleRefP4,
        SingleRefP5,
        SingleRefP6,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct RefCdfUpdate {
        pub(super) kind: RefCdfKind,
        pub(super) sym: i8,
        pub(super) nsymbs: i32,
    }

    pub(super) fn plan_ref_frame_cdf_updates(
        second_ref: bool,
        uni_comp: bool,
        ref0: i32,
        ref1: i32,
    ) -> ([RefCdfUpdate; 5], usize) {
        let dummy = RefCdfUpdate {
            kind: RefCdfKind::SingleRefP1,
            sym: 0,
            nsymbs: 2,
        };
        let mut out = [dummy; 5];
        let mut len = 0usize;
        let mut push = |kind: RefCdfKind, sym: i8, nsymbs: i32| {
            out[len] = RefCdfUpdate { kind, sym, nsymbs };
            len += 1;
        };
        if second_ref {
            let comp_ref_type = if uni_comp {
                UNIDIR_COMP_REFERENCE
            } else {
                BIDIR_COMP_REFERENCE
            };
            push(
                RefCdfKind::CompRefType,
                comp_ref_type as i8,
                COMP_REFERENCE_TYPES as i32,
            );
            if uni_comp {
                let bit = i8::from(ref0 == BWDREF_FRAME);
                push(RefCdfKind::UniCompRefP, bit, 2);
                if bit == 0 {
                    let bit1 = i8::from(ref1 == LAST3_FRAME || ref1 == GOLDEN_FRAME);
                    push(RefCdfKind::UniCompRefP1, bit1, 2);
                    if bit1 != 0 {
                        push(RefCdfKind::UniCompRefP2, i8::from(ref1 == GOLDEN_FRAME), 2);
                    }
                }
            } else {
                let bit = i8::from(ref0 == GOLDEN_FRAME || ref0 == LAST3_FRAME);
                push(RefCdfKind::CompRefP, bit, 2);
                if bit == 0 {
                    push(RefCdfKind::CompRefP1, i8::from(ref0 == LAST2_FRAME), 2);
                } else {
                    push(RefCdfKind::CompRefP2, i8::from(ref0 == GOLDEN_FRAME), 2);
                }
                push(RefCdfKind::CompBwdRefP, i8::from(ref1 == ALTREF_FRAME), 2);
                if ref1 != ALTREF_FRAME {
                    push(RefCdfKind::CompBwdRefP1, i8::from(ref1 == ALTREF2_FRAME), 2);
                }
            }
        } else {
            let bit = i8::from(ref0 >= BWDREF_FRAME);
            push(RefCdfKind::SingleRefP1, bit, 2);
            if bit != 0 {
                c_assert!(
                    ref0 <= ALTREF_FRAME,
                    c"ref0 <= ALTREF_FRAME",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    1180,
                    c"update_stats"
                );
                push(RefCdfKind::SingleRefP2, i8::from(ref0 == ALTREF_FRAME), 2);
                if ref0 != ALTREF_FRAME {
                    push(RefCdfKind::SingleRefP6, i8::from(ref0 == ALTREF2_FRAME), 2);
                }
            } else {
                let bit1 = i8::from(ref0 != LAST2_FRAME && ref0 != LAST_FRAME);
                push(RefCdfKind::SingleRefP3, bit1, 2);
                if bit1 == 0 {
                    push(RefCdfKind::SingleRefP4, i8::from(ref0 != LAST_FRAME), 2);
                } else {
                    push(RefCdfKind::SingleRefP5, i8::from(ref0 != LAST3_FRAME), 2);
                }
            }
        }
        (out, len)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct DrlUpdate {
        pub(super) weight_idx: i32,
        pub(super) sym: i8,
    }

    pub(super) fn plan_drl_cdf_updates(
        new_mv: bool,
        has_nearmv: bool,
        ref_mv_idx: i32,
        ref_mv_count: i32,
    ) -> ([DrlUpdate; 4], usize) {
        let mut out = [DrlUpdate {
            weight_idx: 0,
            sym: 0,
        }; 4];
        let mut len = 0usize;
        if new_mv {
            for idx in 0..2i32 {
                if ref_mv_count > idx + 1 {
                    out[len] = DrlUpdate {
                        weight_idx: idx,
                        sym: i8::from(ref_mv_idx != idx),
                    };
                    len += 1;
                    if ref_mv_idx == idx {
                        break;
                    }
                }
            }
        }
        if has_nearmv {
            for idx in 1..3i32 {
                if ref_mv_count > idx + 1 {
                    out[len] = DrlUpdate {
                        weight_idx: idx,
                        sym: i8::from(ref_mv_idx != idx - 1),
                    };
                    len += 1;
                    if ref_mv_idx == idx - 1 {
                        break;
                    }
                }
            }
        }
        (out, len)
    }

    pub(super) fn plan_mv_stat_refs(mode: PREDICTION_MODE, second_ref: bool) -> ([i32; 2], usize) {
        let m = u32::from(mode);
        if m == NEWMV || m == NEW_NEWMV {
            if second_ref {
                ([0, 1], 2)
            } else {
                ([0, 0], 1)
            }
        } else if m == NEAREST_NEWMV || m == NEAR_NEWMV {
            ([1, 0], 1)
        } else if m == NEW_NEARESTMV || m == NEW_NEARMV {
            ([0, 0], 1)
        } else {
            ([0, 0], 0)
        }
    }
}

// SAFETY: caller guarantees `cm` and `xd` are valid and
// `(*cm).above_contexts.txfm[tile_row]` has room at offset `mi_col`.
#[inline]
unsafe fn set_txfm_context_ptrs(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    tile_row: i32,
    mi_row: i32,
    mi_col: i32,
) {
    (*xd).above_txfm_context = (*cm)
        .above_contexts
        .txfm
        .offset(tile_row as isize)
        .read()
        .offset(mi_col as isize);
    (*xd).left_txfm_context = (*xd)
        .left_txfm_context_buffer
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);
}

// SAFETY: caller guarantees `cpi`, `td`, and `xd` are valid, and `slot` points
// to a writable `*mut PICK_MODE_CONTEXT` field.
#[inline]
unsafe fn ensure_pmc(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    xd: *const MACROBLOCKD,
    slot: *mut *mut PICK_MODE_CONTEXT,
    bsize: BLOCK_SIZE,
    reset_if_present: bool,
) -> *mut PICK_MODE_CONTEXT {
    let cur = slot.read();
    if cur.is_null() {
        let pmc = av1_alloc_pmc(cpi, bsize, &raw mut (*td).shared_coeff_buf);
        slot.write(pmc);
        if pmc.is_null() {
            aom_internal_error(
                (*xd).error_info,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
            );
        }
        pmc
    } else {
        if reset_if_present {
            av1_reset_pmc(cur);
        }
        cur
    }
}

// SAFETY: caller guarantees `xd` and `pc_tree` are valid.
#[inline]
unsafe fn ensure_pc_tree_splits(
    xd: *const MACROBLOCKD,
    pc_tree: *mut PC_TREE,
    subsize: BLOCK_SIZE,
    reuse_existing: bool,
) {
    for i in 0..SUB_PARTITIONS_SPLIT {
        let idx = i as usize;
        if !reuse_existing || (*pc_tree).split[idx].is_null() {
            let child = av1_alloc_pc_tree_node(subsize);
            (*pc_tree).split[idx] = child;
            if child.is_null() {
                aom_internal_error(
                    (*xd).error_info,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate PC_TREE".as_ptr(),
                );
            }
        }
        (*(*pc_tree).split[idx]).index = i;
    }
}

// SAFETY: caller guarantees `x`, `xd`, and `ctx` are valid for `num_planes`
// planes and `bsize`.
#[inline]
unsafe fn attach_ctx_plane_buffers(
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    ctx: *const PICK_MODE_CONTEXT,
    bsize: BLOCK_SIZE,
    num_planes: usize,
) {
    (*xd).tx_type_map = (*x).txfm_search_info.tx_type_map_.as_mut_ptr();
    (*xd).tx_type_map_stride = i32::from(mi_size_wide[bsize as usize]);
    for i in 0..num_planes {
        (*x).plane[i].coeff = (*ctx).coeff[i];
        (*x).plane[i].qcoeff = (*ctx).qcoeff[i];
        (*x).plane[i].dqcoeff = (*ctx).dqcoeff[i];
        (*x).plane[i].eobs = (*ctx).eobs[i];
        (*x).plane[i].txb_entropy_ctx = (*ctx).txb_entropy_ctx[i];
    }
    for i in 0..2 {
        (*xd).plane[i].color_index_map = (*ctx).color_index_map[i];
    }
}

// SAFETY: caller guarantees `xd` and `mbmi` are valid and `(*xd).tile_ctx`
// points to an exclusively owned `FRAME_CONTEXT` for the current tile thread.
#[inline]
unsafe fn update_filter_type_cdf(
    xd: *const MACROBLOCKD,
    mbmi: *const MB_MODE_INFO,
    dual_filter: i32,
) {
    for dir in 0..2 {
        if dir != 0 && dual_filter == 0 {
            break;
        }
        let ctx = av1_get_pred_context_switchable_interp(xd, dir) as usize;
        let filter = av1_extract_interp_filter((*mbmi).interp_filters, dir);
        update_cdf(
            (*(*xd).tile_ctx).switchable_interp_cdf[ctx].as_mut_ptr(),
            filter as i8,
            SWITCHABLE_FILTERS as i32,
        );
    }
}

// SAFETY: caller guarantees `cb_offset` points to at least 2 writable
// (possibly uninitialized) `u16` elements (`PLANE_TYPE_Y`, `PLANE_TYPE_UV`).
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_cb_offsets(
    cb_offset: *mut u16,
    cb_offset_y: u16,
    cb_offset_uv: u16,
) {
    cb_offset.add(PLANE_TYPE_Y as usize).write(cb_offset_y);
    cb_offset.add(PLANE_TYPE_UV as usize).write(cb_offset_uv);
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK` with initialized
// `cb_offset` and `e_mbd.is_chroma_ref`.
#[inline]
unsafe fn update_cb_offsets(
    x: *mut MACROBLOCK,
    bsize: BLOCK_SIZE,
    subsampling_x: i32,
    subsampling_y: i32,
) {
    let mut cb_offset = (*x).cb_offset;
    core::advance_cb_offsets(
        &mut cb_offset,
        bsize,
        (*x).e_mbd.is_chroma_ref,
        subsampling_x,
        subsampling_y,
    );
    (*x).cb_offset = cb_offset;
}

// SAFETY: caller guarantees `x`, `xd`, `(*xd).mi[0]`, `(*xd).tile_ctx`, and
// `(*xd).above_txfm_context`/`left_txfm_context` are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn update_txfm_count(
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    counts: *mut FRAME_COUNTS,
    tx_size: TX_SIZE,
    depth: i32,
    blk_row: i32,
    blk_col: i32,
    allow_update_cdf: u8,
) {
    let mbmi = (*xd).mi.read();
    let bsize = (*mbmi).bsize;
    let max_blocks_high = max_block_high(xd, bsize, 0);
    let max_blocks_wide = max_block_wide(xd, bsize, 0);
    let above_ctx = (*xd).above_txfm_context.offset(blk_col as isize);
    let left_ctx = (*xd).left_txfm_context.offset(blk_row as isize);
    let ctx = txfm_partition_context(above_ctx, left_ctx, bsize, tx_size) as usize;
    let txb_size_index = av1_get_txb_size_index(bsize, blk_row, blk_col) as usize;
    let plane_tx_size = (*mbmi).inter_tx_size[txb_size_index];
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    c_assert!(
        u32::from(tx_size) > TX_4X4,
        c"tx_size > TX_4X4",
        c"upstream/aom/av1/encoder/partition_search.c",
        229,
        c"update_txfm_count"
    );
    if depth == MAX_VARTX_DEPTH {
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(above_ctx, left_ctx, tx_size, tx_size);
        return;
    }
    if tx_size == plane_tx_size {
        if allow_update_cdf != 0 {
            update_cdf((*(*xd).tile_ctx).txfm_partition_cdf[ctx].as_mut_ptr(), 0, 2);
        }
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(above_ctx, left_ctx, tx_size, tx_size);
    } else {
        let sub_txs = sub_tx_size_map[tx_size as usize];
        let bsw = tx_size_wide_unit[sub_txs as usize];
        let bsh = tx_size_high_unit[sub_txs as usize];
        if allow_update_cdf != 0 {
            update_cdf((*(*xd).tile_ctx).txfm_partition_cdf[ctx].as_mut_ptr(), 1, 2);
        }
        (*x).txfm_search_info.txb_split_count =
            (*x).txfm_search_info.txb_split_count.wrapping_add(1);
        if u32::from(sub_txs) == TX_4X4 {
            (*mbmi).inter_tx_size[txb_size_index] = TX_4X4 as TX_SIZE;
            (*mbmi).tx_size = TX_4X4 as TX_SIZE;
            txfm_partition_update(above_ctx, left_ctx, TX_4X4 as TX_SIZE, tx_size);
            return;
        }
        let mut row = 0;
        while row < tx_size_high_unit[tx_size as usize] {
            let mut col = 0;
            while col < tx_size_wide_unit[tx_size as usize] {
                update_txfm_count(
                    x,
                    xd,
                    counts,
                    sub_txs,
                    depth + 1,
                    blk_row + row,
                    blk_col + col,
                    allow_update_cdf,
                );
                col += bsw;
            }
            row += bsh;
        }
    }
}

// SAFETY: caller guarantees `cm` and `x` are valid, `(*cm).above_contexts.txfm`
// covers `(*xd).tile.tile_row` and `(*xd).mi_col..`, and `(*x).e_mbd` is valid.
unsafe fn tx_partition_count_update(
    cm: *const AV1_COMMON,
    x: *mut MACROBLOCK,
    plane_bsize: BLOCK_SIZE,
    td_counts: *mut FRAME_COUNTS,
    allow_update_cdf: u8,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi_width = i32::from(mi_size_wide[plane_bsize as usize]);
    let mi_height = i32::from(mi_size_high[plane_bsize as usize]);
    let max_tx_size = get_vartx_max_txsize(xd, plane_bsize, 0) as TX_SIZE;
    let bh = tx_size_high_unit[max_tx_size as usize];
    let bw = tx_size_wide_unit[max_tx_size as usize];
    set_txfm_context_ptrs(cm, xd, (*xd).tile.tile_row, (*xd).mi_row, (*xd).mi_col);
    let mut idy = 0;
    while idy < mi_height {
        let mut idx = 0;
        while idx < mi_width {
            update_txfm_count(x, xd, td_counts, max_tx_size, 0, idy, idx, allow_update_cdf);
            idx += bw;
        }
        idy += bh;
    }
}

// SAFETY: caller guarantees `xd`, `(*xd).mi[0]`, and `(*xd).above_txfm_context`
// / `left_txfm_context` are valid for the current block.
unsafe fn set_txfm_context(xd: *mut MACROBLOCKD, tx_size: TX_SIZE, blk_row: i32, blk_col: i32) {
    let mbmi = (*xd).mi.read();
    let bsize = (*mbmi).bsize;
    let max_blocks_high = max_block_high(xd, bsize, 0);
    let max_blocks_wide = max_block_wide(xd, bsize, 0);
    let txb_size_index = av1_get_txb_size_index(bsize, blk_row, blk_col) as usize;
    let plane_tx_size = (*mbmi).inter_tx_size[txb_size_index];
    if blk_row >= max_blocks_high || blk_col >= max_blocks_wide {
        return;
    }
    let above_ctx = (*xd).above_txfm_context.offset(blk_col as isize);
    let left_ctx = (*xd).left_txfm_context.offset(blk_row as isize);
    if tx_size == plane_tx_size {
        (*mbmi).tx_size = tx_size;
        txfm_partition_update(above_ctx, left_ctx, tx_size, tx_size);
    } else if u32::from(tx_size) == TX_8X8 {
        (*mbmi).inter_tx_size[txb_size_index] = TX_4X4 as TX_SIZE;
        (*mbmi).tx_size = TX_4X4 as TX_SIZE;
        txfm_partition_update(above_ctx, left_ctx, TX_4X4 as TX_SIZE, tx_size);
    } else {
        let sub_txs = sub_tx_size_map[tx_size as usize];
        let bsw = tx_size_wide_unit[sub_txs as usize];
        let bsh = tx_size_high_unit[sub_txs as usize];
        let row_end = tx_size_high_unit[tx_size as usize].min(max_blocks_high - blk_row);
        let col_end = tx_size_wide_unit[tx_size as usize].min(max_blocks_wide - blk_col);
        let mut row = 0;
        while row < row_end {
            let mut col = 0;
            while col < col_end {
                set_txfm_context(xd, sub_txs, blk_row + row, blk_col + col);
                col += bsw;
            }
            row += bsh;
        }
    }
}

// SAFETY: caller guarantees `cm` and `xd` are valid and
// `(*cm).above_contexts.txfm` covers `(*xd).tile.tile_row` and `(*xd).mi_col..`.
unsafe fn tx_partition_set_contexts(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane_bsize: BLOCK_SIZE,
) {
    let mi_width = i32::from(mi_size_wide[plane_bsize as usize]);
    let mi_height = i32::from(mi_size_high[plane_bsize as usize]);
    let max_tx_size = get_vartx_max_txsize(xd, plane_bsize, 0) as TX_SIZE;
    let bh = tx_size_high_unit[max_tx_size as usize];
    let bw = tx_size_wide_unit[max_tx_size as usize];
    set_txfm_context_ptrs(cm, xd, (*xd).tile.tile_row, (*xd).mi_row, (*xd).mi_col);
    let mut idy = 0;
    while idy < mi_height {
        let mut idx = 0;
        while idx < mi_width {
            set_txfm_context(xd, max_tx_size, idy, idx);
            idx += bw;
        }
        idy += bh;
    }
}

// SAFETY: caller guarantees `cpi` and `mi` are valid, and `(*cpi).consec_zero_mv`
// has exclusively owned entries for the 8x8 blocks covered by `(mi_row, mi_col,
// bsize)` within this tile thread (accessed strictly as per-row slices of width
// `xmis`).
unsafe fn update_zeromv_cnt(
    cpi: *const AV1_COMP,
    mi: *const MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    if i32::from((*mi).ref_frame[0]) != LAST_FRAME
        || is_inter_block(mi) == 0
        || i32::from((*mi).segment_id()) > CR_SEGMENT_ID_BOOST2
    {
        return;
    }
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let mv = (*mi).mv[0].as_mv;
    let (block_index, row_stride, xmis, ymis) = core::zeromv_block_bounds(
        mi_row,
        mi_col,
        bsize,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
    );
    if xmis == 0 || ymis == 0 {
        return;
    }
    let base = (*cpi).consec_zero_mv;
    for y in 0..ymis {
        let row = ::core::slice::from_raw_parts_mut(base.add(block_index + y * row_stride), xmis);
        core::update_zeromv_row(row, mv.row, mv.col);
    }
}

// SAFETY: caller guarantees `cpi`, `tile_data`, `td`, `t`, and (when
// `dry_run == DRY_RUN_COSTCOEFFS`) `rate` are valid for the current block, and
// `(*td).mb` has offsets configured via `av1_set_offsets*`.
unsafe fn encode_superblock(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    td: *mut ThreadData,
    t: *mut *mut TokenExtra,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    rate: *mut i32,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mi_4x4 = (*xd).mi;
    let mbmi = mi_4x4.read();
    let seg_id = (*mbmi).segment_id();
    let seg_skip = segfeature_active(
        &raw const (*cm).seg,
        seg_id,
        SEG_LVL_SKIP as SEG_LVL_FEATURES,
    ) != 0;
    let mis = (*cm).mi_params.mi_stride;
    let mi_width = i32::from(mi_size_wide[bsize as usize]);
    let mi_height = i32::from(mi_size_high[bsize as usize]);
    let is_inter = is_inter_block(mbmi) != 0;
    let txfm_params: *mut TxfmSearchParams = &raw mut (*x).txfm_search_params;
    set_tx_size_search_method(
        cm,
        &raw const (*cpi).winner_mode_params,
        txfm_params,
        (*cpi).sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch,
        1,
    );
    let mi_row = (*xd).mi_row;
    let mi_col = (*xd).mi_col;
    if !is_inter {
        (*xd).cfl.store_y = i32::from(store_cfl_required(cm, xd));
        for plane in 0..num_planes {
            av1_encode_intra_block_plane(
                cpi,
                x,
                bsize,
                plane,
                dry_run,
                (*cpi).optimize_seg_arr[seg_id as usize],
            );
        }
        if (*cm).seg.segid_preskip == 0
            && (*cm).seg.update_map != 0
            && (*cpi).enc_seg.has_lossless_segment
        {
            (*mbmi).skip_txfm = 0;
        }
        (*xd).cfl.store_y = 0;
        if av1_allow_palette(i32::from((*cm).features.allow_screen_content_tools), bsize) != 0 {
            if (*mbmi).palette_mode_info.palette_size[0] > 0 && u32::from(dry_run) == OUTPUT_ENABLED
            {
                (*x).palette_pixels += i32::from(block_size_wide[bsize as usize])
                    * i32::from(block_size_high[bsize as usize]);
            }
            for plane in 0..num_planes.min(2) {
                if (*mbmi).palette_mode_info.palette_size[plane as usize] > 0 {
                    if dry_run == 0 {
                        av1_tokenize_color_map(
                            x,
                            plane,
                            t,
                            bsize,
                            (*mbmi).tx_size,
                            PALETTE_MAP as COLOR_MAP_TYPE,
                            i32::from((*tile_data).allow_update_cdf),
                            (*td).counts,
                        );
                    } else if u32::from(dry_run) == DRY_RUN_COSTCOEFFS {
                        *rate += av1_cost_color_map(
                            x,
                            plane,
                            bsize,
                            (*mbmi).tx_size,
                            PALETTE_MAP as COLOR_MAP_TYPE,
                        );
                    }
                }
            }
        }
        av1_update_intra_mb_txb_context(cpi, td, dry_run, bsize, (*tile_data).allow_update_cdf);
    } else {
        let is_compound = has_second_ref(mbmi);
        set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
        for ref_idx in 0..(1 + is_compound) {
            let cfg = get_ref_frame_yv12_buf(cm, (*mbmi).ref_frame[ref_idx as usize]);
            c_assert!(
                is_intrabc_block(mbmi) != 0 || !cfg.is_null(),
                c"IMPLIES(!is_intrabc_block(mbmi), cfg)",
                c"upstream/aom/av1/encoder/partition_search.c",
                463,
                c"encode_superblock"
            );
            av1_setup_pre_planes(
                xd,
                ref_idx,
                cfg,
                mi_row,
                mi_col,
                (*xd).block_ref_scale_factors[ref_idx as usize],
                num_planes,
            );
        }
        let start_plane = i32::from(
            (*x).reuse_inter_pred
                && (*cpi).sf.rt_sf.nonrd_check_partition_split == 0
                && (*(*cm).seq_params).bit_depth == AOM_BITS_8,
        );
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            bsize,
            start_plane,
            num_planes - 1,
        );
        if u32::from((*mbmi).motion_mode) == OBMC_CAUSAL {
            c_assert!(
                (*cpi).oxcf.motion_mode_cfg.enable_obmc,
                c"cpi->oxcf.motion_mode_cfg.enable_obmc",
                c"upstream/aom/av1/encoder/partition_search.c",
                478,
                c"encode_superblock"
            );
            av1_build_obmc_inter_predictors_sb(cm, xd);
        }
        av1_encode_sb(cpi, x, bsize, dry_run);
        av1_tokenize_sb_vartx(cpi, td, dry_run, bsize, rate, (*tile_data).allow_update_cdf);
    }
    let is_lossless = (*xd).lossless[seg_id as usize] != 0;
    let tx_mode_search_type = (*txfm_params).tx_mode_search_type;
    if dry_run == 0 {
        if av1_allow_intrabc(cm) != 0 && is_intrabc_block(mbmi) != 0 {
            (*td).intrabc_used = 1;
        }
        if u32::from(tx_mode_search_type) == TX_MODE_SELECT
            && !is_lossless
            && (*mbmi).bsize > BLOCK_4X4
            && !(is_inter && ((*mbmi).skip_txfm != 0 || seg_skip))
        {
            if is_inter {
                tx_partition_count_update(
                    cm,
                    x,
                    bsize,
                    (*td).counts,
                    (*tile_data).allow_update_cdf,
                );
            } else {
                if (*mbmi).tx_size != max_txsize_rect_lookup[bsize as usize] {
                    (*x).txfm_search_info.txb_split_count =
                        (*x).txfm_search_info.txb_split_count.wrapping_add(1);
                }
                if block_signals_txsize(bsize) != 0 {
                    let tx_size_ctx = get_tx_size_context(xd) as usize;
                    let tx_size_cat = bsize_to_tx_size_cat(bsize) as usize;
                    let depth = tx_size_to_depth((*mbmi).tx_size, bsize);
                    let max_depths = bsize_to_max_depth(bsize);
                    if (*tile_data).allow_update_cdf != 0 {
                        update_cdf(
                            (*(*xd).tile_ctx).tx_size_cdf[tx_size_cat][tx_size_ctx].as_mut_ptr(),
                            depth as i8,
                            max_depths + 1,
                        );
                    }
                }
            }
            c_assert!(
                is_rect_tx((*mbmi).tx_size) == 0 || is_rect_tx_allowed(xd, mbmi) != 0,
                c"IMPLIES(is_rect_tx(mbmi->tx_size), is_rect_tx_allowed(xd, mbmi))",
                c"upstream/aom/av1/encoder/partition_search.c",
                532,
                c"encode_superblock"
            );
        } else {
            let intra_tx_size = core::resolve_block_tx_size(
                is_inter,
                is_lossless,
                bsize,
                (*mbmi).tx_size,
                tx_mode_search_type,
                false,
            );
            let (rows, cols) = core::encode_superblock_tx_bounds(
                (*cm).mi_params.mi_cols,
                (*cm).mi_params.mi_rows,
                mi_col,
                mi_row,
                mi_width,
                mi_height,
            );
            for j in 0..rows {
                for i in 0..cols {
                    (*mi_4x4.offset((mis * j + i) as isize).read()).tx_size = intra_tx_size;
                }
            }
            if intra_tx_size != max_txsize_rect_lookup[bsize as usize] {
                (*x).txfm_search_info.txb_split_count =
                    (*x).txfm_search_info.txb_split_count.wrapping_add(1);
            }
        }
    }
    if u32::from(tx_mode_search_type) == TX_MODE_SELECT
        && block_signals_txsize((*mbmi).bsize) != 0
        && is_inter
        && !((*mbmi).skip_txfm != 0 || seg_skip)
        && !is_lossless
    {
        if dry_run != 0 {
            tx_partition_set_contexts(cm, xd, bsize);
        }
    } else {
        let tx_size = core::resolve_block_tx_size(
            is_inter,
            is_lossless,
            bsize,
            (*mbmi).tx_size,
            tx_mode_search_type,
            true,
        );
        (*mbmi).tx_size = tx_size;
        set_txfm_ctxs(
            tx_size,
            i32::from((*xd).width),
            i32::from((*xd).height),
            i32::from(((*mbmi).skip_txfm != 0 || seg_skip) && is_inter_block(mbmi) != 0),
            xd,
        );
    }
    if is_inter_block(mbmi) != 0 && !(*xd).is_chroma_ref && is_cfl_allowed(xd) != 0 {
        cfl_store_block(xd, (*mbmi).bsize, (*mbmi).tx_size);
    }
    if dry_run == 0 {
        let use_svc = (*(*cpi).ppi).use_svc;
        let layer_is_key_frame = if use_svc != 0 {
            (*(*cpi)
                .svc
                .layer_context
                .offset((*cpi).svc.temporal_layer_id as isize))
            .is_key_frame
        } else {
            0
        };
        if core::should_update_zeromv_cnt(
            (*cpi).oxcf.pass,
            (*cpi).svc.temporal_layer_id,
            (*cpi).sf.rt_sf.use_temporal_noise_estimate,
            use_svc,
            layer_is_key_frame,
            (*cpi).svc.spatial_layer_id,
            (*cpi).svc.number_spatial_layers,
        ) {
            update_zeromv_cnt(cpi, mbmi, mi_row, mi_col, bsize);
        }
    }
}

// SAFETY: caller guarantees `cpi` and `x` are valid, and `mbmi` is non-null
// whenever `aq_mode != NO_AQ`.
unsafe fn setup_block_rdmult(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    aq_mode: AQ_MODE,
    mbmi: *mut MB_MODE_INFO,
) {
    (*x).rdmult = (*cpi).rd.RDMULT;
    if u32::from(aq_mode) != NO_AQ {
        c_assert!(
            !mbmi.is_null(),
            c"mbmi != NULL",
            c"upstream/aom/av1/encoder/partition_search.c",
            602,
            c"setup_block_rdmult"
        );
        if u32::from(aq_mode) == VARIANCE_AQ {
            if (*cpi).vaq_refresh != 0 {
                let energy = if bsize <= BLOCK_16X16 {
                    (*x).mb_energy
                } else {
                    av1_log_block_var(cpi, x, bsize)
                };
                (*mbmi).set_segment_id(energy as u8);
            }
            (*x).rdmult = set_rdmult(cpi, x, i32::from((*mbmi).segment_id()));
        } else if u32::from(aq_mode) == COMPLEXITY_AQ {
            (*x).rdmult = set_rdmult(cpi, x, i32::from((*mbmi).segment_id()));
        } else if u32::from(aq_mode) == CYCLIC_REFRESH_AQ
            && cyclic_refresh_segment_id_boosted(i32::from((*mbmi).segment_id())) != 0
        {
            (*x).rdmult = av1_cyclic_refresh_get_rdmult((*cpi).cyclic_refresh);
        }
    }
    if (*cpi).cb_delta_rdmult_enabled != 0 && (*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 {
        (*x).rdmult = av1_get_cb_rdmult(cpi, x, bsize, mi_row, mi_col);
    }
    let tuning = (*cpi).oxcf.tune_cfg.tuning;
    if tuning == AOM_TUNE_SSIM || tuning == AOM_TUNE_IQ || tuning == AOM_TUNE_SSIMULACRA2 {
        av1_set_ssim_rdmult(
            cpi,
            &raw mut (*x).errorperbit,
            bsize,
            mi_row,
            mi_col,
            &raw mut (*x).rdmult,
        );
    }
    (*x).rdmult = core::finalize_block_rdmult(
        (*x).rdmult,
        u32::from((*cpi).oxcf.mode) == ALLINTRA,
        (*x).intra_sb_rdmult_modifier,
    );
}

// SAFETY: caller guarantees `cpi`, `tile`, and `x` are valid, and
// `(mi_row, mi_col, bsize)` lies within the frame's mode-info grid and plane
// buffer bounds.
pub unsafe extern "C-unwind" fn av1_set_offsets_without_segment_id(
    cpi: *const AV1_COMP,
    tile: *const TileInfo,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        667,
        c"av1_set_offsets_without_segment_id"
    );
    let mi_width = i32::from(mi_size_wide[bsize as usize]);
    let mi_height = i32::from(mi_size_high[bsize as usize]);
    set_mode_info_offsets(
        &raw const (*cm).mi_params,
        &raw const (*cpi).mbmi_ext_info,
        x,
        xd,
        mi_row,
        mi_col,
    );
    set_entropy_context(xd, mi_row, mi_col, num_planes);
    set_txfm_context_ptrs(cm, xd, (*tile).tile_row, mi_row, mi_col);
    av1_setup_dst_planes(
        (*xd).plane.as_mut_ptr(),
        bsize,
        &raw mut (*(*cm).cur_frame).buf,
        mi_row,
        mi_col,
        0,
        num_planes,
    );
    av1_set_mv_limits(
        &raw const (*cm).mi_params,
        &raw mut (*x).mv_limits,
        mi_row,
        mi_col,
        mi_height,
        mi_width,
        (*cpi).oxcf.border_in_pixels,
    );
    set_plane_n4(xd, mi_width, mi_height, num_planes);
    c_assert!(
        (mi_col & (mi_width - 1)) == 0 && (mi_row & (mi_height - 1)) == 0,
        c"!(mi_col & (mi_width - 1)) && !(mi_row & (mi_height - 1))",
        c"upstream/aom/av1/encoder/partition_search.c",
        691,
        c"av1_set_offsets_without_segment_id"
    );
    set_mi_row_col(
        xd,
        tile,
        mi_row,
        mi_height,
        mi_col,
        mi_width,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
    );
    set_pixels_to_frame_edge(
        x,
        mi_width,
        mi_height,
        mi_col,
        mi_row,
        (*cm).mi_params.mi_cols,
        (*cm).mi_params.mi_rows,
        (*cm).width,
        (*cm).height,
        (*cpi).do_border_pad,
    );
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, bsize);
    (*xd).tile = *tile;
}

// SAFETY: caller guarantees `cpi`, `tile`, and `x` are valid, and
// `(mi_row, mi_col, bsize)` lies within the frame's mode-info grid and plane
// buffer bounds.
pub unsafe extern "C-unwind" fn av1_set_offsets(
    cpi: *const AV1_COMP,
    tile: *const TileInfo,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    av1_set_offsets_without_segment_id(cpi, tile, x, mi_row, mi_col, bsize);
    let mbmi = (*xd).mi.read();
    (*mbmi).set_segment_id(0);
    if (*cm).seg.enabled != 0 {
        if (*cpi).vaq_refresh == 0 {
            let map = if (*cm).seg.update_map != 0 {
                (*cpi).enc_seg.map as *const u8
            } else {
                (*cm).last_frame_seg_map
            };
            let seg_id = if !map.is_null() {
                get_segment_id(&raw const (*cm).mi_params, map, bsize, mi_row, mi_col)
            } else {
                0
            };
            (*mbmi).set_segment_id(seg_id as u8);
        }
        av1_init_plane_quantizers(cpi, x, i32::from((*mbmi).segment_id()), 0);
    }
    #[cfg(debug_assertions)]
    {
        (*x).last_set_offsets_loc.mi_row = mi_row;
        (*x).last_set_offsets_loc.mi_col = mi_col;
        (*x).last_set_offsets_loc.bsize = bsize;
    }
}

// SAFETY: caller guarantees `cpi`, `x`, `rd_cost`, and `ctx` are valid for the
// current block.
#[inline]
unsafe fn hybrid_intra_mode_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    if core::should_use_hybrid_rdopt(
        (*cpi).sf.rt_sf.hybrid_intra_pickmode,
        bsize,
        (*x).source_variance,
    ) {
        av1_rd_pick_intra_mode_sb(cpi, x, rd_cost, bsize, ctx, i64::MAX);
    } else {
        av1_nonrd_pick_intra_mode(cpi, x, rd_cost, bsize, ctx);
    }
}

// SAFETY: caller guarantees `enc_row_mt`, `row_mt_sync`, and `tile_info` are
// valid, and `(*enc_row_mt).sync_read_ptr` is initialized when invoked.
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn wait_for_top_right_sb(
    enc_row_mt: *mut AV1EncRowMultiThreadInfo,
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    tile_info: *const TileInfo,
    sb_size: BLOCK_SIZE,
    sb_mi_size_log2: i32,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    if let Some((sb_row_in_tile, sb_col_in_tile)) = core::top_right_sb_coords(
        sb_size,
        sb_mi_size_log2,
        bsize,
        mi_row,
        mi_col,
        (*tile_info).mi_row_start,
        (*tile_info).mi_col_start,
    ) {
        (*enc_row_mt)
            .sync_read_ptr
            .expect("non-null function pointer")(
            row_mt_sync, sb_row_in_tile, sb_col_in_tile
        );
    }
}

// SAFETY: caller guarantees `cpi`, `tile_data`, `x`, `rd_cost`, and `ctx` are
// valid for the current block, and `(*ctx)` plane coefficient buffers cover
// `bsize`.
#[allow(clippy::too_many_arguments)]
unsafe fn pick_sb_modes(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    rd_cost: *mut RD_STATS,
    partition: PARTITION_TYPE,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
    mut best_rd: RD_STATS,
) {
    if (*cpi).sf.part_sf.use_best_rd_for_pruning != 0 && best_rd.rdcost < 0 {
        (*ctx).rd_stats.rdcost = i64::MAX;
        (*ctx).rd_stats.skip_txfm = 0;
        rd_cost.write(core::invalid_rd_stats());
        return;
    }
    av1_set_offsets(
        cpi,
        &raw const (*tile_data).tile_info,
        x,
        mi_row,
        mi_col,
        bsize,
    );
    if (*cpi).sf.part_sf.reuse_prev_rd_results_for_part_ab != 0 && (*ctx).rd_mode_is_ready != 0 {
        c_assert!(
            (*ctx).mic.bsize == bsize,
            c"ctx->mic.bsize == bsize",
            c"upstream/aom/av1/encoder/partition_search.c",
            859,
            c"pick_sb_modes"
        );
        c_assert!(
            (*ctx).mic.partition == partition,
            c"ctx->mic.partition == partition",
            c"upstream/aom/av1/encoder/partition_search.c",
            860,
            c"pick_sb_modes"
        );
        (*rd_cost).rate = (*ctx).rd_stats.rate;
        (*rd_cost).dist = (*ctx).rd_stats.dist;
        (*rd_cost).rdcost = (*ctx).rd_stats.rdcost;
        return;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let num_planes = av1_num_planes(cm) as usize;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let aq_mode = (*cpi).oxcf.q_cfg.aq_mode;
    wait_for_top_right_sb(
        &raw mut (*cpi).mt_info.enc_row_mt,
        &raw mut (*tile_data).row_mt_sync,
        &raw const (*tile_data).tile_info,
        (*(*cm).seq_params).sb_size,
        (*(*cm).seq_params).mib_size_log2,
        bsize,
        mi_row,
        mi_col,
    );
    let mbmi = (*xd).mi.read();
    (*mbmi).bsize = bsize;
    (*mbmi).partition = partition;
    attach_ctx_plane_buffers(x, xd, ctx, bsize, num_planes);
    (*ctx).skippable = 0;
    (*mbmi).skip_txfm = 0;
    (*mbmi).set_skip_mode(0);
    (*x).source_variance =
        av1_get_perpixel_variance_facade(cpi, xd, &raw const (*x).plane[0].src, bsize, AOM_PLANE_Y);
    set_mode_eval_params(cpi, x, DEFAULT_EVAL as MODE_EVAL_TYPE);
    let orig_rdmult = (*x).rdmult;
    setup_block_rdmult(cpi, x, mi_row, mi_col, bsize, aq_mode, mbmi);
    av1_set_error_per_bit(&raw mut (*x).errorperbit, (*x).rdmult);
    core::rd_cost_update((*x).rdmult, &mut best_rd);
    if (*cpi).sf.part_sf.use_best_rd_for_pruning == 0 {
        best_rd = core::invalid_rd_stats();
    }
    if frame_is_intra_only(cm) != 0 {
        av1_rd_pick_intra_mode_sb(cpi, x, rd_cost, bsize, ctx, best_rd.rdcost);
    } else if segfeature_active(
        &raw const (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as SEG_LVL_FEATURES,
    ) != 0
    {
        av1_rd_pick_inter_mode_sb_seg_skip(
            cpi,
            tile_data,
            x,
            mi_row,
            mi_col,
            rd_cost,
            bsize,
            ctx,
            best_rd.rdcost,
        );
    } else {
        av1_rd_pick_inter_mode(cpi, tile_data, x, rd_cost, bsize, ctx, best_rd.rdcost);
    }
    if (*rd_cost).rate != i32::MAX && u32::from(aq_mode) == COMPLEXITY_AQ && bsize >= BLOCK_16X16 {
        av1_caq_select_segment(cpi, x, bsize, mi_row, mi_col, (*rd_cost).rate);
    }
    (*x).rdmult = orig_rdmult;
    if (*rd_cost).rate == i32::MAX {
        (*rd_cost).rdcost = i64::MAX;
    }
    (*ctx).rd_stats.rate = (*rd_cost).rate;
    (*ctx).rd_stats.dist = (*rd_cost).dist;
    (*ctx).rd_stats.rdcost = (*rd_cost).rdcost;
}

// SAFETY: caller guarantees `cm` and `td` are valid, `(*td).mb.e_mbd.mi[0]`
// points to the current block's `MB_MODE_INFO`, and `(*td).mb.e_mbd.tile_ctx`
// is exclusively owned by this tile thread.
unsafe fn update_stats(cm: *const AV1_COMMON, td: *mut ThreadData) {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi: *const MB_MODE_INFO = (*xd).mi.read();
    let mbmi_ext: *const MB_MODE_INFO_EXT = &raw const (*x).mbmi_ext;
    let current_frame: *const CurrentFrame = &raw const (*cm).current_frame;
    let bsize = (*mbmi).bsize;
    let fc: *mut FRAME_CONTEXT = (*xd).tile_ctx;
    let seg_ref_active = segfeature_active(
        &raw const (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
    ) != 0;
    if (*current_frame).skip_mode_info.skip_mode_flag != 0
        && !seg_ref_active
        && is_comp_ref_allowed(bsize) != 0
    {
        let skip_mode_ctx = av1_get_skip_mode_context(xd) as usize;
        update_cdf(
            (*fc).skip_mode_cdfs[skip_mode_ctx].as_mut_ptr(),
            (*mbmi).skip_mode() as i8,
            2,
        );
    }
    if (*mbmi).skip_mode() == 0 && !seg_ref_active {
        let skip_ctx = av1_get_skip_txfm_context(xd) as usize;
        update_cdf(
            (*fc).skip_txfm_cdfs[skip_ctx].as_mut_ptr(),
            (*mbmi).skip_txfm as i8,
            2,
        );
    }
    if is_inter_block(mbmi) == 0 {
        av1_sum_intra_stats(
            cm,
            (*td).counts,
            xd,
            mbmi,
            (*xd).above_mbmi,
            (*xd).left_mbmi,
            frame_is_intra_only(cm),
        );
    }
    if av1_allow_intrabc(cm) != 0 {
        let is_intrabc = is_intrabc_block(mbmi);
        update_cdf((*fc).intrabc_cdf.as_mut_ptr(), is_intrabc as i8, 2);
        if is_intrabc != 0 {
            let ref_frame_type = av1_ref_frame_type((*mbmi).ref_frame.as_ptr()) as usize;
            let dv_ref = (*mbmi_ext).ref_mv_stack[ref_frame_type][0].this_mv;
            av1_update_mv_stats(
                &raw const (*mbmi).mv[0].as_mv,
                &raw const dv_ref.as_mv,
                &raw mut (*fc).ndvc,
                MV_SUBPEL_NONE as MvSubpelPrecision,
            );
        }
    }
    if frame_is_intra_only(cm) != 0 || (*mbmi).skip_mode() != 0 {
        return;
    }
    let counts = (*td).counts;
    let inter_block = is_inter_block(mbmi);
    if !seg_ref_active {
        let ctx = av1_get_intra_inter_context(xd) as usize;
        update_cdf(
            (*fc).intra_inter_cdf[ctx].as_mut_ptr(),
            inter_block as i8,
            2,
        );
        if inter_block != 0 {
            let ref0 = i32::from((*mbmi).ref_frame[0]);
            let ref1 = i32::from((*mbmi).ref_frame[1]);
            let second_ref = has_second_ref(mbmi);
            if u32::from((*current_frame).reference_mode) == REFERENCE_MODE_SELECT
                && is_comp_ref_allowed(bsize) != 0
            {
                update_cdf(av1_get_reference_mode_cdf(xd), second_ref as i8, 2);
            }
            if second_ref != 0 {
                let (updates, len) = core::plan_ref_frame_cdf_updates(
                    true,
                    has_uni_comp_refs(mbmi) != 0,
                    ref0,
                    ref1,
                );
                for u in &updates[..len] {
                    let cdf = match u.kind {
                        core::RefCdfKind::CompRefType => av1_get_comp_reference_type_cdf(xd),
                        core::RefCdfKind::UniCompRefP => av1_get_pred_cdf_uni_comp_ref_p(xd),
                        core::RefCdfKind::UniCompRefP1 => av1_get_pred_cdf_uni_comp_ref_p1(xd),
                        core::RefCdfKind::UniCompRefP2 => av1_get_pred_cdf_uni_comp_ref_p2(xd),
                        core::RefCdfKind::CompRefP => av1_get_pred_cdf_comp_ref_p(xd),
                        core::RefCdfKind::CompRefP1 => av1_get_pred_cdf_comp_ref_p1(xd),
                        core::RefCdfKind::CompRefP2 => av1_get_pred_cdf_comp_ref_p2(xd),
                        core::RefCdfKind::CompBwdRefP => av1_get_pred_cdf_comp_bwdref_p(xd),
                        core::RefCdfKind::CompBwdRefP1 => av1_get_pred_cdf_comp_bwdref_p1(xd),
                        _ => unreachable!(),
                    };
                    update_cdf(cdf, u.sym, u.nsymbs);
                }
            } else {
                let (updates, len) = core::plan_ref_frame_cdf_updates(false, false, ref0, ref1);
                for u in &updates[..len] {
                    let cdf = match u.kind {
                        core::RefCdfKind::SingleRefP1 => av1_get_pred_cdf_single_ref_p1(xd),
                        core::RefCdfKind::SingleRefP2 => av1_get_pred_cdf_single_ref_p2(xd),
                        core::RefCdfKind::SingleRefP3 => av1_get_pred_cdf_single_ref_p3(xd),
                        core::RefCdfKind::SingleRefP4 => av1_get_pred_cdf_single_ref_p4(xd),
                        core::RefCdfKind::SingleRefP5 => av1_get_pred_cdf_single_ref_p5(xd),
                        core::RefCdfKind::SingleRefP6 => av1_get_pred_cdf_single_ref_p6(xd),
                        _ => unreachable!(),
                    };
                    update_cdf(cdf, u.sym, u.nsymbs);
                }
            }
            if (*(*cm).seq_params).enable_interintra_compound != 0
                && is_interintra_allowed(mbmi) != 0
            {
                let bsize_group = size_group_lookup[bsize as usize] as usize;
                if ref1 == INTRA_FRAME {
                    update_cdf((*fc).interintra_cdf[bsize_group].as_mut_ptr(), 1, 2);
                    update_cdf(
                        (*fc).interintra_mode_cdf[bsize_group].as_mut_ptr(),
                        (*mbmi).interintra_mode as i8,
                        INTERINTRA_MODES as i32,
                    );
                    if av1_is_wedge_used(bsize) != 0 {
                        update_cdf(
                            (*fc).wedge_interintra_cdf[bsize as usize].as_mut_ptr(),
                            (*mbmi).use_wedge_interintra() as i8,
                            2,
                        );
                        if (*mbmi).use_wedge_interintra() != 0 {
                            update_cdf(
                                (*fc).wedge_idx_cdf[bsize as usize].as_mut_ptr(),
                                (*mbmi).interintra_wedge_index,
                                16,
                            );
                        }
                    }
                } else {
                    update_cdf((*fc).interintra_cdf[bsize_group].as_mut_ptr(), 0, 2);
                }
            }
            let motion_allowed = if (*cm).features.switchable_motion_mode {
                motion_mode_allowed(
                    (*xd).global_motion,
                    xd,
                    mbmi,
                    i32::from((*cm).features.allow_warped_motion),
                )
            } else {
                SIMPLE_TRANSLATION as MOTION_MODE
            };
            if ref1 != INTRA_FRAME {
                if u32::from(motion_allowed) == WARPED_CAUSAL {
                    update_cdf(
                        (*fc).motion_mode_cdf[bsize as usize].as_mut_ptr(),
                        (*mbmi).motion_mode as i8,
                        MOTION_MODES as i32,
                    );
                } else if u32::from(motion_allowed) == OBMC_CAUSAL {
                    update_cdf(
                        (*fc).obmc_cdf[bsize as usize].as_mut_ptr(),
                        i8::from(u32::from((*mbmi).motion_mode) == OBMC_CAUSAL),
                        2,
                    );
                }
            }
            if second_ref != 0 {
                c_assert!(
                    u32::from((*current_frame).reference_mode) != SINGLE_REFERENCE
                        && is_inter_compound_mode((*mbmi).mode) != 0
                        && u32::from((*mbmi).motion_mode) == SIMPLE_TRANSLATION,
                    c"current_frame->reference_mode != SINGLE_REFERENCE && is_inter_compound_mode(mbmi->mode) && mbmi->motion_mode == SIMPLE_TRANSLATION",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    1277,
                    c"update_stats"
                );
                let masked_compound_used = is_any_masked_compound_used(bsize) != 0
                    && (*(*cm).seq_params).enable_masked_compound != 0;
                if masked_compound_used {
                    let comp_group_idx_ctx = get_comp_group_idx_context(xd) as usize;
                    update_cdf(
                        (*fc).comp_group_idx_cdf[comp_group_idx_ctx].as_mut_ptr(),
                        (*mbmi).comp_group_idx() as i8,
                        2,
                    );
                }
                if (*mbmi).comp_group_idx() == 0 {
                    let comp_index_ctx = get_comp_index_context(cm, xd) as usize;
                    update_cdf(
                        (*fc).compound_index_cdf[comp_index_ctx].as_mut_ptr(),
                        (*mbmi).compound_idx() as i8,
                        2,
                    );
                } else {
                    c_assert!(
                        masked_compound_used,
                        c"masked_compound_used",
                        c"upstream/aom/av1/encoder/partition_search.c",
                        1298,
                        c"update_stats"
                    );
                    if is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0 {
                        update_cdf(
                            (*fc).compound_type_cdf[bsize as usize].as_mut_ptr(),
                            (i32::from((*mbmi).interinter_comp.type_0) - COMPOUND_WEDGE as i32)
                                as i8,
                            MASKED_COMPOUND_TYPES as i32,
                        );
                    }
                }
            }
            if u32::from((*mbmi).interinter_comp.type_0) == COMPOUND_WEDGE
                && is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0
            {
                update_cdf(
                    (*fc).wedge_idx_cdf[bsize as usize].as_mut_ptr(),
                    (*mbmi).interinter_comp.wedge_index,
                    16,
                );
            }
        }
    }
    if inter_block != 0
        && (*cm).features.interp_filter == SWITCHABLE
        && av1_is_interp_needed(xd) != 0
    {
        update_filter_type_cdf(xd, mbmi, i32::from((*(*cm).seq_params).enable_dual_filter));
    }
    if inter_block != 0
        && segfeature_active(
            &raw const (*cm).seg,
            (*mbmi).segment_id(),
            SEG_LVL_SKIP as SEG_LVL_FEATURES,
        ) == 0
    {
        let mode = (*mbmi).mode;
        let mode_ctx = av1_mode_context_analyzer(
            (*mbmi_ext).mode_context.as_ptr(),
            (*mbmi).ref_frame.as_ptr(),
        );
        if has_second_ref(mbmi) != 0 {
            update_cdf(
                (*fc).inter_compound_mode_cdf[mode_ctx as usize].as_mut_ptr(),
                (i32::from(mode) - NEAREST_NEARESTMV as i32) as u8 as i8,
                1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32,
            );
        } else {
            av1_update_inter_mode_stats(fc, counts, mode, mode_ctx);
        }
        let new_mv = u32::from(mode) == NEWMV || u32::from(mode) == NEW_NEWMV;
        let has_nearmv = have_nearmv_in_inter_mode(mode) != 0;
        if new_mv || has_nearmv {
            let ref_frame_type = av1_ref_frame_type((*mbmi).ref_frame.as_ptr()) as usize;
            let (drl_updates, len) = core::plan_drl_cdf_updates(
                new_mv,
                has_nearmv,
                i32::from((*mbmi).ref_mv_idx()),
                i32::from((*mbmi_ext).ref_mv_count[ref_frame_type]),
            );
            for u in &drl_updates[..len] {
                let drl_ctx =
                    av1_drl_ctx((*mbmi_ext).weight[ref_frame_type].as_ptr(), u.weight_idx) as usize;
                update_cdf((*fc).drl_cdf[drl_ctx].as_mut_ptr(), u.sym, 2);
            }
        }
        if have_newmv_in_inter_mode(mode) != 0 {
            let allow_hp = if (*cm).features.cur_frame_force_integer_mv {
                MV_SUBPEL_NONE as MvSubpelPrecision
            } else {
                (*cm).features.allow_high_precision_mv as MvSubpelPrecision
            };
            let (refs, len) = core::plan_mv_stat_refs(mode, has_second_ref(mbmi) != 0);
            for &r in &refs[..len] {
                let ref_mv = av1_get_ref_mv(x, r);
                av1_update_mv_stats(
                    &raw const (*mbmi).mv[r as usize].as_mv,
                    &raw const ref_mv.as_mv,
                    &raw mut (*fc).nmvc,
                    allow_hp,
                );
            }
        }
    }
}

// SAFETY: caller guarantees `cpi`, `tile_data`, `td`, `tp`, `ctx`, and (when
// `dry_run == DRY_RUN_COSTCOEFFS`) `rate` are valid for the current block.
#[allow(clippy::too_many_arguments)]
unsafe fn encode_b(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    td: *mut ThreadData,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
    ctx: *mut PICK_MODE_CONTEXT,
    rate: *mut i32,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let tile: *const TileInfo = &raw const (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let subsampling_x = (*(*cm).seq_params).subsampling_x;
    let subsampling_y = (*(*cm).seq_params).subsampling_y;
    av1_set_offsets_without_segment_id(cpi, tile, x, mi_row, mi_col, bsize);
    let origin_mult = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as AQ_MODE,
        ::core::ptr::null_mut(),
    );
    let mbmi = (*xd).mi.read();
    (*mbmi).partition = partition;
    av1_update_state(cpi, td, ctx, mi_row, mi_col, bsize, dry_run);
    let sb_size = (*(*cm).seq_params).sb_size;
    if dry_run == 0 {
        set_cb_offsets(
            (*(*x).mbmi_ext_frame).cb_offset.as_mut_ptr(),
            (*x).cb_offset[PLANE_TYPE_Y as usize],
            (*x).cb_offset[PLANE_TYPE_UV as usize],
        );
        core::check_cb_offsets_in_sb(
            (*x).cb_offset,
            sb_size,
            subsampling_x,
            subsampling_y,
            1445,
            1448,
            c"encode_b",
        );
    }
    encode_superblock(cpi, tile_data, td, tp, dry_run, bsize, rate);
    if dry_run == 0 {
        update_cb_offsets(x, bsize, subsampling_x, subsampling_y);
        if bsize == sb_size
            && (*mbmi).skip_txfm == 1
            && (*cm).delta_q_info.delta_lf_present_flag != 0
        {
            let frame_lf_count = if av1_num_planes(cm) > 1 {
                FRAME_LF_COUNT
            } else {
                FRAME_LF_COUNT - 2
            } as usize;
            for lf_id in 0..frame_lf_count {
                (*mbmi).delta_lf[lf_id] = (*xd).delta_lf[lf_id];
            }
            (*mbmi).delta_lf_from_base = (*xd).delta_lf_from_base;
        }
        if has_second_ref(mbmi) != 0 {
            (*mbmi).set_comp_group_idx(core::compute_comp_group_idx(
                (*mbmi).compound_idx(),
                (*mbmi).interinter_comp.type_0,
            ));
        }
        let mib_mask = (*(*cm).seq_params).mib_size - 1;
        let super_block_upper_left = (mi_row & mib_mask) == 0 && (mi_col & mib_mask) == 0;
        if (*cm).delta_q_info.delta_q_present_flag != 0
            && (bsize != sb_size || (*mbmi).skip_txfm == 0)
            && super_block_upper_left
        {
            (*xd).current_base_qindex = (*mbmi).current_qindex;
            if (*cm).delta_q_info.delta_lf_present_flag != 0 {
                if (*cm).delta_q_info.delta_lf_multi != 0 {
                    let frame_lf_count = if av1_num_planes(cm) > 1 {
                        FRAME_LF_COUNT
                    } else {
                        FRAME_LF_COUNT - 2
                    } as usize;
                    for lf_id in 0..frame_lf_count {
                        (*xd).delta_lf[lf_id] = (*mbmi).delta_lf[lf_id];
                    }
                } else {
                    (*xd).delta_lf_from_base = (*mbmi).delta_lf_from_base;
                }
            }
        }
        let rdc: *mut RD_COUNTS = &raw mut (*td).rd_counts;
        if (*mbmi).skip_mode() != 0 {
            c_assert!(
                frame_is_intra_only(cm) == 0,
                c"!frame_is_intra_only(cm)",
                c"upstream/aom/av1/encoder/partition_search.c",
                1495,
                c"encode_b"
            );
            (*rdc).skip_mode_used_flag = 1;
            if u32::from((*cm).current_frame.reference_mode) == REFERENCE_MODE_SELECT {
                c_assert!(
                    has_second_ref(mbmi) != 0,
                    c"has_second_ref(mbmi)",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    1498,
                    c"encode_b"
                );
                (*rdc).compound_ref_used_flag = 1;
            }
            set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
        } else {
            let seg_ref_active = segfeature_active(
                &raw const (*cm).seg,
                (*mbmi).segment_id(),
                SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
            );
            if seg_ref_active == 0 && is_inter_block(mbmi) != 0 {
                av1_collect_neighbors_ref_counts(xd);
                if u32::from((*cm).current_frame.reference_mode) == REFERENCE_MODE_SELECT
                    && has_second_ref(mbmi) != 0
                {
                    (*rdc).compound_ref_used_flag = 1;
                }
                set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
            }
        }
        if (*tile_data).allow_update_cdf != 0 {
            update_stats(cm, td);
        }
        if ((*cpi).sf.inter_sf.prune_obmc_prob_thresh > 0
            && (*cpi).sf.inter_sf.prune_obmc_prob_thresh < i32::MAX)
            || ((*cm).features.allow_warped_motion
                && (*cpi).sf.inter_sf.prune_warped_prob_thresh > 0)
        {
            let inter_block = is_inter_block(mbmi);
            let seg_ref_active = segfeature_active(
                &raw const (*cm).seg,
                (*mbmi).segment_id(),
                SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
            );
            if seg_ref_active == 0 && inter_block != 0 {
                let motion_allowed = if (*cm).features.switchable_motion_mode {
                    motion_mode_allowed(
                        (*xd).global_motion,
                        xd,
                        mbmi,
                        i32::from((*cm).features.allow_warped_motion),
                    )
                } else {
                    SIMPLE_TRANSLATION as MOTION_MODE
                };
                if i32::from((*mbmi).ref_frame[1]) != INTRA_FRAME {
                    if u32::from(motion_allowed) >= OBMC_CAUSAL {
                        (*td).rd_counts.obmc_used[bsize as usize]
                            [usize::from(u32::from((*mbmi).motion_mode) == OBMC_CAUSAL)] += 1;
                    }
                    if u32::from(motion_allowed) == WARPED_CAUSAL {
                        (*td).rd_counts.warped_used
                            [usize::from(u32::from((*mbmi).motion_mode) == WARPED_CAUSAL)] += 1;
                    }
                }
            }
        }
    }
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        (*x).mbmi_ext_frame,
        &raw const (*x).mbmi_ext,
        av1_ref_frame_type((*(*xd).mi.read()).ref_frame.as_ptr()) as u8,
    );
    (*x).rdmult = origin_mult;
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, and `pc_tree` (and
// all child contexts required by `(*pc_tree).partitioning`) are valid.
#[allow(clippy::too_many_arguments)]
unsafe fn encode_sb(
    cpi: *const AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    pc_tree: *mut PC_TREE,
    rate: *mut i32,
) {
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        1588,
        c"encode_sb"
    );
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw const (*cm).mi_params;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
    let ctx = if bsize >= BLOCK_8X8 {
        partition_plane_context(xd, mi_row, mi_col, bsize)
    } else {
        -1
    };
    let partition = (*pc_tree).partitioning;
    let subsize = get_partition_subsize(bsize, partition);
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    if subsize == BLOCK_INVALID {
        return;
    }
    if dry_run == 0 && ctx >= 0 {
        let has_rows = mi_row + hbs < (*mi_params).mi_rows;
        let has_cols = mi_col + hbs < (*mi_params).mi_cols;
        if has_rows && has_cols && (*tile_data).allow_update_cdf != 0 {
            update_cdf(
                (*(*xd).tile_ctx).partition_cdf[ctx as usize].as_mut_ptr(),
                partition as i8,
                partition_cdf_length(bsize),
            );
        }
    }
    let (steps, len) = core::plan_encode_sb(
        mi_row,
        mi_col,
        bsize,
        partition,
        subsize,
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
    );
    for step in &steps[..len] {
        match step.slot {
            core::SbSlot::Split(idx) => {
                encode_sb(
                    cpi,
                    td,
                    tile_data,
                    tp,
                    step.mi_row,
                    step.mi_col,
                    dry_run,
                    step.bsize,
                    (*pc_tree).split[idx],
                    rate,
                );
            }
            slot => {
                let ctx = match slot {
                    core::SbSlot::None => (*pc_tree).none,
                    core::SbSlot::Horz(i) => (*pc_tree).horizontal[i],
                    core::SbSlot::Vert(i) => (*pc_tree).vertical[i],
                    core::SbSlot::HorzA(i) => (*pc_tree).horizontala[i],
                    core::SbSlot::HorzB(i) => (*pc_tree).horizontalb[i],
                    core::SbSlot::VertA(i) => (*pc_tree).verticala[i],
                    core::SbSlot::VertB(i) => (*pc_tree).verticalb[i],
                    core::SbSlot::Horz4(i) => (*pc_tree).horizontal4[i],
                    core::SbSlot::Vert4(i) => (*pc_tree).vertical4[i],
                    core::SbSlot::Split(_) => unreachable!(),
                };
                encode_b(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    step.mi_row,
                    step.mi_col,
                    dry_run,
                    step.bsize,
                    partition,
                    ctx,
                    rate,
                );
            }
        }
    }
    update_ext_partition_context(xd, mi_row, mi_col, subsize, bsize, partition);
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `mib`, `tp`, `rate`,
// `dist`, and `pc_tree` are valid for the block `(mi_row, mi_col, bsize)`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_rd_use_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rate: *mut i32,
    dist: *mut i64,
    do_recon: i32,
    pc_tree: *mut PC_TREE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw const (*cm).mi_params;
    let num_planes = av1_num_planes(cm);
    let tile_info: *const TileInfo = &raw const (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bs = i32::from(mi_size_wide[bsize as usize]);
    let hbs = bs / 2;
    let pl = if bsize >= BLOCK_8X8 {
        partition_plane_context(xd, mi_row, mi_col, bsize) as usize
    } else {
        0
    };
    let partition = if bsize >= BLOCK_8X8 {
        get_partition(cm, mi_row, mi_col, bsize)
    } else {
        PARTITION_NONE as PARTITION_TYPE
    };
    let subsize = get_partition_subsize(bsize, partition);
    // SAFETY: all-zero bit pattern is valid for `RD_SEARCH_MACROBLOCK_CONTEXT`
    // (integer entropy/partition/txfm contexts and null pointers), and required
    // because `av1_save_context` takes array references via `.as_mut_ptr()`
    // before overwriting.
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = ::core::mem::zeroed();
    let mut last_part_rdc = core::invalid_rd_stats();
    let mut none_rdc = core::invalid_rd_stats();
    let mut chosen_rdc = core::invalid_rd_stats();
    let invalid_rdc = core::invalid_rd_stats();
    let bs_type = (*mib.read()).bsize;
    let mut use_partition_none = false;
    (*x).try_merge_partition = 0;
    let ctx_none = ensure_pmc(cpi, td, xd, &raw mut (*pc_tree).none, bsize, false);
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    c_assert!(
        mi_size_wide[bsize as usize] == mi_size_high[bsize as usize],
        c"mi_size_wide[bsize] == mi_size_high[bsize]",
        c"upstream/aom/av1/encoder/partition_search.c",
        1803,
        c"av1_rd_use_partition"
    );
    c_assert!(
        bsize >= (*cpi).sf.part_sf.default_min_partition_size,
        c"bsize >= cpi->sf.part_sf.default_min_partition_size",
        c"upstream/aom/av1/encoder/partition_search.c",
        1805,
        c"av1_rd_use_partition"
    );
    (*pc_tree).partitioning = partition;
    set_txfm_context_ptrs(cm, xd, (*tile_info).tile_row, mi_row, mi_col);
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    if bsize == BLOCK_16X16 && (*cpi).vaq_refresh != 0 {
        av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, bsize);
        (*x).mb_energy = av1_log_block_var(cpi, x, bsize);
    }
    let orig_rdmult = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as AQ_MODE,
        ::core::ptr::null_mut(),
    );
    if u32::from(partition) != PARTITION_NONE
        && core::is_adjust_var_based_part_enabled(
            (*cpi).sf.part_sf.partition_search_type,
            (*cpi).sf.part_sf.adjust_var_based_rd_partitioning,
            (*cm).quant_params.base_qindex,
            (*cm).width,
            (*cm).height,
            bsize,
        )
        && mi_row + hbs < (*mi_params).mi_rows
        && mi_col + hbs < (*mi_params).mi_cols
    {
        c_assert!(
            bsize > (*cpi).sf.part_sf.default_min_partition_size,
            c"bsize > cpi->sf.part_sf.default_min_partition_size",
            c"upstream/aom/av1/encoder/partition_search.c",
            1833,
            c"av1_rd_use_partition"
        );
        (*mib.read()).bsize = bsize;
        (*pc_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
        (*x).try_merge_partition = 1;
        pick_sb_modes(
            cpi,
            tile_data,
            x,
            mi_row,
            mi_col,
            &raw mut none_rdc,
            PARTITION_NONE as PARTITION_TYPE,
            bsize,
            ctx_none,
            invalid_rdc,
        );
        if none_rdc.rate < i32::MAX {
            none_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_NONE as usize];
            none_rdc.rdcost = core::rdcost((*x).rdmult, none_rdc.rate, none_rdc.dist);
        }
        if none_rdc.rate < i32::MAX && none_rdc.skip_txfm == 1 {
            use_partition_none = true;
        }
        av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, num_planes);
        (*mib.read()).bsize = bs_type;
        (*pc_tree).partitioning = partition;
    }
    ensure_pc_tree_splits(xd, pc_tree, subsize, false);
    match u32::from(partition) {
        PARTITION_NONE => {
            pick_sb_modes(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut last_part_rdc,
                PARTITION_NONE as PARTITION_TYPE,
                bsize,
                ctx_none,
                invalid_rdc,
            );
        }
        PARTITION_HORZ => {
            if use_partition_none {
                last_part_rdc = core::invalid_rd_stats();
            } else {
                for i in 0..SUB_PARTITIONS_RECT as usize {
                    (*pc_tree).horizontal[i] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if (*pc_tree).horizontal[i].is_null() {
                        aom_internal_error(
                            (*xd).error_info,
                            AOM_CODEC_MEM_ERROR,
                            c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
                        );
                    }
                }
                pick_sb_modes(
                    cpi,
                    tile_data,
                    x,
                    mi_row,
                    mi_col,
                    &raw mut last_part_rdc,
                    PARTITION_HORZ as PARTITION_TYPE,
                    subsize,
                    (*pc_tree).horizontal[0],
                    invalid_rdc,
                );
                if last_part_rdc.rate != i32::MAX
                    && bsize >= BLOCK_8X8
                    && mi_row + hbs < (*mi_params).mi_rows
                {
                    let mut tmp_rdc = core::init_rd_stats();
                    av1_update_state(
                        cpi,
                        td,
                        (*pc_tree).horizontal[0],
                        mi_row,
                        mi_col,
                        subsize,
                        DRY_RUN_NORMAL as RUN_TYPE,
                    );
                    encode_superblock(
                        cpi,
                        tile_data,
                        td,
                        tp,
                        DRY_RUN_NORMAL as RUN_TYPE,
                        subsize,
                        ::core::ptr::null_mut(),
                    );
                    pick_sb_modes(
                        cpi,
                        tile_data,
                        x,
                        mi_row + hbs,
                        mi_col,
                        &raw mut tmp_rdc,
                        PARTITION_HORZ as PARTITION_TYPE,
                        subsize,
                        (*pc_tree).horizontal[1],
                        invalid_rdc,
                    );
                    if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX {
                        last_part_rdc = core::invalid_rd_stats();
                    } else {
                        last_part_rdc.rate += tmp_rdc.rate;
                        last_part_rdc.dist += tmp_rdc.dist;
                        last_part_rdc.rdcost += tmp_rdc.rdcost;
                    }
                }
            }
        }
        PARTITION_VERT => {
            if use_partition_none {
                last_part_rdc = core::invalid_rd_stats();
            } else {
                for i in 0..SUB_PARTITIONS_RECT as usize {
                    (*pc_tree).vertical[i] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if (*pc_tree).vertical[i].is_null() {
                        aom_internal_error(
                            (*xd).error_info,
                            AOM_CODEC_MEM_ERROR,
                            c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
                        );
                    }
                }
                pick_sb_modes(
                    cpi,
                    tile_data,
                    x,
                    mi_row,
                    mi_col,
                    &raw mut last_part_rdc,
                    PARTITION_VERT as PARTITION_TYPE,
                    subsize,
                    (*pc_tree).vertical[0],
                    invalid_rdc,
                );
                if last_part_rdc.rate != i32::MAX
                    && bsize >= BLOCK_8X8
                    && mi_col + hbs < (*mi_params).mi_cols
                {
                    let mut tmp_rdc = core::init_rd_stats();
                    av1_update_state(
                        cpi,
                        td,
                        (*pc_tree).vertical[0],
                        mi_row,
                        mi_col,
                        subsize,
                        DRY_RUN_NORMAL as RUN_TYPE,
                    );
                    encode_superblock(
                        cpi,
                        tile_data,
                        td,
                        tp,
                        DRY_RUN_NORMAL as RUN_TYPE,
                        subsize,
                        ::core::ptr::null_mut(),
                    );
                    pick_sb_modes(
                        cpi,
                        tile_data,
                        x,
                        mi_row,
                        mi_col + hbs,
                        &raw mut tmp_rdc,
                        PARTITION_VERT as PARTITION_TYPE,
                        subsize,
                        (*pc_tree).vertical[usize::from(bsize > BLOCK_8X8)],
                        invalid_rdc,
                    );
                    if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX {
                        last_part_rdc = core::invalid_rd_stats();
                    } else {
                        last_part_rdc.rate += tmp_rdc.rate;
                        last_part_rdc.dist += tmp_rdc.dist;
                        last_part_rdc.rdcost += tmp_rdc.rdcost;
                    }
                }
            }
        }
        PARTITION_SPLIT => {
            if use_partition_none {
                last_part_rdc = core::invalid_rd_stats();
            } else {
                last_part_rdc.rate = 0;
                last_part_rdc.dist = 0;
                last_part_rdc.rdcost = 0;
                for i in 0..SUB_PARTITIONS_SPLIT {
                    let x_idx = (i & 1) * hbs;
                    let y_idx = (i >> 1) * hbs;
                    let jj = i >> 1;
                    let ii = i & 1;
                    if mi_row + y_idx >= (*mi_params).mi_rows
                        || mi_col + x_idx >= (*mi_params).mi_cols
                    {
                        continue;
                    }
                    let mut tmp_rdc = core::init_rd_stats();
                    av1_rd_use_partition(
                        cpi,
                        td,
                        tile_data,
                        mib.offset((jj * hbs * (*mi_params).mi_stride + ii * hbs) as isize),
                        tp,
                        mi_row + y_idx,
                        mi_col + x_idx,
                        subsize,
                        &raw mut tmp_rdc.rate,
                        &raw mut tmp_rdc.dist,
                        i32::from(i != SUB_PARTITIONS_SPLIT - 1),
                        (*pc_tree).split[i as usize],
                    );
                    if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX {
                        last_part_rdc = core::invalid_rd_stats();
                        break;
                    }
                    last_part_rdc.rate += tmp_rdc.rate;
                    last_part_rdc.dist += tmp_rdc.dist;
                }
            }
        }
        PARTITION_VERT_A | PARTITION_VERT_B | PARTITION_HORZ_A | PARTITION_HORZ_B
        | PARTITION_HORZ_4 | PARTITION_VERT_4 => {
            c_assert!(
                false,
                c"0 && \"Cannot handle extended partition types\"",
                c"upstream/aom/av1/encoder/partition_search.c",
                1977,
                c"av1_rd_use_partition"
            );
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/partition_search.c",
                1978,
                c"av1_rd_use_partition"
            );
        }
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/partition_search.c",
                1978,
                c"av1_rd_use_partition"
            );
        }
    }
    if last_part_rdc.rate < i32::MAX {
        last_part_rdc.rate += (*x).mode_costs.partition_cost[pl][partition as usize];
        last_part_rdc.rdcost = core::rdcost((*x).rdmult, last_part_rdc.rate, last_part_rdc.dist);
    }
    if u32::from((*cpi).sf.part_sf.partition_search_type) == VAR_BASED_PARTITION
        && (*cpi).sf.part_sf.adjust_var_based_rd_partitioning > 2
        && u32::from(partition) != PARTITION_SPLIT
        && bsize > BLOCK_8X8
        && (mi_row + bs < (*mi_params).mi_rows || mi_row + hbs == (*mi_params).mi_rows)
        && (mi_col + bs < (*mi_params).mi_cols || mi_col + hbs == (*mi_params).mi_cols)
    {
        let split_subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        chosen_rdc.rate = 0;
        chosen_rdc.dist = 0;
        av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, num_planes);
        (*pc_tree).partitioning = PARTITION_SPLIT as PARTITION_TYPE;
        for i in 0..SUB_PARTITIONS_SPLIT {
            let x_idx = (i & 1) * hbs;
            let y_idx = (i >> 1) * hbs;
            if mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols {
                continue;
            }
            let mut tmp_rdc = core::invalid_rd_stats();
            av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
            let child = (*pc_tree).split[i as usize];
            (*child).partitioning = PARTITION_NONE as PARTITION_TYPE;
            ensure_pmc(cpi, td, xd, &raw mut (*child).none, split_subsize, false);
            pick_sb_modes(
                cpi,
                tile_data,
                x,
                mi_row + y_idx,
                mi_col + x_idx,
                &raw mut tmp_rdc,
                PARTITION_SPLIT as PARTITION_TYPE,
                split_subsize,
                (*child).none,
                invalid_rdc,
            );
            av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, num_planes);
            if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX {
                chosen_rdc = core::invalid_rd_stats();
                break;
            }
            chosen_rdc.rate += tmp_rdc.rate;
            chosen_rdc.dist += tmp_rdc.dist;
            if i != SUB_PARTITIONS_SPLIT - 1 {
                encode_sb(
                    cpi,
                    td,
                    tile_data,
                    tp,
                    mi_row + y_idx,
                    mi_col + x_idx,
                    OUTPUT_ENABLED as RUN_TYPE,
                    split_subsize,
                    child,
                    ::core::ptr::null_mut(),
                );
            }
            chosen_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_NONE as usize];
        }
        if chosen_rdc.rate < i32::MAX {
            chosen_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_SPLIT as usize];
            chosen_rdc.rdcost = core::rdcost((*x).rdmult, chosen_rdc.rate, chosen_rdc.dist);
        }
    }
    if last_part_rdc.rdcost < chosen_rdc.rdcost {
        (*mib.read()).bsize = bs_type;
        if bsize >= BLOCK_8X8 {
            (*pc_tree).partitioning = partition;
        }
        chosen_rdc = last_part_rdc;
    }
    if none_rdc.rdcost < i64::MAX && none_rdc.rdcost - (none_rdc.rdcost >> 9) < chosen_rdc.rdcost {
        (*mib.read()).bsize = bsize;
        if bsize >= BLOCK_8X8 {
            (*pc_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
        }
        chosen_rdc = none_rdc;
    }
    av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, num_planes);
    let sb_size = (*(*cm).seq_params).sb_size;
    if bsize == sb_size {
        c_assert!(
            chosen_rdc.rate < i32::MAX && chosen_rdc.dist < i64::MAX,
            c"chosen_rdc.rate < INT_MAX && chosen_rdc.dist < INT64_MAX",
            c"upstream/aom/av1/encoder/partition_search.c",
            2064,
            c"av1_rd_use_partition"
        );
    }
    if do_recon != 0 {
        if bsize == sb_size {
            set_cb_offsets((*x).cb_offset.as_mut_ptr(), 0, 0);
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                OUTPUT_ENABLED as RUN_TYPE,
                bsize,
                pc_tree,
                ::core::ptr::null_mut(),
            );
        } else {
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                DRY_RUN_NORMAL as RUN_TYPE,
                bsize,
                pc_tree,
                ::core::ptr::null_mut(),
            );
        }
    }
    rate.write(chosen_rdc.rate);
    dist.write(chosen_rdc.dist);
    (*x).rdmult = orig_rdmult;
}

// SAFETY: caller guarantees `cpi`, `tile_data`, `td`, `tp`, `ctx`, and (when
// `dry_run == DRY_RUN_COSTCOEFFS`) `rate` are valid for the current block.
#[allow(clippy::too_many_arguments)]
unsafe fn encode_b_nonrd(
    cpi: *const AV1_COMP,
    tile_data: *mut TileDataEnc,
    td: *mut ThreadData,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    dry_run: RUN_TYPE,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
    ctx: *mut PICK_MODE_CONTEXT,
    rate: *mut i32,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let tile: *const TileInfo = &raw const (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    av1_set_offsets_without_segment_id(cpi, tile, x, mi_row, mi_col, bsize);
    let origin_mult = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as AQ_MODE,
        ::core::ptr::null_mut(),
    );
    let mbmi = (*xd).mi.read();
    (*mbmi).partition = partition;
    av1_update_state(cpi, td, ctx, mi_row, mi_col, bsize, dry_run);
    let subsampling_x = (*(*cm).seq_params).subsampling_x;
    let subsampling_y = (*(*cm).seq_params).subsampling_y;
    if dry_run == 0 {
        set_cb_offsets(
            (*(*x).mbmi_ext_frame).cb_offset.as_mut_ptr(),
            (*x).cb_offset[PLANE_TYPE_Y as usize],
            (*x).cb_offset[PLANE_TYPE_UV as usize],
        );
        core::check_cb_offsets_in_sb(
            (*x).cb_offset,
            (*(*cm).seq_params).sb_size,
            subsampling_x,
            subsampling_y,
            2116,
            2119,
            c"encode_b_nonrd",
        );
    }
    if is_inter_block(mbmi) == 0 {
        (*mbmi).skip_txfm = 0;
    }
    encode_superblock(cpi, tile_data, td, tp, dry_run, bsize, rate);
    if dry_run == 0 {
        update_cb_offsets(x, bsize, subsampling_x, subsampling_y);
        if has_second_ref(mbmi) != 0 {
            (*mbmi).set_comp_group_idx(core::compute_comp_group_idx(
                (*mbmi).compound_idx(),
                (*mbmi).interinter_comp.type_0,
            ));
            (*mbmi).set_compound_idx(1);
        }
        let rdc: *mut RD_COUNTS = &raw mut (*td).rd_counts;
        if (*mbmi).skip_mode() != 0 {
            c_assert!(
                frame_is_intra_only(cm) == 0,
                c"!frame_is_intra_only(cm)",
                c"upstream/aom/av1/encoder/partition_search.c",
                2136,
                c"encode_b_nonrd"
            );
            (*rdc).skip_mode_used_flag = 1;
            if u32::from((*cm).current_frame.reference_mode) == REFERENCE_MODE_SELECT
                && has_second_ref(mbmi) != 0
            {
                (*rdc).compound_ref_used_flag = 1;
            }
            set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
        } else {
            let seg_ref_active = segfeature_active(
                &raw const (*cm).seg,
                (*mbmi).segment_id(),
                SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
            );
            if seg_ref_active == 0 && is_inter_block(mbmi) != 0 {
                av1_collect_neighbors_ref_counts(xd);
                if u32::from((*cm).current_frame.reference_mode) == REFERENCE_MODE_SELECT
                    && has_second_ref(mbmi) != 0
                {
                    (*rdc).compound_ref_used_flag = 1;
                }
                set_ref_ptrs(cm, xd, (*mbmi).ref_frame[0], (*mbmi).ref_frame[1]);
            }
        }
        if (*cpi).oxcf.algo_cfg.loopfilter_control == LOOPFILTER_SELECTIVELY
            && (u32::from((*mbmi).mode) == NEWMV || u32::from((*mbmi).mode) < INTRA_MODE_END)
        {
            (*rdc).newmv_or_intra_blocks +=
                i32::from(mi_size_high[bsize as usize]) * i32::from(mi_size_wide[bsize as usize]);
        }
        if (*tile_data).allow_update_cdf != 0 {
            update_stats(cm, td);
        }
    }
    if (u32::from((*cpi).oxcf.q_cfg.aq_mode) == CYCLIC_REFRESH_AQ
        || (*cpi).active_map.enabled != 0
        || (*cpi).roi.enabled != 0)
        && (*mbmi).skip_txfm != 0
        && (*cpi).rc.rtc_external_ratectrl == 0
        && (*cm).seg.enabled != 0
    {
        av1_cyclic_reset_segment_skip(cpi, x, mi_row, mi_col, bsize, dry_run);
    }
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        (*x).mbmi_ext_frame,
        &raw const (*x).mbmi_ext,
        av1_ref_frame_type((*(*xd).mi.read()).ref_frame.as_ptr()) as u8,
    );
    (*x).rdmult = origin_mult;
}

// SAFETY: caller guarantees `cpi` and `x` are valid, `LAST_FRAME` is present
// when `(*x).force_zeromv_skip_for_sb >= 2`, and `fn_ptr[bs].sdf` is valid.
unsafe fn get_force_zeromv_skip_flag_for_blk(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    bsize: BLOCK_SIZE,
) -> i32 {
    if (*x).force_zeromv_skip_for_sb < 2 {
        return (*x).force_zeromv_skip_for_sb;
    }
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    if bsize == (*(*cm).seq_params).sb_size {
        return 0;
    }
    let num_planes = av1_num_planes(cm);
    let xd: *const MACROBLOCKD = &raw const (*x).e_mbd;
    let thresh_y = (*cpi).zeromv_skip_thresh_exit_part[bsize as usize];
    let thresh_uv = thresh_y.wrapping_mul(3) >> 2;
    let thresh = [thresh_y, thresh_uv, thresh_uv];
    let yv12 = get_ref_frame_yv12_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    let sf = get_ref_scale_factors_const(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    let mut yv12_mb = MaybeUninit::<[buf_2d; 3]>::uninit();
    av1_setup_pred_block(xd, yv12_mb.as_mut_ptr().cast(), yv12, sf, sf, num_planes);
    for plane in 0..num_planes as usize {
        let p: *const macroblock_plane = &raw const (*x).plane[plane];
        let pd: *const macroblockd_plane = &raw const (*xd).plane[plane];
        let bs = get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
        let pred_buf = *yv12_mb.as_ptr().cast::<buf_2d>().add(plane);
        let plane_sad = (*(*cpi).ppi).fn_ptr[bs as usize]
            .sdf
            .expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            pred_buf.buf,
            pred_buf.stride,
        );
        c_assert!(
            plane < 3,
            c"plane < MAX_MB_PLANE",
            c"upstream/aom/av1/encoder/partition_search.c",
            2219,
            c"get_force_zeromv_skip_flag_for_blk"
        );
        if plane_sad >= thresh[plane] {
            return 0;
        }
    }
    1
}

// SAFETY: caller guarantees `cpi`, `tile_data`, `x`, `rd_cost`, and `ctx` are
// valid for the current block, and `(*ctx)` plane buffers cover `bsize`.
#[allow(clippy::too_many_arguments)]
unsafe fn pick_sb_modes_nonrd(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    rd_cost: *mut RD_STATS,
    bsize: BLOCK_SIZE,
    ctx: *mut PICK_MODE_CONTEXT,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    if bsize != (*(*cm).seq_params).sb_size || (*cpi).sf.rt_sf.nonrd_check_partition_split == 1 {
        av1_set_offsets(
            cpi,
            &raw const (*tile_data).tile_info,
            x,
            mi_row,
            mi_col,
            bsize,
        );
    }
    #[cfg(debug_assertions)]
    {
        c_assert!(
            (*x).last_set_offsets_loc.mi_row == mi_row
                && (*x).last_set_offsets_loc.mi_col == mi_col
                && (*x).last_set_offsets_loc.bsize == bsize,
            c"x->last_set_offsets_loc.mi_row == mi_row && x->last_set_offsets_loc.mi_col == mi_col && x->last_set_offsets_loc.bsize == bsize",
            c"upstream/aom/av1/encoder/partition_search.c",
            2269,
            c"pick_sb_modes_nonrd"
        );
    }
    let num_planes = av1_num_planes(cm) as usize;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let mbmi = (*xd).mi.read();
    let aq_mode = (*cpi).oxcf.q_cfg.aq_mode;
    let seg_skip = segfeature_active(
        &raw const (*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as SEG_LVL_FEATURES,
    ) != 0;
    wait_for_top_right_sb(
        &raw mut (*cpi).mt_info.enc_row_mt,
        &raw mut (*tile_data).row_mt_sync,
        &raw const (*tile_data).tile_info,
        (*(*cm).seq_params).sb_size,
        (*(*cm).seq_params).mib_size_log2,
        bsize,
        mi_row,
        mi_col,
    );
    attach_ctx_plane_buffers(x, xd, ctx, bsize, num_planes);
    if !seg_skip {
        (*x).force_zeromv_skip_for_blk = get_force_zeromv_skip_flag_for_blk(cpi, x, bsize);
        if (*x).force_zeromv_skip_for_blk == 0
            && ((*x).source_variance == u32::MAX || bsize < (*(*cm).seq_params).sb_size)
        {
            (*x).source_variance = av1_get_perpixel_variance_facade(
                cpi,
                xd,
                &raw const (*x).plane[0].src,
                bsize,
                AOM_PLANE_Y,
            );
        }
    }
    let orig_rdmult = (*x).rdmult;
    setup_block_rdmult(cpi, x, mi_row, mi_col, bsize, aq_mode, mbmi);
    if (*cpi).roi.enabled != 0 && (*cpi).roi.delta_qp_enabled != 0 && (*mbmi).segment_id() != 0 {
        (*x).rdmult = (*cpi).roi.rdmult_delta_qp;
    }
    av1_set_error_per_bit(&raw mut (*x).errorperbit, (*x).rdmult);
    if frame_is_intra_only(cm) != 0 {
        hybrid_intra_mode_search(cpi, x, rd_cost, bsize, ctx);
    } else {
        if seg_skip {
            (*x).force_zeromv_skip_for_blk = 1;
        }
        av1_nonrd_pick_inter_mode_sb(cpi, tile_data, x, rd_cost, bsize, ctx);
    }
    if (*cpi).sf.rt_sf.skip_cdef_sb != 0 {
        let mi_row_sb = mi_row - mi_row % MI_SIZE_64X64;
        let mi_col_sb = mi_col - mi_col % MI_SIZE_64X64;
        let mi_sb = (*cm)
            .mi_params
            .mi_grid_base
            .offset(get_mi_grid_idx(&raw const (*cm).mi_params, mi_row_sb, mi_col_sb) as isize)
            .read();
        let new_strength = core::compute_cdef_strength_for_sb(
            (*cpi).sf.rt_sf.skip_cdef_sb,
            (*mi_sb).cdef_strength(),
            seg_skip,
            (*cpi).rc.frames_since_key,
            (*cpi).rc.high_source_sad,
            (*x).color_sensitivity,
            (*x).source_variance,
            (*cpi).oxcf.speed,
            (*cm).width,
            (*cm).height,
            (*cpi).oxcf.tune_cfg.content,
            (*mbmi).mode,
        );
        (*mi_sb).set_cdef_strength(new_strength);
        (*ctx).mic.set_cdef_strength(new_strength);
    }
    (*x).rdmult = orig_rdmult;
    (*ctx).rd_stats.rate = (*rd_cost).rate;
    (*ctx).rd_stats.dist = (*rd_cost).dist;
    (*ctx).rd_stats.rdcost = (*rd_cost).rdcost;
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tile_info`, `tp`, `x`,
// `xd`, `mi_params`, and `pc_tree` are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn try_split_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tile_info: *const TileInfo,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    pl: usize,
    pc_tree: *mut PC_TREE,
) -> bool {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
    if mi_row + i32::from(mi_size_high[bsize as usize]) >= (*mi_params).mi_rows
        || mi_col + i32::from(mi_size_wide[bsize as usize]) >= (*mi_params).mi_cols
    {
        return false;
    }
    if bsize <= BLOCK_8X8 || frame_is_intra_only(cm) != 0 {
        return false;
    }
    if (*x).content_state_sb.source_sad_nonrd <= kLowSad {
        return false;
    }
    let yv12 = get_ref_frame_yv12_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    let sf = get_ref_scale_factors_const(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    let num_planes = av1_num_planes(cm);
    av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, bsize);
    av1_setup_pre_planes(xd, 0, yv12, mi_row, mi_col, sf, num_planes);
    let mut block_sad = 0i32;
    for plane in 0..num_planes as usize {
        let p: *const macroblock_plane = &raw const (*x).plane[plane];
        let pd: *const macroblockd_plane = &raw const (*xd).plane[plane];
        let bs = get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
        let plane_sad = (*(*cpi).ppi).fn_ptr[bs as usize]
            .sdf
            .expect("non-null function pointer")(
            (*p).src.buf,
            (*p).src.stride,
            (*pd).pre[0].buf,
            (*pd).pre[0].stride,
        );
        block_sad = (block_sad as u32).wrapping_add(plane_sad) as i32;
    }
    let blk_pix =
        i32::from(block_size_wide[bsize as usize]) * i32::from(block_size_high[bsize as usize]);
    if block_sad / blk_pix < 25 {
        return false;
    }
    // SAFETY: all-zero bit pattern is valid for `RD_SEARCH_MACROBLOCK_CONTEXT`
    // and required because `av1_save_context` takes array references via
    // `.as_mut_ptr()` before overwriting.
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = ::core::mem::zeroed();
    let mut none_rdc = core::invalid_rd_stats();
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, 3);
    set_txfm_context_ptrs(cm, xd, (*tile_info).tile_row, mi_row, mi_col);
    (*pc_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, bsize);
    ensure_pmc(cpi, td, xd, &raw mut (*pc_tree).none, bsize, true);
    pick_sb_modes_nonrd(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut none_rdc,
        bsize,
        (*pc_tree).none,
    );
    none_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_NONE as usize];
    none_rdc.rdcost = core::rdcost((*x).rdmult, none_rdc.rate, none_rdc.dist);
    av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, 3);
    (*pc_tree).partitioning = PARTITION_SPLIT as PARTITION_TYPE;
    let subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
    let mut split_rdc = core::init_rd_stats();
    split_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_SPLIT as usize];
    if subsize >= BLOCK_8X8 {
        split_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_NONE as usize] * 4;
    }
    ensure_pc_tree_splits(xd, pc_tree, subsize, true);
    for i in 0..SUB_PARTITIONS_SPLIT {
        let mut block_rdc = core::invalid_rd_stats();
        let x_idx = (i & 1) * hbs;
        let y_idx = (i >> 1) * hbs;
        if mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols {
            continue;
        }
        set_txfm_context_ptrs(
            cm,
            xd,
            (*tile_info).tile_row,
            mi_row + y_idx,
            mi_col + x_idx,
        );
        let child = (*pc_tree).split[i as usize];
        ensure_pmc(cpi, td, xd, &raw mut (*child).none, subsize, true);
        (*child).partitioning = PARTITION_NONE as PARTITION_TYPE;
        pick_sb_modes_nonrd(
            cpi,
            tile_data,
            x,
            mi_row + y_idx,
            mi_col + x_idx,
            &raw mut block_rdc,
            subsize,
            (*child).none,
        );
        split_rdc.rate += block_rdc.rate;
        split_rdc.dist += block_rdc.dist;
        core::rd_cost_update((*x).rdmult, &mut split_rdc);
        if none_rdc.rdcost < split_rdc.rdcost {
            break;
        }
        if i != SUB_PARTITIONS_SPLIT - 1 {
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row + y_idx,
                mi_col + x_idx,
                DRY_RUN_NORMAL as RUN_TYPE,
                subsize,
                PARTITION_NONE as PARTITION_TYPE,
                (*child).none,
                ::core::ptr::null_mut(),
            );
        }
    }
    av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, 3);
    split_rdc.rdcost = core::rdcost((*x).rdmult, split_rdc.rate, split_rdc.dist);
    split_rdc.rdcost < none_rdc.rdcost
}

// SAFETY: caller guarantees `cpi`, `x`, `pc_tree`, `(*pc_tree).none`,
// `none_rdc`, and `mi_params` are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn calc_do_split_flag(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
    pc_tree: *const PC_TREE,
    none_rdc: &RD_STATS,
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
    hbs: i32,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
) -> bool {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let xd: *const MACROBLOCKD = &raw const (*x).e_mbd;
    let seg_boosted =
        cyclic_refresh_segment_id_boosted(i32::from((*(*xd).mi.read()).segment_id())) != 0;
    let use_model_yrd_large = get_model_rd_flag(cpi, xd, bsize) != 0;
    let none_mode = (*(*pc_tree).none).mic.mode;
    if let Some(decision) = core::calc_do_split_initial(
        (*cpi).sf.rt_sf.nonrd_check_partition_merge_mode,
        (*cm).quant_params.base_qindex,
        bsize,
        (*cpi).oxcf.tune_cfg.content,
        seg_boosted,
        none_rdc.skip_txfm,
        use_model_yrd_large,
        none_mode,
    ) {
        return decision;
    }
    let subsize = get_partition_subsize(bsize, partition);
    c_assert!(
        subsize < BLOCK_SIZES_ALL,
        c"subsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        2557,
        c"calc_do_split_flag"
    );
    let src_none = (*x).plane[AOM_PLANE_Y as usize].src;
    let pred_none = (*xd).plane[AOM_PLANE_Y as usize].dst;
    let vf = (*(*cpi).ppi).fn_ptr[subsize as usize]
        .vf
        .expect("non-null function pointer");
    let mut vars = [0u32; 4];
    for (i, var_slot) in vars.iter_mut().enumerate() {
        let idx = i as i32;
        let x_idx = (idx & 1) * hbs;
        let y_idx = (idx >> 1) * hbs;
        if mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols {
            return true;
        }
        let mut src_split = MaybeUninit::<buf_2d>::uninit();
        let mut pred_split = MaybeUninit::<buf_2d>::uninit();
        setup_pred_plane(
            src_split.as_mut_ptr(),
            subsize,
            src_none.buf,
            src_none.width,
            src_none.height,
            src_none.stride,
            y_idx,
            x_idx,
            ::core::ptr::null(),
            0,
            0,
        );
        setup_pred_plane(
            pred_split.as_mut_ptr(),
            subsize,
            pred_none.buf,
            pred_none.width,
            pred_none.height,
            pred_none.stride,
            y_idx,
            x_idx,
            ::core::ptr::null(),
            0,
            0,
        );
        let src_s = src_split.assume_init();
        let pred_s = pred_split.assume_init();
        let mut mse = 0u32;
        *var_slot = vf(
            src_s.buf,
            src_s.stride,
            pred_s.buf,
            pred_s.stride,
            &raw mut mse,
        );
    }
    core::calc_do_split_from_subblock_vars(subsize, &vars)
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `mib`, `tp`, and
// `pc_tree` (including its 4 `split` children) are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn try_merge(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    pc_tree: *mut PC_TREE,
    partition: PARTITION_TYPE,
    subsize: BLOCK_SIZE,
    pl: usize,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw const (*cm).mi_params;
    let tile_info: *const TileInfo = &raw const (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let num_planes = av1_num_planes(cm);
    c_assert!(
        bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128,
        c"bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128",
        c"upstream/aom/av1/encoder/partition_search.c",
        2619,
        c"try_merge"
    );
    let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
    let mut do_split = false;
    // SAFETY: all-zero bit pattern is valid for `RD_SEARCH_MACROBLOCK_CONTEXT`
    // and required because `av1_save_context` takes array references via
    // `.as_mut_ptr()` before overwriting.
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = ::core::mem::zeroed();
    let mut split_rdc = core::invalid_rd_stats();
    let mut none_rdc = core::invalid_rd_stats();
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    set_txfm_context_ptrs(cm, xd, (*tile_info).tile_row, mi_row, mi_col);
    (*pc_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
    ensure_pmc(cpi, td, xd, &raw mut (*pc_tree).none, bsize, true);
    pick_sb_modes_nonrd(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut none_rdc,
        bsize,
        (*pc_tree).none,
    );
    none_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_NONE as usize];
    none_rdc.rdcost = core::rdcost((*x).rdmult, none_rdc.rate, none_rdc.dist);
    av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, num_planes);
    if (*cpi).sf.rt_sf.nonrd_check_partition_merge_mode < 2
        || none_rdc.skip_txfm != 1
        || u32::from((*(*pc_tree).none).mic.mode) == NEWMV
    {
        do_split = calc_do_split_flag(
            cpi, x, pc_tree, &none_rdc, mi_params, mi_row, mi_col, hbs, bsize, partition,
        );
        if do_split {
            split_rdc = core::init_rd_stats();
            split_rdc.rate += (*x).mode_costs.partition_cost[pl][PARTITION_SPLIT as usize];
            for i in 0..SUB_PARTITIONS_SPLIT {
                let mut block_rdc = core::invalid_rd_stats();
                let x_idx = (i & 1) * hbs;
                let y_idx = (i >> 1) * hbs;
                if mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols
                {
                    continue;
                }
                set_txfm_context_ptrs(
                    cm,
                    xd,
                    (*tile_info).tile_row,
                    mi_row + y_idx,
                    mi_col + x_idx,
                );
                let child = (*pc_tree).split[i as usize];
                ensure_pmc(cpi, td, xd, &raw mut (*child).none, subsize, true);
                (*child).partitioning = PARTITION_NONE as PARTITION_TYPE;
                pick_sb_modes_nonrd(
                    cpi,
                    tile_data,
                    x,
                    mi_row + y_idx,
                    mi_col + x_idx,
                    &raw mut block_rdc,
                    subsize,
                    (*child).none,
                );
                split_rdc.rate += block_rdc.rate;
                split_rdc.dist += block_rdc.dist;
                core::rd_cost_update((*x).rdmult, &mut split_rdc);
                if none_rdc.rdcost < split_rdc.rdcost {
                    break;
                }
                if i != SUB_PARTITIONS_SPLIT - 1 {
                    encode_b_nonrd(
                        cpi,
                        tile_data,
                        td,
                        tp,
                        mi_row + y_idx,
                        mi_col + x_idx,
                        DRY_RUN_NORMAL as RUN_TYPE,
                        subsize,
                        PARTITION_NONE as PARTITION_TYPE,
                        (*child).none,
                        ::core::ptr::null_mut(),
                    );
                }
            }
            av1_restore_context(x, &raw const x_ctx, mi_row, mi_col, bsize, num_planes);
            split_rdc.rdcost = core::rdcost((*x).rdmult, split_rdc.rate, split_rdc.dist);
        }
    }
    if none_rdc.rdcost < split_rdc.rdcost {
        if do_split {
            (*x).reuse_inter_pred = false;
        }
        (*mib.read()).bsize = bsize;
        (*pc_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
        encode_b_nonrd(
            cpi,
            tile_data,
            td,
            tp,
            mi_row,
            mi_col,
            OUTPUT_ENABLED as RUN_TYPE,
            bsize,
            partition,
            (*pc_tree).none,
            ::core::ptr::null_mut(),
        );
    } else {
        (*mib.read()).bsize = subsize;
        (*pc_tree).partitioning = PARTITION_SPLIT as PARTITION_TYPE;
        (*x).reuse_inter_pred = false;
        for i in 0..SUB_PARTITIONS_SPLIT {
            let x_idx = (i & 1) * hbs;
            let y_idx = (i >> 1) * hbs;
            if mi_row + y_idx >= (*mi_params).mi_rows || mi_col + x_idx >= (*mi_params).mi_cols {
                continue;
            }
            let child = (*pc_tree).split[i as usize];
            ensure_pmc(cpi, td, xd, &raw mut (*child).none, subsize, false);
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row + y_idx,
                mi_col + x_idx,
                OUTPUT_ENABLED as RUN_TYPE,
                subsize,
                PARTITION_NONE as PARTITION_TYPE,
                (*child).none,
                ::core::ptr::null_mut(),
            );
        }
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, and `mib` (covering the
// `bs x bs` MI grid of `(mi_row, mi_col, bsize)` inside the frame) are valid.
unsafe fn direct_partition_merging(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw const (*cm).mi_params;
    let tile_info: *const TileInfo = &raw const (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bs = i32::from(mi_size_wide[bsize as usize]);
    let hbs = bs / 2;
    let partition = if bsize >= BLOCK_8X8 {
        get_partition(cm, mi_row, mi_col, bsize)
    } else {
        PARTITION_NONE as PARTITION_TYPE
    };
    let subsize = get_partition_subsize(bsize, partition);
    let mi_stride = (*mi_params).mi_stride;
    let read_sub = |ptr: *mut MB_MODE_INFO| core::DirectMergeSubblock {
        bsize: (*ptr).bsize,
        skip_txfm: (*ptr).skip_txfm,
        ref_frame: (*ptr).ref_frame,
        mode: (*ptr).mode,
        mv0_as_int: (*ptr).mv[0].as_int,
        motion_mode: (*ptr).motion_mode,
        interp_filters_as_int: (*ptr).interp_filters.as_int,
        segment_id: (*ptr).segment_id(),
    };
    let m0 = mib.read();
    let blocks = [
        read_sub(m0),
        read_sub(mib.offset(hbs as isize).read()),
        read_sub(mib.offset((hbs * mi_stride) as isize).read()),
        read_sub(mib.offset((hbs * mi_stride + hbs) as isize).read()),
    ];
    if !core::check_direct_merge_eligible(subsize, &blocks) {
        return;
    }
    let orig_bsize = (*m0).bsize;
    let orig_partition = (*m0).partition;
    (*m0).bsize = bsize;
    (*m0).partition = PARTITION_NONE as PARTITION_TYPE;
    (*m0).skip_txfm = 1;
    av1_set_offsets_without_segment_id(cpi, tile_info, x, mi_row, mi_col, bsize);
    let ref_frame = (*m0).ref_frame[0];
    let mut frame_mv = [[int_mv {
        as_int: INVALID_MV as u32,
    }; 8]; 25];
    // SAFETY: all-zero bit pattern is valid for `buf_2d` (raw pointers and
    // integers) and required because `find_predictors` takes array references
    // via `.as_mut_ptr()` before overwriting entries.
    let mut yv12_mb: [[buf_2d; 3]; 8] = ::core::mem::zeroed();
    let mut use_scaled_ref = false;
    (*x).color_sensitivity = (*x).color_sensitivity_sb;
    let skip_pred_mv = i32::from(
        (*x).nonrd_prune_ref_frame_search > 2
            && (*x).color_sensitivity[0] != 2
            && (*x).color_sensitivity[1] != 2,
    );
    find_predictors(
        cpi,
        x,
        ref_frame,
        frame_mv.as_mut_ptr(),
        yv12_mb.as_mut_ptr(),
        bsize,
        0,
        skip_pred_mv,
        &raw mut use_scaled_ref,
    );
    let pred_mv = frame_mv[NEARESTMV as usize][ref_frame as usize].as_mv;
    if pred_mv.row != (*m0).mv[0].as_mv.row || pred_mv.col != (*m0).mv[0].as_mv.col {
        (*m0).bsize = orig_bsize;
        (*m0).partition = orig_partition;
        av1_set_offsets_without_segment_id(cpi, tile_info, x, mi_row, mi_col, orig_bsize);
        find_predictors(
            cpi,
            x,
            ref_frame,
            frame_mv.as_mut_ptr(),
            yv12_mb.as_mut_ptr(),
            orig_bsize,
            0,
            skip_pred_mv,
            &raw mut use_scaled_ref,
        );
        return;
    }
    let sf = get_ref_scale_factors(cm, ref_frame);
    let is_scaled = av1_is_scaled(sf) != 0;
    let mv0 = (*m0).mv[0].as_mv;
    if let Some(start_plane) = core::direct_merge_inter_pred_start_plane(
        (*(*cpi).ppi).use_svc,
        is_scaled,
        mv0.row,
        mv0.col,
    ) {
        let num_planes = av1_num_planes(cm);
        set_ref_ptrs(cm, xd, ref_frame, (*m0).ref_frame[1]);
        let cfg = get_ref_frame_yv12_buf(cm, ref_frame);
        av1_setup_pre_planes(
            xd,
            0,
            cfg,
            mi_row,
            mi_col,
            (*xd).block_ref_scale_factors[0],
            num_planes,
        );
        av1_enc_build_inter_predictor(
            cm,
            xd,
            mi_row,
            mi_col,
            ::core::ptr::null(),
            bsize,
            start_plane,
            num_planes - 1,
        );
    }
    av1_copy_mbmi_ext_to_mbmi_ext_frame(
        (*x).mbmi_ext_frame,
        &raw const (*x).mbmi_ext,
        av1_ref_frame_type((*m0).ref_frame.as_ptr()) as u8,
    );
    let this_subsize = get_partition_subsize(bsize, (*m0).partition);
    update_ext_partition_context(xd, mi_row, mi_col, this_subsize, bsize, (*m0).partition);
    let num_planes = av1_num_planes(cm);
    av1_reset_entropy_context(xd, bsize, num_planes);
    let tx_size = core::resolve_block_tx_size(
        true,
        (*xd).lossless[(*m0).segment_id() as usize] != 0,
        bsize,
        (*m0).tx_size,
        (*x).txfm_search_params.tx_mode_search_type,
        false,
    );
    (*m0).tx_size = tx_size;
    (*m0).inter_tx_size = [tx_size; 16];
    set_txfm_context_ptrs(cm, xd, (*tile_info).tile_row, mi_row, mi_col);
    set_txfm_ctxs(
        tx_size,
        i32::from((*xd).width),
        i32::from((*xd).height),
        i32::from((*m0).skip_txfm != 0 && is_inter_block(m0) != 0),
        xd,
    );
    for y in 0..bs {
        for x_idx in 0..bs {
            mib.offset((x_idx + y * mi_stride) as isize).write(m0);
        }
    }
    (*m0).num_proj_ref = 0;
    if warped_motion_update_num_proj_ref(cpi, m0) != 0 {
        let mut pts = [0i32; 16];
        let mut pts_inref = [0i32; 16];
        (*m0).num_proj_ref = av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `mib`, `tp`, and
// `pc_tree` are valid for the square block `(mi_row, mi_col, bsize)`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_nonrd_use_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    pc_tree: *mut PC_TREE,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *const CommonModeInfoParams = &raw const (*cm).mi_params;
    let tile_info: *const TileInfo = &raw const (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    c_assert!(
        bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128,
        c"bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128",
        c"upstream/aom/av1/encoder/partition_search.c",
        2980,
        c"av1_nonrd_use_partition"
    );
    let bs = i32::from(mi_size_wide[bsize as usize]);
    let hbs = bs / 2;
    let mut partition = if bsize >= BLOCK_8X8 {
        get_partition(cm, mi_row, mi_col, bsize)
    } else {
        PARTITION_NONE as PARTITION_TYPE
    };
    let mut subsize = get_partition_subsize(bsize, partition);
    c_assert!(
        subsize <= BLOCK_LARGEST,
        c"subsize <= BLOCK_LARGEST",
        c"upstream/aom/av1/encoder/partition_search.c",
        2987,
        c"av1_nonrd_use_partition"
    );
    let pl = if bsize >= BLOCK_8X8 {
        partition_plane_context(xd, mi_row, mi_col, bsize) as usize
    } else {
        0
    };
    let mut dummy_cost = core::invalid_rd_stats();
    if mi_row >= (*mi_params).mi_rows || mi_col >= (*mi_params).mi_cols {
        return;
    }
    c_assert!(
        mi_size_wide[bsize as usize] == mi_size_high[bsize as usize],
        c"mi_size_wide[bsize] == mi_size_high[bsize]",
        c"upstream/aom/av1/encoder/partition_search.c",
        2997,
        c"av1_nonrd_use_partition"
    );
    set_txfm_context_ptrs(cm, xd, (*tile_info).tile_row, mi_row, mi_col);
    set_mode_eval_params(cpi, x, DEFAULT_EVAL as MODE_EVAL_TYPE);
    (*x).reuse_inter_pred = (*cpi).sf.rt_sf.reuse_inter_pred_nonrd != 0;
    let mut change_none_to_split = false;
    if u32::from(partition) == PARTITION_NONE && (*cpi).sf.rt_sf.nonrd_check_partition_split == 1 {
        change_none_to_split = try_split_partition(
            cpi, td, tile_data, tile_info, tp, x, xd, mi_params, mi_row, mi_col, bsize, pl, pc_tree,
        );
        if change_none_to_split {
            partition = PARTITION_SPLIT as PARTITION_TYPE;
            subsize = get_partition_subsize(bsize, partition);
            c_assert!(
                subsize <= BLOCK_LARGEST,
                c"subsize <= BLOCK_LARGEST",
                c"upstream/aom/av1/encoder/partition_search.c",
                3018,
                c"av1_nonrd_use_partition"
            );
        }
    }
    (*pc_tree).partitioning = partition;
    match u32::from(partition) {
        PARTITION_NONE => {
            ensure_pmc(cpi, td, xd, &raw mut (*pc_tree).none, bsize, true);
            pick_sb_modes_nonrd(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut dummy_cost,
                bsize,
                (*pc_tree).none,
            );
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                OUTPUT_ENABLED as RUN_TYPE,
                bsize,
                partition,
                (*pc_tree).none,
                ::core::ptr::null_mut(),
            );
        }
        PARTITION_VERT => {
            for i in 0..SUB_PARTITIONS_RECT as usize {
                if (*pc_tree).vertical[i].is_null() {
                    (*pc_tree).vertical[i] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if (*pc_tree).vertical[i].is_null() {
                        aom_internal_error(
                            (*xd).error_info,
                            AOM_CODEC_MEM_ERROR,
                            c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
                        );
                    }
                } else {
                    av1_reset_pmc((*pc_tree).vertical[i]);
                }
            }
            pick_sb_modes_nonrd(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut dummy_cost,
                subsize,
                (*pc_tree).vertical[0],
            );
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                OUTPUT_ENABLED as RUN_TYPE,
                subsize,
                PARTITION_VERT as PARTITION_TYPE,
                (*pc_tree).vertical[0],
                ::core::ptr::null_mut(),
            );
            if mi_col + hbs < (*mi_params).mi_cols && bsize > BLOCK_8X8 {
                pick_sb_modes_nonrd(
                    cpi,
                    tile_data,
                    x,
                    mi_row,
                    mi_col + hbs,
                    &raw mut dummy_cost,
                    subsize,
                    (*pc_tree).vertical[1],
                );
                encode_b_nonrd(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row,
                    mi_col + hbs,
                    OUTPUT_ENABLED as RUN_TYPE,
                    subsize,
                    PARTITION_VERT as PARTITION_TYPE,
                    (*pc_tree).vertical[1],
                    ::core::ptr::null_mut(),
                );
            }
        }
        PARTITION_HORZ => {
            for i in 0..SUB_PARTITIONS_RECT as usize {
                if (*pc_tree).horizontal[i].is_null() {
                    (*pc_tree).horizontal[i] =
                        av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
                    if (*pc_tree).horizontal[i].is_null() {
                        aom_internal_error(
                            (*xd).error_info,
                            AOM_CODEC_MEM_ERROR,
                            c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
                        );
                    }
                } else {
                    av1_reset_pmc((*pc_tree).horizontal[i]);
                }
            }
            pick_sb_modes_nonrd(
                cpi,
                tile_data,
                x,
                mi_row,
                mi_col,
                &raw mut dummy_cost,
                subsize,
                (*pc_tree).horizontal[0],
            );
            encode_b_nonrd(
                cpi,
                tile_data,
                td,
                tp,
                mi_row,
                mi_col,
                OUTPUT_ENABLED as RUN_TYPE,
                subsize,
                PARTITION_HORZ as PARTITION_TYPE,
                (*pc_tree).horizontal[0],
                ::core::ptr::null_mut(),
            );
            if mi_row + hbs < (*mi_params).mi_rows && bsize > BLOCK_8X8 {
                pick_sb_modes_nonrd(
                    cpi,
                    tile_data,
                    x,
                    mi_row + hbs,
                    mi_col,
                    &raw mut dummy_cost,
                    subsize,
                    (*pc_tree).horizontal[1],
                );
                encode_b_nonrd(
                    cpi,
                    tile_data,
                    td,
                    tp,
                    mi_row + hbs,
                    mi_col,
                    OUTPUT_ENABLED as RUN_TYPE,
                    subsize,
                    PARTITION_HORZ as PARTITION_TYPE,
                    (*pc_tree).horizontal[1],
                    ::core::ptr::null_mut(),
                );
            }
        }
        PARTITION_SPLIT => {
            ensure_pc_tree_splits(xd, pc_tree, subsize, true);
            if (*cpi).sf.rt_sf.nonrd_check_partition_merge_mode != 0
                && av1_is_leaf_split_partition(cm, mi_row, mi_col, bsize) != 0
                && frame_is_intra_only(cm) == 0
                && bsize <= BLOCK_64X64
            {
                try_merge(
                    cpi, td, tile_data, mib, tp, mi_row, mi_col, bsize, pc_tree, partition,
                    subsize, pl,
                );
            } else {
                for i in 0..SUB_PARTITIONS_SPLIT {
                    let x_idx = (i & 1) * hbs;
                    let y_idx = (i >> 1) * hbs;
                    let jj = i >> 1;
                    let ii = i & 1;
                    if mi_row + y_idx >= (*mi_params).mi_rows
                        || mi_col + x_idx >= (*mi_params).mi_cols
                    {
                        continue;
                    }
                    av1_nonrd_use_partition(
                        cpi,
                        td,
                        tile_data,
                        mib.offset((jj * hbs * (*mi_params).mi_stride + ii * hbs) as isize),
                        tp,
                        mi_row + y_idx,
                        mi_col + x_idx,
                        subsize,
                        (*pc_tree).split[i as usize],
                    );
                }
                if !change_none_to_split
                    && frame_is_intra_only(cm) == 0
                    && (*tile_data).allow_update_cdf == 0
                    && (*cpi).sf.rt_sf.partition_direct_merging != 0
                    && (*x).mode_costs.partition_cost[pl][PARTITION_NONE as usize]
                        < (*x).mode_costs.partition_cost[pl][PARTITION_SPLIT as usize]
                    && mi_row + bs <= (*mi_params).mi_rows
                    && mi_col + bs <= (*mi_params).mi_cols
                {
                    direct_partition_merging(cpi, td, tile_data, mib, mi_row, mi_col, bsize);
                }
            }
        }
        PARTITION_VERT_A | PARTITION_VERT_B | PARTITION_HORZ_A | PARTITION_HORZ_B
        | PARTITION_HORZ_4 | PARTITION_VERT_4 => {
            c_assert!(
                false,
                c"0 && \"Cannot handle extended partition types\"",
                c"upstream/aom/av1/encoder/partition_search.c",
                3135,
                c"av1_nonrd_use_partition"
            );
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/partition_search.c",
                3136,
                c"av1_nonrd_use_partition"
            );
        }
        _ => {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/partition_search.c",
                3136,
                c"av1_nonrd_use_partition"
            );
        }
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, and `this_ctx` are
// valid for the subblock `(mi_row, mi_col, subsize)`.
#[allow(clippy::too_many_arguments)]
unsafe fn rd_try_subblock(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    is_last: bool,
    mi_row: i32,
    mi_col: i32,
    subsize: BLOCK_SIZE,
    mut best_rdcost: RD_STATS,
    sum_rdc: &mut RD_STATS,
    partition: PARTITION_TYPE,
    this_ctx: *mut PICK_MODE_CONTEXT,
) -> bool {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let orig_mult = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        subsize,
        NO_AQ as AQ_MODE,
        ::core::ptr::null_mut(),
    );
    core::rd_cost_update((*x).rdmult, &mut best_rdcost);
    let rdcost_remaining = core::rd_stats_subtraction((*x).rdmult, &best_rdcost, sum_rdc);
    let mut this_rdc = core::invalid_rd_stats();
    pick_sb_modes(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut this_rdc,
        partition,
        subsize,
        this_ctx,
        rdcost_remaining,
    );
    if this_rdc.rate == i32::MAX {
        sum_rdc.rdcost = i64::MAX;
    } else {
        sum_rdc.rate += this_rdc.rate;
        sum_rdc.dist += this_rdc.dist;
        core::rd_cost_update((*x).rdmult, sum_rdc);
    }
    if sum_rdc.rdcost >= best_rdcost.rdcost {
        (*x).rdmult = orig_mult;
        return false;
    }
    if !is_last {
        av1_update_state(
            cpi,
            td,
            this_ctx,
            mi_row,
            mi_col,
            subsize,
            DRY_RUN_NORMAL as RUN_TYPE,
        );
        encode_superblock(
            cpi,
            tile_data,
            td,
            tp,
            DRY_RUN_NORMAL as RUN_TYPE,
            subsize,
            ::core::ptr::null_mut(),
        );
    }
    (*x).rdmult = orig_mult;
    true
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, `pc_tree`, and all
// 3 `ctxs` pointers are valid for the AB partition; `mode_cache` pointers are
// null or valid.
#[allow(clippy::too_many_arguments)]
unsafe fn rd_test_partition3(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    pc_tree: *mut PC_TREE,
    best_rdc: &mut RD_STATS,
    ctxs: *mut *mut PICK_MODE_CONTEXT,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    partition: PARTITION_TYPE,
    ab_subsize: &[BLOCK_SIZE; 3],
    ab_mi_pos: &[[i32; 2]; 3],
    mode_cache: &[*const MB_MODE_INFO; 3],
) -> bool {
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *const MACROBLOCKD = &raw const (*x).e_mbd;
    let pl = partition_plane_context(xd, mi_row, mi_col, bsize) as usize;
    let mut sum_rdc = core::init_rd_stats();
    sum_rdc.rate = (*x).mode_costs.partition_cost[pl][partition as usize];
    sum_rdc.rdcost = core::rdcost((*x).rdmult, sum_rdc.rate, 0);
    for i in 0..SUB_PARTITIONS_AB as usize {
        if !mode_cache[i].is_null() {
            (*x).use_mb_mode_cache = 1;
            (*x).mb_mode_cache = mode_cache[i];
        }
        let ok = rd_try_subblock(
            cpi,
            td,
            tile_data,
            tp,
            i == (SUB_PARTITIONS_AB as usize - 1),
            ab_mi_pos[i][0],
            ab_mi_pos[i][1],
            ab_subsize[i],
            *best_rdc,
            &mut sum_rdc,
            partition,
            ctxs.add(i).read(),
        );
        (*x).use_mb_mode_cache = 0;
        (*x).mb_mode_cache = ::core::ptr::null();
        if !ok {
            return false;
        }
    }
    core::rd_cost_update((*x).rdmult, &mut sum_rdc);
    if sum_rdc.rdcost >= best_rdc.rdcost {
        return false;
    }
    sum_rdc.rdcost = core::rdcost((*x).rdmult, sum_rdc.rate, sum_rdc.dist);
    if sum_rdc.rdcost >= best_rdc.rdcost {
        return false;
    }
    *best_rdc = sum_rdc;
    (*pc_tree).partitioning = partition;
    true
}

// SAFETY: caller guarantees `x` and `cpi` are valid, and `(*x).e_mbd` has
// initialized plane subsampling and partition contexts.
unsafe fn init_partition_search_state_params(
    x: *mut MACROBLOCK,
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
) -> PartitionSearchState {
    let xd: *const MACROBLOCKD = &raw const (*x).e_mbd;
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let intra_part_info: *mut PartitionSearchInfo = &raw mut (*x).part_search_info;
    if frame_is_intra_only(cm) != 0 && bsize == BLOCK_64X64 {
        (*intra_part_info).quad_tree_idx = 0;
        (*intra_part_info).cnn_output_valid = 0;
    }
    let pl_ctx_idx = if bsize >= BLOCK_8X8 {
        partition_plane_context(xd, mi_row, mi_col, bsize)
    } else {
        0
    };
    let partition_cost = (*x).mode_costs.partition_cost[pl_ctx_idx as usize].as_mut_ptr();
    core::build_partition_search_state(
        mi_row,
        mi_col,
        bsize,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        (*x).sb_enc.min_partition_size,
        pl_ctx_idx,
        (*xd).plane[1].subsampling_x,
        (*xd).plane[1].subsampling_y,
        (*cpi).oxcf.part_cfg.enable_rect_partitions,
        intra_part_info,
        partition_cost,
    )
}

// SAFETY: caller guarantees `cm` is valid and `(*cm).fc` has initialized
// `partition_cdf` at `state.pl_ctx_idx`.
unsafe fn set_partition_cost_for_edge_blk(cm: *const AV1_COMMON, state: &mut PartitionSearchState) {
    let blk_params = state.part_blk_params;
    c_assert!(
        blk_params.bsize_at_least_8x8 != 0 && state.pl_ctx_idx >= 0,
        c"blk_params.bsize_at_least_8x8 && part_search_state->pl_ctx_idx >= 0",
        c"upstream/aom/av1/encoder/partition_search.c",
        3423,
        c"set_partition_cost_for_edge_blk"
    );
    let partition_cdf = (*(*cm).fc).partition_cdf[state.pl_ctx_idx as usize].as_ptr();
    let max_cost = av1_cost_symbol(0);
    state.tmp_partition_cost.fill(max_cost);
    if blk_params.has_cols != 0 {
        let mut bot_cdf = [0 as aom_cdf_prob; 2];
        partition_gather_vert_alike(bot_cdf.as_mut_ptr(), partition_cdf, blk_params.bsize);
        const BOT_INV_MAP: [i32; 2] = [PARTITION_HORZ as i32, PARTITION_SPLIT as i32];
        av1_cost_tokens_from_cdf(
            state.tmp_partition_cost.as_mut_ptr(),
            bot_cdf.as_ptr(),
            BOT_INV_MAP.as_ptr(),
        );
    } else if blk_params.has_rows != 0 {
        let mut rhs_cdf = [0 as aom_cdf_prob; 2];
        partition_gather_horz_alike(rhs_cdf.as_mut_ptr(), partition_cdf, blk_params.bsize);
        const RHS_INV_MAP: [i32; 2] = [PARTITION_VERT as i32, PARTITION_SPLIT as i32];
        av1_cost_tokens_from_cdf(
            state.tmp_partition_cost.as_mut_ptr(),
            rhs_cdf.as_ptr(),
            RHS_INV_MAP.as_ptr(),
        );
    } else {
        state.tmp_partition_cost[PARTITION_SPLIT as usize] = 0;
    }
    // Leave `partition_cost` null to signal that edge-block costs live in
    // `state.tmp_partition_cost`, avoiding a self-referential pointer that
    // `&mut PartitionSearchState` reborrows would invalidate under Stacked
    // Borrows. All reads go through `read_partition_cost`.
    state.partition_cost = ::core::ptr::null_mut();
}

// SAFETY: caller guarantees that when `state.partition_cost` is non-null it
// points to a valid `PARTITION_TYPES` (10-element) array in
// `(*x).mode_costs.partition_cost`; when null, edge-block costs live in
// `state.tmp_partition_cost` (`[i32; 4]`) and `partition_type < 4`.
#[inline]
unsafe fn read_partition_cost(state: &PartitionSearchState, partition_type: u32) -> i32 {
    if state.partition_cost.is_null() {
        state.tmp_partition_cost[partition_type as usize]
    } else {
        state.partition_cost.add(partition_type as usize).read()
    }
}

// SAFETY: caller guarantees `cpi`, `tile_data`, `x`, and `cur_partition_ctx`
// are valid for the rectangular subblock `(mi_row, mi_col, bsize)`.
#[allow(clippy::too_many_arguments)]
unsafe fn rd_pick_rect_partition(
    cpi: *mut AV1_COMP,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    cur_partition_ctx: *mut PICK_MODE_CONTEXT,
    state: &mut PartitionSearchState,
    best_rdc: &RD_STATS,
    idx: usize,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    partition_type: PARTITION_TYPE,
) {
    let best_remain_rdcost = core::rd_stats_subtraction((*x).rdmult, best_rdc, &state.sum_rdc);
    pick_sb_modes(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut state.this_rdc,
        partition_type,
        bsize,
        cur_partition_ctx,
        best_remain_rdcost,
    );
    core::rd_cost_update((*x).rdmult, &mut state.this_rdc);
    if state.this_rdc.rate == i32::MAX {
        state.sum_rdc.rdcost = i64::MAX;
    } else {
        state.sum_rdc.rate += state.this_rdc.rate;
        state.sum_rdc.dist += state.this_rdc.dist;
        core::rd_cost_update((*x).rdmult, &mut state.sum_rdc);
    }
    let rect_part = if u32::from(partition_type) == PARTITION_HORZ {
        HORZ as usize
    } else {
        VERT as usize
    };
    state.rect_part_rd[rect_part][idx] = state.this_rdc.rdcost;
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, `x`, `pc_tree`,
// `x_ctx` (initialized by `av1_save_context`), and optional
// `rect_part_win_info` are valid for the current block.
#[allow(clippy::too_many_arguments)]
unsafe fn rectangular_partition_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    x_ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    state: &mut PartitionSearchState,
    best_rdc: &mut RD_STATS,
    rect_part_win_info: *mut RD_RECT_PART_WIN_INFO,
    start_type: RECT_PART_TYPE,
    end_type: RECT_PART_TYPE,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let blk_params = state.part_blk_params;
    const RECT_PARTITION_TYPE: [PARTITION_TYPE; 2] = [
        PARTITION_HORZ as PARTITION_TYPE,
        PARTITION_VERT as PARTITION_TYPE,
    ];
    let mi_pos_rect = core::rect_partition_mi_positions(&blk_params);
    let active_edge_fn: [active_edge_info; 2] = [Some(av1_active_h_edge), Some(av1_active_v_edge)];
    let is_not_edge_block = [blk_params.has_rows != 0, blk_params.has_cols != 0];
    let cur_ctx: [[*mut *mut PICK_MODE_CONTEXT; 2]; 2] = [
        [
            &raw mut (*pc_tree).horizontal[0],
            &raw mut (*pc_tree).horizontal[1],
        ],
        [
            &raw mut (*pc_tree).vertical[0],
            &raw mut (*pc_tree).vertical[1],
        ],
    ];
    for i in (start_type as usize)..=(end_type as usize) {
        c_assert!(
            (*cpi).oxcf.part_cfg.enable_rect_partitions || state.partition_rect_allowed[i] == 0,
            c"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part_search_state->partition_rect_allowed[i])",
            c"upstream/aom/av1/encoder/partition_search.c",
            3571,
            c"rectangular_partition_search"
        );
        let allowed = state.terminate_partition_search == 0
            && state.partition_rect_allowed[i] != 0
            && state.prune_rect_part[i] == 0
            && (state.do_rectangular_split != 0
                || active_edge_fn[i].expect("non-null function pointer")(
                    cpi,
                    mi_pos_rect[i][0][i],
                    blk_params.mi_step,
                ) != 0);
        if !allowed {
            continue;
        }
        let partition_type = RECT_PARTITION_TYPE[i];
        let subsize = get_partition_subsize(blk_params.bsize, partition_type);
        c_assert!(
            subsize <= BLOCK_LARGEST,
            c"blk_params.subsize <= BLOCK_LARGEST",
            c"upstream/aom/av1/encoder/partition_search.c",
            3583,
            c"rectangular_partition_search"
        );
        state.sum_rdc = core::init_rd_stats();
        for j in 0..SUB_PARTITIONS_RECT as usize {
            ensure_pmc(
                cpi,
                td,
                &raw const (*x).e_mbd,
                cur_ctx[i][j],
                subsize,
                false,
            );
        }
        state.sum_rdc.rate = read_partition_cost(state, u32::from(partition_type));
        state.sum_rdc.rdcost = core::rdcost((*x).rdmult, state.sum_rdc.rate, 0);
        rd_pick_rect_partition(
            cpi,
            tile_data,
            x,
            cur_ctx[i][0].read(),
            state,
            best_rdc,
            0,
            mi_pos_rect[i][0][0],
            mi_pos_rect[i][0][1],
            subsize,
            partition_type,
        );
        if state.sum_rdc.rdcost < best_rdc.rdcost && is_not_edge_block[i] {
            let first_ctx = cur_ctx[i][0].read();
            let mbmi = &raw const (*first_ctx).mic;
            if core::ctx_ready_for_reuse((*mbmi).palette_mode_info.palette_size, (*mbmi).uv_mode) {
                state.is_rect_ctx_is_ready[i] = 1;
            }
            av1_update_state(
                cpi,
                td,
                first_ctx,
                blk_params.mi_row,
                blk_params.mi_col,
                subsize,
                DRY_RUN_NORMAL as RUN_TYPE,
            );
            encode_superblock(
                cpi,
                tile_data,
                td,
                tp,
                DRY_RUN_NORMAL as RUN_TYPE,
                subsize,
                ::core::ptr::null_mut(),
            );
            rd_pick_rect_partition(
                cpi,
                tile_data,
                x,
                cur_ctx[i][1].read(),
                state,
                best_rdc,
                1,
                mi_pos_rect[i][1][0],
                mi_pos_rect[i][1][1],
                subsize,
                partition_type,
            );
        }
        if state.sum_rdc.rdcost < best_rdc.rdcost {
            state.sum_rdc.rdcost =
                core::rdcost((*x).rdmult, state.sum_rdc.rate, state.sum_rdc.dist);
            if state.sum_rdc.rdcost < best_rdc.rdcost {
                *best_rdc = state.sum_rdc;
                state.found_best_partition = true;
                (*pc_tree).partitioning = partition_type;
            }
        } else if !rect_part_win_info.is_null() {
            (*rect_part_win_info).rect_part_win[i] = 0;
        }
        av1_restore_context(
            x,
            x_ctx,
            blk_params.mi_row,
            blk_params.mi_col,
            blk_params.bsize,
            av1_num_planes(cm),
        );
    }
}

// SAFETY: caller guarantees `pc_tree` and its child pointers (when non-null)
// are valid.
#[inline]
unsafe fn build_ab_mode_cache(
    pc_tree: *const PC_TREE,
    ab_part_type: AB_PART_TYPE,
) -> [*const MB_MODE_INFO; 3] {
    let from_ctx = |ctx: *const PICK_MODE_CONTEXT| -> *const MB_MODE_INFO {
        if !ctx.is_null() && (*ctx).rd_stats.rate < i32::MAX {
            &raw const (*ctx).mic
        } else {
            ::core::ptr::null()
        }
    };
    let from_tree = |tree: *const PC_TREE| -> *const MB_MODE_INFO {
        if !tree.is_null() {
            from_ctx((*tree).none)
        } else {
            ::core::ptr::null()
        }
    };
    match u32::from(ab_part_type) {
        HORZ_A => [
            from_tree((*pc_tree).split[0]),
            from_tree((*pc_tree).split[1]),
            from_ctx((*pc_tree).horizontal[1]),
        ],
        HORZ_B => [
            from_ctx((*pc_tree).horizontal[0]),
            from_tree((*pc_tree).split[2]),
            from_tree((*pc_tree).split[3]),
        ],
        VERT_A => [
            from_tree((*pc_tree).split[0]),
            from_tree((*pc_tree).split[2]),
            from_ctx((*pc_tree).vertical[1]),
        ],
        VERT_B => [
            from_ctx((*pc_tree).vertical[0]),
            from_tree((*pc_tree).split[1]),
            from_tree((*pc_tree).split[3]),
        ],
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid ab partition type!\\n\"",
                c"upstream/aom/av1/encoder/partition_search.c",
                3766,
                c"set_mode_cache_for_partition_ab"
            );
            [::core::ptr::null(); 3]
        }
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, `x`, `x_ctx`,
// `pc_tree`, and optional `rect_part_win_info` are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn ab_partitions_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    x_ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    pc_tree: *mut PC_TREE,
    state: &mut PartitionSearchState,
    best_rdc: &mut RD_STATS,
    rect_part_win_info: *mut RD_RECT_PART_WIN_INFO,
    pb_source_variance: i32,
    ext_partition_allowed: bool,
    start_type: AB_PART_TYPE,
    end_type: AB_PART_TYPE,
) {
    if state.terminate_partition_search != 0 {
        return;
    }
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let blk_params = state.part_blk_params;
    let mut ab_partitions_allowed = [0i32; 4];
    av1_prune_ab_partitions(
        cpi,
        x,
        pc_tree,
        pb_source_variance,
        best_rdc.rdcost,
        rect_part_win_info,
        ext_partition_allowed,
        state as *mut PartitionSearchState,
        ab_partitions_allowed.as_mut_ptr(),
    );
    let is_ctx_ready =
        core::ab_ctx_ready_matrix(state.is_split_ctx_is_ready, state.is_rect_ctx_is_ready);
    let cur_part_ctxs: [*mut *mut PICK_MODE_CONTEXT; 4] = [
        (*pc_tree).horizontala.as_mut_ptr(),
        (*pc_tree).horizontalb.as_mut_ptr(),
        (*pc_tree).verticala.as_mut_ptr(),
        (*pc_tree).verticalb.as_mut_ptr(),
    ];
    let mut mode_srch_ctx: [[*mut *mut PICK_MODE_CONTEXT; 2]; 4] =
        [[::core::ptr::null_mut(); 2]; 4];
    mode_srch_ctx[HORZ_B as usize][0] = &raw mut (*pc_tree).horizontal[0];
    mode_srch_ctx[VERT_B as usize][0] = &raw mut (*pc_tree).vertical[0];
    if is_ctx_ready[HORZ_A as usize][0] != 0 {
        mode_srch_ctx[HORZ_A as usize][0] = &raw mut (*(*pc_tree).split[0]).none;
    }
    if is_ctx_ready[VERT_A as usize][0] != 0 {
        mode_srch_ctx[VERT_A as usize][0] = &raw mut (*(*pc_tree).split[0]).none;
    }
    if is_ctx_ready[HORZ_A as usize][1] != 0 {
        mode_srch_ctx[HORZ_A as usize][1] = &raw mut (*(*pc_tree).split[1]).none;
    }
    let ab_subsize = core::ab_subsizes(blk_params.bsize, blk_params.split_bsize2);
    let ab_mi_pos = core::ab_mi_positions(&blk_params);
    for ab_idx in (start_type as usize)..=(end_type as usize) {
        if ab_partitions_allowed[ab_idx] == 0 {
            continue;
        }
        let ab_part_type = ab_idx as AB_PART_TYPE;
        let part_type = (ab_idx as u32 + PARTITION_HORZ_A) as PARTITION_TYPE;
        for i in 0..SUB_PARTITIONS_AB as usize {
            let pmc = av1_alloc_pmc(cpi, ab_subsize[ab_idx][i], &raw mut (*td).shared_coeff_buf);
            cur_part_ctxs[ab_idx].add(i).write(pmc);
            if pmc.is_null() {
                aom_internal_error(
                    (*x).e_mbd.error_info,
                    AOM_CODEC_MEM_ERROR,
                    c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
                );
            }
            (*pmc).rd_mode_is_ready = 0;
        }
        if (*cpi).sf.part_sf.reuse_prev_rd_results_for_part_ab != 0 && is_ctx_ready[ab_idx][0] != 0
        {
            let dst0 = cur_part_ctxs[ab_idx].add(0).read();
            av1_copy_tree_context(dst0, mode_srch_ctx[ab_idx][0].read());
            (*dst0).mic.partition = part_type;
            (*dst0).rd_mode_is_ready = 1;
            if is_ctx_ready[ab_idx][1] != 0 {
                let dst1 = cur_part_ctxs[ab_idx].add(1).read();
                av1_copy_tree_context(dst1, mode_srch_ctx[ab_idx][1].read());
                (*dst1).mic.partition = part_type;
                (*dst1).rd_mode_is_ready = 1;
            }
        }
        let mode_cache = if (*cpi).sf.part_sf.reuse_best_prediction_for_part_ab != 0 {
            build_ab_mode_cache(pc_tree, ab_part_type)
        } else {
            [::core::ptr::null(); 3]
        };
        let found = rd_test_partition3(
            cpi,
            td,
            tile_data,
            tp,
            pc_tree,
            best_rdc,
            cur_part_ctxs[ab_idx],
            blk_params.mi_row,
            blk_params.mi_col,
            blk_params.bsize,
            part_type,
            &ab_subsize[ab_idx],
            &ab_mi_pos[ab_idx],
            &mode_cache,
        );
        state.found_best_partition |= found;
        av1_restore_context(
            x,
            x_ctx,
            blk_params.mi_row,
            blk_params.mi_col,
            blk_params.bsize,
            av1_num_planes(cm),
        );
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, `x`, `x_ctx`,
// `pc_tree`, and `cur_part_ctx` (4 writable slots) are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn rd_pick_4partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    x_ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    pc_tree: *mut PC_TREE,
    cur_part_ctx: *mut *mut PICK_MODE_CONTEXT,
    state: &mut PartitionSearchState,
    best_rdc: &mut RD_STATS,
    inc_step: [i32; 2],
    partition_type: PARTITION_TYPE,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let blk_params = state.part_blk_params;
    let mi_pos_check = [(*cm).mi_params.mi_rows, (*cm).mi_params.mi_cols];
    let part4_idx = usize::from(u32::from(partition_type) != PARTITION_HORZ_4);
    let subsize = get_partition_subsize(blk_params.bsize, partition_type);
    state.sum_rdc = core::init_rd_stats();
    state.sum_rdc.rate = read_partition_cost(state, u32::from(partition_type));
    state.sum_rdc.rdcost = core::rdcost((*x).rdmult, state.sum_rdc.rate, 0);
    for i in 0..SUB_PARTITIONS_PART4 as usize {
        let pmc = av1_alloc_pmc(cpi, subsize, &raw mut (*td).shared_coeff_buf);
        cur_part_ctx.add(i).write(pmc);
        if pmc.is_null() {
            aom_internal_error(
                (*x).e_mbd.error_info,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate PICK_MODE_CONTEXT".as_ptr(),
            );
        }
    }
    let mi_pos = core::mi_pos_partition4(inc_step, blk_params.mi_row, blk_params.mi_col);
    for (i, pos) in mi_pos.iter().enumerate() {
        if i > 0 && pos[part4_idx] >= mi_pos_check[part4_idx] {
            break;
        }
        let pmc = cur_part_ctx.add(i).read();
        (*pmc).rd_mode_is_ready = 0;
        if !rd_try_subblock(
            cpi,
            td,
            tile_data,
            tp,
            i == (SUB_PARTITIONS_PART4 as usize - 1),
            pos[0],
            pos[1],
            subsize,
            *best_rdc,
            &mut state.sum_rdc,
            partition_type,
            pmc,
        ) {
            state.sum_rdc = core::invalid_rd_stats();
            break;
        }
    }
    core::rd_cost_update((*x).rdmult, &mut state.sum_rdc);
    if state.sum_rdc.rdcost < best_rdc.rdcost {
        *best_rdc = state.sum_rdc;
        state.found_best_partition = true;
        (*pc_tree).partitioning = partition_type;
    }
    av1_restore_context(
        x,
        x_ctx,
        blk_params.mi_row,
        blk_params.mi_col,
        blk_params.bsize,
        av1_num_planes(cm),
    );
}

// SAFETY: caller guarantees `cpi`, `x`, and `sms_tree` are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn prune_part4_using_sms(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    state: &PartitionSearchState,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    part4_search_allowed: &mut [i32; 2],
) {
    if part4_search_allowed[HORZ4 as usize] == 0 || part4_search_allowed[VERT4 as usize] == 0 {
        return;
    }
    let subsize_h4 = get_partition_subsize(bsize, PARTITION_HORZ_4 as PARTITION_TYPE);
    let subsize_v4 = get_partition_subsize(bsize, PARTITION_VERT_4 as PARTITION_TYPE);
    c_assert!(
        subsize_h4 != BLOCK_INVALID,
        c"subsize_h4 != BLOCK_INVALID",
        c"upstream/aom/av1/encoder/partition_search.c",
        4072,
        c"prune_part4_using_sms"
    );
    c_assert!(
        subsize_v4 != BLOCK_INVALID,
        c"subsize_v4 != BLOCK_INVALID",
        c"upstream/aom/av1/encoder/partition_search.c",
        4073,
        c"prune_part4_using_sms"
    );
    let h_mi = i32::from(mi_size_high[bsize as usize]);
    let w_mi = i32::from(mi_size_wide[bsize as usize]);
    let ref_0 = if (*cpi).rc.is_src_frame_alt_ref != 0 {
        ALTREF_FRAME
    } else {
        LAST_FRAME
    };
    if (*cpi).ref_frame_flags & i32::from(av1_ref_frame_flag_list[ref_0 as usize]) == 0 {
        return;
    }
    let start_mv = (*sms_tree).start_mvs[ref_0 as usize];
    let mut part4_h_sse_sum = 0i64;
    let mut part4_v_sse_sum = 0i64;
    for r_idx in 0..SUB_PARTITIONS_PART4 {
        let mut sse = 0u32;
        let mut part_var = 0u32;
        av1_simple_motion_search_sse_var(
            cpi,
            x,
            mi_row + r_idx * h_mi / 4,
            mi_col,
            subsize_h4,
            ref_0,
            start_mv,
            1,
            1,
            &raw mut sse,
            &raw mut part_var,
        );
        part4_h_sse_sum += i64::from(sse);
    }
    for r_idx in 0..SUB_PARTITIONS_PART4 {
        let mut sse = 0u32;
        let mut part_var = 0u32;
        av1_simple_motion_search_sse_var(
            cpi,
            x,
            mi_row,
            mi_col + r_idx * w_mi / 4,
            subsize_v4,
            ref_0,
            start_mv,
            1,
            1,
            &raw mut sse,
            &raw mut part_var,
        );
        part4_v_sse_sum += i64::from(sse);
    }
    core::prune_part4_from_sms_sse(
        read_partition_cost(state, PARTITION_HORZ_4),
        read_partition_cost(state, PARTITION_VERT_4),
        (*x).rdmult,
        part4_h_sse_sum,
        part4_v_sse_sum,
        part4_search_allowed,
    );
}

// SAFETY: caller guarantees `cpi`, `x`, `pc_tree`, and `sms_tree` (when SMS
// pruning is enabled) are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn prune_4_way_partition_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    state: &mut PartitionSearchState,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    best_rdc: &RD_STATS,
    pb_source_variance: i32,
    prune_ext_part_state: bool,
    mi_row: i32,
    mi_col: i32,
    part4_search_allowed: &mut [i32; 2],
) {
    let blk_params = state.part_blk_params;
    let bsize = blk_params.bsize;
    let enable_1to4 = (*cpi).oxcf.part_cfg.enable_1to4_partitions;
    if best_rdc.rdcost == i64::MAX && enable_1to4 && bsize != BLOCK_128X128 {
        return;
    }
    let Some(partition4_allowed) = core::compute_initial_part4_allowed(
        &blk_params,
        state.do_rectangular_split,
        state.partition_rect_allowed,
        state.ss_x,
        state.ss_y,
        enable_1to4,
        (*cpi).sf.part_sf.ext_partition_eval_thresh,
        (*cpi).sf.part_sf.ext_part_eval_based_on_cur_best,
        (*cpi).sf.part_sf.prune_part4_search,
        (*cpi).sf.part_sf.prune_ext_partition_types_search_level,
        (*x).must_find_valid_partition,
        (*pc_tree).partitioning,
        prune_ext_part_state,
        part4_search_allowed,
    ) else {
        return;
    };
    if (*cpi).sf.part_sf.ml_prune_partition != 0
        && partition4_allowed
        && state.partition_rect_allowed[HORZ as usize] != 0
        && state.partition_rect_allowed[VERT as usize] != 0
    {
        av1_ml_prune_4_partition(
            cpi,
            x,
            (*pc_tree).partitioning as i32,
            best_rdc.rdcost,
            state as *mut PartitionSearchState,
            part4_search_allowed.as_mut_ptr(),
            pb_source_variance as u32,
        );
    }
    core::prune_4_partition_using_split_info(
        (*x).qindex,
        (*cpi).sf.part_sf.prune_ext_part_using_split_info,
        &state.split_part_rect_win,
        part4_search_allowed,
    );
    if (*cpi).sf.part_sf.prune_h_or_v_4part_using_sms_info
        && partition4_allowed
        && best_rdc.rdcost != i64::MAX
        && av1_is_whole_blk_in_frame(
            &raw const state.part_blk_params,
            &raw const (*cpi).common.mi_params,
        )
        && frame_is_intra_only(&raw const (*cpi).common) == 0
    {
        prune_part4_using_sms(
            cpi,
            x,
            state,
            sms_tree,
            mi_row,
            mi_col,
            bsize,
            part4_search_allowed,
        );
    }
}

// SAFETY: caller guarantees `cpi`, `x`, `sms_tree` (when SMS early-term is
// enabled), and `ctx_none` are valid for the block.
unsafe fn prune_partitions_after_none(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    ctx_none: *mut PICK_MODE_CONTEXT,
    state: &mut PartitionSearchState,
    best_rdc: &RD_STATS,
    pb_source_variance: u32,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let xd: *const MACROBLOCKD = &raw const (*x).e_mbd;
    let blk_params = state.part_blk_params;
    let bsize = blk_params.bsize;
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        4269,
        c"prune_partitions_after_none"
    );
    let is_intra_only = frame_is_intra_only(cm) != 0;
    if !is_intra_only
        && (state.do_square_split != 0 || state.do_rectangular_split != 0)
        && (*xd).lossless[(*(*xd).mi.read()).segment_id() as usize] == 0
        && (*ctx_none).skippable != 0
    {
        if bsize <= (*cpi).sf.part_sf.use_square_partition_only_threshold
            && bsize > BLOCK_4X4
            && (*cpi).sf.part_sf.ml_predict_breakout_level >= 1
        {
            let this_rdc_copy = state.this_rdc;
            av1_ml_predict_breakout(
                cpi,
                x,
                &raw const this_rdc_copy,
                pb_source_variance,
                (*xd).bd,
                state as *mut PartitionSearchState,
            );
        }
        if core::check_rd_breakout(
            bsize,
            best_rdc.dist,
            best_rdc.rate,
            (*cpi).sf.part_sf.partition_search_breakout_dist_thr,
            (*cpi).sf.part_sf.partition_search_breakout_rate_thr,
        ) {
            state.do_square_split = 0;
            state.do_rectangular_split = 0;
        }
    }
    if (*cpi).sf.part_sf.simple_motion_search_early_term_none != 0
        && (*cm).show_frame != 0
        && !is_intra_only
        && bsize >= BLOCK_16X16
        && core::blk_has_rows_and_cols(&blk_params)
        && state.this_rdc.rdcost < i64::MAX
        && state.this_rdc.rdcost >= 0
        && state.this_rdc.rate < i32::MAX
        && state.this_rdc.rate >= 0
        && (state.do_square_split != 0 || state.do_rectangular_split != 0)
    {
        let this_rdc_copy = state.this_rdc;
        av1_simple_motion_search_early_term_none(
            cpi,
            x,
            sms_tree,
            &raw const this_rdc_copy,
            state as *mut PartitionSearchState,
        );
    }
}

// SAFETY: caller guarantees `cpi`, `x`, and `sms_tree` (when ML early-term is
// enabled) are valid for the block.
unsafe fn prune_partitions_after_split(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    state: &mut PartitionSearchState,
    best_rdc: &RD_STATS,
    part_none_rd: i64,
    part_split_rd: i64,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let blk_params = state.part_blk_params;
    let bsize = blk_params.bsize;
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        4329,
        c"prune_partitions_after_split"
    );
    let is_intra_only = frame_is_intra_only(cm) != 0;
    let any_rect_allowed = state.partition_rect_allowed[HORZ as usize] != 0
        || state.partition_rect_allowed[VERT as usize] != 0;
    if (*cpi).sf.part_sf.ml_early_term_after_part_split_level != 0
        && !is_intra_only
        && state.terminate_partition_search == 0
        && state.do_rectangular_split != 0
        && any_rect_allowed
    {
        let mut split_rd_copy = state.split_rd;
        av1_ml_early_term_after_split(
            cpi,
            x,
            sms_tree,
            best_rdc.rdcost,
            part_none_rd,
            part_split_rd,
            split_rd_copy.as_mut_ptr(),
            state as *mut PartitionSearchState,
        );
    }
    let any_rect_allowed = state.partition_rect_allowed[HORZ as usize] != 0
        || state.partition_rect_allowed[VERT as usize] != 0;
    if (*cpi).sf.part_sf.ml_early_term_after_part_split_level == 0
        && (*cpi).sf.part_sf.ml_prune_partition != 0
        && !is_intra_only
        && any_rect_allowed
        && state.prune_rect_part[HORZ as usize] == 0
        && state.prune_rect_part[VERT as usize] == 0
        && state.terminate_partition_search == 0
    {
        av1_setup_src_planes(
            x,
            (*cpi).source,
            blk_params.mi_row,
            blk_params.mi_col,
            av1_num_planes(cm),
            bsize,
        );
        let split_rd_copy = state.split_rd;
        av1_ml_prune_rect_partition(
            cpi,
            x,
            best_rdc.rdcost,
            state.none_rd,
            split_rd_copy.as_ptr(),
            state as *mut PartitionSearchState,
        );
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `x`, `pc_tree`,
// `sms_tree` (when SMS pruning is enabled), `x_ctx`, and optional `none_rd`
// are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn none_partition_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    x_ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    state: &mut PartitionSearchState,
    best_rdc: &mut RD_STATS,
    pb_source_variance: &mut u32,
    none_rd: *mut i64,
    part_none_rd: &mut i64,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let blk_params = state.part_blk_params;
    let mi_row = blk_params.mi_row;
    let mi_col = blk_params.mi_col;
    let bsize = blk_params.bsize;
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        4422,
        c"none_partition_search"
    );
    if state.terminate_partition_search != 0 || state.partition_none_allowed == 0 {
        return;
    }
    ensure_pmc(
        cpi,
        td,
        &raw const (*x).e_mbd,
        &raw mut (*pc_tree).none,
        bsize,
        false,
    );
    let pt_cost = if blk_params.bsize_at_least_8x8 != 0 {
        let c = read_partition_cost(state, PARTITION_NONE);
        if c < i32::MAX {
            c
        } else {
            0
        }
    } else {
        0
    };
    let mut partition_rdcost = core::init_rd_stats();
    partition_rdcost.rate = pt_cost;
    core::rd_cost_update((*x).rdmult, &mut partition_rdcost);
    let best_remain_rdcost = core::rd_stats_subtraction((*x).rdmult, best_rdc, &partition_rdcost);
    pick_sb_modes(
        cpi,
        tile_data,
        x,
        mi_row,
        mi_col,
        &raw mut state.this_rdc,
        PARTITION_NONE as PARTITION_TYPE,
        bsize,
        (*pc_tree).none,
        best_remain_rdcost,
    );
    core::rd_cost_update((*x).rdmult, &mut state.this_rdc);
    *pb_source_variance = (*x).source_variance;
    if !none_rd.is_null() {
        none_rd.write(state.this_rdc.rdcost);
    }
    state.none_rd = state.this_rdc.rdcost;
    if state.this_rdc.rate != i32::MAX {
        if (*cpi).sf.inter_sf.prune_ref_frame_for_rect_partitions != 0 {
            let ref_type = i32::from(av1_ref_frame_type(
                (*(*pc_tree).none).mic.ref_frame.as_ptr(),
            ));
            av1_update_picked_ref_frames_mask(
                x,
                ref_type,
                bsize,
                (*(*cm).seq_params).mib_size,
                mi_row,
                mi_col,
            );
        }
        if blk_params.bsize_at_least_8x8 != 0 {
            state.this_rdc.rate += pt_cost;
            state.this_rdc.rdcost =
                core::rdcost((*x).rdmult, state.this_rdc.rate, state.this_rdc.dist);
        }
        *part_none_rd = state.this_rdc.rdcost;
        if state.this_rdc.rdcost < best_rdc.rdcost {
            *best_rdc = state.this_rdc;
            state.found_best_partition = true;
            if blk_params.bsize_at_least_8x8 != 0 {
                (*pc_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
            }
            prune_partitions_after_none(
                cpi,
                x,
                sms_tree,
                (*pc_tree).none,
                state,
                best_rdc,
                *pb_source_variance,
            );
        }
        if (*cpi).sf.part_sf.prune_rect_part_using_none_pred_mode {
            let xd: *const MACROBLOCKD = &raw const (*x).e_mbd;
            let left_bsize = if (*xd).left_available {
                Some((*(*xd).left_mbmi).bsize)
            } else {
                None
            };
            let above_bsize = if (*xd).up_available {
                Some((*(*xd).above_mbmi).bsize)
            } else {
                None
            };
            core::prune_rect_part_using_none_pred_mode(
                (*(*pc_tree).none).mic.mode,
                bsize,
                left_bsize,
                above_bsize,
                &mut state.prune_rect_part,
            );
        }
    }
    av1_restore_context(x, x_ctx, mi_row, mi_col, bsize, av1_num_planes(cm));
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, `x`, `pc_tree`,
// `sms_tree` (null or valid), and `x_ctx` are valid for the block.
#[allow(clippy::too_many_arguments)]
unsafe fn split_partition_search(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    x: *mut MACROBLOCK,
    pc_tree: *mut PC_TREE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    x_ctx: *const RD_SEARCH_MACROBLOCK_CONTEXT,
    state: &mut PartitionSearchState,
    best_rdc: &mut RD_STATS,
    multi_pass_mode: SB_MULTI_PASS_MODE,
    part_split_rd: &mut i64,
) {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let blk_params = state.part_blk_params;
    let mi_params: *const CommonModeInfoParams = &raw const (*cm).mi_params;
    let mi_row = blk_params.mi_row;
    let mi_col = blk_params.mi_col;
    let bsize = blk_params.bsize;
    c_assert!(
        bsize < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        4535,
        c"split_partition_search"
    );
    let subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
    if state.terminate_partition_search != 0 || state.do_square_split == 0 {
        return;
    }
    ensure_pc_tree_splits(&raw const (*x).e_mbd, pc_tree, subsize, true);
    let mut sum_rdc = core::init_rd_stats();
    sum_rdc.rate = read_partition_cost(state, PARTITION_SPLIT);
    sum_rdc.rdcost = core::rdcost((*x).rdmult, sum_rdc.rate, 0);
    let mut idx = 0i32;
    while idx < SUB_PARTITIONS_SPLIT && sum_rdc.rdcost < best_rdc.rdcost {
        let x_idx = (idx & 1) * blk_params.mi_step;
        let y_idx = (idx >> 1) * blk_params.mi_step;
        if mi_row + y_idx < (*mi_params).mi_rows && mi_col + x_idx < (*mi_params).mi_cols {
            let child = (*pc_tree).split[idx as usize];
            (*child).index = idx;
            let best_remain_rdcost = core::rd_stats_subtraction((*x).rdmult, best_rdc, &sum_rdc);
            let mut curr_quad_tree_idx = 0i32;
            let intra_sub_64 = frame_is_intra_only(cm) != 0 && bsize <= BLOCK_64X64;
            if intra_sub_64 {
                curr_quad_tree_idx = (*state.intra_part_info).quad_tree_idx;
                (*state.intra_part_info).quad_tree_idx = 4 * curr_quad_tree_idx + idx + 1;
            }
            let sms_tree_split = if sms_tree.is_null() {
                ::core::ptr::null_mut()
            } else {
                (*sms_tree).split[idx as usize]
            };
            if !av1_rd_pick_partition(
                cpi,
                td,
                tile_data,
                tp,
                mi_row + y_idx,
                mi_col + x_idx,
                subsize,
                &raw mut state.this_rdc,
                best_remain_rdcost,
                child,
                sms_tree_split,
                &raw mut state.split_rd[idx as usize],
                multi_pass_mode,
                &raw mut state.split_part_rect_win[idx as usize],
            ) {
                sum_rdc = core::invalid_rd_stats();
                break;
            }
            if intra_sub_64 {
                (*state.intra_part_info).quad_tree_idx = curr_quad_tree_idx;
            }
            sum_rdc.rate += state.this_rdc.rate;
            sum_rdc.dist += state.this_rdc.dist;
            core::rd_cost_update((*x).rdmult, &mut sum_rdc);
            if idx <= 1
                && (bsize <= BLOCK_8X8 || u32::from((*child).partitioning) == PARTITION_NONE)
            {
                let mbmi = &raw const (*(*child).none).mic;
                if core::ctx_ready_for_reuse(
                    (*mbmi).palette_mode_info.palette_size,
                    (*mbmi).uv_mode,
                ) {
                    state.is_split_ctx_is_ready[idx as usize] = 1;
                }
            }
        }
        idx += 1;
    }
    *part_split_rd = sum_rdc.rdcost;
    if idx == SUB_PARTITIONS_SPLIT && sum_rdc.rdcost < best_rdc.rdcost {
        sum_rdc.rdcost = core::rdcost((*x).rdmult, sum_rdc.rate, sum_rdc.dist);
        let penalty_factor = core::get_split_partition_penalty(
            bsize,
            (*cpi).sf.part_sf.split_partition_penalty_level,
        );
        let this_rdcost = (sum_rdc.rdcost as f64 * penalty_factor) as i64;
        if this_rdcost < best_rdc.rdcost {
            *best_rdc = sum_rdc;
            state.found_best_partition = true;
            (*pc_tree).partitioning = PARTITION_SPLIT as PARTITION_TYPE;
        }
    } else {
        core::apply_less_rectangular_check(
            (*cpi).sf.part_sf.less_rectangular_check_level,
            idx,
            state.none_rd,
            sum_rdc.rdcost,
            &mut state.do_rectangular_split,
        );
    }
    if bsize <= (*x).sb_enc.max_partition_size || bsize == (*(*cm).seq_params).sb_size {
        av1_restore_context(x, x_ctx, mi_row, mi_col, bsize, av1_num_planes(cm));
    }
}

// SAFETY: caller guarantees `cpi` and `x` are valid, `(*x).plane[0].src` covers
// the clipped `bw x bh` region of block `bs` (in LBD or `CONVERT_TO_BYTEPTR`
// HBD representation), and `(*(*cpi).ppi).fn_ptr[BLOCK_4X4].vf` is valid.
unsafe fn log_sub_block_var(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
) -> (f64, f64) {
    let xd: *const MACROBLOCKD = &raw const (*x).e_mbd;
    let is_hbd = is_cur_buf_hbd(xd);
    let (bw, bh) =
        core::log_sub_block_var_bounds(bs, (*xd).mb_to_right_edge, (*xd).mb_to_bottom_edge);
    let mut min_var_4x4 = f64::from(i32::MAX);
    let mut max_var_4x4 = 0.0f64;
    let vf = (*(*cpi).ppi).fn_ptr[BLOCK_4X4 as usize].vf;
    let src_buf = (*x).plane[0].src.buf;
    let src_stride = (*x).plane[0].src.stride;
    let mut i = 0;
    while i < bh {
        let mut j = 0;
        while j < bw {
            let var = av1_calc_normalized_variance(
                vf,
                src_buf.wrapping_offset(i as isize * src_stride as isize + j as isize),
                src_stride,
                is_hbd,
            );
            let var_f = f64::from(var);
            if var_f < min_var_4x4 {
                min_var_4x4 = var_f;
            }
            if var_f > max_var_4x4 {
                max_var_4x4 = var_f;
            }
            j += MI_SIZE;
        }
        i += MI_SIZE;
    }
    core::finalize_log_sub_block_var(min_var_4x4, max_var_4x4)
}

// SAFETY: caller guarantees `cpi`, `td`, `tile_data`, `tp`, `rd_cost`, and
// `pc_tree` are valid for the square block `(mi_row, mi_col, bsize)`, and
// `sms_tree`, `none_rd`, and `rect_part_win_info` are null or valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_rd_pick_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rd_cost: *mut RD_STATS,
    mut best_rdc: RD_STATS,
    mut pc_tree: *mut PC_TREE,
    sms_tree: *mut SIMPLE_MOTION_DATA_TREE,
    none_rd: *mut i64,
    multi_pass_mode: SB_MULTI_PASS_MODE,
    rect_part_win_info: *mut RD_RECT_PART_WIN_INFO,
) -> bool {
    let cm: *const AV1_COMMON = &raw const (*cpi).common;
    let num_planes = av1_num_planes(cm);
    let tile_info: *const TileInfo = &raw const (*tile_data).tile_info;
    let x: *mut MACROBLOCK = &raw mut (*td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    // SAFETY: all-zero bit pattern is valid for `RD_SEARCH_MACROBLOCK_CONTEXT`
    // and required because `av1_save_context` takes array references via
    // `.as_mut_ptr()` before overwriting.
    let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = ::core::mem::zeroed();
    let tp_orig = tp.read() as *const TokenExtra;
    let mut part_search_state = init_partition_search_state_params(x, cpi, mi_row, mi_col, bsize);
    let blk_params = part_search_state.part_blk_params;
    if !sms_tree.is_null() {
        (*sms_tree).partitioning = PARTITION_NONE as PARTITION_TYPE;
    }
    if best_rdc.rdcost < 0 {
        rd_cost.write(core::invalid_rd_stats());
        return part_search_state.found_best_partition;
    }
    let sb_size = (*(*cm).seq_params).sb_size;
    if bsize == sb_size {
        (*x).must_find_valid_partition = 0;
    }
    if !none_rd.is_null() {
        none_rd.write(0);
    }
    if !core::blk_has_rows_and_cols(&blk_params) {
        set_partition_cost_for_edge_blk(cm, &mut part_search_state);
    }
    if bsize > (*cpi).sf.part_sf.use_square_partition_only_threshold {
        part_search_state.partition_rect_allowed[HORZ as usize] &=
            i32::from(blk_params.has_rows == 0);
        part_search_state.partition_rect_allowed[VERT as usize] &=
            i32::from(blk_params.has_cols == 0);
    }
    c_assert!(
        mi_size_wide[bsize as usize] == mi_size_high[bsize as usize],
        c"mi_size_wide[bsize] == mi_size_high[bsize]",
        c"upstream/aom/av1/encoder/partition_search.c",
        5716,
        c"av1_rd_pick_partition"
    );
    av1_set_offsets(cpi, tile_info, x, mi_row, mi_col, bsize);
    if u32::from((*cpi).oxcf.mode) == ALLINTRA && bsize == sb_size {
        let (var_min, var_max) = log_sub_block_var(cpi, x, bsize);
        (*x).intra_sb_rdmult_modifier = core::allintra_sb_rdmult_modifier(var_min, var_max);
    }
    let orig_rdmult = (*x).rdmult;
    setup_block_rdmult(
        cpi,
        x,
        mi_row,
        mi_col,
        bsize,
        NO_AQ as AQ_MODE,
        ::core::ptr::null_mut(),
    );
    core::rd_cost_update((*x).rdmult, &mut best_rdc);
    if bsize == BLOCK_16X16 && (*cpi).vaq_refresh != 0 {
        (*x).mb_energy = av1_log_block_var(cpi, x, bsize);
    }
    set_txfm_context_ptrs(cm, xd, (*tile_info).tile_row, mi_row, mi_col);
    av1_save_context(x, &raw mut x_ctx, mi_row, mi_col, bsize, num_planes);
    av1_prune_partitions_before_search(cpi, x, sms_tree, &raw mut part_search_state);
    av1_prune_partitions_by_max_min_bsize(&raw mut (*x).sb_enc, &raw mut part_search_state);
    loop {
        if (*x).must_find_valid_partition != 0 {
            core::reset_part_limitations(
                (*cpi).oxcf.part_cfg.enable_rect_partitions,
                &mut part_search_state,
            );
            av1_prune_partitions_by_max_min_bsize(&raw mut (*x).sb_enc, &raw mut part_search_state);
            if frame_is_intra_only(cm) != 0 && bsize == BLOCK_64X64 {
                (*part_search_state.intra_part_info).quad_tree_idx = 0;
                (*part_search_state.intra_part_info).cnn_output_valid = 0;
            }
        }
        let mut pb_source_variance = u32::MAX;
        if u32::from((*cpi).oxcf.mode) == ALLINTRA {
            let bsize_at_least_16x16 = bsize >= BLOCK_16X16;
            let prune_rect_var_dev = (*cpi).sf.part_sf.prune_rect_part_using_4x4_var_deviation
                && (*x).must_find_valid_partition == 0;
            if bsize_at_least_16x16 || prune_rect_var_dev {
                let (var_min, var_max) = log_sub_block_var(cpi, x, bsize);
                core::apply_allintra_var_pruning(
                    bsize_at_least_16x16,
                    prune_rect_var_dev,
                    var_min,
                    var_max,
                    &mut part_search_state,
                );
            }
        }
        let mut part_none_rd = i64::MAX;
        none_partition_search(
            cpi,
            td,
            tile_data,
            x,
            pc_tree,
            sms_tree,
            &raw const x_ctx,
            &mut part_search_state,
            &mut best_rdc,
            &mut pb_source_variance,
            none_rd,
            &mut part_none_rd,
        );
        let mut part_split_rd = i64::MAX;
        split_partition_search(
            cpi,
            td,
            tile_data,
            tp,
            x,
            pc_tree,
            sms_tree,
            &raw const x_ctx,
            &mut part_search_state,
            &mut best_rdc,
            multi_pass_mode,
            &mut part_split_rd,
        );
        if (*cpi).sf.part_sf.early_term_after_none_split != 0
            && part_none_rd == i64::MAX
            && part_split_rd == i64::MAX
            && (*x).must_find_valid_partition == 0
            && bsize != sb_size
        {
            part_search_state.terminate_partition_search = 1;
        }
        if !(*pc_tree).none.is_null() {
            let none_mode = (*(*pc_tree).none).mic.mode;
            if core::should_skip_non_sq_part_based_on_none(
                (*cpi).sf.part_sf.skip_non_sq_part_based_on_none,
                (*x).qindex,
                none_mode,
                (*(*pc_tree).none).skippable,
                (*x).must_find_valid_partition,
                bsize,
                is_inter_mode(none_mode) != 0,
                have_newmv_in_inter_mode(none_mode) != 0,
            ) {
                part_search_state.do_rectangular_split = 0;
            }
        }
        prune_partitions_after_split(
            cpi,
            x,
            sms_tree,
            &mut part_search_state,
            &best_rdc,
            part_none_rd,
            part_split_rd,
        );
        rectangular_partition_search(
            cpi,
            td,
            tile_data,
            tp,
            x,
            pc_tree,
            &raw const x_ctx,
            &mut part_search_state,
            &mut best_rdc,
            rect_part_win_info,
            HORZ as RECT_PART_TYPE,
            VERT as RECT_PART_TYPE,
        );
        if pb_source_variance == u32::MAX {
            av1_setup_src_planes(x, (*cpi).source, mi_row, mi_col, num_planes, bsize);
            pb_source_variance = av1_get_perpixel_variance_facade(
                cpi,
                xd,
                &raw const (*x).plane[0].src,
                bsize,
                AOM_PLANE_Y,
            );
        }
        c_assert!(
            (*cpi).oxcf.part_cfg.enable_rect_partitions
                || part_search_state.do_rectangular_split == 0,
            c"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part_search_state.do_rectangular_split)",
            c"upstream/aom/av1/encoder/partition_search.c",
            5900,
            c"av1_rd_pick_partition"
        );
        let none_skippable = if (*pc_tree).none.is_null() {
            None
        } else {
            Some((*(*pc_tree).none).skippable)
        };
        let prune_ext_part_state = core::prune_ext_part_none_skippable(
            none_skippable,
            (*x).must_find_valid_partition,
            (*cpi).sf.part_sf.skip_non_sq_part_based_on_none,
            bsize,
        );
        let ab_partition_allowed = core::allow_ab_partition_search(
            part_search_state.do_rectangular_split,
            &part_search_state.part_blk_params,
            (*cpi).sf.part_sf.ext_partition_eval_thresh,
            (*cpi).sf.part_sf.ext_part_eval_based_on_cur_best,
            (*pc_tree).partitioning,
            (*x).must_find_valid_partition,
            prune_ext_part_state,
            best_rdc.rdcost,
        );
        ab_partitions_search(
            cpi,
            td,
            tile_data,
            tp,
            x,
            &raw const x_ctx,
            pc_tree,
            &mut part_search_state,
            &mut best_rdc,
            rect_part_win_info,
            pb_source_variance as i32,
            ab_partition_allowed,
            HORZ_A as AB_PART_TYPE,
            VERT_B as AB_PART_TYPE,
        );
        let mut part4_search_allowed = [1i32, 1];
        prune_4_way_partition_search(
            cpi,
            x,
            pc_tree,
            &mut part_search_state,
            sms_tree,
            &best_rdc,
            pb_source_variance as i32,
            prune_ext_part_state,
            mi_row,
            mi_col,
            &mut part4_search_allowed,
        );
        c_assert!(
            (*cpi).oxcf.part_cfg.enable_rect_partitions
                || part4_search_allowed[HORZ4 as usize] == 0,
            c"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part4_search_allowed[HORZ4])",
            c"upstream/aom/av1/encoder/partition_search.c",
            5935,
            c"av1_rd_pick_partition"
        );
        if part_search_state.terminate_partition_search == 0
            && part4_search_allowed[HORZ4 as usize] != 0
        {
            let inc_step = [i32::from(mi_size_high[blk_params.bsize as usize]) / 4, 0];
            rd_pick_4partition(
                cpi,
                td,
                tile_data,
                tp,
                x,
                &raw const x_ctx,
                pc_tree,
                (*pc_tree).horizontal4.as_mut_ptr(),
                &mut part_search_state,
                &mut best_rdc,
                inc_step,
                PARTITION_HORZ_4 as PARTITION_TYPE,
            );
        }
        c_assert!(
            (*cpi).oxcf.part_cfg.enable_rect_partitions
                || part4_search_allowed[VERT4 as usize] == 0,
            c"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part4_search_allowed[VERT4])",
            c"upstream/aom/av1/encoder/partition_search.c",
            5948,
            c"av1_rd_pick_partition"
        );
        if part_search_state.terminate_partition_search == 0
            && part4_search_allowed[VERT4 as usize] != 0
            && blk_params.has_cols != 0
        {
            let inc_step = [0, i32::from(mi_size_wide[blk_params.bsize as usize]) / 4];
            rd_pick_4partition(
                cpi,
                td,
                tile_data,
                tp,
                x,
                &raw const x_ctx,
                pc_tree,
                (*pc_tree).vertical4.as_mut_ptr(),
                &mut part_search_state,
                &mut best_rdc,
                inc_step,
                PARTITION_VERT_4 as PARTITION_TYPE,
            );
        }
        if !(bsize == sb_size && !part_search_state.found_best_partition) {
            break;
        }
        (*x).must_find_valid_partition = 1;
    }
    rd_cost.write(best_rdc);
    if !sms_tree.is_null() {
        (*sms_tree).partitioning = (*pc_tree).partitioning;
    }
    let mut pc_tree_dealloc = false;
    if part_search_state.found_best_partition {
        if bsize == sb_size {
            let run_type = if u32::from(multi_pass_mode) != SB_DRY_PASS {
                OUTPUT_ENABLED as RUN_TYPE
            } else {
                DRY_RUN_NORMAL as RUN_TYPE
            };
            set_cb_offsets((*x).cb_offset.as_mut_ptr(), 0, 0);
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                run_type,
                bsize,
                pc_tree,
                ::core::ptr::null_mut(),
            );
            c_assert!(
                pc_tree == (*td).pc_root,
                c"pc_tree == td->pc_root",
                c"upstream/aom/av1/encoder/partition_search.c",
                6023,
                c"av1_rd_pick_partition"
            );
            av1_free_pc_tree_recursive(
                pc_tree,
                num_planes,
                0,
                0,
                (*cpi).sf.part_sf.partition_search_type,
            );
            pc_tree = ::core::ptr::null_mut();
            (*td).pc_root = ::core::ptr::null_mut();
            pc_tree_dealloc = true;
        } else if core::should_do_dry_run_encode_for_current_block(
            sb_size,
            (*x).sb_enc.max_partition_size,
            (*pc_tree).index,
            bsize,
        ) {
            encode_sb(
                cpi,
                td,
                tile_data,
                tp,
                mi_row,
                mi_col,
                DRY_RUN_NORMAL as RUN_TYPE,
                bsize,
                pc_tree,
                ::core::ptr::null_mut(),
            );
        }
    }
    if !pc_tree_dealloc {
        av1_free_pc_tree_recursive(
            pc_tree,
            num_planes,
            1,
            1,
            (*cpi).sf.part_sf.partition_search_type,
        );
    }
    if bsize == sb_size {
        c_assert!(
            best_rdc.rate < i32::MAX,
            c"best_rdc.rate < INT_MAX",
            c"upstream/aom/av1/encoder/partition_search.c",
            6049,
            c"av1_rd_pick_partition"
        );
        c_assert!(
            best_rdc.dist < i64::MAX,
            c"best_rdc.dist < INT64_MAX",
            c"upstream/aom/av1/encoder/partition_search.c",
            6050,
            c"av1_rd_pick_partition"
        );
    } else {
        c_assert!(
            tp_orig == tp.read() as *const TokenExtra,
            c"tp_orig == *tp",
            c"upstream/aom/av1/encoder/partition_search.c",
            6052,
            c"av1_rd_pick_partition"
        );
    }
    (*x).rdmult = orig_rdmult;
    part_search_state.found_best_partition
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::cell::UnsafeCell;
    use ::core::mem::MaybeUninit;

    #[test]
    fn partition_search_rd_stats_and_cost_math() {
        let init = core::init_rd_stats();
        assert_eq!(
            (init.rate, init.dist, init.rdcost, init.skip_txfm),
            (0, 0, 0, 1)
        );
        let inv = core::invalid_rd_stats();
        assert_eq!(
            (inv.rate, inv.dist, inv.rdcost),
            (i32::MAX, i64::MAX, i64::MAX)
        );

        let left = RD_STATS {
            rate: 1000,
            zero_rate: 0,
            dist: 500,
            rdcost: core::rdcost(512, 1000, 500),
            sse: 500,
            skip_txfm: 0,
        };
        let right = RD_STATS {
            rate: 400,
            zero_rate: 0,
            dist: 200,
            rdcost: core::rdcost(512, 400, 200),
            sse: 200,
            skip_txfm: 0,
        };
        let diff = core::rd_stats_subtraction(512, &left, &right);
        assert_eq!(diff.rate, 600);
        assert_eq!(diff.dist, 300);
        assert_eq!(diff.rdcost, core::rdcost(512, 600, 300));
        assert_eq!(
            core::rd_stats_subtraction(512, &inv, &right).rdcost,
            i64::MAX
        );

        let mut rd = RD_STATS {
            rate: 256,
            zero_rate: 0,
            dist: 10,
            rdcost: 0,
            sse: 10,
            skip_txfm: 0,
        };
        core::rd_cost_update(512, &mut rd);
        assert_eq!(rd.rdcost, core::rdcost(512, 256, 10));

        assert_eq!(core::get_split_partition_penalty(BLOCK_64X64, 0), 1.0);
        assert!((core::get_split_partition_penalty(BLOCK_8X8, 1) - 1.080).abs() < 1e-9);
        assert!((core::get_split_partition_penalty(BLOCK_16X16, 2) - 1.075).abs() < 1e-9);

        assert_eq!(core::allintra_sb_rdmult_modifier(1.0, 10.0), 80);
        assert_eq!(core::allintra_sb_rdmult_modifier(1.0, 6.0), 98);
        assert_eq!(core::allintra_sb_rdmult_modifier(3.0, 10.0), 128);
        assert_eq!(core::finalize_block_rdmult(256, true, 64), 128);
        assert_eq!(core::finalize_block_rdmult(0, false, 128), 1);
    }

    #[test]
    fn partition_search_cb_offsets_and_bounds() {
        let mut raw_cb = MaybeUninit::<[u16; 2]>::uninit();
        // SAFETY: `raw_cb` has 2 writable `u16` slots.
        unsafe {
            set_cb_offsets(raw_cb.as_mut_ptr().cast(), 64, 16);
        }
        // SAFETY: both entries were initialized by `set_cb_offsets`.
        let mut cb = unsafe { raw_cb.assume_init() };
        assert_eq!(cb, [64, 16]);
        core::advance_cb_offsets(&mut cb, BLOCK_16X16, true, 1, 1);
        assert_eq!(cb, [64 + 256, 16 + 64]);
        core::check_cb_offsets_in_sb(cb, BLOCK_64X64, 1, 1, 1445, 1448, c"test");

        assert_eq!(
            core::top_right_sb_coords(BLOCK_64X64, 4, BLOCK_16X16, 16, 28, 0, 0),
            Some((1, 1))
        );
        assert_eq!(
            core::top_right_sb_coords(BLOCK_64X64, 4, BLOCK_16X16, 20, 28, 0, 0),
            None
        );
        assert!(!core::should_do_dry_run_encode_for_current_block(
            BLOCK_64X64,
            BLOCK_32X32,
            0,
            BLOCK_64X64
        ));
        assert!(core::should_do_dry_run_encode_for_current_block(
            BLOCK_64X64,
            BLOCK_32X32,
            2,
            BLOCK_16X16
        ));
        assert!(core::should_do_dry_run_encode_for_current_block(
            BLOCK_128X128,
            BLOCK_32X32,
            3,
            BLOCK_32X32
        ));
        assert_eq!(
            core::log_sub_block_var_bounds(BLOCK_16X16, -32, -64),
            (12, 8)
        );
        let (vmin, vmax) = core::finalize_log_sub_block_var(16.0, 160.0);
        assert!((vmin - 1.0f64.ln_1p()).abs() < 1e-12);
        assert!((vmax - 10.0f64.ln_1p()).abs() < 1e-12);
    }

    fn boxed_zeroed<T>() -> Box<T> {
        let layout = ::core::alloc::Layout::new::<T>();
        // SAFETY: `T` is a C struct whose all-zero bit pattern is valid for the
        // fields inspected in these unit tests; `alloc_zeroed` returns properly
        // aligned, zeroed heap memory owned by the returned `Box`.
        unsafe {
            let ptr = std::alloc::alloc_zeroed(layout).cast::<T>();
            assert!(!ptr.is_null());
            Box::from_raw(ptr)
        }
    }

    #[test]
    fn partition_search_zeromv_two_tile_disjoint_access() {
        struct SharedZeroMv(UnsafeCell<[u8; 64]>);
        impl SharedZeroMv {
            fn as_mut_ptr(&self) -> *mut u8 {
                self.0.get().cast::<u8>()
            }
        }
        // SAFETY: test threads access strictly disjoint column ranges (0..4 vs 4..8).
        unsafe impl Sync for SharedZeroMv {}

        let shared = SharedZeroMv(UnsafeCell::new([0u8; 64]));
        let run_tile = |tile_col_mi: i32, mv_col: i16, iters: usize| {
            let mut cpi = boxed_zeroed::<AV1_COMP>();
            cpi.common.mi_params.mi_rows = 16;
            cpi.common.mi_params.mi_cols = 16;
            cpi.consec_zero_mv = shared.as_mut_ptr();
            // SAFETY: zeroed `MB_MODE_INFO` is valid for the fields inspected by `update_zeromv_cnt`.
            let mut mi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
            mi.ref_frame[0] = LAST_FRAME as MV_REFERENCE_FRAME;
            mi.mv[0].as_mv = MV {
                row: 0,
                col: mv_col,
            };
            for _ in 0..iters {
                // SAFETY: each thread updates strictly its own 4-column half of the 8x8 map.
                unsafe {
                    update_zeromv_cnt(&raw const *cpi, &raw const mi, 0, tile_col_mi, BLOCK_32X32);
                }
            }
        };

        std::thread::scope(|s| {
            let t0 = s.spawn(|| run_tile(0, 2, 5));
            let t1 = s.spawn(|| run_tile(8, 20, 5));
            t0.join().unwrap();
            t1.join().unwrap();
        });

        let grid = shared.0.into_inner();
        for r in 0..4usize {
            for c in 0..4usize {
                assert_eq!(grid[r * 8 + c], 5);
                assert_eq!(grid[r * 8 + 4 + c], 0);
            }
        }
    }

    #[test]
    fn partition_search_plan_encode_sb_and_edge_clipping() {
        let (steps, len) = core::plan_encode_sb(
            0,
            0,
            BLOCK_32X32,
            PARTITION_SPLIT as PARTITION_TYPE,
            BLOCK_16X16,
            16,
            16,
        );
        assert_eq!(len, 4);
        assert_eq!((steps[3].mi_row, steps[3].mi_col), (4, 4));
        assert_eq!(steps[3].slot, core::SbSlot::Split(3));

        // Edge clipping on HORZ and VERT_4
        let (steps_h, len_h) = core::plan_encode_sb(
            12,
            0,
            BLOCK_32X32,
            PARTITION_HORZ as PARTITION_TYPE,
            BLOCK_32X16,
            16,
            16,
        );
        assert_eq!(len_h, 1);
        assert_eq!(steps_h[0].slot, core::SbSlot::Horz(0));

        let (steps_v4, len_v4) = core::plan_encode_sb(
            0,
            12,
            BLOCK_32X32,
            PARTITION_VERT_4 as PARTITION_TYPE,
            BLOCK_8X32,
            16,
            16,
        );
        assert_eq!(len_v4, 2);
        assert_eq!((steps_v4[1].mi_row, steps_v4[1].mi_col), (0, 14));

        let (steps_ha, len_ha) = core::plan_encode_sb(
            0,
            0,
            BLOCK_32X32,
            PARTITION_HORZ_A as PARTITION_TYPE,
            BLOCK_32X16,
            16,
            16,
        );
        assert_eq!(len_ha, 3);
        assert_eq!(steps_ha[0].bsize, BLOCK_16X16);
        assert_eq!(steps_ha[2].bsize, BLOCK_32X16);
    }

    #[test]
    fn partition_search_update_stats_planners() {
        let (single_bwd, n1) =
            core::plan_ref_frame_cdf_updates(false, false, ALTREF2_FRAME, NONE_FRAME);
        assert_eq!(n1, 3);
        assert_eq!(single_bwd[0].kind, core::RefCdfKind::SingleRefP1);
        assert_eq!(single_bwd[0].sym, 1);
        assert_eq!(single_bwd[2].kind, core::RefCdfKind::SingleRefP6);
        assert_eq!(single_bwd[2].sym, 1);

        let (bidir, n2) =
            core::plan_ref_frame_cdf_updates(true, false, GOLDEN_FRAME, ALTREF2_FRAME);
        assert_eq!(n2, 5);
        assert_eq!(bidir[0].kind, core::RefCdfKind::CompRefType);
        assert_eq!(bidir[2].kind, core::RefCdfKind::CompRefP2);
        assert_eq!(bidir[2].sym, 1);
        assert_eq!(bidir[4].kind, core::RefCdfKind::CompBwdRefP1);
        assert_eq!(bidir[4].sym, 1);

        let (drl, nd) = core::plan_drl_cdf_updates(true, false, 1, 4);
        assert_eq!(nd, 2);
        assert_eq!((drl[0].weight_idx, drl[0].sym), (0, 1));
        assert_eq!((drl[1].weight_idx, drl[1].sym), (1, 0));

        assert_eq!(
            core::plan_mv_stat_refs(NEW_NEWMV as PREDICTION_MODE, true),
            ([0, 1], 2)
        );
        assert_eq!(
            core::plan_mv_stat_refs(NEAR_NEWMV as PREDICTION_MODE, true),
            ([1, 0], 1)
        );
        assert_eq!(
            core::plan_mv_stat_refs(NEW_NEARMV as PREDICTION_MODE, true),
            ([0, 0], 1)
        );
    }

    #[test]
    fn partition_search_pruning_and_direct_merge_rules() {
        let mut state = core::build_partition_search_state(
            0,
            0,
            BLOCK_32X32,
            16,
            16,
            BLOCK_8X8,
            0,
            1,
            1,
            true,
            ::core::ptr::null_mut(),
            ::core::ptr::null_mut(),
        );
        assert_eq!(state.partition_none_allowed, 1);
        assert_eq!(state.do_square_split, 1);
        assert_eq!(state.partition_rect_allowed, [1, 1]);

        core::apply_allintra_var_pruning(true, true, 0.1, 4.0, &mut state);
        assert_eq!(state.partition_none_allowed, 0);
        assert_eq!(state.do_square_split, 1);

        core::reset_part_limitations(true, &mut state);
        assert_eq!(state.partition_none_allowed, 1);

        let mut prune_rect = [0, 0];
        core::prune_rect_part_using_none_pred_mode(
            DC_PRED as PREDICTION_MODE,
            BLOCK_16X16,
            Some(BLOCK_32X32),
            None,
            &mut prune_rect,
        );
        assert_eq!(prune_rect, [1, 1]);

        let mut p4 = [1, 1];
        core::prune_part4_from_sms_sse(100, 100, 512, 500, 200, &mut p4);
        assert_eq!(p4, [0, 1]);

        assert!(core::check_rd_breakout(BLOCK_32X32, 10, 5, 1 << 20, 100));
        assert!(core::is_adjust_var_based_part_enabled(
            VAR_BASED_PARTITION as PARTITION_SEARCH_TYPE,
            2,
            200,
            640,
            360,
            BLOCK_64X64
        ));
        assert!(core::should_use_hybrid_rdopt(2, BLOCK_8X8, 150));
        assert!(!core::should_use_hybrid_rdopt(2, BLOCK_8X8, 50));

        assert!(!core::calc_do_split_from_subblock_vars(
            BLOCK_16X16,
            &[256, 256, 256, 256]
        ));
        assert!(core::calc_do_split_from_subblock_vars(
            BLOCK_16X16,
            &[0, 0, 0, 4096]
        ));

        let sub = core::DirectMergeSubblock {
            bsize: BLOCK_16X16,
            skip_txfm: 1,
            ref_frame: [
                LAST_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            ],
            mode: NEARESTMV as PREDICTION_MODE,
            mv0_as_int: 0,
            motion_mode: SIMPLE_TRANSLATION as MOTION_MODE,
            interp_filters_as_int: 0,
            segment_id: 0,
        };
        assert!(core::check_direct_merge_eligible(BLOCK_16X16, &[sub; 4]));
        let mut diff_sub = sub;
        diff_sub.skip_txfm = 0;
        assert!(!core::check_direct_merge_eligible(
            BLOCK_16X16,
            &[sub, sub, sub, diff_sub]
        ));
        assert_eq!(
            core::direct_merge_inter_pred_start_plane(0, false, 8, 8),
            Some(1)
        );
        assert_eq!(
            core::direct_merge_inter_pred_start_plane(0, false, 4, 0),
            Some(0)
        );
        assert_eq!(
            core::direct_merge_inter_pred_start_plane(0, false, 16, 16),
            None
        );
    }

    #[test]
    fn partition_search_edge_block_partition_cost_reborrow_miri() {
        let mut cpi = boxed_zeroed::<AV1_COMP>();
        let mut fc = boxed_zeroed::<FRAME_CONTEXT>();
        let mut x = boxed_zeroed::<MACROBLOCK>();
        let mut above_part_ctx = [0 as PARTITION_CONTEXT; 32];

        // Monotonically decreasing inverted CDF for 10 partition symbols.
        let valid_cdf: [aom_cdf_prob; 11] = [
            29_000, 26_000, 23_000, 20_000, 17_000, 14_000, 11_000, 8_000, 4_000, 0, 0,
        ];
        for row in &mut fc.partition_cdf {
            row[..valid_cdf.len()].copy_from_slice(&valid_cdf);
        }
        for (ctx_idx, costs) in x.mode_costs.partition_cost.iter_mut().enumerate() {
            for (p_idx, slot) in costs.iter_mut().enumerate() {
                *slot = (ctx_idx as i32) * 100 + (p_idx as i32) + 1;
            }
        }
        x.e_mbd.above_partition_context = above_part_ctx.as_mut_ptr();
        cpi.common.fc = &raw mut *fc;

        // Helper that reborrows `&mut PartitionSearchState` (which previously
        // invalidated a self-referential `state.partition_cost` pointer under
        // Stacked Borrows).
        fn reborrow_and_mutate(state: &mut PartitionSearchState) {
            state.sum_rdc.rate = 0;
            state.found_best_partition = true;
        }

        // 1. Interior block: reads directly from `mode_costs.partition_cost`.
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        // SAFETY: `x` and `cpi` are initialized with valid `above_partition_context`
        // and `mode_costs.partition_cost`.
        let mut interior = unsafe {
            init_partition_search_state_params(&raw mut *x, &raw const *cpi, 0, 0, BLOCK_32X32)
        };
        assert!(!interior.partition_cost.is_null());
        reborrow_and_mutate(&mut interior);
        // SAFETY: `interior.partition_cost` points into `x.mode_costs.partition_cost`.
        unsafe {
            assert_eq!(
                read_partition_cost(&interior, PARTITION_NONE),
                x.mode_costs.partition_cost[interior.pl_ctx_idx as usize][PARTITION_NONE as usize]
            );
            assert_eq!(
                read_partition_cost(&interior, PARTITION_HORZ_4),
                x.mode_costs.partition_cost[interior.pl_ctx_idx as usize]
                    [PARTITION_HORZ_4 as usize]
            );
        }

        // 2. All three edge-block configurations (bottom edge, right edge, corner).
        for (mi_rows, mi_cols, expect_zero_split) in [(4, 16, false), (16, 4, false), (4, 4, true)]
        {
            cpi.common.mi_params.mi_rows = mi_rows;
            cpi.common.mi_params.mi_cols = mi_cols;
            // SAFETY: `x` and `cpi` are valid with initialized `fc.partition_cdf`.
            let mut edge = unsafe {
                let mut st = init_partition_search_state_params(
                    &raw mut *x,
                    &raw const *cpi,
                    0,
                    0,
                    BLOCK_32X32,
                );
                set_partition_cost_for_edge_blk(&raw const cpi.common, &mut st);
                st
            };
            assert!(edge.partition_cost.is_null());
            reborrow_and_mutate(&mut edge);
            // SAFETY: null `partition_cost` signals reads from `edge.tmp_partition_cost`.
            unsafe {
                let horz = read_partition_cost(&edge, PARTITION_HORZ);
                let vert = read_partition_cost(&edge, PARTITION_VERT);
                let split = read_partition_cost(&edge, PARTITION_SPLIT);
                assert_eq!(horz, edge.tmp_partition_cost[PARTITION_HORZ as usize]);
                assert_eq!(vert, edge.tmp_partition_cost[PARTITION_VERT as usize]);
                assert_eq!(split, edge.tmp_partition_cost[PARTITION_SPLIT as usize]);
                if expect_zero_split {
                    assert_eq!(split, 0);
                } else {
                    assert!(split >= 0);
                }
            }
        }
    }

    #[test]
    fn partition_search_save_restore_context_zeroed_x_ctx_miri() {
        let mut x = boxed_zeroed::<MACROBLOCK>();
        let mut above_ent = [[0 as ENTROPY_CONTEXT; 32]; 3];
        let mut above_part = [0 as PARTITION_CONTEXT; 32];
        let mut above_txfm = [0 as TXFM_CONTEXT; 32];
        let mut left_txfm = [0 as TXFM_CONTEXT; 32];

        for p in 0..3usize {
            for i in 0..32usize {
                above_ent[p][i] = ((p * 37 + i + 1) & 0x7f) as ENTROPY_CONTEXT;
            }
            for i in 0..x.e_mbd.left_entropy_context[p].len() {
                x.e_mbd.left_entropy_context[p][i] = ((p * 53 + i + 3) & 0x7f) as ENTROPY_CONTEXT;
            }
        }
        for i in 0..32usize {
            above_part[i] = (i as PARTITION_CONTEXT).wrapping_add(7);
            above_txfm[i] = (i as TXFM_CONTEXT).wrapping_add(11);
            left_txfm[i] = (i as TXFM_CONTEXT).wrapping_add(19);
        }
        for i in 0..x.e_mbd.left_partition_context.len() {
            x.e_mbd.left_partition_context[i] = (i as PARTITION_CONTEXT).wrapping_add(23);
        }

        let orig_above_ent = above_ent;
        let orig_left_ent = x.e_mbd.left_entropy_context;
        let orig_above_part = above_part;
        let orig_left_part = x.e_mbd.left_partition_context;
        let orig_above_txfm = above_txfm;
        let orig_left_txfm = left_txfm;

        // Wire raw pointers only after all initialization and snapshots complete
        // so Stacked Borrows provenance stays valid across save/clobber/restore.
        for p in 0..3usize {
            x.e_mbd.above_entropy_context[p] = above_ent[p].as_mut_ptr();
        }
        x.e_mbd.above_partition_context = above_part.as_mut_ptr();
        x.e_mbd.above_txfm_context = above_txfm.as_mut_ptr();
        x.e_mbd.left_txfm_context = left_txfm.as_mut_ptr();

        // SAFETY: all-zero `RD_SEARCH_MACROBLOCK_CONTEXT` is valid and matches
        // the B2 pattern required by `av1_save_context` / `av1_restore_context`
        // under `-Zmiri-recursive-validation`.
        let mut x_ctx: RD_SEARCH_MACROBLOCK_CONTEXT = unsafe { ::core::mem::zeroed() };
        // SAFETY: all context buffers on `x.e_mbd` cover `BLOCK_16X16` at `(0, 0)`.
        unsafe {
            av1_save_context(&raw const *x, &raw mut x_ctx, 0, 0, BLOCK_16X16, 3);
        }

        // Clobber the saved 4x4-unit region (4 units for BLOCK_16X16) through the
        // stored raw pointers so we do not invalidate their Stacked Borrows tags.
        // SAFETY: each pointer covers 32 elements and we overwrite the first 4.
        unsafe {
            for p in 0..3usize {
                ::core::ptr::write_bytes(x.e_mbd.above_entropy_context[p], 0x5a, 4);
                x.e_mbd.left_entropy_context[p][..4].fill(0x5a);
            }
            ::core::ptr::write_bytes(x.e_mbd.above_partition_context, 0x5a, 4);
            x.e_mbd.left_partition_context[..4].fill(0x5a);
            ::core::ptr::write_bytes(x.e_mbd.above_txfm_context, 0x5a, 4);
            ::core::ptr::write_bytes(x.e_mbd.left_txfm_context, 0x5a, 4);
        }

        // SAFETY: `x_ctx` was populated by `av1_save_context` for the same block.
        unsafe {
            av1_restore_context(&raw mut *x, &raw const x_ctx, 0, 0, BLOCK_16X16, 3);
        }

        assert_eq!(above_ent, orig_above_ent);
        assert_eq!(x.e_mbd.left_entropy_context, orig_left_ent);
        assert_eq!(above_part, orig_above_part);
        assert_eq!(x.e_mbd.left_partition_context, orig_left_part);
        assert_eq!(above_txfm, orig_above_txfm);
        assert_eq!(left_txfm, orig_left_txfm);
    }
}
