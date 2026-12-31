/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/tpl_model.c.

use ::core::ffi::c_void;
use ::core::mem::MaybeUninit;
use ::core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_subtract_block, aom_subtract_block};
use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::aom_alloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::av1_common_int::{av1_num_planes, set_mi_row_col, set_plane_n4};
use crate::av1::common::av1_rtcd::{av1_block_error, av1_highbd_block_error};
use crate::av1::common::blockd::{get_bit_depth_info, is_cur_buf_hbd, is_inter_mode};
use crate::av1::common::common_data::{
    av1_ss_size_lookup, block_size_high, block_size_wide, max_txsize_lookup,
    max_txsize_rect_lookup, mi_size_high, mi_size_high_log2, mi_size_wide, mi_size_wide_log2,
    num_pels_log2_lookup, tx_size_high_unit, txsize_to_bsize,
};
use crate::av1::common::convolve::{get_conv_params, get_conv_params_no_round};
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::mv::{clamp_fullmv, get_fullmv_from_mv, get_mv_from_fullmv};
use crate::av1::common::mvref_common::av1_ref_frame_type;
use crate::av1::common::quant_common::av1_dc_quant_QTX;
use crate::av1::common::reconinter::{av1_init_comp_mode, av1_init_inter_params};
use crate::av1::common::reconintra::av1_predict_intra_block;
use crate::av1::common::scale::av1_setup_scale_factors_for_frame;
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::common::tile_common::av1_tile_init;
use crate::av1::encoder::av1_quantize::{
    av1_frame_init_quantizer, av1_highbd_quantize_fp_facade, av1_quantize_fp_facade,
};
use crate::av1::encoder::encode_strategy::{
    av1_configure_buffer_updates, av1_get_ref_frames, av1_get_refresh_frame_flags,
    av1_get_refresh_ref_frame_map,
};
use crate::av1::encoder::encodeframe_utils::enforce_max_ref_frames;
use crate::av1::encoder::encodemb::av1_setup_quant;
use crate::av1::encoder::encoder::{
    av1_pixels_to_mi, cond_cost_list, get_ref_frame_flags, get_true_pyr_level, init_ref_map_pair,
    is_frame_eligible_for_ref_pruning, is_frame_tpl_eligible, is_one_pass_rt_params,
    is_stat_consumption_stage, ref_frame_priority_order, set_mode_info_offsets,
};
use crate::av1::encoder::ethread::{
    av1_mc_flow_dispenser_mt, av1_tpl_row_mt_sync_read, av1_tpl_row_mt_sync_read_dummy,
    av1_tpl_row_mt_sync_write, av1_tpl_row_mt_sync_write_dummy,
};
use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm;
use crate::av1::encoder::lookahead::av1_lookahead_peek;
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_is_subpelmv_in_range, av1_make_default_fullpel_ms_params,
    av1_make_default_subpel_ms_params, av1_set_mv_col_limits, av1_set_mv_row_limits,
};
use crate::av1::encoder::motion_search_facade::av1_joint_motion_search;
use crate::av1::encoder::ratectrl::{
    av1_compute_qdelta, av1_convert_qindex_to_q, av1_rc_pick_q_and_bounds,
};
use crate::av1::encoder::rd::{
    av1_compute_rd_mult, av1_compute_rd_mult_based_on_qindex, av1_fill_mv_costs,
    av1_set_error_per_bit, av1_set_sad_per_bit, av1_setup_pred_block,
};
use crate::av1::encoder::rdopt::{coded_to_superres_mi, prune_ref_by_selective_ref_frame};
use crate::av1::encoder::reconinter_enc::av1_enc_build_one_inter_predictor;
use crate::av1::encoder::temporal_filter::av1_tf_info_get_filtered_buf;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct center_mv_t {
    pub mv: int_mv,
    pub sad: i32,
}

#[forbid(unsafe_code)]
mod core {
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_ports::bitops::get_msb;
    use crate::av1::common::common_data::{
        mi_size_high, mi_size_high_log2, mi_size_wide, mi_size_wide_log2,
    };
    use crate::av1::encoder::types::*;
    use crate::types::*;

    use super::center_mv_t;

    pub(super) const COMP_REF_FRAMES: [[i32; 2]; 3] = [[0, 4], [0, 6], [3, 6]];

    #[inline]
    pub(super) fn convert_length_to_bsize(length: i32) -> BLOCK_SIZE {
        match length {
            64 => BLOCK_64X64,
            32 => BLOCK_32X32,
            16 => BLOCK_16X16,
            8 => BLOCK_8X8,
            4 => BLOCK_4X4,
            _ => {
                debug_assert!(false, "Invalid block size for tpl model");
                BLOCK_16X16
            }
        }
    }

    #[inline]
    pub(super) fn exp_bounded(v: f64) -> f64 {
        if v > 700.0 {
            f64::MAX
        } else if v < -700.0 {
            0.0
        } else {
            v.exp()
        }
    }

    #[inline]
    pub(super) fn zero_tpl_txfm_stats() -> TplTxfmStats {
        TplTxfmStats {
            ready: 0,
            coeff_num: 256,
            txfm_block_count: 0,
            abs_coeff_sum: [0.0; 256],
            abs_coeff_mean: [0.0; 256],
        }
    }

    #[inline]
    pub(super) fn zero_tpl_dep_stats() -> TplDepStats {
        TplDepStats {
            srcrf_sse: 0,
            srcrf_dist: 0,
            recrf_sse: 0,
            recrf_dist: 0,
            intra_sse: 0,
            intra_dist: 0,
            cmp_recrf_dist: [0; 2],
            mc_dep_rate: 0,
            mc_dep_dist: 0,
            pred_error: [0; 7],
            intra_cost: 0,
            inter_cost: 0,
            srcrf_rate: 0,
            recrf_rate: 0,
            intra_rate: 0,
            cmp_recrf_rate: [0; 2],
            mv: [int_mv { as_int: 0 }; 7],
            ref_frame_index: [-1; 2],
        }
    }

    #[inline]
    pub(super) fn compute_tpl_buffer_dims(
        mi_rows: i32,
        mi_cols: i32,
        block_mis_log2: u8,
        tpl_bsize_1d: u8,
    ) -> (i32, i32, i32) {
        let border_in_pixels = (i32::from(tpl_bsize_1d) + 2 * 4 + ((1 << 5) - 1)) & !((1 << 5) - 1);
        let aligned_cols = (mi_cols + ((1 << (7 - 2)) - 1)) & !((1 << (7 - 2)) - 1);
        let aligned_rows = (mi_rows + ((1 << (7 - 2)) - 1)) & !((1 << (7 - 2)) - 1);
        let width = aligned_cols >> i32::from(block_mis_log2);
        let height = aligned_rows >> i32::from(block_mis_log2);
        (border_in_pixels, width, height)
    }

    #[inline]
    pub(super) fn rate_estimator(qcoeff: &[tran_low_t], scan: &[i16], eob: usize) -> i32 {
        let mut rate_cost = 1i32;
        for &pos in &scan[..eob] {
            let abs_level = qcoeff[pos as usize].unsigned_abs();
            rate_cost += get_msb(abs_level.wrapping_add(1)) + 1 + i32::from(abs_level > 0);
        }
        rate_cost << AV1_PROB_COST_SHIFT
    }

    #[inline]
    pub(super) fn is_alike_mv(
        candidate: MV,
        center_mvs: &[center_mv_t],
        skip_alike_starting_mv: i32,
    ) -> bool {
        const MV_DIFF_THR: [i32; 3] = [1, 8 << 3, 16 << 3];
        let thr = MV_DIFF_THR[skip_alike_starting_mv as usize];
        for entry in center_mvs {
            // SAFETY-free MV unpack: `int_mv` stores `as_mv` fields in low/high 16 bits,
            // but `center_mvs` stores valid `as_mv` via `as_int`. We read `row`/`col` via helper.
            let row = (entry.mv_row_col()).0;
            let col = (entry.mv_row_col()).1;
            if (i32::from(col) - i32::from(candidate.col)).abs() < thr
                && (i32::from(row) - i32::from(candidate.row)).abs() < thr
            {
                return true;
            }
        }
        false
    }

    #[inline]
    pub(super) fn prune_starting_mvs(center_mvs: &mut [center_mv_t], prune_level: i32) -> usize {
        center_mvs.sort_by_key(|entry| entry.sad);
        let mut count = ((4 - prune_level) as usize).min(center_mvs.len());
        if count > 1 {
            let last_sad = center_mvs[count - 1].sad;
            let second_to_last_sad = center_mvs[count - 2].sad;
            if (last_sad - second_to_last_sad) * 5 > second_to_last_sad {
                count -= 1;
            }
        }
        count
    }

    #[inline]
    pub(super) fn finalize_tpl_mode_stats(
        tpl_stats: &mut TplDepStats,
        best_mode: PREDICTION_MODE,
        best_rf_idx: i32,
        best_cmp_rf_idx: i32,
        best_mv: [int_mv; 2],
    ) {
        tpl_stats.recrf_dist = tpl_stats.srcrf_dist.max(tpl_stats.recrf_dist);
        tpl_stats.recrf_rate = tpl_stats.srcrf_rate.max(tpl_stats.recrf_rate);

        if u32::from(best_mode) == NEWMV {
            tpl_stats.mv[best_rf_idx as usize] = best_mv[0];
            tpl_stats.ref_frame_index[0] = best_rf_idx as i8;
            tpl_stats.ref_frame_index[1] = NONE_FRAME as i8;
        } else if u32::from(best_mode) == NEW_NEWMV {
            for k in 0..2 {
                tpl_stats.cmp_recrf_dist[k] = tpl_stats
                    .srcrf_dist
                    .max(tpl_stats.cmp_recrf_dist[k])
                    .min(tpl_stats.recrf_dist);
                tpl_stats.cmp_recrf_rate[k] = tpl_stats
                    .srcrf_rate
                    .max(tpl_stats.cmp_recrf_rate[k])
                    .min(tpl_stats.recrf_rate);
            }
            let r0 = COMP_REF_FRAMES[best_cmp_rf_idx as usize][0];
            let r1 = COMP_REF_FRAMES[best_cmp_rf_idx as usize][1];
            tpl_stats.ref_frame_index[0] = r0 as i8;
            tpl_stats.ref_frame_index[1] = r1 as i8;
            tpl_stats.mv[r0 as usize] = best_mv[0];
            tpl_stats.mv[r1 as usize] = best_mv[1];
        }
    }

    #[inline]
    pub(super) fn clamp_tpl_dep_stats(mut stats: TplDepStats) -> TplDepStats {
        stats.intra_cost = stats.intra_cost.max(1);
        stats.inter_cost = stats.inter_cost.max(1);
        stats.srcrf_dist = stats.srcrf_dist.max(1);
        stats.srcrf_sse = stats.srcrf_sse.max(1);
        stats.recrf_dist = stats.recrf_dist.max(1);
        stats.srcrf_rate = stats.srcrf_rate.max(1);
        stats.recrf_rate = stats.recrf_rate.max(1);
        stats.cmp_recrf_dist[0] = stats.cmp_recrf_dist[0].max(1);
        stats.cmp_recrf_dist[1] = stats.cmp_recrf_dist[1].max(1);
        stats.cmp_recrf_rate[0] = stats.cmp_recrf_rate[0].max(1);
        stats.cmp_recrf_rate[1] = stats.cmp_recrf_rate[1].max(1);
        stats
    }

    #[inline]
    pub(super) fn round_floor(ref_pos: i32, bsize_pix: i32) -> i32 {
        if ref_pos < 0 {
            -(1 + (-ref_pos - 1) / bsize_pix)
        } else {
            ref_pos / bsize_pix
        }
    }

