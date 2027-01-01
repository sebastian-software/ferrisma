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
use crate::aom_dsp::prob::update_cdf_slice;
use crate::av1::common::av1_common_int::{
    av1_num_planes, classify_partition, get_ref_scale_factors, get_ref_scale_factors_const,
    max_block_high_for_plane, max_block_wide_for_plane, partition_gather_horz_alike,
    partition_gather_vert_alike, partition_plane_context, set_entropy_context, set_mi_row_col,
    set_plane_n4, set_txfm_ctxs, txfm_partition_context_from_vals, txfm_partition_update,
    update_ext_partition_context,
};
use crate::av1::common::blockd::{
    av1_allow_palette, av1_get_txb_size_index, av1_reset_entropy_context, get_partition_subsize,
    get_plane_block_size, interintra_allowed_ref, is_cur_buf_hbd, is_interintra_allowed_bsize,
    is_interintra_allowed_mode, mbmi_has_second_ref, mbmi_has_uni_comp_refs, mbmi_is_inter,
    mbmi_is_intrabc, motion_mode_allowed,
};
use crate::av1::encoder::bitstream::mi_grid_idx_safe;

#[inline]
pub(crate) fn set_plane_n4_xd(xd: &mut MACROBLOCKD, bw: i32, bh: i32, np: i32) {
    for p in &mut xd.plane[..(np as usize)] {
        p.width = (((bw * MI_SIZE) >> p.subsampling_x) as u8).max(4);
        p.height = (((bh * MI_SIZE) >> p.subsampling_y) as u8).max(4);
    }
}
use crate::av1::common::cfl::{cfl_store_block, is_cfl_allowed, store_cfl_required};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_wide,
};
use crate::av1::common::filter::av1_extract_interp_filter;
use crate::av1::common::mvref_common::{
    av1_collect_neighbors_ref_counts, av1_drl_ctx, av1_findSamples, av1_mode_context_analyzer,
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
    av1_is_interp_needed, av1_setup_dst_planes, av1_setup_pre_planes, setup_pred_plane,
};
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::encoder::aq_complexity::av1_caq_select_segment;
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_cyclic_refresh_get_rdmult, av1_cyclic_reset_segment_skip,
};
use crate::av1::encoder::aq_variance::av1_log_block_var;
use crate::av1::encoder::av1_quantize::av1_init_plane_quantizers;
use crate::av1::encoder::context_tree::{
    av1_alloc_pc_tree_node, av1_alloc_pmc, av1_copy_tree_context, av1_free_pc_tree_recursive,
    av1_reset_pmc,
};
use crate::av1::encoder::cost::{av1_cost_symbol, av1_cost_tokens_from_cdf};
use crate::av1::encoder::encodeframe::{av1_get_perpixel_variance_facade, av1_setup_src_planes};
use crate::av1::encoder::encodeframe_utils::{
    av1_active_h_edge, av1_active_v_edge, av1_get_cb_rdmult, av1_restore_context, av1_save_context,
    av1_set_ssim_rdmult, av1_sum_intra_stats, av1_update_inter_mode_stats,
    av1_update_picked_ref_frames_mask, av1_update_state, set_rdmult,
};
use crate::av1::encoder::encodemb::{av1_encode_intra_block_plane, av1_encode_sb};
use crate::av1::encoder::encodemv::{av1_get_ref_mv, av1_update_mv_stats};
use crate::av1::encoder::encoder::{
    get_ref_frame_yv12_buf, set_mode_info_offsets, set_pixels_to_frame_edge, set_ref_ptrs,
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
use crate::av1::encoder::rd::av1_setup_pred_block;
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
use crate::av1::encoder::tx_search::max_rect_tx_size;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub type active_edge_info = Option<unsafe extern "C-unwind" fn(*const AV1_COMP, i32, i32) -> i32>;

#[forbid(unsafe_code)]
mod core {
    use ::core::ffi::CStr;

    use crate::av1::common::av1_common_int::partition_cdf_length;
    use crate::av1::common::blockd::{
        block_signals_txsize, bsize_to_max_depth, bsize_to_tx_size_cat, get_partition_subsize,
        get_plane_block_size, get_sqr_bsize_idx, have_nearmv_in_inter_mode,
        have_newmv_in_inter_mode, is_comp_ref_allowed, is_inter_compound_mode, is_inter_mode,
        is_rect_tx, tx_size_from_tx_mode,
    };
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, max_txsize_rect_lookup, mi_size_high, mi_size_high_log2,
        mi_size_wide, mi_size_wide_log2, num_pels_log2_lookup, size_group_lookup, sub_tx_size_map,
        tx_size_high_unit, tx_size_wide_unit,
    };
    use crate::av1::common::reconinter::{
        av1_is_wedge_used, is_any_masked_compound_used, is_interinter_compound_used,
    };
    use crate::av1::encoder::aq_cyclicrefresh::cyclic_refresh_segment_id_boosted;
    use crate::av1::encoder::block::tx_size_to_depth;
    use crate::av1::encoder::encoder::av1_ref_frame_flag_list;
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

    #[derive(Clone, Copy)]
    pub(super) struct FrameCfg<'a> {
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) mi_stride: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) mib_size: i32,
        pub(super) mib_size_log2: i32,
        pub(super) subsampling_x: i32,
        pub(super) subsampling_y: i32,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) num_planes: i32,
        pub(super) tile_row: i32,
        pub(super) tile_mi_row_start: i32,
        pub(super) tile_mi_col_start: i32,
        pub(super) allow_update_cdf: u8,
        pub(super) is_intra_only: bool,
        pub(super) base_qindex: i32,
        pub(super) allow_screen_content_tools: bool,
        pub(super) allow_warped_motion: bool,
        pub(super) switchable_motion_mode: bool,
        pub(super) interp_filter: InterpFilter,
        pub(super) cur_frame_force_integer_mv: bool,
        pub(super) allow_high_precision_mv: bool,
        pub(super) enable_interintra_compound: u8,
        pub(super) enable_masked_compound: u8,
        pub(super) enable_dual_filter: u8,
        pub(super) skip_mode_flag: i32,
        pub(super) reference_mode: REFERENCE_MODE,
        pub(super) seg_enabled: u8,
        pub(super) seg_update_map: u8,
        pub(super) segid_preskip: u8,
        pub(super) delta_q_present_flag: i32,
        pub(super) delta_lf_present_flag: i32,
        pub(super) delta_lf_multi: i32,
        pub(super) show_frame: i32,
        pub(super) part_sf: &'a PARTITION_SPEED_FEATURES,
        pub(super) rt_sf: &'a REAL_TIME_SPEED_FEATURES,
        pub(super) inter_sf: &'a INTER_MODE_SPEED_FEATURES,
        pub(super) part_cfg: &'a PartitionCfg,
        pub(super) aq_mode: AQ_MODE,
        pub(super) oxcf_mode: MODE,
        pub(super) oxcf_pass: aom_enc_pass,
        pub(super) oxcf_speed: i32,
        pub(super) tuning: aom_tune_metric,
        pub(super) content: aom_tune_content,
        pub(super) loopfilter_control: LOOPFILTER_CONTROL,
        pub(super) enable_obmc: bool,
        pub(super) vaq_refresh: i32,
        pub(super) rd_mult_base: i32,
        pub(super) cb_delta_rdmult_enabled: i32,
        pub(super) has_lossless_segment: bool,
        pub(super) use_svc: i32,
        pub(super) svc_temporal_layer_id: i32,
        pub(super) svc_spatial_layer_id: i32,
        pub(super) svc_number_spatial_layers: i32,
        pub(super) svc_layer_is_key_frame: i32,
        pub(super) roi_enabled: u8,
        pub(super) roi_delta_qp_enabled: i32,
        pub(super) roi_rdmult_delta_qp: i32,
        pub(super) active_map_enabled: i32,
        pub(super) rtc_external_ratectrl: i32,
        pub(super) rc_frames_since_key: i32,
        pub(super) rc_high_source_sad: i32,
        pub(super) rc_is_src_frame_alt_ref: i32,
        pub(super) ref_frame_flags: i32,
        pub(super) allow_intrabc: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) struct MbmiInfo {
        pub(super) bsize: BLOCK_SIZE,
        pub(super) segment_id: u8,
        pub(super) skip_txfm: u8,
        pub(super) skip_mode: u8,
        pub(super) tx_size: TX_SIZE,
        pub(super) mode: PREDICTION_MODE,
        pub(super) motion_mode: MOTION_MODE,
        pub(super) ref_frame: [MV_REFERENCE_FRAME; 2],
        pub(super) mv0: MV,
        pub(super) comp_group_idx: u8,
        pub(super) compound_idx: u8,
        pub(super) interinter_comp_type: COMPOUND_TYPE,
        pub(super) interinter_wedge_index: i8,
        pub(super) interintra_mode: INTERINTRA_MODE,
        pub(super) use_wedge_interintra: u8,
        pub(super) interintra_wedge_index: i8,
        pub(super) ref_mv_idx: u8,
        pub(super) is_inter: bool,
        pub(super) is_compound: bool,
        pub(super) is_intrabc: bool,
        pub(super) is_uni_comp: bool,
        pub(super) is_interintra_allowed: bool,
        pub(super) is_lossless: bool,
        pub(super) seg_skip: bool,
        pub(super) seg_ref_active: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) struct MbState {
        pub(super) rdmult: i32,
        pub(super) qindex: i32,
        pub(super) mb_energy: i32,
        pub(super) source_variance: u32,
        pub(super) intra_sb_rdmult_modifier: i32,
        pub(super) reuse_inter_pred: bool,
        pub(super) must_find_valid_partition: i32,
        pub(super) force_zeromv_skip_for_sb: i32,
        pub(super) cb_offset: [u16; 2],
        pub(super) is_chroma_ref: bool,
        pub(super) sb_max_part: BLOCK_SIZE,
        pub(super) source_sad_nonrd: u32,
        pub(super) color_sensitivity: [u8; 2],
        pub(super) mi_row: i32,
        pub(super) mi_col: i32,
        pub(super) xd_width: i32,
        pub(super) xd_height: i32,
        pub(super) xd_bd: i32,
        pub(super) mb_to_right_edge: i32,
        pub(super) mb_to_bottom_edge: i32,
        pub(super) left_bsize: Option<BLOCK_SIZE>,
        pub(super) above_bsize: Option<BLOCK_SIZE>,
    }

    #[derive(Clone, Copy)]
    pub(super) struct PmcInfo {
        pub(super) rd_mode_is_ready: i32,
        pub(super) skippable: i32,
        pub(super) rd_stats: RD_STATS,
        pub(super) mic_bsize: BLOCK_SIZE,
        pub(super) mic_partition: PARTITION_TYPE,
        pub(super) mic_mode: PREDICTION_MODE,
        pub(super) mic_palette_size: [u8; 2],
        pub(super) mic_uv_mode: UV_PREDICTION_MODE,
    }

    #[derive(Clone, Copy, PartialEq)]
    pub(super) enum PmcSlot {
        None,
        Horz(usize),
        Vert(usize),
        HorzA(usize),
        HorzB(usize),
        VertA(usize),
        VertB(usize),
        Horz4(usize),
        Vert4(usize),
    }

    #[derive(Clone, Copy)]
    pub(super) enum MbWrite {
        Rdmult(i32),
        MbEnergy(i32),
        SourceVariance(u32),
        IntraSbRdmultMod(i32),
        ReuseInterPred(bool),
        MustFindValidPart(i32),
        TryMergePart(i32),
        ForceZeromvBlk(i32),
        CbOffset([u16; 2]),
        ModeCache(Option<super::ModeCache>, usize),
        TxbSplitCountInc,
        IntrabcUsed,
        NewmvOrIntraAdd(i32),
        SkipModeUsedFlag,
        CompoundRefUsedFlag,
        MbmiBsize(BLOCK_SIZE),
        MbmiPartition(PARTITION_TYPE),
        MbmiSkipTxfm(u8),
        MbmiSkipMode(u8),
        MbmiSegmentId(u8),
        MbmiTxSize(TX_SIZE),
        MbmiCompGroupIdx(u8),
        MbmiCompoundIdx(u8),
        SyncSbSkipDeltaLf(usize),
        SyncDeltaQAndLf(bool, usize),
        CopyCbOffsetsToFrame,
        ResetIntraPartInfo,
        QuadTreeIdx(i32),
    }

    pub(super) fn update_txfm_count(
        env: &mut super::SearchEnv<'_>,
        tx_size: TX_SIZE,
        depth: i32,
        blk_row: i32,
        blk_col: i32,
        allow_update_cdf: u8,
    ) {
        let (in_bounds, plane_tx_size) = env.txfm_query_block(tx_size, blk_row, blk_col, true);
        if !in_bounds {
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
            env.txfm_apply_leaf(tx_size, tx_size, blk_row, blk_col, None, false);
            return;
        }
        if tx_size == plane_tx_size {
            env.txfm_apply_leaf(
                tx_size,
                tx_size,
                blk_row,
                blk_col,
                (allow_update_cdf != 0).then_some((tx_size, 0)),
                false,
            );
        } else {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            if allow_update_cdf != 0 {
                env.txfm_update_partition_cdf(tx_size, blk_row, blk_col, 1);
            }
            env.write_mb(MbWrite::TxbSplitCountInc);
            if u32::from(sub_txs) == TX_4X4 {
                env.txfm_apply_leaf(TX_4X4 as TX_SIZE, tx_size, blk_row, blk_col, None, true);
                return;
            }
            let mut row = 0;
            while row < tx_size_high_unit[tx_size as usize] {
                let mut col = 0;
                while col < tx_size_wide_unit[tx_size as usize] {
                    update_txfm_count(
                        env,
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

    pub(super) fn tx_partition_count_update(
        env: &mut super::SearchEnv<'_>,
        plane_bsize: BLOCK_SIZE,
        allow_update_cdf: u8,
    ) {
        let mi_width = i32::from(mi_size_wide[plane_bsize as usize]);
        let mi_height = i32::from(mi_size_high[plane_bsize as usize]);
        let max_tx_size = env.txfm_begin(plane_bsize);
        let bh = tx_size_high_unit[max_tx_size as usize];
        let bw = tx_size_wide_unit[max_tx_size as usize];
        let mut idy = 0;
        while idy < mi_height {
            let mut idx = 0;
            while idx < mi_width {
                update_txfm_count(env, max_tx_size, 0, idy, idx, allow_update_cdf);
                idx += bw;
            }
            idy += bh;
        }
    }

    pub(super) fn set_txfm_context(
        env: &mut super::SearchEnv<'_>,
        tx_size: TX_SIZE,
        blk_row: i32,
        blk_col: i32,
    ) {
        let (max_h, max_w, plane_tx_size) = env.txfm_query_bounds(blk_row, blk_col);
        if blk_row >= max_h || blk_col >= max_w {
            return;
        }
        if tx_size == plane_tx_size {
            env.txfm_apply_leaf(tx_size, tx_size, blk_row, blk_col, None, false);
        } else if u32::from(tx_size) == TX_8X8 {
            env.txfm_apply_leaf(TX_4X4 as TX_SIZE, tx_size, blk_row, blk_col, None, true);
        } else {
            let sub_txs = sub_tx_size_map[tx_size as usize];
            let bsw = tx_size_wide_unit[sub_txs as usize];
            let bsh = tx_size_high_unit[sub_txs as usize];
            let row_end = tx_size_high_unit[tx_size as usize].min(max_h - blk_row);
            let col_end = tx_size_wide_unit[tx_size as usize].min(max_w - blk_col);
            let mut row = 0;
            while row < row_end {
                let mut col = 0;
                while col < col_end {
                    set_txfm_context(env, sub_txs, blk_row + row, blk_col + col);
                    col += bsw;
                }
                row += bsh;
            }
        }
    }

    pub(super) fn tx_partition_set_contexts(
        env: &mut super::SearchEnv<'_>,
        plane_bsize: BLOCK_SIZE,
    ) {
        let mi_width = i32::from(mi_size_wide[plane_bsize as usize]);
        let mi_height = i32::from(mi_size_high[plane_bsize as usize]);
        let max_tx_size = env.txfm_begin(plane_bsize);
        let bh = tx_size_high_unit[max_tx_size as usize];
        let bw = tx_size_wide_unit[max_tx_size as usize];
        let mut idy = 0;
        while idy < mi_height {
            let mut idx = 0;
            while idx < mi_width {
                set_txfm_context(env, max_tx_size, idy, idx);
                idx += bw;
            }
            idy += bh;
        }
    }

    pub(super) fn update_cb_offsets(
        env: &mut super::SearchEnv<'_>,
        bsize: BLOCK_SIZE,
        subsampling_x: i32,
        subsampling_y: i32,
    ) {
        let mb = env.mb_state();
        let mut cb_offset = mb.cb_offset;
        advance_cb_offsets(
            &mut cb_offset,
            bsize,
            mb.is_chroma_ref,
            subsampling_x,
            subsampling_y,
        );
        env.write_mb(MbWrite::CbOffset(cb_offset));
    }

    pub(super) fn encode_superblock(
        env: &mut super::SearchEnv<'_>,
        dry_run: RUN_TYPE,
        bsize: BLOCK_SIZE,
        mut rate: Option<&mut i32>,
    ) {
        let cfg = env.frame_cfg();
        let mbmi0 = env.mbmi_info();
        let mb0 = env.mb_state();
        let mi_width = i32::from(mi_size_wide[bsize as usize]);
        let mi_height = i32::from(mi_size_high[bsize as usize]);
        let tx_mode_search_type = env.set_tx_size_search_method_ext();
        let mi_row = mb0.mi_row;
        let mi_col = mb0.mi_col;
        if !mbmi0.is_inter {
            env.encode_intra_superblock(
                bsize,
                dry_run,
                mbmi0.segment_id,
                cfg.num_planes,
                u8::from(cfg.allow_screen_content_tools),
                cfg.segid_preskip == 0 && cfg.seg_update_map != 0 && cfg.has_lossless_segment,
                cfg.allow_update_cdf,
                rate.as_deref_mut(),
            );
        } else {
            let start_plane = i32::from(
                mb0.reuse_inter_pred
                    && cfg.rt_sf.nonrd_check_partition_split == 0
                    && cfg.bit_depth == AOM_BITS_8,
            );
            env.encode_inter_superblock(
                bsize,
                dry_run,
                mi_row,
                mi_col,
                start_plane,
                cfg.num_planes,
                cfg.enable_obmc,
                cfg.allow_update_cdf,
                rate.as_deref_mut(),
            );
        }
        let mbmi = env.mbmi_info();
        let is_inter = mbmi.is_inter;
        let is_lossless = mbmi.is_lossless;
        let seg_skip = mbmi.seg_skip;
        if dry_run == 0 {
            if cfg.allow_intrabc && mbmi.is_intrabc {
                env.write_mb(MbWrite::IntrabcUsed);
            }
            if u32::from(tx_mode_search_type) == TX_MODE_SELECT
                && !is_lossless
                && mbmi.bsize > BLOCK_4X4
                && !(is_inter && (mbmi.skip_txfm != 0 || seg_skip))
            {
                if is_inter {
                    tx_partition_count_update(env, bsize, cfg.allow_update_cdf);
                } else {
                    if mbmi.tx_size != max_txsize_rect_lookup[bsize as usize] {
                        env.write_mb(MbWrite::TxbSplitCountInc);
                    }
                    if block_signals_txsize(bsize) != 0 && cfg.allow_update_cdf != 0 {
                        let tx_size_cat = bsize_to_tx_size_cat(bsize) as usize;
                        let depth = tx_size_to_depth(mbmi.tx_size, bsize);
                        let max_depths = bsize_to_max_depth(bsize);
                        env.update_tx_size_cdf_ext(tx_size_cat, depth as i8, max_depths + 1);
                    }
                }
                let rect_ok = env.is_rect_tx_allowed_cur();
                c_assert!(
                    is_rect_tx(mbmi.tx_size) == 0 || rect_ok,
                    c"IMPLIES(is_rect_tx(mbmi->tx_size), is_rect_tx_allowed(xd, mbmi))",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    532,
                    c"encode_superblock"
                );
            } else {
                let intra_tx_size = resolve_block_tx_size(
                    is_inter,
                    is_lossless,
                    bsize,
                    mbmi.tx_size,
                    tx_mode_search_type,
                    false,
                );
                let (rows, cols) = encode_superblock_tx_bounds(
                    cfg.mi_cols,
                    cfg.mi_rows,
                    mi_col,
                    mi_row,
                    mi_width,
                    mi_height,
                );
                env.fill_mi_tx_size(rows, cols, intra_tx_size);
                if intra_tx_size != max_txsize_rect_lookup[bsize as usize] {
                    env.write_mb(MbWrite::TxbSplitCountInc);
                }
            }
        }
        let mbmi_after = env.mbmi_info();
        if u32::from(tx_mode_search_type) == TX_MODE_SELECT
            && block_signals_txsize(mbmi_after.bsize) != 0
            && is_inter
            && !(mbmi_after.skip_txfm != 0 || seg_skip)
            && !is_lossless
        {
            if dry_run != 0 {
                tx_partition_set_contexts(env, bsize);
            }
        } else {
            let tx_size = resolve_block_tx_size(
                is_inter,
                is_lossless,
                bsize,
                mbmi_after.tx_size,
                tx_mode_search_type,
                true,
            );
            env.write_mb(MbWrite::MbmiTxSize(tx_size));
            let mb_now = env.mb_state();
            env.set_txfm_ctxs_ext(
                tx_size,
                mb_now.xd_width,
                mb_now.xd_height,
                i32::from((mbmi_after.skip_txfm != 0 || seg_skip) && mbmi_after.is_inter),
            );
        }
        let mbmi_cfl = env.mbmi_info();
        let mb_cfl = env.mb_state();
        if mbmi_cfl.is_inter && !mb_cfl.is_chroma_ref {
            env.cfl_store_if_allowed(mbmi_cfl.bsize, mbmi_cfl.tx_size);
        }
        if dry_run == 0
            && should_update_zeromv_cnt(
                cfg.oxcf_pass,
                cfg.svc_temporal_layer_id,
                cfg.rt_sf.use_temporal_noise_estimate,
                cfg.use_svc,
                cfg.svc_layer_is_key_frame,
                cfg.svc_spatial_layer_id,
                cfg.svc_number_spatial_layers,
            )
            && i32::from(mbmi_cfl.ref_frame[0]) == LAST_FRAME
            && mbmi_cfl.is_inter
            && i32::from(mbmi_cfl.segment_id) <= CR_SEGMENT_ID_BOOST2
        {
            env.update_zeromv_rows(mi_row, mi_col, bsize, mbmi_cfl.mv0.row, mbmi_cfl.mv0.col);
        }
    }

    pub(super) fn setup_block_rdmult(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        aq_mode: AQ_MODE,
        use_mbmi: bool,
    ) {
        let cfg = env.frame_cfg();
        let mut rdmult = cfg.rd_mult_base;
        env.write_mb(MbWrite::Rdmult(rdmult));
        if u32::from(aq_mode) != NO_AQ {
            c_assert!(
                use_mbmi,
                c"mbmi != NULL",
                c"upstream/aom/av1/encoder/partition_search.c",
                602,
                c"setup_block_rdmult"
            );
            let mut seg_id = env.mbmi_info().segment_id;
            if u32::from(aq_mode) == VARIANCE_AQ {
                if cfg.vaq_refresh != 0 {
                    let energy = if bsize <= BLOCK_16X16 {
                        env.mb_state().mb_energy
                    } else {
                        env.log_block_var_ext(bsize)
                    };
                    seg_id = energy as u8;
                    env.write_mb(MbWrite::MbmiSegmentId(seg_id));
                }
                rdmult = env.compute_set_rdmult(i32::from(seg_id));
                env.write_mb(MbWrite::Rdmult(rdmult));
            } else if u32::from(aq_mode) == COMPLEXITY_AQ {
                rdmult = env.compute_set_rdmult(i32::from(seg_id));
                env.write_mb(MbWrite::Rdmult(rdmult));
            } else if u32::from(aq_mode) == CYCLIC_REFRESH_AQ
                && cyclic_refresh_segment_id_boosted(i32::from(seg_id)) != 0
            {
                rdmult = env.cyclic_refresh_rdmult();
                env.write_mb(MbWrite::Rdmult(rdmult));
            }
        }
        if cfg.cb_delta_rdmult_enabled != 0 && cfg.rt_sf.use_nonrd_pick_mode == 0 {
            rdmult = env.get_cb_rdmult_ext(bsize, mi_row, mi_col);
            env.write_mb(MbWrite::Rdmult(rdmult));
        }
        if cfg.tuning == AOM_TUNE_SSIM
            || cfg.tuning == AOM_TUNE_IQ
            || cfg.tuning == AOM_TUNE_SSIMULACRA2
        {
            env.set_ssim_rdmult_ext(bsize, mi_row, mi_col);
        }
        let mb = env.mb_state();
        let final_rdmult = finalize_block_rdmult(
            mb.rdmult,
            u32::from(cfg.oxcf_mode) == ALLINTRA,
            mb.intra_sb_rdmult_modifier,
        );
        env.write_mb(MbWrite::Rdmult(final_rdmult));
    }

    pub(super) fn wait_for_top_right_sb(
        env: &mut super::SearchEnv<'_>,
        cfg: &FrameCfg<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) {
        if let Some((sb_row, sb_col)) = top_right_sb_coords(
            cfg.sb_size,
            cfg.mib_size_log2,
            bsize,
            mi_row,
            mi_col,
            cfg.tile_mi_row_start,
            cfg.tile_mi_col_start,
        ) {
            env.sync_read_top_right(sb_row, sb_col);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_sb_modes(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        rd_cost: &mut RD_STATS,
        partition: PARTITION_TYPE,
        bsize: BLOCK_SIZE,
        ctx: super::Pmc,
        mut best_rd: RD_STATS,
    ) {
        let cfg = env.frame_cfg();
        if cfg.part_sf.use_best_rd_for_pruning != 0 && best_rd.rdcost < 0 {
            env.pmc_set_invalid_rd(ctx);
            *rd_cost = invalid_rd_stats();
            return;
        }
        env.set_offsets_ext(mi_row, mi_col, bsize, true);
        let pmc = env.pmc_info(ctx);
        if cfg.part_sf.reuse_prev_rd_results_for_part_ab != 0 && pmc.rd_mode_is_ready != 0 {
            c_assert!(
                pmc.mic_bsize == bsize,
                c"ctx->mic.bsize == bsize",
                c"upstream/aom/av1/encoder/partition_search.c",
                859,
                c"pick_sb_modes"
            );
            c_assert!(
                pmc.mic_partition == partition,
                c"ctx->mic.partition == partition",
                c"upstream/aom/av1/encoder/partition_search.c",
                860,
                c"pick_sb_modes"
            );
            rd_cost.rate = pmc.rd_stats.rate;
            rd_cost.dist = pmc.rd_stats.dist;
            rd_cost.rdcost = pmc.rd_stats.rdcost;
            return;
        }
        wait_for_top_right_sb(env, &cfg, bsize, mi_row, mi_col);
        env.write_mb(MbWrite::MbmiBsize(bsize));
        env.write_mb(MbWrite::MbmiPartition(partition));
        env.attach_ctx_plane_buffers_ext(ctx, bsize, cfg.num_planes as usize);
        env.pmc_clear_skippable(ctx);
        env.write_mb(MbWrite::MbmiSkipTxfm(0));
        env.write_mb(MbWrite::MbmiSkipMode(0));
        let src_var = env.perpixel_variance_y(bsize);
        env.write_mb(MbWrite::SourceVariance(src_var));
        env.set_mode_eval_default();
        let orig_rdmult = env.mb_state().rdmult;
        setup_block_rdmult(env, mi_row, mi_col, bsize, cfg.aq_mode, true);
        let cur_rdmult = env.mb_state().rdmult;
        env.set_error_per_bit_ext(cur_rdmult);
        rd_cost_update(cur_rdmult, &mut best_rd);
        if cfg.part_sf.use_best_rd_for_pruning == 0 {
            best_rd = invalid_rd_stats();
        }
        let seg_skip = env.mbmi_info().seg_skip;
        env.rd_pick_mode_dispatch(
            cfg.is_intra_only,
            seg_skip,
            mi_row,
            mi_col,
            rd_cost,
            bsize,
            ctx,
            best_rd.rdcost,
        );
        if rd_cost.rate != i32::MAX
            && u32::from(cfg.aq_mode) == COMPLEXITY_AQ
            && bsize >= BLOCK_16X16
        {
            env.caq_select_segment_ext(bsize, mi_row, mi_col, rd_cost.rate);
        }
        env.write_mb(MbWrite::Rdmult(orig_rdmult));
        if rd_cost.rate == i32::MAX {
            rd_cost.rdcost = i64::MAX;
        }
        env.pmc_store_rd_stats(ctx, rd_cost);
    }

    pub(super) fn update_stats(env: &mut super::SearchEnv<'_>) {
        let cfg = env.frame_cfg();
        let mbmi = env.mbmi_info();
        let bsize = mbmi.bsize;
        if cfg.skip_mode_flag != 0 && !mbmi.seg_ref_active && is_comp_ref_allowed(bsize) != 0 {
            env.stats_update_skip_mode_cdf(mbmi.skip_mode as i8);
        }
        if mbmi.skip_mode == 0 && !mbmi.seg_ref_active {
            env.stats_update_skip_txfm_cdf(mbmi.skip_txfm as i8);
        }
        if !mbmi.is_inter {
            env.stats_sum_intra(cfg.is_intra_only);
        }
        if cfg.allow_intrabc {
            env.stats_update_intrabc(mbmi.is_intrabc);
        }
        if cfg.is_intra_only || mbmi.skip_mode != 0 {
            return;
        }
        if !mbmi.seg_ref_active {
            env.stats_update_intra_inter_cdf(mbmi.is_inter);
            if mbmi.is_inter {
                let ref0 = i32::from(mbmi.ref_frame[0]);
                let ref1 = i32::from(mbmi.ref_frame[1]);
                if u32::from(cfg.reference_mode) == REFERENCE_MODE_SELECT
                    && is_comp_ref_allowed(bsize) != 0
                {
                    env.stats_update_ref_mode_cdf(mbmi.is_compound);
                }
                let (updates, len) =
                    plan_ref_frame_cdf_updates(mbmi.is_compound, mbmi.is_uni_comp, ref0, ref1);
                for u in &updates[..len] {
                    env.stats_update_ref_cdf(u.kind, u.sym, u.nsymbs);
                }
                if cfg.enable_interintra_compound != 0 && mbmi.is_interintra_allowed {
                    let bsize_group = size_group_lookup[bsize as usize] as usize;
                    env.stats_update_interintra_cdfs(
                        bsize,
                        bsize_group,
                        ref1 == INTRA_FRAME,
                        mbmi.interintra_mode as i8,
                        av1_is_wedge_used(bsize) != 0,
                        mbmi.use_wedge_interintra,
                        mbmi.interintra_wedge_index,
                    );
                }
                let motion_allowed = if cfg.switchable_motion_mode {
                    env.motion_mode_allowed_cur(i32::from(cfg.allow_warped_motion))
                } else {
                    SIMPLE_TRANSLATION as MOTION_MODE
                };
                if ref1 != INTRA_FRAME {
                    if u32::from(motion_allowed) == WARPED_CAUSAL {
                        env.stats_update_motion_mode_cdf(bsize, mbmi.motion_mode as i8, false);
                    } else if u32::from(motion_allowed) == OBMC_CAUSAL {
                        env.stats_update_motion_mode_cdf(
                            bsize,
                            i8::from(u32::from(mbmi.motion_mode) == OBMC_CAUSAL),
                            true,
                        );
                    }
                }
                if mbmi.is_compound {
                    c_assert!(
                        u32::from(cfg.reference_mode) != SINGLE_REFERENCE
                            && is_inter_compound_mode(mbmi.mode) != 0
                            && u32::from(mbmi.motion_mode) == SIMPLE_TRANSLATION,
                        c"current_frame->reference_mode != SINGLE_REFERENCE && is_inter_compound_mode(mbmi->mode) && mbmi->motion_mode == SIMPLE_TRANSLATION",
                        c"upstream/aom/av1/encoder/partition_search.c",
                        1277,
                        c"update_stats"
                    );
                    let masked_compound_used =
                        is_any_masked_compound_used(bsize) != 0 && cfg.enable_masked_compound != 0;
                    if masked_compound_used {
                        env.stats_update_comp_group_cdf(mbmi.comp_group_idx as i8);
                    }
                    if mbmi.comp_group_idx == 0 {
                        env.stats_update_comp_index_cdf(mbmi.compound_idx as i8);
                    } else {
                        c_assert!(
                            masked_compound_used,
                            c"masked_compound_used",
                            c"upstream/aom/av1/encoder/partition_search.c",
                            1298,
                            c"update_stats"
                        );
                        if is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0
                        {
                            env.stats_update_comp_type_cdf(
                                bsize,
                                (i32::from(mbmi.interinter_comp_type) - COMPOUND_WEDGE as i32)
                                    as i8,
                            );
                        }
                    }
                }
                if u32::from(mbmi.interinter_comp_type) == COMPOUND_WEDGE
                    && is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0
                {
                    env.stats_update_wedge_idx_cdf(bsize, mbmi.interinter_wedge_index);
                }
            }
        }
        if mbmi.is_inter && cfg.interp_filter == SWITCHABLE {
            env.stats_update_interp_filter_if_needed(i32::from(cfg.enable_dual_filter));
        }
        if mbmi.is_inter && !mbmi.seg_skip {
            let mode = mbmi.mode;
            env.stats_update_inter_mode(mode, mbmi.is_compound);
            let new_mv = u32::from(mode) == NEWMV || u32::from(mode) == NEW_NEWMV;
            let has_nearmv = have_nearmv_in_inter_mode(mode) != 0;
            if new_mv || has_nearmv {
                let (ref_frame_type, ref_mv_count) = env.stats_ref_mv_count();
                let (drl_updates, len) = plan_drl_cdf_updates(
                    new_mv,
                    has_nearmv,
                    i32::from(mbmi.ref_mv_idx),
                    ref_mv_count,
                );
                for u in &drl_updates[..len] {
                    env.stats_update_drl_cdf(ref_frame_type, u.weight_idx, u.sym);
                }
            }
            if have_newmv_in_inter_mode(mode) != 0 {
                let allow_hp = if cfg.cur_frame_force_integer_mv {
                    MV_SUBPEL_NONE as MvSubpelPrecision
                } else {
                    cfg.allow_high_precision_mv as MvSubpelPrecision
                };
                let (refs, len) = plan_mv_stat_refs(mode, mbmi.is_compound);
                for &r in &refs[..len] {
                    env.stats_update_mv(r, allow_hp);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_b(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        dry_run: RUN_TYPE,
        bsize: BLOCK_SIZE,
        partition: PARTITION_TYPE,
        ctx: super::Pmc,
        rate: Option<&mut i32>,
    ) {
        let cfg = env.frame_cfg();
        env.set_offsets_ext(mi_row, mi_col, bsize, false);
        let origin_mult = env.mb_state().rdmult;
        setup_block_rdmult(env, mi_row, mi_col, bsize, NO_AQ as AQ_MODE, false);
        env.write_mb(MbWrite::MbmiPartition(partition));
        env.update_state_ext(ctx, mi_row, mi_col, bsize, dry_run);
        if dry_run == 0 {
            env.write_mb(MbWrite::CopyCbOffsetsToFrame);
            check_cb_offsets_in_sb(
                env.mb_state().cb_offset,
                cfg.sb_size,
                cfg.subsampling_x,
                cfg.subsampling_y,
                1445,
                1448,
                c"encode_b",
            );
        }
        encode_superblock(env, dry_run, bsize, rate);
        if dry_run == 0 {
            update_cb_offsets(env, bsize, cfg.subsampling_x, cfg.subsampling_y);
            let mbmi = env.mbmi_info();
            let frame_lf_count = if cfg.num_planes > 1 {
                FRAME_LF_COUNT
            } else {
                FRAME_LF_COUNT - 2
            } as usize;
            if bsize == cfg.sb_size && mbmi.skip_txfm == 1 && cfg.delta_lf_present_flag != 0 {
                env.write_mb(MbWrite::SyncSbSkipDeltaLf(frame_lf_count));
            }
            if mbmi.is_compound {
                env.write_mb(MbWrite::MbmiCompGroupIdx(compute_comp_group_idx(
                    mbmi.compound_idx,
                    mbmi.interinter_comp_type,
                )));
            }
            let mib_mask = cfg.mib_size - 1;
            let super_block_upper_left = (mi_row & mib_mask) == 0 && (mi_col & mib_mask) == 0;
            if cfg.delta_q_present_flag != 0
                && (bsize != cfg.sb_size || mbmi.skip_txfm == 0)
                && super_block_upper_left
            {
                env.write_mb(MbWrite::SyncDeltaQAndLf(
                    cfg.delta_lf_present_flag != 0,
                    if cfg.delta_lf_multi != 0 {
                        frame_lf_count
                    } else {
                        0
                    },
                ));
            }
            if mbmi.skip_mode != 0 {
                c_assert!(
                    !cfg.is_intra_only,
                    c"!frame_is_intra_only(cm)",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    1495,
                    c"encode_b"
                );
                env.write_mb(MbWrite::SkipModeUsedFlag);
                if u32::from(cfg.reference_mode) == REFERENCE_MODE_SELECT {
                    c_assert!(
                        mbmi.is_compound,
                        c"has_second_ref(mbmi)",
                        c"upstream/aom/av1/encoder/partition_search.c",
                        1498,
                        c"encode_b"
                    );
                    env.write_mb(MbWrite::CompoundRefUsedFlag);
                }
                env.set_ref_ptrs_cur(false);
            } else if !mbmi.seg_ref_active && mbmi.is_inter {
                if u32::from(cfg.reference_mode) == REFERENCE_MODE_SELECT && mbmi.is_compound {
                    env.write_mb(MbWrite::CompoundRefUsedFlag);
                }
                env.set_ref_ptrs_cur(true);
            }
            if cfg.allow_update_cdf != 0 {
                update_stats(env);
            }
            if (cfg.inter_sf.prune_obmc_prob_thresh > 0
                && cfg.inter_sf.prune_obmc_prob_thresh < i32::MAX)
                || (cfg.allow_warped_motion && cfg.inter_sf.prune_warped_prob_thresh > 0)
            {
                if !mbmi.seg_ref_active
                    && mbmi.is_inter
                    && i32::from(mbmi.ref_frame[1]) != INTRA_FRAME
                {
                    let motion_allowed = if cfg.switchable_motion_mode {
                        env.motion_mode_allowed_cur(i32::from(cfg.allow_warped_motion))
                    } else {
                        SIMPLE_TRANSLATION as MOTION_MODE
                    };
                    env.record_obmc_warped_used(bsize, motion_allowed, mbmi.motion_mode);
                }
            }
        }
        env.copy_mbmi_ext_to_frame();
        env.write_mb(MbWrite::Rdmult(origin_mult));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_sb(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        dry_run: RUN_TYPE,
        bsize: BLOCK_SIZE,
        pc_tree: super::PcNode,
        mut rate: Option<&mut i32>,
    ) {
        c_assert!(
            bsize < BLOCK_SIZES_ALL,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/partition_search.c",
            1588,
            c"encode_sb"
        );
        let cfg = env.frame_cfg();
        let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
        let ctx = if bsize >= BLOCK_8X8 {
            env.partition_plane_context_ext(mi_row, mi_col, bsize)
        } else {
            -1
        };
        let partition = env.pc_partitioning(pc_tree);
        let subsize = get_partition_subsize(bsize, partition);
        if mi_row >= cfg.mi_rows || mi_col >= cfg.mi_cols || subsize == BLOCK_INVALID {
            return;
        }
        if dry_run == 0 && ctx >= 0 {
            let has_rows = mi_row + hbs < cfg.mi_rows;
            let has_cols = mi_col + hbs < cfg.mi_cols;
            if has_rows && has_cols && cfg.allow_update_cdf != 0 {
                env.update_partition_cdf_ext(
                    ctx as usize,
                    partition as i8,
                    partition_cdf_length(bsize),
                );
            }
        }
        let (steps, len) = plan_encode_sb(
            mi_row,
            mi_col,
            bsize,
            partition,
            subsize,
            cfg.mi_rows,
            cfg.mi_cols,
        );
        for step in &steps[..len] {
            match step.slot {
                SbSlot::Split(idx) => {
                    let child = env.pc_split_child(pc_tree, idx);
                    encode_sb(
                        env,
                        step.mi_row,
                        step.mi_col,
                        dry_run,
                        step.bsize,
                        child,
                        rate.as_deref_mut(),
                    );
                }
                slot => {
                    let pmc_slot = match slot {
                        SbSlot::None => PmcSlot::None,
                        SbSlot::Horz(i) => PmcSlot::Horz(i),
                        SbSlot::Vert(i) => PmcSlot::Vert(i),
                        SbSlot::HorzA(i) => PmcSlot::HorzA(i),
                        SbSlot::HorzB(i) => PmcSlot::HorzB(i),
                        SbSlot::VertA(i) => PmcSlot::VertA(i),
                        SbSlot::VertB(i) => PmcSlot::VertB(i),
                        SbSlot::Horz4(i) => PmcSlot::Horz4(i),
                        SbSlot::Vert4(i) => PmcSlot::Vert4(i),
                        SbSlot::Split(_) => unreachable!(),
                    };
                    let ctx_pmc = env.pc_get_pmc(pc_tree, pmc_slot);
                    encode_b(
                        env,
                        step.mi_row,
                        step.mi_col,
                        dry_run,
                        step.bsize,
                        partition,
                        ctx_pmc,
                        rate.as_deref_mut(),
                    );
                }
            }
        }
        env.update_ext_partition_context_ext(mi_row, mi_col, subsize, bsize, partition);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rd_use_partition(
        env: &mut super::SearchEnv<'_>,
        mib: super::MibPtr,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        do_recon: i32,
        pc_tree: super::PcNode,
    ) -> (i32, i64, bool) {
        let cfg = env.frame_cfg();
        let bs = i32::from(mi_size_wide[bsize as usize]);
        let hbs = bs / 2;
        let pl = if bsize >= BLOCK_8X8 {
            env.partition_plane_context_ext(mi_row, mi_col, bsize) as usize
        } else {
            0
        };
        let partition = if bsize >= BLOCK_8X8 {
            env.get_partition_ext(mi_row, mi_col, bsize)
        } else {
            PARTITION_NONE as PARTITION_TYPE
        };
        let subsize = get_partition_subsize(bsize, partition);
        let mut last_part_rdc = invalid_rd_stats();
        let mut none_rdc = invalid_rd_stats();
        let mut chosen_rdc = invalid_rd_stats();
        let invalid_rdc = invalid_rd_stats();
        let bs_type = env.mib_read_bsize(mib);
        let mut use_partition_none = false;
        env.write_mb(MbWrite::TryMergePart(0));
        let ctx_none = env.pc_ensure_pmc(pc_tree, PmcSlot::None, bsize, false);
        if mi_row >= cfg.mi_rows || mi_col >= cfg.mi_cols {
            return (0, 0, false);
        }
        c_assert!(
            mi_size_wide[bsize as usize] == mi_size_high[bsize as usize],
            c"mi_size_wide[bsize] == mi_size_high[bsize]",
            c"upstream/aom/av1/encoder/partition_search.c",
            1803,
            c"av1_rd_use_partition"
        );
        c_assert!(
            bsize >= cfg.part_sf.default_min_partition_size,
            c"bsize >= cpi->sf.part_sf.default_min_partition_size",
            c"upstream/aom/av1/encoder/partition_search.c",
            1805,
            c"av1_rd_use_partition"
        );
        env.pc_set_partitioning(pc_tree, partition);
        env.set_txfm_context_ptrs_ext(cfg.tile_row, mi_row, mi_col);
        let mut x_ctx = env.save_context(mi_row, mi_col, bsize, cfg.num_planes);
        if bsize == BLOCK_16X16 && cfg.vaq_refresh != 0 {
            env.set_offsets_ext(mi_row, mi_col, bsize, true);
            let e = env.log_block_var_ext(bsize);
            env.write_mb(MbWrite::MbEnergy(e));
        }
        let orig_rdmult = env.mb_state().rdmult;
        setup_block_rdmult(env, mi_row, mi_col, bsize, NO_AQ as AQ_MODE, false);
        if u32::from(partition) != PARTITION_NONE
            && is_adjust_var_based_part_enabled(
                cfg.part_sf.partition_search_type,
                cfg.part_sf.adjust_var_based_rd_partitioning,
                cfg.base_qindex,
                cfg.width,
                cfg.height,
                bsize,
            )
            && mi_row + hbs < cfg.mi_rows
            && mi_col + hbs < cfg.mi_cols
        {
            c_assert!(
                bsize > cfg.part_sf.default_min_partition_size,
                c"bsize > cpi->sf.part_sf.default_min_partition_size",
                c"upstream/aom/av1/encoder/partition_search.c",
                1833,
                c"av1_rd_use_partition"
            );
            env.mib_write_bsize(mib, bsize);
            env.pc_set_partitioning(pc_tree, PARTITION_NONE as PARTITION_TYPE);
            env.write_mb(MbWrite::TryMergePart(1));
            pick_sb_modes(
                env,
                mi_row,
                mi_col,
                &mut none_rdc,
                PARTITION_NONE as PARTITION_TYPE,
                bsize,
                ctx_none,
                invalid_rdc,
            );
            if none_rdc.rate < i32::MAX {
                none_rdc.rate += env.mode_part_cost(pl, PARTITION_NONE as usize);
                none_rdc.rdcost = rdcost(env.mb_state().rdmult, none_rdc.rate, none_rdc.dist);
            }
            if none_rdc.rate < i32::MAX && none_rdc.skip_txfm == 1 {
                use_partition_none = true;
            }
            env.restore_context(&x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
            env.mib_write_bsize(mib, bs_type);
            env.pc_set_partitioning(pc_tree, partition);
        }
        env.pc_ensure_splits(pc_tree, subsize, false);
        match u32::from(partition) {
            PARTITION_NONE => {
                pick_sb_modes(
                    env,
                    mi_row,
                    mi_col,
                    &mut last_part_rdc,
                    PARTITION_NONE as PARTITION_TYPE,
                    bsize,
                    ctx_none,
                    invalid_rdc,
                );
            }
            PARTITION_HORZ => {
                if use_partition_none {
                    last_part_rdc = invalid_rd_stats();
                } else {
                    let h0 = env.pc_alloc_pmc(pc_tree, PmcSlot::Horz(0), subsize);
                    let h1 = env.pc_alloc_pmc(pc_tree, PmcSlot::Horz(1), subsize);
                    pick_sb_modes(
                        env,
                        mi_row,
                        mi_col,
                        &mut last_part_rdc,
                        PARTITION_HORZ as PARTITION_TYPE,
                        subsize,
                        h0,
                        invalid_rdc,
                    );
                    if last_part_rdc.rate != i32::MAX
                        && bsize >= BLOCK_8X8
                        && mi_row + hbs < cfg.mi_rows
                    {
                        let mut tmp_rdc = init_rd_stats();
                        env.update_state_ext(
                            h0,
                            mi_row,
                            mi_col,
                            subsize,
                            DRY_RUN_NORMAL as RUN_TYPE,
                        );
                        encode_superblock(env, DRY_RUN_NORMAL as RUN_TYPE, subsize, None);
                        pick_sb_modes(
                            env,
                            mi_row + hbs,
                            mi_col,
                            &mut tmp_rdc,
                            PARTITION_HORZ as PARTITION_TYPE,
                            subsize,
                            h1,
                            invalid_rdc,
                        );
                        if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX {
                            last_part_rdc = invalid_rd_stats();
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
                    last_part_rdc = invalid_rd_stats();
                } else {
                    let v0 = env.pc_alloc_pmc(pc_tree, PmcSlot::Vert(0), subsize);
                    let v1 = env.pc_alloc_pmc(pc_tree, PmcSlot::Vert(1), subsize);
                    pick_sb_modes(
                        env,
                        mi_row,
                        mi_col,
                        &mut last_part_rdc,
                        PARTITION_VERT as PARTITION_TYPE,
                        subsize,
                        v0,
                        invalid_rdc,
                    );
                    if last_part_rdc.rate != i32::MAX
                        && bsize >= BLOCK_8X8
                        && mi_col + hbs < cfg.mi_cols
                    {
                        let mut tmp_rdc = init_rd_stats();
                        env.update_state_ext(
                            v0,
                            mi_row,
                            mi_col,
                            subsize,
                            DRY_RUN_NORMAL as RUN_TYPE,
                        );
                        encode_superblock(env, DRY_RUN_NORMAL as RUN_TYPE, subsize, None);
                        let v_second = if bsize > BLOCK_8X8 { v1 } else { v0 };
                        pick_sb_modes(
                            env,
                            mi_row,
                            mi_col + hbs,
                            &mut tmp_rdc,
                            PARTITION_VERT as PARTITION_TYPE,
                            subsize,
                            v_second,
                            invalid_rdc,
                        );
                        if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX {
                            last_part_rdc = invalid_rd_stats();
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
                    last_part_rdc = invalid_rd_stats();
                } else {
                    last_part_rdc.rate = 0;
                    last_part_rdc.dist = 0;
                    last_part_rdc.rdcost = 0;
                    for i in 0..SUB_PARTITIONS_SPLIT {
                        let x_idx = (i & 1) * hbs;
                        let y_idx = (i >> 1) * hbs;
                        let jj = i >> 1;
                        let ii = i & 1;
                        if mi_row + y_idx >= cfg.mi_rows || mi_col + x_idx >= cfg.mi_cols {
                            continue;
                        }
                        let child_mib = env.mib_offset(mib, jj * hbs * cfg.mi_stride + ii * hbs);
                        let child_tree = env.pc_split_child(pc_tree, i as usize);
                        let (r, d, written) = rd_use_partition(
                            env,
                            child_mib,
                            mi_row + y_idx,
                            mi_col + x_idx,
                            subsize,
                            i32::from(i != SUB_PARTITIONS_SPLIT - 1),
                            child_tree,
                        );
                        let (tr, td) = if written { (r, d) } else { (0, 0) };
                        if tr == i32::MAX || td == i64::MAX {
                            last_part_rdc = invalid_rd_stats();
                            break;
                        }
                        last_part_rdc.rate += tr;
                        last_part_rdc.dist += td;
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
            last_part_rdc.rate += env.mode_part_cost(pl, partition as usize);
            last_part_rdc.rdcost = rdcost(
                env.mb_state().rdmult,
                last_part_rdc.rate,
                last_part_rdc.dist,
            );
        }
        if u32::from(cfg.part_sf.partition_search_type) == VAR_BASED_PARTITION
            && cfg.part_sf.adjust_var_based_rd_partitioning > 2
            && u32::from(partition) != PARTITION_SPLIT
            && bsize > BLOCK_8X8
            && (mi_row + bs < cfg.mi_rows || mi_row + hbs == cfg.mi_rows)
            && (mi_col + bs < cfg.mi_cols || mi_col + hbs == cfg.mi_cols)
        {
            let split_subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
            chosen_rdc.rate = 0;
            chosen_rdc.dist = 0;
            env.restore_context(&x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
            env.pc_set_partitioning(pc_tree, PARTITION_SPLIT as PARTITION_TYPE);
            for i in 0..SUB_PARTITIONS_SPLIT {
                let x_idx = (i & 1) * hbs;
                let y_idx = (i >> 1) * hbs;
                if mi_row + y_idx >= cfg.mi_rows || mi_col + x_idx >= cfg.mi_cols {
                    continue;
                }
                let mut tmp_rdc = invalid_rd_stats();
                x_ctx = env.save_context(mi_row, mi_col, bsize, cfg.num_planes);
                let child = env.pc_split_child(pc_tree, i as usize);
                env.pc_set_partitioning(child, PARTITION_NONE as PARTITION_TYPE);
                let child_none = env.pc_ensure_pmc(child, PmcSlot::None, split_subsize, false);
                pick_sb_modes(
                    env,
                    mi_row + y_idx,
                    mi_col + x_idx,
                    &mut tmp_rdc,
                    PARTITION_SPLIT as PARTITION_TYPE,
                    split_subsize,
                    child_none,
                    invalid_rdc,
                );
                env.restore_context(&x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
                if tmp_rdc.rate == i32::MAX || tmp_rdc.dist == i64::MAX {
                    chosen_rdc = invalid_rd_stats();
                    break;
                }
                chosen_rdc.rate += tmp_rdc.rate;
                chosen_rdc.dist += tmp_rdc.dist;
                if i != SUB_PARTITIONS_SPLIT - 1 {
                    encode_sb(
                        env,
                        mi_row + y_idx,
                        mi_col + x_idx,
                        OUTPUT_ENABLED as RUN_TYPE,
                        split_subsize,
                        child,
                        None,
                    );
                }
                chosen_rdc.rate += env.mode_part_cost(pl, PARTITION_NONE as usize);
            }
            if chosen_rdc.rate < i32::MAX {
                chosen_rdc.rate += env.mode_part_cost(pl, PARTITION_SPLIT as usize);
                chosen_rdc.rdcost = rdcost(env.mb_state().rdmult, chosen_rdc.rate, chosen_rdc.dist);
            }
        }
        if last_part_rdc.rdcost < chosen_rdc.rdcost {
            env.mib_write_bsize(mib, bs_type);
            if bsize >= BLOCK_8X8 {
                env.pc_set_partitioning(pc_tree, partition);
            }
            chosen_rdc = last_part_rdc;
        }
        if none_rdc.rdcost < i64::MAX
            && none_rdc.rdcost - (none_rdc.rdcost >> 9) < chosen_rdc.rdcost
        {
            env.mib_write_bsize(mib, bsize);
            if bsize >= BLOCK_8X8 {
                env.pc_set_partitioning(pc_tree, PARTITION_NONE as PARTITION_TYPE);
            }
            chosen_rdc = none_rdc;
        }
        env.restore_context(&x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
        if bsize == cfg.sb_size {
            c_assert!(
                chosen_rdc.rate < i32::MAX && chosen_rdc.dist < i64::MAX,
                c"chosen_rdc.rate < INT_MAX && chosen_rdc.dist < INT64_MAX",
                c"upstream/aom/av1/encoder/partition_search.c",
                2064,
                c"av1_rd_use_partition"
            );
        }
        if do_recon != 0 {
            if bsize == cfg.sb_size {
                env.write_mb(MbWrite::CbOffset([0, 0]));
                encode_sb(
                    env,
                    mi_row,
                    mi_col,
                    OUTPUT_ENABLED as RUN_TYPE,
                    bsize,
                    pc_tree,
                    None,
                );
            } else {
                encode_sb(
                    env,
                    mi_row,
                    mi_col,
                    DRY_RUN_NORMAL as RUN_TYPE,
                    bsize,
                    pc_tree,
                    None,
                );
            }
        }
        env.write_mb(MbWrite::Rdmult(orig_rdmult));
        (chosen_rdc.rate, chosen_rdc.dist, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_b_nonrd(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        dry_run: RUN_TYPE,
        bsize: BLOCK_SIZE,
        partition: PARTITION_TYPE,
        ctx: super::Pmc,
        rate: Option<&mut i32>,
    ) {
        let cfg = env.frame_cfg();
        env.set_offsets_ext(mi_row, mi_col, bsize, false);
        let origin_mult = env.mb_state().rdmult;
        setup_block_rdmult(env, mi_row, mi_col, bsize, NO_AQ as AQ_MODE, false);
        env.write_mb(MbWrite::MbmiPartition(partition));
        env.update_state_ext(ctx, mi_row, mi_col, bsize, dry_run);
        if dry_run == 0 {
            env.write_mb(MbWrite::CopyCbOffsetsToFrame);
            check_cb_offsets_in_sb(
                env.mb_state().cb_offset,
                cfg.sb_size,
                cfg.subsampling_x,
                cfg.subsampling_y,
                2116,
                2119,
                c"encode_b_nonrd",
            );
        }
        if !env.mbmi_info().is_inter {
            env.write_mb(MbWrite::MbmiSkipTxfm(0));
        }
        encode_superblock(env, dry_run, bsize, rate);
        if dry_run == 0 {
            update_cb_offsets(env, bsize, cfg.subsampling_x, cfg.subsampling_y);
            let mbmi = env.mbmi_info();
            if mbmi.is_compound {
                env.write_mb(MbWrite::MbmiCompGroupIdx(compute_comp_group_idx(
                    mbmi.compound_idx,
                    mbmi.interinter_comp_type,
                )));
                env.write_mb(MbWrite::MbmiCompoundIdx(1));
            }
            if mbmi.skip_mode != 0 {
                c_assert!(
                    !cfg.is_intra_only,
                    c"!frame_is_intra_only(cm)",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    2136,
                    c"encode_b_nonrd"
                );
                env.write_mb(MbWrite::SkipModeUsedFlag);
                if u32::from(cfg.reference_mode) == REFERENCE_MODE_SELECT && mbmi.is_compound {
                    env.write_mb(MbWrite::CompoundRefUsedFlag);
                }
                env.set_ref_ptrs_cur(false);
            } else if !mbmi.seg_ref_active && mbmi.is_inter {
                if u32::from(cfg.reference_mode) == REFERENCE_MODE_SELECT && mbmi.is_compound {
                    env.write_mb(MbWrite::CompoundRefUsedFlag);
                }
                env.set_ref_ptrs_cur(true);
            }
            if cfg.loopfilter_control == LOOPFILTER_SELECTIVELY
                && (u32::from(mbmi.mode) == NEWMV || u32::from(mbmi.mode) < INTRA_MODE_END)
            {
                env.write_mb(MbWrite::NewmvOrIntraAdd(
                    i32::from(mi_size_high[bsize as usize])
                        * i32::from(mi_size_wide[bsize as usize]),
                ));
            }
            if cfg.allow_update_cdf != 0 {
                update_stats(env);
            }
        }
        let mbmi_end = env.mbmi_info();
        if (u32::from(cfg.aq_mode) == CYCLIC_REFRESH_AQ
            || cfg.active_map_enabled != 0
            || cfg.roi_enabled != 0)
            && mbmi_end.skip_txfm != 0
            && cfg.rtc_external_ratectrl == 0
            && cfg.seg_enabled != 0
        {
            env.cyclic_reset_segment_skip_ext(mi_row, mi_col, bsize, dry_run);
        }
        env.copy_mbmi_ext_to_frame();
        env.write_mb(MbWrite::Rdmult(origin_mult));
    }

    pub(super) fn get_force_zeromv_skip_flag_for_blk(
        env: &mut super::SearchEnv<'_>,
        bsize: BLOCK_SIZE,
    ) -> i32 {
        let force_sb = env.mb_state().force_zeromv_skip_for_sb;
        if force_sb < 2 {
            return force_sb;
        }
        let cfg = env.frame_cfg();
        if bsize == cfg.sb_size {
            return 0;
        }
        env.check_zeromv_skip_sads(bsize, cfg.num_planes as usize)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_sb_modes_nonrd(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        rd_cost: &mut RD_STATS,
        bsize: BLOCK_SIZE,
        ctx: super::Pmc,
    ) {
        let cfg = env.frame_cfg();
        if bsize != cfg.sb_size || cfg.rt_sf.nonrd_check_partition_split == 1 {
            env.set_offsets_ext(mi_row, mi_col, bsize, true);
        }
        #[cfg(debug_assertions)]
        env.assert_last_set_offsets(mi_row, mi_col, bsize);
        let seg_skip = env.mbmi_info().seg_skip;
        wait_for_top_right_sb(env, &cfg, bsize, mi_row, mi_col);
        env.attach_ctx_plane_buffers_ext(ctx, bsize, cfg.num_planes as usize);
        if !seg_skip {
            let fz = get_force_zeromv_skip_flag_for_blk(env, bsize);
            env.write_mb(MbWrite::ForceZeromvBlk(fz));
            if fz == 0 && (env.mb_state().source_variance == u32::MAX || bsize < cfg.sb_size) {
                let sv = env.perpixel_variance_y(bsize);
                env.write_mb(MbWrite::SourceVariance(sv));
            }
        }
        let orig_rdmult = env.mb_state().rdmult;
        setup_block_rdmult(env, mi_row, mi_col, bsize, cfg.aq_mode, true);
        if cfg.roi_enabled != 0 && cfg.roi_delta_qp_enabled != 0 && env.mbmi_info().segment_id != 0
        {
            env.write_mb(MbWrite::Rdmult(cfg.roi_rdmult_delta_qp));
        }
        let rdmult = env.mb_state().rdmult;
        env.set_error_per_bit_ext(rdmult);
        if cfg.is_intra_only {
            let use_rdopt = should_use_hybrid_rdopt(
                cfg.rt_sf.hybrid_intra_pickmode,
                bsize,
                env.mb_state().source_variance,
            );
            env.nonrd_pick_mode_dispatch(true, use_rdopt, rd_cost, bsize, ctx);
        } else {
            if seg_skip {
                env.write_mb(MbWrite::ForceZeromvBlk(1));
            }
            env.nonrd_pick_mode_dispatch(false, false, rd_cost, bsize, ctx);
        }
        if cfg.rt_sf.skip_cdef_sb != 0 {
            let mi_row_sb = mi_row - mi_row % MI_SIZE_64X64;
            let mi_col_sb = mi_col - mi_col % MI_SIZE_64X64;
            let cur_cdef = env.read_sb_cdef_strength(mi_row_sb, mi_col_sb);
            let mb = env.mb_state();
            let mbmi = env.mbmi_info();
            let new_strength = compute_cdef_strength_for_sb(
                cfg.rt_sf.skip_cdef_sb,
                cur_cdef,
                seg_skip,
                cfg.rc_frames_since_key,
                cfg.rc_high_source_sad,
                mb.color_sensitivity,
                mb.source_variance,
                cfg.oxcf_speed,
                cfg.width,
                cfg.height,
                cfg.content,
                mbmi.mode,
            );
            env.set_sb_cdef_strength(mi_row_sb, mi_col_sb, ctx, new_strength);
        }
        env.write_mb(MbWrite::Rdmult(orig_rdmult));
        env.pmc_store_rd_stats(ctx, rd_cost);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_split_partition(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        pl: usize,
        pc_tree: super::PcNode,
    ) -> bool {
        let cfg = env.frame_cfg();
        let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
        if mi_row + i32::from(mi_size_high[bsize as usize]) >= cfg.mi_rows
            || mi_col + i32::from(mi_size_wide[bsize as usize]) >= cfg.mi_cols
        {
            return false;
        }
        if bsize <= BLOCK_8X8 || cfg.is_intra_only {
            return false;
        }
        if env.mb_state().source_sad_nonrd <= kLowSad {
            return false;
        }
        let block_sad = env.compute_last_frame_block_sad(mi_row, mi_col, bsize, cfg.num_planes);
        let blk_pix =
            i32::from(block_size_wide[bsize as usize]) * i32::from(block_size_high[bsize as usize]);
        if block_sad / blk_pix < 25 {
            return false;
        }
        let x_ctx = env.save_context(mi_row, mi_col, bsize, 3);
        let mut none_rdc = invalid_rd_stats();
        env.set_txfm_context_ptrs_ext(cfg.tile_row, mi_row, mi_col);
        env.pc_set_partitioning(pc_tree, PARTITION_NONE as PARTITION_TYPE);
        env.set_offsets_ext(mi_row, mi_col, bsize, true);
        let pmc_none = env.pc_ensure_pmc(pc_tree, PmcSlot::None, bsize, true);
        pick_sb_modes_nonrd(env, mi_row, mi_col, &mut none_rdc, bsize, pmc_none);
        none_rdc.rate += env.mode_part_cost(pl, PARTITION_NONE as usize);
        none_rdc.rdcost = rdcost(env.mb_state().rdmult, none_rdc.rate, none_rdc.dist);
        env.restore_context(&x_ctx, mi_row, mi_col, bsize, 3);
        env.pc_set_partitioning(pc_tree, PARTITION_SPLIT as PARTITION_TYPE);
        let subsize = get_partition_subsize(bsize, PARTITION_SPLIT as PARTITION_TYPE);
        let mut split_rdc = init_rd_stats();
        split_rdc.rate += env.mode_part_cost(pl, PARTITION_SPLIT as usize);
        if subsize >= BLOCK_8X8 {
            split_rdc.rate += env.mode_part_cost(pl, PARTITION_NONE as usize) * 4;
        }
        env.pc_ensure_splits(pc_tree, subsize, true);
        for i in 0..SUB_PARTITIONS_SPLIT {
            let mut block_rdc = invalid_rd_stats();
            let x_idx = (i & 1) * hbs;
            let y_idx = (i >> 1) * hbs;
            if mi_row + y_idx >= cfg.mi_rows || mi_col + x_idx >= cfg.mi_cols {
                continue;
            }
            env.set_txfm_context_ptrs_ext(cfg.tile_row, mi_row + y_idx, mi_col + x_idx);
            let child = env.pc_split_child(pc_tree, i as usize);
            let child_none = env.pc_ensure_pmc(child, PmcSlot::None, subsize, true);
            env.pc_set_partitioning(child, PARTITION_NONE as PARTITION_TYPE);
            pick_sb_modes_nonrd(
                env,
                mi_row + y_idx,
                mi_col + x_idx,
                &mut block_rdc,
                subsize,
                child_none,
            );
            split_rdc.rate += block_rdc.rate;
            split_rdc.dist += block_rdc.dist;
            rd_cost_update(env.mb_state().rdmult, &mut split_rdc);
            if none_rdc.rdcost < split_rdc.rdcost {
                break;
            }
            if i != SUB_PARTITIONS_SPLIT - 1 {
                encode_b_nonrd(
                    env,
                    mi_row + y_idx,
                    mi_col + x_idx,
                    DRY_RUN_NORMAL as RUN_TYPE,
                    subsize,
                    PARTITION_NONE as PARTITION_TYPE,
                    child_none,
                    None,
                );
            }
        }
        env.restore_context(&x_ctx, mi_row, mi_col, bsize, 3);
        split_rdc.rdcost = rdcost(env.mb_state().rdmult, split_rdc.rate, split_rdc.dist);
        split_rdc.rdcost < none_rdc.rdcost
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn calc_do_split_flag(
        env: &mut super::SearchEnv<'_>,
        pc_tree: super::PcNode,
        none_rdc: &RD_STATS,
        mi_row: i32,
        mi_col: i32,
        hbs: i32,
        bsize: BLOCK_SIZE,
        partition: PARTITION_TYPE,
    ) -> bool {
        let cfg = env.frame_cfg();
        let seg_boosted =
            cyclic_refresh_segment_id_boosted(i32::from(env.mbmi_info().segment_id)) != 0;
        let use_model_yrd_large = env.get_model_rd_flag_ext(bsize);
        let none_pmc = env.pc_get_pmc(pc_tree, PmcSlot::None);
        let none_mode = env.pmc_info(none_pmc).mic_mode;
        if let Some(decision) = calc_do_split_initial(
            cfg.rt_sf.nonrd_check_partition_merge_mode,
            cfg.base_qindex,
            bsize,
            cfg.content,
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
        let Some(vars) =
            env.compute_split_subblock_vars(mi_row, mi_col, hbs, cfg.mi_rows, cfg.mi_cols, subsize)
        else {
            return true;
        };
        calc_do_split_from_subblock_vars(subsize, &vars)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn try_merge(
        env: &mut super::SearchEnv<'_>,
        mib: super::MibPtr,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        pc_tree: super::PcNode,
        partition: PARTITION_TYPE,
        subsize: BLOCK_SIZE,
        pl: usize,
    ) {
        let cfg = env.frame_cfg();
        c_assert!(
            bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128,
            c"bsize >= BLOCK_8X8 && bsize <= BLOCK_128X128",
            c"upstream/aom/av1/encoder/partition_search.c",
            2619,
            c"try_merge"
        );
        let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
        let mut do_split = false;
        let mut split_rdc = invalid_rd_stats();
        let mut none_rdc = invalid_rd_stats();
        let x_ctx = env.save_context(mi_row, mi_col, bsize, cfg.num_planes);
        env.set_txfm_context_ptrs_ext(cfg.tile_row, mi_row, mi_col);
        env.pc_set_partitioning(pc_tree, PARTITION_NONE as PARTITION_TYPE);
        let pmc_none = env.pc_ensure_pmc(pc_tree, PmcSlot::None, bsize, true);
        pick_sb_modes_nonrd(env, mi_row, mi_col, &mut none_rdc, bsize, pmc_none);
        none_rdc.rate += env.mode_part_cost(pl, PARTITION_NONE as usize);
        none_rdc.rdcost = rdcost(env.mb_state().rdmult, none_rdc.rate, none_rdc.dist);
        env.restore_context(&x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
        let none_mode = env.pmc_info(pmc_none).mic_mode;
        if cfg.rt_sf.nonrd_check_partition_merge_mode < 2
            || none_rdc.skip_txfm != 1
            || u32::from(none_mode) == NEWMV
        {
            do_split = calc_do_split_flag(
                env, pc_tree, &none_rdc, mi_row, mi_col, hbs, bsize, partition,
            );
            if do_split {
                split_rdc = init_rd_stats();
                split_rdc.rate += env.mode_part_cost(pl, PARTITION_SPLIT as usize);
                for i in 0..SUB_PARTITIONS_SPLIT {
                    let mut block_rdc = invalid_rd_stats();
                    let x_idx = (i & 1) * hbs;
                    let y_idx = (i >> 1) * hbs;
                    if mi_row + y_idx >= cfg.mi_rows || mi_col + x_idx >= cfg.mi_cols {
                        continue;
                    }
                    env.set_txfm_context_ptrs_ext(cfg.tile_row, mi_row + y_idx, mi_col + x_idx);
                    let child = env.pc_split_child(pc_tree, i as usize);
                    let child_none = env.pc_ensure_pmc(child, PmcSlot::None, subsize, true);
                    env.pc_set_partitioning(child, PARTITION_NONE as PARTITION_TYPE);
                    pick_sb_modes_nonrd(
                        env,
                        mi_row + y_idx,
                        mi_col + x_idx,
                        &mut block_rdc,
                        subsize,
                        child_none,
                    );
                    split_rdc.rate += block_rdc.rate;
                    split_rdc.dist += block_rdc.dist;
                    rd_cost_update(env.mb_state().rdmult, &mut split_rdc);
                    if none_rdc.rdcost < split_rdc.rdcost {
                        break;
                    }
                    if i != SUB_PARTITIONS_SPLIT - 1 {
                        encode_b_nonrd(
                            env,
                            mi_row + y_idx,
                            mi_col + x_idx,
                            DRY_RUN_NORMAL as RUN_TYPE,
                            subsize,
                            PARTITION_NONE as PARTITION_TYPE,
                            child_none,
                            None,
                        );
                    }
                }
                env.restore_context(&x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
                split_rdc.rdcost = rdcost(env.mb_state().rdmult, split_rdc.rate, split_rdc.dist);
            }
        }
        if none_rdc.rdcost < split_rdc.rdcost {
            if do_split {
                env.write_mb(MbWrite::ReuseInterPred(false));
            }
            env.mib_write_bsize(mib, bsize);
            env.pc_set_partitioning(pc_tree, PARTITION_NONE as PARTITION_TYPE);
            encode_b_nonrd(
                env,
                mi_row,
                mi_col,
                OUTPUT_ENABLED as RUN_TYPE,
                bsize,
                partition,
                pmc_none,
                None,
            );
        } else {
            env.mib_write_bsize(mib, subsize);
            env.pc_set_partitioning(pc_tree, PARTITION_SPLIT as PARTITION_TYPE);
            env.write_mb(MbWrite::ReuseInterPred(false));
            for i in 0..SUB_PARTITIONS_SPLIT {
                let x_idx = (i & 1) * hbs;
                let y_idx = (i >> 1) * hbs;
                if mi_row + y_idx >= cfg.mi_rows || mi_col + x_idx >= cfg.mi_cols {
                    continue;
                }
                let child = env.pc_split_child(pc_tree, i as usize);
                let child_none = env.pc_ensure_pmc(child, PmcSlot::None, subsize, false);
                encode_b_nonrd(
                    env,
                    mi_row + y_idx,
                    mi_col + x_idx,
                    OUTPUT_ENABLED as RUN_TYPE,
                    subsize,
                    PARTITION_NONE as PARTITION_TYPE,
                    child_none,
                    None,
                );
            }
        }
    }

    pub(super) fn direct_partition_merging(
        env: &mut super::SearchEnv<'_>,
        mib: super::MibPtr,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
    ) {
        let cfg = env.frame_cfg();
        let bs = i32::from(mi_size_wide[bsize as usize]);
        let hbs = bs / 2;
        let partition = if bsize >= BLOCK_8X8 {
            env.get_partition_ext(mi_row, mi_col, bsize)
        } else {
            PARTITION_NONE as PARTITION_TYPE
        };
        let subsize = get_partition_subsize(bsize, partition);
        let blocks = env.mib_read_direct_merge_blocks(mib, hbs, cfg.mi_stride);
        if !check_direct_merge_eligible(subsize, &blocks) {
            return;
        }
        env.direct_merge_commit(mib, mi_row, mi_col, bsize, bs, cfg.mi_stride, cfg.use_svc);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn nonrd_use_partition(
        env: &mut super::SearchEnv<'_>,
        mib: super::MibPtr,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        pc_tree: super::PcNode,
    ) {
        let cfg = env.frame_cfg();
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
            env.get_partition_ext(mi_row, mi_col, bsize)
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
            env.partition_plane_context_ext(mi_row, mi_col, bsize) as usize
        } else {
            0
        };
        let mut dummy_cost = invalid_rd_stats();
        if mi_row >= cfg.mi_rows || mi_col >= cfg.mi_cols {
            return;
        }
        c_assert!(
            mi_size_wide[bsize as usize] == mi_size_high[bsize as usize],
            c"mi_size_wide[bsize] == mi_size_high[bsize]",
            c"upstream/aom/av1/encoder/partition_search.c",
            2997,
            c"av1_nonrd_use_partition"
        );
        env.set_txfm_context_ptrs_ext(cfg.tile_row, mi_row, mi_col);
        env.set_mode_eval_default();
        env.write_mb(MbWrite::ReuseInterPred(
            cfg.rt_sf.reuse_inter_pred_nonrd != 0,
        ));
        let mut change_none_to_split = false;
        if u32::from(partition) == PARTITION_NONE && cfg.rt_sf.nonrd_check_partition_split == 1 {
            change_none_to_split = try_split_partition(env, mi_row, mi_col, bsize, pl, pc_tree);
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
        env.pc_set_partitioning(pc_tree, partition);
        match u32::from(partition) {
            PARTITION_NONE => {
                let pmc = env.pc_ensure_pmc(pc_tree, PmcSlot::None, bsize, true);
                pick_sb_modes_nonrd(env, mi_row, mi_col, &mut dummy_cost, bsize, pmc);
                encode_b_nonrd(
                    env,
                    mi_row,
                    mi_col,
                    OUTPUT_ENABLED as RUN_TYPE,
                    bsize,
                    partition,
                    pmc,
                    None,
                );
            }
            PARTITION_VERT => {
                let v0 = env.pc_ensure_pmc(pc_tree, PmcSlot::Vert(0), subsize, true);
                let v1 = env.pc_ensure_pmc(pc_tree, PmcSlot::Vert(1), subsize, true);
                pick_sb_modes_nonrd(env, mi_row, mi_col, &mut dummy_cost, subsize, v0);
                encode_b_nonrd(
                    env,
                    mi_row,
                    mi_col,
                    OUTPUT_ENABLED as RUN_TYPE,
                    subsize,
                    PARTITION_VERT as PARTITION_TYPE,
                    v0,
                    None,
                );
                if mi_col + hbs < cfg.mi_cols && bsize > BLOCK_8X8 {
                    pick_sb_modes_nonrd(env, mi_row, mi_col + hbs, &mut dummy_cost, subsize, v1);
                    encode_b_nonrd(
                        env,
                        mi_row,
                        mi_col + hbs,
                        OUTPUT_ENABLED as RUN_TYPE,
                        subsize,
                        PARTITION_VERT as PARTITION_TYPE,
                        v1,
                        None,
                    );
                }
            }
            PARTITION_HORZ => {
                let h0 = env.pc_ensure_pmc(pc_tree, PmcSlot::Horz(0), subsize, true);
                let h1 = env.pc_ensure_pmc(pc_tree, PmcSlot::Horz(1), subsize, true);
                pick_sb_modes_nonrd(env, mi_row, mi_col, &mut dummy_cost, subsize, h0);
                encode_b_nonrd(
                    env,
                    mi_row,
                    mi_col,
                    OUTPUT_ENABLED as RUN_TYPE,
                    subsize,
                    PARTITION_HORZ as PARTITION_TYPE,
                    h0,
                    None,
                );
                if mi_row + hbs < cfg.mi_rows && bsize > BLOCK_8X8 {
                    pick_sb_modes_nonrd(env, mi_row + hbs, mi_col, &mut dummy_cost, subsize, h1);
                    encode_b_nonrd(
                        env,
                        mi_row + hbs,
                        mi_col,
                        OUTPUT_ENABLED as RUN_TYPE,
                        subsize,
                        PARTITION_HORZ as PARTITION_TYPE,
                        h1,
                        None,
                    );
                }
            }
            PARTITION_SPLIT => {
                env.pc_ensure_splits(pc_tree, subsize, true);
                if cfg.rt_sf.nonrd_check_partition_merge_mode != 0
                    && env.is_leaf_split_partition_ext(mi_row, mi_col, bsize)
                    && !cfg.is_intra_only
                    && bsize <= BLOCK_64X64
                {
                    try_merge(
                        env, mib, mi_row, mi_col, bsize, pc_tree, partition, subsize, pl,
                    );
                } else {
                    for i in 0..SUB_PARTITIONS_SPLIT {
                        let x_idx = (i & 1) * hbs;
                        let y_idx = (i >> 1) * hbs;
                        let jj = i >> 1;
                        let ii = i & 1;
                        if mi_row + y_idx >= cfg.mi_rows || mi_col + x_idx >= cfg.mi_cols {
                            continue;
                        }
                        let child_mib = env.mib_offset(mib, jj * hbs * cfg.mi_stride + ii * hbs);
                        let child_tree = env.pc_split_child(pc_tree, i as usize);
                        nonrd_use_partition(
                            env,
                            child_mib,
                            mi_row + y_idx,
                            mi_col + x_idx,
                            subsize,
                            child_tree,
                        );
                    }
                    if !change_none_to_split
                        && !cfg.is_intra_only
                        && cfg.allow_update_cdf == 0
                        && cfg.rt_sf.partition_direct_merging != 0
                        && env.mode_part_cost(pl, PARTITION_NONE as usize)
                            < env.mode_part_cost(pl, PARTITION_SPLIT as usize)
                        && mi_row + bs <= cfg.mi_rows
                        && mi_col + bs <= cfg.mi_cols
                    {
                        direct_partition_merging(env, mib, mi_row, mi_col, bsize);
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rd_try_subblock(
        env: &mut super::SearchEnv<'_>,
        is_last: bool,
        mi_row: i32,
        mi_col: i32,
        subsize: BLOCK_SIZE,
        mut best_rdcost: RD_STATS,
        sum_rdc: &mut RD_STATS,
        partition: PARTITION_TYPE,
        this_ctx: super::Pmc,
    ) -> bool {
        let orig_mult = env.mb_state().rdmult;
        setup_block_rdmult(env, mi_row, mi_col, subsize, NO_AQ as AQ_MODE, false);
        let cur_rdmult = env.mb_state().rdmult;
        rd_cost_update(cur_rdmult, &mut best_rdcost);
        let rdcost_remaining = rd_stats_subtraction(cur_rdmult, &best_rdcost, sum_rdc);
        let mut this_rdc = invalid_rd_stats();
        pick_sb_modes(
            env,
            mi_row,
            mi_col,
            &mut this_rdc,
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
            rd_cost_update(env.mb_state().rdmult, sum_rdc);
        }
        if sum_rdc.rdcost >= best_rdcost.rdcost {
            env.write_mb(MbWrite::Rdmult(orig_mult));
            return false;
        }
        if !is_last {
            env.update_state_ext(
                this_ctx,
                mi_row,
                mi_col,
                subsize,
                DRY_RUN_NORMAL as RUN_TYPE,
            );
            encode_superblock(env, DRY_RUN_NORMAL as RUN_TYPE, subsize, None);
        }
        env.write_mb(MbWrite::Rdmult(orig_mult));
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rd_test_partition3(
        env: &mut super::SearchEnv<'_>,
        pc_tree: super::PcNode,
        best_rdc: &mut RD_STATS,
        ctxs: [super::Pmc; 3],
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        partition: PARTITION_TYPE,
        ab_subsize: &[BLOCK_SIZE; 3],
        ab_mi_pos: &[[i32; 2]; 3],
        mode_cache: Option<super::ModeCache>,
    ) -> bool {
        let pl = env.partition_plane_context_ext(mi_row, mi_col, bsize) as usize;
        let mut sum_rdc = init_rd_stats();
        sum_rdc.rate = env.mode_part_cost(pl, partition as usize);
        sum_rdc.rdcost = rdcost(env.mb_state().rdmult, sum_rdc.rate, 0);
        for i in 0..SUB_PARTITIONS_AB as usize {
            if mode_cache.is_some() {
                env.write_mb(MbWrite::ModeCache(mode_cache, i));
            }
            let ok = rd_try_subblock(
                env,
                i == (SUB_PARTITIONS_AB as usize - 1),
                ab_mi_pos[i][0],
                ab_mi_pos[i][1],
                ab_subsize[i],
                *best_rdc,
                &mut sum_rdc,
                partition,
                ctxs[i],
            );
            env.write_mb(MbWrite::ModeCache(None, 0));
            if !ok {
                return false;
            }
        }
        let cur_rdmult = env.mb_state().rdmult;
        rd_cost_update(cur_rdmult, &mut sum_rdc);
        if sum_rdc.rdcost >= best_rdc.rdcost {
            return false;
        }
        sum_rdc.rdcost = rdcost(cur_rdmult, sum_rdc.rate, sum_rdc.dist);
        if sum_rdc.rdcost >= best_rdc.rdcost {
            return false;
        }
        *best_rdc = sum_rdc;
        env.pc_set_partitioning(pc_tree, partition);
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rd_pick_rect_partition(
        env: &mut super::SearchEnv<'_>,
        cur_partition_ctx: super::Pmc,
        state: &mut PartitionSearchState,
        best_rdc: &RD_STATS,
        idx: usize,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        partition_type: PARTITION_TYPE,
    ) {
        let best_remain_rdcost =
            rd_stats_subtraction(env.mb_state().rdmult, best_rdc, &state.sum_rdc);
        pick_sb_modes(
            env,
            mi_row,
            mi_col,
            &mut state.this_rdc,
            partition_type,
            bsize,
            cur_partition_ctx,
            best_remain_rdcost,
        );
        let rdmult = env.mb_state().rdmult;
        rd_cost_update(rdmult, &mut state.this_rdc);
        if state.this_rdc.rate == i32::MAX {
            state.sum_rdc.rdcost = i64::MAX;
        } else {
            state.sum_rdc.rate += state.this_rdc.rate;
            state.sum_rdc.dist += state.this_rdc.dist;
            rd_cost_update(rdmult, &mut state.sum_rdc);
        }
        let rect_part = if u32::from(partition_type) == PARTITION_HORZ {
            HORZ as usize
        } else {
            VERT as usize
        };
        state.rect_part_rd[rect_part][idx] = state.this_rdc.rdcost;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rectangular_partition_search(
        env: &mut super::SearchEnv<'_>,
        pc_tree: super::PcNode,
        x_ctx: &super::SavedCtx,
        state: &mut PartitionSearchState,
        best_rdc: &mut RD_STATS,
        mut rect_part_win_info: Option<&mut RD_RECT_PART_WIN_INFO>,
        start_type: RECT_PART_TYPE,
        end_type: RECT_PART_TYPE,
    ) {
        let cfg = env.frame_cfg();
        let blk_params = state.part_blk_params;
        const RECT_PARTITION_TYPE: [PARTITION_TYPE; 2] = [
            PARTITION_HORZ as PARTITION_TYPE,
            PARTITION_VERT as PARTITION_TYPE,
        ];
        let mi_pos_rect = rect_partition_mi_positions(&blk_params);
        let is_not_edge_block = [blk_params.has_rows != 0, blk_params.has_cols != 0];
        for i in (start_type as usize)..=(end_type as usize) {
            c_assert!(
                cfg.part_cfg.enable_rect_partitions || state.partition_rect_allowed[i] == 0,
                c"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part_search_state->partition_rect_allowed[i])",
                c"upstream/aom/av1/encoder/partition_search.c",
                3571,
                c"rectangular_partition_search"
            );
            let allowed = state.terminate_partition_search == 0
                && state.partition_rect_allowed[i] != 0
                && state.prune_rect_part[i] == 0
                && (state.do_rectangular_split != 0
                    || env.active_edge_ext(i == 0, mi_pos_rect[i][0][i], blk_params.mi_step));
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
            state.sum_rdc = init_rd_stats();
            let slot0 = if i == 0 {
                PmcSlot::Horz(0)
            } else {
                PmcSlot::Vert(0)
            };
            let slot1 = if i == 0 {
                PmcSlot::Horz(1)
            } else {
                PmcSlot::Vert(1)
            };
            let ctx0 = env.pc_ensure_pmc(pc_tree, slot0, subsize, false);
            let ctx1 = env.pc_ensure_pmc(pc_tree, slot1, subsize, false);
            state.sum_rdc.rate = env.read_part_cost(state, u32::from(partition_type));
            state.sum_rdc.rdcost = rdcost(env.mb_state().rdmult, state.sum_rdc.rate, 0);
            rd_pick_rect_partition(
                env,
                ctx0,
                state,
                best_rdc,
                0,
                mi_pos_rect[i][0][0],
                mi_pos_rect[i][0][1],
                subsize,
                partition_type,
            );
            if state.sum_rdc.rdcost < best_rdc.rdcost && is_not_edge_block[i] {
                let p0 = env.pmc_info(ctx0);
                if ctx_ready_for_reuse(p0.mic_palette_size, p0.mic_uv_mode) {
                    state.is_rect_ctx_is_ready[i] = 1;
                }
                env.update_state_ext(
                    ctx0,
                    blk_params.mi_row,
                    blk_params.mi_col,
                    subsize,
                    DRY_RUN_NORMAL as RUN_TYPE,
                );
                encode_superblock(env, DRY_RUN_NORMAL as RUN_TYPE, subsize, None);
                rd_pick_rect_partition(
                    env,
                    ctx1,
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
                state.sum_rdc.rdcost = rdcost(
                    env.mb_state().rdmult,
                    state.sum_rdc.rate,
                    state.sum_rdc.dist,
                );
                if state.sum_rdc.rdcost < best_rdc.rdcost {
                    *best_rdc = state.sum_rdc;
                    state.found_best_partition = true;
                    env.pc_set_partitioning(pc_tree, partition_type);
                }
            } else if let Some(info) = rect_part_win_info.as_deref_mut() {
                info.rect_part_win[i] = 0;
            }
            env.restore_context(
                x_ctx,
                blk_params.mi_row,
                blk_params.mi_col,
                blk_params.bsize,
                cfg.num_planes,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn ab_partitions_search(
        env: &mut super::SearchEnv<'_>,
        x_ctx: &super::SavedCtx,
        pc_tree: super::PcNode,
        state: &mut PartitionSearchState,
        best_rdc: &mut RD_STATS,
        rect_part_win_info: Option<&RD_RECT_PART_WIN_INFO>,
        pb_source_variance: i32,
        ext_partition_allowed: bool,
        start_type: AB_PART_TYPE,
        end_type: AB_PART_TYPE,
    ) {
        if state.terminate_partition_search != 0 {
            return;
        }
        let cfg = env.frame_cfg();
        let blk_params = state.part_blk_params;
        let ab_partitions_allowed = env.prune_ab_partitions_ext(
            pc_tree,
            pb_source_variance,
            best_rdc.rdcost,
            rect_part_win_info,
            ext_partition_allowed,
            state,
        );
        let is_ctx_ready =
            ab_ctx_ready_matrix(state.is_split_ctx_is_ready, state.is_rect_ctx_is_ready);
        let ab_subsize = ab_subsizes(blk_params.bsize, blk_params.split_bsize2);
        let ab_mi_pos = ab_mi_positions(&blk_params);
        for ab_idx in (start_type as usize)..=(end_type as usize) {
            if ab_partitions_allowed[ab_idx] == 0 {
                continue;
            }
            let ab_part_type = ab_idx as AB_PART_TYPE;
            let part_type = (ab_idx as u32 + PARTITION_HORZ_A) as PARTITION_TYPE;
            let ctxs = env.pc_alloc_ab_pmcs(
                pc_tree,
                ab_idx,
                ab_subsize[ab_idx],
                part_type,
                cfg.part_sf.reuse_prev_rd_results_for_part_ab != 0,
                is_ctx_ready[ab_idx],
            );
            let mode_cache = if cfg.part_sf.reuse_best_prediction_for_part_ab != 0 {
                Some(env.pc_build_ab_mode_cache(pc_tree, ab_part_type))
            } else {
                None
            };
            let found = rd_test_partition3(
                env,
                pc_tree,
                best_rdc,
                ctxs,
                blk_params.mi_row,
                blk_params.mi_col,
                blk_params.bsize,
                part_type,
                &ab_subsize[ab_idx],
                &ab_mi_pos[ab_idx],
                mode_cache,
            );
            state.found_best_partition |= found;
            env.restore_context(
                x_ctx,
                blk_params.mi_row,
                blk_params.mi_col,
                blk_params.bsize,
                cfg.num_planes,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rd_pick_4partition(
        env: &mut super::SearchEnv<'_>,
        x_ctx: &super::SavedCtx,
        pc_tree: super::PcNode,
        is_horz4: bool,
        state: &mut PartitionSearchState,
        best_rdc: &mut RD_STATS,
        inc_step: [i32; 2],
        partition_type: PARTITION_TYPE,
    ) {
        let cfg = env.frame_cfg();
        let blk_params = state.part_blk_params;
        let mi_pos_check = [cfg.mi_rows, cfg.mi_cols];
        let part4_idx = usize::from(u32::from(partition_type) != PARTITION_HORZ_4);
        let subsize = get_partition_subsize(blk_params.bsize, partition_type);
        state.sum_rdc = init_rd_stats();
        state.sum_rdc.rate = env.read_part_cost(state, u32::from(partition_type));
        state.sum_rdc.rdcost = rdcost(env.mb_state().rdmult, state.sum_rdc.rate, 0);
        let ctxs: [super::Pmc; 4] = ::core::array::from_fn(|i| {
            let slot = if is_horz4 {
                PmcSlot::Horz4(i)
            } else {
                PmcSlot::Vert4(i)
            };
            env.pc_alloc_pmc(pc_tree, slot, subsize)
        });
        let mi_pos = mi_pos_partition4(inc_step, blk_params.mi_row, blk_params.mi_col);
        for (i, pos) in mi_pos.iter().enumerate() {
            if i > 0 && pos[part4_idx] >= mi_pos_check[part4_idx] {
                break;
            }
            env.pmc_clear_ready(ctxs[i]);
            if !rd_try_subblock(
                env,
                i == (SUB_PARTITIONS_PART4 as usize - 1),
                pos[0],
                pos[1],
                subsize,
                *best_rdc,
                &mut state.sum_rdc,
                partition_type,
                ctxs[i],
            ) {
                state.sum_rdc = invalid_rd_stats();
                break;
            }
        }
        rd_cost_update(env.mb_state().rdmult, &mut state.sum_rdc);
        if state.sum_rdc.rdcost < best_rdc.rdcost {
            *best_rdc = state.sum_rdc;
            state.found_best_partition = true;
            env.pc_set_partitioning(pc_tree, partition_type);
        }
        env.restore_context(
            x_ctx,
            blk_params.mi_row,
            blk_params.mi_col,
            blk_params.bsize,
            cfg.num_planes,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prune_part4_using_sms(
        env: &mut super::SearchEnv<'_>,
        state: &PartitionSearchState,
        sms_tree: Option<super::SmsNode>,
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
        let cfg = env.frame_cfg();
        let h_mi = i32::from(mi_size_high[bsize as usize]);
        let w_mi = i32::from(mi_size_wide[bsize as usize]);
        let ref_0 = if cfg.rc_is_src_frame_alt_ref != 0 {
            ALTREF_FRAME
        } else {
            LAST_FRAME
        };
        if cfg.ref_frame_flags & i32::from(av1_ref_frame_flag_list[ref_0 as usize]) == 0 {
            return;
        }
        let Some(sms) = sms_tree else {
            return;
        };
        let mut part4_h_sse_sum = 0i64;
        let mut part4_v_sse_sum = 0i64;
        for r_idx in 0..SUB_PARTITIONS_PART4 {
            part4_h_sse_sum += i64::from(env.sms_search_sse(
                sms,
                mi_row + r_idx * h_mi / 4,
                mi_col,
                subsize_h4,
                ref_0,
            ));
        }
        for r_idx in 0..SUB_PARTITIONS_PART4 {
            part4_v_sse_sum += i64::from(env.sms_search_sse(
                sms,
                mi_row,
                mi_col + r_idx * w_mi / 4,
                subsize_v4,
                ref_0,
            ));
        }
        prune_part4_from_sms_sse(
            env.read_part_cost(state, PARTITION_HORZ_4),
            env.read_part_cost(state, PARTITION_VERT_4),
            env.mb_state().rdmult,
            part4_h_sse_sum,
            part4_v_sse_sum,
            part4_search_allowed,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prune_4_way_partition_search(
        env: &mut super::SearchEnv<'_>,
        pc_tree: super::PcNode,
        state: &mut PartitionSearchState,
        sms_tree: Option<super::SmsNode>,
        best_rdc: &RD_STATS,
        pb_source_variance: i32,
        prune_ext_part_state: bool,
        mi_row: i32,
        mi_col: i32,
        part4_search_allowed: &mut [i32; 2],
    ) {
        let cfg = env.frame_cfg();
        let blk_params = state.part_blk_params;
        let bsize = blk_params.bsize;
        let enable_1to4 = cfg.part_cfg.enable_1to4_partitions;
        if best_rdc.rdcost == i64::MAX && enable_1to4 && bsize != BLOCK_128X128 {
            return;
        }
        let pc_part = env.pc_partitioning(pc_tree);
        let mb = env.mb_state();
        let Some(partition4_allowed) = compute_initial_part4_allowed(
            &blk_params,
            state.do_rectangular_split,
            state.partition_rect_allowed,
            state.ss_x,
            state.ss_y,
            enable_1to4,
            cfg.part_sf.ext_partition_eval_thresh,
            cfg.part_sf.ext_part_eval_based_on_cur_best,
            cfg.part_sf.prune_part4_search,
            cfg.part_sf.prune_ext_partition_types_search_level,
            mb.must_find_valid_partition,
            pc_part,
            prune_ext_part_state,
            part4_search_allowed,
        ) else {
            return;
        };
        if cfg.part_sf.ml_prune_partition != 0
            && partition4_allowed
            && state.partition_rect_allowed[HORZ as usize] != 0
            && state.partition_rect_allowed[VERT as usize] != 0
        {
            env.ml_prune_4_partition_ext(
                pc_part as i32,
                best_rdc.rdcost,
                state,
                part4_search_allowed,
                pb_source_variance as u32,
            );
        }
        prune_4_partition_using_split_info(
            mb.qindex,
            cfg.part_sf.prune_ext_part_using_split_info,
            &state.split_part_rect_win,
            part4_search_allowed,
        );
        if cfg.part_sf.prune_h_or_v_4part_using_sms_info
            && partition4_allowed
            && best_rdc.rdcost != i64::MAX
            && env.is_whole_blk_in_frame_ext(&state.part_blk_params)
            && !cfg.is_intra_only
        {
            prune_part4_using_sms(
                env,
                state,
                sms_tree,
                mi_row,
                mi_col,
                bsize,
                part4_search_allowed,
            );
        }
    }

    pub(super) fn prune_partitions_after_none(
        env: &mut super::SearchEnv<'_>,
        sms_tree: Option<super::SmsNode>,
        ctx_none: super::Pmc,
        state: &mut PartitionSearchState,
        best_rdc: &RD_STATS,
        pb_source_variance: u32,
    ) {
        let cfg = env.frame_cfg();
        let blk_params = state.part_blk_params;
        let bsize = blk_params.bsize;
        c_assert!(
            bsize < BLOCK_SIZES_ALL,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/partition_search.c",
            4269,
            c"prune_partitions_after_none"
        );
        let mbmi = env.mbmi_info();
        let pmc = env.pmc_info(ctx_none);
        if !cfg.is_intra_only
            && (state.do_square_split != 0 || state.do_rectangular_split != 0)
            && !mbmi.is_lossless
            && pmc.skippable != 0
        {
            if bsize <= cfg.part_sf.use_square_partition_only_threshold
                && bsize > BLOCK_4X4
                && cfg.part_sf.ml_predict_breakout_level >= 1
            {
                let this_rdc_copy = state.this_rdc;
                let xd_bd = env.mb_state().xd_bd;
                env.ml_predict_breakout_ext(&this_rdc_copy, pb_source_variance, xd_bd, state);
            }
            if check_rd_breakout(
                bsize,
                best_rdc.dist,
                best_rdc.rate,
                cfg.part_sf.partition_search_breakout_dist_thr,
                cfg.part_sf.partition_search_breakout_rate_thr,
            ) {
                state.do_square_split = 0;
                state.do_rectangular_split = 0;
            }
        }
        if cfg.part_sf.simple_motion_search_early_term_none != 0
            && cfg.show_frame != 0
            && !cfg.is_intra_only
            && bsize >= BLOCK_16X16
            && blk_has_rows_and_cols(&blk_params)
            && state.this_rdc.rdcost < i64::MAX
            && state.this_rdc.rdcost >= 0
            && state.this_rdc.rate < i32::MAX
            && state.this_rdc.rate >= 0
            && (state.do_square_split != 0 || state.do_rectangular_split != 0)
        {
            let this_rdc_copy = state.this_rdc;
            env.sms_early_term_none_ext(sms_tree, &this_rdc_copy, state);
        }
    }

    pub(super) fn prune_partitions_after_split(
        env: &mut super::SearchEnv<'_>,
        sms_tree: Option<super::SmsNode>,
        state: &mut PartitionSearchState,
        best_rdc: &RD_STATS,
        part_none_rd: i64,
        part_split_rd: i64,
    ) {
        let cfg = env.frame_cfg();
        let blk_params = state.part_blk_params;
        let bsize = blk_params.bsize;
        c_assert!(
            bsize < BLOCK_SIZES_ALL,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/partition_search.c",
            4329,
            c"prune_partitions_after_split"
        );
        let any_rect_allowed = state.partition_rect_allowed[HORZ as usize] != 0
            || state.partition_rect_allowed[VERT as usize] != 0;
        if cfg.part_sf.ml_early_term_after_part_split_level != 0
            && !cfg.is_intra_only
            && state.terminate_partition_search == 0
            && state.do_rectangular_split != 0
            && any_rect_allowed
        {
            let mut split_rd_copy = state.split_rd;
            env.ml_early_term_after_split_ext(
                sms_tree,
                best_rdc.rdcost,
                part_none_rd,
                part_split_rd,
                &mut split_rd_copy,
                state,
            );
        }
        let any_rect_allowed = state.partition_rect_allowed[HORZ as usize] != 0
            || state.partition_rect_allowed[VERT as usize] != 0;
        if cfg.part_sf.ml_early_term_after_part_split_level == 0
            && cfg.part_sf.ml_prune_partition != 0
            && !cfg.is_intra_only
            && any_rect_allowed
            && state.prune_rect_part[HORZ as usize] == 0
            && state.prune_rect_part[VERT as usize] == 0
            && state.terminate_partition_search == 0
        {
            env.setup_src_planes_ext(blk_params.mi_row, blk_params.mi_col, cfg.num_planes, bsize);
            let split_rd_copy = state.split_rd;
            env.ml_prune_rect_partition_ext(best_rdc.rdcost, state.none_rd, &split_rd_copy, state);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn none_partition_search(
        env: &mut super::SearchEnv<'_>,
        pc_tree: super::PcNode,
        sms_tree: Option<super::SmsNode>,
        x_ctx: &super::SavedCtx,
        state: &mut PartitionSearchState,
        best_rdc: &mut RD_STATS,
        pb_source_variance: &mut u32,
        mut none_rd: Option<&mut i64>,
        part_none_rd: &mut i64,
    ) {
        let cfg = env.frame_cfg();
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
        let ctx_none = env.pc_ensure_pmc(pc_tree, PmcSlot::None, bsize, false);
        let pt_cost = if blk_params.bsize_at_least_8x8 != 0 {
            let c = env.read_part_cost(state, PARTITION_NONE);
            if c < i32::MAX {
                c
            } else {
                0
            }
        } else {
            0
        };
        let mut partition_rdcost = init_rd_stats();
        partition_rdcost.rate = pt_cost;
        let cur_rdmult = env.mb_state().rdmult;
        rd_cost_update(cur_rdmult, &mut partition_rdcost);
        let best_remain_rdcost = rd_stats_subtraction(cur_rdmult, best_rdc, &partition_rdcost);
        pick_sb_modes(
            env,
            mi_row,
            mi_col,
            &mut state.this_rdc,
            PARTITION_NONE as PARTITION_TYPE,
            bsize,
            ctx_none,
            best_remain_rdcost,
        );
        let rdmult_after = env.mb_state().rdmult;
        rd_cost_update(rdmult_after, &mut state.this_rdc);
        *pb_source_variance = env.mb_state().source_variance;
        if let Some(slot) = none_rd.as_deref_mut() {
            *slot = state.this_rdc.rdcost;
        }
        state.none_rd = state.this_rdc.rdcost;
        if state.this_rdc.rate != i32::MAX {
            if cfg.inter_sf.prune_ref_frame_for_rect_partitions != 0 {
                env.update_picked_ref_frames_mask_ext(
                    ctx_none,
                    bsize,
                    cfg.mib_size,
                    mi_row,
                    mi_col,
                );
            }
            if blk_params.bsize_at_least_8x8 != 0 {
                state.this_rdc.rate += pt_cost;
                state.this_rdc.rdcost =
                    rdcost(rdmult_after, state.this_rdc.rate, state.this_rdc.dist);
            }
            *part_none_rd = state.this_rdc.rdcost;
            if state.this_rdc.rdcost < best_rdc.rdcost {
                *best_rdc = state.this_rdc;
                state.found_best_partition = true;
                if blk_params.bsize_at_least_8x8 != 0 {
                    env.pc_set_partitioning(pc_tree, PARTITION_NONE as PARTITION_TYPE);
                }
                prune_partitions_after_none(
                    env,
                    sms_tree,
                    ctx_none,
                    state,
                    best_rdc,
                    *pb_source_variance,
                );
            }
            if cfg.part_sf.prune_rect_part_using_none_pred_mode {
                let mb = env.mb_state();
                let none_mode = env.pmc_info(ctx_none).mic_mode;
                prune_rect_part_using_none_pred_mode(
                    none_mode,
                    bsize,
                    mb.left_bsize,
                    mb.above_bsize,
                    &mut state.prune_rect_part,
                );
            }
        }
        env.restore_context(x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn split_partition_search(
        env: &mut super::SearchEnv<'_>,
        pc_tree: super::PcNode,
        sms_tree: Option<super::SmsNode>,
        x_ctx: &super::SavedCtx,
        state: &mut PartitionSearchState,
        best_rdc: &mut RD_STATS,
        multi_pass_mode: SB_MULTI_PASS_MODE,
        part_split_rd: &mut i64,
    ) {
        let cfg = env.frame_cfg();
        let blk_params = state.part_blk_params;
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
        env.pc_ensure_splits(pc_tree, subsize, true);
        let mut sum_rdc = init_rd_stats();
        sum_rdc.rate = env.read_part_cost(state, PARTITION_SPLIT);
        sum_rdc.rdcost = rdcost(env.mb_state().rdmult, sum_rdc.rate, 0);
        let mut idx = 0i32;
        while idx < SUB_PARTITIONS_SPLIT && sum_rdc.rdcost < best_rdc.rdcost {
            let x_idx = (idx & 1) * blk_params.mi_step;
            let y_idx = (idx >> 1) * blk_params.mi_step;
            if mi_row + y_idx < cfg.mi_rows && mi_col + x_idx < cfg.mi_cols {
                let child = env.pc_split_child(pc_tree, idx as usize);
                env.pc_set_index(child, idx);
                let best_remain_rdcost =
                    rd_stats_subtraction(env.mb_state().rdmult, best_rdc, &sum_rdc);
                let mut curr_quad_tree_idx = 0i32;
                let intra_sub_64 = cfg.is_intra_only && bsize <= BLOCK_64X64;
                if intra_sub_64 {
                    curr_quad_tree_idx = env.read_quad_tree_idx();
                    env.write_mb(MbWrite::QuadTreeIdx(4 * curr_quad_tree_idx + idx + 1));
                }
                let sms_tree_split = sms_tree.and_then(|s| env.sms_split_child(s, idx as usize));
                let found_child = rd_pick_partition(
                    env,
                    mi_row + y_idx,
                    mi_col + x_idx,
                    subsize,
                    &mut state.this_rdc,
                    best_remain_rdcost,
                    child,
                    sms_tree_split,
                    Some(&mut state.split_rd[idx as usize]),
                    multi_pass_mode,
                    Some(&mut state.split_part_rect_win[idx as usize]),
                );
                if !found_child {
                    sum_rdc = invalid_rd_stats();
                    break;
                }
                if intra_sub_64 {
                    env.write_mb(MbWrite::QuadTreeIdx(curr_quad_tree_idx));
                }
                sum_rdc.rate += state.this_rdc.rate;
                sum_rdc.dist += state.this_rdc.dist;
                rd_cost_update(env.mb_state().rdmult, &mut sum_rdc);
                if idx <= 1
                    && (bsize <= BLOCK_8X8
                        || u32::from(env.pc_partitioning(child)) == PARTITION_NONE)
                {
                    let child_none = env.pc_get_pmc(child, PmcSlot::None);
                    let cn = env.pmc_info(child_none);
                    if ctx_ready_for_reuse(cn.mic_palette_size, cn.mic_uv_mode) {
                        state.is_split_ctx_is_ready[idx as usize] = 1;
                    }
                }
            }
            idx += 1;
        }
        *part_split_rd = sum_rdc.rdcost;
        if idx == SUB_PARTITIONS_SPLIT && sum_rdc.rdcost < best_rdc.rdcost {
            sum_rdc.rdcost = rdcost(env.mb_state().rdmult, sum_rdc.rate, sum_rdc.dist);
            let penalty_factor =
                get_split_partition_penalty(bsize, cfg.part_sf.split_partition_penalty_level);
            let this_rdcost = (sum_rdc.rdcost as f64 * penalty_factor) as i64;
            if this_rdcost < best_rdc.rdcost {
                *best_rdc = sum_rdc;
                state.found_best_partition = true;
                env.pc_set_partitioning(pc_tree, PARTITION_SPLIT as PARTITION_TYPE);
            }
        } else {
            apply_less_rectangular_check(
                cfg.part_sf.less_rectangular_check_level,
                idx,
                state.none_rd,
                sum_rdc.rdcost,
                &mut state.do_rectangular_split,
            );
        }
        if bsize <= env.mb_state().sb_max_part || bsize == cfg.sb_size {
            env.restore_context(x_ctx, mi_row, mi_col, bsize, cfg.num_planes);
        }
    }

    pub(super) fn log_sub_block_var(env: &mut super::SearchEnv<'_>, bs: BLOCK_SIZE) -> (f64, f64) {
        let mb = env.mb_state();
        let (bw, bh) = log_sub_block_var_bounds(bs, mb.mb_to_right_edge, mb.mb_to_bottom_edge);
        let (min_v, max_v) = env.scan_4x4_norm_vars(bw, bh);
        finalize_log_sub_block_var(min_v, max_v)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rd_pick_partition(
        env: &mut super::SearchEnv<'_>,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        rd_cost: &mut RD_STATS,
        mut best_rdc: RD_STATS,
        pc_tree: super::PcNode,
        sms_tree: Option<super::SmsNode>,
        mut none_rd: Option<&mut i64>,
        multi_pass_mode: SB_MULTI_PASS_MODE,
        mut rect_part_win_info: Option<&mut RD_RECT_PART_WIN_INFO>,
    ) -> bool {
        let cfg = env.frame_cfg();
        let tp_orig = env.tp_addr();
        let mut part_search_state = env.init_part_search_state(mi_row, mi_col, bsize);
        let blk_params = part_search_state.part_blk_params;
        if let Some(sms) = sms_tree {
            env.sms_set_partitioning(sms, PARTITION_NONE as PARTITION_TYPE);
        }
        if best_rdc.rdcost < 0 {
            *rd_cost = invalid_rd_stats();
            return part_search_state.found_best_partition;
        }
        if bsize == cfg.sb_size {
            env.write_mb(MbWrite::MustFindValidPart(0));
        }
        if let Some(slot) = none_rd.as_deref_mut() {
            *slot = 0;
        }
        if !blk_has_rows_and_cols(&blk_params) {
            env.set_edge_part_cost(&mut part_search_state);
        }
        if bsize > cfg.part_sf.use_square_partition_only_threshold {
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
        env.set_offsets_ext(mi_row, mi_col, bsize, true);
        if u32::from(cfg.oxcf_mode) == ALLINTRA && bsize == cfg.sb_size {
            let (var_min, var_max) = log_sub_block_var(env, bsize);
            env.write_mb(MbWrite::IntraSbRdmultMod(allintra_sb_rdmult_modifier(
                var_min, var_max,
            )));
        }
        let orig_rdmult = env.mb_state().rdmult;
        setup_block_rdmult(env, mi_row, mi_col, bsize, NO_AQ as AQ_MODE, false);
        rd_cost_update(env.mb_state().rdmult, &mut best_rdc);
        if bsize == BLOCK_16X16 && cfg.vaq_refresh != 0 {
            let e = env.log_block_var_ext(bsize);
            env.write_mb(MbWrite::MbEnergy(e));
        }
        env.set_txfm_context_ptrs_ext(cfg.tile_row, mi_row, mi_col);
        let x_ctx = env.save_context(mi_row, mi_col, bsize, cfg.num_planes);
        env.prune_before_search_ext(sms_tree, &mut part_search_state);
        env.prune_by_max_min_bsize_ext(&mut part_search_state);
        loop {
            if env.mb_state().must_find_valid_partition != 0 {
                reset_part_limitations(cfg.part_cfg.enable_rect_partitions, &mut part_search_state);
                env.prune_by_max_min_bsize_ext(&mut part_search_state);
                if cfg.is_intra_only && bsize == BLOCK_64X64 {
                    env.write_mb(MbWrite::ResetIntraPartInfo);
                }
            }
            let mut pb_source_variance = u32::MAX;
            if u32::from(cfg.oxcf_mode) == ALLINTRA {
                let bsize_at_least_16x16 = bsize >= BLOCK_16X16;
                let prune_rect_var_dev = cfg.part_sf.prune_rect_part_using_4x4_var_deviation
                    && env.mb_state().must_find_valid_partition == 0;
                if bsize_at_least_16x16 || prune_rect_var_dev {
                    let (var_min, var_max) = log_sub_block_var(env, bsize);
                    apply_allintra_var_pruning(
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
                env,
                pc_tree,
                sms_tree,
                &x_ctx,
                &mut part_search_state,
                &mut best_rdc,
                &mut pb_source_variance,
                none_rd.as_deref_mut(),
                &mut part_none_rd,
            );
            let mut part_split_rd = i64::MAX;
            split_partition_search(
                env,
                pc_tree,
                sms_tree,
                &x_ctx,
                &mut part_search_state,
                &mut best_rdc,
                multi_pass_mode,
                &mut part_split_rd,
            );
            let mb_now = env.mb_state();
            if cfg.part_sf.early_term_after_none_split != 0
                && part_none_rd == i64::MAX
                && part_split_rd == i64::MAX
                && mb_now.must_find_valid_partition == 0
                && bsize != cfg.sb_size
            {
                part_search_state.terminate_partition_search = 1;
            }
            let none_opt = env.pc_none_info(pc_tree);
            if let Some(ni) = none_opt {
                if should_skip_non_sq_part_based_on_none(
                    cfg.part_sf.skip_non_sq_part_based_on_none,
                    mb_now.qindex,
                    ni.mic_mode,
                    ni.skippable,
                    mb_now.must_find_valid_partition,
                    bsize,
                    is_inter_mode(ni.mic_mode) != 0,
                    have_newmv_in_inter_mode(ni.mic_mode) != 0,
                ) {
                    part_search_state.do_rectangular_split = 0;
                }
            }
            prune_partitions_after_split(
                env,
                sms_tree,
                &mut part_search_state,
                &best_rdc,
                part_none_rd,
                part_split_rd,
            );
            rectangular_partition_search(
                env,
                pc_tree,
                &x_ctx,
                &mut part_search_state,
                &mut best_rdc,
                rect_part_win_info.as_deref_mut(),
                HORZ as RECT_PART_TYPE,
                VERT as RECT_PART_TYPE,
            );
            if pb_source_variance == u32::MAX {
                env.setup_src_planes_ext(mi_row, mi_col, cfg.num_planes, bsize);
                pb_source_variance = env.perpixel_variance_y(bsize);
            }
            c_assert!(
                cfg.part_cfg.enable_rect_partitions || part_search_state.do_rectangular_split == 0,
                c"IMPLIES(!cpi->oxcf.part_cfg.enable_rect_partitions, !part_search_state.do_rectangular_split)",
                c"upstream/aom/av1/encoder/partition_search.c",
                5900,
                c"av1_rd_pick_partition"
            );
            let none_skippable = env.pc_none_info(pc_tree).map(|ni| ni.skippable);
            let must_find = env.mb_state().must_find_valid_partition;
            let prune_ext_part_state = prune_ext_part_none_skippable(
                none_skippable,
                must_find,
                cfg.part_sf.skip_non_sq_part_based_on_none,
                bsize,
            );
            let ab_partition_allowed = allow_ab_partition_search(
                part_search_state.do_rectangular_split,
                &part_search_state.part_blk_params,
                cfg.part_sf.ext_partition_eval_thresh,
                cfg.part_sf.ext_part_eval_based_on_cur_best,
                env.pc_partitioning(pc_tree),
                must_find,
                prune_ext_part_state,
                best_rdc.rdcost,
            );
            ab_partitions_search(
                env,
                &x_ctx,
                pc_tree,
                &mut part_search_state,
                &mut best_rdc,
                rect_part_win_info.as_deref(),
                pb_source_variance as i32,
                ab_partition_allowed,
                HORZ_A as AB_PART_TYPE,
                VERT_B as AB_PART_TYPE,
            );
            let mut part4_search_allowed = [1i32, 1];
            prune_4_way_partition_search(
                env,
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
                cfg.part_cfg.enable_rect_partitions || part4_search_allowed[HORZ4 as usize] == 0,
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
                    env,
                    &x_ctx,
                    pc_tree,
                    true,
                    &mut part_search_state,
                    &mut best_rdc,
                    inc_step,
                    PARTITION_HORZ_4 as PARTITION_TYPE,
                );
            }
            c_assert!(
                cfg.part_cfg.enable_rect_partitions || part4_search_allowed[VERT4 as usize] == 0,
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
                    env,
                    &x_ctx,
                    pc_tree,
                    false,
                    &mut part_search_state,
                    &mut best_rdc,
                    inc_step,
                    PARTITION_VERT_4 as PARTITION_TYPE,
                );
            }
            if !(bsize == cfg.sb_size && !part_search_state.found_best_partition) {
                break;
            }
            env.write_mb(MbWrite::MustFindValidPart(1));
        }
        *rd_cost = best_rdc;
        if let Some(sms) = sms_tree {
            let part = env.pc_partitioning(pc_tree);
            env.sms_set_partitioning(sms, part);
        }
        let mut pc_tree_dealloc = false;
        if part_search_state.found_best_partition {
            if bsize == cfg.sb_size {
                let run_type = if u32::from(multi_pass_mode) != SB_DRY_PASS {
                    OUTPUT_ENABLED as RUN_TYPE
                } else {
                    DRY_RUN_NORMAL as RUN_TYPE
                };
                env.write_mb(MbWrite::CbOffset([0, 0]));
                encode_sb(env, mi_row, mi_col, run_type, bsize, pc_tree, None);
                c_assert!(
                    env.pc_is_root(pc_tree),
                    c"pc_tree == td->pc_root",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    6023,
                    c"av1_rd_pick_partition"
                );
                env.pc_free_root(pc_tree, cfg.num_planes, cfg.part_sf.partition_search_type);
                pc_tree_dealloc = true;
            } else if should_do_dry_run_encode_for_current_block(
                cfg.sb_size,
                env.mb_state().sb_max_part,
                env.pc_index(pc_tree),
                bsize,
            ) {
                encode_sb(
                    env,
                    mi_row,
                    mi_col,
                    DRY_RUN_NORMAL as RUN_TYPE,
                    bsize,
                    pc_tree,
                    None,
                );
            }
        }
        if !pc_tree_dealloc {
            env.pc_free_children(pc_tree, cfg.num_planes, cfg.part_sf.partition_search_type);
        }
        if bsize == cfg.sb_size {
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
                tp_orig == env.tp_addr(),
                c"tp_orig == *tp",
                c"upstream/aom/av1/encoder/partition_search.c",
                6052,
                c"av1_rd_pick_partition"
            );
        }
        env.write_mb(MbWrite::Rdmult(orig_rdmult));
        part_search_state.found_best_partition
    }
}

mod search_env {
    use super::*;
    use crate::av1::common::common_data::{
        num_pels_log2_lookup, tx_size_high_unit, tx_size_wide_unit,
    };

    /// Number of single and compound reference types with their own motion vector stack.
    const REF_TYPES: usize = 29;

    /// Position of a node below the root of the partition tree: `depth` child indices of two bits
    /// each. [`SearchEnv`] turns it into an address on every use and forgets its remembered addresses
    /// before it frees or replaces a node, so a handle to a freed node never reaches memory.
    #[derive(Clone, Copy, PartialEq)]
    pub(super) struct PcNode {
        depth: u8,
        path: u16,
    }

    const PC_ROOT: PcNode = PcNode { depth: 0, path: 0 };

    /// Depths a partition tree node can have.
    const PC_DEPTHS: usize = 9;

    #[inline]
    fn no_nodes() -> [::core::cell::Cell<(u16, *mut PC_TREE)>; PC_DEPTHS] {
        ::core::array::from_fn(|_| ::core::cell::Cell::new((0, ::core::ptr::null_mut())))
    }

    /// A mode context slot of a partition tree node.
    #[derive(Clone, Copy, PartialEq)]
    pub(super) struct Pmc(PcNode, core::PmcSlot);

    /// Like all handles below, it lives no longer than the pointers given to `new`.
    #[derive(Clone, Copy)]
    pub(super) struct SmsNode<'a>(
        *mut SIMPLE_MOTION_DATA_TREE,
        ::core::marker::PhantomData<&'a ()>,
    );

    #[derive(Clone, Copy)]
    pub(super) struct MibPtr<'a>(*mut *mut MB_MODE_INFO, ::core::marker::PhantomData<&'a ()>);

    const NO_MIB: MibPtr<'static> = MibPtr(::core::ptr::null_mut(), ::core::marker::PhantomData);

    #[derive(Clone, Copy)]
    pub(super) struct ModeCache([Option<Pmc>; 3]);

    /// Contexts saved for the block and plane count stored next to them, and the position the
    /// transform contexts belong to.
    pub(super) struct SavedCtx<'a>(
        RD_SEARCH_MACROBLOCK_CONTEXT,
        (i32, i32, BLOCK_SIZE, i32),
        (i32, i32),
        ::core::marker::PhantomData<&'a ()>,
    );

    /// The mode context whose buffers `td` points at.
    #[derive(Clone, Copy, PartialEq)]
    struct Attached {
        pmc: Pmc,
        /// The buffers hold a block of this size.
        bsize: BLOCK_SIZE,
        /// The current mode info was copied from the context, and its transform fits the block.
        loaded: bool,
        /// The mode info has valid intra modes, with chroma from luma or without.
        intra: Option<bool>,
    }

    /// What `td` holds of the references of the current block.
    #[derive(Clone, Copy, Default)]
    struct Refs {
        /// The scale factors are set.
        scales: bool,
        /// For how many planes the prediction buffers of the first and second reference are set.
        planes: [i32; 2],
    }

    /// The block that `td` points at: its mode info, contexts and planes are those of this block.
    #[derive(Clone, Copy, PartialEq)]
    struct Block {
        r: i32,
        c: i32,
        /// `BLOCK_INVALID` if the block is not known.
        bs: BLOCK_SIZE,
    }

    /// Where the samples of a frame are stored: the address of the first one, as the encoder writes
    /// plane pointers, and the number of samples.
    #[derive(Clone, Copy, Default)]
    pub(crate) struct FrameArea {
        start: usize,
        len: usize,
    }

    impl FrameArea {
        pub(crate) fn of(frame: Option<&YV12_BUFFER_CONFIG>) -> Self {
            frame.map_or(Self::default(), |f| {
                let start = f.buffer_alloc as usize;
                // Pointers to 16-bit samples are stored divided by two.
                let high = u32::from(f.flags & YV12_FLAG_HIGHBITDEPTH as i32 != 0);
                Self {
                    start: start >> high,
                    len: if start == 0 {
                        0
                    } else {
                        f.buffer_alloc_sz >> high
                    },
                }
            })
        }

        /// Whether `w` by `h` samples at (`y`, `x`) from the position of `b` on are stored here. A
        /// block at the frame edge may reach past the border, into the following rows.
        #[inline(always)]
        pub(crate) fn holds(&self, b: &buf_2d, (y, x): (i32, i32), (w, h): (i32, i32)) -> bool {
            let at = (b.buf as usize).wrapping_sub(self.start);
            let end = (i64::from(y) + i64::from(h) - 1) * i64::from(b.stride)
                + i64::from(x)
                + i64::from(w);
            at < self.len
                && y >= 0
                && x >= 0
                && b.stride > 0
                && usize::try_from(end).is_ok_and(|end| end <= self.len - at)
        }
    }

    const NO_BLOCK: Block = Block {
        r: -1,
        c: -1,
        bs: BLOCK_INVALID as BLOCK_SIZE,
    };

    use crate::av1::encoder::encoder::field::{fld, Element as _, Field, Project as _};

    /// Private invariant-carrying boundary handle for `partition_search` entry
    /// points. Only constructed via `unsafe fn SearchEnv::new` once caller
    /// invariants are upheld; never creates whole-struct `&` or `&mut`
    /// references to `AV1_COMP`, `AV1_COMMON`, `TileDataEnc`, `ThreadData`,
    /// `MACROBLOCK`, or `MACROBLOCKD`.
    pub(super) struct SearchEnv<'a> {
        cpi: *mut AV1_COMP,
        td: *mut ThreadData,
        tile_data: *mut TileDataEnc,
        tp: *mut *mut TokenExtra,
        pc_root: *mut PC_TREE,
        /// The node last looked up at each depth, or null. Emptied before a node is freed or
        /// replaced.
        pc_seen: [::core::cell::Cell<(u16, *mut PC_TREE)>; PC_DEPTHS],
        /// The superblock this value works on.
        sb: (i32, i32),
        /// Rows and columns of it inside the frame, and the columns with above contexts.
        sb_rows: u32,
        sb_cols: u32,
        sb_ctx: i32,
        /// Set by the requests that move `td`, and forgotten when a libaom function moves it.
        cur: Block,
        /// The memory of the source frame, of the reconstruction and of the last reference frame.
        source: FrameArea,
        recon: FrameArea,
        last: FrameArea,
        /// The position the transform context pointers of `td` belong to.
        txfm_at: (i32, i32),
        /// End of the room for the tokens of the superblock.
        tokens_end: usize,
        attached: Option<Attached>,
        refs: Refs,
        /// Number of planes whose first prediction buffer lies in the last frame, set by this
        /// value.
        pred_planes: i32,
        /// The neighbors of the current block have mode info.
        neighbors: bool,
        /// A bit for each plane of the current intra block that was encoded with its loaded modes.
        intra_done: u32,
        /// Prediction planes of the last frame, set by `zeromv` checks.
        last_pred: Option<[buf_2d; 3]>,
        /// Allocated size of the above contexts.
        ctx_rows: i32,
        ctx_cols: i32,
        cfg: core::FrameCfg<'a>,
        _marker: ::core::marker::PhantomData<&'a mut ()>,
    }

    const ERR_ALLOC_PMC: &::core::ffi::CStr = c"Failed to allocate PICK_MODE_CONTEXT";
    const ERR_ALLOC_PC: &::core::ffi::CStr = c"Failed to allocate PC_TREE";

    enum PruneOp<'p> {
        BeforeSearch,
        MaxMinBsize,
        Breakout(&'p RD_STATS, u32, i32),
        EarlyTermNone(&'p RD_STATS),
        AfterSplit(i64, i64, i64, &'p mut [i64; 4]),
        Rect(i64, i64, &'p [i64; 4]),
        Ab(
            PcNode,
            i32,
            i64,
            Option<&'p RD_RECT_PART_WIN_INFO>,
            bool,
            &'p mut [i32; 4],
        ),
        Four(i32, i64, &'p mut [i32; 2], u32),
    }

    enum TreeOp {
        Reset(Pmc),
        Copy(Pmc, Pmc),
        Free(PcNode, i32, bool, PARTITION_SEARCH_TYPE),
        AllocPmc(BLOCK_SIZE),
        AllocNode(BLOCK_SIZE),
        Oom(&'static ::core::ffi::CStr),
    }

    const REF_CDF_FNS: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> *mut aom_cdf_prob; 16] = [
        av1_get_reference_mode_cdf,
        av1_get_comp_reference_type_cdf,
        av1_get_pred_cdf_uni_comp_ref_p,
        av1_get_pred_cdf_uni_comp_ref_p1,
        av1_get_pred_cdf_uni_comp_ref_p2,
        av1_get_pred_cdf_comp_ref_p,
        av1_get_pred_cdf_comp_ref_p1,
        av1_get_pred_cdf_comp_ref_p2,
        av1_get_pred_cdf_comp_bwdref_p,
        av1_get_pred_cdf_comp_bwdref_p1,
        av1_get_pred_cdf_single_ref_p1,
        av1_get_pred_cdf_single_ref_p2,
        av1_get_pred_cdf_single_ref_p3,
        av1_get_pred_cdf_single_ref_p4,
        av1_get_pred_cdf_single_ref_p5,
        av1_get_pred_cdf_single_ref_p6,
    ];
    const XD_CTX_FNS: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> i32; 5] = [
        av1_get_skip_mode_context,
        av1_get_skip_txfm_context,
        av1_get_intra_inter_context,
        get_comp_group_idx_context,
        get_tx_size_context,
    ];

    impl<'a> SearchEnv<'a> {
        #[inline(always)]
        fn rd_cpi<T: Copy>(&self, f: Field<AV1_COMP, T>) -> T {
            // SAFETY: `self.cpi` is valid for concurrent immutable leaf reads per `new`; `f` names a field of type `T`.
            unsafe { self.cpi.at(f).read() }
        }

        #[inline(always)]
        fn rd_td<T: Copy>(&self, f: Field<ThreadData, T>) -> T {
            // SAFETY: `self.td` is exclusively owned by this tile thread per `new`; `f` names a field of type `T`.
            unsafe { self.td.at(f).read() }
        }

        #[inline(always)]
        fn wr_td<T: Copy>(&mut self, f: Field<ThreadData, T>, v: T) {
            // SAFETY: `self.td` is exclusively owned by this tile thread per `new`; `f` names a field of type `T`.
            unsafe { self.td.at(f).write(v) }
        }

        #[inline(always)]
        fn cm_ptr(&self) -> *mut AV1_COMMON {
            self.cpi.at(fld!(AV1_COMP, common))
        }

        #[inline(always)]
        fn mb_ptr(&self) -> *mut MACROBLOCK {
            self.td.at(fld!(ThreadData, mb))
        }

        #[inline(always)]
        fn xd_ptr(&self) -> *mut MACROBLOCKD {
            self.td.at(fld!(ThreadData, mb.e_mbd))
        }

        // SAFETY: same contract as `new`, which is the only caller.
        #[inline(always)]
        unsafe fn init_from_raw(
            cpi: *mut AV1_COMP,
            td: *mut ThreadData,
            t: *mut TileDataEnc,
            tp: *mut *mut TokenExtra,
            mib: *mut *mut MB_MODE_INFO,
            pc: *mut PC_TREE,
            sms: *mut SIMPLE_MOTION_DATA_TREE,
            at: (i32, i32),
            areas: (FrameArea, FrameArea),
            refs: (
                &'a SPEED_FEATURES,
                &'a AV1EncoderConfig,
                SequenceHeader,
                TileInfo,
                u8,
                i32,
                i32,
            ),
        ) -> (Self, MibPtr<'a>, PcNode, Option<SmsNode<'a>>) {
            let (sf, oxcf, seq, ti, auc, us, lkf) = refs;
            let stub = core::FrameCfg {
                mi_rows: 0,
                mi_cols: 0,
                mi_stride: 0,
                width: 0,
                height: 0,
                sb_size: BLOCK_4X4,
                mib_size: 0,
                mib_size_log2: 0,
                subsampling_x: 0,
                subsampling_y: 0,
                bit_depth: AOM_BITS_8,
                num_planes: 0,
                tile_row: 0,
                tile_mi_row_start: 0,
                tile_mi_col_start: 0,
                allow_update_cdf: 0,
                is_intra_only: false,
                base_qindex: 0,
                allow_screen_content_tools: false,
                allow_warped_motion: false,
                switchable_motion_mode: false,
                interp_filter: 0,
                cur_frame_force_integer_mv: false,
                allow_high_precision_mv: false,
                enable_interintra_compound: 0,
                enable_masked_compound: 0,
                enable_dual_filter: 0,
                skip_mode_flag: 0,
                reference_mode: 0,
                seg_enabled: 0,
                seg_update_map: 0,
                segid_preskip: 0,
                delta_q_present_flag: 0,
                delta_lf_present_flag: 0,
                delta_lf_multi: 0,
                show_frame: 0,
                part_sf: &sf.part_sf,
                rt_sf: &sf.rt_sf,
                inter_sf: &sf.inter_sf,
                part_cfg: &oxcf.part_cfg,
                aq_mode: 0,
                oxcf_mode: 0,
                oxcf_pass: 0,
                oxcf_speed: 0,
                tuning: 0,
                content: 0,
                loopfilter_control: 0,
                enable_obmc: false,
                vaq_refresh: 0,
                rd_mult_base: 0,
                cb_delta_rdmult_enabled: 0,
                has_lossless_segment: false,
                use_svc: 0,
                svc_temporal_layer_id: 0,
                svc_spatial_layer_id: 0,
                svc_number_spatial_layers: 0,
                svc_layer_is_key_frame: 0,
                roi_enabled: 0,
                roi_delta_qp_enabled: 0,
                roi_rdmult_delta_qp: 0,
                active_map_enabled: 0,
                rtc_external_ratectrl: 0,
                rc_frames_since_key: 0,
                rc_high_source_sad: 0,
                rc_is_src_frame_alt_ref: 0,
                ref_frame_flags: 0,
                allow_intrabc: false,
            };
            let mut env = Self {
                cpi,
                td,
                tile_data: t,
                tp,
                pc_root: pc,
                pc_seen: no_nodes(),
                sb: (0, 0),
                sb_rows: 0,
                sb_cols: 0,
                sb_ctx: 0,
                cur: NO_BLOCK,
                source: FrameArea::default(),
                recon: FrameArea::default(),
                last: FrameArea::default(),
                txfm_at: (0, 0),
                tokens_end: 0,
                attached: None,
                refs: Refs::default(),
                pred_planes: 0,
                intra_done: 0,
                neighbors: false,
                last_pred: None,
                ctx_rows: 0,
                ctx_cols: 0,
                cfg: stub,
                _marker: ::core::marker::PhantomData,
            };
            env.ctx_rows = env.rd_cpi(fld!(AV1_COMP, common.above_contexts.num_tile_rows));
            env.ctx_cols = env
                .rd_cpi(fld!(AV1_COMP, common.above_contexts.num_mi_cols))
                .saturating_add(MAX_MIB_MASK)
                & !MAX_MIB_MASK;
            let mi_p = env.rd_cpi(fld!(AV1_COMP, common.mi_params));
            let feat = env.rd_cpi(fld!(AV1_COMP, common.features));
            let seg = env.rd_cpi(fld!(AV1_COMP, common.seg));
            let dqi = env.rd_cpi(fld!(AV1_COMP, common.delta_q_info));
            let svc = env.rd_cpi(fld!(AV1_COMP, svc));
            let roi = env.rd_cpi(fld!(AV1_COMP, roi));
            let ft = u32::from(env.rd_cpi(fld!(AV1_COMP, common.current_frame.frame_type)));
            let is_io = matches!(ft, KEY_FRAME | INTRA_ONLY_FRAME);
            let allow_ibc = is_io && feat.allow_screen_content_tools && feat.allow_intrabc;
            let np = if seq.monochrome != 0 { 1 } else { MAX_MB_PLANE };
            env.cfg = build_frame_cfg(
                &mi_p,
                (
                    env.rd_cpi(fld!(AV1_COMP, common.width)),
                    env.rd_cpi(fld!(AV1_COMP, common.height)),
                    env.rd_cpi(fld!(AV1_COMP, common.quant_params.base_qindex)),
                    env.rd_cpi(fld!(AV1_COMP, common.show_frame)),
                ),
                &feat,
                (
                    env.rd_cpi(fld!(
                        AV1_COMP,
                        common.current_frame.skip_mode_info.skip_mode_flag
                    )),
                    env.rd_cpi(fld!(AV1_COMP, common.current_frame.reference_mode)),
                ),
                &seg,
                &dqi,
                &seq,
                &ti,
                auc,
                sf,
                oxcf,
                &svc,
                &roi,
                (
                    env.rd_cpi(fld!(AV1_COMP, rc.rtc_external_ratectrl)),
                    env.rd_cpi(fld!(AV1_COMP, rc.frames_since_key)),
                    env.rd_cpi(fld!(AV1_COMP, rc.high_source_sad)),
                    env.rd_cpi(fld!(AV1_COMP, rc.is_src_frame_alt_ref)),
                ),
                (
                    env.rd_cpi(fld!(AV1_COMP, vaq_refresh)),
                    env.rd_cpi(fld!(AV1_COMP, rd.RDMULT)),
                    env.rd_cpi(fld!(AV1_COMP, cb_delta_rdmult_enabled)),
                    env.rd_cpi(fld!(AV1_COMP, enc_seg.has_lossless_segment)),
                    env.rd_cpi(fld!(AV1_COMP, active_map.enabled)),
                    env.rd_cpi(fld!(AV1_COMP, ref_frame_flags)),
                ),
                (np, is_io, allow_ibc, us, lkf),
            );
            env.sb = env.superblock(at.0, at.1);
            let inside = |end: i32, at: i32| (end - at).clamp(0, env.cfg.mib_size);
            (env.sb_rows, env.sb_cols, env.sb_ctx) = (
                inside(env.cfg.mi_rows, env.sb.0) as u32,
                inside(env.cfg.mi_cols, env.sb.1) as u32,
                inside(env.ctx_cols, env.sb.1),
            );
            (env.source, env.recon) = areas;
            env.start_block();
            if !tp.is_null() {
                let area = num_pels_log2_lookup[usize::from(env.cfg.sb_size)];
                let tokens = (size_of::<TokenExtra>() << area) * env.cfg.num_planes.min(2) as usize;
                env.tokens_end = env.tp_addr().saturating_add(tokens);
            }
            (
                env,
                MibPtr(mib, ::core::marker::PhantomData),
                PC_ROOT,
                (!sms.is_null()).then_some(SmsNode(sms, ::core::marker::PhantomData)),
            )
        }

        // SAFETY:
        // - `cpi` points to a valid initialized `AV1_COMP` whose immutable per-frame sub-structs
        //   and `(*cpi).ppi.use_svc` (when non-null) are not concurrently mutated for `'a`.
        // - `td` points to a valid initialized `ThreadData` exclusively owned by this thread.
        // - `t` points to a valid initialized `TileDataEnc` whose `tile_info` and
        //   `allow_update_cdf` are immutable for `'a` (disjoint from `row_mt_sync`/`tctx`).
        // - `tp`, `mib`, `pc`, and `sms` are null or valid and exclusively owned, with everything
        //   reachable from the two trees. Only this value changes or frees the `pc` tree.
        // - The superblock that contains the mode info unit `at` lies in the tile of `t`, `mib` and
        //   the coefficient buffers and mode info extensions of `td` belong to it, no other thread
        //   uses its mode info, contexts and maps, and `*tp` has room for its palette tokens.
        // - The buffers, tables and mode info arrays that `cpi` and `td` point to match the
        //   dimensions stored next to them, and `buffer_alloc_sz` is the allocated size of a frame.
        //   Cells of the mode info grid are null or point to a valid mode info.
        // - The source planes of `td` are those of `(*cpi).source`, and its destination planes those
        //   of the current frame. A superblock at the frame edge can reach past the border, which
        //   is only 64 wide for intra-only encodes, so nothing is promised about that.
        // - If the current block of `td` has the size of a superblock and starts at the one that
        //   contains `at`, `av1_set_offsets` has set it, and nothing has moved `td` since.
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            td: *mut ThreadData,
            t: *mut TileDataEnc,
            tp: *mut *mut TokenExtra,
            mib: *mut *mut MB_MODE_INFO,
            pc: *mut PC_TREE,
            sms: *mut SIMPLE_MOTION_DATA_TREE,
            at: (i32, i32),
        ) -> (Self, MibPtr<'a>, PcNode, Option<SmsNode<'a>>) {
            let (sf, ox, sp) = (&(*cpi).sf, &(*cpi).oxcf, *(*cpi).common.seq_params);
            let (ti, au, pp) = ((*t).tile_info, (*t).allow_update_cdf, (*cpi).ppi);
            let (lc, id) = (
                (*cpi).svc.layer_context,
                (*cpi).svc.temporal_layer_id as isize,
            );
            let us = pp.as_ref().map_or(0, |r| r.use_svc);
            let lk = (us != 0)
                .then(|| (*lc.offset(id)).is_key_frame)
                .unwrap_or(0);
            let refs = (sf, ox, sp, ti, au, us, lk);
            let areas = (
                FrameArea::of((*cpi).source.as_ref()),
                FrameArea::of((*cpi).common.cur_frame.as_ref().map(|f| &f.buf)),
            );
            Self::init_from_raw(cpi, td, t, tp, mib, pc, sms, at, areas, refs)
        }

        #[inline(always)]
        fn with_mi_cur<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO, MV) -> R) -> R {
            let mi_slot = self.rd_td(fld!(ThreadData, mb.e_mbd.mi));
            assert!(!mi_slot.is_null(), "current mode info");
            // SAFETY: `(*xd).mi[0]` points to the current block's exclusively-owned `MB_MODE_INFO`.
            let (m, mv0) = unsafe {
                let p = mi_slot.read();
                assert!(!p.is_null());
                (&mut *p, (*p).mv[0].as_mv)
            };
            f(m, mv0)
        }

        #[inline(always)]
        fn with_tile_ctx<R>(&mut self, f: impl FnOnce(&mut FRAME_CONTEXT) -> R) -> R {
            let fc = self.rd_td(fld!(ThreadData, mb.e_mbd.tile_ctx));
            assert!(!fc.is_null());
            // SAFETY: `(*xd).tile_ctx` is exclusively owned by this tile thread.
            f(unsafe { &mut *fc })
        }

        #[inline(always)]
        fn read_nb_bsizes(&self) -> (Option<BLOCK_SIZE>, Option<BLOCK_SIZE>) {
            let (la, lm, ua, am) = (
                self.rd_td(fld!(ThreadData, mb.e_mbd.left_available)),
                self.rd_td(fld!(ThreadData, mb.e_mbd.left_mbmi)),
                self.rd_td(fld!(ThreadData, mb.e_mbd.up_available)),
                self.rd_td(fld!(ThreadData, mb.e_mbd.above_mbmi)),
            );
            // SAFETY: `left_mbmi`/`above_mbmi` are valid when `left_available`/`up_available`.
            let (l, a) = unsafe { (lm.as_ref(), am.as_ref()) };
            (
                l.filter(|_| la).map(|m| m.bsize),
                a.filter(|_| ua).map(|m| m.bsize),
            )
        }

        #[cfg(debug_assertions)]
        #[inline]
        pub(super) fn assert_last_set_offsets(&mut self, r: i32, c: i32, bs: BLOCK_SIZE) {
            let loc = self.rd_td(fld!(ThreadData, mb.last_set_offsets_loc));
            debug_assert_eq!((loc.mi_row, loc.mi_col, loc.bsize), (r, c, bs));
        }

        #[inline(always)]
        fn pc_ptr(&self, n: PcNode) -> *mut PC_TREE {
            let (path, p) = self.pc_seen[usize::from(n.depth)].get();
            if path == n.path && !p.is_null() {
                p
            } else {
                self.find_pc(n)
            }
        }

        /// Looks `n` up from its parent if that is remembered, and from the root otherwise.
        #[inline(never)]
        fn find_pc(&self, n: PcNode) -> *mut PC_TREE {
            let (mut p, mut from) = (self.pc_root, 0);
            if let Some(up) = n.depth.checked_sub(1) {
                let (path, seen) = self.pc_seen[usize::from(up)].get();
                if path == n.path & ((1 << (2 * up)) - 1) && !seen.is_null() {
                    (p, from) = (seen, up);
                }
            }
            for level in from..n.depth {
                assert!(!p.is_null(), "partition tree node");
                let i = usize::from(n.path >> (2 * level)) & 3;
                // SAFETY: `p` is a live node of the tree owned by `self` per `new`.
                p = unsafe { (*p).split[i] };
            }
            assert!(!p.is_null(), "partition tree node");
            self.pc_seen[usize::from(n.depth)].set((n.path, p));
            p
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn with_pc<R>(&mut self, n: PcNode, f: impl FnOnce(&mut PC_TREE) -> R) -> R {
            // SAFETY: `pc_ptr` returns a live node of the tree owned by `self`, and `f` is the only
            // code that accesses it.
            f(unsafe { &mut *self.pc_ptr(n) })
        }

        #[inline(always)]
        fn pmc_ptr(&mut self, p: Pmc) -> *mut PICK_MODE_CONTEXT {
            self.with_pc(p.0, |n| *Self::pc_slot_ptr(n, p.1))
        }

        #[inline]
        fn with_pmc<R>(&mut self, p: Pmc, f: impl FnOnce(&mut PICK_MODE_CONTEXT) -> R) -> R {
            let ptr = self.pmc_ptr(p);
            // SAFETY: a non-null slot of a live tree node points to a context owned by `self`.
            f(unsafe { ptr.as_mut() }.expect("mode context"))
        }

        #[inline]
        fn with_sms<R>(
            &mut self,
            s: SmsNode,
            f: impl FnOnce(&mut SIMPLE_MOTION_DATA_TREE) -> R,
        ) -> R {
            // SAFETY: `s.0` is a valid non-self-referential `SIMPLE_MOTION_DATA_TREE` owned by this thread.
            let r = unsafe { &mut *s.0 };
            f(r)
        }

        #[inline]
        fn with_mib_at<R>(
            &mut self,
            m: MibPtr,
            off: i32,
            f: impl FnOnce(&mut MB_MODE_INFO, MV, u32, u32) -> R,
        ) -> R {
            let slot = if off == 0 {
                assert!(!m.0.is_null(), "with_mib_at null mib");
                m
            } else {
                self.mib_offset(m, off)
            };
            // SAFETY: `slot.0` is a cell of the mode info grid: `new` got it from its caller or
            // `mib_offset` has checked it.
            let (v, i, fl, r) = unsafe {
                let r = slot.0.read().as_mut().expect("mode info");
                (r.mv[0].as_mv, r.mv[0].as_int, r.interp_filters.as_int, r)
            };
            f(r, v, i, fl)
        }

        #[inline]
        pub(super) fn frame_cfg(&self) -> core::FrameCfg<'a> {
            self.cfg
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        pub(super) fn mb_state(&mut self) -> core::MbState {
            let (left_bsize, above_bsize) = self.read_nb_bsizes();
            core::MbState {
                rdmult: self.rd_td(fld!(ThreadData, mb.rdmult)),
                qindex: self.rd_td(fld!(ThreadData, mb.qindex)),
                mb_energy: self.rd_td(fld!(ThreadData, mb.mb_energy)),
                source_variance: self.rd_td(fld!(ThreadData, mb.source_variance)),
                intra_sb_rdmult_modifier: self.rd_td(fld!(ThreadData, mb.intra_sb_rdmult_modifier)),
                reuse_inter_pred: self.rd_td(fld!(ThreadData, mb.reuse_inter_pred)),
                must_find_valid_partition: self
                    .rd_td(fld!(ThreadData, mb.must_find_valid_partition)),
                force_zeromv_skip_for_sb: self.rd_td(fld!(ThreadData, mb.force_zeromv_skip_for_sb)),
                cb_offset: self.rd_td(fld!(ThreadData, mb.cb_offset)),
                is_chroma_ref: self.rd_td(fld!(ThreadData, mb.e_mbd.is_chroma_ref)),
                sb_max_part: self.rd_td(fld!(ThreadData, mb.sb_enc.max_partition_size)),
                source_sad_nonrd: self
                    .rd_td(fld!(ThreadData, mb.content_state_sb.source_sad_nonrd)),
                color_sensitivity: self.rd_td(fld!(ThreadData, mb.color_sensitivity)),
                mi_row: self.rd_td(fld!(ThreadData, mb.e_mbd.mi_row)),
                mi_col: self.rd_td(fld!(ThreadData, mb.e_mbd.mi_col)),
                xd_width: i32::from(self.rd_td(fld!(ThreadData, mb.e_mbd.width))),
                xd_height: i32::from(self.rd_td(fld!(ThreadData, mb.e_mbd.height))),
                xd_bd: self.rd_td(fld!(ThreadData, mb.e_mbd.bd)),
                mb_to_right_edge: self.rd_td(fld!(ThreadData, mb.e_mbd.mb_to_right_edge)),
                mb_to_bottom_edge: self.rd_td(fld!(ThreadData, mb.e_mbd.mb_to_bottom_edge)),
                left_bsize,
                above_bsize,
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        pub(super) fn mbmi_info(&mut self) -> core::MbmiInfo {
            let (m, mv0) = self.with_mi_cur(|mbmi, mv0| (*mbmi, mv0));
            let sid = m.segment_id();
            let lossless = self.rd_td(fld!(ThreadData, mb.e_mbd.lossless).nth(sid as usize)) != 0;
            let seg_on = self.rd_cpi(fld!(AV1_COMP, common.seg.enabled)) != 0;
            let seg_mask = self.rd_cpi(fld!(AV1_COMP, common.seg.feature_mask).nth(sid as usize));
            let seg_has = |feature: u32| seg_on && seg_mask & (1 << feature) != 0;
            core::MbmiInfo {
                bsize: m.bsize,
                segment_id: sid,
                skip_txfm: m.skip_txfm,
                skip_mode: m.skip_mode(),
                tx_size: m.tx_size,
                mode: m.mode,
                motion_mode: m.motion_mode,
                ref_frame: m.ref_frame,
                mv0,
                comp_group_idx: m.comp_group_idx(),
                compound_idx: m.compound_idx(),
                interinter_comp_type: m.interinter_comp.type_0,
                interinter_wedge_index: m.interinter_comp.wedge_index,
                interintra_mode: m.interintra_mode,
                use_wedge_interintra: m.use_wedge_interintra(),
                interintra_wedge_index: m.interintra_wedge_index,
                ref_mv_idx: m.ref_mv_idx(),
                is_inter: mbmi_is_inter(&m),
                is_compound: mbmi_has_second_ref(&m),
                is_intrabc: mbmi_is_intrabc(&m),
                is_uni_comp: mbmi_has_uni_comp_refs(&m),
                is_interintra_allowed: is_interintra_allowed_bsize(m.bsize) != 0
                    && is_interintra_allowed_mode(m.mode) != 0
                    && interintra_allowed_ref(&m.ref_frame),
                is_lossless: lossless,
                seg_skip: seg_has(SEG_LVL_SKIP),
                seg_ref_active: seg_has(SEG_LVL_REF_FRAME),
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        pub(super) fn write_mb(&mut self, w: core::MbWrite) {
            match w {
                core::MbWrite::CopyCbOffsetsToFrame => self.copy_cb_offsets_to_frame(),
                core::MbWrite::Rdmult(v) => self.wr_td(fld!(ThreadData, mb.rdmult), v),
                core::MbWrite::MbEnergy(v) => self.wr_td(fld!(ThreadData, mb.mb_energy), v),
                core::MbWrite::SourceVariance(v) => {
                    self.wr_td(fld!(ThreadData, mb.source_variance), v)
                }
                core::MbWrite::IntraSbRdmultMod(v) => {
                    self.wr_td(fld!(ThreadData, mb.intra_sb_rdmult_modifier), v)
                }
                core::MbWrite::ReuseInterPred(v) => {
                    self.wr_td(fld!(ThreadData, mb.reuse_inter_pred), v)
                }
                core::MbWrite::MustFindValidPart(v) => {
                    self.wr_td(fld!(ThreadData, mb.must_find_valid_partition), v)
                }
                core::MbWrite::TryMergePart(v) => {
                    self.wr_td(fld!(ThreadData, mb.try_merge_partition), v)
                }
                core::MbWrite::ForceZeromvBlk(v) => {
                    self.wr_td(fld!(ThreadData, mb.force_zeromv_skip_for_blk), v)
                }
                core::MbWrite::CbOffset(v) => {
                    assert!(v.iter().all(|&o| u32::from(o) <= MAX_SB_SQUARE as u32));
                    self.wr_td(fld!(ThreadData, mb.cb_offset), v);
                }
                core::MbWrite::ModeCache(cache, idx) => {
                    let ptr = match cache.and_then(|c| c.0[idx]) {
                        Some(p) => self.with_pmc(p, |c| &raw const c.mic),
                        None => ::core::ptr::null(),
                    };
                    self.wr_td(
                        fld!(ThreadData, mb.use_mb_mode_cache),
                        i32::from(!ptr.is_null()),
                    );
                    self.wr_td(fld!(ThreadData, mb.mb_mode_cache), ptr);
                }
                core::MbWrite::TxbSplitCountInc => {
                    let c = self.rd_td(fld!(ThreadData, mb.txfm_search_info.txb_split_count));
                    self.wr_td(
                        fld!(ThreadData, mb.txfm_search_info.txb_split_count),
                        c.wrapping_add(1),
                    );
                }
                core::MbWrite::IntrabcUsed => self.wr_td(fld!(ThreadData, intrabc_used), 1),
                core::MbWrite::NewmvOrIntraAdd(n) => {
                    let v = self.rd_td(fld!(ThreadData, rd_counts.newmv_or_intra_blocks));
                    self.wr_td(fld!(ThreadData, rd_counts.newmv_or_intra_blocks), v + n);
                }
                core::MbWrite::SkipModeUsedFlag => {
                    self.wr_td(fld!(ThreadData, rd_counts.skip_mode_used_flag), 1)
                }
                core::MbWrite::CompoundRefUsedFlag => {
                    self.wr_td(fld!(ThreadData, rd_counts.compound_ref_used_flag), 1)
                }
                core::MbWrite::ResetIntraPartInfo => {
                    self.wr_td(fld!(ThreadData, mb.part_search_info.quad_tree_idx), 0);
                    self.wr_td(fld!(ThreadData, mb.part_search_info.cnn_output_valid), 0);
                }
                core::MbWrite::QuadTreeIdx(v) => {
                    self.wr_td(fld!(ThreadData, mb.part_search_info.quad_tree_idx), v)
                }
                core::MbWrite::MbmiBsize(v) => {
                    assert!(v < BLOCK_SIZES_ALL);
                    self.unload();
                    self.with_mi_cur(|m, _| m.bsize = v);
                }
                core::MbWrite::MbmiPartition(v) => self.with_mi_cur(|m, _| m.partition = v),
                core::MbWrite::MbmiSkipTxfm(v) => self.with_mi_cur(|m, _| m.skip_txfm = v),
                core::MbWrite::MbmiSkipMode(v) => self.with_mi_cur(|m, _| m.set_skip_mode(v)),
                core::MbWrite::MbmiSegmentId(v) if v < MAX_SEGMENTS as u8 => {
                    self.intra_done = 0;
                    self.with_mi_cur(|m, _| m.set_segment_id(v))
                }
                core::MbWrite::MbmiSegmentId(_) => panic!("segment out of range"),
                core::MbWrite::MbmiTxSize(v) if v < TX_SIZES_ALL as TX_SIZE => {
                    self.unload();
                    self.with_mi_cur(|m, _| m.tx_size = v)
                }
                core::MbWrite::MbmiTxSize(_) => panic!("transform size out of range"),
                core::MbWrite::MbmiCompGroupIdx(v) => {
                    self.with_mi_cur(|m, _| m.set_comp_group_idx(v))
                }
                core::MbWrite::MbmiCompoundIdx(v) => self.with_mi_cur(|m, _| m.set_compound_idx(v)),
                core::MbWrite::SyncSbSkipDeltaLf(cnt) => {
                    let dlf = self.rd_td(fld!(ThreadData, mb.e_mbd.delta_lf));
                    let dlfb = self.rd_td(fld!(ThreadData, mb.e_mbd.delta_lf_from_base));
                    self.with_mi_cur(|mbmi, _| {
                        mbmi.delta_lf[..cnt].copy_from_slice(&dlf[..cnt]);
                        mbmi.delta_lf_from_base = dlfb;
                    });
                }
                core::MbWrite::SyncDeltaQAndLf(lf, cnt) => {
                    let (cq, mdlf, mdlfb) = self
                        .with_mi_cur(|m, _| (m.current_qindex, m.delta_lf, m.delta_lf_from_base));
                    self.wr_td(fld!(ThreadData, mb.e_mbd.current_base_qindex), cq);
                    if lf && cnt > 0 {
                        let mut dlf = self.rd_td(fld!(ThreadData, mb.e_mbd.delta_lf));
                        dlf[..cnt].copy_from_slice(&mdlf[..cnt]);
                        self.wr_td(fld!(ThreadData, mb.e_mbd.delta_lf), dlf);
                    } else if lf {
                        self.wr_td(fld!(ThreadData, mb.e_mbd.delta_lf_from_base), mdlfb);
                    }
                }
            }
        }

        #[inline]
        fn copy_cb_offsets_to_frame(&mut self) {
            let cb = self.rd_td(fld!(ThreadData, mb.cb_offset));
            let ext = self.rd_td(fld!(ThreadData, mb.mbmi_ext_frame));
            assert!(!ext.is_null());
            // SAFETY: `ext` points to a valid `MB_MODE_INFO_EXT_FRAME` owned by this thread.
            unsafe { set_cb_offsets((*ext).cb_offset.as_mut_ptr(), cb[0], cb[1]) };
        }

        /// Whether the coefficients of a block of size `bs` at the offsets of the current mode info
        /// extension lie inside the superblock's buffers.
        #[inline]
        fn holds_coeffs(&self, bs: BLOCK_SIZE) -> bool {
            let ext = self.rd_td(fld!(ThreadData, mb.mbmi_ext_frame));
            if ext.is_null() || self.rd_td(fld!(ThreadData, mb.cb_coef_buff)).is_null() {
                return false;
            }
            // SAFETY: a non-null `mbmi_ext_frame` is valid and owned by this thread per `new`.
            let at = unsafe { (*ext).cb_offset };
            let area = |b: BLOCK_SIZE| 1u32 << num_pels_log2_lookup[usize::from(b)];
            let shift = self.cfg.subsampling_x + self.cfg.subsampling_y;
            let (own, all) = (area(bs), area(self.cfg.sb_size));
            u32::from(at[0]) + own <= all
                && (self.cfg.num_planes == 1
                    || !self.rd_td(fld!(ThreadData, mb.e_mbd.is_chroma_ref))
                    || u32::from(at[1]) + (own >> shift).max(16) <= all >> shift)
        }

        #[inline]
        pub(super) fn mode_part_cost(&mut self, pl: usize, p: usize) -> i32 {
            self.rd_td(fld!(ThreadData, mb.mode_costs.partition_cost).nth(pl))[p]
        }

        #[inline]
        pub(super) fn read_quad_tree_idx(&mut self) -> i32 {
            self.rd_td(fld!(ThreadData, mb.part_search_info.quad_tree_idx))
        }

        #[inline]
        pub(super) fn record_obmc_warped_used(
            &mut self,
            bs: BLOCK_SIZE,
            allowed: MOTION_MODE,
            mode: MOTION_MODE,
        ) {
            if u32::from(allowed) >= OBMC_CAUSAL {
                let f = fld!(ThreadData, rd_counts.obmc_used)
                    .nth(bs as usize)
                    .nth(usize::from(u32::from(mode) == OBMC_CAUSAL));
                self.wr_td(f, self.rd_td(f) + 1);
            }
            if u32::from(allowed) == WARPED_CAUSAL {
                let f = fld!(ThreadData, rd_counts.warped_used)
                    .nth(usize::from(u32::from(mode) == WARPED_CAUSAL));
                self.wr_td(f, self.rd_td(f) + 1);
            }
        }

        // ---- Pure PC_TREE / PICK_MODE_CONTEXT / SMS / MIB safe field ops (0 unsafe lines) ----
        #[inline]
        pub(super) fn pc_partitioning(&mut self, n: PcNode) -> PARTITION_TYPE {
            self.with_pc(n, |p| p.partitioning)
        }
        #[inline]
        pub(super) fn pc_set_partitioning(&mut self, n: PcNode, pt: PARTITION_TYPE) {
            self.with_pc(n, |p| p.partitioning = pt);
        }
        #[inline]
        pub(super) fn pc_index(&mut self, n: PcNode) -> i32 {
            self.with_pc(n, |p| p.index)
        }
        #[inline]
        pub(super) fn pc_set_index(&mut self, n: PcNode, idx: i32) {
            self.with_pc(n, |p| p.index = idx);
        }
        #[inline]
        pub(super) fn pc_split_child(&self, n: PcNode, idx: usize) -> PcNode {
            assert!(idx < 4 && n.depth < 8);
            PcNode {
                depth: n.depth + 1,
                path: n.path | (idx as u16) << (2 * n.depth),
            }
        }
        #[inline(always)]
        fn pc_slot_ptr(p: &mut PC_TREE, slot: core::PmcSlot) -> &mut *mut PICK_MODE_CONTEXT {
            match slot {
                core::PmcSlot::None => &mut p.none,
                core::PmcSlot::Horz(i) => &mut p.horizontal[i],
                core::PmcSlot::Vert(i) => &mut p.vertical[i],
                core::PmcSlot::HorzA(i) => &mut p.horizontala[i],
                core::PmcSlot::HorzB(i) => &mut p.horizontalb[i],
                core::PmcSlot::VertA(i) => &mut p.verticala[i],
                core::PmcSlot::VertB(i) => &mut p.verticalb[i],
                core::PmcSlot::Horz4(i) => &mut p.horizontal4[i],
                core::PmcSlot::Vert4(i) => &mut p.vertical4[i],
            }
        }
        #[inline]
        pub(super) fn pc_get_pmc(&self, n: PcNode, slot: core::PmcSlot) -> Pmc {
            Pmc(n, slot)
        }
        #[inline]
        pub(super) fn pc_none_info(&mut self, n: PcNode) -> Option<core::PmcInfo> {
            let p = self.pc_get_pmc(n, core::PmcSlot::None);
            (!self.pmc_ptr(p).is_null()).then(|| self.pmc_info(p))
        }
        #[inline]
        pub(super) fn pmc_info(&mut self, ctx: Pmc) -> core::PmcInfo {
            self.with_pmc(ctx, |c| core::PmcInfo {
                rd_mode_is_ready: c.rd_mode_is_ready,
                skippable: c.skippable,
                rd_stats: c.rd_stats,
                mic_bsize: c.mic.bsize,
                mic_partition: c.mic.partition,
                mic_mode: c.mic.mode,
                mic_palette_size: c.mic.palette_mode_info.palette_size,
                mic_uv_mode: c.mic.uv_mode,
            })
        }
        #[inline]
        pub(super) fn pmc_set_invalid_rd(&mut self, ctx: Pmc) {
            self.with_pmc(ctx, |c| {
                c.rd_stats.rdcost = i64::MAX;
                c.rd_stats.skip_txfm = 0;
            });
        }
        #[inline]
        pub(super) fn pmc_clear_skippable(&mut self, ctx: Pmc) {
            self.with_pmc(ctx, |c| c.skippable = 0);
        }
        #[inline]
        pub(super) fn pmc_clear_ready(&mut self, ctx: Pmc) {
            self.with_pmc(ctx, |c| c.rd_mode_is_ready = 0);
        }
        #[inline]
        pub(super) fn pmc_store_rd_stats(&mut self, ctx: Pmc, rdc: &RD_STATS) {
            self.with_pmc(ctx, |c| {
                c.rd_stats.rate = rdc.rate;
                c.rd_stats.dist = rdc.dist;
                c.rd_stats.rdcost = rdc.rdcost;
            });
        }
        #[inline]
        pub(super) fn sms_set_partitioning(&mut self, s: SmsNode, pt: PARTITION_TYPE) {
            self.with_sms(s, |n| n.partitioning = pt);
        }
        #[inline]
        pub(super) fn sms_split_child(&mut self, s: SmsNode, idx: usize) -> Option<SmsNode<'a>> {
            self.with_sms(s, |n| {
                (!n.split[idx].is_null())
                    .then_some(SmsNode(n.split[idx], ::core::marker::PhantomData))
            })
        }
        #[inline]
        pub(super) fn mib_read_bsize(&mut self, m: MibPtr) -> BLOCK_SIZE {
            self.with_mib_at(m, 0, |p, _, _, _| p.bsize)
        }
        #[inline]
        pub(super) fn mib_write_bsize(&mut self, m: MibPtr, bs: BLOCK_SIZE) {
            assert!(bs < BLOCK_SIZES_ALL);
            self.unload();
            self.with_mib_at(m, 0, |p, _, _, _| p.bsize = bs);
        }
        #[inline]
        pub(super) fn mib_read_direct_merge_blocks(
            &mut self,
            m: MibPtr,
            hbs: i32,
            ms: i32,
        ) -> [core::DirectMergeSubblock; 4] {
            let mut rd = |off| {
                self.with_mib_at(m, off, |p, _, mv0_as_int, interp_filters_as_int| {
                    core::DirectMergeSubblock {
                        bsize: p.bsize,
                        skip_txfm: p.skip_txfm,
                        ref_frame: p.ref_frame,
                        mode: p.mode,
                        mv0_as_int,
                        motion_mode: p.motion_mode,
                        interp_filters_as_int,
                        segment_id: p.segment_id(),
                    }
                })
            };
            [rd(0), rd(hbs), rd(hbs * ms), rd(hbs * ms + hbs)]
        }
        #[inline]
        fn pc_cache(&mut self, p: Pmc) -> Option<Pmc> {
            let ready =
                !self.pmc_ptr(p).is_null() && self.with_pmc(p, |c| c.rd_stats.rate < i32::MAX);
            ready.then_some(p)
        }
        #[inline]
        fn pc_split_none_cache(&mut self, n: PcNode, idx: usize) -> Option<Pmc> {
            if self.with_pc(n, |p| p.split[idx].is_null()) {
                return None;
            }
            self.pc_cache(self.pc_get_pmc(self.pc_split_child(n, idx), core::PmcSlot::None))
        }
        #[inline]
        pub(super) fn pc_build_ab_mode_cache(&mut self, n: PcNode, ab: AB_PART_TYPE) -> ModeCache {
            let arr = match u32::from(ab) {
                HORZ_A => {
                    let h1 = self.pc_get_pmc(n, core::PmcSlot::Horz(1));
                    [
                        self.pc_split_none_cache(n, 0),
                        self.pc_split_none_cache(n, 1),
                        self.pc_cache(h1),
                    ]
                }
                HORZ_B => {
                    let h0 = self.pc_get_pmc(n, core::PmcSlot::Horz(0));
                    [
                        self.pc_cache(h0),
                        self.pc_split_none_cache(n, 2),
                        self.pc_split_none_cache(n, 3),
                    ]
                }
                VERT_A => {
                    let v1 = self.pc_get_pmc(n, core::PmcSlot::Vert(1));
                    [
                        self.pc_split_none_cache(n, 0),
                        self.pc_split_none_cache(n, 2),
                        self.pc_cache(v1),
                    ]
                }
                VERT_B => {
                    let v0 = self.pc_get_pmc(n, core::PmcSlot::Vert(0));
                    [
                        self.pc_cache(v0),
                        self.pc_split_none_cache(n, 1),
                        self.pc_split_none_cache(n, 3),
                    ]
                }
                _ => {
                    c_assert!(
                        false,
                        c"0 && \"Invalid ab partition type!\\n\"",
                        c"upstream/aom/av1/encoder/partition_search.c",
                        3766,
                        c"set_mode_cache_for_partition_ab"
                    );
                    [None; 3]
                }
            };
            ModeCache(arr)
        }
        #[inline]
        pub(super) fn pc_ensure_pmc(
            &mut self,
            n: PcNode,
            slot: core::PmcSlot,
            bs: BLOCK_SIZE,
            reset: bool,
        ) -> Pmc {
            let cur = self.pc_get_pmc(n, slot);
            if !self.pmc_ptr(cur).is_null() {
                if reset {
                    self.raw_tree_op(TreeOp::Reset(cur));
                }
                return cur;
            }
            self.pc_alloc_pmc(n, slot, bs)
        }
        #[inline]
        pub(super) fn pc_alloc_pmc(
            &mut self,
            n: PcNode,
            slot: core::PmcSlot,
            bs: BLOCK_SIZE,
        ) -> Pmc {
            let new = self.raw_tree_op(TreeOp::AllocPmc(bs)).1;
            self.with_pc(n, |p| *Self::pc_slot_ptr(p, slot) = new);
            if new.is_null() {
                self.raw_tree_op(TreeOp::Oom(ERR_ALLOC_PMC));
            }
            Pmc(n, slot)
        }
        #[inline]
        pub(super) fn pc_ensure_splits(&mut self, n: PcNode, sub: BLOCK_SIZE, reuse: bool) {
            for i in 0..SUB_PARTITIONS_SPLIT as usize {
                if !reuse || self.with_pc(n, |p| p.split[i].is_null()) {
                    let new = self.raw_tree_op(TreeOp::AllocNode(sub)).0;
                    for seen in &self.pc_seen[usize::from(n.depth) + 1..] {
                        seen.set((0, ::core::ptr::null_mut()));
                    }
                    self.with_pc(n, |p| p.split[i] = new);
                    if new.is_null() {
                        self.raw_tree_op(TreeOp::Oom(ERR_ALLOC_PC));
                    }
                }
                let ch = self.pc_split_child(n, i);
                self.pc_set_index(ch, i as i32);
            }
        }
        #[inline]
        pub(super) fn pc_alloc_ab_pmcs(
            &mut self,
            n: PcNode,
            ab_idx: usize,
            subs: [BLOCK_SIZE; 3],
            pt: PARTITION_TYPE,
            reuse_rd: bool,
            ready: [i32; 2],
        ) -> [Pmc; 3] {
            let slots = match ab_idx {
                0 => [
                    core::PmcSlot::HorzA(0),
                    core::PmcSlot::HorzA(1),
                    core::PmcSlot::HorzA(2),
                ],
                1 => [
                    core::PmcSlot::HorzB(0),
                    core::PmcSlot::HorzB(1),
                    core::PmcSlot::HorzB(2),
                ],
                2 => [
                    core::PmcSlot::VertA(0),
                    core::PmcSlot::VertA(1),
                    core::PmcSlot::VertA(2),
                ],
                _ => [
                    core::PmcSlot::VertB(0),
                    core::PmcSlot::VertB(1),
                    core::PmcSlot::VertB(2),
                ],
            };
            let out = ::core::array::from_fn(|i| {
                let p = self.pc_alloc_pmc(n, slots[i], subs[i]);
                self.pmc_clear_ready(p);
                p
            });
            if reuse_rd && ready[0] != 0 {
                let src0 = match ab_idx {
                    0 | 2 => {
                        let ch = self.pc_split_child(n, 0);
                        self.pc_get_pmc(ch, core::PmcSlot::None)
                    }
                    1 => self.pc_get_pmc(n, core::PmcSlot::Horz(0)),
                    _ => self.pc_get_pmc(n, core::PmcSlot::Vert(0)),
                };
                self.raw_tree_op(TreeOp::Copy(out[0], src0));
                self.with_pmc(out[0], |c| {
                    c.mic.partition = pt;
                    c.rd_mode_is_ready = 1;
                });
                if ready[1] != 0 {
                    let ch = self.pc_split_child(n, 1);
                    let src1 = self.pc_get_pmc(ch, core::PmcSlot::None);
                    self.raw_tree_op(TreeOp::Copy(out[1], src1));
                    self.with_pmc(out[1], |c| {
                        c.mic.partition = pt;
                        c.rd_mode_is_ready = 1;
                    });
                }
            }
            out
        }

        // ---- Compact documented external-call boundary groups ----
        #[inline]
        fn raw_tree_op(&mut self, op: TreeOp) -> (*mut PC_TREE, *mut PICK_MODE_CONTEXT) {
            let (mut node, mut pmc) = (::core::ptr::null_mut(), ::core::ptr::null_mut());
            let cpi = self.cpi;
            let bufs = self.td.at(fld!(ThreadData, shared_coeff_buf));
            let err = self.rd_td(fld!(ThreadData, mb.e_mbd.error_info));
            let (mut dst, mut src) = (::core::ptr::null_mut(), ::core::ptr::null_mut());
            self.intra_done = 0;
            match op {
                TreeOp::Reset(p) => dst = self.pmc_ptr(p),
                TreeOp::Copy(d, s) => {
                    let size = |c: &mut PICK_MODE_CONTEXT| c.num_4x4_blk;
                    assert!(
                        d != s && self.with_pmc(d, size) >= self.with_pmc(s, size),
                        "mode context too small"
                    );
                    (dst, src) = (self.pmc_ptr(d), self.pmc_ptr(s));
                }
                TreeOp::Free(n, np, ..) => {
                    assert!((0..=MAX_MB_PLANE as i32).contains(&np));
                    node = self.pc_ptr(n);
                    // Nodes, buffers and modes of freed contexts must not be used any more.
                    self.pc_seen = no_nodes();
                    self.attached = None;
                    self.wr_td(fld!(ThreadData, mb.use_mb_mode_cache), 0);
                    self.wr_td(fld!(ThreadData, mb.mb_mode_cache), ::core::ptr::null());
                }
                TreeOp::AllocPmc(bs) | TreeOp::AllocNode(bs) => {
                    assert!(bs < BLOCK_SIZES_ALL);
                    // The result may replace the context whose buffers are in use.
                    self.attached = None;
                }
                TreeOp::Oom(_) => assert!(!err.is_null()),
            }
            // SAFETY: `dst`, `src` and `node` are live parts of the tree owned by `self` (checked
            // above), `cpi`, `bufs` and a non-null `err` are valid per `new`, and the error text
            // takes no arguments.
            unsafe {
                match op {
                    TreeOp::Reset(_) => av1_reset_pmc(dst),
                    TreeOp::Copy(..) => av1_copy_tree_context(dst, src),
                    TreeOp::Free(_, np, keep, st) => {
                        let keep = i32::from(keep);
                        av1_free_pc_tree_recursive(node, np, keep, keep, st);
                    }
                    TreeOp::AllocPmc(bs) => pmc = av1_alloc_pmc(cpi, bs, bufs),
                    TreeOp::AllocNode(bs) => node = av1_alloc_pc_tree_node(bs),
                    TreeOp::Oom(msg) => aom_internal_error(err, AOM_CODEC_MEM_ERROR, msg.as_ptr()),
                }
            }
            (node, pmc)
        }
        /// Origin of the superblock that contains (`r`, `c`).
        #[inline(always)]
        fn superblock(&self, r: i32, c: i32) -> (i32, i32) {
            let mask = !(self.cfg.mib_size - 1);
            (r & mask, c & mask)
        }

        /// Whether (`r`, `c`) lies inside the frame and in the superblock of this value.
        #[inline(always)]
        fn holds_mi(&self, r: i32, c: i32) -> bool {
            (r.wrapping_sub(self.sb.0) as u32) < self.sb_rows
                && (c.wrapping_sub(self.sb.1) as u32) < self.sb_cols
        }

        /// Whether a block of size `bs` starts at (`r`, `c`), aligned, inside the frame and inside
        /// the superblock of this value. The contexts of the superblock are its own.
        #[inline(always)]
        fn holds_block(&self, r: i32, c: i32, bs: BLOCK_SIZE) -> bool {
            bs < BLOCK_SIZES_ALL && {
                let (w, h) = Self::mi_dims(bs);
                r & (h - 1) | c & (w - 1) == 0
                    && self.holds_mi(r, c)
                    && r - self.sb.0 + h <= self.cfg.mib_size
                    && c - self.sb.1 + w <= self.sb_ctx
            }
        }

        /// Like [`Self::holds_block`], without looking again at the current block.
        #[inline(always)]
        fn at_block(&self, r: i32, c: i32, bs: BLOCK_SIZE) -> bool {
            self.is_at(r, c, bs) || self.holds_block(r, c, bs)
        }

        #[inline(always)]
        fn is_at(&self, r: i32, c: i32, bs: BLOCK_SIZE) -> bool {
            self.is_current(bs) && (self.cur.r, self.cur.c) == (r, c)
        }

        /// Takes over the superblock that the caller of `new` has set.
        #[inline]
        fn start_block(&mut self) {
            let ((r, c), bs) = (self.position(), self.cfg.sb_size);
            self.txfm_at = (r, c);
            let dims = (
                i32::from(self.rd_td(fld!(ThreadData, mb.e_mbd.width))),
                i32::from(self.rd_td(fld!(ThreadData, mb.e_mbd.height))),
            );
            if (r, c) == self.sb
                && self.holds_block(r, c, bs)
                && Self::mi_dims(bs) == dims
                && !self.rd_td(fld!(ThreadData, mb.e_mbd.mi)).is_null()
            {
                self.cur = Block { r, c, bs };
            }
        }

        /// A libaom function has moved `td` to another block.
        #[inline]
        fn lose_block(&mut self) {
            (self.cur, self.attached, self.refs) = (NO_BLOCK, None, Refs::default());
            (self.pred_planes, self.intra_done, self.neighbors) = (0, 0, false);
        }

        /// The current mode info no longer is the one of the mode context.
        #[inline(always)]
        fn unload(&mut self) {
            self.intra_done = 0;
            if let Some(a) = &mut self.attached {
                a.loaded = false;
            }
        }

        /// The cell (`r`, `c`) of the mode info grid, and the mode info it points at.
        #[inline]
        fn grid_mi(&self, r: i32, c: i32) -> (*mut *mut MB_MODE_INFO, Option<&MB_MODE_INFO>) {
            assert!(self.holds_mi(r, c), "mode info of another superblock");
            let mp = self.rd_cpi(fld!(AV1_COMP, common.mi_params));
            let i = mi_grid_idx_safe(&mp, r, c);
            assert!((0..mp.mi_grid_size).contains(&i) && !mp.mi_grid_base.is_null());
            let cell = mp.mi_grid_base.wrapping_add(i as usize);
            // SAFETY: the cell lies inside the grid and belongs to the superblock of this value. It
            // is null or points to a valid mode info per `new`.
            (cell, unsafe { cell.read().as_ref() })
        }

        /// Block size in the cell (`r`, `c`) of the mode info grid.
        #[inline]
        fn grid_bsize(&self, r: i32, c: i32) -> BLOCK_SIZE {
            self.grid_mi(r, c).1.expect("mode info").bsize
        }

        /// `get_partition` of libaom, for blocks of this superblock.
        #[inline]
        fn partition_at(&self, r: i32, c: i32, bs: BLOCK_SIZE) -> PARTITION_TYPE {
            if r >= self.cfg.mi_rows || c >= self.cfg.mi_cols {
                return PARTITION_INVALID as PARTITION_TYPE;
            }
            let (w, h) = Self::mi_dims(bs);
            let ext =
                bs > BLOCK_8X8 && r + w / 2 < self.cfg.mi_rows && c + h / 2 < self.cfg.mi_cols;
            classify_partition(
                bs,
                self.grid_bsize(r, c),
                ext,
                || self.grid_bsize(r, c + w / 2),
                || self.grid_bsize(r + h / 2, c),
            )
        }

        #[inline(always)]
        fn mi_dims(bs: BLOCK_SIZE) -> (i32, i32) {
            (
                i32::from(mi_size_wide[bs as usize]),
                i32::from(mi_size_high[bs as usize]),
            )
        }

        /// Whether `td` points at a block of size `bs`.
        #[inline(always)]
        fn is_current(&self, bs: BLOCK_SIZE) -> bool {
            bs < BLOCK_SIZES_ALL && self.cur.bs == bs
        }

        /// Whether what hangs over the frame of a block of size `bs` at (`r`, `c`) fits the border.
        /// Predictions are written for the whole block.
        #[inline(always)]
        fn fits_border(&self, r: i32, c: i32, bs: BLOCK_SIZE) -> bool {
            let (w, h) = Self::mi_dims(bs);
            let border = self.rd_cpi(fld!(AV1_COMP, oxcf.border_in_pixels)) / MI_SIZE;
            r + h - self.cfg.mi_rows <= border && c + w - self.cfg.mi_cols <= border
        }

        /// Whether reference `rf` exists in the size of the frame, or has a scaled copy of that size.
        fn has_reference(&self, rf: i32) -> bool {
            let i = match usize::try_from(rf - 1) {
                Ok(i) if i < INTER_REFS_PER_FRAME as usize => i,
                _ => return false,
            };
            let maps = self.rd_cpi(fld!(AV1_COMP, common.remapped_ref_idx));
            let refs = self.rd_cpi(fld!(AV1_COMP, common.ref_frame_map));
            let scaled = self.rd_cpi(fld!(AV1_COMP, scaled_ref_buf).nth(i));
            let found = usize::try_from(maps[i])
                .ok()
                .and_then(|m| refs.get(m).copied());
            // SAFETY: every used reference is null or a live buffer per `new`.
            let size = |b: *mut RefCntBuffer| unsafe {
                b.as_ref().map(|b| {
                    (
                        b.buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                        b.buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                    )
                })
            };
            found
                .and_then(size)
                .is_some_and(|own| size(scaled).unwrap_or(own) == (self.cfg.width, self.cfg.height))
        }

        /// Whether the blocks of this superblock that libaom looks at from the current one have mode
        /// info: up to six units above and to the left, and the one above to the right if it comes
        /// earlier in coding order.
        fn has_neighbors(&mut self) -> bool {
            const REACH: i32 = 6;
            if self.neighbors {
                return true;
            }
            let Block { r, c, bs } = self.cur;
            if bs >= BLOCK_SIZES_ALL {
                return false;
            }
            let (w, h) = Self::mi_dims(bs);
            let (top, left) = self.sb;
            let (end_r, end_c) = (top + self.sb_rows as i32, left + self.sb_cols as i32);
            let coded = |y: i32, from: i32, to: i32| {
                (from.max(left)..to.min(end_c)).all(|x| self.grid_mi(y, x).1.is_some())
            };
            // Of two positions in a superblock, the one that is smaller in the highest bit where the
            // two differ comes first; rows count more than columns.
            let first = |a: (i32, i32), b: (i32, i32)| {
                let (y, x) = (a.0 ^ b.0, a.1 ^ b.1);
                if x > y && x & !y > y {
                    a.1 < b.1
                } else {
                    a.0 < b.0
                }
            };
            let above_right = (r - 1, c + w);
            let all = ((r - REACH).max(top)..r).all(|y| coded(y, c - REACH, c + w))
                && (r..(r + h).min(end_r)).all(|y| coded(y, c - REACH, c))
                && (r == top
                    || c + w >= end_c
                    || !first(above_right, (r, c))
                    || coded(r - 1, c + w, c + w + 1));
            self.neighbors = all;
            all
        }

        /// Whether the mode info of the current block still gives the size `bs`. Safe code can write
        /// that field at any time, and libaom takes the size from it.
        #[inline(always)]
        fn has_size(&self, bs: BLOCK_SIZE) -> bool {
            let (cell, mi) = self.grid_mi(self.cur.r, self.cur.c);
            cell == self.rd_td(fld!(ThreadData, mb.e_mbd.mi)) && mi.is_some_and(|m| m.bsize == bs)
        }

        /// Whether the current block of size `bs` can be encoded: its modes come from the context
        /// whose buffers are in use, and an intra transform is not larger than the block. For inter
        /// blocks the encoder derives the transform from the block size.
        #[inline(always)]
        fn is_loaded(&self, bs: BLOCK_SIZE) -> bool {
            self.attached.is_some_and(|a| a.bsize == bs && a.loaded) && self.has_size(bs)
        }

        /// Whether the mode context `p` has buffers for a block of size `bs`.
        #[inline]
        fn fits_pmc(&mut self, p: Pmc, bs: BLOCK_SIZE) -> bool {
            bs < BLOCK_SIZES_ALL && {
                let (w, h) = Self::mi_dims(bs);
                self.with_pmc(p, |c| c.num_4x4_blk) >= w * h
            }
        }

        /// Position of the current block of `td`.
        #[inline(always)]
        fn position(&self) -> (i32, i32) {
            (
                self.rd_td(fld!(ThreadData, mb.e_mbd.mi_row)),
                self.rd_td(fld!(ThreadData, mb.e_mbd.mi_col)),
            )
        }

        /// Whether a source block of size `bs`, `x` by `y` pixels into the current one, is readable.
        #[inline(always)]
        fn holds_source(&self, y: i32, x: i32, bs: BLOCK_SIZE) -> bool {
            bs < BLOCK_SIZES_ALL && {
                let src = fld!(ThreadData, mb.plane)
                    .nth(0)
                    .dot(fld!(macroblock_plane, src));
                let (w, h) = (block_size_wide[bs as usize], block_size_high[bs as usize]);
                let size = (i32::from(w), i32::from(h));
                self.source.holds(&self.rd_td(src), (y, x), size)
            }
        }

        #[inline]
        pub(super) fn pc_is_root(&mut self, n: PcNode) -> bool {
            self.pc_ptr(n) == self.rd_td(fld!(ThreadData, pc_root))
        }
        #[inline]
        pub(super) fn pc_free_root(&mut self, n: PcNode, np: i32, st: PARTITION_SEARCH_TYPE) {
            assert!(n == PC_ROOT, "only the root can be freed");
            self.raw_tree_op(TreeOp::Free(n, np, false, st));
            self.pc_root = ::core::ptr::null_mut();
            self.wr_td(fld!(ThreadData, pc_root), ::core::ptr::null_mut());
        }
        #[inline]
        pub(super) fn pc_free_children(&mut self, n: PcNode, np: i32, st: PARTITION_SEARCH_TYPE) {
            self.raw_tree_op(TreeOp::Free(n, np, true, st));
        }
        #[inline]
        pub(super) fn attach_ctx_plane_buffers_ext(&mut self, p: Pmc, bs: BLOCK_SIZE, np: usize) {
            assert!(
                np as i32 == self.cfg.num_planes && self.fits_pmc(p, bs),
                "mode context too small"
            );
            let tmap = self
                .td
                .at(fld!(ThreadData, mb.txfm_search_info.tx_type_map_))
                .elem(0);
            self.wr_td(fld!(ThreadData, mb.e_mbd.tx_type_map), tmap);
            self.wr_td(
                fld!(ThreadData, mb.e_mbd.tx_type_map_stride),
                i32::from(mi_size_wide[bs as usize]),
            );
            self.attached = Some(Attached {
                pmc: p,
                bsize: bs,
                loaded: false,
                intra: None,
            });
            self.intra_done = 0;
            let (co, qc, dq, eo, ec, cm0, cm1) = self.with_pmc(p, |d| {
                (
                    d.coeff,
                    d.qcoeff,
                    d.dqcoeff,
                    d.eobs,
                    d.txb_entropy_ctx,
                    d.color_index_map[0],
                    d.color_index_map[1],
                )
            });
            let planes = fld!(ThreadData, mb.plane);
            for i in 0..np {
                let p = planes.nth(i);
                self.wr_td(p.dot(fld!(macroblock_plane, coeff)), co[i]);
                self.wr_td(p.dot(fld!(macroblock_plane, qcoeff)), qc[i]);
                self.wr_td(p.dot(fld!(macroblock_plane, dqcoeff)), dq[i]);
                self.wr_td(p.dot(fld!(macroblock_plane, eobs)), eo[i]);
                self.wr_td(p.dot(fld!(macroblock_plane, txb_entropy_ctx)), ec[i]);
            }
            for (i, map) in [cm0, cm1].into_iter().enumerate() {
                let p = fld!(ThreadData, mb.e_mbd.plane).nth(i);
                self.wr_td(p.dot(fld!(macroblockd_plane, color_index_map)), map);
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn query_ext(&mut self, k: u8, a: i32, b: i32, bs: BLOCK_SIZE) -> i32 {
            self.raw_misc_ext(4, k, 0, a, b, 0, 0, 0, 0, 0, bs, NO_MIB, 0, 0, None, None)
        }
        #[inline]
        pub(super) fn tp_addr(&mut self) -> usize {
            assert!(!self.tp.is_null());
            // SAFETY: a non-null `self.tp` is a readable `*mut TokenExtra` slot per `new`.
            unsafe { self.tp.read() as usize }
        }
        #[inline]
        pub(super) fn read_part_cost(&mut self, state: &PartitionSearchState, p: u32) -> i32 {
            if state.partition_cost.is_null() {
                state.tmp_partition_cost[p as usize]
            } else {
                let table = self.td.at(fld!(ThreadData, mb.mode_costs.partition_cost));
                let row = table.elem(usize::try_from(state.pl_ctx_idx).expect("partition context"));
                assert!(::core::ptr::eq(state.partition_cost, row.elem(0)));
                // SAFETY: the element lies inside the cost table of `td` (checked by `elem`).
                unsafe { row.elem(p as usize).read() }
            }
        }
        #[inline]
        pub(super) fn partition_plane_context_ext(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
        ) -> i32 {
            self.query_ext(1, r, c, bs)
        }
        #[inline]
        pub(super) fn get_partition_ext(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
        ) -> PARTITION_TYPE {
            assert!(bs < BLOCK_SIZES_ALL && self.superblock(r, c) == self.sb);
            self.partition_at(r, c, bs)
        }
        #[inline]
        pub(super) fn active_edge_ext(&mut self, is_h: bool, pos: i32, step: i32) -> bool {
            self.query_ext(3, pos, step, u8::from(is_h)) != 0
        }
        #[inline]
        pub(super) fn is_leaf_split_partition_ext(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
        ) -> bool {
            assert!((BLOCK_8X8..BLOCK_SIZES_ALL).contains(&bs) && self.superblock(r, c) == self.sb);
            let hbs = i32::from(mi_size_wide[bs as usize]) / 2;
            let sub = get_partition_subsize(bs, PARTITION_SPLIT as PARTITION_TYPE);
            sub < BLOCK_SIZES_ALL
                && (0..4).all(|i| {
                    let (r, c) = (r + (i >> 1) * hbs, c + (i & 1) * hbs);
                    r < self.cfg.mi_rows
                        && c < self.cfg.mi_cols
                        && (u32::from(self.partition_at(r, c, sub)) == PARTITION_NONE
                            || sub == BLOCK_8X8)
                })
        }
        #[inline]
        pub(super) fn is_whole_blk_in_frame_ext(&mut self, bp: &PartitionBlkParams) -> bool {
            bp.mi_row + i32::from(mi_size_high[bp.bsize as usize]) <= self.cfg.mi_rows
                && bp.mi_col + i32::from(mi_size_wide[bp.bsize as usize]) <= self.cfg.mi_cols
        }
        #[inline]
        pub(super) fn get_model_rd_flag_ext(&mut self, bs: BLOCK_SIZE) -> bool {
            self.query_ext(6, 0, 0, bs) != 0
        }
        #[inline]
        pub(super) fn is_rect_tx_allowed_cur(&mut self) -> bool {
            let (bs, seg) = self.with_mi_cur(|m, _| (m.bsize, m.segment_id() as usize));
            let ll = self.rd_td(fld!(ThreadData, mb.e_mbd.lossless).nth(seg));
            crate::av1::encoder::block::is_rect_tx_allowed_bsize(bs) != 0 && ll == 0
        }
        #[inline]
        pub(super) fn motion_mode_allowed_cur(&mut self, aw: i32) -> MOTION_MODE {
            self.query_ext(8, aw, 0, BLOCK_4X4) as MOTION_MODE
        }
        #[inline]
        pub(super) fn stats_ref_mv_count(&mut self) -> (usize, i32) {
            let rft = self.query_ext(9, 0, 0, BLOCK_4X4);
            let cnt = self.query_ext(10, rft, 0, BLOCK_4X4);
            (rft as usize, cnt)
        }
        #[inline]
        pub(super) fn read_sb_cdef_strength(&mut self, r: i32, c: i32) -> i8 {
            self.query_ext(11, r, c, BLOCK_4X4) as i8
        }
        #[inline]
        pub(super) fn log_block_var_ext(&mut self, bs: BLOCK_SIZE) -> i32 {
            self.query_ext(12, 0, 0, bs)
        }
        #[inline]
        pub(super) fn compute_set_rdmult(&mut self, s: i32) -> i32 {
            self.query_ext(13, s, 0, BLOCK_4X4)
        }
        #[inline]
        pub(super) fn cyclic_refresh_rdmult(&mut self) -> i32 {
            self.query_ext(14, 0, 0, BLOCK_4X4)
        }
        #[inline]
        pub(super) fn get_cb_rdmult_ext(&mut self, bs: BLOCK_SIZE, r: i32, c: i32) -> i32 {
            self.query_ext(15, r, c, bs)
        }
        #[inline]
        pub(super) fn perpixel_variance_y(&mut self, bs: BLOCK_SIZE) -> u32 {
            self.query_ext(16, 0, 0, bs) as u32
        }

        /// Checks the arguments of command `k` that become addresses, lengths or table indices, and
        /// the pointers the command reads.
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn check_cmd(
            &mut self,
            k: u8,
            a: i32,
            b: i32,
            c: i32,
            bs: BLOCK_SIZE,
            pt: PARTITION_TYPE,
            p: Option<Pmc>,
        ) -> bool {
            let planes = 1..=self.cfg.num_planes;
            let dry = |v: i32| (0..=DRY_RUN_COSTCOEFFS as i32).contains(&v);
            let has_mi = !self.rd_td(fld!(ThreadData, mb.e_mbd.mi)).is_null();
            let has_ctx = !self.rd_td(fld!(ThreadData, mb.e_mbd.tile_ctx)).is_null();
            match k {
                0 | 1 => self.holds_block(a, b, bs),
                2 => {
                    (0..self.ctx_rows).contains(&a) && a == self.cfg.tile_row && self.holds_mi(b, c)
                }
                3 => {
                    bs < BLOCK_SIZES_ALL
                        && self.holds_mi(a, b)
                        && planes.contains(&c)
                        && !self.rd_cpi(fld!(AV1_COMP, source)).is_null()
                }
                5 => {
                    let sync = self.tile_data.at(fld!(TileDataEnc, row_mt_sync));
                    // SAFETY: `tile_data` is valid per `new`; `rows` is a plain integer that does
                    // not change while the tile is encoded.
                    let rows = unsafe { sync.at(fld!(AV1EncRowMultiThreadSync, rows)).read() };
                    let row_mt = self.rd_cpi(fld!(AV1_COMP, mt_info.row_mt_enabled));
                    a >= 0 && (!row_mt || a <= rows)
                }
                6 => {
                    u32::from(pt) < EXT_PARTITION_TYPES
                        && self.at_block(a, b, bs)
                        && c < i32::from(BLOCK_SIZES_ALL)
                        && c == i32::from(get_partition_subsize(bs, pt))
                }
                7 => has_mi && !self.rd_td(fld!(ThreadData, mb.mbmi_ext_frame)).is_null(),
                8 => {
                    self.is_at(a, b, bs)
                        && dry(c)
                        && !self.rd_cpi(fld!(AV1_COMP, cyclic_refresh)).is_null()
                }
                9 => {
                    let f = self.rd_cpi(fld!(AV1_COMP, ssim_rdmult_scaling_factors));
                    self.at_block(a, b, bs) && !f.is_null()
                }
                11 => self.at_block(a, b, bs) && has_mi,
                12 => self.at_block(a, b, bs) && c == self.cfg.mib_size && p.is_some(),
                13 => self.holds_mi(a, b) && p.is_some(),
                14 => {
                    dry(c)
                        && self.is_at(a, b, bs)
                        && p.is_some_and(|p| {
                            let (own, units) = self.with_pmc(p, |m| (m.mic.bsize, m.num_4x4_blk));
                            let (w, h) = Self::mi_dims(bs);
                            own == bs && units >= w * h
                        })
                }
                15 => {
                    has_mi
                        && has_ctx
                        && !self.rd_td(fld!(ThreadData, counts)).is_null()
                        && self.with_mi_cur(|m, _| {
                            m.mode < INTRA_MODES as PREDICTION_MODE
                                && u32::from(m.uv_mode) < UV_INTRA_MODES
                        })
                }
                16 | 19 => has_mi && has_ctx && !self.rd_td(fld!(ThreadData, counts)).is_null(),
                17 => has_mi && has_ctx && (0..=1).contains(&a) && (-1..=1).contains(&b),
                18 => self.with_mi_cur(|m, _| m.ref_frame.iter().all(|r| (-1..=7).contains(r))),
                20 => {
                    let tr = self.rd_td(fld!(ThreadData, mb.e_mbd.tile.tile_row));
                    (0..self.ctx_rows).contains(&tr)
                        && tr == self.cfg.tile_row
                        && self.is_current(self.cur.bs)
                        && self.position() == (self.cur.r, self.cur.c)
                }
                21 => has_mi,
                _ => true,
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn cmd_ext(
            &mut self,
            k: u8,
            a: i32,
            b: i32,
            c: i32,
            bs: BLOCK_SIZE,
            pt: PARTITION_TYPE,
            p: Option<Pmc>,
        ) {
            if k == 10 {
                self.wr_td(
                    fld!(ThreadData, mb.errorperbit),
                    crate::av1::encoder::rd::core_impl::error_per_bit(a),
                );
                return;
            }
            assert!(
                self.check_cmd(k, a, b, c, bs, pt, p),
                "argument out of range"
            );
            let rft_s = crate::av1::encoder::rdopt::ref_frame_type_safe;
            let (mut rft_cur, mut m0_mv, mut rf_pair) = (0usize, MV { row: 0, col: 0 }, [0i8; 2]);
            if matches!(k, 7 | 16 | 18 | 19) {
                (rft_cur, m0_mv, rf_pair) =
                    self.with_mi_cur(|m, mv0| (rft_s(m.ref_frame) as usize, mv0, m.ref_frame));
            }
            if k == 12 {
                rft_cur = self.with_pmc(p.unwrap(), |pm| rft_s(pm.mic.ref_frame) as usize);
            }
            let (cs, nnc) = (
                (a - NEAREST_NEARESTMV as i32) as u8 as i8,
                1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32,
            );
            let (cpi, td, tdata, cm, x, xd) = (
                self.cpi,
                self.td,
                self.tile_data,
                self.cm_ptr(),
                self.mb_ptr(),
                self.xd_ptr(),
            );
            let ti = tdata.at::<TileInfo>(fld!(TileDataEnc, tile_info));
            let sync = tdata.at::<AV1EncRowMultiThreadSync>(fld!(TileDataEnc, row_mt_sync));
            let de = DEFAULT_EVAL as MODE_EVAL_TYPE;
            let src_p = self.rd_cpi(fld!(AV1_COMP, source));
            let sync_f = self.rd_cpi(fld!(AV1_COMP, mt_info.enc_row_mt.sync_read_ptr));
            let counts = self.rd_td(fld!(ThreadData, counts));
            let fc = self.rd_td(fld!(ThreadData, mb.e_mbd.tile_ctx));
            let (ab_m, lf_m) = (
                self.rd_td(fld!(ThreadData, mb.e_mbd.above_mbmi)),
                self.rd_td(fld!(ThreadData, mb.e_mbd.left_mbmi)),
            );
            let mext_f = self.rd_td(fld!(ThreadData, mb.mbmi_ext_frame));
            let mext = x.at::<MB_MODE_INFO_EXT>(fld!(MACROBLOCK, mbmi_ext));
            let epb_p = x.at::<i32>(fld!(MACROBLOCK, errorperbit));
            let rdm_p = x.at::<i32>(fld!(MACROBLOCK, rdmult));
            let mi_slot = self.rd_td(fld!(ThreadData, mb.e_mbd.mi));
            let (tr_x, mr_x, mc_x) = if k >= 20 {
                (
                    self.rd_td(fld!(ThreadData, mb.e_mbd.tile.tile_row)),
                    self.rd_td(fld!(ThreadData, mb.e_mbd.mi_row)),
                    self.rd_td(fld!(ThreadData, mb.e_mbd.mi_col)),
                )
            } else {
                (0, 0, 0)
            };
            let pmc_p = p.map_or(::core::ptr::null_mut(), |p| self.pmc_ptr(p));
            let grid_p = if k == 13 {
                self.with_pmc(p.unwrap(), |pm| pm.mic.set_cdef_strength(c as i8));
                let mp = self.rd_cpi(fld!(AV1_COMP, common.mi_params));
                mp.mi_grid_base
                    .wrapping_offset(mi_grid_idx_safe(&mp, a, b) as isize)
            } else {
                ::core::ptr::null_mut()
            };
            let (f_sp, f_me, f_ep) = (
                av1_setup_src_planes,
                set_mode_eval_params,
                update_ext_partition_context,
            );
            let (f_cme, f_cr, f_ss) = (
                av1_copy_mbmi_ext_to_mbmi_ext_frame,
                av1_cyclic_reset_segment_skip,
                av1_set_ssim_rdmult,
            );
            let (f_cq, f_up, f_us) = (
                av1_caq_select_segment,
                av1_update_picked_ref_frames_mask,
                av1_update_state,
            );
            let (f_si, f_mv, f_cn) = (
                av1_sum_intra_stats,
                av1_update_mv_stats,
                av1_collect_neighbors_ref_counts,
            );
            let (f_im, f_mc, f_srp, f_rmv) = (
                av1_update_inter_mode_stats,
                av1_mode_context_analyzer,
                set_ref_ptrs,
                av1_get_ref_mv,
            );
            let mext_mc: *const i16 = mext.at(fld!(MB_MODE_INFO_EXT, mode_context)).elem(0);
            let ndvc_p: *mut nmv_context = fc.at(fld!(FRAME_CONTEXT, ndvc));
            let nmvc_p: *mut nmv_context = fc.at(fld!(FRAME_CONTEXT, nmvc));
            let sp_none = MV_SUBPEL_NONE as MvSubpelPrecision;
            let rmv_p: *const int_mv = mext
                .at(fld!(MB_MODE_INFO_EXT, ref_mv_stack))
                .elem(rft_cur)
                .elem(0)
                .at(fld!(CANDIDATE_MV, this_mv));
            let (atx_r, atx_c, ltx_p) = (
                self.rd_cpi(fld!(AV1_COMP, common.above_contexts.txfm))
                    .wrapping_offset((if k == 2 { a } else { tr_x }) as isize),
                (if k == 2 { c } else { mc_x }) as isize,
                self.td
                    .at(fld!(ThreadData, mb.e_mbd.left_txfm_context_buffer))
                    .elem(((if k == 2 { b } else { mr_x }) & MAX_MIB_MASK) as usize),
            );
            const SO_FNS: [unsafe extern "C-unwind" fn(
                *const AV1_COMP,
                *const TileInfo,
                *mut MACROBLOCK,
                i32,
                i32,
                BLOCK_SIZE,
            ); 2] = [av1_set_offsets_without_segment_id, av1_set_offsets];
            let (sync_fn, so_f) = (sync_f, SO_FNS[usize::from(k == 1)]);
            let (sp_b, pm_a, me, nd, nm, r0, r1) = (
                b as MvSubpelPrecision,
                a as PREDICTION_MODE,
                mext,
                ndvc_p,
                nmvc_p,
                rf_pair[0],
                rf_pair[1],
            );
            let (rft_u, rft_i, ai, mut upd_m) = (rft_cur as u8, rft_cur as i32, a as usize, None);
            let (ar, ac, lp) = (atx_r, atx_c, ltx_p);
            let (wmp_p, tsp_p, f_stsm) = (
                cpi.at(fld!(AV1_COMP, winner_mode_params)),
                td.at(fld!(ThreadData, mb.txfm_search_params)),
                set_tx_size_search_method,
            );
            let k = if k == 19 && b != 0 { 22 } else { k };
            // SAFETY: `cpi`, `td` and `tdata` are valid per `new`, `pmc_p` is a live context where it is
            // used, and `check_cmd` has checked the arguments and the pointers each command reads.
            unsafe {
                match k {
                    0 | 1 => so_f(cpi, ti, x, a, b, bs),
                    3 => f_sp(x, src_p, a, b, c, bs),
                    4 => f_me(cpi, x, de),
                    5 => sync_fn.expect("non-null")(sync, a, b),
                    6 => f_ep(xd, a, b, c as BLOCK_SIZE, bs, pt),
                    7 => f_cme(mext_f, me, rft_u),
                    8 => f_cr(cpi, x, a, b, bs, c as RUN_TYPE),
                    9 => f_ss(cpi, epb_p, bs, a, b, rdm_p),
                    11 => f_cq(cpi, x, bs, a, b, c),
                    12 => f_up(x, rft_i, bs, c, a, b),
                    13 => {
                        let m = grid_p.read().as_mut().expect("mode info");
                        m.set_cdef_strength(c as i8);
                    }
                    14 => f_us(cpi, td, pmc_p, a, b, bs, c as RUN_TYPE),
                    15 => f_si(cm, counts, xd, mi_slot.read(), ab_m, lf_m, a),
                    16 => f_mv(&m0_mv, &(*rmv_p).as_mv, nd, sp_none),
                    17 => f_mv(&(**mi_slot).mv[ai].as_mv, &f_rmv(x, a).as_mv, nm, sp_b),
                    18 => f_srp(cm, xd, r0, r1),
                    19 => f_im(fc, counts, pm_a, f_mc(mext_mc, rf_pair.as_ptr())),
                    21 => f_cn(xd),
                    22 => upd_m = Some(f_mc(mext_mc, rf_pair.as_ptr())),
                    23 => f_stsm(cm, wmp_p, tsp_p, a, 1),
                    _ => {
                        ((*xd).above_txfm_context, (*xd).left_txfm_context) = ((*ar).offset(ac), lp)
                    }
                }
            }
            match k {
                0 | 1 => {
                    // The planes and buffers of the previous block are out of date.
                    self.lose_block();
                    (self.cur, self.last_pred) = (Block { r: a, c: b, bs }, None);
                    self.txfm_at = (a, b);
                }
                2 => self.txfm_at = (b, c),
                // The source planes belong to another block now.
                3 if !self.is_at(a, b, bs) => self.lose_block(),
                14 => {
                    (self.refs, self.pred_planes, self.intra_done) = (Refs::default(), 0, 0);
                    let (w, h) = Self::mi_dims(bs);
                    let (fits, intra) = self.with_mi_cur(|m, _| {
                        let (tx, uv) = (usize::from(m.tx_size), u32::from(m.uv_mode));
                        let fits = mbmi_is_inter(m)
                            || tx_size_wide_unit[tx] <= w && tx_size_high_unit[tx] <= h;
                        let valid = u32::from(m.mode) < INTRA_MODES && uv <= UV_CFL_PRED;
                        (fits && m.bsize == bs, valid.then_some(uv == UV_CFL_PRED))
                    });
                    self.attached = p.map(|pmc| Attached {
                        pmc,
                        bsize: bs,
                        loaded: fits,
                        intra,
                    });
                }
                18 => {
                    self.refs = Refs {
                        scales: true,
                        planes: [0; 2],
                    }
                }
                20 => self.txfm_at = self.position(),
                _ => {}
            }
            if let Some(mc) = upd_m {
                self.with_tile_ctx(|fc| {
                    update_cdf_slice(
                        &mut fc.inter_compound_mode_cdf[mc as usize],
                        cs,
                        nnc as usize,
                    );
                });
            }
        }
        #[inline]
        pub(super) fn set_offsets_ext(&mut self, r: i32, c: i32, bs: BLOCK_SIZE, with_seg: bool) {
            self.cmd_ext(u8::from(with_seg), r, c, 0, bs, 0, None);
        }
        #[inline]
        pub(super) fn set_txfm_context_ptrs_ext(&mut self, tr: i32, r: i32, c: i32) {
            self.cmd_ext(2, tr, r, c, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn setup_src_planes_ext(&mut self, r: i32, c: i32, np: i32, bs: BLOCK_SIZE) {
            self.cmd_ext(3, r, c, np, bs, 0, None);
        }
        #[inline]
        pub(super) fn set_mode_eval_default(&mut self) {
            self.cmd_ext(4, 0, 0, 0, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn sync_read_top_right(&mut self, sr: i32, sc: i32) {
            self.cmd_ext(5, sr, sc, 0, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn update_ext_partition_context_ext(
            &mut self,
            r: i32,
            c: i32,
            sub: BLOCK_SIZE,
            bs: BLOCK_SIZE,
            p: PARTITION_TYPE,
        ) {
            self.cmd_ext(6, r, c, i32::from(sub), bs, p, None);
        }
        #[inline]
        pub(super) fn copy_mbmi_ext_to_frame(&mut self) {
            self.cmd_ext(7, 0, 0, 0, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn cyclic_reset_segment_skip_ext(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            dry: RUN_TYPE,
        ) {
            self.cmd_ext(8, r, c, i32::from(dry), bs, 0, None);
        }
        #[inline]
        pub(super) fn set_ssim_rdmult_ext(&mut self, bs: BLOCK_SIZE, r: i32, c: i32) {
            self.cmd_ext(9, r, c, 0, bs, 0, None);
        }
        #[inline]
        pub(super) fn set_error_per_bit_ext(&mut self, rm: i32) {
            self.cmd_ext(10, rm, 0, 0, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn caq_select_segment_ext(&mut self, bs: BLOCK_SIZE, r: i32, c: i32, rt: i32) {
            self.cmd_ext(11, r, c, rt, bs, 0, None);
        }
        #[inline]
        pub(super) fn update_picked_ref_frames_mask_ext(
            &mut self,
            p: Pmc,
            bs: BLOCK_SIZE,
            mib: i32,
            r: i32,
            c: i32,
        ) {
            self.cmd_ext(12, r, c, mib, bs, 0, Some(p));
        }
        #[inline]
        pub(super) fn set_sb_cdef_strength(&mut self, r: i32, c: i32, p: Pmc, s: i8) {
            self.cmd_ext(13, r, c, i32::from(s), BLOCK_4X4, 0, Some(p));
        }
        #[inline]
        pub(super) fn update_state_ext(
            &mut self,
            p: Pmc,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            dry: RUN_TYPE,
        ) {
            self.cmd_ext(14, r, c, i32::from(dry), bs, 0, Some(p));
        }
        #[inline]
        pub(super) fn stats_sum_intra(&mut self, io: bool) {
            self.cmd_ext(15, i32::from(io), 0, 0, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn stats_update_mv(&mut self, r: i32, hp: MvSubpelPrecision) {
            self.cmd_ext(17, r, hp as i32, 0, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn set_ref_ptrs_cur(&mut self, cn: bool) {
            if cn {
                self.cmd_ext(21, 0, 0, 0, BLOCK_4X4, 0, None);
            }
            self.cmd_ext(18, 0, 0, 0, BLOCK_4X4, 0, None);
        }
        #[inline]
        pub(super) fn stats_update_inter_mode(&mut self, mode: PREDICTION_MODE, is_comp: bool) {
            self.cmd_ext(
                19,
                i32::from(mode),
                i32::from(is_comp),
                0,
                BLOCK_4X4,
                0,
                None,
            );
        }

        #[inline]
        fn cdf_ext(&mut self, k: u8, idx: usize, a: i32, sym: i8, ns: i32) {
            self.raw_misc_ext(
                0, k, idx, a, 0, 0, sym, ns, 0, 0, BLOCK_4X4, NO_MIB, 0, 0, None, None,
            );
        }

        /// Like [`Self::check_cmd`], for `raw_misc_ext`.
        #[cfg_attr(not(debug_assertions), inline(always))]
        #[allow(clippy::too_many_arguments)]
        fn check_misc(
            &mut self,
            grp: u8,
            k: u8,
            idx: usize,
            a: i32,
            b: i32,
            c: i32,
            ns: i32,
            tx: TX_SIZE,
            pt: TX_SIZE,
            bs: BLOCK_SIZE,
            m: MibPtr,
            dry: RUN_TYPE,
            cdf: u8,
        ) -> bool {
            let planes = self.cfg.num_planes;
            let is_tx = |t: TX_SIZE| u32::from(t) < TX_SIZES_ALL;
            let has_mi = !self.rd_td(fld!(ThreadData, mb.e_mbd.mi)).is_null();
            // Contexts `row` and `col` units into the current block, and not past its end.
            let holds_ctx = |s: &Self, row: i32, col: i32, w: i32, h: i32| {
                s.is_current(s.cur.bs) && s.txfm_at == (s.cur.r, s.cur.c) && {
                    let (bw, bh) = Self::mi_dims(s.cur.bs);
                    row >= 0
                        && col >= 0
                        && (0..=bw).contains(&col.saturating_add(w))
                        && (0..=bh).contains(&row.saturating_add(h))
                }
            };
            match (grp, k) {
                // Symbol statistics.
                (0, 2 | 5..=10 | 13 | 14) => true,
                (0, 16) => idx < REF_TYPES && (0..=2).contains(&a),
                (0, 17) => has_mi && (0..=1).contains(&a),
                (0, 4 | 18..) => has_mi && ns == 2,
                (0, _) => has_mi,
                // Transform partition contexts of the current block.
                (1, 2) => has_mi && is_tx(tx) && holds_ctx(self, a, b, 1, 1),
                (1, 3) => {
                    has_mi && is_tx(tx) && is_tx(pt) && {
                        let (w, h) = (
                            tx_size_wide_unit[pt as usize],
                            tx_size_high_unit[pt as usize],
                        );
                        holds_ctx(self, a, b, w, h)
                    }
                }
                // `a` rows and `b` columns of the block that lie inside the frame.
                (1, 4) => {
                    is_tx(tx) && self.is_current(self.cur.bs) && {
                        let (w, h) = Self::mi_dims(self.cur.bs);
                        (0..=h.min(self.cfg.mi_rows - self.cur.r)).contains(&a)
                            && (0..=w.min(self.cfg.mi_cols - self.cur.c)).contains(&b)
                    }
                }
                (1, 5) => is_tx(tx) && holds_ctx(self, 0, 0, a, b),
                (1, 6) => has_mi,
                (1, 7) => {
                    is_tx(tx)
                        && self.is_current(bs)
                        && block_size_wide[bs as usize] <= 32
                        && block_size_high[bs as usize] <= 32
                }
                // Direct merge.
                (2, 0) => {
                    self.is_current(bs)
                        && self.with_mib_at(m, 0, |m, _, _, _| (1..=7).contains(&m.ref_frame[0]))
                }
                (2, 1) => (1..=7).contains(&a) && !m.0.is_null(),
                (2, 3) => self.is_current(bs) && (1..=planes).contains(&b),
                (2, 6) => has_mi,
                (2, _) => !m.0.is_null(),
                // Encoding of the current block.
                (3, 0) => has_mi,
                (3, 1) => {
                    (0..planes).contains(&a)
                        && self.is_loaded(bs)
                        && self.has_neighbors()
                        && self.attached.and_then(|a| a.intra).is_some_and(|cfl| {
                            // Chroma from luma needs the luma of this block.
                            a == 0
                                || !cfl
                                || self.intra_done & 1 != 0
                                    && self.rd_td(fld!(ThreadData, mb.e_mbd.cfl.store_y)) != 0
                        })
                }
                (3, 2 | 3) => {
                    let (w, h) = Self::mi_dims(bs.min(BLOCK_SIZES_ALL - 1));
                    let area = (w * h) as usize * 16 * size_of::<TokenExtra>();
                    (0..planes.min(2)).contains(&a)
                        && self.is_loaded(bs)
                        && bs >= BLOCK_8X8
                        && w <= 16
                        && h <= 16
                        && !self
                            .rd_td(
                                fld!(ThreadData, mb.e_mbd.plane)
                                    .nth(a as usize)
                                    .dot(fld!(macroblockd_plane, color_index_map)),
                            )
                            .is_null()
                        && self.with_mi_cur(|m, _| {
                            (2..=8).contains(&m.palette_mode_info.palette_size[a as usize])
                        })
                        && (k == 3
                            || !self.tp.is_null()
                                && self.tp_addr().saturating_add(area) <= self.tokens_end)
                }
                (3, 4) => {
                    u32::from(dry) <= DRY_RUN_COSTCOEFFS
                        && self.is_loaded(bs)
                        && (dry != 0 || self.holds_coeffs(bs))
                        // The stored end-of-block positions must be those of this block.
                        && self.intra_done == (1 << planes) - 1
                }
                (3, 7) => {
                    u32::from(dry) <= DRY_RUN_COSTCOEFFS
                        && self.is_loaded(bs)
                        && (dry != 0 || self.holds_coeffs(bs))
                }
                (3, 5) => {
                    let refs =
                        |m: &mut MB_MODE_INFO, _| m.ref_frame.iter().all(|r| (-1..=7).contains(r));
                    (0..=1).contains(&a)
                        && self.is_at(b, c, self.cur.bs)
                        && (1..=planes).contains(&i32::from(cdf))
                        && self.refs.scales
                        && self.with_mi_cur(refs)
                }
                (3, 6) => {
                    let (second, warp) = self.with_mi_cur(|m, _| {
                        let warp = crate::av1::encoder::rdopt::warp_in_range(m);
                        (mbmi_has_second_ref(m), warp)
                    });
                    self.is_at(a, b, bs)
                        && self.has_size(bs)
                        && self.fits_border(a, b, bs)
                        && self.has_neighbors()
                        && warp
                        && c >= 0
                        && (1..=planes).contains(&i32::from(cdf))
                        && self.refs.planes[0] >= i32::from(cdf)
                        && (!second || self.refs.planes[1] >= i32::from(cdf))
                }
                (3, 9) => self.is_current(bs) && self.refs.scales && self.has_neighbors(),
                (3, 8) => has_mi,
                // Queries.
                // Blocks past the frame edge have contexts too, and no partition.
                (4, 1) => {
                    bs < BLOCK_SIZES_ALL && self.superblock(a, b) == self.sb && b < self.ctx_cols
                }
                (4, 15) => self.at_block(a, b, bs),
                (4, 11) => self.holds_mi(a, b),
                (4, 6) => self.is_current(bs),
                (4, 8) => has_mi && self.refs.scales,
                (4, 9 | 17) => has_mi,
                (4, 10) => (0..REF_TYPES as i32).contains(&a),
                (4, 12 | 16) => self.holds_source(0, 0, bs),
                (4, 13) => (-1..MAX_SEGMENTS).contains(&a),
                (4, 14) => !self.rd_cpi(fld!(AV1_COMP, cyclic_refresh)).is_null(),
                (4, _) => true,
                // Variance and SAD of source blocks.
                (5, 0) => (1..=planes).contains(&a) && self.is_current(bs),
                // The planes of the block are checked where they are read.
                (5, 1) => (0..planes).contains(&a) && bs < BLOCK_SIZES_ALL,
                (5, 2) => (1..=planes).contains(&c) && self.holds_mi(a, b),
                (5, 3) => {
                    let (y, x) = (a.saturating_mul(4), b.saturating_mul(4));
                    let dst = fld!(ThreadData, mb.e_mbd.plane)
                        .nth(0)
                        .dot(fld!(macroblockd_plane, dst));
                    self.holds_source(y, x, bs) && {
                        let (w, h) = (block_size_wide[bs as usize], block_size_high[bs as usize]);
                        let size = (i32::from(w), i32::from(h));
                        self.recon.holds(&self.rd_td(dst), (y, x), size)
                    }
                }
                (5, 4) => self.holds_source(a, b, BLOCK_4X4),
                (5, _) => {
                    self.at_block(a, b, bs) && self.fits_border(a, b, bs) && self.has_reference(c)
                }
                _ => false,
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        #[allow(clippy::too_many_arguments)]
        fn raw_misc_ext(
            &mut self,
            grp: u8,
            k: u8,
            idx: usize,
            a: i32,
            b: i32,
            c: i32,
            sym: i8,
            ns: i32,
            tx: TX_SIZE,
            pt: TX_SIZE,
            bs: BLOCK_SIZE,
            m: MibPtr,
            dry: RUN_TYPE,
            cdf: u8,
            rt: Option<&mut i32>,

            sms_opt: Option<SmsNode>,
        ) -> i32 {
            assert!(
                self.check_misc(grp, k, idx, a, b, c, ns, tx, pt, bs, m, dry, cdf),
                "argument out of range for operation {grp}.{k}"
            );
            if grp == 4 {
                if k == 9 {
                    return self.with_mi_cur(|m0, _| {
                        crate::av1::encoder::rdopt::ref_frame_type_safe(m0.ref_frame)
                    });
                }
                if k == 10 {
                    return i32::from(
                        self.rd_td(fld!(ThreadData, mb.mbmi_ext.ref_mv_count).nth(a as usize)),
                    );
                }
            }
            if grp == 0 {
                match k {
                    2 | 5..=10 | 13 | 14 => {
                        self.with_tile_ctx(|fc| {
                            let sl: &mut [aom_cdf_prob] = match k {
                                2 => &mut fc.intrabc_cdf,
                                5 => &mut fc.interintra_cdf[idx],
                                6 => &mut fc.interintra_mode_cdf[idx],
                                7 => &mut fc.wedge_interintra_cdf[idx],
                                8 => &mut fc.wedge_idx_cdf[idx],
                                9 => &mut fc.obmc_cdf[idx],
                                10 => &mut fc.motion_mode_cdf[idx],
                                13 => &mut fc.compound_type_cdf[idx],
                                _ => &mut fc.partition_cdf[idx],
                            };
                            update_cdf_slice(sl, sym, ns as usize);
                        });
                        return 0;
                    }
                    _ => {}
                }
            }
            if grp == 3 && k == 0 && a == 0 {
                self.wr_td(fld!(ThreadData, mb.e_mbd.cfl.store_y), 0);
                return 0;
            }
            if grp == 3 && k == 8 {
                self.cmd_ext(18, 0, 0, 0, BLOCK_4X4, 0, None);
                return 0;
            }
            let (cpi, td, cm, x, xd) = (
                self.cpi,
                self.td,
                self.cm_ptr(),
                self.mb_ptr(),
                self.xd_ptr(),
            );
            let wt_p = if grp == 0 && k == 16 {
                self.td
                    .at(fld!(ThreadData, mb.mbmi_ext.weight))
                    .elem(idx)
                    .elem(0)
                    .cast_const()
            } else {
                ::core::ptr::null()
            };
            let xd_i: usize = match k {
                0 => 0,
                1 => 1,
                3 => 2,
                11 => 3,
                _ => 4,
            };
            let ref_i: usize = if k == 4 {
                0
            } else {
                (k as usize).saturating_sub(17)
            };
            let (xd_f, ref_f, n_sl) = (
                if grp == 4 {
                    av1_is_interp_needed as unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> i32
                } else {
                    XD_CTX_FNS[xd_i]
                },
                REF_CDF_FNS[ref_i.min(REF_CDF_FNS.len() - 1)],
                (ns.max(0) as usize) + 1,
            );
            let (ab, lf) = if grp == 1 && matches!(k, 2 | 3) {
                (
                    self.rd_td(fld!(ThreadData, mb.e_mbd.above_txfm_context))
                        .wrapping_offset(b as isize),
                    self.rd_td(fld!(ThreadData, mb.e_mbd.left_txfm_context))
                        .wrapping_offset(a as isize),
                )
            } else {
                (::core::ptr::null_mut(), ::core::ptr::null_mut())
            };
            let mb = if grp == 1 && k == 2 {
                self.with_mi_cur(|m0, _| m0.bsize)
            } else {
                BLOCK_4X4
            };
            if grp == 1 && k == 3 {
                self.with_mi_cur(|m0, _| {
                    if c != 0 {
                        m0.inter_tx_size[av1_get_txb_size_index(m0.bsize, a, b) as usize] = tx;
                    }
                    m0.tx_size = tx;
                });
            }
            let (mi4, mis) = (
                self.rd_td(fld!(ThreadData, mb.e_mbd.mi)),
                self.cfg.mi_stride as usize,
            );
            const ZB: buf_2d = buf_2d {
                buf: ::core::ptr::null_mut(),
                buf0: ::core::ptr::null_mut(),
                width: 0,
                height: 0,
                stride: 0,
            };
            let mut fmv = [[int_mv {
                as_int: INVALID_MV as u32,
            }; 8]; 25];
            let (mut ymb, mut usr, mut pts, mut pir) =
                ([[ZB; 3]; 8], false, [0i32; 16], [0i32; 16]);
            let (fp, yp, pp, rp, nl) = (
                fmv.as_mut_ptr(),
                ymb.as_mut_ptr(),
                pts.as_mut_ptr(),
                pir.as_mut_ptr(),
                ::core::ptr::null::<BUFFER_SET>(),
            );
            let (rf, m0_mv) = if grp == 2 {
                self.with_mib_at(m, 0, |m0, mv0, _, _| (m0.ref_frame[0], mv0))
            } else {
                (0, MV { row: 0, col: 0 })
            };
            let sk0 = if grp == 2 && k == 0 {
                let cs = self.rd_td(fld!(ThreadData, mb.color_sensitivity_sb));
                self.wr_td(fld!(ThreadData, mb.color_sensitivity), cs);
                let pr = self.rd_td(fld!(ThreadData, mb.nonrd_prune_ref_frame_search));
                i32::from(pr > 2 && cs[0] != 2 && cs[1] != 2)
            } else {
                0
            };
            let (pm, ci, rt_p) = (
                PALETTE_MAP as COLOR_MAP_TYPE,
                i32::from(cdf),
                rt.map_or(::core::ptr::null_mut(), |r| r as *mut i32),
            );
            let opt_b = if grp == 3 && k == 1 {
                self.rd_cpi(fld!(AV1_COMP, optimize_seg_arr).nth(b as usize))
            } else {
                0
            };
            let counts = self.rd_td(fld!(ThreadData, counts));
            let (m_tx, m_rf, m_ibc) = if grp == 3 && matches!(k, 2 | 3 | 5) {
                self.with_mi_cur(|m0, _| (m0.tx_size, m0.ref_frame, mbmi_is_intrabc(m0)))
            } else {
                (0, [0; 2], false)
            };
            let (f_ci, f_drl, f_si) = (
                get_comp_index_context,
                av1_drl_ctx,
                av1_get_pred_context_switchable_interp,
            );
            let (f_tu, f_st, f_cfl, f_csb) = (
                txfm_partition_update,
                set_txfm_ctxs,
                is_cfl_allowed,
                cfl_store_block,
            );
            let (f_fp, f_sc, f_sf, f_re, f_fs) = (
                find_predictors,
                av1_is_scaled,
                get_ref_scale_factors,
                av1_reset_entropy_context,
                av1_findSamples,
            );
            let (f_ei, f_tc, f_cc, f_ui, f_rfb, f_sp) = (
                av1_encode_intra_block_plane,
                av1_tokenize_color_map,
                av1_cost_color_map,
                av1_update_intra_mb_txb_context,
                get_ref_frame_yv12_buf,
                av1_setup_pre_planes,
            );
            let (f_ip, f_ob, f_tk, f_scfl, f_esb) = (
                av1_enc_build_inter_predictor,
                av1_build_obmc_inter_predictors_sb,
                av1_tokenize_sb_vartx,
                store_cfl_required,
                av1_encode_sb,
            );
            const EDGE_FNS: [unsafe extern "C-unwind" fn(*const AV1_COMP, i32, i32) -> i32; 2] =
                [av1_active_v_edge, av1_active_h_edge];
            let src0 = x
                .at(fld!(MACROBLOCK, plane))
                .elem(0)
                .at(fld!(macroblock_plane, src));
            let cr = self.rd_cpi(fld!(AV1_COMP, cyclic_refresh));
            let gm = self.rd_td(fld!(ThreadData, mb.e_mbd.global_motion));
            let mi_p = if grp == 4 && matches!(k, 7 | 8) {
                self.rd_td(fld!(ThreadData, mb.e_mbd.mi))
            } else {
                ::core::ptr::null_mut()
            };
            let grid_p = if grp == 4 && k == 11 {
                let mp = self.rd_cpi(fld!(AV1_COMP, common.mi_params));
                mp.mi_grid_base
                    .wrapping_offset(mi_grid_idx_safe(&mp, a, b) as isize)
            } else {
                ::core::ptr::null_mut()
            };

            let ei = usize::from(bs != 0);
            let ppi = self.rd_cpi(fld!(AV1_COMP, ppi));
            let thresh = if grp == 5 && k == 0 {
                self.rd_cpi(fld!(AV1_COMP, zeromv_skip_thresh_exit_part).nth(bs as usize))
            } else {
                0
            };
            let (mut mse, mut sse, mut pv, mut ss, mut ps) = (0u32, 0u32, 0u32, ZB, ZB);
            let mut last_pred = [ZB; 3];
            let (yp_v, sp_v, pp_v, nl_v, lf_v) = (
                last_pred.as_mut_ptr(),
                &raw mut ss,
                &raw mut ps,
                ::core::ptr::null(),
                LAST_FRAME as MV_REFERENCE_FRAME,
            );
            let (pbs1, src1, pb1) = if grp == 5 && k == 1 {
                let (pl, pd) = (
                    fld!(ThreadData, mb.plane).nth(a as usize),
                    fld!(ThreadData, mb.e_mbd.plane).nth(a as usize),
                );
                let pb = if b != 0 {
                    self.last_pred.expect("last frame planes")[a as usize]
                } else {
                    assert!(a < self.pred_planes, "last frame planes");
                    self.rd_td(pd.dot(fld!(macroblockd_plane, pre)).nth(0))
                };
                let pbs = get_plane_block_size(
                    bs,
                    self.rd_td(pd.dot(fld!(macroblockd_plane, subsampling_x))),
                    self.rd_td(pd.dot(fld!(macroblockd_plane, subsampling_y))),
                ) as usize;
                let size = (
                    i32::from(block_size_wide[pbs]),
                    i32::from(block_size_high[pbs]),
                );
                let src = self.rd_td(pl.dot(fld!(macroblock_plane, src)));
                assert!(
                    self.source.holds(&src, (0, 0), size) && self.last.holds(&pb, (0, 0), size),
                    "block outside the source or the last frame"
                );
                (pbs, src, pb)
            } else {
                (0, ZB, ZB)
            };
            let (sn3, pn3) = if grp == 5 && k == 3 {
                (
                    self.rd_td(
                        fld!(ThreadData, mb.plane)
                            .nth(0)
                            .dot(fld!(macroblock_plane, src)),
                    ),
                    self.rd_td(
                        fld!(ThreadData, mb.e_mbd.plane)
                            .nth(0)
                            .dot(fld!(macroblockd_plane, dst)),
                    ),
                )
            } else {
                (ZB, ZB)
            };
            let (off4, st4) = if grp == 5 && k == 4 {
                let s = self.rd_td(
                    fld!(ThreadData, mb.plane)
                        .nth(0)
                        .dot(fld!(macroblock_plane, src)),
                );
                (
                    s.buf
                        .wrapping_offset(a as isize * s.stride as isize + b as isize),
                    s.stride,
                )
            } else {
                (::core::ptr::null_mut(), 0)
            };
            let mv5 = if grp == 5 && k >= 5 {
                self.with_sms(sms_opt.unwrap(), |s| s.start_mvs[c as usize])
            } else {
                FULLPEL_MV { row: 0, col: 0 }
            };
            let (f_pp, f_mr, f_mm, f_lv) = (
                partition_plane_context,
                get_model_rd_flag,
                motion_mode_allowed,
                av1_log_block_var,
            );
            let (f_cr, f_cb, f_pv, f_sfc) = (
                av1_cyclic_refresh_get_rdmult,
                av1_get_cb_rdmult,
                av1_get_perpixel_variance_facade,
                get_ref_scale_factors_const,
            );
            let (f_spb, f_spp, f_nv, f_sms, f_hbd) = (
                av1_setup_pred_block,
                setup_pred_plane,
                av1_calc_normalized_variance,
                av1_simple_motion_search_sse_var,
                is_cur_buf_hbd,
            );
            let (msep, ssep, pvp) = (&raw mut mse, &raw mut sse, &raw mut pv);
            let (s3b, s3w, s3h, s3s) = (sn3.buf, sn3.width, sn3.height, sn3.stride);
            let (p3b, p3w, p3h, p3s) = (pn3.buf, pn3.width, pn3.height, pn3.stride);
            let (b_u, b4_u) = (bs as usize, BLOCK_4X4 as usize);
            let (s1b, s1s, p1b, p1s) = (src1.buf, src1.stride, pb1.buf, pb1.stride);
            let tag = match (grp, k) {
                (0, 0 | 1 | 3 | 11 | 15) => 0u8,
                (0, 12) => 1,
                (0, 16) => 2,
                (0, 17) => 3,
                (0, _) => 4,
                (1, 2) => 5,
                (1, 3) => 6,
                (1, 4) => 7,
                (1, 5) => 8,
                (1, 6) => 9,
                (1, _) => 10,
                (2, 0) => 11,
                (2, 1) => 12,
                (2, 3) => 13,
                (2, 6) => 14,
                (2, _) => 15,
                (3, 0) => 16,
                (3, 1) => 17,
                (3, 2) => 18,
                (3, 3) => 19,
                (3, 4) => 20,
                (3, 5) => 21,
                (3, 6) => 22,
                (3, 9) => 23,
                (3, _) => 24,

                (4, 1) => 26,
                (4, 3) => 28,
                (4, 6) => 30,
                (4, 8) => 31,
                (4, 11) => 32,
                (4, 12) => 33,
                (4, 13) => 34,
                (4, 14) => 35,
                (4, 15) => 36,
                (4, 16) => 37,
                (4, _) => 0,
                (5, 0) => 39,
                (5, 1) => 40,
                (5, 2) => 41,
                (5, 3) => 42,
                (5, 4) => 43,
                _ => 44,
            };
            let (usrp, tp, ai, ci1) = (&raw mut usr, self.tp, a as usize, ci - 1);
            let (nm_i, rf_i) = (NEARESTMV as usize, rf as usize);
            let dm_dst = if grp == 2 && !matches!(k, 0 | 1 | 3 | 6) {
                self.mib_offset(m, a)
            } else {
                NO_MIB
            };
            let (mut ref_sl, mut ab_lf_vals, mut out) = (None::<&mut [aom_cdf_prob]>, None, 0i32);
            let (mut pmv, mut last) = (MV { row: 0, col: 0 }, FrameArea::default());
            use ::core::slice::from_raw_parts_mut as sm;
            // SAFETY: `cpi`, `td`, `cm`, `x`, `xd` and `tp` are valid per `new`. `check_misc` has checked
            // the arguments, the block and the pointers each operation reads.
            unsafe {
                match tag {
                    0 => out = xd_f(xd),
                    1 => out = f_ci(cm, xd),
                    2 => out = f_drl(wt_p, a) as i32,
                    3 => out = f_si(xd, a),
                    4 => ref_sl = Some(sm(ref_f(xd), n_sl)),
                    5 => ab_lf_vals = Some((*ab, *lf)),
                    6 => f_tu(ab, lf, tx, pt),
                    7 => {
                        for i in 0..a as usize * b as usize {
                            let m = mi4.add(i / b as usize * mis + i % b as usize).read();
                            m.as_mut().expect("mode info").tx_size = tx;
                        }
                    }
                    8 => f_st(tx, a, b, c, xd),
                    9 => out = i32::from(f_cfl(xd)),
                    10 => f_csb(xd, bs, tx),
                    11 => {
                        f_fp(cpi, x, rf, fp, yp, bs, 0, sk0, usrp);
                        pmv = fmv[nm_i][rf_i].as_mv;
                    }
                    12 => {
                        let sf = f_sf(cm, a as MV_REFERENCE_FRAME);
                        assert!(!sf.is_null(), "reference scale");
                        out = f_sc(sf);
                    }
                    13 => f_re(xd, bs, b),
                    14 => out = i32::from(f_fs(cm, xd, pp, rp)),
                    15 => dm_dst.0.write(m.0.read()),
                    16 => out = i32::from(f_scfl(cm, xd)),
                    17 => f_ei(cpi, x, bs, a, dry, opt_b),
                    18 => f_tc(x, a, tp, bs, m_tx, pm, ci, counts),
                    19 => out = f_cc(x, a, bs, m_tx, pm),
                    20 => f_ui(cpi, td, dry, bs, cdf),
                    21 => {
                        let g = f_rfb(cm, m_rf[ai]);
                        f_sp(xd, a, g, b, c, (*xd).block_ref_scale_factors[ai], ci);
                        out = i32::from(m_ibc || !g.is_null());
                    }
                    22 => f_ip(cm, xd, a, b, nl, bs, c, ci1),
                    23 => f_ob(cm, xd),
                    24 => _ = (f_esb(cpi, x, bs, dry), f_tk(cpi, td, dry, bs, rt_p, cdf)),

                    26 => out = f_pp(xd, a, b, bs),
                    28 => out = EDGE_FNS[ei](cpi, a, b),
                    30 => out = f_mr(cpi, xd, bs),
                    31 => out = f_mm(gm, xd, mi_p.read(), a) as i32,
                    32 => {
                        let m = grid_p.read().as_ref().expect("mode info");
                        out = i32::from(m.cdef_strength());
                    }
                    33 => out = f_lv(cpi, x, bs),
                    34 => out = set_rdmult(cpi, x, a),
                    35 => out = f_cr(cr),
                    36 => out = f_cb(cpi, x, bs, a, b),
                    37 => out = f_pv(cpi, xd, src0, bs, AOM_PLANE_Y) as i32,
                    39 => {
                        let (g, sf) = (f_rfb(cm, lf_v), f_sfc(cm, lf_v));
                        assert!(!g.is_null(), "last frame");
                        last = FrameArea::of(g.as_ref());
                        f_spb(xd, yp_v, g, sf, sf, a);
                    }
                    40 => {
                        assert!(
                            !s1b.is_null() && !p1b.is_null(),
                            "source or prediction plane"
                        );
                        out = (*ppi).fn_ptr[pbs1].sdf.unwrap()(s1b, s1s, p1b, p1s) as i32;
                    }
                    41 => {
                        let g = f_rfb(cm, lf_v);
                        assert!(!g.is_null(), "last frame");
                        last = FrameArea::of(g.as_ref());
                        f_sp(xd, 0, g, a, b, f_sfc(cm, lf_v), c);
                    }
                    42 => {
                        f_spp(sp_v, bs, s3b, s3w, s3h, s3s, a, b, nl_v, 0, 0);
                        f_spp(pp_v, bs, p3b, p3w, p3h, p3s, a, b, nl_v, 0, 0);
                        let vf = (*ppi).fn_ptr[b_u].vf.unwrap();
                        out = vf(ss.buf, ss.stride, ps.buf, ps.stride, msep) as i32;
                    }
                    43 => out = f_nv((*ppi).fn_ptr[b4_u].vf, off4, st4, f_hbd(xd)),
                    _ => _ = f_sms(cpi, x, a, b, bs, c, mv5, 1, 1, ssep, pvp),
                }
            }
            match (grp, k) {
                // The searches below move the prediction planes, the second one the block too.
                (2, 0) => (self.refs, self.pred_planes) = (Refs::default(), 0),
                (5, 5..) => self.lose_block(),
                (3, 1) => self.intra_done |= 1 << a,
                (3, 5) => {
                    self.refs.planes[ai] = if out == 0 { 0 } else { ci };
                    self.pred_planes = 0;
                }
                (5, 0) => self.last = last,
                (5, 2) => {
                    self.refs.planes = [0; 2];
                    (self.pred_planes, self.last) = (c, last);
                }
                _ => {}
            }
            if grp == 5 && k == 0 {
                self.last_pred = Some(last_pred);
                return thresh as i32;
            }
            if grp == 5 && k >= 5 {
                return sse as i32;
            }
            if grp == 0 {
                let ctx = out as usize;
                if let Some(sl) = ref_sl {
                    update_cdf_slice(sl, sym, ns as usize);
                    return 0;
                }
                let iflt = if k == 17 {
                    self.with_mi_cur(|m0, _| av1_extract_interp_filter(m0.interp_filters, a) as i8)
                } else {
                    sym
                };
                self.with_tile_ctx(|fc| {
                    let (sl, s, n): (&mut [aom_cdf_prob], i8, i32) = match k {
                        0 => (&mut fc.skip_mode_cdfs[ctx], sym, ns),
                        1 => (&mut fc.skip_txfm_cdfs[ctx], sym, ns),
                        3 => (&mut fc.intra_inter_cdf[ctx], sym, ns),
                        11 => (&mut fc.comp_group_idx_cdf[ctx], sym, ns),
                        12 => (&mut fc.compound_index_cdf[ctx], sym, ns),
                        15 => (&mut fc.tx_size_cdf[idx][ctx], sym, ns),
                        16 => (&mut fc.drl_cdf[ctx], sym, ns),
                        _ => (
                            &mut fc.switchable_interp_cdf[ctx],
                            iflt,
                            SWITCHABLE_FILTERS as i32,
                        ),
                    };
                    update_cdf_slice(sl, s, n as usize);
                });
            } else if let Some((av, lv)) = ab_lf_vals {
                let ctx_t = txfm_partition_context_from_vals(av, lv, mb, tx) as usize;
                self.with_tile_ctx(|fc| {
                    update_cdf_slice(&mut fc.txfm_partition_cdf[ctx_t], c as i8, 2)
                });
            } else if grp == 2 && k == 0 {
                return i32::from(pmv.row == m0_mv.row && pmv.col == m0_mv.col);
            } else if grp == 3 && k == 0 {
                self.wr_td(fld!(ThreadData, mb.e_mbd.cfl.store_y), out);
            }
            out
        }
        #[inline]
        pub(super) fn stats_update_skip_mode_cdf(&mut self, s: i8) {
            self.cdf_ext(0, 0, 0, s, 2);
        }
        #[inline]
        pub(super) fn stats_update_skip_txfm_cdf(&mut self, s: i8) {
            self.cdf_ext(1, 0, 0, s, 2);
        }
        #[inline]
        pub(super) fn stats_update_intrabc(&mut self, ibc: bool) {
            self.cdf_ext(2, 0, 0, i8::from(ibc), 2);
            if ibc {
                self.cmd_ext(16, 0, 0, 0, BLOCK_4X4, 0, None);
            }
        }
        #[inline]
        pub(super) fn stats_update_intra_inter_cdf(&mut self, inter: bool) {
            self.cdf_ext(3, 0, 0, i8::from(inter), 2);
        }
        #[inline]
        pub(super) fn stats_update_ref_mode_cdf(&mut self, second: bool) {
            self.cdf_ext(4, 0, 0, i8::from(second), 2);
        }
        #[inline]
        pub(super) fn stats_update_ref_cdf(&mut self, kind: core::RefCdfKind, sym: i8, ns: i32) {
            let k = match kind {
                core::RefCdfKind::CompRefType => 18,
                core::RefCdfKind::UniCompRefP => 19,
                core::RefCdfKind::UniCompRefP1 => 20,
                core::RefCdfKind::UniCompRefP2 => 21,
                core::RefCdfKind::CompRefP => 22,
                core::RefCdfKind::CompRefP1 => 23,
                core::RefCdfKind::CompRefP2 => 24,
                core::RefCdfKind::CompBwdRefP => 25,
                core::RefCdfKind::CompBwdRefP1 => 26,
                core::RefCdfKind::SingleRefP1 => 27,
                core::RefCdfKind::SingleRefP2 => 28,
                core::RefCdfKind::SingleRefP3 => 29,
                core::RefCdfKind::SingleRefP4 => 30,
                core::RefCdfKind::SingleRefP5 => 31,
                core::RefCdfKind::SingleRefP6 => 32,
            };
            self.cdf_ext(k, 0, 0, sym, ns);
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn stats_update_interintra_cdfs(
            &mut self,
            bs: BLOCK_SIZE,
            grp: usize,
            is_intra_ref1: bool,
            ii_mode: i8,
            wedge_used: bool,
            use_wedge: u8,
            w_idx: i8,
        ) {
            self.cdf_ext(5, grp, 0, i8::from(is_intra_ref1), 2);
            if is_intra_ref1 {
                self.cdf_ext(6, grp, 0, ii_mode, INTERINTRA_MODES as i32);
                if wedge_used {
                    self.cdf_ext(7, bs as usize, 0, use_wedge as i8, 2);
                    if use_wedge != 0 {
                        self.cdf_ext(8, bs as usize, 0, w_idx, 16);
                    }
                }
            }
        }
        #[inline]
        pub(super) fn stats_update_motion_mode_cdf(
            &mut self,
            bs: BLOCK_SIZE,
            sym: i8,
            is_obmc: bool,
        ) {
            self.cdf_ext(
                if is_obmc { 9 } else { 10 },
                bs as usize,
                0,
                sym,
                if is_obmc { 2 } else { MOTION_MODES as i32 },
            );
        }
        #[inline]
        pub(super) fn stats_update_comp_group_cdf(&mut self, sym: i8) {
            self.cdf_ext(11, 0, 0, sym, 2);
        }
        #[inline]
        pub(super) fn stats_update_comp_index_cdf(&mut self, sym: i8) {
            self.cdf_ext(12, 0, 0, sym, 2);
        }
        #[inline]
        pub(super) fn stats_update_comp_type_cdf(&mut self, bs: BLOCK_SIZE, sym: i8) {
            self.cdf_ext(13, bs as usize, 0, sym, MASKED_COMPOUND_TYPES as i32);
        }
        #[inline]
        pub(super) fn stats_update_wedge_idx_cdf(&mut self, bs: BLOCK_SIZE, sym: i8) {
            self.cdf_ext(8, bs as usize, 0, sym, 16);
        }
        #[inline]
        pub(super) fn update_partition_cdf_ext(&mut self, ctx: usize, sym: i8, len: i32) {
            self.cdf_ext(14, ctx, 0, sym, len);
        }
        #[inline]
        pub(super) fn update_tx_size_cdf_ext(&mut self, cat: usize, d: i8, ns: i32) {
            self.cdf_ext(15, cat, 0, d, ns);
        }
        #[inline]
        pub(super) fn stats_update_drl_cdf(&mut self, rft: usize, wi: i32, sym: i8) {
            self.cdf_ext(16, rft, wi, sym, 2);
        }
        #[inline]
        pub(super) fn stats_update_interp_filter_if_needed(&mut self, dual: i32) {
            if self.query_ext(17, 0, 0, BLOCK_4X4) != 0 {
                for dir in 0..2 {
                    if dir != 0 && dual == 0 {
                        break;
                    }
                    self.cdf_ext(17, 0, dir, 0, 0);
                }
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn txfm_ext(
            &mut self,
            k: u8,
            a: i32,
            b: i32,
            c: i32,
            tx: TX_SIZE,
            pt: TX_SIZE,
            bs: BLOCK_SIZE,
        ) -> (i32, i32, TX_SIZE) {
            if k == 0 {
                let seg = self.with_mi_cur(|m, _| m.segment_id());
                let ll = self.rd_td(fld!(ThreadData, mb.e_mbd.lossless).nth(usize::from(seg)));
                return (0, 0, max_rect_tx_size(ll != 0, bs, 0) as TX_SIZE);
            }
            if k == 1 {
                let (mb, t) = self.with_mi_cur(|m, _| {
                    (
                        m.bsize,
                        m.inter_tx_size[av1_get_txb_size_index(m.bsize, a, b) as usize],
                    )
                });
                let p0 = fld!(ThreadData, mb.e_mbd.plane).nth(0);
                let (sx, sy) = (
                    self.rd_td(p0.dot(fld!(macroblockd_plane, subsampling_x))),
                    self.rd_td(p0.dot(fld!(macroblockd_plane, subsampling_y))),
                );
                let (be, re) = (
                    self.rd_td(fld!(ThreadData, mb.e_mbd.mb_to_bottom_edge)),
                    self.rd_td(fld!(ThreadData, mb.e_mbd.mb_to_right_edge)),
                );
                return (
                    max_block_high_for_plane(be, sy, mb),
                    max_block_wide_for_plane(re, sx, mb),
                    t,
                );
            }
            (
                self.raw_misc_ext(1, k, 0, a, b, c, 0, 0, tx, pt, bs, NO_MIB, 0, 0, None, None),
                0,
                0,
            )
        }
        #[inline]
        pub(super) fn txfm_begin(&mut self, pb: BLOCK_SIZE) -> TX_SIZE {
            self.cmd_ext(20, 0, 0, 0, BLOCK_4X4, 0, None);
            self.txfm_ext(0, 0, 0, 0, 0, 0, pb).2
        }
        #[inline]
        pub(super) fn txfm_query_bounds(&mut self, br: i32, bc: i32) -> (i32, i32, TX_SIZE) {
            self.txfm_ext(1, br, bc, 0, 0, 0, BLOCK_4X4)
        }
        #[inline]
        pub(super) fn txfm_query_block(
            &mut self,
            _tx: TX_SIZE,
            br: i32,
            bc: i32,
            _check: bool,
        ) -> (bool, TX_SIZE) {
            let (mh, mw, t) = self.txfm_query_bounds(br, bc);
            (br < mh && bc < mw, t)
        }
        #[inline]
        pub(super) fn txfm_update_partition_cdf(&mut self, tx: TX_SIZE, br: i32, bc: i32, sym: i8) {
            self.txfm_ext(2, br, bc, i32::from(sym), tx, 0, BLOCK_4X4);
        }
        #[inline]
        pub(super) fn txfm_apply_leaf(
            &mut self,
            nt: TX_SIZE,
            pt: TX_SIZE,
            br: i32,
            bc: i32,
            cs: Option<(TX_SIZE, i8)>,
            wi: bool,
        ) {
            if let Some((ct, sym)) = cs {
                self.txfm_update_partition_cdf(ct, br, bc, sym);
            }
            self.unload();
            self.txfm_ext(3, br, bc, i32::from(wi), nt, pt, BLOCK_4X4);
        }
        #[inline]
        pub(super) fn fill_mi_tx_size(&mut self, rows: i32, cols: i32, tx: TX_SIZE) {
            self.unload();
            self.txfm_ext(4, rows.max(0), cols.max(0), 0, tx, 0, BLOCK_4X4);
        }
        #[inline]
        pub(super) fn set_txfm_ctxs_ext(&mut self, tx: TX_SIZE, w: i32, h: i32, sk: i32) {
            self.txfm_ext(5, w, h, sk, tx, 0, BLOCK_4X4);
        }
        #[inline]
        pub(super) fn cfl_store_if_allowed(&mut self, bs: BLOCK_SIZE, tx: TX_SIZE) {
            if self.txfm_ext(6, 0, 0, 0, tx, 0, bs).0 != 0 {
                self.txfm_ext(7, 0, 0, 0, tx, 0, bs);
            }
        }

        #[inline]
        pub(super) fn save_context(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            np: i32,
        ) -> SavedCtx<'a> {
            assert!(self.at_block(r, c, bs) && (1..=self.cfg.num_planes).contains(&np));
            let (at, (w, h)) = (self.txfm_at, Self::mi_dims(bs));
            let (aw, lh) = self.txfm_len(at, w, h);
            let mut ctx = MaybeUninit::<RD_SEARCH_MACROBLOCK_CONTEXT>::zeroed();
            let (mut above, mut left) = ([0 as TXFM_CONTEXT; 32], [0 as TXFM_CONTEXT; 32]);
            let x = self.mb_ptr();
            // SAFETY: `td` is valid per `new` and its contexts hold the block (checked above). The
            // transform contexts hold `aw` and `lh` entries behind `txfm_at`; if that is less than
            // the block, a copy stands in for them. `av1_save_context` only fills the part the
            // block covers; the rest stays zero, which is a valid value for the integers and
            // pointers of the struct.
            let ctx = unsafe {
                let (pa, pl) = (
                    x.at(fld!(MACROBLOCK, e_mbd.above_txfm_context)),
                    x.at(fld!(MACROBLOCK, e_mbd.left_txfm_context)),
                );
                let (a, l) = (*pa, *pl);
                let whole = (aw, lh) == (w as usize, h as usize);
                if !whole {
                    a.copy_to_nonoverlapping(above.as_mut_ptr(), aw);
                    l.copy_to_nonoverlapping(left.as_mut_ptr(), lh);
                    (*pa, *pl) = (above.as_mut_ptr(), left.as_mut_ptr());
                }
                av1_save_context(x, ctx.as_mut_ptr(), r, c, bs, np);
                let mut ctx = ctx.assume_init();
                if !whole {
                    ((*pa, *pl), (ctx.p_ta, ctx.p_tl)) = ((a, l), (a, l));
                }
                ctx
            };
            SavedCtx(ctx, (r, c, bs, np), at, ::core::marker::PhantomData)
        }

        /// How many of `w` above and `h` left transform contexts behind `at` exist. libaom saves
        /// the contexts of a block at the position of the last child, where fewer may be left.
        #[inline]
        fn txfm_len(&self, at: (i32, i32), w: i32, h: i32) -> (usize, usize) {
            (
                w.min(self.ctx_cols - at.1).max(0) as usize,
                h.min(MAX_MIB_SIZE - (at.0 & MAX_MIB_MASK)) as usize,
            )
        }

        #[inline]
        pub(super) fn restore_context(
            &mut self,
            ctx: &SavedCtx,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            np: i32,
        ) {
            assert!(ctx.1 == (r, c, bs, np), "contexts of another block");
            let (w, h) = Self::mi_dims(bs);
            let (aw, lh) = self.txfm_len(ctx.2, w, h);
            let (mut above, mut left) = ([0 as TXFM_CONTEXT; 32], [0 as TXFM_CONTEXT; 32]);
            let x = self.mb_ptr();
            // SAFETY: `td` is valid per `new`, and `save_context` has checked the same block. As
            // there, a copy stands in for transform contexts that do not hold the whole block.
            unsafe {
                if (aw, lh) == (w as usize, h as usize) {
                    av1_restore_context(x, &raw const ctx.0, r, c, bs, np);
                } else {
                    let (mut part, a, l) = (ctx.0, ctx.0.p_ta, ctx.0.p_tl);
                    (part.p_ta, part.p_tl) = (above.as_mut_ptr(), left.as_mut_ptr());
                    av1_restore_context(x, &raw const part, r, c, bs, np);
                    part.ta.as_ptr().copy_to_nonoverlapping(a, aw);
                    part.tl.as_ptr().copy_to_nonoverlapping(l, lh);
                    *x.at(fld!(MACROBLOCK, e_mbd.above_txfm_context)) = a;
                    *x.at(fld!(MACROBLOCK, e_mbd.left_txfm_context)) = l;
                }
            }
            self.txfm_at = ctx.2;
        }

        #[inline]
        pub(super) fn mib_offset(&mut self, m: MibPtr, off: i32) -> MibPtr<'a> {
            let mp = self.rd_cpi(fld!(AV1_COMP, common.mi_params));
            let (base, grid_len) = (mp.mi_grid_base, mp.mi_grid_size.max(0) as usize);
            assert!(off >= 0 && !base.is_null() && !m.0.is_null());
            // SAFETY: verifies `m` and `m + off` stay within `mi_grid_base[..mi_grid_size]`.
            let cur = unsafe { m.0.offset_from(base) };
            let next = usize::try_from(cur)
                .expect("m<base")
                .checked_add(off as usize)
                .expect("mib_offset overflow");
            assert!(next < grid_len, "mib_offset out of MI grid bounds");
            let stride = mp.mi_stride.max(1) as usize;
            assert!(
                self.superblock((next / stride) as i32, (next % stride) as i32) == self.sb,
                "mode info of another superblock"
            );
            MibPtr(base.wrapping_add(next), ::core::marker::PhantomData)
        }
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn dm_ext(
            &mut self,
            k: u8,
            m: MibPtr,
            _r: i32,
            _c: i32,
            bs: BLOCK_SIZE,
            a: i32,
            b: i32,
        ) -> i32 {
            if k == 5 {
                return self.rd_td(fld!(ThreadData, mb.txfm_search_params.tx_mode_search_type))
                    as i32;
            }
            self.raw_misc_ext(2, k, 0, a, b, 0, 0, 0, 0, 0, bs, m, 0, 0, None, None)
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn direct_merge_commit(
            &mut self,
            m: MibPtr,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            bsz: i32,
            ms: i32,
            use_svc: i32,
        ) {
            let orig_bs = self.mib_read_bsize(m);
            let orig_part = self.get_partition_ext(r, c, orig_bs);
            self.with_mib_at(m, 0, |m0, _, _, _| {
                m0.bsize = bs;
                m0.partition = PARTITION_NONE as PARTITION_TYPE;
                m0.skip_txfm = 1;
            });
            self.set_offsets_ext(r, c, bs, false);
            if self.dm_ext(0, m, r, c, bs, 0, 0) == 0 {
                self.with_mib_at(m, 0, |m0, _, _, _| {
                    m0.bsize = orig_bs;
                    m0.partition = orig_part;
                });
                self.set_offsets_ext(r, c, orig_bs, false);
                self.dm_ext(0, m, r, c, orig_bs, 0, 0);
                return;
            }
            let (rf, mv0, part, seg, cur_tx) = self.with_mib_at(m, 0, |m0, mv0, _, _| {
                (
                    m0.ref_frame[0],
                    mv0,
                    m0.partition,
                    m0.segment_id(),
                    m0.tx_size,
                )
            });
            let scaled = self.dm_ext(1, m, r, c, bs, i32::from(rf), 0) != 0;
            let np = self.cfg.num_planes;
            if let Some(sp) =
                core::direct_merge_inter_pred_start_plane(use_svc, scaled, mv0.row, mv0.col)
            {
                self.enc_ext(8, 0, 0, 0, bs, 0, 0, None);
                self.enc_ext(5, 0, r, c, bs, 0, np as u8, None);
                self.enc_ext(6, r, c, sp, bs, 0, np as u8, None);
            }
            self.copy_mbmi_ext_to_frame();
            self.update_ext_partition_context_ext(r, c, get_partition_subsize(bs, part), bs, part);
            let ll = self.rd_td(fld!(ThreadData, mb.e_mbd.lossless).nth(seg as usize)) != 0;
            let tm = self.dm_ext(5, m, r, c, bs, 0, 0) as TX_MODE;
            let tx = core::resolve_block_tx_size(true, ll, bs, cur_tx, tm, false);
            let aw = self.rd_cpi(fld!(AV1_COMP, oxcf.motion_mode_cfg.allow_warped_motion));
            let do_warp = self.with_mib_at(m, 0, |m0, _, _, _| {
                (m0.tx_size, m0.inter_tx_size) = (tx, [tx; 16]);
                crate::av1::encoder::encoder::warped_num_proj_safe(aw, m0) != 0
            });
            self.set_txfm_context_ptrs_ext(self.cfg.tile_row, r, c);
            self.dm_ext(3, m, r, c, bs, i32::from(tx), np);
            let (xw, xh) = (
                self.rd_td(fld!(ThreadData, mb.e_mbd.width)),
                self.rd_td(fld!(ThreadData, mb.e_mbd.height)),
            );
            let sk_in = self.with_mib_at(m, 0, |m0, _, _, _| {
                i32::from(m0.skip_txfm != 0 && mbmi_is_inter(m0))
            });
            self.txfm_ext(5, i32::from(xw), i32::from(xh), sk_in, tx, 0, bs);
            let npr = if do_warp {
                self.dm_ext(6, m, r, c, bs, 0, 0)
            } else {
                0
            };
            self.with_mib_at(m, 0, |m0, _, _, _| m0.num_proj_ref = npr as u8);
            for y in 0..bsz {
                for xi in 0..bsz {
                    self.dm_ext(4, m, r, c, bs, xi + y * ms, 0);
                }
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn var_sad_ext(
            &mut self,
            k: u8,
            a: i32,
            b: i32,
            c: i32,
            bs: BLOCK_SIZE,
            sms: Option<SmsNode>,
        ) -> u32 {
            self.raw_misc_ext(5, k, 0, a, b, c, 0, 0, 0, 0, bs, NO_MIB, 0, 0, None, sms) as u32
        }
        #[inline]
        pub(super) fn check_zeromv_skip_sads(&mut self, bs: BLOCK_SIZE, np: usize) -> i32 {
            c_assert!(
                np <= 3,
                c"plane < MAX_MB_PLANE",
                c"upstream/aom/av1/encoder/partition_search.c",
                2219,
                c"get_force_zeromv_skip_flag_for_blk"
            );

            let ty = self.var_sad_ext(0, np as i32, 0, 0, bs, None);
            let tuv = ty.wrapping_mul(3) >> 2;
            let th = [ty, tuv, tuv];
            for pl in 0..np {
                if self.var_sad_ext(1, pl as i32, 1, 0, bs, None) >= th[pl] {
                    return 0;
                }
            }
            1
        }
        #[inline]
        pub(super) fn compute_last_frame_block_sad(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            np: i32,
        ) -> i32 {
            self.cmd_ext(3, r, c, np, bs, 0, None);
            self.var_sad_ext(2, r, c, np, bs, None);
            let mut tot = 0u32;
            for pl in 0..np {
                tot = tot.wrapping_add(self.var_sad_ext(1, pl, 0, 0, bs, None));
            }
            tot as i32
        }
        #[inline]
        pub(super) fn compute_split_subblock_vars(
            &mut self,
            r: i32,
            c: i32,
            hbs: i32,
            mr: i32,
            mc: i32,
            sub: BLOCK_SIZE,
        ) -> Option<[u32; 4]> {
            let mut vars = [0u32; 4];
            for (i, slot) in vars.iter_mut().enumerate() {
                let (xi, yi) = (((i as i32) & 1) * hbs, ((i as i32) >> 1) * hbs);
                if r + yi >= mr || c + xi >= mc {
                    return None;
                }
                *slot = self.var_sad_ext(3, yi, xi, 0, sub, None);
            }
            Some(vars)
        }
        #[inline]
        pub(super) fn scan_4x4_norm_vars(&mut self, bw: i32, bh: i32) -> (f64, f64) {
            let (mut mn, mut mx) = (f64::from(i32::MAX), 0.0f64);
            let mut i = 0;
            while i < bh {
                let mut j = 0;
                while j < bw {
                    let vf = f64::from(self.var_sad_ext(4, i, j, 0, BLOCK_4X4, None));
                    if vf < mn {
                        mn = vf;
                    }
                    if vf > mx {
                        mx = vf;
                    }
                    j += MI_SIZE;
                }
                i += MI_SIZE;
            }
            (mn, mx)
        }
        #[inline]
        pub(super) fn sms_search_sse(
            &mut self,
            sms: SmsNode,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            rf: i32,
        ) -> u32 {
            self.var_sad_ext(5, r, c, rf, bs, Some(sms))
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        #[allow(clippy::too_many_arguments)]
        fn enc_ext(
            &mut self,
            k: u8,
            a: i32,
            b: i32,
            c: i32,
            bs: BLOCK_SIZE,
            dry: RUN_TYPE,
            cdf: u8,
            rt: Option<&mut i32>,
        ) -> i32 {
            self.raw_misc_ext(3, k, 0, a, b, c, 0, 0, 0, 0, bs, NO_MIB, dry, cdf, rt, None)
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn encode_intra_superblock(
            &mut self,
            bs: BLOCK_SIZE,
            dry: RUN_TYPE,
            seg: u8,
            np: i32,
            allow_sc: u8,
            clear_skip: bool,
            cdf: u8,
            mut rate: Option<&mut i32>,
        ) {
            self.enc_ext(0, 1, 0, 0, bs, dry, cdf, None);
            for pl in 0..np {
                self.enc_ext(1, pl, i32::from(seg), 0, bs, dry, cdf, None);
            }
            if clear_skip {
                self.write_mb(core::MbWrite::MbmiSkipTxfm(0));
            }
            self.enc_ext(0, 0, 0, 0, bs, dry, cdf, None);
            if av1_allow_palette(i32::from(allow_sc), bs) != 0 {
                let psize = self.with_mi_cur(|m, _| m.palette_mode_info.palette_size);
                if psize[0] > 0 && u32::from(dry) == OUTPUT_ENABLED {
                    let area = i32::from(block_size_wide[bs as usize])
                        * i32::from(block_size_high[bs as usize]);
                    let cur = self.rd_td(fld!(ThreadData, mb.palette_pixels));
                    self.wr_td(fld!(ThreadData, mb.palette_pixels), cur + area);
                }
                for pl in 0..np.min(2) {
                    if psize[pl as usize] > 0 {
                        if dry == 0 {
                            self.enc_ext(2, pl, 0, 0, bs, dry, cdf, None);
                        } else if u32::from(dry) == DRY_RUN_COSTCOEFFS {
                            let cost = self.enc_ext(3, pl, 0, 0, bs, dry, cdf, None);
                            if let Some(r) = rate.as_deref_mut() {
                                *r += cost;
                            }
                        }
                    }
                }
            }
            self.enc_ext(4, 0, 0, 0, bs, dry, cdf, None);
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn encode_inter_superblock(
            &mut self,
            bs: BLOCK_SIZE,
            dry: RUN_TYPE,
            r: i32,
            c: i32,
            sp: i32,
            np: i32,
            obmc_en: bool,
            cdf: u8,
            rate: Option<&mut i32>,
        ) {
            let mbmi = self.mbmi_info();
            self.enc_ext(8, 0, 0, 0, bs, dry, 0, None);
            for ri in 0..(1 + i32::from(mbmi.is_compound)) {
                let ok = self.enc_ext(5, ri, r, c, bs, dry, np as u8, None) != 0;
                c_assert!(
                    ok,
                    c"IMPLIES(!is_intrabc_block(mbmi), cfg)",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    463,
                    c"encode_superblock"
                );
            }
            let is_obmc = u32::from(mbmi.motion_mode) == OBMC_CAUSAL;
            if is_obmc {
                c_assert!(
                    obmc_en,
                    c"cpi->oxcf.motion_mode_cfg.enable_obmc",
                    c"upstream/aom/av1/encoder/partition_search.c",
                    478,
                    c"encode_superblock"
                );
            }
            self.enc_ext(6, r, c, sp, bs, 0, np as u8, None);
            if is_obmc {
                self.enc_ext(9, 0, 0, 0, bs, 0, 0, None);
            }
            self.enc_ext(7, 0, 0, 0, bs, dry, cdf, rate);
        }

        /// One copy per search, so the stack frame of one does not weigh on the others: encoder
        /// workers may have only 256 KiB.
        #[inline]
        #[allow(clippy::too_many_arguments)]
        fn pick_mode_raw<const K: u8>(
            &mut self,
            r: i32,
            c: i32,
            rdc: &mut RD_STATS,
            bs: BLOCK_SIZE,
            ctx: Pmc,
            best: i64,
        ) {
            assert!(
                self.is_current(bs)
                    && self.attached.is_some_and(|a| a.pmc == ctx && a.bsize == bs)
                    && self.fits_border(self.cur.r, self.cur.c, bs)
                    && self.has_neighbors()
                    && (K != 1 || self.is_at(r, c, bs))
                    && (K > 2 || self.with_mi_cur(|m, _| m.bsize == bs)),
                "mode search outside the current block"
            );
            // The search changes the mode info, the planes and the coefficients.
            (self.refs, self.pred_planes) = (Refs::default(), 0);
            self.unload();
            let (cpi, tile, x, pmc) = (self.cpi, self.tile_data, self.mb_ptr(), self.pmc_ptr(ctx));
            // SAFETY: `cpi`, `tile` and `x` are valid per `new`; `x` points at the block of size
            // `bs` and at the buffers of the live context `pmc` (checked above).
            unsafe {
                match K {
                    0 => av1_rd_pick_intra_mode_sb(cpi, x, rdc, bs, pmc, best),
                    1 => av1_rd_pick_inter_mode_sb_seg_skip(cpi, tile, x, r, c, rdc, bs, pmc, best),
                    2 => av1_rd_pick_inter_mode(cpi, tile, x, rdc, bs, pmc, best),
                    3 => av1_nonrd_pick_intra_mode(cpi, x, rdc, bs, pmc),
                    _ => av1_nonrd_pick_inter_mode_sb(cpi, tile, x, rdc, bs, pmc),
                }
            }
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn rd_pick_mode_dispatch(
            &mut self,
            is_intra: bool,
            seg_skip: bool,
            r: i32,
            c: i32,
            rdc: &mut RD_STATS,
            bs: BLOCK_SIZE,
            ctx: Pmc,
            best: i64,
        ) {
            if is_intra {
                self.pick_mode_raw::<0>(r, c, rdc, bs, ctx, best);
            } else if seg_skip {
                self.pick_mode_raw::<1>(r, c, rdc, bs, ctx, best);
            } else {
                self.pick_mode_raw::<2>(r, c, rdc, bs, ctx, best);
            }
        }
        #[inline]
        pub(super) fn nonrd_pick_mode_dispatch(
            &mut self,
            is_intra: bool,
            use_rdopt: bool,
            rdc: &mut RD_STATS,
            bs: BLOCK_SIZE,
            ctx: Pmc,
        ) {
            if !is_intra {
                self.pick_mode_raw::<4>(0, 0, rdc, bs, ctx, i64::MAX);
            } else if use_rdopt {
                self.pick_mode_raw::<0>(0, 0, rdc, bs, ctx, i64::MAX);
            } else {
                self.pick_mode_raw::<3>(0, 0, rdc, bs, ctx, i64::MAX);
            }
        }

        #[inline]
        pub(super) fn init_part_search_state(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
        ) -> PartitionSearchState {
            if self.cfg.is_intra_only && bs == BLOCK_64X64 {
                self.write_mb(core::MbWrite::ResetIntraPartInfo);
            }
            let pl = if bs >= BLOCK_8X8 {
                self.partition_plane_context_ext(r, c, bs)
            } else {
                0
            };
            let min_p = self.rd_td(fld!(ThreadData, mb.sb_enc.min_partition_size));
            let p1 = fld!(ThreadData, mb.e_mbd.plane).nth(1);
            let (ssx, ssy) = (
                self.rd_td(p1.dot(fld!(macroblockd_plane, subsampling_x))),
                self.rd_td(p1.dot(fld!(macroblockd_plane, subsampling_y))),
            );
            let ipi = self
                .td
                .at::<PartitionSearchInfo>(fld!(ThreadData, mb.part_search_info));
            let pcost = self
                .td
                .at(fld!(ThreadData, mb.mode_costs.partition_cost))
                .elem(pl as usize)
                .elem(0);
            core::build_partition_search_state(
                r,
                c,
                bs,
                self.cfg.mi_rows,
                self.cfg.mi_cols,
                min_p,
                pl,
                ssx,
                ssy,
                self.cfg.part_cfg.enable_rect_partitions,
                ipi,
                pcost,
            )
        }
        #[inline]
        pub(super) fn set_edge_part_cost(&mut self, st: &mut PartitionSearchState) {
            let bp = st.part_blk_params;
            c_assert!(
                bp.bsize_at_least_8x8 != 0 && st.pl_ctx_idx >= 0,
                c"blk_params.bsize_at_least_8x8 && part_search_state->pl_ctx_idx >= 0",
                c"upstream/aom/av1/encoder/partition_search.c",
                3423,
                c"set_partition_cost_for_edge_blk"
            );
            st.tmp_partition_cost.fill(av1_cost_symbol(0));
            if bp.has_cols == 0 && bp.has_rows == 0 {
                st.tmp_partition_cost[PARTITION_SPLIT as usize] = 0;
            } else {
                let has_cols = bp.has_cols != 0;
                let (gather, inv): (
                    unsafe extern "C-unwind" fn(*mut aom_cdf_prob, *const aom_cdf_prob, BLOCK_SIZE),
                    [i32; 2],
                ) = if has_cols {
                    (
                        partition_gather_vert_alike,
                        [PARTITION_HORZ as i32, PARTITION_SPLIT as i32],
                    )
                } else {
                    (
                        partition_gather_horz_alike,
                        [PARTITION_VERT as i32, PARTITION_SPLIT as i32],
                    )
                };
                let fc = self.rd_cpi(fld!(AV1_COMP, common.fc)).cast_const();
                assert!(!fc.is_null() && bp.bsize < BLOCK_SIZES_ALL);
                let full = fc
                    .at(fld!(FRAME_CONTEXT, partition_cdf))
                    .elem(st.pl_ctx_idx as usize)
                    .elem(0);
                let mut cdf = [0 as aom_cdf_prob; 2];
                let cost = &mut st.tmp_partition_cost;
                assert!(cost.len() >= PARTITION_TYPES as usize);
                // SAFETY: `full` is a complete partition CDF of the non-null frame context, `cdf`
                // has its two entries, and `inv` names two partitions inside `cost`.
                unsafe {
                    gather(cdf.as_mut_ptr(), full, bp.bsize);
                    av1_cost_tokens_from_cdf(cost.as_mut_ptr(), cdf.as_ptr(), inv.as_ptr());
                }
            }
            st.partition_cost = ::core::ptr::null_mut();
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        #[allow(clippy::too_many_arguments)]
        fn prune_ext(
            &mut self,
            op: PruneOp<'_>,
            sms: Option<SmsNode>,
            st: &mut PartitionSearchState,
        ) {
            let (cpi, x) = (self.cpi, self.mb_ptr());
            let bp = st.part_blk_params;
            let info = self
                .td
                .at::<PartitionSearchInfo>(fld!(ThreadData, mb.part_search_info));
            assert!(
                self.at_block(bp.mi_row, bp.mi_col, bp.bsize) && st.intra_part_info == info,
                "search state of another block"
            );
            if sms.is_some() {
                // These searches predict other blocks.
                self.lose_block();
            }
            let sms = sms.map_or(::core::ptr::null_mut(), |s| s.0);
            let pc = match &op {
                PruneOp::Ab(n, ..) => self.pc_ptr(*n),
                _ => ::core::ptr::null_mut(),
            };
            // SAFETY: `cpi`, `x` and `sms` are valid or null per `new`, `pc` is a live node where
            // it is used, and all other arguments are references. The callees check the block
            // position in `st` against the frame.
            unsafe {
                match op {
                    PruneOp::BeforeSearch => av1_prune_partitions_before_search(cpi, x, sms, st),
                    PruneOp::MaxMinBsize => {
                        av1_prune_partitions_by_max_min_bsize(&raw mut (*x).sb_enc, st);
                    }
                    PruneOp::Breakout(rdc, var, bd) => {
                        av1_ml_predict_breakout(cpi, x, rdc, var, bd, st);
                    }
                    PruneOp::EarlyTermNone(rdc) => {
                        av1_simple_motion_search_early_term_none(cpi, x, sms, rdc, st);
                    }
                    PruneOp::AfterSplit(best, none, split, rds) => {
                        let rds = rds.as_mut_ptr();
                        av1_ml_early_term_after_split(cpi, x, sms, best, none, split, rds, st);
                    }
                    PruneOp::Rect(best, none, rds) => {
                        av1_ml_prune_rect_partition(cpi, x, best, none, rds.as_ptr(), st);
                    }
                    PruneOp::Ab(_, var, best, win, ext, out) => {
                        let win = win.map_or(::core::ptr::null(), ::core::ptr::from_ref);
                        let out = out.as_mut_ptr();
                        av1_prune_ab_partitions(cpi, x, pc, var, best, win, ext, st, out);
                    }
                    PruneOp::Four(ctx, best, allowed, var) => {
                        av1_ml_prune_4_partition(cpi, x, ctx, best, st, allowed.as_mut_ptr(), var);
                    }
                }
            }
        }
        #[inline]
        pub(super) fn prune_before_search_ext(
            &mut self,
            sms: Option<SmsNode>,
            st: &mut PartitionSearchState,
        ) {
            self.prune_ext(PruneOp::BeforeSearch, sms, st);
        }
        #[inline]
        pub(super) fn prune_by_max_min_bsize_ext(&mut self, st: &mut PartitionSearchState) {
            self.prune_ext(PruneOp::MaxMinBsize, None, st);
        }
        #[inline]
        pub(super) fn ml_predict_breakout_ext(
            &mut self,
            rdc: &RD_STATS,
            v: u32,
            bd: i32,
            st: &mut PartitionSearchState,
        ) {
            self.prune_ext(PruneOp::Breakout(rdc, v, bd), None, st);
        }
        #[inline]
        pub(super) fn sms_early_term_none_ext(
            &mut self,
            sms: Option<SmsNode>,
            rdc: &RD_STATS,
            st: &mut PartitionSearchState,
        ) {
            self.prune_ext(PruneOp::EarlyTermNone(rdc), sms, st);
        }
        #[inline]
        pub(super) fn ml_early_term_after_split_ext(
            &mut self,
            sms: Option<SmsNode>,
            b: i64,
            nr: i64,
            sr: i64,
            arr: &mut [i64; 4],
            st: &mut PartitionSearchState,
        ) {
            self.prune_ext(PruneOp::AfterSplit(b, nr, sr, arr), sms, st);
        }
        #[inline]
        pub(super) fn ml_prune_rect_partition_ext(
            &mut self,
            b: i64,
            nr: i64,
            arr: &[i64; 4],
            st: &mut PartitionSearchState,
        ) {
            self.prune_ext(PruneOp::Rect(b, nr, arr), None, st);
        }
        #[inline]
        pub(super) fn prune_ab_partitions_ext(
            &mut self,
            pc: PcNode,
            v: i32,
            b: i64,
            win: Option<&RD_RECT_PART_WIN_INFO>,
            ext: bool,
            st: &mut PartitionSearchState,
        ) -> [i32; 4] {
            let mut ab = [0i32; 4];
            self.prune_ext(PruneOp::Ab(pc, v, b, win, ext, &mut ab), None, st);
            ab
        }
        #[inline]
        pub(super) fn ml_prune_4_partition_ext(
            &mut self,
            pc: i32,
            b: i64,
            st: &mut PartitionSearchState,
            al: &mut [i32; 2],
            v: u32,
        ) {
            self.prune_ext(PruneOp::Four(pc, b, al, v), None, st);
        }

        #[inline]
        pub(super) fn set_tx_size_search_method_ext(&mut self) -> TX_MODE {
            let en = self.rd_cpi(fld!(
                AV1_COMP,
                sf.winner_mode_sf.enable_winner_mode_for_tx_size_srch
            ));
            self.cmd_ext(23, en, 0, 0, BLOCK_4X4, 0, None);
            self.rd_td(fld!(ThreadData, mb.txfm_search_params.tx_mode_search_type))
        }
        #[inline]
        pub(super) fn update_zeromv_rows(
            &mut self,
            mi_row: i32,
            mi_col: i32,
            bsize: BLOCK_SIZE,
            mr: i16,
            mc: i16,
        ) {
            if mi_row < 0 || mi_col < 0 {
                return;
            }
            let (bi, rs, xmis, ymis) = core::zeromv_block_bounds(
                mi_row,
                mi_col,
                bsize,
                self.cfg.mi_rows,
                self.cfg.mi_cols,
            );
            if xmis == 0 || ymis == 0 {
                return;
            }
            assert!(
                self.at_block(mi_row, mi_col, bsize),
                "block of another superblock"
            );
            let (base, cap) = (
                self.rd_cpi(fld!(AV1_COMP, consec_zero_mv)),
                self.rd_cpi(fld!(AV1_COMP, consec_zero_mv_alloc_size))
                    .max(0) as usize,
            );
            for y in 0..ymis {
                let start = bi
                    .checked_add(y.checked_mul(rs).expect("zeromv row overflow"))
                    .expect("zeromv start overflow");
                let end = start.checked_add(xmis).expect("zeromv end overflow");
                assert!(
                    !base.is_null() && end <= cap,
                    "consec_zero_mv out of bounds"
                );
                // SAFETY: `consec_zero_mv[start..end]` is disjointly writable and checked above.
                let row = unsafe { ::core::slice::from_raw_parts_mut(base.add(start), xmis) };
                core::update_zeromv_row(row, mr, mc);
            }
        }

        #[allow(clippy::too_many_arguments)]
        pub(super) fn rd_use_entry(
            &mut self,
            mib: MibPtr,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            rate: &mut i32,
            dist: &mut i64,
            do_recon: i32,
            pc: PcNode,
        ) {
            let (rt, d, written) = core::rd_use_partition(self, mib, r, c, bs, do_recon, pc);
            if written {
                (*rate, *dist) = (rt, d);
            }
        }

        #[allow(clippy::too_many_arguments)]
        pub(super) fn rd_pick_entry(
            &mut self,
            r: i32,
            c: i32,
            bs: BLOCK_SIZE,
            rd_cost: &mut RD_STATS,
            best_rdc: RD_STATS,
            pc: PcNode,
            sms: Option<SmsNode>,
            none_rd: Option<&mut i64>,
            multi_pass_mode: SB_MULTI_PASS_MODE,
            mut win: Option<&mut RD_RECT_PART_WIN_INFO>,
        ) -> bool {
            let (mut out_rdc, mut nr, mut wcopy) =
                (core::invalid_rd_stats(), 0i64, win.as_deref().copied());
            let has_nr = none_rd.is_some();
            let found = core::rd_pick_partition(
                self,
                r,
                c,
                bs,
                &mut out_rdc,
                best_rdc,
                pc,
                sms,
                has_nr.then_some(&mut nr),
                multi_pass_mode,
                wcopy.as_mut(),
            );
            *rd_cost = out_rdc;
            if let Some(n) = none_rd {
                if best_rdc.rdcost >= 0 {
                    *n = nr;
                }
            }
            if let (Some(dst), Some(src)) = (win.as_deref_mut(), wcopy) {
                *dst = src;
            }
            found
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn build_frame_cfg<'a>(
        mi_params: &CommonModeInfoParams,
        cm_scalars: (i32, i32, i32, i32),
        features: &FeatureFlags,
        cur_frame_scalars: (i32, REFERENCE_MODE),
        seg: &segmentation,
        delta_q_info: &DeltaQInfo,
        seq: &SequenceHeader,
        ti: &TileInfo,
        allow_update_cdf: u8,
        sf: &'a SPEED_FEATURES,
        oxcf: &'a AV1EncoderConfig,
        svc: &SVC,
        roi: &aom_roi_map_t,
        rc_scalars: (i32, i32, i32, i32),
        cpi_scalars: (i32, i32, i32, bool, i32, i32),
        f: (i32, bool, bool, i32, i32),
    ) -> core::FrameCfg<'a> {
        core::FrameCfg {
            mi_rows: mi_params.mi_rows,
            mi_cols: mi_params.mi_cols,
            mi_stride: mi_params.mi_stride,
            width: cm_scalars.0,
            height: cm_scalars.1,
            sb_size: seq.sb_size,
            mib_size: seq.mib_size,
            mib_size_log2: seq.mib_size_log2,
            subsampling_x: seq.subsampling_x,
            subsampling_y: seq.subsampling_y,
            bit_depth: seq.bit_depth,
            num_planes: f.0,
            tile_row: ti.tile_row,
            tile_mi_row_start: ti.mi_row_start,
            tile_mi_col_start: ti.mi_col_start,
            allow_update_cdf,
            is_intra_only: f.1,
            base_qindex: cm_scalars.2,
            allow_screen_content_tools: features.allow_screen_content_tools,
            allow_warped_motion: features.allow_warped_motion,
            switchable_motion_mode: features.switchable_motion_mode,
            interp_filter: features.interp_filter,
            cur_frame_force_integer_mv: features.cur_frame_force_integer_mv,
            allow_high_precision_mv: features.allow_high_precision_mv,
            enable_interintra_compound: seq.enable_interintra_compound,
            enable_masked_compound: seq.enable_masked_compound,
            enable_dual_filter: seq.enable_dual_filter,
            skip_mode_flag: cur_frame_scalars.0,
            reference_mode: cur_frame_scalars.1,
            seg_enabled: seg.enabled,
            seg_update_map: seg.update_map,
            segid_preskip: seg.segid_preskip,
            delta_q_present_flag: delta_q_info.delta_q_present_flag,
            delta_lf_present_flag: delta_q_info.delta_lf_present_flag,
            delta_lf_multi: delta_q_info.delta_lf_multi,
            show_frame: cm_scalars.3,
            part_sf: &sf.part_sf,
            rt_sf: &sf.rt_sf,
            inter_sf: &sf.inter_sf,
            part_cfg: &oxcf.part_cfg,
            aq_mode: oxcf.q_cfg.aq_mode,
            oxcf_mode: oxcf.mode,
            oxcf_pass: oxcf.pass,
            oxcf_speed: oxcf.speed,
            tuning: oxcf.tune_cfg.tuning,
            content: oxcf.tune_cfg.content,
            loopfilter_control: oxcf.algo_cfg.loopfilter_control,
            enable_obmc: oxcf.motion_mode_cfg.enable_obmc,
            vaq_refresh: cpi_scalars.0,
            rd_mult_base: cpi_scalars.1,
            cb_delta_rdmult_enabled: cpi_scalars.2,
            has_lossless_segment: cpi_scalars.3,
            use_svc: f.3,
            svc_temporal_layer_id: svc.temporal_layer_id,
            svc_spatial_layer_id: svc.spatial_layer_id,
            svc_number_spatial_layers: svc.number_spatial_layers,
            svc_layer_is_key_frame: f.4,
            roi_enabled: roi.enabled,
            roi_delta_qp_enabled: roi.delta_qp_enabled,
            roi_rdmult_delta_qp: roi.rdmult_delta_qp,
            active_map_enabled: cpi_scalars.4,
            rtc_external_ratectrl: rc_scalars.0,
            rc_frames_since_key: rc_scalars.1,
            rc_high_source_sad: rc_scalars.2,
            rc_is_src_frame_alt_ref: rc_scalars.3,
            ref_frame_flags: cpi_scalars.5,
            allow_intrabc: f.2,
        }
    }
}

pub(crate) use search_env::FrameArea;
use search_env::{MibPtr, ModeCache, PcNode, Pmc, SavedCtx, SearchEnv, SmsNode};

fn validate_offsets_args(bs: BLOCK_SIZE, r: i32, c: i32) -> (i32, i32) {
    c_assert!(
        bs < BLOCK_SIZES_ALL,
        c"bsize < BLOCK_SIZES_ALL",
        c"upstream/aom/av1/encoder/partition_search.c",
        667,
        c"av1_set_offsets_without_segment_id"
    );
    let (w, h) = (
        i32::from(mi_size_wide[bs as usize]),
        i32::from(mi_size_high[bs as usize]),
    );
    c_assert!(
        (c & (w - 1)) == 0 && (r & (h - 1)) == 0,
        c"!(mi_col & (mi_width - 1)) && !(mi_row & (mi_height - 1))",
        c"upstream/aom/av1/encoder/partition_search.c",
        691,
        c"av1_set_offsets_without_segment_id"
    );
    (w, h)
}

// SAFETY: caller guarantees `cb_offset` points to at least 2 writable `u16` elements.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_cb_offsets(cb_offset: *mut u16, y: u16, uv: u16) {
    _ = (
        cb_offset.add(PLANE_TYPE_Y as usize).write(y),
        cb_offset.add(PLANE_TYPE_UV as usize).write(uv),
    );
}

// SAFETY: caller guarantees that `cpi`, `tile`, and `x` are valid, that the frame has a source and a
// current frame buffer, that the tile row of `tile` exists, and that `(r, c, bs)` lies within the
// frame's mode-info grid and plane buffer bounds.
pub unsafe extern "C-unwind" fn av1_set_offsets_without_segment_id(
    cpi: *const AV1_COMP,
    tile: *const TileInfo,
    x: *mut MACROBLOCK,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
) {
    let (w, h) = validate_offsets_args(bs, r, c);
    let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
    let (mip, np, cb) = (
        &raw const (*cm).mi_params,
        av1_num_planes(cm),
        &raw mut (*(*cm).cur_frame).buf,
    );
    let (mr, mc, fw, fh, bp) = (
        (*mip).mi_rows,
        (*mip).mi_cols,
        (*cm).width,
        (*cm).height,
        (*cpi).do_border_pad,
    );
    set_mode_info_offsets(mip, &raw const (*cpi).mbmi_ext_info, x, xd, r, c);
    set_entropy_context(xd, r, c, np);
    let above = (*cm).above_contexts.txfm;
    (*xd).above_txfm_context = (*above.offset((*tile).tile_row as isize)).offset(c as isize);
    (*xd).left_txfm_context =
        (&raw mut (*xd).left_txfm_context_buffer[(r & MAX_MIB_MASK) as usize]).cast();
    av1_setup_dst_planes((*xd).plane.as_mut_ptr(), bs, cb, r, c, 0, np);
    let border = (*cpi).oxcf.border_in_pixels;
    av1_set_mv_limits(mip, &raw mut (*x).mv_limits, r, c, h, w, border);
    set_plane_n4(xd, w, h, np);
    set_mi_row_col(xd, tile, r, h, c, w, mr, mc);
    set_pixels_to_frame_edge(x, w, h, c, r, mc, mr, fw, fh, bp);
    av1_setup_src_planes(x, (*cpi).source, r, c, np, bs);
    (*xd).tile = *tile;
}

// SAFETY: as for `av1_set_offsets_without_segment_id`; in addition, the segment map the frame reads
// has one entry per mode info unit of the frame.
pub unsafe extern "C-unwind" fn av1_set_offsets(
    cpi: *const AV1_COMP,
    tile: *const TileInfo,
    x: *mut MACROBLOCK,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
) {
    let (cm, xd) = (&raw const (*cpi).common, &raw mut (*x).e_mbd);
    av1_set_offsets_without_segment_id(cpi, tile, x, r, c, bs);
    let m = (*xd).mi.read();
    (*m).set_segment_id(0);
    if (*cm).seg.enabled != 0 {
        if (*cpi).vaq_refresh == 0 {
            let map = if (*cm).seg.update_map != 0 {
                (*cpi).enc_seg.map as *const u8
            } else {
                (*cm).last_frame_seg_map
            };
            if !map.is_null() {
                (*m).set_segment_id(get_segment_id(&raw const (*cm).mi_params, map, bs, r, c) as u8);
            }
        }
        av1_init_plane_quantizers(cpi, x, i32::from((*m).segment_id()), 0);
    }
    #[cfg(debug_assertions)]
    {
        (
            (*x).last_set_offsets_loc.mi_row,
            (*x).last_set_offsets_loc.mi_col,
            (*x).last_set_offsets_loc.bsize,
        ) = (r, c, bs);
    }
}

// SAFETY: caller guarantees `cpi`, `td`, `t`, `mib`, `tp`, `rate`, `dist`, and `pc` are valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_rd_use_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    t: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
    rate: *mut i32,
    dist: *mut i64,
    recon: i32,
    pc: *mut PC_TREE,
) {
    let (mut e, m, p, _) = SearchEnv::new(cpi, td, t, tp, mib, pc, ::core::ptr::null_mut(), (r, c));
    e.rd_use_entry(m, r, c, bs, &mut *rate, &mut *dist, recon, p);
}

// SAFETY: caller guarantees `cpi`, `td`, `t`, `mib`, `tp`, and `pc` are valid for `(r, c, bs)`.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_nonrd_use_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    t: *mut TileDataEnc,
    mib: *mut *mut MB_MODE_INFO,
    tp: *mut *mut TokenExtra,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
    pc: *mut PC_TREE,
) {
    let (mut e, m, p, _) = SearchEnv::new(cpi, td, t, tp, mib, pc, ::core::ptr::null_mut(), (r, c));
    core::nonrd_use_partition(&mut e, m, r, c, bs, p);
}

// SAFETY: caller guarantees `cpi`, `td`, `t`, `tp`, `rdc`, `pc`, and optional `sms`/`nr`/`win` are valid.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_rd_pick_partition(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    t: *mut TileDataEnc,
    tp: *mut *mut TokenExtra,
    r: i32,
    c: i32,
    bs: BLOCK_SIZE,
    rdc: *mut RD_STATS,
    best: RD_STATS,
    pc: *mut PC_TREE,
    sms: *mut SIMPLE_MOTION_DATA_TREE,
    nr: *mut i64,
    mp: SB_MULTI_PASS_MODE,
    win: *mut RD_RECT_PART_WIN_INFO,
) -> bool {
    let (mut e, _, p, s) = SearchEnv::new(cpi, td, t, tp, ::core::ptr::null_mut(), pc, sms, (r, c));
    let (r_m, n_m, w_m) = (&mut *rdc, nr.as_mut(), win.as_mut());
    e.rd_pick_entry(r, c, bs, r_m, best, p, s, n_m, mp, w_m)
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
            let mut seq = boxed_zeroed::<SequenceHeader>();
            let mut td = boxed_zeroed::<ThreadData>();
            let mut tile_data = boxed_zeroed::<TileDataEnc>();
            seq.sb_size = BLOCK_64X64;
            seq.mib_size = 16;
            cpi.common.seq_params = &raw mut *seq;
            cpi.common.above_contexts.num_tile_rows = 1;
            cpi.common.above_contexts.num_mi_cols = 16;
            cpi.common.mi_params.mi_rows = 16;
            cpi.common.mi_params.mi_cols = 16;
            cpi.consec_zero_mv = shared.as_mut_ptr();
            cpi.consec_zero_mv_alloc_size = 64;
            // SAFETY: `cpi`, `td`, and `tile_data` are valid and each thread updates
            // strictly its own 4-column half of the 8x8 `consec_zero_mv` map.
            let (mut env, _, _, _) = unsafe {
                SearchEnv::new(
                    &raw mut *cpi,
                    &raw mut *td,
                    &raw mut *tile_data,
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    (0, 0),
                )
            };
            for _ in 0..iters {
                env.update_zeromv_rows(0, tile_col_mi, BLOCK_32X32, 0, mv_col);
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
        let mut seq = boxed_zeroed::<SequenceHeader>();
        let mut fc = boxed_zeroed::<FRAME_CONTEXT>();
        let mut td = boxed_zeroed::<ThreadData>();
        let mut tile_data = boxed_zeroed::<TileDataEnc>();
        let mut above_part_ctx = [0 as PARTITION_CONTEXT; 32];

        // Monotonically decreasing inverted CDF for 10 partition symbols.
        let valid_cdf: [aom_cdf_prob; 11] = [
            29_000, 26_000, 23_000, 20_000, 17_000, 14_000, 11_000, 8_000, 4_000, 0, 0,
        ];
        for row in &mut fc.partition_cdf {
            row[..valid_cdf.len()].copy_from_slice(&valid_cdf);
        }
        for (ctx_idx, costs) in td.mb.mode_costs.partition_cost.iter_mut().enumerate() {
            for (p_idx, slot) in costs.iter_mut().enumerate() {
                *slot = (ctx_idx as i32) * 100 + (p_idx as i32) + 1;
            }
        }
        td.mb.e_mbd.above_partition_context = above_part_ctx.as_mut_ptr();
        cpi.common.seq_params = &raw mut *seq;
        cpi.common.fc = &raw mut *fc;
        cpi.common.above_contexts.num_mi_cols = above_part_ctx.len() as i32;

        // Helper that reborrows `&mut PartitionSearchState` (which previously
        // invalidated a self-referential `state.partition_cost` pointer under
        // Stacked Borrows).
        fn reborrow_and_mutate(state: &mut PartitionSearchState) {
            state.sum_rdc.rate = 0;
            state.found_best_partition = true;
        }

        // 1. Interior block: reads directly from `mode_costs.partition_cost` via real `SearchEnv`.
        // Note: `td.mb.e_mbd.mi` is intentionally null here, also verifying `with_mb` / `query_ext`
        // do not dereference a null/uninitialized `xd.mi` before `av1_set_offsets`.
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        let expected_none;
        let expected_horz4;
        {
            // SAFETY: `cpi`, `td`, and `tile_data` are valid and exclusively owned.
            let (mut env, _, _, _) = unsafe {
                SearchEnv::new(
                    &raw mut *cpi,
                    &raw mut *td,
                    &raw mut *tile_data,
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    (0, 0),
                )
            };
            let mut interior = env.init_part_search_state(0, 0, BLOCK_32X32);
            assert!(!interior.partition_cost.is_null());
            reborrow_and_mutate(&mut interior);
            expected_none =
                env.mode_part_cost(interior.pl_ctx_idx as usize, PARTITION_NONE as usize);
            expected_horz4 =
                env.mode_part_cost(interior.pl_ctx_idx as usize, PARTITION_HORZ_4 as usize);
            assert_eq!(env.read_part_cost(&interior, PARTITION_NONE), expected_none);
            assert_eq!(
                env.read_part_cost(&interior, PARTITION_HORZ_4),
                expected_horz4
            );
        }

        // 2. All three edge-block configurations (bottom edge, right edge, corner).
        for (mi_rows, mi_cols, expect_zero_split) in [(4, 16, false), (16, 4, false), (4, 4, true)]
        {
            cpi.common.mi_params.mi_rows = mi_rows;
            cpi.common.mi_params.mi_cols = mi_cols;
            // SAFETY: `cpi`, `td`, and `tile_data` are valid with initialized `fc.partition_cdf`.
            let (mut env, _, _, _) = unsafe {
                SearchEnv::new(
                    &raw mut *cpi,
                    &raw mut *td,
                    &raw mut *tile_data,
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    ::core::ptr::null_mut(),
                    (0, 0),
                )
            };
            let mut edge = env.init_part_search_state(0, 0, BLOCK_32X32);
            env.set_edge_part_cost(&mut edge);
            assert!(edge.partition_cost.is_null());
            reborrow_and_mutate(&mut edge);
            let horz = env.read_part_cost(&edge, PARTITION_HORZ);
            let vert = env.read_part_cost(&edge, PARTITION_VERT);
            let split = env.read_part_cost(&edge, PARTITION_SPLIT);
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

    #[test]
    fn partition_search_env_new_concurrent_worker_mutation_miri() {
        let mut cpi = boxed_zeroed::<AV1_COMP>();
        let mut ppi = boxed_zeroed::<AV1_PRIMARY>();
        let mut seq = boxed_zeroed::<SequenceHeader>();
        let mut tile_data = boxed_zeroed::<TileDataEnc>();
        let mut td1 = boxed_zeroed::<ThreadData>();
        seq.sb_size = BLOCK_64X64;
        seq.bit_depth = AOM_BITS_8;
        cpi.ppi = &raw mut *ppi;
        cpi.common.seq_params = &raw mut *seq;
        cpi.common.width = 640;
        cpi.common.height = 480;
        cpi.common.mi_params.mi_rows = 120;
        cpi.common.mi_params.mi_cols = 160;
        cpi.common.current_frame.frame_type = INTER_FRAME as FRAME_TYPE;
        cpi.common.quant_params.base_qindex = 96;
        tile_data.tile_info.tile_row = 1;
        tile_data.allow_update_cdf = 1;

        #[derive(Copy, Clone)]
        struct SendPtr<T>(*mut T);
        impl<T> SendPtr<T> {
            fn get(self) -> *mut T {
                self.0
            }
        }
        // SAFETY: test-only wrapper passing disjoint raw pointers into `std::thread::scope`.
        unsafe impl<T> Send for SendPtr<T> {}
        // SAFETY: test-only wrapper sharing disjoint raw pointers across `std::thread::scope`.
        unsafe impl<T> Sync for SendPtr<T> {}

        let cpi_ptr = SendPtr(&raw mut *cpi);
        let td1_ptr = SendPtr(&raw mut *td1);
        let t_ptr = SendPtr(&raw mut *tile_data);
        let barrier = std::sync::Barrier::new(2);

        std::thread::scope(|s| {
            let b_ref = &barrier;
            let worker = s.spawn(move || {
                b_ref.wait();
                for _ in 0..8 {
                    // SAFETY: immutable per-frame fields of `cpi`/`tile_data` are disjoint
                    // from thread 0's mutations to `cpi.td` and `tile_data.row_mt_sync`.
                    let (env, _, _, _) = unsafe {
                        SearchEnv::new(
                            cpi_ptr.get(),
                            td1_ptr.get(),
                            t_ptr.get(),
                            ::core::ptr::null_mut(),
                            ::core::ptr::null_mut(),
                            ::core::ptr::null_mut(),
                            ::core::ptr::null_mut(),
                            (0, 0),
                        )
                    };
                    let cfg = env.frame_cfg();
                    assert_eq!(cfg.width, 640);
                    assert_eq!(cfg.height, 480);
                    assert_eq!(cfg.sb_size, BLOCK_64X64);
                    assert_eq!(cfg.tile_row, 1);
                    assert_eq!(cfg.allow_update_cdf, 1);
                    assert_eq!(cfg.base_qindex, 96);
                    assert!(!cfg.is_intra_only);
                    assert!(!cfg.allow_intrabc);
                }
            });

            barrier.wait();
            for i in 0..8 {
                // SAFETY: thread 0 mutates `cpi.td` and `tile_data.row_mt_sync`, which
                // must not overlap any borrow created by `SearchEnv::new`.
                unsafe {
                    (*cpi_ptr.0).td.mb.qindex = i;
                    (*cpi_ptr.0).td.intrabc_used = i & 1;
                    (*t_ptr.0).row_mt_sync.sync_range = i;
                }
            }
            worker.join().expect("worker panicked");
        });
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
        x.e_mbd.tile.mi_col_end = 32;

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

    fn with_env(f: impl FnOnce(&mut SearchEnv, MibPtr, PcNode)) {
        fn zbox<T>() -> Box<T> {
            // SAFETY: only used with C structs that are valid when zeroed.
            unsafe { Box::<T>::new_zeroed().assume_init() }
        }
        let (mut cpi, mut ppi) = (zbox::<AV1_COMP>(), zbox::<AV1_PRIMARY>());
        let (mut td, mut tdata) = (zbox::<ThreadData>(), zbox::<TileDataEnc>());
        let (mut pc, mut mi) = (zbox::<PC_TREE>(), zbox::<MB_MODE_INFO>());
        let mut grid = [mi.as_mut() as *mut MB_MODE_INFO; 4];
        cpi.ppi = ppi.as_mut();
        cpi.common.seq_params = &raw mut ppi.seq_params;
        let mib = grid.as_mut_ptr();
        cpi.common.mi_params.mi_grid_base = mib;
        cpi.common.mi_params.mi_grid_size = 4;
        td.mb.e_mbd.mi = mib;
        let mut tp = ::core::ptr::null_mut();
        // SAFETY: `cpi`, `td`, `tdata`, `tp`, `grid`, and `pc` are valid disjoint allocations.
        let (mut env, mib, root, _) = unsafe {
            SearchEnv::new(
                cpi.as_mut(),
                td.as_mut(),
                tdata.as_mut(),
                &raw mut tp,
                mib,
                pc.as_mut(),
                ::core::ptr::null_mut(),
                (0, 0),
            )
        };
        f(&mut env, mib, root);
    }

    #[test]
    #[should_panic(expected = "argument out of range")]
    fn encoding_needs_a_loaded_mode_context() {
        with_env(|env, _, _| {
            env.encode_intra_superblock(BLOCK_8X8, 1, 0, 3, 0, false, 0, None);
        });
    }

    #[test]
    #[should_panic(expected = "mib_offset out of MI grid bounds")]
    fn partition_search_mib_offset_rejects_overflow_rule_a_miri() {
        with_env(|env, mib, _| _ = env.mib_offset(mib, i32::MAX));
    }

    #[test]
    #[should_panic(expected = "partition tree node")]
    fn partition_tree_rejects_a_missing_node() {
        with_env(|env, _, root| {
            assert!(!env.pc_is_root(root));
            let child = env.pc_split_child(root, 0);
            env.pc_is_root(child);
        });
    }
}