    #[inline]
    pub(super) fn get_overlap_area(
        row_a: i32,
        col_a: i32,
        row_b: i32,
        col_b: i32,
        width: i32,
        height: i32,
    ) -> i32 {
        let min_row = row_a.max(row_b);
        let max_row = (row_a + height).min(row_b + height);
        let min_col = col_a.max(col_b);
        let max_col = (col_a + width).min(col_b + width);
        if min_row < max_row && min_col < max_col {
            (max_row - min_row) * (max_col - min_col)
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn tpl_ptr_pos(mi_row: i32, mi_col: i32, stride: i32, right_shift: u8) -> i32 {
        (mi_row >> i32::from(right_shift)) * stride + (mi_col >> i32::from(right_shift))
    }

    #[inline]
    pub(super) fn delta_rate_cost(
        delta_rate: i64,
        recrf_dist: i64,
        srcrf_dist: i64,
        pix_num: i32,
    ) -> i64 {
        let beta = (srcrf_dist as f64) / (recrf_dist as f64);
        if srcrf_dist <= 128 {
            return delta_rate;
        }
        let shift = TPL_DEP_COST_SCALE_LOG2 + AV1_PROB_COST_SHIFT;
        let dr = ((delta_rate >> shift) as f64) / (pix_num as f64);
        let ln2 = 2.0_f64.ln();
        let log_den = beta.ln() / ln2 + 2.0 * dr;
        if log_den > 10.0_f64.ln() / ln2 {
            let mut rate_cost = ((1.0 / beta).ln() * (pix_num as f64) / ln2 / 2.0) as i64;
            rate_cost <<= shift;
            return rate_cost;
        }
        let num = 2.0_f64.powf(log_den);
        let den = num * beta + (1.0 - beta) * beta;
        let mut rate_cost = ((pix_num as f64) * (num / den).ln() / ln2 / 2.0) as i64;
        rate_cost <<= shift;
        rate_cost
    }

    pub(super) struct TplUpdatePlan {
        pub(super) dist_total: i64,
        pub(super) rate_total: i64,
        pub(super) pix_num: i64,
        pub(super) targets: [Option<(usize, i64)>; 4],
    }

    #[inline]
    pub(super) fn plan_tpl_model_update_b(
        src_stats: &TplDepStats,
        full_mv: FULLPEL_MV,
        mi_row: i32,
        mi_col: i32,
        bsize: BLOCK_SIZE,
        ref_0: usize,
        ref_mi_rows: i32,
        ref_mi_cols: i32,
        ref_stride: i32,
        block_mis_log2: u8,
    ) -> TplUpdatePlan {
        let is_compound = src_stats.ref_frame_index[1] >= 0;
        let ref_pos_row = mi_row * MI_SIZE + i32::from(full_mv.row);
        let ref_pos_col = mi_col * MI_SIZE + i32::from(full_mv.col);
        let bw = 4 << i32::from(mi_size_wide_log2[bsize as usize]);
        let bh = 4 << i32::from(mi_size_high_log2[bsize as usize]);
        let mi_height = i32::from(mi_size_high[bsize as usize]);
        let mi_width = i32::from(mi_size_wide[bsize as usize]);
        let pix_num = bw * bh;
        let grid_pos_row_base = round_floor(ref_pos_row, bh) * bh;
        let grid_pos_col_base = round_floor(ref_pos_col, bw) * bw;

        let cmp_idx = usize::from(ref_0 == 0);
        let srcrf_dist = if is_compound {
            src_stats.cmp_recrf_dist[cmp_idx]
        } else {
            src_stats.srcrf_dist
        };
        let srcrf_rate = i64::from(if is_compound {
            src_stats.cmp_recrf_rate[cmp_idx] << TPL_DEP_COST_SCALE_LOG2
        } else {
            src_stats.srcrf_rate << TPL_DEP_COST_SCALE_LOG2
        });
        let cur_dep_dist = src_stats.recrf_dist - srcrf_dist;
        let mc_dep_dist = ((src_stats.mc_dep_dist as f64)
            * (((src_stats.recrf_dist - srcrf_dist) as f64) / (src_stats.recrf_dist as f64)))
            as i64;
        let delta_rate = i64::from(src_stats.recrf_rate << TPL_DEP_COST_SCALE_LOG2) - srcrf_rate;
        let mc_dep_rate = delta_rate_cost(
            src_stats.mc_dep_rate,
            src_stats.recrf_dist,
            srcrf_dist,
            pix_num,
        );

        let mut targets = [None; 4];
        for block in 0..4i32 {
            let grid_pos_row = grid_pos_row_base + bh * (block >> 1);
            let grid_pos_col = grid_pos_col_base + bw * (block & 1);
            if grid_pos_row >= 0
                && grid_pos_row < ref_mi_rows * MI_SIZE
                && grid_pos_col >= 0
                && grid_pos_col < ref_mi_cols * MI_SIZE
            {
                let overlap_area =
                    get_overlap_area(grid_pos_row, grid_pos_col, ref_pos_row, ref_pos_col, bw, bh);
                let ref_mi_row = round_floor(grid_pos_row, bh) * mi_height;
                let ref_mi_col = round_floor(grid_pos_col, bw) * mi_width;
                let idx = tpl_ptr_pos(ref_mi_row, ref_mi_col, ref_stride, block_mis_log2) as usize;
                targets[block as usize] = Some((idx, i64::from(overlap_area)));
            }
        }
        TplUpdatePlan {
            dist_total: cur_dep_dist + mc_dep_dist,
            rate_total: delta_rate + mc_dep_rate,
            pix_num: i64::from(pix_num),
            targets,
        }
    }

    #[inline]
    pub(super) fn get_gop_length(gf_group_size: i32) -> i32 {
        gf_group_size.min(2 * 48 - 1)
    }

    #[inline]
    pub(super) fn eval_gop_length(beta: &[f64; 2], gop_eval: i32) -> i32 {
        match gop_eval {
            1 => i32::from(beta[0] >= beta[1] + 0.7 && beta[0] > 3.0),
            2 => {
                if beta[0] >= beta[1] + 0.4 && beta[0] > 1.6 {
                    1
                } else if beta[0] < beta[1] + 0.1 || beta[0] <= 1.4 {
                    0
                } else {
                    2
                }
            }
            3 => i32::from(beta[0] > 1.1),
            _ => 2,
        }
    }

    #[inline]
    pub(super) fn skip_tpl_for_frame(
        update_type: FRAME_UPDATE_TYPE,
        layer_depth: i32,
        frame_idx: i32,
        gop_length: i32,
        gop_eval: i32,
        approx_gop_eval: bool,
        reduce_num_frames: bool,
    ) -> bool {
        let num_arf_layers = if gop_eval == 2 { 3 } else { 2 };
        let ut = u32::from(update_type);
        if ut == INTNL_OVERLAY_UPDATE || ut == OVERLAY_UPDATE {
            return true;
        }
        if approx_gop_eval && (layer_depth > num_arf_layers || frame_idx >= gop_length) {
            return true;
        }
        reduce_num_frames && ut == LF_UPDATE && frame_idx < gop_length
    }

    pub(super) fn compute_frame_importance(
        tpl_stats: &[TplDepStats],
        mi_rows: i32,
        mi_cols: i32,
        tpl_stride: i32,
        base_rdmult: i32,
        block_mis_log2: u8,
    ) -> f64 {
        let mut intra_cost_base = 0.0f64;
        let mut mc_dep_cost_base = 0.0f64;
        let mut cbcmp_base = 1.0f64;
        let step = 1i32 << i32::from(block_mis_log2);
        let mut row = 0i32;
        while row < mi_rows {
            let mut col = 0i32;
            while col < mi_cols {
                let idx = tpl_ptr_pos(row, col, tpl_stride, block_mis_log2) as usize;
                let s = &tpl_stats[idx];
                let cbcmp = s.srcrf_dist as f64;
                let mc_dep_delta = ((s.mc_dep_rate * i64::from(base_rdmult) + (1i64 << 9 >> 1))
                    >> 9)
                    + s.mc_dep_dist * (1i64 << RDDIV_BITS);
                let dist_scaled = ((s.recrf_dist << RDDIV_BITS) as f64).max(1.0);
                intra_cost_base += dist_scaled.ln() * cbcmp;
                mc_dep_cost_base += (dist_scaled + (mc_dep_delta as f64)).ln() * cbcmp;
                cbcmp_base += cbcmp;
                col += step;
            }
            row += step;
        }
        ((mc_dep_cost_base - intra_cost_base) / cbcmp_base).exp()
    }

    pub(super) fn compute_tpl_rdmult_scaling_factors(
        tpl_stats: &[TplDepStats],
        mi_rows: i32,
        mi_cols_sr: i32,
        tpl_stride: i32,
        base_rdmult: i32,
        block_mis_log2: u8,
        r0: f64,
        out: &mut [MaybeUninit<f64>],
    ) {
        let num_mi_w = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
        let num_mi_h = i32::from(mi_size_high[BLOCK_16X16 as usize]);
        let num_cols = (mi_cols_sr + num_mi_w - 1) / num_mi_w;
        let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
        let c = 1.2f64;
        let step = 1i32 << i32::from(block_mis_log2);

        for row in 0..num_rows {
            for col in 0..num_cols {
                let mut intra_cost = 0.0f64;
                let mut mc_dep_cost = 0.0f64;
                let mut mi_row = row * num_mi_h;
                while mi_row < (row + 1) * num_mi_h {
                    let mut mi_col = col * num_mi_w;
                    while mi_col < (col + 1) * num_mi_w {
                        if mi_row < mi_rows && mi_col < mi_cols_sr {
                            let idx =
                                tpl_ptr_pos(mi_row, mi_col, tpl_stride, block_mis_log2) as usize;
                            let s = &tpl_stats[idx];
                            let mc_dep_delta =
                                ((s.mc_dep_rate * i64::from(base_rdmult) + (1i64 << 9 >> 1)) >> 9)
                                    + s.mc_dep_dist * (1i64 << RDDIV_BITS);
                            let base_d = (s.recrf_dist << RDDIV_BITS) as f64;
                            intra_cost += base_d;
                            mc_dep_cost += base_d + (mc_dep_delta as f64);
                        }
                        mi_col += step;
                    }
                    mi_row += step;
                }
                let rk = intra_cost / mc_dep_cost;
                out[(row * num_cols + col) as usize].write(rk / r0 + c);
            }
        }
    }

    #[inline]
    pub(super) fn compute_sb_scale_adj(
        log_sum: f64,
        base_block_count: f64,
        orig_rdmult: i32,
        new_rdmult: i32,
    ) -> f64 {
        let scaling_factor = (new_rdmult as f64) / (orig_rdmult as f64);
        exp_bounded(scaling_factor.ln() - log_sum / base_block_count)
    }

    #[inline]
    pub(super) fn scale_sb_rdmult_row(src: &[f64], dst: &mut [MaybeUninit<f64>], scale_adj: f64) {
        for (&val, slot) in src.iter().zip(dst.iter_mut()) {
            slot.write(scale_adj * val);
        }
    }

    #[inline]
    pub(super) fn exponential_entropy(q_step: f64, b: f64) -> f64 {
        let b = b.max(0.0000001);
        let z = exp_bounded(-q_step / b).max(TPL_EPSILON);
        -(1.0 - z).log2() - z * z.log2() / (1.0 - z)
    }

    #[inline]
    pub(super) fn laplace_entropy(q_step: f64, b: f64, zero_bin_ratio: f64) -> f64 {
        let b = b.max(0.0000001);
        let z = exp_bounded(-zero_bin_ratio / 2.0 * q_step / b).max(TPL_EPSILON);
        let h = exponential_entropy(q_step, b);
        -(1.0 - z) * (1.0 - z).log2() - z * z.log2() + z * (h + 1.0)
    }

    #[inline]
    pub(super) fn estimate_coeff_entropy(
        q_step: f64,
        b: f64,
        zero_bin_ratio: f64,
        qcoeff: i32,
    ) -> f64 {
        let b = b.max(0.0000001);
        let abs_qcoeff = qcoeff.abs();
        let z0 = exp_bounded(-zero_bin_ratio / 2.0 * q_step / b).max(TPL_EPSILON);
        if abs_qcoeff == 0 {
            -(1.0 - z0).log2()
        } else {
            let z = exp_bounded(-q_step / b).max(TPL_EPSILON);
            1.0 - z0.log2() - (1.0 - z).log2() - ((abs_qcoeff - 1) as f64) * z.log2()
        }
    }

    #[inline]
    pub(super) fn get_q_index_from_qstep_ratio<F>(
        leaf_qindex: i32,
        qstep_ratio: f64,
        qstep_fn: F,
    ) -> i32
    where
        F: Fn(i32) -> f64,
    {
        let leaf_qstep = qstep_fn(leaf_qindex);
        let target_qstep = leaf_qstep * qstep_ratio;
        let mut qindex = leaf_qindex;
        if qstep_ratio < 1.0 {
            while qindex > 0 {
                if qstep_fn(qindex) <= target_qstep {
                    break;
                }
                qindex -= 1;
            }
        } else {
            while qindex < MAXQ {
                if qstep_fn(qindex) >= target_qstep {
                    break;
                }
                qindex += 1;
            }
        }
        qindex
    }

    #[inline]
    pub(super) fn compute_mv_diff_from_values(cur: MV, up: Option<MV>, left: Option<MV>) -> MV {
        let cur_mag = i32::from(cur.row).abs() + i32::from(cur.col).abs();
        let (up_err, up_diff) = match up {
            Some(u) => {
                let d = MV {
                    row: (i32::from(cur.row) - i32::from(u.row)) as i16,
                    col: (i32::from(cur.col) - i32::from(u.col)) as i16,
                };
                (i32::from(d.row).abs() + i32::from(d.col).abs(), d)
            }
            None => (i32::MAX, MV { row: 0, col: 0 }),
        };
        let (left_err, left_diff) = match left {
            Some(l) => {
                let d = MV {
                    row: (i32::from(cur.row) - i32::from(l.row)) as i16,
                    col: (i32::from(cur.col) - i32::from(l.col)) as i16,
                };
                (i32::from(d.row).abs() + i32::from(d.col).abs(), d)
            }
            None => (i32::MAX, MV { row: 0, col: 0 }),
        };
        if up_err < left_err && up_err < cur_mag {
            up_diff
        } else if left_err < up_err && left_err < cur_mag {
            left_diff
        } else {
            cur
        }
    }

    pub(super) fn compute_mv_entropy_from_counts(
        count_row: &[i32; 500],
        count_col: &[i32; 500],
        n: i32,
    ) -> f64 {
        let mut rate_row = 0.0f64;
        let mut rate_col = 0.0f64;
        let n_f = n as f64;
        for i in 0..500 {
            if count_row[i] != 0 {
                let p = (count_row[i] as f64) / n_f;
                rate_row += (count_row[i] as f64) * -p.log2();
            }
            if count_col[i] != 0 {
                let p = (count_col[i] as f64) / n_f;
                rate_col += (count_col[i] as f64) * -p.log2();
            }
        }
        rate_row + rate_col
    }

    #[inline]
    pub(super) fn record_mv_entropy_sample(
        count_row: &mut [i32; 500],
        count_col: &mut [i32; 500],
        mv: MV,
    ) {
        // Preserves upstream libaom behavior (uses `mv.row` for both histograms).
        let idx = clamp(i32::from(mv.row), 0, 499) as usize;
        count_row[idx] += 1;
        count_col[idx] += 1;
    }
}

impl center_mv_t {
    // Helper used by `core::is_alike_mv` without touching union fields in `mod core`.
    #[inline(always)]
    fn mv_row_col(&self) -> (i16, i16) {
        // SAFETY: `int_mv` is a `#[repr(C)]` union of `as_int: u32` and
        // `as_mv: MV { row: i16, col: i16 }`; all bit patterns are valid.
        let mv = unsafe { self.mv.as_mv };
        (mv.row, mv.col)
    }
}

#[inline]
pub(crate) extern "C-unwind" fn convert_length_to_bsize(length: i32) -> BLOCK_SIZE {
    match length {
        64 | 32 | 16 | 8 | 4 => core::convert_length_to_bsize(length),
        _ => {
            c_assert!(
                false,
                c"0 && \"Invalid block size for tpl model\"",
                c"upstream/aom/av1/encoder/tpl_model.h",
                51,
                c"convert_length_to_bsize"
            );
            BLOCK_16X16
        }
    }
}

// SAFETY: caller guarantees `tpl_tmp_buffers` is valid and its pointers were
// allocated by `tpl_alloc_temp_buffers` or are null.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tpl_dealloc_temp_buffers(tpl_tmp_buffers: *mut TplBuffers) {
    aom_free((*tpl_tmp_buffers).predictor8.cast::<c_void>());
    (*tpl_tmp_buffers).predictor8 = ptr::null_mut();
    aom_free((*tpl_tmp_buffers).src_diff.cast::<c_void>());
    (*tpl_tmp_buffers).src_diff = ptr::null_mut();
    aom_free((*tpl_tmp_buffers).coeff.cast::<c_void>());
    (*tpl_tmp_buffers).coeff = ptr::null_mut();
    aom_free((*tpl_tmp_buffers).qcoeff.cast::<c_void>());
    (*tpl_tmp_buffers).qcoeff = ptr::null_mut();
    aom_free((*tpl_tmp_buffers).dqcoeff.cast::<c_void>());
    (*tpl_tmp_buffers).dqcoeff = ptr::null_mut();
}

// SAFETY: caller guarantees `tpl_tmp_buffers` is writable. Clears pointers
// before allocating so `tpl_dealloc_temp_buffers` on OOM never frees stale
// handles.
#[inline]
pub(crate) unsafe extern "C-unwind" fn tpl_alloc_temp_buffers(
    tpl_tmp_buffers: *mut TplBuffers,
    tpl_bsize_1d: u8,
) -> bool {
    (*tpl_tmp_buffers).predictor8 = ptr::null_mut();
    (*tpl_tmp_buffers).src_diff = ptr::null_mut();
    (*tpl_tmp_buffers).coeff = ptr::null_mut();
    (*tpl_tmp_buffers).qcoeff = ptr::null_mut();
    (*tpl_tmp_buffers).dqcoeff = ptr::null_mut();

    let tpl_block_pels = (i32::from(tpl_bsize_1d) * i32::from(tpl_bsize_1d)) as usize;
    (*tpl_tmp_buffers).predictor8 = aom_memalign(
        32,
        (tpl_block_pels * 2).wrapping_mul(::core::mem::size_of::<u8>()),
    ) as *mut u8;
    (*tpl_tmp_buffers).src_diff = aom_memalign(
        32,
        tpl_block_pels.wrapping_mul(::core::mem::size_of::<i16>()),
    ) as *mut i16;
    (*tpl_tmp_buffers).coeff = aom_memalign(
        32,
        tpl_block_pels.wrapping_mul(::core::mem::size_of::<tran_low_t>()),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).qcoeff = aom_memalign(
        32,
        tpl_block_pels.wrapping_mul(::core::mem::size_of::<tran_low_t>()),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).dqcoeff = aom_memalign(
        32,
        tpl_block_pels.wrapping_mul(::core::mem::size_of::<tran_low_t>()),
    ) as *mut tran_low_t;

    if (*tpl_tmp_buffers).predictor8.is_null()
        || (*tpl_tmp_buffers).src_diff.is_null()
        || (*tpl_tmp_buffers).coeff.is_null()
        || (*tpl_tmp_buffers).qcoeff.is_null()
        || (*tpl_tmp_buffers).dqcoeff.is_null()
    {
        tpl_dealloc_temp_buffers(tpl_tmp_buffers);
        return false;
    }
    true
}

// SAFETY: caller guarantees `tpl_txfm_stats` is valid for writes (it may be
// uninitialized).
pub unsafe extern "C-unwind" fn av1_init_tpl_txfm_stats(tpl_txfm_stats: *mut TplTxfmStats) {
    tpl_txfm_stats.write(core::zero_tpl_txfm_stats());
}

// SAFETY: caller guarantees `x`, `coeff`, `qcoeff`, `dqcoeff`, `eob`,
// `recon_error`, and `sse` are valid for `tx_size`.
#[inline]
unsafe fn get_quantize_error(
    x: *const MACROBLOCK,
    plane: i32,
    coeff: *const tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    tx_size: TX_SIZE,
    eob: *mut u16,
    recon_error: *mut i64,
    sse: *mut i64,
) {
    let p = (&raw const (*x).plane)
        .cast::<MACROBLOCK_PLANE>()
        .offset(plane as isize);
    let xd = &raw const (*x).e_mbd;
    let scan_order = (&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize)
        .cast::<SCAN_ORDER>()
        .offset(DCT_DCT as isize);
    let pix_num =
        1i32 << i32::from(num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize]);
    let shift = if u32::from(tx_size) == TX_32X32 { 0 } else { 2 };
    let mut quant_param: QUANT_PARAM = ::core::mem::zeroed();
    av1_setup_quant(
        tx_size,
        0,
        AV1_XFORM_QUANT_FP as i32,
        0,
        &raw mut quant_param,
    );

    if is_cur_buf_hbd(xd) != 0 {
        av1_highbd_quantize_fp_facade(
            coeff,
            pix_num as isize,
            p,
            qcoeff,
            dqcoeff,
            eob,
            scan_order,
            &raw mut quant_param,
        );
        *recon_error = av1_highbd_block_error.expect("non-null function pointer")(
            coeff,
            dqcoeff,
            pix_num as isize,
            sse,
            (*xd).bd,
        ) >> shift;
    } else {
        av1_quantize_fp_facade(
            coeff,
            pix_num as isize,
            p,
            qcoeff,
            dqcoeff,
            eob,
            scan_order,
            &raw mut quant_param,
        );
        *recon_error = av1_block_error.expect("non-null function pointer")(
            coeff,
            dqcoeff,
            pix_num as isize,
            sse,
        ) >> shift;
    }
    *recon_error = (*recon_error).max(1);
    *sse = (*sse >> shift).max(1);
}

// SAFETY: caller guarantees `ppi` and `mi_params` are valid on the main thread
// with an active `ppi->error.setjmp` handler. Uses raw field projections on
// `tpl_data.tpl_stats_buffer` so the internal `tpl_frame` self-pointer retains
// valid provenance.
pub unsafe extern "C-unwind" fn av1_setup_tpl_buffers(
    ppi: *mut AV1_PRIMARY,
    mi_params: *mut CommonModeInfoParams,
    width: i32,
    height: i32,
    byte_alignment: i32,
    lag_in_frames: i32,
) {
    let seq_params = &raw const (*ppi).seq_params;
    let tpl_data = &raw mut (*ppi).tpl_data;
    (*tpl_data).tpl_stats_block_mis_log2 = 2;
    (*tpl_data).tpl_bsize_1d = 16;
    let block_mis_log2 = (*tpl_data).tpl_stats_block_mis_log2;
    let (border_in_pixels, tpl_w, tpl_h) = core::compute_tpl_buffer_dims(
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
        block_mis_log2,
        (*tpl_data).tpl_bsize_1d,
    );
    (*tpl_data).border_in_pixels = border_in_pixels;
    let alloc_y_plane_only = i32::from((*(*ppi).cpi).sf.tpl_sf.use_y_only_rate_distortion != 0);

    let stats_buf_base = (&raw mut (*tpl_data).tpl_stats_buffer).cast::<TplDepFrame>();
    for frame in 0..(MAX_TPL_FRAME_IDX + REF_FRAMES + 1) as isize {
        let tpl_frame = stats_buf_base.offset(frame);
        (*tpl_frame).is_valid = 0;
        (*tpl_frame).width = tpl_w;
        (*tpl_frame).height = tpl_h;
        (*tpl_frame).stride = tpl_w;
        (*tpl_frame).mi_rows = (*mi_params).mi_rows;
        (*tpl_frame).mi_cols = (*mi_params).mi_cols;
    }
    (*tpl_data).tpl_frame = stats_buf_base.offset((REF_FRAMES + 1) as isize);

    if lag_in_frames <= 1 {
        return;
    }

    c_assert!(
        (*ppi).error.setjmp != 0,
        c"(&ppi->error)->setjmp",
        c"upstream/aom/av1/encoder/tpl_model.c",
        186,
        c"av1_setup_tpl_buffers"
    );
    (*tpl_data).txfm_stats_list = ptr::null_mut();
    (*tpl_data).txfm_stats_list = aom_calloc(
        (2 * 48 + REF_FRAMES + 1) as usize,
        ::core::mem::size_of::<TplTxfmStats>(),
    ) as *mut TplTxfmStats;
    if (*tpl_data).txfm_stats_list.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                &raw mut (*ppi).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_data->txfm_stats_list at %s:%d\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                b"upstream/aom/av1/encoder/tpl_model.c\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                186,
            );
        } else {
            aom_internal_error(
                &raw mut (*ppi).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_data->txfm_stats_list\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
    }

    let rec_pool_base = (&raw mut (*tpl_data).tpl_rec_pool).cast::<YV12_BUFFER_CONFIG>();
    for frame in 0..lag_in_frames as usize {
        c_assert!(
            (*ppi).error.setjmp != 0,
            c"(&ppi->error)->setjmp",
            c"upstream/aom/av1/encoder/tpl_model.c",
            193,
            c"av1_setup_tpl_buffers"
        );
        let f_buf = stats_buf_base.add(frame);
        let stats_count = ((*f_buf).width * (*f_buf).height) as usize;
        (*tpl_data).tpl_stats_pool[frame] = ptr::null_mut();
        (*tpl_data).tpl_stats_pool[frame] =
            aom_calloc(stats_count, ::core::mem::size_of::<TplDepStats>()) as *mut TplDepStats;
        if (*tpl_data).tpl_stats_pool[frame].is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    &raw mut (*ppi).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl_data->tpl_stats_pool[frame] at %s:%d\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                    b"upstream/aom/av1/encoder/tpl_model.c\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                    193,
                );
            } else {
                aom_internal_error(
                    &raw mut (*ppi).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tpl_data->tpl_stats_pool[frame]\0"
                        .as_ptr()
                        .cast::<::core::ffi::c_char>(),
                );
            }
        }
        if aom_alloc_frame_buffer(
            rec_pool_base.add(frame),
            width,
            height,
            (*seq_params).subsampling_x,
            (*seq_params).subsampling_y,
            i32::from((*seq_params).use_highbitdepth),
            (*tpl_data).border_in_pixels,
            byte_alignment,
            false,
            alloc_y_plane_only,
        ) != 0
        {
            aom_internal_error(
                &raw mut (*ppi).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate frame buffer\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
    }

    if aom_alloc_frame_buffer(
        &raw mut (*tpl_data).prev_gop_arf_src,
        width,
        height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        i32::from((*seq_params).use_highbitdepth),
        (*tpl_data).border_in_pixels,
        byte_alignment,
        false,
        alloc_y_plane_only,
    ) != 0
    {
        aom_internal_error(
            &raw mut (*ppi).error,
            AOM_CODEC_MEM_ERROR,
            b"Failed to allocate prev gop arf buffer\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }
    (*tpl_data).prev_gop_arf_disp_order = -1;
}

// SAFETY: caller guarantees valid buffers for `bw x bh` block subtraction,
// forward transform, and SATD.
#[inline]
unsafe fn tpl_get_satd_cost(
    bd_info: BitDepthInfo,
    src_diff: *mut i16,
    diff_stride: i32,
    src: *const u8,
    src_stride: i32,
    dst: *const u8,
    dst_stride: i32,
    coeff: *mut tran_low_t,
    bw: i32,
    bh: i32,
    tx_size: TX_SIZE,
) -> i32 {
    c_assert!(
        bh >= 4 && bw >= 4,
        c"rows >= 4 && cols >= 4",
        c"upstream/aom/av1/encoder/tpl_model.c",
        220,
        c"tpl_subtract_block"
    );
    if bd_info.use_highbitdepth_buf != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            src_diff,
            diff_stride as isize,
            src,
            src_stride as isize,
            dst,
            dst_stride as isize,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            src_diff,
            diff_stride as isize,
            src,
            src_stride as isize,
            dst,
            dst_stride as isize,
        );
    }
    av1_quick_txfm(0, tx_size, bd_info, src_diff, bw, coeff);
    aom_satd_c(coeff, bw * bh)
}

// SAFETY: caller guarantees `x`, temporary transform buffers, and `src`/`dst`
// are valid for `bw x bh` block processing.
#[inline]
unsafe fn txfm_quant_rdcost(
    x: *const MACROBLOCK,
    src_diff: *mut i16,
    diff_stride: i32,
    src: *mut u8,
    src_stride: i32,
    dst: *mut u8,
    dst_stride: i32,
    coeff: *mut tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    bw: i32,
    bh: i32,
    tx_size: TX_SIZE,
    do_recon: i32,
    rate_cost: *mut i32,
    recon_error: *mut i64,
    sse: *mut i64,
) {
    let xd = &raw const (*x).e_mbd;
    let bd_info = get_bit_depth_info(xd);
    let mut eob = 0u16;
    c_assert!(
        bh >= 4 && bw >= 4,
        c"rows >= 4 && cols >= 4",
        c"upstream/aom/av1/encoder/tpl_model.c",
        220,
        c"tpl_subtract_block"
    );
    if bd_info.use_highbitdepth_buf != 0 {
        aom_highbd_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            src_diff,
            diff_stride as isize,
            src,
            src_stride as isize,
            dst,
            dst_stride as isize,
        );
    } else {
        aom_subtract_block.expect("non-null function pointer")(
            bh,
            bw,
            src_diff,
            diff_stride as isize,
            src,
            src_stride as isize,
            dst,
            dst_stride as isize,
        );
    }
    av1_quick_txfm(0, tx_size, bd_info, src_diff, bw, coeff);
    get_quantize_error(
        x,
        0,
        coeff,
        qcoeff,
        dqcoeff,
        tx_size,
        &raw mut eob,
        recon_error,
        sse,
    );
    let pix_num =
        1usize << usize::from(num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize]);
    c_assert!(
        pix_num >= usize::from(eob),
        c"(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size]]) >= eob",
        c"upstream/aom/av1/encoder/tpl_model.c",
        249,
        c"rate_estimator"
    );
    let scan_order = (&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize)
        .cast::<SCAN_ORDER>()
        .offset(DCT_DCT as isize);
    let qcoeff_slice = ::core::slice::from_raw_parts(qcoeff, pix_num);
    let scan_slice = ::core::slice::from_raw_parts((*scan_order).scan, pix_num);
    *rate_cost = core::rate_estimator(qcoeff_slice, scan_slice, usize::from(eob));
    if do_recon != 0 {
        av1_inverse_transform_block(
            xd,
            dqcoeff,
            0,
            DCT_DCT as TX_TYPE,
            tx_size,
            dst,
            dst_stride,
            i32::from(eob),
            0,
        );
    }
}

// SAFETY: may run concurrently across TPL row-MT workers. Uses raw const
// field projections on shared `(*cpi).mv_search_params.search_site_cfg` so
// concurrent workers never form `&mut` over shared arrays.
unsafe fn motion_estimation(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    cur_frame_buf: *mut u8,
    ref_frame_buf: *mut u8,
    stride: i32,
    ref_stride: i32,
    width: i32,
    ref_width: i32,
    bsize: BLOCK_SIZE,
    mut center_mv: MV,
    best_mv: *mut int_mv,
) -> u32 {
    let cm = &raw mut (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let tpl_sf = &raw const (*cpi).sf.tpl_sf;
    let mut best_mv_stats = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut distortion = 0i32;
    let mut sse = 0u32;
    let mut cost_list = [0i32; 5];
    let start_mv = get_fullmv_from_mv(&raw const center_mv);
    (*x).plane[0].src.buf = cur_frame_buf;
    (*x).plane[0].src.stride = stride;
    (*x).plane[0].src.width = width;
    (*xd).plane[0].pre[0].buf = ref_frame_buf;
    (*xd).plane[0].pre[0].stride = ref_stride;
    (*xd).plane[0].pre[0].width = ref_width;

    let step_param = (*tpl_sf).reduce_first_step_size.min(11 - 2);
    let mut search_site_cfg = (&raw const (*cpi).mv_search_params.search_site_cfg
        [SS_CFG_SRC as usize])
        .cast::<search_site_config>();
    if (*search_site_cfg).stride != ref_stride {
        search_site_cfg = (&raw const (*cpi).mv_search_params.search_site_cfg
            [SS_CFG_LOOKAHEAD as usize])
            .cast::<search_site_config>();
    }
    c_assert!(
        (*search_site_cfg).stride == ref_stride,
        c"search_site_cfg->stride == ref_stride",
        c"upstream/aom/av1/encoder/tpl_model.c",
        314,
        c"motion_estimation"
    );

    let mut full_ms_params: FULLPEL_MOTION_SEARCH_PARAMS = ::core::mem::zeroed();
    av1_make_default_fullpel_ms_params(
        &raw mut full_ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        start_mv,
        search_site_cfg,
        (*tpl_sf).search_method,
        0,
    );
    let bestsme = av1_full_pixel_search(
        start_mv,
        &raw mut full_ms_params,
        step_param,
        cond_cost_list(cpi, cost_list.as_mut_ptr()),
        &raw mut (*best_mv).as_fullmv,
        &raw mut best_mv_stats,
        ptr::null_mut(),
    ) as u32;
    if u32::from((*tpl_sf).subpel_force_stop) == FULL_PEL {
        (*best_mv).as_mv = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
        return bestsme;
    }

    let mut ms_params: SUBPEL_MOTION_SEARCH_PARAMS = ::core::mem::zeroed();
    av1_make_default_subpel_ms_params(
        &raw mut ms_params,
        cpi,
        x,
        bsize,
        &raw mut center_mv,
        cost_list.as_mut_ptr(),
    );
    ms_params.forced_stop = (*tpl_sf).subpel_force_stop;
    ms_params.var_params.subpel_search_type = USE_2_TAPS as SUBPEL_SEARCH_TYPE;
    ms_params.mv_cost_params.mv_cost_type = MV_COST_NONE as MV_COST_TYPE;
    best_mv_stats.err_cost = 0;
    let subpel_start_mv = get_mv_from_fullmv(&raw mut (*best_mv).as_fullmv);
    c_assert!(
        av1_is_subpelmv_in_range(&raw mut ms_params.mv_limits, subpel_start_mv) != 0,
        c"av1_is_subpelmv_in_range(&ms_params.mv_limits, subpel_start_mv)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        341,
        c"motion_estimation"
    );
    (*cpi)
        .mv_search_params
        .find_fractional_mv_step
        .expect("non-null function pointer")(
        xd,
        cm,
        &raw mut ms_params,
        subpel_start_mv,
        &raw mut best_mv_stats,
        &raw mut (*best_mv).as_mv,
        &raw mut distortion,
        &raw mut sse,
        ptr::null_mut(),
    ) as u32
}

// SAFETY: caller guarantees `cm`, `x`, temp buffers, `ref_frame_ptr` (when
// inter), and `rec_buffer_pool`/`rec_stride_pool` are valid for the block.
unsafe fn get_rate_distortion(
    rate_cost: *mut i32,
    recon_error: *mut i64,
    pred_error: *mut i64,
    src_diff: *mut i16,
    coeff: *mut tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    cm: *mut AV1_COMMON,
    x: *mut MACROBLOCK,
    ref_frame_ptr: *const *const YV12_BUFFER_CONFIG,
    rec_buffer_pool: &[*mut u8; 3],
    rec_stride_pool: &[i32; 3],
    tx_size: TX_SIZE,
    best_mode: PREDICTION_MODE,
    mi_row: i32,
    mi_col: i32,
    use_y_only_rate_distortion: i32,
    do_recon: i32,
) {
    let seq_params = (*cm).seq_params;
    *rate_cost = 0;
    *recon_error = 1;
    *pred_error = 1;
    let xd = &raw mut (*x).e_mbd;
    let is_compound = i32::from(u32::from(best_mode) == NEW_NEWMV);
    let num_planes = if use_y_only_rate_distortion != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
    let cur_buf = (*xd).cur_buf;
    let src_buffer_pool = [
        (*cur_buf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*cur_buf).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*cur_buf).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    ];
    let src_stride_pool = [
        (*cur_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*cur_buf).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*cur_buf).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let kernel = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);

    for plane in 0..num_planes {
        let p_idx = plane as usize;
        let pd = &raw const (*xd).plane[p_idx];
        let ss_x = (*pd).subsampling_x;
        let ss_y = (*pd).subsampling_y;
        let bsize_plane = av1_ss_size_lookup[txsize_to_bsize[tx_size as usize] as usize]
            [ss_x as usize][ss_y as usize];
        let dst_buffer_stride = rec_stride_pool[p_idx];
        let dst_mb_offset =
            ((mi_row * MI_SIZE * dst_buffer_stride) >> ss_y) + ((mi_col * MI_SIZE) >> ss_x);
        let dst_buffer = rec_buffer_pool[p_idx].offset(dst_mb_offset as isize);

        for ref_0 in 0..(1 + is_compound) {
            if is_inter_mode(best_mode) == 0 {
                av1_predict_intra_block(
                    xd,
                    (*seq_params).sb_size,
                    i32::from((*seq_params).enable_intra_edge_filter),
                    i32::from(block_size_wide[bsize_plane as usize]),
                    i32::from(block_size_high[bsize_plane as usize]),
                    max_txsize_rect_lookup[bsize_plane as usize],
                    best_mode,
                    0,
                    0,
                    FILTER_INTRA_MODES as FILTER_INTRA_MODE,
                    dst_buffer,
                    dst_buffer_stride,
                    dst_buffer,
                    dst_buffer_stride,
                    0,
                    0,
                    plane,
                );
            } else {
                let mut best_mv = (**(*xd).mi).mv[ref_0 as usize];
                let rf_ptr = *ref_frame_ptr.offset(ref_0 as isize);
                let ref_buf = buf_2d {
                    buf: ptr::null_mut(),
                    buf0: (*rf_ptr).c2rust_unnamed_4.buffers[p_idx],
                    width: (*rf_ptr).c2rust_unnamed.widths[usize::from(plane != 0)],
                    height: (*rf_ptr).c2rust_unnamed_0.heights[usize::from(plane != 0)],
                    stride: (*rf_ptr).c2rust_unnamed_3.strides[usize::from(plane != 0)],
                };
                let mut inter_pred_params: InterPredParams = ::core::mem::zeroed();
                av1_init_inter_params(
                    &raw mut inter_pred_params,
                    i32::from(block_size_wide[bsize_plane as usize]),
                    i32::from(block_size_high[bsize_plane as usize]),
                    (mi_row * MI_SIZE) >> ss_y,
                    (mi_col * MI_SIZE) >> ss_x,
                    ss_x,
                    ss_y,
                    (*xd).bd,
                    is_cur_buf_hbd(xd),
                    0,
                    (*xd).block_ref_scale_factors[0],
                    &raw const ref_buf,
                    kernel,
                );
                if is_compound != 0 {
                    av1_init_comp_mode(&raw mut inter_pred_params);
                }
                inter_pred_params.conv_params = get_conv_params_no_round(
                    ref_0,
                    plane,
                    (*xd).tmp_conv_dst,
                    MAX_SB_SIZE,
                    is_compound,
                    (*xd).bd,
                );
                av1_enc_build_one_inter_predictor(
                    dst_buffer,
                    dst_buffer_stride,
                    &raw mut best_mv.as_mv,
                    &raw mut inter_pred_params,
                );
            }
        }

        let src_stride = src_stride_pool[p_idx];
        let src_mb_offset =
            ((mi_row * MI_SIZE * src_stride) >> ss_y) + ((mi_col * MI_SIZE) >> ss_x);
        let mut this_rate = 1i32;
        let mut this_recon_error = 1i64;
        let mut sse = 0i64;
        txfm_quant_rdcost(
            x,
            src_diff,
            i32::from(block_size_wide[bsize_plane as usize]),
            src_buffer_pool[p_idx].offset(src_mb_offset as isize),
            src_stride,
            dst_buffer,
            dst_buffer_stride,
            coeff,
            qcoeff,
            dqcoeff,
            i32::from(block_size_wide[bsize_plane as usize]),
            i32::from(block_size_high[bsize_plane as usize]),
            max_txsize_rect_lookup[bsize_plane as usize],
            do_recon,
            &raw mut this_rate,
            &raw mut this_recon_error,
            &raw mut sse,
        );
        *recon_error += this_recon_error;
        *pred_error += sse;
        *rate_cost += this_rate;
    }
}

// SAFETY: may run concurrently across TPL row-MT workers. Reads shared `cpi` /
// `tpl_data` through raw const pointers only.
#[inline]
unsafe fn get_inter_cost(
    cpi: *const AV1_COMP,
    xd: *mut MACROBLOCKD,
    src_mb_buffer: *const u8,
    src_stride: i32,
    tpl_tmp_buffers: *mut TplBuffers,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    mi_row: i32,
    mi_col: i32,
    rf_idx: i32,
    rfidx_mv: *mut MV,
    use_pred_sad: i32,
) -> i32 {
    let bd_info = get_bit_depth_info(xd);
    let tpl_data = &raw const (*(*cpi).ppi).tpl_data;
    let ref_frame_ptr = (*tpl_data).src_ref_frame[rf_idx as usize];
    let src_diff = (*tpl_tmp_buffers).src_diff;
    let coeff = (*tpl_tmp_buffers).coeff;
    let bw = 4 << i32::from(mi_size_wide_log2[bsize as usize]);
    let bh = 4 << i32::from(mi_size_high_log2[bsize as usize]);

    if u32::from((*cpi).sf.tpl_sf.subpel_force_stop) != FULL_PEL {
        let kernel = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);
        let predictor8 = (*tpl_tmp_buffers).predictor8;
        let predictor = if is_cur_buf_hbd(xd) != 0 {
            ((predictor8 as usize) >> 1) as *mut u8
        } else {
            predictor8
        };
        let ref_buf = buf_2d {
            buf: ptr::null_mut(),
            buf0: (*ref_frame_ptr).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
            width: (*ref_frame_ptr).c2rust_unnamed.c2rust_unnamed.y_width,
            height: (*ref_frame_ptr).c2rust_unnamed_0.c2rust_unnamed.y_height,
            stride: (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        };
        let mut inter_pred_params: InterPredParams = ::core::mem::zeroed();
        av1_init_inter_params(
            &raw mut inter_pred_params,
            bw,
            bh,
            mi_row * MI_SIZE,
            mi_col * MI_SIZE,
            0,
            0,
            (*xd).bd,
            is_cur_buf_hbd(xd),
            0,
            &raw const (*tpl_data).sf,
            &raw const ref_buf,
            kernel,
        );
        inter_pred_params.conv_params = get_conv_params(0, 0, (*xd).bd);
        av1_enc_build_one_inter_predictor(predictor, bw, rfidx_mv, &raw mut inter_pred_params);
        if use_pred_sad != 0 {
            (*(*cpi).ppi).fn_ptr[bsize as usize]
                .sdf
                .expect("non-null function pointer")(
                src_mb_buffer, src_stride, predictor, bw
            ) as i32
        } else {
            tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            )
        }
    } else {
        let ref_stride = (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        let ref_mb_offset = mi_row * MI_SIZE * ref_stride + mi_col * MI_SIZE;
        let ref_mb = (*ref_frame_ptr)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .y_buffer
            .offset(ref_mb_offset as isize);
        let fullmv = get_fullmv_from_mv(rfidx_mv);
        let ref_pos =
            ref_mb.offset((i32::from(fullmv.row) * ref_stride + i32::from(fullmv.col)) as isize);
        if use_pred_sad != 0 {
            (*(*cpi).ppi).fn_ptr[bsize as usize]
                .sdf
                .expect("non-null function pointer")(
                src_mb_buffer, src_stride, ref_pos, ref_stride
            ) as i32
        } else {
            tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                ref_pos,
                ref_stride,
                coeff,
                bw,
                bh,
                tx_size,
            )
        }
    }
}

// SAFETY: may run concurrently across TPL row-MT workers. Uses raw pointers
// into shared `cpi`, `cm`, `tpl_data`, `tpl_frame`, and `tpl_stats_ptr`; reads
// neighboring `tpl_stats_ptr` cells only after row-MT synchronization.
#[inline]
unsafe fn mode_estimation(
    cpi: *mut AV1_COMP,
    tpl_tmp_buffers: *mut TplBuffers,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    tpl_stats: &mut TplDepStats,
) {
    let cm = &raw mut (*cpi).common;
    let tpl_sf = &raw const (*cpi).sf.tpl_sf;
    let xd = &raw mut (*x).e_mbd;
    let bd_info = get_bit_depth_info(xd);
    let tpl_data = &raw const (*(*cpi).ppi).tpl_data;
    let tpl_frame = (*tpl_data).tpl_frame.offset((*tpl_data).frame_idx as isize);
    let block_mis_log2 = (*tpl_data).tpl_stats_block_mis_log2;
    let bw = 4 << i32::from(mi_size_wide_log2[bsize as usize]);
    let bh = 4 << i32::from(mi_size_high_log2[bsize as usize]);
    let mut best_intra_cost = i32::MAX;
    let mut best_mode = DC_PRED as PREDICTION_MODE;

    let cur_buf = (*xd).cur_buf;
    let src_stride = (*cur_buf).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let src_width = (*cur_buf).c2rust_unnamed.c2rust_unnamed.y_width;
    let src_mb_buffer = (*cur_buf)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset((mi_row * MI_SIZE * src_stride + mi_col * MI_SIZE) as isize);

    let rec_pic = (*tpl_frame).rec_picture;
    let dst_buffer_stride = (*rec_pic).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let dst_buffer = (*rec_pic)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset((mi_row * MI_SIZE * dst_buffer_stride + mi_col * MI_SIZE) as isize);
    let use_y_only_rate_distortion = (*tpl_sf).use_y_only_rate_distortion;
    let rec_buffer_pool = [
        (*rec_pic).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*rec_pic).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*rec_pic).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    ];
    let rec_stride_pool = [
        (*rec_pic).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*rec_pic).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*rec_pic).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];

    for plane in 1..MAX_MB_PLANE as usize {
        (*xd).plane[plane].subsampling_x = (*cur_buf).subsampling_x;
        (*xd).plane[plane].subsampling_y = (*cur_buf).subsampling_y;
    }

    let predictor8 = (*tpl_tmp_buffers).predictor8;
    let src_diff = (*tpl_tmp_buffers).src_diff;
    let coeff = (*tpl_tmp_buffers).coeff;
    let qcoeff = (*tpl_tmp_buffers).qcoeff;
    let dqcoeff = (*tpl_tmp_buffers).dqcoeff;
    let predictor = if is_cur_buf_hbd(xd) != 0 {
        ((predictor8 as usize) >> 1) as *mut u8
    } else {
        predictor8
    };
    let mut recon_error = 1i64;
    let mut pred_error = 1i64;
    *tpl_stats = core::zero_tpl_dep_stats();

    let mi_width = i32::from(mi_size_wide[bsize as usize]);
    let mi_height = i32::from(mi_size_high[bsize as usize]);
    set_mode_info_offsets(
        &raw mut (*cpi).common.mi_params,
        &raw mut (*cpi).mbmi_ext_info,
        x,
        xd,
        mi_row,
        mi_col,
    );
    set_mi_row_col(
        xd,
        &raw const (*xd).tile,
        mi_row,
        mi_height,
        mi_col,
        mi_width,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
    );
    set_plane_n4(xd, mi_width, mi_height, av1_num_planes(cm));
    let mbmi = *(*xd).mi;
    (*mbmi).bsize = bsize;
    (*mbmi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
    (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;

    if (*xd).left_available && mi_row + tx_size_high_unit[tx_size as usize] < (*xd).tile.mi_row_end
    {
        if is_cur_buf_hbd(xd) != 0 {
            let dst = CONVERT_TO_SHORTPTR(dst_buffer);
            let pad_val = *dst.offset(((bw - 1) * dst_buffer_stride - 1) as isize);
            for i in 0..bw {
                *dst.offset(((bw + i) * dst_buffer_stride - 1) as isize) = pad_val;
            }
        } else {
            let pad_val = *dst_buffer.offset(((bw - 1) * dst_buffer_stride - 1) as isize);
            for i in 0..bw {
                *dst_buffer.offset(((bw + i) * dst_buffer_stride - 1) as isize) = pad_val;
            }
        }
    }

    let last_intra_mode = if (*tpl_sf).prune_intra_modes != 0 {
        D45_PRED as PREDICTION_MODE
    } else {
        INTRA_MODE_END as PREDICTION_MODE
    };
    let seq_params = (*cm).seq_params;
    let use_pred_sad = (*tpl_frame).use_pred_sad;
    let mut mode = INTRA_MODE_START as PREDICTION_MODE;
    while mode < last_intra_mode {
        av1_predict_intra_block(
            xd,
            (*seq_params).sb_size,
            i32::from((*seq_params).enable_intra_edge_filter),
            i32::from(block_size_wide[bsize as usize]),
            i32::from(block_size_high[bsize as usize]),
            tx_size,
            mode,
            0,
            0,
            FILTER_INTRA_MODES as FILTER_INTRA_MODE,
            dst_buffer,
            dst_buffer_stride,
            predictor,
            bw,
            0,
            0,
            0,
        );
        let intra_cost = if use_pred_sad != 0 {
            (*(*cpi).ppi).fn_ptr[bsize as usize]
                .sdf
                .expect("non-null function pointer")(
                src_mb_buffer, src_stride, predictor, bw
            ) as i32
        } else {
            tpl_get_satd_cost(
                bd_info,
                src_diff,
                bw,
                src_mb_buffer,
                src_stride,
                predictor,
                bw,
                coeff,
                bw,
                bh,
                tx_size,
            )
        };
        if intra_cost < best_intra_cost {
            best_intra_cost = intra_cost;
            best_mode = mode;
        }
        mode = mode.wrapping_add(1);
    }

    if use_pred_sad != 0 {
        av1_predict_intra_block(
            xd,
            (*seq_params).sb_size,
            i32::from((*seq_params).enable_intra_edge_filter),
            i32::from(block_size_wide[bsize as usize]),
            i32::from(block_size_high[bsize as usize]),
            tx_size,
            best_mode,
            0,
            0,
            FILTER_INTRA_MODES as FILTER_INTRA_MODE,
            dst_buffer,
            dst_buffer_stride,
            predictor,
            bw,
            0,
            0,
            0,
        );
        best_intra_cost = tpl_get_satd_cost(
            bd_info,
            src_diff,
            bw,
            src_mb_buffer,
            src_stride,
            predictor,
            bw,
            coeff,
            bw,
            bh,
            tx_size,
        );
    }

    let mut rate_cost = 1i32;
    if (*cpi).use_ducky_encode != 0 {
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ptr::null(),
            &rec_buffer_pool,
            &rec_stride_pool,
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            1,
        );
        tpl_stats.intra_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.intra_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.intra_rate = rate_cost;
    }

    (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
    (*mbmi).set_compound_idx(1);

    let mut best_rf_idx = -1i32;
    let mut best_mv = [int_mv { as_int: INVALID_MV }; 2];
    let mut best_inter_cost = i32::MAX;
    let mut single_mv = [int_mv { as_int: INVALID_MV }; 7];

    for rf_idx in 0..INTER_REFS_PER_FRAME {
        let rf_u = rf_idx as usize;
        if (*tpl_data).ref_frame[rf_u].is_null() || (*tpl_data).src_ref_frame[rf_u].is_null() {
            tpl_stats.mv[rf_u].as_int = INVALID_MV;
            continue;
        }
        let ref_frame_ptr = (*tpl_data).src_ref_frame[rf_u];
        let ref_stride = (*ref_frame_ptr).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        let ref_width = (*ref_frame_ptr).c2rust_unnamed.c2rust_unnamed.y_width;
        let ref_mb = (*ref_frame_ptr)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .y_buffer
            .offset((mi_row * MI_SIZE * ref_stride + mi_col * MI_SIZE) as isize);

        let mut best_rfidx_mv = int_mv { as_int: 0 };
        let mut bestsme = u32::MAX;
        let mut center_mvs = [center_mv_t {
            mv: int_mv { as_int: 0 },
            sad: i32::MAX,
        }; 4];
        let mut refmv_count = 1usize;

        let try_add_neighbor =
            |n_row: i32, n_col: i32, center_mvs: &mut [center_mv_t; 4], refmv_count: &mut usize| {
                let pos = core::tpl_ptr_pos(n_row, n_col, (*tpl_frame).stride, block_mis_log2);
                let cand_mv = (*(*tpl_frame).tpl_stats_ptr.offset(pos as isize)).mv[rf_u];
                if !core::is_alike_mv(
                    cand_mv.as_mv,
                    &center_mvs[..*refmv_count],
                    (*tpl_sf).skip_alike_starting_mv,
                ) {
                    center_mvs[*refmv_count].mv.as_int = cand_mv.as_int;
                    *refmv_count += 1;
                }
            };

        if (*xd).up_available {
            try_add_neighbor(
                mi_row - mi_height,
                mi_col,
                &mut center_mvs,
                &mut refmv_count,
            );
        }
        if (*xd).left_available {
            try_add_neighbor(mi_row, mi_col - mi_width, &mut center_mvs, &mut refmv_count);
        }
        if (*xd).up_available && mi_col + mi_width < (*xd).tile.mi_col_end {
            try_add_neighbor(
                mi_row - mi_height,
                mi_col + mi_width,
                &mut center_mvs,
                &mut refmv_count,
            );
        }

        if (*tpl_sf).prune_starting_mv != 0 && refmv_count > 1 {
            let sdf = (*(*cpi).ppi).fn_ptr[bsize as usize]
                .sdf
                .expect("non-null function pointer");
            for entry in &mut center_mvs[..refmv_count] {
                let mut mv = get_fullmv_from_mv(&raw const entry.mv.as_mv);
                clamp_fullmv(&raw mut mv, &raw const (*x).mv_limits);
                entry.sad = sdf(
                    src_mb_buffer,
                    src_stride,
                    ref_mb.offset((i32::from(mv.row) * ref_stride + i32::from(mv.col)) as isize),
                    ref_stride,
                ) as i32;
            }
            refmv_count = core::prune_starting_mvs(
                &mut center_mvs[..refmv_count],
                (*tpl_sf).prune_starting_mv,
            );
        }

        for entry in &center_mvs[..refmv_count] {
            let mut this_mv = int_mv { as_int: 0 };
            let thissme = motion_estimation(
                cpi,
                x,
                src_mb_buffer,
                ref_mb,
                src_stride,
                ref_stride,
                src_width,
                ref_width,
                bsize,
                entry.mv.as_mv,
                &raw mut this_mv,
            );
            if thissme < bestsme {
                bestsme = thissme;
                best_rfidx_mv = this_mv;
            }
        }

        tpl_stats.mv[rf_u].as_int = best_rfidx_mv.as_int;
        single_mv[rf_u] = best_rfidx_mv;
        let inter_cost = get_inter_cost(
            cpi,
            xd,
            src_mb_buffer,
            src_stride,
            tpl_tmp_buffers,
            bsize,
            tx_size,
            mi_row,
            mi_col,
            rf_idx,
            &raw mut best_rfidx_mv.as_mv,
            use_pred_sad,
        );
        tpl_stats.pred_error[rf_u] = i64::from(inter_cost.max(1));
        if inter_cost < best_inter_cost
            && ((*tpl_data).prev_gop_arf_disp_order < 0
                || (*tpl_data).src_ref_frame[rf_u] != (*tpl_data).ref_frame[rf_u])
        {
            best_rf_idx = rf_idx;
            best_inter_cost = inter_cost;
            best_mv[0].as_int = best_rfidx_mv.as_int;
        }
    }

    if best_inter_cost < i32::MAX && use_pred_sad != 0 {
        c_assert!(
            best_rf_idx != -1,
            c"best_rf_idx != -1",
            c"upstream/aom/av1/encoder/tpl_model.c",
            886,
            c"mode_estimation"
        );
        best_inter_cost = get_inter_cost(
            cpi,
            xd,
            src_mb_buffer,
            src_stride,
            tpl_tmp_buffers,
            bsize,
            tx_size,
            mi_row,
            mi_col,
            best_rf_idx,
            &raw mut best_mv[0].as_mv,
            0,
        );
    }

    if best_rf_idx != -1 && best_inter_cost < best_intra_cost {
        best_mode = NEWMV as PREDICTION_MODE;
        (*mbmi).ref_frame[0] = (best_rf_idx + LAST_FRAME) as MV_REFERENCE_FRAME;
        (*mbmi).mv[0].as_int = best_mv[0].as_int;
    }

    let end_rf = if (*tpl_sf).allow_compound_pred == 0 {
        0
    } else {
        3
    };
    (*xd).mi_row = mi_row;
    (*xd).mi_col = mi_col;
    let mut best_cmp_rf_idx = -1i32;
    let kernel = av1_broadcast_interp_filter(EIGHTTAP_REGULAR);

    for cmp_rf_idx in 0..end_rf {
        let rf_idx0 = core::COMP_REF_FRAMES[cmp_rf_idx][0] as usize;
        let rf_idx1 = core::COMP_REF_FRAMES[cmp_rf_idx][1] as usize;
        if (*tpl_data).ref_frame[rf_idx0].is_null()
            || (*tpl_data).src_ref_frame[rf_idx0].is_null()
            || (*tpl_data).ref_frame[rf_idx1].is_null()
            || (*tpl_data).src_ref_frame[rf_idx1].is_null()
        {
            continue;
        }
        let ref_frame_ptr_0 = [
            (*tpl_data).src_ref_frame[rf_idx0],
            (*tpl_data).src_ref_frame[rf_idx1],
        ];
        (*mbmi).ref_frame[0] = (rf_idx0 as i32 + LAST_FRAME) as MV_REFERENCE_FRAME;
        (*mbmi).ref_frame[1] = (rf_idx1 as i32 + LAST_FRAME) as MV_REFERENCE_FRAME;
        (*mbmi).mode = NEW_NEWMV as PREDICTION_MODE;
        let ref_frame_type = av1_ref_frame_type((&raw const (*mbmi).ref_frame).cast()) as usize;
        let ref_mv_idx = usize::from((*mbmi).ref_mv_idx());
        (*x).mbmi_ext.ref_mv_stack[ref_frame_type][ref_mv_idx].this_mv = single_mv[rf_idx0];
        (*x).mbmi_ext.ref_mv_stack[ref_frame_type][ref_mv_idx].comp_mv = single_mv[rf_idx1];

        let mut yv12_mb: [[buf_2d; 3]; 2] = ::core::mem::zeroed();
        for i in 0..2 {
            av1_setup_pred_block(
                xd,
                yv12_mb[i].as_mut_ptr(),
                ref_frame_ptr_0[i],
                (*xd).block_ref_scale_factors[i],
                (*xd).block_ref_scale_factors[i],
                MAX_MB_PLANE,
            );
            for plane in 0..MAX_MB_PLANE as usize {
                (*xd).plane[plane].pre[i] = yv12_mb[i][plane];
            }
        }

        let mut tmp_mv = [single_mv[rf_idx0], single_mv[rf_idx1]];
        let mut rate_mv = 0i32;
        av1_joint_motion_search(
            cpi,
            x,
            bsize,
            tmp_mv.as_mut_ptr(),
            ptr::null(),
            0,
            &raw mut rate_mv,
            i32::from((*cpi).sf.mv_sf.disable_second_mv == 0),
            NUM_JOINT_ME_REFINE_ITER,
            true,
        );

        for ref_0 in 0..2 {
            let rf = ref_frame_ptr_0[ref_0];
            let ref_buf = buf_2d {
                buf: ptr::null_mut(),
                buf0: (*rf).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                width: (*rf).c2rust_unnamed.c2rust_unnamed.y_width,
                height: (*rf).c2rust_unnamed_0.c2rust_unnamed.y_height,
                stride: (*rf).c2rust_unnamed_3.c2rust_unnamed.y_stride,
            };
            let mut inter_pred_params: InterPredParams = ::core::mem::zeroed();
            av1_init_inter_params(
                &raw mut inter_pred_params,
                bw,
                bh,
                mi_row * MI_SIZE,
                mi_col * MI_SIZE,
                0,
                0,
                (*xd).bd,
                is_cur_buf_hbd(xd),
                0,
                &raw const (*tpl_data).sf,
                &raw const ref_buf,
                kernel,
            );
            av1_init_comp_mode(&raw mut inter_pred_params);
            inter_pred_params.conv_params = get_conv_params_no_round(
                ref_0 as i32,
                0,
                (*xd).tmp_conv_dst,
                MAX_SB_SIZE,
                1,
                (*xd).bd,
            );
            av1_enc_build_one_inter_predictor(
                predictor,
                bw,
                &raw mut tmp_mv[ref_0].as_mv,
                &raw mut inter_pred_params,
            );
        }

        let inter_cost = tpl_get_satd_cost(
            bd_info,
            src_diff,
            bw,
            src_mb_buffer,
            src_stride,
            predictor,
            bw,
            coeff,
            bw,
            bh,
            tx_size,
        );
        if inter_cost < best_inter_cost
            && ((*tpl_data).prev_gop_arf_disp_order < 0
                || ((*tpl_data).src_ref_frame[rf_idx0] != (*tpl_data).ref_frame[rf_idx0]
                    && (*tpl_data).src_ref_frame[rf_idx1] != (*tpl_data).ref_frame[rf_idx1]))
        {
            best_cmp_rf_idx = cmp_rf_idx as i32;
            best_inter_cost = inter_cost;
            best_mv = tmp_mv;
        }
    }

    if best_cmp_rf_idx != -1 && best_inter_cost < best_intra_cost {
        best_mode = NEW_NEWMV as PREDICTION_MODE;
        (*mbmi).ref_frame[0] =
            (core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][0] + LAST_FRAME) as MV_REFERENCE_FRAME;
        (*mbmi).ref_frame[1] =
            (core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][1] + LAST_FRAME) as MV_REFERENCE_FRAME;
    }

    if best_inter_cost < i32::MAX && is_inter_mode(best_mode) != 0 {
        (*mbmi).mv[0].as_int = best_mv[0].as_int;
        (*mbmi).mv[1].as_int = best_mv[1].as_int;
        let ref_frame_ptr_1 = [
            if best_cmp_rf_idx >= 0 {
                (*tpl_data).src_ref_frame
                    [core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][0] as usize]
            } else {
                (*tpl_data).src_ref_frame[best_rf_idx as usize]
            },
            if best_cmp_rf_idx >= 0 {
                (*tpl_data).src_ref_frame
                    [core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][1] as usize]
            } else {
                ptr::null()
            },
        ];
        rate_cost = 1;
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_frame_ptr_1.as_ptr(),
            &rec_buffer_pool,
            &rec_stride_pool,
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0,
        );
        tpl_stats.srcrf_rate = rate_cost;
    }

    best_intra_cost = best_intra_cost.max(1);
    best_inter_cost = best_intra_cost.min(best_inter_cost);
    tpl_stats.inter_cost = best_inter_cost;
    tpl_stats.intra_cost = best_intra_cost;
    tpl_stats.srcrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
    tpl_stats.srcrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;

    if u32::from(best_mode) == NEW_NEWMV {
        let r0 = core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][0] as usize;
        let r1 = core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][1] as usize;
        let ref_pair_0 = [(*tpl_data).ref_frame[r0], (*tpl_data).src_ref_frame[r1]];
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_pair_0.as_ptr(),
            &rec_buffer_pool,
            &rec_stride_pool,
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0,
        );
        tpl_stats.cmp_recrf_dist[0] = recon_error << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.cmp_recrf_rate[0] = rate_cost;

        rate_cost = 0;
        let ref_pair_1 = [(*tpl_data).src_ref_frame[r0], (*tpl_data).ref_frame[r1]];
        get_rate_distortion(
            &raw mut rate_cost,
            &raw mut recon_error,
            &raw mut pred_error,
            src_diff,
            coeff,
            qcoeff,
            dqcoeff,
            cm,
            x,
            ref_pair_1.as_ptr(),
            &rec_buffer_pool,
            &rec_stride_pool,
            tx_size,
            best_mode,
            mi_row,
            mi_col,
            use_y_only_rate_distortion,
            0,
        );
        tpl_stats.cmp_recrf_dist[1] = recon_error << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.cmp_recrf_rate[1] = rate_cost;
    }

    rate_cost = 0;
    if u32::from(best_mode) == D203_PRED
        && (*xd).left_available
        && mi_row + tx_size_high_unit[tx_size as usize] < (*xd).tile.mi_row_end
    {
        let num_planes = if use_y_only_rate_distortion != 0 {
            1
        } else {
            av1_num_planes(cm)
        };
        for plane in 1..num_planes as usize {
            let pd = &raw const (*xd).plane[plane];
            let stride_uv = rec_stride_pool[plane];
            let dst_uv_buffer = rec_buffer_pool[plane].offset(
                (((mi_row * MI_SIZE) >> (*pd).subsampling_y) * stride_uv
                    + ((mi_col * MI_SIZE) >> (*pd).subsampling_x)) as isize,
            );
            let bh_uv = bh >> (*pd).subsampling_y;
            if is_cur_buf_hbd(xd) != 0 {
                let dst_uv = CONVERT_TO_SHORTPTR(dst_uv_buffer);
                let pad_val = *dst_uv.offset(((bh_uv - 1) * stride_uv - 1) as isize);
                for i in 0..bh_uv {
                    *dst_uv.offset(((bh_uv + i) * stride_uv - 1) as isize) = pad_val;
                }
            } else {
                let pad_val = *dst_uv_buffer.offset(((bh_uv - 1) * stride_uv - 1) as isize);
                for i in 0..bh_uv {
                    *dst_uv_buffer.offset(((bh_uv + i) * stride_uv - 1) as isize) = pad_val;
                }
            }
        }
    }

    let ref_frame_ptr_2 = if u32::from(best_mode) == NEW_NEWMV {
        [
            (*tpl_data).ref_frame[core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][0] as usize],
            (*tpl_data).ref_frame[core::COMP_REF_FRAMES[best_cmp_rf_idx as usize][1] as usize],
        ]
    } else if best_rf_idx >= 0 {
        [(*tpl_data).ref_frame[best_rf_idx as usize], ptr::null()]
    } else {
        [ptr::null(), ptr::null()]
    };
    get_rate_distortion(
        &raw mut rate_cost,
        &raw mut recon_error,
        &raw mut pred_error,
        src_diff,
        coeff,
        qcoeff,
        dqcoeff,
        cm,
        x,
        ref_frame_ptr_2.as_ptr(),
        &rec_buffer_pool,
        &rec_stride_pool,
        tx_size,
        best_mode,
        mi_row,
        mi_col,
        use_y_only_rate_distortion,
        1,
    );
    tpl_stats.recrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
    tpl_stats.recrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    tpl_stats.recrf_rate = rate_cost;
    if is_inter_mode(best_mode) == 0 {
        tpl_stats.srcrf_dist = recon_error << TPL_DEP_COST_SCALE_LOG2;
        tpl_stats.srcrf_rate = rate_cost;
        tpl_stats.srcrf_sse = pred_error << TPL_DEP_COST_SCALE_LOG2;
    }
    core::finalize_tpl_mode_stats(tpl_stats, best_mode, best_rf_idx, best_cmp_rf_idx, best_mv);

    let mi_stride = (*cm).mi_params.mi_stride;
    let max_idx = ((*xd).mb_to_right_edge >> (3 + MI_SIZE_LOG2)) + mi_width;
    let max_idy = ((*xd).mb_to_bottom_edge >> (3 + MI_SIZE_LOG2)) + mi_height;
    for idy in 0..mi_height {
        if idy >= max_idy {
            break;
        }
        for idx in 0..mi_width {
            if idx >= max_idx {
                break;
            }
            *(*xd).mi.offset((idx + idy * mi_stride) as isize) = mbmi;
        }
    }
}

pub extern "C-unwind" fn av1_get_overlap_area(
    row_a: i32,
    col_a: i32,
    row_b: i32,
    col_b: i32,
    width: i32,
    height: i32,
) -> i32 {
    core::get_overlap_area(row_a, col_a, row_b, col_b, width, height)
}

pub extern "C-unwind" fn av1_tpl_ptr_pos(
    mi_row: i32,
    mi_col: i32,
    stride: i32,
    right_shift: u8,
) -> i32 {
    core::tpl_ptr_pos(mi_row, mi_col, stride, right_shift)
}

pub extern "C-unwind" fn av1_delta_rate_cost(
    delta_rate: i64,
    recrf_dist: i64,
    srcrf_dist: i64,
    pix_num: i32,
) -> i64 {
    core::delta_rate_cost(delta_rate, recrf_dist, srcrf_dist, pix_num)
}

// SAFETY: caller guarantees `tpl_data` is valid on the main thread with
// initialized `tpl_frame` buffers for `frame_idx` and its referenced frames.
unsafe fn mc_flow_synthesizer(
    tpl_data: *mut TplParams,
    frame_idx: i32,
    mi_rows: i32,
    mi_cols: i32,
) {
    if frame_idx == 0 {
        return;
    }
    let bsize = convert_length_to_bsize(i32::from((*tpl_data).tpl_bsize_1d));
    let mi_height = i32::from(mi_size_high[bsize as usize]);
    let mi_width = i32::from(mi_size_wide[bsize as usize]);
    let block_mis_log2 = (*tpl_data).tpl_stats_block_mis_log2;
    c_assert!(
        mi_height == (1 << i32::from(block_mis_log2)),
        c"mi_height == (1 << tpl_data->tpl_stats_block_mis_log2)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        1647,
        c"mc_flow_synthesizer"
    );
    c_assert!(
        mi_width == (1 << i32::from(block_mis_log2)),
        c"mi_width == (1 << tpl_data->tpl_stats_block_mis_log2)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        1648,
        c"mc_flow_synthesizer"
    );

    let tpl_frame_base = (*tpl_data).tpl_frame;
    let cur_frame = tpl_frame_base.offset(frame_idx as isize);
    let cur_ptr = (*cur_frame).tpl_stats_ptr;
    let base_stride = (*tpl_frame_base).stride;

    let mut mi_row = 0i32;
    while mi_row < mi_rows {
        let mut mi_col = 0i32;
        while mi_col < mi_cols {
            let pos = core::tpl_ptr_pos(mi_row, mi_col, base_stride, block_mis_log2);
            let src_stats = *cur_ptr.offset(pos as isize);
            for ref_0 in 0..2usize {
                let ref_frame_index = i32::from(src_stats.ref_frame_index[ref_0]);
                if ref_frame_index < 0 {
                    continue;
                }
                let ref_map_idx = (*cur_frame).ref_map_index[ref_frame_index as usize];
                if ref_map_idx < 0 {
                    continue;
                }
                let ref_tpl_frame = tpl_frame_base.offset(ref_map_idx as isize);
                let ref_stats_ptr = (*ref_tpl_frame).tpl_stats_ptr;
                let full_mv =
                    get_fullmv_from_mv(&raw const src_stats.mv[ref_frame_index as usize].as_mv);
                let plan = core::plan_tpl_model_update_b(
                    &src_stats,
                    full_mv,
                    mi_row,
                    mi_col,
                    bsize,
                    ref_0,
                    (*ref_tpl_frame).mi_rows,
                    (*ref_tpl_frame).mi_cols,
                    (*ref_tpl_frame).stride,
                    block_mis_log2,
                );
                for target in plan.targets.into_iter().flatten() {
                    let (idx, overlap_area) = target;
                    let des_stats = ref_stats_ptr.add(idx);
                    (*des_stats).mc_dep_dist += plan.dist_total * overlap_area / plan.pix_num;
                    (*des_stats).mc_dep_rate += plan.rate_total * overlap_area / plan.pix_num;
                }
            }
            mi_col += mi_width;
        }
        mi_row += mi_height;
    }
}

// SAFETY: may run concurrently across TPL row-MT workers for distinct `mi_row`
// values. Uses raw pointers into shared `cpi`, `cm`, `tpl_data`, `tpl_frame`,
// and `tpl_row_mt`; writes strictly the `(mi_row, mi_col)` cell in
// `(*tpl_frame).tpl_stats_ptr`.
pub unsafe extern "C-unwind" fn av1_mc_flow_dispenser_row(
    cpi: *mut AV1_COMP,
    _tpl_txfm_stats: *mut TplTxfmStats,
    tpl_tmp_buffers: *mut TplBuffers,
    x: *mut MACROBLOCK,
    mi_row: i32,
    bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
) {
    let cm = &raw const (*cpi).common;
    let mt_info = &raw const (*cpi).mt_info;
    let tpl_row_mt = &raw const (*mt_info).tpl_row_mt;
    let mi_params = &raw const (*cm).mi_params;
    let mi_width = i32::from(mi_size_wide[bsize as usize]);
    let tpl_data = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_frame = (*tpl_data).tpl_frame.offset((*tpl_data).frame_idx as isize);
    let xd = &raw mut (*x).e_mbd;
    let w_log2 = i32::from(mi_size_wide_log2[bsize as usize]);
    let h_log2 = i32::from(mi_size_high_log2[bsize as usize]);
    let tplb_cols_in_tile = ((*mi_params).mi_cols + (1 << w_log2 >> 1)) >> w_log2;
    let tplb_row = (mi_row + (1 << h_log2 >> 1)) >> h_log2;
    let block_mis_log2 = (*tpl_data).tpl_stats_block_mis_log2;
    c_assert!(
        i32::from(mi_size_high[bsize as usize]) == (1 << i32::from(block_mis_log2)),
        c"mi_size_high[bsize] == (1 << block_mis_log2)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        1559,
        c"av1_mc_flow_dispenser_row"
    );
    c_assert!(
        i32::from(mi_size_wide[bsize as usize]) == (1 << i32::from(block_mis_log2)),
        c"mi_size_wide[bsize] == (1 << block_mis_log2)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        1560,
        c"av1_mc_flow_dispenser_row"
    );

    let sync_read = (*tpl_row_mt)
        .sync_read_ptr
        .expect("non-null function pointer");
    let sync_write = (*tpl_row_mt)
        .sync_write_ptr
        .expect("non-null function pointer");
    let has_workers = (*mt_info).num_workers > 1;
    let border_in_pixels = (*tpl_data).border_in_pixels;
    let tpl_stats_ptr = (*tpl_frame).tpl_stats_ptr;
    let tpl_stride = (*tpl_frame).stride;

    let mut mi_col = 0i32;
    let mut tplb_col_in_tile = 0i32;
    while mi_col < (*mi_params).mi_cols {
        sync_read(&raw mut (*tpl_data).tpl_mt_sync, tplb_row, tplb_col_in_tile);
        if has_workers {
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*tpl_row_mt).mutex_));
            let tpl_mt_exit = (*tpl_row_mt).tpl_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*tpl_row_mt).mutex_));
            if tpl_mt_exit {
                return;
            }
        }
        let mut tpl_stats = core::zero_tpl_dep_stats();
        av1_set_mv_col_limits(
            mi_params,
            &raw mut (*x).mv_limits,
            mi_col,
            mi_width,
            border_in_pixels,
        );
        (*xd).mb_to_left_edge = -(mi_col * (1 << 2) * 8);
        (*xd).mb_to_right_edge = ((*mi_params).mi_cols - mi_width - mi_col) * 8;
        mode_estimation(
            cpi,
            tpl_tmp_buffers,
            x,
            mi_row,
            mi_col,
            bsize,
            tx_size,
            &mut tpl_stats,
        );
        let store_idx = core::tpl_ptr_pos(mi_row, mi_col, tpl_stride, block_mis_log2);
        tpl_stats_ptr
            .offset(store_idx as isize)
            .write(core::clamp_tpl_dep_stats(tpl_stats));

        sync_write(
            &raw mut (*tpl_data).tpl_mt_sync,
            tplb_row,
            tplb_col_in_tile,
            tplb_cols_in_tile,
        );
        mi_col += mi_width;
        tplb_col_in_tile += 1;
    }
}

// SAFETY: caller guarantees `tpl_data` is valid on the main thread. Uses raw
// field projections on `tpl_stats_buffer` so `tpl_frame` self-pointer stays valid.
pub unsafe extern "C-unwind" fn av1_init_tpl_stats(tpl_data: *mut TplParams) {
    (*tpl_data).ready = 0;
    (*tpl_data).tpl_stats_block_mis_log2 = 2;
    (*tpl_data).tpl_bsize_1d = 16;
    let stats_buf_base = (&raw mut (*tpl_data).tpl_stats_buffer).cast::<TplDepFrame>();
    for frame_idx in 0..(MAX_TPL_FRAME_IDX + REF_FRAMES + 1) as isize {
        (*stats_buf_base.offset(frame_idx)).is_valid = 0;
    }
    for frame_idx in 0..MAX_LAG_BUFFERS as usize {
        let pool_ptr = (*tpl_data).tpl_stats_pool[frame_idx];
        if !pool_ptr.is_null() {
            let f_buf = stats_buf_base.add(frame_idx);
            let count = ((*f_buf).height * (*f_buf).width) as usize;
            pool_ptr.write_bytes(0, count);
        }
    }
}

// SAFETY: caller guarantees `tpl_data` is initialized (if `ready != 0`,
// `tpl_frame` covers `0..MAX_TPL_FRAME_IDX`).
pub unsafe extern "C-unwind" fn av1_tpl_stats_ready(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
) -> i32 {
    if (*tpl_data).ready == 0 || gf_frame_index >= MAX_TPL_FRAME_IDX {
        return 0;
    }
    i32::from((*(*tpl_data).tpl_frame.offset(gf_frame_index as isize)).is_valid)
}

// SAFETY: caller guarantees `cpi` and `frame_params` are valid on the main thread.
pub unsafe extern "C-unwind" fn av1_tpl_preload_rc_estimate(
    cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) {
    let cm = &raw mut (*cpi).common;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let mut bottom_index = 0i32;
    let mut top_index = 0i32;
    if (*cpi).use_ducky_encode != 0 {
        return;
    }
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    for gf_index in i32::from((*cpi).gf_frame_index)..(*gf_group).size {
        let gi = gf_index as usize;
        (*cm).current_frame.frame_type = (*gf_group).frame_type[gi];
        let ut = u32::from((*gf_group).update_type[gi]);
        (*cm).show_frame = i32::from(ut != ARF_UPDATE && ut != INTNL_ARF_UPDATE);
        (*gf_group).q_val[gi] = av1_rc_pick_q_and_bounds(
            cpi,
            (*cm).width,
            (*cm).height,
            gf_index,
            &raw mut bottom_index,
            &raw mut top_index,
        );
    }
}

// SAFETY: caller guarantees `tpl_data` is ready and `gf_frame_index` refers to
// an initialized `TplDepFrame` with valid `tpl_stats_ptr`.
unsafe fn get_frame_importance(tpl_data: *const TplParams, gf_frame_index: i32) -> f64 {
    let tpl_frame = (*tpl_data).tpl_frame.offset(gf_frame_index as isize);
    let len = ((*tpl_frame).height * (*tpl_frame).stride) as usize;
    let stats_slice = if len > 0 {
        ::core::slice::from_raw_parts((*tpl_frame).tpl_stats_ptr, len)
    } else {
        &[]
    };
    core::compute_frame_importance(
        stats_slice,
        (*tpl_frame).mi_rows,
        (*tpl_frame).mi_cols,
        (*tpl_frame).stride,
        (*tpl_frame).base_rdmult,
        (*tpl_data).tpl_stats_block_mis_log2,
    )
}

// SAFETY: caller guarantees `cpi` and `frame_params` are valid on the main
// thread with `gf_frame_index == 0`.
pub unsafe extern "C-unwind" fn av1_tpl_setup_stats(
    cpi: *mut AV1_COMP,
    gop_eval: i32,
    frame_params: *const EncodeFrameParams,
) -> i32 {
    c_assert!(
        (*cpi).gf_frame_index == 0,
        c"cpi->gf_frame_index == 0",
        c"upstream/aom/av1/encoder/tpl_model.c",
        2107,
        c"av1_tpl_setup_stats"
    );
    let cm = &raw mut (*cpi).common;
    let mt_info = &raw mut (*cpi).mt_info;
    let tpl_row_mt = &raw mut (*mt_info).tpl_row_mt;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let mut this_frame_params = *frame_params;
    let tpl_data = &raw mut (*(*cpi).ppi).tpl_data;
    let approx_gop_eval = gop_eval > 1;

    if (*cpi).superres_mode != AOM_SUPERRES_NONE {
        c_assert!(
            (*cpi).superres_mode != AOM_SUPERRES_AUTO,
            c"cpi->superres_mode != AOM_SUPERRES_AUTO",
            c"upstream/aom/av1/encoder/tpl_model.c",
            2117,
            c"av1_tpl_setup_stats"
        );
        av1_init_tpl_stats(tpl_data);
        return 0;
    }

    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    for gf_index in i32::from((*cpi).gf_frame_index)..(*gf_group).size {
        let gi = gf_index as usize;
        (*cm).current_frame.frame_type = (*gf_group).frame_type[gi];
        av1_configure_buffer_updates(
            cpi,
            &raw mut this_frame_params.refresh_frame,
            (*gf_group).update_type[gi],
            (*gf_group).refbuf_state[gi],
            0,
        );
        (*cpi).refresh_frame = this_frame_params.refresh_frame;
    }

    // Initialize GOP frames for TPL.
    let mut pframe_qindex = 0i32;
    let mut leaf_frame_qindex = 0i32;
    let mut ref_frame_map_pairs = [RefFrameMapPair {
        pyr_level: 0,
        disp_order: 0,
    }; 8];
    init_ref_map_pair(cpi, ref_frame_map_pairs.as_mut_ptr());
    let mut remapped_ref_idx = [0i32; 8];
    let mut fp_copy = *frame_params;
    let mut ref_picture_map = [0i32; 8];
    let mut has_prev_arf = false;
    let tpl_frame_base = (*tpl_data).tpl_frame;

    for i in 0..REF_FRAMES as usize {
        let slot = tpl_frame_base.offset(-(i as isize) - 1);
        if u32::from(fp_copy.frame_type) == KEY_FRAME {
            (*slot).gf_picture = ptr::null();
            (*slot).rec_picture = ptr::null_mut();
            (*slot).frame_display_index = 0;
        } else {
            let ref_buf = (*cm).ref_frame_map[i];
            if i64::from((*ref_buf).display_order_hint) == (*tpl_data).prev_gop_arf_disp_order {
                (*slot).gf_picture = &raw const (*tpl_data).prev_gop_arf_src;
                (*slot).rec_picture = &raw mut (*tpl_data).prev_gop_arf_tpl_recon;
                has_prev_arf = true;
            } else {
                (*slot).gf_picture = &raw const (*ref_buf).buf;
                (*slot).rec_picture = &raw mut (*ref_buf).buf;
            }
            (*slot).frame_display_index = (*ref_buf).display_order_hint;
        }
        ref_picture_map[i] = -(i as i32) - 1;
    }
    if u32::from(fp_copy.frame_type) != KEY_FRAME && !has_prev_arf {
        (*tpl_data).prev_gop_arf_disp_order = -1;
    }

    let mut tpl_gf_group_frames = 0i32;
    let mut gf_index = 0i32;
    let mut process_frame_count = 0usize;
    let gop_length = core::get_gop_length((*gf_group).size);
    let rec_pool_base = (&raw mut (*tpl_data).tpl_rec_pool).cast::<YV12_BUFFER_CONFIG>();

    while gf_index < gop_length {
        let gi = gf_index as usize;
        let tpl_frame = tpl_frame_base.offset(gf_index as isize);
        let frame_update_type = (*gf_group).update_type[gi];
        let ut = u32::from(frame_update_type);
        let lookahead_index =
            i32::from((*gf_group).cur_frame_idx[gi]) + i32::from((*gf_group).arf_src_offset[gi]);
        fp_copy.show_frame = i32::from(ut != ARF_UPDATE && ut != INTNL_ARF_UPDATE);
        fp_copy.show_existing_frame = i32::from(ut == INTNL_OVERLAY_UPDATE || ut == OVERLAY_UPDATE);
        fp_copy.frame_type = (*gf_group).frame_type[gi];

        if ut == LF_UPDATE {
            pframe_qindex = (*gf_group).q_val[gi];
            leaf_frame_qindex = pframe_qindex;
            if (*cpi).oxcf.rc_cfg.mode == AOM_VBR {
                let bit_depth = (*(*cm).seq_params).bit_depth;
                let q_val = av1_convert_qindex_to_q(pframe_qindex, bit_depth);
                let qindex_ratio = (pframe_qindex as f64) / (MAXQ as f64);
                let qstep_ratio = 1.0 - qindex_ratio * qindex_ratio * 0.5;
                let delta_qindex =
                    av1_compute_qdelta(&raw mut (*cpi).rc, q_val, q_val * qstep_ratio, bit_depth);
                pframe_qindex = (pframe_qindex + delta_qindex).clamp(120, 220);
            }
        }

        let buf = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            lookahead_index,
            (*cpi).compressor_stage,
        );
        if buf.is_null() {
            break;
        }
        (*tpl_frame).gf_picture = &raw const (*buf).img;
        let mut frame_diff = FRAME_DIFF { sum: 0, sse: 0 };
        let tf_buf = av1_tf_info_get_filtered_buf(
            &raw mut (*(*cpi).ppi).tf_info,
            gf_index,
            &raw mut frame_diff,
        );
        if !tf_buf.is_null() {
            (*tpl_frame).gf_picture = tf_buf;
        }
        (*tpl_frame).frame_display_index =
            (lookahead_index as u32).wrapping_add((*cm).current_frame.frame_number);
        c_assert!(
            (*buf).display_idx == (*cpi).frame_index_set.show_frame_count + lookahead_index,
            c"buf->display_idx == cpi->frame_index_set.show_frame_count + lookahead_index",
            c"upstream/aom/av1/encoder/tpl_model.c",
            1761,
            c"init_gop_frames_for_tpl"
        );
        if ut != OVERLAY_UPDATE && ut != INTNL_OVERLAY_UPDATE {
            (*tpl_frame).rec_picture = rec_pool_base.add(process_frame_count);
            (*tpl_frame).tpl_stats_ptr = (*tpl_data).tpl_stats_pool[process_frame_count];
            process_frame_count += 1;
        }

        let true_disp = (*tpl_frame).frame_display_index as i32;
        av1_get_ref_frames(
            ref_frame_map_pairs.as_mut_ptr(),
            true_disp,
            cpi,
            gf_index,
            0,
            remapped_ref_idx.as_mut_ptr(),
        );
        let mut refresh_mask = av1_get_refresh_frame_flags(
            cpi,
            &raw mut fp_copy,
            frame_update_type,
            gf_index,
            true_disp,
            ref_frame_map_pairs.as_mut_ptr(),
        );
        if (*gf_group).is_frame_non_ref[gi] {
            refresh_mask = 0;
        }
        let refresh_frame_map_index = av1_get_refresh_ref_frame_map(refresh_mask);
        if refresh_frame_map_index < REF_FRAMES && refresh_frame_map_index != INVALID_IDX {
            let ridx = refresh_frame_map_index as usize;
            ref_frame_map_pairs[ridx].disp_order = true_disp.max(0);
            ref_frame_map_pairs[ridx].pyr_level = get_true_pyr_level(
                (*gf_group).layer_depth[gi],
                true_disp,
                (*gf_group).max_layer_depth,
            );
        }
        for i in 0..INTER_REFS_PER_FRAME as usize {
            (*tpl_frame).ref_map_index[i] = ref_picture_map[remapped_ref_idx[i] as usize];
        }
        if refresh_mask != 0 {
            ref_picture_map[refresh_frame_map_index as usize] = gf_index;
        }
        tpl_gf_group_frames += 1;
        gf_index += 1;
    }

    let tpl_extend = (*cpi).oxcf.gf_cfg.lag_in_frames - MAX_GF_INTERVAL;
    let extend_frame_length =
        tpl_extend.min((*cpi).rc.frames_to_key - (*(*cpi).ppi).p_rc.baseline_gf_interval);
    let mut extend_frame_count = 0i32;
    let last_gi = (gop_length - 1) as usize;
    let mut frame_display_index = i32::from((*gf_group).cur_frame_idx[last_gi])
        + i32::from((*gf_group).arf_src_offset[last_gi])
        + 1;
    while gf_index < MAX_TPL_FRAME_IDX && extend_frame_count < extend_frame_length {
        let gi = gf_index as usize;
        let tpl_frame = tpl_frame_base.offset(gf_index as isize);
        let frame_update_type = LF_UPDATE as FRAME_UPDATE_TYPE;
        fp_copy.show_frame = 1;
        fp_copy.show_existing_frame = 0;
        fp_copy.frame_type = INTER_FRAME as FRAME_TYPE;
        let buf = av1_lookahead_peek(
            (*(*cpi).ppi).lookahead,
            frame_display_index,
            (*cpi).compressor_stage,
        );
        if buf.is_null() {
            break;
        }
        (*tpl_frame).gf_picture = &raw const (*buf).img;
        (*tpl_frame).rec_picture = rec_pool_base.add(process_frame_count);
        (*tpl_frame).tpl_stats_ptr = (*tpl_data).tpl_stats_pool[process_frame_count];
        (*tpl_frame).frame_display_index =
            (frame_display_index as u32).wrapping_add((*cm).current_frame.frame_number);
        process_frame_count += 1;
        (*gf_group).update_type[gi] = frame_update_type;
        (*gf_group).q_val[gi] = leaf_frame_qindex;

        let true_disp = (*tpl_frame).frame_display_index as i32;
        av1_get_ref_frames(
            ref_frame_map_pairs.as_mut_ptr(),
            true_disp,
            cpi,
            gf_index,
            0,
            remapped_ref_idx.as_mut_ptr(),
        );
        let refresh_mask = av1_get_refresh_frame_flags(
            cpi,
            &raw mut fp_copy,
            frame_update_type,
            gf_index,
            true_disp,
            ref_frame_map_pairs.as_mut_ptr(),
        );
        let refresh_frame_map_index = av1_get_refresh_ref_frame_map(refresh_mask);
        if refresh_frame_map_index < REF_FRAMES && refresh_frame_map_index != INVALID_IDX {
            let ridx = refresh_frame_map_index as usize;
            ref_frame_map_pairs[ridx].disp_order = true_disp.max(0);
            ref_frame_map_pairs[ridx].pyr_level = get_true_pyr_level(
                (*gf_group).layer_depth[gi],
                true_disp,
                (*gf_group).max_layer_depth,
            );
        }
        for i in 0..INTER_REFS_PER_FRAME as usize {
            (*tpl_frame).ref_map_index[i] = ref_picture_map[remapped_ref_idx[i] as usize];
        }
        (*tpl_frame).ref_map_index[(ALTREF_FRAME - LAST_FRAME) as usize] = -1;
        (*tpl_frame).ref_map_index[(LAST3_FRAME - LAST_FRAME) as usize] = -1;
        (*tpl_frame).ref_map_index[(BWDREF_FRAME - LAST_FRAME) as usize] = -1;
        (*tpl_frame).ref_map_index[(ALTREF2_FRAME - LAST_FRAME) as usize] = -1;
        if refresh_mask != 0 {
            ref_picture_map[refresh_frame_map_index as usize] = gf_index;
        }
        tpl_gf_group_frames += 1;
        extend_frame_count += 1;
        frame_display_index += 1;
        gf_index += 1;
    }

    (*(*cpi).ppi).p_rc.base_layer_qp = pframe_qindex;
    av1_init_tpl_stats(tpl_data);
    let tpl_tmp_buffers = &raw mut (*cpi).td.tpl_tmp_buffers;
    if !tpl_alloc_temp_buffers(tpl_tmp_buffers, (*tpl_data).tpl_bsize_1d) {
        aom_internal_error(
            (*cpi).common.error,
            AOM_CODEC_MEM_ERROR,
            b"Error allocating tpl data\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
        );
    }

    (*tpl_row_mt).sync_read_ptr = Some(av1_tpl_row_mt_sync_read_dummy);
    (*tpl_row_mt).sync_write_ptr = Some(av1_tpl_row_mt_sync_write_dummy);
    av1_setup_scale_factors_for_frame(
        &raw mut (*cm).sf_identity,
        (*cm).width,
        (*cm).height,
        (*cm).width,
        (*cm).height,
    );
    if u32::from((*frame_params).frame_type) == KEY_FRAME {
        av1_init_mv_probs(&mut *(*cm).fc);
    }
    av1_fill_mv_costs(
        &raw mut (*(*cm).fc).nmvc,
        i32::from((*cm).features.cur_frame_force_integer_mv),
        i32::from((*cm).features.allow_high_precision_mv),
        (*cpi).td.mb.mv_costs,
    );

    let num_planes = if (*cpi).sf.tpl_sf.use_y_only_rate_distortion != 0 {
        1
    } else {
        av1_num_planes(cm)
    };
    let reduce_num_frames = (*cpi).sf.tpl_sf.reduce_num_frames != 0
        && u32::from((*gf_group).update_type[usize::from((*cpi).gf_frame_index)]) != KF_UPDATE
        && (*gf_group).max_layer_depth > 2;
    (*tpl_data).r0_adjust_factor = if reduce_num_frames { 1.6 } else { 1.0 };

    let start_frame_idx = i32::from((*cpi).gf_frame_index);
    for frame_idx in start_frame_idx..tpl_gf_group_frames {
        let fi = frame_idx as usize;
        if core::skip_tpl_for_frame(
            (*gf_group).update_type[fi],
            (*gf_group).layer_depth[fi],
            frame_idx,
            gop_length,
            gop_eval,
            approx_gop_eval,
            reduce_num_frames,
        ) {
            continue;
        }

        // Initialize MC flow dispenser for `frame_idx`.
        let tpl_frame = tpl_frame_base.offset(frame_idx as isize);
        let this_frame = (*tpl_frame).gf_picture;
        let ref_pruning_enabled = is_frame_eligible_for_ref_pruning(
            gf_group,
            (*cpi).sf.inter_sf.selective_ref_frame,
            (*cpi).sf.tpl_sf.prune_ref_frames_in_tpl,
            frame_idx,
        );
        let td = &raw mut (*cpi).td;
        let x = &raw mut (*td).mb;
        let xd = &raw mut (*x).e_mbd;
        (*tpl_data).frame_idx = frame_idx;
        (*tpl_data).ref_frame = [ptr::null(); 7];
        (*tpl_data).src_ref_frame = [ptr::null(); 7];
        av1_tile_init(&raw mut (*xd).tile, cm, 0, 0);

        let boost_index = ((*(*cpi).ppi).p_rc.gfu_boost / 100).min(15);
        let cur_gf_idx = usize::from((*cpi).gf_frame_index);
        let layer_depth = (*gf_group).layer_depth[cur_gf_idx].min(6);
        let cur_frame_type = (*cm).current_frame.frame_type;
        let this_w = (*this_frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
        let this_h = (*this_frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
        av1_setup_scale_factors_for_frame(&raw mut (*tpl_data).sf, this_w, this_h, this_w, this_h);
        (*xd).cur_buf = this_frame;

        let mut ref_frame_display_indices = [0u32; 7];
        for idx in 0..INTER_REFS_PER_FRAME as usize {
            let tpl_ref_frame = tpl_frame_base.offset((*tpl_frame).ref_map_index[idx] as isize);
            (*tpl_data).ref_frame[idx] = (*tpl_ref_frame).rec_picture;
            (*tpl_data).src_ref_frame[idx] = (*tpl_ref_frame).gf_picture;
            ref_frame_display_indices[idx] = (*tpl_ref_frame).frame_display_index;
        }
        let mut ref_frames_ordered = [ptr::null::<YV12_BUFFER_CONFIG>(); 7];
        for i in 0..INTER_REFS_PER_FRAME as usize {
            ref_frames_ordered[i] =
                (*tpl_data).ref_frame[(i32::from(ref_frame_priority_order[i]) - 1) as usize];
        }
        let mut ref_frame_flags = get_ref_frame_flags(
            &raw mut (*cpi).sf,
            is_one_pass_rt_params(cpi),
            ref_frames_ordered.as_mut_ptr(),
            (*cpi).ext_flags.ref_frame_flags,
        );
        enforce_max_ref_frames(
            cpi,
            &raw mut ref_frame_flags,
            ref_frame_display_indices.as_mut_ptr(),
            (*tpl_frame).frame_display_index,
        );
        for idx in 0..INTER_REFS_PER_FRAME as usize {
            if (ref_frame_flags & (1 << idx)) == 0 {
                (*tpl_data).ref_frame[idx] = ptr::null();
            }
        }
        if ref_pruning_enabled != 0 && frame_idx < gop_length {
            for idx in 0..INTER_REFS_PER_FRAME as usize {
                let refs = [
                    (idx as i32 + 1) as MV_REFERENCE_FRAME,
                    NONE_FRAME as MV_REFERENCE_FRAME,
                ];
                if prune_ref_by_selective_ref_frame(
                    cpi,
                    ptr::null(),
                    refs.as_ptr(),
                    ref_frame_display_indices.as_mut_ptr(),
                ) != 0
                {
                    (*tpl_data).ref_frame[idx] = ptr::null();
                }
            }
        }

        let mut mbmi: MB_MODE_INFO = ::core::mem::zeroed();
        let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
        (*xd).mi = &raw mut mbmi_ptr;
        (*xd).block_ref_scale_factors[0] = &raw const (*tpl_data).sf;
        (*xd).block_ref_scale_factors[1] = &raw const (*tpl_data).sf;

        let base_qindex = if (*cpi).use_ducky_encode != 0 {
            (*gf_group).q_val[fi]
        } else {
            pframe_qindex
        };
        let rdmult = av1_compute_rd_mult(
            base_qindex,
            (*(*cm).seq_params).bit_depth,
            (*gf_group).update_type[cur_gf_idx],
            layer_depth,
            boost_index,
            cur_frame_type,
            (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
            is_stat_consumption_stage(cpi),
            (*cpi).oxcf.tune_cfg.tuning,
            (*cpi).oxcf.mode,
        )
        .max(1);
        av1_set_error_per_bit(&raw mut (*x).errorperbit, rdmult);
        av1_set_sad_per_bit(cpi, &raw mut (*x).sadperbit, base_qindex);
        (*tpl_frame).is_valid = 1;
        (*cm).quant_params.base_qindex = base_qindex;
        av1_frame_init_quantizer(cpi);
        let bd_info = get_bit_depth_info(xd);
        (*tpl_frame).base_rdmult = av1_compute_rd_mult_based_on_qindex(
            bd_info.bit_depth as aom_bit_depth_t,
            (*gf_group).update_type[cur_gf_idx],
            base_qindex,
            (*cpi).oxcf.tune_cfg.tuning,
            (*cpi).oxcf.mode,
        ) / 6;
        if (*cpi).use_ducky_encode != 0 {
            (*tpl_frame).base_rdmult = (*gf_group).rdmult_val[fi];
        }
        av1_init_tpl_txfm_stats(&raw mut (*td).tpl_txfm_stats);
        if (*cpi).sf.tpl_sf.allow_compound_pred != 0 {
            (&raw mut (*x).mbmi_ext).write_bytes(0, 1);
        }
        c_assert!(
            (*xd).mi == &raw mut mbmi_ptr,
            c"xd->mi == &mbmi_ptr",
            c"upstream/aom/av1/encoder/tpl_model.c",
            1478,
            c"init_mc_flow_dispenser"
        );
        (*xd).mi = ptr::null_mut();

        let layer_depth_th = if (*cpi).sf.tpl_sf.use_sad_for_mode_decision == 1 {
            5
        } else {
            0
        };
        (*tpl_frame).use_pred_sad = i32::from(
            (*cpi).sf.tpl_sf.use_sad_for_mode_decision != 0
                && u32::from((*gf_group).update_type[cur_gf_idx]) != KF_UPDATE
                && (*gf_group).layer_depth[fi] >= layer_depth_th,
        );

        if (*mt_info).num_workers > 1 {
            (*tpl_row_mt).sync_read_ptr = Some(av1_tpl_row_mt_sync_read);
            (*tpl_row_mt).sync_write_ptr = Some(av1_tpl_row_mt_sync_write);
            av1_mc_flow_dispenser_mt(cpi);
        } else {
            let bsize = convert_length_to_bsize(i32::from((*tpl_data).tpl_bsize_1d));
            let tx_size = max_txsize_lookup[bsize as usize];
            let mi_height = i32::from(mi_size_high[bsize as usize]);
            let mi_rows = (*cm).mi_params.mi_rows;
            let mut mi_row = 0i32;
            while mi_row < mi_rows {
                av1_set_mv_row_limits(
                    &raw const (*cm).mi_params,
                    &raw mut (*x).mv_limits,
                    mi_row,
                    mi_height,
                    (*tpl_data).border_in_pixels,
                );
                (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
                (*xd).mb_to_bottom_edge = (mi_rows - mi_height - mi_row) * (1 << 2) * 8;
                av1_mc_flow_dispenser_row(
                    cpi,
                    &raw mut (*td).tpl_txfm_stats,
                    &raw mut (*td).tpl_tmp_buffers,
                    x,
                    mi_row,
                    bsize,
                    tx_size,
                );
                mi_row += mi_height;
            }
        }
        aom_extend_frame_borders_c((*tpl_frame).rec_picture, num_planes);
    }

    for frame_idx in (start_frame_idx..tpl_gf_group_frames).rev() {
        let fi = frame_idx as usize;
        if core::skip_tpl_for_frame(
            (*gf_group).update_type[fi],
            (*gf_group).layer_depth[fi],
            frame_idx,
            gop_length,
            gop_eval,
            approx_gop_eval,
            reduce_num_frames,
        ) {
            continue;
        }
        mc_flow_synthesizer(
            tpl_data,
            frame_idx,
            (*cm).mi_params.mi_rows,
            (*cm).mi_params.mi_cols,
        );
    }

    let cur_ut = (*gf_group).update_type[usize::from((*cpi).gf_frame_index)];
    av1_configure_buffer_updates(
        cpi,
        &raw mut this_frame_params.refresh_frame,
        cur_ut,
        cur_ut,
        0,
    );
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    (*cm).show_frame = (*frame_params).show_frame;
    tpl_dealloc_temp_buffers(tpl_tmp_buffers);

    if !approx_gop_eval {
        (*tpl_data).ready = 1;
    }
    if (*cm).tiles.large_scale != 0 {
        return 0;
    }
    if (*gf_group).max_layer_depth_allowed == 0 {
        return 1;
    }
    if gop_eval == 0 {
        return 0;
    }
    c_assert!(
        (*gf_group).arf_index >= 0,
        c"gf_group->arf_index >= 0",
        c"upstream/aom/av1/encoder/tpl_model.c",
        2258,
        c"av1_tpl_setup_stats"
    );
    let idx0 = (*gf_group).arf_index;
    let idx1 = (tpl_gf_group_frames - 1).min((*gf_group).arf_index + 1);
    let beta = [
        get_frame_importance(tpl_data, idx0),
        get_frame_importance(tpl_data, idx1),
    ];
    core::eval_gop_length(&beta, gop_eval)
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with allocated
// `tpl_rdmult_scaling_factors` covering `num_rows * num_cols` entries.
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup(cpi: *mut AV1_COMP) {
    let cm = &raw const (*cpi).common;
    let tpl_idx = i32::from((*cpi).gf_frame_index);
    c_assert!(
        !((*(*cpi).ppi).gf_group.size > 0) || tpl_idx < (*(*cpi).ppi).gf_group.size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, tpl_idx < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        2277,
        c"av1_tpl_rdmult_setup"
    );
    let tpl_data = &raw const (*(*cpi).ppi).tpl_data;
    let tpl_frame = (*tpl_data).tpl_frame.offset(tpl_idx as isize);
    if (*tpl_frame).is_valid == 0 {
        return;
    }
    let mi_cols_sr = av1_pixels_to_mi((*cm).superres_upscaled_width);
    let mi_rows = (*cm).mi_params.mi_rows;
    let num_mi_w = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
    let num_mi_h = i32::from(mi_size_high[BLOCK_16X16 as usize]);
    let num_cols = (mi_cols_sr + num_mi_w - 1) / num_mi_w;
    let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
    let out_len = (num_rows * num_cols) as usize;
    let stats_len = ((*tpl_frame).height * (*tpl_frame).stride) as usize;
    if out_len == 0 || stats_len == 0 {
        return;
    }
    let stats_slice = ::core::slice::from_raw_parts((*tpl_frame).tpl_stats_ptr, stats_len);
    let out_slice = ::core::slice::from_raw_parts_mut(
        (*cpi).tpl_rdmult_scaling_factors.cast::<MaybeUninit<f64>>(),
        out_len,
    );
    core::compute_tpl_rdmult_scaling_factors(
        stats_slice,
        mi_rows,
        mi_cols_sr,
        (*tpl_frame).stride,
        (*tpl_frame).base_rdmult,
        (*tpl_data).tpl_stats_block_mis_log2,
        (*cpi).rd.r0,
        out_slice,
    );
}

// SAFETY: may be called concurrently from parallel tile/row-MT superblock
// workers. Slices ONLY the per-row segments `[row * num_cols + col_start ..
// row * num_cols + col_end]` owned by `(mi_row, mi_col, sb_size)` so concurrent
// superblock workers never create overlapping `&mut` slices over
// `tpl_sb_rdmult_scaling_factors`.
pub unsafe extern "C-unwind" fn av1_tpl_rdmult_setup_sb(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    sb_size: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) {
    let cm = &raw const (*cpi).common;
    let gf_group = &raw const (*(*cpi).ppi).gf_group;
    c_assert!(
        !((*gf_group).size > 0) || i32::from((*cpi).gf_frame_index) < (*gf_group).size,
        c"IMPLIES(cpi->ppi->gf_group.size > 0, cpi->gf_frame_index < cpi->ppi->gf_group.size)",
        c"upstream/aom/av1/encoder/tpl_model.c",
        2328,
        c"av1_tpl_rdmult_setup_sb"
    );
    let tpl_idx = i32::from((*cpi).gf_frame_index);
    if tpl_idx >= MAX_TPL_FRAME_IDX {
        return;
    }
    let tpl_frame = (*(*cpi).ppi).tpl_data.tpl_frame.offset(tpl_idx as isize);
    if (*tpl_frame).is_valid == 0
        || is_frame_tpl_eligible(gf_group, (*cpi).gf_frame_index) == 0
        || u32::from((*cpi).oxcf.q_cfg.aq_mode) != NO_AQ
    {
        return;
    }

    let boost_index = ((*(*cpi).ppi).p_rc.gfu_boost / 100).min(15);
    let cur_gf_idx = usize::from((*cpi).gf_frame_index);
    let layer_depth = (*gf_group).layer_depth[cur_gf_idx].min(6);
    let frame_type = (*cm).current_frame.frame_type;
    let mi_col_sr = coded_to_superres_mi(mi_col, i32::from((*cm).superres_scale_denominator));
    let mi_cols_sr = av1_pixels_to_mi((*cm).superres_upscaled_width);
    let sb_mi_width_sr = coded_to_superres_mi(
        i32::from(mi_size_wide[sb_size as usize]),
        i32::from((*cm).superres_scale_denominator),
    );
    let num_mi_w = i32::from(mi_size_wide[BLOCK_16X16 as usize]);
    let num_mi_h = i32::from(mi_size_high[BLOCK_16X16 as usize]);
    let num_cols = (mi_cols_sr + num_mi_w - 1) / num_mi_w;
    let num_rows = ((*cm).mi_params.mi_rows + num_mi_h - 1) / num_mi_h;
    let num_bcols = (sb_mi_width_sr + num_mi_w - 1) / num_mi_w;
    let num_brows = (i32::from(mi_size_high[sb_size as usize]) + num_mi_h - 1) / num_mi_h;

    let row_start = mi_row / num_mi_w;
    let row_end = num_rows.min(row_start + num_brows);
    let col_start = mi_col_sr / num_mi_h;
    let col_end = num_cols.min(col_start + num_bcols);
    let row_span = (col_end - col_start).max(0) as usize;

    let mut base_block_count = 0.0f64;
    let mut log_sum = 0.0f64;
    let src_base = (*cpi).tpl_rdmult_scaling_factors;
    if row_span > 0 {
        for row in row_start..row_end {
            let offset = (row * num_cols + col_start) as usize;
            let row_slice = ::core::slice::from_raw_parts(src_base.add(offset), row_span);
            for &v in row_slice {
                log_sum += v.ln();
                base_block_count += 1.0;
            }
        }
    }

    let quant_params = &raw const (*cm).quant_params;
    let orig_qindex_rdmult = (*quant_params).base_qindex + (*quant_params).y_dc_delta_q;
    let orig_rdmult = av1_compute_rd_mult(
        orig_qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*gf_group).update_type[cur_gf_idx],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );
    let new_qindex_rdmult =
        (*quant_params).base_qindex + (*x).rdmult_delta_qindex + (*quant_params).y_dc_delta_q;
    let new_rdmult = av1_compute_rd_mult(
        new_qindex_rdmult,
        (*(*cm).seq_params).bit_depth,
        (*gf_group).update_type[cur_gf_idx],
        layer_depth,
        boost_index,
        frame_type,
        (*cpi).oxcf.q_cfg.use_fixed_qp_offsets,
        is_stat_consumption_stage(cpi),
        (*cpi).oxcf.tune_cfg.tuning,
        (*cpi).oxcf.mode,
    );

    let scale_adj = core::compute_sb_scale_adj(log_sum, base_block_count, orig_rdmult, new_rdmult);
    let dst_base = (*(*cpi).ppi).tpl_sb_rdmult_scaling_factors;
    if row_span > 0 {
        for row in row_start..row_end {
            let offset = (row * num_cols + col_start) as usize;
            let src_row = ::core::slice::from_raw_parts(src_base.add(offset), row_span);
            let dst_row = ::core::slice::from_raw_parts_mut(
                dst_base.add(offset).cast::<MaybeUninit<f64>>(),
                row_span,
            );
            core::scale_sb_rdmult_row(src_row, dst_row, scale_adj);
        }
    }
}

pub extern "C-unwind" fn av1_exponential_entropy(q_step: f64, b: f64) -> f64 {
    core::exponential_entropy(q_step, b)
}

pub extern "C-unwind" fn av1_laplace_entropy(q_step: f64, b: f64, zero_bin_ratio: f64) -> f64 {
    core::laplace_entropy(q_step, b, zero_bin_ratio)
}

pub extern "C-unwind" fn av1_estimate_coeff_entropy(
    q_step: f64,
    b: f64,
    zero_bin_ratio: f64,
    qcoeff: i32,
) -> f64 {
    core::estimate_coeff_entropy(q_step, b, zero_bin_ratio, qcoeff)
}

// SAFETY: caller guarantees `tpl_data` is initialized.
pub unsafe extern "C-unwind" fn av1_tpl_get_qstep_ratio(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
) -> f64 {
    if av1_tpl_stats_ready(tpl_data, gf_frame_index) == 0 {
        return 1.0;
    }
    let frame_importance = get_frame_importance(tpl_data, gf_frame_index);
    (1.0 / frame_importance).sqrt()
}

// SAFETY: calls `av1_dc_quant_QTX` for valid quantizer indices `0..=MAXQ`.
pub unsafe extern "C-unwind" fn av1_get_q_index_from_qstep_ratio(
    leaf_qindex: i32,
    qstep_ratio: f64,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    core::get_q_index_from_qstep_ratio(leaf_qindex, qstep_ratio, |qi| {
        f64::from(av1_dc_quant_QTX(qi, 0, bit_depth))
    })
}

// SAFETY: caller guarantees `tpl_data` is initialized.
pub unsafe extern "C-unwind" fn av1_tpl_get_q_index(
    tpl_data: *const TplParams,
    gf_frame_index: i32,
    leaf_qindex: i32,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    let qstep_ratio = av1_tpl_get_qstep_ratio(tpl_data, gf_frame_index);
    av1_get_q_index_from_qstep_ratio(leaf_qindex, qstep_ratio, bit_depth)
}

// SAFETY: caller guarantees `tpl_frame` has a valid `tpl_stats_ptr` covering
// `(row, col)` and (when non-negative) `(row - step, col)` and `(row, col - step)`
// with valid `ref_frame_index[0]` indices into `mv`.
pub unsafe extern "C-unwind" fn av1_compute_mv_difference(
    tpl_frame: *const TplDepFrame,
    row: i32,
    col: i32,
    step: i32,
    tpl_stride: i32,
    right_shift: i32,
) -> int_mv {
    let base = (*tpl_frame).tpl_stats_ptr;
    let rs = right_shift as u8;
    let cur_s = &*base.offset(core::tpl_ptr_pos(row, col, tpl_stride, rs) as isize);
    let cur_mv = cur_s.mv[cur_s.ref_frame_index[0] as usize].as_mv;
    let up_mv = if row - step >= 0 {
        let s = &*base.offset(core::tpl_ptr_pos(row - step, col, tpl_stride, rs) as isize);
        Some(s.mv[s.ref_frame_index[0] as usize].as_mv)
    } else {
        None
    };
    let left_mv = if col - step >= 0 {
        let s = &*base.offset(core::tpl_ptr_pos(row, col - step, tpl_stride, rs) as isize);
        Some(s.mv[s.ref_frame_index[0] as usize].as_mv)
    } else {
        None
    };
    int_mv {
        as_mv: core::compute_mv_diff_from_values(cur_mv, up_mv, left_mv),
    }
}

// SAFETY: caller guarantees `tpl_frame` is initialized and, when `is_valid != 0`,
// `tpl_stats_ptr` covers `(0..mi_rows, 0..mi_cols)` at `stride`.
pub unsafe extern "C-unwind" fn av1_tpl_compute_frame_mv_entropy(
    tpl_frame: *const TplDepFrame,
    right_shift: u8,
) -> f64 {
    if (*tpl_frame).is_valid == 0 {
        return 0.0;
    }
    let mut count_row = [0i32; 500];
    let mut count_col = [0i32; 500];
    let mut n = 0i32;
    let tpl_stride = (*tpl_frame).stride;
    let step = 1i32 << i32::from(right_shift);
    let mut row = 0i32;
    while row < (*tpl_frame).mi_rows {
        let mut col = 0i32;
        while col < (*tpl_frame).mi_cols {
            let mv = av1_compute_mv_difference(
                tpl_frame,
                row,
                col,
                step,
                tpl_stride,
                i32::from(right_shift),
            );
            core::record_mv_entropy_sample(&mut count_row, &mut count_col, mv.as_mv);
            n += 1;
            col += step;
        }
        row += step;
    }
    core::compute_mv_entropy_from_counts(&count_row, &count_col, n)
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn tpl_math_overlap_delta_rate_and_entropy() {
        assert_eq!(av1_get_overlap_area(0, 0, 8, 8, 16, 16), 64);
        assert_eq!(av1_get_overlap_area(0, 0, 16, 16, 16, 16), 0);
        assert_eq!(av1_tpl_ptr_pos(12, 8, 16, 2), 3 * 16 + 2);
        // srcrf_dist <= 128 passes delta_rate through unchanged.
        assert_eq!(av1_delta_rate_cost(500, 200, 100, 256), 500);
        assert!(av1_exponential_entropy(10.0, 5.0) > 0.0);
        assert!(av1_laplace_entropy(10.0, 5.0, 1.5) > 0.0);
        assert!(av1_estimate_coeff_entropy(10.0, 5.0, 1.5, 0) > 0.0);
        assert!(av1_estimate_coeff_entropy(10.0, 5.0, 1.5, 3) > 0.0);
    }

    #[test]
    fn tpl_init_txfm_stats_writes_uninit() {
        let mut slot = MaybeUninit::<TplTxfmStats>::uninit();
        unsafe { av1_init_tpl_txfm_stats(slot.as_mut_ptr()) };
        let stats = unsafe { slot.assume_init() };
        assert_eq!(stats.ready, 0);
        assert_eq!(stats.coeff_num, 256);
        assert_eq!(stats.abs_coeff_sum[0], 0.0);
        assert_eq!(stats.abs_coeff_mean[255], 0.0);
    }

    #[test]
    fn tpl_self_pointer_init_and_ready_miri_safe() {
        let mut params: Box<TplParams> =
            unsafe { Box::from_raw(Box::into_raw(Box::new(::core::mem::zeroed()))) };
        let ptr = &raw mut *params;
        unsafe {
            (*ptr).tpl_frame = (&raw mut (*ptr).tpl_stats_buffer)
                .cast::<TplDepFrame>()
                .offset((REF_FRAMES + 1) as isize);
            av1_init_tpl_stats(ptr);
            assert_eq!(av1_tpl_stats_ready(ptr, 0), 0);
            (*ptr).ready = 1;
            (*(*ptr).tpl_frame.offset(0)).is_valid = 1;
            assert_eq!(av1_tpl_stats_ready(ptr, 0), 1);
            assert_eq!(av1_tpl_stats_ready(ptr, MAX_TPL_FRAME_IDX), 0);
        }
    }

    #[test]
    fn concurrent_sb_rdmult_scaling_disjoint_superblocks_miri_safe() {
        struct SyncPtr<T>(*mut T);
        unsafe impl<T> Send for SyncPtr<T> {}
        unsafe impl<T> Sync for SyncPtr<T> {}

        let num_cols = 8usize;
        let num_rows = 4usize;
        let src = vec![1.5_f64; num_rows * num_cols];
        let mut dst = vec![MaybeUninit::<f64>::uninit(); num_rows * num_cols];
        let dst_ptr = SyncPtr(dst.as_mut_ptr());
        let src_ptr = SyncPtr(src.as_ptr().cast_mut());

        // Worker 0 owns columns 0..4, worker 1 owns columns 4..8 across all 4 rows.
        std::thread::scope(|s| {
            let s0 = &src_ptr;
            let d0 = &dst_ptr;
            let s1 = &src_ptr;
            let d1 = &dst_ptr;
            s.spawn(move || {
                for row in 0..num_rows {
                    let off = row * num_cols;
                    let src_row = unsafe { ::core::slice::from_raw_parts(s0.0.add(off), 4) };
                    let dst_row = unsafe { ::core::slice::from_raw_parts_mut(d0.0.add(off), 4) };
                    core::scale_sb_rdmult_row(src_row, dst_row, 2.0);
                }
            });
            s.spawn(move || {
                for row in 0..num_rows {
                    let off = row * num_cols + 4;
                    let src_row = unsafe { ::core::slice::from_raw_parts(s1.0.add(off), 4) };
                    let dst_row = unsafe { ::core::slice::from_raw_parts_mut(d1.0.add(off), 4) };
                    core::scale_sb_rdmult_row(src_row, dst_row, 3.0);
                }
            });
        });

        for row in 0..num_rows {
            for col in 0..4 {
                assert_eq!(unsafe { dst[row * num_cols + col].assume_init() }, 3.0);
            }
            for col in 4..8 {
                assert_eq!(unsafe { dst[row * num_cols + col].assume_init() }, 4.5);
            }
        }
    }
}
